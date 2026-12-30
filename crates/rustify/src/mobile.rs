//! Touch layout for Android phones and tablets in compact orientations.
use super::*;
use menus::Menu;
use pages::Head;
use rust_glass::geometry::lerp;

/// Width below which desktop layouts use the narrow touch shell.
pub const MOBILE_MAX_W: f32 = 680.;
/// Android tablets also use the touch shell when their short edge is compact.
const ANDROID_TOUCH_MAX_W: f32 = 900.;
/// Keep tablet content comfortably readable while the header and navigation use full width.
const TABLET_CONTENT_MAX_W: f32 = 960.;
/// Width below which headers, rows, and settings stack vertically for narrow screens.
pub const NARROW_W: f32 = 540.;

const TOP_BAR_H: f32 = 56.;
const MINI_H: f32 = 60.;
const MINI_GAP: f32 = 6.;
const NAV_H: f32 = 62.;

pub fn is_mobile(ctx: &Context) -> bool {
    let s = ctx.screen;
    s.width() < MOBILE_MAX_W
        || (cfg!(target_os = "android") && s.width().min(s.height()) < ANDROID_TOUCH_MAX_W)
}

pub fn is_narrow(ui: &Ui) -> bool {
    ui.available_width() < NARROW_W
}

fn side_pad(w: f32) -> f32 {
    if w < 360. {
        12.
    } else {
        16.
    }
}

impl Desk {
    /// Handles the Android system Back button before drawing the mobile shell.
    fn mobile_back(&mut self, ctx: &mut Context) {
        if !ctx.input.take_back() {
            return;
        }
        if self.updater.visible() {
            self.updater.dismiss(ctx.time);
        } else if self.v.cover_view.is_some() {
            self.close_cover(ctx.time);
        } else if self.v.credits.is_some() {
            if let Some(m) = self.v.credits.as_mut() {
                if m.closing.is_none() {
                    m.closing = Some(ctx.time);
                }
            }
        } else if self.v.artist_modal.is_some() {
            if self
                .v
                .artist_modal
                .as_ref()
                .is_some_and(|m| m.closing_at.is_none())
            {
                self.close_artist_modal(ctx.time);
            }
        } else if self.dj.open {
            self.dj_escape(ctx);
        } else if ctx.close_popups() {
        } else if self.v.menu.is_none() && self.v.feed.is_some() {
            self.close_feed(ctx.time);
        } else if self.v.search_history_open || self.v.suggest_open {
            (self.v.search_history_open, self.v.suggest_open) = (false, false);
            ctx.set_focus(None);
        } else if self.v.pane != Pane::None {
            self.v.pane = Pane::None;
        } else if self.v.expanded {
            self.v.expanded = false;
            self.v.fullscreen = false;
        } else if !self.v.past.is_empty() {
            self.history_back();
        }
    }

    pub fn mobile_layout(&mut self, ctx: &mut Context) {
        self.mobile_back(ctx);
        let s = ctx.screen;
        let [safe_top, safe_bottom, safe_left, safe_right] = chrome::mobile_insets();
        let safe = Rect {
            min: vec2(s.left() + safe_left, s.top() + safe_top),
            max: vec2(s.right() - safe_right, s.bottom() - safe_bottom),
        };
        let pad = side_pad(safe.width());
        let content_w = (safe.width() - 2. * pad).min(TABLET_CONTENT_MAX_W);
        let content_left = safe.left() + (safe.width() - content_w) * 0.5;
        let has_mini = self.audio.now_playing.is_some();
        let expand = shell::player_slide(ctx, self.v.expanded);
        let pane_open = self.v.pane != Pane::None;
        if pane_open {
            self.v.last_pane = self.v.pane;
        }
        let pane_t = ctx
            .animate_bool(Id::new("mobile-pane"), pane_open, shell::SLIDE)
            .clamp(0., 1.);
        let nav_total = NAV_H + safe_bottom;
        let nav_rect = Rect {
            min: vec2(safe.left(), safe.bottom() - NAV_H),
            max: vec2(safe.right(), s.bottom()),
        };
        let glass_chrome = !css::spotify();
        let float_side = if glass_chrome { 12. } else { 8. };
        let mini_rect = rect(
            safe.left() + float_side,
            nav_rect.top() - MINI_GAP - MINI_H - if glass_chrome { 6. } else { 0. },
            (safe.width() - 2. * float_side).max(120.),
            MINI_H,
        );
        let bottom_reserve = if has_mini {
            nav_total + MINI_H + MINI_GAP + if glass_chrome { 14. } else { 6. }
        } else {
            nav_total + if glass_chrome { 10. } else { 0. }
        };

        self.v.floating = [
            if has_mini { mini_rect } else { Rect::default() },
            Rect::default(),
            Rect::default(),
            Rect::default(),
            Rect::default(),
        ];
        self.dj.anchor = dj::NOWHERE;
        self.v.library_typing = false;

        let chrome = (1. - expand * 2.).max(0.);
        if expand < 0.999 {
            let header = rect(safe.left(), safe.top(), safe.width(), TOP_BAR_H);
            let body = Rect {
                min: vec2(content_left, header.bottom()),
                max: vec2(content_left + content_w, s.bottom()),
            };
            self.content(
                ctx,
                body,
                chrome,
                (8., bottom_reserve + 18.),
                (8., bottom_reserve + 18.),
                (10., 40.),
                1.,
                0.,
            );
            self.mobile_header(ctx, header, pad, chrome);
            self.mobile_bottom_nav(ctx, nav_rect, safe, chrome, glass_chrome);
            if has_mini {
                self.mobile_mini_player(ctx, mini_rect, chrome, glass_chrome);
            }
        }

        if expand > 0.001 {
            self.mobile_stage(ctx, safe, s, expand);
        }
        if pane_t > 0.001 {
            let sheet = Rect {
                min: vec2(
                    safe.left(),
                    safe.top() + lerp(s.height() * 0.14, 0., pane_t),
                ),
                max: safe.max,
            };
            let mat = if css::spotify() {
                Material {
                    tint: Some(spotify::panel_color()),
                    shadow: 0.4,
                    ..Material::REGULAR
                }
            } else {
                Material {
                    dark_range: (0.06, 0.18),
                    ..ctx.theme.thick
                }
            };
            Panel::new("mobile-sheet", sheet)
                .order(Order::Window)
                .presence(pane_t)
                .padding(pad)
                .corner(if css::spotify() {
                    18.
                } else {
                    self.look.radius
                })
                .material(mat)
                .show(ctx, |ui| {
                    ui.opacity *= pane_t;
                    self.inspector(ui);
                });
        }

        self.recent_searches(ctx);
        self.library_menu(ctx);
        self.more_menu(ctx, safe.width());
        self.key_menu(ctx);
        self.tempo_menu(ctx);
        self.leave_mix(ctx);
    }

