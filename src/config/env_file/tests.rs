use super::*;

#[test]
fn reads_the_usual_forms() {
    let text = "\n# comment\nMODE=dev\nexport PORT = 8080 # web\nURL=http://x/#top\nA=\"a # b\"\nB='it''s'\nEMPTY=\n";
    assert!(parse(text).is_err(), "text after the closing quote");
    let text = text.replace("'it''s'", "'one two' # note");
    let environment = parse(&text).unwrap();
    let expected = [
        ("A", "a # b"),
        ("B", "one two"),
        ("EMPTY", ""),
        ("MODE", "dev"),
        ("PORT", "8080"),
        ("URL", "http://x/#top"),
    ];
    let found: Vec<(&str, &str)> = environment.iter().map(|(name, value)| (&**name, &**value)).collect();
    assert_eq!(found, expected);
}

#[test]
fn errors_give_the_line_but_not_its_text() {
    for line in ["s3cret", "=s3cret", "s3 cret=x", "KEY=\"s3cret", "KEY=s3cret\0"] {
        assert_eq!(parse(&format!("A=1\n{line}")), Err("line 2 is not NAME=value".to_string()), "{line:?}");
    }
}
