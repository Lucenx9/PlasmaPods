//! A PipeWire loop per stream. Without RT_PROCESS, PipeWire serializes
//! state and buffer callbacks on this loop. No decoder or async work runs there.
mod abi;

use super::Mute;
use abi::{Api, Handle};
use anyhow::{Context, Result, ensure};
use std::{
    cell::Cell,
    ffi::CString,
    fs::File,
    ptr,
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
};
use tokio::{
    net::unix::pipe,
    sync::mpsc,
    time::{Duration, timeout},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum State {
    Paused,
    Streaming,
    Failed,
}

pub(super) type States = mpsc::Receiver<State>;

pub(super) struct Input {
    pub reader: File,
    pub capacity: u64,
    opened: AtomicU64,
    requested: AtomicU64,
    padding: AtomicUsize,
}

impl Input {
    pub fn pipe() -> Result<(pipe::Sender, Arc<Self>)> {
        let (output, reader) = pipe::pipe()?;
        // A 4096-frame cycle at 48 kHz takes about 11 KiB. Leave room for
        // partial pages too. Linux can deny growth under per-user limits.
        const ROOM: usize = 32 * 1024;
        let mut capacity = rustix::pipe::fcntl_getpipe_size(&output)?;
        if capacity < ROOM {
            capacity = rustix::pipe::fcntl_setpipe_size(&output, ROOM).unwrap_or(capacity);
        }
        let input = Self {
            capacity: capacity as u64,
            reader: reader.into_nonblocking_fd()?.into(),
            opened: AtomicU64::new(0),
            requested: AtomicU64::new(0),
            padding: AtomicUsize::new(0),
        };
        Ok((output, Arc::new(input)))
    }

    pub fn requested(&self) -> u64 {
        self.requested.load(Ordering::Relaxed)
    }

    pub fn take_padding(&self) -> usize {
        self.padding.swap(0, Ordering::Relaxed)
    }

    // `last` is the last voice sample handed over, or None after silence.
    fn read(&self, pcm: &mut [u8], last: &Cell<Option<i16>>) -> bool {
        let n = match rustix::io::read(&self.reader, &mut *pcm) {
            Ok(n) => n,
            Err(rustix::io::Errno::AGAIN | rustix::io::Errno::INTR) => 0,
            Err(_) => return false,
        };
        // Only this loop knows where the callback inserted silence.
        self.padding.fetch_add(pcm.len() - n, Ordering::Relaxed);
        last.set(fade_edges(pcm, n, last.get()));
        true
    }

    // One acknowledgement per recording, after the previous pipe data
    // has been discarded. A rapid pause and reopen can outrun the worker.
    pub fn opened(&self) {
        self.opened.fetch_add(1, Ordering::Release);
    }
}

// Fade where the first `n` bytes of voice meet silence. Returns the last
// sample, or None after silence.
fn fade_edges(pcm: &mut [u8], n: usize, last: Option<i16>) -> Option<i16> {
    let pcm = pcm.as_chunks_mut::<2>().0;
    let (voice, silence) = pcm.split_at_mut(n / 2);
    let padded = !silence.is_empty();
    // Hold the last sample while too little voice is left for a whole fade.
    let hold = super::playout::FADE.saturating_sub(voice.len());
    let hold = hold.min(silence.len());
    match last {
        None if hold > 0 => voice.fill([0; 2]),
        None => fade(voice.iter_mut()),
        Some(_) => {}
    }
    let end = voice.last().map(|bytes| i16::from_le_bytes(*bytes));
    let end = end.or(last);
    if !padded {
        return end;
    }
    silence[..hold].fill(end.unwrap_or(0).to_le_bytes());
    fade(pcm[..n / 2 + hold].iter_mut().rev());
    None
}

fn fade<'a>(samples: impl ExactSizeIterator<Item = &'a mut [u8; 2]>) {
    let length = samples.len().clamp(2, super::playout::FADE);
    for (i, bytes) in samples.take(length).enumerate() {
        let sample = i32::from(i16::from_le_bytes(*bytes));
        *bytes = ((sample * i as i32 / (length as i32 - 1)) as i16).to_le_bytes();
    }
}

struct Callbacks {
    api: &'static Api,
    stream: Cell<Handle>,
    states: Cell<Option<mpsc::Sender<State>>>,
    recording: Cell<u64>,
    last: Cell<Option<i16>>,
    input: Option<Arc<Input>>,
    mute: Mute,
    // The input's own mute. A new one starts unmuted.
    muted: Cell<bool>,
}

impl Callbacks {
    fn notify(&self, state: State) {
        let Some(tx) = self.states.take() else {
            return;
        };
        // Losing a transition closes the channel and fails the session.
        if tx.try_send(state).is_ok() && state != State::Failed {
            self.states.set(Some(tx));
        }
    }

    fn fill(&self, pcm: &mut [u8]) -> bool {
        let Some(input) = &self.input else {
            return true;
        };
        input.requested.store(pcm.len() as u64, Ordering::Relaxed);
        if input.opened.load(Ordering::Acquire) != self.recording.get() {
            return true;
        }
        input.read(pcm, &self.last)
    }
}

const EVENTS: abi::Events = abi::Events {
    version: 0,
    destroy: None,
    state_changed,
    control_info,
    io_param_add_remove: [None; 4],
    process,
    drained_command_trigger: [None; 3],
};

unsafe extern "C" fn state_changed(data: Handle, old: i32, new: i32, _: abi::Text) {
    const UNCONNECTED: i32 = 0;
    const CONNECTING: i32 = 1;
    const PAUSED: i32 = 2;
    const STREAMING: i32 = 3;
    // SAFETY: Stream keeps the callback data live through pw_stream_destroy.
    let callbacks = unsafe { &*data.cast::<Callbacks>() };
    match (old, new) {
        (UNCONNECTED, CONNECTING) => {}
        (CONNECTING | STREAMING, PAUSED) => {
            if old == STREAMING
                && let Some(input) = &callbacks.input
            {
                // Clear PipeWire's queued audio and converter history before
                // the next reader, even if it reconnects ahead of the worker.
                // SAFETY: the paused stream is live on its own thread loop.
                if unsafe { (callbacks.api.pw_stream_flush)(callbacks.stream.get(), false) } < 0 {
                    callbacks.notify(State::Failed);
                    return;
                }
                callbacks.last.set(Some(0));
                input.requested.store(0, Ordering::Relaxed);
                input.take_padding();
            }
            callbacks
                .recording
                .set(callbacks.recording.get().wrapping_add(1));
            callbacks.notify(State::Paused);
        }
        (PAUSED, STREAMING) => callbacks.notify(State::Streaming),
        _ => callbacks.notify(State::Failed),
    }
}

