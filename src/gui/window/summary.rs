//! What all services together do and use, and where everything comes from.

use gpui::{Div, FontWeight, Hsla, ParentElement, SharedString, Styled, div, prelude::FluentBuilder, px};
use gpui_component::Theme;

use super::parts::{STATUS_HEIGHT, caption};
use super::{Layout, MainWindow};
use crate::gui::model::{cpu_text, memory_text};
use crate::gui::theme::{SMALL_SIZE, TITLE_SIZE, panel};

const NOTHING: &str = "Nothing";
const MEASURING: &str = "CPU and memory are measured every 2 s";

impl MainWindow {
    pub(super) fn render_summary(&self, layout: Layout, theme: &Theme) -> Div {
        let model = &self.model;
        let usage = model.total_usage();
        let broken: Vec<&str> =
            model.rows.iter().filter(|row| row.is_broken()).map(|row| row.name.as_str()).collect();
        let restarts: u32 = model.rows.iter().map(|row| row.restart_count).sum();
        let running = format!("{} of {}", model.running_count(), model.rows.len());
        let names = if broken.is_empty() { NOTHING.to_string() } else { broken.join(", ") };
        let color = if broken.is_empty() { theme.foreground } else { theme.danger };
        let attention = figure("Needs attention", names, color, theme);
        let plain = |name, value: String| figure(name, value, theme.foreground, theme);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(32.))
            .px(px(12.))
            .py(px(12.))
            .border_b_1()
            .border_color(theme.border)
            .bg(panel(theme))
            .child(plain("Running", running))
            .child(attention.flex_1().min_w_0())
            .child(plain("CPU", cpu_text(usage.cpu_percent)))
            .child(plain("Memory", memory_text(usage.memory_bytes)))
            .when(layout == Layout::Wide, |bar| bar.child(plain("Restarts", restarts.to_string())))
    }

    pub(super) fn render_status_bar(&self, layout: Layout, theme: &Theme) -> Div {
        let path = div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis_start()
            .font_family(theme.mono_font_family.clone())
            .child(self.project.config_path.clone());
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .h(STATUS_HEIGHT)
            .px(px(12.))
            .border_t_1()
            .border_color(theme.border)
            .text_size(SMALL_SIZE)
            .text_color(theme.muted_foreground)
            .child(path)
            .when(layout == Layout::Wide, |bar| bar.child(div().flex_none().child(MEASURING)))
    }
}

fn figure(name: &'static str, value: impl Into<SharedString>, color: Hsla, theme: &Theme) -> Div {
    let value = div().truncate().text_color(color).child(value.into());
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(caption(name, theme))
        .child(value.text_size(TITLE_SIZE).font_weight(FontWeight::SEMIBOLD))
}
