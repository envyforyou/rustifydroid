//! The choice between the two versions of the interface, on the first start and in Settings.
use super::*;
use rust_glass::accessibility::Role;

/// A version in a few strokes.
fn preview(ui: &mut Ui, a: Rect, skin: Skin) {
    on_color(ui, |ui| preview_dark(ui, a, skin))
}
fn preview_dark(ui: &mut Ui, a: Rect, skin: Skin) {
    let k = a.width() / 100.;
    let at = |x: f32, y: f32, w: f32, h: f32| sub(a, x * k, y * k, w * k, h * k);
    let line = Color::white(0.32);
    let mut p = ui.painter();
    match skin {
        Skin::Spotify => {
            let panel = Color::hex(0x121212);
            p.fill(a, 6., Color::hex(0));
            p.fill(at(40., 2.5, 26., 4.), Corner::Capsule, Color::hex(0x2a2a2a));
            p.fill(at(34., 2.5, 4., 4.), Corner::Capsule, Color::hex(0x2a2a2a));
            p.fill(at(2., 9., 20., 40.), 3., panel);
            p.fill(at(24., 9., 74., 40.), 3., panel);
            p.gradient(
                at(24., 9., 74., 22.),
                3.,
                Color::hex(0x3f6db5),
                panel,
                vec2(0., 1.),
            );
            p.fill(at(28., 13., 13., 13.), 2., Color::hex(0x8fb4e8));
            p.fill(at(44., 19., 30., 5.), 2., Color::WHITE);
            p.fill(at(28., 29., 5., 5.), Corner::Capsule, Color::hex(0x1ed760));
            for n in 0..3 {
                p.fill(at(28., 37. + n as f32 * 4., 40., 1.4), 1., line);
            }
            for n in 0..5 {
                p.fill(
                    at(4., 12. + n as f32 * 7., 5., 5.),
                    1.5,
                    Color::hex(0x3a3a3a),
                );
                p.fill(at(11., 13.8 + n as f32 * 7., 8., 1.4), 1., line);
            }
            p.fill(at(36., 55.5, 28., 1.), 1., line);
            p.fill(at(48., 50.7, 3.6, 3.6), Corner::Capsule, Color::WHITE);
            p.fill(at(3., 51., 6., 6.), 1.5, Color::hex(0x8fb4e8));
        }
        Skin::Apple => {
            p.fill(a, 6., Color::hex(0x1c2a3a));
            p.fill(at(0., 0., 22., 60.), 6., Color::white(0.07));
            for n in 0..6 {
                p.fill(at(4., 11. + n as f32 * 5.6, 2.6, 2.6), 1., apple::BLUE);
                p.fill(at(8.5, 11.6 + n as f32 * 5.6, 9., 1.4), 1., line);
            }
            // Whoever is signed in, at the bottom.
            p.fill(
                at(3.4, 52.4, 3.8, 3.8),
                Corner::Capsule,
                Color::hex(0x568ae0),
            );
            p.fill(at(8.5, 53.6, 9., 1.4), 1., line);
            p.fill(at(27., 7., 18., 18.), 2., Color::hex(0x568ae0));
            p.fill(at(49., 10., 26., 3.), 1., Color::WHITE);
            p.fill(at(49., 15., 18., 2.), 1., line);
            p.fill(at(49., 20., 13., 4.4), Corner::Capsule, Color::WHITE);
            for n in 0..4 {
                p.fill(at(27., 30. + n as f32 * 5., 66., 0.4), 0., line);
                p.fill(at(27., 31.8 + n as f32 * 5., 28., 1.4), 1., line);
            }
            p.fill(
                at(36., 50., 50., 6.4),
                Corner::Capsule,
                Color::hex(0x4a586d),
            );
            p.fill(at(40., 51.8, 2.6, 2.6), Corner::Capsule, Color::WHITE);
        }
        Skin::Glass => {
            let glass = Color::white(0.15);
            p.gradient(
                a,
                6.,
                Color::hex(0x6d55b8),
                Color::hex(0x1b1a3a),
                vec2(0.4, 1.),
            );
            p.fill(at(3., 3., 22., 42.), 5., glass);
            p.fill(at(28., 3., 8., 4.), Corner::Capsule, glass);
            p.fill(at(44., 3., 36., 4.), Corner::Capsule, Color::white(0.24));
            p.fill(at(93., 3., 4., 4.), Corner::Capsule, Color::hex(0xe7beff));
            p.fill(at(28., 12., 13., 13.), 3., Color::hex(0xe7beff));
            p.fill(at(44., 14., 28., 4.), 2., Color::WHITE);
            for n in 0..5 {
                if n < 4 {
                    p.fill(at(28., 29. + n as f32 * 4.4, 52., 1.4), 1., line);
                }
                p.fill(at(6., 6. + n as f32 * 7.6, 5., 5.), 1.5, Color::white(0.24));
                p.fill(at(13., 7.8 + n as f32 * 7.6, 9., 1.4), 1., line);
            }
            p.fill(at(3., 48., 94., 9.), 5., Color::white(0.24));
            p.fill(at(4.5, 49.5, 6., 6.), 2., Color::hex(0xe7beff));
            p.fill(at(47.3, 49.8, 5.4, 5.4), Corner::Capsule, Color::WHITE);
            p.fill(at(78., 51.8, 15., 1.4), 1., line);
        }
    }
}
/// Width of one of the versions in `w`.
fn card_width(w: f32) -> f32 {
    let n = Skin::ALL.len() as f32;
    (w - 16. * (n - 1.)) / n
}
/// Mobile phone-proportioned preview mockup for theme cards.
fn preview_mobile(ui: &mut Ui, a: Rect, skin: Skin) {
    on_color(ui, |ui| {
        let k = a.width() / 56.;
        let at = |x: f32, y: f32, w: f32, h: f32| sub(a, x * k, y * k, w * k, h * k);
        let h_pt = a.height() / k;
        let line = Color::white(0.32);
        let mut p = ui.painter();
        match skin {
            Skin::Spotify => {
                p.fill(a, 10., Color::hex(0x090909));
                p.gradient(
                    at(0., 0., 56., 28.),
                    10.,
                    Color::hex(0x2e64b8),
                    Color::hex(0x090909),
                    vec2(0., 1.),
                );
                p.fill(at(5., 7., 6., 6.), Corner::Capsule, Color::hex(0x9fc2f0));
                p.fill(at(14., 8.5, 18., 3.), Corner::Capsule, Color::WHITE);
                p.fill(at(5., 18., 22., 13.), 3., Color::hex(0x242424));
                p.fill(at(29., 18., 22., 13.), 3., Color::hex(0x242424));
                p.fill(at(5., 35., 13., 13.), 2.5, Color::hex(0x8fb4e8));
                p.fill(at(21., 38., 28., 2.4), Corner::Capsule, Color::WHITE);
                p.fill(at(21., 42.5, 20., 1.8), Corner::Capsule, line);
                // Floating cover-tinted mini player + bottom nav bar.
                p.fill(at(3., h_pt - 24., 50., 10.), 3., Color::hex(0x2d486e));
                p.fill(at(5.5, h_pt - 22., 6., 6.), 1.5, Color::hex(0x8fb4e8));
                p.fill(at(14., h_pt - 20.2, 22., 2.), Corner::Capsule, Color::WHITE);
                p.fill(
                    at(45.5, h_pt - 21., 4.2, 4.2),
                    Corner::Capsule,
                    Color::hex(0x1ed760),
                );
                p.fill(at(5., h_pt - 15., 28., 1.), Corner::Capsule, Color::WHITE);
                for n in 0..4 {
                    p.fill(
                        at(8. + n as f32 * 12.2, h_pt - 8.5, 4.2, 4.2),
                        1.,
                        if n == 0 { Color::WHITE } else { line },
                    );
                }
            }
            Skin::Glass => {
                p.gradient(
                    a,
                    10.,
                    Color::hex(0x6d55b8),
                    Color::hex(0x181734),
                    vec2(0.3, 1.),
                );
                p.fill(at(5., 7., 6., 6.), Corner::Capsule, Color::hex(0xe7beff));
                p.fill(at(14., 8.5, 18., 3.), Corner::Capsule, Color::WHITE);
                p.fill(at(5., 18., 46., 18.), 5., Color::white(0.18));
                p.fill(at(9., 22., 10., 10.), 2.5, Color::hex(0xe7beff));
                p.fill(at(22., 24., 22., 2.4), Corner::Capsule, Color::WHITE);
                p.fill(at(22., 28., 14., 1.8), Corner::Capsule, line);
                // Frosted glass mini-player & bottom capsule nav.
                p.fill(at(4., h_pt - 25., 48., 10.), 5., Color::white(0.22));
                p.stroke(at(4., h_pt - 25., 48., 10.), 5., 0.8, Color::white(0.32));
                p.fill(at(7., h_pt - 23., 6., 6.), 2., Color::hex(0xe7beff));
                p.fill(at(44., h_pt - 22., 4.2, 4.2), Corner::Capsule, Color::WHITE);
                p.fill(
                    at(4., h_pt - 12., 48., 9.),
                    Corner::Capsule,
                    Color::white(0.20),
                );
                p.stroke(
                    at(4., h_pt - 12., 48., 9.),
                    Corner::Capsule,
                    0.8,
                    Color::white(0.28),
                );
            }
            Skin::Apple => {
                p.gradient(
                    a,
                    10.,
                    Color::hex(0x233852),
                    Color::hex(0x131720),
                    vec2(0., 1.),
                );
                p.fill(at(5., 7., 22., 3.2), Corner::Capsule, Color::WHITE);
                p.fill(at(5., 16., 21., 21.), 3.5, Color::hex(0x568ae0));
                p.fill(at(29., 16., 22., 21.), 3.5, Color::hex(0x3a64a8));
                p.fill(at(5., 41., 46., 1.8), Corner::Capsule, line);
                p.fill(at(5., 45.5, 34., 1.8), Corner::Capsule, line);
                // Floating glass capsule bar.
                p.fill(at(4., h_pt - 25., 48., 10.), 5., Color::white(0.18));
                p.fill(at(7., h_pt - 23., 6., 6.), 2., Color::hex(0x568ae0));
                p.fill(at(44., h_pt - 22., 4.2, 4.2), Corner::Capsule, Color::WHITE);
                p.fill(
                    at(4., h_pt - 12., 48., 9.),
                    Corner::Capsule,
                    Color::white(0.14),
                );
                p.fill(at(10., h_pt - 9., 5., 3.), Corner::Capsule, apple::BLUE);
            }
        }
        p.stroke(a, 10., 1., Color::white(0.12));
    })
}

