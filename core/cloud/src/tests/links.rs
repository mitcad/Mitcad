// SPDX-License-Identifier: MIT
//! MitCad links (mitcad#2403) against the fake service: malformed and
//! hostile links are refused by `link_parse` and `link_target` before
//! anything is sent; a link to a project the account edits is a working
//! copy (its design found by its file id, a version written as a folder of
//! its own); a link to someone else's public project is a copy, its title
//! and author the service's; ids the service does not know, or a design of
//! another project, are not found.

use std::path::Path;

use reqwest::Method;
use serde_json::{Value, json};

use super::{cmd, ok, scratch, sign_in};
use crate::fake::{FakeService, seeded_links};

/// An id of the world's resource of `kind` named `name`.
fn id_of(fake: &FakeService, kind: &str, name: &str) -> String {
    fake.world()
        .resources
        .values()
        .find(|r| r.kind == kind && r.name == name)
        .map(|r| r.id.clone())
        .unwrap_or_else(|| panic!("no {kind} {name}"))
}

fn open_link(project: &str, file: Option<&str>, version: Option<u64>) -> String {
    let mut link = format!("mitcad://cloud/open?project={project}");
    if let Some(file) = file {
        link.push_str(&format!("&file={file}"));
    }
    if let Some(version) = version {
        link.push_str(&format!("&version={version}"));
    }
    link
}

fn target(fake: &FakeService, link: &str) -> Value {
    ok(json!({"cmd": "link_target", "service": fake.address, "link": link}))["target"].clone()
}

#[test]
fn hostile_links_are_refused_and_fetch_nothing() {
    let fake = FakeService::start(seeded_links());
    sign_in(&fake);
    let project = id_of(&fake, "project", "Gearbox");
    let file = id_of(&fake, "file", "housing.mitcad");
    let hostile = [
        format!("https://{}/api/v1/resources/{project}", fake.address),
        format!("mitcad://127.0.0.1/open?project={project}"),
        format!("mitcad://cloud/open?project={project}&host=127.0.0.1"),
        format!("mitcad://cloud/open?project={project}&service=http://127.0.0.1:1"),
        format!("mitcad://ada@cloud/open?project={project}"),
        format!("mitcad://cloud/open?project={project}&project={project}"),
        format!("mitcad://cloud/open?project=../resources/{project}"),
        format!("mitcad://cloud/open?project={project}%2F..%2Fspaces"),
        format!("mitcad://cloud/open?project={project}&file={file}&version=0"),
        format!("mitcad://cloud/open?project={project}&file={file}&version=two"),
        format!(
            "mitcad://cloud/open?project={project}&file={}",
            "a".repeat(600)
        ),
        format!("mitcad://cloud/run?project={project}"),
    ];
    fake.world().log.clear();
    for link in &hostile {
        let parsed = cmd(json!({"cmd": "link_parse", "link": link}));
        assert_eq!(parsed["error"]["class"], "invalid", "{link}: {parsed}");
        assert!(parsed["error"]["detail"]["code"].is_string(), "{parsed}");
        let answer = cmd(json!({"cmd": "link_target", "service": fake.address, "link": link}));
        assert_eq!(answer["error"]["class"], "invalid", "{link}: {answer}");
    }
    assert!(
        fake.world().log.is_empty(),
        "a refused link reached the service: {:?}",
        fake.world().log
    );
    // A good one is read, and names only ids.
    let parsed =
        ok(json!({"cmd": "link_parse", "link": open_link(&project, Some(&file), Some(2))}));
    assert_eq!(
        parsed["link"],
        json!({"form": "cloud/open", "project": project, "file": file, "version": 2})
    );
}

