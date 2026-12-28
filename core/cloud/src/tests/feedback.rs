// SPDX-License-Identifier: MIT
//! Feedback and bug reports through MitCad Cloud (mitcad#1961) against the
//! fake service: the policy's preselection (Community, an organisation's
//! member, a forced policy), a report with a private design zip that never
//! shows publicly, resumable uploads that continue a broken chunk, reports
//! that wait offline and go later, the size limit, grouping by the
//! duplicate key, the user's reports with replies and status, similar
//! issues and Me Too.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{cmd, ok, scratch, sign_in};
use crate::fake::{FakeService, seeded};

/// One of the fake's test controls (`/fake/<what>`).
pub(super) fn control(fake: &FakeService, what: &str, body: &Value) -> Value {
    let text = reqwest::blocking::Client::new()
        .post(format!("{}/fake/{what}", fake.address))
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()
        .expect("control")
        .text()
        .expect("control's answer");
    serde_json::from_str(&text).expect("control's JSON")
}

/// A file of `size` bytes in `dir`.
fn file(dir: &Path, name: &str, size: usize) -> PathBuf {
    let path = dir.join(name);
    let data: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
    std::fs::write(&path, data).expect("test file");
    path
}

fn report(title: &str) -> Value {
    json!({
        "kind": "bug",
        "title": title,
        "text": "### Description\n\nThe fillet fails on a shelled body.",
        "text_visibility": "public",
        "diagnostics": "MitCad 0.70\nSystem: <masked>",
        "diagnostics_visibility": "public",
        "version": "0.70.0",
        "platform": "linux",
    })
}

fn send(fake: &FakeService, outbox: &Path, report: Value, attachments: Value) -> Value {
    cmd(json!({"cmd": "feedback_send", "service": fake.address,
               "outbox": outbox.to_string_lossy(), "report": report,
               "attachments": attachments}))
}

#[test]
fn the_public_policy_needs_no_identity_or_token() {
    let fake = FakeService::start(seeded());
    control(
        &fake,
        "feedback-policy",
        &json!({"organisation": "Example Machines", "forced": true, "max_report_bytes": 50_000_000}),
    );
    let query = json!({
        "cmd": "feedback_policy", "service": fake.address, "without_account": true
    });
    let public = ok(query.clone());
    assert_eq!(public["policy"]["max_report_bytes"], 50_000_000);
    assert_eq!(public["policy"]["organisation_name"], Value::Null);
    assert_eq!(public["policy"]["defaults"]["text"], "public");
    let session = ok(json!({"cmd": "session", "service": fake.address}));
    assert_eq!(session["signed_in"], false);

    // A dropped connection yields the failure the preview uses to fall
    // back to the default limit.
    control(&fake, "offline", &json!({"offline": true}));
    let offline = cmd(query.clone());
    assert_eq!(offline["error"]["class"], "network");
    assert_eq!(offline["policy"], Value::Null);
    control(&fake, "offline", &json!({"offline": false}));

    // An ordinary session would get the organisation's policy if the
    // public request carried its token.
    sign_in(&fake);
    assert_eq!(ok(query)["policy"], public["policy"]);
    let member = ok(json!({"cmd": "feedback_policy", "service": fake.address}));
    assert_eq!(member["policy"]["organisation_name"], "Example Machines");
    assert_eq!(member["policy"]["forced_private"], true);
}

#[test]
fn the_policy_preselects_by_organisation() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let community = ok(json!({"cmd": "feedback_policy", "service": fake.address}));
    let policy = &community["policy"];
    assert_eq!(policy["organisation_name"], Value::Null, "{community}");
    assert_eq!(policy["forced_private"], false);
    assert_eq!(policy["defaults"]["text"], "public");
    assert_eq!(policy["defaults"]["diagnostics"], "public");
    for section in ["screenshot", "logs", "design", "files"] {
        assert_eq!(policy["defaults"][section], "private", "{section}");
    }
    // The service's own default, 512 MiB (mitcad-cloud#194).
    assert_eq!(policy["max_report_bytes"], 536_870_912);

    control(
        &fake,
        "feedback-policy",
        &json!({"organisation": "Example Machines"}),
    );
    let member = ok(json!({"cmd": "feedback_policy", "service": fake.address}));
    assert_eq!(member["policy"]["organisation_name"], "Example Machines");
    assert_eq!(member["policy"]["defaults"]["text"], "private", "{member}");
    assert_eq!(member["policy"]["forced_private"], false);

    control(
        &fake,
        "feedback-policy",
        &json!({"organisation": "Example Machines", "forced": true}),
    );
    let forced = ok(json!({"cmd": "feedback_policy", "service": fake.address}));
    assert_eq!(forced["policy"]["forced_private"], true);
    for section in [
        "text",
        "diagnostics",
        "screenshot",
        "logs",
        "design",
        "files",
    ] {
        assert_eq!(
            forced["policy"]["defaults"][section], "private",
            "{section}"
        );
    }
}

