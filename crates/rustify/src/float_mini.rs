//! Floating player. The native window owns its size, pointer capture and placement.
//! The UI thread sends playback snapshots and receives player commands.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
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
    pub dark: bool,
    pub reduce_motion: bool,
    pub style: u8,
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
    VolumeSteps(i32),
    Mute,
    ShowMain,
    Pin(bool),
    Accent(u32),
    Style(u8),
}

// A deliberate × must not be undone by the next player snapshot. The
// automatic opening preference takes effect again on the next launch.
const IDLE: u8 = 0;
const OPEN: u8 = 1;
const DISMISSED: u8 = 2;
static VISIBILITY: AtomicU8 = AtomicU8::new(IDLE);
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
    dark: true,
    reduce_motion: false,
    style: 6,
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
        // A drag can produce many intermediate values before the player wakes.
        if matches!(
            (q.back(), cmd),
            (Some(Command::Volume(_)), Command::Volume(_)) | (Some(Command::Seek(_)), Command::Seek(_))
        ) {
            q.pop_back();
        }
        if let (Some(Command::VolumeSteps(count)), Command::VolumeSteps(delta)) = (q.back_mut(), cmd) {
            *count += delta;
            return;
        }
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
    VISIBILITY.load(Ordering::Acquire) == OPEN
}

