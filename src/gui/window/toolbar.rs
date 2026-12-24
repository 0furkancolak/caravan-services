use gpui::{
    ClickEvent, Context, FontWeight, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder, px,
};
use gpui_component::button::ButtonVariants;
use gpui_component::{ActiveTheme, Disableable, Icon};

use super::parts::{button_for, icon_button};
use super::{KEY_CONTEXT, Layout, MainWindow, Reload};
use crate::gui::APP_NAME;
use crate::gui::icons::AppIcon;
use crate::gui::theme::{SMALL_SIZE, TITLE_SIZE, surface};
use crate::session::Session;

const TOOLBAR_HEIGHT: gpui::Pixels = px(56.);

impl MainWindow {
    pub(super) fn render_toolbar(&self, layout: Layout, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(TOOLBAR_HEIGHT)
            .px(layout.gap())
            .bg(surface(theme))
            .border_b_1()
            .border_color(theme.border)
            .child(Icon::from(AppIcon::AllServices).size(px(20.)).text_color(theme.primary))
            .child(div().truncate().text_size(TITLE_SIZE).font_weight(FontWeight::SEMIBOLD).child(APP_NAME))
            .when(layout == Layout::Wide, |bar| {
                let count = format!("{} of {} running", self.model.running_count(), self.model.rows.len());
                bar.child(
                    div().pl(px(4.)).text_size(SMALL_SIZE).text_color(theme.muted_foreground).child(count),
                )
            })
            .child(div().flex_1())
            .child(
                icon_button("theme", self.theme.icon())
                    .ghost()
                    .tooltip(self.theme.description())
                    .on_click(cx.listener(Self::change_theme)),
            )
            .child(
                icon_button("reload", AppIcon::Reload)
                    .ghost()
                    .tooltip_with_action("Reload the config file", &Reload, Some(KEY_CONTEXT))
                    .disabled(!self.model.takes_orders())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change(cx, Session::reload))),
            )
            .child(
                button_for(layout, "stop-all", AppIcon::Stop, "Stop all")
                    .tooltip("Stop every service, dependents first")
                    .disabled(!self.model.takes_orders() || !self.model.can_stop_all())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.change(cx, |session, _| session.stop_all());
                    })),
            )
            .child(
                button_for(layout, "start-all", AppIcon::Start, "Start all")
                    .primary()
                    .tooltip("Start every stopped or failed service")
                    .disabled(!self.model.takes_orders() || !self.model.can_start_all())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change(cx, Session::start_all))),
            )
    }
}