#[test]
fn a_private_design_zip_never_shows_publicly() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("feedback-private");
    let outbox = dir.join("outbox");
    let zip = file(&dir, "Bug-Fillet-fails.zip", 30_000);
    let shot = file(&dir, "screenshot.png", 2_000);
    let log = file(&dir, "recent-log.txt", 500);
    let answer = send(
        &fake,
        &outbox,
        report("Fillet fails on a shelled body"),
        json!([
            {"path": zip.to_string_lossy(), "section": "design", "visibility": "private", "owned": true},
            {"path": shot.to_string_lossy(), "section": "screenshot", "visibility": "private"},
            {"path": log.to_string_lossy(), "section": "logs", "visibility": "private"},
        ]),
    );
    assert!(answer["error"].is_null(), "{answer}");
    let sent = &answer["report"];
    assert_eq!(sent["status"], "new");
    assert_eq!(sent["visibility"], "public");
    assert_eq!(answer["waiting"], 0);
    let url = sent["url"].as_str().expect("url");
    assert!(
        url.starts_with(&fake.address) && url.contains("/feedback/"),
        "{url}"
    );
    // The design's zip was the app's own: moved into the outbox, sent and
    // gone; the user's files stay.
    assert!(!zip.exists(), "the owned zip is moved");
    assert!(shot.exists() && log.exists(), "the given files stay");
    assert!(
        std::fs::read_dir(&outbox).expect("outbox").next().is_none(),
        "nothing waits"
    );

    // Everything arrived whole, with its visibility (the staff's view).
    let staff = control(&fake, "feedback", &json!({}));
    let row = &staff["reports"][0];
    assert_eq!(row["submitted"], true, "{staff}");
    let attachments = row["attachments"].as_array().expect("attachments");
    assert_eq!(attachments.len(), 3);
    for attachment in attachments {
        assert_eq!(attachment["stored"], true, "{attachment}");
        assert_eq!(attachment["visibility"], "private", "{attachment}");
    }
    let zip_row = attachments
        .iter()
        .find(|a| a["section"] == "design")
        .expect("the zip");
    assert_eq!(zip_row["name"], "Bug-Fillet-fails.zip");
    assert_eq!(zip_row["size"], 30_000);
    let expected: Vec<u8> = (0..30_000).map(|i| (i % 251) as u8).collect();
    assert_eq!(zip_row["sha256"], crate::workcopy::sha256_hex(&expected));
    assert_eq!(row["diagnostics_visibility"], "public");

    // A visitor sees the issue, its text and diagnostics, and no line of
    // the private attachments.
    let public = control(&fake, "feedback-public", &json!({}));
    let issue = &public["issues"][0];
    assert_eq!(issue["title"], "Fillet fails on a shelled body", "{public}");
    assert!(issue["text"].as_str().is_some_and(|t| t.contains("fillet")));
    assert!(issue["diagnostics"].is_string());
    assert_eq!(issue["attachments"], json!([]), "{public}");
    assert!(!public.to_string().contains(".zip"), "{public}");

    // My reports: the status and the replies of MitCad's team.
    let mine = ok(json!({"cmd": "feedback_reports", "service": fake.address}));
    assert_eq!(mine["items"].as_array().map(Vec::len), Some(1), "{mine}");
    assert_eq!(mine["items"][0]["replies_count"], 0);
    control(
        &fake,
        "feedback-reply",
        &json!({"title": "Fillet fails on a shelled body", "status": "needs_info",
                "text": "Which version of the design was it?"}),
    );
    let mine = ok(json!({"cmd": "feedback_reports", "service": fake.address}));
    let item = &mine["items"][0];
    assert_eq!(item["status"], "needs_info", "{mine}");
    assert_eq!(item["replies_count"], 1);
    assert_eq!(item["last_reply"]["staff"], true);
    let one = ok(json!({"cmd": "feedback_report", "service": fake.address, "id": item["id"]}));
    assert_eq!(
        one["report"]["replies"][0]["text"],
        "Which version of the design was it?"
    );
    control(
        &fake,
        "feedback-reply",
        &json!({"title": "Fillet fails on a shelled body", "status": "fixed", "fixed_in": "0.71"}),
    );
    let fixed = ok(json!({"cmd": "feedback_report", "service": fake.address, "id": item["id"]}));
    assert_eq!(fixed["report"]["status"], "fixed");
    assert_eq!(fixed["report"]["fixed_in"], "0.71");
}

