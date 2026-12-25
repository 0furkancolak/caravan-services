use std::io::Write;
use std::sync::mpsc::sync_channel;

use super::*;

fn lines_of(input: &[u8]) -> Vec<String> {
    let mut splitter = LineSplitter::default();
    let mut lines = splitter.push(input);
    lines.extend(splitter.finish());
    lines.iter().map(|line| printable(line)).collect()
}

#[test]
fn splits_lines_and_keeps_an_unfinished_last_line() {
    assert_eq!(lines_of(b"one\r\n\ntwo"), ["one", "", "two"]);
}

#[test]
fn splits_a_very_long_line() {
    let input = vec![b'x'; MAX_LINE_BYTES * 2 + 1];
    let lengths: Vec<usize> = lines_of(&input).iter().map(String::len).collect();
    assert_eq!(lengths, [MAX_LINE_BYTES, MAX_LINE_BYTES, 1]);
}

#[test]
fn accepts_invalid_utf8() {
    assert_eq!(lines_of(b"a\xffb\n"), ["a\u{fffd}b"]);
}

#[test]
fn removes_terminal_control() {
    assert_eq!(printable("\x1b[1;32mok\x1b[0m\tdone\x07"), "ok    done");
    assert_eq!(printable("\x1b]0;title\x07text"), "text");
    assert_eq!(printable("\x1b]8;;http://x\x1b\\link"), "link");
    assert_eq!(printable("\x1b(Bplain"), "plain");
    assert_eq!(printable("cut \x1b[3"), "cut ");
}

#[test]
fn keeps_the_last_state_of_a_progress_line() {
    assert_eq!(printable("10%\r50%\r100%\r\n"), "100%");
}

#[test]
fn never_splits_a_character() {
    for character in ["ş", "€", "🦀"] {
        for offset in 0..character.len() {
            let input = format!("{}{}", "x".repeat(offset), character.repeat(MAX_LINE_BYTES));
            let lines = lines_of(input.as_bytes());
            assert_eq!(lines.concat(), input);
            assert!(lines.iter().all(|line| line.len() <= MAX_LINE_BYTES));
        }
    }
}

#[test]
fn stops_at_the_end_of_the_data_when_another_process_keeps_the_pipe_open() {
    let (reader, mut writer) = std::io::pipe().unwrap();
    writer.write_all(b"first\nunfinished").unwrap();
    let (sender, receiver) = sync_channel(100);
    forward_lines(reader, ServiceId(0), &sender, &AtomicBool::new(true));
    drop(sender);
    let lines: Vec<String> = receiver.iter().map(|line| line.text).collect();
    assert_eq!(lines, ["first", "unfinished"]);
}
