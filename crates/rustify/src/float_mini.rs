//! Separate always-on-top mini player, modeled on Spotify's desktop miniplayer.
//! The compact strip shows art, title, artist and transport. Dragging an edge
//! or the corner grip resizes it; past the expand threshold the cover fills
//! the window and the controls sit on a hover overlay.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub title: String,
    pub artist: String,
    pub source: String,
    pub art_url: String,
    pub art_fallback: String,
    pub playing: bool,
    pub liked: bool,
    pub can_like: bool,
    pub shuffle: bool,
    /// 0 off, 1 repeat context, 2 repeat one track.
    pub repeat: u8,
    pub volume: f32,
    pub muted: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub accent: u32,
    pub bg: u32,
    pub text: u32,
    pub muted_text: u32,
    pub corner: f32,
    pub font: f32,
    pub dark: bool,
    /// 0 main gradient, 1 plain dark, 2 plain light.
    pub look: u8,
    pub style: u8,
    pub levels: [f32; 8],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Toggle,
    Next,
    Previous,
    Like,
    Shuffle,
    Repeat,
    Seek(u64),
    Volume(f32),
    Mute,
    Close,
    ShowMain,
    Pin(bool),
    Accent(u32),
    Theme(u8),
    Style(u8),
}

static OPEN: AtomicBool = AtomicBool::new(false);
static SNAP: Mutex<Snapshot> = Mutex::new(Snapshot {
    title: String::new(),
    artist: String::new(),
    source: String::new(),
    art_url: String::new(),
    art_fallback: String::new(),
    playing: false,
    liked: false,
    can_like: false,
    shuffle: false,
    repeat: 0,
    volume: 0.7,
    muted: false,
    position_ms: 0,
    duration_ms: 0,
    accent: 0xb56cff,
    bg: 0x10121a,
    text: 0xf4f2fb,
    muted_text: 0xa8a6b8,
    corner: 16.,
    font: 15.,
    dark: true,
    look: 0,
    style: 6,
    levels: [0.2; 8],
});
static CMDS: Mutex<VecDeque<Command>> = Mutex::new(VecDeque::new());
static WAKER: OnceLock<rust_glass::context::Waker> = OnceLock::new();

pub fn set_waker(waker: Option<rust_glass::context::Waker>) {
    if let Some(waker) = waker {
        let _ = WAKER.set(waker);
    }
}

fn wake() {
    if let Some(w) = WAKER.get() {
        w.wake();
    }
}

fn push(cmd: Command) {
    if let Ok(mut q) = CMDS.lock() {
        if q.len() < 24 {
            q.push_back(cmd);
        }
    }
    wake();
}

pub fn poll() -> Option<Command> {
    CMDS.lock().ok()?.pop_front()
}

pub fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

pub fn publish(snapshot: Snapshot) {
    let changed = SNAP
        .lock()
        .map(|mut slot| {
            if *slot == snapshot {
                false
            } else {
                *slot = snapshot;
                true
            }
        })
        .unwrap_or(true);
    if !changed {
        return;
    }
    #[cfg(windows)]
    {
        imp::invalidate();
        imp::refit();
    }
}

/// The mini player draws a seek bar, so progress has to be published while it is open.
pub fn shows_progress() -> bool {
    is_open()
}

pub fn open() {
    OPEN.store(true, Ordering::Relaxed);
    #[cfg(windows)]
    imp::open();
}

pub fn close() {
    OPEN.store(false, Ordering::Relaxed);
    #[cfg(windows)]
    imp::close();
}

pub fn shutdown() {
    close();
}

#[cfg(not(windows))]
pub fn pinned() -> bool {
    true
}

