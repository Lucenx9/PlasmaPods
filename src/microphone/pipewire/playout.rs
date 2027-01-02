//! Decouple decoder bursts from the chunks PipeWire requests.
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

use super::{BLOCK, Block, CADENCE, Capture, Relaxed, Stats, Tag, mute};

// At 48 kHz pw-cat 1.4.2 requested 1444 bytes for its first 512 frames.
// Leave space for this silence alongside six packets after a delayed start.
const PRIMING_SILENCE: u64 = 1536;
const CAPACITY: u64 = 24 * BLOCK as u64 + PRIMING_SILENCE;
// Keep a packet in reserve while the clock settles. Three packets suffice
// after a stall since the decoder is already running.
const PRIME: usize = 13;
const RESUME_BLOCKS: usize = 12;
const HOLD: Duration = Duration::from_millis(90);
// Two fresh packets hold 60 ms of voice. A wait of 53 ms from the first
// block leaves 42 ms for jitter after a read of up to 11 ms.
const STANDBY_HOLD: Duration = Duration::from_millis(53);
const BYTES_PER_MS: u64 = 128; // 64 kHz mono, 16 bits per sample
const SHORT_READ: u64 = 11 * BYTES_PER_MS;
// Four 512-frame reads at 48 kHz can arrive while the producer is late
// by 42 ms. Move voice already in the queue into the pipe ahead of time.
const PIPE: u64 = 6 * BLOCK as u64;
// A 4096-frame cycle at 44.1 kHz needs up to 5945 samples, just over 12 blocks.
const MAX_PIPE: u64 = 13 * BLOCK as u64;
// Spend at most 37.5 ms of the voice reserve on the first read.
const FIRST_VOICE: u64 = 5 * BLOCK as u64;
// A 1024-frame read at 44.1 kHz takes about 2972 bytes. Round up to 24 ms.
const READ_RESERVE: u64 = 3072;
const REPRIME: Duration = Duration::from_millis(100);
pub(super) const FADE: usize = 128; // 2 ms at 64 kHz

type Pcm = Zeroizing<Vec<u8>>;

struct Frame {
    pcm: Pcm,
    join: bool,
    replacement: bool,
}

pub(super) struct Playout {
    pub(super) input: Option<Arc<super::Input>>,
    metrics: Option<(Instant, Arc<Stats>)>,
    dictation: bool,
    reused: bool,
    opening: Option<Instant>,
    pending: VecDeque<Frame>,
    last: Instant,
    first: Option<Instant>,
    playing: bool,
    startup_silence: u64,
    resume_left: Option<usize>,
    join_next: bool,
    mute: u64,
    // The last block was pushed as silence.
    quiet: bool,
    // Both the producer and a short native read can supply silence.
    silent_bytes: usize,
    tail: Zeroizing<[i16; FADE]>,
    clock: Clock,
}

impl Playout {
    // Pods measured 63 frames in a quarter of a second. Hold the opening
    // together, with space for two seconds of mono PCM including the pipe.
    pub(super) fn for_dictation(now: Instant, opened: Instant) -> Self {
        Self {
            dictation: true,
            opening: Some(opened),
            ..Self::new(now)
        }
    }

    // The device can buffer speech before a reader arrives. Keep the newest
    // contiguous interval that could belong to this reader.
    pub(super) fn steady(&mut self, now: Instant) {
        if let Some(opened) = self.opening.take() {
            let blocks = now.saturating_duration_since(opened).as_nanos() / CADENCE.as_nanos();
            let drop = self.pending.len().saturating_sub(blocks as usize);
            self.pending.drain(..drop);
            // Even the quietest nonzero sample can start a word.
            while self.pending.len() > PRIME
                && self
                    .pending
                    .front()
                    .is_some_and(|f| f.pcm.iter().all(|&b| b == 0))
            {
                self.pending.pop_front();
            }
            self.clock.catch_up = self.pending.len() > PRIME;
        }
    }

    pub(super) fn opening(&self) -> bool {
        self.opening.is_some()
    }

    pub(super) fn pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Whether the last sound handed to the app was silence.
    pub(super) fn silent(&mut self) -> bool {
        self.collect_padding();
        self.pending.is_empty() && !self.voiced()
    }

    fn voiced(&self) -> bool {
        self.tail.iter().any(|&sample| sample != 0)
    }

    pub(super) fn with_capture(mut self, capture: &Capture) -> Self {
        self.metrics = Some((capture.reader.0, capture.stats.clone()));
        self.reused = capture.reused && !self.dictation;
        self.with_input(capture.input.clone())
    }

    pub(super) fn with_input(mut self, input: Option<Arc<super::Input>>) -> Self {
        self.input = input;
        self
    }

    fn pipe_target(&self) -> u64 {
        let request = self.input.as_ref().map_or(0, |input| input.requested());
        // Resampling can alternate between adjacent sample counts.
        (request + 2).clamp(PIPE, MAX_PIPE)
    }

    fn collect_padding(&mut self) {
        let padded = self.input.as_ref().map_or(0, |input| input.take_padding());
        if padded != 0 {
            // A partial repeat must join the silence the callback just played.
            self.tail.fill(0);
            self.silent_bytes += padded;
            self.count_padding(padded);
        }
    }

    fn count_padding(&self, bytes: usize) {
        // The playout buffer can be priming again after a gap. Only the
        // initial padding before this reader's first block is excluded.
        if let Some((_, stats)) = &self.metrics
            && stats.played.load(Relaxed)
        {
            stats.padded_samples.fetch_add((bytes / 2) as u64, Relaxed);
        }
    }

