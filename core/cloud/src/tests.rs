// SPDX-License-Identifier: MIT
//! The client against the in-process fake service (`fake`): sign-in,
//! browsing, working copies, saves and uploads (offline, a lost race, a
//! full storage), locks, rights, live events and B-rep blobs, through the
//! JSON commands the application uses.
//!
//! Each test's files go to a scratch folder of its own under
//! `build/test-scratch/cloud` ([`scratch`]), removed when the test ends,
//! also when it fails. Set `MITCAD_KEEP_TEST_SCRATCH=1` to keep a failed
//! test's folder for debugging (mitcad#5025).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::fake::{FakeService, seeded};
use crate::types::Role;

// Feedback and bug reports (mitcad#1961).
mod feedback;
// The installed app as an identity (mitcad-cloud#36).
mod identity;
// The community's gallery and the fork (mitcad#2335).
mod community;
// The spaces and reorganizing in them (mitcad#2336).
mod spaces;
// The account's activity (mitcad#2347).
mod activity;
// Publishing a project and its public page (mitcad#2363).
mod publish;
// The app's version and platform on every request (mitcad#2354).
mod app_identity;
// MitCad links (mitcad#2403).
mod links;
// Tutorial courses of MitCad Cloud and their links (mitcad#2401).
mod tutorials;
// The reporting limits, the vote limit and the question kind (mitcad#2725).
mod feedback_limits;
// The Community library: review, placement, the catalogue (mitcad#2776).
mod libraries;
// No chat conversation saved with a design is uploaded (mitcad#3289).
mod conversation;
// Open from the Community without an account or a fork (mitcad#2983).
mod community_open;

// The scratch folders' guard (mitcad#5025).
mod scratch_folders;
// Instructions for AI assistants in a published design (mitcad#5776).
mod instructions_5776;
// Settings sync: the catalogue against the application's sources, the
// merge, and computers on one profile (mitcad#1959).
mod settings_catalogue;
mod settings_merge;
mod settings_sync;
// Votes on and reports of Community components (mitcad#1962).
mod library_votes;
// A trial version's channel (mitcad#5973).
mod trials;
// MitCad's libraries for Pro and Enterprise subscribers (mitcad#6093).
mod subscriber_libraries;
// A design's 2D drafting goes with it and comes back (mitcad#6461).
mod drafting_6461;
// A project with a release marked moves whole (mitcad#6480).
mod releases_6480;
// An interrupted move with all saved history goes on (mitcad#6491).
mod history_6491;
// A transfer a closed window left to end by itself (mitcad#6484).
mod left_transfers;
// The reports, identities and downloads a closed window left (mitcad#6498).
mod left_tasks;
// A library got stays in the curated groups (mitcad#6930).
mod library_groups_6930;
// Files added to a sent report, an imported assembly's files (mitcad#7096).
mod feedback_files;
// Libraries and versions for a newer MitCad (mitcad#7272).
mod library_needs_7272;
// The piping libraries that the account may download (mitcad#7161).
mod piping_7161;

/// Where the tests' scratch folders are made: under the build folder,
/// never /tmp.
fn scratch_parent() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../build/test-scratch/cloud")
}

/// The environment variable that keeps a failed test's scratch folder for
/// debugging (any value but empty or `0`); without it every folder goes
/// when its guard drops, a failed assertion's too (mitcad#5025).
const KEEP_FAILED_SCRATCH: &str = "MITCAD_KEEP_TEST_SCRATCH";

