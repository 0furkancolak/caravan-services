use std::sync::Arc;
use std::time::Duration;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use tempfile::TempDir;

use super::*;
use crate::config;
use crate::log_buffer::{LogBuffer, LogLine, MAX_LINES};
use crate::session::CONFIG_CHANGED;
use crate::supervisor::LogSource;

const CONFIG_NAME: &str = "services.toml";
const ONE_SERVICE: &str = "services.api = { command = \"x\" }";
const NARROW: u16 = 60;

/// The directory must live as long as the config file is needed.
struct Setup {
    directory: TempDir,
    session: Session,
    app: App,
}

fn setup(config_text: &str) -> Setup {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(CONFIG_NAME);
    std::fs::write(&path, config_text).unwrap();
    let session = Session::new(
        config::load(&path, config::Selection::default()).unwrap_or_else(|error| panic!("{error}")),
    );
    let app = App::new(&session);
    Setup { directory, session, app }
}

fn screen_text(session: &Session, app: &mut App) -> String {
    screen_text_at_width(90, session, app)
}

fn screen_text_at_width(width: u16, session: &Session, app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, 8)).unwrap();
    terminal.draw(|frame| view::draw(frame, session, app)).unwrap();
    terminal.backend().to_string()
}

fn line(text: impl Into<Arc<str>>) -> LogLine {
    LogLine { at: Instant::now(), service: Arc::from("test"), source: LogSource::Service, text: text.into() }
}

struct ViewedLog {
    buffer: LogBuffer,
    view: LogView,
}

impl ViewedLog {
    fn texts(&self) -> Vec<&str> {
        self.view.visible(&self.buffer).map(|line| &*line.text).collect()
    }
}

fn log_with(count: usize, height: usize) -> ViewedLog {
    let mut log = ViewedLog { buffer: LogBuffer::default(), view: LogView::default() };
    log.view.set_height(height);
    for number in 0..count {
        log.buffer.push(line(number.to_string()));
    }
    log
}

#[test]
fn shows_states_and_the_log_of_the_selected_service() {
    let Setup { mut session, mut app, .. } =
        setup("services.api = { command = \"x\" }\nservices.db = { command = \"x\" }");
    session.push_for_test(ServiceId(0), LogSource::Service, "line of api");
    session.push_for_test(ServiceId(1), LogSource::Supervisor, "line of db");

    let first = screen_text(&session, &mut app);
    assert!(first.contains("waiting  api"), "{first}");
    assert!(first.contains("line of api") && !first.contains("line of db"), "{first}");

    app.apply(Action::SelectNext, &mut session, Instant::now());
    let second = screen_text(&session, &mut app);
    assert!(second.contains("-- line of db") && !second.contains("line of api"), "{second}");
}

#[test]
fn draws_on_a_tiny_terminal() {
    let Setup { session, mut app, .. } = setup(ONE_SERVICE);
    let mut terminal = Terminal::new(TestBackend::new(1, 1)).unwrap();
    terminal.draw(|frame| view::draw(frame, &session, &mut app)).unwrap();
}

#[test]
fn selection_stays_inside_the_list() {
    let Setup { mut session, mut app, .. } = setup(ONE_SERVICE);
    app.apply(Action::SelectPrevious, &mut session, Instant::now());
    app.apply(Action::SelectNext, &mut session, Instant::now());
    assert_eq!(app.selected, ServiceId(0));
}

#[test]
fn control_c_quits_but_plain_c_does_nothing() {
    let key = |modifiers| KeyEvent::new(KeyCode::Char('c'), modifiers);
    assert_eq!(action_for(key(KeyModifiers::CONTROL)), Some(Action::Quit));
    assert_eq!(action_for(key(KeyModifiers::NONE)), None);
}

#[test]
fn log_drops_the_oldest_lines() {
    let log = log_with(MAX_LINES + 5, MAX_LINES * 2);
    let kept = log.texts();
    assert_eq!(kept.len(), MAX_LINES);
    assert_eq!(kept[0], "5");
}

