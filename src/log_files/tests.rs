use std::sync::Arc;
use std::time::Instant;

use super::*;

fn line(service: &str, source: LogSource, text: &str) -> LogLine {
    LogLine { at: Instant::now(), service: Arc::from(service), source, text: Arc::from(text) }
}

#[test]
fn appends_to_one_private_file_per_service() {
    let directory = tempfile::tempdir().unwrap();
    let logs = directory.path().join("deep/logs");
    for round in ["one", "two"] {
        let mut files = LogFiles::create(logs.clone()).unwrap();
        let lines = [line("api", LogSource::Service, round), line("db", LogSource::Supervisor, "started")];
        files.write(&lines).unwrap();
    }
    assert_eq!(fs::read_to_string(logs.join("api.log")).unwrap(), "one\ntwo\n");
    assert_eq!(fs::read_to_string(logs.join("db.log")).unwrap(), "-- started\n-- started\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(logs.join("api.log")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn keeps_one_older_file_of_limited_size() {
    let directory = tempfile::tempdir().unwrap();
    let mut files = LogFiles::create(directory.path().to_path_buf()).unwrap();
    files.max_bytes = 10;
    for number in 0..7 {
        files.write(&[line("api", LogSource::Service, &format!("no {number}"))]).unwrap();
    }
    assert_eq!(fs::read_to_string(directory.path().join("api.log")).unwrap(), "no 6\n");
    assert_eq!(fs::read_to_string(directory.path().join("api.log.1")).unwrap(), "no 4\nno 5\n");
}
