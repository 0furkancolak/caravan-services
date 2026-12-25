//! The drawer at the bottom: one tab for each open log, and tools for the lines in it.

use gpui::{
    AnyElement, ClickEvent, Context, CursorStyle, Div, FontWeight, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, Pixels, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::kbd::Kbd;
use gpui_component::{ActiveTheme, Disableable, Sizable, Theme};

use super::header::HEADER_HEIGHT;
use super::parts::{icon_button, labeled_button, small_icon, state_icon};
use super::{CloseTab, Copy, DrawerState, Find, JumpToError, KEY_CONTEXT, Layout, MainWindow, ToggleDrawer};
use crate::gui::icons::AppIcon;
use crate::gui::model::ServiceRow;
use crate::gui::theme::{CONTROL_HEIGHT, SMALL_SIZE, surface, tone_color};
use crate::session::LogChoice;

const HANDLE_HEIGHT: Pixels = px(12.);
const TAB_ROW_HEIGHT: Pixels = px(36.);
pub const CLOSED_HEIGHT: Pixels = px(48.);
const MIN_HEIGHT: Pixels = px(160.);
/// The map keeps at least this much.
const MIN_MAP_HEIGHT: Pixels = px(120.);
const FIRST_SHARE: f32 = 0.42;

pub fn first_height(window: &Window) -> Pixels {
    window.viewport_size().height * FIRST_SHARE
}

/// A window may have become smaller since the user chose the height.
pub fn fitting_height(wanted: Pixels, window: &Window) -> Pixels {
    let most = window.viewport_size().height - HEADER_HEIGHT - MIN_MAP_HEIGHT;
    wanted.min(most).max(MIN_HEIGHT)
}

impl MainWindow {
    pub(super) fn render_drawer(
        &self,
        layout: Layout,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_open = self.drawer != DrawerState::Closed;
        let height = if is_open { fitting_height(self.drawer_height, window) } else { CLOSED_HEIGHT };
        let theme = cx.theme();
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .h(height)
            .overflow_hidden()
            .rounded_t(px(16.))
            .border_t_1()
            .border_color(theme.border)
            .bg(surface(theme))
            .child(self.render_handle(cx))
            .child(self.render_tab_row(layout, window, cx))
            .when(is_open, |drawer| {
                drawer
                    .when(layout == Layout::Narrow, |drawer| {
                        let tools = self.render_tools(layout, window, cx);
                        drawer.child(div().flex_none().px(px(12.)).py(px(4.)).child(tools))
                    })
                    .children(self.render_facts(cx))
                    .child(self.render_log(layout, cx))
            })
    }

    fn render_handle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let grip = div().w(px(40.)).h(px(4.)).rounded_full().bg(cx.theme().border);
        div()
            .id("drawer-handle")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(HANDLE_HEIGHT)
            .cursor(CursorStyle::ResizeUpDown)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if event.click_count > 1 {
                        this.toggle_drawer(cx);
                    } else {
                        this.drawer = DrawerState::Resizing;
                    }
                }),
            )
            .child(grip)
    }

    fn render_tab_row(&self, layout: Layout, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_open = self.drawer != DrawerState::Closed;
        let mut tabs = vec![
            self.render_tab(LogChoice::All, "All output".into(), AppIcon::Output, cx),
            self.render_tab(LogChoice::History, "History".into(), AppIcon::History, cx),
        ];
        let services = self.model.tabs.services().filter_map(|id| self.model.row(id));
        tabs.extend(services.map(|row| self.render_service_tab(row, cx)));
        let strip = div()
            .id("tabs")
            .flex()
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .overflow_x_scroll()
            .track_scroll(&self.tabs_scroll)
            .children(tabs);
        let (icon, tooltip) = if is_open {
            (AppIcon::Collapse, "Close the drawer")
        } else {
            (AppIcon::Expand, "Open the drawer")
        };
        let toggle = icon_button("toggle-drawer", icon)
            .ghost()
            .tooltip_with_action(tooltip, &ToggleDrawer, Some(KEY_CONTEXT))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_drawer(cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(TAB_ROW_HEIGHT)
            .px(px(12.))
            .pb(px(4.))
            .child(strip)
            .when(layout == Layout::Wide && is_open, |row| row.child(self.render_tools(layout, window, cx)))
            .child(toggle)
    }

    fn render_tab(
        &self,
        choice: LogChoice,
        name: SharedString,
        icon: AppIcon,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = cx.theme();
        let color = match choice {
            LogChoice::Service(id) => {
                self.model.row(id).map_or(theme.muted_foreground, |row| tone_color(row.tone, theme))
            }
            LogChoice::All | LogChoice::History => theme.muted_foreground,
        };
        let is_active = self.model.choice() == choice;
        let hovered = theme.list_hover;
        div()
            .id(name.clone())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .h(CONTROL_HEIGHT)
            .px(px(10.))
            .max_w(px(200.))
            .rounded_full()
            .cursor_pointer()
            .when(is_active, |tab| tab.bg(theme.list_active).font_weight(FontWeight::MEDIUM))
            .when(!is_active, |tab| tab.hover(|style| style.bg(hovered)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.focus.focus(window, cx);
                if this.drawer == DrawerState::Closed {
                    this.toggle_drawer(cx);
                }
                this.show_log(cx, |model| model.select(choice));
            }))
            .child(small_icon(icon, color))
            .child(div().min_w_0().truncate().child(name))
    }

    /// The name of a passing tab is slanted.
    fn render_service_tab(&self, row: &ServiceRow, cx: &mut Context<Self>) -> Stateful<Div> {
        let id = row.id;
        let close = Button::new("close").icon(AppIcon::Close).xsmall().ghost().tooltip_with_action(
            "Close this tab",
            &CloseTab,
            Some(KEY_CONTEXT),
        );
        let close = close.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            this.show_log(cx, |model| model.close_tab(id));
        }));
        self.render_tab(LogChoice::Service(id), row.name.clone().into(), state_icon(row), cx)
            .when(self.model.tabs.is_preview(id), |tab| tab.italic())
            .pr(px(4.))
            .child(close)
    }

    fn render_tools(&self, layout: Layout, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let context = Some(KEY_CONTEXT);
        let errors = self.model.error_count;
        let error_icon = small_icon(AppIcon::Errors, cx.theme().danger);
        let jump = Button::new("errors")
            .icon(error_icon)
            .label(errors.to_string())
            .h(CONTROL_HEIGHT)
            .ghost()
            .tooltip_with_action("Jump to the previous line with an error", &JumpToError, context)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.jump_to_error(cx)));
        let copy = icon_button("copy", AppIcon::Copy)
            .ghost()
            .disabled(self.model.lines.is_empty())
            .tooltip_with_action("Copy the marked lines, or all that are shown", &Copy, context)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.copy(cx)));
        let follow = (!self.model.is_following()).then(|| {
            labeled_button("follow", AppIcon::NewestLines, "Newest").on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.show_log(cx, |model| {
                        model.clear_mark();
                        model.set_following(true);
                    });
                },
            ))
        });
        let search = div().child(self.render_search(window, cx));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .children(follow)
            .when(errors > 0, |tools| tools.child(jump))
            .child(copy)
            .child(match layout {
                Layout::Wide => search.w(px(240.)),
                Layout::Narrow => search.flex_1().min_w_0(),
            })
    }

    fn render_search(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let input = Input::new(&self.search)
            .h(CONTROL_HEIGHT)
            .prefix(small_icon(AppIcon::Search, cx.theme().muted_foreground));
        if let Some(problem) = self.model.filter_problem() {
            return input.suffix(div().text_size(SMALL_SIZE).text_color(cx.theme().danger).child(problem));
        }
        if self.model.is_searching() {
            let clear =
                Button::new("clear").icon(AppIcon::Close).xsmall().ghost().tooltip("Clear the filter");
            input.suffix(clear.on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.clear_search(window, cx);
            })))
        } else {
            input.suffix(div().children(Kbd::binding_for_action(&Find, Some(KEY_CONTEXT), window)))
        }
    }

    /// What is known about the service of the active tab.
    fn render_facts(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let LogChoice::Service(id) = self.model.choice() else { return None };
        Some(facts(self.model.row(id)?, cx.theme()).into_any_element())
    }
}

/// Facts that a service does not have are left out.
fn facts(row: &ServiceRow, theme: &Theme) -> Div {
    let facts = [
        ("process", row.process_id.map(|id| id.to_string())),
        ("port", row.port.map(|port| port.to_string())),
        ("up", row.uptime.clone()),
        ("restarts", (row.restart_count > 0).then(|| row.restart_count.to_string())),
        ("needs", (!row.dependencies.is_empty()).then(|| row.dependencies.join(", "))),
    ];
    let facts = facts.into_iter().filter_map(|(label, value)| {
        let label = div().flex_none().text_color(theme.muted_foreground).child(label);
        Some(div().flex().min_w_0().gap(px(4.)).child(label).child(div().min_w_0().truncate().child(value?)))
    });
    let state = div().text_color(tone_color(row.tone, theme)).child(row.state);
    let problem = row.problem.clone().map(|text| div().text_color(theme.danger).child(text));
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .gap_x(px(16.))
        .px(px(16.))
        .pb(px(4.))
        .text_size(SMALL_SIZE)
        .child(state)
        .children(problem)
        .children(facts)
}
