//! Reblock 20 ms of mono wideband Opus into the same 7.5 ms blocks as AAC.
use crate::microphone::doap::{Notification, Preparation, Service, Unsupported};
use anyhow::{Context, ensure};
use opus_decoder::OpusDecoder;
use zeroize::Zeroizing;

use super::{
    Arc, BLOCK, CADENCE, Capture, Duration, Events, Instant, PCM_TIMEOUT, PcmWriter, Phase,
    Playout, Relaxed, Result, START_TIMEOUT, Stats, Tag, audio, drain, feed_silence, queued,
    request_stream, timeout,
};

// Only a new reader can retry. A rapid reopen should get AAC immediately.
const RETRY_DELAY: Duration = Duration::from_secs(3);

pub(super) async fn try_record(
    output: &mut impl PcmWriter,
    events: &Events,
    capture: &mut Capture,
    ready: Phase,
) -> Result<()> {
    let Some((pair, instance)) = &capture.dictation else {
        return Ok(());
    };
    if tokio::time::Instant::now() < capture.dictation_retry_at {
        return Ok(());
    }
    let prepare = async {
        if !audio::dictation_recorder(instance).await {
            return Ok(None);
        }
        let service = Preparation::for_reader(*pair, capture.preparing.take()).await?;
        // A recorder may have been replaced during discovery.
        Ok::<_, anyhow::Error>(
            audio::dictation_recorder(instance)
                .await
                .then(|| Arc::new(service)),
        )
    };
    let service = feed_silence(output, prepare).await?;
    handle_service(output, (events, ready), capture, service).await
}

async fn handle_service(
    output: &mut impl PcmWriter,
    idle: (&Events, Phase),
    capture: &mut Capture,
    service: Result<Option<Arc<Service>>>,
) -> Result<()> {
    let heard = match service {
        Ok(None) => return Ok(()),
        Ok(Some(service)) => {
            // Entering dictation stops standby. AAC needs a fresh start.
            capture.reused = false;
            record(output, idle, capture, service).await?
        }
        Err(error) => {
            eprintln!("HD microphone: dictation service unavailable, using regular HD");
            if error.is::<Unsupported>() && !capture.removed() {
                capture.dictation = None;
                return Ok(());
            }
            false
        }
    };
    if !heard && !capture.removed() {
        capture.dictation_retry_at = tokio::time::Instant::now() + RETRY_DELAY;
    }
    Ok(())
}

// Each attempt ends through the session before another START. A departing
// reader cancels this whole future in serve, which sends the same idle event.
// Return whether this recording produced a valid frame.
async fn record(
    output: &mut impl PcmWriter,
    idle: (&Events, Phase),
    capture: &Capture,
    service: Arc<Service>,
) -> Result<bool> {
    let (events, ready) = idle;
    let demand = capture.demand.as_ref().context("Missing reusable input")?;
    for _ in 0..2 {
        if capture.removed() {
            break;
        }
        let request = async {
            let slot = events.reserve().await?;
            request_stream(slot, demand, capture, Some(service.clone())).await
        };
        let accepted = feed_silence(output, timeout(START_TIMEOUT, request))
            .await?
            .inspect_err(|_| capture.timeout(true))
            .unwrap_or(Ok(false))?;
        let mut unworn = capture.unworn.clone();
        let mut speech = Speech::new(capture);
        let retry = if accepted {
            tokio::select! {
                biased;
                _=unworn.changed()=>Ok(false),
                result=speech.stream(output,events,&service)=>result,
            }
        } else {
            Ok(false)
        };
        demand.send_replace(None);
        let retry = retry?;
        events.send(ready).await?;
        if !retry {
            return Ok(speech.heard);
        }
    }
    Ok(false)
}

const FADE: i32 = 32; // 2 ms at 16 kHz

struct Speech {
    mute: super::Mute,
    voice: Voice,
    playout: Playout,
    generation: u64,
    heard: bool,
    recovery: Option<MuteRecovery>,
}