    fn mobile_header(&mut self, ctx: &mut Context, a: Rect, pad: f32, shown: f32) {
        if shown <= 0.001 {
            return;
        }
        let bg = if css::spotify() {
            css::active()
                .bg_top
                .unwrap_or(Color::BLACK)
                .fade(shown * 0.92)
        } else {
            Color::TRANSPARENT
        };
        if bg.a > 0.01 {
            let screen = ctx.screen;
            ctx.background().fill(
                rect(
                    screen.left(),
                    screen.top(),
                    screen.width(),
                    a.bottom() - screen.top(),
                ),
                0.,
                bg,
            );
        }
        region(ctx, "mobile-header", a, |ui| {
            ui.opacity = shown;
            let w = a.width();
            let route = self.route.clone();
            match route {
                Route::Home(_) => {
                    self.me(ui, sub(a, pad, 12., 32., 32.));
                    text_snug(
                        ui,
                        sub(a, pad + 42., 10., (w - 2. * pad - 166.).max(60.), 36.),
                        tr("Home"),
                        21.,
                        Weight::Bold,
                        WHITE,
                    );
                    let mut x = w - pad - 36.;
                    if icon(
                        ui,
                        "m-settings",
                        sub(a, x, 10., 36., 36.),
                        Icon::Gear,
                        tr("Settings"),
                        false,
                    ) {
                        self.go(Route::Settings);
                    }
                    if !cfg!(target_os = "android") {
                        x -= 40.;
                        if icon(
                            ui,
                            "m-themes",
                            sub(a, x, 10., 36., 36.),
                            Icon::Palette,
                            tr("Themes"),
                            false,
                        ) {
                            self.visit(Route::Themes);
                        }
                    }
                    x -= 40.;
                    if icon(
                        ui,
                        "m-recents",
                        sub(a, x, 10., 36., 36.),
                        Icon::Clock,
                        tr("Recents"),
                        false,
                    ) {
                        self.visit(Route::Recents(0));
                    }
                    x -= 40.;
                    if icon(
                        ui,
                        "m-friends",
                        sub(a, x, 10., 36., 36.),
                        Icon::People,
                        tr("Listening activity"),
                        self.v.pane == Pane::Friends,
                    ) {
                        self.flip(Pane::Friends);
                    }
                }
                Route::Search(_) => {
                    let field_w = (w - 2. * pad).max(120.);
                    ui.in_rect("m-search", sub(a, pad, 6., field_w, 44.), |ui| {
                        let usual = std::mem::replace(&mut ui.ctx.theme.control_height, 44.);
                        self.search_box(ui, field_w, tr("What do you want to play?"));
                        ui.ctx.theme.control_height = usual;
                    });
                }
                Route::Library(_) => {
                    self.me(ui, sub(a, pad, 12., 32., 32.));
                    text_snug(
                        ui,
                        sub(a, pad + 42., 10., (w - 2. * pad - 128.).max(60.), 36.),
                        tr("Your Library"),
                        20.,
                        Weight::Bold,
                        WHITE,
                    );
                    let mut x = w - pad - 36.;
                    let open = matches!(self.v.menu, Some(Menu::Create)) && !self.menu_leaves();
                    if icon(
                        ui,
                        "m-create",
                        sub(a, x, 10., 36., 36.),
                        Icon::Plus,
                        tr("Create playlist or folder"),
                        open,
                    ) {
                        self.popup(ui.ctx, Menu::Create);
                    }
                    x -= 40.;
                    if icon(
                        ui,
                        "m-lib-search",
                        sub(a, x, 10., 36., 36.),
                        Icon::Search,
                        tr("Search in Library"),
                        self.v.library_search,
                    ) {
                        self.search_library(ui.ctx, !self.v.library_search);
                    }
                }
                _ => {
                    let back = sub(a, pad - 4., 8., 40., 40.);
                    if icon(ui, "m-back", back, Icon::ChevronLeft, tr("Back"), false) {
                        if !self.v.past.is_empty() {
                            self.history_back();
                        } else {
                            self.visit(Route::home());
                        }
                    }
                    let title = match &route {
                        Route::Themes => tr("Themes"),
                        Route::Theme(_) => tr("Themes"),
                        Route::Settings => tr("Settings"),
                        Route::Recents(_) => tr("Recents"),
                        Route::Files => tr("Local files"),
                        Route::Profile => tr("Profile"),
                        _ => "",
                    };
                    if !title.is_empty() {
                        text_snug(
                            ui,
                            sub(a, pad + 44., 10., (w - 2. * pad - 92.).max(60.), 36.),
                            title,
                            19.,
                            Weight::Bold,
                            WHITE,
                        );
                    }
                    if !cfg!(target_os = "android")
                        && !matches!(route, Route::Themes | Route::Theme(_))
                    {
                        if icon(
                            ui,
                            "m-palette",
                            sub(a, w - pad - 36., 10., 36., 36.),
                            Icon::Palette,
                            tr("Themes"),
                            false,
                        ) {
                            self.visit(Route::Themes);
                        }
                    }
                }
            }
        });
    }

