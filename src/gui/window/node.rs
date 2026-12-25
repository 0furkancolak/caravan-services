//! One service on the map.

use gpui::{
    AnyElement, Bounds, ClickEvent, Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement,
    ParentElement, PathBuilder, Pixels, SharedString, Stateful, StatefulInteractiveElement, Styled, Window,
    canvas, div, point, prelude::FluentBuilder, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme, Disableable, Icon, Sizable, Theme};

use super::StopOrStartSelected;
use super::parts::{small_icon, state_icon};
use super::{KEY_CONTEXT, Layout, MainWindow, OpenPage, RestartSelected, RestartWithDependents};
use crate::gui::icons::AppIcon;
use crate::gui::model::{ServiceKind, ServiceRow};
use crate::gui::sparkline::heights;
use crate::gui::theme::{BADGE_OPACITY, NODE_RADIUS, SMALL_SIZE, surface, tone_color};
use crate::session::{LogChoice, Session};
use crate::supervisor::{ServiceId, Tone};
use crate::usage::{MAX_SAMPLES, Usage};

/// The curves reach the top at these values, or at their largest one if that is higher.
const FULL_CPU_PERCENT: f32 = 20.;
const FULL_MEMORY_MEGABYTES: f32 = 100.;
const BYTES_PER_MEGABYTE: f32 = 1024. * 1024.;
const FOOTER_HEIGHT: Pixels = px(24.);

type Order = fn(&mut Session, ServiceId, std::time::Instant);

impl MainWindow {
    pub(super) fn render_node(
        &self,
        row: &ServiceRow,
        layout: Layout,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = row.id;
        let is_hovered = self.hovered == Some(id);
        let has_dependents = self.model.has_dependents(id);
        let footer = match layout {
            _ if is_hovered => Some(self.render_node_buttons(row, has_dependents, cx).into_any_element()),
            Layout::Wide => Some(render_usage(row, cx.theme())),
            Layout::Narrow => None,
        };
        // A small node has no room for both.
        let state = (layout == Layout::Wide || !is_hovered).then(|| render_state(row, cx.theme()));
        let theme = cx.theme();
        let is_selected = self.model.selected() == Some(id);
        let border = match row.tone {
            _ if is_selected => theme.primary,
            Tone::Bad => theme.danger,
            _ => theme.border,
        };
        let text = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .when(layout == Layout::Narrow, |name| {
                        name.child(small_icon(state_icon(row), tone_color(row.tone, theme)))
                    })
                    .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(row.name.clone())),
            )
            .children(state)
            .children(footer);
        div()
            .id(("service", id.0))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .rounded(NODE_RADIUS)
            .border_2()
            .border_color(border)
            .when(row.kind == ServiceKind::Task, |node| node.border_dashed())
            .bg(surface(theme))
            .cursor_pointer()
            .when(layout == Layout::Wide, |node| node.child(render_medallion(row, theme)))
            .child(text)
            .when(!is_hovered, |node| node.tooltip(node_tooltip(row)))
            .on_hover(cx.listener(move |this, is_inside: &bool, _, cx| {
                if *is_inside {
                    this.hovered = Some(id);
                } else if this.hovered == Some(id) {
                    this.hovered = None;
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.focus.focus(window, cx);
                this.show_log(cx, |model| model.select(LogChoice::Service(id)));
            }))
    }

    fn render_node_buttons(
        &self,
        row: &ServiceRow,
        has_dependents: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let context = Some(KEY_CONTEXT);
        let (icon, label) = if row.is_active { (AppIcon::Stop, "Stop") } else { (AppIcon::Start, "Start") };
        let toggle = self.node_button("toggle", icon, row.id, Session::toggle, cx).tooltip_with_action(
            label,
            &StopOrStartSelected,
            context,
        );
        let restart = self
            .node_button("restart", AppIcon::Restart, row.id, Session::restart, cx)
            .tooltip_with_action("Restart", &RestartSelected, context);
        let restart_all = has_dependents.then(|| {
            let order = Session::restart_with_dependents;
            self.node_button("restart-all", AppIcon::RestartWithDependents, row.id, order, cx)
                .tooltip_with_action("Restart with everything that needs it", &RestartWithDependents, context)
        });
        let open = row.has_page.then(|| {
            let order: Order = |session, id, _| session.open_in_browser(id);
            self.node_button("open", AppIcon::OpenPage, row.id, order, cx).tooltip_with_action(
                "Open in the browser",
                &OpenPage,
                context,
            )
        });
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .h(FOOTER_HEIGHT)
            .children([toggle, restart])
            .children(restart_all)
            .children(open)
    }

    fn node_button(
        &self,
        name: &'static str,
        icon: AppIcon,
        id: ServiceId,
        order: Order,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(name)
            .icon(Icon::from(icon).size(px(14.)))
            .small()
            .size(FOOTER_HEIGHT)
            .ghost()
            .disabled(!self.model.takes_orders())
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                // The click must not also select the node and open its log.
                cx.stop_propagation();
                this.change(cx, |session, now| order(session, id, now));
            }))
    }
}

