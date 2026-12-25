//! Small pieces that several parts of the window use.

use gpui::{
    Div, FontWeight, Hsla, InteractiveElement, ParentElement, Pixels, Role, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, transparent_black,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{Icon, Theme};

use crate::gui::icons::AppIcon;
use crate::gui::model::{Condition, ServiceRow};
use crate::gui::theme::{RADIUS, SMALL_SIZE, TITLE_SIZE};

/// Bars with buttons.
pub const BAR_HEIGHT: Pixels = px(40.);
pub const ROW_HEIGHT: Pixels = px(32.);
pub const STATUS_HEIGHT: Pixels = px(28.);
const CONTROL_HEIGHT: Pixels = px(28.);
const CHOICE_HEIGHT: Pixels = px(24.);
const ICON_SIZE: Pixels = px(16.);

pub fn small_icon(icon: AppIcon, color: Hsla) -> Icon {
    Icon::from(icon).size(ICON_SIZE).text_color(color)
}

/// A quiet button. `primary` makes it the main action of a view.
pub fn labeled_button(id: &'static str, icon: AppIcon, label: impl Into<SharedString>) -> Button {
    let icon = Icon::from(icon).size(ICON_SIZE);
    Button::new(id).ghost().icon(icon).label(label).h(CONTROL_HEIGHT).px(px(8.))
}

pub fn icon_button(id: &'static str, icon: AppIcon) -> Button {
    Button::new(id).ghost().icon(Icon::from(icon).size(ICON_SIZE)).size(CONTROL_HEIGHT)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Chosen,
    Other,
}

/// One of several views beside each other.
pub fn choice(id: &'static str, label: SharedString, state: Choice, theme: &Theme) -> Stateful<Div> {
    let is_chosen = state == Choice::Chosen;
    let (hover, focus) = (theme.list_hover, theme.ring);
    div()
        .id(id)
        .role(Role::Tab)
        .aria_label(label.clone())
        .aria_selected(is_chosen)
        .tab_index(0)
        .flex()
        .flex_none()
        .items_center()
        .h(CHOICE_HEIGHT)
        .px(px(8.))
        .rounded(RADIUS)
        .border_1()
        .border_color(transparent_black())
        .cursor_pointer()
        .focus_visible(move |style| style.border_color(focus))
        .child(label)
        .map(|choice| {
            if is_chosen {
                choice.bg(theme.list_active).font_weight(FontWeight::SEMIBOLD)
            } else {
                choice.text_color(theme.muted_foreground).hover(move |style| style.bg(hover))
            }
        })
}

pub fn title(text: impl Into<SharedString>) -> Div {
    div().text_size(TITLE_SIZE).font_weight(FontWeight::SEMIBOLD).truncate().child(text.into())
}

/// Small text that names or explains something.
pub fn caption(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div().text_size(SMALL_SIZE).text_color(theme.muted_foreground).truncate().child(text.into())
}

/// A healthy service has no color of its own, so that only problems stand out.
pub fn condition_color(row: &ServiceRow, theme: &Theme) -> Hsla {
    match row.condition {
        Condition::Failed | Condition::Degraded => theme.danger,
        Condition::Retrying => theme.warning,
        Condition::Waiting if row.broken_dependency.is_some() => theme.warning,
        Condition::Waiting | Condition::Exited | Condition::Stopped => theme.muted_foreground,
        Condition::Starting | Condition::Running | Condition::Stopping => theme.foreground,
    }
}

/// The word for the state of a service. A problem also has an icon.
pub fn condition(row: &ServiceRow, theme: &Theme) -> Div {
    let color = condition_color(row, theme);
    let icon = match row.condition {
        Condition::Failed => Some(AppIcon::Failed),
        Condition::Degraded | Condition::Retrying => Some(AppIcon::Warning),
        Condition::Waiting => row.broken_dependency.is_some().then_some(AppIcon::Waiting),
        _ => None,
    };
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .text_color(color)
        .child(row.condition.label())
        .children(icon.map(|icon| small_icon(icon, color).size(px(14.))))
}

/// Shown instead of a list that has nothing in it.
pub fn empty_state(heading: &'static str, text: &'static str, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .p(px(16.))
        .text_center()
        .child(title(heading))
        .child(div().max_w(px(420.)).text_color(theme.muted_foreground).child(text))
}
