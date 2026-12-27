//! The choice between the two versions of the interface, on the first start and in Settings.
use super::*;
use rust_glass::accessibility::Role;

/// A version in a few strokes.
fn preview(ui: &mut Ui, a: Rect, skin: Skin) {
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
            p.gradient(at(24., 9., 74., 22.), 3., Color::hex(0x3f6db5), panel, vec2(0., 1.));
            p.fill(at(28., 13., 13., 13.), 2., Color::hex(0x8fb4e8));
            p.fill(at(44., 19., 30., 5.), 2., Color::WHITE);
            p.fill(at(28., 29., 5., 5.), Corner::Capsule, Color::hex(0x1ed760));
            for n in 0..3 {
                p.fill(at(28., 37. + n as f32 * 4., 40., 1.4), 1., line);
            }
            for n in 0..5 {
                p.fill(at(4., 12. + n as f32 * 7., 5., 5.), 1.5, Color::hex(0x3a3a3a));
                p.fill(at(11., 13.8 + n as f32 * 7., 8., 1.4), 1., line);
            }
            p.fill(at(36., 55.5, 28., 1.), 1., line);
            p.fill(at(48., 50.7, 3.6, 3.6), Corner::Capsule, Color::WHITE);
            p.fill(at(3., 51., 6., 6.), 1.5, Color::hex(0x8fb4e8));
        }
        Skin::Kuntify => {
            let panel = Color::hex(0x1a1d28);
            p.fill(a, 6., Color::hex(0x0b0c10));
            p.fill(at(2., 8., 22., 42.), 4., panel);
            p.fill(at(27., 8., 71., 42.), 4., panel);
            p.gradient(at(27., 8., 71., 20.), 4., Color::hex(0x6d4dff), panel, vec2(0., 1.));
            p.fill(at(31., 13., 12., 12.), 3., Color::hex(0xb56cff));
            p.fill(at(46., 16., 28., 4.), 2., Color::hex(0xf4f2fb));
            p.fill(at(31., 30., 5., 5.), Corner::Capsule, Color::hex(0xb56cff));
            for n in 0..3 {
                p.fill(at(31., 38. + n as f32 * 4., 36., 1.4), 1., line);
            }
            p.fill(at(38., 54., 24., 1.2), 1., line);
        }
        Skin::Glass => {
            let glass = Color::white(0.15);
            p.gradient(a, 6., Color::hex(0x6d55b8), Color::hex(0x1b1a3a), vec2(0.4, 1.));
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
/// A small live palette preview using the same fills as the main player.
fn palette_card(ui: &mut Ui, b: Rect, sample: crate::appearance::Appearance, name: &str, selected: bool, hover: f32) {
    let (top, bottom) = sample.bg_pair();
    let accent = sample.accent_color();
    let fg = if sample.dark() {
        Color::WHITE
    } else {
        Color::hex(0x141725)
    };
    let sheet = sample.panel_fill();
    let tile = sample.card_fill();
    let preview = b.shrink(4.);
    let mut p = ui.painter();
    p.gradient(preview, 13., top, bottom, vec2(0.25, 1.));
    let inner = preview.shrink(10.);
    let w = inner.width();
    let side = 0.22 * w;
    p.fill(sub(inner, 0., 0., side, 55.), 5., sheet);
    p.fill(sub(inner, 5., 6., 8., 8.), Corner::Capsule, accent);
    for i in 0..3 {
        p.fill(sub(inner, 5., 21. + i as f32 * 9., side - 10., 3.), 1.5, fg.fade(0.34));
    }
    let content = sub(inner, side + 5., 0., w - side - 5., 55.);
    p.fill(content, 6., sheet);
    let vinyl = sub(content, 5., 5., 26., 26.);
    p.fill(vinyl, 4., tile);
    p.fill(vinyl.shrink(3.), Corner::Capsule, fg.fade(0.78));
    p.fill(vinyl.shrink(8.), Corner::Capsule, accent);
    p.fill(vinyl.shrink(12.), Corner::Capsule, sheet);
    let line = content.width() - 43.;
    p.fill(sub(content, 37., 9., line, 5.), 2., fg.fade(0.85));
    p.fill(sub(content, 37., 19., line * 0.65, 3.), 1.5, fg.fade(0.40));
    let control = sub(content, 6., 37., 12., 12.);
    p.fill(control, Corner::Capsule, accent);
    p.icon(control.center(), 7., Icon::Play, crate::appearance::on_color(accent));
    let track = sub(content, 22., 42., content.width() - 28., 2.5);
    p.fill(track, 1., fg.fade(0.16));
    p.fill(sub(track, 0., 0., track.width() * 0.46, 2.5), 1., accent);
    let label = sub(inner, 0., 61., w, 22.);
    if selected {
        let dot = sub(label, w - 17., 3., 16., 16.);
        p.fill(dot, Corner::Capsule, accent);
        p.icon(dot.center(), 11., Icon::Check, crate::appearance::on_color(accent));
    }
    drop(p);
    text(ui, sub(label, 1., 0., w - 19., 22.), name, 13.5, Weight::Bold, fg);
    let border = if selected {
        accent_color()
    } else {
        text_color().fade(0.08 + 0.28 * hover)
    };
    ui.painter()
        .stroke(b.shrink(1.), 16., if selected { 2. } else { 1. }, border);
}

/// One row of named theme shortcuts. Reserve the same space for search as we use for hits.
pub fn palette_width(step: f32) -> f32 {
    step * crate::appearance::PALETTES.len() as f32
}

pub fn palette_row(ui: &mut Ui, area: Rect, look: &mut crate::appearance::Appearance) -> bool {
    use crate::appearance::{on_color, PALETTES};
    let step = area.width() / PALETTES.len() as f32;
    let ink = if look.dark() { Color::WHITE } else { Color::hex(0x141414) };
    let mut picked = None;
    for (i, palette) in PALETTES.iter().enumerate() {
        let cell = sub(area, i as f32 * step, 0., step, area.height());
        let (r, hover) = hit_line(ui, ("top-theme", palette.name), cell.shrink(0.5), palette.name);
        let on = palette.matches(*look);
        if let Some(node) = ui.ctx.access_edit(r.id) {
            node.role = Role::RadioButton;
            node.toggled(on);
        }
        if r.hovered {
            tooltip(ui.ctx, r.id, r.rect, palette.name);
        }
        let side = step - 10. + hover.clamp(0., 1.) * 2.;
        let dot = Rect::from_center_size(cell.center(), vec2(side, side));
        let accent = Color::hex(palette.accent);
        let mut p = ui.painter();
        p.fill(dot, Corner::Capsule, accent);
        p.stroke(dot, Corner::Capsule, 1., ink.fade(0.24));
        if on {
            p.stroke(dot.expand(3.), Corner::Capsule, 1.8, ink);
            p.icon(dot.center(), side * 0.68, Icon::Check, on_color(accent));
        }
        if r.clicked() && !on {
            picked = Some(palette);
        }
    }
    if let Some(palette) = picked {
        palette.apply(look);
    }
    picked.is_some()
}

pub fn gallery(ui: &mut Ui, look: &mut crate::appearance::Appearance) -> bool {
    use crate::appearance::PALETTES;
    let cols = if ui.available_width() >= 580. {
        4
    } else if ui.available_width() >= 272. {
        2
    } else {
        1
    };
    let gap = 10.;
    let mut changed = false;
    for group in PALETTES.chunks(cols) {
        let a = row(ui, 111.);
        let width = (a.width() - gap * (cols - 1) as f32) / cols as f32;
        for (i, palette) in group.iter().enumerate() {
            let b = sub(a, (width + gap) * i as f32, 0., width, 111.);
            let (r, hover) = hit_line(ui, ("palette", palette.name), b, palette.name);
            let on = palette.matches(*look);
            if let Some(node) = ui.ctx.access_edit(r.id) {
                node.role = Role::RadioButton;
                node.toggled(on);
            }
            let mut sample = *look;
            palette.apply(&mut sample);
            palette_card(ui, b, sample, palette.name, on, hover);
            if r.clicked() && !on {
                *look = sample;
                changed = true;
            }
        }
    }
    changed
}

#[test]
fn header_shortcuts_apply_the_full_palette_at_both_widths() {
    use crate::appearance::{Appearance, PALETTES};
    use rust_glass::input::Event::*;
    for step in [27., 33.] {
        let mut ctx = Context::new();
        let area = rect(120., 42., palette_width(step), 36.);
        let mut look = Appearance { from_art: true, ..Default::default() };
        for (i, expected) in PALETTES.iter().enumerate() {
            let pos = vec2(area.left() + (i as f32 + 0.5) * step, area.center().y);
            let mut changes = 0;
            for (n, events) in [vec![], vec![PointerMoved(pos)], vec![PointerDown], vec![PointerUp]].into_iter().enumerate() {
                ctx.begin_frame(vec2(640., 160.), 1., (i * 4 + n) as f64 / 60., &events);
                region(&mut ctx, "top-bar", rect(0., 24., 640., 72.), |ui| {
                    if palette_row(ui, area, &mut look) {
                        changes += 1;
                    }
                });
                ctx.end_frame();
            }
            assert_eq!(changes, 1, "{}", expected.name);
            assert!(expected.matches(look), "{}", expected.name);
        }
    }
}

#[test]
fn palette_round_trip_preserves_personal_controls() {
    use crate::appearance::{Appearance, Density, PALETTES};
    assert!(Skin::ALL.iter().all(|(s, _)| s.flat()));
    for (n, p) in PALETTES.iter().enumerate() {
        let mut a = Appearance {
            corner: 23.,
            font_size: 17.,
            density: Density::Compact,
            animations: false,
            ..Default::default()
        };
        p.apply(&mut a);
        let saved: Appearance = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        assert_eq!(saved.clamp(), a);
        assert_eq!(a.dark(), n < 5);
        assert_eq!(
            (a.corner, a.font_size, a.density, a.animations),
            (23., 17., Density::Compact, false)
        );
        assert_eq!(a.bg_pair(), (Color::hex(p.top), Color::hex(p.bottom)));
        assert_eq!(PALETTES.iter().filter(|v| v.matches(saved)).count(), 1);
        assert_eq!(a.theme().blur, Some(0.));
    }
}

#[test]
#[ignore = "requires a graphics adapter"]
fn render_palette_gallery() {
    use crate::appearance::{Appearance, PALETTES};
    use rust_glass::headless::Headless;
    struct Sample(Appearance);
    impl App for Sample {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            crate::appearance::set(self.0);
            css::set_skin(Skin::Kuntify);
            let screen = ctx.screen;
            let (top, bottom) = self.0.bg_pair();
            ctx.background().gradient(screen, 0., top, bottom, vec2(0.28, 1.));
            let panel = screen.shrink(20.);
            ctx.background().fill(panel, 21., self.0.panel_fill());
            region(ctx, "palette-sample", panel.shrink(24.), |ui| {
                let head = row(ui, 38.);
                text(ui, head, "Kuntify", 26., Weight::Bold, text_color());
                let label = row(ui, 28.);
                text(ui, label, tr("Theme"), 16., Weight::Semibold, muted_color());
                gallery(ui, &mut self.0);
            });
        }
    }
    for (width, height, n) in [(928, 420, 1), (490, 670, 6)] {
        let mut host = Headless::new(width, height, 1.).unwrap();
        crate::setup_fonts(&mut host.ctx);
        let mut look = Appearance::default();
        PALETTES[n].apply(&mut look);
        host.step(&mut Sample(look), 1. / 60., &[]);
        let img = image::RgbaImage::from_raw(width, height, host.pixels()).unwrap();
        if let Some(dir) = std::env::var_os("KUNTIFY_PREVIEW_DIR") {
            img.save(std::path::Path::new(&dir).join(format!("themes-{width}.png")))
                .unwrap();
        }
    }
}

