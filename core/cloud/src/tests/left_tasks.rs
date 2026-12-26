// SPDX-License-Identifier: MIT
//! What a closed window leaves to end by itself (mitcad#6498), while
//! another window asks for the same: a report goes once, also when its
//! answer never came; a report that waited is not lost when its sending is
//! stopped; this computer gets one identity; a Community part, a course and
//! a library are downloaded once and the second window takes what the first
//! one kept; a stopped download leaves nothing half-made.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use mitcad_vcs::remote::Control;
use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, scratch, sign_in};
use crate::fake::{FakeService, seeded, seeded_community, seeded_libraries, seeded_links};
use crate::turns;

/// The answers to the requests whose `METHOD path` holds `of` are kept
/// back; None: no more.
fn hold(fake: &FakeService, of: Option<&str>) {
    fake.world().hold_answers = of.map(str::to_owned);
}

fn until(what: &str, mut reached: impl FnMut() -> bool) {
    let since = Instant::now();
    while !reached() {
        assert!(since.elapsed() < Duration::from_secs(20), "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn aside(command: Value) -> JoinHandle<Value> {
    std::thread::spawn(move || cmd(command))
}

/// The command on a thread of its own, with the control that stops it.
fn stoppable(command: Value) -> (Arc<Control>, JoinHandle<Value>) {
    let stop = Arc::new(Control::new());
    let its = Arc::clone(&stop);
    let running = std::thread::spawn(move || {
        serde_json::from_str(&crate::api::run(&command.to_string(), Some(&its)))
            .expect("JSON answer")
    });
    (stop, running)
}

fn answer_of(running: JoinHandle<Value>) -> Value {
    running.join().expect("the command's thread")
}

fn asked(fake: &FakeService, part: &str) -> usize {
    fake.world()
        .log
        .iter()
        .filter(|line| line.contains(part))
        .count()
}

/// Everything the service has of the reports.
fn staff(fake: &FakeService) -> Value {
    control(fake, "feedback", &json!({}))
}

/// The command that sends a report with one attachment from `dir`.
fn report(fake: &FakeService, dir: &Path, outbox: &Path) -> Value {
    let log = dir.join("session.log");
    std::fs::write(&log, "a line of the log\n").expect("the log");
    json!({"cmd": "feedback_send", "service": fake.address, "outbox": outbox.to_string_lossy(),
           "report": {"kind": "bug", "title": "Bug: left behind", "text": "It stays.",
                      "text_visibility": "public", "diagnostics": "",
                      "diagnostics_visibility": "public", "version": "1.0", "platform": "linux"},
           "attachments": [{"path": log.to_string_lossy(), "section": "logs",
                            "visibility": "private"}]})
}

fn retry(fake: &FakeService, outbox: &Path) -> Value {
    json!({"cmd": "feedback_retry", "service": fake.address, "outbox": outbox.to_string_lossy()})
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder)
        .map(|read| read.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default()
}

#[test]
fn a_report_being_sent_goes_once() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("left-report");
    let outbox = dir.join("outbox");
    hold(&fake, Some("/submit"));
    let sending = aside(report(&fake, &dir, &outbox));
    until("the report was not submitted", || {
        staff(&fake)["reports"][0]["submits"] == 1
    });
    // Another window sends the reports that wait: not this one.
    let other = ok(retry(&fake, &outbox));
    assert_eq!(other["sent"], json!([]), "{other}");
    assert_eq!(other["refused"], json!([]), "{other}");
    assert_eq!(other["sending"], 1, "{other}");
    assert_eq!(other["waiting"], 1, "{other}");
    hold(&fake, None);
    let sent = answer_of(sending);
    assert!(sent["error"].is_null(), "{sent}");
    assert_eq!(sent["waiting"], 0, "{sent}");
    let nothing = ok(retry(&fake, &outbox));
    assert_eq!(nothing["sent"], json!([]), "{nothing}");
    assert_eq!(nothing["sending"], 0, "{nothing}");
    assert!(entries(&outbox).is_empty(), "the outbox is empty");
    let all = staff(&fake);
    assert_eq!(all["reports"].as_array().map(Vec::len), Some(1), "{all}");
    assert_eq!(all["reports"][0]["submits"], 1, "{all}");
}

#[test]
fn a_report_whose_answer_never_came_is_not_made_twice() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("left-report-ended");
    let outbox = dir.join("outbox");
    hold(&fake, Some("/submit"));
    let sending = aside(report(&fake, &dir, &outbox));
    until("the report was not submitted", || {
        staff(&fake)["reports"][0]["submits"] == 1
    });
    // The outbox as MitCad's end leaves it. The lock is the system's and
    // goes with the process.
    let ended = dir.join("ended");
    for entry in entries(&outbox) {
        let copy = ended.join(entry.file_name().expect("the entry's name"));
        std::fs::create_dir_all(copy.join("files")).expect("the copy");
        std::fs::copy(entry.join("report.json"), copy.join("report.json")).expect("the entry");
        for file in entries(&entry.join("files")) {
            let name = file.file_name().expect("the file's name");
            std::fs::copy(&file, copy.join("files").join(name)).expect("the attachment");
        }
    }
    hold(&fake, None);
    answer_of(sending);
    // The next start sends it on: the same report at the service.
    let next = ok(retry(&fake, &ended));
    assert_eq!(next["sent"].as_array().map(Vec::len), Some(1), "{next}");
    assert_eq!(next["waiting"], 0, "{next}");
    let all = staff(&fake);
    assert_eq!(all["reports"].as_array().map(Vec::len), Some(1), "{all}");
    assert_eq!(all["issues"][0]["occurrences"], 1, "{all}");
}

