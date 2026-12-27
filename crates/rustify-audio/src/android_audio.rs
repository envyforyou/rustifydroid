//! OpenSL ES audio output backend for Android 6.0 (API 23) through the newest Android versions.
//! Avoids linking `libaaudio.so`, which does not exist before Android 8.0 (API 26).

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const CHANNELS: u16 = 2;
/// Buffer size per queued chunk (~23 ms at 44.1 kHz, ~21 ms at 48 kHz).
const FRAMES_PER_BUF: usize = 1024;
/// Four buffers give ~85-93 ms of slack against scheduler jitter on older Android devices.
const BUF_COUNT: usize = 4;

type SLresult = u32;
type SLuint32 = u32;
type SLint32 = i32;
type SLuint16 = u16;
type SLint16 = i16;
type SLboolean = u32;
type SLmillisecond = u32;
type SLchar = u8;

const SL_BOOLEAN_FALSE: SLboolean = 0;
const SL_BOOLEAN_TRUE: SLboolean = 1;
const SL_RESULT_SUCCESS: SLresult = 0;

const SL_DATALOCATOR_OUTPUTMIX: SLuint32 = 0x0000_0004;
const SL_DATALOCATOR_ANDROIDSIMPLEBUFFERQUEUE: SLuint32 = 0x8000_07BD;
const SL_DATAFORMAT_PCM: SLuint32 = 0x0000_0002;
const SL_ANDROID_DATAFORMAT_PCM_EX: SLuint32 = 0x0000_0004;
const SL_ANDROID_PCM_REPRESENTATION_FLOAT: SLuint32 = 0x0000_0003;
const SL_PCMSAMPLEFORMAT_FIXED_16: SLuint32 = 0x0010;
const SL_BYTEORDER_LITTLEENDIAN: SLuint32 = 0x0000_0002;
const SL_SPEAKER_FRONT_LEFT: SLuint32 = 0x0000_0001;
const SL_SPEAKER_FRONT_RIGHT: SLuint32 = 0x0000_0002;
const SL_PLAYSTATE_STOPPED: SLuint32 = 0x0000_0001;
const SL_PLAYSTATE_PLAYING: SLuint32 = 0x0000_0003;

#[repr(C)]
struct SLInterfaceID_ {
    time_low: u32,
    time_mid: u16,
    time_hi_and_version: u16,
    clock_seq: u16,
    node: [u8; 6],
}
type SLInterfaceID = *const SLInterfaceID_;

#[repr(C)]
struct SLObjectItf_ {
    realize: unsafe extern "C" fn(SLObjectItf, SLboolean) -> SLresult,
    resume: unsafe extern "C" fn(SLObjectItf, SLboolean) -> SLresult,
    get_state: unsafe extern "C" fn(SLObjectItf, *mut SLuint32) -> SLresult,
    get_interface: unsafe extern "C" fn(SLObjectItf, SLInterfaceID, *mut c_void) -> SLresult,
    register_callback: *const c_void,
    abort_async_operation: unsafe extern "C" fn(SLObjectItf),
    destroy: unsafe extern "C" fn(SLObjectItf),
    set_priority: unsafe extern "C" fn(SLObjectItf, SLint32, SLboolean) -> SLresult,
    get_priority: unsafe extern "C" fn(SLObjectItf, *mut SLint32, *mut SLboolean) -> SLresult,
    set_loss_of_control_interfaces:
        unsafe extern "C" fn(SLObjectItf, SLint16, *mut SLInterfaceID, SLboolean) -> SLresult,
}
type SLObjectItf = *const *const SLObjectItf_;

#[repr(C)]
struct SLEngineItf_ {
    create_led_device: *const c_void,
    create_vibra_device: *const c_void,
    create_audio_player: unsafe extern "C" fn(
        SLEngineItf,
        *mut SLObjectItf,
        *mut SLDataSource,
        *mut SLDataSink,
        SLuint32,
        *const SLInterfaceID,
        *const SLboolean,
    ) -> SLresult,
    create_audio_recorder: *const c_void,
    create_midi_player: *const c_void,
    create_listener: *const c_void,
    create_3d_group: *const c_void,
    create_output_mix: unsafe extern "C" fn(
        SLEngineItf,
        *mut SLObjectItf,
        SLuint32,
        *const SLInterfaceID,
        *const SLboolean,
    ) -> SLresult,
    create_metadata_extractor: *const c_void,
    create_extension_object: *const c_void,
    query_num_supported_interfaces: *const c_void,
    query_supported_interfaces: *const c_void,
    query_num_supported_extensions: *const c_void,
    query_supported_extension: *const c_void,
    is_extension_supported:
        unsafe extern "C" fn(SLEngineItf, *const SLchar, *mut SLboolean) -> SLresult,
}
type SLEngineItf = *const *const SLEngineItf_;

