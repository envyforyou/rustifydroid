//! JNI bridge between `NativeActivity` and `MainActivity.java` for URL launching, clipboard,
//! soft keyboard visibility, safe-area insets, system locale, and playback foreground service.

use jni::objects::{JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use rust_glass::android::{android_app, AndroidHooks};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

struct JniCtx {
    vm: JavaVM,
}

static JNI_CTX: OnceLock<JniCtx> = OnceLock::new();
static IME_TEXT: OnceLock<Mutex<Vec<(String, String)>>> = OnceLock::new();

/// Registers Android host callbacks and caches the JVM pointer from `android_main`.
pub fn install(app: &android_activity::AndroidApp) {
    // SAFETY: `AndroidApp::vm_as_ptr` returns the process-lifetime `JavaVM*` provided by Android.
    if let Ok(vm) = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) } {
        let _ = JNI_CTX.set(JniCtx { vm });
    }
    rust_glass::android::set_hooks(AndroidHooks {
        open_url,
        clipboard_get,
        clipboard_set,
        set_keyboard,
        insets,
        locale,
        take_text,
        set_input_text,
    });
}

fn take_text() -> Vec<(String, String)> {
    IME_TEXT
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|mut pending| std::mem::take(&mut *pending))
        .unwrap_or_default()
}

#[no_mangle]
pub unsafe extern "system" fn Java_io_github_envyforyou_rustifydroid_MainActivity_nativeImeText(
    raw_env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jclass,
    raw_removed: jni::sys::jstring,
    raw_text: jni::sys::jstring,
) {
    let Ok(mut env) = (unsafe { JNIEnv::from_raw(raw_env) }) else {
        return;
    };
    let string = |env: &mut JNIEnv<'_>, raw: jni::sys::jstring| -> Option<String> {
        if raw.is_null() {
            return Some(String::new());
        }
        let value = unsafe { JString::from_raw(raw) };
        let result = env.get_string(&value);
        result.ok().map(|value| value.into())
    };
    let Some(removed) = string(&mut env, raw_removed) else { return };
    let Some(text) = string(&mut env, raw_text) else { return };
    if let Ok(mut pending) = IME_TEXT.get_or_init(|| Mutex::new(Vec::new())).lock() {
        pending.push((removed, text));
    }
}

fn set_input_text(text: &str, cursor: usize) {
    let _ = with_activity(|env, activity| {
        let value = env.new_string(text).ok()?;
        let cursor = text
            .get(..cursor.min(text.len()))
            .map_or(text.len(), |prefix| prefix.encode_utf16().count()) as i32;
        env.call_method(
            activity,
            "setImeInputText",
            "(Ljava/lang/String;I)V",
            &[JValue::Object(&value), JValue::Int(cursor)],
        )
        .ok()?;
        Some(())
    });
}

fn with_activity<R>(f: impl FnOnce(&mut jni::JNIEnv<'_>, &JObject<'_>) -> Option<R>) -> Option<R> {
    let ctx = JNI_CTX.get()?;
    let app = android_app()?;
    let activity_raw = app.activity_as_ptr();
    if activity_raw.is_null() {
        return None;
    }
    let mut env = ctx.vm.attach_current_thread().ok()?;
    // SAFETY: `activity_as_ptr()` is a valid global jobject for the NativeActivity lifetime;
    // wrapping it in `ManuallyDrop<JObject>` ensures we do not delete Android's global reference.
    let activity = std::mem::ManuallyDrop::new(unsafe { JObject::from_raw(activity_raw.cast()) });
    f(&mut env, &activity)
}

fn open_url(url: &str) {
    let _ = with_activity(|env, activity| {
        let jurl = env.new_string(url).ok()?;
        env.call_method(
            activity,
            "openUrl",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&jurl)],
        )
        .ok()?;
        Some(())
    });
}