    fn mobile_mini_player(&mut self, ctx: &mut Context, a: Rect, shown: f32, glass: bool) {
        let audio = self.audio.clone();
        let Some(song) = audio.now_playing.as_ref() else {
            return;
        };
        if glass {
            let dense = Material {
                dark_range: (0.08, 0.24),
                ..ctx.theme.thick
            };
            Panel::new("mobile-mini", a)
                .order(Order::Bar)
                .padding(0.)
                .corner(18.)
                .material(dense)
                .presence(shown)
                .show(ctx, |ui| {
                    ui.opacity *= shown;
                    self.mobile_mini_player_inner(ui, a, song);
                });
        } else {
            let tint = self
                .cover_color(Some((&song.art, song.color)))
                .lerp(Color::hex(0x1b1b1b), 0.42);
            let mat = Material {
                tint: Some(tint),
                shadow: 0.35,
                ..Material::REGULAR
            };
            Panel::new("mobile-mini", a)
                .order(Order::Bar)
                .padding(0.)
                .corner(10.)
                .material(mat)
                .presence(shown)
                .show(ctx, |ui| {
                    ui.opacity *= shown;
                    ui.painter().stroke(a, 10., 1., Color::white(0.08));
                    self.mobile_mini_player_inner(ui, a, song);
                });
        }
    }

    fn mobile_mini_player_inner(&mut self, ui: &mut Ui, box_rect: Rect, song: &Track) {
        let w = box_rect.width();
        let art = sub(box_rect, 9., 9., 42., 42.);
        self.now_cover(ui, art);

        let right_w = 154.;
        let text_w = (w - 60. - right_w).max(40.);
        let tap = sub(box_rect, 0., 0., (w - right_w).max(60.), box_rect.height());
        let r = hit(ui, "m-expand", tap, tr("Expand player")).0;
        if r.clicked() {
            self.expand_player();
        } else if r.secondary_clicked {
            self.song_menu(ui.ctx);
        }
        let title = if song.title.is_empty() {
            tr("Untitled")
        } else {
            item_title(&song.uri, &song.title)
        };
        text(
            ui,
            sub(box_rect, 60., 11., text_w, 20.),
            title,
            13.5,
            Weight::Semibold,
            WHITE,
        );
        let sub_line = if song.explicit {
            explicit_badge(ui, sub(box_rect, 60., 32., 15., 16.));
            sub(box_rect, 79., 30., (text_w - 19.).max(10.), 18.)
        } else {
            sub(box_rect, 60., 30., text_w, 18.)
        };
        text(
            ui,
            sub_line,
            i18n::label(&song.artist_names),
            12.,
            Weight::Regular,
            MUTED,
        );

        let cy = box_rect.center().y - 18.;
        if icon(
            ui,
            "m-mini-previous",
            sub(box_rect, w - 150., cy + 2., 30., 32.),
            Icon::SkipBack,
            tr("Previous"),
            false,
        ) {
            self.skip(-1);
        }
        let busy = self.audio.audio_loading || self.v.pending_play.is_some();
        if play(
            ui,
            "m-mini-play",
            sub(box_rect, w - 112., cy, 36., 36.),
            self.audio.is_playing(),
            busy,
        ) {
            self.toggle();
        }
        if icon(
            ui,
            "m-mini-next",
            sub(box_rect, w - 72., cy + 2., 30., 32.),
            Icon::SkipForward,
            tr("Next"),
            false,
        ) {
            self.skip(1);
        }
        self.heart(
            ui,
            "m-mini-like",
            sub(box_rect, w - 36., cy + 2., 32., 32.),
            song,
            1.,
        );

        // Thin progress bar along the bottom edge, matching Spotify Android's mini-player.
        let ratio = if self.audio.duration_ms > 0 {
            (self.audio.position_ms as f32 / self.audio.duration_ms as f32).clamp(0., 1.)
        } else {
            0.
        };
        let track = rect(
            box_rect.left() + 10.,
            box_rect.bottom() - 3.5,
            (w - 20.).max(1.),
            2.5,
        );
        ui.painter()
            .fill(track, Corner::Capsule, Color::white(0.22));
        if ratio > 0.002 {
            let fill = rect(
                track.left(),
                track.top(),
                track.width() * ratio,
                track.height(),
            );
            let bar_color = if css::spotify() {
                WHITE
            } else {
                accent_color()
            };
            ui.painter().fill(fill, Corner::Capsule, bar_color);
        }
    }