#[repr(C)]
struct SLPlayItf_ {
    set_play_state: unsafe extern "C" fn(SLPlayItf, SLuint32) -> SLresult,
    get_play_state: unsafe extern "C" fn(SLPlayItf, *mut SLuint32) -> SLresult,
    get_duration: unsafe extern "C" fn(SLPlayItf, *mut SLmillisecond) -> SLresult,
    get_position: unsafe extern "C" fn(SLPlayItf, *mut SLmillisecond) -> SLresult,
    register_callback: *const c_void,
    set_callback_events_mask: unsafe extern "C" fn(SLPlayItf, SLuint32) -> SLresult,
    get_callback_events_mask: unsafe extern "C" fn(SLPlayItf, *mut SLuint32) -> SLresult,
    set_marker_position: unsafe extern "C" fn(SLPlayItf, SLmillisecond) -> SLresult,
    clear_marker_position: unsafe extern "C" fn(SLPlayItf) -> SLresult,
    get_marker_position: unsafe extern "C" fn(SLPlayItf, *mut SLmillisecond) -> SLresult,
    set_position_update_period: unsafe extern "C" fn(SLPlayItf, SLmillisecond) -> SLresult,
    get_position_update_period: unsafe extern "C" fn(SLPlayItf, *mut SLmillisecond) -> SLresult,
}
type SLPlayItf = *const *const SLPlayItf_;

type BufferQueueCallback = unsafe extern "C" fn(SLAndroidSimpleBufferQueueItf, *mut c_void);

#[repr(C)]
struct SLAndroidSimpleBufferQueueItf_ {
    enqueue:
        unsafe extern "C" fn(SLAndroidSimpleBufferQueueItf, *const c_void, SLuint32) -> SLresult,
    clear: unsafe extern "C" fn(SLAndroidSimpleBufferQueueItf) -> SLresult,
    get_state: *const c_void,
    register_callback: unsafe extern "C" fn(
        SLAndroidSimpleBufferQueueItf,
        BufferQueueCallback,
        *mut c_void,
    ) -> SLresult,
}
type SLAndroidSimpleBufferQueueItf = *const *const SLAndroidSimpleBufferQueueItf_;

#[repr(C)]
struct SLDataLocator_AndroidSimpleBufferQueue {
    locator_type: SLuint32,
    num_buffers: SLuint32,
}

#[repr(C)]
struct SLDataLocator_OutputMix {
    locator_type: SLuint32,
    output_mix: SLObjectItf,
}

#[repr(C)]
struct SLDataFormat_PCM {
    format_type: SLuint32,
    num_channels: SLuint32,
    samples_per_sec: SLuint32,
    bits_per_sample: SLuint32,
    container_size: SLuint32,
    channel_mask: SLuint32,
    endianness: SLuint32,
}

#[repr(C)]
struct SLAndroidDataFormat_PCM_EX {
    format_type: SLuint32,
    num_channels: SLuint32,
    sample_rate: SLuint32,
    bits_per_sample: SLuint32,
    container_size: SLuint32,
    channel_mask: SLuint32,
    endianness: SLuint32,
    representation: SLuint32,
}

#[repr(C)]
struct SLDataSource {
    locator: *mut c_void,
    format: *mut c_void,
}

#[repr(C)]
struct SLDataSink {
    locator: *mut c_void,
    format: *mut c_void,
}

#[link(name = "OpenSLES")]
extern "C" {
    static SL_IID_ENGINE: SLInterfaceID;
    static SL_IID_ANDROIDSIMPLEBUFFERQUEUE: SLInterfaceID;
    static SL_IID_PLAY: SLInterfaceID;

    fn slCreateEngine(
        engine: *mut SLObjectItf,
        num_options: SLuint32,
        engine_options: *const c_void,
        num_interfaces: SLuint32,
        interface_ids: *const SLInterfaceID,
        interface_required: *const SLboolean,
    ) -> SLresult;
}