    pub(super) fn new(now: Instant) -> Self {
        Self {
            input: None,
            metrics: None,
            dictation: false,
            reused: false,
            opening: None,
            pending: VecDeque::new(),
            last: now,
            first: None,
            playing: false,
            startup_silence: 0,
            resume_left: None,
            join_next: false,
            mute: 0,
            quiet: false,
            silent_bytes: 0,
            tail: Zeroizing::new([0; FADE]),
            clock: Clock::default(),
        }
    }

    /// Returns false for a block left out to protect the next voice samples.
    pub(super) fn push_decoded(
        &mut self,
        (pcm, tag): (&[u8; BLOCK], Tag),
        waiting: u64,
        now: Instant,
    ) -> bool {
        self.collect_padding();
        // Packets can still be queued from before the mute last changed.
        let quiet = mute::silences(self.mute, tag.mute);
        self.join_next |= quiet != std::mem::replace(&mut self.quiet, quiet);
        // Its silence has no overlap with the voice before it, and neither has
        // the restarted decoder if the block is left out. While muted, a join
        // could only bring back voice from before the mute.
        self.join_next |= tag.kind == Block::Damaged && !quiet;
        let pcm = if quiet { &[0; BLOCK] } else { pcm };
        // A replacement can be the first block after the opening burst.
        self.expire_burst(now);
        match tag.kind {
            Block::Repeat => self.push_repeat(pcm, waiting, now),
            // Preserve a damaged block's timing unless the app already heard
            // silence for the gap. A full buffer can evict it for real voice.
            Block::Damaged if self.resume_left.is_some() => false,
            kind => self.enqueue((pcm, kind), waiting, now),
        }
    }

    fn expire_burst(&mut self, now: Instant) {
        if !self.playing || self.resume_left.is_none() {
            return;
        }
        // A pause of one block ends the burst. Bound it to one packet
        // period even if blocks keep arriving back to back.
        if now - self.last >= CADENCE || self.first.is_some_and(|t| now - t >= CADENCE * 4) {
            self.resume_left = None;
        }
    }

    #[cfg(test)]
    pub(super) fn push(&mut self, pcm: &[u8; BLOCK], waiting: u64, now: Instant) {
        let tag = Tag {
            kind: Block::Decoded,
            mute: self.mute,
        };
        self.push_decoded((pcm, tag), waiting, now);
    }

    fn enqueue(&mut self, (pcm, kind): (&[u8], Block), waiting: u64, now: Instant) -> bool {
        if self.playing {
            let interval = now - self.last;
            self.clock.observe(
                interval.as_secs_f64() / CADENCE.as_secs_f64(),
                self.dictation,
            );
        }
        self.last = now;
        self.silent_bytes = 0;
        let depth = waiting + (self.pending.len() + 1) as u64 * BLOCK as u64;
        if self.resume_left == Some(0) || !self.make_room(depth) {
            self.join_next = true;
            return false;
        }
        self.first.get_or_insert(now);
        // Only decoded voice uses the three-packet allowance after a gap.
        if let Some(left) = &mut self.resume_left {
            *left -= 1;
        }
        self.pending.push_back(Frame {
            pcm: Zeroizing::new(pcm.to_vec()),
            join: std::mem::take(&mut self.join_next),
            replacement: kind != Block::Decoded,
        });
        true
    }

    /// Voice still waiting when the mute changes plays as silence.
    pub(super) fn set_mute(&mut self, mute: u64) {
        if mute != self.mute {
            self.mute = mute;
            // The decoder restarts, even if the mute is undone before a packet.
            self.join_next = true;
            for frame in &mut self.pending {
                frame.pcm.fill(0);
                frame.join = true;
            }
        }
    }

    fn make_room(&mut self, mut depth: u64) -> bool {
        let capacity = if self.dictation {
            // A delayed batch can arrive in the middle of dictation, too.
            self.clock.catch_up |= depth > CAPACITY;
            2 * 64000 * 2
        } else {
            // Preserve the decoder burst allowance across larger graph reads.
            CAPACITY
                + (self.pipe_target() - PIPE)
                + self
                    .priming_silence()
                    .max(self.startup_silence)
                    .saturating_sub(PRIMING_SILENCE)
        };
        // steady() trims the opening backwards from the newest speech.
        // Dropping new blocks here would move that window into older audio.
        while depth > capacity && self.opening.is_some() {
            if self.pending.pop_front().is_none() {
                return false;
            }
            depth -= BLOCK as u64;
        }
        depth <= capacity || self.drop_replacement()
    }

    // Repeats already played or in the pipe can stay: the buffer
    // is no fuller than if the lost units had arrived.
    fn drop_replacement(&mut self) -> bool {
        let Some(at) = self.pending.iter().rposition(|frame| frame.replacement) else {
            return false;
        };
        self.pending.remove(at);
        let next = self.pending.get_mut(at).map(|frame| &mut frame.join);
        *next.unwrap_or(&mut self.join_next) = true;
        true
    }

    /// A block that stands in for a lost unit. It must not take the place of voice.
    /// After a stall the app has already heard silence for the gap, and with a full
    /// reserve the block would only add delay.
    fn push_repeat(&mut self, pcm: &[u8; BLOCK], waiting: u64, now: Instant) -> bool {
        let queued = waiting as usize / BLOCK + self.pending.len();
        let steady = self.playing && self.resume_left.is_none() && queued < PRIME;
        let accepted = steady && self.silent_bytes < BLOCK;
        if !accepted {
            self.silent_bytes = self.silent_bytes.saturating_sub(BLOCK);
            self.join_next = true;
            return false;
        }
        // A graph read can end partway through the missing unit.
        self.join_next |= self.silent_bytes != 0;
        self.enqueue((&pcm[self.silent_bytes..], Block::Repeat), waiting, now)
    }