    fn mobile_bottom_nav(
        &mut self,
        ctx: &mut Context,
        nav: Rect,
        safe: Rect,
        shown: f32,
        glass: bool,
    ) {
        if shown <= 0.001 {
            return;
        }
        let mut tabs = vec![
            (
                Icon::Home,
                "Home",
                Route::home(),
                matches!(self.route, Route::Home(_)),
            ),
            (
                Icon::Search,
                "Search",
                Route::Search(self.v.query.clone()),
                matches!(self.route, Route::Search(_)),
            ),
            (
                Icon::Books,
                "Library",
                Route::library(),
                matches!(self.route, Route::Library(_)),
            ),
        ];
        if !cfg!(target_os = "android") {
            tabs.push((
                Icon::Palette,
                "Themes",
                Route::Themes,
                matches!(self.route, Route::Themes | Route::Theme(_)),
            ));
        }
        let screen = ctx.screen;
        let base = if glass {
            ctx.theme
                .flat
                .unwrap_or_else(|| css::active().bg_top.unwrap_or(Color::BLACK))
        } else {
            css::active().bg_top.unwrap_or(Color::BLACK)
        };
        let edge_layer = ctx.layer(Id::new("mobile-nav-edge-bg"), Order::Bar);
        ctx.painter(edge_layer, screen).fill(
            rect(
                screen.left(),
                nav.top(),
                screen.width(),
                (screen.bottom() - nav.top()).max(0.),
            ),
            0.,
            base.fade(shown),
        );
        if glass {
            let pill_rect = rect(
                safe.left() + 12.,
                nav.top() - 2.,
                (safe.width() - 24.).max(160.),
                NAV_H - 6.,
            );
            let dense = Material {
                dark_range: (0.08, 0.22),
                ..ctx.theme.thick
            };
            Panel::new("mobile-nav", pill_rect)
                .order(Order::Bar)
                .padding(0.)
                .corner(pill_rect.height() * 0.5)
                .material(dense)
                .presence(shown)
                .show(ctx, |ui| {
                    ui.opacity *= shown;
                    self.mobile_nav_tabs(ui, pill_rect, &tabs, true);
                });
        } else {
            let layer = ctx.layer(Id::new("mobile-nav-bg"), Order::Bar);
            let top_fade = rect(screen.left(), nav.top() - 18., screen.width(), 18.);
            let mut p = ctx.painter(layer, screen);
            p.gradient(top_fade, 0., base.fade(0.), base.fade(shown), vec2(0., 1.));
            drop(p);
            region(
                ctx,
                "mobile-nav",
                rect(safe.left(), nav.top(), safe.width(), NAV_H),
                |ui| {
                    ui.opacity = shown;
                    self.mobile_nav_tabs(
                        ui,
                        rect(safe.left(), nav.top(), safe.width(), NAV_H),
                        &tabs,
                        false,
                    );
                },
            );
        }
    }

    fn mobile_nav_tabs(
        &mut self,
        ui: &mut Ui,
        a: Rect,
        tabs: &[(Icon, &str, Route, bool)],
        glass: bool,
    ) {
        let slot_w = a.width() / tabs.len() as f32;
        let mut go = None;
        for (i, (ic, label, route, on)) in tabs.iter().enumerate() {
            let b = sub(a, i as f32 * slot_w, 0., slot_w, a.height());
            let name = tr(label);
            let (r, h) = hit(ui, ("m-tab", *label), b, name);
            let t = ui
                .ctx
                .animate_bool(r.id.with("on"), *on, Tuning::SNAP)
                .clamp(0., 1.);
            if glass && t > 0.01 {
                let chip_r = b.shrink2(vec2(6., 5.));
                ui.painter()
                    .fill(chip_r, Corner::Capsule, Color::white(0.14 * t));
            }
            let c = if glass {
                if *on {
                    accent_color()
                } else {
                    muted_color().lerp(text_color(), h * 0.6)
                }
            } else if *on {
                WHITE
            } else {
                Color::white(0.68).lerp(WHITE, h * 0.32)
            };
            ui.painter().icon(
                vec2(b.center().x, b.top() + if glass { 21. } else { 22. }),
                22.,
                *ic,
                c,
            );
            center_snug(
                ui,
                rect(
                    b.left() + 2.,
                    b.top() + if glass { 35. } else { 37. },
                    b.width() - 4.,
                    18.,
                ),
                name,
                10.5,
                if *on { Weight::Bold } else { Weight::Medium },
                c,
            );
            if r.clicked() {
                go = Some(route.clone());
            }
        }
        if let Some(route) = go {
            self.visit(route);
        }
    }

