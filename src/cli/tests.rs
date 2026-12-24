use super::*;

fn parse_words(words: &[&str]) -> Result<Command, String> {
    parse(words.iter().map(OsString::from))
}

#[test]
fn uses_the_default_config_without_arguments() {
    let expected = Command::Run { config_path: PathBuf::from(DEFAULT_CONFIG), screen: Screen::Auto };
    assert_eq!(parse_words(&[]), Ok(expected));
}

#[test]
fn reads_plain_mode_and_config_path() {
    let expected = Command::Run { config_path: PathBuf::from("other.toml"), screen: Screen::Plain };
    assert_eq!(parse_words(&["--plain", "other.toml"]), Ok(expected));
}

#[test]
fn rejects_unknown_options_and_extra_paths() {
    assert_eq!(parse_words(&["--fast"]), Err("unknown option --fast".to_string()));
    assert!(parse_words(&["a.toml", "b.toml"]).is_err());
}
