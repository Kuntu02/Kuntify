//! Shortcuts that work while another window has the focus. Windows only.
//!
//! Registration uses `RegisterHotKey`. Nothing is injected into another process
//! and no keyboard hook is installed, so a fullscreen game keeps its own input.
use rust_glass::context::Waker;
use std::sync::mpsc::Receiver;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hotkey {
    Toggle,
    Next,
    Previous,
    Louder,
    Quieter,
}

/// The five global shortcuts, stored as text such as `Ctrl+Alt+Space`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Bindings {
    pub play: String,
    pub next: String,
    pub previous: String,
    pub louder: String,
    pub quieter: String,
}

impl Default for Bindings {
    fn default() -> Self {
        Self {
            play: "Ctrl+Alt+Space".into(),
            next: "Ctrl+Alt+Right".into(),
            previous: "Ctrl+Alt+Left".into(),
            louder: "Ctrl+Alt+Up".into(),
            quieter: "Ctrl+Alt+Down".into(),
        }
    }
}

impl Bindings {
    pub fn signature(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}",
            self.play, self.next, self.previous, self.louder, self.quieter
        )
    }

    fn rows(&self) -> [(Hotkey, &str); 5] {
        [
            (Hotkey::Toggle, self.play.as_str()),
            (Hotkey::Next, self.next.as_str()),
            (Hotkey::Previous, self.previous.as_str()),
            (Hotkey::Louder, self.louder.as_str()),
            (Hotkey::Quieter, self.quieter.as_str()),
        ]
    }
}

/// A parsed shortcut. `mods` and `vk` are the values `RegisterHotKey` wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chord {
    pub mods: u32,
    pub vk: u32,
    pub label: String,
}

const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_WIN: u32 = 0x0008;

/// Parse `Ctrl+Alt+Space` and the same shape. A shortcut needs a modifier so it
/// does not steal a bare key from the game.
pub fn parse(text: &str) -> Option<Chord> {
    let mut mods = 0u32;
    let mut key = None;
    for raw in text.split('+') {
        let part = raw.trim();
        if part.is_empty() {
            return None;
        }
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "super" | "meta" => mods |= MOD_WIN,
            other => {
                if key.is_some() {
                    return None;
                }
                key = Some(virtual_key(other)?);
            }
        }
    }
    let (vk, name) = key?;
    if mods == 0 {
        return None;
    }
    Some(Chord {
        mods,
        vk,
        label: format!("{}+{name}", modifier_label(mods)),
    })
}

fn modifier_label(mods: u32) -> String {
    let mut parts = Vec::new();
    if mods & MOD_CONTROL != 0 {
        parts.push("Ctrl");
    }
    if mods & MOD_ALT != 0 {
        parts.push("Alt");
    }
    if mods & MOD_SHIFT != 0 {
        parts.push("Shift");
    }
    if mods & MOD_WIN != 0 {
        parts.push("Win");
    }
    parts.join("+")
}

fn virtual_key(name: &str) -> Option<(u32, String)> {
    let key = match name {
        "space" => (0x20, "Space"),
        "left" | "←" => (0x25, "Left"),
        "up" | "↑" => (0x26, "Up"),
        "right" | "→" => (0x27, "Right"),
        "down" | "↓" => (0x28, "Down"),
        "tab" => (0x09, "Tab"),
        "enter" | "return" => (0x0D, "Enter"),
        "esc" | "escape" => (0x1B, "Esc"),
        "backspace" => (0x08, "Backspace"),
        "insert" => (0x2D, "Insert"),
        "delete" | "del" => (0x2E, "Delete"),
        "home" => (0x24, "Home"),
        "end" => (0x23, "End"),
        "pageup" | "pgup" => (0x21, "PageUp"),
        "pagedown" | "pgdn" => (0x22, "PageDown"),
        other if other.len() == 1 => {
            let ch = other.chars().next()?.to_ascii_uppercase();
            if ch.is_ascii_alphanumeric() {
                (ch as u32, "")
            } else {
                return None;
            }
        }
        other if other.starts_with('f') => {
            let n: u32 = other[1..].parse().ok()?;
            if (1..=24).contains(&n) {
                (0x70 + n - 1, "")
            } else {
                return None;
            }
        }
        _ => return None,
    };
    let label = if key.1.is_empty() {
        if key.0 >= 0x70 {
            format!("F{}", key.0 - 0x70 + 1)
        } else {
            char::from_u32(key.0)?.to_string()
        }
    } else {
        key.1.to_string()
    };
    Some((key.0, label))
}

