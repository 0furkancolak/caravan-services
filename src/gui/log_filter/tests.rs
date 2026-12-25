use super::*;

fn matches(query: &str, text: &str) -> bool {
    LogFilter::parse(query).unwrap().matches(text)
}

#[test]
fn takes_text_literally_and_slashes_as_a_pattern() {
    assert!(matches("", "anything"));
    assert!(matches("users", "GET /Users"));
    assert!(matches("a.b", "a.b") && !matches("a.b", "axb"));
    assert!(matches("/get|post/", "POST /x") && !matches("/^get/", "to get"));
    assert!(matches("/users", "GET /users"), "one slash alone is text");
}

#[test]
fn a_broken_or_huge_pattern_is_an_error() {
    assert!(LogFilter::parse("/(/").is_err());
    assert!(LogFilter::parse("/(a{1000}){1000}/").is_err());
    assert!(LogFilter::parse("(").is_ok());
}

#[test]
fn recognizes_the_usual_words_of_an_error() {
    assert!(looks_like_error("ERROR: no connection") && looks_like_error("thread 'main' panicked"));
    assert!(!looks_like_error("GET / 200"));
}
