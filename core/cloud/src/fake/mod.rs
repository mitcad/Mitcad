// SPDX-License-Identifier: MIT
//! An in-process stand-in for the MitCad Cloud service, for tests only
//! (the crate's tests and `mitcad-cli cloud-test-server` for the UI
//! tests): the endpoints the client uses, as `api/openapi.yaml` describes
//! them, on 127.0.0.1 with HTTP/1.1 and one connection per request, the
//! state in memory.
//!
//! What it simplifies: the browser sign-in is approved at once for the
//! account [`World::sign_in_as`] names (no sign-in page); blobs are
//! uploaded through the API only;
//! quotas are per space. `/fake/…` (no sign-in) drives it from a test
//! script: another account saves, takes, asks for or releases a lock, gets a
//! role on a file (`lock-request`, `grant`, mitcad#6900), the service
//! goes offline or its storage fills up, or it leaves the edit locks'
//! releases without an answer (`hold-releases`, mitcad#6469) or the
//! designs' uploads (`hold-uploads`, mitcad#6484) or any request named by a
//! part of its method and path (`hold-answers`, mitcad#6498). The installed app as an identity
//! (mitcad-cloud#36): installation accounts made by a key behind a bot
//! check of a trivial difficulty, key sign-ins, notices and the one-time
//! web link (`world/identity.rs`). The community's gallery, public, the
//! fork into the caller's space (`world/community.rs`, mitcad#2335), and
//! publishing a project with its public page (mitcad#2363).
//! Renaming, moving, private projects, deleting and the caller's plan
//! (`world/spaces.rs`, mitcad#2336). The account's activity feed with its
//! read marks, `403 no_account` for the app's own identity and
//! `notification.created` to the account's event streams
//! (`world/activity.rs`, mitcad#2347). Tutorial courses with their
//! packages, hidden ones refused (`world/tutorials.rs`, mitcad#2401). The
//! links' hand-overs to the web page, without a sign-in
//! (`world/handoffs.rs`, mitcad#2460). A publication's MitCad files
//! opened without an account or a fork (`world/community_open.rs`,
//! mitcad#2983). Settings profiles with their computers, organization
//! profiles and locked keys (`world/sync.rs`, mitcad#1959).
//! A trial version's channel with its builds
//! (`world/trials.rs`, mitcad#5973).

mod http;
mod world;

use std::io::Write;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub use world::{
    Action, Rule, Trigger, World, seeded, seeded_activity, seeded_community, seeded_feedback,
    seeded_groups, seeded_groups_pro, seeded_instructions, seeded_journeys, seeded_libraries,
    seeded_library_versions, seeded_links, seeded_subscriber_libraries, seeded_sync,
    seeded_sync_second, seeded_trials, seeded_troubles,
};

use self::http::{Response, read_request};

/// The longest a held release or answer waits ([`World::hold_releases`],
/// [`World::hold_uploads`], [`World::hold_answers`]).
const HOLD_LIMIT: Duration = Duration::from_secs(60);

/// The fake service, serving until it is dropped.
pub struct FakeService {
    /// `http://127.0.0.1:<port>`.
    pub address: String,
    world: Arc<Mutex<World>>,
    stop: Arc<AtomicBool>,
}

impl FakeService {
    /// Serves `world` on a free port.
    pub fn start(world: World) -> Self {
        Self::start_on(world, 0).expect("a loopback port is free")
    }

    /// Serves `world` on `port` (0: a free one).
    pub fn start_on(mut world: World, port: u16) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let address = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
        // The address the app's key signs (mitcad-cloud#36).
        world.public_url = address.clone();
        let world = Arc::new(Mutex::new(world));
        let stop = Arc::new(AtomicBool::new(false));
        {
            let world = Arc::clone(&world);
            let stop = Arc::clone(&stop);
            std::thread::Builder::new()
                .name("fake MitCad Cloud".to_owned())
                .spawn(move || serve(&listener, &world, &stop))?;
        }
        Ok(Self {
            address,
            world,
            stop,
        })
    }

    pub fn world(&self) -> MutexGuard<'_, World> {
        self.world
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Serves until `stop` (mitcad-cli's server: until it is ended).
    pub fn wait(&self) {
        while !self.stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

impl Drop for FakeService {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // `serve` waits for a connection: one more lets it see the stop.
        let address = self.address.trim_start_matches("http://");
        if let Ok(address) = address.parse::<SocketAddr>() {
            let _ = TcpStream::connect_timeout(&address, Duration::from_secs(1));
        }
    }
}

/// Answers each connection on a thread of its own, until `stop` is set and
/// one more connection comes (`FakeService`'s drop makes it).
fn serve(listener: &TcpListener, world: &Arc<Mutex<World>>, stop: &Arc<AtomicBool>) {
    loop {
        let accepted = listener.accept();
        if stop.load(Ordering::SeqCst) {
            return;
        }
        match accepted {
            Ok((stream, _)) => {
                let world = Arc::clone(world);
                let stop = Arc::clone(stop);
                let _ = std::thread::Builder::new()
                    .name("fake MitCad Cloud request".to_owned())
                    .spawn(move || handle(stream, &world, &stop));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn lock(world: &Mutex<World>) -> MutexGuard<'_, World> {
    world
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn handle(mut stream: TcpStream, world: &Arc<Mutex<World>>, stop: &Arc<AtomicBool>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    // Offline: the connection is dropped without an answer, except for the
    // test script's own controls.
    if lock(world).is_offline() && !request.path.starts_with("/fake/") {
        return;
    }
    if request.path == "/api/v1/events"
        && request
            .header("upgrade")
            .is_some_and(|u| u.eq_ignore_ascii_case("websocket"))
    {
        world::events_connection(stream, &request, world, stop);
        return;
    }
    // A release that is slow to be answered (mitcad#6469): it waits outside
    // the world, which goes on answering the others.
    if request.method == "DELETE" && request.path.ends_with("/lock") {
        let since = Instant::now();
        while lock(world).hold_releases
            && !stop.load(Ordering::SeqCst)
            && since.elapsed() < HOLD_LIMIT
        {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    let response = lock(world).route(&request);
    // An upload whose answer is slow to come (mitcad#6484), or another
    // request (mitcad#6498): it is carried out, its sender does not know
    // yet.
    let since = Instant::now();
    while lock(world).holds_answer(&request.method, &request.path)
        && !stop.load(Ordering::SeqCst)
        && since.elapsed() < HOLD_LIMIT
        // A refusal is answered at once: on "saving needs the edit lock"
        // the client takes the lock and sends the version again.
        && response.status < 400
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    write_response(&mut stream, &response);
}

fn write_response(stream: &mut TcpStream, response: &Response) {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        reason(response.status),
        response.body.len()
    );
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&response.body);
    let _ = stream.flush();
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        302 => "Found",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        429 => "Too Many Requests",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        410 => "Gone",
        413 => "Content Too Large",
        423 => "Locked",
        503 => "Service Unavailable",
        _ => "Status",
    }
}
