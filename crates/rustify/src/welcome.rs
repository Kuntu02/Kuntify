//! Session welcome: a 4-second splash and the optional startup chime.

use rust_glass::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const TEXT: &str = "Kuntify-ға қош келдіңіз!";
const DURATION_MS: u64 = 4000;

static MAIN_START: AtomicU64 = AtomicU64::new(0);
static MINI_START: AtomicU64 = AtomicU64::new(0);
static MAIN_DONE: AtomicBool = AtomicBool::new(false);
static MINI_DONE: AtomicBool = AtomicBool::new(false);
static CHIME_DONE: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy)]
pub struct Frame {
    pub logo: f32,
    pub title: f32,
    pub rise: f32,
    pub phase: f32,
    pub scale: f32,
    /// Opacity of the cover that hides the window underneath.
    pub cover: f32,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn curve(elapsed_ms: u64, reduce: bool) -> Option<Frame> {
    if elapsed_ms >= DURATION_MS {
        return None;
    }
    let t = elapsed_ms as f32 / 1000.;
    let ease = |x: f32| {
        if reduce {
            1.
        } else {
            1. - (1. - x.clamp(0., 1.)).powi(3)
        }
    };
    let logo = ease(t / 0.55);
    let title = ease((t - 0.09) / 0.56);
    let cover = ease((DURATION_MS - elapsed_ms) as f32 / 350.);
    Some(Frame {
        logo: logo * cover,
        title: title * cover,
        rise: 1. - title,
        phase: if reduce { 0. } else { t * 5. },
        scale: 0.78 + 0.22 * logo,
        cover,
    })
}

/// Reserve enough contrast for the letters at both ends of every gradient.
pub(crate) fn colors(accent: u32, dark: bool) -> (u32, u32, u32) {
    let base: u32 = if dark { 0x0b1020 } else { 0xffffff };
    let blend = |weight: u32| {
        let channel = |n: u32| ((((accent >> n) & 255) * weight + ((base >> n) & 255) * (100 - weight)) / 100) << n;
        channel(16) | channel(8) | channel(0)
    };
    if dark {
        (blend(38), blend(11), 0xffffff)
    } else {
        (blend(35), blend(7), 0x0c1425)
    }
}

pub(crate) fn paint_main(ctx: &mut Context, frame: Frame, accent: u32, dark: bool) {
    let screen = ctx.screen;
    let id = Id::new("welcome-splash");
    let layer = ctx.layer(id, Order::Tooltip);
    let mut ui = Ui::new(ctx, layer, id, screen);
    ui.clip = screen;
    let (a, b, ink) = colors(accent, dark);
    ui.opacity = frame.cover;
    ui.painter()
        .gradient(screen, 0., Color::hex(a), Color::hex(b), vec2(1., 0.35));

    // Shape with the bundled title families before laying out the whole block.
    // Keep glyph sizes stable during the animation, including fractional DPI.
    let mut size = (screen.width() * 0.051)
        .clamp(34., 62.)
        .min(screen.height() * 0.12)
        .max(1.);
    // Black adds negative tracking to display type. Use the bold face at
    // its native spacing to keep the Kazakh strokes separated.
    let title = |size| TextStyle::new(size).weight(Weight::Bold);
    let mut layout = ui.layout_text(TEXT, &title(size));
    let max_width = screen.width() * 0.88;
    if layout.size.x > max_width {
        size = (size * max_width / layout.size.x).floor().max(1.);
        layout = ui.layout_text(TEXT, &title(size));
    }
    let side = (size * 2.55).min(screen.height() * 0.26);
    let gap = size * 0.56;
    let center = screen.center();
    let mark = center - vec2(0., (gap + layout.size.y) * 0.5);
    ui.opacity = frame.logo;
    for dir in [-1., 1.] {
        for i in 0..9 {
            let n = i as f32;
            let pulse = 0.5 + 0.5 * (frame.phase - n * 1.28).sin();
            let height = side * (0.10 + 0.39 * pulse) * (1. - n * 0.075);
            let offset = side * (0.72 + n * 0.087);
            let bar = Rect::from_center_size(mark + vec2(dir * offset, 0.), vec2(side * 0.042, height));
            ui.painter()
                .fill(bar, Corner::Capsule, Color::hex(ink).fade(0.62 - n * 0.055));
        }
    }
    crate::logo::draw(&mut ui, Rect::from_center_size(mark, vec2(side, side) * frame.scale));
    let label = center + vec2(0., (side + gap) * 0.5 + frame.rise * size * 0.52);
    ui.opacity = frame.title;
    ui.painter()
        .text_centered(Rect::from_center_size(label, layout.size), &layout, Color::hex(ink), 1.);
}

fn tick(start: &AtomicU64, done: &AtomicBool, visible: bool, game: bool, reduce: bool) -> Option<Frame> {
    if done.load(Ordering::Relaxed) {
        return None;
    }
    if game {
        done.store(true, Ordering::Relaxed);
        start.store(0, Ordering::Relaxed);
        return None;
    }
    if !visible {
        return None;
    }
    let now = now_ms().max(1);
    let began = start.load(Ordering::Relaxed);
    let began = if began == 0 {
        start.store(now, Ordering::Relaxed);
        now
    } else {
        began
    };
    match curve(now.saturating_sub(began), reduce) {
        Some(frame) => Some(frame),
        None => {
            done.store(true, Ordering::Relaxed);
            None
        }
    }
}

/// Main-window welcome. Starts the first time the window is actually shown.
pub fn main_frame(visible: bool, game: bool, reduce: bool) -> Option<Frame> {
    tick(&MAIN_START, &MAIN_DONE, visible, game, reduce)
}

/// Mini-player welcome, the first time the mini player appears in this session.
pub fn mini_frame(game: bool, reduce: bool) -> Option<Frame> {
    tick(&MINI_START, &MINI_DONE, true, game, reduce)
}

pub fn mini_running() -> bool {
    !MINI_DONE.load(Ordering::Relaxed) && MINI_START.load(Ordering::Relaxed) != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn four_seconds_with_a_stationary_reading_interval() {
        assert_eq!(curve(0, false).unwrap().cover, 1.);
        assert!(curve(220, false).unwrap().rise > 0.);
        for ms in [660, 1500, 2800, 3650] {
            let f = curve(ms, false).unwrap();
            assert_eq!((f.title, f.rise, f.scale), (1., 0., 1.));
        }
        assert!(curve(3900, false).unwrap().title < 1.);
        for ms in [0, 500, 3999] {
            let f = curve(ms, true).unwrap();
            assert_eq!((f.title, f.rise, f.phase, f.scale), (1., 0., 0., 1.));
        }
        assert!(curve(4000, false).is_none() && curve(4000, true).is_none());
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn render_welcome_preview() {
        use rust_glass::headless::Headless;
        struct Sample(bool, u64);
        impl App for Sample {
            fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
                paint_main(ctx, curve(self.1, false).unwrap(), 0x8b5cf6, self.0);
            }
        }
        let mut host = Headless::new(1100, 660, 1.).unwrap();
        crate::setup_fonts(&mut host.ctx);
        for (dark, time) in [(true, 180), (true, 1200), (false, 1200)] {
            host.step(&mut Sample(dark, time), 0.016, &[]);
            let img = image::RgbaImage::from_raw(1100, 660, host.pixels()).unwrap();
            if let Some(dir) = std::env::var_os("KUNTIFY_PREVIEW_DIR") {
                img.save(std::path::Path::new(&dir).join(format!("main-{dark}-{time}.png")))
                    .unwrap();
            }
        }
    }
}

/// Play the bundled chime once, with the first welcome of the session.
pub fn maybe_chime(enabled: bool, music_playing: bool, game: bool) {
    if CHIME_DONE.swap(true, Ordering::Relaxed) {
        return;
    }
    let _ = music_playing;
    if !enabled || game {
        return;
    }
    play_chime();
}

#[cfg(windows)]
fn play_chime() {
    const WAV: &[u8] = include_bytes!("../../../assets/startup-chime.wav");
    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;
    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(sound: *const u16, module: isize, flags: u32) -> i32;
    }
    // PlaySound has no volume of its own. Scale the bundled PCM to about half.
    static PLAY: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let bytes = PLAY.get_or_init(|| half_volume(WAV));
    unsafe {
        let _ = PlaySoundW(bytes.as_ptr() as *const u16, 0, SND_ASYNC | SND_NODEFAULT | SND_MEMORY);
    }
}