    /// Full-screen Spotify Android-style Now Playing sheet.
    fn mobile_stage(&mut self, ctx: &mut Context, safe: Rect, screen: Rect, t: f32) {
        let audio = self.audio.clone();
        let song = audio.now_playing.as_ref();
        let top_bg = self.cover_color(song.map(|s| (&s.art, s.color)));
        let bottom_bg = if css::spotify() {
            Color::hex(0x0b0b0b)
        } else {
            Color::hex(0x090812)
        };
        let offset_y = (1. - t) * safe.height() * 0.12;
        if css::spotify() {
            ctx.background().gradient(
                screen,
                0.,
                top_bg.lerp(Color::BLACK, 0.28).fade(t),
                bottom_bg.fade(t),
                vec2(0., 1.),
            );
        } else {
            ctx.background().fill(screen, 0., Color::black(0.32 * t));
        }

        let area = safe.translate(vec2(0., offset_y));
        region(ctx, "mobile-stage", area, |ui| {
            ui.opacity = t;
            let pad = side_pad(area.width());
            let w = area.width() - 2. * pad;
            let top_y = area.top() + 8.;

            if icon(
                ui,
                "ms-down",
                rect(area.left() + pad - 4., top_y, 40., 40.),
                Icon::ChevronDown,
                tr("Close player"),
                false,
            ) {
                self.v.expanded = false;
                self.v.fullscreen = false;
            }
            let src = self.source_line();
            if !src.is_empty()
                && link_text_ex(
                    ui,
                    "ms-from",
                    rect(area.left() + pad + 42., top_y + 4., (w - 84.).max(40.), 32.),
                    &src,
                    13.,
                    Weight::Semibold,
                    WHITE,
                )
                .0
            {
                let uri = self.audio.context_uri.clone();
                if !uri.is_empty() {
                    self.v.expanded = false;
                    self.open(ui.ctx, &uri);
                }
            }
            if icon(
                ui,
                "ms-more",
                rect(area.right() - pad - 36., top_y, 40., 40.),
                Icon::Ellipsis,
                tr("More"),
                false,
            ) {
                self.song_menu(ui.ctx);
            }

            // Reserve space below artwork for title, seek bar, transport, and utility bar.
            let footer_h = 258.;
            let avail_art_h = (area.height() - 62. - footer_h - 16.).max(140.);
            let art_side = w.min(avail_art_h).min(380.);
            let art_top = top_y + 54. + (avail_art_h - art_side) * 0.4;
            let art = rect(
                area.center().x - art_side * 0.5,
                art_top,
                art_side,
                art_side,
            );
            self.now_art(ui, art);
            let r = hit(
                ui,
                "ms-art",
                art,
                if self.audio.is_on() {
                    tr("Pause")
                } else {
                    tr("Play")
                },
            )
            .0;
            if r.clicked() {
                self.toggle();
            } else if r.secondary_clicked {
                self.song_menu(ui.ctx);
            }

            let y = area.bottom() - footer_h;
            let title_x = area.left() + pad;
            let name = song.map_or(tr("Nothing playing"), |s| {
                if s.title.is_empty() {
                    tr("Untitled")
                } else {
                    item_title(&s.uri, &s.title)
                }
            });
            let l = clamp(ui, name, 22., Weight::Bold, (w - 48.).max(60.), 2);
            ui.painter()
                .text(vec2(title_x, y + (44. - l.size.y) * 0.5), &l, WHITE);
            if let Some(s) = song {
                let sub_r = rect(title_x, y + 48., (w - 48.).max(60.), 22.);
                let artist_r = if s.explicit {
                    explicit_badge(ui, sub(sub_r, 0., 2., 17., 18.));
                    sub(sub_r, 23., 0., (sub_r.width() - 23.).max(10.), 22.)
                } else {
                    sub_r
                };
                self.artist_line(ui, ui.make_id("ms-by"), artist_r, s, 15.5);
                self.heart(
                    ui,
                    "ms-like",
                    rect(area.right() - pad - 40., y + 18., 40., 40.),
                    s,
                    1.,
                );
            } else {
                text(
                    ui,
                    rect(title_x, y + 48., w, 22.),
                    tr("Press play for Liked Songs"),
                    14.5,
                    Weight::Regular,
                    MUTED,
                );
            }

            let speaking = song.is_some_and(|s| s.narration.is_some());
            if !speaking {
                self.progress(ui, rect(title_x, y + 82., w, 34.));
            }

            let mid = vec2(area.center().x, y + 150.);
            let busy = self.audio.audio_loading || self.v.pending_play.is_some();
            if play(
                ui,
                "ms-play",
                Rect::from_center_size(mid, Vec2::splat(64.)),
                self.audio.is_playing(),
                busy,
            ) {
                self.toggle();
            }
            let (shuffle, shuffles) = self.shuffle_look(true);
            let repeat = match self.audio.repeat {
                RepeatMode::Off => (Icon::Repeat, tr("Repeat is off")),
                RepeatMode::Context => (Icon::Repeat, tr("Repeating all")),
                RepeatMode::Track => (Icon::RepeatOne, tr("Repeating this song")),
            };
            let spread = (w * 0.43).clamp(112., 168.);
            let step_dx = (spread * 0.54).clamp(64., 90.);
            for dx in [-step_dx, step_dx] {
                let control = Rect::from_center_size(mid + vec2(dx, 0.), Vec2::splat(52.));
                ui.painter()
                    .fill(control, Corner::Capsule, Color::white(0.10));
                ui.painter().stroke(control, 26., 1., Color::white(0.08));
            }
            for (dx, ic, label, on, hit_sz) in [
                (-spread, shuffle, shuffles, self.audio.shuffle, 42.),
                (-step_dx, Icon::SkipBack, tr("Previous"), false, 52.),
                (step_dx, Icon::SkipForward, tr("Next"), false, 52.),
                (
                    spread,
                    repeat.0,
                    repeat.1,
                    self.audio.repeat != RepeatMode::Off,
                    42.,
                ),
            ] {
                if icon(
                    ui,
                    ("ms-ctl", dx as i32),
                    Rect::from_center_size(mid + vec2(dx, 0.), Vec2::splat(hit_sz)),
                    ic,
                    label,
                    on,
                ) {
                    match ic {
                        Icon::Shuffle | Icon::SmartShuffle => self.toggle_shuffle_active(),
                        Icon::Backward | Icon::SkipBack => self.skip(-1),
                        Icon::Forward | Icon::SkipForward => self.skip(1),
                        _ => self.cycle_repeat_active(),
                    }
                }
            }

            let util_y = y + 206.;
            if icon(
                ui,
                "ms-devices",
                rect(title_x, util_y, 42., 42.),
                Icon::Connect,
                tr("Devices"),
                self.v.pane == Pane::Connect,
            ) {
                self.flip(Pane::Connect);
            }
            if self.dj_access == Some(true) {
                self.dj_button(ui, rect(area.center().x - 20., util_y + 1., 40., 40.));
            }
            if icon(
                ui,
                "ms-lyrics",
                rect(area.right() - pad - 88., util_y, 42., 42.),
                Icon::Lyrics,
                tr("Lyrics"),
                self.v.pane == Pane::Lyrics,
            ) {
                self.flip(Pane::Lyrics);
            }
            if icon(
                ui,
                "ms-queue",
                rect(area.right() - pad - 42., util_y, 42., 42.),
                Icon::MusicQueue,
                tr("Queue"),
                self.v.pane == Pane::Queue,
            ) {
                self.flip(Pane::Queue);
            }
        });
    }