/// A folder of the test's own under the build folder (never /tmp), named
/// `<name>-<process id>-<count>` and removed when the guard drops (at the
/// end of the test, also after a failed assertion; [`KEEP_FAILED_SCRATCH`]
/// keeps a failed test's). Its start removes the folders of the same name
/// left by earlier runs more than a day ago (a killed run's).
///
/// The guard derefs to the folder's path; [`Scratch::within`] points it
/// at a path inside the folder and still removes the whole folder. Keep
/// the guard bound for as long as the test uses the folder: a guard only
/// used as a temporary goes at the end of its statement.
pub(crate) fn scratch(name: &str) -> Scratch {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let parent = scratch_parent();
    let day_ago = std::time::SystemTime::now()
        .checked_sub(Duration::from_secs(24 * 60 * 60))
        .unwrap_or(std::time::UNIX_EPOCH);
    remove_stale_scratch(&parent, name, day_ago);
    let folder = parent.join(format!(
        "{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("scratch folder");
    Scratch {
        path: folder.clone(),
        folder,
    }
}

/// Whether `folder` is a scratch folder of `name`: `<name>-<digits>` or
/// `<name>-<digits>-<digits>` (the process id and the count; an older form
/// had the process id only).
fn is_scratch_of(folder: &str, name: &str) -> bool {
    let Some(numbers) = folder
        .strip_prefix(name)
        .and_then(|rest| rest.strip_prefix('-'))
    else {
        return false;
    };
    let parts: Vec<&str> = numbers.split('-').collect();
    (1..=2).contains(&parts.len())
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// Removes the scratch folders of `name` in `parent` last changed before
/// `older_than`; another name's folders and newer ones stay.
fn remove_stale_scratch(parent: &Path, name: &str, older_than: std::time::SystemTime) {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        if !file_name
            .to_str()
            .is_some_and(|folder| is_scratch_of(folder, name))
        {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|changed| changed < older_than);
        if stale {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Whether a dropping guard keeps its folder: only on a failed test
/// (`panicking`) and when [`KEEP_FAILED_SCRATCH`] asks for it.
fn keeps_scratch(panicking: bool) -> bool {
    panicking
        && std::env::var_os(KEEP_FAILED_SCRATCH)
            .is_some_and(|value| !value.is_empty() && value != "0")
}

/// A test's scratch folder, removed when the guard drops (see [`scratch`]).
pub(crate) struct Scratch {
    /// The folder made for the test, removed with all it holds.
    folder: PathBuf,
    /// The path the guard stands for: the folder or a path inside it.
    path: PathBuf,
}

impl Scratch {
    /// The same guard, standing for `relative` inside its folder (not
    /// made); the whole folder is still removed when it drops.
    pub(crate) fn within(mut self, relative: impl AsRef<Path>) -> Self {
        self.path = self.folder.join(relative);
        self
    }

    /// The same guard, standing for `path` (a path the test got for a
    /// path inside its folder, e.g. a working copy's root as the service
    /// answered it); the whole folder is still removed when it drops.
    fn standing_for(mut self, path: PathBuf) -> Self {
        self.path = path;
        self
    }

    /// The folder the guard removes.
    fn folder(&self) -> &Path {
        &self.folder
    }
}

impl std::ops::Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if keeps_scratch(std::thread::panicking()) {
            eprintln!(
                "{KEEP_FAILED_SCRATCH} is set: the failed test's folder {} is kept",
                self.folder.display()
            );
            return;
        }
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn cmd(command: Value) -> Value {
    serde_json::from_str(&crate::api::run(&command.to_string(), None)).expect("JSON answer")
}

fn ok(command: Value) -> Value {
    let answer = cmd(command.clone());
    assert!(answer["error"].is_null(), "{command} failed: {answer}");
    answer
}

/// The browser's part of a sign-in: the authorization address followed
/// to the loopback callback. The callback's request is sent when this
/// returns, so the sign-in's first look finds it; its answer is read on a
/// thread of its own.
fn browse_to(url: &str) {
    // The test's own client needs the provider the crate's client installs.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("client");
    let answer = client.get(url).send().expect("authorize");
    assert_eq!(answer.status().as_u16(), 302);
    let location = answer.headers()["location"].to_str().expect("location");
    let (host, target) = location
        .strip_prefix("http://")
        .and_then(|rest| rest.split_once('/'))
        .expect("the callback's address");
    let mut callback = TcpStream::connect(host).expect("the sign-in listens");
    callback
        .write_all(
            format!("GET /{target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .expect("the callback's request");
    std::thread::spawn(move || {
        let _ = callback.read_to_end(&mut Vec::new());
    });
}

/// Signs in to the fake as the account it approves; returns the first
/// refresh token.
fn sign_in(fake: &FakeService) -> String {
    let started = ok(json!({"cmd": "sign_in_start", "service": fake.address}));
    browse_to(started["url"].as_str().expect("url"));
    let done =
        ok(json!({"cmd": "sign_in_wait", "service": fake.address, "pending": started["pending"]}));
    assert!(done["account"]["display_name"].is_string(), "{done}");
    done["session"]["refresh_token"]
        .as_str()
        .expect("refresh token")
        .to_owned()
}

/// The project "Gearbox" opened into a new folder; its root (the guard
/// of the test's scratch folder, see [`scratch`]).
fn open_gearbox(fake: &FakeService, name: &str) -> Scratch {
    let browse = ok(json!({"cmd": "browse", "service": fake.address}));
    let space = browse["spaces"]
        .as_array()
        .expect("spaces")
        .iter()
        .find(|s| s["name"] == "Example Machines")
        .expect("organisation space")
        .clone();
    let folders = ok(json!({"cmd": "children", "service": fake.address, "id": space["root_id"]}));
    let folder = folders["items"][0]["id"].clone();
    let projects = ok(json!({"cmd": "children", "service": fake.address, "id": folder}));
    let project = projects["items"][0].clone();
    assert_eq!(project["name"], "Gearbox");
    let dir = scratch(name).within("Gearbox");
    let opened = ok(
        json!({"cmd": "open", "service": fake.address, "id": project["id"],
                           "dir": dir.to_string_lossy()}),
    );
    dir.standing_for(PathBuf::from(opened["root"].as_str().expect("root")))
}

fn versions_of(fake: &FakeService, name: &str) -> usize {
    let world = fake.world();
    let id = world
        .resources
        .values()
        .find(|r| r.kind == "file" && r.name == name)
        .map(|r| r.id.clone())
        .expect("file");
    world.versions.get(&id).map_or(0, Vec::len)
}

fn file_id(fake: &FakeService, name: &str) -> String {
    fake.world()
        .resources
        .values()
        .find(|r| r.kind == "file" && r.name == name)
        .map(|r| r.id.clone())
        .expect("file")
}

fn ben(fake: &FakeService) -> String {
    fake.world()
        .account_by_email("ben@example.invalid")
        .expect("Ben")
        .id
        .clone()
}

fn edit(root: &Path, path: &str, text: &str) {
    let full = root.join(path);
    let mut design: Value =
        serde_json::from_slice(&std::fs::read(&full).expect("design")).expect("JSON");
    design["comment_for_test"] = json!(text);
    std::fs::write(full, design.to_string()).expect("write");
}

fn save_upload(root: &Path, path: &str) -> Value {
    ok(json!({"cmd": "save", "root": root.to_string_lossy(), "paths": [path]}));
    ok(json!({"cmd": "upload", "root": root.to_string_lossy()}))
}

#[test]
fn sign_in_with_pkce_and_loopback() {
    let fake = FakeService::start(seeded());
    let refresh = sign_in(&fake);
    assert!(!refresh.is_empty());
    let session = ok(json!({"cmd": "session", "service": fake.address}));
    assert_eq!(session["signed_in"], true);
    assert_eq!(session["account"]["display_name"], "Ada Example");
    // The token request carried the verifier the challenge was made of.
    assert!(
        fake.world()
            .log
            .iter()
            .any(|line| line == "POST /api/v1/oauth/token")
    );
    ok(json!({"cmd": "sign_out", "service": fake.address}));
    let after = ok(json!({"cmd": "session", "service": fake.address}));
    assert_eq!(after["signed_in"], false);
    let refused = cmd(json!({"cmd": "browse", "service": fake.address}));
    assert_eq!(refused["error"]["class"], "signed_out");
}

#[test]
fn refresh_tokens_rotate_and_reuse_ends_the_sign_in() {
    let fake = FakeService::start(seeded());
    let first = sign_in(&fake);
    fake.world().expire_access_tokens();
    // The 401 refreshes once and the call goes through; the new refresh
    // token comes with the answer, with a higher generation.
    let browse = ok(json!({"cmd": "browse", "service": fake.address}));
    let second = browse["session"]["refresh_token"]
        .as_str()
        .expect("rotated")
        .to_owned();
    assert_ne!(first, second);
    assert_eq!(browse["session"]["generation"], 2);
    // The application's next start resumes with the newest token.
    let resumed = ok(json!({"cmd": "resume", "service": fake.address, "refresh_token": second}));
    assert_eq!(resumed["account"]["display_name"], "Ada Example");
    // A used token is refused, and its reuse ends the whole chain.
    let reused = cmd(json!({"cmd": "resume", "service": fake.address, "refresh_token": first}));
    assert_eq!(reused["error"]["class"], "sign_in_ended");
    fake.world().expire_access_tokens();
    let ended = cmd(json!({"cmd": "browse", "service": fake.address}));
    assert_eq!(ended["error"]["class"], "sign_in_ended", "{ended}");
}

#[test]
fn open_fetches_readable_files_and_hides_restricted_ones() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "open");
    assert!(root.join("housing.mitcad").is_file());
    assert!(root.join("shaft.mitcad").is_file());
    assert!(root.join(".mitcad/project.json").is_file());
    assert!(
        !root.join("motor-mount.mitcad").exists(),
        "Restricted: not fetched"
    );
    let status = ok(json!({"cmd": "status", "root": root.to_string_lossy()}));
    // A Restricted file the user cannot read is not even listed.
    assert_eq!(status["no_access"], json!([]));
    assert_eq!(status["space"]["name"], "Example Machines");
    assert_eq!(status["role"], "editor");
    assert_eq!(status["waiting_files"], 0);
    let file =
        ok(json!({"cmd": "file", "root": root.to_string_lossy(), "path": "motor-mount.mitcad"}));
    assert_eq!(file["no_access"], false);
    assert_eq!(file["in_cloud"], false);
    let housing = ok(
        json!({"cmd": "file", "root": root.join("housing.mitcad").to_string_lossy(),
                            "path": root.join("housing.mitcad").to_string_lossy()}),
    );
    assert_eq!(housing["in_cloud"], true);
    assert_eq!(housing["number"], 1);
    assert_eq!(housing["author_name"], "Ben Example");
    // Opening again into the same folder only brings it up to date.
    let again = ok(json!({"cmd": "open", "service": fake.address,
                          "id": status["project"]["id"], "dir": root.to_string_lossy()}));
    assert_eq!(again["pulled"]["added"], json!([]));
    // The Projects panel's row: the designs with the versions held.
    let tree = ok(json!({"cmd": "project_tree", "root": root.to_string_lossy()}));
    assert_eq!(tree["kind"], "mitcad_cloud");
    assert_eq!(tree["display_name"], "Gearbox");
    assert_eq!(tree["mitcad_cloud"]["space"], "Example Machines");
    let paths: Vec<&str> = tree["designs"]
        .as_array()
        .expect("designs")
        .iter()
        .filter_map(|d| d["path"].as_str())
        .collect();
    assert_eq!(paths, ["housing.mitcad", "shaft.mitcad"]);
    assert_eq!(tree["designs"][0]["recorded"], true);
    assert_eq!(tree["designs"][0]["changed"], false);
    assert_eq!(tree["designs"][0]["version"]["number"], 1);
    assert_eq!(
        tree["designs"][0]["version"]["author"]["name"],
        "Ben Example"
    );
    assert!(tree["designs"][0]["version"]["time"].is_i64());
    // Designs untouched since an earlier read are not read again
    // (mitcad#6128); written long enough ago for their times to tell.
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    for design in ["housing.mitcad", "shaft.mitcad"] {
        std::fs::File::options()
            .write(true)
            .open(root.join(design))
            .and_then(|file| file.set_modified(hour_ago))
            .expect("the file's time");
    }
    let row = || ok(json!({"cmd": "project_tree", "root": root.to_string_lossy()}));
    assert_eq!(row()["read"]["files"], 2);
    let again = row();
    assert_eq!(again["read"]["files"], 0);
    assert_eq!(again["designs"][0]["changed"], false);
    assert_eq!(again["designs"][1]["changed"], false);
    edit(&root, "housing.mitcad", "changed");
    let changed = row();
    assert_eq!(changed["designs"][0]["changed"], true);
    assert_eq!(changed["designs"][1]["changed"], false);
    assert_eq!(changed["read"]["files"], 1);
}

#[test]
fn links_to_files_without_access_are_reported() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "links");
    // A file listed without access (as a service shows one that is not
    // Restricted but not readable either).
    let state_file = root.join(crate::workcopy::STATE_FILE);
    let mut state: Value =
        serde_json::from_slice(&std::fs::read(&state_file).expect("state")).expect("JSON");
    state["no_access"] = json!({"parts/secret.mitcad": "00000000-0000-4000-8000-0000000000ff"});
    std::fs::write(&state_file, state.to_string()).expect("state");
    let mut design: Value =
        serde_json::from_slice(&std::fs::read(root.join("housing.mitcad")).expect("design"))
            .expect("JSON");
    design["links_for_test"] = json!([{"path": "./parts/../parts/secret.mitcad", "digest": "x"},
                                      {"path": "shaft.mitcad", "digest": "y"},
                                      {"path": "../outside.mitcad", "digest": "z"}]);
    std::fs::write(root.join("housing.mitcad"), design.to_string()).expect("write");
    let linking =
        ok(json!({"cmd": "file", "root": root.to_string_lossy(), "path": "housing.mitcad"}));
    assert_eq!(linking["linked_no_access"], json!(["parts/secret.mitcad"]));
}

#[test]
fn a_save_uploads_a_new_version_taking_the_lock() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "save");
    edit(&root, "housing.mitcad", "mine");
    let answer = save_upload(&root, "housing.mitcad");
    assert_eq!(
        answer["uploaded"]["sent"],
        json!(["housing.mitcad"]),
        "{answer}"
    );
    assert_eq!(answer["status"]["waiting_files"], 0);
    assert!(answer["status"]["last_upload"].is_u64());
    assert_eq!(versions_of(&fake, "housing.mitcad"), 2);
    let id = file_id(&fake, "housing.mitcad");
    assert!(
        fake.world().locks.contains_key(&id),
        "saving took the edit lock"
    );
    // The same content again is no new save.
    let again =
        ok(json!({"cmd": "save", "root": root.to_string_lossy(), "paths": ["housing.mitcad"]}));
    assert_eq!(again["queued"], json!([]));
}

#[test]
fn offline_saves_wait_and_upload_later() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "offline");
    fake.world().offline = true;
    edit(&root, "housing.mitcad", "on a train");
    ok(json!({"cmd": "save", "root": root.to_string_lossy(), "paths": ["housing.mitcad"]}));
    edit(&root, "housing.mitcad", "on a train, again");
    ok(json!({"cmd": "save", "root": root.to_string_lossy(), "paths": ["housing.mitcad"]}));
    edit(&root, "shaft.mitcad", "also");
    let answer = save_upload(&root, "shaft.mitcad");
    assert_eq!(
        answer["uploaded"]["stopped"]["class"], "network",
        "{answer}"
    );
    assert_eq!(answer["status"]["waiting_files"], 2);
    assert_eq!(answer["status"]["waiting_saves"], 3);
    assert_eq!(answer["status"]["last_failure"], "network");
    fake.world().offline = false;
    let later = ok(json!({"cmd": "upload", "root": root.to_string_lossy()}));
    assert_eq!(later["status"]["waiting_files"], 0, "{later}");
    assert_eq!(
        versions_of(&fake, "housing.mitcad"),
        2,
        "one version for the waiting saves"
    );
    assert_eq!(versions_of(&fake, "shaft.mitcad"), 2);
}

