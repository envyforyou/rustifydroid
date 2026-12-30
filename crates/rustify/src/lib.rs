#![cfg(target_os = "android")]

#[cfg(target_os = "android")]
mod android_bridge;
mod appearance;
mod apple;
mod apple_devices;
mod artist_modal;
#[cfg(windows)]
mod autostart;
mod chrome;
mod connect;
mod cover_cache;
mod cover_view;
mod credits;
mod css;
mod debug_info;
mod device_names;
mod devices;
mod dj;
mod equalizer;
mod feed;
mod friends;
mod glass;
mod hotkeys;
mod i18n;
mod icons;
#[cfg(feature = "lab")]
mod lab;
mod media;
mod mini;
mod mix_ui;
mod mixer;
mod mobile;
mod model;
mod stage;
mod sung;
mod verse;
use rust_glass::winit::window::{Fullscreen, Window};
#[cfg(any(not(windows), test))]
mod canvas_codec;
mod changes;
mod library;
mod memory;
mod menus;
mod motion;
mod native;
mod offline;
mod pace;
mod pages;
mod playback;
mod proxy;
mod session;
#[cfg(windows)]
mod setup;
mod shell;
mod shortcuts;
mod shows;
mod sidebar;
mod skin;
#[cfg(test)]
mod smoke;
mod song_tempo;
mod sparks;
mod spotify;
mod themes;
mod toolbar;
mod transpose;
mod tray;
mod ui_kit;
mod updater;
mod worker;

use i18n::{format_count, format_duration_long, label, subtitle, tf, tr};
use model::*;
use motion::Move;
use rust_glass::{context::HostCommand, input::Key, prelude::*, widgets::press::PressEffect};
use rustify_core::{
    actions, canvas,
    catalog::*,
    discord,
    downloads::{canonical_uri, OfflineKind, OfflineManifest, OfflinePlaylist},
    local_files, login, lyrics,
    podcast::{self, ShowPage},
    user_data::{self, Preferences},
    ApiClient, AudioCache, AuthSession, Pathfinder, SpClient, SpotifyError,
};
use rustify_player::{Player, PlayerCommand, PlayerState, RepeatMode, EQ_BANDS, EQ_MAX_DB};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
use ui_kit::*;
use worker::{DownloadOutcome, Event, Jobs};