    /// Mobile "Your Library" page content (replaces desktop sidebar on phones).
    pub fn mobile_library_page(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        ui.spacing = 8.;
        if self.v.library_search {
            let a = row(ui, 42.);
            self.library_field(ui, a, w, 1.);
        }
        let chip_slot = ui.allocate(vec2(w, 0.));
        let chips_h = self.kinds(ui, rect(chip_slot.left(), chip_slot.top(), w, 64.));
        ui.space(chips_h + 4.);

        let bar = row(ui, 36.);
        let sort = tr(LibrarySort::ALL[self.extra.library_sort as usize].1);
        let sw = (ui.ctx.measure(sort, 13.5, Weight::Semibold).x + 30.).min(w * 0.65);
        let sr = sub(bar, 0., 0., sw, 36.);
        let (r, h) = hit(ui, "m-sort", sr, tr("Sort and view"));
        let color = muted_color().lerp(text_color(), h);
        ui.painter()
            .icon(vec2(sr.left() + 10., sr.center().y), 16., Icon::Sort, color);
        text_snug(
            ui,
            sub(sr, 26., 0., sw - 26., 36.),
            sort,
            13.5,
            Weight::Semibold,
            color,
        );
        self.v.library_sort = sr;
        if r.clicked() {
            ui.ctx.toggle_popup(Self::sort_id());
        }
        if icon(
            ui,
            "m-view",
            sub(bar, w - 36., 0., 36., 36.),
            self.extra.library_view.icon(),
            tr("View as"),
            false,
        ) {
            self.extra.library_view = match self.extra.library_view {
                LibraryView::Grid => LibraryView::List,
                _ => LibraryView::Grid,
            };
            self.save();
        }

        let Some(items) = self.found(false) else {
            let sp = row(ui, 120.);
            spinner(ui, sp.center(), 1.);
            return;
        };
        if self.extra.library_view == LibraryView::Grid {
            let wish = if w < 380. { 132. } else { 150. };
            self.covers(ui, &items, wish);
        } else {
            let mut open = None;
            for (n, i) in items.iter().enumerate() {
                let b = row(ui, 64.);
                let label = if i.kind == LibraryKind::LikedSongs {
                    tr("Liked Songs")
                } else {
                    &i.name
                };
                let (r, h) = hit_line(ui, ("m-lib-item", &i.uri, n), b, label);
                ui.painter().fill(b, 10., Color::white(0.06 * h));
                let round = i.kind == LibraryKind::Artist;
                let art = sub(b, 4., 6., 52., 52.);
                if i.kind == LibraryKind::LikedSongs {
                    let white = always_white(ui.ctx);
                    let mut p = ui.painter();
                    p.gradient(
                        art,
                        6.,
                        Color::hex(0x450af5),
                        Color::hex(0x8e8ee5),
                        vec2(1., 1.),
                    );
                    p.icon(art.center(), 24., Icon::Heart, white);
                } else if i.kind == LibraryKind::Folder {
                    folder_art(ui, art);
                } else {
                    self.cover(
                        ui,
                        art,
                        &i.art,
                        round,
                        if round { Icon::User } else { Icon::Music },
                    );
                }
                text(
                    ui,
                    sub(b, 68., 11., (b.width() - 74.).max(40.), 22.),
                    label,
                    15.,
                    Weight::Semibold,
                    if self.current(&i.uri) {
                        accent_color()
                    } else {
                        text_color()
                    },
                );
                text(
                    ui,
                    sub(b, 68., 34., (b.width() - 74.).max(40.), 18.),
                    &library::item_line(i),
                    12.5,
                    Weight::Regular,
                    muted_color(),
                );
                if r.clicked() {
                    open = library::item_route(i);
                }
            }
            if let Some(route) = open {
                self.go(route);
            }
        }
        ui.space(16.);
    }

