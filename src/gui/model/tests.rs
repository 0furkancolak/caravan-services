use std::time::Duration;

use tempfile::TempDir;

use super::*;
use crate::config;
use crate::log_buffer::MAX_LINES;
use crate::supervisor::LogSource;

const CONFIG_NAME: &str = "services.toml";
const TWO_SERVICES: &str = r#"
    services.api = { command = "sleep 600" }
    services.db = { command = "x", ready_port = 5432 }
"#;
const API: ServiceId = ServiceId(0);
const DB: ServiceId = ServiceId(1);

/// The directory must live as long as the services run in it.
struct Setup {
    directory: TempDir,
    session: Session,
    model: Model,
}

fn setup() -> Setup {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(CONFIG_NAME);
    std::fs::write(&path, TWO_SERVICES).unwrap();
    let session = Session::new(
        config::load(&path, config::Selection::default()).unwrap_or_else(|error| panic!("{error}")),
    );
    let mut setup = Setup { directory, session, model: Model::new() };
    setup.model.refresh(&setup.session, Instant::now());
    setup
}

impl Setup {
    fn log(&mut self, id: ServiceId, text: &str) {
        self.session.push_for_test(id, LogSource::Service, text);
    }

    fn refresh(&mut self) -> bool {
        self.model.refresh(&self.session, Instant::now())
    }

    fn texts(&self) -> Vec<&str> {
        self.model.lines.iter().map(|line| &*line.text).collect()
    }
}

#[test]
fn rows_show_what_is_known_about_a_service() {
    let mut setup = setup();
    let [api, db] = &setup.model.rows[..] else { panic!("two rows expected") };
    assert_eq!((api.name.as_str(), api.state, api.icon), ("api", "waiting", StateIcon::Waiting));
    assert_eq!((api.port, api.uptime.as_deref(), api.process_id), (None, None, None));
    assert_eq!((db.name.as_str(), db.port, db.is_active), ("db", Some(5432), true));

    let started_at = Instant::now();
    setup.session.stop(DB, started_at);
    setup.session.tick(started_at);
    setup.model.refresh(&setup.session, started_at + Duration::from_secs(75));
    let [api, db] = &setup.model.rows[..] else { panic!("two rows expected") };
    assert_eq!((api.state, api.uptime.as_deref()), ("running", Some("1m 15s")));
    assert!(api.process_id.is_some());
    assert_eq!(api.restart_count, 0);
    assert_eq!((db.state, db.icon, db.is_active), ("stopped", StateIcon::Stopped, false));
    setup.session.shut_down_and_wait();
}

#[test]
fn buttons_for_all_services_follow_their_states() {
    let mut setup = setup();
    assert!(setup.model.takes_orders() && setup.model.can_stop_all());
    assert!(!setup.model.can_start_all());
    setup.session.stop_all();
    setup.refresh();
    assert!(!setup.model.takes_orders());
    setup.session.tick(Instant::now());
    setup.refresh();
    assert!(setup.model.takes_orders() && setup.model.can_start_all());
    assert!(!setup.model.can_stop_all());
    assert_eq!(setup.model.running_count(), 0);
}

#[test]
fn draws_again_only_after_a_change() {
    let mut setup = setup();
    assert!(!setup.refresh());
    setup.log(API, "one");
    assert!(setup.refresh());
    assert!(!setup.refresh());
}

#[test]
fn shows_one_log_or_all_of_them() {
    let mut setup = setup();
    setup.log(API, "from api");
    setup.log(DB, "from db");
    setup.refresh();
    assert_eq!(setup.texts(), ["from api", "from db"]);
    setup.model.select_next();
    setup.model.select_next();
    setup.model.select_next();
    setup.refresh();
    assert_eq!(setup.model.selected(), Some(DB));
    assert_eq!(setup.texts(), ["from db"]);
    assert!(setup.model.tabs.is_preview(DB));
    assert_eq!(setup.model.tabs.services().count(), 1, "api was only passed");
    setup.model.select_previous();
    setup.refresh();
    assert_eq!(setup.texts(), ["from api"]);
}

#[test]
fn search_ignores_case_and_covers_new_lines() {
    let mut setup = setup();
    setup.log(API, "GET /Users");
    setup.log(API, "ready");
    setup.model.search("users");
    setup.refresh();
    assert_eq!(setup.texts(), ["GET /Users"]);
    setup.log(DB, "users table");
    setup.refresh();
    assert_eq!(setup.texts(), ["GET /Users", "users table"]);
    setup.model.search("");
    setup.refresh();
    assert_eq!(setup.texts().len(), 3);
}

#[test]
fn the_log_stands_still_while_the_user_reads_older_lines() {
    let mut setup = setup();
    setup.log(API, "old");
    setup.refresh();
    setup.model.set_following(false);
    for number in 0..MAX_LINES {
        setup.log(API, &number.to_string());
    }
    assert!(!setup.refresh());
    assert_eq!(setup.texts(), ["old"]);
    setup.model.set_following(true);
    assert!(setup.refresh());
    assert_eq!(setup.texts().len(), MAX_LINES);
}

#[test]
fn a_removed_service_gives_way_to_the_combined_log() {
    let mut setup = setup();
    setup.model.select(LogChoice::Service(DB));
    std::fs::write(setup.directory.path().join(CONFIG_NAME), "services.api = { command = \"sleep 600\" }")
        .unwrap();
    setup.session.reload(Instant::now());
    setup.refresh();
    assert_eq!(setup.model.choice(), LogChoice::All);
    assert_eq!(setup.model.rows.len(), 1);
    assert!(setup.model.notice.is_some());
}

