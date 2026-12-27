//! Anti-aliased mini-player painting: Lucide icons, soft depth, and per-pixel alpha.

use cosmic_text::{Attrs, Buffer, Color as TextColor, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect, SpreadMode, Transform,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glyph {
    Music,
    Play,
    Pause,
    Prev,
    Next,
    Heart,
    HeartFill,
    Shuffle,
    Repeat,
    RepeatOne,
    Volume,
    VolumeMute,
    Close,
    Pin,
    PinOff,
    Back,
    Expand,
    Collapse,
}

#[derive(Clone, Copy)]
pub struct RectI {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl RectI {
    pub fn w(self) -> f32 {
        (self.r - self.l).max(0) as f32
    }
    pub fn h(self) -> f32 {
        (self.b - self.t).max(0) as f32
    }
    pub fn cx(self) -> f32 {
        (self.l + self.r) as f32 * 0.5
    }
    pub fn cy(self) -> f32 {
        (self.t + self.b) as f32 * 0.5
    }
    pub fn empty(self) -> bool {
        self.r <= self.l || self.b <= self.t
    }
}

pub struct Scene<'a> {
    pub w: i32,
    pub h: i32,
    pub dpi: f32,
    pub dark: bool,
    pub accent: u32,
    pub text: u32,
    pub muted: u32,
    pub title: &'a str,
    pub artist: &'a str,
    pub playing: bool,
    pub liked: bool,
    pub shuffle: bool,
    pub repeat: u8,
    pub muted_audio: bool,
    pub volume: f32,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub art: Option<(u32, u32, &'a [u8])>,
    pub art_rc: RectI,
    pub title_rc: RectI,
    pub artist_rc: RectI,
    pub play: RectI,
    pub prev: RectI,
    pub next: RectI,
    pub like: RectI,
    pub shuffle_rc: RectI,
    pub repeat_rc: RectI,
    pub volume_rc: RectI,
    pub volume_bar: RectI,
    pub seek: RectI,
    pub elapsed: RectI,
    pub remain: RectI,
    pub pin: RectI,
    pub back: RectI,
    pub close: RectI,
    pub toggle: RectI,
    pub percent: RectI,
    pub pinned: bool,
    pub eq: RectI,
    pub hover: bool,
    pub island: bool,
    pub expanded: bool,
    pub logo: RectI,
    pub look: u8,
    pub logo_hover: bool,
    pub welcome: Option<crate::welcome::Frame>,
}

struct Fonts {
    system: FontSystem,
    cache: SwashCache,
}

fn fonts() -> &'static Mutex<Fonts> {
    static FONTS: OnceLock<Mutex<Fonts>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut system = FontSystem::new();
        system
            .db_mut()
            .load_font_data(include_bytes!("../../../assets/fonts/SpotifyMixUI-Cyrl-Regular.ttf").to_vec());
        system
            .db_mut()
            .load_font_data(include_bytes!("../../../assets/fonts/SpotifyMixUI-Cyrl-Bold.ttf").to_vec());
        system
            .db_mut()
            .load_font_data(include_bytes!("../../../assets/fonts/SpotifyMixUITitle-Cyrl-Bold.ttf").to_vec());
        system
            .db_mut()
            .load_font_data(include_bytes!("../../../assets/fonts/SpotifyMixUITitle-Extrabold.ttf").to_vec());
        system
            .db_mut()
            .load_font_data(include_bytes!("../../../assets/fonts/SpotifyMixUITitle-Cyrl-Extrabold.ttf").to_vec());
        Mutex::new(Fonts {
            system,
            cache: SwashCache::new(),
        })
    })
}