/// Halve 16-bit PCM samples. Leaves the header and any non-PCM file unchanged.
fn half_volume(wav: &[u8]) -> Vec<u8> {
    let mut out = wav.to_vec();
    if out.len() < 44 || &out[0..4] != b"RIFF" || &out[8..12] != b"WAVE" {
        return out;
    }
    let mut at = 12usize;
    let mut bits = 0u16;
    let mut data = None;
    while at + 8 <= out.len() {
        let id = &out[at..at + 4];
        let size = u32::from_le_bytes(out[at + 4..at + 8].try_into().unwrap()) as usize;
        let body = at + 8;
        if id == b"fmt " && body + 16 <= out.len() {
            bits = u16::from_le_bytes(out[body + 14..body + 16].try_into().unwrap());
        } else if id == b"data" {
            data = Some((body, size.min(out.len().saturating_sub(body))));
            break;
        }
        at = body + size + (size & 1);
    }
    if bits != 16 {
        return out;
    }
    if let Some((body, size)) = data {
        let end = body + size - (size & 1);
        let mut i = body;
        while i + 1 < end {
            let sample = i16::from_le_bytes([out[i], out[i + 1]]);
            let quiet = (sample as i32 / 2) as i16;
            out[i..i + 2].copy_from_slice(&quiet.to_le_bytes());
            i += 2;
        }
    }
    out
}

#[cfg(not(windows))]
fn play_chime() {}
