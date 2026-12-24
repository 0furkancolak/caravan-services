use ratatui::Terminal;
use ratatui::backend::TestBackend;

use super::log_view::MAX_LINES;
use super::*;
use crate::config;
use crate::supervisor::LogSource;

fn supervisor_for(config_text: &str) -> Supervisor {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("services.toml");
    std::fs::write(&path, config_text).unwrap();
    Supervisor::new(config::load(&path).unwrap_or_else(|error| panic!("{error}")))
}

fn screen_text(supervisor: &Supervisor, app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(90, 8)).unwrap();
    terminal.draw(|frame| view::draw(frame, supervisor, app)).unwrap();
    terminal.backend().to_string()
}

fn texts(log: &LogView) -> Vec<&str> {
    log.visible().map(|line| line.text.as_str()).collect()
}

fn log_with(count: usize, height: usize) -> LogView {
    let mut log = LogView::default();
    log.set_height(height);
    for number in 0..count {
        log.push(LogSource::Service, number.to_string());
    }
    log
}

#[test]
fn shows_states_and_the_log_of_the_selected_service() {
    let mut supervisor =
        supervisor_for("services.api = { command = \"x\" }\nservices.db = { command = \"x\" }");
    let mut app = App::new(2);
    app.logs[0].push(LogSource::Service, "line of api".to_string());
    app.logs[1].push(LogSource::Supervisor, "line of db".to_string());

    let first = screen_text(&supervisor, &mut app);
    assert!(first.contains("waiting  api"), "{first}");
    assert!(first.contains("line of api") && !first.contains("line of db"), "{first}");

    app.apply(Action::SelectNext, &mut supervisor, Instant::now());
    let second = screen_text(&supervisor, &mut app);
    assert!(second.contains("-- line of db") && !second.contains("line of api"), "{second}");
}

#[test]
fn draws_on_a_tiny_terminal() {
    let supervisor = supervisor_for("services.api = { command = \"x\" }");
    let mut terminal = Terminal::new(TestBackend::new(1, 1)).unwrap();
    terminal.draw(|frame| view::draw(frame, &supervisor, &mut App::new(1))).unwrap();
}

#[test]
fn selection_stays_inside_the_list() {
    let mut supervisor = supervisor_for("services.api = { command = \"x\" }");
    let mut app = App::new(1);
    app.apply(Action::SelectPrevious, &mut supervisor, Instant::now());
    app.apply(Action::SelectNext, &mut supervisor, Instant::now());
    assert_eq!(app.selected, 0);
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
    let kept = texts(&log);
    assert_eq!(kept.len(), MAX_LINES);
    assert_eq!(kept[0], "5");
}

#[test]
fn scrolled_log_stays_in_place_when_lines_arrive() {
    let mut log = log_with(10, 3);
    assert_eq!(texts(&log), ["7", "8", "9"]);
    log.scroll_up();
    assert_eq!(texts(&log), ["4", "5", "6"]);
    log.push(LogSource::Service, "10".to_string());
    assert_eq!(texts(&log), ["4", "5", "6"]);
    log.follow_end();
    assert_eq!(texts(&log), ["8", "9", "10"]);
}

#[test]
fn scrolling_stops_at_the_first_line() {
    let mut log = log_with(5, 3);
    log.scroll_up();
    log.scroll_up();
    assert_eq!(texts(&log), ["0", "1", "2"]);
    log.scroll_down();
    assert_eq!(texts(&log), ["2", "3", "4"]);
}
