//! The services with their state, one line for each.

use std::time::Instant;

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels,
    Role, SharedString, Stateful, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
    transparent_black,
};
use gpui_component::button::Button;
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme, Disableable, Theme};

use super::parts::{ROW_HEIGHT, STATUS_HEIGHT, condition, condition_color, icon_button, small_icon};
use super::{KEY_CONTEXT, Layout, MainWindow, RestartSelected, StopOrStartSelected};
use crate::gui::chart::chart;
use crate::gui::icons::AppIcon;
use crate::gui::model::{Health, ServiceRow, cpu_text, memory_text};
use crate::gui::theme::{SMALL_SIZE, panel};
use crate::session::Session;
use crate::supervisor::ServiceId;
use crate::usage::MAX_SAMPLES;

const COLUMN_GAP: Pixels = px(12.);
const CPU_CHART_WIDTH: Pixels = px(56.);
const CPU_CHART_HEIGHT: Pixels = px(20.);
/// So that services which do almost nothing have a flat line.
const FULL_CPU_PERCENT: f32 = 20.;

type Order = fn(&mut Session, ServiceId, Instant);

/// What stands beside the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Column {
    State,
    Health,
    Port,
    Cpu,
    Memory,
    Running,
    Needs,
    /// Only while the details, which have the same buttons, are hidden.
    Orders,
}

impl Column {
    fn shown(layout: Layout, has_details: bool) -> &'static [Self] {
        use Column::{Cpu, Health, Memory, Needs, Orders, Port, Running, State};
        match (layout, has_details) {
            (Layout::Wide, true) => &[State, Health, Port, Cpu, Memory, Running, Needs],
            (Layout::Wide, false) => &[State, Health, Port, Cpu, Memory, Running, Needs, Orders],
            (Layout::Narrow, _) => &[State, Port, Running, Orders],
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::State => "State",
            Self::Health => "Health",
            Self::Port => "Port",
            Self::Cpu => "CPU",
            Self::Memory => "Memory",
            Self::Running => "Uptime",
            Self::Needs => "Needs",
            Self::Orders => "",
        }
    }

    fn width(self) -> Pixels {
        match self {
            Self::State => px(104.),
            Self::Health => px(96.),
            Self::Port => px(44.),
            Self::Cpu => px(104.),
            Self::Memory => px(60.),
            Self::Running => px(60.),
            Self::Needs => px(164.),
            Self::Orders => px(60.),
        }
    }

    fn is_number(self) -> bool {
        matches!(self, Self::Port | Self::Cpu | Self::Memory | Self::Running)
    }

    /// Without a process these have no value, and the reason for that takes their place.
    fn describes_process(self) -> bool {
        matches!(self, Self::Health | Self::Port | Self::Cpu | Self::Memory | Self::Running)
    }

    fn cell(self) -> Div {
        let cell = div().flex().flex_none().items_center().w(self.width());
        if self.is_number() { cell.justify_end() } else { cell }
    }
}