#[test]
fn a_project_the_account_edits_is_its_working_copy() {
    let fake = FakeService::start(seeded_links());
    sign_in(&fake);
    let project = id_of(&fake, "project", "Gearbox");
    let file = id_of(&fake, "file", "housing.mitcad");

    let whole = target(&fake, &open_link(&project, None, None));
    assert_eq!(whole["kind"], "working_copy", "{whole}");
    assert_eq!(whole["title"], "Gearbox");
    assert_eq!(whole["author"], "Example Machines");
    assert_eq!(whole["project"]["space"], "Example Machines");
    assert_eq!(whole["project"]["role"], "editor");
    assert!(whole["file"].is_null() && whole["version"].is_null());

    let versioned = target(&fake, &open_link(&project, Some(&file), Some(1)));
    assert_eq!(versioned["kind"], "working_copy", "{versioned}");
    assert_eq!(versioned["title"], "housing");
    assert_eq!(versioned["file"]["name"], "housing.mitcad");
    assert_eq!(versioned["version"]["number"], 1);
    assert_eq!(versioned["version"]["author_name"], "Ben Example");
    // Nothing fetched for the question: no version's content, no blob.
    assert!(
        !fake.world().log.iter().any(|line| line.contains("/blobs/")),
        "{:?}",
        fake.world().log
    );

    // The working copy, then the design and the version by their ids.
    let dir = scratch("link-working-copy").within("Gearbox");
    let opened = ok(
        json!({"cmd": "open", "service": fake.address, "id": project,
                           "dir": dir.to_string_lossy()}),
    );
    let root = opened["root"].as_str().expect("root").to_owned();
    let found = ok(json!({"cmd": "link_file", "root": root, "file": file}));
    assert_eq!(found["path"], "housing.mitcad", "{found}");
    let newest = std::fs::read(Path::new(&root).join("housing.mitcad")).expect("newest");

    let folder = scratch("link-version").within("housing v1");
    let version = ok(
        json!({"cmd": "link_version", "root": root, "file": file, "version": 1,
                            "dir": folder.to_string_lossy()}),
    );
    let written = Path::new(version["path"].as_str().expect("path")).to_path_buf();
    assert_eq!(written, folder.join("housing.mitcad"));
    assert!(folder.join(".mitcad/project.json").is_file());
    let first = std::fs::read(&written).expect("version 1");
    assert_ne!(first, newest, "version 1 is not the newest");
    assert_eq!(version["number"], 1);
    // The working copy is as it was.
    assert_eq!(
        std::fs::read(Path::new(&root).join("housing.mitcad")).expect("newest"),
        newest
    );
    // Into a folder that is not empty: refused.
    let again = cmd(
        json!({"cmd": "link_version", "root": root, "file": file, "version": 1,
                           "dir": folder.to_string_lossy()}),
    );
    assert_eq!(again["error"]["class"], "invalid", "{again}");
    // A version that is not there.
    let missing = cmd(json!({"cmd": "link_target", "service": fake.address,
                             "link": open_link(&project, Some(&file), Some(9))}));
    assert_eq!(missing["error"]["class"], "not_found", "{missing}");
}

#[test]
fn someone_elses_public_design_is_a_copy() {
    let fake = FakeService::start(seeded_links());
    sign_in(&fake);
    let project = id_of(&fake, "project", "Hex key holder");
    let file = id_of(&fake, "file", "hex-key-holder.mitcad");
    // Only what the questions send: the sign-in's own POST is not theirs.
    fake.world().log.clear();

    let whole = target(&fake, &open_link(&project, None, None));
    assert_eq!(whole["kind"], "copy", "{whole}");
    assert_eq!(whole["title"], "Hex key holder");
    assert_eq!(whole["author"], "Cleo Example");
    assert_eq!(whole["licence"], "MIT");
    assert_eq!(whole["draft"], false);
    assert!(whole["publication"].as_str().is_some_and(|p| !p.is_empty()));

    let design = target(&fake, &open_link(&project, Some(&file), Some(1)));
    assert_eq!(design["kind"], "copy", "{design}");
    assert_eq!(design["title"], "hex-key-holder");
    assert_eq!(design["file"]["path"], "hex-key-holder.mitcad");
    assert_eq!(design["version_left_out"], true);
    // The project's designs, sorted by path, for the app's panel to choose
    // from (mitcad#2459); the linked one among them by its id.
    let designs: Vec<&str> = design["designs"]
        .as_array()
        .expect("designs")
        .iter()
        .filter_map(|d| d["path"].as_str())
        .collect();
    assert_eq!(designs, ["hex-key-holder.mitcad", "hex-key-tray.mitcad"]);
    assert_eq!(design["designs"][0]["id"], file.as_str());
    assert_eq!(design["designs"][1]["name"], "hex-key-tray");
    assert_eq!(whole["designs"], design["designs"]);
    // Nothing forked or downloaded for the question.
    assert!(
        !fake
            .world()
            .log
            .iter()
            .any(|line| line.starts_with("POST ") || line.contains("/blobs/")),
        "{:?}",
        fake.world().log
    );
}