#[test]
fn a_waiting_report_survives_the_stop_of_its_sending() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("left-report-stopped");
    let outbox = dir.join("outbox");
    fake.world().offline = true;
    let offline = cmd(report(&fake, &dir, &outbox));
    assert_eq!(offline["error"]["class"], "network", "{offline}");
    fake.world().offline = false;
    hold(&fake, Some("POST /api/v1/feedback/reports"));
    let (stop, running) = stoppable(retry(&fake, &outbox));
    until("the report was not made", || {
        staff(&fake)["reports"].as_array().map(Vec::len) == Some(1)
    });
    stop.cancel();
    hold(&fake, None);
    let stopped = answer_of(running);
    assert_eq!(stopped["error"]["class"], "cancelled", "{stopped}");
    assert_eq!(stopped["waiting"], 1, "{stopped}");
    // It goes on where it stopped.
    let later = ok(retry(&fake, &outbox));
    assert_eq!(later["sent"].as_array().map(Vec::len), Some(1), "{later}");
    let all = staff(&fake);
    assert_eq!(all["reports"].as_array().map(Vec::len), Some(1), "{all}");
    assert_eq!(all["reports"][0]["submits"], 1, "{all}");
    assert_eq!(all["reports"][0]["attachments"][0]["stored"], true, "{all}");
}

#[test]
fn two_windows_register_one_identity() {
    let fake = FakeService::start(seeded());
    let register = json!({"cmd": "installation_register", "service": fake.address});
    hold(&fake, Some("POST /api/v1/auth/installations"));
    let first = aside(register.clone());
    until("the identity was not registered", || {
        asked(&fake, "POST /api/v1/auth/installations") == 1
    });
    let second = aside(register);
    until("the second registration did not wait", || {
        turns::is_waited_for(&fake.address)
    });
    hold(&fake, None);
    let (first, second) = (answer_of(first), answer_of(second));
    assert!(first["error"].is_null(), "{first}");
    assert!(second["error"].is_null(), "{second}");
    assert!(
        first["installation_key"]
            .as_str()
            .is_some_and(|key| !key.is_empty())
    );
    assert_eq!(first["installation_key"], second["installation_key"]);
    assert_eq!(first["account"], second["account"]);
    let identity = control(&fake, "identity", &json!({}));
    assert_eq!(
        identity["installations"].as_array().map(Vec::len),
        Some(1),
        "{identity}"
    );
}

fn part(fake: &FakeService, cache: &Path) -> Value {
    json!({"cmd": "publication_part", "service": fake.address, "ref": "p1",
           "dir": cache.to_string_lossy()})
}

#[test]
fn two_windows_fetch_a_community_part_once() {
    let fake = FakeService::start(seeded_community());
    sign_in(&fake);
    let cache = scratch("left-part");
    hold(&fake, Some("/fork"));
    let first = aside(part(&fake, &cache));
    until("nothing was forked", || asked(&fake, "/fork") == 1);
    let second = aside(part(&fake, &cache));
    until("the second fetch did not wait", || {
        turns::is_waited_for(&cache.to_string_lossy())
    });
    hold(&fake, None);
    let (first, second) = (answer_of(first), answer_of(second));
    assert_eq!(first["cached"], false, "{first}");
    assert_eq!(second["cached"], true, "{second}");
    assert_eq!(first["root"], second["root"]);
    assert_eq!(asked(&fake, "/fork"), 1);
}

