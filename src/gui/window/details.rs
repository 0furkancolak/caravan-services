//! What is known about the selected service, and what can be done with it.

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels,
    Role, SharedString, Stateful, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
    transparent_black,
};
use gpui_component::{ActiveTheme, Disableable, Theme};

use super::parts::{
    BAR_HEIGHT, caption, condition, condition_color, icon_button, labeled_button, small_icon, title,
};
use super::{KEY_CONTEXT, Layout, MainWindow, OpenPage, RestartSelected, StopOrStartSelected, ToggleDetails};
use crate::gui::chart::chart;
use crate::gui::icons::AppIcon;
use crate::gui::model::{ServiceRow, cpu_text, memory_text};
use crate::gui::theme::{RADIUS, panel};
use crate::session::Session;
use crate::usage::{MAX_SAMPLES, Usage};

const WIDTH: Pixels = px(320.);
const CHART_HEIGHT: Pixels = px(40.);
const LINK_HEIGHT: Pixels = px(24.);
const FULL_CORE: f32 = 100.;
/// Free room above the highest memory value.
const MEMORY_HEADROOM: f32 = 1.1;
const UNKNOWN: &str = "None";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Details {
    /// Open where there is room for them beside the list.
    Automatic,
    Open,
    Closed,
}

impl Details {
    pub fn is_open(self, layout: Layout) -> bool {
        match self {
            Self::Automatic => layout == Layout::Wide,
            Self::Open => true,
            Self::Closed => false,
        }
    }

    pub fn toggled(self, layout: Layout) -> Self {
        if self.is_open(layout) { Self::Closed } else { Self::Open }
    }
}

impl MainWindow {
    pub(super) fn render_details(&self, layout: Layout, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = self.model.row(self.model.selected()?)?;
        let orders = self.render_service_orders(row, cx);
        let needs = self.model.rows.iter().filter(|other| row.dependencies.contains(&other.name));
        let needs = links("Needs", needs, "No other service", cx);
        let needed_by = self.model.rows.iter().filter(|other| other.dependencies.contains(&row.name));
        let needed_by = links("Needed by", needed_by, "No other service", cx);
        let close = icon_button("hide-details", AppIcon::Close)
            .tooltip_with_action("Hide the details", &ToggleDetails, Some(KEY_CONTEXT))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_details(window, cx)));
        let theme = cx.theme();
        let section = || div().flex_none().p(px(12.)).border_t_1().border_color(theme.border);
        let heading = div()
            .flex()
            .flex_none()
            .items_center()
            .h(BAR_HEIGHT)
            .pl(px(12.))
            .pr(px(8.))
            .child(title(row.name.clone()).flex_1().min_w_0())
            // The toolbar has the same button, but here nothing else says how to get back.
            .when(layout == Layout::Narrow, |heading| heading.child(close));
        let content = div()
            .id("details-content")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .children(row.explanation.clone().map(|text| section().child(problem(row, text, theme))))
            .child(section().child(facts(row, theme)))
            .child(section().flex().flex_col().gap(px(12.)).child(needs).child(needed_by))
            .children(charts(row, theme).map(|charts| section().child(charts)));
        let details = div()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(panel(theme))
            .border_color(theme.border)
            .child(heading)
            .child(orders)
            .child(content);
        Some(match layout {
            Layout::Wide => details.flex_none().h_full().w(WIDTH).border_l_1().into_any_element(),
            Layout::Narrow => details.size_full().into_any_element(),
        })
    }

    /// The first button is always the one that brings the service up again.
    fn render_service_orders(&self, row: &ServiceRow, cx: &mut Context<Self>) -> Div {
        let context = Some(KEY_CONTEXT);
        let is_disabled = !self.model.takes_orders();
        let start = labeled_button("start", AppIcon::Start, "Start")
            .tooltip_with_action("Start this service", &StopOrStartSelected, context)
            .disabled(is_disabled)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change_selected(cx, Session::start)));
        let restart = labeled_button("restart", AppIcon::Restart, "Restart")
            .tooltip_with_action("Restart this service", &RestartSelected, context)
            .disabled(is_disabled)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change_selected(cx, Session::restart)));
        let stop = labeled_button("stop", AppIcon::Stop, "Stop")
            .tooltip_with_action("Stop this service", &StopOrStartSelected, context)
            .disabled(is_disabled)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.change_selected(cx, |session, id, now| session.stop(id, now));
            }));
        let open = labeled_button("open", AppIcon::OpenPage, "Open page")
            .tooltip_with_action("Open the page of this service in the browser", &OpenPage, context)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.change_selected(cx, |session, id, _| session.open_in_browser(id));
            }));
        // The icon of the first button stands below the name.
        div()
            .flex()
            .flex_none()
            .gap(px(4.))
            .px(px(4.))
            .pb(px(8.))
            .map(|line| if row.is_active { line.child(restart).child(stop) } else { line.child(start) })
            .when(row.has_page, |line| line.child(open))
    }
}

