//! Game mode keeps Kuntify light while a game is in front.
//!
//! Detection only reads the foreground window and its process name. Nothing is
//! injected into another process and no hooks are installed, so the mini player
//! stays a normal always-on-top window.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static ACTIVE: AtomicBool = AtomicBool::new(false);
static APPLIED: AtomicBool = AtomicBool::new(false);

/// Whether game mode is on right now, from the manual switch or auto-detect.
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// Recompute game mode and apply process priority when it changes.
pub fn refresh(manual: bool, auto: bool) {
    let on = manual || (auto && foreground_game());
    if ACTIVE.swap(on, Ordering::Relaxed) != on {
        apply_priority(on);
    } else if APPLIED.load(Ordering::Relaxed) != on {
        apply_priority(on);
    }
}

pub fn apply_ui(ctx: &mut rust_glass::prelude::Context) {
    if !active() {
        return;
    }
    ctx.quality = rust_glass::prelude::Quality::Low;
    ctx.theme.reduce_motion = true;
    ctx.theme.thick.blur = 0.;
    ctx.theme.regular.blur = 0.;
}

/// Process names that count as a game even when the window is not fullscreen.
pub fn is_game_process(path: &str) -> bool {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    file.eq_ignore_ascii_case("cs2.exe")
}

/// True when `win` covers `monitor`, with a couple of pixels of slack.
pub fn covers_monitor(win: [i32; 4], monitor: [i32; 4]) -> bool {
    win[0] <= monitor[0] + 2
        && win[1] <= monitor[1] + 2
        && win[2] >= monitor[2] - 2
        && win[3] >= monitor[3] - 2
}

fn shell_process(path: &str) -> bool {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    matches!(
        file.to_ascii_lowercase().as_str(),
        "explorer.exe"
            | "dwm.exe"
            | "searchhost.exe"
            | "shellexperiencehost.exe"
            | "startmenuexperiencehost.exe"
            | "textinputhost.exe"
            | "lockapp.exe"
            | "applicationframehost.exe"
    )
}

fn foreground_game() -> bool {
    #[cfg(windows)]
    {
        detect_windows()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn apply_priority(on: bool) {
    APPLIED.store(on, Ordering::Relaxed);
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{
            GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
        };
        let class = if on {
            BELOW_NORMAL_PRIORITY_CLASS
        } else {
            NORMAL_PRIORITY_CLASS
        };
        let _ = SetPriorityClass(GetCurrentProcess(), class);
    }
    #[cfg(not(windows))]
    let _ = on;
}

#[cfg(windows)]
fn detect_windows() -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::System::Threading::{
        GetCurrentProcessId,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId};

    static CACHE: std::sync::Mutex<Option<(Instant, bool)>> = std::sync::Mutex::new(None);
    if let Ok(cache) = CACHE.lock() {
        if let Some((at, value)) = *cache {
            if at.elapsed() < Duration::from_millis(350) {
                return value;
            }
        }
    }

    let found = unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            false
        } else {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 || pid == GetCurrentProcessId() {
                false
            } else {
                let image = process_image(pid);
                let game = image.as_deref().is_some_and(is_game_process);
                let shell = image.as_deref().is_some_and(shell_process);
                if game {
                    true
                } else if shell {
                    false
                } else {
                    let mut rect = RECT::default();
                    if GetWindowRect(hwnd, &mut rect).is_err() {
                        false
                    } else {
                        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                        let mut info = MONITORINFO {
                            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                            ..Default::default()
                        };
                        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                            false
                        } else {
                            covers_monitor(
                                [rect.left, rect.top, rect.right, rect.bottom],
                                [
                                    info.rcMonitor.left,
                                    info.rcMonitor.top,
                                    info.rcMonitor.right,
                                    info.rcMonitor.bottom,
                                ],
                            )
                        }
                    }
                }
            }
        }
    };

    if let Ok(mut cache) = CACHE.lock() {
        *cache = Some((Instant::now(), found));
    }
    found
}

#[cfg(windows)]
unsafe fn process_image(pid: u32) -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(
        handle,
        PROCESS_NAME_WIN32,
        windows::core::PWSTR(buf.as_mut_ptr()),
        &mut len,
    )
    .is_ok();
    let _ = CloseHandle(handle);
    if !ok || len == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cs2_is_recognised_from_the_image_path() {
        assert!(is_game_process(r"C:\Program Files (x86)\Steam\steamapps\common\Counter-Strike Global Offensive\game\bin\win64\cs2.exe"));
        assert!(is_game_process("CS2.EXE"));
        assert!(!is_game_process("cs2.exe.bak"));
        assert!(!is_game_process("spotify.exe"));
    }

    #[test]
    fn a_window_that_covers_the_monitor_counts_as_fullscreen() {
        let monitor = [0, 0, 1920, 1080];
        assert!(covers_monitor([0, 0, 1920, 1080], monitor));
        assert!(covers_monitor([-1, -1, 1921, 1081], monitor));
        assert!(!covers_monitor([0, 0, 1920, 1040], monitor));
        assert!(!covers_monitor([100, 100, 800, 600], monitor));
    }
}