    /// Spotify Android-style stacked header for playlists, albums, artists, and shows.
    pub fn mobile_head(&mut self, ui: &mut Ui, h: &Head, order: Option<&[usize]>) {
        let w = ui.available_width();
        let art_z = (w * 0.56).clamp(148., 232.).round();
        let art_row = row(ui, art_z + 12.);
        let art = rect(
            art_row.center().x - art_z * 0.5,
            art_row.top() + 4.,
            art_z,
            art_z,
        );
        self.hero_cover(
            ui,
            art,
            h.art,
            h.round,
            if h.liked { Icon::Heart } else { Icon::Music },
        );
        ui.space(6.);

        let title_l = clamp(
            ui,
            h.title,
            24.,
            Weight::Bold,
            w - if h.verified { 28. } else { 0. },
            2,
        );
        let t_row = row(ui, title_l.size.y + 4.);
        mark_heading(ui, t_row, h.title);
        ui.painter().text(t_row.min, &title_l, text_color());
        if h.verified {
            verified_badge(
                ui,
                vec2(
                    t_row.left() + title_l.size.x.min(w - 28.) + 14.,
                    t_row.center().y,
                ),
                18.,
            );
        }
        if !h.text.is_empty() {
            let desc = clamp(ui, &h.text, 13., Weight::Regular, w, 2);
            let d_row = row(ui, desc.size.y + 2.);
            ui.painter().text(d_row.min, &desc, muted_color());
        }
        let info = row(ui, 22.);
        let mut x = 0.;
        if !h.artists.is_empty() {
            let t = Track {
                artists: h.artists.to_vec(),
                ..Default::default()
            };
            x = ui
                .ctx
                .measure(
                    &h.artists
                        .iter()
                        .map(|a| a.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    13.5,
                    Weight::Semibold,
                )
                .x
                .min(w * 0.65);
            self.artist_line_in(
                ui,
                ui.make_id("m-by"),
                sub(info, 0., 0., x + 2., 22.),
                &t,
                13.5,
                Weight::Semibold,
                WHITE,
            );
        } else if !h.owner.is_empty() {
            x = ui
                .ctx
                .measure(h.owner, 13.5, Weight::Semibold)
                .x
                .min(w * 0.65);
            if link_text_ex(
                ui,
                "m-owner",
                sub(info, 0., 0., x + 1., 22.),
                h.owner,
                13.5,
                Weight::Semibold,
                WHITE,
            )
            .0
            {
                self.go(Route::User(format!("spotify:user:{}", h.owner_id)));
            }
        }
        if x > 0. && !h.facts.is_empty() {
            text(
                ui,
                sub(info, x, 0., 16., 22.),
                " • ",
                13.,
                Weight::Regular,
                MUTED,
            );
            x += 14.;
        }
        if !h.facts.is_empty() {
            text(
                ui,
                sub(info, x, 0., (w - x).max(20.), 22.),
                &h.facts.join(" • "),
                13.,
                Weight::Regular,
                MUTED,
            );
        }
        ui.space(6.);
        let act_row = row(ui, 52.);
        let end = self.actions(ui, act_row, h, order);
        self.v.head_actions = Rect {
            min: act_row.min + vec2(end + 8., 0.),
            max: act_row.max,
        };
        ui.space(8.);
    }
}

impl Rustify {
    /// Mobile-friendly login and proxy screen.
    pub(crate) fn login_screen_mobile(&mut self, ctx: &mut Context, t: f32) {
        use updater::{update_primary, update_secondary};
        let [safe_top, safe_bottom, safe_left, safe_right] = chrome::mobile_insets();
        let screen = Rect {
            min: vec2(
                ctx.screen.left() + safe_left + 16.,
                ctx.screen.top() + safe_top + 20.,
            ),
            max: vec2(
                ctx.screen.right() - safe_right - 16.,
                ctx.screen.bottom() - safe_bottom - 20.,
            ),
        };
        let w = screen.width().min(440.);
        let h = screen.height().min(540.);
        let card = Rect::from_center_size(screen.center(), vec2(w, h));
        Panel::new("sign-m", card)
            .corner(24.)
            .padding(24.)
            .presence(t)
            .show(ctx, |ui| {
                let a = ui.available();
                let inner_w = a.width();
                if let Some(form) = &mut self.proxy {
                    welcome_header(ui, tr("Proxy settings"), "", t, false);
                    let typing = form.typing;
                    ui.space(96.);
                    ScrollArea::new()
                        .id("m-proxy")
                        .height((a.height() - 210.).max(120.))
                        .show(ui, |ui| {
                            let type_row = row(ui, 28.);
                            text_snug(ui, type_row, tr("Proxy type"), 14.5, Weight::Medium, WHITE);
                            let mode_r = row(ui, 40.);
                            form.mode(ui, mode_r);
                            ui.space(6.);
                            form.fields(ui);
                        });
                    let primary = rect(a.left(), a.bottom() - 102., inner_w, 46.);
                    let secondary = rect(a.left(), a.bottom() - 48., inner_w, 42.);
                    let applied = ui.add_enabled(form.ready(), |ui| {
                        update_primary(ui, primary, tr("Apply and reconnect"), false, 0., false)
                    }) && form.apply(ui.ctx);
                    if applied
                        || update_secondary(ui, secondary, tr("Cancel"))
                        || !typing && ui.ctx.input.take_key(Key::Escape)
                    {
                        self.proxy = None;
                    }
                    if applied && !(signed_out().exists() && matches!(self.auth, Auth::Start(_))) {
                        self.connect(self.auth_device && login::load_stored_session().is_none());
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
                        let code_box = sub(a, 0., 130., inner_w, 72.);
                        surface(ui, code_box, 18., 0.25);
                        center_snug(ui, code_box.shrink(8.), code, 34., Weight::Bold, ACCENT);
                        center_snug(
                            ui,
                            sub(a, 0., 212., inner_w, 26.),
                            base,
                            13.5,
                            Weight::Medium,
                            WHITE,
                        );
                        let secs = end.saturating_duration_since(Instant::now()).as_secs();
                        center_snug(
                            ui,
                            sub(a, 0., 244., inner_w, 24.),
                            &tf(
                                "Waiting for approval  ·  {time}",
                                &[("time", &format!("{}:{:02}", secs / 60, secs % 60))],
                            ),
                            13.,
                            Weight::Medium,
                            MUTED,
                        );
                        ui.ctx.request_repaint_after(Duration::from_millis(250));
                        let primary = rect(a.left(), a.bottom() - 104., inner_w, 48.);
                        let secondary = rect(a.left(), a.bottom() - 48., inner_w, 42.);
                        if update_primary(ui, primary, tr("Open in browser"), false, 0., false)
                            && url.starts_with("https://")
                        {
                            ui.ctx
                                .host_commands
                                .push(rust_glass::context::HostCommand::OpenUrl(url.clone()));
                        }
                        if update_secondary(ui, secondary, tr("Cancel"))
                            || ui.ctx.input.take_key(Key::Escape)
                        {
                            if let Some(task) = self.task.take() {
                                task.abort();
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
                            sub(a, 0., 160., inner_w, 30.),
                            tr("Sign in through your browser"),
                            17.,
                            Weight::Semibold,
                            WHITE,
                        );
                        let note = clamp(
                            ui,
                            tr("Use a one-time code to link this device to Spotify."),
                            13.5,
                            Weight::Regular,
                            inner_w - 8.,
                            2,
                        );
                        ui.painter().text(
                            vec2(a.center().x - note.size.x * 0.5, a.top() + 196.),
                            &note,
                            muted_color(),
                        );
                        let primary = rect(
                            a.left(),
                            a.bottom() - if retry { 150. } else { 104. },
                            inner_w,
                            48.,
                        );
                        if update_primary(ui, primary, tr("Sign in with Spotify"), false, 0., false)
                        {
                            self.connect(true);
                        }
                        if retry {
                            let secondary = rect(a.left(), a.bottom() - 94., inner_w, 42.);
                            if update_secondary(ui, secondary, tr("Retry")) {
                                if self.auth_device || login::load_stored_session().is_none() {
                                    self.connect(true);
                                } else {
                                    self.connect(false);
                                }
                            }
                        }
                    }
                    _ => {
                        welcome_header(ui, tr("Rustify"), tr("Connecting to Spotify…"), t, true);
                        ui.in_rect(
                            "m-busy",
                            sub(a, inner_w * 0.5 - 14., 200., 28., 28.),
                            |ui| ui.spinner(),
                        );
                        ui.ctx.request_repaint_after(Duration::from_millis(100));
                    }
                }
                if !matches!(self.auth, Auth::Waiting { .. }) {
                    let label = tr("Proxy settings");
                    let size = (ui.ctx.measure(label, 14., Weight::Semibold).x + 36.).min(inner_w);
                    if pill(
                        ui,
                        "m-proxy-settings",
                        rect(a.center().x - size * 0.5, a.bottom() - 42., size, 36.),
                        label,
                        None,
                        false,
                    ) {
                        self.proxy = Some(proxy::Form::default());
                    }
                }
            });
    }
}