#[test]
fn a_lost_race_waits_for_the_choice() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "race");
    let id = file_id(&fake, "housing.mitcad");
    let ben = ben(&fake);
    fake.world().put_version(
        &id,
        &ben,
        b"{\"format\":\"mitcad\",\"version\":3,\"theirs\":1}",
        &[],
    );
    edit(&root, "housing.mitcad", "mine");
    let answer = save_upload(&root, "housing.mitcad");
    assert_eq!(
        answer["uploaded"]["held"],
        json!(["housing.mitcad"]),
        "{answer}"
    );
    let waiting = &answer["status"]["waiting"][0];
    assert_eq!(waiting["state"], "conflict");
    assert_eq!(waiting["newer"]["author_name"], "Ben Example");
    assert_eq!(waiting["newer"]["number"], 2);
    assert_eq!(answer["status"]["needs_choice"], 1);
    // Keep mine as the newest: uploaded on Ben's version.
    ok(
        json!({"cmd": "resolve", "root": root.to_string_lossy(), "path": "housing.mitcad", "choice": "keep_mine"}),
    );
    let sent = ok(json!({"cmd": "upload", "root": root.to_string_lossy()}));
    assert_eq!(
        sent["uploaded"]["sent"],
        json!(["housing.mitcad"]),
        "{sent}"
    );
    assert_eq!(versions_of(&fake, "housing.mitcad"), 3);
}

#[test]
fn take_theirs_keeps_mine_as_a_copy_and_save_copy_adds_a_file() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "theirs");
    let ben = ben(&fake);
    let theirs = b"{\"format\":\"mitcad\",\"version\":3,\"theirs\":1}";
    for name in ["housing.mitcad", "shaft.mitcad"] {
        let id = file_id(&fake, name);
        fake.world().put_version(&id, &ben, theirs, &[]);
        edit(&root, name, "mine");
        save_upload(&root, name);
    }
    // A design of a project the user edits can be saved as a second one.
    let status = ok(json!({"cmd": "status", "root": root.to_string_lossy()}));
    for held in status["waiting"].as_array().expect("waiting") {
        assert_eq!(held["state"], "conflict", "{status}");
        assert_eq!(held["can_save_copy"], true, "{status}");
    }
    let taken = ok(
        json!({"cmd": "resolve", "root": root.to_string_lossy(), "path": "housing.mitcad",
                          "choice": "take_theirs"}),
    );
    assert_eq!(
        std::fs::read(root.join("housing.mitcad")).expect("theirs"),
        theirs
    );
    let copy = taken["resolved"]["copy"].as_str().expect("copy");
    assert!(
        copy.starts_with(".mitcad/local/cloud-copies/housing "),
        "{copy}"
    );
    assert!(
        std::fs::read_to_string(root.join(copy))
            .expect("mine")
            .contains("mine")
    );
    let copied = ok(
        json!({"cmd": "resolve", "root": root.to_string_lossy(), "path": "shaft.mitcad",
                           "choice": "save_copy"}),
    );
    assert_eq!(copied["resolved"]["copy"], "shaft (mine).mitcad");
    assert_eq!(copied["resolved"]["choice"], "save_copy");
    assert_eq!(
        std::fs::read(root.join("shaft.mitcad")).expect("theirs"),
        theirs
    );
    let sent = ok(json!({"cmd": "upload", "root": root.to_string_lossy()}));
    assert_eq!(
        sent["uploaded"]["sent"],
        json!(["shaft (mine).mitcad"]),
        "{sent}"
    );
    assert_eq!(versions_of(&fake, "shaft (mine).mitcad"), 1);
}

