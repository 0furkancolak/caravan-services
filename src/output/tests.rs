use std::sync::mpsc::sync_channel;

use super::*;

fn lines_of(input: &[u8]) -> Vec<String> {
    let (sender, receiver) = sync_channel(100);
    forward_lines(input, 0, &sender);
    drop(sender);
    receiver.iter().map(|line| line.text).collect()
}

#[test]
fn splits_lines_and_keeps_an_unfinished_last_line() {
    assert_eq!(lines_of(b"one\r\n\ntwo"), ["one", "", "two"]);
}

#[test]
fn splits_a_very_long_line() {
    let input = vec![b'x'; MAX_LINE_BYTES as usize * 2 + 1];
    let lengths: Vec<usize> = lines_of(&input).iter().map(String::len).collect();
    assert_eq!(lengths, [MAX_LINE_BYTES as usize, MAX_LINE_BYTES as usize, 1]);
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