/// The state as a filled circle, so that the whole map can be read at a glance.
fn render_medallion(row: &ServiceRow, theme: &Theme) -> impl IntoElement {
    let color = tone_color(row.tone, theme);
    let (ground, icon_color) = match row.tone {
        Tone::Quiet => (color.opacity(BADGE_OPACITY), color),
        _ => (color, surface(theme)),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(36.))
        .rounded_full()
        .bg(ground)
        .child(Icon::from(state_icon(row)).size(px(20.)).text_color(icon_color))
}

fn render_state(row: &ServiceRow, theme: &Theme) -> Div {
    let line = div().flex().gap(px(6.)).text_size(SMALL_SIZE);
    if let Some(broken) = &row.broken_dependency {
        let text = if row.is_ready { format!("needs {broken}") } else { format!("held back by {broken}") };
        return line.text_color(theme.danger).child(div().truncate().child(text));
    }
    let port = row.port.map(|port| div().text_color(theme.muted_foreground).child(format!(":{port}")));
    line.child(div().text_color(tone_color(row.tone, theme)).child(row.state)).children(port)
}

/// The curves of the last two minutes, with the newest values in the same colors. A service
/// that does not run may have a problem to show instead.
fn render_usage(row: &ServiceRow, theme: &Theme) -> AnyElement {
    let footer = div().flex().items_center().gap(px(8.)).h(FOOTER_HEIGHT).text_size(SMALL_SIZE);
    let Some(latest) = row.usage.latest() else {
        let problem = div().truncate().child(row.problem.clone().unwrap_or_default());
        return footer.text_color(theme.danger).child(problem).into_any_element();
    };
    let (cpu_color, memory_color) = (theme.warning, theme.info);
    let megabytes = |usage: &Usage| usage.memory_bytes as f32 / BYTES_PER_MEGABYTE;
    let curves = [
        (heights(row.usage.samples().map(megabytes), FULL_MEMORY_MEGABYTES), memory_color),
        (heights(row.usage.samples().map(|usage| usage.cpu_percent), FULL_CPU_PERCENT), cpu_color),
    ];
    let baseline = theme.border;
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut gpui::App| {
        paint_curve(&[0.; MAX_SAMPLES], baseline, bounds, window);
        for (heights, color) in &curves {
            paint_curve(heights, *color, bounds, window);
        }
    };
    footer
        .child(canvas(|_, _, _| {}, paint).flex_1().h(px(16.)))
        .child(div().text_color(cpu_color).child(format!("{:.0}%", latest.cpu_percent)))
        .child(div().text_color(memory_color).child(format!("{:.0} MB", megabytes(&latest))))
        .into_any_element()
}

/// The newest value is at the right edge.
fn paint_curve(heights: &[f32], color: Hsla, bounds: Bounds<Pixels>, window: &mut Window) {
    let step = bounds.size.width / (MAX_SAMPLES - 1) as f32;
    let first_x = bounds.right() - step * heights.len().saturating_sub(1) as f32;
    let mut builder = PathBuilder::stroke(px(1.5));
    for (index, height) in heights.iter().enumerate() {
        let corner = point(first_x + step * index as f32, bounds.bottom() - bounds.size.height * *height);
        if index == 0 { builder.move_to(corner) } else { builder.line_to(corner) }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// Everything that may be cut off or left out in the node itself.
fn node_tooltip(row: &ServiceRow) -> impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyView + use<> {
    let detail = row.problem.clone().unwrap_or_else(|| row.state.to_string());
    let text = SharedString::from(format!("{}: {detail}", row.name));
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}