enum BufferFormat {
    Float(Vec<Vec<f32>>),
    Pcm16 {
        scratch: Vec<f32>,
        bufs: Vec<Vec<i16>>,
    },
}

struct CallbackState {
    fill: Box<dyn FnMut(&mut [f32], Option<Duration>) + Send + 'static>,
    buffers: BufferFormat,
    next: usize,
    delay: Duration,
    lost: Arc<AtomicBool>,
}

/// Active OpenSL ES output stream. Dropping stops playback and destroys all OpenSL ES objects
/// before freeing the callback state pointed to by the buffer queue.
pub struct Stream {
    engine_obj: SLObjectItf,
    mix_obj: SLObjectItf,
    player_obj: SLObjectItf,
    play_itf: SLPlayItf,
    queue_itf: SLAndroidSimpleBufferQueueItf,
    state: *mut CallbackState,
}

// SAFETY: OpenSL ES object handles are only accessed by `play` during construction and `Drop`
// on whichever thread drops `Stream`. The audio thread only reads/writes `CallbackState` after
// playback stops cleanly inside `Drop`.
unsafe impl Send for Stream {}

unsafe extern "C" fn on_buffer(caller: SLAndroidSimpleBufferQueueItf, context: *mut c_void) {
    if context.is_null() {
        return;
    }
    // SAFETY: `context` points to a heap-allocated `CallbackState` kept alive until after
    // `player_obj->Destroy` returns in `Stream::drop`. OpenSL ES serializes queue callbacks.
    let st = &mut *(context as *mut CallbackState);
    let idx = st.next;
    st.next = (idx + 1) % BUF_COUNT;
    let res = match &mut st.buffers {
        BufferFormat::Float(bufs) => {
            let buf = &mut bufs[idx];
            (st.fill)(buf, Some(st.delay));
            ((**caller).enqueue)(caller, buf.as_ptr().cast(), (buf.len() * 4) as SLuint32)
        }
        BufferFormat::Pcm16 { scratch, bufs } => {
            (st.fill)(scratch, Some(st.delay));
            let out = &mut bufs[idx];
            for (dst, &src) in out.iter_mut().zip(scratch.iter()) {
                let s = (src.clamp(-1.0, 1.0) * 32767.0).round();
                *dst = s as i16;
            }
            ((**caller).enqueue)(caller, out.as_ptr().cast(), (out.len() * 2) as SLuint32)
        }
    };
    if res != SL_RESULT_SUCCESS {
        st.lost.store(true, Ordering::Relaxed);
    }
}

pub fn pick_rate(rate: u32) -> u32 {
    if rate >= 46_000 {
        48_000
    } else {
        44_100
    }
}