    fn refill_target(&self) -> u64 {
        let Some(input) = &self.input else {
            return PIPE;
        };
        if self.dictation {
            return self.pipe_target();
        }
        // Allow for a partially consumed head page and the final stretched
        // block. On a single-page pipe write only when empty.
        let spare = rustix::pipe::PIPE_BUF as u64 + BLOCK as u64 + 2;
        let limit = input.capacity.saturating_sub(spare).clamp(1, MAX_PIPE);
        let request = input.requested();
        if request == 0 {
            // The first read can take a full 4096-frame cycle at 44.1 kHz.
            return limit;
        }
        // A packet arriving 42 ms late can leave the native reader on
        // its own for 72 ms. Count a read just after the last write. The
        // resampler can ask for one sample less or more on the next cycle.
        let reads = 72 * BYTES_PER_MS / request.saturating_sub(2).max(2) + 1;
        (reads * (request + 2)).min(limit)
    }

    pub(super) fn next(&mut self, waiting: u64, now: Instant) -> Option<Pcm> {
        if waiting >= self.refill_target() {
            return None;
        }
        if self.opening.is_some() {
            if self
                .first
                .is_none_or(|t| now - t < Duration::from_millis(280))
            {
                return self.pad(waiting, now);
            }
            self.steady(now);
        }
        if !self.ready(now) {
            return self.pad(waiting, now);
        }
        if let Some(silence) = self.start_padding(waiting) {
            return Some(silence);
        }
        if let Some(frame) = self.pending.pop_front() {
            return Some(self.voice_chunk(frame, waiting, now));
        }
        self.pad(waiting, now)
    }

    fn voice_chunk(&mut self, frame: Frame, waiting: u64, now: Instant) -> Pcm {
        // Only collect padding between writes. No part of a chunk being
        // assembled has reached the callback yet.
        self.collect_padding();
        // A late worker can receive the next packet before a timer tick
        // notices the stall. Cover the shortfall even while playing.
        let held = if self.playing { waiting } else { 0 };
        if !self.playing {
            self.silent_bytes = 0;
            if let Some((opened, stats)) = &self.metrics {
                stats.playing(now.saturating_duration_since(*opened));
            }
        }
        let pcm = self.render(frame, waiting);
        let needed = self.regular_read().unwrap_or(0).saturating_sub(held);
        if pcm.len() as u64 >= needed || self.pending.is_empty() {
            return pcm;
        }
        // Cover the first read in one atomic write. Even the largest
        // supported request plus one stretched block fits in PIPE_BUF.
        let mut read = Zeroizing::new(Vec::with_capacity(rustix::pipe::PIPE_BUF));
        read.extend_from_slice(&pcm);
        while (read.len() as u64) < needed {
            let Some(next) = self.pending.pop_front() else {
                break;
            };
            let block = self.render(next, waiting + read.len() as u64);
            read.extend_from_slice(&block);
        }
        read
    }

    fn pad(&mut self, waiting: u64, now: Instant) -> Option<Pcm> {
        self.silence(waiting, now - self.last)
            .inspect(|pcm| self.count_padding(pcm.len()))
    }

    fn render(&mut self, frame: Frame, waiting: u64) -> Pcm {
        let depth = waiting as f64 / BLOCK as f64 + self.pending.len() as f64 + 1.0;
        let mut pcm = self.clock.adjust(frame.pcm, depth);
        self.blend(&mut pcm, frame.join || !self.playing);
        self.playing = true;
        pcm
    }

    fn regular_read(&self) -> Option<u64> {
        let bytes = self.input.as_ref()?.requested();
        (!self.dictation && (1..=READ_RESERVE).contains(&bytes)).then_some(bytes)
    }

    fn standby_read(&self) -> Option<u64> {
        if !self.reused || self.resume_left.is_some() {
            return None;
        }
        self.regular_read()
    }

    fn priming_silence(&self) -> u64 {
        // At 512/48 kHz one sample suffices to detect a stalled reader.
        // Keep enough silence for longer reads to leave 45 ms for jitter.
        if let Some(request) = self.standby_read() {
            return request.saturating_sub(2 * BLOCK as u64).max(2);
        }
        // The first large cycle can arrive just as the 90 ms hold ends.
        // Spend at most five blocks (37.5 ms) of that reserve on it,
        // leaving 52.5 ms for a packet delayed by 42 ms and decoding.
        if self.dictation {
            return PRIMING_SILENCE;
        }
        PRIMING_SILENCE.max(self.pipe_target().saturating_sub(FIRST_VOICE))
    }

    fn start_padding(&mut self, waiting: u64) -> Option<Pcm> {
        if self.playing || self.dictation {
            return None;
        }
        let target = match self.input.as_ref()?.requested() {
            // The first callback has not consumed the priming silence.
            // A burst ready immediately needs no extra lead-in.
            0 if waiting > 0 => {
                // A small first read leaves this silence in the pipe. Keep its
                // space in the burst allowance until the next priming cycle.
                self.startup_silence = self.refill_target().saturating_sub(FIRST_VOICE);
                self.startup_silence
            }
            // Voice returned before the callback drained the previous tail.
            _ if self.native_fade_pending(waiting) => self.priming_silence(),
            _ => return None,
        };
        if waiting >= target {
            return None;
        }
        self.collect_padding();
        // A whole block leaves a silent tail for the next fade-in.
        let bytes = BLOCK.max((target - waiting) as usize);
        let mut silence = Zeroizing::new(vec![0; bytes]);
        self.blend(&mut silence, true);
        self.count_padding(silence.len());
        Some(silence)
    }

