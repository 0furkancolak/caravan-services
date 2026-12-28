//! The window as a whole: its state, its keys and the arrangement of its parts.

use std::path::Path;
use std::time::{Duration, Instant};

use gpui::{
    AppContext, ClipboardItem, Context, Div, Entity, FocusHandle, InteractiveElement, IntoElement,
    MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Render, ScrollHandle, ScrollStrategy,
    SharedString, Styled, Subscription, Task, UniformListScrollHandle, Window, actions, div,
    prelude::FluentBuilder, px,
};
use gpui_component::ActiveTheme;
use gpui_component::input::{InputEvent, InputState};

use super::SharedSession;
use super::chooser::{Chooser, Confirmed};
use super::model::Model;
use super::theme::{self, BODY_SIZE, ThemeChoice};
use super::update_bar::{self, UpdateBar};
use crate::cli::RunOptions;
use crate::session::Session;
use crate::supervisor::ServiceId;
use details::Details;
use parts::STATUS_HEIGHT;

mod details;
mod list;
mod log;
mod log_area;
mod messages;
mod parts;
mod summary;
mod toolbar;

pub use parts::{caption, labeled_button, small_icon, title};
pub use toolbar::title_bar;

actions!(
    caravan_services,
    [
        Quit,
        CloseWindow,
        ChooseFile,
        SelectPrevious,
        SelectNext,
        SelectDependency,
        SelectDependent,
        NextLog,
        RestartSelected,
        RestartWithDependents,
        StopOrStartSelected,
        StartAll,
        StopAll,
        OpenPage,
        ReloadConfig,
        Find,
        JumpToError,
        Copy,
        ToggleLog,
        GrowLog,
        ShrinkLog,
        ToggleDetails,
        ChangeTheme,
        Leave
    ]
);

const REFRESH_INTERVAL: Duration = Duration::from_millis(100);
pub const KEY_CONTEXT: &str = "Services";
/// Below this width the details take the place of the list, and the list has fewer columns.
const WIDE_LAYOUT_WIDTH: Pixels = px(1000.);
const LOG_STEP: Pixels = px(40.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    Wide,
    Narrow,
}