/// How tall [`cards`] are when they get `w`.
pub fn cards_height(w: f32) -> f32 {
    if w < 640. {
        let n = Skin::ALL.len() as f32;
        n * 116. + (n - 1.) * 12.
    } else {
        (card_width(w) - 24.) * 0.6 + 106.
    }
}
/// Theme version cards: stacked horizontally on phones, side-by-side on wide screens.
pub fn cards(ui: &mut Ui, a: Rect, on: Option<Skin>) -> Option<Skin> {
    let stacked = a.width() < 640.;
    let mut picked = None;
    for (n, (skin, name)) in Skin::ALL.into_iter().enumerate() {
        let b = if stacked {
            sub(a, 0., n as f32 * 128., a.width(), 116.)
        } else {
            let w = card_width(a.width());
            sub(a, n as f32 * (w + 16.), 0., w, a.height())
        };
        let what = match skin {
            Skin::Spotify => tr("Looks like the desktop app. Lightest on the GPU."),
            Skin::Glass => tr("Blurred glass over the artwork."),
            Skin::Apple => tr("Looks like Music on a Mac."),
        };
        let (r, h) = hit_line(ui, ("skin", n), b, name);
        if let Some(node) = ui.ctx.access_edit(r.id) {
            node.label = format!("{name}. {what}");
            // Nothing is chosen on the first start.
            if on.is_some() {
                node.role = Role::RadioButton;
                node.toggled(on == Some(skin));
            }
        }
        let t = ui
            .ctx
            .animate_bool(r.id.with("on"), on == Some(skin), Tuning::SNAP);
        let accent = match skin {
            Skin::Spotify => SPOTIFY_GREEN,
            Skin::Apple => apple::BLUE,
            Skin::Glass => accent_color(),
        };
        ui.painter().fill(b, 16., Color::white(0.06 + 0.05 * h));
        ui.painter().stroke(
            b,
            16.,
            1. + t,
            Color::white(0.10).lerp(accent, t.max(h * 0.45)),
        );
        if stacked {
            let pic = sub(b, 12., 10., 62., 96.);
            preview_mobile(ui, pic, skin);
            let tx = 88.;
            let tw = (b.width() - tx - 42.).max(60.);
            text(ui, sub(b, tx, 20., tw, 24.), name, 17., Weight::Bold, WHITE);
            let l = clamp(ui, what, 13., Weight::Regular, tw, 3);
            ui.painter()
                .text(vec2(b.left() + tx, b.top() + 48.), &l, muted_color());
            let badge =
                Rect::from_center_size(vec2(b.right() - 24., b.center().y), Vec2::splat(22.));
            if t > 0.05 {
                ui.painter().fill(badge, Corner::Capsule, accent.fade(t));
                ui.painter()
                    .icon(badge.center(), 13., Icon::Check, Color::BLACK);
            } else {
                ui.painter()
                    .icon(badge.center(), 18., Icon::ChevronRight, muted_color());
            }
        } else {
            let w = b.width();
            let pic = sub(b, 12., 12., w - 24., (w - 24.) * 0.6);
            preview(ui, pic, skin);
            text(
                ui,
                sub(b, 14., pic.height() + 20., w - 28., 24.),
                name,
                16.,
                Weight::Bold,
                WHITE,
            );
            let l = clamp(ui, what, 13., Weight::Regular, w - 28., 3);
            ui.painter()
                .text(vec2(b.left() + 14., pic.bottom() + 34.), &l, muted_color());
        }
        if r.clicked() {
            picked = Some(skin)
        }
    }
    picked
}
/// The first thing a new listener sees.
pub fn choose(ctx: &mut Context) -> Option<Skin> {
    let [safe_top, safe_bottom, safe_left, safe_right] = chrome::mobile_insets();
    let s = Rect {
        min: vec2(ctx.screen.left() + safe_left, ctx.screen.top() + safe_top),
        max: vec2(
            ctx.screen.right() - safe_right,
            ctx.screen.bottom() - safe_bottom,
        ),
    };
    let mobile = s.width() < 680.;
    let side = if mobile { 16. } else { 32. };
    let w = (s.width() - 2. * side).min(if mobile { 460. } else { 1040. });
    let h = cards_height(w);
    let total_h = h + if mobile { 96. } else { 104. };
    if mobile && total_h + 32. > s.height() {
        let mut picked = None;
        let area = Rect {
            min: s.min + vec2((s.width() - w) * 0.5, 16.),
            max: s.max - vec2((s.width() - w) * 0.5, 16.),
        };
        region(ctx, "choose-skin", area, |ui| {
            ScrollArea::new()
                .id("choose-skin-scroll")
                .height(area.height())
                .show(ui, |ui| {
                    let (title, note) = (
                        tr("How should Rustify look?"),
                        tr("You can switch at any time on the Themes page."),
                    );
                    let a = row(ui, 38.);
                    mark_heading(ui, a, title);
                    center_snug(ui, a, title, 26., Weight::Bold, WHITE);
                    let b = row(ui, 26.);
                    center_snug(ui, b, note, 13.5, Weight::Regular, MUTED);
                    ui.space(18.);
                    let c = row(ui, h);
                    picked = cards(ui, c, None);
                });
        });
        return picked;
    }
    let area = Rect::from_center_size(s.center(), vec2(w, total_h));
    region(ctx, "choose-skin", area, |ui| {
        let (title, note) = (
            tr("How should Rustify look?"),
            tr("You can switch at any time on the Themes page."),
        );
        let (a, b) = (sub(area, 0., 0., w, 44.), sub(area, 0., 46., w, 24.));
        mark_heading(ui, a, title);
        center_snug(
            ui,
            a,
            title,
            if mobile { 26. } else { 32. },
            Weight::Bold,
            WHITE,
        );
        if let Some(n) = ui.access(ui.make_id("note"), Role::Label, b) {
            n.label(note);
        }
        center_snug(
            ui,
            b,
            note,
            if mobile { 13.5 } else { 15. },
            Weight::Regular,
            MUTED,
        );
        cards(
            ui,
            sub(area, 0., if mobile { 88. } else { 104. }, w, h),
            None,
        )
    })
}
/// Remembers the choice of somebody who has not signed in yet. Afterwards [`Desk::save`] does.
pub fn store(skin: Skin) {
    store_to(&user_data::data_dir().join("interface.json"), skin)
}