pub struct Hotkeys {
    pressed: Receiver<Hotkey>,
    /// Combinations another program has taken, or that could not be read.
    pub taken: Vec<String>,
    _listener: imp::Listener,
}

impl Hotkeys {
    /// Takes the combinations until it is dropped.
    pub fn start(waker: Option<Waker>, bindings: &Bindings) -> Option<Self> {
        let (listener, pressed, taken) = imp::start(waker, bindings)?;
        Some(Self {
            pressed,
            taken,
            _listener: listener,
        })
    }

    pub fn next(&self) -> Option<Hotkey> {
        self.pressed.try_recv().ok()
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub struct Listener;

    pub fn start(
        _: Option<Waker>,
        _: &Bindings,
    ) -> Option<(Listener, Receiver<Hotkey>, Vec<String>)> {
        None
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::mpsc::channel;
    use std::thread::JoinHandle;
    use windows::Win32::{
        Foundation::{LPARAM, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{
            Input::KeyboardAndMouse::{
                RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT,
            },
            WindowsAndMessaging::{
                GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_HOTKEY, WM_QUIT,
            },
        },
    };

    pub struct Listener {
        thread: u32,
        join: Option<JoinHandle<()>>,
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            let told = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
            // Waits, so that the combinations are free when they are asked for again.
            if let (Ok(()), Some(join)) = (told, self.join.take()) {
                let _ = join.join();
            }
        }
    }

    /// Hotkeys come as messages to the thread that registered them, so they get one of their own.
    pub fn start(
        waker: Option<Waker>,
        bindings: &Bindings,
    ) -> Option<(Listener, Receiver<Hotkey>, Vec<String>)> {
        let rows: Vec<(Hotkey, String)> = bindings
            .rows()
            .into_iter()
            .map(|(hotkey, text)| (hotkey, text.to_string()))
            .collect();
        let (tx, pressed) = channel();
        let (ready_tx, ready) = channel();
        let join = std::thread::Builder::new()
            .name("hotkeys".into())
            .spawn(move || unsafe {
                let mut msg = MSG::default();
                // Makes the message queue, which has to be there before anyone posts to it.
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let mut taken = Vec::new();
                let mut registered = Vec::new();
                for (id, (hotkey, text)) in rows.iter().enumerate() {
                    let Some(chord) = parse(text) else {
                        taken.push(text.clone());
                        continue;
                    };
                    let mut mods = HOT_KEY_MODIFIERS(chord.mods);
                    // Volume keeps going while its keys are held.
                    if !matches!(hotkey, Hotkey::Louder | Hotkey::Quieter) {
                        mods |= MOD_NOREPEAT;
                    }
                    if RegisterHotKey(None, id as i32, mods, chord.vk).is_err() {
                        taken.push(chord.label);
                    } else {
                        registered.push(id);
                    }
                }
                let _ = ready_tx.send((GetCurrentThreadId(), taken));
                // 0 is WM_QUIT and -1 an error.
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    if msg.message != WM_HOTKEY {
                        continue;
                    }
                    let Some((hotkey, _)) = rows.get(msg.wParam.0) else {
                        continue;
                    };
                    if tx.send(*hotkey).is_err() {
                        break;
                    }
                    if let Some(waker) = &waker {
                        waker.wake()
                    }
                }
                for id in registered {
                    let _ = UnregisterHotKey(None, id as i32);
                }
            })
            .ok()?;
        let (thread, taken) = ready.recv().ok()?;
        Some((Listener { thread, join: Some(join) }, pressed, taken))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shortcuts_parse() {
        let bindings = Bindings::default();
        assert_eq!(parse(&bindings.play).unwrap().label, "Ctrl+Alt+Space");
        assert_eq!(parse(&bindings.next).unwrap().vk, 0x27);
        assert_eq!(parse("ctrl + alt + left").unwrap().label, "Ctrl+Alt+Left");
        assert!(parse("Space").is_none());
        assert!(parse("Ctrl+Alt+Space+A").is_none());
        assert_eq!(parse("Ctrl+Shift+F8").unwrap().vk, 0x77);
    }

    #[cfg(windows)]
    #[test]
    fn register_hotkey_accepts_the_default_play_chord() {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
        };
        let chord = parse(&Bindings::default().play).expect("default play chord");
        let id = 0x4B54;
        unsafe {
            RegisterHotKey(
                None,
                id,
                HOT_KEY_MODIFIERS(chord.mods) | MOD_NOREPEAT,
                chord.vk,
            )
            .expect("RegisterHotKey");
            assert!(RegisterHotKey(
                None,
                id + 1,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                chord.vk,
            )
            .is_err());
            UnregisterHotKey(None, id).expect("UnregisterHotKey");
        }
    }
}
