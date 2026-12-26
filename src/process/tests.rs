use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, sync_channel};

use super::*;
use crate::config::{ReadyWhen, RestartPolicy};
use crate::test_support::with_stop_signal;

const TEST_TIMEOUT: Duration = Duration::from_secs(20);

fn spec(command: &str) -> ServiceSpec {
    ServiceSpec {
        name: "test".to_string(),
        command: with_stop_signal(command),
        directory: std::env::temp_dir(),
        environment: BTreeMap::from([("GREETING".to_string(), "hello".to_string())]),
        depends_on: Vec::new(),
        ready: ReadyWhen::Started,
        ready_timeout: Duration::from_secs(5),
        stop_timeout: Duration::from_millis(300),
        restart: RestartPolicy::Never,
        groups: Vec::new(),
        health_interval: None,
        watch: Vec::new(),
        url: None,
    }
}

fn spawn(command: &str) -> (ServiceProcess, Receiver<OutputLine>) {
    let (sender, receiver) = sync_channel(100);
    (ServiceProcess::spawn(&spec(command), ServiceId(0), &sender).unwrap(), receiver)
}

fn wait_until_finished(process: &mut ServiceProcess) -> ExitStatus {
    let started = Instant::now();
    while started.elapsed() < TEST_TIMEOUT {
        match process.advance(Instant::now()) {
            Progress::Alive => thread::sleep(Duration::from_millis(10)),
            Progress::Finished(status) => return status,
            Progress::Survived => panic!("the process group survived"),
        }
    }
    panic!("the process did not finish");
}

fn wait_for_line(output: &Receiver<OutputLine>, expected: &str) {
    let line = output.recv_timeout(TEST_TIMEOUT).unwrap();
    assert_eq!(line.text, expected);
}

#[test]
fn passes_environment_and_reads_both_streams() {
    let (mut process, output) = spawn("echo $GREETING; echo problem >&2; exit 3");
    assert_eq!(wait_until_finished(&mut process).code(), Some(3));
    let mut lines: Vec<String> = output.try_iter().map(|line| line.text).collect();
    lines.sort();
    assert_eq!(lines, ["hello", "problem"]);
}

#[test]
fn stop_reaches_grandchildren() {
    let (mut process, output) = spawn("sh -c 'sleep 600 & sleep 600 & echo up; wait' & wait");
    wait_for_line(&output, "up");
    process.request_stop(Instant::now());
    wait_until_finished(&mut process);
    assert!(process.group.is_empty());
}

#[test]
fn kills_a_group_that_ignores_the_stop_request() {
    let (mut process, output) = spawn("trap '' TERM; echo up; while true; do sleep 0.1; done");
    wait_for_line(&output, "up");
    process.request_stop(Instant::now());
    let status = wait_until_finished(&mut process);
    assert!(!status.success());
    assert!(process.group.is_empty());
}

#[test]
fn background_children_do_not_outlive_the_main_process() {
    let (mut process, _output) = spawn("sleep 600 & exit 0");
    assert!(wait_until_finished(&mut process).success());
    assert!(process.group.is_empty());
}

#[cfg(unix)]
#[test]
fn dropping_a_process_kills_its_group() {
    let (process, output) = spawn("trap '' TERM; sleep 600 & echo up; wait");
    wait_for_line(&output, "up");
    let group = nix::unistd::Pid::from_raw(process.id().cast_signed());
    drop(process);
    assert_eq!(nix::sys::signal::killpg(group, None), Err(nix::errno::Errno::ESRCH));
}

#[cfg(windows)]
#[test]
fn dropping_a_process_kills_its_job() {
    let (process, output) = spawn("trap '' INT; sleep 600 & echo up; wait");
    wait_for_line(&output, "up");
    let id = process.id();
    let job = find_job(id).unwrap();
    assert!(!job.process_ids().unwrap().is_empty());
    drop(process);
    assert!(job.process_ids().unwrap().is_empty());
    assert!(find_job(id).is_none());
}
