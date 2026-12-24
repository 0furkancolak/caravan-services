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
    assert_eq!(api.ready_port, Some(8080));
    assert_eq!(api.ready_timeout, Duration::from_secs(10));
    assert_eq!(api.stop_timeout, Duration::from_secs(2));

    let db = &specs[0];
    assert_eq!(db.directory, base.path());
    assert_eq!(db.stop_timeout, Duration::from_secs(DEFAULT_STOP_TIMEOUT_SECS));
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
        error_of(r#"services.a = { command = "x", depends_on = ["b"] }"#).contains("unknown service \"b\"")
    );
    assert!(error_of(r#"services.a = { command = "x", comand = "y" }"#).contains("comand"));
}

#[test]
fn rejects_invalid_values() {
    let cases = [
        ("", "services"),
        ("[services]", "no services"),
        (r#"services.a = { command = " " }"#, "command is empty"),
        (r#"services.a = { command = "x", directory = "no-such-directory" }"#, "does not exist"),
        (r#"services.a = { command = "x", ready_port = 0 }"#, "ready_port cannot be 0"),
        (r#"services.a = { command = "x", ready_port = 70000 }"#, "70000"),
        (r#"services.a = { command = "x", stop_timeout_secs = 0 }"#, "between 1 and 3600"),
        (r#"services.a = { command = "x", environment = { "A=B" = "x" } }"#, "not valid"),
        (r#"services."a b" = { command = "x" }"#, "the name must be"),
    ];
    for (text, expected) in cases {
        let error = error_of(text);
        assert!(error.contains(expected), "{text:?} gave {error:?}");
    }
}

#[test]
fn errors_name_the_line_but_hide_environment_values() {
    let broken_syntax = "[services.a]\ncommand = \"x\"\nenvironment = { TOKEN = \"s3cret }\n";
    let error = error_of(broken_syntax);
    assert!(error.contains("line 3"), "{error}");
    assert!(!error.contains("s3cret"), "{error}");

    let error = error_of("services.a = { command = \"x\", environment = { PIN = 987654 } }");
    assert!(error.contains("PIN"), "{error}");
    assert!(!error.contains("987654"), "{error}");
}

#[test]
fn rejects_files_that_are_too_large() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("large.toml");
    std::fs::write(&path, "#".repeat(MAX_CONFIG_BYTES as usize + 1)).unwrap();
    assert!(load(&path).err().unwrap().contains("larger than"));
}
