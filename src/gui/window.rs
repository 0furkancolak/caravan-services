use std::ops::Range;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Entity, FocusHandle, Hsla, InteractiveElement,
    IntoElement, KeyBinding, ListHorizontalSizingBehavior, ParentElement, Pixels, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Subscription, Task, UniformListScrollHandle, Window,
    actions, div, prelude::FluentBuilder, px, uniform_list,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::Scrollbar;
use gpui_component::{ActiveTheme, Disableable, Sizable, Theme};

use super::SharedSession;
use super::model::{Model, ServiceRow};
use crate::log_buffer::LogLine;
use crate::session::{LogChoice, Notice, NoticeKind, Session};
use crate::supervisor::{LogSource, ServiceId, Tone};

actions!(
    caravan_services,
    [
        Quit,
        CloseWindow,
        SelectPrevious,
        SelectNext,
        RestartSelected,
        StopOrStartSelected,
        Reload,
        Find,
        Leave
    ]
);

const REFRESH_INTERVAL: Duration = Duration::from_millis(100);
const KEY_CONTEXT: &str = "Services";
/// Below this width the list goes above the log instead of beside it.
const SIDE_BY_SIDE_WIDTH: Pixels = px(720.);
const LIST_WIDTH: Pixels = px(330.);
const STACKED_LIST_HEIGHT: Pixels = px(150.);
const LOG_LINE_HEIGHT: Pixels = px(20.);
const STATE_DOT_SIZE: Pixels = px(8.);

pub struct MainWindow {
    session: SharedSession,
    model: Model,
    search: Entity<InputState>,
    focus: FocusHandle,
    services_scroll: ScrollHandle,
    log_scroll: UniformListScrollHandle,
    _refresh: Task<()>,
    _subscriptions: [Subscription; 2],
}

pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, context),
        KeyBinding::new("down", SelectNext, context),
        KeyBinding::new(shortcut!("r"), RestartSelected, context),
        KeyBinding::new(shortcut!("s"), StopOrStartSelected, context),
        KeyBinding::new(shortcut!("shift-r"), Reload, context),
        KeyBinding::new(shortcut!("f"), Find, context),
        KeyBinding::new("escape", Leave, context),
    ]);
}

impl MainWindow {
    pub fn new(session: SharedSession, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Theme::sync_system_appearance(Some(window), cx);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search the log"));
        let subscriptions = [
            cx.subscribe(&search, Self::search_changed),
            cx.observe_window_appearance(window, |_, window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
            }),
        ];
        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let closing_session = session.clone();
        window.on_window_should_close(cx, move |_, _| {
            closing_session.request_stop();
            // The window stays until every service has stopped; a second attempt kills them.
            false
        });
        Self {
            session,
            model: Model::new(),
            search,
            focus,
            services_scroll: ScrollHandle::new(),
            log_scroll: UniformListScrollHandle::new(),
            _refresh: cx.spawn(async move |this, cx| {
                while this.update(cx, |this, cx| this.refresh(cx)).is_ok() {
                    cx.background_executor().timer(REFRESH_INTERVAL).await;
                }
            }),
            _subscriptions: subscriptions,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let is_at_end = self.log_scroll.is_scrolled_to_end().unwrap_or(true);
        let was_following = self.model.is_following();
        self.model.set_following(is_at_end);
        let (has_changed, is_finished) = {
            let session = self.session.lock();
            (self.model.refresh(&session, Instant::now()), session.is_finished())
        };
        if is_finished {
            cx.quit();
        }
        if has_changed && self.model.is_following() {
            self.log_scroll.scroll_to_bottom();
        }
        if has_changed || was_following != is_at_end {
            cx.notify();
        }
    }

    /// Shows the effect of an action at once instead of at the next refresh.
    fn change(&mut self, cx: &mut Context<Self>, action: impl FnOnce(&mut Session, Instant)) {
        let mut session = self.session.lock();
        let now = Instant::now();
        action(&mut session, now);
        self.model.refresh(&session, now);
        drop(session);
        cx.notify();
    }

