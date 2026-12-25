use std::sync::Arc;

use super::*;

#[test]
fn colors_only_the_name() {
    let source = LogSource::Supervisor;
    let line = LogLine { at: Instant::now(), service: Arc::from("db"), source, text: Arc::from("exited") };
    assert_eq!(format_line(&line, None, 4), "db   | -- exited");
    assert_eq!(format_line(&line, Some(0), 4), "\x1b[36mdb  \x1b[0m | -- exited");
    assert_eq!(format_line(&line, Some(6), 4), format_line(&line, Some(1), 4));
}