#[test]
fn finds_the_longest_line() {
    let mut setup = setup();
    assert_eq!(setup.model.longest_line(), None);
    for text in ["short", "the longest of them", "medium one"] {
        setup.log(API, text);
    }
    setup.refresh();
    assert_eq!(setup.model.longest_line(), Some(1));
}

/// `web` needs `api`, which needs `db`, which ends with an error.
const BROKEN_CHAIN: &str = r#"
    services.db = { command = "exit 3" , once = true }
    services.api = { command = "sleep 600", depends_on = ["db"] }
    services.web = { command = "sleep 600", depends_on = ["api"] }
    services.other = { command = "sleep 600" }
"#;

fn setup_with(config: &str) -> Setup {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join(CONFIG_NAME);
    std::fs::write(&path, config).unwrap();
    let config = config::load(&path, config::Selection::default()).unwrap_or_else(|error| panic!("{error}"));
    let mut setup = Setup { directory, session: Session::new(config), model: Model::new() };
    setup.refresh();
    setup
}

impl Setup {
    fn id(&self, name: &str) -> ServiceId {
        self.model.rows.iter().find(|row| row.name == name).unwrap().id
    }

    fn tick_until(&mut self, condition: impl Fn(&Model) -> bool) {
        let started = Instant::now();
        while !condition(&self.model) {
            assert!(started.elapsed() < Duration::from_secs(20), "condition not reached");
            self.session.tick(Instant::now());
            self.refresh();
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

#[test]
fn a_failure_spreads_along_the_arrows() {
    let mut setup = setup_with(BROKEN_CHAIN);
    let (db, api, other) = (setup.id("db"), setup.id("api"), setup.id("other"));
    setup.tick_until(|model| model.row(db).unwrap().is_broken());
    let causes: Vec<_> = ["db", "api", "web", "other"]
        .map(|name| setup.model.row(setup.id(name)).unwrap().broken_dependency.clone())
        .into_iter()
        .collect();
    assert_eq!(causes, [None, Some("db".to_string()), Some("db".to_string()), None]);
    let now = Instant::now();
    assert_eq!(setup.model.flow(db, now), Flow::Broken);
    assert_eq!(setup.model.flow(api, now), Flow::Broken);
    assert!(matches!(setup.model.flow(other, now), Flow::Filled(_)));
    setup.session.shut_down_and_wait();
}

#[test]
fn an_arrow_fills_once_its_service_is_ready() {
    let mut setup = setup();
    let now = Instant::now();
    assert_eq!(setup.model.flow(API, now), Flow::Empty);
    setup.session.stop(DB, now);
    setup.session.tick(now);
    setup.model.refresh(&setup.session, now);
    assert_eq!(setup.model.flow(API, now), Flow::Filled(0.));
    assert_eq!(setup.model.flow(API, now + FILL_TIME / 2), Flow::Filled(0.5));
    assert!(setup.model.is_filling(now + FILL_TIME / 2) && !setup.model.is_filling(now + FILL_TIME));
    assert_eq!(setup.model.flow(DB, now), Flow::Empty);
    setup.session.shut_down_and_wait();
}

#[test]
fn keys_follow_the_arrows() {
    let mut setup = setup_with(BROKEN_CHAIN);
    let selected_name =
        |model: &Model| model.selected().and_then(|id| model.row(id)).map(|row| row.name.clone());
    setup.model.select(LogChoice::Service(setup.id("api")));
    setup.model.select_dependent();
    assert_eq!(selected_name(&setup.model).as_deref(), Some("web"));
    setup.model.select_dependent();
    assert_eq!(selected_name(&setup.model).as_deref(), Some("web"), "nothing depends on web");
    setup.model.select_dependency();
    setup.model.select_dependency();
    assert_eq!(selected_name(&setup.model).as_deref(), Some("db"));
}

#[test]
fn jumps_from_error_to_error_and_copies_the_marked_lines() {
    let mut setup = setup();
    assert_eq!(setup.model.jump_to_error(), None);
    assert_eq!(setup.model.text_to_copy(), None);
    for text in ["error 1", "fine", "Error 2", "fine too"] {
        setup.log(API, text);
    }
    setup.refresh();
    assert_eq!(setup.model.error_count, 2);
    let jumps = [0; 3].map(|_| setup.model.jump_to_error());
    assert_eq!(jumps, [Some(2), Some(0), Some(2)]);
    assert!(!setup.model.is_following());
    assert_eq!(setup.model.text_to_copy().as_deref(), Some("api | Error 2"));
    setup.model.extend_mark(1);
    assert_eq!(setup.model.text_to_copy().as_deref(), Some("api | fine\napi | Error 2"));

    setup.model.select(LogChoice::Service(API));
    setup.refresh();
    assert_eq!(setup.model.text_to_copy().as_deref(), Some("error 1\nfine\nError 2\nfine too"));
}

#[test]
fn a_broken_pattern_keeps_the_lines_and_is_explained() {
    let mut setup = setup();
    setup.log(API, "one");
    setup.model.search("/on(/");
    setup.refresh();
    assert!(setup.model.filter_problem().is_some());
    assert_eq!(setup.texts(), ["one"]);
    setup.model.search("/on|two/");
    setup.refresh();
    assert_eq!((setup.model.filter_problem(), setup.texts()), (None, vec!["one"]));
}
