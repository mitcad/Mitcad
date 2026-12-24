// SPDX-License-Identifier: MIT
//! Live events over the service's WebSocket (`GET /events`): new versions,
//! locks taken, renewed and released, lock requests and their answers,
//! resources changed or deleted. One watcher per service runs on a thread
//! of its own; the application sets the resources it follows ([`watch`])
//! and takes what arrived ([`poll`]) on a timer, so no callback crosses
//! into the application's threads.
//!
//! The stream is opened with a single-use ticket (`POST /events/ticket`),
//! which refreshes the sign-in when it has to, and reconnects after a
//! pause that grows to a minute while the service cannot be reached.
//! Only file-level presence is ever sent by the service.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use serde::Serialize;
use serde_json::json;
use tungstenite::protocol::{Role, WebSocket};
use tungstenite::{Message, Utf8Bytes};

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{self, Service, encode};
use crate::session;
use crate::types::Event;

/// Events kept for the application at most (the oldest go first).
const MAX_QUEUED: usize = 1000;
/// Resources followed at most (the service's limit per message).
const MAX_FOLLOWED: usize = 1000;

#[derive(Default)]
struct Shared {
    followed: BTreeSet<String>,
    /// The followed set changed since the thread last sent it.
    changed: bool,
    queue: VecDeque<Event>,
    connected: bool,
    /// Why the last connection failed, in words.
    problem: Option<String>,
}

struct Watcher {
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
}

fn watchers() -> &'static Mutex<BTreeMap<String, Watcher>> {
    static WATCHERS: OnceLock<Mutex<BTreeMap<String, Watcher>>> = OnceLock::new();
    WATCHERS.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whose stream it is: the open project's, or settings sync's own
/// (mitcad#1959), which runs whatever is open and whose events no window's
/// poll of its project takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watching {
    Project,
    Settings,
}

impl Watching {
    fn key(self, service: &Service) -> String {
        match self {
            Self::Project => service.address.clone(),
            Self::Settings => format!("{} settings", service.address),
        }
    }
}

/// Follows exactly `resources` (projects or files) on `service`; starts
/// the watcher when none runs. An empty set stops it.
pub fn watch(service: &Service, resources: &[String]) -> Result<()> {
    watch_for(Watching::Project, service, resources)
}

pub fn watch_for(whose: Watching, service: &Service, resources: &[String]) -> Result<()> {
    let key = whose.key(service);
    let mut all = lock(watchers());
    if resources.is_empty() {
        if let Some(watcher) = all.remove(&key) {
            watcher.stop.store(true, Ordering::SeqCst);
        }
        return Ok(());
    }
    let followed: BTreeSet<String> = resources.iter().take(MAX_FOLLOWED).cloned().collect();
    if let Some(watcher) = all.get(&key) {
        let mut shared = lock(&watcher.shared);
        if shared.followed != followed {
            shared.followed = followed;
            shared.changed = true;
        }
        return Ok(());
    }
    let shared = Arc::new(Mutex::new(Shared {
        followed,
        changed: true,
        ..Shared::default()
    }));
    let stop = Arc::new(AtomicBool::new(false));
    {
        let service = service.clone();
        let shared = Arc::clone(&shared);
        let stop = Arc::clone(&stop);
        std::thread::Builder::new()
            .name("MitCad Cloud events".to_owned())
            .spawn(move || run(&service, &shared, &stop))
            .map_err(|e| CloudError::io("cannot start the live events", &e))?;
    }
    all.insert(key, Watcher { shared, stop });
    Ok(())
}

/// What arrived since the last poll.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Polled {
    pub watching: bool,
    pub connected: bool,
    pub problem: Option<String>,
    pub events: Vec<Event>,
}

pub fn poll(service: &Service) -> Polled {
    poll_for(Watching::Project, service)
}

pub fn poll_for(whose: Watching, service: &Service) -> Polled {
    let all = lock(watchers());
    match all.get(&whose.key(service)) {
        Some(watcher) => {
            let mut shared = lock(&watcher.shared);
            Polled {
                watching: true,
                connected: shared.connected,
                problem: shared.problem.clone(),
                events: shared.queue.drain(..).collect(),
            }
        }
        None => Polled {
            watching: false,
            connected: false,
            problem: None,
            events: Vec::new(),
        },
    }
}

