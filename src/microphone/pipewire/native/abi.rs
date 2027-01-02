//! PipeWire 0.3 ABI. Only fields through pw_buffer.requested (0.3.49) are
//! accessed. See pipewire/{stream,thread-loop}.h and spa/buffer/buffer.h.
use anyhow::{Context, Result, ensure};
use libloading::Library;
use std::{
    ffi::{c_char, c_int, c_void},
    ptr,
    sync::OnceLock,
};

pub(super) type Handle = *mut c_void;
pub(super) type Text = *const c_char;

// Keep the library resident. Streams can overlap and PipeWire also loads
// plugins whose callbacks must never outlive the symbols.
macro_rules! api {
    ($($name:ident: $signature:ty),+ $(,)?) => {
        pub(super) struct Api {
            $(pub(super) $name: $signature,)+
            _library: Library,
        }

        impl Api {
            fn load() -> Result<Self> {
                // SAFETY: use the system PipeWire soname and its public C
                // signatures below. Check the version before creating a stream.
                unsafe {
                    let library = Library::new("libpipewire-0.3.so.0")?;
                    let api = Self {
                        $($name: *library.get(stringify!($name).as_bytes())?,)+
                        _library: library,
                    };
                    ensure!((api.pw_check_library_version)(0, 3, 75));
                    Ok(api)
                }
            }
        }
    };
}

api! {
    pw_check_library_version: unsafe extern "C" fn(c_int, c_int, c_int) -> bool,
    pw_init: unsafe extern "C" fn(*mut c_int, *mut *mut *mut c_char),
    pw_thread_loop_new: unsafe extern "C" fn(Text, *const c_void) -> Handle,
    pw_thread_loop_get_loop: unsafe extern "C" fn(Handle) -> Handle,
    pw_thread_loop_start: unsafe extern "C" fn(Handle) -> c_int,
    pw_thread_loop_lock: unsafe extern "C" fn(Handle),
    pw_thread_loop_unlock: unsafe extern "C" fn(Handle),
    pw_thread_loop_stop: unsafe extern "C" fn(Handle),
    pw_thread_loop_destroy: unsafe extern "C" fn(Handle),
    pw_properties_new_string: unsafe extern "C" fn(Text) -> Handle,
    pw_stream_new_simple: unsafe extern "C" fn(Handle, Text, Handle, *const Events, Handle) -> Handle,
    pw_stream_connect: unsafe extern "C" fn(Handle, u32, u32, u32, *mut *const Format, u32) -> c_int,
    pw_stream_dequeue_buffer: unsafe extern "C" fn(Handle) -> *mut Buffer,
    pw_stream_queue_buffer: unsafe extern "C" fn(Handle, *mut Buffer) -> c_int,
    pw_stream_update_properties: unsafe extern "C" fn(Handle, *const Dict) -> c_int,
    pw_stream_update_params: unsafe extern "C" fn(Handle, *mut *const Props, u32) -> c_int,
    pw_stream_set_param: unsafe extern "C" fn(Handle, u32, *const Props) -> c_int,
    pw_stream_flush: unsafe extern "C" fn(Handle, bool) -> c_int,
    pw_stream_destroy: unsafe extern "C" fn(Handle),
}

pub(super) fn api() -> Result<&'static Api> {
    static API: OnceLock<Api> = OnceLock::new();
    if let Some(api) = API.get() {
        return Ok(api);
    }
    // A later request can retry after the runtime library is installed.
    let api = Api::load().context("PipeWire library unavailable")?;
    Ok(API.get_or_init(|| {
        // SAFETY: initialize once per process, with no command-line arguments.
        unsafe { (api.pw_init)(ptr::null_mut(), ptr::null_mut()) };
        api
    }))
}

pub(super) const OUTPUT: u32 = 1;
pub(super) const MAP_BUFFERS: u32 = 1 << 2;
pub(super) const AUTOCONNECT: u32 = 1;
pub(super) const DONT_RECONNECT: u32 = 1 << 7;

// spa/utils/dict.h
#[repr(C)]
pub(super) struct Dict {
    pub flags: u32,
    pub n_items: u32,
    pub items: *const Item,
}

