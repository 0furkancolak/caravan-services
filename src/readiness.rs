//! Finds out whether a service answers, on a thread of its own so that nobody waits for it.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::Duration;

#[cfg(test)]
mod tests;

const CONNECT_TIMEOUT: Duration = Duration::from_millis(100);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
const CHECK_INTERVAL: Duration = Duration::from_millis(200);
/// One slow answer is no reason to call a service unhealthy.
const FAILURES_IN_A_ROW: u32 = 3;

/// Some development servers listen only on the IPv6 loopback address, so both are tried.
const LOOPBACKS: [IpAddr; 2] = [IpAddr::V4(Ipv4Addr::LOCALHOST), IpAddr::V6(Ipv6Addr::LOCALHOST)];
const LOOPBACK_NAMES: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];
const HTTP_SCHEME: &str = "http://";
const HTTP_PORT: u16 = 80;

/// As long as `HTTP/1.1 200`, which is all that is needed from the response.
const STATUS_BYTES: usize = 12;
/// The body is read up to this size, so that the server does not see a broken connection.
const MAX_BODY_BYTES: u64 = 64 * 1024;
const BODY_TIMEOUT: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadyCheck {
    Port(u16),
    Http(HttpEndpoint),
}

/// An `http://` address on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpEndpoint {
    authority: String,
    port: u16,
    path: String,
}

impl HttpEndpoint {
    pub fn parse(url: &str) -> Option<Self> {
        let rest = url.strip_prefix(HTTP_SCHEME)?;
        let authority_end = rest.find(['/', '?']).unwrap_or(rest.len());
        let (authority, path) = rest.split_at(authority_end);
        let after_host = LOOPBACK_NAMES.iter().find_map(|name| authority.strip_prefix(name))?;
        let port = match after_host.strip_prefix(':') {
            Some(port) => port.parse().ok().filter(|port| *port != 0)?,
            None if after_host.is_empty() => HTTP_PORT,
            None => return None,
        };
        if !path.chars().all(|c| c.is_ascii_graphic()) {
            return None;
        }
        let path = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
        Some(Self { authority: authority.to_string(), port, path })
    }

    pub fn url(&self) -> String {
        format!("{HTTP_SCHEME}{}{}", self.authority, self.path)
    }

    pub fn start_page(&self) -> String {
        format!("{HTTP_SCHEME}{}/", self.authority)
    }
}

impl ReadyCheck {
    pub fn port(&self) -> u16 {
        match self {
            Self::Port(port) => *port,
            Self::Http(endpoint) => endpoint.port,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Self::Port(port) => format!("port {port}"),
            Self::Http(endpoint) => endpoint.url(),
        }
    }

    fn passes(&self) -> bool {
        match self {
            Self::Port(port) => accepts_connections(*port),
            Self::Http(endpoint) => answers_with_success(endpoint),
        }
    }
}

/// Repeats a check until it passes. Dropping the probe ends it.
pub struct ReadinessProbe {
    is_ready: Arc<AtomicBool>,
    is_cancelled: Arc<AtomicBool>,
}

impl ReadinessProbe {
    pub fn start(check: ReadyCheck) -> io::Result<Self> {
        let probe = Self { is_ready: Arc::default(), is_cancelled: Arc::default() };
        let is_ready = Arc::clone(&probe.is_ready);
        let is_cancelled = Arc::clone(&probe.is_cancelled);
        thread::Builder::new().name("readiness".to_string()).spawn(move || {
            while !is_cancelled.load(Ordering::Relaxed) {
                if check.passes() {
                    is_ready.store(true, Ordering::Relaxed);
                    return;
                }
                thread::sleep(CHECK_INTERVAL);
            }
        })?;
        Ok(probe)
    }

    pub fn is_ready(&self) -> bool {
        self.is_ready.load(Ordering::Relaxed)
    }
}

impl Drop for ReadinessProbe {
    fn drop(&mut self) {
        self.is_cancelled.store(true, Ordering::Relaxed);
    }
}

/// Repeats the check of a service that has become ready. Dropping the monitor ends it.
pub struct HealthMonitor {
    is_failing: Arc<AtomicBool>,
    _alive: SyncSender<()>,
}

impl HealthMonitor {
    pub fn start(check: ReadyCheck, interval: Duration) -> io::Result<Self> {
        let is_failing = Arc::new(AtomicBool::new(false));
        let (alive, is_dropped) = sync_channel(0);
        let result = Arc::clone(&is_failing);
        thread::Builder::new().name("health".to_string()).spawn(move || {
            let mut failures = 0;
            while is_dropped.recv_timeout(interval) == Err(RecvTimeoutError::Timeout) {
                failures = if check.passes() { 0 } else { failures + 1 };
                result.store(failures >= FAILURES_IN_A_ROW, Ordering::Relaxed);
            }
        })?;
        Ok(Self { is_failing, _alive: alive })
    }

    pub fn is_failing(&self) -> bool {
        self.is_failing.load(Ordering::Relaxed)
    }
}

pub fn accepts_connections(port: u16) -> bool {
    LOOPBACKS.iter().any(|address| connect(SocketAddr::new(*address, port)).is_some())
}

fn answers_with_success(endpoint: &HttpEndpoint) -> bool {
    LOOPBACKS
        .iter()
        .filter_map(|address| connect(SocketAddr::new(*address, endpoint.port)))
        .any(|stream| request_status(stream, endpoint).is_ok_and(|status| (200..400).contains(&status)))
}

fn request_status(mut stream: TcpStream, endpoint: &HttpEndpoint) -> io::Result<u16> {
    stream.set_read_timeout(Some(RESPONSE_TIMEOUT))?;
    stream.set_write_timeout(Some(RESPONSE_TIMEOUT))?;
    let HttpEndpoint { authority, path, .. } = endpoint;
    // One write: a server that answers after the first piece would reset the connection.
    let request = format!("GET {path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes())?;

    let mut start = [0; STATUS_BYTES];
    stream.read_exact(&mut start)?;
    let status = parse_status(&start).ok_or(io::ErrorKind::InvalidData)?;
    stream.set_read_timeout(Some(BODY_TIMEOUT))?;
    let _ = io::copy(&mut stream.take(MAX_BODY_BYTES), &mut io::sink());
    Ok(status)
}

fn parse_status(start: &[u8]) -> Option<u16> {
    let (version, status) = std::str::from_utf8(start).ok()?.split_once(' ')?;
    version.strip_prefix("HTTP/1.")?;
    status.parse().ok()
}

fn connect(address: SocketAddr) -> Option<TcpStream> {
    let stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).ok()?;
    if is_connected_to_itself(&stream) { None } else { Some(stream) }
}

/// The kernel may pick the probed port as the local port, which connects the socket to itself.
fn is_connected_to_itself(stream: &TcpStream) -> bool {
    match (stream.local_addr(), stream.peer_addr()) {
        (Ok(local), Ok(peer)) => local == peer,
        _ => true,
    }
}
