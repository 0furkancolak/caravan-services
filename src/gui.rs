//! The window. The services run on a worker thread, so a slow frame never delays them
//! and a busy service never freezes the window.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Instant;

use gpui::{
    App, AppContext, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};
use gpui_component::Root;

use crate::cli::RunOptions;
use crate::config::Config;
use crate::session::Session;
use crate::signals::Signals;
use crate::supervisor::TICK_INTERVAL;
use window::{CloseWindow, MainWindow, Quit};

/// Cmd on macOS, Ctrl elsewhere.
macro_rules! shortcut {
    ($key:literal) => {
        if cfg!(target_os = "macos") { concat!("cmd-", $key) } else { concat!("ctrl-", $key) }
    };
}

mod chooser;
mod icons;
mod log_filter;
mod map;
mod model;
mod sparkline;
mod tabs;
mod theme;
mod window;

const APP_NAME: &str = "caravan-services";
const WINDOW_WIDTH: f32 = 1200.;
const WINDOW_HEIGHT: f32 = 760.;
const MIN_WIDTH: f32 = 480.;
const MIN_HEIGHT: f32 = 400.;
/// Without a display server GPUI would run on with a window that nobody can see.
const NO_DISPLAY: &str = "headless";
const MISSING_DISPLAY: &str = "there is no display to open a window on";

/// What the window shows when it opens.
pub enum FirstView {
    Map(Box<Session>),
    /// Asks for the config file. Nothing runs until the user has confirmed it.
    Chooser(RunOptions),
}

type Problem = Arc<Mutex<Option<String>>>;

#[derive(Clone)]
struct SharedSession(Arc<Mutex<Session>>);

impl SharedSession {
    /// A panic elsewhere must not keep the services from being stopped.
    fn lock(&self) -> MutexGuard<'_, Session> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn request_stop(&self) {
        self.lock().stop_or_kill(Instant::now());
    }
}

/// Stops the services on every way out of `run`, also when GPUI panics.
struct StopOnDrop(SharedSession);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.lock().shut_down_and_wait();
    }
}

/// Returns the failures of the services once the window is closed.
pub fn run(first_view: FirstView, signals: Signals) -> Result<Vec<String>, String> {
    let (session, chooser_options) = match first_view {
        FirstView::Map(session) => (*session, None),
        FirstView::Chooser(options) => (Session::new(Config::empty()), Some(options)),
    };
    let session = SharedSession(Arc::new(Mutex::new(session)));
    let stop_on_drop = StopOnDrop(session.clone());
    let problem = Arc::new(Mutex::new(None));

    let (app_session, app_problem) = (session.clone(), Arc::clone(&problem));
    gpui_platform::application().run(move |cx| {
        if cx.compositor_name() == NO_DISPLAY {
            // GPUI forgets a `quit` from before its event loop runs, a task waits for the loop.
            cx.spawn(async move |cx| {
                cx.update(|cx| stop_with(cx, &app_problem, MISSING_DISPLAY.to_string()))
            })
            .detach();
            return;
        }
        prepare(cx, &app_session);
        open_window(cx, app_session, chooser_options, signals, app_problem);
    });

    drop(stop_on_drop);
    if let Some(problem) = problem.lock().unwrap_or_else(PoisonError::into_inner).take() {
        return Err(problem);
    }
    let failures = session.lock().failures();
    Ok(failures)
}

fn prepare(cx: &mut App, session: &SharedSession) {
    gpui_component::init(cx);
    window::bind_keys(cx);
    cx.bind_keys([
        KeyBinding::new(shortcut!("q"), Quit, None),
        KeyBinding::new(shortcut!("w"), CloseWindow, None),
    ]);
    cx.set_menus(vec![Menu::new(APP_NAME).items([MenuItem::action("Quit", Quit)])]);

    let quit_session = session.clone();
    cx.on_action(move |_: &Quit, _| quit_session.request_stop());

    // On macOS the program ends inside `run`, for example at logout, so nothing after it is certain.
    let last_session = session.clone();
    cx.on_app_quit(move |_| {
        last_session.lock().shut_down_and_wait();
        async {}
    })
    .detach();
}

fn open_window(
    cx: &mut App,
    session: SharedSession,
    chooser_options: Option<RunOptions>,
    signals: Signals,
    problem: Problem,
) {
    let bounds = Bounds::centered(None, size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(MIN_WIDTH), px(MIN_HEIGHT))),
        titlebar: Some(TitlebarOptions { title: Some(APP_NAME.into()), ..Default::default() }),
        app_id: Some(APP_NAME.to_string()),
        ..Default::default()
    };
    let window_session = session.clone();
    let opening = cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| MainWindow::new(window_session, chooser_options, window, cx));
        cx.new(|cx| Root::new(view, window, cx))
    });
    cx.spawn(async move |cx| {
        let started = match opening.await {
            Ok(_) => start_worker(session, signals).map_err(|error| error.to_string()),
            Err(error) => Err(format!("the window could not be opened: {error}")),
        };
        if let Err(text) = started {
            cx.update(|cx| stop_with(cx, &problem, text));
        }
    })
    .detach();
}

fn stop_with(cx: &mut App, problem: &Problem, text: String) {
    *problem.lock().unwrap_or_else(PoisonError::into_inner) = Some(text);
    cx.quit();
}

/// Runs the services until they have all stopped. The window notices that and closes.
fn start_worker(session: SharedSession, signals: Signals) -> std::io::Result<()> {
    thread::Builder::new().name("services".to_string()).spawn(move || {
        while !session.lock().is_finished() {
            if signals.take_stop() {
                session.request_stop();
            }
            if signals.take_reload() {
                session.lock().reload(Instant::now());
            }
            session.lock().tick(Instant::now());
            thread::sleep(TICK_INTERVAL);
        }
    })?;
    Ok(())
}