fn clipboard_get() -> Option<String> {
    with_activity(|env, activity| {
        let obj = env
            .call_method(activity, "getClipboard", "()Ljava/lang/String;", &[])
            .ok()?
            .l()
            .ok()?;
        if obj.is_null() {
            return None;
        }
        let jstr = JString::from(obj);
        let value: String = env.get_string(&jstr).ok()?.into();
        Some(value)
    })
}

fn clipboard_set(text: &str) {
    let _ = with_activity(|env, activity| {
        let jtext = env.new_string(text).ok()?;
        env.call_method(
            activity,
            "setClipboard",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&jtext)],
        )
        .ok()?;
        Some(())
    });
}

fn set_keyboard(show: bool) {
    let _ = with_activity(|env, activity| {
        env.call_method(
            activity,
            "setKeyboard",
            "(Z)V",
            &[JValue::Bool(u8::from(show))],
        )
        .ok()?;
        Some(())
    });
}

fn query_insets() -> [f32; 4] {
    with_activity(|env, activity| {
        let arr = env
            .call_method(activity, "getInsets", "()[F", &[])
            .ok()?
            .l()
            .ok()?;
        if arr.is_null() {
            return None;
        }
        let jarr = jni::objects::JFloatArray::from(arr);
        let mut out = [0.0f32; 4];
        env.get_float_array_region(&jarr, 0, &mut out).ok()?;
        Some(out)
    })
    .unwrap_or([0.0; 4])
}

fn insets() -> [f32; 4] {
    // The layout asks for insets several times per frame, and every JNI call
    // allocates a Java array. Cache briefly; rotation and system-bar changes
    // settle within a few frames.
    const TTL: Duration = Duration::from_millis(100);
    static CACHE: OnceLock<Mutex<Option<(Instant, [f32; 4])>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((at, value)) = *guard {
            if at.elapsed() < TTL {
                return value;
            }
        }
    }
    let fresh = query_insets();
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((Instant::now(), fresh));
    }
    fresh
}

fn locale() -> String {
    with_activity(|env, activity| {
        let obj = env
            .call_method(activity, "getLocale", "()Ljava/lang/String;", &[])
            .ok()?
            .l()
            .ok()?;
        if obj.is_null() {
            return None;
        }
        let jstr = JString::from(obj);
        env.get_string(&jstr).ok().map(Into::into)
    })
    .unwrap_or_default()
}

/// Publishes track metadata and transport state to Android's media controls.
pub fn sync_playback(
    active: bool,
    playing: bool,
    title: &str,
    artist: &str,
    position_ms: u64,
    duration_ms: u64,
) {
    let _ = with_activity(|env, activity| {
        let jtitle = env.new_string(title).ok()?;
        let jartist = env.new_string(artist).ok()?;
        env.call_method(
            activity,
            "setPlaybackState",
            "(ZZLjava/lang/String;Ljava/lang/String;JJ)V",
            &[
                JValue::Bool(u8::from(active)),
                JValue::Bool(u8::from(playing)),
                JValue::Object(&jtitle),
                JValue::Object(&jartist),
                JValue::Long(position_ms.min(i64::MAX as u64) as i64),
                JValue::Long(duration_ms.min(i64::MAX as u64) as i64),
            ],
        )
        .ok()?;
        Some(())
    });
}

/// Takes a queued Android media action: 1 toggles playback, 2 skips backward, 3 skips forward.
pub fn take_media_command() -> i32 {
    with_activity(|env, activity| {
        env.call_method(activity, "takeMediaCommand", "()I", &[])
            .ok()?
            .i()
            .ok()
    })
    .unwrap_or(0)
}

/// Updates or clears the album artwork cached by Android's active media session.
pub fn sync_artwork(bytes: &[u8]) {
    let _ = with_activity(|env, activity| {
        let artwork = env.byte_array_from_slice(bytes).ok()?;
        env.call_method(
            activity,
            "setPlaybackArtwork",
            "([B)V",
            &[JValue::Object(&artwork)],
        )
        .ok()?;
        Some(())
    });
}

