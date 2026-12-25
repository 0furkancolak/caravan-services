//! The window as a whole: its state, its keys and the arrangement of its parts.

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, ClickEvent, ClipboardItem, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, KeyBinding, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Render,
    ScrollHandle, ScrollStrategy, Styled, Subscription, Task, UniformListScrollHandle, Window, actions, div,
    prelude::FluentBuilder, px,
};
use gpui_component::ActiveTheme;
use gpui_component::input::{InputEvent, InputState};

use super::SharedSession;
use super::chooser::{Chooser, Confirmed};
use super::model::Model;
use super::theme::{self, BODY_SIZE, ThemeChoice};
use crate::cli::RunOptions;
use crate::session::{LogChoice, Session};
use crate::supervisor::ServiceId;

mod drawer;
mod header;
mod log;
mod map;
mod node;
mod parts;

pub use parts::labeled_button;

actions!(
    caravan_services,
    [
        Quit,
        CloseWindow,
        SelectPrevious,
        SelectNext,
        SelectDependency,
        SelectDependent,
        KeepTab,
        NextTab,
        CloseTab,
        RestartSelected,
        RestartWithDependents,
        StopOrStartSelected,
        OpenPage,
        Reload,
        Find,
        JumpToError,
        Copy,
        ToggleDrawer,
        GrowDrawer,
        ShrinkDrawer,
        Leave
    ]
);

const REFRESH_INTERVAL: Duration = Duration::from_millis(100);
const KEY_CONTEXT: &str = "Services";
/// Below this width the map runs from top to bottom with smaller nodes.
const WIDE_LAYOUT_WIDTH: Pixels = px(760.);
const DRAWER_STEP: Pixels = px(40.);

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DrawerState {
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
    /// The node under the mouse shows its buttons.
    hovered: Option<ServiceId>,
    map_scroll: ScrollHandle,
    /// The next frame scrolls the map to the selected service.
    must_reveal_selection: bool,
    drawer: DrawerState,
    drawer_height: Pixels,
    tabs_scroll: ScrollHandle,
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
        KeyBinding::new("left", SelectDependency, context),
        KeyBinding::new("right", SelectDependent, context),
        KeyBinding::new("enter", KeepTab, context),
        KeyBinding::new("ctrl-tab", NextTab, context),
        KeyBinding::new(shortcut!("shift-w"), CloseTab, context),
        KeyBinding::new(shortcut!("r"), RestartSelected, context),
        KeyBinding::new(shortcut!("d"), RestartWithDependents, context),
        KeyBinding::new(shortcut!("s"), StopOrStartSelected, context),
        KeyBinding::new(shortcut!("o"), OpenPage, context),
        KeyBinding::new(shortcut!("shift-r"), Reload, context),
        KeyBinding::new(shortcut!("f"), Find, context),
        KeyBinding::new(shortcut!("e"), JumpToError, context),
        KeyBinding::new(shortcut!("c"), Copy, context),
        KeyBinding::new(shortcut!("j"), ToggleDrawer, context),
        KeyBinding::new("alt-up", GrowDrawer, context),
        KeyBinding::new("alt-down", ShrinkDrawer, context),
        KeyBinding::new("escape", Leave, context),
    ]);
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
            // Another size can move the selected service out of sight.
            cx.observe_window_bounds(window, |this, _, _| this.must_reveal_selection = true),
            cx.observe_window_appearance(window, |this, window, cx| theme::apply(this.theme, window, cx)),
        ];
        let focus = cx.focus_handle();
        if chooser.is_none() {
            focus.focus(window, cx);
        }

        let closing_session = session.clone();
        window.on_window_should_close(cx, move |_, _| {
            closing_session.request_stop();
            // The window stays until every service has stopped; a second attempt kills them.
            false
        });
        Self {
            session,
            chooser,
            model: Model::new(),
            theme: ThemeChoice::System,
            search,
            focus,
            hovered: None,
            map_scroll: ScrollHandle::new(),
            must_reveal_selection: false,
            drawer: DrawerState::Open,
            drawer_height: drawer::first_height(window),
            tabs_scroll: ScrollHandle::new(),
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
        self.tabs_scroll.scroll_to_item(self.model.tabs.active_position());
        cx.notify();
    }

    fn move_selection(&mut self, cx: &mut Context<Self>, choose: impl FnOnce(&mut Model)) {
        self.must_reveal_selection = true;
        self.show_log(cx, choose);
    }

    fn close_active_tab(&mut self, cx: &mut Context<Self>) {
        if let LogChoice::Service(id) = self.model.choice() {
            self.show_log(cx, |model| model.close_tab(id));
        }
    }

    fn keep_selected_tab(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.model.selected() {
            self.show_log(cx, |model| model.select(LogChoice::Service(id)));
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

    fn change_theme(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.theme = self.theme.next();
        theme::apply(self.theme, window, cx);
    }

    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drawer = DrawerState::Open;
        self.search.update(cx, |search, cx| search.focus(window, cx));
        cx.notify();
    }

    fn toggle_drawer(&mut self, cx: &mut Context<Self>) {
        self.drawer = match self.drawer {
            DrawerState::Closed => DrawerState::Open,
            DrawerState::Open | DrawerState::Resizing => DrawerState::Closed,
        };
        self.must_reveal_selection = true;
        cx.notify();
    }

    fn resize_drawer(&mut self, height: Pixels, window: &Window, cx: &mut Context<Self>) {
        self.drawer_height = drawer::fitting_height(height, window);
        cx.notify();
    }

    fn drag_drawer(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.drawer != DrawerState::Resizing {
            return;
        }
        // The button may have been released outside of the window.
        if event.pressed_button != Some(MouseButton::Left) {
            self.drawer = DrawerState::Open;
            return;
        }
        self.resize_drawer(window.viewport_size().height - event.position.y, window, cx);
    }

    fn release_drawer(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.drawer == DrawerState::Resizing {
            self.drawer = DrawerState::Open;
            self.must_reveal_selection = true;
            cx.notify();
        }
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = Layout::of(window);
        if self.model.is_filling(Instant::now()) {
            window.request_animation_frame();
        }
        let root = div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_mouse_move(cx.listener(Self::drag_drawer))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release_drawer))
            .when(self.drawer == DrawerState::Resizing, |root| root.cursor_row_resize())
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .text_size(BODY_SIZE)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &CloseWindow, _, _| this.session.request_stop()))
            .child(map::render_dunes(cx.theme()));
        if let Some(chooser) = &self.chooser {
            return root.child(chooser.clone());
        }
        handle_keys(root, cx)
            .child(self.render_header(layout, cx))
            .child(self.render_map(layout, window, cx))
            .children(self.render_messages(layout, cx))
            .child(self.render_drawer(layout, window, cx))
    }
}