fn problem(row: &ServiceRow, text: String, theme: &Theme) -> Div {
    let color = condition_color(row, theme);
    div()
        .flex()
        .items_start()
        .gap(px(8.))
        .text_color(color)
        .when(row.is_broken() || row.broken_dependency.is_some(), |line| {
            line.child(small_icon(AppIcon::Warning, color).mt(px(2.)))
        })
        .child(div().flex_1().min_w_0().child(text))
}

fn facts(row: &ServiceRow, theme: &Theme) -> Div {
    let text = |value: Option<String>| div().truncate().child(value.unwrap_or_else(|| UNKNOWN.to_string()));
    let fact = |name, value: Div| {
        div().flex().flex_col().flex_1().min_w_0().gap(px(2.)).child(caption(name, theme)).child(value)
    };
    let pair = |left: Div, right: Div| div().flex().gap(px(12.)).child(left).child(right);
    let restarts = row.restart_count.to_string();
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(pair(fact("State", condition(row, theme)), fact("Uptime", text(row.uptime.clone()))))
        .child(pair(
            fact("Port", text(row.port.map(|port| port.to_string()))),
            fact("Process", text(row.process_id.map(|id| id.to_string()))),
        ))
        .child(fact("Restarts", text(Some(restarts))))
        // A web address needs the whole width.
        .child(fact("Health check", text(Some(row.check.clone()))))
}

/// Services that belong to this one. A click selects them.
fn links<'a>(
    name: &'static str,
    rows: impl Iterator<Item = &'a ServiceRow>,
    nothing: &'static str,
    cx: &mut Context<MainWindow>,
) -> Div {
    let links: Vec<_> = rows.map(|row| link(name, row, cx)).collect();
    let heading = div().pb(px(4.)).font_weight(FontWeight::SEMIBOLD).child(name);
    let is_empty = links.is_empty();
    div()
        .flex()
        .flex_col()
        .child(heading)
        .children(links)
        .when(is_empty, |list| list.child(div().text_color(cx.theme().muted_foreground).child(nothing)))
}

fn link(list: &'static str, row: &ServiceRow, cx: &mut Context<MainWindow>) -> Stateful<Div> {
    let id = row.id;
    let theme = cx.theme();
    let (hover, focus) = (theme.list_hover, theme.ring);
    div()
        .id((list, id.0))
        .role(Role::Link)
        .aria_label(SharedString::from(format!("{}, {}", row.name, row.condition.label())))
        .tab_index(0)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .h(LINK_HEIGHT)
        // The name keeps its place below the heading.
        .mx(px(-8.))
        .px(px(7.))
        .rounded(RADIUS)
        .border_1()
        .border_color(transparent_black())
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .focus_visible(move |style| style.border_color(focus))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.move_selection(cx, |model| model.select(id));
        }))
        .child(div().min_w_0().truncate().child(row.name.clone()))
        .child(condition(row, theme).flex_none())
}

/// A service without a process has none.
fn charts(row: &ServiceRow, theme: &Theme) -> Option<Div> {
    let latest = row.usage.latest()?;
    let values = |value: fn(&Usage) -> f32| -> Vec<f32> { row.usage.samples().map(value).collect() };
    let highest = |values: &[f32]| values.iter().copied().fold(0_f32, f32::max);
    let cpu = values(|usage| usage.cpu_percent);
    let cpu_top = (highest(&cpu) / FULL_CORE).ceil().max(1.) * FULL_CORE;
    let memory = values(|usage| usage.memory_bytes as f32);
    let memory_top = highest(&memory) * MEMORY_HEADROOM;
    let chart = |name: &'static str, value: String, values, top| {
        let heading = div().flex().justify_between().font_weight(FontWeight::SEMIBOLD);
        let line = chart(values, top, MAX_SAMPLES, theme.primary, theme.border);
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(heading.child(name).child(value))
            .child(div().h(CHART_HEIGHT).child(line))
    };
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(chart("CPU", cpu_text(latest.cpu_percent), cpu, cpu_top))
            .child(chart("Memory", memory_text(latest.memory_bytes), memory, memory_top))
            .child(caption("The last two minutes", theme)),
    )
}
