//! Colors, fonts and sizes of the window.

use gpui::{App, Hsla, Pixels, Window, px, rgb};
use gpui_component::{Theme, ThemeMode};

pub const TITLE_SIZE: Pixels = px(15.);
pub const BODY_SIZE: Pixels = px(13.);
pub const SMALL_SIZE: Pixels = px(12.);
pub const RADIUS: Pixels = px(4.);
/// The component library writes its text at 0.875 of this size, which gives the body size.
const LIBRARY_FONT_SIZE: Pixels = px(13. / 0.875);
const SELECTION_OPACITY: f32 = 0.3;
/// How much of the text color a pressed or hovered primary button takes.
const PRESSED_OPACITY: f32 = 0.15;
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

    fn mode(self, window: &Window) -> ThemeMode {
        match self {
            Self::System => window.appearance().into(),
            Self::Light => ThemeMode::Light,
            Self::Dark => ThemeMode::Dark,
        }
    }
}

/// The same names in both appearances, so that nothing else has to know which one is shown.
struct Palette {
    window: u32,
    panel: u32,
    /// Below the mouse, and the selected row.
    hover: u32,
    border: u32,
    text: u32,
    muted: u32,
    /// Focus, the primary button and data in charts.
    accent: u32,
    on_accent: u32,
    error: u32,
    warning: u32,
}

const LIGHT: Palette = Palette {
    window: 0xF6F6F6,
    panel: 0xFFFFFF,
    hover: 0xECECEC,
    border: 0xDCDCDC,
    text: 0x171717,
    muted: 0x525252,
    accent: 0x1D4FD7,
    on_accent: 0xFFFFFF,
    error: 0xB42318,
    warning: 0x8A5300,
};

const DARK: Palette = Palette {
    window: 0x121212,
    panel: 0x181818,
    hover: 0x242424,
    border: 0x2C2C2C,
    text: 0xEDEDED,
    muted: 0xA3A3A3,
    accent: 0x8AB0FF,
    on_accent: 0x121212,
    error: 0xFF8A80,
    warning: 0xE8B45A,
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
        theme.radius = RADIUS;
        theme.radius_lg = RADIUS;
        theme.focus_ring = false;
        theme.shadow = false;
        set_colors(theme, &palette);
    });
}

fn interface_font(cx: &App) -> Option<&'static str> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let installed = cx.text_system().all_font_names();
    LINUX_FONTS.into_iter().find(|font| installed.iter().any(|name| name == font))
}

fn set_colors(theme: &mut Theme, palette: &Palette) {
    let color = |value: u32| Hsla::from(rgb(value));
    let (panel, hover, border) = (color(palette.panel), color(palette.hover), color(palette.border));
    let (text, muted, accent) = (color(palette.text), color(palette.muted), color(palette.accent));
    let pressed_accent = accent.blend(text.opacity(PRESSED_OPACITY));

    theme.background = color(palette.window);
    theme.foreground = text;
    theme.muted = hover;
    theme.muted_foreground = muted;
    theme.border = border;
    theme.input = border;
    theme.ring = accent;
    theme.caret = accent;
    theme.selection = accent.opacity(SELECTION_OPACITY);
    theme.sidebar = panel;
    theme.popover = panel;
    theme.popover_foreground = text;
    theme.accent = hover;
    theme.accent_foreground = text;
    theme.secondary_foreground = text;
    theme.secondary_active = hover;
    theme.list_hover = hover;
    theme.list_active = hover;
    theme.warning = color(palette.warning);
    theme.danger = color(palette.error);

    theme.button_active = hover;
    theme.primary = accent;
    theme.primary_foreground = color(palette.on_accent);
    theme.button_primary = accent;
    theme.button_primary_foreground = color(palette.on_accent);
    theme.button_primary_hover = pressed_accent;
    theme.button_primary_active = pressed_accent;
}

/// The color of the list, the details and the log. The bars around them have the background color.
pub fn panel(theme: &Theme) -> Hsla {
    theme.sidebar
}
