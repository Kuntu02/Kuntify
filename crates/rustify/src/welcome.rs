//! Session welcome: a 4-second splash and the optional startup chime.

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
    /// Opacity of the logo and greeting.
    pub content: f32,
    /// Scale of the logo and greeting while they ease in.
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

fn curve(elapsed_ms: u64, reduce: bool) -> Option<Frame> {
    if elapsed_ms >= DURATION_MS {
        return None;
    }
    let t = elapsed_ms as f32 / 1000.;
    let fade_in = 0.30;
    let fade_out = 0.38;
    let appear = if reduce { 1. } else { (t / fade_in).clamp(0., 1.) };
    let ease = 1. - (1. - appear).powi(3);
    let leave = ((DURATION_MS as f32 / 1000. - t) / fade_out).clamp(0., 1.);
    let cover_in = if reduce { 1. } else { (t / 0.16).clamp(0., 1.) };
    Some(Frame {
        content: ease * leave,
        scale: if reduce { 1. } else { 0.88 + 0.12 * ease },
        cover: cover_in * leave,
    })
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
pub fn mini_frame(game: bool) -> Option<Frame> {
    tick(&MINI_START, &MINI_DONE, true, game, false)
}

pub fn mini_running() -> bool {
    !MINI_DONE.load(Ordering::Relaxed) && MINI_START.load(Ordering::Relaxed) != 0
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
