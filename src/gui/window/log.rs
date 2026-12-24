use std::ops::Range;

use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, IntoElement, ListHorizontalSizingBehavior, ParentElement,
    Pixels, Styled, Window, div, prelude::FluentBuilder, px, uniform_list,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::kbd::Kbd;
use gpui_component::scroll::Scrollbar;
use gpui_component::{ActiveTheme, Disableable, Sizable, Theme};

use super::parts::{card, empty_state, labeled_button, small_icon};
use super::{Find, KEY_CONTEXT, Layout, MainWindow};
use crate::gui::icons::AppIcon;
use crate::gui::theme::{CONTROL_HEIGHT, SECTION_SIZE, SMALL_SIZE};
use crate::log_buffer::LogLine;
use crate::session::{LogChoice, Session};
use crate::supervisor::LogSource;

const LINE_HEIGHT: Pixels = px(20.);
const NAME_WIDTH: Pixels = px(96.);
const MARKER_WIDTH: Pixels = px(20.);

impl MainWindow {
    pub(super) fn render_log(
        &self,
        layout: Layout,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        card(cx.theme())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(self.render_log_header(layout, window, cx))
            .child(self.render_log_body(layout, cx))
    }

    fn render_log_header(&self, layout: Layout, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let count = self.model.lines.len();
        let noun = if self.model.is_searching() { "matching lines" } else { "lines" };
        let search_width = if layout == Layout::Wide { px(260.) } else { px(200.) };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .px(px(16.))
            .py(px(8.))
            .border_b_1()
            .border_color(theme.border)
            .child(div().text_size(SECTION_SIZE).font_weight(FontWeight::SEMIBOLD).child("Output"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(SMALL_SIZE)
                    .text_color(theme.muted_foreground)
                    .child(format!("{count} {noun}")),
            )
            .when(!self.model.is_following(), |header| {
                let follow = cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.show_log(cx, |model| model.set_following(true));
                });
                header.child(labeled_button("follow", AppIcon::NewestLines, "Newest").on_click(follow))
            })
            .child(div().w(search_width).child(self.render_search(window, cx)))
    }

    fn render_search(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let input = Input::new(&self.search)
            .h(CONTROL_HEIGHT)
            .prefix(small_icon(AppIcon::Search, cx.theme().muted_foreground));
        if self.model.is_searching() {
            let clear =
                Button::new("clear").icon(AppIcon::Close).xsmall().ghost().tooltip("Clear the search");
            input.suffix(clear.on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.clear_search(window, cx);
            })))
        } else {
            input.suffix(div().children(Kbd::binding_for_action(&Find, Some(KEY_CONTEXT), window)))
        }
    }

    fn render_log_body(&self, layout: Layout, cx: &mut Context<Self>) -> AnyElement {
        if self.model.lines.is_empty() {
            return self.render_empty_log(layout, cx);
        }
        let render_range = cx.processor(|this, range: Range<usize>, _, cx| {
            let shows_all = this.model.choice() == LogChoice::All;
            let lines = this.model.lines.get(range).unwrap_or_default();
            lines.iter().map(|line| render_line(line, shows_all, cx.theme())).collect::<Vec<_>>()
        });
        let list = uniform_list("log", self.model.lines.len(), render_range)
            .track_scroll(&self.log_scroll)
            .with_width_from_item(self.model.longest_line())
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
            .size_full()
            .py(px(8.))
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(SMALL_SIZE);
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(list)
            .child(Scrollbar::new(&self.log_scroll))
            .into_any_element()
    }

    fn render_empty_log(&self, layout: Layout, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        if self.model.is_searching() {
            let clear = labeled_button("clear-search", AppIcon::Close, "Clear search")
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.clear_search(window, cx)));
            let text = "No line of this output contains the search text.";
            return empty_state(layout, AppIcon::Search, "No matches", text.into(), theme)
                .child(clear)
                .into_any_element();
        }
        let stopped = self.model.selected_service().filter(|row| !row.is_active);
        let text = match stopped {
            Some(_) => "This service is not running. Its output appears here after a start.",
            None => "New lines appear here as soon as a service writes them.",
        };
        empty_state(layout, AppIcon::Output, "No output yet", text.into(), theme)
            .when(stopped.is_some(), |state| {
                state.child(
                    labeled_button("start-empty", AppIcon::Start, "Start")
                        .primary()
                        .disabled(!self.model.takes_orders())
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.change_selected(cx, Session::start);
                        })),
                )
            })
            .into_any_element()
    }
}

/// Lines of the program itself carry an icon, to tell them from the output of a service.
fn render_line(line: &LogLine, shows_service: bool, theme: &Theme) -> AnyElement {
    let is_own_line = line.source == LogSource::Supervisor;
    let color = if is_own_line { theme.muted_foreground } else { theme.foreground };
    div()
        .flex()
        .items_center()
        .h(LINE_HEIGHT)
        .px(px(16.))
        .whitespace_nowrap()
        .when(shows_service, |row| {
            let name = div().flex_none().w(NAME_WIDTH).pr(px(8.)).truncate().text_color(theme.info);
            row.child(name.child(line.service.to_string()))
        })
        .when(is_own_line, |row| {
            let marker = small_icon(AppIcon::Information, theme.muted_foreground).size(px(12.));
            row.child(div().flex_none().w(MARKER_WIDTH).child(marker))
        })
        .child(div().text_color(color).child(line.text.to_string()))
        .into_any_element()
}
