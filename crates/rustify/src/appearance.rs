//! Central look of Kuntify: accent, background, corners, type size and density.
//! Settings > Appearance writes these values; every skin reads them from here.

use super::*;
use rustify_core::user_data;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackgroundMode {
    /// Blue-purple gradient, the default main-color look.
    #[default]
    Main,
    Dark,
    Light,
    Color,
    Gradient,
    System,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    Compact,
    #[default]
    Comfortable,
    Spacious,
}

impl Density {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Comfortable, Self::Spacious];
    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Comfortable => "Comfortable",
            Self::Spacious => "Spacious",
        }
    }
    pub fn index(self) -> usize {
        match self {
            Self::Compact => 0,
            Self::Comfortable => 1,
            Self::Spacious => 2,
        }
    }
    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or_default()
    }
    fn row(self) -> f32 {
        match self {
            Self::Compact => 42.,
            Self::Comfortable => 50.,
            Self::Spacious => 58.,
        }
    }
    fn gap(self) -> f32 {
        match self {
            Self::Compact => 6.,
            Self::Comfortable => 10.,
            Self::Spacious => 14.,
        }
    }
    fn space(self) -> f32 {
        match self {
            Self::Compact => 14.,
            Self::Comfortable => 20.,
            Self::Spacious => 26.,
        }
    }
    fn spacing(self) -> f32 {
        match self {
            Self::Compact => 6.,
            Self::Comfortable => 8.,
            Self::Spacious => 11.,
        }
    }
    fn control(self) -> f32 {
        match self {
            Self::Compact => 30.,
            Self::Comfortable => 34.,
            Self::Spacious => 38.,
        }
    }
}

/// Look the listener can change. Saved with the other settings.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub accent: u32,
    pub background: BackgroundMode,
    pub background_color: u32,
    pub gradient_top: u32,
    pub gradient_bottom: u32,
    /// Corner radius of panels, in points.
    pub corner: f32,
    /// Body text size, in points.
    pub font_size: f32,
    pub density: Density,
    /// When false, the window and the mini player skip motion.
    pub animations: bool,
    /// Use the current song's cover color as the accent.
    pub from_art: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            accent: 0x2f8cff,
            background: BackgroundMode::Dark,
            background_color: 0x0b0c12,
            gradient_top: 0x1a1430,
            gradient_bottom: 0x07080d,
            corner: 16.,
            font_size: 15.,
            density: Density::Comfortable,
            animations: true,
            from_art: false,
        }
    }
}

/// A preset only supplies colors. Typography, player style and motion stay independent.
#[derive(Clone, Copy)]
pub struct Palette {
    pub name: &'static str,
    pub top: u32,
    pub bottom: u32,
    pub accent: u32,
}

impl Palette {
    const fn new(name: &'static str, top: u32, bottom: u32, accent: u32) -> Self {
        Self {
            name,
            top,
            bottom,
            accent,
        }
    }
    pub fn apply(self, look: &mut Appearance) {
        look.background = BackgroundMode::Gradient;
        look.gradient_top = self.top;
        look.gradient_bottom = self.bottom;
        look.accent = self.accent;
        look.from_art = false;
    }
    pub fn matches(self, look: Appearance) -> bool {
        look.background == BackgroundMode::Gradient
            && (look.gradient_top, look.gradient_bottom, look.accent, look.from_art)
                == (self.top, self.bottom, self.accent, false)
    }
}

pub const PALETTES: [Palette; 8] = [
    Palette::new("Midnight", 0x192031, 0x070910, 0x9eafff),
    Palette::new("Forest", 0x123933, 0x071413, 0x50e5a4),
    Palette::new("Orchid", 0x422854, 0x141126, 0xe3a3ff),
    Palette::new("Ember", 0x51292a, 0x180f15, 0xff996e),
    Palette::new("Ocean", 0x103e5a, 0x071321, 0x57d5fc),
    Palette::new("Dune", 0xefe1ca, 0xfffaf0, 0x9b4224),
    Palette::new("Lilac", 0xe2dcff, 0xf9f6ff, 0x6a39c9),
    Palette::new("Mint", 0xcdece3, 0xf2fbf8, 0x00765b),
];

