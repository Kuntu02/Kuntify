//! Anti-aliased mini-player painting: Lucide icons, soft depth, and per-pixel alpha.

use cosmic_text::{Attrs, Buffer, Color as TextColor, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect, SpreadMode,
    Stroke, Transform,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glyph {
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
    Moon,
    Sun,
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
    pub bg: u32,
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
    pub theme: RectI,
    pub eq: RectI,
    pub levels: [f32; 8],
    pub hover: bool,
    pub pressed: Option<u8>,
    pub island: bool,
    pub expanded: bool,
    pub large: bool,
    pub show_chrome: bool,
    pub logo: RectI,
    pub look: u8,
    pub logo_hover: bool,
    pub welcome_cover: f32,
    pub welcome_content: f32,
    pub welcome_scale: f32,
}

struct Fonts {
    system: FontSystem,
    cache: SwashCache,
}

fn fonts() -> &'static Mutex<Fonts> {
    static FONTS: OnceLock<Mutex<Fonts>> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut system = FontSystem::new();
        system.db_mut().load_font_data(include_bytes!("../../../assets/fonts/SpotifyMixUI-Cyrl-Regular.ttf").to_vec());
        system.db_mut().load_font_data(include_bytes!("../../../assets/fonts/SpotifyMixUI-Cyrl-Bold.ttf").to_vec());
        system.db_mut().load_font_data(include_bytes!("../../../assets/fonts/SpotifyMixUITitle-Cyrl-Bold.ttf").to_vec());
        Mutex::new(Fonts {
            system,
            cache: SwashCache::new(),
        })
    })
}

fn svg(glyph: Glyph) -> &'static str {
    match glyph {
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
        Glyph::Moon => include_str!("../../../assets/icons/lucide/moon.svg"),
        Glyph::Sun => include_str!("../../../assets/icons/lucide/sun.svg"),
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
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default(), &resvg::usvg::Resolvers::default()).ok()?;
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
        (mix(accent, 0xffffff, 0.62), 0xffffff)
    } else {
        (mix(accent, 0x101218, 0.38), mix(accent, 0x050506, 0.84))
    }
}