unsafe extern "C" fn control_info(data: Handle, id: u32, control: *const abi::Control) {
    if id != abi::MUTE {
        return;
    }
    // SAFETY: PipeWire passes a live control holding `n_values` values. Stream keeps
    // the callback data live through pw_stream_destroy.
    let (callbacks, value) = unsafe {
        let control = &*control;
        if control.n_values == 0 {
            return;
        }
        (&*data.cast::<Callbacks>(), *control.values)
    };
    let muted = value > 0.5;
    if callbacks.muted.replace(muted) != muted {
        callbacks.mute.mixer(muted);
    }
}

unsafe extern "C" fn process(data: Handle) {
    // SAFETY: this callback runs only with a live stream on its loop.
    let callbacks = unsafe { &*data.cast::<Callbacks>() };
    let stream = callbacks.stream.get();
    let api = callbacks.api;
    // SAFETY: dequeue grants exclusive buffer access until we queue it again.
    unsafe {
        let buffer = (api.pw_stream_dequeue_buffer)(stream);
        let Some(buf) = buffer.as_mut() else { return };
        if !render(buf, callbacks) || (api.pw_stream_queue_buffer)(stream, buffer) < 0 {
            callbacks.notify(State::Failed);
        }
    }
}

// A zero request lets us use the whole plane. Never form a slice larger
// than isize::MAX, even on a 32-bit target.
fn frame_bytes(requested: u64, max_size: u32) -> Option<u64> {
    let capacity = u64::from(max_size / 2);
    let frames = if requested == 0 {
        capacity
    } else {
        requested.min(capacity)
    };
    let bytes = frames * 2;
    (1..=isize::MAX as u64).contains(&bytes).then_some(bytes)
}

// SAFETY: a dequeued, writable MAP_BUFFERS buffer, owned until requeue.
unsafe fn render(buffer: &mut abi::Buffer, callbacks: &Callbacks) -> bool {
    let Some(spa) = (unsafe { buffer.buffer.as_ref() }) else {
        return false;
    };
    if spa.n_datas != 1 {
        return false;
    }
    let Some(plane) = (unsafe { spa.datas.as_ref() }) else {
        return false;
    };
    let Some(chunk) = (unsafe { plane.chunk.as_mut() }) else {
        return false;
    };
    let Some(bytes) = frame_bytes(buffer.requested, plane.max_size) else {
        return false;
    };
    if plane.data.is_null() {
        return false;
    }
    // SAFETY: the single mono plane is mapped for max_size bytes. Initialize
    // the whole requested region before creating a Rust reference to it.
    let pcm = unsafe {
        ptr::write_bytes(plane.data, 0, bytes as usize);
        std::slice::from_raw_parts_mut(plane.data, bytes as usize)
    };
    buffer.size = bytes / 2;
    *chunk = abi::Chunk {
        offset: 0,
        size: bytes as u32,
        stride: 2,
        flags: 0,
    };
    callbacks.fill(pcm)
}

pub(super) struct Stream {
    api: &'static Api,
    thread: Handle,
    callbacks: *mut Callbacks,
}

// SAFETY: the loop lock serializes access to callbacks. The sole owner
// may stop and join that loop on any thread before reclaiming its objects.
unsafe impl Send for Stream {}
// SAFETY: every method that takes &self holds the loop lock while it uses the stream.
unsafe impl Sync for Stream {}

impl Stream {
    /// `mute` learns of changes to the stream's own mute.
    pub async fn open(
        props: String,
        input: Option<Arc<Input>>,
        mute: Mute,
    ) -> Result<(Self, States)> {
        // PipeWire applies these after the application properties. Refuse
        // overrides instead of changing the environment of the whole daemon.
        for key in ["PIPEWIRE_NODE", "PIPEWIRE_PROPS", "PIPEWIRE_AUTOCONNECT"] {
            ensure!(std::env::var_os(key).is_none(), "PipeWire routing override");
        }
        #[cfg(test)]
        ensure!(std::env::var("PLASMAPODS_MIC_LAB")? == std::env::var("PIPEWIRE_RUNTIME_DIR")?);
        timeout(Duration::from_secs(3), async {
            let (owner, mut states) = tokio::task::spawn_blocking(move || {
                Self::connect(CString::new(props)?, input, mute)
            })
            .await
            .context("PipeWire setup failed")??;
            // SAFETY: start this loop only after setup completes and the
            // caller still wants the stream. Drop always joins the thread.
            ensure!(
                unsafe { (owner.api.pw_thread_loop_start)(owner.thread) } >= 0,
                "PipeWire loop failed"
            );
            super::wait_for_transition(&mut states, State::Paused).await?;
            Ok((owner, states))
        })
        .await
        .context("PipeWire setup timed out")?
    }

    /// Show the mute in mixers. If that fails, the worker still sends silence.
    pub(super) fn set_mute(&self, muted: bool) {
        // SAFETY: the loop lock guards the live stream and its callback data. PipeWire
        // copies the value and may call control_info before it returns.
        unsafe {
            (self.api.pw_thread_loop_lock)(self.thread);
            let callbacks = &*self.callbacks;
            if callbacks.muted.replace(muted) != muted {
                let props = abi::Props::mute(muted);
                // pw_stream_set_control does nothing until the first app connects.
                let stream = callbacks.stream.get();
                (self.api.pw_stream_set_param)(stream, abi::PROPS, &raw const props);
                // Before the first reader, PipeWire 1.4.2 applies the mute without
                // notifying mixers. Refresh Props without publishing a second mute.
                if callbacks
                    .input
                    .as_ref()
                    .is_some_and(|input| input.opened.load(Ordering::Acquire) == 0)
                {
                    let refresh = abi::Props::refresh();
                    let mut param = &raw const refresh;
                    (self.api.pw_stream_update_params)(stream, &mut param, 1);
                }
            }
            (self.api.pw_thread_loop_unlock)(self.thread);
        }
    }