#[test]
fn unknown_ids_and_other_projects_designs_are_not_found() {
    let fake = FakeService::start(seeded_links());
    sign_in(&fake);
    let gearbox = id_of(&fake, "project", "Gearbox");
    let holder = id_of(&fake, "file", "hex-key-holder.mitcad");
    let housing = id_of(&fake, "file", "housing.mitcad");
    for link in [
        open_link("00000000-0000-4000-8000-0000000fffff", None, None),
        open_link(&gearbox, Some(&holder), None),
        // A design's id where the project's goes.
        open_link(&housing, None, None),
    ] {
        let answer = cmd(json!({"cmd": "link_target", "service": fake.address, "link": link}));
        assert_eq!(answer["error"]["class"], "not_found", "{link}: {answer}");
    }
}

#[test]
fn a_public_project_is_a_copy_without_a_sign_in() {
    let fake = FakeService::start(seeded_links());
    let project = id_of(&fake, "project", "Cable clip");
    let found = target(&fake, &open_link(&project, None, None));
    assert_eq!(found["kind"], "copy", "{found}");
    assert_eq!(found["author"], "Cleo Example");
}

/// A new hand-over id from the stand-in, as the web page asks for one
/// (mitcad#2460): no sign-in.
fn new_handoff(fake: &FakeService) -> String {
    let (status, answer) = raw(fake, Method::POST, "api/v1/link-handoffs", None);
    assert_eq!(status, 201, "{answer}");
    assert_eq!(answer["expires_in"], 600, "{answer}");
    answer["id"].as_str().expect("id").to_owned()
}