impl Layout {
    fn of(window: &Window) -> Self {
        if window.viewport_size().width >= WIDE_LAYOUT_WIDTH { Self::Wide } else { Self::Narrow }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogArea {
    Open,
    /// The mouse holds its upper edge.
    Resizing,
    Closed,
}

pub struct MainWindow {
    session: SharedSession,
    /// Shown instead of everything else until a config file is confirmed.
    chooser: Option<Entity<Chooser>>,
    model: Model,
    theme: ThemeChoice,
    search: Entity<InputState>,
    focus: FocusHandle,
    project: Project,
    list_scroll: ScrollHandle,
    details: Details,
    log_area: LogArea,
    /// Chosen by the user.
    log_height: Option<Pixels>,
    log_scroll: UniformListScrollHandle,
    /// Where the log was at the last refresh.
    log_offset: Pixels,
    updates: Entity<UpdateBar>,
    _refresh: Task<()>,
    _subscriptions: [Subscription; 2],
}

/// Where the services come from.
#[derive(Default)]
struct Project {
    /// The folder of the settings file.
    name: SharedString,
    /// As the user has written it.
    config_path: SharedString,
}

impl Project {
    fn of(session: &Session) -> Self {
        let path = session.config_path();
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let folder = absolute.parent().and_then(Path::file_name).unwrap_or_default();
        Self {
            name: folder.to_string_lossy().into_owned().into(),
            config_path: path.display().to_string().into(),
        }
    }
}

impl MainWindow {
    pub fn new(
        session: SharedSession,
        chooser_options: Option<RunOptions>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        theme::apply(ThemeChoice::System, window, cx);
        let chooser = chooser_options.map(|options| Self::open_chooser(options, window, cx));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Filter: text or /pattern/"));
        let subscriptions = [
            cx.subscribe(&search, Self::search_changed),
            cx.observe_window_appearance(window, |this, window, cx| theme::apply(this.theme, window, cx)),
        ];
        let focus = cx.focus_handle();
        if chooser.is_none() {
            focus.focus(window, cx);
        }
        let updates = cx.new(|cx| UpdateBar::new(update_look(cx), focus.clone(), cx));

        let closing_session = session.clone();
        window.on_window_should_close(cx, move |_, _| {
            closing_session.request_stop();
            // The window stays until every service has stopped; a second attempt kills them.
            false
        });
        let project = Project::of(&session.lock());
        Self {
            session,
            chooser,
            model: Model::new(),
            theme: ThemeChoice::System,
            search,
            focus,
            project,
            list_scroll: ScrollHandle::new(),
            details: Details::Automatic,
            log_area: LogArea::Open,
            log_height: None,
            log_scroll: UniformListScrollHandle::new(),
            log_offset: Pixels::ZERO,
            updates,
            _refresh: cx.spawn(async move |this, cx| {
                while this.update(cx, |this, cx| this.refresh(cx)).is_ok() {
                    cx.background_executor().timer(REFRESH_INTERVAL).await;
                }
            }),
            _subscriptions: subscriptions,
        }
    }

    fn open_chooser(options: RunOptions, window: &mut Window, cx: &mut Context<Self>) -> Entity<Chooser> {
        let chooser = cx.new(|cx| Chooser::new(options, window, cx));
        cx.subscribe_in(&chooser, window, Self::start_chosen).detach();
        chooser
    }

    fn start_chosen(
        &mut self,
        _: &Entity<Chooser>,
        confirmed: &Confirmed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(chosen) = confirmed.take() else { return };
        {
            let mut session = self.session.lock();
            // The window may have been closed at the same moment.
            if session.is_shutting_down() {
                return;
            }
            *session = chosen;
            self.project = Project::of(&session);
        }
        self.chooser = None;
        self.focus.focus(window, cx);
        cx.notify();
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
        if self.is_log_at_end() && self.model.marked_lines().is_none() {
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
        if let Some(id) = self.model.selected() {
            self.change(cx, |session, now| action(session, id, now));
        }
    }

    fn show_log(&mut self, cx: &mut Context<Self>, choose: impl FnOnce(&mut Model)) {
        choose(&mut self.model);
        self.model.refresh(&self.session.lock(), Instant::now());
        self.log_scroll.scroll_to_bottom();
        cx.notify();
    }

    fn move_selection(&mut self, cx: &mut Context<Self>, choose: impl FnOnce(&mut Model)) {
        self.show_log(cx, choose);
        if let Some(position) = self.model.selected_position() {
            self.list_scroll.scroll_to_item(position);
        }
    }

    fn jump_to_error(&mut self, cx: &mut Context<Self>) {
        if let Some(position) = self.model.jump_to_error() {
            self.log_scroll.scroll_to_item_strict(position, ScrollStrategy::Center);
            cx.notify();
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.model.text_to_copy() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn search_changed(&mut self, search: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            let query = search.read(cx).value();
            self.show_log(cx, |model| model.search(&query));
        }
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| search.set_value("", window, cx));
        self.show_log(cx, |model| {
            model.clear_mark();
            model.search("");
        });
        self.focus.focus(window, cx);
    }

    fn change_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.theme = self.theme.next();
        theme::apply(self.theme, window, cx);
    }

    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.log_area = LogArea::Open;
        self.search.update(cx, |search, cx| search.focus(window, cx));
        cx.notify();
    }

    fn toggle_details(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.details = self.details.toggled(Layout::of(window));
        // The button that has the focus may disappear with the details.
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn toggle_log(&mut self, cx: &mut Context<Self>) {
        self.log_area = match self.log_area {
            LogArea::Closed => LogArea::Open,
            LogArea::Open | LogArea::Resizing => LogArea::Closed,
        };
        cx.notify();
    }

    fn resize_log(&mut self, height: Pixels, window: &Window, cx: &mut Context<Self>) {
        self.log_height = Some(log_area::height(Some(height), window));
        cx.notify();
    }

    fn drag_log_edge(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.log_area != LogArea::Resizing {
            return;
        }
        // The button may have been released outside of the window.
        if event.pressed_button != Some(MouseButton::Left) {
            self.log_area = LogArea::Open;
            return;
        }
        self.resize_log(window.viewport_size().height - STATUS_HEIGHT - event.position.y, window, cx);
    }

    fn release_log_edge(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.log_area == LogArea::Resizing {
            self.log_area = LogArea::Open;
            cx.notify();
        }
    }

    fn render_services(&self, layout: Layout, window: &Window, cx: &mut Context<Self>) -> Div {
        let details = self.details.is_open(layout).then(|| self.render_details(layout, cx)).flatten();
        let content = div().flex().flex_1().min_h_0();
        if layout == Layout::Narrow && details.is_some() {
            return content.children(details);
        }
        let services = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(self.render_summary(layout, cx.theme()))
            .child(self.render_list(layout, cx))
            .child(self.render_log_area(layout, window, cx));
        content.child(services).children(details)
    }
}

/// The colours for the bar about updates.
fn update_look(cx: &gpui::App) -> update_bar::Look {
    let theme = cx.theme();
    update_bar::Look {
        background: theme.background,
        border: theme.border,
        text: theme.foreground,
        accent: theme.primary,
        accent_text: theme.primary_foreground,
        hover: theme.muted,
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = Layout::of(window);
        let look = update_look(cx);
        self.updates.update(cx, |bar, _| bar.set_look(look));
        let root = div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_mouse_move(cx.listener(Self::drag_log_edge))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_log_edge))
            .when(self.log_area == LogArea::Resizing, |root| root.cursor_row_resize())
            .flex()
            .flex_col()
            .size_full()
            .text_size(BODY_SIZE)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &CloseWindow, _, _| this.session.request_stop()));
        if let Some(chooser) = &self.chooser {
            let chooser = div().flex_1().min_h_0().child(chooser.clone());
            return root.child(chooser).child(self.updates.clone());
        }
        handle_keys(root, cx)
            .child(self.render_toolbar(layout, window, cx))
            .children(self.render_messages(cx))
            .child(self.render_services(layout, window, cx))
            .child(self.updates.clone())
            .child(self.render_status_bar(layout, cx.theme()))
    }
}

