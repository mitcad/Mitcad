// SPDX-License-Identifier: MIT
//! Files that go with a report beyond its own attachments (mitcad#7096)
//! against the fake service: files added to a report already sent (sent,
//! over the limit, interrupted and continued, refused), and the files of an
//! imported assembly packed when the report is sent.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mitcad_vcs::remote::Control;
use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, scratch, sign_in};
use crate::fake::{FakeService, seeded};
use crate::workcopy::sha256_hex;

const TITLE: &str = "Assembly import loses a part";

fn report() -> Value {
    json!({
        "kind": "bug",
        "title": TITLE,
        "text": "### Description\n\nOne part is missing.",
        "text_visibility": "public",
        "diagnostics_visibility": "public",
    })
}

/// A report sent without files; its issue.
fn sent_report(fake: &FakeService, dir: &Path) -> String {
    let answer = ok(json!({"cmd": "feedback_send", "service": fake.address,
                           "outbox": dir.join("outbox").to_string_lossy(),
                           "report": report(), "attachments": []}));
    answer["report"]["issue_id"]
        .as_str()
        .expect("the issue")
        .to_owned()
}

fn bytes(size: usize) -> Vec<u8> {
    (0..size).map(|i| (i % 251) as u8).collect()
}

fn adding(fake: &FakeService, dir: &Path, issue: &str, text: &str, names: &[&str]) -> Value {
    let attachments: Vec<Value> = names
        .iter()
        // Asked public: added files are private all the same.
        .map(|name| {
            json!({"path": dir.join(name).to_string_lossy(), "section": "files",
                         "visibility": "public"})
        })
        .collect();
    json!({"cmd": "feedback_add_files", "service": fake.address,
           "folder": dir.join("added").to_string_lossy(), "issue_id": issue, "text": text,
           "attachments": attachments})
}

/// How many requests' `METHOD path` holds `part`.
fn asked(fake: &FakeService, part: &str) -> usize {
    let world = fake.world();
    world.log.iter().filter(|line| line.contains(part)).count()
}

/// Nothing of an addition is left in its folder.
fn nothing_kept(dir: &Path) -> bool {
    std::fs::read_dir(dir.join("added")).map_or(true, |mut left| left.next().is_none())
}

#[test]
fn files_are_added_to_a_sent_report() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let policy = ok(json!({"cmd": "feedback_policy", "service": fake.address}));
    assert_eq!(policy["policy"]["issue_files"], true, "{policy}");
    let dir = scratch("feedback-add");
    let issue = sent_report(&fake, &dir);
    std::fs::write(dir.join("machine.zip"), bytes(20_000)).expect("a file");
    std::fs::write(dir.join("notes.txt"), b"see page 2").expect("a file");
    let answer = ok(adding(
        &fake,
        &dir,
        &issue,
        " The whole assembly. ",
        &["machine.zip", "notes.txt"],
    ));
    assert_eq!(answer["report"]["issue_id"], json!(issue), "{answer}");
    assert!(nothing_kept(&dir));
    assert!(dir.join("machine.zip").exists(), "the user's file stays");

    let staff = control(&fake, "feedback", &json!({}));
    assert_eq!(
        staff["reports"].as_array().map(Vec::len),
        Some(1),
        "{staff}"
    );
    let files = staff["reports"][0]["attachments"]
        .as_array()
        .expect("files");
    assert_eq!(files.len(), 2, "{staff}");
    for file in files {
        // The service's word for the kind, not the group's key `files`.
        assert_eq!(file["section"], "file", "{file}");
        assert_eq!(file["visibility"], "private", "{file}");
        assert_eq!(file["stored"], true, "{file}");
    }
    assert_eq!(files[0]["sha256"], sha256_hex(&bytes(20_000)));
    let id =
        ok(json!({"cmd": "feedback_reports", "service": fake.address}))["items"][0]["id"].clone();
    let mine = ok(json!({"cmd": "feedback_report", "service": fake.address, "id": id}));
    assert_eq!(mine["report"]["replies"][0]["text"], "The whole assembly.");

    // Files alone, without a word.
    ok(adding(&fake, &dir, &issue, "", &["notes.txt"]));
    let mine = ok(json!({"cmd": "feedback_report", "service": fake.address, "id": id}));
    assert_eq!(mine["report"]["replies_count"], 1, "{mine}");
    let none = cmd(adding(&fake, &dir, &issue, "Only words", &[]));
    assert_eq!(none["error"]["class"], "invalid", "{none}");
}

#[test]
fn an_addition_over_the_limit_is_refused_before_anything_is_sent() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("feedback-add-large");
    let issue = sent_report(&fake, &dir);
    std::fs::write(dir.join("machine.zip"), bytes(5_000)).expect("a file");
    let mut command = adding(&fake, &dir, &issue, "", &["machine.zip"]);
    command["policy"] = json!({"max_report_bytes": 2_000});
    fake.world().log.clear();
    let answer = cmd(command);
    assert_eq!(answer["error"]["class"], "too_large", "{answer}");
    assert_eq!(
        answer["error"]["message"],
        "Could not attach machine.zip: reports take up to 2 kB. Pick fewer files."
    );
    assert_eq!(asked(&fake, "/files"), 0);
    assert!(nothing_kept(&dir));
}