pub fn play(
    rate: u32,
    lost: Arc<AtomicBool>,
    fill: impl FnMut(&mut [f32], Option<Duration>) + Send + 'static,
) -> Result<Stream, String> {
    let sample_rate = pick_rate(rate);
    let samples_per_buf = FRAMES_PER_BUF * CHANNELS as usize;
    let delay =
        Duration::from_secs_f64((FRAMES_PER_BUF * (BUF_COUNT - 1)) as f64 / sample_rate as f64);

    unsafe {
        let mut engine_obj: SLObjectItf = ptr::null();
        let res = slCreateEngine(&mut engine_obj, 0, ptr::null(), 0, ptr::null(), ptr::null());
        if res != SL_RESULT_SUCCESS || engine_obj.is_null() {
            return Err(format!("slCreateEngine failed: {res}"));
        }
        let fail = |msg: String,
                    engine_obj: SLObjectItf,
                    mix_obj: SLObjectItf,
                    player_obj: SLObjectItf|
         -> Result<Stream, String> {
            if !player_obj.is_null() {
                ((**player_obj).destroy)(player_obj);
            }
            if !mix_obj.is_null() {
                ((**mix_obj).destroy)(mix_obj);
            }
            if !engine_obj.is_null() {
                ((**engine_obj).destroy)(engine_obj);
            }
            Err(msg)
        };
        let res = ((**engine_obj).realize)(engine_obj, SL_BOOLEAN_FALSE);
        if res != SL_RESULT_SUCCESS {
            return fail(
                format!("engine realize failed: {res}"),
                engine_obj,
                ptr::null(),
                ptr::null(),
            );
        }
        let mut engine_itf: SLEngineItf = ptr::null();
        let res = ((**engine_obj).get_interface)(
            engine_obj,
            SL_IID_ENGINE,
            (&mut engine_itf as *mut SLEngineItf).cast(),
        );
        if res != SL_RESULT_SUCCESS || engine_itf.is_null() {
            return fail(
                format!("engine get_interface failed: {res}"),
                engine_obj,
                ptr::null(),
                ptr::null(),
            );
        }
        let mut mix_obj: SLObjectItf = ptr::null();
        let res = ((**engine_itf).create_output_mix)(
            engine_itf,
            &mut mix_obj,
            0,
            ptr::null(),
            ptr::null(),
        );
        if res != SL_RESULT_SUCCESS || mix_obj.is_null() {
            return fail(
                format!("create_output_mix failed: {res}"),
                engine_obj,
                ptr::null(),
                ptr::null(),
            );
        }
        let res = ((**mix_obj).realize)(mix_obj, SL_BOOLEAN_FALSE);
        if res != SL_RESULT_SUCCESS {
            return fail(
                format!("output mix realize failed: {res}"),
                engine_obj,
                mix_obj,
                ptr::null(),
            );
        }

        let mut loc_bq = SLDataLocator_AndroidSimpleBufferQueue {
            locator_type: SL_DATALOCATOR_ANDROIDSIMPLEBUFFERQUEUE,
            num_buffers: BUF_COUNT as SLuint32,
        };
        let mut loc_sink = SLDataLocator_OutputMix {
            locator_type: SL_DATALOCATOR_OUTPUTMIX,
            output_mix: mix_obj,
        };
        let mut sink = SLDataSink {
            locator: (&mut loc_sink as *mut SLDataLocator_OutputMix).cast(),
            format: ptr::null_mut(),
        };
        let ids = [SL_IID_ANDROIDSIMPLEBUFFERQUEUE];
        let req = [SL_BOOLEAN_TRUE];

        // Prefer 32-bit float PCM (API 21+); fall back to 16-bit signed PCM on older/quirky HALs.
        let mut fmt_float = SLAndroidDataFormat_PCM_EX {
            format_type: SL_ANDROID_DATAFORMAT_PCM_EX,
            num_channels: CHANNELS as SLuint32,
            sample_rate: sample_rate * 1000,
            bits_per_sample: 32,
            container_size: 32,
            channel_mask: SL_SPEAKER_FRONT_LEFT | SL_SPEAKER_FRONT_RIGHT,
            endianness: SL_BYTEORDER_LITTLEENDIAN,
            representation: SL_ANDROID_PCM_REPRESENTATION_FLOAT,
        };
        let mut src_float = SLDataSource {
            locator: (&mut loc_bq as *mut SLDataLocator_AndroidSimpleBufferQueue).cast(),
            format: (&mut fmt_float as *mut SLAndroidDataFormat_PCM_EX).cast(),
        };
        let mut player_obj: SLObjectItf = ptr::null();
        let use_float = ((**engine_itf).create_audio_player)(
            engine_itf,
            &mut player_obj,
            &mut src_float,
            &mut sink,
            1,
            ids.as_ptr(),
            req.as_ptr(),
        ) == SL_RESULT_SUCCESS
            && !player_obj.is_null();

        if !use_float {
            let mut fmt_i16 = SLDataFormat_PCM {
                format_type: SL_DATAFORMAT_PCM,
                num_channels: CHANNELS as SLuint32,
                samples_per_sec: sample_rate * 1000,
                bits_per_sample: SL_PCMSAMPLEFORMAT_FIXED_16,
                container_size: SL_PCMSAMPLEFORMAT_FIXED_16,
                channel_mask: SL_SPEAKER_FRONT_LEFT | SL_SPEAKER_FRONT_RIGHT,
                endianness: SL_BYTEORDER_LITTLEENDIAN,
            };
            let mut src_i16 = SLDataSource {
                locator: (&mut loc_bq as *mut SLDataLocator_AndroidSimpleBufferQueue).cast(),
                format: (&mut fmt_i16 as *mut SLDataFormat_PCM).cast(),
            };
            let res = ((**engine_itf).create_audio_player)(
                engine_itf,
                &mut player_obj,
                &mut src_i16,
                &mut sink,
                1,
                ids.as_ptr(),
                req.as_ptr(),
            );
            if res != SL_RESULT_SUCCESS || player_obj.is_null() {
                return fail(
                    format!("create_audio_player failed: {res}"),
                    engine_obj,
                    mix_obj,
                    ptr::null(),
                );
            }
        }

        let res = ((**player_obj).realize)(player_obj, SL_BOOLEAN_FALSE);
        if res != SL_RESULT_SUCCESS {
            return fail(
                format!("player realize failed: {res}"),
                engine_obj,
                mix_obj,
                player_obj,
            );
        }
        let mut play_itf: SLPlayItf = ptr::null();
        let res = ((**player_obj).get_interface)(
            player_obj,
            SL_IID_PLAY,
            (&mut play_itf as *mut SLPlayItf).cast(),
        );
        if res != SL_RESULT_SUCCESS || play_itf.is_null() {
            return fail(
                format!("get SL_IID_PLAY failed: {res}"),
                engine_obj,
                mix_obj,
                player_obj,
            );
        }
        let mut queue_itf: SLAndroidSimpleBufferQueueItf = ptr::null();
        let res = ((**player_obj).get_interface)(
            player_obj,
            SL_IID_ANDROIDSIMPLEBUFFERQUEUE,
            (&mut queue_itf as *mut SLAndroidSimpleBufferQueueItf).cast(),
        );
        if res != SL_RESULT_SUCCESS || queue_itf.is_null() {
            return fail(
                format!("get SL_IID_ANDROIDSIMPLEBUFFERQUEUE failed: {res}"),
                engine_obj,
                mix_obj,
                player_obj,
            );
        }

        let buffers = if use_float {
            BufferFormat::Float(
                (0..BUF_COUNT)
                    .map(|_| vec![0.0f32; samples_per_buf])
                    .collect(),
            )
        } else {
            BufferFormat::Pcm16 {
                scratch: vec![0.0f32; samples_per_buf],
                bufs: (0..BUF_COUNT)
                    .map(|_| vec![0i16; samples_per_buf])
                    .collect(),
            }
        };
        let state = Box::into_raw(Box::new(CallbackState {
            fill: Box::new(fill),
            buffers,
            next: 0,
            delay,
            lost,
        }));

        let res = ((**queue_itf).register_callback)(queue_itf, on_buffer, state.cast());
        if res != SL_RESULT_SUCCESS {
            drop(Box::from_raw(state));
            return fail(
                format!("register_callback failed: {res}"),
                engine_obj,
                mix_obj,
                player_obj,
            );
        }

        // Prime the buffer queue before starting playback so the first frame plays without a glitch.
        for _ in 0..BUF_COUNT {
            on_buffer(queue_itf, state.cast());
        }
        let res = ((**play_itf).set_play_state)(play_itf, SL_PLAYSTATE_PLAYING);
        if res != SL_RESULT_SUCCESS {
            let _ = ((**queue_itf).clear)(queue_itf);
            ((**player_obj).destroy)(player_obj);
            ((**mix_obj).destroy)(mix_obj);
            ((**engine_obj).destroy)(engine_obj);
            drop(Box::from_raw(state));
            return Err(format!("set_play_state(PLAYING) failed: {res}"));
        }

        Ok(Stream {
            engine_obj,
            mix_obj,
            player_obj,
            play_itf,
            queue_itf,
            state,
        })
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            let _ = ((**self.play_itf).set_play_state)(self.play_itf, SL_PLAYSTATE_STOPPED);
            let _ = ((**self.queue_itf).clear)(self.queue_itf);
            // Destroy player before freeing `state` so no OpenSL ES callback can fire after free.
            ((**self.player_obj).destroy)(self.player_obj);
            ((**self.mix_obj).destroy)(self.mix_obj);
            ((**self.engine_obj).destroy)(self.engine_obj);
            drop(Box::from_raw(self.state));
        }
    }
}
