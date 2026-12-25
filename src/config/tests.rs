use super::*;

fn parse_in_temp(text: &str) -> Result<Vec<ServiceSpec>, String> {
    parse(text, &std::env::temp_dir())
}

fn error_of(text: &str) -> String {
    parse_in_temp(text).err().expect("the config should be rejected")
}

#[test]
fn reads_every_field() {
    let base = tempfile::tempdir().unwrap();
    std::fs::create_dir(base.path().join("backend")).unwrap();
    let text = r#"
        [services.api]
        command = "run-api"
        directory = "backend"
        environment = { MODE = "dev" }
        depends_on = ["db"]
        ready_port = 8080
        ready_timeout_secs = 10
        stop_timeout_secs = 2
        restart = "on-failure"

        [services.db]
        command = "run-db"
    "#;
    let specs = parse(text, base.path()).unwrap_or_else(|error| panic!("{error}"));
    let names: Vec<&str> = specs.iter().map(|spec| spec.name.as_str()).collect();
    assert_eq!(names, ["db", "api"]);

    let api = &specs[1];
    assert_eq!(api.command, "run-api");
    assert_eq!(api.directory, base.path().join("backend"));
    assert_eq!(api.environment["MODE"], "dev");
    assert_eq!(api.ready, ReadyWhen::Passes(ReadyCheck::Port(8080)));
    assert_eq!(api.restart, RestartPolicy::OnFailure);
    assert_eq!(api.ready_timeout, Duration::from_secs(10));
    assert_eq!(api.stop_timeout, Duration::from_secs(2));

    let db = &specs[0];
    assert_eq!(db.directory, base.path());
    assert_eq!(db.ready, ReadyWhen::Started);
    assert_eq!(db.restart, RestartPolicy::Never);
    assert_eq!(db.stop_timeout, DEFAULT_STOP_TIMEOUT);
}

#[test]
fn shows_the_cycle() {
    let text = r#"
        services.a = { command = "x", depends_on = ["b"] }
        services.b = { command = "x", depends_on = ["a"] }
    "#;
    assert_eq!(error_of(text), "dependency cycle: a -> b -> a");
}

