//! The window as a whole: its state, its keys and the arrangement of its parts.

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, ClickEvent, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyBinding,
    ParentElement, Pixels, Render, ScrollHandle, Styled, Subscription, Task, UniformListScrollHandle, Window,
    actions, div, prelude::FluentBuilder, px,
};
use gpui_component::ActiveTheme;
use gpui_component::input::{InputEvent, InputState};

use super::SharedSession;
use super::model::Model;
use super::theme::{self, BODY_SIZE, ThemeChoice};
use crate::session::{LogChoice, Session};
use crate::supervisor::ServiceId;

mod detail;
mod log;
mod parts;
mod service_list;
mod toolbar;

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
/// Below this width the services become a strip above the log, and buttons lose their labels.
const WIDE_LAYOUT_WIDTH: Pixels = px(760.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    Wide,
    Narrow,
}

impl Layout {
    fn of(window: &Window) -> Self {
        if window.viewport_size().width >= WIDE_LAYOUT_WIDTH { Self::Wide } else { Self::Narrow }
    }

    fn gap(self) -> Pixels {
        match self {
            Self::Wide => px(16.),
            Self::Narrow => px(12.),
        }
    }
}

pub struct MainWindow {
    session: SharedSession,
    model: Model,
    theme: ThemeChoice,
    search: Entity<InputState>,
    focus: FocusHandle,
    services_scroll: ScrollHandle,
    log_scroll: UniformListScrollHandle,
    /// Where the log was at the last refresh.
    log_offset: Pixels,
    _refresh: Task<()>,
    _subscriptions: [Subscription; 3],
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
        theme::apply(ThemeChoice::System, window, cx);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search output"));
        let subscriptions = [
            cx.subscribe(&search, Self::search_changed),
            // Another width can move the selected service out of sight.
            cx.observe_window_bounds(window, |this, _, _| {
                this.services_scroll.scroll_to_item(this.model.selected_position());
            }),
            cx.observe_window_appearance(window, |this, window, cx| theme::apply(this.theme, window, cx)),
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
            theme: ThemeChoice::System,
            search,
            focus,
            services_scroll: ScrollHandle::new(),
            log_scroll: UniformListScrollHandle::new(),
            log_offset: Pixels::ZERO,
            _refresh: cx.spawn(async move |this, cx| {
                while this.update(cx, |this, cx| this.refresh(cx)).is_ok() {
                    cx.background_executor().timer(REFRESH_INTERVAL).await;
                }
            }),
            _subscriptions: subscriptions,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let was_following = self.model.is_following();
        self.follow_unless_scrolled();
        let (has_changed, is_finished) = {
            let session = self.session.lock();
            (self.model.refresh(&session, Instant::now()), session.is_finished())
        };
        if is_finished {
            cx.quit();
        }
        let is_behind = self.model.is_following() && !self.is_log_at_end();
        if is_behind || (has_changed && self.model.is_following()) {
            self.log_scroll.scroll_to_bottom();
        }
        if has_changed || is_behind || was_following != self.model.is_following() {
            cx.notify();
        }
    }

    /// The end also moves away when the log gets less room. Only a scroll by the user, which
    /// changes the offset, stops following.
    fn follow_unless_scrolled(&mut self) {
        let offset = self.log_scroll.0.borrow().base_handle.offset().y;
        if self.is_log_at_end() {
            self.model.set_following(true);
        } else if offset != self.log_offset {
            self.model.set_following(false);
        }
        self.log_offset = offset;
    }

    fn is_log_at_end(&self) -> bool {
        self.log_scroll.is_scrolled_to_end().unwrap_or(true)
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

    fn change_selected(
        &mut self,
        cx: &mut Context<Self>,
        action: impl FnOnce(&mut Session, ServiceId, Instant),
    ) {
        if let LogChoice::Service(id) = self.model.choice() {
            self.change(cx, |session, now| action(session, id, now));
        }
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

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.set_value("", window, cx));
        self.show_log(cx, |model| model.search(""));
        self.focus.focus(window, cx);
    }

    fn change_theme(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.theme = self.theme.next();
        theme::apply(self.theme, window, cx);
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = Layout::of(window);
        let content = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .p(layout.gap())
            .gap(layout.gap())
            .children(self.render_messages(cx))
            .child(self.render_detail(layout, cx))
            .child(self.render_log(layout, window, cx));
        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .when(layout == Layout::Narrow, |body| body.flex_col())
            .child(match layout {
                Layout::Wide => self.render_side_bar(cx),
                Layout::Narrow => self.render_strip(cx),
            })
            .child(content);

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
            .on_action(cx.listener(|this, _: &Leave, window, cx| this.clear_search(window, cx)))
            .on_action(cx.listener(|this, _: &CloseWindow, _, _| this.session.request_stop()))
            .flex()
            .flex_col()
            .size_full()
            .text_size(BODY_SIZE)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.render_toolbar(layout, cx))
            .child(body)
    }
}
