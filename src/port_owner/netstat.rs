//! Asks `netstat` and `tasklist`, which every Windows has.

use std::process::{Command, Stdio};

use super::PortOwner;

/// Windows translates the word for a listening port, but only such a port has no other side.
const NO_OTHER_SIDE: [&str; 2] = ["0.0.0.0:0", "[::]:0"];

pub fn find(port: u16) -> Option<PortOwner> {
    let process_id = listener(&ask("netstat", &["-ano"])?, port)?;
    let filter = format!("PID eq {process_id}");
    let name = program_name(&ask("tasklist", &["/FI", &filter, "/FO", "CSV", "/NH"])?)?;
    Some(PortOwner { name, process_id })
}

fn ask(program: &str, arguments: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

        command.creation_flags(CREATE_NO_WINDOW);
    }
    Some(String::from_utf8_lossy(&command.output().ok()?.stdout).into_owned())
}

/// A line holds the protocol, both addresses, the state and the process id.
pub fn listener(answer: &str, port: u16) -> Option<u32> {
    let port = port.to_string();
    answer.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let (protocol, own_address, other_address) = (fields.next()?, fields.next()?, fields.next()?);
        let own_port = own_address.rsplit(':').next()?;
        let is_match = protocol == "TCP" && own_port == port && NO_OTHER_SIDE.contains(&other_address);
        if is_match { fields.last()?.parse().ok() } else { None }
    })
}

/// The first of the quoted fields. Without a match `tasklist` writes a sentence.
pub fn program_name(answer: &str) -> Option<String> {
    let (name, _) = answer.trim_start().strip_prefix('"')?.split_once('"')?;
    Some(name.to_string())
}