/// Stops the project's watcher.
pub fn stop(service: &Service) {
    stop_for(Watching::Project, service);
}

pub fn stop_for(whose: Watching, service: &Service) {
    if let Some(watcher) = lock(watchers()).remove(&whose.key(service)) {
        watcher.stop.store(true, Ordering::SeqCst);
    }
}

/// Stops every watcher of the service (sign-out, the application's end).
pub fn stop_all(service: &Service) {
    stop_for(Watching::Project, service);
    stop_for(Watching::Settings, service);
}

fn run(service: &Service, shared: &Arc<Mutex<Shared>>, stop: &AtomicBool) {
    let mut pause = Duration::from_secs(1);
    while !stop.load(Ordering::SeqCst) {
        let started = Instant::now();
        match connect(service) {
            Ok(mut socket) => {
                {
                    let mut state = lock(shared);
                    state.connected = true;
                    state.problem = None;
                    state.changed = true;
                }
                let ended = follow(&mut socket, shared, stop);
                lock(shared).connected = false;
                let _ = socket.close(None);
                if let Err(error) = ended {
                    lock(shared).problem = Some(error.message);
                }
            }
            Err(error) => {
                let mut state = lock(shared);
                state.connected = false;
                state.problem = Some(error.message);
                if matches!(error.class, ErrorClass::SignedOut | ErrorClass::SignInEnded) {
                    // Nothing to follow until the user signs in again.
                    return;
                }
            }
        }
        if started.elapsed() > Duration::from_secs(30) {
            pause = Duration::from_secs(1);
        }
        let until = Instant::now() + pause;
        while Instant::now() < until && !stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(100));
        }
        pause = (pause * 2).min(Duration::from_secs(60));
    }
}

fn follow(
    socket: &mut WebSocket<Stream>,
    shared: &Arc<Mutex<Shared>>,
    stop: &AtomicBool,
) -> Result<()> {
    let mut sent: BTreeSet<String> = BTreeSet::new();
    while !stop.load(Ordering::SeqCst) {
        let wanted = {
            let mut state = lock(shared);
            state.changed.then(|| {
                state.changed = false;
                state.followed.clone()
            })
        };
        if let Some(wanted) = wanted {
            let gone: Vec<&String> = sent.difference(&wanted).collect();
            let new: Vec<&String> = wanted.difference(&sent).collect();
            if !gone.is_empty() {
                send(socket, json!({"type": "unsubscribe", "resource_ids": gone}))?;
            }
            if !new.is_empty() {
                send(socket, json!({"type": "subscribe", "resource_ids": new}))?;
            }
            sent = wanted;
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                if let Ok(event) = serde_json::from_str::<Event>(text.as_str()) {
                    if event.kind == "subscribed" {
                        continue;
                    }
                    let mut state = lock(shared);
                    if state.queue.len() >= MAX_QUEUED {
                        state.queue.pop_front();
                    }
                    state.queue.push_back(event);
                }
            }
            Ok(Message::Close(_)) => return Ok(()),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                let _ = socket.flush();
            }
            Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => {
                return Ok(());
            }
            Err(e) => {
                return Err(CloudError::new(
                    ErrorClass::Network,
                    format!("the live events stopped: {e}"),
                ));
            }
        }
    }
    Ok(())
}

fn send(socket: &mut WebSocket<Stream>, value: serde_json::Value) -> Result<()> {
    socket
        .send(Message::Text(Utf8Bytes::from(value.to_string())))
        .map_err(|e| CloudError::new(ErrorClass::Network, format!("the live events stopped: {e}")))
}

/// A plain or TLS connection.
pub(crate) enum Stream {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(stream) => stream.read(buf),
            Stream::Tls(stream) => stream.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Stream::Plain(stream) => stream.write(buf),
            Stream::Tls(stream) => stream.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Stream::Plain(stream) => stream.flush(),
            Stream::Tls(stream) => stream.flush(),
        }
    }
}