#[test]
fn a_full_storage_keeps_the_save_local() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "quota");
    for space in &mut fake.world().spaces {
        space.limit = Some(10);
    }
    edit(&root, "housing.mitcad", "too big now");
    let answer = save_upload(&root, "housing.mitcad");
    assert_eq!(
        answer["uploaded"]["stopped"]["class"], "quota_exceeded",
        "{answer}"
    );
    assert_eq!(answer["status"]["waiting"][0]["state"], "quota_full");
    assert_eq!(answer["status"]["last_failure"], "quota_exceeded");
    for space in &mut fake.world().spaces {
        space.limit = None;
    }
    // The next save (or Retry Now) tries again.
    let later = save_upload(&root, "housing.mitcad");
    assert_eq!(later["status"]["waiting_files"], 0, "{later}");
}

#[test]
fn locks_requests_and_take_over() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "locks");
    let id = file_id(&fake, "housing.mitcad");
    let ben = ben(&fake);
    fake.world().take_lock(&id, &ben);
    let state =
        ok(json!({"cmd": "lock", "root": root.to_string_lossy(), "path": "housing.mitcad"}));
    assert_eq!(state["lock_state"]["lock"]["holder_name"], "Ben Example");
    assert_eq!(state["mine"], false);
    assert_eq!(state["role"], "editor");
    let refused = cmd(
        json!({"cmd": "lock_acquire", "root": root.to_string_lossy(), "path": "housing.mitcad"}),
    );
    assert_eq!(refused["error"]["class"], "locked");
    // A save meanwhile waits as locked, naming the holder.
    edit(&root, "housing.mitcad", "mine");
    let held = save_upload(&root, "housing.mitcad");
    assert_eq!(held["status"]["waiting"][0]["state"], "locked", "{held}");
    assert_eq!(held["status"]["waiting"][0]["holder"], "Ben Example");
    // Ask to Edit: Ben sees the request; he releases; Ada takes it.
    let asked = ok(
        json!({"cmd": "lock_request", "root": root.to_string_lossy(), "path": "housing.mitcad",
                          "message": "May I?"}),
    );
    assert_eq!(
        asked["lock_state"]["requests"][0]["requester_name"],
        "Ada Example"
    );
    fake.world().release(&id);
    let mine = ok(
        json!({"cmd": "lock_acquire", "root": root.to_string_lossy(), "path": "housing.mitcad"}),
    );
    assert_eq!(mine["mine"], true);
    assert!(
        mine["lock_state"]["requests"]
            .as_array()
            .expect("requests")
            .is_empty()
    );
    // The waiting save goes on its next try.
    ok(json!({"cmd": "save", "root": root.to_string_lossy(), "paths": ["housing.mitcad"]}));
    let sent = ok(json!({"cmd": "upload", "root": root.to_string_lossy()}));
    assert_eq!(sent["status"]["waiting_files"], 0, "{sent}");
    ok(json!({"cmd": "lock_release", "root": root.to_string_lossy(), "path": "housing.mitcad"}));
    assert!(!fake.world().locks.contains_key(&id));
    // Ada is no Manager: she cannot take over Ben's lock.
    fake.world().take_lock(&id, &ben);
    let take_over = cmd(
        json!({"cmd": "lock_take_over", "root": root.to_string_lossy(), "path": "housing.mitcad"}),
    );
    assert_eq!(take_over["error"]["class"], "forbidden");
}

/// Waits until the client's event stream is open and the service has its
/// subscription to `id`, so that it hears of every change from then on.
fn wait_for_stream(fake: &FakeService, id: &str, deadline: Instant) {
    let connected = || {
        ok(json!({"cmd": "events", "service": fake.address}))["connected"]
            .as_bool()
            .unwrap_or(false)
    };
    while !connected() || !fake.world().follows(id) {
        assert!(Instant::now() < deadline, "the event stream did not open");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn live_events_tell_of_new_versions_and_locks() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "events");
    let status = ok(json!({"cmd": "status", "root": root.to_string_lossy()}));
    let project = status["project"]["id"].as_str().expect("id").to_owned();
    ok(json!({"cmd": "watch", "service": fake.address, "resource_ids": [project]}));
    let deadline = Instant::now() + Duration::from_secs(10);
    wait_for_stream(&fake, &project, deadline);
    let id = file_id(&fake, "housing.mitcad");
    let ben = ben(&fake);
    fake.world()
        .put_version(&id, &ben, b"{\"format\":\"mitcad\",\"version\":3}", &[]);
    fake.world().take_lock(&id, &ben);
    let mut kinds = Vec::new();
    while kinds.len() < 2 && Instant::now() < deadline {
        let polled = ok(json!({"cmd": "events", "service": fake.address}));
        for event in polled["events"].as_array().into_iter().flatten() {
            assert_eq!(event["resource_id"], json!(id));
            kinds.push(event["type"].as_str().unwrap_or("").to_owned());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(kinds, ["version.created", "lock.acquired"]);
    // A new version of a file without local changes is pulled.
    let pulled = ok(json!({"cmd": "pull", "root": root.to_string_lossy()}));
    assert_eq!(pulled["pulled"]["updated"], json!(["housing.mitcad"]));
    ok(json!({"cmd": "unwatch", "service": fake.address}));
}

#[test]
fn rights_show_who_and_why_and_managers_add_grants() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "rights");
    let access =
        ok(json!({"cmd": "access", "root": root.to_string_lossy(), "path": "housing.mitcad"}));
    assert_eq!(access["role"], "editor");
    assert_eq!(access["can_manage"], false);
    let names: Vec<&str> = access["access"]["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter_map(|e| e["subject_name"].as_str())
        .collect();
    assert_eq!(names, ["Ada Example", "Ben Example"]);
    let refused = cmd(
        json!({"cmd": "grant_add", "root": root.to_string_lossy(), "path": "housing.mitcad",
                             "email": "ben@example.invalid", "role": "reader"}),
    );
    assert_eq!(refused["error"]["class"], "forbidden");
    // Ben, a Manager, grants Ada Editor on the Restricted file.
    let ben = ben(&fake);
    fake.world().sign_in_as = ben;
    sign_in(&fake);
    let ben_root = open_gearbox(&fake, "rights-ben");
    assert!(ben_root.join("motor-mount.mitcad").is_file());
    let granted = ok(
        json!({"cmd": "grant_add", "root": ben_root.to_string_lossy(), "path": "motor-mount.mitcad",
                            "email": "ada@example.invalid", "role": "editor"}),
    );
    assert_eq!(granted["grant"]["role"], "editor");
    let id = file_id(&fake, "motor-mount.mitcad");
    let ada = fake
        .world()
        .account_by_email("ada@example.invalid")
        .expect("Ada")
        .id
        .clone();
    assert_eq!(fake.world().role(&ada, &id), Some(Role::Editor));
    let managed = ok(
        json!({"cmd": "access", "root": ben_root.to_string_lossy(), "path": "motor-mount.mitcad"}),
    );
    assert_eq!(managed["can_manage"], true);
    assert_eq!(managed["grants"].as_array().map(Vec::len), Some(2));
    let grant = granted["grant"]["id"].clone();
    ok(
        json!({"cmd": "grant_remove", "root": ben_root.to_string_lossy(), "path": "motor-mount.mitcad", "grant_id": grant}),
    );
    assert_eq!(fake.world().role(&ada, &id), None);
}

#[test]
fn b_rep_files_go_as_blob_references() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "brep");
    let data = b"DBRep_DrawableShape fake body".repeat(20);
    let name = mitcad_model::Sha256::of(&data);
    let stored = miniz_oxide::deflate::compress_to_vec_zlib(&data, 6);
    let relative = mitcad_model::file::brep_path(&name);
    std::fs::create_dir_all(root.join(&relative).parent().expect("folder")).expect("store");
    std::fs::write(root.join(&relative), &stored).expect("B-rep file");
    let mut design: Value =
        serde_json::from_str(&mitcad_model::file::empty_design()).expect("design");
    design["features"] =
        json!([{"type": "base", "bodies": [{"brep": {"sha256": name.to_string()}}]}]);
    std::fs::create_dir_all(root.join("parts")).expect("folder");
    std::fs::write(root.join("parts/body.mitcad"), design.to_string()).expect("design");
    let sent = save_upload(&root, "parts/body.mitcad");
    assert_eq!(
        sent["uploaded"]["sent"],
        json!(["parts/body.mitcad"]),
        "{sent}"
    );
    let id = file_id(&fake, "parts/body.mitcad");
    let refs = fake.world().versions[&id][0].refs.clone();
    assert_eq!(
        refs,
        [(crate::workcopy::sha256_hex(&stored), stored.len() as u64)]
    );
    // Another computer gets the design and its B-rep file at its name.
    let other = open_gearbox(&fake, "brep-other");
    assert_eq!(
        std::fs::read(other.join(&relative)).expect("fetched B-rep"),
        stored
    );
    // A design whose B-rep file is missing is refused before upload.
    std::fs::remove_file(root.join(&relative)).expect("removed");
    edit(&root, "parts/body.mitcad", "changed");
    let refused = save_upload(&root, "parts/body.mitcad");
    assert_eq!(
        refused["uploaded"]["stopped"]["class"], "invalid",
        "{refused}"
    );
    assert_eq!(refused["status"]["waiting_files"], 1);
}