    // A native read pads only what it needs. Keep space for an AAC packet
    // delayed by 55 ms (30 + 55 ms rounded up to a whole block). A large
    // read can drain the entire pipe, so wait until we would prime again.
    fn fade_after(&self) -> Duration {
        match &self.input {
            Some(input) if input.requested() > READ_RESERVE => REPRIME,
            Some(_) if !self.dictation => HOLD,
            _ => CADENCE * 4,
        }
    }

    // Let the callback fade the last samples of a short read, or the one it
    // remembers once the pipe is empty. This can defer a write, but never the
    // decision to prime again after a gap.
    fn native_fade_pending(&self, waiting: u64) -> bool {
        if self.dictation {
            return false;
        }
        let request = self.input.as_ref().map_or(0, |input| input.requested());
        // Silence queued during priming needs no fade, even on a short read.
        waiting < request && self.voiced()
    }

    // Keep a graph read ready while priming so a stalled reader is detected.
    fn top_up(&mut self, waiting: u64) -> Option<Pcm> {
        let missing = self.priming_silence().saturating_sub(waiting) as usize;
        if missing == 0 || self.native_fade_pending(waiting) {
            return None;
        }
        // A shorter read can leave the callback no fade to do after all.
        let fade = if self.voiced() { 2 * FADE } else { 0 };
        let mut silence = Zeroizing::new(vec![0; missing.max(fade)]);
        self.blend(&mut silence, true);
        self.tail.fill(0);
        Some(silence)
    }

    fn silence(&mut self, waiting: u64, idle: Duration) -> Option<Pcm> {
        // Never replay the old fade after the callback supplied silence. While
        // the pipe holds voice, that padding came before it.
        if waiting == 0 {
            self.collect_padding();
        }
        if !self.playing {
            return self.top_up(waiting);
        }
        let fade_after = self.fade_after();
        if waiting >= READ_RESERVE || idle < fade_after {
            return None;
        }
        if idle >= REPRIME {
            self.first = None;
            self.playing = false;
            self.startup_silence = 0;
            self.resume_left = (!self.dictation).then_some(RESUME_BLOCKS);
        }
        if self.native_fade_pending(waiting) {
            return None;
        }
        self.silent_bytes += BLOCK;
        let mut silence = Zeroizing::new(vec![0; BLOCK]);
        self.blend(&mut silence, true);
        self.join_next = true;
        Some(silence)
    }

    // Packet one can beat the first callback or see an unusually large
    // resampler request. Decide which threshold applies at the tick.
    pub(super) fn schedule_standby(&self, tick: &mut tokio::time::Interval) {
        if self.reused
            && let Some(first) = self.first
        {
            tick.reset_at((first + STANDBY_HOLD).into());
        }
    }

    // A short utterance must drain even if it never fills the buffer.
    fn ready(&self, now: Instant) -> bool {
        let age = self.first.map_or(Duration::ZERO, |start| now - start);
        if self.playing || age >= HOLD {
            return true;
        }
        let prime = match self.standby_read() {
            Some(..=SHORT_READ) if age >= STANDBY_HOLD => 8,
            Some(_) => 12,
            None if self.resume_left.is_some() => 10,
            None => PRIME,
        };
        self.pending.len() >= prime
    }

    // Continue the preceding tail backwards under a short linear crossfade.
    fn blend(&mut self, pcm: &mut [u8], join: bool) {
        let length = (pcm.len() / 2).min(FADE);
        if join && length > 1 {
            let end = length as i32 - 1;
            for (i, (out, &prev)) in pcm.chunks_exact_mut(2).zip(self.tail.iter()).enumerate() {
                let t = i as i32;
                let mixed = (i32::from(prev) * (end - t) + sample(out) * t) / end;
                out.copy_from_slice(&(mixed as i16).to_le_bytes());
            }
        }
        self.tail.copy_within(..FADE - length, length);
        for (prev, bytes) in self.tail.iter_mut().zip(pcm.rchunks_exact(2)) {
            *prev = sample(bytes) as i16;
        }
    }
}

fn sample(pcm: &[u8]) -> i32 {
    i16::from_le_bytes([pcm[0], pcm[1]]).into()
}

#[derive(Default)]
struct Clock {
    catch_up: bool,
    cushion: f64,
    error: f64,
    fraction: f64,
}

impl Clock {
    // Moving more AAC blocks into the pipe samples the queue earlier in
    // each burst. Protect the reserve at 44.1 kHz as well as 48 kHz from
    // clock correction during long stretches of regular voice.
    fn observe(&mut self, interval: f64, dictation: bool) {
        let (min, max, offset) = if dictation {
            (0.0, 2.0, 8.0)
        } else {
            (2.5, 3.0, 7.0)
        };
        self.cushion = (self.cushion - 1.0 / 512.0)
            .max(interval - offset)
            .clamp(min, max);
    }

    fn correction(&mut self, depth: f64) -> f64 {
        // Dictation can be over a second behind after a stall. Consume
        // at up to 1.1x, easing back to normal above the jitter reserve.
        if self.catch_up {
            let excess = depth - PRIME as f64;
            if excess > 0.0 {
                return -(BLOCK as f64 / 2.0) / 11.0 * (excess / 4.0).min(1.0);
            }
            self.catch_up = false;
        }
        // Smooth over ~1 second. One sample per block covers 2083 ppm.
        // Only a sustained backlog needs faster catch-up (at most 0.83%).
        self.error += (10.0 + self.cushion - depth - self.error) / 128.0;
        (self.error * 0.5).clamp(-4.0, 1.0)
    }