#[test]
fn an_interrupted_addition_goes_on_from_where_it_stopped() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("feedback-add-interrupted");
    let issue = sent_report(&fake, &dir);
    // Two chunks.
    let data = bytes(5 << 20);
    std::fs::write(dir.join("machine.zip"), &data).expect("a file");
    let command = adding(&fake, &dir, &issue, "All parts", &["machine.zip"]);

    // Cancelled once the first chunk has arrived.
    fake.world().hold_answers = Some("PATCH /api/v1/uploads/".to_owned());
    let stop = Arc::new(Control::new());
    let its = Arc::clone(&stop);
    let text = command.to_string();
    let running = std::thread::spawn(move || crate::api::run(&text, Some(&its)));
    let since = Instant::now();
    while asked(&fake, "PATCH /api/v1/uploads/") == 0 {
        assert!(since.elapsed() < Duration::from_secs(20), "the first chunk");
        std::thread::sleep(Duration::from_millis(5));
    }
    stop.cancel();
    fake.world().hold_answers = None;
    let stopped: Value =
        serde_json::from_str(&running.join().expect("the command's thread")).expect("JSON");
    assert_eq!(stopped["error"]["class"], "cancelled", "{stopped}");
    let staff = control(&fake, "feedback", &json!({}));
    assert_eq!(
        staff["reports"][0]["attachments"],
        json!([]),
        "the report stays as it was: {staff}"
    );

    // Offline, then sent again: the rest only.
    fake.world().offline = true;
    let offline = cmd(command.clone());
    assert_eq!(offline["error"]["class"], "network", "{offline}");
    fake.world().offline = false;
    ok(command);
    assert_eq!(
        asked(
            &fake,
            &format!("POST /api/v1/feedback/issues/{issue}/files")
        ),
        1
    );
    assert_eq!(asked(&fake, "PATCH /api/v1/uploads/"), 2, "a chunk each");
    let staff = control(&fake, "feedback", &json!({}));
    assert_eq!(
        staff["reports"][0]["attachments"][0]["sha256"],
        sha256_hex(&data),
        "{staff}"
    );
    assert!(nothing_kept(&dir));
}

#[test]
fn a_refused_addition_says_why_and_is_not_kept() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("feedback-add-refused");
    let issue = sent_report(&fake, &dir);
    std::fs::write(dir.join("machine.zip"), bytes(500)).expect("a file");
    let command = adding(&fake, &dir, &issue, "", &["machine.zip"]);
    control(&fake, "feedback-close", &json!({"title": TITLE}));
    let closed = cmd(command.clone());
    assert_eq!(closed["error"]["class"], "forbidden", "{closed}");
    assert_eq!(
        closed["error"]["detail"]["message"],
        "Comments on this report are closed."
    );
    assert!(nothing_kept(&dir));

    // An older service has neither the word in its policy nor the path.
    control(&fake, "feedback-policy", &json!({"issue_files": false}));
    let policy = ok(json!({"cmd": "feedback_policy", "service": fake.address}));
    assert_eq!(policy["policy"]["issue_files"], false, "{policy}");
    let old = cmd(command);
    assert_eq!(old["error"]["class"], "not_found", "{old}");
}

/// The send of a report with the files of an imported assembly.
fn sending(fake: &FakeService, dir: &Path, limit: u64) -> Value {
    std::fs::create_dir_all(dir.join("machine/parts")).expect("folders");
    std::fs::write(dir.join("machine/top.iam"), bytes(3_000)).expect("the main file");
    std::fs::write(dir.join("machine/parts/pin.ipt"), bytes(9_000)).expect("a part");
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    json!({"cmd": "feedback_send", "service": fake.address, "outbox": path("outbox"),
           "report": report(), "attachments": [], "policy": {"max_report_bytes": limit},
           "imported_files": {"zip": path("reports/top.zip"), "name": "top.zip",
                              "main": path("machine/top.iam"),
                              "files": [{"path": path("machine/parts/pin.ipt"),
                                         "saved": "C:\\Work\\parts\\pin.ipt"}]}})
}

#[test]
fn an_imported_assembly_s_files_go_as_one_private_zip() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("feedback-imported-files");
    let answer = ok(sending(&fake, &dir, 1_000_000));
    assert_eq!(answer["packed"]["files"], 2, "{answer}");
    assert_eq!(answer["packed"]["left_out"], 0);
    let staff = control(&fake, "feedback", &json!({}));
    let zip = &staff["reports"][0]["attachments"][0];
    assert_eq!(zip["name"], "top.zip", "{staff}");
    assert_eq!(zip["section"], "design");
    assert_eq!(zip["visibility"], "private");
    assert_eq!(zip["stored"], true);
    assert_eq!(zip["size"], answer["packed"]["size"]);
    assert!(!dir.join("reports/top.zip").exists(), "removed once sent");
    assert!(dir.join("machine/parts/pin.ipt").exists());
}

#[test]
fn an_assembly_too_large_when_packed_is_told_and_the_report_can_go_without() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("feedback-imported-over");
    let mut command = sending(&fake, &dir, 100);
    let answer = cmd(command.clone());
    let error = &answer["error"];
    assert_eq!(error["class"], "too_large", "{answer}");
    assert_eq!(error["detail"]["code"], "files_too_large");
    assert_eq!(error["detail"]["limit"], 100);
    assert!(
        error["detail"]["size"]
            .as_u64()
            .is_some_and(|size| size > 100)
    );
    assert_eq!(answer["waiting"], 0);
    assert!(!dir.join("reports/top.zip").exists());
    let staff = control(&fake, "feedback", &json!({}));
    assert_eq!(staff["reports"], json!([]), "nothing was sent");

    command["imported_files"] = Value::Null;
    let without = ok(command);
    assert_eq!(without["packed"], Value::Null);
    assert_eq!(without["report"]["title"], TITLE);
}