#[test]
fn a_file_shared_alone_opens_read_only() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let browse = ok(json!({"cmd": "browse", "service": fake.address}));
    let shared = browse["shared"].as_array().expect("shared");
    assert_eq!(shared.len(), 1);
    assert_eq!(shared[0]["name"], "clamp.mitcad");
    assert_eq!(shared[0]["access"], "reader");
    let dir = scratch("shared").within("clamp");
    let opened = ok(
        json!({"cmd": "open", "service": fake.address, "id": shared[0]["id"],
                           "dir": dir.to_string_lossy()}),
    );
    let root = PathBuf::from(opened["root"].as_str().expect("root"));
    assert!(root.join("clamp.mitcad").is_file());
    assert_eq!(opened["status"]["role"], "reader");
    edit(&root, "clamp.mitcad", "not allowed");
    let answer = save_upload(&root, "clamp.mitcad");
    assert_eq!(
        answer["status"]["waiting"][0]["state"], "forbidden",
        "{answer}"
    );
    // Beside a file shared alone no second one can be saved (mitcad#6664).
    assert_eq!(
        answer["status"]["waiting"][0]["can_save_copy"], false,
        "{answer}"
    );
    // Kept on this computer only, the folder takes the service's file;
    // asked for a second file all the same, the same is done.
    for choice in ["keep_local", "save_copy"] {
        edit(&root, "clamp.mitcad", choice);
        save_upload(&root, "clamp.mitcad");
        let kept = ok(
            json!({"cmd": "resolve", "root": root.to_string_lossy(), "path": "clamp.mitcad",
                   "choice": choice}),
        );
        assert_eq!(kept["resolved"]["choice"], "keep_local", "{kept}");
        assert!(
            kept["resolved"]["copy"]
                .as_str()
                .expect("copy")
                .starts_with(".mitcad/local/cloud-copies/")
        );
        assert_eq!(kept["status"]["waiting_files"], 0);
    }
}

#[test]
fn a_new_project_and_a_moved_one() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let browse = ok(json!({"cmd": "browse", "service": fake.address}));
    let personal = browse["spaces"][0]["root_id"].clone();
    let dir = scratch("new").within("Desk lamp");
    let made = ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                         "name": "Desk lamp", "dir": dir.to_string_lossy(), "license": "CC-BY-4.0"}),
    );
    assert_eq!(
        made["uploaded"]["sent"],
        json!([".mitcad/project.json"]),
        "{made}"
    );
    assert_eq!(made["status"]["license"], "CC-BY-4.0");
    // The service keeps the licence (`licence`, an SPDX id).
    assert_eq!(made["project"]["licence"], "CC-BY-4.0");
    let id = made["project"]["id"].as_str().expect("id").to_owned();
    assert_eq!(
        fake.world().resources[&id].licence.as_deref(),
        Some("CC-BY-4.0")
    );
    assert!(fake.world().state_has_project("Desk lamp"));
    // A local project moved: its files are uploaded, the store is not.
    let local = scratch("move").within("Bracket");
    std::fs::create_dir_all(local.join(".mitcad/brep")).expect("store");
    std::fs::write(
        local.join(".mitcad/project.json"),
        "{\"format\": \"mitcad-project\", \"version\": 1}\n",
    )
    .expect("marker");
    std::fs::write(
        local.join("bracket.mitcad"),
        mitcad_model::file::empty_design(),
    )
    .expect("design");
    std::fs::write(local.join(".mitcad/brep/stray.zlib"), b"x").expect("stray");
    let moved = ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                          "name": "Bracket", "dir": local.to_string_lossy(), "upload_existing": true}),
    );
    assert_eq!(
        moved["uploaded"]["sent"],
        json!([".mitcad/project.json", "bracket.mitcad"]),
        "{moved}"
    );
    // Moved with "source": the local folder stays, the copy is uploaded.
    let source = scratch("move-source").within("Bracket");
    std::fs::create_dir_all(source.join(".mitcad/brep")).expect("store");
    for name in [
        ".mitcad/project.json",
        "bracket.mitcad",
        ".mitcad/brep/stray.zlib",
    ] {
        std::fs::copy(local.join(name), source.join(name)).expect("copied");
    }
    let local = source;
    let copy = scratch("move-copy").within("Bracket copy");
    let moved_copy = ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                               "name": "Bracket 2", "dir": copy.to_string_lossy(),
                               "source": local.to_string_lossy()}),
    );
    assert_eq!(
        moved_copy["uploaded"]["sent"],
        json!([".mitcad/project.json", "bracket.mitcad"]),
        "{moved_copy}"
    );
    assert!(
        copy.join(".mitcad/brep/stray.zlib").is_file(),
        "the B-rep store is copied"
    );
    assert!(
        !local.join(".mitcad/local/cloud.json").exists(),
        "the local folder stays as it was"
    );
    // A name taken in the space is refused.
    let taken = cmd(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                           "name": "Bracket", "dir": scratch("taken").within("x").to_string_lossy()}),
    );
    assert_eq!(taken["error"]["class"], "name_taken");
}