#[test]
fn a_broken_chunk_continues_from_what_arrived() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("feedback-resume");
    let zip = file(&dir, "design.zip", 10_000);
    control(&fake, "feedback-break", &json!({"after_bytes": 3_000}));
    let answer = send(
        &fake,
        &dir.join("outbox"),
        report("Broken connection"),
        json!([{"path": zip.to_string_lossy(), "section": "design", "visibility": "private"}]),
    );
    assert!(answer["error"].is_null(), "{answer}");
    let log = fake.world().log.clone();
    assert!(
        log.iter()
            .any(|line| line.starts_with("GET /api/v1/uploads/")),
        "the offset asked again: {log:?}"
    );
    let staff = control(&fake, "feedback", &json!({}));
    let attachment = &staff["reports"][0]["attachments"][0];
    assert_eq!(attachment["stored"], true, "{staff}");
    let expected: Vec<u8> = (0..10_000).map(|i| (i % 251) as u8).collect();
    assert_eq!(attachment["sha256"], crate::workcopy::sha256_hex(&expected));
}

#[test]
fn an_offline_report_waits_and_goes_later() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("feedback-offline");
    let outbox = dir.join("outbox");
    let shot = file(&dir, "screenshot.png", 1_000);
    fake.world().offline = true;
    let answer = send(
        &fake,
        &outbox,
        report("Sent on a train"),
        json!([{"path": shot.to_string_lossy(), "section": "screenshot", "visibility": "private",
                "owned": true}]),
    );
    assert_eq!(answer["error"]["class"], "network", "{answer}");
    assert_eq!(answer["waiting"], 1);
    let waiting = ok(json!({"cmd": "feedback_waiting", "outbox": outbox.to_string_lossy()}));
    assert_eq!(waiting["titles"], json!(["Sent on a train"]));

    // Still offline: the retry fails and the report keeps waiting.
    let again = cmd(json!({"cmd": "feedback_retry", "service": fake.address,
                           "outbox": outbox.to_string_lossy()}));
    assert_eq!(again["error"]["class"], "network", "{again}");
    assert_eq!(again["waiting"], 1);

    fake.world().offline = false;
    let later = ok(json!({"cmd": "feedback_retry", "service": fake.address,
                          "outbox": outbox.to_string_lossy()}));
    assert_eq!(later["sent"].as_array().map(Vec::len), Some(1), "{later}");
    assert_eq!(later["waiting"], 0);
    let staff = control(&fake, "feedback", &json!({}));
    assert_eq!(
        staff["reports"][0]["attachments"][0]["stored"], true,
        "{staff}"
    );
}

#[test]
fn a_report_over_the_limit_is_refused_before_anything_is_sent() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("feedback-large");
    let outbox = dir.join("outbox");
    let zip = file(&dir, "Gearbox.zip", 5_000);
    let log = file(&dir, "session.log", 100);
    fake.world().log.clear();
    let answer = cmd(json!({"cmd": "feedback_send", "service": fake.address,
        "outbox": outbox.to_string_lossy(), "report": report("Too large"),
        "policy": {"max_report_bytes": 2_000},
        "attachments": [
            {"path": zip.to_string_lossy(), "section": "design", "visibility": "private"},
            {"path": log.to_string_lossy(), "section": "logs", "visibility": "private"}]}));
    assert_eq!(answer["error"]["class"], "too_large", "{answer}");
    let message = answer["error"]["message"].as_str().unwrap_or("");
    assert!(
        message.starts_with("Could not attach Gearbox.zip: reports take up to 2 kB."),
        "{message}"
    );
    assert_eq!(answer["waiting"], 0);
    assert!(fake.world().log.is_empty(), "nothing was sent");

    // The service's own limit refuses it too, and nothing keeps waiting.
    control(
        &fake,
        "feedback-policy",
        &json!({"max_report_bytes": 2_000}),
    );
    let refused = send(
        &fake,
        &outbox,
        report("Too large"),
        json!([{"path": zip.to_string_lossy(), "section": "design", "visibility": "private"}]),
    );
    assert_eq!(refused["error"]["class"], "too_large", "{refused}");
    assert_eq!(refused["waiting"], 0);
}