fn svg(glyph: Glyph) -> &'static str {
    match glyph {
        Glyph::Music => include_str!("../../../assets/icons/lucide/list-music.svg"),
        Glyph::Play => include_str!("../../../assets/icons/lucide/play.svg"),
        Glyph::Pause => include_str!("../../../assets/icons/lucide/pause.svg"),
        Glyph::Prev => include_str!("../../../assets/icons/lucide/skip-back.svg"),
        Glyph::Next => include_str!("../../../assets/icons/lucide/skip-forward.svg"),
        Glyph::Heart | Glyph::HeartFill => include_str!("../../../assets/icons/lucide/heart.svg"),
        Glyph::Shuffle => include_str!("../../../assets/icons/lucide/shuffle.svg"),
        Glyph::Repeat => include_str!("../../../assets/icons/lucide/repeat.svg"),
        Glyph::RepeatOne => include_str!("../../../assets/icons/lucide/repeat-1.svg"),
        Glyph::Volume => include_str!("../../../assets/icons/lucide/volume-2.svg"),
        Glyph::VolumeMute => include_str!("../../../assets/icons/lucide/volume-x.svg"),
        Glyph::Close => include_str!("../../../assets/icons/lucide/x.svg"),
        Glyph::Pin => include_str!("../../../assets/icons/lucide/pin.svg"),
        Glyph::PinOff => include_str!("../../../assets/icons/lucide/pin-off.svg"),
        Glyph::Back => include_str!("../../../assets/icons/lucide/chevron-left.svg"),
        Glyph::Expand => include_str!("../../../assets/icons/lucide/maximize-2.svg"),
        Glyph::Collapse => include_str!("../../../assets/icons/lucide/minimize-2.svg"),
    }
}

fn tinted(glyph: Glyph, color: u32, fill: bool) -> String {
    let hex = format!("#{:06x}", color & 0xffffff);
    let mut src = svg(glyph).replace("currentColor", &hex);
    if fill {
        src = src.replace("fill=\"none\"", &format!("fill=\"{hex}\""));
        src = src.replace("stroke=\"", "stroke-opacity=\"0\" stroke=\"");
    }
    src
}

fn icon_pixels(glyph: Glyph, px: u32, color: u32, fill: bool) -> Option<Vec<u8>> {
    let px = px.max(8);
    static CACHE: OnceLock<Mutex<HashMap<(Glyph, u32, u32, bool), Vec<u8>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(hit) = map.get(&(glyph, px, color, fill)) {
            return Some(hit.clone());
        }
    }
    let svg = tinted(glyph, color, fill);
    let tree = resvg::usvg::Tree::from_str(
        &svg,
        &resvg::usvg::Options::default(),
        &resvg::usvg::Resolvers::default(),
    )
    .ok()?;
    let mut pixmap = Pixmap::new(px, px)?;
    let scale = px as f32 / 24.;
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let data = pixmap.data().to_vec();
    if let Ok(mut map) = cache.lock() {
        map.insert((glyph, px, color, fill), data.clone());
    }
    Some(data)
}

fn rgba(hex: u32, a: f32) -> Color {
    Color::from_rgba8(
        ((hex >> 16) & 255) as u8,
        ((hex >> 8) & 255) as u8,
        (hex & 255) as u8,
        (a.clamp(0., 1.) * 255.).round() as u8,
    )
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let ch = |shift: u32| {
        let x = ((a >> shift) & 255) as f32;
        let y = ((b >> shift) & 255) as f32;
        ((x + (y - x) * t).round() as u32) << shift
    };
    ch(16) | ch(8) | ch(0)
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x + w - r, y);
    p.quad_to(x + w, y, x + w, y + r);
    p.line_to(x + w, y + h - r);
    p.quad_to(x + w, y + h, x + w - r, y + h);
    p.line_to(x + r, y + h);
    p.quad_to(x, y + h, x, y + h - r);
    p.line_to(x, y + r);
    p.quad_to(x, y, x + r, y);
    p.close();
    p.finish()
}