    pub(super) fn set_card(&self, card: Option<u32>) -> Result<()> {
        // Updating the dictionary merges keys. Clear the old ID explicitly.
        let id = CString::new(card.map(|id| id.to_string()).unwrap_or_default())?;
        let item = abi::Item {
            key: c"pods.device.id".as_ptr(),
            value: id.as_ptr(),
        };
        let props = abi::Dict {
            flags: 0,
            n_items: 1,
            items: &raw const item,
        };
        // SAFETY: the loop lock guards the live stream. PipeWire copies the
        // dictionary during the call, while the key, value and item are live.
        let result = unsafe {
            (self.api.pw_thread_loop_lock)(self.thread);
            let stream = (*self.callbacks).stream.get();
            let result = (self.api.pw_stream_update_properties)(stream, &raw const props);
            (self.api.pw_thread_loop_unlock)(self.thread);
            result
        };
        ensure!(result >= 0, "PipeWire card update failed");
        Ok(())
    }

    fn connect(props: CString, input: Option<Arc<Input>>, mute: Mute) -> Result<(Self, States)> {
        let api = abi::api()?;
        let (tx, states) = mpsc::channel(16);
        let (rate, flags) = if input.is_some() {
            (64000, abi::MAP_BUFFERS)
        } else {
            (
                48000,
                abi::MAP_BUFFERS | abi::AUTOCONNECT | abi::DONT_RECONNECT,
            )
        };
        // SAFETY: the loop owns the simple stream's context. All objects
        // passed to C are kept alive by Stream or copied during the call.
        unsafe {
            let thread = (api.pw_thread_loop_new)(c"plasmapods-hd".as_ptr(), ptr::null());
            ensure!(!thread.is_null(), "PipeWire loop unavailable");
            let callbacks = Box::into_raw(Box::new(Callbacks {
                api,
                stream: Cell::new(ptr::null_mut()),
                states: Cell::new(Some(tx)),
                recording: Cell::new(0),
                last: Cell::new(Some(0)),
                input,
                mute,
                muted: Cell::new(false),
            }));
            let owner = Self {
                api,
                thread,
                callbacks,
            };
            let properties = (api.pw_properties_new_string)(props.as_ptr());
            ensure!(!properties.is_null(), "Invalid PipeWire properties");
            (api.pw_thread_loop_lock)(thread);
            let stream = (api.pw_stream_new_simple)(
                (api.pw_thread_loop_get_loop)(thread),
                c"PlasmaPods".as_ptr(),
                properties,
                &EVENTS,
                callbacks.cast(),
            );
            (*callbacks).stream.set(stream);
            let mut result = -1;
            if !stream.is_null() {
                let format = abi::Format::mono(rate);
                let mut param = &raw const format;
                result =
                    (api.pw_stream_connect)(stream, abi::OUTPUT, u32::MAX, flags, &mut param, 1);
            }
            (api.pw_thread_loop_unlock)(thread);
            ensure!(result >= 0, "PipeWire connection failed");
            Ok((owner, states))
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: stop joins outside the lock. Destroy the stream under the
        // lock before its loop and before releasing the callback allocation.
        unsafe {
            let api = self.api;
            (api.pw_thread_loop_stop)(self.thread);
            let stream = (*self.callbacks).stream.get();
            if !stream.is_null() {
                (api.pw_thread_loop_lock)(self.thread);
                (api.pw_stream_destroy)(stream);
                (api.pw_thread_loop_unlock)(self.thread);
            }
            (api.pw_thread_loop_destroy)(self.thread);
            drop(Box::from_raw(self.callbacks));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BLOCK, Playout};
    use super::*;
    use std::time::Instant;

    #[tokio::test]
    async fn hd_diagnostics_count_a_rebuffer_once_when_speech_resumes() -> Result<()> {
        for request in [2732, 10924] {
            let (_pipe, input) = Input::pipe()?;
            input.requested.store(request, Ordering::Relaxed);
            let mic = crate::microphone::Microphone::default();
            let mut capture = super::super::Capture::new("Test".into(), None, &mic);
            capture.input = Some(input);
            capture.opened();
            let start = capture.reader.0;
            let mut audio = Playout::new(start).with_capture(&capture);
            let count =
                || serde_json::to_value(mic.stats.as_ref()).unwrap()["rebufferings"].clone();
            for ms in [0, 150] {
                let now = start + Duration::from_millis(ms);
                audio.push(&[1; BLOCK], 0, now);
                audio.next(0, now + Duration::from_millis(90)).unwrap();
                after_padding(&audio);
                audio.next(0, now + Duration::from_millis(145)).unwrap();
                assert_eq!(count(), u64::from(ms > 0));
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn hd_diagnostics_include_short_producer_gaps_before_a_rebuffer() -> Result<()> {
        use super::super::{Block, Tag};
        let (_pipe, input) = Input::pipe()?;
        // The simulated reader below takes one millisecond of mono PCM.
        input.requested.store(128, Ordering::Relaxed);
        let mic = crate::microphone::Microphone::default();
        let mut capture = super::super::Capture::new("Test".into(), None, &mic);
        capture.input = Some(input);
        capture.opened();
        let start = capture.reader.0;
        let mut audio = Playout::new(start).with_capture(&capture);
        for _ in 0..13 {
            audio.push(&[1; BLOCK], 0, start);
        }
        let mut waiting = 0;
        let mut padded = 0;
        for ms in 0..95 {
            while let Some(pcm) = audio.next(waiting, start + Duration::from_millis(ms)) {
                waiting += pcm.len() as u64;
                if pcm.last() == Some(&0) {
                    padded += pcm.len() as u64 / 2;
                }
            }
            waiting -= 128;
        }
        let tag = Tag {
            kind: Block::Decoded,
            mute: 0,
        };
        audio.push_decoded(
            (&[1; BLOCK], tag),
            waiting,
            start + Duration::from_millis(95),
        );
        assert!(padded > 0);
        assert_eq!(mic.stats.padded_samples.load(Ordering::Relaxed), padded);
        assert_eq!(mic.stats.rebufferings.load(Ordering::Relaxed), 0);
        Ok(())
    }

    #[tokio::test]
    async fn hd_diagnostics_combine_worker_and_native_padding_across_rebuffering() -> Result<()> {
        use super::super::{Block, Tag};
        use tokio::io::AsyncWriteExt;
        let (mut output, input) = Input::pipe()?;
        input.requested.store(2732, Ordering::Relaxed);
        let mic = crate::microphone::Microphone::default();
        let mut capture = super::super::Capture::new("Test".into(), None, &mic);
        capture.input = Some(input.clone());
        capture.opened();
        let start = capture.reader.0;
        let mut audio = Playout::new(start).with_capture(&capture);
        let padded = Cell::new(Some(0));
        // Initial padding is not a gap in speech.
        let initial = audio.next(0, start).unwrap();
        output.write_all(&initial).await?;
        assert!(input.read(&mut [0; 2732], &padded));
        audio.push(&[1; BLOCK], 0, start);
        let voice = audio.next(0, start + Duration::from_millis(90)).unwrap();
        assert_eq!(mic.stats.padded_samples.load(Ordering::Relaxed), 0);
        output.write_all(&voice).await?;
        assert!(input.read(&mut [0; 2732], &padded));
        // The worker supplies one block. The callback pads only the rest.
        let silence = audio.next(0, start + Duration::from_millis(110)).unwrap();
        assert_eq!(silence.len(), BLOCK);
        output.write_all(&silence).await?;
        assert!(input.read(&mut [0; 2732], &padded));
        // While priming again the worker tops up only the missing bytes.
        let refill = audio.next(0, start + Duration::from_millis(120)).unwrap();
        assert_eq!(refill.len(), 1536);
        output.write_all(&refill).await?;
        assert!(input.read(&mut [0; 1536], &padded));
        let tag = Tag {
            kind: Block::Decoded,
            mute: 0,
        };
        audio.push_decoded((&[1; BLOCK], tag), 0, start + Duration::from_millis(150));
        audio.next(0, start + Duration::from_millis(240)).unwrap();
        assert_eq!(
            mic.stats.padded_samples.load(Ordering::Relaxed),
            886 + 1366 + 768
        );
        assert_eq!(mic.stats.rebufferings.load(Ordering::Relaxed), 1);
        Ok(())
    }

    async fn gap_samples(padding: usize) -> Result<usize> {
        use super::super::{Block, Tag};
        use tokio::io::AsyncWriteExt;

        let (mut output, input) = Input::pipe()?;
        input.requested.store(10922, Ordering::Relaxed);
        let start = Instant::now();
        let mic = crate::microphone::Microphone::default();
        let mut capture = super::super::Capture::new("Test".into(), None, &mic);
        capture.input = Some(input.clone());
        let mut audio = Playout::new(start).with_capture(&capture);
        for _ in 0..13 {
            audio.push(&[1; BLOCK], 0, start);
        }
        while audio.next(0, start).is_some() {}

        output.write_all(&[1; BLOCK]).await?;
        let mut cycle = vec![0; BLOCK + padding];
        assert!(input.read(&mut cycle, &Cell::new(Some(0))));
        let now = start + Duration::from_millis(90);
        for _ in 0..8 {
            let tag = Tag {
                kind: Block::Repeat,
                mute: 0,
            };
            audio.push_decoded((&[2; BLOCK], tag), 0, now);
        }
        audio.push(&[3; BLOCK], 0, now);
        let mut repeated = 0;
        loop {
            let pcm = audio.next(repeated, now).expect("voice after the loss");
            if pcm.last() == Some(&3) {
                break;
            }
            repeated += pcm.len() as u64;
        }
        assert_eq!(
            mic.stats.padded_samples.load(Ordering::Relaxed),
            (padding / 2) as u64
        );
        Ok((padding + repeated as usize) / 2)
    }

    // At 4096/48000 the callback can have already supplied 1883 silent
    // samples when two lost packets are discovered on the next arrival.
    #[tokio::test]
    async fn native_silence_and_aac_repeats_cover_a_gap_once() -> Result<()> {
        for padding in [0, 3766, 8 * BLOCK] {
            let gap = gap_samples(padding).await?;
            assert!(
                gap.abs_diff(3840) <= 2,
                "{gap} samples for a 60 ms gap with {padding} bytes of padding"
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn padding_before_the_first_voice_cannot_fill_a_later_gap() -> Result<()> {
        use super::super::{Block, Tag};
        use tokio::io::AsyncWriteExt;

        let (mut output, input) = Input::pipe()?;
        input.requested.store(2732, Ordering::Relaxed);
        let start = Instant::now();
        let mut audio = Playout::new(start).with_input(Some(input.clone()));
        for ms in [0, 30] {
            for _ in 0..4 {
                audio.push(&[1; BLOCK], 0, start + Duration::from_millis(ms));
            }
        }
        // The third packet is lost. Each graph read pads the initial silence.
        let padded = Cell::new(Some(0));
        for ms in [35, 56, 77] {
            let silence = audio.next(0, start + Duration::from_millis(ms)).unwrap();
            output.write_all(&silence).await?;
            assert!(input.read(&mut [0; 2732], &padded));
        }
        let now = start + Duration::from_millis(90);
        let first = audio.next(0, now).unwrap();
        assert_eq!(first.last(), Some(&1));
        let tag = Tag {
            kind: Block::Repeat,
            mute: 0,
        };
        for _ in 0..4 {
            assert!(audio.push_decoded((&[2; BLOCK], tag), first.len() as u64, now));
        }
        Ok(())
    }

    #[tokio::test]
    async fn large_cycles_leave_a_reserve_for_delayed_packets() -> Result<()> {
        // A late first read can also be small, leaving most of the reserve in the pipe.
        delayed_packets((512, 178, 48_000), 300, 42, true)?;
        // A shorter cycle can leave part of the first refill queued across later bursts.
        delayed_packets((3000, 178, 44_100), 300, 42, false)?;
        // All six startup packets can arrive before the first read.
        delayed_packets((4096, 150, 44_100), 300, 42, false)?;
        // At 44.1 kHz the first request can arrive after voice starts at 90 ms.
        for rate in [44_100, 48_000] {
            for offset in 0..4_096_000u64.div_ceil(rate) {
                delayed_packets((4096, offset, rate), 300, 42, false)?;
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn late_packets_stay_audible_after_thirty_seconds_of_regular_voice() -> Result<()> {
        // Let clock correction settle before introducing the first delay.
        for (rate, frames) in [
            (44_100, 512u64),
            (44_100, 1024),
            (48_000, 512),
            (48_000, 1024),
        ] {
            for offset in 0..(1000 * frames).div_ceil(rate) {
                delayed_packets((frames, offset, rate), 30_000, 55, false)?;
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn standby_reopens_cover_a_late_packet_at_every_graph_offset() -> Result<()> {
        for frames in [512u64, 1024] {
            for offset in 0..frames.div_ceil(48) {
                delayed_packets((frames, offset, 48_000), 300, 42, true)?;
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn standby_voice_reaches_the_last_read_before_the_third_packet() -> Result<()> {
        let (_pipe, input) = Input::pipe()?;
        let (start, mut audio) = playout(&input, true);
        // Packet one can beat the first callback or see its larger request.
        for _ in 0..4 {
            audio.push(&[1; BLOCK], 0, start + Duration::from_millis(29));
        }
        let mut tick = tokio::time::interval(super::super::CADENCE);
        audio.schedule_standby(&mut tick);
        let now = tick.deadline().into_std();
        input.requested.store(1366, Ordering::Relaxed);
        for _ in 0..4 {
            audio.push(&[1; BLOCK], 2, start + Duration::from_millis(59));
        }
        // At 512/48000, missing the read at 85.3 ms puts the first tone
        // at 108 ms in the recording. Schedule the refill by 82.5 ms.
        assert!(audio.next(2, start + Duration::from_millis(75)).is_none());
        assert!(now <= start + Duration::from_micros(82_500));
        // The callback can run immediately after the first write.
        let first = audio.next(2, now).expect("no voice ready");
        assert!(
            first.len() >= 1366,
            "first write only {} bytes",
            first.len()
        );
        let waiting = refill(&mut audio, 2 + first.len() as u64, now, true);
        // Five reads can arrive if the third packet is 42 ms late.
        assert!(waiting >= 5 * 1366, "only {waiting} bytes ready");
        Ok(())
    }

    #[tokio::test]
    async fn first_voice_write_covers_a_read_on_cold_start_and_after_a_stall() -> Result<()> {
        for request in [1366, 2732, 2974] {
            let (_pipe, input) = Input::pipe()?;
            input.requested.store(request, Ordering::Relaxed);
            let start = Instant::now();
            let mut audio = Playout::new(start).with_input(Some(input));
            // The late worker can see the next packet before it sees a
            // tick (120 ms), or prime again on the tick first (240 ms).
            for (ms, blocks) in [(0, 13), (120, 4), (240, 12)] {
                let now = start + Duration::from_millis(ms);
                if ms > 0 {
                    after_padding(&audio);
                }
                if ms == 240 {
                    refill(&mut audio, 0, now, false);
                }
                for _ in 0..blocks {
                    audio.push(&[1; BLOCK], 0, now);
                }
                let first = audio.next(0, now).unwrap();
                assert_eq!(first.last(), Some(&1));
                assert!(
                    (first.len() as u64) >= request,
                    "{ms} ms: {}/{} bytes",
                    first.len(),
                    request
                );
                assert!(first.len() <= rustix::pipe::PIPE_BUF);
                while audio.next(0, now).is_some() {}
            }
        }
        Ok(())
    }

    fn playout(input: &Arc<Input>, reused: bool) -> (Instant, Playout) {
        let mic = crate::microphone::Microphone::default();
        let mut capture = super::super::Capture::new("Test".into(), None, &mic);
        capture.reused = reused;
        capture.input = Some(input.clone());
        capture.opened();
        let start = capture.reader.0;
        (start, Playout::new(start).with_capture(&capture))
    }

    // Every tenth packet after warmup arrives late with its successor.
    fn burst(ms: u64, warmup: u64, delay: u64) -> usize {
        match ms % 300 {
            0 | 30 if ms >= warmup => 0,
            phase if ms >= warmup && phase == delay => 8,
            _ if ms.is_multiple_of(30) => 4,
            _ => 0,
        }
    }

    fn delayed_packets(
        (frames, offset, rate): (u64, u64, u64),
        warmup: u64,
        delay: u64,
        reused: bool,
    ) -> Result<()> {
        use super::super::{Block, Tag};
        let (_pipe, input) = Input::pipe()?;
        let (start, mut audio) = playout(&input, reused);
        let mut waiting = 0;
        let mut cycle = 0;
        for ms in 0..warmup + 1350 {
            let now = start + Duration::from_millis(ms);
            let blocks = burst(ms, warmup, delay);
            for _ in 0..blocks {
                let tag = Tag {
                    kind: Block::Decoded,
                    mute: 0,
                };
                assert!(
                    audio.push_decoded((&[1; BLOCK], tag), waiting, now),
                    "voice dropped at {ms} ms"
                );
            }
            // The producer drains on packet arrival and every 7.5 ms.
            if blocks > 0 || matches!(ms % 15, 0 | 8) {
                waiting = refill(&mut audio, waiting, now, ms >= warmup);
            }
            if ms != offset + cycle * frames * 1000 / rate {
                continue;
            }
            // Convert cumulative graph frames to 64 kHz mono samples.
            let samples = |n| n * frames * 64_000 / rate;
            let request =
                (samples(cycle + 1) - samples(cycle)) * 2 + if cycle == 0 { 80 } else { 0 };
            input.requested.store(request, Ordering::Relaxed);
            if ms >= 90 {
                assert!(
                    waiting >= request,
                    "{frames}/{rate} offset {offset} at {ms} ms: {waiting} of {request} bytes"
                );
            }
            waiting = waiting.saturating_sub(request);
            cycle += 1;
        }
        Ok(())
    }

    fn refill(audio: &mut Playout, mut waiting: u64, now: Instant, started: bool) -> u64 {
        while let Some(pcm) = audio.next(waiting, now) {
            if started {
                assert_eq!(pcm.last(), Some(&1), "silence during continuous voice");
            }
            waiting += pcm.len() as u64;
        }
        waiting
    }

    fn primed(request: u64, start: Instant) -> Result<(Playout, u64)> {
        let (_pipe, input) = Input::pipe()?;
        input.requested.store(request, Ordering::Relaxed);
        let mut audio = Playout::new(start).with_input(Some(input));
        for _ in 0..13 {
            audio.push(&[1; BLOCK], 0, start);
        }
        let waiting = refill(&mut audio, 0, start, false);
        Ok((audio, waiting))
    }

    // The callback just filled the end of a read with silence.
    fn after_padding(audio: &Playout) {
        let input = audio.input.as_ref().unwrap();
        input.padding.store(546, Ordering::Relaxed);
    }

    #[tokio::test(start_paused = true)]
    async fn refilling_a_small_pipe_does_not_wait_for_another_read() -> Result<()> {
        let (mut output, mut input) = Input::pipe()?;
        // Simulate Linux declining to grow a two-page pipe.
        let room = rustix::pipe::fcntl_setpipe_size(&output, 8192)?;
        Arc::get_mut(&mut input).unwrap().capacity = room as u64;
        input.requested.store(1366, Ordering::Relaxed);
        let mut now = Instant::now();
        let mut audio = Playout::new(now).with_input(Some(input.clone()));
        for _ in 0..13 {
            audio.push(&[1; BLOCK], 0, now);
        }
        // The last two bytes of a page keep it occupied.
        let reader = &input.reader;
        assert_eq!(rustix::io::write(&output, &vec![0; room])?, room);
        assert_eq!(rustix::io::read(reader, &mut [0; 4094])?, 4094);
        super::super::drain(&mut output, &mut audio, &mut now).await?;
        rustix::io::read(reader, &mut vec![0; room][..])?;
        super::super::drain(&mut output, &mut audio, &mut now).await?;
        let queued = super::super::queued(&output)?;
        assert!((1366..=room as u64).contains(&queued));
        Ok(())
    }

    #[tokio::test]
    async fn graph_reads_survive_a_late_refill() -> Result<()> {
        // A late packet and a busy worker left the native loop on its own
        // for 72 ms. Include a read immediately after the last write.
        for (request, cycles) in [
            (1488, 7),
            (2974, 4), // 512 and 1024 frames at 44.1 kHz
            (1366, 7),
            (2732, 4), // 512 and 1024 frames at 48 kHz
            (1280, 8),
            (2048, 5), // 10 ms and 16 ms reads
        ] {
            let (_, waiting) = primed(request, Instant::now())?;
            assert!(
                waiting >= cycles * request,
                "{waiting} bytes for {cycles} reads of {request}"
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn a_primed_source_covers_4096_frames_at_44_1_khz() -> Result<()> {
        // The resampler needs 5944 or 5945 mono samples per cycle.
        let (_, waiting) = primed(5944 * 2, Instant::now())?;
        assert!(waiting >= 5945 * 2, "only {} samples queued", waiting / 2);
        Ok(())
    }

    #[tokio::test]
    async fn a_large_read_leaves_time_for_the_next_late_packet() -> Result<()> {
        // At 4096/48000 the next read can be one sample longer.
        let start = Instant::now();
        let (mut audio, waiting) = primed(10922, start)?;
        assert!(waiting >= 10924);
        let waiting = refill(&mut audio, waiting - 10924, start, false);
        // The last packet was 42 ms ago. The next one arrives at 72 ms,
        // before the next 85 ms read. Do not put silence ahead of it.
        assert!(
            audio
                .next(waiting, start + Duration::from_millis(42))
                .is_none()
        );
        let late = start + Duration::from_millis(72);
        audio.push(&[2; BLOCK], waiting, late);
        assert_eq!(audio.next(waiting, late).unwrap().last(), Some(&2));
        // Once the callback has padded a short read, never replay the tail.
        after_padding(&audio);
        let silence = audio.next(0, late + Duration::from_millis(110)).unwrap();
        assert!(silence.iter().all(|&b| b == 0));
        Ok(())
    }

    #[tokio::test]
    async fn priming_after_a_gap_keeps_a_reserve_for_the_next_read() -> Result<()> {
        for request in [10922, 11890, 1366] {
            let start = Instant::now();
            let (mut audio, _) = primed(request, start)?;
            while audio.next(0, start).is_some() {}
            // The pipe is already empty. Newly written silence needs no fade.
            after_padding(&audio);
            let gap = start + Duration::from_millis(101);
            let mut waiting = refill(&mut audio, 0, gap, false);
            if request == 1366 {
                assert!(waiting >= request, "short read during priming");
                waiting = refill(&mut audio, waiting - request, gap, false);
                assert!(waiting >= request, "partial silence was not topped up");
            }
            let now = start + Duration::from_millis(120);
            for _ in 0..10 {
                audio.push(&[1; BLOCK], waiting, now);
            }
            let queued = refill(&mut audio, waiting, now, true);
            assert!(
                queued >= request,
                "{queued} bytes for a {request}-byte read"
            );
            assert!(audio.pending(), "no voice left for the next read");
        }
        Ok(())
    }

    #[tokio::test]
    async fn a_burst_before_the_last_short_read_keeps_voice_for_the_next_cycle() -> Result<()> {
        // A step gives the time and number of blocks. Zero means a read.
        let check = |request, mut waiting, steps: [(u64, usize); 5]| -> Result<()> {
            let start = Instant::now();
            let (mut audio, _) = primed(request, start)?;
            while audio.next(0, start).is_some() {}
            let at = |ms| start + Duration::from_millis(ms);
            assert!(audio.next(waiting, at(101)).is_none());
            for (ms, blocks) in steps {
                for _ in 0..blocks {
                    audio.push(&[1; BLOCK], waiting, at(ms));
                }
                waiting = refill(&mut audio, waiting, at(ms), ms != 150);
                if blocks == 0 {
                    assert!(waiting >= request, "{ms} ms: {waiting} / {request} bytes");
                    waiting -= request;
                }
            }
            Ok(())
        };
        // At 2048/48 kHz and 4096/44.1 kHz, three packets arrive together
        // before the old voice drains. A later packet misses a graph read.
        check(
            5462,
            894,
            [(150, 12), (151, 0), (180, 4), (194, 0), (236, 0)],
        )?;
        // The voice can also have ended exactly on the last read.
        for waiting in [588, 0] {
            check(
                11890,
                waiting,
                [(150, 12), (178, 0), (180, 4), (210, 4), (271, 0)],
            )?;
        }
        Ok(())
    }

    #[tokio::test]
    async fn a_resumed_burst_finishes_the_deferred_fade() -> Result<()> {
        let start = Instant::now();
        let (mut audio, _) = primed(5462, start)?;
        while audio.next(0, start).is_some() {}
        // Just 36 bytes short of the priming target. Keep the full fade.
        let waiting = 1500;
        assert!(
            audio
                .next(waiting, start + Duration::from_millis(101))
                .is_none()
        );
        let now = start + Duration::from_millis(150);
        for _ in 0..12 {
            audio.push(&[2; BLOCK], waiting, now);
        }
        let fade = audio.next(waiting, now).unwrap();
        assert_eq!(&fade[..2], &[1, 1]);
        let tail = 2 * super::super::playout::FADE;
        assert!(fade.len() >= tail);
        assert!(fade[fade.len() - tail..].iter().all(|&b| b == 0));
        let voice = audio.next(waiting + fade.len() as u64, now).unwrap();
        assert_eq!(&voice[..2], &[0, 0]);
        assert_eq!(voice.last(), Some(&2));
        Ok(())
    }

    #[tokio::test]
    async fn a_partial_read_does_not_skip_repriming_after_a_long_gap() -> Result<()> {
        let start = Instant::now();
        let (mut audio, _) = primed(5462, start)?;
        while audio.next(0, start).is_some() {}
        // The last 1,500 bytes are still waiting for the next graph cycle.
        // A single packet at 120 ms must wait for the rest of the reserve.
        assert!(
            audio
                .next(1500, start + Duration::from_millis(101))
                .is_none()
        );
        let now = start + Duration::from_millis(120);
        for _ in 0..4 {
            audio.push(&[2; BLOCK], 1500, now);
        }
        assert!(audio.next(1500, now).is_none());
        after_padding(&audio);
        let priming = audio.next(0, now).unwrap();
        assert!(priming.iter().all(|&b| b == 0), "voice resumed too soon");
        for _ in 0..6 {
            audio.push(&[3; BLOCK], 0, now);
        }
        assert_eq!(audio.next(0, now).unwrap().last(), Some(&2));
        Ok(())
    }

    #[tokio::test]
    async fn muting_after_a_larger_read_fades_the_latest_voice() -> Result<()> {
        use super::super::{Block, Tag};
        let (_pipe, input) = Input::pipe()?;
        let start = Instant::now();
        let mut audio = Playout::new(start).with_input(Some(input.clone()));
        for _ in 0..13 {
            audio.push(&[1; BLOCK], 0, start);
        }
        // The graph switches from 512 to 4096 frames at 48 kHz. A short
        // read is followed by a refill before the next packet arrives.
        input.requested.store(1366, Ordering::Relaxed);
        let queued = refill(&mut audio, 0, start, true);
        input.requested.store(10922, Ordering::Relaxed);
        input
            .padding
            .store(10922 - queued as usize, Ordering::Relaxed);
        let waiting = refill(&mut audio, 0, start + Duration::from_millis(8), true);
        assert!(waiting > 0);
        let now = start + Duration::from_millis(30);
        audio.set_mute(1);
        let tag = Tag {
            kind: Block::Decoded,
            mute: 1,
        };
        assert!(audio.push_decoded((&[2; BLOCK], tag), waiting, now));
        let muted = audio.next(waiting, now).unwrap();
        assert_eq!(&muted[..2], &[1, 1], "lost the tail written after padding");
        assert_eq!(muted.last(), Some(&0));
        Ok(())
    }

    #[tokio::test]
    async fn a_partial_repeat_after_native_padding_starts_from_silence() -> Result<()> {
        use super::super::{Block, Tag};
        let (_pipe, input) = Input::pipe()?;
        let start = Instant::now();
        let mut audio = Playout::new(start).with_input(Some(input.clone()));
        for _ in 0..13 {
            audio.push(&[1; BLOCK], 0, start);
        }
        while audio.next(0, start).is_some() {}
        input.padding.store(200, Ordering::Relaxed);
        let tag = Tag {
            kind: Block::Repeat,
            mute: 0,
        };
        let now = start + Duration::from_millis(80);
        assert!(audio.push_decoded((&[2; BLOCK], tag), 0, now));
        let repeat = audio.next(0, now).unwrap();
        assert_eq!(&repeat[..2], &[0, 0], "old tail after padding");
        assert_eq!(repeat.last(), Some(&2));
        Ok(())
    }

    #[tokio::test]
    async fn a_short_native_read_owns_the_final_fade() -> Result<()> {
        let start = Instant::now();
        let (mut audio, _) = primed(1366, start)?;
        while audio.next(0, start).is_some() {}
        // The callback can take the last 820 bytes and pad the remaining
        // 546 between the producer checking the pipe and writing a fade.
        let end = start + Duration::from_millis(91);
        assert!(audio.next(820, end).is_none(), "second fade queued");
        after_padding(&audio);
        let silence = audio.next(0, end + Duration::from_millis(8)).unwrap();
        assert!(silence.iter().all(|&b| b == 0));
        Ok(())
    }

    #[tokio::test]
    async fn a_short_read_fades_into_padding_and_back_into_voice() -> Result<()> {
        use tokio::io::AsyncWriteExt;
        let (mut output, input) = Input::pipe()?;
        let padded = Cell::new(Some(0));
        let voice = [20; BLOCK];
        output.write_all(&voice).await?;
        let mut cycle = [0; 10922];
        assert!(input.read(&mut cycle, &padded));
        assert_eq!(&cycle[..2], &voice[..2]);
        assert!(cycle[BLOCK..].iter().all(|&b| b == 0));
        assert_eq!(&cycle[BLOCK - 2..BLOCK], &[0, 0], "edge into padding");

        output.write_all(&voice).await?;
        let mut resumed = [0; BLOCK];
        assert!(input.read(&mut resumed, &padded));
        assert_eq!(resumed[..2], [0, 0], "edge after padding");
        assert_eq!(resumed[BLOCK / 2..], voice[BLOCK / 2..]);
        // 5140 amplitude units over the 127 steps in a 2 ms fade.
        for pcm in [&cycle[..], &resumed[..]] {
            for pair in pcm.as_chunks::<2>().0.windows(2) {
                let [a, b] = [pair[0], pair[1]].map(i16::from_le_bytes);
                assert!(a.abs_diff(b) <= 41, "jump from {a} to {b}");
            }
        }
        output.write_all(&voice).await?;
        assert!(input.read(&mut resumed, &padded));
        assert_eq!(resumed, voice);
        Ok(())
    }

    #[tokio::test]
    async fn an_empty_read_fades_the_next_short_buffer() -> Result<()> {
        use tokio::io::AsyncWriteExt;
        let (mut output, input) = Input::pipe()?;
        let padded = Cell::new(Some(0));
        let mut cycle = [0; 64];
        assert!(input.read(&mut cycle, &padded));
        output.write_all(&[20; 64]).await?;
        assert!(input.read(&mut cycle, &padded));
        assert_eq!(cycle[..2], [0, 0]);
        assert_eq!(cycle[62..], [20, 20]);

        cycle.fill(0);
        output.write_all(&[20; 2]).await?;
        assert!(input.read(&mut cycle, &padded));
        // One sample cannot hold a fade, so the silence after it does.
        assert_eq!((&cycle[..2], &cycle[62..]), (&[20; 2][..], &[0; 2][..]));
        Ok(())
    }

    // The pipe can run dry on a read boundary, or leave too few samples to fade.
    #[tokio::test]
    async fn voice_fades_when_little_or_nothing_is_left_for_a_short_read() -> Result<()> {
        let level = 10_000i16;
        // Samples per read, then left for the short one.
        for (size, left) in [(1280, 0), (1280, 1), (1280, 20), (1280, 200), (171, 85)] {
            let (output, input) = Input::pipe()?;
            let edge = Cell::new(Some(0));
            let voice = level.to_le_bytes().repeat(size + left);
            assert_eq!(rustix::io::write(&output, &voice)?, voice.len());
            let mut heard = vec![0; 6 * size];
            for cycle in heard.chunks_mut(2 * size) {
                assert!(input.read(cycle, &edge));
            }
            // A scrap of voice between two silences has no room for a fade.
            assert_eq!(rustix::io::write(&output, &voice[..2 * left])?, 2 * left);
            assert!(input.read(&mut heard[4 * size..], &edge));
            // 10,000 amplitude units over the 127 steps in a 2 ms fade.
            for pair in heard.as_chunks::<2>().0.windows(2) {
                let [a, b] = [pair[0], pair[1]].map(i16::from_le_bytes);
                assert!(a.abs_diff(b) <= 79, "{left}/{size}: jump from {a} to {b}");
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn only_the_callback_fades_voice_that_ended_on_a_read_boundary() -> Result<()> {
        let start = Instant::now();
        // Before and after the buffer starts priming again.
        for ms in [91, 101] {
            let (mut audio, _) = primed(2560, start)?;
            while audio.next(0, start).is_some() {}
            // The callback can pad and fade at any moment. Do not race it.
            let now = start + Duration::from_millis(ms);
            assert!(audio.next(0, now).is_none(), "{ms} ms");
            after_padding(&audio);
            let silence = audio.next(0, now).unwrap();
            assert!(silence.iter().all(|&b| b == 0), "{ms} ms");
        }
        Ok(())
    }

    #[tokio::test]
    async fn padding_before_the_queued_voice_does_not_cancel_its_fade() -> Result<()> {
        let start = Instant::now();
        let (mut audio, _) = primed(1366, start)?;
        while audio.next(0, start).is_some() {}
        // The callback padded a read just before the worker wrote this voice.
        after_padding(&audio);
        let silence = audio.next(2496, start + Duration::from_millis(91));
        assert_eq!(silence.unwrap()[..2], [1, 1]);
        Ok(())
    }

    #[tokio::test]
    async fn a_mute_undone_between_packets_joins_the_restarted_decoder() -> Result<()> {
        use super::super::{Block, Tag};
        let start = Instant::now();
        let (mut audio, _) = primed(10922, start)?;
        while audio.next(0, start).is_some() {}
        audio.set_mute(1);
        audio.set_mute(2);
        let tag = Tag {
            kind: Block::Decoded,
            mute: 2,
        };
        // The decoder starts again from silence after a mute change.
        assert!(audio.push_decoded((&[0; BLOCK], tag), 0, start));
        assert_eq!(audio.next(0, start).unwrap()[..2], [1, 1]);
        Ok(())
    }

    #[tokio::test]
    async fn a_shorter_read_during_a_gap_still_fades_the_last_voice() -> Result<()> {
        let start = Instant::now();
        // Priming can need just one more sample to reach its target.
        for waiting in [900, 1532, 1534] {
            let (mut audio, _) = primed(5462, start)?;
            while audio.next(0, start).is_some() {}
            // The callback would fade a short read, but the next one is not short.
            let gap = start + Duration::from_millis(101);
            assert!(audio.next(waiting, gap).is_none());
            let input = audio.input.as_ref().unwrap();
            input.requested.store(342, Ordering::Relaxed);
            let silence = audio.next(waiting, gap).unwrap();
            assert_eq!(silence[..2], [1, 1], "{waiting} bytes left");
            assert!(silence.len() >= 2 * super::super::playout::FADE);
            assert_eq!(silence.last(), Some(&0));
        }
        Ok(())
    }
}