fn brightness(c: Color) -> f32 {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b
}

/// Use a contrasting foreground even for yellow or very pale transport buttons.
pub fn on_color(c: Color) -> Color {
    let linear = |x: f32| {
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = 0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b);
    if lum > 0.179 {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

impl Appearance {
    pub fn clamp(mut self) -> Self {
        // Earlier alphas shipped this purple as the default accent.
        if self.accent == 0xb56cff {
            self.accent = 0x2f8cff;
        }
        self.corner = self.corner.clamp(0., 28.);
        self.font_size = self.font_size.clamp(12., 20.);
        self.accent &= 0xffffff;
        self.background_color &= 0xffffff;
        self.gradient_top &= 0xffffff;
        self.gradient_bottom &= 0xffffff;
        if self.background == BackgroundMode::Main {
            self.background = BackgroundMode::Dark;
        }
        self
    }

    fn wants_light(self) -> bool {
        match self.background {
            BackgroundMode::Light => true,
            BackgroundMode::System => system_prefers_light(),
            BackgroundMode::Color => brightness(Color::hex(self.background_color)) >= 0.55,
            BackgroundMode::Gradient => {
                brightness(Color::hex(self.gradient_top).lerp(Color::hex(self.gradient_bottom), 0.5)) >= 0.55
            }
            _ => false,
        }
    }

    pub fn accent_color(self) -> Color {
        Color::hex(self.effective_accent())
    }

    pub fn effective_accent(self) -> u32 {
        if self.from_art {
            let art = ART_ACCENT.load(Ordering::Relaxed);
            if art != 0 {
                return art;
            }
        }
        self.accent
    }

    pub fn dark(self) -> bool {
        !self.wants_light()
    }

    pub fn mesh(self) -> bool {
        !matches!(self.background, BackgroundMode::Color | BackgroundMode::Gradient)
    }

    /// 1 dark gradient, 2 light gradient.
    pub fn look_id(self) -> u8 {
        if self.dark() {
            1
        } else {
            2
        }
    }

    pub fn cycle_background(self) -> BackgroundMode {
        if self.dark() {
            BackgroundMode::Light
        } else {
            BackgroundMode::Dark
        }
    }

    pub fn bg_pair(self) -> (Color, Color) {
        match self.background {
            BackgroundMode::Gradient => return (Color::hex(self.gradient_top), Color::hex(self.gradient_bottom)),
            BackgroundMode::Color => return (Color::hex(self.background_color), Color::hex(self.background_color)),
            _ => {}
        }
        let accent = self.accent_color();
        if self.dark() {
            (
                accent.lerp(Color::hex(0x101218), 0.38),
                accent.lerp(Color::hex(0x050506), 0.84),
            )
        } else {
            (accent.lerp(Color::WHITE, 0.62), Color::WHITE)
        }
    }

    pub fn mesh_colors(self) -> (Color, Color, Color) {
        let (top, bottom) = self.bg_pair();
        (top, top.lerp(bottom, 0.45), bottom)
    }

    /// Panels are a darker or lighter shade of the chosen color.
    pub fn panel_fill(self) -> Color {
        if !self.mesh() {
            let (top, bottom) = self.bg_pair();
            let base = bottom.lerp(top, 0.36);
            return if self.dark() {
                base.lerp(Color::hex(0x11141c), 0.44)
            } else {
                base.lerp(Color::WHITE, 0.63)
            };
        }
        let accent = self.accent_color();
        if self.dark() {
            accent.lerp(Color::hex(0x08090e), 0.74)
        } else {
            accent.lerp(Color::WHITE, 0.84)
        }
    }

    pub fn card_fill(self) -> Color {
        let panel = self.panel_fill();
        if self.dark() {
            panel.lerp(Color::WHITE, 0.08)
        } else {
            panel.lerp(self.accent_color(), 0.08)
        }
    }

    /// Palette for the Kuntify skin, before element-color overrides.
    pub fn theme(self) -> css::CustomTheme {
        let dark = self.dark();
        let (top, bottom) = self.bg_pair();
        let accent = Color::hex(self.effective_accent());
        let text = if dark {
            Color::hex(0xf7f7f7)
        } else {
            Color::hex(0x141414)
        };
        let muted = if dark {
            Color::hex(0xc8c8c8)
        } else {
            Color::hex(0x2a2a2a)
        };
        let faint = if dark {
            Color::hex(0x9a9a9a)
        } else {
            Color::hex(0x3a3a3a)
        };
        let panel = self.panel_fill();
        let card = self.card_fill();
        let button = if dark {
            panel.lerp(Color::WHITE, 0.14)
        } else {
            panel.lerp(accent, 0.16)
        };
        css::CustomTheme {
            bg_top: Some(top),
            bg_bottom: Some(bottom),
            bg_glow: Some(Color::TRANSPARENT),
            wallpaper_opacity: Some(0.),
            accent: Some(accent),
            text: Some(text),
            muted: Some(muted),
            faint: Some(faint),
            ink: Some(if dark { Color::hex(0x071018) } else { Color::WHITE }),
            button_bg: Some(button),
            button_hover_bg: Some(button.lerp(if dark { Color::WHITE } else { accent }, 0.10)),
            button_border: Some(Color::TRANSPARENT),
            button_active_bg: Some(accent),
            button_active_color: Some(on_color(accent)),
            play_bg: Some(accent),
            play_bg_bottom: Some(accent),
            play_color: Some(on_color(accent)),
            icon_color: Some(if dark {
                Color::hex(0xf5f5f5)
            } else {
                Color::hex(0x141414)
            }),
            panel: Some(panel),
            surface_bg: Some(card),
            surface_border: Some(if dark { Color::white(0.12) } else { accent.fade(0.16) }),
            glass_tint: Some(1.0),
            blur: Some(0.),
            ..Default::default()
        }
    }

    pub fn apply_look(self, look: &mut Look) {
        look.radius = self.corner;
        look.gap = self.density.gap();
        look.row = self.density.row();
        look.space = self.density.space();
        look.card = match self.density {
            Density::Compact => 140.,
            Density::Comfortable => 158.,
            Density::Spacious => 176.,
        };
    }

    pub fn apply_theme(self, ctx: &mut Context) {
        let scale = self.font_size / 15.;
        ctx.theme.dark = self.dark();
        ctx.theme.accent = Color::hex(self.effective_accent());
        ctx.theme.body_size = self.font_size;
        ctx.theme.caption_size = (12. * scale).clamp(10., 16.);
        ctx.theme.title_size = (22. * scale).clamp(16., 30.);
        ctx.theme.spacing = self.density.spacing();
        ctx.theme.control_height = self.density.control();
        if css::kuntify() {
            let (_, bottom) = self.bg_pair();
            ctx.theme.flat = Some(bottom);
        }
    }
}

static ART_ACCENT: AtomicU32 = AtomicU32::new(0);

pub fn set_art_accent(color: Option<u32>) {
    ART_ACCENT.store(color.unwrap_or(0) & 0xffffff, Ordering::Relaxed);
}

fn system_prefers_light() -> bool {
    #[cfg(windows)]
    {
        windows_registry::CURRENT_USER
            .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .ok()
            .and_then(|key| key.get_u32("AppsUseLightTheme").ok())
            == Some(1)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

static CURRENT: Mutex<Appearance> = Mutex::new(Appearance {
    accent: 0x2f8cff,
    background: BackgroundMode::Dark,
    background_color: 0x0b0c12,
    gradient_top: 0x1a1430,
    gradient_bottom: 0x07080d,
    corner: 16.,
    font_size: 15.,
    density: Density::Comfortable,
    animations: true,
    from_art: false,
});

pub fn current() -> Appearance {
    CURRENT.lock().map(|g| *g).unwrap_or_default()
}

pub fn set(appearance: Appearance) {
    if let Ok(mut slot) = CURRENT.lock() {
        *slot = appearance.clamp();
    }
    crate::css::refresh();
}

pub fn load_from_disk() -> Appearance {
    let path = user_data::data_dir().join("interface.json");
    let Ok(bytes) = std::fs::read(path) else {
        return Appearance::default();
    };
    serde_json::from_slice::<Extras>(&bytes)
        .map(|e| e.appearance.clamp())
        .unwrap_or_default()
}