impl Speech {
    // Return true only if a start was unanswered or refused before first audio.
    async fn stream(
        &mut self,
        output: &mut impl PcmWriter,
        events: &Events,
        service: &Service,
    ) -> Result<bool> {
        let started = feed_silence(output, timeout(Duration::from_secs(1), service.begin()))
            .await?
            .inspect_err(|_| self.voice.stats.timeout(true));
        if !matches!(started, Ok(Ok(()))) {
            return Ok(false);
        }
        let mut admitted = Instant::now();
        let mut tick = tokio::time::interval(CADENCE);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut deadline = tokio::time::Instant::now() + Duration::from_millis(500);
        let mut reported_opus = None;
        loop {
            let first = !self.heard;
            let packet = tokio::time::timeout_at(deadline, service.next());
            tokio::pin!(packet);
            let reply = loop {
                tokio::select! {
                    reply=&mut packet=>break reply,
                    _=tick.tick()=>{
                        self.play(output, &mut admitted).await?;
                    }
                }
            };
            let audio = match reply.inspect_err(|_| self.voice.stats.timeout(first)) {
                Ok(Ok(Notification::Audio(bytes))) => bytes,
                Err(_) | Ok(Ok(Notification::Refused)) if first => return Ok(true),
                _ => break,
            };
            match self.push(&audio, service, queued(output)?) {
                Ok(true) => deadline = tokio::time::Instant::now() + PCM_TIMEOUT,
                Ok(false) => continue,
                Err(_) => break,
            }
            self.play(output, &mut admitted).await?;
            self.report_activity(events, &mut reported_opus).await?;
        }
        self.finish(output, &mut admitted).await?;
        Ok(false)
    }

    // A muted or empty opening frame can precede the first decoded audio.
    async fn report_activity(&self, events: &Events, reported: &mut Option<bool>) -> Result<()> {
        let decoded = self.voice.stats.opus_decoded.load(Relaxed);
        match reported.replace(decoded) {
            None => events.send(Phase::Active).await?,
            Some(false) if decoded => {
                // A queued Active already snapshots the latest decoder counters.
                let _ = events.try_send(Phase::Active);
            }
            _ => {}
        }
        Ok(())
    }

    // When the stream ends the app is still reading. Fade out the last voice
    // and hand off all that is pending before switching the input to AAC.
    // A reader departure, removal or suspend can still cancel this drain.
    async fn finish(&mut self, output: &mut impl PcmWriter, admitted: &mut Instant) -> Result<()> {
        if !self.heard {
            return Ok(());
        }
        let now = Instant::now();
        let waiting = queued(output)?;
        let tag = Tag {
            kind: super::Block::Decoded,
            mute: self.voice.generation,
        };
        self.voice.faded = self.playout.silent();
        self.voice.end(&mut |block| {
            self.playout.push_decoded((block, tag), waiting, now);
        });
        // Only a full opening buffer makes room for the block above.
        self.playout.steady(now);
        let mut tick = tokio::time::interval(CADENCE);
        while self.playout.pending() {
            tick.tick().await;
            self.play(output, admitted).await?;
        }
        Ok(())
    }

    async fn play(&mut self, output: &mut impl PcmWriter, admitted: &mut Instant) -> Result<()> {
        self.playout.set_mute(self.mute.changes());
        drain(output, &mut self.playout, admitted).await
    }

    fn new(capture: &Capture) -> Self {
        let (opened, generation) = capture.reader;
        Self {
            voice: Voice {
                stats: capture.stats.clone(),
                ..Voice::default()
            },
            mute: capture.mute.clone(),
            playout: Playout::for_dictation(Instant::now(), opened).with_capture(capture),
            generation,
            heard: false,
            recovery: None,
        }
    }

    // Only new frames can end the opening burst or restart the silence timeout.
    fn push(&mut self, audio: &[u8], service: &Service, waiting: u64) -> Result<bool> {
        let current = self.mute.changes();
        self.playout.set_mute(current);
        let tag = Tag {
            kind: super::Block::Decoded,
            mute: if current == self.generation {
                current
            } else {
                current | 1
            },
        };
        let now = Instant::now();
        self.voice.faded = self.playout.silent();
        let expected = self.voice.expected;
        let frames = self.voice.accept(&audio[3..], tag.mute, |block| {
            self.playout.push_decoded((block, tag), waiting, now);
        })?;
        if self.voice.expected == expected {
            return Ok(false);
        }
        if frames == 1 {
            self.playout.steady(now);
        }
        self.heard = true;
        if current != self.generation && current.is_multiple_of(2) {
            self.recover(current, service)?;
        }
        Ok(true)
    }

