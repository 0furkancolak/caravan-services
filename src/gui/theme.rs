//! Colors, fonts and sizes of the window.

use gpui::{App, Hsla, Pixels, Window, px, rgb};
use gpui_component::{Theme, ThemeMode};

use super::icons::AppIcon;
use crate::supervisor::Tone;

pub const TITLE_SIZE: Pixels = px(20.);
pub const SECTION_SIZE: Pixels = px(14.);
pub const BODY_SIZE: Pixels = px(13.);
pub const SMALL_SIZE: Pixels = px(12.);
pub const CONTROL_HEIGHT: Pixels = px(32.);
pub const CARD_RADIUS: Pixels = px(10.);
const BUTTON_RADIUS: Pixels = px(6.);
/// The component library writes its text at 0.875 of this size, which gives the body size.
const LIBRARY_FONT_SIZE: Pixels = px(13. / 0.875);
/// Tints of a color, for a badge, a hovered row and a pressed button.
pub const BADGE_OPACITY: f32 = 0.12;
const HOVER_OPACITY: f32 = 0.06;
const SELECTION_OPACITY: f32 = 0.14;
/// Preferred where installed, otherwise GPUI chooses the font of the system.
const LINUX_FONTS: [&str; 3] = ["Inter", "Noto Sans", "DejaVu Sans"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub fn next(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::System => "Theme: same as the system",
            Self::Light => "Theme: light",
            Self::Dark => "Theme: dark",
        }
    }

    pub fn icon(self) -> AppIcon {
        match self {
            Self::System => AppIcon::SystemTheme,
            Self::Light => AppIcon::LightTheme,
            Self::Dark => AppIcon::DarkTheme,
        }
    }

    fn mode(self, window: &Window) -> ThemeMode {
        match self {
            Self::System => window.appearance().into(),
            Self::Light => ThemeMode::Light,
            Self::Dark => ThemeMode::Dark,
        }
    }
}

struct Palette {
    ground: u32,
    surface: u32,
    border: u32,
    text: u32,
    secondary_text: u32,
    accent: u32,
    accent_hover: u32,
    on_accent: u32,
    success: u32,
    warning: u32,
    error: u32,
}

const LIGHT: Palette = Palette {
    ground: 0xF7F8FA,
    surface: 0xFFFFFF,
    border: 0xE4E7EC,
    text: 0x1A1D23,
    secondary_text: 0x667085,
    accent: 0x3B6FF5,
    accent_hover: 0x2F5FDB,
    on_accent: 0xFFFFFF,
    success: 0x16A34A,
    warning: 0xD97706,
    error: 0xDC2626,
};

const DARK: Palette = Palette {
    ground: 0x15171C,
    surface: 0x1D2027,
    border: 0x2C313B,
    text: 0xE8EAED,
    secondary_text: 0x98A1B0,
    accent: 0x6C93FF,
    accent_hover: 0x86A6FF,
    on_accent: 0x15171C,
    success: 0x4ADE80,
    warning: 0xFBBF24,
    error: 0xF87171,
};

pub fn apply(choice: ThemeChoice, window: &Window, cx: &mut App) {
    let mode = choice.mode(window);
    let palette = if mode.is_dark() { DARK } else { LIGHT };
    let font = interface_font(cx);
    Theme::change(mode, None, cx);
    Theme::update(cx, |theme| {
        if let Some(font) = font {
            theme.font_family = font.into();
        }
        theme.font_size = LIBRARY_FONT_SIZE;
        theme.mono_font_size = SMALL_SIZE;
        theme.radius = BUTTON_RADIUS;
        theme.radius_lg = CARD_RADIUS;
        theme.shadow = false;
        set_colors(theme, &palette);
    });
}

fn interface_font(cx: &App) -> Option<&'static str> {
    if cfg!(target_os = "macos") {
        return None;
    }
    let installed = cx.text_system().all_font_names();
    LINUX_FONTS.into_iter().find(|font| installed.iter().any(|name| name == font))
}

fn set_colors(theme: &mut Theme, palette: &Palette) {
    let color = |value: u32| Hsla::from(rgb(value));
    let (surface, border, text) = (color(palette.surface), color(palette.border), color(palette.text));
    let (secondary_text, accent) = (color(palette.secondary_text), color(palette.accent));
    let (error, on_accent) = (color(palette.error), color(palette.on_accent));

    theme.background = color(palette.ground);
    theme.foreground = text;
    theme.muted_foreground = secondary_text;
    theme.border = border;
    theme.input = border;
    theme.ring = accent;
    theme.caret = accent;
    theme.selection = accent.opacity(0.3);
    theme.sidebar = surface;
    theme.popover = surface;
    theme.popover_foreground = text;
    theme.list_hover = text.opacity(HOVER_OPACITY);
    theme.list_active = accent.opacity(SELECTION_OPACITY);
    theme.success = color(palette.success);
    theme.warning = color(palette.warning);
    theme.info = accent;

    theme.button = surface;
    theme.button_foreground = text;
    theme.button_hover = surface.blend(text.opacity(HOVER_OPACITY));
    theme.button_active = surface.blend(text.opacity(SELECTION_OPACITY));
    theme.primary = accent;
    theme.primary_foreground = on_accent;
    theme.button_primary = accent;
    theme.button_primary_foreground = on_accent;
    theme.button_primary_hover = color(palette.accent_hover);
    theme.button_primary_active = color(palette.accent_hover);
    theme.danger = error;
    theme.button_danger = error;
    theme.button_danger_foreground = error;
    theme.button_danger_hover = error.opacity(BADGE_OPACITY);
    theme.button_danger_active = error.opacity(2. * BADGE_OPACITY);
}

/// The color of cards, side bar and tool bar, which lie on the ground color.
pub fn surface(theme: &Theme) -> Hsla {
    theme.sidebar
}

pub fn tone_color(tone: Tone, theme: &Theme) -> Hsla {
    match tone {
        Tone::Good => theme.success,
        Tone::Busy => theme.warning,
        Tone::Done => theme.info,
        Tone::Bad => theme.danger,
        Tone::Quiet => theme.muted_foreground,
    }
}
