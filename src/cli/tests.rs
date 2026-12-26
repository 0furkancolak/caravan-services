use super::*;

fn parse_words(words: &[&str]) -> Result<Command, String> {
    parse(words.iter().map(OsString::from), Origin::CommandLine)
}

fn run_with(change: impl FnOnce(&mut RunOptions)) -> Result<Command, String> {
    let mut options = RunOptions::default();
    change(&mut options);
    Ok(Command::Run(options))
}

#[test]
fn uses_the_default_config_without_arguments() {
    assert_eq!(RunOptions::default().config_path, PathBuf::from("caravan-services.toml"));
    assert_eq!(parse_words(&[]), run_with(|_| {}));
}

#[test]
fn reads_plain_mode_and_config_path() {
    let expected = run_with(|options| {
        options.config_path = PathBuf::from("other.toml");
        options.screen = Screen::Plain;
    });
    assert_eq!(parse_words(&["--plain", "other.toml"]), expected);
}

#[test]
fn rejects_unknown_options_and_extra_paths() {
    assert_eq!(parse_words(&["--fast"]), Err("unknown option --fast".to_string()));
    assert_eq!(parse_words(&["--plain=yes"]), Err("unknown option --plain".to_string()));
    assert!(parse_words(&["a.toml", "b.toml"]).is_err());
}

#[test]
fn reads_the_window_option_but_not_together_with_plain() {
    assert_eq!(parse_words(&["--gui"]), run_with(|options| options.screen = Screen::Window));
    assert!(parse_words(&["--gui", "--plain"]).is_err());
}

#[test]
fn asks_for_the_config_file_on_request_or_after_a_double_click() {
    let chooser = run_with(|options| options.screen = Screen::Chooser);
    assert_eq!(parse_words(&["--choose"]), chooser);
    assert_eq!(parse(std::iter::empty(), Origin::DoubleClick), chooser);
    assert_eq!(parse(["a.toml".into()].into_iter(), Origin::DoubleClick), parse_words(&["a.toml"]));
    assert!(parse_words(&["--choose", "a.toml"]).is_err());
    assert!(parse_words(&["--choose", "--plain"]).is_err());
    assert!(parse_words(&["check", "--choose"]).is_err());
}

#[test]
fn reads_names_and_the_log_directory() {
    let expected = run_with(|options| {
        options.selection.services = vec!["api".to_string(), "web".to_string(), "db".to_string()];
        options.selection.groups = vec!["backend".to_string()];
        options.log_directory = Some(PathBuf::from("logs"));
    });
    let words = ["--only", "api, web", "--only=db", "--group=backend", "--log-dir", "logs"];
    assert_eq!(parse_words(&words), expected);
    for words in [&["--only"][..], &["--only="], &["--only", "a,,b"], &["--log-dir"]] {
        assert!(parse_words(words).is_err(), "{words:?}");
    }
}

#[test]
fn check_and_init_are_commands_only_in_the_first_place() {
    let config_path = PathBuf::from("a.toml");
    let selection = Selection { services: vec!["api".to_string()], groups: Vec::new() };
    let check = Command::Check { config_path: config_path.clone(), selection };
    assert_eq!(parse_words(&["check", "--only", "api", "a.toml"]), Ok(check));
    assert_eq!(parse_words(&["init", "a.toml"]), Ok(Command::Init { config_path }));
    assert!(parse_words(&["check", "--gui"]).is_err());
    assert!(parse_words(&["init", "--only", "api"]).is_err());
    assert_eq!(parse_words(&["./init"]), run_with(|options| options.config_path = PathBuf::from("./init")));
}