fn handle_keys(root: gpui::Div, cx: &mut Context<MainWindow>) -> gpui::Div {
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
    .on_action(cx.listener(|this, _: &KeepTab, _, cx| this.keep_selected_tab(cx)))
    .on_action(cx.listener(|this, _: &NextTab, _, cx| this.move_selection(cx, Model::show_next_tab)))
    .on_action(cx.listener(|this, _: &CloseTab, _, cx| this.close_active_tab(cx)))
    .on_action(cx.listener(|this, _: &RestartSelected, _, cx| this.change_selected(cx, Session::restart)))
    .on_action(cx.listener(|this, _: &RestartWithDependents, _, cx| {
        this.change_selected(cx, Session::restart_with_dependents);
    }))
    .on_action(cx.listener(|this, _: &StopOrStartSelected, _, cx| this.change_selected(cx, Session::toggle)))
    .on_action(cx.listener(|this, _: &OpenPage, _, cx| {
        this.change_selected(cx, |session, id, _| session.open_in_browser(id));
    }))
    .on_action(cx.listener(|this, _: &Reload, _, cx| this.change(cx, Session::reload)))
    .on_action(cx.listener(|this, _: &Find, window, cx| this.find(window, cx)))
    .on_action(cx.listener(|this, _: &JumpToError, _, cx| this.jump_to_error(cx)))
    .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
    .on_action(cx.listener(|this, _: &ToggleDrawer, _, cx| this.toggle_drawer(cx)))
    .on_action(cx.listener(|this, _: &GrowDrawer, window, cx| {
        this.resize_drawer(this.drawer_height + DRAWER_STEP, window, cx);
    }))
    .on_action(cx.listener(|this, _: &ShrinkDrawer, window, cx| {
        this.resize_drawer(this.drawer_height - DRAWER_STEP, window, cx);
    }))
    .on_action(cx.listener(|this, _: &Leave, window, cx| this.clear_search(window, cx)))
}