/// How tall [`cards`] are when they get `w`.
pub fn cards_height(w: f32) -> f32 {
    let n = Skin::ALL.len() as f32;
    ((w - 16. * (n - 1.)) / n - 24.) * 0.6 + 102.
}
/// Both versions next to each other. Returns the one that was pressed.
pub fn cards(ui: &mut Ui, a: Rect, on: Option<Skin>) -> Option<Skin> {
    let n = Skin::ALL.len() as f32;
    let w = (a.width() - 16. * (n - 1.)) / n;
    let mut picked = None;
    for (n, (skin, name)) in Skin::ALL.into_iter().enumerate() {
        let b = sub(a, n as f32 * (w + 16.), 0., w, a.height());
        let what = match skin {
            Skin::Kuntify => tr("Your own dark player, with colors you can change."),
            Skin::Spotify => tr("Looks like the desktop app. Lightest on the GPU."),
            Skin::Glass => tr("Blurred glass over the artwork."),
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
        let t = ui.ctx.animate_bool(r.id.with("on"), on == Some(skin), Tuning::SNAP);
        ui.painter().fill(b, 12., Color::white(0.06 + 0.05 * h));
        ui.painter().stroke(b, 12., 2., accent_color().fade(t.max(h * 0.5)));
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
        let l = clamp(ui, what, 13., Weight::Regular, w - 28., 2);
        ui.painter()
            .text(vec2(b.left() + 14., pic.bottom() + 34.), &l, muted_color());
        if r.clicked() {
            picked = Some(skin)
        }
    }
    picked
}
/// The first thing a new listener sees.
pub fn choose(ctx: &mut Context) -> Option<Skin> {
    let s = ctx.screen;
    let w = (s.width() - 64.).min(820.);
    let h = cards_height(w);
    let area = Rect::from_center_size(s.center(), vec2(w, h + 104.));
    region(ctx, "choose-skin", area, |ui| {
        let (title, note) = (
            tr("How should Kuntify look?"),
            tr("You can switch at any time in Settings."),
        );
        let (a, b) = (sub(area, 0., 0., w, 44.), sub(area, 0., 48., w, 24.));
        mark_heading(ui, a, title);
        center(ui, a, title, 32., Weight::Bold, WHITE);
        if let Some(n) = ui.access(ui.make_id("note"), Role::Label, b) {
            n.label(note);
        }
        center(ui, b, note, 15., Weight::Regular, MUTED);
        cards(ui, sub(area, 0., 104., w, h), None)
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
    pub fn save_appearance(&mut self, ctx: &mut Context, look: crate::appearance::Appearance) {
        self.extra.appearance = look.clamp();
        crate::appearance::set(self.extra.appearance);
        css::set_colors(self.extra.colors);
        self.look = Look::of(self.extra.skin.unwrap_or_default(), &self.extra.glass);
        self.look.apply(ctx);
        self.save();
        ctx.request_repaint();
    }

    pub fn set_skin(&mut self, ctx: &mut Context, skin: Skin) {
        if css::spotify() && skin != Skin::Spotify && self.editing_mix() {
            self.request_mix_action(mixer::MixAction::ChangeSkin(skin), ctx);
            return;
        }
        self.extra.skin = Some(skin);
        self.look = Look::of(skin, &self.extra.glass);
        css::set_skin(skin);
        self.look.apply(ctx);
        // Only one of the two keeps blurred covers.
        self.art.clear(ctx);
        ctx.close_popups();
        // The page this was chosen on would vanish under them.
        if self.v.pane == Pane::Lyrics {
            self.v.pane = Pane::None
        }
        self.save();
        ctx.request_repaint()
    }
}

#[test]
fn a_choice_before_signing_in_keeps_the_other_settings() {
    let dir = std::env::temp_dir().join(format!("rustify-skin-test-{}", std::process::id()));
    let path = dir.join("interface.json");
    let _ = std::fs::remove_dir_all(&dir);
    let read = || serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap();

    store_to(&path, Skin::Glass);
    assert_eq!(read(), serde_json::json!({ "skin": Skin::Glass }));
    std::fs::write(&path, r#"{ "zoom": 1, "of a later version": [2] }"#).unwrap();
    store_to(&path, Skin::Spotify);
    assert_eq!(
        read(),
        serde_json::json!({ "skin": Skin::Spotify, "zoom": 1, "of a later version": [2] })
    );
    let extra: Extras = serde_json::from_value(read()).unwrap();
    assert_eq!((extra.skin, extra.zoom, extra.lyric_size), (Some(Skin::Spotify), 1, 1));
    assert_eq!(
        serde_json::from_str::<Extras>("{}").unwrap().skin,
        None,
        "older settings ask once"
    );

    std::fs::write(&path, "{ damaged").unwrap();
    store_to(&path, Skin::Glass);
    assert_eq!(std::fs::read(path.with_extension("json.bak")).unwrap(), b"{ damaged");
    let _ = std::fs::remove_dir_all(&dir);
}