#[test]
fn rejects_unknown_dependency_and_field() {
    assert!(
        error_of(r#"services.a = { command = "x", depends_on = ["b"] }"#)
            .contains("line 1: depends_on names a service")
    );
    assert!(error_of(r#"services.a = { command = "x", comand = "y" }"#).contains("line 1: unknown field"));
}

#[test]
fn rejects_invalid_values() {
    let cases = [
        ("", "no services"),
        ("[services]", "no services"),
        (r#"services.a = { command = " " }"#, "command is empty"),
        (r#"services.a = { command = "x", directory = "no-such-directory" }"#, "does not exist"),
        (r#"services.a = { command = "x", ready_port = 0 }"#, "ready_port must be a number"),
        (r#"services.a = { command = "x", ready_port = 70000 }"#, "between 1 and 65535"),
        (r#"services.a = { command = "x", stop_timeout_secs = 0 }"#, "between 1 and 3600"),
        (r#"services.a = { command = "x", environment = { "A=B" = "x" } }"#, "not valid"),
        (r#"services."a b" = { command = "x" }"#, "a service name must be"),
    ];
    for (text, expected) in cases {
        let error = error_of(text);
        assert!(error.contains(expected), "{text:?} gave {error:?}");
    }
}

#[test]
fn errors_name_the_line_but_never_quote_the_file() {
    let cases = [
        ("environment = { TOKEN = \"s3cret }", ""),
        ("environment = { TOKEN = 987654 }", "environment"),
        ("environment = { \"TOKEN=s3cret\" = \"\" }", "environment"),
        ("environment = \"TOKEN=s3cret\"", "environment"),
        ("TOKEN_s3cret = \"x\"", "unknown field"),
        ("ready_port = \"s3cret\"", "ready_port"),
        ("ready_port = 987654", "ready_port"),
        ("depends_on = \"s3cret\"", "depends_on"),
        ("depends_on = [\"s3cret\"]", "depends_on"),
        ("directory = \"s3cret\"", "directory"),
        ("ready_http = \"http://s3cret.example.com/\"", "ready_http"),
        ("restart = \"s3cret\"", "restart"),
        ("once = \"s3cret\"", "once"),
        ("stop_timeout_secs = 987654", "stop_timeout_secs"),
        ("env_file = \"s3cret\"", "env_file cannot be read"),
        ("groups = [\"s3cret !\"]", "groups"),
        ("watch = [\"s3cret\"]", "watch"),
        ("url = \"https://s3cret.example.com\"", "url"),
        ("health_interval_secs = 987654", "health_interval_secs"),
    ];
    for (line, expected) in cases {
        let error = error_of(&format!("[services.a]\ncommand = \"x\"\n{line}\n"));
        assert!(error.contains("line 3: ") && error.contains(expected), "{line:?} gave {error:?}");
        assert!(!error.contains("s3cret") && !error.contains("987654"), "{line:?} gave {error:?}");
    }
}

#[test]
fn rejects_a_port_shared_by_two_services() {
    let text = r#"
        services.a = { command = "x", ready_port = 5432 }
        services.b = { command = "x", ready_port = 5432 }
    "#;
    assert_eq!(error_of(text), "services \"a\" and \"b\" have the same ready_port 5432");
}

#[test]
fn rejects_files_that_are_too_large() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("large.toml");
    std::fs::write(&path, "#".repeat(MAX_CONFIG_BYTES as usize + 1)).unwrap();
    assert!(load(&path, Selection::default()).err().unwrap().contains("larger than"));
}

#[test]
fn notices_when_the_file_changes_after_loading() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("services.toml");
    let text = "services.a = { command = \"x\" }";
    std::fs::write(&path, text).unwrap();
    let source = load(&path, Selection::default()).unwrap_or_else(|error| panic!("{error}")).source;

    std::fs::write(&path, text).unwrap();
    assert!(!source.has_changed(), "saving the same text is not a change");
    std::fs::write(&path, text.replace('x', "y")).unwrap();
    assert!(source.has_changed());
    std::fs::remove_file(&path).unwrap();
    assert!(source.has_changed());
}

#[test]
fn reads_http_checks_and_tasks() {
    let text = r#"
        services.api = { command = "x", ready_http = "http://localhost:8080/health" }
        services.migrate = { command = "x", once = true }
        services.web = { command = "x", once = false }
    "#;
    let specs = parse_in_temp(text).unwrap_or_else(|error| panic!("{error}"));
    let endpoint = HttpEndpoint::parse("http://localhost:8080/health").unwrap();
    assert_eq!(specs[0].ready, ReadyWhen::Passes(ReadyCheck::Http(endpoint)));
    assert_eq!(specs[0].port(), Some(8080));
    assert_eq!(specs[1].ready, ReadyWhen::Finished);
    assert_eq!(specs[2].ready, ReadyWhen::Started);
}

#[test]
fn rejects_conflicting_ready_conditions() {
    let http = r#"ready_http = "http://localhost:80/""#;
    for fields in [
        format!("ready_port = 80, {http}"),
        "ready_port = 80, once = true".to_string(),
        format!("{http}, once = true"),
    ] {
        let error = error_of(&format!("services.a = {{ command = \"x\", {fields} }}"));
        assert!(error.contains("cannot be used together"), "{fields} gave {error}");
    }
    let shared = format!(
        "services.a = {{ command = \"x\", ready_port = 80 }}\nservices.b = {{ command = \"x\", {http} }}"
    );
    assert!(error_of(&shared).contains("same ready_port"));
}

#[test]
fn a_failed_reload_reports_the_problem_without_the_path() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("services.toml");
    std::fs::write(&path, "services.a = { command = \"x\" }").unwrap();
    let source = load(&path, Selection::default()).unwrap_or_else(|error| panic!("{error}")).source;
    assert!(source.reload().is_ok());
    std::fs::write(&path, "services.a = { }").unwrap();
    assert_eq!(source.reload().err().unwrap(), "service \"a\": command is missing");
}

#[test]
fn the_config_wins_over_the_environment_file() {
    let base = tempfile::tempdir().unwrap();
    std::fs::write(base.path().join(".env"), "MODE=file\nTOKEN=x\n").unwrap();
    let text = r#"services.a = { command = "x", env_file = ".env", environment = { MODE = "config" } }"#;
    let specs = parse(text, base.path()).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(specs[0].environment["MODE"], "config");
    assert_eq!(specs[0].environment["TOKEN"], "x");

    std::fs::write(base.path().join(".env"), "MODE=x\ns3cret\n").unwrap();
    let error = parse(text, base.path()).err().unwrap();
    assert_eq!(error, "service \"a\": line 1: env_file is not valid: line 2 is not NAME=value");
}

#[test]
fn reads_health_watch_groups_and_url() {
    let base = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(base.path().join("backend/src")).unwrap();
    let text = r#"
        [services.api]
        command = "x"
        directory = "backend"
        ready_http = "http://localhost:8080/health"
        health_interval_secs = 5
        watch = ["src"]
        groups = ["web"]

        [services.site]
        command = "x"
        url = "http://127.0.0.1:3000/app"
    "#;
    let specs = parse(text, base.path()).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(specs[0].health_interval, Some(Duration::from_secs(5)));
    assert_eq!(specs[0].watch, [base.path().join("backend/src")]);
    assert_eq!(specs[0].groups, ["web"]);
    assert_eq!(specs[0].url.as_deref(), Some("http://localhost:8080/"));
    assert_eq!(specs[1].url.as_deref(), Some("http://127.0.0.1:3000/app"));
    let error = error_of("services.a = { command = \"x\", health_interval_secs = 5 }");
    assert!(error.contains("needs ready_port or ready_http"), "{error}");
}