fn tls_config() -> Result<Arc<ClientConfig>> {
    static ROOTS: OnceLock<RootCertStore> = OnceLock::new();
    let roots = ROOTS.get_or_init(|| {
        let mut roots = RootCertStore::empty();
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
        roots
    });
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| CloudError::new(ErrorClass::Network, e.to_string()))?
        .with_root_certificates(roots.clone())
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// Opens the event stream: a ticket, the TCP (and TLS) connection, the
/// HTTP upgrade checked, then WebSocket frames.
fn connect(service: &Service) -> Result<WebSocket<Stream>> {
    let ticket = session::with_api(service, |api| api.event_ticket())?;
    let url = service.events_url()?;
    let host = url
        .host_str()
        .ok_or_else(|| CloudError::invalid("no host in the MitCad Cloud address"))?
        .to_owned();
    let port = url.port_or_known_default().unwrap_or(443);
    let unreachable = |e: io::Error| {
        CloudError::new(ErrorClass::Network, "MitCad Cloud is not reachable")
            .with_detail(json!({"code": "network", "error": e.to_string()}))
    };
    let address = (host.trim_start_matches('[').trim_end_matches(']'), port)
        .to_socket_addrs()
        .map_err(unreachable)?
        .next()
        .ok_or_else(|| CloudError::new(ErrorClass::Network, "MitCad Cloud is not reachable"))?;
    let tcp = TcpStream::connect_timeout(&address, Duration::from_secs(10)).map_err(unreachable)?;
    tcp.set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(unreachable)?;
    let _ = tcp.set_nodelay(true);
    let mut stream = if url.scheme() == "wss" {
        let name = ServerName::try_from(host.clone())
            .map_err(|_| CloudError::invalid("not a host name"))?;
        let connection = ClientConnection::new(tls_config()?, name)
            .map_err(|e| CloudError::new(ErrorClass::Network, e.to_string()))?;
        Stream::Tls(Box::new(StreamOwned::new(connection, tcp)))
    } else {
        Stream::Plain(tcp)
    };
    let key = STANDARD.encode(crate::auth::random_bytes(16));
    let mut target = url.path().to_owned();
    target.push_str("?ticket=");
    target.push_str(&encode(&ticket.ticket));
    let host_header = match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.clone(),
    };
    write!(
        stream,
        "GET {target} HTTP/1.1\r\nHost: {host_header}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nUser-Agent: {user_agent}\r\nX-MitCad-App: {app}\r\n\r\n",
        user_agent = http::user_agent(),
        app = http::app_header_value(),
    )
    .map_err(unreachable)?;
    stream.flush().map_err(unreachable)?;
    // The answer's head, a byte at a time so that no frame after it is
    // read here.
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 16 * 1024 || stream.read(&mut byte).map_err(unreachable)? == 0 {
            return Err(CloudError::new(
                ErrorClass::Network,
                "MitCad Cloud closed the live events",
            ));
        }
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head);
    let status = head.split(' ').nth(1).unwrap_or("");
    if status == "401" {
        return Err(CloudError::new(
            ErrorClass::SignInEnded,
            "your MitCad Cloud sign-in has ended",
        ));
    }
    if status != "101" {
        return Err(CloudError::new(
            ErrorClass::Network,
            "MitCad Cloud did not open the live events",
        )
        .with_detail(json!({"status": status})));
    }
    let expected = accept_key(&key);
    let accepted = head.lines().any(|line| {
        line.split_once(':').is_some_and(|(name, value)| {
            name.trim().eq_ignore_ascii_case("sec-websocket-accept") && value.trim() == expected
        })
    });
    if !accepted {
        return Err(CloudError::new(
            ErrorClass::Network,
            "MitCad Cloud's live events answered wrongly",
        ));
    }
    if let Stream::Plain(tcp) = &stream {
        tcp.set_read_timeout(Some(Duration::from_millis(500)))
            .map_err(unreachable)?;
    }
    if let Stream::Tls(tls) = &stream {
        tls.sock
            .set_read_timeout(Some(Duration::from_millis(500)))
            .map_err(unreachable)?;
    }
    Ok(WebSocket::from_raw_socket(stream, Role::Client, None))
}

/// The `Sec-WebSocket-Accept` value of a key (RFC 6455, 4.2.2).
pub fn accept_key(key: &str) -> String {
    let mut context = ring::digest::Context::new(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY);
    context.update(key.as_bytes());
    context.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    STANDARD.encode(context.finish().as_ref())
}

#[cfg(test)]
mod tests {
    #[test]
    fn accept_key_is_rfc6455() {
        assert_eq!(
            super::accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }
}