fn fill_grad_h(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, left: Color, right: Color) {
    let Some(path) = rounded(x, y, w, h, r) else { return };
    let Some(shader) = LinearGradient::new(
        Point::from_xy(x, y),
        Point::from_xy(x + w, y),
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

fn fill_grad(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, top: Color, bot: Color) {
    let Some(path) = rounded(x, y, w, h, r) else { return };
    let Some(shader) = LinearGradient::new(
        Point::from_xy(x, y),
        Point::from_xy(x, y + h),
        vec![GradientStop::new(0., top), GradientStop::new(1., bot)],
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

fn stroke_round(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, color: Color) {
    let Some(path) = rounded(x, y, w, h, r) else { return };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = Stroke { width, ..Stroke::default() };
    pix.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

fn glow(pix: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32, strength: f32) {
    for i in 0..7 {
        let t = i as f32 / 6.;
        let grow = 2. + t * 14.;
        fill_round(
            pix,
            x - grow,
            y - grow + 2.,
            w + grow * 2.,
            h + grow * 2.,
            r + grow,
            rgba(color, strength * (1. - t) * 0.16),
        );
    }
}

fn blit_icon(pix: &mut Pixmap, rc: RectI, glyph: Glyph, color: u32, fill: bool, scale: f32) {
    if rc.empty() {
        return;
    }
    let side = rc.w().min(rc.h()) * 0.62 * scale;
    let px = side.round().max(8.) as u32;
    let Some(src) = icon_pixels(glyph, px, color, fill) else { return };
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

fn glass_button(pix: &mut Pixmap, rc: RectI, dark: bool, accent: u32, hover: f32, press: f32, play: bool) {
    if rc.empty() {
        return;
    }
    let x = rc.l as f32;
    let y = rc.t as f32;
    let w = rc.w();
    let h = rc.h();
    let r = w.min(h) * 0.5;
    let mut face = if play {
        if dark { 0xffffff } else { accent }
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

fn draw_text_aligned(pix: &mut Pixmap, rc: RectI, text: &str, size: f32, weight: Weight, color: u32, right: bool, center: bool) {
    if rc.empty() || text.is_empty() {
        return;
    }
    let Ok(mut fonts) = fonts().lock() else { return };
    let mut buffer = Buffer::new(&mut fonts.system, Metrics::new(size, size * 1.25));
    buffer.set_size(Some(rc.w()), Some(rc.h()));
    let attrs = Attrs::new().family(Family::SansSerif).weight(weight);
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
    let fg = TextColor::rgb(((color >> 16) & 255) as u8, ((color >> 8) & 255) as u8, (color & 255) as u8);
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
                if dx < rc.l || dx >= rc.r || dy < 0 || dy >= dh || dx < 0 || dx >= dw {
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
    let Some(src) = image::RgbaImage::from_raw(aw, ah, rgba.to_vec()) else { return };
    let scale = (dw as f32 / aw as f32).max(dh as f32 / ah as f32);
    let nw = ((aw as f32 * scale).ceil() as u32).max(dw);
    let nh = ((ah as f32 * scale).ceil() as u32).max(dh);
    let big = image::imageops::resize(&src, nw, nh, image::imageops::FilterType::Lanczos3);
    let crop = image::imageops::crop_imm(&big, (nw - dw) / 2, (nh - dh) / 2, dw, dh).to_image();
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
        let knob = h * 1.7;
        fill_round(pix, rc.l as f32 + filled - knob * 0.5, rc.cy() - knob * 0.5, knob, knob, knob * 0.5, rgba(0xffffff, 0.95));
    }
}

fn clock(ms: u64, remain: bool) -> String {
    let secs = ms / 1000;
    let text = format!("{}:{:02}", secs / 60, secs % 60);
    if remain { format!("-{text}") } else { text }
}

fn mesh_colors(art: Option<(u32, u32, &[u8])>, accent: u32, dark: bool) -> [u32; 3] {
    let mut samples = [accent, mix(accent, 0x7a3cff, 0.45), mix(accent, 0xff4fa3, 0.35)];
    if let Some((w, h, px)) = art {
        if w > 2 && h > 2 && px.len() >= (w * h * 4) as usize {
            let at = |x: u32, y: u32| {
                let i = ((y * w + x) * 4) as usize;
                ((px[i] as u32) << 16) | ((px[i + 1] as u32) << 8) | px[i + 2] as u32
            };
            samples[0] = at(w / 5, h / 5);
            samples[1] = at(w / 2, h / 2);
            samples[2] = at(w * 4 / 5, h * 3 / 4);
        }
    }
    if dark {
        [mix(samples[0], 0x0b1a3a, 0.28), mix(samples[1], 0x1a1040, 0.22), mix(samples[2], 0x3a1460, 0.18)]
    } else {
        [mix(samples[0], 0xffffff, 0.42), mix(samples[1], 0xfff4fb, 0.38), mix(samples[2], 0xf4f7ff, 0.34)]
    }
}

fn blit_wash(pix: &mut Pixmap, rc: RectI, art: (u32, u32, &[u8]), radius: f32) {
    let (aw, ah, rgba) = art;
    if aw == 0 || ah == 0 || rc.empty() {
        return;
    }
    let Some(src) = image::RgbaImage::from_raw(aw, ah, rgba.to_vec()) else { return };
    let small = image::imageops::resize(&src, 28, 28, image::imageops::FilterType::Triangle);
    let blurred = image::imageops::blur(&small, 2.2);
    let dw = rc.w().round().max(1.) as u32;
    let dh = rc.h().round().max(1.) as u32;
    let big = image::imageops::resize(&blurred, dw, dh, image::imageops::FilterType::Triangle);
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
            let p = big.get_pixel(x as u32, y as u32).0;
            let a = (cover * 90 / 255).min(255);
            let di = ((dy * pw + dx) * 4) as usize;
            let inv = 255 - a;
            dst[di] = ((p[0] as u32 * a / 255 + dst[di] as u32 * inv / 255).min(255)) as u8;
            dst[di + 1] = ((p[1] as u32 * a / 255 + dst[di + 1] as u32 * inv / 255).min(255)) as u8;
            dst[di + 2] = ((p[2] as u32 * a / 255 + dst[di + 2] as u32 * inv / 255).min(255)) as u8;
            dst[di + 3] = ((a + dst[di + 3] as u32 * inv / 255).min(255)) as u8;
        }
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
    let pad = if scene.island && !scene.large { 0. } else { (2. * scene.dpi).round().max(1.) };
    let x = pad;
    let y = pad;
    let w = scene.w as f32 - pad * 2.;
    let h = scene.h as f32 - pad * 2.;
    let radius = if scene.island && !scene.large { h * 0.5 } else { (30. * scene.dpi).min(h * 0.5) };
    let (left, right) = accent_gradient(scene.accent, scene.look);
    fill_grad_h(&mut pix, x, y, w, h, radius, rgba(left, 1.), rgba(right, 1.));
    punch_round(&mut pix, x, y, w, h, radius);
    if let Some(art) = scene.art {
        let art_radius = if scene.large { 20. * scene.dpi } else { (10. * scene.dpi).min(scene.art_rc.h() * 0.28) };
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
        if let Some((lw, lh, px)) = crate::logo::fit_rgba(scene.logo.w().max(1.) as u32, scene.logo.h().max(1.) as u32) {
            blit_art(&mut pix, scene.logo, (lw, lh, &px), scene.logo.w() * 0.5);
        }
        if scene.logo_hover {
            let tip = crate::i18n::tr("Switch theme");
            let tip_w = (tip.chars().count() as f32 * 7.2 * scene.dpi + 16. * scene.dpi).min(scene.w as f32 - 16.);
            let tip_h = 22. * scene.dpi;
            let tip_l = (scene.logo.r as f32 + 8. * scene.dpi).min(scene.w as f32 - tip_w - 8.);
            let tip_t = if scene.large {
                scene.logo.t as f32 + 6. * scene.dpi
            } else {
                ((scene.h as f32 - tip_h) * 0.5).max(4.)
            };
            fill_round(&mut pix, tip_l, tip_t, tip_w, tip_h, 8. * scene.dpi, rgba(if scene.look == 2 { 0x222222 } else { 0x101010 }, 0.92));
            draw_text(
                &mut pix,
                RectI {
                    l: (tip_l + 8. * scene.dpi) as i32,
                    t: tip_t as i32,
                    r: (tip_l + tip_w - 6. * scene.dpi) as i32,
                    b: (tip_t + tip_h) as i32,
                },
                tip,
                12. * scene.dpi,
                Weight::SEMIBOLD,
                0xffffff,
                false,
            );
        }
    }
    let title_size = (if scene.large { 20. } else if scene.expanded { 16. } else { 14. }) * scene.dpi;
    draw_text_aligned(&mut pix, scene.title_rc, scene.title, title_size, Weight::SEMIBOLD, scene.text, false, scene.large);
    draw_text_aligned(&mut pix, scene.artist_rc, scene.artist, title_size - 2. * scene.dpi, Weight::NORMAL, scene.muted, false, scene.large);

    if !scene.eq.empty() {
        // Fixed waveform from the compact target. It does not animate.
        const BARS: [f32; 14] = [
            0.88, 0.53, 0.47, 0.35, 0.47, 0.59, 1.00, 0.47, 0.24, 0.47, 0.94, 0.88, 0.47, 0.29,
        ];
        let n = BARS.len() as f32;
        let gap = 1.6 * scene.dpi;
        let bw = ((scene.eq.w() - gap * (n - 1.)) / n).max(1.4);
        for (i, level) in BARS.iter().enumerate() {
            let bh = (scene.eq.h() * level).max(3. * scene.dpi);
            let bx = scene.eq.l as f32 + i as f32 * (bw + gap);
            let by = scene.eq.t as f32 + (scene.eq.h() - bh) * 0.5;
            let tone = if scene.look == 2 { 0x2a2a2a } else { 0xffffff };
            fill_round(&mut pix, bx, by, bw, bh, bw * 0.5, rgba(tone, 0.96));
        }
    }

    let hover = if scene.hover { 1. } else { 0. };
    let press = |id: u8| if scene.pressed == Some(id) { 1. } else { 0. };
    if !scene.play.empty() {
        glass_button(&mut pix, scene.play, scene.dark, scene.accent, hover, press(1), true);
        let ink = if scene.look == 2 { 0xffffff } else { 0x121820 };
        blit_icon(&mut pix, scene.play, if scene.playing { Glyph::Pause } else { Glyph::Play }, ink, true, 1.);
    }
    if !scene.prev.empty() {
        glass_button(&mut pix, scene.prev, scene.dark, scene.accent, hover * 0.7, press(2), false);
        blit_icon(&mut pix, scene.prev, Glyph::Prev, scene.text, true, 0.92);
    }
    if !scene.next.empty() {
        glass_button(&mut pix, scene.next, scene.dark, scene.accent, hover * 0.7, press(3), false);
        blit_icon(&mut pix, scene.next, Glyph::Next, scene.text, true, 0.92);
    }
    if !scene.like.empty() {
        if !scene.large {
            glass_button(&mut pix, scene.like, scene.dark, scene.accent, hover * 0.6, press(4), false);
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
        glass_button(&mut pix, scene.shuffle_rc, scene.dark, scene.accent, hover * 0.6, press(6), false);
        blit_icon(&mut pix, scene.shuffle_rc, Glyph::Shuffle, if scene.shuffle { scene.accent } else { scene.text }, true, 0.9);
    }
    if !scene.repeat_rc.empty() {
        glass_button(&mut pix, scene.repeat_rc, scene.dark, scene.accent, hover * 0.6, press(7), false);
        let glyph = if scene.repeat == 2 { Glyph::RepeatOne } else { Glyph::Repeat };
        blit_icon(&mut pix, scene.repeat_rc, glyph, if scene.repeat == 0 { scene.text } else { scene.accent }, true, 0.9);
    }
    if !scene.volume_rc.empty() {
        blit_icon(
            &mut pix,
            scene.volume_rc,
            if scene.muted_audio { Glyph::VolumeMute } else { Glyph::Volume },
            scene.text,
            false,
            0.9,
        );
    }
    if scene.large && !scene.volume_bar.empty() {
        let side = scene.volume_rc.h().max(16.) as i32;
        let gap = (6. * scene.dpi) as i32;
        let right = RectI {
            l: scene.volume_bar.r + gap,
            t: scene.volume_rc.t,
            r: scene.volume_bar.r + gap + side,
            b: scene.volume_rc.b,
        };
        blit_icon(&mut pix, right, Glyph::Volume, scene.muted, false, 0.85);
    }
    if !scene.volume_bar.empty() {
        bar(&mut pix, scene.volume_bar, scene.volume, scene.accent, scene.muted);
    }
    if !scene.seek.empty() {
        let t = if scene.duration_ms == 0 { 0. } else { scene.position_ms as f32 / scene.duration_ms as f32 };
        let seek_tone = if scene.look == 2 { scene.accent } else { 0xffffff };
        bar(&mut pix, scene.seek, t, seek_tone, scene.muted);
    }
    if !scene.elapsed.empty() {
        draw_text(&mut pix, scene.elapsed, &clock(scene.position_ms, false), 11. * scene.dpi, Weight::NORMAL, scene.muted, false);
    }
    if !scene.remain.empty() {
        let label = if scene.large {
            clock(scene.duration_ms, false)
        } else {
            clock(scene.duration_ms.saturating_sub(scene.position_ms), true)
        };
        draw_text(&mut pix, scene.remain, &label, 11. * scene.dpi, Weight::NORMAL, scene.muted, true);
    }
    if scene.show_chrome {
        if !scene.pin.empty() {
            blit_icon(&mut pix, scene.pin, Glyph::Pin, scene.text, true, 0.86);
        }
        if !scene.back.empty() {
            blit_icon(&mut pix, scene.back, Glyph::Back, scene.text, true, 0.85);
        }
        if !scene.theme.empty() {
            blit_icon(
                &mut pix,
                scene.theme,
                if scene.dark { Glyph::Moon } else { Glyph::Sun },
                scene.text,
                true,
                0.86,
            );
        }
    }
    if !scene.close.empty() && (scene.show_chrome || scene.expanded || !scene.island) {
        blit_icon(&mut pix, scene.close, Glyph::Close, scene.text, false, 1.05);
    }
    if scene.welcome_cover > 0.01 {
        draw_welcome(&mut pix, scene, x, y, w, h, radius);
    }
    punch_round(&mut pix, x, y, w, h, radius);
    Some(pix)
}

fn draw_welcome(pix: &mut Pixmap, scene: &Scene, x: f32, y: f32, w: f32, h: f32, radius: f32) {
    let cover = scene.welcome_cover.clamp(0., 1.);
    let content = scene.welcome_content.clamp(0., 1.);
    let (left, right) = accent_gradient(scene.accent, scene.look);
    fill_grad_h(pix, x, y, w, h, radius, rgba(left, cover), rgba(right, cover));
    let compact = h < 140. * scene.dpi;
    let logo_side = ((if compact { 34. } else { 84. }) * scene.dpi * scene.welcome_scale).max(8.);
    let text_size = (if compact { 13. } else { 16. }) * scene.dpi;
    let gap = 8. * scene.dpi;
    let block_h = logo_side + gap + text_size * 1.4;
    let logo_top = y + (h - block_h) * 0.5;
    let logo_left = x + (w - logo_side) * 0.5;
    if let Some((lw, lh, mut px)) = crate::logo::fit_rgba(logo_side.round().max(1.) as u32, logo_side.round().max(1.) as u32) {
        for p in px.chunks_exact_mut(4) {
            p[3] = ((p[3] as f32) * content).round() as u8;
        }
        blit_art(
            pix,
            RectI {
                l: logo_left.round() as i32,
                t: logo_top.round() as i32,
                r: (logo_left + logo_side).round() as i32,
                b: (logo_top + logo_side).round() as i32,
            },
            (lw, lh, &px),
            logo_side * 0.5,
        );
    }
    let ink = if scene.look == 2 { 0x141414 } else { 0xffffff };
    let text_top = logo_top + logo_side + gap;
    draw_welcome_text(
        pix,
        RectI {
            l: (x + 8. * scene.dpi) as i32,
            t: text_top as i32,
            r: (x + w - 8. * scene.dpi) as i32,
            b: (text_top + text_size * 1.5) as i32,
        },
        crate::welcome::TEXT,
        text_size,
        ink,
        content,
    );
}

fn draw_welcome_text(pix: &mut Pixmap, rc: RectI, text: &str, size: f32, color: u32, alpha: f32) {
    if rc.empty() || text.is_empty() || alpha <= 0.01 {
        return;
    }
    let Ok(mut fonts) = fonts().lock() else { return };
    let mut buffer = Buffer::new(&mut fonts.system, Metrics::new(size, size * 1.25));
    buffer.set_size(Some(rc.w()), Some(rc.h()));
    let attrs = Attrs::new()
        .family(Family::Name("Spotify Mix UI Title Cyrillic"))
        .weight(Weight::BOLD);
    buffer.set_text(text, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(&mut fonts.system, false);
    let width = buffer.layout_runs().map(|run| run.line_w).fold(0., f32::max);
    let shift = ((rc.w() - width) * 0.5).max(0.);
    let fg = TextColor::rgba(
        ((color >> 16) & 255) as u8,
        ((color >> 8) & 255) as u8,
        (color & 255) as u8,
        (alpha.clamp(0., 1.) * 255.).round() as u8,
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
                if dx < rc.l || dx >= rc.r || dy < 0 || dy >= dh || dx < 0 || dx >= dw {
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