#[test]
fn a_stopped_fetch_of_a_part_leaves_nothing() {
    let fake = FakeService::start(seeded_community());
    sign_in(&fake);
    let cache = scratch("left-part-stopped");
    hold(&fake, Some("/blobs/"));
    let (stop, running) = stoppable(part(&fake, &cache));
    until("no file was asked for", || asked(&fake, "/blobs/") > 0);
    stop.cancel();
    hold(&fake, None);
    let stopped = answer_of(running);
    assert_eq!(stopped["error"]["class"], "cancelled", "{stopped}");
    let left: Vec<PathBuf> = entries(&cache).iter().flat_map(|s| entries(s)).collect();
    assert!(left.is_empty(), "{left:?}");
    // Asked for again it comes whole, into its own folder.
    let again = ok(part(&fake, &cache));
    assert_eq!(again["cached"], false, "{again}");
    assert_eq!(again["part"]["fork"]["reused"], true, "{again}");
    assert!(
        again["root"]
            .as_str()
            .is_some_and(|root| !root.ends_with("-2")),
        "{again}"
    );
}

#[test]
fn a_course_is_installed_once_and_stays_whole_when_stopped() {
    let fake = FakeService::start(seeded_links());
    sign_in(&fake);
    let store = scratch("left-course");
    let id = fake.world().tutorials.ids()["Sketch basics"]
        .as_str()
        .expect("seeded course")
        .to_owned();
    let install = json!({"cmd": "tutorial_course_install", "service": fake.address,
                         "publication": id, "folder": store.to_string_lossy()});
    hold(&fake, Some("/package"));
    let first = aside(install.clone());
    until("no package was asked for", || asked(&fake, "/package") == 1);
    let second = aside(install.clone());
    until("the second installation did not wait", || {
        turns::is_waited_for(&store.to_string_lossy())
    });
    hold(&fake, None);
    let (first, second) = (answer_of(first), answer_of(second));
    assert_eq!(first["state"], "installed", "{first}");
    assert_eq!(second["state"], "unchanged", "{second}");
    assert_eq!(asked(&fake, "/package"), 1);

    // A newer version whose download is stopped: the installed one stays.
    control(
        &fake,
        "tutorials-version",
        &json!({"title": "Sketch basics"}),
    );
    hold(&fake, Some("/package"));
    let (stop, running) = stoppable(install.clone());
    until("the newer package was not asked for", || {
        asked(&fake, "/package") == 2
    });
    stop.cancel();
    hold(&fake, None);
    let stopped = answer_of(running);
    assert_eq!(stopped["error"]["class"], "cancelled", "{stopped}");
    let list = json!({"cmd": "tutorial_courses", "folder": store.to_string_lossy()});
    let listed = ok(list.clone());
    assert_eq!(listed["courses"][0]["version"], 1, "{listed}");
    let updated = ok(install);
    assert_eq!(updated["state"], "updated", "{updated}");
    let listed = ok(list);
    assert_eq!(listed["courses"][0]["version"], 2, "{listed}");
    // Neither the version before nor a temporary folder stays beside it.
    let kept = entries(&store.join(crate::tutorial::CLOUD_DIR));
    assert_eq!(kept.len(), 1, "{kept:?}");
}

#[test]
fn a_community_library_is_fetched_once_and_not_kept_when_stopped() {
    let fake = FakeService::start(seeded_libraries());
    let cache = scratch("left-library").within("libraries");
    let fetch = json!({"cmd": "community_library_fetch", "service": fake.address,
                       "library": "example-bolts", "cache": cache.to_string_lossy()});
    hold(&fake, Some("/blobs/"));
    let (stop, running) = stoppable(fetch.clone());
    until("no file was asked for", || asked(&fake, "/blobs/") > 0);
    stop.cancel();
    hold(&fake, None);
    let stopped = answer_of(running);
    assert_eq!(stopped["error"]["class"], "cancelled", "{stopped}");

    let before = asked(&fake, "/blobs/");
    hold(&fake, Some("/blobs/"));
    let first = aside(fetch.clone());
    until("no file was asked for again", || {
        asked(&fake, "/blobs/") > before
    });
    let second = aside(fetch);
    until("the second fetch did not wait", || {
        turns::is_waited_for(&cache.to_string_lossy())
    });
    hold(&fake, None);
    let (first, second) = (answer_of(first), answer_of(second));
    assert_eq!(first["cached"], false, "{first}");
    assert_eq!(second["cached"], true, "{second}");
    assert_eq!(first["rev"], second["rev"]);
}