#[repr(C)]
pub(super) struct Item {
    pub key: Text,
    pub value: Text,
}

// The unused function pointers are always null.
type Unused = Option<unsafe extern "C" fn()>;
#[repr(C)]
pub(super) struct Events {
    pub version: u32,
    pub destroy: Unused,
    pub state_changed: unsafe extern "C" fn(Handle, c_int, c_int, Text),
    pub control_info: unsafe extern "C" fn(Handle, u32, *const Control),
    pub io_param_add_remove: [Unused; 4],
    pub process: unsafe extern "C" fn(Handle),
    pub drained_command_trigger: [Unused; 3],
}

// SPA_PROP_mute
pub(super) const MUTE: u32 = 0x10004;
// SPA_PARAM_Props
pub(super) const PROPS: u32 = 2;

/// A Props object with one field, laid out like `Format`.
#[repr(C, align(8))]
pub(super) struct Props {
    object: [u32; 4],
    field: [u32; 6],
}

impl Props {
    // Empty SPA_PROP_params struct. The final two words are outside the pod.
    pub(super) fn refresh() -> Self {
        const PARAMS: u32 = 0x80001;
        const STRUCT: u32 = 14;
        Self {
            object: [24, 15, 0x40002, PROPS],
            field: [PARAMS, 0, 0, STRUCT, 0, 0],
        }
    }

    pub(super) fn mute(muted: bool) -> Self {
        const BOOL: u32 = 2;
        Self {
            // SPA_TYPE_Object, SPA_TYPE_OBJECT_Props
            object: [size_of::<Self>() as u32 - 8, 15, 0x40002, PROPS],
            field: [MUTE, 0, 4, BOOL, muted.into(), 0],
        }
    }
}

#[repr(C)]
pub(super) struct Control {
    name: Text,
    flags: u32,
    default_min_max: [f32; 3],
    pub values: *const f32,
    pub n_values: u32,
    max_values: u32,
}

#[repr(C)]
pub(super) struct Buffer {
    pub buffer: *mut SpaBuffer,
    user_data: Handle,
    pub size: u64,
    pub requested: u64,
}

#[repr(C)]
pub(super) struct SpaBuffer {
    n_metas: u32,
    pub n_datas: u32,
    metas: Handle,
    pub datas: *mut Data,
}

#[repr(C)]
pub(super) struct Data {
    kind: u32,
    flags: u32,
    fd: i64,
    map_offset: u32,
    pub max_size: u32,
    pub data: *mut u8,
    pub chunk: *mut Chunk,
}

#[repr(C)]
pub(super) struct Chunk {
    pub offset: u32,
    pub size: u32,
    pub stride: i32,
    pub flags: i32,
}

// spa_format_audio_raw_build for one S16_LE channel. Each scalar property
// is a key, flags, a four-byte pod, its value and padding to eight bytes.
#[repr(C, align(8))]
pub(super) struct Format {
    object: [u32; 4],
    fields: [[u32; 6]; 5],
    position: [u32; 8],
}

impl Format {
    pub(super) fn mono(rate: u32) -> Self {
        const ID: u32 = 3;
        const INT: u32 = 4;
        const AUDIO: u32 = 0x10000;
        const S16_LE: u32 = 0x103;
        Self {
            // SPA_TYPE_Object, SPA_TYPE_OBJECT_Format, SPA_PARAM_EnumFormat
            object: [size_of::<Self>() as u32 - 8, 15, 0x40003, 3],
            fields: [
                [1, 0, 4, ID, 1, 0], // mediaType audio
                [2, 0, 4, ID, 1, 0], // mediaSubtype raw
                [AUDIO + 1, 0, 4, ID, S16_LE, 0],
                [AUDIO + 3, 0, 4, INT, rate, 0],
                [AUDIO + 4, 0, 4, INT, 1, 0],
            ],
            // SPA_TYPE_Array with one SPA_AUDIO_CHANNEL_MONO
            position: [AUDIO + 5, 0, 12, 13, 4, ID, 2, 0],
        }
    }
}
