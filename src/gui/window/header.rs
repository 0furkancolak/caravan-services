//! What concerns all services: their number, their buttons and messages. Lies on the ground
//! of the map without a bar of its own.

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, Hsla, IntoElement, ParentElement, Pixels, SharedString,
    Styled, div, prelude::FluentBuilder, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{ActiveTheme, Disableable, Icon};

use super::parts::{icon_button, small_icon};
use super::{KEY_CONTEXT, Layout, MainWindow, Reload};
use crate::gui::APP_NAME;
use crate::gui::icons::AppIcon;
use crate::gui::theme::{CONTROL_HEIGHT, SECTION_SIZE, SMALL_SIZE, surface};
use crate::session::{NoticeKind, Session};

pub const HEADER_HEIGHT: Pixels = px(52.);
const STOPPING: &str = "Stopping every service. Close the window again to end them at once.";

impl MainWindow {
    pub(super) fn render_header(&self, layout: Layout, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let count = format!("{} of {} running", self.model.running_count(), self.model.rows.len());
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(HEADER_HEIGHT)
            .px(layout.gap())
            .child(Icon::from(AppIcon::Logo).size(px(20.)).text_color(theme.primary))
            .when(layout == Layout::Wide, |header| {
                let name = div().text_size(SECTION_SIZE).font_weight(FontWeight::SEMIBOLD);
                header.child(name.child(APP_NAME))
            })
            .child(div().truncate().text_size(SMALL_SIZE).text_color(theme.muted_foreground).child(count))
            .child(div().flex_1())
            .child(self.render_orders(cx))
    }

    fn render_orders(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_disabled = !self.model.takes_orders();
        let start_all = icon_button("start-all", AppIcon::Start)
            .tooltip("Start every stopped or failed service")
            .disabled(is_disabled || !self.model.can_start_all())
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change(cx, Session::start_all)));
        let stop_all = icon_button("stop-all", AppIcon::Stop)
            .tooltip("Stop every service, dependents first")
            .disabled(is_disabled || !self.model.can_stop_all())
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.change(cx, |session, _| session.stop_all());
            }));
        let reload = icon_button("reload", AppIcon::Reload)
            .tooltip_with_action("Reload the config file", &Reload, Some(KEY_CONTEXT))
            .disabled(is_disabled)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change(cx, Session::reload)));
        let theme_button = icon_button("theme", self.theme.icon())
            .tooltip(self.theme.description())
            .on_click(cx.listener(Self::change_theme));
        let theme = cx.theme();
        div()
            .flex()
            .flex_none()
            .p(px(4.))
            .gap(px(4.))
            .rounded_full()
            .border_1()
            .border_color(theme.border)
            .bg(surface(theme))
            .children([start_all, stop_all, reload, theme_button].map(|button| button.ghost().rounded_full()))
    }

    /// The end of the program, and the result of a reload.
    pub(super) fn render_messages(&self, layout: Layout, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut messages = Vec::new();
        if self.model.is_stopping {
            messages.push(message(AppIcon::Busy, cx.theme().warning, STOPPING.into(), cx));
        }
        if let Some(notice) = &self.model.notice {
            let is_error = notice.kind == NoticeKind::Error;
            let (icon, color) = if is_error {
                (AppIcon::Warning, cx.theme().danger)
            } else {
                (AppIcon::Information, cx.theme().info)
            };
            let dismiss = icon_button("dismiss", AppIcon::Close).ghost().tooltip("Dismiss").on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.change(cx, |session, _| session.dismiss_notice());
                }),
            );
            let retry = Button::new("retry")
                .label("Reload")
                .h(CONTROL_HEIGHT)
                .disabled(!self.model.takes_orders())
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change(cx, Session::reload)));
            let text = SharedString::from(notice.text.clone());
            messages
                .push(message(icon, color, text, cx).when(is_error, |row| row.child(retry)).child(dismiss));
        }
        if messages.is_empty() {
            return None;
        }
        let list = div().relative().flex().flex_col().flex_none().items_center().gap(px(8.));
        Some(list.px(layout.gap()).children(messages).into_any_element())
    }
}

fn message(icon: AppIcon, color: Hsla, text: SharedString, cx: &Context<MainWindow>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .max_w_full()
        .min_h(px(40.))
        .px(px(12.))
        .py(px(4.))
        .rounded(px(20.))
        .border_1()
        .border_color(color)
        .bg(surface(cx.theme()))
        .child(small_icon(icon, color))
        .child(div().flex_1().min_w_0().child(text))
}