enum Auth {
    Checking,
    Start(&'static str),
    Waiting {
        code: String,
        url: String,
        base: String,
        end: Instant,
    },
    Ready(AuthSession),
    Approved(login::StoredSession),
}
struct Rustify {
    #[cfg(windows)]
    start_minimized: bool,
    window: Option<Arc<Window>>,
    auth: Auth,
    /// Whether the last connect attempt started the browser device flow.
    auth_device: bool,
    rx: mpsc::Receiver<Auth>,
    task: Option<tokio::task::JoinHandle<()>>,
    desk: Option<Desk>,
    glow: Option<ImageId>,
    login_since: Option<f64>,
    /// The proxy form of the sign-in screen, while it is open.
    proxy: Option<proxy::Form>,
    css: css::CssWatcher,
    /// See [`display_scale`]. `None` until there was a monitor to measure.
    display: Option<f32>,
    /// Saved interface settings used before the account session is ready.
    stored_zoom: i8,
    stored_reduce: bool,
    stored_skin: Option<Skin>,
    mini: mini::MiniWindow,
}
/// The smallest window the layout is made for, in points.
const MIN_SIZE: (f32, f32) = (760., 540.);
/// The interface at 100 %, compared to the points its layout is counted in.
const USUAL: f32 = 1.07;
/// How much larger that is on a monitor with `points` along its short side. Monitors grow with
/// their resolution, but only about half as fast: 1.15 for QHD and 1.41 for 4K without scaling.
fn display_scale(points: f32) -> f32 {
    (points / 1080.).sqrt().clamp(1., 1.5)
}
fn signed_out() -> PathBuf {
    user_data::data_dir().join("signed-out")
}
impl Rustify {
    /// Measures the monitor of the window. Returns whether that changes how large things are.
    fn measure_display(&mut self) -> bool {
        if cfg!(target_os = "android") {
            return self.display.replace(1.) != Some(1.);
        }
        let Some(w) = &self.window else { return false };
        // Wayland tells which monitor a window is on once it is there, so the first look guesses.
        let guess = cfg!(target_os = "linux") && self.display.is_none();
        let monitor = w
            .current_monitor()
            .or_else(|| guess.then(|| w.available_monitors().next())?);
        // On Windows winit panics when asked for the size of a monitor that was just unplugged.
        let Some(m) = monitor.filter(|m| !cfg!(windows) || m.refresh_rate_millihertz().is_some())
        else {
            return false;
        };
        let size = m.size();
        let display = display_scale(size.width.min(size.height) as f32 / w.scale_factor() as f32);
        self.display.replace(display) != Some(display)
    }
    fn on_screen(&self) -> bool {
        self.window
            .as_ref()
            .is_some_and(|w| w.is_visible() != Some(false) && w.is_minimized() != Some(true))
    }
    fn sync_tray_visibility(&self) {
        tray::set_visible(self.on_screen());
    }
    fn pump_tray(&mut self, ctx: &mut Context) {
        let mut show = false;
        let mut hide = false;
        let mut quit = false;
        while let Some(command) = tray::next() {
            match command {
                tray::Command::Show => show = true,
                tray::Command::Hide => hide = true,
                tray::Command::Quit => quit = true,
                tray::Command::Toggle => {
                    if let Some(d) = self.desk.as_mut() {
                        d.toggle()
                    }
                }
                tray::Command::Next => {
                    if let Some(d) = self.desk.as_mut() {
                        d.skip(1)
                    }
                }
                tray::Command::Previous => {
                    if let Some(d) = self.desk.as_mut() {
                        d.skip(-1)
                    }
                }
            }
        }
        if let Some(d) = self.desk.as_mut() {
            d.pump_hotkeys(ctx)
        }
        if quit {
            ctx.host_commands.push(HostCommand::Close);
        } else if show {
            let there = self.on_screen();
            ctx.show_window();
            tray::set_visible(true);
            if there {
                // A click in the Dock only brings it to the front.
            } else if let Some(d) = self.desk.as_mut() {
                d.v.transition = Transition::Reveal;
                d.v.transition_at = -1.;
                d.v.entered = -1.;
                d.v.prev_route = None;
                d.v.prev_page = None;
                d.v.loading_done = None;
                d.v.loading_since = None;
            } else {
                self.login_since = None;
            }
        } else if hide {
            ctx.hide_window();
            tray::set_visible(false);
        }
    }
    /// Everything that is quick. The slow rest is in `closed`, once the window is gone.
    fn shutdown(&mut self) {
        if let Some(d) = self.desk.as_mut() {
            d.save();
            d.player.stop();
            if let Some(r) = &d.presence {
                r.clear()
            }
            d.media = None;
            d.hotkeys = None;
        }
        tray::shutdown();
    }
    fn poll_auth(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Auth::Ready(s) => {
                    self.desk = Some(Desk::new(s));
                    self.login_since = None;
                    self.proxy = None;
                    self.auth = Auth::Checking;
                }
                Auth::Approved(s) => {
                    if login::save_stored_session(&s).is_ok() {
                        let _ = std::fs::remove_file(signed_out());
                        self.connect(false);
                    } else {
                        self.auth =
                            Auth::Start(tr("Can’t save the session. Check disk permissions."))
                    }
                }
                e => self.auth = e,
            }
        }
    }
    fn connect(&mut self, device: bool) {
        // Only pairing is cut off. A check of the saved login may be about to store a new token,
        // and the old one is worth nothing then.
        if let Some(t) = self.task.take().filter(|_| self.auth_device) {
            t.abort()
        }
        self.auth_device = device;
        let (tx, rx) = mpsc::channel();
        self.rx = rx;
        self.auth = Auth::Checking;
        self.task = Some(tokio::spawn(async move {
            let event = if !device {
                match AuthSession::from_default().await {
                    Ok(s) => Auth::Ready(s),
                    // A saved login that merely couldn't be checked is still good.
                    Err(e)
                        if login::poll_retryable(&e) && login::load_stored_session().is_some() =>
                    {
                        Auth::Start(tr("Couldn't reach Spotify. Check your connection."))
                    }
                    Err(_) => Auth::Start(tr("Connect your Spotify account to get started.")),
                }
            } else {
                Self::pair(&tx).await
            };
            let _ = tx.send(event);
        }));
    }
    async fn pair(tx: &mpsc::Sender<Auth>) -> Auth {
        let Ok(d) = login::start_device_login(login::DEFAULT_SCOPES).await else {
            return Auth::Start(tr("Couldn’t request a code. Try again."));
        };
        let end = Instant::now() + Duration::from_secs(d.expires_in.min(3600));
        let _ = tx.send(Auth::Waiting {
            code: d.user_code,
            url: if d.verification_uri_complete.is_empty() {
                d.verification_uri.clone()
            } else {
                d.verification_uri_complete
            },
            base: d.verification_uri,
            end,
        });
        let mut wait = Duration::from_secs(d.interval.clamp(1, 60));
        loop {
            tokio::time::sleep(wait).await;
            if Instant::now() >= end {
                break;
            }
            match login::poll_device_token(&d.device_code).await {
                Ok(login::DevicePoll::Pending) => (),
                Ok(login::DevicePoll::SlowDown) => wait += login::SLOW_DOWN,
                Ok(login::DevicePoll::Denied) => {
                    return Auth::Start(tr("Request declined. You can try again."))
                }
                Ok(login::DevicePoll::Expired) => break,
                Ok(login::DevicePoll::Approved(mut session)) => {
                    session.username = login::fetch_current_username(&session.access_token).await;
                    return Auth::Approved(session);
                }
                // One lost request must not throw away a code that is still valid.
                Err(e) if login::poll_retryable(&e) => (),
                Err(_) => {
                    return Auth::Start(tr("Couldn't verify this code. Check your connection."))
                }
            }
        }
        Auth::Start(tr("Your code expired. Request a new one."))
    }
    fn login_screen(&mut self, ctx: &mut Context) {
        use updater::{update_primary, update_secondary};
        let t = if ctx.theme.reduce_motion {
            1.
        } else {
            stage::phase(ctx.time, *self.login_since.get_or_insert(ctx.time), 0.36)
        };
        if t < 1. {
            ctx.request_repaint();
        }
        if mobile::is_mobile(ctx) {
            return self.login_screen_mobile(ctx, t);
        }
        welcome_panel("sign", ctx.screen, t, 0.).show(ctx, |ui| {
            let a = ui.available();
            let w = a.width();
            let start = self.proxy.is_none() && matches!(self.auth, Auth::Start(_));
            let (secondary, primary) =
                updater::two_buttons(ui, a, if start { tr("Retry") } else { tr("Cancel") });
            if let Some(form) = &mut self.proxy {
                welcome_header(ui, tr("Proxy settings"), "", t, false);
                text_snug(
                    ui,
                    sub(a, 0., 124., w - 276., 36.),
                    tr("Proxy type"),
                    15.,
                    Weight::Medium,
                    WHITE,
                );
                form.mode(ui, sub(a, w - 266., 124., 266., 36.));
                // Escape first leaves the field. That happens while it is drawn, so ask before.
                let typing = form.typing;
                ui.in_rect("proxy", sub(a, 0., 172., w, 122.), |ui| form.fields(ui));
                let applied = ui.add_enabled(form.ready(), |ui| {
                    update_primary(ui, primary, tr("Apply and reconnect"), false, 0., false)
                }) && form.apply(ui.ctx);
                if applied
                    || update_secondary(ui, secondary, tr("Cancel"))
                    || !typing && ui.ctx.input.take_key(Key::Escape)
                {
                    self.proxy = None
                }
                if applied && !(signed_out().exists() && matches!(self.auth, Auth::Start(_))) {
                    // A saved login may only have needed a way to Spotify.
                    self.connect(self.auth_device && login::load_stored_session().is_none())
                }
                return;
            }
            match &self.auth {
                Auth::Waiting {
                    code,
                    url,
                    base,
                    end,
                } => {
                    welcome_header(
                        ui,
                        tr("Connect Spotify"),
                        tr("Enter this code on the Spotify pairing page."),
                        t,
                        false,
                    );
                    let code_box = sub(a, 80., 147., w - 160., 68.);
                    surface(ui, code_box, 21., 0.25);
                    center_snug(ui, code_box.shrink(8.), code, 36., Weight::Bold, ACCENT);
                    center_snug(
                        ui,
                        sub(a, 0., 222., w, 26.),
                        base,
                        14.,
                        Weight::Medium,
                        WHITE,
                    );
                    if update_primary(ui, primary, tr("Open in browser"), false, 0., false)
                        && url.starts_with("https://")
                    {
                        ui.ctx
                            .host_commands
                            .push(rust_glass::context::HostCommand::OpenUrl(url.clone()))
                    }
                    let secs = end.saturating_duration_since(Instant::now()).as_secs();
                    center_snug(
                        ui,
                        sub(a, 0., 249., w, 28.),
                        &tf(
                            "Waiting for approval  ·  {time}",
                            &[("time", &format!("{}:{:02}", secs / 60, secs % 60))],
                        ),
                        14.,
                        Weight::Medium,
                        MUTED,
                    );
                    ui.ctx.request_repaint_after(Duration::from_millis(250));
                    if update_secondary(ui, secondary, tr("Cancel"))
                        || ui.ctx.input.take_key(Key::Escape)
                    {
                        if let Some(task) = self.task.take() {
                            task.abort()
                        }
                        self.rx = mpsc::channel().1;
                        self.auth = Auth::Start(tr("Sign in when you’re ready."));
                    }
                }
                Auth::Start(msg) => {
                    welcome_header(ui, tr("Welcome to Rustify"), msg, t, false);
                    let retry = !signed_out().exists();
                    center_snug(
                        ui,
                        sub(a, 0., 178., w, 32.),
                        tr("Sign in through your browser"),
                        18.,
                        Weight::Semibold,
                        WHITE,
                    );
                    center_snug(
                        ui,
                        sub(a, 0., 213., w, 28.),
                        tr("Use a one-time code to link this device to Spotify."),
                        14.,
                        Weight::Regular,
                        MUTED,
                    );
                    let slot = if retry {
                        primary
                    } else {
                        sub(a, 0., 306., w, 58.)
                    };
                    if update_primary(ui, slot, tr("Sign in with Spotify"), false, 0., false) {
                        self.connect(true)
                    } else if retry && update_secondary(ui, secondary, tr("Retry")) {
                        if self.auth_device || login::load_stored_session().is_none() {
                            self.connect(true)
                        } else {
                            self.connect(false)
                        }
                    }
                }
                _ => {
                    welcome_header(ui, tr("Rustify"), tr("Connecting to Spotify…"), t, true);
                    ui.in_rect("busy", sub(a, w * 0.5 - 14., 210., 28., 28.), |ui| {
                        ui.spinner();
                    });
                    ui.ctx.request_repaint_after(Duration::from_millis(100));
                }
            }
            if !matches!(self.auth, Auth::Waiting { .. }) {
                let label = tr("Proxy settings");
                let size = ui.ctx.measure(label, 14., Weight::Semibold).x + 36.;
                if pill(
                    ui,
                    "proxy-settings",
                    sub(a, (w - size) * 0.5, 255., size, 34.),
                    label,
                    None,
                    false,
                ) {
                    self.proxy = Some(proxy::Form::default())
                }
            }
        });
    }
}
impl Rustify {
    /// The chosen version of the interface. `None` before the first choice.
    fn skin(&self) -> Option<Skin> {
        if cfg!(target_os = "android") {
            Some(Skin::Glass)
        } else {
            self.desk
                .as_ref()
                .map_or(self.stored_skin, |d| d.extra.skin)
        }
    }
    fn apply_skin(&self, ctx: &mut Context) {
        let skin = self.skin().unwrap_or_default();
        css::set_skin(skin);
        fonts(ctx, skin);
        Look::of(skin).apply(ctx)
    }
}
/// The least time between two frames that the listener wants.
fn chosen_limit(d: &Desk) -> Option<Duration> {
    if d.extra.eco {
        Some(Duration::from_micros(33333))
    } else {
        d.extra.fps_limit.interval()
    }
}

