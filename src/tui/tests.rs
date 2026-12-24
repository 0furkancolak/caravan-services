use ratatui::Terminal;
use ratatui::backend::TestBackend;
use tempfile::TempDir;

use super::log_view::MAX_LINES;
use super::*;
use crate::config;

const CONFIG_NAME: &str = "services.toml";
const ONE_SERVICE: &str = "services.api = { command = \"x\" }";
const NARROW: u16 = 60;

/// The directory must live as long as the config file is needed.
struct Setup {
    directory: TempDir,
    supervisor: Supervisor,
    app: App,
}

fn setup(config_text: &str) -> Setup {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(CONFIG_NAME);
    std::fs::write(&path, config_text).unwrap();
    let config = config::load(&path).unwrap_or_else(|error| panic!("{error}"));
    let app = App::new(config.services.len(), config.source);
    Setup { directory, supervisor: Supervisor::new(config.services), app }
}

fn screen_text(supervisor: &Supervisor, app: &mut App) -> String {
    screen_text_at_width(90, supervisor, app)
}

fn screen_text_at_width(width: u16, supervisor: &Supervisor, app: &mut App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, 8)).unwrap();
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
    let Setup { mut supervisor, mut app, .. } =
        setup("services.api = { command = \"x\" }\nservices.db = { command = \"x\" }");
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
    let Setup { supervisor, mut app, .. } = setup(ONE_SERVICE);
    let mut terminal = Terminal::new(TestBackend::new(1, 1)).unwrap();
    terminal.draw(|frame| view::draw(frame, &supervisor, &mut app)).unwrap();
}

#[test]
fn selection_stays_inside_the_list() {
    let Setup { mut supervisor, mut app, .. } = setup(ONE_SERVICE);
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

#[test]
fn restart_warns_when_the_config_file_has_changed() {
    let Setup { directory, mut supervisor, mut app } =
        setup("services.a-very-long-service-name-000001 = { command = \"x\" }");
    app.apply(Action::Restart, &mut supervisor, Instant::now());
    assert!(!screen_text(&supervisor, &mut app).contains(CONFIG_CHANGED[0]));

    std::fs::write(directory.path().join(CONFIG_NAME), "# edited").unwrap();
    app.apply(Action::Restart, &mut supervisor, Instant::now());
    let screen = screen_text_at_width(NARROW, &supervisor, &mut app);
    for text in CONFIG_CHANGED {
        assert!(screen.contains(text), "{screen}");
    }
}

#[test]
fn a_narrow_screen_keeps_the_keys_and_whole_names() {
    let Setup { supervisor, mut app, .. } = setup("services.background-worker = { command = \"x\" }");
    let screen = screen_text_at_width(NARROW, &supervisor, &mut app);
    assert!(screen.contains("q quit") && screen.contains("End scroll"), "{screen}");
    assert!(screen.contains("waiting  background-worker│"), "{screen}");
}

#[test]
fn a_name_that_does_not_fit_ends_with_an_ellipsis() {
    let Setup { mut supervisor, mut app, .. } =
        setup("services.a-very-long-service-name-000001 = { command = \"x\" }");
    let screen = screen_text_at_width(NARROW, &supervisor, &mut app);
    assert!(screen.contains("waiting  a-very-long-servic…│"), "{screen}");

    supervisor.begin_shutdown();
    let screen = screen_text_at_width(NARROW, &supervisor, &mut app);
    assert!(screen.contains("q again to kill now"), "{screen}");
}

#[test]
fn horizontal_scrolling_stops_at_the_longest_line() {
    let Setup { mut supervisor, mut app, .. } = setup(ONE_SERVICE);
    app.logs[0].push(LogSource::Service, format!("start{}finish", "-".repeat(NARROW.into())));
    screen_text_at_width(NARROW, &supervisor, &mut app);
    for _ in 0..20 {
        app.apply(Action::ScrollRight, &mut supervisor, Instant::now());
    }
    let scrolled = screen_text_at_width(NARROW, &supervisor, &mut app);
    assert!(scrolled.contains("finish│") && scrolled.contains("(scrolled)"), "{scrolled}");

    app.apply(Action::FollowEnd, &mut supervisor, Instant::now());
    let reset = screen_text_at_width(NARROW, &supervisor, &mut app);
    assert!(reset.contains("start") && !reset.contains("(scrolled)"), "{reset}");
}

#[test]
fn short_lines_do_not_scroll_sideways() {
    let Setup { mut supervisor, mut app, .. } = setup(ONE_SERVICE);
    app.logs[0].push(LogSource::Service, "short".to_string());
    app.apply(Action::ScrollRight, &mut supervisor, Instant::now());
    let screen = screen_text_at_width(NARROW, &supervisor, &mut app);
    assert!(screen.contains("short") && !screen.contains("(scrolled)"), "{screen}");
}
