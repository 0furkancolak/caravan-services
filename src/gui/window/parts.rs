//! Small pieces that several parts of the window use.

use gpui::{Div, Hsla, ParentElement, SharedString, Styled, div, prelude::FluentBuilder, px};
use gpui_component::button::Button;
use gpui_component::{Icon, Theme};

use super::Layout;
use crate::gui::icons::AppIcon;
use crate::gui::model::{ServiceRow, StateIcon};
use crate::gui::theme::{CONTROL_HEIGHT, SECTION_SIZE};

pub fn small_icon(icon: AppIcon, color: Hsla) -> Icon {
    Icon::from(icon).size(px(14.)).text_color(color)
}

pub fn labeled_button(id: &'static str, icon: AppIcon, label: impl Into<SharedString>) -> Button {
    Button::new(id).icon(Icon::from(icon).size(px(14.))).label(label).h(CONTROL_HEIGHT).px(px(12.))
}

pub fn icon_button(id: &'static str, icon: AppIcon) -> Button {
    Button::new(id).icon(Icon::from(icon).size(px(16.))).size(CONTROL_HEIGHT)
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
        .gap(px(4.))
        .p(layout.gap() / 2.)
        .text_center()
        .when(layout == Layout::Wide, |state| {
            state.child(Icon::from(icon).size(px(28.)).text_color(theme.muted_foreground))
        })
        .child(div().text_size(SECTION_SIZE).font_weight(gpui::FontWeight::SEMIBOLD).child(title))
        .child(div().max_w(px(360.)).text_color(theme.muted_foreground).child(text))
}