/// A request to the stand-in without a sign-in: its status and JSON.
pub(super) fn raw(
    fake: &FakeService,
    method: Method,
    path: &str,
    body: Option<&Value>,
) -> (u16, Value) {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let url = format!("{}/{path}", fake.address);
    let mut request = reqwest::blocking::Client::new().request(method, url);
    if let Some(body) = body {
        request = request
            .header("Content-Type", "application/json")
            .body(body.to_string());
    }
    let answer = request.send().expect("request");
    let status = answer.status().as_u16();
    let text = answer.text().unwrap_or_default();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// The stand-in's answer to `GET /link-handoffs/{id}`: its status and JSON.
fn handoff_state(fake: &FakeService, id: &str) -> (u16, Value) {
    let path = format!("api/v1/link-handoffs/{id}");
    raw(fake, Method::GET, &path, None)
}

fn reports(fake: &FakeService, id: &str) -> Vec<String> {
    fake.world()
        .handoffs
        .handoffs
        .get(id)
        .map(|handoff| handoff.states.clone())
        .unwrap_or_default()
}

fn report(fake: &FakeService, id: &str, state: &str) -> Value {
    cmd(json!({"cmd": "link_handoff", "service": fake.address, "handoff": id, "state": state}))
}

#[test]
fn the_stand_in_keeps_handoffs_for_ten_minutes() {
    let fake = FakeService::start(seeded_links());
    let id = new_handoff(&fake);
    assert!(crate::link::is_handoff(&id), "{id}");
    assert_ne!(new_handoff(&fake), id, "every id is new");
    assert_eq!(
        handoff_state(&fake, &id),
        (200, json!({"id": id, "state": "waiting"}))
    );
    let put = |id: &str, body: Value| {
        let path = format!("api/v1/link-handoffs/{id}");
        raw(&fake, Method::PUT, &path, Some(&body)).0
    };
    assert_eq!(put(&id, json!({"state": "received"})), 204);
    assert_eq!(put(&id, json!({"state": "opened"})), 204);
    assert_eq!(handoff_state(&fake, &id).1["state"], "opened");
    // Another state, or none: refused, nothing kept.
    assert_eq!(put(&id, json!({"state": "done"})), 400);
    assert_eq!(put(&id, json!({})), 400);
    assert_eq!(reports(&fake, &id), ["received", "opened"]);
    // An id it does not know.
    let unknown = "unknownHandoff-0000000";
    assert_eq!(put(unknown, json!({"state": "opened"})), 404);
    assert_eq!(handoff_state(&fake, unknown).0, 404);
    // /fake/state has each id's reports for the UI tests.
    let (_, state) = raw(&fake, Method::POST, "fake/state", None);
    assert_eq!(
        state["handoffs"][&id],
        json!(["received", "opened"]),
        "{state}"
    );
    // Ten minutes later: gone.
    let expired = raw(&fake, Method::POST, "fake/handoffs-expire", None);
    assert_eq!(expired.0, 200);
    assert_eq!(handoff_state(&fake, &id).0, 404);
    assert_eq!(put(&id, json!({"state": "opened"})), 404);
}

#[test]
fn link_handoff_reports_each_state_without_a_sign_in() {
    let fake = FakeService::start(seeded_links());
    let id = new_handoff(&fake);
    fake.world().log.clear();
    for state in ["received", "cancelled", "opened", "failed"] {
        let answer = report(&fake, &id, state);
        assert!(answer["error"].is_null(), "{state}: {answer}");
        assert_eq!(answer["reported"], state);
    }
    assert_eq!(
        reports(&fake, &id),
        ["received", "cancelled", "opened", "failed"]
    );
    // Only the reports went to the service: no sign-in, nothing else.
    let log = fake.world().log.clone();
    assert_eq!(log.len(), 4, "{log:?}");
    let put = format!("PUT /api/v1/link-handoffs/{id}");
    assert!(log.iter().all(|line| *line == put), "{log:?}");

    // An id the service does not know, or one whose time has passed:
    // not found, for the app to log.
    let unknown = report(&fake, "unknownHandoff-0000000", "opened");
    assert_eq!(unknown["error"]["class"], "not_found", "{unknown}");
    // Malformed ids and states are refused before anything is sent.
    fake.world().log.clear();
    for (handoff, state) in [
        ("short", "opened"),
        ("../../spaces/aaaaaaaaaa", "opened"),
        ("unknownHandoff-000000=", "opened"),
        (id.as_str(), "done"),
        (id.as_str(), ""),
    ] {
        let answer = report(&fake, handoff, state);
        assert_eq!(
            answer["error"]["class"], "invalid",
            "{handoff} {state}: {answer}"
        );
    }
    assert!(fake.world().log.is_empty(), "{:?}", fake.world().log);
    // A service that is not there: a network failure, not a panic.
    let gone = cmd(
        json!({"cmd": "link_handoff", "service": "http://127.0.0.1:9",
                          "handoff": id, "state": "opened"}),
    );
    assert_eq!(gone["error"]["class"], "network", "{gone}");
}

#[test]
fn a_link_with_a_handoff_reads_as_without_one() {
    let fake = FakeService::start(seeded_links());
    sign_in(&fake);
    let project = id_of(&fake, "project", "Gearbox");
    let file = id_of(&fake, "file", "housing.mitcad");
    let id = new_handoff(&fake);
    let link = format!("{}&handoff={id}", open_link(&project, Some(&file), Some(1)));
    let parsed = ok(json!({"cmd": "link_parse", "link": link}));
    assert_eq!(
        parsed["link"],
        json!({"form": "cloud/open", "project": project, "file": file, "version": 1,
               "handoff": id})
    );
    // What it opens is the same; reading it reports nothing by itself.
    let with = target(&fake, &link);
    let without = target(&fake, &open_link(&project, Some(&file), Some(1)));
    assert_eq!(with, without);
    assert!(reports(&fake, &id).is_empty());
    // A malformed hand-over id refuses the whole link.
    let bad = cmd(json!({"cmd": "link_target", "service": fake.address,
                         "link": format!("{}&handoff=x", open_link(&project, None, None))}));
    assert_eq!(bad["error"]["class"], "invalid", "{bad}");
    assert_eq!(bad["error"]["detail"]["code"], "handoff", "{bad}");
}