#[test]
fn the_journeys_scenario_reacts_as_the_other_account() {
    let fake = FakeService::start(crate::fake::seeded_journeys());
    sign_in(&fake);
    let root = open_gearbox(&fake, "scenario");
    let id = file_id(&fake, "shaft.mitcad");
    edit(&root, "shaft.mitcad", "mine");
    let sent = save_upload(&root, "shaft.mitcad");
    assert_eq!(sent["uploaded"]["sent"], json!(["shaft.mitcad"]), "{sent}");
    // Ada's first version: Ben takes the lock.
    let state = ok(json!({"cmd": "lock", "root": root.to_string_lossy(), "path": "shaft.mitcad"}));
    assert_eq!(state["lock_state"]["lock"]["holder_name"], "Ben Example");
    assert_eq!(state["mine"], false);
    // Ask to Edit: Ben releases it.
    ok(json!({"cmd": "lock_request", "root": root.to_string_lossy(), "path": "shaft.mitcad"}));
    assert!(!fake.world().locks.contains_key(&id));
    let mine =
        ok(json!({"cmd": "lock_acquire", "root": root.to_string_lossy(), "path": "shaft.mitcad"}));
    assert_eq!(mine["mine"], true);
}

#[test]
fn a_moved_project_takes_its_saved_history_along() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let browse = ok(json!({"cmd": "browse", "service": fake.address}));
    let personal = browse["spaces"][0]["root_id"].clone();
    // A local project with three saved versions of its design (the second
    // with a B-rep file) and an unsaved change.
    let source = scratch("history-source").within("Lamp");
    let author = mitcad_vcs::Identity::new("Ada Example", "ada@example.invalid").expect("author");
    let (repo, _) = mitcad_vcs::ProjectRepo::init(&source, Some(&author)).expect("project");
    let design = source.join("lamp.mitcad");
    let data = b"DBRep_DrawableShape lamp body".repeat(20);
    let name = mitcad_model::Sha256::of(&data);
    let stored = miniz_oxide::deflate::compress_to_vec_zlib(&data, 6);
    let brep = source.join(mitcad_model::file::brep_path(&name));
    for (step, text) in ["one", "two", "three"].iter().enumerate() {
        let mut doc: Value =
            serde_json::from_str(&mitcad_model::file::empty_design()).expect("design");
        doc["comment_for_test"] = json!(text);
        if step == 1 {
            std::fs::create_dir_all(brep.parent().expect("store")).expect("store");
            std::fs::write(&brep, &stored).expect("B-rep file");
            doc["features"] =
                json!([{"type": "base", "bodies": [{"brep": {"sha256": name.to_string()}}]}]);
        }
        std::fs::write(&design, doc.to_string()).expect("design");
        repo.commit(
            std::slice::from_ref(&design),
            &format!("Version {text}"),
            &author,
        )
        .expect("commit");
    }
    edit(&source, "lamp.mitcad", "not saved as a version");
    let dir = scratch("history-copy").within("Lamp");
    let moved = ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                          "name": "Lamp", "dir": dir.to_string_lossy(), "source": source.to_string_lossy(),
                          "history": "all", "licence": "CC-BY-SA-4.0"}),
    );
    // The design's three saved versions (and the project files' own),
    // then the unsaved change as the design's fourth.
    assert!(
        moved["history_versions"].as_u64().expect("count") >= 3,
        "{moved}"
    );
    assert_eq!(versions_of(&fake, "lamp.mitcad"), 4);
    assert_eq!(moved["uploaded"]["sent"], json!(["lamp.mitcad"]), "{moved}");
    let id = file_id(&fake, "lamp.mitcad");
    let world = fake.world();
    let versions = &world.versions[&id];
    assert_eq!(
        versions[1].refs,
        [(crate::workcopy::sha256_hex(&stored), stored.len() as u64)]
    );
    assert!(versions[0].refs.is_empty());
    drop(world);
    assert_eq!(moved["project"]["licence"], "CC-BY-SA-4.0");
    // A licence the service does not take is refused in words.
    let refused = cmd(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                             "name": "Lamp 2", "dir": scratch("history-refused").within("x").to_string_lossy(),
                             "licence": "cc-by-nd-4.0"}),
    );
    assert_eq!(refused["error"]["class"], "bad_request");
    assert_eq!(
        refused["error"]["message"],
        "MitCad Cloud does not take that license"
    );
}

/// The names of the files the fake service holds in the project `project`.
fn project_files(fake: &FakeService, project: &str) -> Vec<String> {
    let world = fake.world();
    let mut names: Vec<String> = world
        .resources
        .values()
        .filter(|r| r.kind == "file" && r.parent.as_deref() == Some(project))
        .map(|r| r.name.clone())
        .collect();
    names.sort();
    names
}

