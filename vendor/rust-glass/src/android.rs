//! Android host bridge for `NativeActivity`: registers platform callbacks for URL opening,
//! clipboard access, soft keyboard visibility, safe-area insets, and system locale.

use std::sync::{Mutex, OnceLock};

use crate::app::{App, Options};

/// Platform callbacks provided by the Android application shell.
pub struct AndroidHooks {
    /// Opens an `http://` or `https://` URL in the user's browser.
    pub open_url: fn(&str),
    /// Reads plain text from the system clipboard.
    pub clipboard_get: fn() -> Option<String>,
    /// Writes plain text to the system clipboard.
    pub clipboard_set: fn(&str),
    /// Requests showing (`true`) or hiding (`false`) the soft keyboard.
    pub set_keyboard: fn(bool),
    /// Returns system bar / cutout insets as `(top, bottom, left, right)` in logical dp.
    pub insets: fn() -> [f32; 4],
    /// Returns the active Android locale tag (e.g., `"en-US"` or `"id-ID"`).
    pub locale: fn() -> String,
    /// Drains committed text received through Android's composing input method.
    pub take_text: fn() -> Vec<(String, String)>,
    /// Seeds Android's hidden input connection when a Rust text field first receives focus.
    pub set_input_text: fn(&str, usize),
}

static HOOKS: OnceLock<AndroidHooks> = OnceLock::new();
static STORED_APP: OnceLock<Mutex<Option<android_activity::AndroidApp>>> = OnceLock::new();

/// Registers Android host callbacks. Safe to call once before [`run`].
pub fn set_hooks(hooks: AndroidHooks) {
    let _ = HOOKS.set(hooks);
}

/// Returns a clone of the active [`android_activity::AndroidApp`] handle if running on Android.
pub fn android_app() -> Option<android_activity::AndroidApp> {
    STORED_APP.get()?.lock().ok()?.clone()
}

/// Opens a URL using the registered Android hook.
pub fn open_url(url: &str) {
    if let Some(h) = HOOKS.get() {
        (h.open_url)(url);
    }
}

/// Gets clipboard text using the registered Android hook.
pub fn clipboard_get() -> Option<String> {
    (HOOKS.get()?.clipboard_get)()
}

/// Sets clipboard text using the registered Android hook.
pub fn clipboard_set(text: &str) {
    if let Some(h) = HOOKS.get() {
        (h.clipboard_set)(text);
    }
}

/// Requests showing or hiding the soft keyboard.
pub fn set_keyboard(show: bool) {
    if let Some(h) = HOOKS.get() {
        (h.set_keyboard)(show);
    }
}

/// Returns system bar / display cutout safe-area insets `(top, bottom, left, right)` in dp.
pub fn insets() -> [f32; 4] {
    HOOKS.get().map_or([0.0; 4], |h| (h.insets)())
}

/// Returns the device locale tag, or an empty string if unavailable.
pub fn locale() -> String {
    HOOKS.get().map_or_else(String::new, |h| (h.locale)())
}

/// Returns committed text and the number of preceding graphemes to delete.
pub fn take_text() -> Vec<(String, String)> {
    HOOKS.get().map_or_else(Vec::new, |h| (h.take_text)())
}

/// Seeds Android's hidden editor with the text already held by a Rust widget.
pub fn set_input_text(text: &str, cursor: usize) {
    if let Some(h) = HOOKS.get() {
        (h.set_input_text)(text, cursor);
    }
}

/// Runs `app` inside an Android `NativeActivity` event loop.
pub fn run(
    android_app: android_activity::AndroidApp,
    options: Options,
    app: impl App + 'static,
) -> Result<(), String> {
    let slot = STORED_APP.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(android_app.clone());
    }
    let result = crate::app::run_android(android_app, options, app);
    if let Ok(mut guard) = slot.lock() {
        *guard = None;
    }
    result
}
