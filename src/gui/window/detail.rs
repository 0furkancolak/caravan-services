use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme, Disableable, Theme};

use super::parts::{button_for, card, icon_button, small_icon, state_badge};
use super::{KEY_CONTEXT, Layout, MainWindow, RestartSelected, StopOrStartSelected};
use crate::gui::icons::AppIcon;
use crate::gui::model::ServiceRow;
use crate::gui::theme::{BADGE_OPACITY, CARD_RADIUS, SMALL_SIZE, TITLE_SIZE, tone_color};
use crate::session::{NoticeKind, Session};
use crate::supervisor::Tone;

const STOPPING: &str = "Stopping every service. Close the window again to end them at once.";

impl MainWindow {
    /// What concerns the whole program: the end of it, and the result of a reload.
    pub(super) fn render_messages(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut messages = Vec::new();
        if self.model.is_stopping {
            let color = cx.theme().warning;
            messages.push(message(AppIcon::Busy, color, STOPPING.into()).into_any_element());
        }
        if let Some(notice) = &self.model.notice {
            let is_error = notice.kind == NoticeKind::Error;
            let (icon, color) = if is_error {
                (AppIcon::Warning, cx.theme().danger)
            } else {
                (AppIcon::Information, cx.theme().info)
            };
            let retry = Button::new("retry")
                .label("Try again")
                .disabled(!self.model.takes_orders())
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change(cx, Session::reload)));
            let dismiss = icon_button("dismiss", AppIcon::Close).ghost().tooltip("Dismiss").on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.change(cx, |session, _| session.dismiss_notice());
                }),
            );
            let notice = message(icon, color, notice.text.clone().into())
                .when(is_error, |message| message.child(retry))
                .child(dismiss);
            messages.push(notice.into_any_element());
        }
        messages
    }

    pub(super) fn render_detail(&self, layout: Layout, cx: &mut Context<Self>) -> AnyElement {
        match self.model.selected_service() {
            Some(row) => self.render_service(row, layout, cx).into_any_element(),
            None => self.render_summary(cx).into_any_element(),
        }
    }

    fn render_summary(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let count = |tones: &[Tone]| self.model.rows.iter().filter(|row| tones.contains(&row.tone)).count();
        let cards = [
            ("Running", AppIcon::Running, Tone::Good, count(&[Tone::Good])),
            ("In progress", AppIcon::Busy, Tone::Busy, count(&[Tone::Busy])),
            ("Failed", AppIcon::Failed, Tone::Bad, count(&[Tone::Bad])),
            ("Not running", AppIcon::Stopped, Tone::Quiet, count(&[Tone::Quiet, Tone::Done])),
        ];
        let cards = cards.map(|(label, icon, tone, count)| {
            // A color only where there is something to look at.
            let color = tone_color(if count == 0 { Tone::Quiet } else { tone }, theme);
            card(theme)
                .flex_1()
                .min_w(px(96.))
                .p(px(12.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(SMALL_SIZE)
                        .text_color(theme.muted_foreground)
                        .child(small_icon(icon, color))
                        .child(div().truncate().child(label)),
                )
                .child(
                    div()
                        .pt(px(4.))
                        .text_size(TITLE_SIZE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(count.to_string()),
                )
        });
        div().flex().flex_none().gap(px(12.)).children(cards)
    }

    fn render_service(&self, row: &ServiceRow, layout: Layout, cx: &mut Context<Self>) -> impl IntoElement {
        let buttons = self.render_service_buttons(row, layout, cx);
        let theme = cx.theme();
        let name = SharedString::from(row.name.clone());
        let title = div()
            .id("title")
            .min_w_0()
            .truncate()
            .text_size(TITLE_SIZE)
            .font_weight(FontWeight::SEMIBOLD)
            .child(name.clone())
            .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx));
        let heading = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(title)
            .child(state_badge(row, theme))
            .child(div().flex_1())
            .children(buttons);
        card(theme)
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(12.))
            .p(px(16.))
            .child(heading)
            .child(render_facts(row, theme))
            .children(row.problem.clone().map(|problem| render_problem(problem, theme)))
    }

    fn render_service_buttons(
        &self,
        row: &ServiceRow,
        layout: Layout,
        cx: &mut Context<Self>,
    ) -> [Button; 2] {
        let toggle = if row.is_active {
            button_for(layout, "toggle", AppIcon::Stop, "Stop").danger().outline().tooltip_with_action(
                "Stop this service",
                &StopOrStartSelected,
                Some(KEY_CONTEXT),
            )
        } else {
            button_for(layout, "toggle", AppIcon::Start, "Start").primary().tooltip_with_action(
                "Start this service",
                &StopOrStartSelected,
                Some(KEY_CONTEXT),
            )
        };
        let restart = button_for(layout, "restart", AppIcon::Restart, "Restart").tooltip_with_action(
            "Restart this service",
            &RestartSelected,
            Some(KEY_CONTEXT),
        );
        let is_disabled = !self.model.takes_orders();
        [
            restart.disabled(is_disabled).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.change_selected(cx, Session::restart)),
            ),
            toggle.disabled(is_disabled).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.change_selected(cx, Session::toggle)),
            ),
        ]
    }
}

/// Facts that a service does not have are left out.
fn render_facts(row: &ServiceRow, theme: &Theme) -> Div {
    let dependencies = Some(row.dependencies.join(", ")).filter(|names| !names.is_empty());
    let facts = [
        ("PID", row.process_id.map(|id| id.to_string())),
        ("Port", row.port.map(|port| port.to_string())),
        ("Uptime", row.uptime.clone()),
        ("Restarts", Some(row.restart_count.to_string())),
        ("Depends on", dependencies),
    ];
    let facts = facts.into_iter().filter_map(|(label, value)| {
        let value = SharedString::from(value?);
        let tooltip = value.clone();
        let fact = div()
            .id(label)
            .flex()
            .min_w_0()
            .gap(px(6.))
            .child(div().flex_none().text_color(theme.muted_foreground).child(label))
            .child(div().min_w_0().truncate().child(value))
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx));
        Some(fact)
    });
    div().flex().flex_wrap().gap_x(px(24.)).gap_y(px(4.)).children(facts)
}

fn render_problem(problem: String, theme: &Theme) -> Div {
    let color = theme.danger;
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .text_color(color)
        .child(small_icon(AppIcon::Warning, color))
        .child(div().min_w_0().child(problem))
}

fn message(icon: AppIcon, color: Hsla, text: SharedString) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .min_h(px(40.))
        .px(px(12.))
        .py(px(4.))
        .rounded(CARD_RADIUS)
        .border_1()
        .border_color(color.opacity(2. * BADGE_OPACITY))
        .bg(color.opacity(BADGE_OPACITY))
        .child(small_icon(icon, color))
        .child(div().flex_1().min_w_0().child(text))
}
