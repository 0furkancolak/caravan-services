use super::*;

#[test]
fn the_sample_is_valid_and_never_replaces_a_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("services.toml");
    assert!(init(&path).unwrap().contains("Wrote"));
    assert!(check(&path, Selection::default()).unwrap().contains("is valid"));
    std::fs::write(&path, "mine").unwrap();
    assert!(init(&path).unwrap_err().contains("already exists"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine");
}

#[test]
fn check_shows_the_order_but_no_secrets() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("services.toml");
    let config = r#"
        services.api = { command = "run --token s3cret", depends_on = ["db"], environment = { KEY = "s3cret" } }
        services.db = { command = "x", ready_port = 5432, health_interval_secs = 5, restart = "on-failure" }
    "#;
    std::fs::write(&path, config).unwrap();
    let text = check(&path, Selection::default()).unwrap();
    let lines: Vec<&str> = text.lines().skip(1).collect();
    let expected =
        ["  1. db   ready on port 5432; checked every 5 s; restarts on failure", "  2. api  after db"];
    assert_eq!(lines, expected);
}