#[cfg(target_os = "android")]
fn android_low_memory() -> bool {
    static LOW_MEMORY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LOW_MEMORY.get_or_init(|| {
        std::fs::read_to_string("/proc/meminfo")
            .ok()
            .is_some_and(|text| low_memory_from_meminfo(&text))
    })
}

#[cfg(any(target_os = "android", test))]
fn low_memory_from_meminfo(meminfo: &str) -> bool {
    meminfo
        .lines()
        .find(|line| line.starts_with("MemTotal:"))
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|kb| kb.parse::<u64>().ok())
        .is_some_and(|kb| kb < 3_000_000)
}

#[cfg(test)]
mod android_memory_tests {
    use super::low_memory_from_meminfo;

    #[test]
    fn low_memory_detection_handles_proc_meminfo_values() {
        assert!(low_memory_from_meminfo("MemTotal: 2048000 kB\n"));
        assert!(!low_memory_from_meminfo("MemTotal: 3000000 kB\n"));
        assert!(!low_memory_from_meminfo("MemFree: 1024 kB\n"));
        assert!(!low_memory_from_meminfo("MemTotal: invalid kB\n"));
    }
}
/// Incremental FNV-1a hash used to notice media-session changes without
/// allocating strings every frame.
fn hash_metadata(mut hash: u64, text: &str) -> u64 {
    for &b in text.as_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

impl App for Rustify {
    fn zoom(&self) -> f32 {
        // The mini player is small whatever the size of everything else.
        if self.mini.active() {
            return 1.;
        }
        if cfg!(target_os = "android") {
            return self
                .desk
                .as_ref()
                .map_or_else(|| zoom(self.stored_zoom), |d| zoom(d.extra.zoom));
        }
        // Spotify's 100 % is about a step smaller than the glass layout's usual size.
        let usual = match self.skin() {
            Some(Skin::Spotify) => USUAL * 0.9,
            // As large as everything else on a Mac.
            Some(Skin::Apple) => 1.,
            _ => USUAL,
        };
        usual
            * self.display.unwrap_or(1.)
            * self
                .desk
                .as_ref()
                .map_or_else(|| zoom(self.stored_zoom), |d| zoom(d.extra.zoom))
    }
    fn decorations(&self) -> bool {
        !chrome::OWN_FRAME
    }
    fn corner_radius(&self) -> f32 {
        // DWM rounds the window on Windows; Android clips the display natively.
        if cfg!(any(windows, target_os = "macos", target_os = "android")) {
            0.
        } else {
            14.
        }
    }
    fn see_through(&self) -> bool {
        // Keep the window itself opaque; macOS Apple Music uses a split transparent
        // sidebar layer via `see_through_left` so the main Metal layer stays opaque.
        false
    }
    fn see_through_left(&self) -> (f32, bool) {
        if !cfg!(target_os = "macos") || self.mini.active() {
            return (0.0, true);
        }
        match self.desk.as_ref() {
            Some(d) if css::apple() => (apple::SIDE, !d.v.apple.bright),
            None if self.stored_skin == Some(Skin::Apple) => (apple::SIDE, true),
            _ => (0.0, true),
        }
    }
    fn minimized_interval(&self) -> Option<Duration> {
        Some(Duration::from_millis(
            if self.desk.as_ref().is_some_and(Desk::remote_ab_active) {
                125
            } else {
                400
            },
        ))
    }
    fn minimized_update(&mut self) {
        self.poll_auth();
        self.sync_tray_visibility();
        if let Some(d) = &mut self.desk {
            let a = d.player.snapshot();
            d.poll_remote_ab_minimized(&a);
            d.local = a.clone();
            d.mix_tick();
            if let Some(media) = &mut d.media {
                d.v.media_error = media.sync(&a).is_err();
            }
            if d.v.connect_remote.is_empty() {
                d.audio = a;
            }
            d.sleep_poll(None);
            d.sync_discord();
            d.sync_tray();
            d.drop_pictures()
        }
    }
    fn rest(&mut self, ctx: &mut Context) {
        if let Some(d) = &mut self.desk {
            d.movie.release_video(ctx);
            d.art.rest(ctx);
        }
    }
    fn sleep(&mut self, ctx: &mut Context) {
        self.glow = None;
        if let Some(d) = &mut self.desk {
            d.v.app_icons = None;
            d.movie.release_video(ctx);
            d.v.mini_artwork.clear(ctx);
            d.art.sleep();
        }
        memory::give_back()
    }
    fn awake(&mut self, ctx: &mut Context) {
        self.glow = Some(glow(ctx))
    }
    fn loading(&self) -> bool {
        self.desk.as_ref().is_some_and(|d| !d.art.settled())
    }
    fn frame_limit(&self) -> Option<Duration> {
        if cfg!(target_os = "android") {
            return None;
        }
        // `None` is the least of all.
        self.desk.as_ref().and_then(|d| {
            chosen_limit(d).max(
                d.pace
                    .interval()
                    .filter(|_| !d.extra.no_tune && !d.extra.eco),
            )
        })
    }
    fn host_window(&mut self, w: Arc<Window>) {
        chrome::native_frame(&w, true);
        chrome::follow_screen(&w);
        chrome::window_menu();
        icons::follow(&w);
        tray::init(w.clone());
        tray::set_visible(true);
        #[cfg(windows)]
        if self.start_minimized {
            chrome::show_minimized(&w);
        }
        self.css.set_window(w.clone());
        self.window = Some(w);
        self.measure_display();
    }
    fn window_dropped(&mut self) {
        self.window = None;
        self.css.clear_window();
        self.mini = mini::MiniWindow::default();
        tray::set_visible(false);
    }
    fn woken(&mut self, ctx: &mut Context) {
        self.pump_tray(ctx);
        // A covered window gets no frames, and the next song still needs its transition.
        if let Some(d) = self.desk.as_mut() {
            d.local = d.player.snapshot();
            d.mix_tick()
        }
    }
    fn closed(&mut self) {
        if let Some(d) = &self.desk {
            d.connect.close()
        }
    }

    fn setup(&mut self, ctx: &mut Context) {
        tray::set_waker(ctx.waker());
        #[cfg(target_os = "android")]
        if android_low_memory() {
            ctx.set_retention(Duration::from_secs(60));
        }
        ctx.theme.dark = true;
        ctx.theme.accent = ACCENT;
        ctx.theme.body_size = 15.;
        ctx.theme.scroll_bars = true;
        load_fonts(ctx);
        self.apply_skin(ctx);
        ctx.theme.reduce_motion = self.stored_reduce;
        // Keep glass shading light on mobile GPUs, which cannot always report
        // timing queries for Auto to react to when a page becomes expensive.
        ctx.quality = Quality::Low;
        self.css.poll();
        css::apply_to_context(ctx, ACCENT);
        self.glow = Some(glow(ctx));
        if !signed_out().exists() {
            self.connect(false)
        }
    }
    fn update(&mut self, ctx: &mut Context, info: &FrameInfo) {
        ctx.request_repaint_after(Duration::from_millis(400));
        ctx.text.set_locale(i18n::current().glyphs());
        if self.measure_display() {
            ctx.request_repaint()
        }
        self.sync_tray_visibility();
        self.poll_auth();
        if let Some(d) = self.desk.as_mut() {
            d.pump_hotkeys(ctx);
            let limit = chosen_limit(d);
            d.pace.feed(info, limit, ctx.time);
        }
        self.css
            .set_enabled(self.desk.as_ref().is_some_and(|d| d.extra.custom_css));
        self.css.poll();
        css::apply_to_context(ctx, ACCENT);
        ctx.clear_color = ctx.clear_color.alpha(1.);
        ctx.set(Id::new("apple-sheet-right"), 0.0f32);
        if let Some(w) = self.window.as_deref() {
            icons::follow(w);
            self.mini.observe(w);
            if !self.mini.active() {
                chrome::match_skin(w)
            }
        }
        let mut drew_mini = false;
        if self.skin().is_none() {
            if let Some(d) = self.desk.as_mut() {
                d.tick(ctx)
            }
            background(ctx, self.glow.unwrap(), 0x8056fa);
            if let Some(skin) = skin::choose(ctx) {
                self.stored_skin = Some(skin);
                match self.desk.as_mut() {
                    Some(d) => d.set_skin(ctx, skin),
                    None => skin::store(skin),
                }
            }
        } else if let Some(d) = self.desk.as_mut() {
            d.friends.focused = ctx.input.focused;
            d.tick(ctx);
            if self.mini.active() && !d.can_mini_player() {
                if let Some(w) = self.window.as_deref() {
                    self.mini.exit(w);
                }
                d.v.mini_artwork.clear(ctx);
                d.v.mini_lyrics.clear();
            }
            if self.mini.active() {
                drew_mini = true;
                if let Some(w) = self.window.as_deref() {
                    if !ctx.input.down {
                        chrome::compact_controls(w, mini::on_corner(ctx))
                    }
                    if self.mini.settle(w) {
                        ctx.request_repaint_after(Duration::from_millis(50))
                    }
                }
                d.apply_look(ctx);
                if let Some(action) = d.mini_ui(ctx, self.glow.unwrap(), self.mini.lyrics_open()) {
                    if action == mini::MiniAction::Restore {
                        if let Some(w) = self.window.as_deref() {
                            self.mini.exit(w);
                        }
                        d.v.mini_artwork.clear(ctx);
                        d.v.mini_lyrics.clear();
                        ctx.set_focus(None);
                        ctx.request_repaint();
                    } else if action == mini::MiniAction::Move {
                        if let Some(w) = self.window.as_deref().filter(|_| ctx.hand_off_press()) {
                            let _ = w.drag_window();
                        }
                    } else if let mini::MiniAction::Pull(corner) = action {
                        if let Some(w) = self.window.as_deref() {
                            self.mini.pull(w, corner)
                        }
                    } else if action == mini::MiniAction::Lyrics {
                        if let Some(w) = self.window.as_deref() {
                            self.mini.toggle_lyrics(w);
                        }
                        ctx.request_repaint();
                    } else {
                        d.mini_action(action, ctx.time);
                    }
                }
            } else {
                #[cfg(target_os = "android")]
                match android_bridge::take_media_command() {
                    1 => d.toggle(),
                    2 => d.skip(-1),
                    3 => d.skip(1),
                    _ => {}
                }
                d.shell(ctx, self.glow.unwrap());
                #[cfg(target_os = "android")]
                {
                    let active = d.audio.now_playing.is_some();
                    let playing = active && d.audio.is_playing();
                    let mut meta_hash: u64 = 0xcbf29ce484222325;
                    if let Some(t) = d.audio.now_playing.as_ref() {
                        meta_hash = hash_metadata(meta_hash, item_title(&t.uri, &t.title));
                        meta_hash = hash_metadata(meta_hash, "\0");
                        for (i, a) in t.artists.iter().enumerate() {
                            if i > 0 {
                                meta_hash = hash_metadata(meta_hash, ", ");
                            }
                            meta_hash = hash_metadata(meta_hash, &a.name);
                        }
                    }
                    let position = d.audio.position_ms;
                    let duration = d.audio.duration_ms;
                    // While playing, Android extrapolates the media-session position from
                    // the reported state, so a coarse bucket avoids a JNI call and a
                    // service update every second. Paused seeks still update at once.
                    let position_sig = if playing {
                        position / 5000
                    } else {
                        position
                    };
                    let sig = (active, playing, meta_hash, position_sig, duration);
                    let sig_id = Id::new("android-pb-sig");
                    let prev: Option<(bool, bool, u64, u64, u64)> = ctx.try_get(sig_id);
                    if prev != Some(sig) {
                        ctx.set(sig_id, sig);
                        let (title, artist) = match d.audio.now_playing.as_ref() {
                            Some(t) => (
                                item_title(&t.uri, &t.title).to_owned(),
                                t.artists
                                    .iter()
                                    .map(|a| a.name.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", "),
                            ),
                            None => (String::new(), String::new()),
                        };
                        android_bridge::sync_playback(
                            active, playing, &title, &artist, position, duration,
                        );
                    }
                    let mut art_hash: u64 = 0xcbf29ce484222325;
                    let mut art_has_sources = false;
                    if let Some(track) = d.audio.now_playing.as_ref().filter(|_| active) {
                        for source in &track.art.sources {
                            art_has_sources = true;
                            art_hash = hash_metadata(art_hash, &source.url);
                            art_hash = hash_metadata(art_hash, "\n");
                        }
                    }
                    let art_key = (active && art_has_sources).then_some(art_hash);
                    let art_id = Id::new("android-pb-art");
                    let previous_art: Option<(Option<u64>, bool)> = ctx.try_get(art_id);
                    let same_art = previous_art.is_some_and(|(key, _)| key == art_key);
                    let art_sent =
                        previous_art.is_some_and(|(key, sent)| key == art_key && sent);
                    if !active {
                        ctx.set(art_id, (None::<u64>, false));
                    } else if !same_art {
                        android_bridge::sync_artwork(&[]);
                        ctx.set(art_id, (art_key, art_key.is_none()));
                    }
                    if active && art_key.is_some() && !art_sent {
                        let cached = d.audio.now_playing.as_ref().and_then(|track| {
                            track
                                .art
                                .sources
                                .iter()
                                .find_map(|source| cover_cache::load(&source.url))
                                .or_else(|| {
                                    track.art.best_url().and_then(|url| cover_cache::load(&url))
                                })
                        });
                        if let Some(bytes) = cached {
                            android_bridge::sync_artwork(&bytes);
                            ctx.set(art_id, (art_key, true));
                        } else if let Some(url) = d.audio.now_playing.as_ref().and_then(|track| {
                            track
                                .art
                                .sources
                                .iter()
                                .map(|source| source.url.as_str())
                                .find(|url| url.starts_with("https://"))
                                .map(str::to_owned)
                                .or_else(|| track.art.best_url())
                        }) {
                            android_bridge::sync_artwork_url(&url);
                            ctx.set(art_id, (art_key, true));
                        }
                    }
                }
                if std::mem::take(&mut d.v.mini_requested) && d.can_mini_player() {
                    if let Some(w) = self.window.as_deref() {
                        if self.mini.enter(w) {
                            d.v.search_history_open = false;
                            d.v.editing = false;
                            ctx.set_focus(None);
                            ctx.request_repaint();
                        }
                    }
                }
            }
            d.windows(self.window.as_deref());
            d.copy_debug_info(ctx, self.window.as_deref(), info);
            d.share(ctx, self.window.as_deref());
            if d.v.logout {
                if std::fs::write(signed_out(), b"").is_ok() && login::logout().is_ok() {
                    if let Some(w) = self.window.as_deref() {
                        self.mini.exit(w);
                    }
                    d.v.mini_artwork.clear(ctx);
                    d.v.mini_lyrics.clear();
                    self.stored_zoom = d.extra.zoom;
                    self.stored_reduce = d.extra.reduce;
                    self.stored_skin = d.extra.skin;
                    d.extra.local_recent.clear();
                    d.extra.hidden_recent.clear();
                    d.shutdown(ctx);
                    self.desk = None;
                    #[cfg(windows)]
                    tray::thumbnail::status(None);
                    self.auth = Auth::Start(tr("Sign in to listen on this device."));
                } else {
                    d.v.logout = false;
                    let _ = std::fs::remove_file(signed_out());
                    ctx.toast(Some(Icon::Warning), tr("Couldn’t sign out. Try again."))
                }
            }
            if let Some(d) = self.desk.as_mut().filter(|d| d.v.reconnect) {
                self.stored_zoom = d.extra.zoom;
                self.stored_reduce = d.extra.reduce;
                self.stored_skin = d.extra.skin;
                d.shutdown(ctx);
                self.desk = None;
                self.connect(false);
            }
        } else {
            if let Some(w) = self.window.as_deref() {
                self.mini.exit(w);
            }
            self.apply_skin(ctx);
            background(ctx, self.glow.unwrap(), 0x8056fa);
            self.login_screen(ctx)
        }
        if drew_mini {
            chrome::no_controls()
        } else if let Some(w) = &self.window {
            chrome::controls(ctx, w)
        }
        self.mini.finish_frame(ctx, drew_mini);
    }
    fn file_dropped(&mut self, ctx: &mut Context, p: &std::path::Path) {
        if let Some(d) = self.desk.as_mut() {
            if p.is_dir() {
                d.add_folder(p.to_string_lossy().into_owned());
                d.go_local()
            } else if local_files::is_audio_file(p) {
                d.add_file(p);
                d.go_local()
            } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("css")) {
                d.add_theme(ctx, p)
            } else {
                ctx.toast(Some(Icon::Warning), tr("This file type can’t be played"))
            }
        }
    }
    fn close_requested(&mut self, ctx: &mut Context) -> bool {
        if self.mini.active()
            && !tray::exiting()
            && self
                .desk
                .as_ref()
                .is_none_or(|d| !d.updater.installed && !d.updater.restarting())
        {
            if let Some(w) = self.window.as_deref() {
                self.mini.exit(w);
            }
            if let Some(d) = self.desk.as_mut() {
                d.v.mini_artwork.clear(ctx);
                d.v.mini_lyrics.clear();
            }
            ctx.set_focus(None);
            ctx.request_repaint();
            return false;
        }
        let minimize = self.desk.as_ref().is_none_or(|d| {
            d.extra.close_behavior == CloseBehavior::MinimizeToTray
                && !d.updater.installed
                && !d.updater.restarting()
        });
        if tray::enabled() && !tray::exiting() && minimize {
            ctx.hide_window();
            tray::set_visible(false);
            return false;
        }
        self.shutdown();
        true
    }
}
/// The Android application identifier.
const APP_ID: &str = "io.github.envyforyou.rustifydroid";
fn build_app() -> Rustify {
    let mut stored = std::fs::read(user_data::data_dir().join("interface.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<model::Extras>(&b).ok());
    css::set_colors(stored.as_ref().map_or_else(Default::default, |e| e.colors));
    icons::set(stored.as_ref().map_or_else(Default::default, |e| e.icon));
    if let Some(e) = &mut stored {
        themes::convert(e);
        css::set_backdrop(e.theme_choice("background") == "From the theme", false);
        themes::start(e)
    }
    Rustify {
        #[cfg(windows)]
        start_minimized,
        window: None,
        auth: Auth::Start(tr("Sign in to listen on this device.")),
        auth_device: false,
        rx: mpsc::channel().1,
        task: None,
        desk: None,
        glow: None,
        login_since: None,
        proxy: None,
        css: css::CssWatcher::new(css::default_css_path()),
        display: None,
        stored_zoom: stored.as_ref().map_or(0, |e| e.zoom),
        stored_reduce: stored.as_ref().is_some_and(|e| e.reduce),
        stored_skin: stored
            .as_ref()
            .and_then(|e| e.skin)
            .or(user_data::OWN_NAME.map(|_| Skin::Apple)),
        mini: mini::MiniWindow::default(),
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn android_main(android_app: android_activity::AndroidApp) {
    android_bridge::install(&android_app);
    if let Some(dir) = android_app.internal_data_path() {
        let _ = std::fs::create_dir_all(&dir);
        user_data::set_data_dir(dir);
    }
    let _ = i18n::init_for_launch();
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            report_startup_error(&e.to_string());
            return;
        }
    };
    let _entered = rt.enter();
    let app = build_app();
    let result = rust_glass::android::run(
        android_app,
        Options {
            title: user_data::OWN_NAME.unwrap_or(tr("Rustify")).into(),
            app_id: APP_ID.into(),
            min_size: (0., 0.),
            low_power: true,
            vsync: true,
            ..Default::default()
        },
        app,
    );
    drop(_entered);
    rt.shutdown_timeout(Duration::from_millis(250));
    if let Err(e) = result {
        report_startup_error(&e);
    }
}

fn report_startup_error(error: &str) {
    let dir = user_data::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("startup-error.log"), format!("{error}\n"));
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let body: Vec<u16> = format!("{}\n\n{error}", tr("Rustify couldn’t start:"))
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let title: Vec<u16> = tr("Rustify").encode_utf16().chain(Some(0)).collect();
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(body.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    #[cfg(not(windows))]
    eprintln!("Rustify couldn’t start: {error}");
}

#[test]
fn larger_monitors_get_a_larger_interface() {
    let at = |points: f32| (display_scale(points) * 100.).round() / 100.;
    assert_eq!([1080., 1440., 2160.].map(at), [1., 1.15, 1.41]);
    assert_eq!(at(768.), 1., "a small one keeps its points");
    assert_eq!(at(0.), 1., "and so does one of unknown size");
    assert_eq!(at(8640.), 1.5);
}

struct Desk {
    #[cfg(windows)]
    startup: Option<(Instant, autostart::Mode)>,
    #[cfg(windows)]
    setup_child: Option<std::process::Child>,
    dj: dj::PanelState,
    dj_access: Option<bool>,
    connect: connect::Receiver,
    media: Option<media::Media>,
    hotkeys: Option<hotkeys::Hotkeys>,
    pace: pace::Pace,
    jobs: Jobs,
    rx: mpsc::Receiver<Event>,
    /// Events that arrived while nobody saw the window.
    waiting: VecDeque<Event>,
    player: Player,
    audio: Arc<PlayerState>,
    local: Arc<PlayerState>,
    prefs: Preferences,
    extra: Extras,
    downloads: OfflineManifest,
    download: Option<offline::ActiveDownload>,
    presence: Option<discord::DiscordPresence>,
    route: Route,
    pages: Pages,
    loading: HashMap<Route, u64>,
    errors: HashMap<Route, &'static str>,
    serial: u64,
    likes: HashSet<String>,
    pending: Option<changes::Undo>,
    art: Art,
    movie: playback::Movie,
    mixer: mixer::Mixer,
    friends: friends::FriendsState,
    themes: themes::Themes,
    updater: updater::Updater,
    news: Option<updater::News>,
    v: View,
    look: Look,
    #[cfg(feature = "lab")]
    lab: lab::Lab,
}