    fn recover(&mut self, current: u64, service: &Service) -> Result<()> {
        let now = tokio::time::Instant::now();
        let seq = self.voice.expected.context("Missing dictation sequence")?;
        let mut recovery = self
            .recovery
            .take()
            .filter(|r| r.generation == current)
            .unwrap_or(MuteRecovery {
                generation: current,
                start: now,
                anchor: (now, seq),
            });
        let live = recovery.steady(now, seq)? && !self.playout.opening();
        if live && service.drained() {
            self.generation = current;
        } else {
            self.recovery = Some(recovery);
        }
        Ok(())
    }
}

// A long opening can leave the socket empty between packets. Check the
// sequence clock over a window so two pauses cannot release buffered speech
// and bunched deliveries at the live frame rate can still unmute.
struct MuteRecovery {
    generation: u64,
    start: tokio::time::Instant,
    anchor: (tokio::time::Instant, u16),
}

impl MuteRecovery {
    fn steady(&mut self, now: tokio::time::Instant, seq: u16) -> Result<bool> {
        ensure!(
            now - self.start < Duration::from_secs(2),
            "Unstable dictation clock"
        );
        let (at, first) = self.anchor;
        let elapsed = now - at;
        let audio = Duration::from_millis(20 * u64::from(seq.wrapping_sub(first)));
        if elapsed.abs_diff(audio) > Duration::from_millis(25) {
            self.anchor = (now, seq);
            return Ok(false);
        }
        Ok(elapsed >= Duration::from_millis(200))
    }
}

#[derive(Default)]
struct Voice {
    stats: Arc<Stats>,
    decoder: Option<Box<OpusDecoder>>,
    expected: Option<u16>,
    previous: i16,
    // The app has heard silence since the last whole block.
    faded: bool,
    partial: Zeroizing<Vec<u8>>,
    generation: u64,
}

impl Voice {
    fn accept(
        &mut self,
        bytes: &[u8],
        mute: u64,
        mut emit: impl FnMut(&[u8; BLOCK]),
    ) -> Result<usize> {
        let ([1, 0, _, lo, hi], mut data) = bytes
            .split_first_chunk::<5>()
            .context("Missing dictation header")?
        else {
            anyhow::bail!("Invalid dictation stream")
        };
        ensure!(
            !data.is_empty() && data.len() == usize::from(u16::from_le_bytes([*lo, *hi])),
            "Invalid dictation length"
        );
        let mut frames = 0;
        while !data.is_empty() {
            let (frame, tail) = next_frame(data)?;
            self.frame(frame, mute, &mut emit)?;
            frames += 1;
            data = tail;
        }
        Ok(frames)
    }

    fn frame(
        &mut self,
        frame: Frame<'_>,
        mute: u64,
        emit: &mut impl FnMut(&[u8; BLOCK]),
    ) -> Result<()> {
        let Frame { seq, opus } = frame;
        let gap = seq.wrapping_sub(self.expected.unwrap_or(seq));
        if gap >= 32768 {
            return Ok(());
        }
        let reset = self.generation != mute || gap > 4;
        if reset {
            if self.generation == mute {
                self.end(emit);
            }
            // Neither decoder overlap nor interpolated samples may cross a mute.
            *self = Self {
                generation: mute,
                stats: self.stats.clone(),
                ..Self::default()
            };
        }
        if gap > 0 {
            self.stats.opus_missing.fetch_add(u64::from(gap), Relaxed);
        }
        self.stats.opus_frames.fetch_add(1, Relaxed);
        let mut samples = self.samples(opus, gap)?;
        if !reset {
            self.fill(gap, &mut samples, emit);
        }
        self.expected = Some(seq.wrapping_add(1));
        self.write(&samples[..], emit);
        Ok(())
    }