fn fill_round(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
    let Some(path) = rounded(x, y, w, h, r) else { return };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pix.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn accent_gradient(accent: u32, look: u8) -> (u32, u32) {
    let mix = |a: u32, b: u32, t: f32| {
        let ch = |shift: u32| {
            let av = ((a >> shift) & 255) as f32;
            let bv = ((b >> shift) & 255) as f32;
            (av + (bv - av) * t).round() as u32
        };
        (ch(16) << 16) | (ch(8) << 8) | ch(0)
    };
    if look == 2 {
        (mix(accent, 0xffffff, 0.56), mix(accent, 0xffffff, 0.88))
    } else {
        (mix(accent, 0x101218, 0.52), mix(accent, 0x101218, 0.82))
    }
}

fn fill_grad_h(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, left: Color, right: Color) {
    let Some(path) = rounded(x, y, w, h, r) else { return };
    let Some(shader) = LinearGradient::new(
        Point::from_xy(x, y),
        Point::from_xy(x + w, y + h),
        vec![GradientStop::new(0., left), GradientStop::new(1., right)],
        SpreadMode::Pad,
        Transform::identity(),
    ) else {
        return;
    };
    let mut paint = Paint::default();
    paint.shader = shader;
    paint.anti_alias = true;
    pix.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn blit_icon(pix: &mut Pixmap, rc: RectI, glyph: Glyph, color: u32, fill: bool, scale: f32) {
    if rc.empty() {
        return;
    }
    let side = rc.w().min(rc.h()) * 0.62 * scale;
    let px = side.round().max(8.) as u32;
    let Some(src) = icon_pixels(glyph, px, color, fill) else {
        return;
    };
    let ox = (rc.cx() - px as f32 * 0.5).round() as i32;
    let oy = (rc.cy() - px as f32 * 0.5).round() as i32;
    let dw = pix.width() as i32;
    let dh = pix.height() as i32;
    let dst = pix.data_mut();
    for y in 0..px as i32 {
        for x in 0..px as i32 {
            let dx = ox + x;
            let dy = oy + y;
            if dx < 0 || dy < 0 || dx >= dw || dy >= dh {
                continue;
            }
            let si = ((y as u32 * px + x as u32) * 4) as usize;
            let di = ((dy * dw + dx) * 4) as usize;
            let sa = src[si + 3] as u32;
            if sa == 0 {
                continue;
            }
            let inv = 255 - sa;
            for c in 0..3 {
                dst[di + c] = ((src[si + c] as u32 + dst[di + c] as u32 * inv / 255).min(255)) as u8;
            }
            dst[di + 3] = ((sa + dst[di + 3] as u32 * inv / 255).min(255)) as u8;
        }
    }
}

fn glass_button(pix: &mut Pixmap, rc: RectI, dark: bool, _accent: u32, hover: f32, press: f32, play: bool) {
    if rc.empty() {
        return;
    }
    let x = rc.l as f32;
    let y = rc.t as f32;
    let w = rc.w();
    let h = rc.h();
    let r = w.min(h) * 0.5;
    let mut face = if play {
        0xffffff
    } else if dark {
        0x243056
    } else {
        0xe8e8e8
    };
    if press > 0.2 {
        face = mix(face, 0x000000, 0.12);
    } else if hover > 0.2 {
        face = mix(face, if play && dark { 0xe8eef8 } else { 0xffffff }, 0.08);
    }
    fill_round(pix, x, y + 1.2, w, h, r, rgba(0x000000, 0.16));
    fill_round(pix, x, y, w, h, r, rgba(face, 1.));
}

fn draw_text(pix: &mut Pixmap, rc: RectI, text: &str, size: f32, weight: Weight, color: u32, right: bool) {
    draw_text_aligned(pix, rc, text, size, weight, color, right, false);
}

fn draw_text_aligned(
    pix: &mut Pixmap,
    rc: RectI,
    text: &str,
    size: f32,
    weight: Weight,
    color: u32,
    right: bool,
    center: bool,
) {
    if rc.empty() || text.is_empty() {
        return;
    }
    let Ok(mut fonts) = fonts().lock() else { return };
    let mut buffer = Buffer::new(&mut fonts.system, Metrics::new(size, size * 1.25));
    buffer.set_size(Some(rc.w()), Some(rc.h()));
    buffer.set_wrap(cosmic_text::Wrap::None);
    buffer.set_ellipsize(cosmic_text::Ellipsize::End(cosmic_text::EllipsizeHeightLimit::Lines(1)));
    let attrs = Attrs::new()
        .family(Family::Name("Spotify Mix UI Cyrillic"))
        .weight(weight);
    buffer.set_text(text, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(&mut fonts.system, false);
    let width = buffer.layout_runs().map(|run| run.line_w).fold(0., f32::max);
    let shift = if center {
        ((rc.w() - width) * 0.5).max(0.)
    } else if right {
        (rc.w() - width).max(0.)
    } else {
        0.
    };
    let fg = TextColor::rgb(
        ((color >> 16) & 255) as u8,
        ((color >> 8) & 255) as u8,
        (color & 255) as u8,
    );
    let mut pixels = Vec::new();
    {
        let Fonts { system, cache } = &mut *fonts;
        buffer.draw(system, cache, fg, |x, y, w, h, c| {
            pixels.push((x, y, w, h, c));
        });
    }
    drop(fonts);
    let dw = pix.width() as i32;
    let dh = pix.height() as i32;
    let dst = pix.data_mut();
    for (x, y, w, h, c) in pixels {
        let a = c.a() as u32;
        if a == 0 {
            continue;
        }
        for yy in 0..h as i32 {
            for xx in 0..w as i32 {
                let dx = rc.l + (x + xx as i32) + shift.round() as i32;
                let dy = rc.t + y + yy as i32 + ((rc.h() - size * 1.25) * 0.5).round() as i32;
                if dx < rc.l || dx >= rc.r || dy < rc.t || dy >= rc.b || dy < 0 || dy >= dh || dx < 0 || dx >= dw {
                    continue;
                }
                let di = ((dy * dw + dx) * 4) as usize;
                let inv = 255 - a;
                dst[di] = ((c.r() as u32 * a / 255 + dst[di] as u32 * inv / 255).min(255)) as u8;
                dst[di + 1] = ((c.g() as u32 * a / 255 + dst[di + 1] as u32 * inv / 255).min(255)) as u8;
                dst[di + 2] = ((c.b() as u32 * a / 255 + dst[di + 2] as u32 * inv / 255).min(255)) as u8;
                dst[di + 3] = ((a + dst[di + 3] as u32 * inv / 255).min(255)) as u8;
            }
        }
    }
}

fn blit_art(pix: &mut Pixmap, rc: RectI, art: (u32, u32, &[u8]), radius: f32) {
    if rc.empty() {
        return;
    }
    let (aw, ah, rgba) = art;
    if aw == 0 || ah == 0 || rgba.len() < (aw * ah * 4) as usize {
        return;
    }
    let dw = rc.w().round().max(1.) as u32;
    let dh = rc.h().round().max(1.) as u32;
    let Some(src) = image::RgbaImage::from_raw(aw, ah, rgba.to_vec()) else {
        return;
    };
    let scale = (dw as f32 / aw as f32).max(dh as f32 / ah as f32);
    let nw = ((aw as f32 * scale).ceil() as u32).max(dw);
    let nh = ((ah as f32 * scale).ceil() as u32).max(dh);
    let crop = if (aw, ah) == (dw, dh) {
        src
    } else {
        let big = image::imageops::resize(&src, nw, nh, image::imageops::FilterType::Lanczos3);
        image::imageops::crop_imm(&big, (nw - dw) / 2, (nh - dh) / 2, dw, dh).to_image()
    };
    let mut mask = Pixmap::new(dw, dh).unwrap();
    fill_round(&mut mask, 0., 0., dw as f32, dh as f32, radius, Color::WHITE);
    let pw = pix.width() as i32;
    let ph = pix.height() as i32;
    let dst = pix.data_mut();
    for y in 0..dh as i32 {
        for x in 0..dw as i32 {
            let dx = rc.l + x;
            let dy = rc.t + y;
            if dx < 0 || dy < 0 || dx >= pw || dy >= ph {
                continue;
            }
            let cover = mask.pixel(x as u32, y as u32).map(|p| p.alpha()).unwrap_or(0) as u32;
            if cover == 0 {
                continue;
            }
            let p = crop.get_pixel(x as u32, y as u32).0;
            let a = (p[3] as u32 * cover / 255).min(255);
            let di = ((dy * pw + dx) * 4) as usize;
            let inv = 255 - a;
            dst[di] = ((p[0] as u32 * a / 255 + dst[di] as u32 * inv / 255).min(255)) as u8;
            dst[di + 1] = ((p[1] as u32 * a / 255 + dst[di + 1] as u32 * inv / 255).min(255)) as u8;
            dst[di + 2] = ((p[2] as u32 * a / 255 + dst[di + 2] as u32 * inv / 255).min(255)) as u8;
            dst[di + 3] = ((a + dst[di + 3] as u32 * inv / 255).min(255)) as u8;
        }
    }
}

fn bar(pix: &mut Pixmap, rc: RectI, t: f32, accent: u32, muted: u32) {
    if rc.empty() {
        return;
    }
    let h = rc.h().max(3.);
    let y = rc.cy() - h * 0.5;
    fill_round(pix, rc.l as f32, y, rc.w(), h, h * 0.5, rgba(muted, 0.35));
    let filled = rc.w() * t.clamp(0., 1.);
    if filled > 1. {
        fill_round(pix, rc.l as f32, y, filled, h, h * 0.5, rgba(accent, 0.95));
    }
    let knob = h * 2.;
    fill_round(
        pix,
        rc.l as f32 + filled - knob * 0.5,
        rc.cy() - knob * 0.5,
        knob,
        knob,
        knob * 0.5,
        rgba(accent, 1.),
    );
}

fn clock(ms: u64, remain: bool) -> String {
    let secs = ms / 1000;
    let text = format!("{}:{:02}", secs / 60, secs % 60);
    if remain {
        format!("-{text}")
    } else {
        text
    }
}

fn punch_round(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32) {
    let mut mask = Pixmap::new(pix.width(), pix.height()).unwrap();
    fill_round(&mut mask, x, y, w, h, r, Color::WHITE);
    let dst = pix.data_mut();
    let src = mask.data();
    for i in (0..dst.len()).step_by(4) {
        let cover = src[i + 3] as u32;
        if cover == 255 {
            continue;
        }
        if cover == 0 {
            dst[i] = 0;
            dst[i + 1] = 0;
            dst[i + 2] = 0;
            dst[i + 3] = 0;
        } else {
            dst[i] = (dst[i] as u32 * cover / 255) as u8;
            dst[i + 1] = (dst[i + 1] as u32 * cover / 255) as u8;
            dst[i + 2] = (dst[i + 2] as u32 * cover / 255) as u8;
            dst[i + 3] = (dst[i + 3] as u32 * cover / 255) as u8;
        }
    }
}

/// Render the mini player into premultiplied RGBA.
pub fn render(scene: &Scene) -> Option<Pixmap> {
    let mut pix = Pixmap::new(scene.w.max(1) as u32, scene.h.max(1) as u32)?;
    let pad = if scene.island && !scene.expanded {
        0.
    } else {
        (2. * scene.dpi).round().max(1.)
    };
    let x = pad;
    let y = pad;
    let w = scene.w as f32 - pad * 2.;
    let h = scene.h as f32 - pad * 2.;
    let radius = if scene.island && !scene.expanded {
        (h * 0.5).min(32. * scene.dpi)
    } else {
        (22. * scene.dpi).min(h * 0.5)
    };
    if let Some(frame) = scene.welcome.filter(|f| f.cover >= 1.) {
        draw_welcome(&mut pix, scene, x, y, w, h, radius, frame);
        punch_round(&mut pix, x, y, w, h, radius);
        return Some(pix);
    }
    let (left, right) = accent_gradient(scene.accent, scene.look);
    fill_grad_h(&mut pix, x, y, w, h, radius, rgba(left, 1.), rgba(right, 1.));
    punch_round(&mut pix, x, y, w, h, radius);
    if let Some(art) = scene.art {
        let art_radius = if scene.expanded {
            20. * scene.dpi
        } else {
            (10. * scene.dpi).min(scene.art_rc.h() * 0.28)
        };
        blit_art(&mut pix, scene.art_rc, art, art_radius);
    } else {
        fill_round(
            &mut pix,
            scene.art_rc.l as f32,
            scene.art_rc.t as f32,
            scene.art_rc.w(),
            scene.art_rc.h(),
            10. * scene.dpi,
            rgba(scene.accent, 0.35),
        );
        blit_icon(&mut pix, scene.art_rc, Glyph::Music, scene.muted, false, 0.82);
    }

    if !scene.logo.empty() {
        if scene.logo_hover {
            let ring = scene.logo;
            fill_round(
                &mut pix,
                ring.l as f32 - 3. * scene.dpi,
                ring.t as f32 - 3. * scene.dpi,
                ring.w() + 6. * scene.dpi,
                ring.h() + 6. * scene.dpi,
                ring.w() * 0.5 + 3. * scene.dpi,
                rgba(if scene.look == 2 { 0x222222 } else { 0xffffff }, 0.28),
            );
        }
        // Keep only the latest scaled mark. Resizing, seeking and volume drags
        // otherwise decode the same PNG on every mouse movement.
        thread_local! {
            static MARK: std::cell::RefCell<Option<(u32, u32, Vec<u8>)>> = const { std::cell::RefCell::new(None) };
        }
        MARK.with_borrow_mut(|cached| {
            let size = (scene.logo.w() as u32, scene.logo.h() as u32);
            if cached.as_ref().map(|(w, h, _)| (*w, *h)) != Some(size) {
                *cached = crate::logo::fit_rgba(size.0, size.1);
            }
            if let Some((lw, lh, px)) = cached {
                blit_art(&mut pix, scene.logo, (*lw, *lh, px), scene.logo.w() * 0.5);
            }
        });
    }
    let title_size = (if scene.expanded {
        18.
    } else if scene.w < (350. * scene.dpi) as i32 {
        13.
    } else {
        14.
    }) * scene.dpi;
    draw_text_aligned(
        &mut pix,
        scene.title_rc,
        scene.title,
        title_size,
        Weight::SEMIBOLD,
        scene.text,
        false,
        scene.expanded,
    );
    draw_text_aligned(
        &mut pix,
        scene.artist_rc,
        scene.artist,
        title_size - 2. * scene.dpi,
        Weight::NORMAL,
        scene.muted,
        false,
        scene.expanded,
    );

    if !scene.eq.empty() {
        // Fixed waveform from the compact target. It does not animate.
        const BARS: [f32; 14] = [
            0.88, 0.53, 0.47, 0.35, 0.47, 0.59, 1.00, 0.47, 0.24, 0.47, 0.94, 0.88, 0.47, 0.29,
        ];
        let n = BARS.len() as f32;
        let gap = scene.eq.w() / (2.2 * n);
        let bw = (scene.eq.w() - gap * (n - 1.)) / n;
        for (i, level) in BARS.iter().enumerate() {
            let bh = (scene.eq.h() * level).max(3. * scene.dpi);
            let bx = scene.eq.l as f32 + i as f32 * (bw + gap);
            let by = scene.eq.t as f32 + (scene.eq.h() - bh) * 0.5;
            let tone = if scene.look == 2 { 0x2a2a2a } else { 0xffffff };
            fill_round(&mut pix, bx, by, bw, bh, bw * 0.5, rgba(tone, 0.96));
        }
    }

    let hover = if scene.hover { 1. } else { 0. };
    if !scene.play.empty() {
        glass_button(&mut pix, scene.play, scene.dark, scene.accent, hover, 0., true);
        let ink = 0x121820;
        blit_icon(
            &mut pix,
            scene.play,
            if scene.playing { Glyph::Pause } else { Glyph::Play },
            ink,
            true,
            1.,
        );
    }
    if !scene.prev.empty() {
        glass_button(&mut pix, scene.prev, scene.dark, scene.accent, hover * 0.7, 0., false);
        blit_icon(&mut pix, scene.prev, Glyph::Prev, scene.text, true, 0.92);
    }
    if !scene.next.empty() {
        glass_button(&mut pix, scene.next, scene.dark, scene.accent, hover * 0.7, 0., false);
        blit_icon(&mut pix, scene.next, Glyph::Next, scene.text, true, 0.92);
    }
    if !scene.like.empty() {
        if !scene.expanded {
            glass_button(&mut pix, scene.like, scene.dark, scene.accent, hover * 0.6, 0., false);
        }
        blit_icon(
            &mut pix,
            scene.like,
            if scene.liked { Glyph::HeartFill } else { Glyph::Heart },
            if scene.liked { scene.accent } else { scene.muted },
            scene.liked,
            0.9,
        );
    }
    if !scene.shuffle_rc.empty() {
        glass_button(
            &mut pix,
            scene.shuffle_rc,
            scene.dark,
            scene.accent,
            hover * 0.6,
            0.,
            false,
        );
        blit_icon(
            &mut pix,
            scene.shuffle_rc,
            Glyph::Shuffle,
            if scene.shuffle { scene.accent } else { scene.text },
            false,
            0.9,
        );
    }
    if !scene.repeat_rc.empty() {
        glass_button(
            &mut pix,
            scene.repeat_rc,
            scene.dark,
            scene.accent,
            hover * 0.6,
            0.,
            false,
        );
        let glyph = if scene.repeat == 2 {
            Glyph::RepeatOne
        } else {
            Glyph::Repeat
        };
        blit_icon(
            &mut pix,
            scene.repeat_rc,
            glyph,
            if scene.repeat == 0 { scene.text } else { scene.accent },
            false,
            0.9,
        );
    }
    if !scene.volume_rc.empty() {
        blit_icon(
            &mut pix,
            scene.volume_rc,
            if scene.muted_audio {
                Glyph::VolumeMute
            } else {
                Glyph::Volume
            },
            scene.text,
            false,
            1.18,
        );
    }
    if !scene.volume_bar.empty() {
        let level = scene.volume.clamp(0., 1.);
        bar(&mut pix, scene.volume_bar, level, scene.text, scene.muted);
        let percent = format!("{:.0}%", level * 100.);
        let size = if scene.expanded { 12. } else { 10.5 };
        draw_text_aligned(
            &mut pix,
            scene.percent,
            &percent,
            size * scene.dpi,
            Weight::SEMIBOLD,
            scene.text,
            false,
            true,
        );
    }
    if !scene.seek.empty() {
        let t = if scene.duration_ms == 0 {
            0.
        } else {
            scene.position_ms as f32 / scene.duration_ms as f32
        };
        let seek_tone = if scene.look == 2 { scene.accent } else { 0xffffff };
        bar(&mut pix, scene.seek, t, seek_tone, scene.muted);
    }
    if !scene.elapsed.empty() {
        draw_text(
            &mut pix,
            scene.elapsed,
            &clock(scene.position_ms, false),
            11. * scene.dpi,
            Weight::NORMAL,
            scene.muted,
            false,
        );
    }
    if !scene.remain.empty() {
        let label = if scene.expanded {
            clock(scene.duration_ms, false)
        } else {
            clock(scene.duration_ms.saturating_sub(scene.position_ms), true)
        };
        draw_text(
            &mut pix,
            scene.remain,
            &label,
            11. * scene.dpi,
            Weight::NORMAL,
            scene.muted,
            true,
        );
    }
    if !scene.pin.empty() {
        let glyph = if scene.pinned { Glyph::PinOff } else { Glyph::Pin };
        blit_icon(&mut pix, scene.pin, glyph, scene.text, false, 1.);
    }
    blit_icon(&mut pix, scene.back, Glyph::Back, scene.text, false, 1.1);
    let size_glyph = if scene.expanded { Glyph::Collapse } else { Glyph::Expand };
    blit_icon(&mut pix, scene.toggle, size_glyph, scene.text, false, 1.06);
    blit_icon(&mut pix, scene.close, Glyph::Close, scene.text, false, 1.18);
    if scene.hover && h > 85. * scene.dpi {
        for (i, j) in [(0., 0.), (0., 4.), (4., 0.)] {
            let s = 2.2 * scene.dpi;
            fill_round(
                &mut pix,
                x + w - (12. + i) * scene.dpi,
                y + h - (12. + j) * scene.dpi,
                s,
                s,
                s / 2.,
                rgba(scene.text, 0.7),
            );
        }
    }
    if let Some(frame) = scene.welcome {
        draw_welcome(&mut pix, scene, x, y, w, h, radius, frame);
    }
    punch_round(&mut pix, x, y, w, h, radius);
    Some(pix)
}

fn draw_welcome(
    pix: &mut Pixmap,
    scene: &Scene,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    frame: crate::welcome::Frame,
) {
    let (left, right, ink) = crate::welcome::colors(scene.accent, scene.dark);
    fill_grad_h(
        pix,
        x,
        y,
        w,
        h,
        radius,
        rgba(left, frame.cover),
        rgba(right, frame.cover),
    );
    let d = scene.dpi;
    let compact = h < 148. * d;
    let size = if compact {
        (w * 0.07).min(d * 25.).min(h * 0.48)
    } else {
        (w * 0.10).min(d * 36.).min(h * 0.16)
    };
    let slot = if compact {
        (h * 0.64).min(46. * d)
    } else {
        (h * 0.37).min(100. * d).min(0.33 * w)
    };
    let gap = if compact { 8. * d } else { size * 0.54 };
    let line = size * 1.24;
    let inset = (w * 0.045).min(24. * d);
    let center_y = y + h * 0.5;
    let (cx, cy) = if compact {
        (x + inset + slot * 0.5, center_y)
    } else {
        (x + w * 0.5, center_y - line - gap * 0.5)
    };
    // Decode once and sample at fractional coordinates while the mark floats.
    static MARK: OnceLock<Option<Pixmap>> = OnceLock::new();
    if let Some(src) = MARK.get_or_init(|| Pixmap::decode_png(crate::logo::PNG).ok()) {
        let side = slot * frame.scale;
        let scale = side / src.width() as f32;
        let transform = Transform::from_row(
            scale,
            0.,
            0.,
            scale,
            cx - side * 0.5,
            cy + slot * frame.bob - side * 0.5,
        );
        let paint = tiny_skia::PixmapPaint {
            opacity: frame.logo,
            quality: tiny_skia::FilterQuality::Bilinear,
            ..Default::default()
        };
        pix.draw_pixmap(0, 0, src.as_ref(), &paint, transform, None);
    }
    let mut label = |text: &str, start: f32, y: f32, u: f32| {
        let (opacity, lift) = frame.letter(u);
        let t = y.round() as i32;
        let rc = RectI {
            l: start.round() as i32,
            r: (x + w - inset).round() as i32,
            t,
            b: t + line.ceil() as i32,
        };
        draw_welcome_text(pix, rc, text, size, ink, opacity, -lift * size);
    };
    if compact {
        label(crate::welcome::TEXT, cx + slot * 0.5 + gap, center_y - line * 0.5, 0.45);
    } else {
        let (a, b) = crate::welcome::TEXT
            .split_once(' ')
            .unwrap_or((crate::welcome::TEXT, ""));
        let top = cy + slot * 0.5 + gap;
        label(a, x + inset, top, 0.12);
        label(b, x + inset, top + line, 0.72);
    }
}

fn draw_welcome_text(pix: &mut Pixmap, rc: RectI, text: &str, mut size: f32, color: u32, alpha: f32, offset: f32) {
    if rc.empty() || text.is_empty() || alpha <= 0.01 {
        return;
    }
    let Ok(mut fonts) = fonts().lock() else { return };
    let mut buffer = Buffer::new(&mut fonts.system, Metrics::new(size, size * 1.25));
    buffer.set_wrap(cosmic_text::Wrap::None);
    buffer.set_size(None, None);
    // Both title fonts are subsets. An implicit fallback for the Latin
    // prefix would use a regular system font on some computers.
    let attrs = Attrs::new()
        .family(Family::Name("Spotify Mix UI Title"))
        .weight(Weight(800));
    let cyr = attrs.clone().family(Family::Name("Spotify Mix UI Title Cyrillic"));
    let mut spans = Vec::new();
    let mut start = 0;
    let mut latin = text.starts_with(|c: char| c.is_ascii());
    for (i, c) in text.char_indices() {
        if latin != c.is_ascii() {
            spans.push((&text[start..i], if latin { attrs.clone() } else { cyr.clone() }));
            start = i;
            latin = c.is_ascii();
        }
    }
    spans.push((&text[start..], if latin { attrs.clone() } else { cyr }));
    buffer.set_rich_text(spans, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(&mut fonts.system, false);
    let mut width = buffer.layout_runs().map(|run| run.line_w).fold(0., f32::max);
    if width > rc.w() - 2. {
        size = (size * (rc.w() - 2.) / width).max(1.);
        buffer.set_metrics(Metrics::new(size, size * 1.25));
        buffer.shape_until_scroll(&mut fonts.system, false);
        width = buffer.layout_runs().map(|run| run.line_w).fold(0., f32::max);
    }
    let shift = ((rc.w() - width) * 0.5).max(0.);
    let fg = TextColor::rgba(
        ((color >> 16) & 255) as u8,
        ((color >> 8) & 255) as u8,
        (color & 255) as u8,
        (alpha.clamp(0., 1.) * 255.).round() as u8,
    );
    let Some(mut text_layer) = Pixmap::new(rc.w() as u32, rc.h() as u32 + 4) else {
        return;
    };
    let width = text_layer.width() as i32;
    let height = text_layer.height() as i32;
    let origin = shift.round() as i32;
    let baseline = 2 + ((rc.h() - size * 1.25) * 0.5).round() as i32;
    let Fonts { system, cache } = &mut *fonts;
    buffer.draw(system, cache, fg, |x, y, w, h, c| {
        for dy in (baseline + y)..(baseline + y + h as i32) {
            for dx in (origin + x)..(origin + x + w as i32) {
                if dx >= 0 && dx < width && dy >= 0 && dy < height && c.a() != 0 {
                    text_layer.pixels_mut()[(dy * width + dx) as usize] =
                        tiny_skia::ColorU8::from_rgba(c.r(), c.g(), c.b(), c.a()).premultiply();
                }
            }
        }
    });
    drop(fonts);
    let paint = tiny_skia::PixmapPaint {
        quality: tiny_skia::FilterQuality::Bilinear,
        ..Default::default()
    };
    pix.draw_pixmap(
        rc.l,
        rc.t - 2,
        text_layer.as_ref(),
        &paint,
        Transform::from_translate(0., offset),
        None,
    );
}

/// Premultiplied BGRA bytes for a layered window.
pub fn bgra(pix: &Pixmap) -> Vec<u8> {
    let mut out = Vec::with_capacity(pix.data().len());
    for px in pix.data().chunks_exact(4) {
        out.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    out
}

#[allow(dead_code)]
fn _keep_rect(_: Rect) {}