fn handle_keys(root: Div, cx: &mut Context<MainWindow>) -> Div {
    root.on_action(cx.listener(|this, _: &SelectPrevious, _, cx| {
        this.move_selection(cx, Model::select_previous);
    }))
    .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.move_selection(cx, Model::select_next)))
    .on_action(cx.listener(|this, _: &SelectDependency, _, cx| {
        this.move_selection(cx, Model::select_dependency);
    }))
    .on_action(cx.listener(|this, _: &SelectDependent, _, cx| {
        this.move_selection(cx, Model::select_dependent);
    }))
    .on_action(cx.listener(|this, _: &NextLog, _, cx| this.show_log(cx, Model::show_next_log)))
    .on_action(cx.listener(|this, _: &RestartSelected, _, cx| this.change_selected(cx, Session::restart)))
    .on_action(cx.listener(|this, _: &RestartWithDependents, _, cx| {
        this.change_selected(cx, Session::restart_with_dependents);
    }))
    .on_action(cx.listener(|this, _: &StopOrStartSelected, _, cx| this.change_selected(cx, Session::toggle)))
    .on_action(cx.listener(|this, _: &StartAll, _, cx| this.change(cx, Session::start_all)))
    .on_action(cx.listener(|this, _: &StopAll, _, cx| this.change(cx, |session, _| session.stop_all())))
    .on_action(cx.listener(|this, _: &OpenPage, _, cx| {
        this.change_selected(cx, |session, id, _| session.open_in_browser(id));
    }))
    .on_action(cx.listener(|this, _: &ReloadConfig, _, cx| this.change(cx, Session::reload)))
    .on_action(cx.listener(|this, _: &Find, window, cx| this.find(window, cx)))
    .on_action(cx.listener(|this, _: &JumpToError, _, cx| this.jump_to_error(cx)))
    .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
    .on_action(cx.listener(|this, _: &ToggleLog, _, cx| this.toggle_log(cx)))
    .on_action(cx.listener(|this, _: &GrowLog, window, cx| {
        this.resize_log(log_area::height(this.log_height, window) + LOG_STEP, window, cx);
    }))
    .on_action(cx.listener(|this, _: &ShrinkLog, window, cx| {
        this.resize_log(log_area::height(this.log_height, window) - LOG_STEP, window, cx);
    }))
    .on_action(cx.listener(|this, _: &ToggleDetails, window, cx| this.toggle_details(window, cx)))
    .on_action(cx.listener(|this, _: &ChangeTheme, window, cx| this.change_theme(window, cx)))
    .on_action(cx.listener(|this, _: &Leave, window, cx| this.clear_search(window, cx)))
}
