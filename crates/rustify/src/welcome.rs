//! Session welcome: a 6-second splash and the optional startup chime.

use rust_glass::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

pub const TEXT: &str = "Kuntify-ға қош келдіңіз!";
const DURATION_MS: u64 = 6000;
const END: f32 = DURATION_MS as f32 / 1000.;
pub const MELODIES: [&str; 4] = ["Get Away (Slowed)", "First Light", "Night Drive", "Aurora"];

static MAIN_START: AtomicU64 = AtomicU64::new(0);
static MINI_START: AtomicU64 = AtomicU64::new(0);
static MAIN_DONE: AtomicBool = AtomicBool::new(false);
static MINI_DONE: AtomicBool = AtomicBool::new(false);
static CHIME_DONE: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub logo: f32,
    pub scale: f32,
    pub bob: f32,
    pub cover: f32,
    t: f32,
    reduce: bool,
}

fn now_ms() -> u64 {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

// Quintic interpolation has zero speed and acceleration at both ends.
fn ease(t: f32, start: f32, end: f32) -> f32 {
    let x = ((t - start) / (end - start)).clamp(0., 1.);
    (x * x * x * (x * (6. * x - 15.) + 10.)).clamp(0., 1.)
}

impl Frame {
    /// Opacity and vertical displacement in em at a position along the greeting.
    pub fn letter(self, u: f32) -> (f32, f32) {
        if self.reduce {
            return (1., 0.);
        }
        let delay = 0.29 + 0.64 * u;
        let rise = ease(self.t, delay, delay + 0.67);
        let settle = ease(self.t, delay + 0.53, delay + 0.95);
        let exit = ease(self.t, END - 0.98 + u * 0.20, END - 0.20 + u * 0.16);
        let wave = 0.042 * (self.t * 3.25 - 4.6 * u).sin();
        let shimmer = 0.075 * (-((self.t - 2.38 - u * 0.92) / 0.30).powi(2)).exp();
        let lift = -0.62 * (1. - rise) + 0.062 * (rise - settle) + (wave + shimmer) * settle + exit * 0.34;
        (ease(self.t, delay, delay + 0.55) * (1. - exit) * self.cover, lift)
    }
}

pub(crate) fn curve(elapsed_ms: u64, reduce: bool) -> Option<Frame> {
    if elapsed_ms >= DURATION_MS {
        return None;
    }
    if reduce {
        return Some(Frame {
            logo: 1.,
            scale: 1.,
            bob: 0.,
            cover: 1.,
            t: 0.,
            reduce,
        });
    }
    let t = elapsed_ms as f32 / 1000.;
    let enter = ease(t, 0., 0.78);
    let rest = ease(t, 0.57, 1.15);
    let exit = ease(t, END - 0.96, END - 0.04);
    let cover = 1. - ease(t, END - 0.72, END);
    Some(Frame {
        logo: ease(t, 0., 0.58) * (1. - exit) * cover,
        scale: 0.67 + 0.375 * enter - 0.045 * rest + 0.015 * (3.9 * t).sin() * rest - 0.09 * exit,
        bob: (1. - enter) * 0.20 - 0.029 * (t * 2.82 - 0.5).sin() * enter - exit * 0.09,
        cover,
        t,
        reduce,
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
    ui.painter().gradient(
        screen,
        0.,
        Color::hex(a),
        Color::hex(b),
        vec2(1., 0.35 + 0.32 * (frame.t * 1.12).sin()),
    );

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
    let mark = center - vec2(0., (gap + layout.size.y) * 0.5 - frame.bob * side);
    let t = frame.t;
    let k = side * frame.scale;
    let tone = Color::hex(ink);
    ui.opacity = frame.logo;
    let halo = Rect::from_center_size(mark, Vec2::splat(k * 1.06));
    ui.painter().shadow(
        halo,
        Corner::Capsule,
        side * 0.32,
        Color::hex(0x1ed975).fade(if dark { 0.3 } else { 0.14 }),
    );
    ui.painter()
        .stroke(halo, Corner::Capsule, (side * 0.007).max(1.), tone.fade(0.16));
    let spin = t * 1.68 + (t * 2.1).sin() * 0.22;
    for dir in [-1., 1.] {
        let a = spin + if dir < 0. { 0. } else { std::f32::consts::PI };
        ui.painter().arc(
            mark,
            k * 0.59,
            (side * 0.014).max(1.),
            a,
            1.32,
            tone.fade(0.),
            tone.fade(0.58),
        );
        for i in 0..14 {
            let n = i as f32;
            let u = n / 13.;
            let spread = if frame.reduce {
                1.
            } else {
                ease(t, 0.13 + u * 0.42, 0.76 + u * 0.58)
            };
            let phase = t * 5.3 - n * 0.74;
            let pulse = 0.5 + 0.32 * phase.sin() + 0.18 * (phase * 1.73 + t * 0.53).sin();
            let height = side * (0.055 + 0.50 * pulse) * (1. - u * 0.82) * spread;
            let offset = side * (0.71 + n * 0.083) * (0.72 + 0.28 * spread);
            let bar = Rect::from_center_size(mark + vec2(dir * offset, 0.), vec2(side * 0.033, height));
            ui.painter()
                .fill(bar, Corner::Capsule, tone.fade((0.72 - 0.54 * u) * spread));
        }
    }
    crate::logo::draw(&mut ui, Rect::from_center_size(mark, Vec2::splat(k)));
    // Keep one shaped line, including kerning and the Cyrillic fallback. Move
    // rasterized glyph quads at fractional pixels without reflow or baseline snaps.
    let label = center + vec2(0., (side + gap) * 0.5);
    let origin = label - layout.size * 0.5;
    ui.opacity = 1.;
    let last = TEXT.chars().count().saturating_sub(1).max(1) as f32;
    ui.painter()
        .text_sung(origin, &layout, [tone.fade(0.), tone], 1., label, |at| {
            let u = TEXT.get(..at).unwrap_or(TEXT).chars().count() as f32 / last;
            let (alpha, lift) = frame.letter(u.min(1.));
            rust_glass::paint::Sung {
                lit: rust_glass::paint::Lit::Part(alpha),
                lift,
                ..Default::default()
            }
        });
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
    fn six_second_motion_is_continuous_and_optional() {
        let still = curve(0, true).unwrap();
        assert_eq!(still.letter(0.4), (1., 0.));
        for ms in 0..DURATION_MS {
            assert_eq!(curve(ms, true), Some(still));
            let f = curve(ms, false).unwrap();
            let prev = curve(ms.saturating_sub(1), false).unwrap();
            assert!((f.logo - prev.logo).abs() < 0.005);
            for u in [0., 0.4, 1.] {
                let (alpha, y) = f.letter(u);
                let (before, last_y) = prev.letter(u);
                assert!((0.0..=1.0).contains(&alpha));
                assert!((alpha - before).abs() < 0.006 && (y - last_y).abs() < 0.004);
                if (1500..5000).contains(&ms) {
                    assert_eq!(alpha, 1.);
                    assert!(y.abs() < 0.13);
                }
            }
        }
        assert!(curve(800, false).unwrap().letter(0.).0 > curve(800, false).unwrap().letter(1.).0);
        assert!(curve(5999, false).unwrap().cover < 0.001);
        assert!(curve(6000, false).is_none() && curve(6000, true).is_none());
    }

    #[test]
    fn get_away_fades_across_the_transition_to_the_main_window() {
        assert_eq!(MELODIES[0], "Get Away (Slowed)");
        assert_eq!(TONES.len(), MELODIES.len());
        for (index, wav) in TONES.into_iter().enumerate() {
            assert_eq!(&wav[..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[36..40], b"data");
            assert_eq!(u16::from_le_bytes(wav[20..22].try_into().unwrap()), 1);
            assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
            let rate = u32::from_le_bytes(wav[28..32].try_into().unwrap());
            let data = u32::from_le_bytes(wav[40..44].try_into().unwrap());
            let length = if index == 0 { DURATION_MS + 2000 } else { 5000 };
            assert_eq!(1000 * data as u64, length * rate as u64);
            if index == 0 {
                let peak = |start_ms: usize, end_ms: usize| {
                    let at = |ms| 44 + ms * rate as usize / 1000;
                    wav[at(start_ms)..at(end_ms)].chunks_exact(2)
                        .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs())
                        .max().unwrap()
                };
                assert!(peak(0, 100) < 150);
                assert!(peak(6000, 6500) > 500);
                assert!(peak(7400, 7600) < peak(6000, 6500) / 3);
                assert!(peak(7900, 8000) < 50);
            }
            assert_eq!(data as usize + 44, wav.len());
            assert!(wav.ends_with(&[0; 4]));
            assert_eq!(half_volume(wav).len(), wav.len());
        }
    }

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn render_welcome_preview() {
        use rust_glass::headless::Headless;
        struct Sample(bool, u64);
        impl App for Sample {
            fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
                let screen = ctx.screen;
                let back = ctx.layer(Id::new("intro-backdrop"), Order::Background);
                ctx.painter(back, screen).fill(screen, 0., Color::hex(0x101420));
                paint_main(ctx, curve(self.1, false).unwrap(), 0x8b5cf6, self.0);
            }
        }
        let mut host = Headless::new(1100, 660, 1.).unwrap();
        crate::setup_fonts(&mut host.ctx);
        if let Some(output) = std::env::var_os("KUNTIFY_RENDER_INTRO") {
            use std::io::Write;
            let mut stream = std::io::BufWriter::new(std::fs::File::create_new(output).unwrap());
            for i in 0..DURATION_MS * 60 / 1000 {
                host.step(&mut Sample(true, (i * 1000 + 30) / 60), 1. / 60., &[]);
                stream.write_all(&host.pixels()).unwrap();
            }
            stream.flush().unwrap();
        }
        for (dark, time) in [
            (true, 600),
            (true, 1200),
            (true, 2500),
            (false, 2700),
            (true, 4500),
            (true, 5500),
        ] {
            host.step(&mut Sample(dark, time), 0.016, &[]);
            let img = image::RgbaImage::from_raw(1100, 660, host.pixels()).unwrap();
            if let Some(dir) = std::env::var_os("KUNTIFY_PREVIEW_DIR") {
                img.save(std::path::Path::new(&dir).join(format!("main-{dark}-{time}.png")))
                    .unwrap();
            }
        }
    }
}

#[cfg(any(windows, test))]
static TONES: [&[u8]; MELODIES.len()] = [
    include_bytes!("../../../assets/startup-get-away.wav"),
    include_bytes!("../../../assets/startup-piano.wav"),
    include_bytes!("../../../assets/startup-drive.wav"),
    include_bytes!("../../../assets/startup-chime.wav"),
];

/// The first welcome owns the chime, even if it was muted.
pub fn maybe_chime(choice: Option<usize>) {
    if CHIME_DONE.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some(index) = choice {
        play_chime(index);
    }
}

#[cfg(windows)]
fn play_chime(index: usize) {
    let wav = TONES.get(index).copied().unwrap_or(TONES[0]);
    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;
    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(sound: *const u16, module: isize, flags: u32) -> i32;
    }
    // PlaySound has no volume of its own. Scale the bundled PCM to about half.
    static PLAY: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let bytes = PLAY.get_or_init(|| half_volume(wav));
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
fn play_chime(_: usize) {}
