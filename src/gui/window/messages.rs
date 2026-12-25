//! Lines below the toolbar: the end of the program, and the result of an order.

use gpui::{ClickEvent, Context, Div, Hsla, ParentElement, SharedString, Styled, div, px};
use gpui_component::{ActiveTheme, Theme};

use super::MainWindow;
use super::parts::{ROW_HEIGHT, icon_button, small_icon};
use crate::gui::icons::AppIcon;
use crate::gui::theme::panel;
use crate::session::NoticeKind;

const STOPPING: &str = "Stopping every service. Close the window again to end them at once.";

impl MainWindow {
    pub(super) fn render_messages(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let mut messages = Vec::new();
        if self.model.is_stopping {
            messages.push(message(AppIcon::Waiting, cx.theme().warning, STOPPING.into(), cx.theme()));
        }
        if let Some(notice) = &self.model.notice {
            let (icon, color) = match notice.kind {
                NoticeKind::Error => (AppIcon::Warning, cx.theme().danger),
                NoticeKind::Information => (AppIcon::Information, cx.theme().foreground),
            };
            let dismiss = icon_button("dismiss", AppIcon::Close).tooltip("Dismiss").on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| this.change(cx, |session, _| session.dismiss_notice()),
            ));
            let text = SharedString::from(notice.text.clone());
            messages.push(message(icon, color, text, cx.theme()).child(dismiss));
        }
        messages
    }
}

fn message(icon: AppIcon, color: Hsla, text: SharedString, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .min_h(ROW_HEIGHT)
        .pl(px(12.))
        .pr(px(8.))
        .py(px(4.))
        .border_b_1()
        .border_color(theme.border)
        .bg(panel(theme))
        .text_color(color)
        .child(small_icon(icon, color))
        .child(div().flex_1().min_w_0().child(text))
}
