use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use gpui_component::ActiveTheme;
use gpui_component::tooltip::Tooltip;

use super::MainWindow;
use super::parts::{small_icon, state_icon};
use crate::gui::icons::AppIcon;
use crate::gui::model::ServiceRow;
use crate::gui::theme::{SMALL_SIZE, surface, tone_color};
use crate::session::LogChoice;

const SIDE_BAR_WIDTH: Pixels = px(240.);
const ROW_HEIGHT: Pixels = px(52.);
const SINGLE_ROW_HEIGHT: Pixels = px(36.);
const STRIP_ITEM_MAX_WIDTH: Pixels = px(200.);
/// Longer names may be cut off, so they also get a tooltip.
const FULLY_VISIBLE_CHARACTERS: usize = 14;
const ALL_SERVICES: &str = "All services";

impl MainWindow {
    pub(super) fn render_side_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<AnyElement> =
            self.model.rows.iter().map(|row| self.render_side_bar_row(row, cx).into_any_element()).collect();
        let all = self.selectable(None, cx).h(SINGLE_ROW_HEIGHT).child(ALL_SERVICES);
        div()
            .id("side-bar")
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(4.))
            .w(SIDE_BAR_WIDTH)
            .h_full()
            .p(px(8.))
            .bg(surface(cx.theme()))
            .border_r_1()
            .border_color(cx.theme().border)
            .overflow_y_scroll()
            .track_scroll(&self.services_scroll)
            .child(all)
            .children(rows)
            .into_any_element()
    }

    fn render_side_bar_row(&self, row: &ServiceRow, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let secondary = theme.muted_foreground;
        let state_color = tone_color(row.tone, theme);
        let line = || div().flex().items_center().justify_between().gap(px(8.));
        let name = div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(row.name.clone());
        let uptime = row.uptime.clone().unwrap_or_default();
        let port = row.port.map(|port| format!(":{port}")).unwrap_or_default();
        let small = || div().flex_none().text_size(SMALL_SIZE).text_color(secondary);
        self.selectable(Some(row), cx).h(ROW_HEIGHT).child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(line().child(name).child(small().child(uptime)))
                .child(
                    line().child(small().text_color(state_color).child(row.state)).child(small().child(port)),
                ),
        )
    }

    /// The services side by side, for a window that is too narrow for the side bar.
    pub(super) fn render_strip(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut items = vec![self.selectable(None, cx).child(ALL_SERVICES)];
        items.extend(self.model.rows.iter().map(|row| {
            let state = div().flex_none().text_size(SMALL_SIZE).text_color(cx.theme().muted_foreground);
            self.selectable(Some(row), cx)
                .child(div().min_w_0().truncate().child(row.name.clone()))
                .child(state.child(row.state))
        }));
        let items =
            items.into_iter().map(|item| item.flex_none().h(SINGLE_ROW_HEIGHT).max_w(STRIP_ITEM_MAX_WIDTH));
        let list = div()
            .id("strip")
            .flex()
            .gap(px(4.))
            .overflow_x_scroll()
            .track_scroll(&self.services_scroll)
            .children(items);
        div()
            .flex_none()
            .w_full()
            .p(px(8.))
            .bg(surface(cx.theme()))
            .border_b_1()
            .border_color(cx.theme().border)
            .child(list)
            .into_any_element()
    }

    /// A row that selects one service, or all of them for `None`.
    fn selectable(&self, row: Option<&ServiceRow>, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let (selected, hovered) = (theme.list_active, theme.list_hover);
        let (id, choice) = match row {
            Some(row) => (format!("service-{}", row.id.0), LogChoice::Service(row.id)),
            None => ("all-services".to_string(), LogChoice::All),
        };
        let icon = match row {
            Some(row) => small_icon(state_icon(row), tone_color(row.tone, theme)),
            None => small_icon(AppIcon::AllServices, theme.muted_foreground),
        };
        let long_name = row.filter(|row| row.name.chars().count() > FULLY_VISIBLE_CHARACTERS);
        let long_name = long_name.map(|row| SharedString::from(row.name.clone()));
        let is_selected = self.model.choice() == choice;
        div()
            .id(SharedString::from(id))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .px(px(8.))
            .rounded(theme.radius)
            .cursor_pointer()
            .when(is_selected, |item| item.bg(selected))
            .when(!is_selected, |item| item.hover(|style| style.bg(hovered)))
            .when_some(long_name, |item, name| {
                item.tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
            })
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.focus.focus(window, cx);
                this.show_log(cx, |model| model.select(choice));
            }))
            .child(icon)
    }
}
