use std::path::PathBuf;

use tempfile::TempDir;

use super::*;
use crate::config;

const TEST_TIMEOUT: Duration = Duration::from_secs(20);

struct Setup {
    directory: TempDir,
    session: Session,
}

impl Setup {
    fn new(config_text: &str) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("services.toml");
        std::fs::write(&path, config_text).unwrap();
        let session = Session::new(
            config::load(&path, config::Selection::default()).unwrap_or_else(|error| panic!("{error}")),
        );
        Self { directory, session }
    }

    fn path(&self) -> PathBuf {
        self.directory.path().join("services.toml")
    }

    fn reload_with(&mut self, config_text: &str) -> Notice {
        std::fs::write(self.path(), config_text).unwrap();
        self.session.reload(Instant::now());
        self.session.notice().unwrap().clone()
    }

    fn id_of(&self, name: &str) -> ServiceId {
        self.session.services().iter().find(|service| service.name() == name).unwrap().id()
    }

    fn label_of(&self, name: &str) -> &'static str {
        let service = self.session.services().iter().find(|service| service.name() == name);
        service.map_or("missing", |service| service.state().label())
    }

    fn wait_for_label(&mut self, name: &str, label: &str) {
        let give_up_at = Instant::now() + TEST_TIMEOUT;
        while self.label_of(name) != label {
            assert!(Instant::now() < give_up_at, "{name} never became {label}");
            std::thread::sleep(Duration::from_millis(10));
            self.session.tick(Instant::now());
        }
    }

    fn wait_for_log(&mut self, choice: LogChoice, text: &str) {
        let give_up_at = Instant::now() + TEST_TIMEOUT;
        while !self.log_texts(choice).iter().any(|line| line == text) {
            assert!(Instant::now() < give_up_at, "{text:?} never appeared");
            std::thread::sleep(Duration::from_millis(10));
            self.session.tick(Instant::now());
        }
    }

    fn log_texts(&self, choice: LogChoice) -> Vec<String> {
        let log = self.session.log(choice).unwrap();
        log.lines().iter().map(|line| format!("{}: {}", line.service, line.text)).collect()
    }
}

#[test]
fn a_reload_touches_only_what_has_changed() {
    let mut setup = Setup::new(
        r#"
        services.old = { command = "sleep 600" }
        services.same = { command = "sleep 600" }
        services.web = { command = "echo first; sleep 600" }
        "#,
    );
    setup.wait_for_log(LogChoice::All, "web: first");
    let (same, web) = (setup.id_of("same"), setup.id_of("web"));

    let notice = setup.reload_with(
        r#"
        services.added = { command = "sleep 600" }
        services.same = { command = "sleep 600" }
        services.web = { command = "echo second; sleep 600" }
        "#,
    );
    assert_eq!(notice.kind, NoticeKind::Information);
    assert_eq!(notice.text, "config reloaded: 1 added, 1 changed, 1 removed");
    setup.wait_for_label("old", "missing");
    setup.wait_for_label("added", "running");
    setup.wait_for_label("web", "running");
    assert_eq!((setup.id_of("same"), setup.id_of("web")), (same, web));
    assert!(!setup.log_texts(LogChoice::Service(same)).iter().any(|text| text.contains("stopped")));

    setup.wait_for_log(LogChoice::Service(web), "web: second");
    let combined = setup.log_texts(LogChoice::All);
    assert!(combined.contains(&"web: first".to_string()) && combined.contains(&"old: stopped".to_string()));
    setup.session.shut_down_and_wait();
}

#[test]
fn a_broken_file_changes_nothing() {
    let mut setup = Setup::new(r#"services.a = { command = "sleep 600" }"#);
    setup.wait_for_label("a", "running");
    let notice = setup.reload_with(r#"services.a = { command = "sleep 600", depends_on = ["b"] }"#);
    assert_eq!(notice.kind, NoticeKind::Error);
    assert!(notice.text.contains("the old one is still in use"), "{}", notice.text);
    assert_eq!(setup.label_of("a"), "running");

    let notice = setup.reload_with(r#"services.a = { command = "sleep 600" }"#);
    assert_eq!(notice.text, "config reloaded, no service has changed");
    setup.session.shut_down_and_wait();
}

#[test]
fn a_reload_does_not_start_what_the_user_has_stopped() {
    let mut setup = Setup::new(r#"services.a = { command = "sleep 600" }"#);
    setup.wait_for_label("a", "running");
    let id = setup.id_of("a");
    setup.session.stop(id, Instant::now());
    setup.wait_for_label("a", "stopped");

    setup.reload_with(r#"services.a = { command = "echo new; sleep 600" }"#);
    setup.session.tick(Instant::now());
    assert_eq!(setup.label_of("a"), "stopped");
    setup.session.start(id, Instant::now());
    setup.wait_for_label("a", "running");
    setup.session.shut_down_and_wait();
}

#[test]
fn a_failed_service_starts_again_with_its_corrected_settings() {
    let mut setup = Setup::new(r#"services.a = { command = "exit 5" }"#);
    setup.wait_for_label("a", "failed");
    setup.reload_with(r#"services.a = { command = "sleep 600" }"#);
    setup.wait_for_label("a", "running");
    setup.session.shut_down_and_wait();
}

#[test]
fn formats_the_uptime() {
    let format = |seconds| format_uptime(Duration::from_secs(seconds));
    assert_eq!([format(7), format(63), format(3600 * 30 + 65)], ["7s", "1m 03s", "30h 01m"]);
}
