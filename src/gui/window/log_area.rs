//! The area below the list: which log is open, and tools for its lines.

use gpui::{
    ClickEvent, Context, CursorStyle, Div, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Stateful, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
    px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::kbd::Kbd;
use gpui_component::{ActiveTheme, Disableable, Sizable};

use super::parts::{BAR_HEIGHT, Choice, STATUS_HEIGHT, choice, icon_button, labeled_button, small_icon};
use super::{Copy, Find, JumpToError, KEY_CONTEXT, Layout, LogArea, MainWindow, ToggleLog};
use crate::gui::icons::AppIcon;
use crate::gui::model::LogScope;
use crate::gui::theme::{SMALL_SIZE, panel};

const HANDLE_HEIGHT: Pixels = px(7.);
const MIN_HEIGHT: Pixels = px(120.);
/// The list keeps at least this much, together with the numbers above it.
const MIN_LIST_HEIGHT: Pixels = px(200.);
const FIRST_SHARE: f32 = 0.4;
const FILTER_WIDTH: Pixels = px(232.);

/// The height that the user has chosen, or else a share of the window.
pub fn height(chosen: Option<Pixels>, window: &Window) -> Pixels {
    let window_height = window.viewport_size().height;
    // A window may have become smaller since the user chose the height.
    let most = window_height - BAR_HEIGHT - STATUS_HEIGHT - MIN_LIST_HEIGHT;
    chosen.unwrap_or(window_height * FIRST_SHARE).min(most).max(MIN_HEIGHT)
}

impl MainWindow {
    pub(super) fn render_log_area(
        &self,
        layout: Layout,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_open = self.log_area != LogArea::Closed;
        let height = if is_open { height(self.log_height, window) } else { BAR_HEIGHT };
        let theme = cx.theme();
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .h(height)
            .border_t_1()
            .border_color(theme.border)
            .bg(panel(theme))
            .child(self.render_log_bar(layout, window, cx))
            .when(is_open, |area| {
                area.when(layout == Layout::Narrow, |area| {
                    let tools = self.render_log_tools(layout, window, cx);
                    area.child(div().flex_none().px(px(8.)).pb(px(4.)).child(tools))
                })
                .child(self.render_log(cx))
                .child(self.render_handle(cx))
            })
    }

    /// Lies over the border, which would be too thin to catch.
    fn render_handle(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("log-handle")
            .absolute()
            .top(-HANDLE_HEIGHT / 2.)
            .left_0()
            .right_0()
            .h(HANDLE_HEIGHT)
            .cursor(CursorStyle::ResizeUpDown)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if event.click_count > 1 {
                        this.toggle_log(cx);
                    } else {
                        this.log_area = LogArea::Resizing;
                    }
                }),
            )
    }

    fn render_log_bar(&self, layout: Layout, window: &Window, cx: &mut Context<Self>) -> Div {
        let is_open = self.log_area != LogArea::Closed;
        let selected = self.model.selected().and_then(|id| self.model.row(id));
        let selected = selected.map(|row| {
            let name = format!("Log of {}", row.name);
            self.render_scope("log-selected", LogScope::Selected, name, cx)
                .min_w_0()
                .flex_shrink_1()
                .truncate()
        });
        let (icon, tooltip) =
            if is_open { (AppIcon::Collapse, "Hide the log") } else { (AppIcon::Expand, "Show the log") };
        let toggle = icon_button("toggle-log", icon)
            .tooltip_with_action(tooltip, &ToggleLog, Some(KEY_CONTEXT))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_log(cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .h(BAR_HEIGHT)
            .pl(px(4.))
            .pr(px(8.))
            .children(selected)
            .child(self.render_scope("log-all", LogScope::All, "All services".into(), cx))
            .child(self.render_scope("log-events", LogScope::Events, "Events".into(), cx))
            .child(div().flex_1())
            .when(layout == Layout::Wide && is_open, |bar| {
                bar.child(self.render_log_tools(layout, window, cx))
            })
            .child(toggle)
    }

    fn render_scope(
        &self,
        id: &'static str,
        scope: LogScope,
        name: String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let state = if self.model.scope() == scope { Choice::Chosen } else { Choice::Other };
        choice(id, name.into(), state, cx.theme()).on_click(cx.listener(
            move |this, _: &ClickEvent, window, cx| {
                this.focus.focus(window, cx);
                if this.log_area == LogArea::Closed {
                    this.toggle_log(cx);
                }
                this.show_log(cx, |model| model.show(scope));
            },
        ))
    }

    fn render_log_tools(&self, layout: Layout, window: &Window, cx: &mut Context<Self>) -> Div {
        let context = Some(KEY_CONTEXT);
        let errors = match self.model.error_count {
            1 => "1 error".to_string(),
            count => format!("{count} errors"),
        };
        let danger = cx.theme().danger;
        let jump = labeled_button("errors", AppIcon::Warning, errors)
            .text_color(danger)
            .tooltip_with_action("Go to the previous line with an error", &JumpToError, context)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.jump_to_error(cx)));
        let copy = icon_button("copy", AppIcon::Copy)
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
        let filter = div().child(self.render_filter(window, cx));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .children(follow)
            .when(self.model.error_count > 0, |tools| tools.child(jump))
            .child(copy)
            .child(match layout {
                Layout::Wide => filter.w(FILTER_WIDTH),
                Layout::Narrow => filter.flex_1().min_w_0(),
            })
    }

    fn render_filter(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let input = Input::new(&self.search)
            .small()
            .h(px(28.))
            .bg(panel(theme))
            .aria_label("Filter the log")
            .prefix(small_icon(AppIcon::Search, theme.muted_foreground));
        if let Some(problem) = self.model.filter_problem() {
            return input.suffix(div().text_size(SMALL_SIZE).text_color(theme.danger).child(problem));
        }
        if self.model.is_searching() {
            let clear =
                Button::new("clear").icon(AppIcon::Close).xsmall().ghost().tooltip("Clear the filter");
            input.suffix(clear.on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.clear_search(window, cx);
            })))
        } else {
            let keys = Kbd::binding_for_action(&Find, Some(KEY_CONTEXT), window);
            let keys = keys.map(|keys| keys.appearance(false));
            input.suffix(div().text_size(SMALL_SIZE).text_color(theme.muted_foreground).children(keys))
        }
    }
}