// Move to MitCad Cloud takes the designs only (mitcad#2467): the newest
// versions and all saved history alike; `.gitignore`, `.gitattributes`,
// `.gitkeep` and other files stay on this computer; a project without a
// design is refused before anything is made.
#[test]
fn a_moved_project_takes_its_designs_only() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let browse = ok(json!({"cmd": "browse", "service": fake.address}));
    let personal = browse["spaces"][0]["root_id"].clone();
    // A project with a design at its top, one in a folder and other files,
    // its versions in git (the design and a note saved together).
    let source = scratch("designs-only-source").within("Lamp");
    let author = mitcad_vcs::Identity::new("Ada Example", "ada@example.invalid").expect("author");
    let (repo, _) = mitcad_vcs::ProjectRepo::init(&source, Some(&author)).expect("project");
    std::fs::create_dir_all(source.join("parts")).expect("folder");
    let files = [
        ("lamp.mitcad", mitcad_model::file::empty_design()),
        ("parts/shade.mitcad", mitcad_model::file::empty_design()),
        (".gitignore", "build/\n".to_owned()),
        (".gitattributes", "*.mitcad text\n".to_owned()),
        ("parts/.gitkeep", String::new()),
        ("notes.txt", "a note\n".to_owned()),
    ];
    for (path, text) in &files {
        std::fs::write(source.join(path), text).expect("file");
    }
    let saved: Vec<PathBuf> = files.iter().map(|(path, _)| source.join(path)).collect();
    repo.commit(&saved, "Lamp", &author).expect("commit");
    let designs = json!([".mitcad/project.json", "lamp.mitcad", "parts/shade.mitcad"]);

    // The newest versions.
    let dir = scratch("designs-only-copy").within("Lamp");
    let moved = ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                          "name": "Lamp", "dir": dir.to_string_lossy(), "source": source.to_string_lossy(),
                          "licence": "CC-BY-4.0"}),
    );
    assert_eq!(moved["uploaded"]["sent"], designs, "{moved}");
    let project = moved["project"]["id"].as_str().expect("id").to_owned();
    assert_eq!(
        project_files(&fake, &project),
        [".mitcad/project.json", "lamp.mitcad", "parts/shade.mitcad"]
    );
    for other in [
        ".gitignore",
        ".gitattributes",
        "parts/.gitkeep",
        "notes.txt",
    ] {
        assert!(!dir.join(other).exists(), "{other} was copied");
        assert!(
            source.join(other).is_file(),
            "{other} stays in the local folder"
        );
    }

    // All saved history: the note's saved version is left out too.
    let dir = scratch("designs-only-history").within("Lamp");
    let moved = ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                          "name": "Lamp history", "dir": dir.to_string_lossy(),
                          "source": source.to_string_lossy(), "history": "all",
                          "licence": "CC-BY-4.0"}),
    );
    assert!(
        moved["history_versions"].as_u64().expect("count") >= 2,
        "{moved}"
    );
    let project = moved["project"]["id"].as_str().expect("id").to_owned();
    let names = project_files(&fake, &project);
    assert!(
        names
            .iter()
            .all(|name| name.ends_with(".mitcad") || name.starts_with(".mitcad/")),
        "{names:?}"
    );
    for design in ["lamp.mitcad", "parts/shade.mitcad"] {
        assert!(names.iter().any(|name| name == design), "{names:?}");
    }
    // The history upload itself leaves another file's saved versions out.
    let notes =
        crate::workcopy::local_history(&source, &["notes.txt".to_owned()]).expect("history");
    assert_eq!(notes.len(), 1, "the note has a saved version");
    let mut copy = crate::workcopy::WorkingCopy::load(&dir).expect("working copy");
    let service = crate::http::Service::parse(fake.address.as_str()).expect("service");
    let stored = crate::session::with_api(&service, |api| {
        copy.upload_history(api, &notes, None, "test")
    })
    .expect("history upload");
    assert_eq!(stored, 0);
    assert!(
        !project_files(&fake, &project).contains(&"notes.txt".to_owned()),
        "the note went to MitCad Cloud"
    );

    // A project with no design: refused in words, nothing made.
    let empty = scratch("designs-only-empty").within("Notes");
    std::fs::create_dir_all(empty.join(".mitcad")).expect("project");
    std::fs::write(
        empty.join(".mitcad/project.json"),
        "{\"format\": \"mitcad-project\", \"version\": 1}\n",
    )
    .expect("marker");
    std::fs::write(empty.join("notes.txt"), "a note\n").expect("note");
    let refused = cmd(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                             "name": "Notes", "dir": scratch("designs-only-refused").within("Notes").to_string_lossy(),
                             "source": empty.to_string_lossy()}),
    );
    assert!(
        refused["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("no designs")),
        "{refused}"
    );
    assert!(!fake.world().state_has_project("Notes"));
}

/// Every file under `root` with its bytes, by its path ('/').
fn files_under(root: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(&folder).expect("folder").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let relative = path.strip_prefix(root).expect("inside");
                let name = relative.to_string_lossy().replace('\\', "/");
                out.insert(name, std::fs::read(&path).expect("file"));
            }
        }
    }
    out
}

// Publish Design to MitCad Cloud (mitcad#2470): a copy of one design is a
// project of its own, holding exactly that design (and the B-rep file it
// refers to); its own project, its other designs and files stay as they
// are, and nothing of them goes.
#[test]
fn a_published_design_is_a_project_of_its_own() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let browse = ok(json!({"cmd": "browse", "service": fake.address}));
    let personal = browse["spaces"][0]["root_id"].clone();
    // A project with two designs, a note and a B-rep file of another body.
    let source = scratch("publish-design-source").within("Garden");
    let author = mitcad_vcs::Identity::new("Ada Example", "ada@example.invalid").expect("author");
    let (repo, _) = mitcad_vcs::ProjectRepo::init(&source, Some(&author)).expect("project");
    let data = b"DBRep_DrawableShape bench body".repeat(20);
    let name = mitcad_model::Sha256::of(&data);
    let stored = miniz_oxide::deflate::compress_to_vec_zlib(&data, 6);
    let relative = mitcad_model::file::brep_path(&name);
    let other_data = b"DBRep_DrawableShape table body".repeat(20);
    let other_name = mitcad_model::Sha256::of(&other_data);
    let other_stored = miniz_oxide::deflate::compress_to_vec_zlib(&other_data, 6);
    let other_relative = mitcad_model::file::brep_path(&other_name);
    for (path, bytes) in [(&relative, &stored), (&other_relative, &other_stored)] {
        std::fs::create_dir_all(source.join(path).parent().expect("store")).expect("store");
        std::fs::write(source.join(path), bytes).expect("B-rep file");
    }
    let mut bench: Value =
        serde_json::from_str(&mitcad_model::file::empty_design()).expect("design");
    bench["features"] =
        json!([{"type": "base", "bodies": [{"brep": {"sha256": name.to_string()}}]}]);
    let mut table: Value =
        serde_json::from_str(&mitcad_model::file::empty_design()).expect("design");
    table["features"] =
        json!([{"type": "base", "bodies": [{"brep": {"sha256": other_name.to_string()}}]}]);
    std::fs::create_dir_all(source.join("parts")).expect("folder");
    let files = [
        ("parts/garden-bench.mitcad", bench.to_string()),
        ("table.mitcad", table.to_string()),
        ("notes.txt", "a note\n".to_owned()),
    ];
    for (path, text) in &files {
        std::fs::write(source.join(path), text).expect("file");
    }
    let saved: Vec<PathBuf> = files.iter().map(|(path, _)| source.join(path)).collect();
    repo.commit(&saved, "Garden", &author).expect("commit");
    let before = files_under(&source);

    let dir = scratch("publish-design-copy").within("Bench");
    let design = source.join("parts/garden-bench.mitcad");
    let made = ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                          "name": "Bench", "dir": dir.to_string_lossy(),
                          "design": design.to_string_lossy(), "licence": "CC-BY-4.0"}),
    );
    assert_eq!(
        made["uploaded"]["sent"],
        json!([".mitcad/project.json", "garden-bench.mitcad"]),
        "{made}"
    );
    let project = made["project"]["id"].as_str().expect("id").to_owned();
    assert_eq!(
        project_files(&fake, &project),
        [".mitcad/project.json", "garden-bench.mitcad"]
    );
    // The design's own B-rep file goes as its blob reference.
    let id = file_id(&fake, "garden-bench.mitcad");
    assert_eq!(
        fake.world().versions[&id][0].refs,
        [(crate::workcopy::sha256_hex(&stored), stored.len() as u64)]
    );
    // The working copy holds the design as it was saved, at its top, with
    // its B-rep file only.
    assert_eq!(
        std::fs::read(dir.join("garden-bench.mitcad")).expect("copy"),
        bench.to_string().into_bytes()
    );
    assert_eq!(
        std::fs::read(dir.join(relative.as_str())).expect("B-rep"),
        stored
    );
    for other in ["table.mitcad", "notes.txt", other_relative.as_str()] {
        assert!(!dir.join(other).exists(), "{other} was copied");
    }
    // The local project is unchanged.
    assert_eq!(files_under(&source), before);
    // Its tags, set once the copy is made (the Start page's card,
    // mitcad#2480), are kept on it: the stand-in's state shows them by the
    // project's path.
    ok(
        json!({"cmd": "resource_tags", "service": fake.address, "id": project,
               "tags": ["outdoor", "slatted seat"]}),
    );
    let (_, state) = links::raw(&fake, reqwest::Method::POST, "fake/state", None);
    let tagged: Vec<(&String, &Value)> = state["tags"]
        .as_object()
        .expect("tags")
        .iter()
        .filter(|(path, _)| path.ends_with("/Bench"))
        .collect();
    assert_eq!(tagged.len(), 1, "{state}");
    assert_eq!(*tagged[0].1, json!(["outdoor", "slatted-seat"]), "{state}");

    // A design outside a project (its data inside) goes alone too.
    let loose = scratch("publish-design-loose").within("hook.mitcad");
    std::fs::write(&loose, mitcad_model::file::empty_design()).expect("design");
    let dir = scratch("publish-design-loose-copy").within("Hook");
    let made = ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                          "name": "Hook", "dir": dir.to_string_lossy(),
                          "design": loose.to_string_lossy()}),
    );
    let project = made["project"]["id"].as_str().expect("id").to_owned();
    assert_eq!(
        project_files(&fake, &project),
        [".mitcad/project.json", "hook.mitcad"]
    );

    // A file that is not a design, or a design and a source together:
    // refused in words before anything is made.
    let dir = scratch("publish-design-refused");
    let refused = cmd(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                             "name": "Notes", "dir": dir.join("Notes").to_string_lossy(),
                             "design": source.join("notes.txt").to_string_lossy()}),
    );
    assert_eq!(refused["error"]["class"], "invalid", "{refused}");
    let refused = cmd(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                             "name": "Both", "dir": dir.join("Both").to_string_lossy(),
                             "design": design.to_string_lossy(),
                             "source": source.to_string_lossy()}),
    );
    assert_eq!(refused["error"]["class"], "invalid", "{refused}");
    let world = fake.world();
    assert!(!world.state_has_project("Notes"));
    assert!(!world.state_has_project("Both"));
}