#[cfg(windows)]
pub fn pinned() -> bool {
    imp::pinned()
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::atomic::{AtomicI32, AtomicIsize, AtomicU32, AtomicU64};
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection,
        CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, GetDC, ReleaseDC, SetWindowRgn,
        FillRect, GetStockObject, InvalidateRect, ScreenToClient, SelectObject, SetBkMode, SetStretchBltMode,
        SetTextColor, StretchDIBits, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
        CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
        DIB_RGB_COLORS, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER,
        FF_DONTCARE, FW_BOLD, FW_NORMAL, HALFTONE, HOLLOW_BRUSH, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
        PS_SOLID, SRCCOPY, TRANSPARENT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;
    // windows 0.62 does not export this message id from WindowsAndMessaging.
    const WM_MOUSELEAVE: u32 = 0x02A3;

    const CLASS: &str = "KuntifyMiniPlayer";
    const TIMER_TOP: usize = 1;
    const TIMER_FADE: usize = 2;
    const TIMER_WELCOME: usize = 3;
    const MIN_W: i32 = 260;
    const MIN_H: i32 = 72;
    const DEFAULT_W: i32 = 360;
    const DEFAULT_H: i32 = 470;
    const COMPACT_MAX_H: i32 = 280;
    const EXPANDED_MIN_H: i32 = 360;
    const MAX_SIDE: i32 = 980;

    static HWND_RAW: AtomicIsize = AtomicIsize::new(0);
    static PINNED: AtomicBool = AtomicBool::new(true);
    static TIMER_MS: AtomicU32 = AtomicU32::new(3000);
    static STARTED: AtomicBool = AtomicBool::new(false);
    static ART: Mutex<Option<Art>> = Mutex::new(None);
    static ART_LOADING: Mutex<String> = Mutex::new(String::new());
    static HOVER: AtomicBool = AtomicBool::new(false);
    static LOGO_HOVER: AtomicBool = AtomicBool::new(false);
    static OVERLAY: AtomicI32 = AtomicI32::new(0);
    static LAST_MOVE: AtomicU64 = AtomicU64::new(0);
    static VOLUME_OPEN: AtomicBool = AtomicBool::new(false);

    struct Art {
        url: String,
        w: u32,
        h: u32,
        rgba: Vec<u8>,
        fit_w: u32,
        fit_h: u32,
        cover: bool,
        bgra: Vec<u8>,
    }

    #[derive(Clone, Copy)]
    struct Place {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Edge {
        None,
        Left,
        Right,
        Top,
        Bottom,
        TopLeft,
        TopRight,
        BottomLeft,
        BottomRight,
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Hit {
        Like,
        Play,
        Next,
        Prev,
        Shuffle,
        Repeat,
        Volume,
        VolumeBar,
        Pin,
        Back,
        Close,
        Theme,
        Seek,
        Drag,
    }

    #[derive(Clone, Copy)]
    struct Layout {
        art: RECT,
        title: RECT,
        artist: RECT,
        like: RECT,
        play: RECT,
        next: RECT,
        prev: RECT,
        shuffle: RECT,
        repeat: RECT,
        volume: RECT,
        volume_bar: RECT,
        pin: RECT,
        back: RECT,
        close: RECT,
        theme: RECT,
        logo: RECT,
        seek: RECT,
        elapsed: RECT,
        remain: RECT,
        eq: RECT,
        expanded: bool,
        large: bool,
        tiny: bool,
        dpi: f32,
        morph: f32,
    }

    struct Resize {
        edge: Edge,
        sx: i32,
        sy: i32,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    static DRAG: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);
    static RESIZE: Mutex<Option<Resize>> = Mutex::new(None);
    static SEEKING: AtomicBool = AtomicBool::new(false);
    static VOLUMING: AtomicBool = AtomicBool::new(false);

    fn hwnd() -> HWND {
        HWND(HWND_RAW.load(Ordering::Relaxed) as *mut _)
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn now_ms() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
    }

    fn place_path() -> std::path::PathBuf {
        rustify_core::user_data::data_dir().join("miniplayer.json")
    }

    fn default_place() -> Place {
        let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(DEFAULT_H);
        Place {
            x: 16,
            y: ((screen_h - DEFAULT_H) / 2).max(16),
            w: DEFAULT_W,
            h: DEFAULT_H,
        }
    }

    fn load_place() -> Place {
        let fallback = default_place();
        let Ok(bytes) = std::fs::read(place_path()) else { return fallback };
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else { return fallback };
        Place {
            x: v.get("x").and_then(|n| n.as_i64()).unwrap_or(fallback.x as i64) as i32,
            y: v.get("y").and_then(|n| n.as_i64()).unwrap_or(fallback.y as i64) as i32,
            w: v.get("w").and_then(|n| n.as_i64()).unwrap_or(DEFAULT_W as i64) as i32,
            h: v.get("h").and_then(|n| n.as_i64()).unwrap_or(DEFAULT_H as i64) as i32,
        }
        .clamp()
    }

    fn on_screen(mut place: Place) -> Place {
        let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1);
        let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1);
        place.x = place.x.clamp(0, (sw - place.w).max(0));
        place.y = place.y.clamp(0, (sh - place.h).max(0));
        place
    }

    fn style_id() -> u8 {
        SNAP.lock().map(|s| s.style).unwrap_or(6).clamp(5, 12)
    }

    fn style_size(dpi: f32, hover: bool) -> (i32, i32) {
        let (w, h) = match style_id() {
            5 => (428., 96.),
            6 => (360., 470.),
            7 => (488., 112.),
            8 => (308., 348.),
            9 => (368., 80.),
            10 => (388., 448.),
            11 => (548., 108.),
            _ => (508., 120.),
        };
        (px(dpi, w), px(dpi, h))
    }

    fn island_compact_size(dpi: f32) -> (i32, i32) {
        (px(dpi, 382.), px(dpi, 76.))
    }

    fn compact(mut place: Place) -> Place {
        let (w, h) = if style_id() == 6 {
            island_compact_size(1.)
        } else {
            style_size(1., false)
        };
        place.w = w;
        place.h = h;
        place
    }

    fn island_large_size(w: i32, h: i32, dpi: f32) -> bool {
        style_id() == 6 && h >= px(dpi, 240.) && w >= px(dpi, 280.)
    }

    fn keep_on_screen(hwnd: HWND) {
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
            return;
        }
        let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1);
        let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1);
        let w = (rect.right - rect.left).max(1);
        let h = (rect.bottom - rect.top).max(1);
        let x = rect.left.clamp(0, (sw - w).max(0));
        let y = rect.top.clamp(0, (sh - h).max(0));
        if x != rect.left || y != rect.top {
            unsafe {
                let _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }

    fn fit_style(hwnd: HWND) {
        let (cw, ch) = client_size(hwnd);
        let dpi = dpi_of(hwnd);
        if island_large_size(cw, ch, dpi) {
            keep_on_screen(hwnd);
            round(hwnd);
            unsafe { present(hwnd); }
            return;
        }
        let (w, h) = if style_id() == 6 && ch < px(dpi, 180.) {
            island_compact_size(dpi)
        } else {
            style_size(dpi, false)
        };
        let mut rect = RECT::default();
        let (x, y) = if unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok() {
            (rect.left, rect.top)
        } else {
            let place = default_place();
            (place.x, place.y)
        };
        unsafe {
            let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        keep_on_screen(hwnd);
        round(hwnd);
        unsafe { present(hwnd); }
    }

    fn show_compact(hwnd: HWND) {
        let place = default_place();
        let (x, y) = (place.x, place.y);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        let dpi = dpi_of(hwnd);
        let (cw, ch) = if style_id() == 6 { island_compact_size(dpi) } else { style_size(dpi, false) };
        unsafe {
            let _ = SetWindowPos(hwnd, None, x, y, cw, ch, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        fit_style(hwnd);
        raise(hwnd);
    }

    impl Place {
        fn clamp(mut self) -> Self {
            self.w = self.w.clamp(MIN_W, MAX_SIDE);
            self.h = self.h.clamp(MIN_H, MAX_SIDE);
            self
        }
    }

    fn snap_window(hwnd: HWND) {
        let (w, h) = client_size(hwnd);
        let dpi = dpi_of(hwnd);
        let next_w = w.max(px(dpi, MIN_W as f32)).min(px(dpi, MAX_SIDE as f32));
        let next_h = if style_id() == 6 {
            if h < px(dpi, 180.) {
                px(dpi, 76.)
            } else {
                h.clamp(px(dpi, 420.), px(dpi, 560.))
            }
        } else if h < px(dpi, COMPACT_MAX_H as f32) {
            h.clamp(px(dpi, MIN_H as f32), px(dpi, 96.))
        } else {
            h.max(px(dpi, EXPANDED_MIN_H as f32))
        }
        .min(px(dpi, MAX_SIDE as f32));
        let next_w = if style_id() == 6 && next_h >= px(dpi, 240.) {
            next_w.clamp(px(dpi, 340.), px(dpi, 480.))
        } else if style_id() == 6 {
            px(dpi, 382.)
        } else {
            next_w
        };
        if next_w != w || next_h != h {
            unsafe {
                let _ = SetWindowPos(hwnd, None, 0, 0, next_w, next_h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        keep_on_screen(hwnd);
    }

    fn save_place(hwnd: HWND) {
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() {
            return;
        }
        let dpi = dpi_of(hwnd);
        let (sw, sh) = if style_id() == 6 { island_compact_size(dpi) } else { style_size(dpi, false) };
        let body = serde_json::json!({
            "x": rect.left,
            "y": rect.top,
            "w": if style_id() == 6 && !island_large_size(rect.right - rect.left, rect.bottom - rect.top, dpi) { sw } else { rect.right - rect.left },
            "h": if style_id() == 6 && !island_large_size(rect.right - rect.left, rect.bottom - rect.top, dpi) { sh } else { rect.bottom - rect.top },
            "pinned": PINNED.load(Ordering::Relaxed),
        });
        let _ = std::fs::create_dir_all(rustify_core::user_data::data_dir());
        let _ = std::fs::write(place_path(), body.to_string());
    }

    pub fn pinned() -> bool {
        PINNED.load(Ordering::Relaxed)
    }

    fn topmost(hwnd: HWND) -> bool {
        let style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
        style & WS_EX_TOPMOST.0 as u32 != 0
    }

    static LAST_STYLE: AtomicU32 = AtomicU32::new(6);

    pub fn refit() {
        let style = style_id() as u32;
        if LAST_STYLE.swap(style, Ordering::Relaxed) == style {
            return;
        }
        let raw = HWND_RAW.load(Ordering::Relaxed);
        if raw != 0 {
            fit_style(hwnd());
        }
    }

    pub fn invalidate() {
        let raw = HWND_RAW.load(Ordering::Relaxed);
        if raw != 0 {
            unsafe {
                let _ = InvalidateRect(Some(hwnd()), None, false);
            }
        }
        ensure_art();
    }

    pub fn open() {
        if !STARTED.swap(true, Ordering::SeqCst) {
            if let Ok(bytes) = std::fs::read(place_path()) {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                    if let Some(p) = v.get("pinned").and_then(|n| n.as_bool()) {
                        PINNED.store(p, Ordering::Relaxed);
                    }
                }
            }
            std::thread::Builder::new()
                .name("kuntify-mini".into())
                .spawn(run)
                .ok();
        } else {
            let raw = HWND_RAW.load(Ordering::Relaxed);
            if raw != 0 {
                show_compact(hwnd());
            }
        }
    }

    pub fn close() {
        let raw = HWND_RAW.load(Ordering::Relaxed);
        if raw != 0 {
            unsafe {
                let _ = ShowWindow(hwnd(), SW_HIDE);
            }
        }
    }

    fn request_close(hwnd: HWND) {
        push(Command::Close);
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        OPEN.store(false, Ordering::Relaxed);
    }

    fn raise(w: HWND) {
        let level = if PINNED.load(Ordering::Relaxed) { HWND_TOPMOST } else { HWND_NOTOPMOST };
        unsafe {
            let _ = SetWindowPos(w, Some(level), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    fn run() {
        unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default();
            let class = wide(CLASS);
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                lpszClassName: PCWSTR(class.as_ptr()),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let place = on_screen(compact(load_place()));
            let title = wide("Kuntify Mini Player");
            let ex = WS_EX_TOOLWINDOW | WS_EX_LAYERED | if PINNED.load(Ordering::Relaxed) { WS_EX_TOPMOST } else { WINDOW_EX_STYLE(0) };
            let hwnd = CreateWindowExW(
                ex,
                PCWSTR(class.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP | WS_SYSMENU,
                place.x,
                place.y,
                place.w,
                place.h,
                None,
                None,
                Some(instance.into()),
                None,
            );
            let Ok(hwnd) = hwnd else { return };
            HWND_RAW.store(hwnd.0 as isize, Ordering::Relaxed);
            set_icon(hwnd);
            round(hwnd);
            fit_style(hwnd);
            raise(hwnd);
            let _ = SetTimer(Some(hwnd), TIMER_TOP, 3000, None);
            if OPEN.load(Ordering::Relaxed) {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).into() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    fn round(hwnd: HWND) {
        #[link(name = "dwmapi")]
        extern "system" {
            fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const core::ffi::c_void, size: u32) -> i32;
        }
        let corner: u32 = 1; // DWMWCP_DONOTROUND
        let nc: u32 = 1; // DWMNCRP_DISABLED
        unsafe {
            DwmSetWindowAttribute(hwnd.0 as isize, 33, &corner as *const u32 as *const _, 4);
            DwmSetWindowAttribute(hwnd.0 as isize, 2, &nc as *const u32 as *const _, 4);
            // Per-pixel alpha draws the card. A window region would jag the edge.
            let _ = SetWindowRgn(hwnd, None, true);
        }
    }

    fn set_icon(hwnd: HWND) {
        unsafe {
            let instance = GetModuleHandleW(None).unwrap_or_default();
            // winresource stores the application icon as resource 1.
            if let Ok(icon) = LoadIconW(Some(instance.into()), PCWSTR(1usize as *const u16)) {
                let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(icon.0 as isize)));
                let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(icon.0 as isize)));
            }
        }
    }

    fn ensure_art() {
        let (url, fallback) = SNAP
            .lock()
            .map(|s| (s.art_url.clone(), s.art_fallback.clone()))
            .unwrap_or_default();
        if url.is_empty() {
            return;
        }
        if ART.lock().ok().and_then(|a| a.as_ref().map(|v| v.url.clone())).as_deref() == Some(url.as_str()) {
            return;
        }
        let mut loading = ART_LOADING.lock().unwrap_or_else(|e| e.into_inner());
        if *loading == url {
            return;
        }
        *loading = url.clone();
        drop(loading);
        std::thread::spawn(move || {
            let decoded = fetch_art(&url).or_else(|| {
                if fallback.is_empty() || fallback == url {
                    None
                } else {
                    fetch_art(&fallback)
                }
            });
            if let Some((w, h, rgba)) = decoded {
                if let Ok(mut slot) = ART.lock() {
                    *slot = Some(Art {
                        url: url.clone(),
                        w,
                        h,
                        rgba,
                        fit_w: 0,
                        fit_h: 0,
                        cover: false,
                        bgra: Vec::new(),
                    });
                }
            }
            if let Ok(mut loading) = ART_LOADING.lock() {
                if *loading == url {
                    loading.clear();
                }
            }
            invalidate();
        });
    }

    fn fetch_art(url: &str) -> Option<(u32, u32, Vec<u8>)> {
        let bytes = if let Some(name) = url.strip_prefix("fixture:") {
            let dir = std::env::var_os("RUSTIFY_FIXTURE")?;
            std::fs::read(std::path::Path::new(&dir).join("art").join(name)).ok()?
        } else {
            let response = reqwest::blocking::get(url).ok()?;
            if !response.status().is_success() {
                return None;
            }
            response.bytes().ok()?.to_vec()
        };
        let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        Some((w, h, img.into_raw()))
    }

    fn fitted_art(dst_w: u32, dst_h: u32, cover: bool) -> Option<(u32, u32, Vec<u8>)> {
        let mut slot = ART.lock().ok()?;
        let art = slot.as_mut()?;
        if art.fit_w == dst_w && art.fit_h == dst_h && art.cover == cover && !art.bgra.is_empty() {
            return Some((art.fit_w, art.fit_h, art.bgra.clone()));
        }
        let src = image::RgbaImage::from_raw(art.w, art.h, art.rgba.clone())?;
        let scaled = if cover {
            let scale = (dst_w as f32 / art.w as f32).max(dst_h as f32 / art.h as f32);
            let nw = ((art.w as f32 * scale).ceil() as u32).max(dst_w);
            let nh = ((art.h as f32 * scale).ceil() as u32).max(dst_h);
            let big = image::imageops::resize(&src, nw, nh, image::imageops::FilterType::Lanczos3);
            let x = (nw - dst_w) / 2;
            let y = (nh - dst_h) / 2;
            image::imageops::crop_imm(&big, x, y, dst_w, dst_h).to_image()
        } else {
            image::imageops::resize(&src, dst_w.max(1), dst_h.max(1), image::imageops::FilterType::Lanczos3)
        };
        let mut bgra = Vec::with_capacity((dst_w * dst_h * 4) as usize);
        for p in scaled.pixels() {
            bgra.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
        art.fit_w = dst_w;
        art.fit_h = dst_h;
        art.cover = cover;
        art.bgra = bgra.clone();
        Some((dst_w, dst_h, bgra))
    }

    fn dpi_of(hwnd: HWND) -> f32 {
        unsafe { GetDpiForWindow(hwnd).max(96) as f32 / 96. }
    }

    fn px(dpi: f32, v: f32) -> i32 {
        (v * dpi).round() as i32
    }

    fn rect(l: i32, t: i32, r: i32, b: i32) -> RECT {
        RECT { left: l, top: t, right: r, bottom: b }
    }

    fn empty() -> RECT {
        rect(0, 0, 0, 0)
    }

    fn layout(hwnd: HWND, w: i32, h: i32) -> Layout {
        let dpi = dpi_of(hwnd);
        let style = style_id();
        if style == 6 {
            if island_large_size(w, h, dpi) {
                return island_large_layout(w, h, dpi);
            }
            return island_layout(w, h, dpi, HOVER.load(Ordering::Relaxed));
        }
        if style == 8 || style == 10 || h as f32 / dpi >= EXPANDED_MIN_H as f32 {
            let chrome = px(dpi, 22.);
            let close = rect(w - px(dpi, 8.) - chrome, px(dpi, 6.), w - px(dpi, 8.), px(dpi, 6.) + chrome);
            let back = rect(close.left - chrome - px(dpi, 2.), close.top, close.left - px(dpi, 2.), close.bottom);
            let pin = rect(back.left - chrome - px(dpi, 2.), close.top, back.left - px(dpi, 2.), close.bottom);
            return expanded_layout(w, h, dpi, pin, back, close);
        }
        if style != 0 {
            return style_layout(style, w, h, dpi);
        }
        let lw = w as f32 / dpi;
        let lh = h as f32 / dpi;
        let tiny = lh < 68. || lw < 300.;
        // Stay in one layout or the other. A half-resized window used to overlap the heart and transport.
        // Expanded controls need the full stack. Below that height the compact strip stays put.
        let expanded = !tiny && lh >= EXPANDED_MIN_H as f32 && lw >= MIN_W as f32;
        let morph = if expanded { 1. } else { 0. };
        let chrome = px(dpi, 22.);
        let close = rect(w - px(dpi, 8.) - chrome, px(dpi, 6.), w - px(dpi, 8.), px(dpi, 6.) + chrome);
        let back = rect(close.left - chrome - px(dpi, 2.), close.top, close.left - px(dpi, 2.), close.bottom);
        let pin = rect(back.left - chrome - px(dpi, 2.), close.top, back.left - px(dpi, 2.), close.bottom);
        let compact = compact_layout(w, h, dpi, pin, back, close, tiny);
        if morph <= 0.001 {
            return compact;
        }
        let wide = expanded_layout(w, h, dpi, pin, back, close);
        if morph >= 0.999 {
            return wide;
        }
        blend_layout(compact, wide, morph, expanded)
    }

    fn island_chrome(w: i32, dpi: f32, hover: bool) -> (RECT, RECT, RECT, RECT) {
        let _ = hover;
        let chrome = px(dpi, 28.);
        let gap = px(dpi, 6.);
        let top = px(dpi, 10.);
        let right = w - px(dpi, 14.);
        let close = rect(right - chrome, top, right, top + chrome);
        let pin = rect(close.left - gap - chrome, top, close.left - gap, top + chrome);
        let theme = rect(pin.left - gap - chrome, top, pin.left - gap, top + chrome);
        let like = rect(theme.left - gap - chrome, top, theme.left - gap, top + chrome);
        (like, theme, pin, close)
    }

    fn island_layout(w: i32, h: i32, dpi: f32, hover: bool) -> Layout {
        let logo_s = px(dpi, 36.);
        let logo = rect(px(dpi, 16.), (h - logo_s) / 2, px(dpi, 16.) + logo_s, (h - logo_s) / 2 + logo_s);
        let side = px(dpi, 38.);
        let art = rect(px(dpi, 60.), (h - side) / 2, px(dpi, 60.) + side, (h - side) / 2 + side);
        let play_s = px(dpi, 28.);
        let btn = px(dpi, 22.);
        let chrome = px(dpi, 16.);
        let cy = h / 2;
        let close = rect(px(dpi, 348.), cy - chrome / 2, px(dpi, 348.) + chrome, cy + chrome / 2);
        let next = rect(px(dpi, 311.), cy - btn / 2, px(dpi, 311.) + btn, cy + btn / 2);
        let play = rect(px(dpi, 272.), cy - play_s / 2, px(dpi, 272.) + play_s, cy + play_s / 2);
        let prev = rect(px(dpi, 239.), cy - btn / 2, px(dpi, 239.) + btn, cy + btn / 2);
        let text_left = art.right + px(dpi, 8.);
        let text_right = px(dpi, 168.);
        let eq = rect(px(dpi, 173.), cy - px(dpi, 10.), px(dpi, 228.), cy + px(dpi, 10.));
        let like = empty();
        let pin = empty();
        let theme = empty();
        let _ = hover;
        Layout {
            art,
            title: rect(text_left, art.top + px(dpi, 4.), text_right.max(text_left + 12), art.top + px(dpi, 26.)),
            artist: rect(text_left, art.top + px(dpi, 26.), text_right.max(text_left + 12), art.bottom - px(dpi, 2.)),
            like,
            play,
            next,
            prev,
            shuffle: empty(),
            repeat: empty(),
            volume: empty(),
            volume_bar: empty(),
            pin,
            back: empty(),
            close,
            theme,
            logo,
            seek: empty(),
            elapsed: empty(),
            remain: empty(),
            eq,
            expanded: false,
            large: false,
            tiny: false,
            dpi,
            morph: 0.,
        }
    }

    fn island_large_layout(w: i32, h: i32, dpi: f32) -> Layout {
        let pad = px(dpi, 22.);
        let chrome = px(dpi, 28.);
        let gap = px(dpi, 10.);
        let top = px(dpi, 16.);
        let close = rect(w - pad - chrome, top, w - pad, top + chrome);
        let theme = rect(close.left - gap - chrome, top, close.left - gap, top + chrome);
        let pin = rect(theme.left - gap - chrome, top, theme.left - gap, top + chrome);
        let vol_h = px(dpi, 28.);
        let play_s = px(dpi, 62.);
        let btn = px(dpi, 44.);
        let like = empty();
        let volume = rect(pad, h - pad - vol_h, pad + vol_h, h - pad);
        let volume_bar = rect(
            volume.right + px(dpi, 10.),
            volume.top + px(dpi, 10.),
            w - pad,
            volume.bottom - px(dpi, 10.),
        );
        let play_top = volume.top - px(dpi, 18.) - play_s;
        let play = rect(w / 2 - play_s / 2, play_top, w / 2 + play_s / 2, play_top + play_s);
        let prev = rect(play.left - px(dpi, 14.) - btn, play.top + (play_s - btn) / 2, play.left - px(dpi, 14.), play.top + (play_s - btn) / 2 + btn);
        let next = rect(play.right + px(dpi, 14.), prev.top, play.right + px(dpi, 14.) + btn, prev.bottom);
        let shuffle = rect(pad, prev.top, pad + btn, prev.bottom);
        let repeat = rect(w - pad - btn, prev.top, w - pad, prev.bottom);
        let seek_y = play.top - px(dpi, 28.);
        let elapsed = rect(pad, seek_y + px(dpi, 8.), pad + px(dpi, 42.), seek_y + px(dpi, 26.));
        let remain = rect(w - pad - px(dpi, 42.), elapsed.top, w - pad, elapsed.bottom);
        let seek = rect(pad, seek_y, w - pad, seek_y + px(dpi, 6.));
        let art_side = px(dpi, 210.).min(w - pad * 2 - px(dpi, 24.));
        let art_top = top + chrome + px(dpi, 10.);
        let art_left = (w - art_side) / 2;
        let title = rect(pad, art_top + art_side + px(dpi, 14.), w - pad, art_top + art_side + px(dpi, 42.));
        let artist = rect(pad, title.bottom, w - pad, title.bottom + px(dpi, 22.));
        let eq = rect(pad + px(dpi, 8.), artist.bottom + px(dpi, 8.), w - pad - px(dpi, 8.), seek.top - px(dpi, 8.));
        Layout {
            art: rect(art_left, art_top, art_left + art_side, art_top + art_side),
            title,
            artist,
            like,
            play,
            next,
            prev,
            shuffle,
            repeat,
            volume,
            volume_bar,
            pin,
            back: empty(),
            close,
            theme,
            logo: rect(px(dpi, 18.), px(dpi, 14.), px(dpi, 18.) + px(dpi, 36.), px(dpi, 14.) + px(dpi, 36.)),
            seek,
            elapsed,
            remain,
            eq,
            expanded: true,
            large: true,
            tiny: false,
            dpi,
            morph: 1.,
        }
    }

    fn style_layout(style: u8, w: i32, h: i32, dpi: f32) -> Layout {
        let pad = px(dpi, 14.);
        let side = px(dpi, if style == 9 { 40. } else { 52. }).min(h - pad * 2);
        let art = rect(pad, (h - side) / 2, pad + side, (h - side) / 2 + side);
        let play_s = px(dpi, if style == 9 { 28. } else { 34. });
        let btn = px(dpi, 26.);
        let cy = if style == 7 || style == 11 || style == 12 { h / 2 - px(dpi, 8.) } else { h / 2 };
        let next = rect(w - pad - btn, cy - btn / 2, w - pad, cy + btn / 2);
        let play = rect(next.left - px(dpi, 8.) - play_s, cy - play_s / 2, next.left - px(dpi, 8.), cy + play_s / 2);
        let prev = rect(play.left - px(dpi, 8.) - btn, cy - btn / 2, play.left - px(dpi, 8.), cy + btn / 2);
        let like = if style == 5 || style == 9 { empty() } else { rect(prev.left - px(dpi, 8.) - btn, prev.top, prev.left - px(dpi, 8.), prev.bottom) };
        let text_right = if like.right > like.left { like.left - px(dpi, 8.) } else { prev.left - px(dpi, 8.) };
        let eq = if style == 12 {
            rect(text_right - px(dpi, 70.), pad, text_right, pad + px(dpi, 22.))
        } else {
            empty()
        };
        let seek = if style == 7 || style == 11 || style == 12 {
            rect(art.right + px(dpi, 10.), h - pad - px(dpi, 8.), w - pad, h - pad - px(dpi, 4.))
        } else {
            empty()
        };
        let volume = if style == 11 { rect(w - pad - px(dpi, 120.), pad, w - pad - px(dpi, 96.), pad + btn) } else { empty() };
        let volume_bar = if style == 11 { rect(volume.right + px(dpi, 6.), volume.top + px(dpi, 11.), w - pad, volume.bottom - px(dpi, 11.)) } else { empty() };
        let close = rect(w - pad - px(dpi, 18.), px(dpi, 6.), w - pad, px(dpi, 24.));
        let theme = rect(close.left - px(dpi, 20.), close.top, close.left - px(dpi, 2.), close.bottom);
        Layout {
            art,
            title: rect(art.right + px(dpi, 10.), art.top + px(dpi, 4.), text_right.max(art.right + 12), art.top + px(dpi, 24.)),
            artist: rect(art.right + px(dpi, 10.), art.top + px(dpi, 24.), text_right.max(art.right + 12), art.bottom),
            like,
            play,
            next,
            prev,
            shuffle: empty(),
            repeat: empty(),
            volume,
            volume_bar,
            pin: empty(),
            back: empty(),
            close,
            theme,
            logo: empty(),
            seek,
            elapsed: empty(),
            remain: empty(),
            eq,
            expanded: false,
            large: false,
            tiny: style == 9,
            dpi,
            morph: 0.,
        }
    }

    fn compact_layout(w: i32, h: i32, dpi: f32, pin: RECT, back: RECT, close: RECT, tiny: bool) -> Layout {
        let pad = px(dpi, 10.);
        // While the window is being dragged taller, keep the compact strip at the top
        // instead of stretching controls through the growing window.
        let band = h.min(px(dpi, 96.));
        let side = px(dpi, 52.).min((band - pad * 2).max(px(dpi, 36.)));
        let art_top = ((band - side) / 2).max(pad);
        let art = rect(pad, art_top, pad + side, art_top + side);
        let play_s = px(dpi, 32.);
        let btn = px(dpi, 26.);
        // Keep transport below the pin, back and close buttons.
        let chrome_bottom = px(dpi, 30.);
        let cy = chrome_bottom + ((band - chrome_bottom).max(play_s) / 2);
        let next = rect(w - pad - btn, cy - btn / 2, w - pad, cy + btn / 2);
        let play = rect(next.left - px(dpi, 8.) - play_s, cy - play_s / 2, next.left - px(dpi, 8.), cy + play_s / 2);
        let like = if tiny || play.left - px(dpi, 8.) - btn < art.right + px(dpi, 72.) {
            empty()
        } else {
            rect(play.left - px(dpi, 8.) - btn, cy - btn / 2, play.left - px(dpi, 8.), cy + btn / 2)
        };
        let text_right = if like.right > like.left { like.left - px(dpi, 8.) } else { play.left - px(dpi, 8.) };
        let mid = (art.top + art.bottom) / 2;
        Layout {
            art,
            title: rect(art.right + px(dpi, 10.), mid - px(dpi, 18.), text_right.max(art.right + px(dpi, 12.)), mid + px(dpi, 1.)),
            artist: rect(art.right + px(dpi, 10.), mid + px(dpi, 1.), text_right.max(art.right + px(dpi, 12.)), mid + px(dpi, 18.)),
            like,
            play,
            next,
            prev: empty(),
            shuffle: empty(),
            repeat: empty(),
            volume: empty(),
            volume_bar: empty(),
            pin,
            back,
            close,
            theme: rect(pin.left - px(dpi, 22.), pin.top, pin.left - px(dpi, 2.), pin.bottom),
            logo: empty(),
            seek: rect(pad, band - px(dpi, 8.), w - pad, band - px(dpi, 5.)),
            elapsed: empty(),
            remain: empty(),
            eq: empty(),
            expanded: false,
            large: false,
            tiny,
            dpi,
            morph: 0.,
        }
    }

    fn expanded_layout(w: i32, h: i32, dpi: f32, pin: RECT, back: RECT, close: RECT) -> Layout {
        let theme = rect(pin.left - px(dpi, 24.), pin.top, pin.left - px(dpi, 2.), pin.bottom);
        let pad = px(dpi, 16.);
        let play_s = px(dpi, 40.).min(h / 7).max(px(dpi, 32.));
        let vol_h = px(dpi, 24.);
        let play_top = h - pad - vol_h - px(dpi, 6.) - play_s;
        let play = rect(w / 2 - play_s / 2, play_top, w / 2 + play_s / 2, play_top + play_s);
        let btn = px(dpi, 28.);
        let gap = px(dpi, 12.);
        let prev = rect(play.left - gap - btn, play.top + (play_s - btn) / 2, play.left - gap, play.top + (play_s - btn) / 2 + btn);
        let next = rect(play.right + gap, prev.top, play.right + gap + btn, prev.bottom);
        let shuffle = rect(pad, prev.top, pad + btn, prev.bottom);
        let repeat = rect(w - pad - btn, prev.top, w - pad, prev.bottom);
        let volume = rect(pad, h - pad - vol_h, pad + btn, h - pad);
        let volume_bar = rect(volume.right + px(dpi, 8.), volume.top + px(dpi, 11.), w - pad, volume.bottom - px(dpi, 11.));
        let seek_y = play.top - px(dpi, 18.);
        let title_top = seek_y - px(dpi, 42.);
        let art_bottom = (title_top - px(dpi, 8.)).max(pad + px(dpi, 72.));
        let like = rect(w - pad - btn, title_top, w - pad, title_top + btn);
        Layout {
            art: rect(pad, pad, w - pad, art_bottom),
            title: rect(pad, title_top, like.left - px(dpi, 8.), title_top + px(dpi, 22.)),
            artist: rect(pad, title_top + px(dpi, 22.), like.left - px(dpi, 8.), title_top + px(dpi, 42.)),
            like,
            play,
            next,
            prev,
            shuffle,
            repeat,
            volume,
            volume_bar,
            pin,
            back,
            close,
            theme,
            logo: empty(),
            seek: rect(pad + px(dpi, 36.), seek_y, w - pad - px(dpi, 42.), seek_y + px(dpi, 4.)),
            elapsed: rect(pad, seek_y - px(dpi, 8.), pad + px(dpi, 34.), seek_y + px(dpi, 12.)),
            remain: rect(w - pad - px(dpi, 40.), seek_y - px(dpi, 8.), w - pad, seek_y + px(dpi, 12.)),
            eq: empty(),
            expanded: true,
            large: false,
            tiny: false,
            dpi,
            morph: 1.,
        }
    }

    fn lerp_rect(a: RECT, b: RECT, t: f32) -> RECT {
        let mix = |x: i32, y: i32| (x as f32 + (y - x) as f32 * t).round() as i32;
        rect(mix(a.left, b.left), mix(a.top, b.top), mix(a.right, b.right), mix(a.bottom, b.bottom))
    }

    fn blend_layout(a: Layout, b: Layout, t: f32, expanded: bool) -> Layout {
        Layout {
            art: lerp_rect(a.art, b.art, t),
            title: if expanded { b.title } else { a.title },
            artist: if expanded { b.artist } else { a.artist },
            like: if expanded { b.like } else { a.like },
            play: lerp_rect(a.play, b.play, t),
            next: if expanded { b.next } else { a.next },
            prev: if expanded { b.prev } else { a.prev },
            shuffle: if expanded { b.shuffle } else { a.shuffle },
            repeat: if expanded { b.repeat } else { a.repeat },
            volume: if expanded { b.volume } else { a.volume },
            volume_bar: if expanded { b.volume_bar } else { a.volume_bar },
            pin: b.pin,
            back: b.back,
            close: b.close,
            theme: b.theme,
            logo: if expanded { b.logo } else { a.logo },
            seek: if expanded { b.seek } else { a.seek },
            elapsed: if expanded { b.elapsed } else { a.elapsed },
            remain: if expanded { b.remain } else { a.remain },
            eq: if expanded { b.eq } else { a.eq },
            expanded,
            large: false,
            tiny: false,
            dpi: a.dpi,
            morph: t,
        }
    }

    fn contains(r: RECT, x: i32, y: i32) -> bool {
        r.right > r.left && x >= r.left && x < r.right && y >= r.top && y < r.bottom
    }

    fn overlay_shown() -> bool {
        OVERLAY.load(Ordering::Relaxed) > 40 || crate::game_mode::active() && HOVER.load(Ordering::Relaxed)
    }

    fn hit(layout: &Layout, x: i32, y: i32) -> Hit {
        // Chrome stays clickable even while the hover overlay is faded out.
        if contains(layout.close, x, y) && (HOVER.load(Ordering::Relaxed) || layout.expanded || layout.large) {
            Hit::Close
        } else if contains(layout.back, x, y) {
            Hit::Back
        } else if contains(layout.pin, x, y) {
            Hit::Pin
        } else if contains(layout.theme, x, y) || contains(layout.logo, x, y) {
            Hit::Theme
        } else if contains(layout.like, x, y) {
            Hit::Like
        } else if contains(layout.play, x, y) {
            Hit::Play
        } else if contains(layout.next, x, y) {
            Hit::Next
        } else if contains(layout.prev, x, y) {
            Hit::Prev
        } else if layout.expanded && !layout.large && !overlay_shown() {
            Hit::Drag
        } else if contains(layout.shuffle, x, y) {
            Hit::Shuffle
        } else if contains(layout.repeat, x, y) {
            Hit::Repeat
        } else if (layout.expanded || VOLUME_OPEN.load(Ordering::Relaxed)) && contains(layout.volume_bar, x, y) {
            Hit::VolumeBar
        } else if contains(layout.volume, x, y) {
            Hit::Volume
        } else if contains(layout.seek, x, y) {
            Hit::Seek
        } else {
            Hit::Drag
        }
    }

    fn edge_at(hwnd: HWND, x: i32, y: i32, lay: &Layout) -> Edge {
        let (w, h) = client_size(hwnd);
        let border = px(lay.dpi, 8.).max(6);
        let corner = px(lay.dpi, 16.).max(12);
        let grip = px(lay.dpi, 22.).max(16);
        let left = x < border;
        let right = w - x <= border;
        let top = y < border;
        let bottom = h - y <= border;
        if !(left || right || top || bottom || (x >= w - grip && y >= h - grip)) {
            return Edge::None;
        }
        // Chrome buttons stay clickable. Only the outer rim resizes.
        let rim = px(lay.dpi, 3.).max(2);
        let on_rim = x < rim || w - x <= rim || y < rim || h - y <= rim;
        if !on_rim && (contains(lay.close, x, y) || contains(lay.back, x, y) || contains(lay.pin, x, y)) {
            return Edge::None;
        }
        let near_grip = x >= w - grip && y >= h - grip;
        if near_grip {
            return Edge::BottomRight;
        }
        match (left, right, top, bottom, x < corner, w - x <= corner, y < corner, h - y <= corner) {
            (true, _, true, _, _, _, _, _) | (_, _, _, _, true, _, true, _) if top || left => Edge::TopLeft,
            (_, true, true, _, _, _, _, _) => Edge::TopRight,
            (true, _, _, true, _, _, _, _) => Edge::BottomLeft,
            (_, true, _, true, _, _, _, _) => Edge::BottomRight,
            (true, _, _, _, _, _, _, _) => Edge::Left,
            (_, true, _, _, _, _, _, _) => Edge::Right,
            (_, _, true, _, _, _, _, _) => Edge::Top,
            (_, _, _, true, _, _, _, _) => Edge::Bottom,
            _ => Edge::None,
        }
    }

    fn client_size(hwnd: HWND) -> (i32, i32) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(hwnd, &mut r) };
        (r.right - r.left, r.bottom - r.top)
    }

    fn rgb(hex: u32) -> COLORREF {
        let r = (hex >> 16) & 255;
        let g = (hex >> 8) & 255;
        let b = hex & 255;
        COLORREF(r | (g << 8) | (b << 16))
    }

    fn clock(ms: u64, remain: bool) -> String {
        let secs = ms / 1000;
        let text = format!("{}:{:02}", secs / 60, secs % 60);
        if remain { format!("-{text}") } else { text }
    }

    fn ri(r: RECT) -> crate::mini_paint::RectI {
        crate::mini_paint::RectI { l: r.left, t: r.top, r: r.right, b: r.bottom }
    }

    fn art_rgba(dst_w: u32, dst_h: u32) -> Option<(u32, u32, Vec<u8>)> {
        if let Some((w, h, bgra)) = fitted_art(dst_w, dst_h, true) {
            let mut rgba = Vec::with_capacity(bgra.len());
            for p in bgra.chunks_exact(4) {
                rgba.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
            }
            return Some((w, h, rgba));
        }
        crate::logo::fit_rgba(dst_w, dst_h)
    }

    unsafe fn present(hwnd: HWND) {
        ensure_art();
        let (w, h) = client_size(hwnd);
        if w <= 0 || h <= 0 {
            return;
        }
        let dpi = dpi_of(hwnd);
        let (want_w, want_h) = if style_id() == 6 && h < px(dpi, 180.) {
            island_compact_size(dpi)
        } else if style_id() == 6 && !island_large_size(w, h, dpi) {
            island_compact_size(dpi)
        } else {
            (w, h)
        };
        if style_id() == 6 && (w, h) != (want_w, want_h) {
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_ok() {
                let _ = SetWindowPos(hwnd, None, rect.left, rect.top, want_w, want_h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        let (w, h) = client_size(hwnd);
        let snap = SNAP.lock().map(|s| s.clone()).unwrap_or_default();
        let lay = layout(hwnd, w, h);
        let art_store = if lay.art.right > lay.art.left {
            art_rgba((lay.art.right - lay.art.left).max(1) as u32, (lay.art.bottom - lay.art.top).max(1) as u32)
        } else {
            None
        };
        let title = if snap.title.is_empty() {
            crate::i18n::tr("Nothing playing").to_string()
        } else {
            snap.title.clone()
        };
        let hover = HOVER.load(Ordering::Relaxed);
        let scene = crate::mini_paint::Scene {
            w,
            h,
            dpi,
            dark: snap.dark,
            accent: snap.accent,
            bg: snap.bg,
            text: snap.text,
            muted: snap.muted_text,
            title: &title,
            artist: &snap.artist,
            playing: snap.playing,
            liked: snap.liked,
            shuffle: snap.shuffle,
            repeat: snap.repeat,
            muted_audio: snap.muted,
            volume: snap.volume,
            position_ms: snap.position_ms,
            duration_ms: snap.duration_ms,
            art: art_store.as_ref().map(|(aw, ah, px)| (*aw, *ah, px.as_slice())),
            art_rc: ri(lay.art),
            title_rc: ri(lay.title),
            artist_rc: ri(lay.artist),
            play: ri(lay.play),
            prev: ri(lay.prev),
            next: ri(lay.next),
            like: ri(lay.like),
            shuffle_rc: ri(lay.shuffle),
            repeat_rc: ri(lay.repeat),
            volume_rc: ri(lay.volume),
            volume_bar: ri(lay.volume_bar),
            seek: ri(lay.seek),
            elapsed: ri(lay.elapsed),
            remain: ri(lay.remain),
            pin: ri(lay.pin),
            back: ri(lay.back),
            close: ri(lay.close),
            theme: ri(lay.theme),
            eq: ri(lay.eq),
            levels: snap.levels,
            hover,
            pressed: None,
            island: snap.style == 6 || snap.style == 9,
            expanded: lay.expanded,
            large: lay.large,
            show_chrome: hover || lay.expanded || lay.large,
            look: snap.look,
            logo: ri(lay.logo),
            logo_hover: LOGO_HOVER.load(Ordering::Relaxed),
            welcome_cover: 0.,
            welcome_content: 0.,
            welcome_scale: 1.,
        };
        let mut scene = scene;
        if let Some(frame) = crate::welcome::mini_frame(crate::game_mode::active()) {
            scene.welcome_cover = frame.cover;
            scene.welcome_content = frame.content;
            scene.welcome_scale = frame.scale;
            let _ = SetTimer(Some(hwnd), TIMER_WELCOME, 16, None);
        }
        let Some(pix) = crate::mini_paint::render(&scene) else { return };
        let bgra = crate::mini_paint::bgra(&pix);
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(dib) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            return;
        };
        if !bits.is_null() {
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len().min((w * h * 4) as usize));
        }
        let old = SelectObject(mem, dib.into());
        let size = SIZE { cx: w, cy: h };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = UpdateLayeredWindow(hwnd, Some(screen), None, Some(&size), Some(mem), Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA);
        SelectObject(mem, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
    }

    unsafe fn paint(hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let _ = BeginPaint(hwnd, &mut ps);
        present(hwnd);
        let _ = EndPaint(hwnd, &ps);
    }

    #[allow(dead_code)]
    unsafe fn paint_gdi(hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let (w, h) = client_size(hwnd);
        let mem = CreateCompatibleDC(Some(hdc));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w.max(1),
                biHeight: -h.max(1),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok();
        let bmp = if let Some(dib) = dib {
            dib
        } else {
            CreateCompatibleBitmap(hdc, w.max(1), h.max(1))
        };
        let old = SelectObject(mem, bmp.into());
        let _ = SetStretchBltMode(mem, HALFTONE);
        let snap = SNAP.lock().map(|s| s.clone()).unwrap_or_default();
        let lay = layout(hwnd, w, h);
        let brush = CreateSolidBrush(rgb(snap.bg));
        let full = rect(0, 0, w, h);
        FillRect(mem, &full, brush);
        let _ = DeleteObject(brush.into());

        draw_art(mem, lay.art, true);
        let _ = bits;

        let overlay = if lay.expanded {
            OVERLAY.load(Ordering::Relaxed).clamp(0, 1000) as f32 / 1000.
        } else {
            1.
        };
        let chrome = if HOVER.load(Ordering::Relaxed) || overlay > 0.2 { 1. } else { 0.7 };

        let font_px = if lay.expanded {
            px(lay.dpi, (snap.font + 3.).clamp(16., 22.))
        } else {
            px(lay.dpi, snap.font.clamp(12., 15.))
        };
        let face = wide("Segoe UI");
        let title_font = CreateFontW(
            font_px, 0, 0, 0, FW_BOLD.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_PITCH.0 as u32 | FF_DONTCARE.0 as u32,
            PCWSTR(face.as_ptr()),
        );
        let body_font = CreateFontW(
            (font_px - px(lay.dpi, 2.)).max(px(lay.dpi, 11.)), 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0,
            DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY,
            DEFAULT_PITCH.0 as u32 | FF_DONTCARE.0 as u32, PCWSTR(face.as_ptr()),
        );
        SetBkMode(mem, TRANSPARENT);

        let show_body = true;
        let _ = overlay;
        if show_body {
            let oldf = SelectObject(mem, title_font.into());
            SetTextColor(mem, rgb(snap.text));
            let mut title_rc = lay.title;
            let title_src = if snap.title.is_empty() {
                crate::i18n::tr("Nothing playing").to_string()
            } else {
                snap.title.clone()
            };
            let mut title = wide(&title_src);
            DrawTextW(mem, &mut title, &mut title_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
            SelectObject(mem, body_font.into());
            SetTextColor(mem, rgb(snap.muted_text));
            let mut artist_rc = lay.artist;
            let mut artist = wide(&snap.artist);
            DrawTextW(mem, &mut artist, &mut artist_rc, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
            SelectObject(mem, oldf);

            if lay.like.right > lay.like.left {
                draw_heart(mem, lay.like, snap.liked, rgb(snap.accent), rgb(snap.muted_text));
            }
            draw_play(mem, lay.play, snap.playing, rgb(snap.accent), rgb(0xffffff));
            draw_next(mem, lay.next, rgb(snap.text));
            if lay.prev.right > lay.prev.left {
                draw_prev(mem, lay.prev, rgb(snap.text));
            }
            if lay.shuffle.right > lay.shuffle.left {
                draw_shuffle(mem, lay.shuffle, snap.shuffle, rgb(snap.accent), rgb(snap.muted_text));
            }
            if lay.repeat.right > lay.repeat.left {
                draw_repeat(mem, lay.repeat, snap.repeat, rgb(snap.accent), rgb(snap.muted_text));
            }
            if lay.volume.right > lay.volume.left {
                draw_volume(mem, lay.volume, snap.muted || snap.volume <= 0.001, rgb(snap.text));
                if (lay.expanded || VOLUME_OPEN.load(Ordering::Relaxed)) && lay.volume_bar.right > lay.volume_bar.left {
                    draw_seek(mem, lay.volume_bar, (snap.volume.clamp(0., 1.) * 1000.) as u64, 1000, rgb(snap.accent), rgb(snap.muted_text));
                }
            }
            if lay.seek.right > lay.seek.left && (lay.expanded || !lay.tiny) {
                draw_seek(mem, lay.seek, snap.position_ms, snap.duration_ms, rgb(snap.accent), rgb(snap.muted_text));
            }
            if lay.expanded && lay.elapsed.right > lay.elapsed.left {
                let oldf = SelectObject(mem, body_font.into());
                SetTextColor(mem, rgb(snap.muted_text));
                let mut elapsed = lay.elapsed;
                let mut left = wide(&clock(snap.position_ms, false));
                DrawTextW(mem, &mut left, &mut elapsed, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                let mut remain = lay.remain;
                let left_ms = snap.duration_ms.saturating_sub(snap.position_ms);
                let mut right = wide(&clock(left_ms, true));
                DrawTextW(mem, &mut right, &mut remain, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
                SelectObject(mem, oldf);
            }
        }

        if HOVER.load(Ordering::Relaxed) || lay.expanded {
            draw_chrome_chip(mem, lay.pin, rgb(snap.bg));
            draw_chrome_chip(mem, lay.back, rgb(snap.bg));
            draw_pin(mem, lay.pin, PINNED.load(Ordering::Relaxed), fade_color(snap.text, chrome));
            draw_back(mem, lay.back, fade_color(snap.text, chrome));
        }
        // The close button stays visible and clickable, including before the hover chrome fades in.
        draw_chrome_chip(mem, lay.close, rgb(0x2a2d38));
        draw_close(mem, lay.close, rgb(0xffffff));
        draw_grip(mem, w, h, rgb(snap.muted_text), lay.dpi);

        let _ = BitBlt(hdc, 0, 0, w, h, Some(mem), 0, 0, SRCCOPY);
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteObject(title_font.into());
        let _ = DeleteObject(body_font.into());
        let _ = DeleteDC(mem);
        let _ = EndPaint(hwnd, &ps);
    }

    fn fade_color(hex: u32, amount: f32) -> COLORREF {
        let amount = amount.clamp(0.35, 1.);
        let r = (((hex >> 16) & 255) as f32 * amount) as u32;
        let g = (((hex >> 8) & 255) as f32 * amount) as u32;
        let b = ((hex & 255) as f32 * amount) as u32;
        rgb((r << 16) | (g << 8) | b)
    }

    unsafe fn shade_bottom(bits: *mut u8, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let start = (h as f32 * 0.42) as i32;
        for y in start..h {
            let t = ((y - start) as f32 / (h - start).max(1) as f32).clamp(0., 1.);
            let shade = (t * t * 210.) as u32;
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let px = std::slice::from_raw_parts_mut(bits.add(i), 4);
                for c in 0..3 {
                    px[c] = (px[c] as u32 * (255 - shade) / 255) as u8;
                }
            }
        }
    }

    unsafe fn draw_art(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT, cover: bool) {
        let dw = (rc.right - rc.left).max(1) as u32;
        let dh = (rc.bottom - rc.top).max(1) as u32;
        if let Some((aw, ah, px)) = fitted_art(dw, dh, cover) {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: aw as i32,
                    biHeight: -(ah as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            StretchDIBits(
                hdc, rc.left, rc.top, dw as i32, dh as i32, 0, 0, aw as i32, ah as i32,
                Some(px.as_ptr() as *const _), &info, DIB_RGB_COLORS, SRCCOPY,
            );
        } else {
            let bg = SNAP.lock().map(|s| s.bg).unwrap_or(0x101820);
            let brush = CreateSolidBrush(rgb(bg));
            FillRect(hdc, &rc, brush);
            let _ = DeleteObject(brush.into());
            draw_logo(hdc, rc);
        }
    }

    unsafe fn draw_logo(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT) {
        static LOGO: OnceLock<Option<(i32, i32, Vec<u8>)>> = OnceLock::new();
        let Some((lw, lh, bgra)) = LOGO.get_or_init(|| {
            crate::logo::rgba().map(|(w, h, px)| {
                let mut bgra = px;
                for p in bgra.chunks_exact_mut(4) {
                    p.swap(0, 2);
                }
                (w as i32, h as i32, bgra)
            })
        }) else {
            return;
        };
        let side = ((rc.right - rc.left).min(rc.bottom - rc.top) as f32 * 0.72) as i32;
        if side < 8 {
            return;
        }
        let x = rc.left + ((rc.right - rc.left) - side) / 2;
        let y = rc.top + ((rc.bottom - rc.top) - side) / 2;
        let mem = CreateCompatibleDC(Some(hdc));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: *lw,
                biHeight: -*lh,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(dib) = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(mem);
            return;
        };
        if !bits.is_null() {
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bgra.len());
        }
        let old = SelectObject(mem, dib.into());
        #[repr(C)]
        struct Blend {
            op: u8,
            flags: u8,
            alpha: u8,
            format: u8,
        }
        #[link(name = "msimg32")]
        extern "system" {
            fn AlphaBlend(
                dest: windows::Win32::Graphics::Gdi::HDC,
                x: i32,
                y: i32,
                w: i32,
                h: i32,
                src: windows::Win32::Graphics::Gdi::HDC,
                sx: i32,
                sy: i32,
                sw: i32,
                sh: i32,
                blend: Blend,
            ) -> i32;
        }
        let _ = AlphaBlend(
            hdc,
            x,
            y,
            side,
            side,
            mem,
            0,
            0,
            *lw,
            *lh,
            Blend { op: 0, flags: 0, alpha: 255, format: 1 },
        );
        SelectObject(mem, old);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem);
    }

    unsafe fn draw_play(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT, playing: bool, fg: COLORREF, bg: COLORREF) {
        let brush = CreateSolidBrush(fg);
        let oldb = SelectObject(hdc, brush.into());
        let pen = CreatePen(PS_SOLID, 1, fg);
        let oldp = SelectObject(hdc, pen.into());
        let _ = windows::Win32::Graphics::Gdi::Ellipse(hdc, rc.left, rc.top, rc.right, rc.bottom);
        SelectObject(hdc, oldb);
        SelectObject(hdc, oldp);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(pen.into());
        let ink = CreateSolidBrush(bg);
        let cx = (rc.left + rc.right) / 2;
        let cy = (rc.top + rc.bottom) / 2;
        let s = ((rc.bottom - rc.top) / 6).max(4);
        if playing {
            FillRect(hdc, &rect(cx - s, cy - s - 1, cx - s / 3, cy + s + 1), ink);
            FillRect(hdc, &rect(cx + s / 3, cy - s - 1, cx + s, cy + s + 1), ink);
        } else {
            for i in 0..(s * 2) {
                FillRect(hdc, &rect(cx - s / 2, cy - s + i, cx - s / 2 + (i.min(s * 2 - 1 - i) + 2), cy - s + i + 1), ink);
            }
        }
        let _ = DeleteObject(ink.into());
    }

    unsafe fn draw_next(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT, fg: COLORREF) {
        let brush = CreateSolidBrush(fg);
        let cx = (rc.left + rc.right) / 2;
        let cy = (rc.top + rc.bottom) / 2;
        let s = ((rc.bottom - rc.top) / 3).max(4);
        for i in 0..(s * 2) {
            FillRect(hdc, &rect(cx - s, cy - s + i, cx - s + (i.min(s * 2 - 1 - i) + 2), cy - s + i + 1), brush);
        }
        FillRect(hdc, &rect(cx + s - 1, cy - s, cx + s + 1, cy + s), brush);
        let _ = DeleteObject(brush.into());
    }

    unsafe fn draw_prev(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT, fg: COLORREF) {
        let brush = CreateSolidBrush(fg);
        let cx = (rc.left + rc.right) / 2;
        let cy = (rc.top + rc.bottom) / 2;
        let s = ((rc.bottom - rc.top) / 3).max(4);
        for i in 0..(s * 2) {
            let span = i.min(s * 2 - 1 - i) + 2;
            FillRect(hdc, &rect(cx + s - span, cy - s + i, cx + s, cy - s + i + 1), brush);
        }
        FillRect(hdc, &rect(cx - s - 1, cy - s, cx - s + 1, cy + s), brush);
        let _ = DeleteObject(brush.into());
    }

    unsafe fn draw_heart(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT, liked: bool, accent: COLORREF, muted: COLORREF) {
        let color = if liked { accent } else { muted };
        let pen = CreatePen(PS_SOLID, 2, color);
        let old = SelectObject(hdc, pen.into());
        let fill = if liked { CreateSolidBrush(accent) } else { windows::Win32::Graphics::Gdi::HBRUSH(GetStockObject(HOLLOW_BRUSH).0) };
        let oldb = SelectObject(hdc, fill.into());
        let cx = (rc.left + rc.right) / 2;
        let top = rc.top + 4;
        let mid = (rc.top + rc.bottom) / 2;
        let bot = rc.bottom - 3;
        let left = rc.left + 3;
        let right = rc.right - 3;
        let _ = windows::Win32::Graphics::Gdi::Ellipse(hdc, left, top, cx + 1, mid + 2);
        let _ = windows::Win32::Graphics::Gdi::Ellipse(hdc, cx - 1, top, right, mid + 2);
        let points = [
            POINT { x: left + 1, y: mid },
            POINT { x: cx, y: bot },
            POINT { x: right - 1, y: mid },
        ];
        let _ = windows::Win32::Graphics::Gdi::Polygon(hdc, &points);
        SelectObject(hdc, old);
        SelectObject(hdc, oldb);
        let _ = DeleteObject(pen.into());
        if liked {
            let _ = DeleteObject(fill.into());
        }
    }

    unsafe fn draw_chrome_chip(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT, color: COLORREF) {
        let brush = CreateSolidBrush(color);
        let old = SelectObject(hdc, brush.into());
        let pen = CreatePen(PS_SOLID, 1, color);
        let oldp = SelectObject(hdc, pen.into());
        let _ = windows::Win32::Graphics::Gdi::Ellipse(hdc, rc.left, rc.top, rc.right, rc.bottom);
        SelectObject(hdc, old);
        SelectObject(hdc, oldp);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(pen.into());
    }

    unsafe fn draw_close(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT, color: COLORREF) {
        let pen = CreatePen(PS_SOLID, 2, color);
        let old = SelectObject(hdc, pen.into());
        let inset = ((rc.right - rc.left) / 4).max(3);
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, rc.left + inset, rc.top + inset, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, rc.right - inset, rc.bottom - inset);
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, rc.right - inset, rc.top + inset, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, rc.left + inset, rc.bottom - inset);
        SelectObject(hdc, old);
        let _ = DeleteObject(pen.into());
    }

    unsafe fn draw_back(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT, color: COLORREF) {
        let pen = CreatePen(PS_SOLID, 2, color);
        let old = SelectObject(hdc, pen.into());
        let cx = (rc.left + rc.right) / 2;
        let cy = (rc.top + rc.bottom) / 2;
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, cx + 3, cy - 4, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx - 3, cy);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx + 3, cy + 4);
        SelectObject(hdc, old);
        let _ = DeleteObject(pen.into());
    }

    unsafe fn draw_pin(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT, pinned: bool, color: COLORREF) {
        let pen = CreatePen(PS_SOLID, 2, color);
        let old = SelectObject(hdc, pen.into());
        let cx = (rc.left + rc.right) / 2;
        let cy = (rc.top + rc.bottom) / 2;
        let _ = windows::Win32::Graphics::Gdi::Ellipse(hdc, cx - 3, cy - 5, cx + 3, cy + 1);
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, cx, cy + 1, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx, cy + 6);
        if !pinned {
            let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, cx - 5, cy + 5, None);
            let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx + 5, cy - 5);
        }
        SelectObject(hdc, old);
        let _ = DeleteObject(pen.into());
    }

    unsafe fn draw_volume(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT, muted: bool, color: COLORREF) {
        let pen = CreatePen(PS_SOLID, 2, color);
        let old = SelectObject(hdc, pen.into());
        let cx = (rc.left + rc.right) / 2;
        let cy = (rc.top + rc.bottom) / 2;
        let brush = CreateSolidBrush(color);
        FillRect(hdc, &rect(cx - 6, cy - 3, cx - 2, cy + 3), brush);
        let _ = DeleteObject(brush.into());
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, cx - 2, cy - 3, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx + 3, cy - 6);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx + 3, cy + 6);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx - 2, cy + 3);
        if muted {
            let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, cx + 5, cy - 4, None);
            let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx + 9, cy + 4);
            let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, cx + 9, cy - 4, None);
            let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, cx + 5, cy + 4);
        }
        SelectObject(hdc, old);
        let _ = DeleteObject(pen.into());
    }

    unsafe fn draw_shuffle(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT, on: bool, accent: COLORREF, muted: COLORREF) {
        let color = if on { accent } else { muted };
        let pen = CreatePen(PS_SOLID, 2, color);
        let old = SelectObject(hdc, pen.into());
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, rc.left + 4, rc.top + 7, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, rc.right - 8, rc.bottom - 7);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, rc.right - 12, rc.bottom - 7);
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, rc.right - 8, rc.bottom - 7, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, rc.right - 8, rc.bottom - 11);
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, rc.left + 4, rc.bottom - 7, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, rc.right - 8, rc.top + 7);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, rc.right - 12, rc.top + 7);
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, rc.right - 8, rc.top + 7, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, rc.right - 8, rc.top + 11);
        SelectObject(hdc, old);
        let _ = DeleteObject(pen.into());
    }

    unsafe fn draw_repeat(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT, mode: u8, accent: COLORREF, muted: COLORREF) {
        let color = if mode == 0 { muted } else { accent };
        let pen = CreatePen(PS_SOLID, 2, color);
        let old = SelectObject(hdc, pen.into());
        let brush = GetStockObject(HOLLOW_BRUSH);
        let oldb = SelectObject(hdc, brush);
        let _ = windows::Win32::Graphics::Gdi::Arc(hdc, rc.left + 4, rc.top + 5, rc.right - 4, rc.bottom - 5, rc.right - 6, rc.top + 8, rc.left + 6, rc.bottom - 8);
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, rc.right - 8, rc.top + 6, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, rc.right - 4, rc.top + 10);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, rc.right - 10, rc.top + 12);
        SelectObject(hdc, oldb);
        if mode == 2 {
            let ink = CreateSolidBrush(color);
            FillRect(hdc, &rect((rc.left + rc.right) / 2 - 1, (rc.top + rc.bottom) / 2 - 3, (rc.left + rc.right) / 2 + 2, (rc.top + rc.bottom) / 2 + 3), ink);
            let _ = DeleteObject(ink.into());
        }
        SelectObject(hdc, old);
        let _ = DeleteObject(pen.into());
    }

    unsafe fn draw_seek(hdc: windows::Win32::Graphics::Gdi::HDC, rc: RECT, pos: u64, dur: u64, accent: COLORREF, muted: COLORREF) {
        let track = CreateSolidBrush(muted);
        FillRect(hdc, &rc, track);
        let _ = DeleteObject(track.into());
        if dur > 0 {
            let filled = ((rc.right - rc.left) as u64 * pos.min(dur) / dur) as i32;
            let brush = CreateSolidBrush(accent);
            FillRect(hdc, &rect(rc.left, rc.top, rc.left + filled, rc.bottom), brush);
            let _ = DeleteObject(brush.into());
        }
    }

    unsafe fn draw_grip(hdc: windows::Win32::Graphics::Gdi::HDC, w: i32, h: i32, color: COLORREF, dpi: f32) {
        let pen = CreatePen(PS_SOLID, 1, color);
        let old = SelectObject(hdc, pen.into());
        let step = px(dpi, 3.).max(3);
        for i in 0..3 {
            let o = px(dpi, 4.) + i * step;
            let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, w - o, h - px(dpi, 3.), None);
            let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, w - px(dpi, 3.), h - o);
        }
        SelectObject(hdc, old);
        let _ = DeleteObject(pen.into());
    }

    fn cursor_for(edge: Edge) -> PCWSTR {
        match edge {
            Edge::Left | Edge::Right => IDC_SIZEWE,
            Edge::Top | Edge::Bottom => IDC_SIZENS,
            Edge::TopLeft | Edge::BottomRight => IDC_SIZENWSE,
            Edge::TopRight | Edge::BottomLeft => IDC_SIZENESW,
            Edge::None => IDC_ARROW,
        }
    }

    fn apply_resize(hwnd: HWND, state: &Resize, x: i32, y: i32) {
        let dx = x - state.sx;
        let dy = y - state.sy;
        let mut left = state.left;
        let mut top = state.top;
        let mut right = state.right;
        let mut bottom = state.bottom;
        match state.edge {
            Edge::Left | Edge::TopLeft | Edge::BottomLeft => left += dx,
            Edge::Right | Edge::TopRight | Edge::BottomRight => right += dx,
            _ => {}
        }
        match state.edge {
            Edge::Top | Edge::TopLeft | Edge::TopRight => top += dy,
            Edge::Bottom | Edge::BottomLeft | Edge::BottomRight => bottom += dy,
            _ => {}
        }
        let dpi = dpi_of(hwnd);
        let min_w = px(dpi, MIN_W as f32);
        let min_h = px(dpi, MIN_H as f32);
        if right - left < min_w {
            if matches!(state.edge, Edge::Left | Edge::TopLeft | Edge::BottomLeft) { left = right - min_w; } else { right = left + min_w; }
        }
        if bottom - top < min_h {
            if matches!(state.edge, Edge::Top | Edge::TopLeft | Edge::TopRight) { top = bottom - min_h; } else { bottom = top + min_h; }
        }
        let max_w = px(dpi, MAX_SIDE as f32);
        let max_h = px(dpi, MAX_SIDE as f32);
        if right - left > max_w {
            if matches!(state.edge, Edge::Left | Edge::TopLeft | Edge::BottomLeft) { left = right - max_w; } else { right = left + max_w; }
        }
        if bottom - top > max_h {
            if matches!(state.edge, Edge::Top | Edge::TopLeft | Edge::TopRight) { top = bottom - max_h; } else { bottom = top + max_h; }
        }
        unsafe {
            let _ = SetWindowPos(hwnd, None, left, top, right - left, bottom - top, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    fn seek_at(hwnd: HWND, x: i32, lay: &Layout) {
        let dur = SNAP.lock().map(|s| s.duration_ms).unwrap_or(0);
        if dur == 0 || lay.seek.right <= lay.seek.left {
            return;
        }
        let t = ((x - lay.seek.left) as f32 / (lay.seek.right - lay.seek.left) as f32).clamp(0., 1.);
        push(Command::Seek((t as f64 * dur as f64) as u64));
        unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
    }

    fn volume_at(hwnd: HWND, x: i32, lay: &Layout) {
        if lay.volume_bar.right <= lay.volume_bar.left {
            return;
        }
        let t = ((x - lay.volume_bar.left) as f32 / (lay.volume_bar.right - lay.volume_bar.left) as f32).clamp(0., 1.);
        push(Command::Volume(t));
        unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
    }

    fn note_pointer(hwnd: HWND) {
        let was = HOVER.swap(true, Ordering::Relaxed);
        if !was && style_id() == 6 {
            let (w, h) = client_size(hwnd);
            if !island_large_size(w, h, dpi_of(hwnd)) {
                fit_style(hwnd);
            }
        }
        LAST_MOVE.store(now_ms(), Ordering::Relaxed);
        if OVERLAY.load(Ordering::Relaxed) < 1000 && !crate::game_mode::active() {
            unsafe { let _ = SetTimer(Some(hwnd), TIMER_FADE, 16, None); }
        } else {
            OVERLAY.store(1000, Ordering::Relaxed);
        }
        unsafe {
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut track);
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }

    fn tick_overlay(hwnd: HWND) {
        let idle = now_ms().saturating_sub(LAST_MOVE.load(Ordering::Relaxed));
        let want = if HOVER.load(Ordering::Relaxed) && idle < 2200 { 1000 } else { 0 };
        if crate::game_mode::active() {
            OVERLAY.store(want, Ordering::Relaxed);
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_FADE);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            return;
        }
        let cur = OVERLAY.load(Ordering::Relaxed);
        let next = if want > cur { (cur + 140).min(want) } else { (cur - 90).max(want) };
        OVERLAY.store(next, Ordering::Relaxed);
        unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
        if next == want {
            unsafe { let _ = KillTimer(Some(hwnd), TIMER_FADE); }
        }
    }

    unsafe fn settings_menu(hwnd: HWND) {
        let Ok(menu) = CreatePopupMenu() else { return };
        let pin = wide(crate::i18n::tr(if PINNED.load(Ordering::Relaxed) { "Unpin always on top" } else { "Pin always on top" }));
        let open = wide(crate::i18n::tr("Back to main window"));
        let close = wide(crate::i18n::tr("Close mini player"));
        let _ = AppendMenuW(menu, MF_STRING, 1, PCWSTR(pin.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, 2, PCWSTR(open.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, 3, PCWSTR(close.as_ptr()));
        let accent = CreatePopupMenu().ok();
        let theme = CreatePopupMenu().ok();
        let styles = CreatePopupMenu().ok();
        if let Some(accent) = accent {
            for (id, name) in [(10, "Blue"), (11, "Purple"), (12, "Orange"), (13, "Green"), (14, "Pink")] {
                let label = wide(crate::i18n::tr(name));
                let _ = AppendMenuW(accent, MF_STRING, id, PCWSTR(label.as_ptr()));
            }
            let title = wide(crate::i18n::tr("Accent color"));
            let _ = AppendMenuW(menu, MF_POPUP, accent.0 as usize, PCWSTR(title.as_ptr()));
        }
        if let Some(theme) = theme {
            let dark = wide(crate::i18n::tr("Dark"));
            let light = wide(crate::i18n::tr("Light"));
            let _ = AppendMenuW(theme, MF_STRING, 20, PCWSTR(dark.as_ptr()));
            let _ = AppendMenuW(theme, MF_STRING, 21, PCWSTR(light.as_ptr()));
            let title = wide(crate::i18n::tr("Theme"));
            let _ = AppendMenuW(menu, MF_POPUP, theme.0 as usize, PCWSTR(title.as_ptr()));
        }
        if let Some(styles) = styles {
            for style in [5u8, 6, 7, 8, 9, 10, 11, 12] {
                let name = if style == 6 { crate::i18n::tr("Island").to_string() } else { format!("{} {style}", crate::i18n::tr("Style")) };
                let label = wide(&name);
                let _ = AppendMenuW(styles, MF_STRING, 30 + style as usize, PCWSTR(label.as_ptr()));
            }
            let title = wide(crate::i18n::tr("Mini player style"));
            let _ = AppendMenuW(menu, MF_POPUP, styles.0 as usize, PCWSTR(title.as_ptr()));
        }
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_RETURNCMD, pt.x, pt.y, Some(0), hwnd, None);
        let _ = DestroyMenu(menu);
        match cmd.0 as usize {
            1 => toggle_pin(hwnd),
            2 => push(Command::ShowMain),
            3 => request_close(hwnd),
            10 => push(Command::Accent(0x2f8cff)),
            11 => push(Command::Accent(0x8b5cf6)),
            12 => push(Command::Accent(0xf59e0b)),
            13 => push(Command::Accent(0x22c55e)),
            14 => push(Command::Accent(0xec4899)),
            20 => push(Command::Theme(0)),
            21 => push(Command::Theme(1)),
            n if (35..=42).contains(&n) => {
                push(Command::Style((n - 30) as u8));
                fit_style(hwnd);
            }
            _ => {}
        }
    }

    fn toggle_pin(hwnd: HWND) {
        let next = !PINNED.load(Ordering::Relaxed);
        PINNED.store(next, Ordering::Relaxed);
        raise(hwnd);
        save_place(hwnd);
        push(Command::Pin(next));
        unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_PAINT => { paint(hwnd); LRESULT(0) }
            WM_ERASEBKGND => LRESULT(1),
            WM_TIMER => {
                if wparam.0 == TIMER_FADE {
                    tick_overlay(hwnd);
                    return LRESULT(0);
                }
                if wparam.0 == TIMER_WELCOME {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    if !crate::welcome::mini_running() {
                        let _ = KillTimer(Some(hwnd), TIMER_WELCOME);
                    }
                    return LRESULT(0);
                }
                let want = if crate::game_mode::active() { 8000 } else { 3000 };
                if TIMER_MS.swap(want, Ordering::Relaxed) != want {
                    let _ = SetTimer(Some(hwnd), TIMER_TOP, want, None);
                }
                if PINNED.load(Ordering::Relaxed) && OPEN.load(Ordering::Relaxed) && !topmost(hwnd) {
                    raise(hwnd);
                }
                LRESULT(0)
            }
            WM_NCHITTEST => {
                let mut pt = POINT { x: (lparam.0 as i16) as i32, y: ((lparam.0 >> 16) as i16) as i32 };
                let _ = ScreenToClient(hwnd, &mut pt);
                let (w, h) = client_size(hwnd);
                let lay = layout(hwnd, w, h);
                let hit = match edge_at(hwnd, pt.x, pt.y, &lay) {
                    Edge::TopLeft => HTTOPLEFT,
                    Edge::TopRight => HTTOPRIGHT,
                    Edge::BottomLeft => HTBOTTOMLEFT,
                    Edge::BottomRight => HTBOTTOMRIGHT,
                    Edge::Left => HTLEFT,
                    Edge::Right => HTRIGHT,
                    Edge::Top => HTTOP,
                    Edge::Bottom => HTBOTTOM,
                    Edge::None => HTCLIENT,
                };
                LRESULT(hit as isize)
            }
            WM_SETCURSOR => {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let _ = ScreenToClient(hwnd, &mut pt);
                let (w, h) = client_size(hwnd);
                let lay = layout(hwnd, w, h);
                let edge = edge_at(hwnd, pt.x, pt.y, &lay);
                if edge != Edge::None {
                    let _ = SetCursor(Some(LoadCursorW(None, cursor_for(edge)).unwrap_or_default()));
                    return LRESULT(1);
                }
                if contains(lay.logo, pt.x, pt.y) {
                    let _ = SetCursor(Some(LoadCursorW(None, IDC_HAND).unwrap_or_default()));
                    return LRESULT(1);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_LBUTTONDOWN | WM_NCLBUTTONDOWN => {
                let _ = SetForegroundWindow(hwnd);
                let _ = SetFocus(Some(hwnd));
                let (x, y) = if msg == WM_NCLBUTTONDOWN {
                    let mut pt = POINT { x: (lparam.0 as i16) as i32, y: ((lparam.0 >> 16) as i16) as i32 };
                    let _ = ScreenToClient(hwnd, &mut pt);
                    (pt.x, pt.y)
                } else {
                    ((lparam.0 as i16) as i32, ((lparam.0 >> 16) as i16) as i32)
                };
                note_pointer(hwnd);
                let (w, h) = client_size(hwnd);
                let lay = layout(hwnd, w, h);
                let edge = edge_at(hwnd, x, y, &lay);
                if edge != Edge::None {
                    let mut rc = RECT::default();
                    let _ = GetWindowRect(hwnd, &mut rc);
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    if let Ok(mut slot) = RESIZE.lock() {
                        *slot = Some(Resize { edge, sx: pt.x, sy: pt.y, left: rc.left, top: rc.top, right: rc.right, bottom: rc.bottom });
                    }
                    SetCapture(hwnd);
                    return LRESULT(0);
                }
                match hit(&lay, x, y) {
                    Hit::Like => push(Command::Like),
                    Hit::Play => push(Command::Toggle),
                    Hit::Next => push(Command::Next),
                    Hit::Prev => push(Command::Previous),
                    Hit::Shuffle => push(Command::Shuffle),
                    Hit::Repeat => push(Command::Repeat),
                    Hit::Volume => {
                        VOLUME_OPEN.store(true, Ordering::Relaxed);
                        push(Command::Mute);
                    }
                    Hit::VolumeBar => {
                        VOLUMING.store(true, Ordering::Relaxed);
                        volume_at(hwnd, x, &lay);
                        SetCapture(hwnd);
                    }
                    Hit::Pin => toggle_pin(hwnd),
                    Hit::Theme => {
                        if contains(lay.logo, x, y) {
                            push(Command::Theme(4));
                        } else {
                            push(Command::Theme(3));
                        }
                    }
                    Hit::Back => push(Command::ShowMain),
                    Hit::Close => request_close(hwnd),
                    Hit::Seek => {
                        SEEKING.store(true, Ordering::Relaxed);
                        seek_at(hwnd, x, &lay);
                        SetCapture(hwnd);
                    }
                    Hit::Drag => {
                        let mut rc = RECT::default();
                        let _ = GetWindowRect(hwnd, &mut rc);
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        if let Ok(mut d) = DRAG.lock() {
                            *d = Some((pt.x, pt.y, rc.left, rc.top));
                        }
                        SetCapture(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONDBLCLK => { push(Command::ShowMain); LRESULT(0) }
            WM_RBUTTONUP => { settings_menu(hwnd); LRESULT(0) }
            WM_MOUSEMOVE | WM_NCMOUSEMOVE => {
                let (x, y) = if msg == WM_NCMOUSEMOVE {
                    let mut pt = POINT { x: (lparam.0 as i16) as i32, y: ((lparam.0 >> 16) as i16) as i32 };
                    let _ = ScreenToClient(hwnd, &mut pt);
                    (pt.x, pt.y)
                } else {
                    ((lparam.0 as i16) as i32, ((lparam.0 >> 16) as i16) as i32)
                };
                note_pointer(hwnd);
                let (w, h) = client_size(hwnd);
                let lay = layout(hwnd, w, h);
                let logo_hover = contains(lay.logo, x, y);
                if LOGO_HOVER.swap(logo_hover, Ordering::Relaxed) != logo_hover {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                if contains(lay.volume, x, y) || contains(lay.volume_bar, x, y) {
                    VOLUME_OPEN.store(true, Ordering::Relaxed);
                } else if !VOLUMING.load(Ordering::Relaxed) {
                    VOLUME_OPEN.store(false, Ordering::Relaxed);
                }
                if let Ok(slot) = RESIZE.lock() {
                    if let Some(state) = slot.as_ref() {
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        apply_resize(hwnd, state, pt.x, pt.y);
                        return LRESULT(0);
                    }
                }
                if SEEKING.load(Ordering::Relaxed) {
                    seek_at(hwnd, x, &lay);
                } else if VOLUMING.load(Ordering::Relaxed) {
                    volume_at(hwnd, x, &lay);
                } else if let Ok(d) = DRAG.lock() {
                    if let Some((sx, sy, wx, wy)) = *d {
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let _ = SetWindowPos(hwnd, None, wx + pt.x - sx, wy + pt.y - sy, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                HOVER.store(false, Ordering::Relaxed);
                LOGO_HOVER.store(false, Ordering::Relaxed);
                VOLUME_OPEN.store(false, Ordering::Relaxed);
                if style_id() == 6 {
                    let (w, h) = client_size(hwnd);
                    if !island_large_size(w, h, dpi_of(hwnd)) {
                        fit_style(hwnd);
                    }
                }
                if !crate::game_mode::active() {
                    let _ = SetTimer(Some(hwnd), TIMER_FADE, 16, None);
                } else {
                    OVERLAY.store(0, Ordering::Relaxed);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as i32;
                let step = if delta > 0 { 0.05 } else { -0.05 };
                let vol = SNAP.lock().map(|s| s.volume).unwrap_or(0.5);
                push(Command::Volume((vol + step).clamp(0., 1.)));
                note_pointer(hwnd);
                LRESULT(0)
            }
            WM_LBUTTONUP | WM_NCLBUTTONUP => {
                SEEKING.store(false, Ordering::Relaxed);
                VOLUMING.store(false, Ordering::Relaxed);
                if let Ok(mut d) = DRAG.lock() { *d = None; }
                let resized = RESIZE.lock().ok().and_then(|mut r| r.take()).is_some();
                let _ = ReleaseCapture();
                if resized {
                    snap_window(hwnd);
                }
                save_place(hwnd);
                LRESULT(0)
            }
            WM_KEYDOWN => {
                if wparam.0 as u16 == VK_ESCAPE.0 {
                    request_close(hwnd);
                }
                LRESULT(0)
            }
            WM_SYSCOMMAND => {
                if (wparam.0 as u32) & 0xFFF0 == SC_CLOSE {
                    request_close(hwnd);
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_EXITSIZEMOVE => {
                snap_window(hwnd);
                save_place(hwnd);
                round(hwnd);
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            WM_SIZE => {
                save_place(hwnd);
                round(hwnd);
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(lparam.0 as *mut MINMAXINFO);
                let dpi = dpi_of(hwnd);
                info.ptMinTrackSize.x = px(dpi, MIN_W as f32);
                info.ptMinTrackSize.y = px(dpi, MIN_H as f32);
                info.ptMaxTrackSize.x = px(dpi, MAX_SIDE as f32);
                info.ptMaxTrackSize.y = px(dpi, MAX_SIDE as f32);
                LRESULT(0)
            }
            WM_CLOSE => { request_close(hwnd); LRESULT(0) }
            WM_DESTROY => { save_place(hwnd); PostQuitMessage(0); LRESULT(0) }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