impl MainWindow {
    pub(super) fn render_list(&self, layout: Layout, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let columns = Column::shown(layout, self.details.is_open(layout));
        let cpu_top = self.model.highest_cpu().max(FULL_CPU_PERCENT);
        let rows: Vec<_> =
            self.model.rows.iter().map(|row| self.render_row(row, columns, cpu_top, cx)).collect();
        let theme = cx.theme();
        div().flex().flex_col().flex_1().min_h_0().bg(panel(theme)).child(header(columns, theme)).child(
            div()
                .id("services")
                .role(Role::List)
                .aria_label("Services")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.list_scroll)
                .children(rows),
        )
    }

    fn render_row(
        &self,
        row: &ServiceRow,
        columns: &[Column],
        cpu_top: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = row.id;
        let reason = row.explanation.clone().filter(|_| row.process_id.is_none());
        let cells: Vec<AnyElement> = columns
            .iter()
            .filter(|column| reason.is_none() || !column.describes_process())
            .map(|column| self.render_cell(*column, row, cpu_top, cx))
            .collect();
        let theme = cx.theme();
        let reason = reason.map(|text| reason_cell(row, text, columns, theme));
        let is_selected = self.model.selected() == Some(id);
        let hover = theme.list_hover;
        // The reason stands right after the state, which is always the first column.
        let mut cells = cells.into_iter();
        line()
            .id(("service", id.0))
            .role(Role::ListItem)
            .aria_label(SharedString::from(format!("{}, {}", row.name, row.condition.label())))
            .aria_selected(is_selected)
            .h(ROW_HEIGHT)
            .cursor_pointer()
            .when(is_selected, |line| line.bg(theme.list_active))
            .when(!is_selected, |line| line.hover(move |style| style.bg(hover)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.focus.focus(window, cx);
                this.show_log(cx, |model| model.select(id));
            }))
            .child(name_cell(&row.name))
            .children(cells.next())
            .children(reason)
            .children(cells)
    }

    fn render_cell(
        &self,
        column: Column,
        row: &ServiceRow,
        cpu_top: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let cell = column.cell();
        let latest = row.usage.latest();
        match column {
            Column::State => cell.child(condition(row, theme)).into_any_element(),
            Column::Health => {
                let color =
                    if row.health == Health::NoAnswer { theme.danger } else { theme.muted_foreground };
                cell.text_color(color).child(row.health.label()).into_any_element()
            }
            Column::Port => cell.children(row.port.map(|port| port.to_string())).into_any_element(),
            Column::Cpu => {
                let values = row.usage.samples().map(|usage| usage.cpu_percent).collect();
                let line = chart(values, cpu_top, MAX_SAMPLES, theme.primary, transparent_black());
                let text = latest.map(|usage| cpu_text(usage.cpu_percent));
                cell.justify_between()
                    .child(div().w(CPU_CHART_WIDTH).h(CPU_CHART_HEIGHT).child(line))
                    .children(text)
                    .into_any_element()
            }
            Column::Memory => {
                cell.children(latest.map(|usage| memory_text(usage.memory_bytes))).into_any_element()
            }
            Column::Running => cell.children(row.uptime.clone()).into_any_element(),
            Column::Needs => needs_cell(cell, row, theme).into_any_element(),
            Column::Orders => self.render_row_orders(cell, row, cx).into_any_element(),
        }
    }

    fn render_row_orders(&self, cell: Div, row: &ServiceRow, cx: &mut Context<Self>) -> Div {
        let id = row.id;
        let context = Some(KEY_CONTEXT);
        let (icon, label) = if row.is_active { (AppIcon::Stop, "Stop") } else { (AppIcon::Start, "Start") };
        let toggle = icon_button("toggle", icon).tooltip_with_action(label, &StopOrStartSelected, context);
        let restart = icon_button("restart", AppIcon::Restart).tooltip_with_action(
            "Restart",
            &RestartSelected,
            context,
        );
        let is_disabled = !self.model.takes_orders();
        let order = |button: Button, order: Order, cx: &mut Context<Self>| {
            button.disabled(is_disabled).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                // The click must not also select the service and open its log.
                cx.stop_propagation();
                this.change(cx, |session, now| order(session, id, now));
            }))
        };
        cell.child(order(toggle, Session::toggle, cx)).child(order(restart, Session::restart, cx))
    }
}

fn line() -> Div {
    div().flex().flex_none().items_center().gap(COLUMN_GAP).px(px(12.))
}

fn header(columns: &[Column], theme: &Theme) -> Div {
    line()
        .h(STATUS_HEIGHT)
        .border_b_1()
        .border_color(theme.border)
        .text_size(SMALL_SIZE)
        .text_color(theme.muted_foreground)
        .child(div().flex_1().min_w_0().child("Service"))
        .children(columns.iter().map(|column| {
            let cell = column.cell().child(column.title());
            if *column == Column::Needs { cell.pl(COLUMN_GAP) } else { cell }
        }))
}

fn name_cell(name: &str) -> Div {
    div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(name.to_string())
}

/// As wide as the columns that it replaces.
fn reason_cell(row: &ServiceRow, text: String, columns: &[Column], theme: &Theme) -> Stateful<Div> {
    let replaced = || columns.iter().filter(|column| column.describes_process());
    let widths = replaced().fold(Pixels::ZERO, |sum, column| sum + column.width());
    let width = widths + COLUMN_GAP * replaced().count().saturating_sub(1) as f32;
    let tooltip = SharedString::from(text.clone());
    div()
        .id("reason")
        .flex_none()
        .w(width)
        .truncate()
        .text_color(condition_color(row, theme))
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .child(text)
}

fn needs_cell(cell: Div, row: &ServiceRow, theme: &Theme) -> Stateful<Div> {
    let names = row.dependencies.join(", ");
    let broken = row.broken_dependency.as_ref().filter(|_| row.process_id.is_some());
    let color = if broken.is_some() { theme.warning } else { theme.muted_foreground };
    let tooltip = match broken {
        Some(name) => SharedString::from(format!("{name} has a problem, and {} needs it", row.name)),
        None => SharedString::from(names.clone()),
    };
    cell.id("needs")
        // The column before it is aligned to the right.
        .pl(COLUMN_GAP)
        .gap(px(4.))
        .text_color(color)
        .children(broken.map(|_| small_icon(AppIcon::Warning, color).size(px(14.))))
        .child(div().min_w_0().truncate().child(names))
        .when(!tooltip.is_empty(), |cell| {
            cell.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        })
}