fn store_to(path: &std::path::Path, skin: Skin) {
    let old = user_data::read_settings(path);
    let mut all = old
        .as_ref()
        .and_then(|b| serde_json::from_slice::<serde_json::Map<_, _>>(b).ok())
        .unwrap_or_else(|| {
            // What cannot be read is kept, like [`Desk::new`] does.
            if old.is_some() {
                let _ = std::fs::copy(path, path.with_extension("json.bak"));
            }
            Default::default()
        });
    all.insert("skin".into(), serde_json::json!(skin));
    let _ = user_data::write_settings(path, serde_json::Value::Object(all).to_string().as_bytes());
}

impl Desk {
    pub fn set_skin(&mut self, ctx: &mut Context, skin: Skin) {
        self.use_theme_named(ctx, themes::official(skin))
    }
    pub fn show_skin(&mut self, ctx: &mut Context, skin: Skin) {
        self.extra.skin = Some(skin);
        css::set_skin(skin);
        fonts(ctx, skin);
        self.look = Look::of(skin);
        self.look.apply(ctx);
        if apple::Place::of(&self.route).is_some() {
            // Only that version has these pages.
            self.switch(Route::home())
        }
        // Only one of the two keeps blurred covers.
        self.art.clear(ctx);
        ctx.close_popups();
        // The page this was chosen on would vanish under them.
        if self.v.pane == Pane::Lyrics {
            self.v.pane = Pane::None
        }
        ctx.request_repaint()
    }
}