    fn show_log(&mut self, cx: &mut Context<Self>, choose: impl FnOnce(&mut Model)) {
        choose(&mut self.model);
        self.model.refresh(&self.session.lock(), Instant::now());
        self.services_scroll.scroll_to_item(self.model.selected_position());
        self.log_scroll.scroll_to_bottom();
        cx.notify();
    }

    fn search_changed(&mut self, search: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            let query = search.read(cx).value();
            self.show_log(cx, |model| model.search(&query));
        }
    }

    fn leave_search(&mut self, _: &Leave, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.set_value("", window, cx));
        self.show_log(cx, |model| model.search(""));
        self.focus.focus(window, cx);
    }

    fn change_selected(
        &mut self,
        cx: &mut Context<Self>,
        action: impl FnOnce(&mut Session, ServiceId, Instant),
    ) {
        if let LogChoice::Service(id) = self.model.choice() {
            self.change(cx, |session, now| action(session, id, now));
        }
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let status = if self.model.is_stopping {
            "Stopping the services... Close again to kill them now.".to_string()
        } else {
            let running = self.model.rows.iter().filter(|row| row.tone == Tone::Good).count();
            format!("{running} of {} services running", self.model.rows.len())
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().min_w_0().truncate().child(status))
            .child(
                Button::new("reload")
                    .label("Reload config")
                    .small()
                    .outline()
                    .disabled(self.model.is_stopping)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.change(cx, Session::reload))),
            )
    }

    fn render_notice(&self, notice: &Notice, cx: &mut Context<Self>) -> impl IntoElement {
        let color = match notice.kind {
            NoticeKind::Information => cx.theme().blue,
            NoticeKind::Error => cx.theme().red,
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(color.opacity(0.12))
            .child(div().min_w_0().flex_1().child(SharedString::from(notice.text.clone())))
            .child(Button::new("dismiss").label("Dismiss").xsmall().ghost().on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| this.change(cx, |session, _| session.dismiss_notice()),
            )))
    }

    fn render_services(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<AnyElement> = self.model.rows.iter().map(|row| self.render_service(row, cx)).collect();
        div()
            .id("services")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.services_scroll)
            .child(
                self.selectable("all-services".into(), LogChoice::All, cx)
                    .child(div().flex_1().child("All services")),
            )
            .children(rows)
    }

    fn render_service(&self, row: &ServiceRow, cx: &mut Context<Self>) -> AnyElement {
        let id = row.id;
        let subtitle = if row.details.is_empty() {
            row.state.to_string()
        } else {
            format!("{} · {}", row.state, row.details)
        };
        let stop_label = if row.is_active { "Stop" } else { "Start" };
        let button = |name: &str, label: &'static str| {
            Button::new(SharedString::from(format!("{name}-{}", id.0)))
                .label(label)
                .accessibility_label(format!("{label} {}", row.name))
                .xsmall()
                .outline()
                .disabled(self.model.is_stopping)
        };
        self.selectable(format!("service-{}", id.0).into(), LogChoice::Service(id), cx)
            .child(div().flex_none().size(STATE_DOT_SIZE).rounded_full().bg(tone_color(row.tone, cx.theme())))
            .child(
                div().flex_1().min_w_0().child(div().truncate().child(row.name.clone())).child(
                    div().truncate().text_xs().text_color(cx.theme().muted_foreground).child(subtitle),
                ),
            )
            .child(button("toggle", stop_label).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.change(cx, |session, now| session.toggle(id, now));
            })))
            .child(button("restart", "Restart").on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.change(cx, |session, now| session.restart(id, now));
            })))
            .into_any_element()
    }

    fn selectable(
        &self,
        id: SharedString,
        choice: LogChoice,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let theme = cx.theme();
        let (selected, hovered) = (theme.list_active, theme.list_hover);
        div()
            .id(id)
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .cursor_pointer()
            .when(self.model.choice() == choice, |row| row.bg(selected))
            .when(self.model.choice() != choice, |row| row.hover(|style| style.bg(hovered)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.focus.focus(window, cx);
                this.show_log(cx, |model| model.select(choice));
            }))
    }

    fn render_log(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(self.render_log_header(cx))
            .child(self.render_log_lines(cx))
    }

    fn render_log_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.model.selected_service().map_or("All services".to_string(), |row| row.name.clone());
        div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .child(div().flex_1().min_w_0().truncate().child(title))
            .when(!self.model.is_following(), |header| {
                header.child(Button::new("follow").label("Newest lines").xsmall().primary().on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.show_log(cx, |model| model.set_following(true))
                    }),
                ))
            })
            .child(div().w(px(200.)).child(Input::new(&self.search).small().cleanable(true)))
    }

    fn render_log_lines(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.model.lines.is_empty() {
            let text =
                if self.model.is_searching() { "No line matches the search." } else { "No output yet." };
            let color = cx.theme().muted_foreground;
            return div().px_3().py_2().text_color(color).child(text).into_any_element();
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
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(cx.theme().mono_font_size);
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(list)
            .child(Scrollbar::new(&self.log_scroll))
            .into_any_element()
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_side_by_side = window.viewport_size().width >= SIDE_BY_SIDE_WIDTH;
        let border = cx.theme().border;
        let services = div().flex_none().border_color(border).child(self.render_services(cx));
        let services = if is_side_by_side {
            services.w(LIST_WIDTH).h_full().border_r_1()
        } else {
            services.h(STACKED_LIST_HEIGHT).w_full().border_b_1()
        };
        let notice =
            self.model.notice.clone().map(|notice| self.render_notice(&notice, cx).into_any_element());
        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .when(!is_side_by_side, |body| body.flex_col())
            .child(services)
            .child(div().flex_1().min_w_0().min_h_0().child(self.render_log(cx)));

        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|this, _: &SelectPrevious, _, cx| this.show_log(cx, Model::select_previous)),
            )
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.show_log(cx, Model::select_next)))
            .on_action(
                cx.listener(|this, _: &RestartSelected, _, cx| this.change_selected(cx, Session::restart)),
            )
            .on_action(
                cx.listener(|this, _: &StopOrStartSelected, _, cx| this.change_selected(cx, Session::toggle)),
            )
            .on_action(cx.listener(|this, _: &Reload, _, cx| this.change(cx, Session::reload)))
            .on_action(cx.listener(|this, _: &Find, window, cx| {
                this.search.update(cx, |search, cx| search.focus(window, cx));
            }))
            .on_action(cx.listener(Self::leave_search))
            .on_action(cx.listener(|this, _: &CloseWindow, _, _| this.session.request_stop()))
            .flex()
            .flex_col()
            .size_full()
            .text_sm()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_toolbar(cx))
            .children(notice)
            .child(body)
    }
}

fn render_line(line: &LogLine, shows_service: bool, theme: &Theme) -> AnyElement {
    let (marker, color) = match line.source {
        LogSource::Service => ("", theme.foreground),
        LogSource::Supervisor => ("-- ", theme.blue),
    };
    div()
        .flex()
        .h(LOG_LINE_HEIGHT)
        .px_3()
        .whitespace_nowrap()
        .when(shows_service, |row| {
            row.child(div().pr_2().text_color(theme.muted_foreground).child(line.service.to_string()))
        })
        .child(div().text_color(color).child(format!("{marker}{}", line.text)))
        .into_any_element()
}

fn tone_color(tone: Tone, theme: &Theme) -> Hsla {
    match tone {
        Tone::Good => theme.green,
        Tone::Busy => theme.yellow,
        Tone::Done => theme.blue,
        Tone::Bad => theme.red,
        Tone::Quiet => theme.muted_foreground,
    }
}