pub fn allow_auto_open() {
    let _ = VISIBILITY.compare_exchange(DISMISSED, IDLE, Ordering::AcqRel, Ordering::Acquire);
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

fn claim_open(state: &AtomicU8, automatic: bool) -> bool {
    if automatic {
        state
            .compare_exchange(IDLE, OPEN, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    } else {
        state.store(OPEN, Ordering::Release);
        true
    }
}

pub fn open(style: u8, automatic: bool) {
    if !claim_open(&VISIBILITY, automatic) {
        return;
    }
    // Select the saved style before the window thread reads its geometry.
    if let Ok(mut snap) = SNAP.lock() {
        snap.style = style.clamp(5, 12);
    }
    #[cfg(windows)]
    imp::open();
}

pub fn raise_if_open() {
    #[cfg(windows)]
    if is_open() {
        imp::raise_existing();
    }
}

pub fn close() {
    VISIBILITY.store(DISMISSED, Ordering::Release);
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
    use std::sync::atomic::{AtomicIsize, AtomicU32};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EndPaint, GetDC, InvalidateRect,
        ReleaseDC, ScreenToClient, SelectObject, SetWindowRgn, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, PAINTSTRUCT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_ESCAPE, VK_UP,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;
    // windows 0.62 does not export this message id from WindowsAndMessaging.
    const WM_MOUSELEAVE: u32 = 0x02A3;

    const CLASS: &str = "KuntifyMiniPlayer";
    const TIMER_TOP: usize = 1;
    const TIMER_SAVE: usize = 2;
    const TIMER_WELCOME: usize = 3;
    static HWND_RAW: AtomicIsize = AtomicIsize::new(0);
    static PINNED: AtomicBool = AtomicBool::new(true);
    // Only the floating window thread owns this override. None follows
    // the main window until the user chooses an independent appearance.
    thread_local! {
        static MINI_DARK: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    }

    fn mini_dark(main_dark: bool) -> bool {
        MINI_DARK.get().unwrap_or(main_dark)
    }

    fn set_mini_theme(hwnd: HWND, dark: Option<bool>) {
        MINI_DARK.set(dark);
        save_place(hwnd);
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
    static TIMER_MS: AtomicU32 = AtomicU32::new(3000);
    static STARTED: AtomicBool = AtomicBool::new(false);
    static ART: Mutex<Option<Art>> = Mutex::new(None);
    static ART_LOADING: Mutex<String> = Mutex::new(String::new());
    static HOVER: AtomicBool = AtomicBool::new(false);
    static LOGO_HOVER: AtomicBool = AtomicBool::new(false);
    thread_local! {
        static CLOSE_PRESSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    static WHEEL: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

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
        ToggleSize,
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
        toggle: RECT,
        percent: RECT,
        logo: RECT,
        seek: RECT,
        elapsed: RECT,
        remain: RECT,
        eq: RECT,
        expanded: bool,
        dpi: f32,
    }

    #[derive(Clone, Copy)]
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

    fn place_path() -> std::path::PathBuf {
        rustify_core::user_data::data_dir().join("miniplayer.json")
    }

    const MIN_W: i32 = 300;
    const MIN_H: i32 = 56;
    const MAX_SIDE: i32 = 980;
    const EXPAND_AT: i32 = 240;
    const REOPEN: u32 = WM_APP + 40;
    const RESTYLE: u32 = WM_APP + 41;

    // Window coordinates are physical pixels (including negative monitor origins).
    // Remember both sizes in logical units so switching modes is reversible.
    #[derive(Clone, Copy, serde::Serialize, serde::Deserialize, Debug, PartialEq)]
    struct Size {
        w: i32,
        h: i32,
    }

    impl Size {
        fn physical(self, dpi: f32) -> (i32, i32) {
            (px(dpi, self.w as f32), px(dpi, self.h as f32))
        }

        fn bounded(self, expanded: bool) -> Self {
            let (lo, hi) = if expanded {
                (EXPAND_AT, MAX_SIDE)
            } else {
                (MIN_H, EXPAND_AT - 1)
            };
            Self {
                w: self.w.clamp(MIN_W, MAX_SIDE),
                h: self.h.clamp(lo, hi),
            }
        }
    }

    #[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
    struct Modes {
        compact: Size,
        expanded: Size,
    }

    fn presets(style: u8) -> Modes {
        let (w, h) = match style {
            5 => (428, 96),
            7 => (488, 112),
            9 => (368, 80),
            11 => (548, 108),
            12 => (508, 120),
            _ => (320, 56),
        };
        let expanded = match style {
            8 => Size { w: 320, h: 370 },
            10 => Size { w: 388, h: 448 },
            _ => Size { w: 360, h: 470 },
        };
        Modes {
            compact: Size { w, h },
            expanded,
        }
    }

    static MODES: Mutex<Option<Modes>> = Mutex::new(None);

    fn style_id() -> u8 {
        SNAP.lock().map(|s| s.style).unwrap_or(6).clamp(5, 12)
    }

    impl Place {
        fn rect(self) -> RECT {
            rect(
                self.x,
                self.y,
                self.x.saturating_add(self.w),
                self.y.saturating_add(self.h),
            )
        }

        fn within(mut self, work: RECT, dpi: f32) -> Self {
            let max_side = px(dpi, MAX_SIDE as f32);
            self.w = self
                .w
                .clamp(px(dpi, MIN_W as f32), max_side)
                .min((work.right - work.left).max(1));
            self.h = self
                .h
                .clamp(px(dpi, MIN_H as f32), max_side)
                .min((work.bottom - work.top).max(1));
            self.x = self.x.clamp(work.left, work.right - self.w);
            self.y = self.y.clamp(work.top, work.bottom - self.h);
            self
        }

        fn logical(self, dpi: f32) -> Size {
            Size {
                w: (self.w as f32 / dpi).round() as i32,
                h: (self.h as f32 / dpi).round() as i32,
            }
        }
    }

    fn work_area(r: RECT) -> RECT {
        use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST};
        unsafe {
            let monitor = MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info).as_bool()
                && info.rcWork.right > info.rcWork.left
                && info.rcWork.bottom > info.rcWork.top
            {
                return info.rcWork;
            }
            rect(
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN).max(1),
                GetSystemMetrics(SM_CYSCREEN).max(1),
            )
        }
    }

    fn placement(hwnd: HWND) -> Option<Place> {
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(hwnd, &mut r).ok()?;
        }
        Some(Place {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
        })
    }

    fn load_place(dpi: f32) -> Place {
        let style = style_id();
        let v = std::fs::read(place_path())
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .unwrap_or_default();
        MINI_DARK.set(v["dark"].as_bool());
        let int = |key: &str| v.get(key)?.as_i64().and_then(|i| i32::try_from(i).ok());
        let mut modes = presets(style);
        let mut expanded = matches!(style, 8 | 10);
        if int("style") == Some(style as i32) {
            if let Ok(saved) = serde_json::from_value::<Modes>(v["modes"].clone()) {
                modes.compact = saved.compact.bounded(false);
                modes.expanded = saved.expanded.bounded(true);
                expanded = v["expanded"].as_bool().unwrap_or(expanded);
            }
        } else if int("style").is_none() {
            // Legacy saves wrote physical pixels. Keep a valid user size on upgrade.
            if let (Some(w), Some(h)) = (int("w"), int("h")) {
                if w >= px(dpi, MIN_W as f32) && h >= px(dpi, MIN_H as f32) {
                    let size = Place { x: 0, y: 0, w, h }.logical(dpi);
                    expanded = size.h >= EXPAND_AT;
                    if expanded {
                        modes.expanded = size.bounded(true);
                    } else {
                        modes.compact = size.bounded(false);
                    }
                }
            }
        }
        *MODES.lock().unwrap_or_else(|e| e.into_inner()) = Some(modes);
        let (w, h) = if expanded { modes.expanded } else { modes.compact }.physical(dpi);
        let primary = work_area(rect(0, 0, 1, 1));
        let x = int("x").unwrap_or(primary.left + px(dpi, 12.));
        let y = int("y").unwrap_or(primary.top + (primary.bottom - primary.top - h) / 2);
        let p = Place { x, y, w, h };
        p.within(work_area(p.rect()), dpi)
    }

    fn apply_place(hwnd: HWND, p: Place) {
        let p = p.within(work_area(p.rect()), dpi_of(hwnd));
        unsafe {
            let _ = SetWindowPos(hwnd, None, p.x, p.y, p.w, p.h, SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }

    fn restore_visible(hwnd: HWND) {
        if let Some(p) = placement(hwnd) {
            apply_place(hwnd, p);
            save_place(hwnd);
        }
    }

    fn resize_mode(hwnd: HWND, reset_style: bool) {
        let Some(mut p) = placement(hwnd) else { return };
        let dpi = dpi_of(hwnd);
        let style = style_id();
        let mut modes = MODES.lock().unwrap_or_else(|e| e.into_inner());
        let pair = modes.get_or_insert_with(|| presets(style));
        let expand = if reset_style {
            *pair = presets(style);
            matches!(style, 8 | 10)
        } else {
            p.h < px(dpi, EXPAND_AT as f32)
        };
        let target = if expand { pair.expanded } else { pair.compact };
        drop(modes);
        let area = work_area(p.rect());
        let (w, h) = target.physical(dpi);
        // Keep a player parked near the bottom or right edge anchored to that edge.
        if p.x + p.w / 2 > (area.left + area.right) / 2 {
            p.x += p.w - w;
        }
        if p.y + p.h / 2 > (area.top + area.bottom) / 2 {
            p.y += p.h - h;
        }
        p.w = w;
        p.h = h;
        apply_place(hwnd, p.within(area, dpi));
        save_place(hwnd);
    }

    fn save_place(hwnd: HWND) {
        let Some(p) = placement(hwnd) else { return };
        let dpi = dpi_of(hwnd);
        let p = p.within(work_area(p.rect()), dpi);
        let style = style_id();
        let expanded = p.h >= px(dpi, EXPAND_AT as f32);
        let size = p.logical(dpi).bounded(expanded);
        let mut modes = MODES.lock().unwrap_or_else(|e| e.into_inner());
        let pair = modes.get_or_insert_with(|| presets(style));
        if expanded {
            pair.expanded = size;
        } else {
            pair.compact = size;
        }
        let body = serde_json::json!({
            "x": p.x, "y": p.y, "w": p.w, "h": p.h,
            "style": style, "expanded": expanded, "modes": *pair,
            "pinned": PINNED.load(Ordering::Relaxed),
            "dark": MINI_DARK.get(),
        });
        drop(modes);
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
            unsafe {
                let _ = PostMessageW(Some(hwnd()), RESTYLE, WPARAM(0), LPARAM(0));
            }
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
            LAST_STYLE.store(style_id() as u32, Ordering::Relaxed);
            if let Ok(bytes) = std::fs::read(place_path()) {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                    if let Some(p) = v.get("pinned").and_then(|n| n.as_bool()) {
                        PINNED.store(p, Ordering::Relaxed);
                    }
                }
            }
            std::thread::Builder::new().name("kuntify-mini".into()).spawn(run).ok();
        } else {
            raise_existing();
        }
    }

    pub fn raise_existing() {
        if HWND_RAW.load(Ordering::Relaxed) != 0 {
            unsafe {
                let _ = PostMessageW(Some(hwnd()), REOPEN, WPARAM(0), LPARAM(0));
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
        if !is_open() {
            return;
        }
        CLOSE_PRESSED.set(false);
        save_place(hwnd);
        // Hide this independent window without transferring focus to the
        // main window or changing the order of any other windows.
        unsafe {
            let flags = SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            if SetWindowPos(hwnd, None, 0, 0, 0, 0, flags).is_err() {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        VISIBILITY.store(DISMISSED, Ordering::Release);
        wake();
    }

    fn raise(w: HWND) {
        let level = if PINNED.load(Ordering::Relaxed) {
            HWND_TOPMOST
        } else if topmost(w) {
            HWND_NOTOPMOST
        } else {
            // NOTOPMOST does nothing for an already unpinned window.
            // A second click on Mini should reveal it above the main player.
            HWND_TOP
        };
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
            let initial_dpi = windows::Win32::UI::HiDpi::GetDpiForSystem().max(96) as f32 / 96.;
            let place = load_place(initial_dpi);
            let title = wide("Kuntify Mini Player");
            let ex = WS_EX_TOOLWINDOW
                | WS_EX_LAYERED
                | if PINNED.load(Ordering::Relaxed) {
                    WS_EX_TOPMOST
                } else {
                    WINDOW_EX_STYLE(0)
                };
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
            let dpi = dpi_of(hwnd);
            let place = if dpi != initial_dpi { load_place(dpi) } else { place };
            apply_place(hwnd, place);
            save_place(hwnd);
            present(hwnd);
            raise(hwnd);
            let _ = SetTimer(Some(hwnd), TIMER_TOP, 3000, None);
            if is_open() {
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
                let _ = SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_BIG as usize)),
                    Some(LPARAM(icon.0 as isize)),
                );
                let _ = SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(ICON_SMALL as usize)),
                    Some(LPARAM(icon.0 as isize)),
                );
            }
        }
    }

    fn ensure_art() {
        let (url, fallback) = SNAP
            .lock()
            .map(|s| (s.art_url.clone(), s.art_fallback.clone()))
            .unwrap_or_default();
        if let Ok(mut current) = ART.lock() {
            if current.as_ref().is_some_and(|art| art.url == url) {
                return;
            }
            *current = None;
        }
        if url.is_empty() {
            if let Ok(mut loading) = ART_LOADING.lock() {
                loading.clear();
            }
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
            // Keep a failed URL marked until the track changes. A repaint must
            // not start an unbounded series of retries when the network is down.
            let Ok(mut loading) = ART_LOADING.lock() else { return };
            if *loading != url {
                return;
            }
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
                loading.clear();
                drop(loading);
                invalidate();
            }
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
        RECT {
            left: l,
            top: t,
            right: r,
            bottom: b,
        }
    }

    fn empty() -> RECT {
        rect(0, 0, 0, 0)
    }

    fn layout(hwnd: HWND, w: i32, h: i32) -> Layout {
        responsive_layout(style_id(), w, h, dpi_of(hwnd))
    }

    // Use the same rectangles for painting and hit testing. At small heights the
    // volume row sits below transport. At full height it spans the card.
    fn responsive_layout(style: u8, w: i32, h: i32, scale: f32) -> Layout {
        let dpi = scale.min(w as f32 / MIN_W as f32).min(h as f32 / MIN_H as f32).max(0.1);
        let u = |v: f32| px(dpi, v);
        let square = |x: i32, y: i32, s: i32| rect(x, y - s / 2, x + s, y - s / 2 + s);
        if h >= u(EXPAND_AT as f32) {
            let k = ((h as f32 / dpi - 240.) / 190.).clamp(0., 1.);
            let pad = u(16. + 6. * k);
            let cy = u(20. + 6. * k);
            let chrome = u(26. + k * 4.);
            let gap = u(5.);
            let close = square(w - pad - chrome, cy, chrome);
            let toggle = square(close.left - gap - chrome, cy, chrome);
            let pin = square(toggle.left - gap - chrome, cy, chrome);
            let back = square(pin.left - gap - chrome, cy, chrome);
            let logo = square(pad, cy, u(26. + 6. * k));
            let vol_cy = h - u(23. + 8. * k);
            let volume = square(pad, vol_cy, u(26.));
            let percent = rect(w - pad - u(38.), vol_cy - u(10.), w - pad, vol_cy + u(10.));
            let volume_bar = rect(
                volume.right + u(10.),
                vol_cy - u(2.),
                percent.left - u(10.),
                vol_cy + u(2.),
            );
            let play_s = u(36. + 18. * k);
            let btn = u(28. + 8. * k);
            let play_cy = volume.top - u(5. + 6. * k) - play_s / 2;
            let play = square((w - play_s) / 2, play_cy, play_s);
            let prev = square(play.left - u(12.) - btn, play_cy, btn);
            let next = square(play.right + u(12.), play_cy, btn);
            let shuffle = square(pad, play_cy, btn);
            let repeat = square(w - pad - btn, play_cy, btn);
            let seek_y = play.top - u(21. + 6. * k);
            let seek = rect(pad, seek_y - u(2.), w - pad, seek_y + u(2.));
            let elapsed = rect(pad, seek.bottom + u(2.), pad + u(60.), seek.bottom + u(17.));
            let remain = rect(w - pad - u(60.), elapsed.top, w - pad, elapsed.bottom);
            let artist = rect(pad, seek.top - u(28. + 9. * k), w - pad, seek.top - u(9. + 5. * k));
            let title = rect(pad, artist.top - u(24. + 4. * k), w - pad, artist.top);
            let art_top = logo.bottom + u(4. + 7. * k);
            let art_b = title.top - u(5. + 7. * k);
            let side = (art_b - art_top).min(w - pad * 2).max(1);
            let art = square((w - side) / 2, (art_top + art_b) / 2, side);
            return Layout {
                art,
                title,
                artist,
                play,
                next,
                prev,
                shuffle,
                repeat,
                volume,
                volume_bar,
                percent,
                pin,
                back,
                toggle,
                close,
                logo,
                seek,
                elapsed,
                remain,
                like: empty(),
                eq: empty(),
                expanded: true,
                dpi,
            };
        }

        let island = style == 6;
        let tall = h >= u(94.);
        let band = if tall { h - u(24.) } else { h };
        let k = ((band as f32 / dpi - 56.) / 34.)
            .clamp(0., 1.)
            .min(((w as f32 / dpi - 300.) / 100.).clamp(0., 1.));
        let pad = u(12. + k * 4.);
        let center = band / 2 + if tall { u(3.) } else { 0 };
        let logo = if island {
            square(pad, center, u(24. + 6. * k))
        } else {
            empty()
        };
        let left = if island { logo.right + u(5.) } else { pad };
        let side = u(34. + 22. * k).min(band - u(14.));
        let art = square(left, center, side);
        let play_s = u(26. + 10. * k);
        let btn = u(22. + 6. * k);
        let gap = u(4. + 2. * k);
        let row = center - u(10. + 3. * k);
        let chrome = u(20. + 4. * k);
        let close = square(w - pad - chrome, row, chrome);
        let toggle = square(close.left - chrome - u(2.), row, chrome);
        let next = square(toggle.left - gap - btn, row, btn);
        let play = square(next.left - gap - play_s, row, play_s);
        let prev = square(play.left - gap - btn, row, btn);
        let vol_cy = center + u(13. + 5. * k);
        let volume = square(prev.left, vol_cy, u(18. + 4. * k));
        let percent = rect(
            close.right - u(39.),
            vol_cy - u(8.),
            close.right - u(5.),
            vol_cy + u(8.),
        );
        let volume_bar = rect(
            volume.right + u(6.),
            vol_cy - u(2.),
            percent.left - u(6.),
            vol_cy + u(2.),
        );
        let like = if matches!(style, 7 | 11 | 12) && w >= u(390.) {
            square(prev.left - u(8.) - btn, center, btn)
        } else {
            empty()
        };
        let end = if like.right > like.left { like.left } else { prev.left } - u(7.);
        let text_l = art.right + u(7.);
        let show_wave = matches!(style, 6 | 12) && end - text_l >= u(91.);
        let eq = if show_wave {
            let width = u(28. + 16. * k);
            rect(end - width, center - u(8.), end, center + u(8.))
        } else {
            empty()
        };
        let text_r = if show_wave { eq.left - u(5.) } else { end };
        let title = rect(text_l, center - u(18.), text_r, center + u(1.));
        let artist = rect(text_l, title.bottom, text_r, center + u(18.));
        let seek = if tall {
            rect(pad + u(7.), h - u(17.), w - pad - u(7.), h - u(13.))
        } else {
            empty()
        };
        Layout {
            art,
            title,
            artist,
            like,
            play,
            next,
            prev,
            volume,
            volume_bar,
            percent,
            toggle,
            close,
            logo,
            seek,
            eq,
            shuffle: empty(),
            repeat: empty(),
            pin: empty(),
            back: empty(),
            elapsed: empty(),
            remain: empty(),
            expanded: false,
            dpi,
        }
    }

    fn over_bar(bar: RECT, x: i32, y: i32, dpi: f32) -> bool {
        if bar.left >= bar.right {
            return false;
        }
        let margin = px(dpi, 3.);
        let reach = px(dpi, 6.);
        contains(
            rect(
                bar.left - margin,
                bar.top - reach,
                bar.right + margin,
                bar.bottom + reach,
            ),
            x,
            y,
        )
    }

    fn hit(layout: &Layout, x: i32, y: i32) -> Hit {
        for (area, action) in [
            (layout.close, Hit::Close),
            (layout.toggle, Hit::ToggleSize),
            (layout.back, Hit::Back),
            (layout.pin, Hit::Pin),
            (layout.logo, Hit::Theme),
            (layout.like, Hit::Like),
            (layout.play, Hit::Play),
            (layout.next, Hit::Next),
            (layout.prev, Hit::Prev),
            (layout.shuffle, Hit::Shuffle),
            (layout.repeat, Hit::Repeat),
            (layout.volume, Hit::Volume),
        ] {
            if contains(area, x, y) {
                return action;
            }
        }
        if over_bar(layout.volume_bar, x, y, layout.dpi) {
            Hit::VolumeBar
        } else if over_bar(layout.seek, x, y, layout.dpi) {
            Hit::Seek
        } else {
            Hit::Drag
        }
    }

    fn contains(r: RECT, x: i32, y: i32) -> bool {
        r.right > r.left && x >= r.left && x < r.right && y >= r.top && y < r.bottom
    }

    fn edge_at(hwnd: HWND, x: i32, y: i32, lay: &Layout) -> Edge {
        let (w, h) = client_size(hwnd);
        if hit(lay, x, y) != Hit::Drag {
            return Edge::None;
        }
        let border = px(lay.dpi, 6.);
        let corner = px(lay.dpi, 17.);
        let l = x < corner;
        let r = x >= w - corner;
        let t = y < corner;
        let b = y >= h - corner;
        if l && t {
            Edge::TopLeft
        } else if r && t {
            Edge::TopRight
        } else if l && b {
            Edge::BottomLeft
        } else if r && b {
            Edge::BottomRight
        } else if x < border {
            Edge::Left
        } else if x >= w - border {
            Edge::Right
        } else if y < border {
            Edge::Top
        } else if y >= h - border {
            Edge::Bottom
        } else {
            Edge::None
        }
    }

    fn client_size(hwnd: HWND) -> (i32, i32) {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(hwnd, &mut r) };
        (r.right - r.left, r.bottom - r.top)
    }

    fn ri(r: RECT) -> crate::mini_paint::RectI {
        crate::mini_paint::RectI {
            l: r.left,
            t: r.top,
            r: r.right,
            b: r.bottom,
        }
    }

    fn art_rgba(dst_w: u32, dst_h: u32) -> Option<(u32, u32, Vec<u8>)> {
        if let Some((w, h, bgra)) = fitted_art(dst_w, dst_h, true) {
            let mut rgba = Vec::with_capacity(bgra.len());
            for p in bgra.chunks_exact(4) {
                rgba.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
            }
            return Some((w, h, rgba));
        }
        None
    }

    unsafe fn present(hwnd: HWND) {
        ensure_art();
        let (w, h) = client_size(hwnd);
        if w <= 0 || h <= 0 {
            return;
        }
        let dpi = dpi_of(hwnd);
        let snap = SNAP.lock().map(|s| s.clone()).unwrap_or_default();
        let welcome = crate::welcome::mini_frame(crate::game_mode::active(), snap.reduce_motion);
        if welcome.is_some() {
            let _ = SetTimer(Some(hwnd), TIMER_WELCOME, 16, None);
        }
        let Some(pix) = render_frame(w, h, dpi, &snap, welcome) else {
            return;
        };
        display_frame(hwnd, w, h, &pix);
    }

    fn render_frame(
        w: i32,
        h: i32,
        dpi: f32,
        snap: &Snapshot,
        welcome: Option<crate::welcome::Frame>,
    ) -> Option<tiny_skia::Pixmap> {
        let lay = responsive_layout(snap.style, w, h, dpi);
        let art_store = if lay.art.right > lay.art.left {
            art_rgba(
                (lay.art.right - lay.art.left).max(1) as u32,
                (lay.art.bottom - lay.art.top).max(1) as u32,
            )
        } else {
            None
        };
        let title = if snap.title.is_empty() {
            crate::i18n::tr("Nothing playing").to_string()
        } else {
            snap.title.clone()
        };
        let hover = HOVER.load(Ordering::Relaxed);
        let dark = mini_dark(snap.dark);
        let scene = crate::mini_paint::Scene {
            w,
            h,
            dpi,
            dark,
            accent: snap.accent,
            text: if dark { 0xffffff } else { 0x121722 },
            muted: if dark { 0xe4e4e4 } else { 0x363b45 },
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
            toggle: ri(lay.toggle),
            percent: ri(lay.percent),
            pinned: pinned(),
            eq: ri(lay.eq),
            hover,
            island: snap.style == 6 || snap.style == 9,
            expanded: lay.expanded,
            look: if dark { 1 } else { 2 },
            logo: ri(lay.logo),
            logo_hover: LOGO_HOVER.load(Ordering::Relaxed),
            welcome,
        };
        crate::mini_paint::render(&scene)
    }

    unsafe fn display_frame(hwnd: HWND, w: i32, h: i32, pix: &tiny_skia::Pixmap) {
        let bgra = crate::mini_paint::bgra(pix);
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
        let _ = UpdateLayeredWindow(
            hwnd,
            Some(screen),
            None,
            Some(&size),
            Some(mem),
            Some(&src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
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

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        #[ignore = "dedicated Windows test process with isolated LOCALAPPDATA"]
        fn native_close_does_not_restore_the_main_window() {
            use crate::{after_mini, main_close_action, AfterMini, CloseAction, CloseBehavior};
            use windows::core::w;
            // The event handler saves placement, so never run against a user profile.
            let root = std::env::var_os("KUNTIFY_TEMP_PLAYER_TEST").expect("temporary directory");
            assert_eq!(std::env::var_os("LOCALAPPDATA").as_ref(), Some(&root));
            assert!(std::path::Path::new(&root).ends_with("kuntify-window-tests"));
            unsafe {
                let create = || {
                    CreateWindowExW(
                        WS_EX_TOOLWINDOW,
                        w!("STATIC"),
                        w!("Kuntify test"),
                        WS_POPUP,
                        -20000,
                        -20000,
                        432,
                        80,
                        None,
                        None,
                        None,
                        None,
                    )
                    .unwrap()
                };
                let main = create();
                let mini = create();
                let main_state = || (IsWindowVisible(main).as_bool(), IsIconic(main).as_bool());
                let send = |msg, x: i32, y: i32| {
                    wndproc(mini, msg, WPARAM(0), LPARAM(((y << 16) | x) as isize));
                };
                let mut song = Snapshot {
                    playing: true,
                    style: 6,
                    ..Snapshot::default()
                };
                for mode in [SW_SHOWNOACTIVATE, SW_SHOWMINNOACTIVE, SW_HIDE] {
                    let _ = ShowWindow(main, mode);
                    let _ = ShowWindow(mini, SW_SHOWNOACTIVATE);
                    let before = main_state();
                    let main_closed = mode == SW_HIDE;
                    if main_closed {
                        assert_eq!(
                            main_close_action(false, true, CloseBehavior::Quit),
                            CloseAction::KeepMini
                        );
                    }
                    claim_open(&VISIBILITY, false);
                    song.position_ms += 1000;
                    *SNAP.lock().unwrap() = song.clone();
                    let (width, height) = client_size(mini);
                    let r = layout(mini, width, height).close;
                    let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                    // Releasing away from × must cancel, without closing or seeking.
                    send(WM_LBUTTONDOWN, x, y);
                    send(WM_LBUTTONUP, 2, 2);
                    assert!(is_open() && IsWindowVisible(mini).as_bool());
                    send(WM_LBUTTONDOWN, x, y);
                    assert!(is_open());
                    send(WM_LBUTTONUP, x, y);
                    assert!(!is_open() && !IsWindowVisible(mini).as_bool());
                    assert_eq!(before, main_state());
                    assert_eq!(poll(), None, "no show, stop or pause command");
                    assert_eq!(*SNAP.lock().unwrap(), song);
                    let next = after_mini(main_closed, is_open(), false);
                    assert_eq!(
                        next,
                        if main_closed {
                            AfterMini::Exit
                        } else {
                            AfterMini::LeaveMainAlone
                        }
                    );
                }
                DestroyWindow(mini).unwrap();
                DestroyWindow(main).unwrap();
            }
        }

        #[test]
        fn dismissed_mini_stays_closed_until_an_explicit_open() {
            let state = AtomicU8::new(IDLE);
            assert!(claim_open(&state, true));
            assert!(!claim_open(&state, true));
            state.store(DISMISSED, Ordering::Release);
            assert!(!claim_open(&state, true));
            assert_eq!(state.load(Ordering::Acquire), DISMISSED);
            assert!(claim_open(&state, false));
            assert_eq!(state.load(Ordering::Acquire), OPEN);
        }

        #[test]
        fn close_is_separate_from_back_and_resize() {
            for style in 5..=12 {
                for (w, h, dpi) in [(300, 56, 1.), (433, 80, 1.25), (450, 588, 1.25), (640, 800, 2.)] {
                    let l = responsive_layout(style, w, h, dpi);
                    for x in l.close.left..l.close.right {
                        for y in l.close.top..l.close.bottom {
                            assert!(hit(&l, x, y) == Hit::Close);
                        }
                    }
                    if l.expanded {
                        assert!(hit(&l, l.back.left + 1, l.back.top + 1) == Hit::Back);
                    }
                }
            }
        }

        #[test]
        fn controls_fit_at_every_breakpoint() {
            for dpi in [1., 1.25, 1.5, 1.75, 2.] {
                for style in 5..=12 {
                    for width in [300, 320, 340, 360, 390, 400, 428, 548, 980] {
                        for height in [
                            56, 58, 64, 68, 76, 88, 93, 94, 98, 112, 140, 160, 180, 239, 240, 260, 300, 370, 419, 470,
                            560, 980,
                        ] {
                            let (w, h) = (px(dpi, width as f32), px(dpi, height as f32));
                            let l = responsive_layout(style, w, h, dpi);
                            let boxes = [
                                ("logo", l.logo),
                                ("art", l.art),
                                ("title", l.title),
                                ("artist", l.artist),
                                ("wave", l.eq),
                                ("prev", l.prev),
                                ("play", l.play),
                                ("next", l.next),
                                ("like", l.like),
                                ("pin", l.pin),
                                ("toggle", l.toggle),
                                ("back", l.back),
                                ("close", l.close),
                                ("volume", l.volume),
                                ("bar", l.volume_bar),
                                ("level", l.percent),
                                ("seek", l.seek),
                                ("elapsed", l.elapsed),
                                ("remaining", l.remain),
                                ("shuffle", l.shuffle),
                                ("repeat", l.repeat),
                            ];
                            for (i, &(name, a)) in boxes.iter().enumerate() {
                                if a == empty() {
                                    continue;
                                }
                                assert!(
                                    a.left >= 0
                                        && a.top >= 0
                                        && a.right <= w
                                        && a.bottom <= h
                                        && a.right > a.left
                                        && a.bottom > a.top,
                                    "{name} outside {width}x{height} @{dpi} style {style}: {a:?}"
                                );
                                for &(other, b) in &boxes[..i] {
                                    assert!(
                                        a.left >= b.right
                                            || a.top >= b.bottom
                                            || a.right <= b.left
                                            || a.bottom <= b.top,
                                        "{width}x{height} @{dpi} style {style}: {name} {a:?} overlaps {other} {b:?}"
                                    );
                                }
                            }
                            for (area, expected) in [
                                (l.toggle, Hit::ToggleSize),
                                (l.volume_bar, Hit::VolumeBar),
                                (l.volume, Hit::Volume),
                                (l.prev, Hit::Prev),
                                (l.play, Hit::Play),
                                (l.next, Hit::Next),
                                (l.close, Hit::Close),
                            ] {
                                assert!(area.right > area.left);
                                assert!(
                                    hit(&l, (area.left + area.right) / 2, (area.top + area.bottom) / 2) == expected
                                );
                            }
                            assert_eq!(l.expanded, height >= EXPAND_AT);
                        }
                    }
                }
            }
        }

        #[test]
        fn volume_slider_reaches_both_ends_and_clamps_drag() {
            let r = rect(25, 30, 125, 34);
            for (x, value) in [(-10, 0.), (25, 0.), (50, 0.25), (75, 0.5), (125, 1.), (200, 1.)] {
                assert_eq!(slider_value(x, r), value);
            }
        }

        #[test]
        fn placement_respects_monitor_and_taskbar() {
            for (w, h) in [(1280, 720), (1600, 900), (1920, 1080)] {
                for x in [0, -w] {
                    let area = rect(x, 0, x + w, h - 48);
                    let p = Place {
                        x: x - 40,
                        y: h,
                        w: 535,
                        h: 120,
                    }
                    .within(area, 1.25);
                    assert_eq!((p.x, p.y, p.w, p.h), (x, h - 168, 535, 120));
                    let big = Place {
                        x: x + w,
                        y: 9000,
                        w: 4500,
                        h: 3000,
                    }
                    .within(area, 1.5);
                    assert!(big.x >= x && big.y >= 0 && big.x + big.w <= area.right && big.y + big.h <= area.bottom);
                }
            }
        }

        #[test]
        fn size_preferences_round_trip_at_new_dpi() {
            let mut pair = presets(6);
            pair.compact = Size { w: 377, h: 77 };
            pair.expanded = Size { w: 437, h: 515 };
            let json = serde_json::to_string(&pair).unwrap();
            let restored: Modes = serde_json::from_str(&json).unwrap();
            for size in [restored.compact, restored.expanded] {
                for dpi in [1., 1.25, 1.5, 2.] {
                    let (w, h) = size.physical(dpi);
                    assert_eq!(size, Place { x: 0, y: 0, w, h }.logical(dpi));
                }
            }
            assert_eq!(restored.compact, pair.compact);
            assert_eq!(restored.expanded, pair.expanded);
        }

        #[test]
        fn mini_theme_can_follow_or_override_without_changing_main() {
            let main = Snapshot {
                dark: true,
                ..Snapshot::default()
            };
            MINI_DARK.set(None);
            assert!(mini_dark(main.dark));
            assert!(!mini_dark(false));
            MINI_DARK.set(Some(!mini_dark(main.dark)));
            assert!(!mini_dark(main.dark));
            assert!(main.dark);
            MINI_DARK.set(Some(true));
            assert!(mini_dark(false));
            MINI_DARK.set(None);
            assert!(!mini_dark(false));
        }

        #[test]
        fn render_mini_welcome() {
            for (w, h, dpi) in [
                (300, 56, 1.),
                (375, 70, 1.25),
                (450, 588, 1.25),
                (300, 150, 1.),
                (540, 160, 1.25),
            ] {
                for dark in [false, true] {
                    let snap = Snapshot {
                        style: 6,
                        accent: 0xfacc15,
                        dark,
                        ..Snapshot::default()
                    };
                    let frame = render_frame(w, h, dpi, &snap, crate::welcome::curve(1200, false)).unwrap();
                    assert_eq!(frame.pixel(0, 0).unwrap().alpha(), 0);
                    assert_eq!(frame.pixel(w as u32 / 2, h as u32 / 2).unwrap().alpha(), 255);
                    if let Some(dir) = std::env::var_os("KUNTIFY_PREVIEW_DIR") {
                        frame
                            .save_png(std::path::Path::new(&dir).join(format!("welcome-{w}-{h}-{dark}.png")))
                            .unwrap();
                    }
                }
            }
        }

        #[test]
        fn render_mini_views() {
            for (w, h, dpi) in [
                (400, 70, 1.25),
                (540, 160, 1.25),
                (450, 588, 1.25),
                (300, 56, 1.),
                (320, 240, 1.),
            ] {
                let snap = Snapshot {
                    style: 6,
                    title: "Northbound".into(),
                    artist: "Қала шамдары".into(),
                    accent: 0x8b5cf6,
                    dark: true,
                    playing: true,
                    volume: 0.53,
                    position_ms: 76000,
                    duration_ms: 127000,
                    ..Snapshot::default()
                };
                let frame = render_frame(w, h, dpi, &snap, None).unwrap();
                assert_eq!(frame.pixel(0, 0).unwrap().alpha(), 0);
                assert_eq!(frame.pixel(w as u32 / 2, h as u32 / 2).unwrap().alpha(), 255);
                if let Some(dir) = std::env::var_os("KUNTIFY_PREVIEW_DIR") {
                    frame
                        .save_png(std::path::Path::new(&dir).join(format!("mini-{w}-{h}.png")))
                        .unwrap();
                }
            }
        }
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
            if matches!(state.edge, Edge::Left | Edge::TopLeft | Edge::BottomLeft) {
                left = right - min_w;
            } else {
                right = left + min_w;
            }
        }
        if bottom - top < min_h {
            if matches!(state.edge, Edge::Top | Edge::TopLeft | Edge::TopRight) {
                top = bottom - min_h;
            } else {
                bottom = top + min_h;
            }
        }
        let max_w = px(dpi, MAX_SIDE as f32);
        let max_h = px(dpi, MAX_SIDE as f32);
        if right - left > max_w {
            if matches!(state.edge, Edge::Left | Edge::TopLeft | Edge::BottomLeft) {
                left = right - max_w;
            } else {
                right = left + max_w;
            }
        }
        if bottom - top > max_h {
            if matches!(state.edge, Edge::Top | Edge::TopLeft | Edge::TopRight) {
                top = bottom - max_h;
            } else {
                bottom = top + max_h;
            }
        }
        unsafe {
            let start = rect(state.left, state.top, state.right, state.bottom);
            let a = work_area(start);
            let left = left.max(a.left);
            let top = top.max(a.top);
            let right = right.min(a.right);
            let bottom = bottom.min(a.bottom);
            let _ = SetWindowPos(
                hwnd,
                None,
                left,
                top,
                right - left,
                bottom - top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    fn seek_at(hwnd: HWND, x: i32, lay: &Layout) {
        let dur = SNAP.lock().map(|s| s.duration_ms).unwrap_or(0);
        if dur == 0 || lay.seek.right <= lay.seek.left {
            return;
        }
        let t = ((x - lay.seek.left) as f32 / (lay.seek.right - lay.seek.left) as f32).clamp(0., 1.);
        push(Command::Seek((t as f64 * dur as f64) as u64));
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }

    fn volume_at(hwnd: HWND, x: i32, lay: &Layout) {
        if lay.volume_bar.right <= lay.volume_bar.left {
            return;
        }
        let t = slider_value(x, lay.volume_bar);
        push(Command::Volume(t));
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }

    fn slider_value(x: i32, bar: RECT) -> f32 {
        ((x - bar.left) as f32 / (bar.right - bar.left).max(1) as f32).clamp(0., 1.)
    }

    fn step_volume(steps: i32) {
        if steps != 0 {
            push(Command::VolumeSteps(steps));
        }
    }

    fn note_pointer(hwnd: HWND) {
        if !HOVER.swap(true, Ordering::Relaxed) {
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
    }

    // Use the actual event position. The live cursor may already be at the end
    // of the drag by the time the press is processed on a busy desktop.
    unsafe fn pointer_coords(hwnd: HWND, lparam: LPARAM) -> (i32, i32, POINT) {
        let x = lparam.0 as i16 as i32;
        let y = (lparam.0 >> 16) as i16 as i32;
        let mut pt = POINT { x, y };
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut pt);
        (x, y, pt)
    }

    unsafe fn update_drag(hwnd: HWND, pt: POINT, x: i32, lay: &Layout) {
        let resize = RESIZE.lock().ok().and_then(|r| *r);
        if let Some(state) = resize {
            apply_resize(hwnd, &state, pt.x, pt.y);
        } else if SEEKING.load(Ordering::Relaxed) {
            seek_at(hwnd, x, lay);
        } else if VOLUMING.load(Ordering::Relaxed) {
            volume_at(hwnd, x, lay);
        } else {
            let drag = DRAG.lock().ok().and_then(|r| *r);
            if let Some((sx, sy, wx, wy)) = drag {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    wx + pt.x - sx,
                    wy + pt.y - sy,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }

    fn finish_drag(hwnd: HWND) {
        SEEKING.store(false, Ordering::Relaxed);
        VOLUMING.store(false, Ordering::Relaxed);
        let moved = DRAG.lock().ok().and_then(|mut d| d.take()).is_some();
        let resized = RESIZE.lock().ok().and_then(|mut r| r.take()).is_some();
        if moved || resized {
            restore_visible(hwnd);
        }
    }

    unsafe fn settings_menu(hwnd: HWND) {
        let Ok(menu) = CreatePopupMenu() else { return };
        let pin = wide(crate::i18n::tr(if PINNED.load(Ordering::Relaxed) {
            "Unpin always on top"
        } else {
            "Pin always on top"
        }));
        let open = wide(crate::i18n::tr("Back to main window"));
        let close = wide(crate::i18n::tr("Close mini player"));
        let _ = AppendMenuW(menu, MF_STRING, 1, PCWSTR(pin.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, 2, PCWSTR(open.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, 3, PCWSTR(close.as_ptr()));
        let accent = CreatePopupMenu().ok();
        let theme = CreatePopupMenu().ok();
        let styles = CreatePopupMenu().ok();
        if let Some(accent) = accent {
            for (id, name) in [
                (10, "Blue"),
                (11, "Purple"),
                (12, "Orange"),
                (13, "Green"),
                (14, "Pink"),
            ] {
                let label = wide(crate::i18n::tr(name));
                let _ = AppendMenuW(accent, MF_STRING, id, PCWSTR(label.as_ptr()));
            }
            let title = wide(crate::i18n::tr("Accent color"));
            let _ = AppendMenuW(menu, MF_POPUP, accent.0 as usize, PCWSTR(title.as_ptr()));
        }
        if let Some(theme) = theme {
            for (id, choice, label) in [
                (22, None, "Match main window"),
                (20, Some(true), "Dark"),
                (21, Some(false), "Light"),
            ] {
                let label = wide(crate::i18n::tr(label));
                let flags = if MINI_DARK.get() == choice {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING
                };
                let _ = AppendMenuW(theme, flags, id, PCWSTR(label.as_ptr()));
            }
            let title = wide(crate::i18n::tr("Theme"));
            let _ = AppendMenuW(menu, MF_POPUP, theme.0 as usize, PCWSTR(title.as_ptr()));
        }
        if let Some(styles) = styles {
            for style in [5u8, 6, 7, 8, 9, 10, 11, 12] {
                let name = if style == 6 {
                    crate::i18n::tr("Island").to_string()
                } else {
                    format!("{} {style}", crate::i18n::tr("Style"))
                };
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
            20 => set_mini_theme(hwnd, Some(true)),
            21 => set_mini_theme(hwnd, Some(false)),
            22 => set_mini_theme(hwnd, None),
            n if (35..=42).contains(&n) => {
                push(Command::Style((n - 30) as u8));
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
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_PAINT => {
                paint(hwnd);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            REOPEN => {
                if is_open() {
                    restore_visible(hwnd);
                    present(hwnd);
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    raise(hwnd);
                }
                LRESULT(0)
            }
            RESTYLE => {
                resize_mode(hwnd, true);
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == TIMER_SAVE {
                    let _ = KillTimer(Some(hwnd), TIMER_SAVE);
                    save_place(hwnd);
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
                if PINNED.load(Ordering::Relaxed) && is_open() && !topmost(hwnd) {
                    raise(hwnd);
                }
                LRESULT(0)
            }
            // This borderless layered window handles resize in the client area.
            // Never hand its edges to the system non-client sizing loop.
            WM_NCHITTEST => LRESULT(HTCLIENT as isize),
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
                if hit(&lay, pt.x, pt.y) != Hit::Drag {
                    let _ = SetCursor(Some(LoadCursorW(None, IDC_HAND).unwrap_or_default()));
                    return LRESULT(1);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_MOUSEACTIVATE if (lparam.0 >> 16) as u16 == WM_LBUTTONDOWN as u16 => {
                let pos = GetMessagePos();
                let mut pt = POINT {
                    x: pos as i16 as i32,
                    y: (pos >> 16) as i16 as i32,
                };
                let (w, h) = client_size(hwnd);
                if ScreenToClient(hwnd, &mut pt).as_bool() && contains(layout(hwnd, w, h).close, pt.x, pt.y) {
                    return LRESULT(MA_NOACTIVATE as isize);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_LBUTTONDOWN => {
                let (x, y, pt) = pointer_coords(hwnd, lparam);
                note_pointer(hwnd);
                let (w, h) = client_size(hwnd);
                let lay = layout(hwnd, w, h);
                let target = hit(&lay, x, y);
                if target != Hit::Close {
                    let _ = SetForegroundWindow(hwnd);
                    let _ = SetFocus(Some(hwnd));
                }
                let edge = edge_at(hwnd, x, y, &lay);
                if edge != Edge::None {
                    let mut rc = RECT::default();
                    let _ = GetWindowRect(hwnd, &mut rc);
                    if let Ok(mut slot) = RESIZE.lock() {
                        *slot = Some(Resize {
                            edge,
                            sx: pt.x,
                            sy: pt.y,
                            left: rc.left,
                            top: rc.top,
                            right: rc.right,
                            bottom: rc.bottom,
                        });
                    }
                    SetCapture(hwnd);
                    return LRESULT(0);
                }
                match target {
                    Hit::Like => push(Command::Like),
                    Hit::Play => push(Command::Toggle),
                    Hit::Next => push(Command::Next),
                    Hit::Prev => push(Command::Previous),
                    Hit::Shuffle => push(Command::Shuffle),
                    Hit::Repeat => push(Command::Repeat),
                    Hit::Volume => {
                        push(Command::Mute);
                    }
                    Hit::VolumeBar => {
                        VOLUMING.store(true, Ordering::Relaxed);
                        volume_at(hwnd, x, &lay);
                        SetCapture(hwnd);
                    }
                    Hit::Pin => toggle_pin(hwnd),
                    Hit::Theme => {
                        let main_dark = SNAP.lock().map(|s| s.dark).unwrap_or(true);
                        set_mini_theme(hwnd, Some(!mini_dark(main_dark)));
                    }
                    Hit::ToggleSize => resize_mode(hwnd, false),
                    Hit::Back => push(Command::ShowMain),
                    Hit::Close => {
                        // Consume the complete click here. Hiding on button-down
                        // would deliver the release to the window underneath.
                        SetCapture(hwnd);
                        CLOSE_PRESSED.set(true);
                    }
                    Hit::Seek => {
                        SEEKING.store(true, Ordering::Relaxed);
                        seek_at(hwnd, x, &lay);
                        SetCapture(hwnd);
                    }
                    Hit::Drag => {
                        let mut rc = RECT::default();
                        let _ = GetWindowRect(hwnd, &mut rc);
                        if let Ok(mut d) = DRAG.lock() {
                            *d = Some((pt.x, pt.y, rc.left, rc.top));
                        }
                        SetCapture(hwnd);
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONDBLCLK => {
                let (w, h) = client_size(hwnd);
                let x = lparam.0 as i16 as i32;
                let y = (lparam.0 >> 16) as i16 as i32;
                let lay = layout(hwnd, w, h);
                if hit(&lay, x, y) == Hit::Drag && edge_at(hwnd, x, y, &lay) == Edge::None {
                    resize_mode(hwnd, false);
                }
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                settings_menu(hwnd);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let (x, y, pt) = pointer_coords(hwnd, lparam);
                note_pointer(hwnd);
                let (w, h) = client_size(hwnd);
                let lay = layout(hwnd, w, h);
                let logo_hover = contains(lay.logo, x, y);
                if LOGO_HOVER.swap(logo_hover, Ordering::Relaxed) != logo_hover {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                update_drag(hwnd, pt, x, &lay);
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                HOVER.store(false, Ordering::Relaxed);
                LOGO_HOVER.store(false, Ordering::Relaxed);
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = (wparam.0 >> 16) as i16 as i32;
                let sum = WHEEL.load(Ordering::Relaxed) + delta;
                WHEEL.store(sum % 120, Ordering::Relaxed);
                step_volume(sum / 120);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                // A fast drag may have no intermediate WM_MOUSEMOVE at all.
                let (x, y, pt) = pointer_coords(hwnd, lparam);
                let (w, h) = client_size(hwnd);
                let lay = layout(hwnd, w, h);
                if CLOSE_PRESSED.replace(false) {
                    let _ = ReleaseCapture();
                    if hit(&lay, x, y) == Hit::Close {
                        request_close(hwnd);
                    }
                    return LRESULT(0);
                }
                update_drag(hwnd, pt, x, &lay);
                finish_drag(hwnd);
                let _ = ReleaseCapture();
                LRESULT(0)
            }
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                CLOSE_PRESSED.set(false);
                finish_drag(hwnd);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_KEYDOWN => {
                match wparam.0 as u16 {
                    key if key == VK_ESCAPE.0 => request_close(hwnd),
                    key if key == VK_UP.0 => step_volume(1),
                    key if key == VK_DOWN.0 => step_volume(-1),
                    _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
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
            WM_DISPLAYCHANGE | WM_EXITSIZEMOVE | WM_SETTINGCHANGE => {
                restore_visible(hwnd);
                LRESULT(0)
            }
            WM_DPICHANGED => {
                if lparam.0 != 0 {
                    let r = *(lparam.0 as *const RECT);
                    apply_place(
                        hwnd,
                        Place {
                            x: r.left,
                            y: r.top,
                            w: r.right - r.left,
                            h: r.bottom - r.top,
                        },
                    );
                }
                LRESULT(0)
            }
            WM_SIZE => {
                // Painting must never change the window size. Debounce disk writes during resize.
                let _ = SetTimer(Some(hwnd), TIMER_SAVE, 350, None);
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
            WM_CLOSE => {
                request_close(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                save_place(hwnd);
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