#[test]
fn reports_with_the_same_duplicate_key_join_one_issue() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("feedback-key");
    let outbox = dir.join("outbox");
    let mut crash = report("Crash: SIGSEGV in mitcad::fillet [mitcad-0123456789ab]");
    crash["duplicate_key"] = json!("0123456789ab");
    let first = send(&fake, &outbox, crash.clone(), json!([]));
    assert!(first["error"].is_null(), "{first}");
    assert_eq!(first["report"]["duplicate_of_known"], false);
    let second = send(&fake, &outbox, crash, json!([]));
    assert_eq!(second["report"]["duplicate_of_known"], true, "{second}");
    assert_eq!(second["report"]["occurrences"], 2);
    assert_eq!(first["report"]["issue_id"], second["report"]["issue_id"]);
    let staff = control(&fake, "feedback", &json!({}));
    assert_eq!(staff["issues"].as_array().map(Vec::len), Some(1), "{staff}");
    assert_eq!(staff["reports"][0]["key"], "mitcad-0123456789ab");
}

#[test]
fn an_organisation_member_s_report_stays_private() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("feedback-org");
    let outbox = dir.join("outbox");
    let zip = file(&dir, "design.zip", 1_000);
    control(
        &fake,
        "feedback-policy",
        &json!({"organisation": "Example Machines", "forced": true}),
    );
    // Asked public against a forced policy: the service refuses, nothing waits.
    let refused = send(
        &fake,
        &outbox,
        report("Public against the policy"),
        json!([{"path": zip.to_string_lossy(), "section": "design", "visibility": "public"}]),
    );
    assert_eq!(refused["error"]["class"], "forbidden", "{refused}");
    assert_eq!(refused["waiting"], 0);

    // With the policy the app read: every part sent private.
    let policy = ok(json!({"cmd": "feedback_policy", "service": fake.address}))["policy"].clone();
    let answer = cmd(json!({"cmd": "feedback_send", "service": fake.address,
        "outbox": outbox.to_string_lossy(), "report": report("Private to the organisation"),
        "policy": policy,
        "attachments": [{"path": zip.to_string_lossy(), "section": "design", "visibility": "public"}]}));
    assert!(answer["error"].is_null(), "{answer}");
    assert_eq!(answer["report"]["visibility"], "private");
    assert_eq!(answer["report"]["organisation_name"], "Example Machines");
    let staff = control(&fake, "feedback", &json!({}));
    let row = staff["reports"]
        .as_array()
        .and_then(|rows| rows.iter().find(|r| r["submitted"] == true))
        .cloned()
        .expect("the sent report");
    assert_eq!(row["visibility"], "private");
    assert_eq!(row["diagnostics_visibility"], "private");
    assert_eq!(row["attachments"][0]["visibility"], "private");
    let public = control(&fake, "feedback-public", &json!({}));
    assert_eq!(public["issues"], json!([]), "nothing of it shows: {public}");
}

#[test]
fn similar_issues_and_me_too() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("feedback-similar");
    let outbox = dir.join("outbox");
    let first = send(
        &fake,
        &outbox,
        report("Fillet fails on a shelled body"),
        json!([]),
    );
    assert!(first["error"].is_null(), "{first}");
    let similar =
        ok(json!({"cmd": "feedback_similar", "service": fake.address, "q": "fillet shell"}));
    let items = similar["items"].as_array().expect("items");
    assert_eq!(items.len(), 1, "{similar}");
    assert!(
        items[0]["url"]
            .as_str()
            .is_some_and(|u| u.starts_with(&fake.address))
    );
    let issue = items[0]["id"].clone();
    ok(
        json!({"cmd": "feedback_me_too", "service": fake.address, "issue_id": issue,
              "diagnostics": "MitCad 0.70", "version": "0.70.0", "platform": "linux"}),
    );
    let none = ok(json!({"cmd": "feedback_similar", "service": fake.address, "q": "sketch"}));
    assert_eq!(none["items"], json!([]));
}