#[test]
fn a_choice_before_signing_in_keeps_the_other_settings() {
    let dir = std::env::temp_dir().join(format!("rustify-skin-test-{}", std::process::id()));
    let path = dir.join("interface.json");
    let _ = std::fs::remove_dir_all(&dir);
    let read =
        || serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap();

    store_to(&path, Skin::Glass);
    assert_eq!(read(), serde_json::json!({ "skin": Skin::Glass }));
    std::fs::write(&path, r#"{ "zoom": 1, "of a later version": [2] }"#).unwrap();
    store_to(&path, Skin::Spotify);
    assert_eq!(
        read(),
        serde_json::json!({ "skin": Skin::Spotify, "zoom": 1, "of a later version": [2] })
    );
    let extra: Extras = serde_json::from_value(read()).unwrap();
    assert_eq!(
        (extra.skin, extra.zoom, extra.lyric_size),
        (Some(Skin::Spotify), 1, 1)
    );
    assert_eq!(
        serde_json::from_str::<Extras>("{}").unwrap().skin,
        None,
        "older settings ask once"
    );

    std::fs::write(&path, "{ damaged").unwrap();
    store_to(&path, Skin::Glass);
    assert_eq!(
        std::fs::read(path.with_extension("json.bak")).unwrap(),
        b"{ damaged"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