#[test]
fn scrolled_log_stays_in_place_when_lines_arrive() {
    let mut log = log_with(10, 3);
    assert_eq!(log.texts(), ["7", "8", "9"]);
    log.view.scroll_up(&log.buffer);
    assert_eq!(log.texts(), ["4", "5", "6"]);
    log.buffer.push(line("10"));
    assert_eq!(log.texts(), ["4", "5", "6"]);
    log.view.follow_end();
    assert_eq!(log.texts(), ["8", "9", "10"]);
}

#[test]
fn scrolling_stops_at_the_first_line() {
    let mut log = log_with(5, 3);
    log.view.scroll_up(&log.buffer);
    log.view.scroll_up(&log.buffer);
    assert_eq!(log.texts(), ["0", "1", "2"]);
    log.view.scroll_down(&log.buffer);
    assert_eq!(log.texts(), ["2", "3", "4"]);
}

#[test]
fn restart_warns_when_the_config_file_has_changed() {
    let Setup { directory, mut session, mut app } =
        setup("services.a-very-long-service-name-000001 = { command = \"x\" }");
    app.apply(Action::Restart, &mut session, Instant::now());
    assert!(!screen_text(&session, &mut app).contains(CONFIG_CHANGED[0]));

    std::fs::write(directory.path().join(CONFIG_NAME), "# edited").unwrap();
    app.apply(Action::Restart, &mut session, Instant::now());
    let screen = screen_text_at_width(NARROW, &session, &mut app);
    for text in CONFIG_CHANGED {
        assert!(screen.contains(text), "{screen}");
    }
}

#[test]
fn a_narrow_screen_keeps_the_keys_and_whole_names() {
    let Setup { session, mut app, .. } = setup("services.background-worker = { command = \"x\" }");
    let screen = screen_text_at_width(NARROW, &session, &mut app);
    assert!(screen.contains("q quit") && screen.contains("End scroll"), "{screen}");
    assert!(screen.contains("waiting  background-worker│"), "{screen}");
}

#[test]
fn a_name_that_does_not_fit_ends_with_an_ellipsis() {
    let Setup { mut session, mut app, .. } =
        setup("services.a-very-long-service-name-000001 = { command = \"x\" }");
    let screen = screen_text_at_width(NARROW, &session, &mut app);
    assert!(screen.contains("waiting  a-very-long-servic…│"), "{screen}");

    session.stop_or_kill(Instant::now());
    let screen = screen_text_at_width(NARROW, &session, &mut app);
    assert!(screen.contains("q again to kill now"), "{screen}");
}

#[test]
fn horizontal_scrolling_stops_at_the_longest_line() {
    let Setup { mut session, mut app, .. } = setup(ONE_SERVICE);
    session.push_for_test(
        ServiceId(0),
        LogSource::Service,
        &format!("start{}finish", "-".repeat(NARROW.into())),
    );
    screen_text_at_width(NARROW, &session, &mut app);
    for _ in 0..20 {
        app.apply(Action::ScrollRight, &mut session, Instant::now());
    }
    let scrolled = screen_text_at_width(NARROW, &session, &mut app);
    assert!(scrolled.contains("finish│") && scrolled.contains("(scrolled)"), "{scrolled}");

    app.apply(Action::FollowEnd, &mut session, Instant::now());
    let reset = screen_text_at_width(NARROW, &session, &mut app);
    assert!(reset.contains("start") && !reset.contains("(scrolled)"), "{reset}");
}

#[test]
fn short_lines_do_not_scroll_sideways() {
    let Setup { mut session, mut app, .. } = setup(ONE_SERVICE);
    session.push_for_test(ServiceId(0), LogSource::Service, "short");
    app.apply(Action::ScrollRight, &mut session, Instant::now());
    let screen = screen_text_at_width(NARROW, &session, &mut app);
    assert!(screen.contains("short") && !screen.contains("(scrolled)"), "{screen}");
}