#[test]
fn signed_out_feedback_is_refused_in_words() {
    let fake = FakeService::start(seeded());
    let dir = scratch("feedback-signed-out");
    let outbox = dir.join("outbox");
    let answer = send(&fake, &outbox, report("Not signed in"), json!([]));
    assert_eq!(answer["error"]["class"], "signed_out", "{answer}");
    // It waits for the sign-in.
    assert_eq!(answer["waiting"], 1);
    sign_in(&fake);
    let later = ok(json!({"cmd": "feedback_retry", "service": fake.address,
                          "outbox": outbox.to_string_lossy()}));
    assert_eq!(later["sent"].as_array().map(Vec::len), Some(1), "{later}");
}

#[test]
fn a_known_key_finds_its_issue() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let outbox = scratch("feedback-known").within("outbox");
    let unknown =
        ok(json!({"cmd": "feedback_known", "service": fake.address, "key": "0123456789ab"}));
    assert_eq!(unknown["known"], Value::Null, "{unknown}");
    let mut crash = report("Crash: SIGSEGV in mitcad::fillet [mitcad-0123456789ab]");
    crash["duplicate_key"] = json!("0123456789ab");
    let sent = send(&fake, &outbox, crash, json!([]));
    assert!(sent["error"].is_null(), "{sent}");
    let known =
        ok(json!({"cmd": "feedback_known", "service": fake.address, "key": "0123456789ab"}));
    assert_eq!(known["known"]["id"], sent["report"]["issue_id"], "{known}");
    assert_eq!(known["known"]["occurrences"], 1);
    assert_eq!(known["known"]["status"], "new");
    assert!(
        known["known"]["url"]
            .as_str()
            .is_some_and(|u| u.starts_with(&fake.address))
    );
    // Asked with the prefix too.
    let prefixed = ok(json!({"cmd": "feedback_known", "service": fake.address,
                             "key": "mitcad-0123456789ab"}));
    assert_eq!(prefixed["known"]["id"], known["known"]["id"]);
}

#[test]
fn the_reporter_answers_the_team() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let outbox = scratch("feedback-answer").within("outbox");
    let sent = send(&fake, &outbox, report("Fillet preview flickers"), json!([]));
    assert!(sent["error"].is_null(), "{sent}");
    control(
        &fake,
        "feedback-reply",
        &json!({"title": "Fillet preview flickers", "status": "needs_info",
                "text": "Which graphics card?"}),
    );
    let empty = cmd(json!({"cmd": "feedback_answer", "service": fake.address,
                           "issue_id": sent["report"]["issue_id"], "text": "  "}));
    assert_eq!(empty["error"]["class"], "invalid", "{empty}");
    ok(json!({"cmd": "feedback_answer", "service": fake.address,
              "issue_id": sent["report"]["issue_id"], "text": "A laptop's integrated one."}));
    let report = ok(json!({"cmd": "feedback_report", "service": fake.address,
                           "id": sent["report"]["id"]}));
    let replies = report["report"]["replies"].as_array().expect("replies");
    assert_eq!(replies.len(), 2, "{report}");
    assert_eq!(replies[1]["staff"], false);
    assert_eq!(replies[1]["author_name"], "Ada Example");
    assert_eq!(replies[1]["text"], "A laptop's integrated one.");
    assert_eq!(
        report["report"]["status"], "new",
        "answered: back to the team"
    );
}

#[test]
fn a_design_is_always_sent_privately() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("feedback-design-private");
    let outbox = dir.join("outbox");
    let zip = file(&dir, "design.zip", 1_000);
    let shot = file(&dir, "screenshot.png", 500);
    // Asked public: the design goes private, the screenshot as asked.
    let answer = send(
        &fake,
        &outbox,
        report("Design asked public"),
        json!([
            {"path": zip.to_string_lossy(), "section": "design", "visibility": "public"},
            {"path": shot.to_string_lossy(), "section": "screenshot", "visibility": "public"},
        ]),
    );
    assert!(answer["error"].is_null(), "{answer}");
    let staff = control(&fake, "feedback", &json!({}));
    let attachments = staff["reports"][0]["attachments"]
        .as_array()
        .expect("attachments");
    let design = attachments
        .iter()
        .find(|a| a["section"] == "design")
        .expect("the design");
    assert_eq!(design["visibility"], "private", "{staff}");
    let screenshot = attachments
        .iter()
        .find(|a| a["section"] == "screenshot")
        .expect("the screenshot");
    assert_eq!(screenshot["visibility"], "public");
    let public = control(&fake, "feedback-public", &json!({}));
    assert!(!public.to_string().contains("design.zip"), "{public}");
}