/// Provides a public Spotify artwork URL when the local image cache misses.
pub fn sync_artwork_url(url: &str) {
    let _ = with_activity(|env, activity| {
        let jurl = env.new_string(url).ok()?;
        env.call_method(
            activity,
            "setPlaybackArtworkUrl",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&jurl)],
        )
        .ok()?;
        Some(())
    });
}

/// Opens Android's Storage Access Framework picker and imports the chosen music tree.
/// MainActivity copies supported audio files into app-owned storage before returning a path.
pub fn pick_music_folder() -> Option<String> {
    with_activity(|env, activity| {
        let obj = env
            .call_method(activity, "pickMusicFolder", "()Ljava/lang/String;", &[])
            .ok()?
            .l()
            .ok()?;
        if obj.is_null() {
            return None;
        }
        let jstr = JString::from(obj);
        let value: String = env.get_string(&jstr).ok()?.into();
        Some(value)
    })
}

/// Opens Android's directory picker for copying user-owned local audio files.
pub fn pick_download_folder() -> Option<String> {
    with_activity(|env, activity| {
        let obj = env
            .call_method(activity, "pickDownloadFolder", "()Ljava/lang/String;", &[])
            .ok()?
            .l()
            .ok()?;
        if obj.is_null() {
            return None;
        }
        let jstr = JString::from(obj);
        let value: String = env.get_string(&jstr).ok()?.into();
        Some(value)
    })
}

/// Copies local files selected by the user into an Android SAF directory.
pub fn copy_local_files_to_tree(tree: &str, paths: &[std::path::PathBuf]) -> bool {
    with_activity(|env, activity| {
        let jtree = env.new_string(tree).ok()?;
        let class = env.find_class("java/lang/String").ok()?;
        let files = env
            .new_object_array(paths.len() as i32, class, JObject::null())
            .ok()?;
        for (index, path) in paths.iter().enumerate() {
            let value = env.new_string(path.to_string_lossy().as_ref()).ok()?;
            env.set_object_array_element(&files, index as i32, value)
                .ok()?;
        }
        env.call_method(
            activity,
            "copyLocalFilesToTree",
            "(Ljava/lang/String;[Ljava/lang/String;)Z",
            &[JValue::Object(&jtree), JValue::Object(&files)],
        )
        .ok()?
        .z()
        .ok()
    })
    .unwrap_or(false)
}

/// Stages a verified APK in an Android package installer session.
pub fn stage_apk(path: &std::path::Path) -> Result<i32, String> {
    let result = with_activity(|env, activity| {
        let apk = env.new_string(path.to_string_lossy().as_ref()).ok()?;
        env.call_method(
            activity,
            "stageApk",
            "(Ljava/lang/String;)I",
            &[JValue::Object(&apk)],
        )
        .ok()?
        .i()
        .ok()
    })
    .ok_or_else(|| "Android activity is unavailable".to_string())?;
    if result >= 0 {
        Ok(result)
    } else {
        Err("Android couldn't prepare the APK installer".into())
    }
}

/// Commits a staged APK session. Returns `Ok(false)` when install permission is needed first.
pub fn install_apk(session_id: i32) -> Result<bool, String> {
    let result = with_activity(|env, activity| {
        env.call_method(activity, "installApk", "(I)I", &[JValue::Int(session_id)])
            .ok()?
            .i()
            .ok()
    })
    .ok_or_else(|| "Android activity is unavailable".to_string())?;
    match result {
        1 => Ok(false),
        2 => Ok(true),
        _ => Err("Android couldn't start the package installer".into()),
    }
}

pub fn abandon_apk_update(session_id: i32) {
    let _ = with_activity(|env, activity| {
        env.call_method(
            activity,
            "abandonApkUpdate",
            "(I)V",
            &[JValue::Int(session_id)],
        )
        .ok()?;
        Some(())
    });
}