#[test]
fn a_scrolled_log_follows_the_oldest_lines_when_its_own_are_dropped() {
    let mut log = log_with(MAX_LINES, 3);
    log.view.scroll_up(&log.buffer);
    for number in 0..MAX_LINES {
        log.buffer.push(line(format!("new {number}")));
    }
    assert_eq!(log.texts(), ["new 0", "new 1", "new 2"]);
}

#[test]
fn the_combined_log_names_the_services() {
    let Setup { mut session, mut app, .. } =
        setup("services.api = { command = \"x\" }\nservices.db = { command = \"x\" }");
    session.push_for_test(ServiceId(0), LogSource::Service, "one");
    session.push_for_test(ServiceId(1), LogSource::Supervisor, "two");
    app.apply(Action::ShowAll, &mut session, Instant::now());
    let screen = screen_text(&session, &mut app);
    for text in ["all services", "api | one", "db | -- two"] {
        assert!(screen.contains(text), "{screen}");
    }
}

#[test]
fn stop_and_start_share_a_key() {
    // The service runs in this directory, so it must exist until the end of the test.
    let Setup { directory: _directory, mut session, mut app } =
        setup("services.api = { command = \"sleep 600\" }");
    session.tick(Instant::now());
    app.apply(Action::StopOrStart, &mut session, Instant::now());
    wait_for_label(&mut session, "stopped");
    app.apply(Action::StopOrStart, &mut session, Instant::now());
    wait_for_label(&mut session, "running");
    session.shut_down_and_wait();
}

fn wait_for_label(session: &mut Session, label: &str) {
    let give_up_at = Instant::now() + Duration::from_secs(20);
    while session.services()[0].state().label() != label {
        assert!(Instant::now() < give_up_at, "never {label}");
        std::thread::sleep(Duration::from_millis(10));
        session.tick(Instant::now());
    }
}

#[test]
fn a_broken_reload_is_explained_until_the_next_key() {
    let Setup { directory, mut session, mut app } = setup(ONE_SERVICE);
    std::fs::write(directory.path().join(CONFIG_NAME), "services.api = { }").unwrap();
    app.apply(Action::Reload, &mut session, Instant::now());
    let screen = screen_text_at_width(NARROW, &session, &mut app);
    assert!(screen.contains("config not reloaded") && screen.contains("command is missing"), "{screen}");
    app.apply(Action::SelectNext, &mut session, Instant::now());
    assert!(screen_text_at_width(NARROW, &session, &mut app).contains("q quit"));
}

#[test]
fn the_selection_moves_on_when_a_reload_removes_the_service() {
    let Setup { directory, mut session, mut app } = setup(ONE_SERVICE);
    std::fs::write(directory.path().join(CONFIG_NAME), "services.web = { command = \"x\" }").unwrap();
    app.apply(Action::Reload, &mut session, Instant::now());
    app.keep_selection_valid(&session);
    assert_eq!(session.service(app.selected).map(Service::name), Some("web"));
}

#[test]
fn the_history_has_only_what_happened_to_the_services() {
    let Setup { mut session, mut app, .. } = setup(ONE_SERVICE);
    session.push_for_test(ServiceId(0), LogSource::Service, "own output");
    session.push_for_test(ServiceId(0), LogSource::Supervisor, "ready on port 80");
    app.apply(Action::ShowHistory, &mut session, Instant::now());
    let screen = screen_text(&session, &mut app);
    assert!(screen.contains(" history ") && screen.contains("0s ago"), "{screen}");
    assert!(screen.contains("-- ready on port 80") && !screen.contains("own output"), "{screen}");
    app.apply(Action::ShowHistory, &mut session, Instant::now());
    assert!(screen_text(&session, &mut app).contains("own output"));
}

#[test]
fn a_service_without_a_page_explains_what_is_missing() {
    let Setup { mut session, mut app, .. } = setup(ONE_SERVICE);
    app.apply(Action::OpenInBrowser, &mut session, Instant::now());
    assert!(screen_text(&session, &mut app).contains("has no page to open"));
}
