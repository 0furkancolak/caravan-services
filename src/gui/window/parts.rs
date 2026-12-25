//! Small pieces that several parts of the window use.

use gpui::{Div, Hsla, ParentElement, SharedString, Styled, div, prelude::FluentBuilder, px};
use gpui_component::button::Button;
use gpui_component::{Icon, Theme};

use super::Layout;
use crate::gui::icons::AppIcon;
use crate::gui::model::{ServiceRow, StateIcon};
use crate::gui::theme::{
    BADGE_OPACITY, CARD_RADIUS, CONTROL_HEIGHT, SECTION_SIZE, SMALL_SIZE, surface, tone_color,
};

pub fn card(theme: &Theme) -> Div {
    div().rounded(CARD_RADIUS).border_1().border_color(theme.border).bg(surface(theme))
}

pub fn small_icon(icon: AppIcon, color: Hsla) -> Icon {
    Icon::from(icon).size(px(14.)).text_color(color)
}

pub fn labeled_button(id: &'static str, icon: AppIcon, label: &'static str) -> Button {
    Button::new(id).icon(Icon::from(icon).size(px(14.))).label(label).h(CONTROL_HEIGHT).px(px(12.))
}

pub fn icon_button(id: &'static str, icon: AppIcon) -> Button {
    Button::new(id).icon(Icon::from(icon).size(px(16.))).size(CONTROL_HEIGHT)
}

/// A narrow window has no room for the label, which the tooltip then shows.
pub fn button_for(layout: Layout, id: &'static str, icon: AppIcon, label: &'static str) -> Button {
    match layout {
        Layout::Wide => labeled_button(id, icon, label),
        Layout::Narrow => icon_button(id, icon).accessibility_label(label),
    }
}

pub fn state_icon(row: &ServiceRow) -> AppIcon {
    match row.icon {
        StateIcon::Running => AppIcon::Running,
        StateIcon::Busy => AppIcon::Busy,
        StateIcon::Waiting => AppIcon::Waiting,
        StateIcon::Finished => AppIcon::Finished,
        StateIcon::Failed => AppIcon::Failed,
        StateIcon::Degraded => AppIcon::Warning,
        StateIcon::Stopped => AppIcon::Stopped,
    }
}

pub fn state_badge(row: &ServiceRow, theme: &Theme) -> Div {
    let color = tone_color(row.tone, theme);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.))
        .h(px(24.))
        .px(px(8.))
        .rounded_full()
        .bg(color.opacity(BADGE_OPACITY))
        .text_size(SMALL_SIZE)
        .text_color(color)
        .child(small_icon(state_icon(row), color))
        .child(row.state)
}

/// Shown instead of a list that has nothing in it. A narrow window is often low too, so
/// the picture makes room for the action there.
pub fn empty_state(
    layout: Layout,
    icon: AppIcon,
    title: &'static str,
    text: SharedString,
    theme: &Theme,
) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .p(layout.gap() / 2.)
        .text_center()
        .when(layout == Layout::Wide, |state| {
            state.child(Icon::from(icon).size(px(28.)).text_color(theme.muted_foreground))
        })
        .child(div().text_size(SECTION_SIZE).font_weight(gpui::FontWeight::SEMIBOLD).child(title))
        .child(div().max_w(px(360.)).text_color(theme.muted_foreground).child(text))
}
