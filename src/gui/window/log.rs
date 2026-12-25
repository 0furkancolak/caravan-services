//! The lines of the open log.

use std::ops::Range;

use gpui::{
    AnyElement, ClickEvent, Context, Div, InteractiveElement, IntoElement, ListHorizontalSizingBehavior,
    ParentElement, Pixels, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, uniform_list,
};
use gpui_component::scroll::Scrollbar;
use gpui_component::{ActiveTheme, Theme};

use super::MainWindow;
use super::parts::{empty_state, labeled_button, small_icon};
use crate::gui::icons::AppIcon;
use crate::gui::log_filter::looks_like_error;
use crate::gui::theme::SMALL_SIZE;
use crate::log_buffer::LogLine;
use crate::session::{LogChoice, format_uptime};
use crate::supervisor::LogSource;

const LINE_HEIGHT: Pixels = px(20.);
const NAME_WIDTH: Pixels = px(112.);
const AGE_WIDTH: Pixels = px(88.);
const MARKER_WIDTH: Pixels = px(20.);

impl MainWindow {
    pub(super) fn render_log(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.model.lines.is_empty() {
            return self.render_empty_log(cx);
        }
        let render_range = cx.processor(|this, range: Range<usize>, _, cx| {
            let lines = this.model.lines.get(range.clone()).unwrap_or_default();
            let numbered = range.zip(lines);
            numbered.map(|(position, line)| this.render_line(position, line, cx)).collect::<Vec<_>>()
        });
        let list = uniform_list("log", self.model.lines.len(), render_range)
            .track_scroll(&self.log_scroll)
            .with_width_from_item(self.model.longest_line())
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
            .size_full()
            .pb(px(8.))
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(SMALL_SIZE);
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(list)
            .child(Scrollbar::new(&self.log_scroll))
            .into_any_element()
    }

    /// Lines of the program itself carry an icon, to tell them from the output of a service.
    fn render_line(&self, position: usize, line: &LogLine, cx: &mut Context<Self>) -> AnyElement {
        let choice = self.model.choice();
        let theme = cx.theme();
        let is_own_line = line.source == LogSource::Supervisor;
        let is_error = looks_like_error(&line.text);
        let is_marked = self.model.marked_lines().is_some_and(|marked| marked.contains(&position));
        let color = match (is_error, is_own_line && choice != LogChoice::History) {
            (true, _) => theme.danger,
            (false, true) => theme.muted_foreground,
            (false, false) => theme.foreground,
        };
        let age = (choice == LogChoice::History).then(|| {
            let age = format!("{} ago", format_uptime(line.at.elapsed()));
            div().flex_none().w(AGE_WIDTH).text_color(theme.muted_foreground).child(age)
        });
        let name = (!matches!(choice, LogChoice::Service(_))).then(|| {
            let name =
                div().flex_none().w(NAME_WIDTH).pr(px(8.)).truncate().text_color(theme.muted_foreground);
            name.child(line.service.to_string())
        });
        div()
            .id(position)
            .flex()
            .items_center()
            .h(LINE_HEIGHT)
            .min_w_full()
            .px(px(12.))
            .whitespace_nowrap()
            .when(is_marked, |row| row.bg(theme.selection))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.focus.focus(window, cx);
                if event.modifiers().shift {
                    this.model.extend_mark(position);
                } else {
                    this.model.mark_line(position);
                }
                cx.notify();
            }))
            .children(age)
            .children(name)
            .when(is_own_line && choice != LogChoice::History, |row| {
                let marker = small_icon(AppIcon::Information, theme.muted_foreground).size(px(12.));
                row.child(div().flex_none().w(MARKER_WIDTH).child(marker))
            })
            .child(div().text_color(color).child(line.text.to_string()))
            .into_any_element()
    }

    fn render_empty_log(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.model.is_searching() {
            let clear = labeled_button("clear-filter", AppIcon::Close, "Clear the filter")
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.clear_search(window, cx)));
            let text = "No line of this log matches the filter.";
            return framed(empty_state("No matches", text, cx.theme()).child(clear), cx.theme());
        }
        let service = match self.model.choice() {
            LogChoice::Service(id) => self.model.row(id),
            LogChoice::All | LogChoice::History => None,
        };
        let text = match service {
            Some(row) if !row.is_active => {
                "This service is not running. What it prints appears here after a start."
            }
            _ => "New lines appear here as soon as a service prints them.",
        };
        framed(empty_state("Nothing printed yet", text, cx.theme()), cx.theme())
    }
}

fn framed(state: Div, theme: &Theme) -> AnyElement {
    state.border_t_1().border_color(theme.border).into_any_element()
}
