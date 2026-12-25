//! Colors, fonts and sizes of the window.

use gpui::{App, Hsla, Pixels, Window, px, rgb};
use gpui_component::{Theme, ThemeMode};

use super::icons::AppIcon;
use crate::supervisor::Tone;

pub const SECTION_SIZE: Pixels = px(14.);
pub const BODY_SIZE: Pixels = px(13.);
pub const SMALL_SIZE: Pixels = px(12.);
pub const CONTROL_HEIGHT: Pixels = px(28.);
pub const NODE_RADIUS: Pixels = px(16.);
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

/// Sand and earth, with the states in green and orange.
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
    finished: u32,
    warning: u32,
    error: u32,
}

const LIGHT: Palette = Palette {
    ground: 0xF1E6D3,
    surface: 0xFFFBF4,
    border: 0xD9C8AB,
    text: 0x2E2318,
    secondary_text: 0x6E5D47,
    accent: 0x5C4326,
    accent_hover: 0x46321B,
    on_accent: 0xFFFBF4,
    success: 0x3A7A35,
    finished: 0x2B6A85,
    warning: 0xB4540A,
    error: 0xB3221B,
};

const DARK: Palette = Palette {
    ground: 0x1C1610,
    surface: 0x292119,
    border: 0x463A2C,
    text: 0xF2E8D9,
    secondary_text: 0xB7A68E,
    accent: 0xE4C28C,
    accent_hover: 0xF0D3A3,
    on_accent: 0x1C1610,
    success: 0x86C573,
    finished: 0x82BCD6,
    warning: 0xF39C4F,
    error: 0xF4786A,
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
        theme.radius_lg = NODE_RADIUS;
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
    theme.info = color(palette.finished);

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

/// The color of the nodes and the drawer, which lie on the ground.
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