    // Fade out before unrelated sound by completing one block, which always
    // has room for the fade.
    fn end(&mut self, emit: &mut impl FnMut(&[u8; BLOCK])) {
        if !self.faded {
            let left = (BLOCK - self.partial.len()) / 8;
            let silence = self.silence();
            self.write(&silence[..left], emit);
        }
    }

    // Missing frames before `next` become silence.
    fn fill(&mut self, gap: u16, next: &mut [i16; 320], emit: &mut impl FnMut(&[u8; BLOCK])) {
        if gap == 0 {
            return;
        }
        for _ in 0..gap {
            let silence = self.silence();
            self.write(&silence, emit);
        }
        // The decoder kept its overlap, so its voice resumes at full level.
        for (sample, level) in next.iter_mut().zip(0..FADE) {
            *sample = (i32::from(*sample) * level / FADE) as i16;
        }
    }

    fn samples(&mut self, opus: &[u8], gap: u16) -> Result<Zeroizing<[i16; 320]>> {
        let mut samples = Zeroizing::new([0i16; 320]);
        if self.generation.is_multiple_of(2) {
            let established = self.decoder.is_some() && gap == 0;
            if let Err(error) = self.decode(opus, &mut samples) {
                self.stats.opus_errors.fetch_add(1, Relaxed);
                if !established {
                    return Err(error);
                }
                // One damaged frame in an established run becomes silence.
                // The next good frame starts with no decoder overlap.
                self.decoder = None;
                *samples = self.silence();
            }
        }
        Ok(samples)
    }

    // A frame that ramps from the last sample to zero instead of cutting the
    // voice off. An underrun already did, so what is left would only click.
    fn silence(&mut self) -> [i16; 320] {
        if self.faded {
            self.partial.fill(0);
            self.partial.clear();
            self.previous = 0;
        }
        let last = i32::from(self.previous);
        std::array::from_fn(|i| (last * (FADE - 1 - i as i32).max(0) / FADE) as i16)
    }

    fn decode(&mut self, opus: &[u8], samples: &mut [i16; 320]) -> Result<()> {
        ensure!(
            opus.first() == Some(&0xb8) && opus.len() <= 94,
            "Unexpected Opus format"
        );
        if self.decoder.is_none() {
            self.decoder = Some(Box::new(OpusDecoder::new(16000, 1)?));
        }
        let decoder = self.decoder.as_mut().context("Opus unavailable")?;
        ensure!(
            decoder.decode(opus, samples, false)? == 320,
            "Unexpected Opus duration"
        );
        // A TOC byte without a frame produces synthetic silence (RFC 6716 §3.2.1).
        if opus.len() > 1 {
            self.stats.opus_decoded.store(true, Relaxed);
        }
        Ok(())
    }

    fn write(&mut self, samples: &[i16], emit: &mut impl FnMut(&[u8; BLOCK])) {
        for &sample in samples {
            let prev = i32::from(self.previous);
            for step in 1..=4 {
                let value = prev + (i32::from(sample) - prev) * step / 4;
                self.partial.extend((value as i16).to_le_bytes());
            }
            self.previous = sample;
            if let Some(block) = self.partial.first_chunk::<BLOCK>() {
                emit(block);
                self.partial.fill(0);
                self.partial.clear();
            }
        }
        self.faded = false;
    }
}

struct Frame<'a> {
    seq: u16,
    opus: &'a [u8],
}

fn next_frame(data: &[u8]) -> Result<(Frame<'_>, &[u8])> {
    let ([_, _, lo, hi, len], rest) = data.split_first_chunk::<5>().context("Missing frame")?;
    let (opus, tail) = rest
        .split_at_checked(*len as usize)
        .context("Short frame")?;
    Ok((
        Frame {
            seq: u16::from_le_bytes([*lo, *hi]),
            opus,
        },
        tail,
    ))
}

#[cfg(test)]
#[path = "../../../tests/common/dictation_decode.rs"]
mod tests;
