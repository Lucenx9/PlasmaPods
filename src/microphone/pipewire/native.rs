//! A PipeWire loop per stream. Without RT_PROCESS, PipeWire serializes
//! state and buffer callbacks on this loop. No decoder or async work runs there.
mod abi;

use abi::{Api, Handle};
use anyhow::{Context, Result, ensure};
use std::{
    cell::Cell,
    ffi::CString,
    fs::File,
    ptr,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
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
    opened: AtomicU64,
    requested: AtomicU64,
}

impl Input {
    pub fn pipe() -> Result<(pipe::Sender, Arc<Self>)> {
        let (output, reader) = pipe::pipe()?;
        // A 4096-frame cycle at 48 kHz takes about 11 KiB. Leave room for
        // partial pages too. Linux can deny growth under per-user limits.
        const ROOM: usize = 32 * 1024;
        if rustix::pipe::fcntl_getpipe_size(&output)? < ROOM {
            let _ = rustix::pipe::fcntl_setpipe_size(&output, ROOM);
        }
        let input = Self {
            reader: reader.into_nonblocking_fd()?.into(),
            opened: AtomicU64::new(0),
            requested: AtomicU64::new(0),
        };
        Ok((output, Arc::new(input)))
    }

    pub fn requested(&self) -> u64 {
        self.requested.load(Ordering::Relaxed)
    }

    // One acknowledgement per recording, after the previous pipe data
    // has been discarded. A rapid pause and reopen can outrun the worker.
    pub fn opened(&self) {
        self.opened.fetch_add(1, Ordering::Release);
    }
}

struct Callbacks {
    api: &'static Api,
    stream: Cell<Handle>,
    states: Cell<Option<mpsc::Sender<State>>>,
    recording: Cell<u64>,
    input: Option<Arc<Input>>,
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
        match rustix::io::read(&input.reader, pcm) {
            Ok(_) | Err(rustix::io::Errno::AGAIN | rustix::io::Errno::INTR) => true,
            Err(_) => false,
        }
    }
}

const EVENTS: abi::Events = abi::Events {
    version: 0,
    destroy: None,
    state_changed,
    control_io_param_add_remove: [None; 5],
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
            callbacks
                .recording
                .set(callbacks.recording.get().wrapping_add(1));
            callbacks.notify(State::Paused);
        }
        (PAUSED, STREAMING) => callbacks.notify(State::Streaming),
        _ => callbacks.notify(State::Failed),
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

// SAFETY: only the loop accesses callbacks while running. The sole owner
// may stop and join that loop on any thread before reclaiming its objects.
unsafe impl Send for Stream {}

impl Stream {
    pub async fn open(props: String, input: Option<Arc<Input>>) -> Result<(Self, States)> {
        // PipeWire applies these after the application properties. Refuse
        // overrides instead of changing the environment of the whole daemon.
        for key in ["PIPEWIRE_NODE", "PIPEWIRE_PROPS", "PIPEWIRE_AUTOCONNECT"] {
            ensure!(std::env::var_os(key).is_none(), "PipeWire routing override");
        }
        #[cfg(test)]
        ensure!(std::env::var("PLASMAPODS_MIC_LAB")? == std::env::var("PIPEWIRE_RUNTIME_DIR")?);
        timeout(Duration::from_secs(3), async {
            let (owner, mut states) =
                tokio::task::spawn_blocking(move || Self::connect(CString::new(props)?, input))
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

    fn connect(props: CString, input: Option<Arc<Input>>) -> Result<(Self, States)> {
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
                input,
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

    fn primed(request: u64, start: Instant) -> Result<(Playout, u64)> {
        let (_pipe, input) = Input::pipe()?;
        input.requested.store(request, Ordering::Relaxed);
        let mut audio = Playout::new(start).with_input(Some(input));
        for _ in 0..13 {
            audio.push(&[1; BLOCK], 0, start);
        }
        let mut waiting = 0;
        while let Some(pcm) = audio.next(waiting, start) {
            waiting += pcm.len() as u64;
        }
        Ok((audio, waiting))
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
        let (mut audio, mut waiting) = primed(10922, start)?;
        assert!(waiting >= 10924);
        waiting -= 10924;
        while let Some(pcm) = audio.next(waiting, start) {
            waiting += pcm.len() as u64;
        }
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
        let silence = audio.next(0, late + Duration::from_millis(110)).unwrap();
        assert!(silence.iter().all(|&b| b == 0));
        Ok(())
    }
}