    fn adjust(&mut self, pcm: Pcm, depth: f64) -> Pcm {
        // Keep a partial repeat aligned with the silence already played.
        if pcm.len() != BLOCK {
            return pcm;
        }
        self.fraction += self.correction(depth);
        let change = self.fraction.trunc() as i32;
        self.fraction -= f64::from(change);
        if change == 0 {
            return pcm;
        }
        // Interpolate across the block, keeping both endpoints unchanged.
        let last = BLOCK / 2 - 1;
        let end = (last as i32 + change) as usize;
        let mut out = Zeroizing::new(Vec::with_capacity((end + 1) * 2));
        for i in 0..end {
            let bytes = &pcm[(i * last / end) * 2..];
            let t = (i * last % end) as i32;
            let value = sample(bytes) + (sample(&bytes[2..]) - sample(bytes)) * t / end as i32;
            out.extend((value as i16).to_le_bytes());
        }
        out.extend(&pcm[BLOCK - 2..]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_packets_grow_the_reserve_then_regular_arrivals_release_it() {
        let mut clock = Clock::default();
        // Hold the AAC queue at 93.75 ms so only the arrival pattern changes.
        let mut produced = |interval, blocks| {
            let mut bytes = 0;
            for i in 0..blocks {
                clock.observe(if i % 40 == 0 { interval } else { 1.0 }, false);
                bytes += clock.adjust(Zeroizing::new(vec![0; BLOCK]), 12.5).len();
            }
            bytes
        };
        assert_eq!(produced(1.0, 400), 400 * BLOCK);
        assert!(produced(9.6, 400) > 400 * BLOCK);
        produced(1.0, 2400);
        assert_eq!(produced(1.0, 400), 400 * BLOCK);
    }

    #[test]
    fn follows_both_clock_directions() {
        simulate_clock(-250);
        simulate_clock(250);
    }

    fn simulate_clock(ppm: i32) {
        let mut now = Instant::now();
        let mut audio = Playout::new(now);
        let mut waiting = 0.0;
        let mut step = |i| {
            if i % 4 == 0 {
                for _ in 0..4 {
                    audio.push(&[1; BLOCK], waiting as u64, now);
                }
            }
            let adjustment = refill(&mut audio, &mut waiting, now);
            waiting = (waiting - BLOCK as f64 * (1.0 + f64::from(ppm) / 1e6)).max(0.0);
            assert!(i <= 12 || waiting > 0.0, "starved at {i}");
            now += CADENCE;
            adjustment
        };
        // Let the buffer settle for 30 seconds, then measure three minutes.
        for i in 0..4000 {
            step(i);
        }
        let correction: i32 = (4000..28_000).map(step).sum();
        // +/-250 ppm would have slipped by six blocks with no correction.
        let expected = 6 * BLOCK as i32 * ppm.signum();
        assert!(
            (correction - expected).abs() < BLOCK as i32,
            "{correction} vs {expected}"
        );
    }

    fn refill(audio: &mut Playout, waiting: &mut f64, now: Instant) -> i32 {
        let mut correction = 0;
        while let Some(pcm) = audio.next(*waiting as u64, now) {
            correction += pcm.len() as i32 - BLOCK as i32;
            *waiting += pcm.len() as f64;
        }
        correction
    }

    #[test]
    fn a_burst_keeps_the_opening_and_blends_after_a_drop() {
        let start = Instant::now();
        let mut audio = Playout::new(start);
        let waiting = audio.next(0, start).unwrap().len() as u64;
        // A 42 ms delay, then a catch-up before the next 44.1 kHz graph read.
        let arrivals = [42000, 72000, 102000, 132000, 132100, 150000];
        for i in 0..24 {
            let at = start + Duration::from_micros(arrivals[i / 4]);
            audio.push(&[i as u8 + 1; BLOCK], waiting, at);
        }
        let now = start + Duration::from_millis(150);
        audio.push(&[25; BLOCK], waiting, now);
        for byte in 1..=24 {
            let frame = audio.next(0, now).unwrap();
            assert_eq!(frame.last(), Some(&byte));
        }
        assert!(audio.next(0, now).is_none());
        audio.push(&[80; BLOCK], 0, now);
        let resumed = audio.next(0, now).unwrap();
        assert_eq!(resumed[..2], [24; 2]);
        assert_eq!(resumed[resumed.len() - 2..], [80; 2]);
    }

    #[test]
    fn a_radio_stall_does_not_restore_the_full_startup_delay() {
        let start = Instant::now();
        let mut audio = Playout::new(start);
        audio.push(&[1; BLOCK], 0, start);
        let now = start + Duration::from_millis(300);
        audio.next(0, now).unwrap(); // last voice
        audio.next(0, now).unwrap(); // gap
        for _ in 0..40 {
            audio.push(&[1; BLOCK], 0, now);
        }
        let mut blocks = 0;
        while audio.next(0, now).is_some() {
            blocks += 1;
        }
        assert_eq!(blocks, 12);
    }

    // What follows a full reserve when these blocks arrive 90 ms later. 200 is a repeat.
    fn after_a_gap(blocks: &[u8]) -> Vec<u8> {
        let start = Instant::now();
        let mut audio = Playout::new(start);
        for _ in 0..PRIME {
            audio.push(&[1; BLOCK], 0, start);
        }
        let (mut waiting, mut heard) = (0, Vec::new());
        let mut drain = |audio: &mut Playout, now| {
            while let Some(pcm) = audio.next(waiting, now) {
                waiting += pcm.len() as u64;
                heard.push(*pcm.last().unwrap());
            }
            waiting = waiting.saturating_sub(BLOCK as u64);
        };
        for tick in 1..=12 {
            drain(&mut audio, start + CADENCE * tick);
        }
        let now = start + CADENCE * 12;
        for block in blocks {
            match block {
                200 => _ = audio.push_repeat(&[200; BLOCK], 0, now),
                voice => audio.push(&[*voice; BLOCK], 0, now),
            }
        }
        for _ in blocks {
            drain(&mut audio, now);
        }
        heard.split_off(PRIME)
    }

    #[test]
    fn silence_and_repeats_fill_a_gap_only_once() {
        // Two lost packets leave a gap of eight blocks.
        let heard = after_a_gap(&[200, 200, 200, 200, 200, 200, 200, 200, 2]);
        assert_eq!(heard, [0, 0, 200, 200, 200, 200, 200, 200, 2]);
        // Silence before voice that was only late does not count for a later gap.
        assert_eq!(after_a_gap(&[2, 200, 3]), [0, 0, 2, 200, 3]);
    }

    #[test]
    fn voice_takes_the_place_of_repeats_still_waiting() {
        let start = Instant::now();
        let mut audio = Playout::new(start);
        for _ in 0..PRIME {
            audio.push(&[1; BLOCK], 0, start);
        }
        while audio.next(0, start).is_some() {}
        // With a full pipe, repeats fill the reserve. More would only add delay.
        for accepted in [true, true, true, true, true, true, true, false] {
            assert_eq!(audio.push_repeat(&[200; BLOCK], PIPE, start), accepted);
        }
        // Then 18 blocks arrive before the next read. The pipe leaves room for 19.
        for byte in 1..=18 {
            audio.push(&[byte; BLOCK], PIPE, start);
        }
        let heard: Vec<_> = std::iter::from_fn(|| audio.next(0, start)).collect();
        let sounds: Vec<_> = heard.iter().map(|pcm| pcm[BLOCK - 40]).collect();
        assert_eq!(sounds, [&[200][..], &(1..=18).collect::<Vec<_>>()].concat());
        assert_eq!(heard[1][..2], [200; 2], "no hard edge where repeats were");
    }

    #[test]
    fn repeats_do_not_use_the_allowance_after_a_stall() {
        let start = Instant::now();
        let mut audio = Playout::new(start);
        audio.push(&[1; BLOCK], 0, start);
        let now = start + Duration::from_millis(300);
        audio.next(0, now).unwrap(); // last voice
        audio.next(0, now).unwrap(); // gap
        let mut heard = Vec::new();
        for byte in 1..=12 {
            if byte == 11 {
                audio.push_repeat(&[200; BLOCK], 0, now);
            }
            audio.push(&[byte; BLOCK], 0, now);
            heard.extend(audio.next(0, now).and_then(|pcm| pcm.last().copied()));
        }
        while let Some(pcm) = audio.next(0, now) {
            heard.push(*pcm.last().unwrap());
        }
        heard.retain(|byte| *byte > 0);
        assert_eq!(heard, (1..=12).collect::<Vec<_>>());
    }

    #[test]
    fn dictation_burst_keeps_contiguous_voice_since_the_reader_opened() {
        let opened = Instant::now();
        for (elapsed, expected) in [(1500, 168), (300, 40)] {
            let end = opened + Duration::from_millis(elapsed);
            let mut queue = Playout::for_dictation(end - Duration::from_millis(260), opened);
            for index in 1..=168 {
                queue.push(
                    &[index; BLOCK],
                    PIPE,
                    end - Duration::from_millis((168 - index) as u64 * 260 / 167),
                );
            }
            queue.steady(end);
            let retained = queue
                .pending
                .iter()
                .map(|frame| frame.pcm[0])
                .collect::<Vec<_>>();
            assert_eq!(retained.len(), expected);
            assert_eq!(retained, (169 - expected as u8..=168).collect::<Vec<_>>());
        }
    }

    #[test]
    fn a_full_dictation_opening_keeps_the_newest_speech() {
        let opened = Instant::now();
        let end = opened + Duration::from_millis(300);
        let mut audio = Playout::for_dictation(end, opened);
        // Of 2.4 seconds delivered in one burst, only the last 40 blocks
        // fit this reader's 300 ms. The older audio is marked 200.
        for byte in std::iter::repeat_n(200, 280).chain(1..=40) {
            audio.push(&[byte; BLOCK], PRIMING_SILENCE, end);
        }
        assert!(audio.pending.len() * BLOCK <= 2 * 64000 * 2);
        audio.steady(end);
        let heard: Vec<_> = audio.pending.iter().map(|f| f.pcm[0]).collect();
        assert_eq!(heard, (1..=40).collect::<Vec<_>>());
    }

    #[test]
    fn dictation_reader_closing_after_twelve_seconds_leaves_only_the_reserve() {
        let opened = Instant::now();
        let mut now = opened + Duration::from_millis(1300);
        let mut audio = Playout::for_dictation(now, opened);
        for _ in 0..168 {
            audio.push(&[1; BLOCK], 0, now);
        }
        audio.steady(now);
        let mut waiting = 0;
        // A live reader takes exactly one block per tick and closes
        // immediately after the final voiced tick. No trailing quiet.
        for tick in 0..1600 {
            if tick > 0 {
                audio.push(&[1; BLOCK], waiting, now);
            }
            while let Some(pcm) = audio.next(waiting, now) {
                waiting += pcm.len() as u64;
            }
            assert!(waiting >= BLOCK as u64);
            waiting -= BLOCK as u64;
            now += CADENCE;
        }
        let left = waiting as usize / BLOCK + audio.pending.len();
        assert!(left <= PRIME + 1, "{left} blocks left at close");
    }

    #[test]
    fn dictation_opening_skips_only_digital_silence_above_the_reserve() {
        let opened = Instant::now();
        let now = opened + Duration::from_secs(1);
        let mut audio = Playout::for_dictation(now, opened);
        for _ in 0..60 {
            audio.push(&[0; BLOCK], 0, now);
        }
        let mut word = [0; BLOCK];
        word[0] = 1;
        for _ in 0..20 {
            audio.push(&word, 0, now);
        }
        audio.steady(now);
        assert_eq!(audio.pending.len(), 20);
    }

    #[test]
    fn priming_silence_does_not_displace_voice_after_a_stall() {
        let start = Instant::now();
        let mut audio = Playout::new(start);
        audio.push(&[1; BLOCK], 0, start);
        let now = start + Duration::from_millis(300);
        audio.next(0, now).unwrap(); // last voice
        audio.next(0, now).unwrap(); // fade out
        let mut waiting = audio.next(0, now).unwrap().len() as u64;
        let mut heard = Vec::new();
        // Three packets arrive together. The next one is 2 ms early.
        for byte in 1..=16 {
            if byte == 13 {
                waiting -= 1366 + 1364; // two graph reads at 48 kHz
            }
            let at = if byte <= 12 {
                now
            } else {
                now + Duration::from_millis(28)
            };
            audio.push(&[byte; BLOCK], waiting, at);
            while let Some(pcm) = audio.next(waiting, at) {
                waiting += pcm.len() as u64;
                heard.push(*pcm.last().unwrap());
            }
        }
        let end = now + Duration::from_millis(28);
        while let Some(pcm) = audio.next(0, end) {
            heard.push(*pcm.last().unwrap());
        }
        assert_eq!(heard, (1..=16).collect::<Vec<_>>());
    }

    #[test]
    fn fade_precedes_an_empty_read_without_restarting_on_late_delivery() {
        let start = Instant::now();
        let mut audio = Playout::new(start);
        for _ in 0..PRIME {
            audio.push(&[32; BLOCK], 0, start);
        }
        for _ in 0..PRIME {
            audio.next(0, start).unwrap();
        }
        // A reader may need 512 frames at 64 kHz or 1024 at 44.1 kHz.
        for (waiting, read) in [(2744, 2972), (632, 1024)] {
            let fade = audio
                .next(waiting, start + Duration::from_millis(60))
                .unwrap();
            assert!(fade.len() as u64 + waiting >= read);
        }
        let late = start + Duration::from_millis(78);
        audio.push(&[2; BLOCK], 0, late);
        assert_eq!(audio.next(0, late).unwrap().last(), Some(&2));
    }

    #[test]
    fn a_mute_silences_the_voice_still_waiting() {
        let start = Instant::now();
        let mut audio = Playout::new(start);
        let push = |audio: &mut Playout, mute, repeat| {
            let tag = Tag {
                kind: if repeat {
                    Block::Repeat
                } else {
                    Block::Decoded
                },
                mute,
            };
            assert!(audio.push_decoded((&[64; BLOCK], tag), 0, start));
        };
        let silent = |audio: &mut Playout| {
            let first = audio.next(0, start).unwrap();
            assert_eq!(first.last(), Some(&0), "only a short fade is left");
            while let Some(pcm) = audio.next(0, start) {
                assert!(pcm.iter().all(|byte| *byte == 0));
            }
        };
        let voice = |audio: &mut Playout| {
            let first = audio.next(0, start).unwrap();
            assert_eq!(first[..2], [0; 2], "voice returns without a hard edge");
            assert_eq!(first.last(), Some(&64));
        };
        for _ in 0..PRIME {
            push(&mut audio, 0, false);
        }
        voice(&mut audio);
        // It was waiting here, still in the decoder, or arrived later.
        audio.set_mute(1);
        for mute in [0, 1] {
            push(&mut audio, mute, false);
        }
        silent(&mut audio);
        // The decoder can lag behind the end of the mute, too.
        audio.set_mute(2);
        for (mute, repeat) in [(0, false), (1, false), (1, true)] {
            push(&mut audio, mute, repeat);
        }
        silent(&mut audio);
        push(&mut audio, 2, false);
        push(&mut audio, 2, true);
        voice(&mut audio);
        // A mute that came and went before the next block still ends what waits.
        audio.set_mute(4);
        silent(&mut audio);
    }

    #[test]
    fn damaged_unit_keeps_its_time_after_the_opening_burst() {
        let start = Instant::now();
        let mut audio = Playout::new(start);
        audio.push(&[1; BLOCK], 0, start);
        let resumed = start + Duration::from_millis(300);
        audio.next(0, resumed).unwrap(); // last voice
        audio.next(0, resumed).unwrap(); // stall
        for _ in 0..12 {
            audio.push(&[2; BLOCK], 0, resumed);
        }
        // The reader takes one packet before the next packet arrives.
        for _ in 0..4 {
            audio.next(0, resumed).unwrap();
        }
        let now = resumed + CADENCE * 4;
        let tag = Tag {
            kind: Block::Damaged,
            mute: 0,
        };
        audio.push_decoded((&[0; BLOCK], tag), 0, now);
        audio.push(&[3; BLOCK], 0, now);
        let mut heard = std::iter::from_fn(|| audio.next(0, now));
        // Eight blocks of voice and one of silence precede the next good unit.
        assert_eq!(heard.position(|pcm| pcm.last() == Some(&3)), Some(9));
    }

    #[test]
    fn a_damaged_block_fades_the_voice_before_it() {
        let start = Instant::now();
        // During the burst after a stall the damaged block itself is left out.
        for resuming in [false, true] {
            let mut audio = Playout::new(start);
            audio.playing = true;
            let push = |audio: &mut Playout, byte, kind| {
                audio.push_decoded((&[byte; BLOCK], Tag { kind, mute: 0 }), 0, start)
            };
            assert!(push(&mut audio, 64, Block::Decoded));
            audio.resume_left = resuming.then_some(RESUME_BLOCKS);
            assert_eq!(push(&mut audio, 0, Block::Damaged), !resuming);
            // The restarted decoder has no overlap, so its voice starts at zero.
            assert!(push(&mut audio, 0, Block::Decoded));
            audio.next(0, start).unwrap();
            let after = audio.next(0, start).unwrap();
            assert_eq!(after[..2], [64; 2], "hard edge, resuming={resuming}");
            assert_eq!(after.last(), Some(&0));
        }
    }

    #[test]
    fn a_damaged_block_after_a_mute_adds_no_voice() {
        let start = Instant::now();
        let mut audio = Playout::new(start);
        audio.playing = true;
        audio.push(&[64; BLOCK], 0, start);
        audio.next(0, start).unwrap();
        audio.set_mute(1);
        // Only 37 samples of the repeat are left, so its fade ends early.
        audio.silent_bytes = BLOCK - 2 * 37;
        for kind in [Block::Repeat, Block::Damaged] {
            let tag = Tag { kind, mute: 0 };
            assert!(audio.push_decoded((&[64; BLOCK], tag), 0, start));
        }
        assert_eq!(audio.next(0, start).unwrap().len(), 2 * 37);
        let muted = audio.next(0, start).unwrap();
        assert!(muted.iter().all(|&byte| byte == 0));
    }

    #[test]
    fn padding_between_two_repeats_joins_the_trimmed_one() {
        let start = Instant::now();
        let mut audio = Playout::new(start);
        audio.playing = true;
        assert!(audio.push_repeat(&[20; BLOCK], 0, start));
        // A callback padded the pipe while the second repeat was decoding.
        audio.silent_bytes = 60;
        assert!(audio.push_repeat(&[40; BLOCK], 0, start));
        let full = audio.next(0, start).unwrap();
        let partial = audio.next(0, start).unwrap();
        assert_eq!(partial.len(), BLOCK - 60);
        assert_eq!(&full[full.len() - 2..], &partial[..2]);
    }

    #[test]
    fn a_partial_repeat_finishes_its_crossfade() {
        let mut audio = Playout::new(Instant::now());
        audio.tail.fill(-5140);
        // 1883 padded samples leave only 37 samples of the fourth repeat.
        let mut pcm = [20; 2 * 37];
        audio.blend(&mut pcm, true);
        assert_eq!(sample(&pcm), -5140);
        assert_eq!(sample(&pcm[72..]), 5140);
    }

    #[test]
    fn a_short_repeat_keeps_the_tail_contiguous_for_the_next_join() {
        let mut audio = Playout::new(Instant::now());
        for (i, sample) in audio.tail.iter_mut().enumerate() {
            *sample = -(i as i16 + 1);
        }
        audio.blend(&mut [20; 2 * 37], false);
        assert_eq!(audio.tail[36], 5140);
        assert_eq!(audio.tail[37], -1);
    }

    #[test]
    fn gaps_have_no_hard_edges() {
        let start = Instant::now();
        let mut audio = Playout::new(start);
        audio.push(&[64; BLOCK], 0, start);
        let now = start + Duration::from_millis(100);
        let voice = audio.next(0, now).unwrap();
        let gap = audio.next(0, now).unwrap();
        assert_eq!(voice[voice.len() - 2..], gap[..2]);
        assert_eq!(gap[BLOCK - 2..], [0, 0]);
        audio.push(&[192; BLOCK], 0, now);
        let resumed = audio.next(0, now + Duration::from_millis(100)).unwrap();
        assert_eq!(resumed[..2], [0, 0]);
        assert_eq!(resumed[resumed.len() - 2..], [192, 192]);
    }

    fn dictation_after_gap() -> (Playout, Instant) {
        let start = Instant::now();
        let mut p = Playout::for_dictation(start, start - Duration::from_secs(2));
        p.steady(start);
        for _ in 0..PRIME {
            p.push(&[1; BLOCK], 0, start);
        }
        for _ in 0..PRIME {
            p.next(0, start).unwrap();
        }
        let now = start + Duration::from_secs(1);
        p.next(0, now).unwrap();
        (p, now)
    }

    #[test]
    fn dictation_keeps_a_compact_batch_after_a_gap() {
        let (mut p, now) = dictation_after_gap();
        for _ in 0..133 {
            p.push(&[1; BLOCK], 0, now);
        }
        assert_eq!(p.pending.len(), 133, "1 second of audio after a gap");
    }

    #[test]
    fn dictation_catches_up_after_a_gap() {
        let (mut p, mut now) = dictation_after_gap();
        let mut waiting = 0;
        // Reblock 50 20ms Opus frames into 133 blocks in 250ms.
        // Consume one block every 7.5ms for 12 more seconds.
        let mut admitted = 0;
        for tick in 0..1634 {
            let count = if tick < 34 {
                (tick + 1) * 133 / 34 - tick * 133 / 34
            } else {
                1
            };
            for _ in 0..count {
                let before = p.pending.len();
                p.push(&[1; BLOCK], waiting, now);
                admitted += p.pending.len() - before;
            }
            while let Some(pcm) = p.next(waiting, now) {
                waiting += pcm.len() as u64;
            }
            waiting = waiting.saturating_sub(BLOCK as u64);
            now += CADENCE;
        }
        let left = waiting as usize / BLOCK + p.pending.len();
        assert_eq!(admitted, 1733);
        assert!(
            left <= PRIME + 1,
            "{left} blocks left after 12s, received {admitted}/1733 blocks"
        );
    }
}