#[test]
fn the_troubles_scenario_goes_offline_saves_first_and_fills_the_storage() {
    let fake = FakeService::start(crate::fake::seeded_troubles());
    sign_in(&fake);
    let root = open_gearbox(&fake, "troubles");
    edit(&root, "shaft.mitcad", "one");
    let first = save_upload(&root, "shaft.mitcad");
    assert_eq!(
        first["uploaded"]["sent"],
        json!(["shaft.mitcad"]),
        "{first}"
    );
    // Ben saved and the service went offline.
    assert_eq!(versions_of(&fake, "shaft.mitcad"), 3);
    edit(&root, "shaft.mitcad", "two");
    let offline = save_upload(&root, "shaft.mitcad");
    assert_eq!(
        offline["uploaded"]["stopped"]["class"], "network",
        "{offline}"
    );
    fake.world().offline_until = None;
    let raced = ok(json!({"cmd": "upload", "root": root.to_string_lossy()}));
    assert_eq!(
        raced["status"]["waiting"][0]["state"], "conflict",
        "{raced}"
    );
    ok(
        json!({"cmd": "resolve", "root": root.to_string_lossy(), "path": "shaft.mitcad", "choice": "keep_mine"}),
    );
    let kept = ok(json!({"cmd": "upload", "root": root.to_string_lossy()}));
    assert_eq!(kept["uploaded"]["sent"], json!(["shaft.mitcad"]), "{kept}");
    // Ada's second version filled the storage.
    edit(&root, "shaft.mitcad", "three");
    let full = save_upload(&root, "shaft.mitcad");
    assert_eq!(
        full["uploaded"]["stopped"]["class"], "quota_exceeded",
        "{full}"
    );
    fake.world().full_until = None;
    let later = ok(json!({"cmd": "upload", "root": root.to_string_lossy()}));
    assert_eq!(later["status"]["waiting_files"], 0, "{later}");
    assert_eq!(versions_of(&fake, "shaft.mitcad"), 5);
}

#[test]
fn the_project_picture_goes_first_and_never_asks_a_choice() {
    use crate::workcopy::PREVIEW_FILE;
    let fake = FakeService::start(crate::fake::seeded_troubles());
    sign_in(&fake);
    let root = open_gearbox(&fake, "preview");
    let at = root.to_string_lossy().into_owned();
    // A save of the design, then its picture (as the app writes it, a
    // moment after the design's save).
    edit(&root, "shaft.mitcad", "one");
    std::fs::write(root.join(PREVIEW_FILE), b"\x89PNG picture one").expect("picture");
    ok(json!({"cmd": "save", "root": at, "paths": ["shaft.mitcad"]}));
    ok(json!({"cmd": "save", "root": at, "paths": [root.join(PREVIEW_FILE).to_string_lossy()]}));
    let first = ok(json!({"cmd": "upload", "root": at}));
    // The picture first; the scenario answers the design alone (Ben saved
    // it and the service went offline after it, not after the picture).
    assert_eq!(
        first["uploaded"]["sent"],
        json!([PREVIEW_FILE, "shaft.mitcad"]),
        "{first}"
    );
    assert_eq!(versions_of(&fake, PREVIEW_FILE), 1);
    assert_eq!(versions_of(&fake, "shaft.mitcad"), 3);
    fake.world().offline_until = None;
    // Its edit lock let go, so the others' saves write theirs.
    let picture = file_id(&fake, PREVIEW_FILE);
    assert!(!fake.world().locks.contains_key(&picture));
    // The picture stays out of the project's listing.
    let tree = ok(json!({"cmd": "project_tree", "root": at}));
    assert!(!tree.to_string().contains("preview.png"), "{tree}");
    // Ben saved a picture of his own meanwhile: Ada's next goes on it,
    // nothing waits for a choice.
    let ben = ben(&fake);
    fake.world()
        .put_version(&picture, &ben, b"\x89PNG Ben's picture", &[]);
    std::fs::write(root.join(PREVIEW_FILE), b"\x89PNG picture two").expect("picture");
    let second = save_upload(&root, PREVIEW_FILE);
    assert_eq!(
        second["uploaded"]["sent"],
        json!([PREVIEW_FILE]),
        "{second}"
    );
    assert_eq!(second["status"]["waiting_files"], 0, "{second}");
    assert_eq!(versions_of(&fake, PREVIEW_FILE), 3);
    // Ben holds its lock: the picture is left to his save, nothing waits.
    fake.world().take_lock(&picture, &ben);
    std::fs::write(root.join(PREVIEW_FILE), b"\x89PNG picture three").expect("picture");
    let held = save_upload(&root, PREVIEW_FILE);
    assert_eq!(held["uploaded"]["sent"], json!([]), "{held}");
    assert_eq!(held["uploaded"]["held"], json!([]), "{held}");
    assert_eq!(held["status"]["waiting_files"], 0, "{held}");
    assert_eq!(versions_of(&fake, PREVIEW_FILE), 3);
    // The picture of the version the folder holds is no new save.
    std::fs::write(root.join(PREVIEW_FILE), b"\x89PNG picture two").expect("picture");
    let unchanged = ok(json!({"cmd": "save", "root": at, "paths": [PREVIEW_FILE]}));
    assert_eq!(unchanged["queued"], json!([]), "{unchanged}");
    assert_eq!(unchanged["status"]["waiting_files"], 0, "{unchanged}");
}

#[test]
fn addresses_are_checked() {
    assert!(crate::Service::parse("https://cloud.example.org").is_ok());
    assert!(crate::Service::parse("http://127.0.0.1:8080/").is_ok());
    assert!(crate::Service::parse("http://cloud.example.org").is_err());
    assert!(crate::Service::parse("https://user:pw@cloud.example.org").is_err());
    assert!(crate::Service::parse("ftp://cloud.example.org").is_err());
    let answer = cmd(json!({"cmd": "browse", "service": "http://cloud.example.org"}));
    assert_eq!(answer["error"]["class"], "invalid");
}
