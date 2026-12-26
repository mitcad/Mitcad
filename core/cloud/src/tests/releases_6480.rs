// SPDX-License-Identifier: MIT
//! A local project with a release marked (mitcad#3548) moves to MitCad
//! Cloud whole (mitcad#6480): the service refuses the files its releases
//! are marked in (the stand-in's rule is the service's), so they stay in
//! the local project and never wait before the designs, with and without
//! all saved history; a move that stopped at them goes on, also when one
//! of its designs was saved or uploaded since (mitcad#6664).

use std::path::Path;

use mitcad_model::file::{PROJECT_MARKER, empty_design};
use mitcad_vcs::releases::RELEASES_DIR;
use serde_json::{Value, json};

use super::{
    cmd, edit, ok, open_gearbox, project_files, save_upload, scratch, sign_in, versions_of,
};
use crate::fake::{FakeService, seeded};
use crate::workcopy::STATE_FILE;

const DESIGNS: [&str; 2] = ["lamp.mitcad", "parts/shade.mitcad"];
const FILES: [&str; 3] = [PROJECT_MARKER, "lamp.mitcad", "parts/shade.mitcad"];

fn personal(fake: &FakeService) -> Value {
    ok(json!({"cmd": "browse", "service": fake.address}))["spaces"][0]["root_id"].clone()
}

fn write(root: &Path, path: &str, data: &[u8]) {
    let full = root.join(path);
    std::fs::create_dir_all(full.parent().expect("folder")).expect("folder");
    std::fs::write(full, data).expect("file");
}

/// Makes the project of [`FILES`] in `source`, a version of both designs
/// saved and marked as a release; returns the release's file.
fn released_project(source: &Path) -> String {
    let author = mitcad_vcs::Identity::new("Ada Example", "ada@example.invalid").expect("author");
    let (repo, _) = mitcad_vcs::ProjectRepo::init(source, Some(&author)).expect("project");
    for path in DESIGNS {
        write(source, path, empty_design().as_bytes());
    }
    let saved: Vec<_> = DESIGNS.iter().map(|path| source.join(path)).collect();
    let version = repo
        .commit(&saved, "Lamp", &author)
        .expect("commit")
        .commit
        .expect("version");
    let marked = repo
        .mark_release(&saved[0], &version, None, &author)
        .expect("release");
    let file = format!("{RELEASES_DIR}/{}.json", marked.release.id);
    assert!(source.join(&file).is_file(), "the release's file");
    file
}

fn read_state(dir: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(dir.join(STATE_FILE)).expect("state")).expect("JSON")
}

fn write_state(dir: &Path, state: &Value) {
    std::fs::write(dir.join(STATE_FILE), state.to_string()).expect("state");
}

/// The state `state` as an earlier MitCad writes it, which does not know
/// that such a move is mended.
fn earlier(state: &mut Value) {
    state
        .as_object_mut()
        .expect("state")
        .remove("move_mended")
        .expect("noted in a new project's state");
}

/// A new project `name` in `dir` that an earlier MitCad moved from
/// `source` with all saved history, stopped at its release's file: the
/// folder holds every file, MitCad Cloud the marker alone. Returns the
/// project's id.
fn stopped_move(
    fake: &FakeService,
    source: &Path,
    release: &str,
    dir: &Path,
    name: &str,
) -> String {
    let made = ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal(fake),
               "name": name, "dir": dir.to_string_lossy()}),
    );
    let project = made["project"]["id"].as_str().expect("id").to_owned();
    assert_eq!(project_files(fake, &project), [PROJECT_MARKER]);
    for path in DESIGNS.iter().copied().chain([release]) {
        write(dir, path, &std::fs::read(source.join(path)).expect("file"));
    }
    project
}

/// A save of `path` as an earlier MitCad queued it.
fn queued(path: &str) -> Value {
    json!({"path": path, "file_id": null, "base_version_id": null, "saves": 1, "size": 2,
           "first_saved": 1, "last_saved": 1, "state": "waiting"})
}

#[test]
fn a_moved_project_with_a_release_uploads_whole() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let space = personal(&fake);
    let base = scratch("release-move");
    let source = base.join("Lamp");
    let release = released_project(&source);
    // Any other file in the project's `.mitcad/` folder stays too.
    write(&source, ".mitcad/other.json", b"{}");
    for history in [false, true] {
        let name = if history { "With history" } else { "Newest" };
        let dir = base.join(name);
        let mut command = json!({"cmd": "create_project", "service": fake.address,
            "parent_id": space, "name": name, "dir": dir.to_string_lossy(),
            "source": source.to_string_lossy()});
        if history {
            command["history"] = json!("all");
        }
        let moved = ok(command);
        assert!(moved["uploaded"]["stopped"].is_null(), "{moved}");
        assert_eq!(moved["status"]["waiting_files"], 0, "{moved}");
        let project = moved["project"]["id"].as_str().expect("id").to_owned();
        assert_eq!(project_files(&fake, &project), FILES, "{name}");
        // The saved versions went, or the newest ones.
        let versions = moved["history_versions"].as_u64().expect("count");
        assert_eq!(versions >= 2, history, "{moved}");
        // The release stays marked in the local project alone.
        assert!(source.join(&release).is_file());
        assert!(!dir.join(RELEASES_DIR).exists());
        // A save after the move goes as any.
        edit(&dir, "lamp.mitcad", "after the move");
        let sent = save_upload(&dir, "lamp.mitcad");
        assert_eq!(sent["uploaded"]["sent"], json!(["lamp.mitcad"]), "{sent}");
        // The service takes no release's file, so it could only stop them.
        let service = crate::http::Service::parse(fake.address.as_str()).expect("service");
        crate::session::with_api(&service, |api| {
            api.create_resource(&project, "file", &release)
        })
        .expect_err("refused");
    }
}

/// A project an earlier MitCad moved, stopped at its release's file: with
/// the newest versions the designs wait behind it; with all saved history
/// the move ended before they were queued, and the application uploads only
/// when the status says that something waits.
#[test]
fn a_move_stopped_at_a_release_goes_on() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let base = scratch("release-stopped");
    let source = base.join("Lamp");
    let release = released_project(&source);
    for history in [false, true] {
        let name = if history { "With history" } else { "Newest" };
        let dir = base.join(name);
        let project = stopped_move(&fake, &source, &release, &dir, name);
        let mut state = read_state(&dir);
        earlier(&mut state);
        state["last_failure"] = json!("bad_request");
        if history {
            state["last_upload"] = Value::Null;
        } else {
            state["queue"] = json!([queued(&release), queued(DESIGNS[0]), queued(DESIGNS[1])]);
            // Every design of the move waits: this one was put here by hand.
            write(&dir, "by-hand.mitcad", empty_design().as_bytes());
        }
        write_state(&dir, &state);

        let root = dir.to_string_lossy().into_owned();
        let status = ok(json!({"cmd": "status", "root": root}));
        assert_eq!(status["waiting_files"], 2, "{name}: {status}");
        let sent = ok(json!({"cmd": "upload", "root": root}));
        assert_eq!(sent["uploaded"]["sent"], json!(DESIGNS), "{name}: {sent}");
        assert!(sent["uploaded"]["stopped"].is_null(), "{sent}");
        assert_eq!(sent["status"]["waiting_files"], 0, "{sent}");
        assert!(sent["status"]["last_failure"].is_null(), "{sent}");
        assert_eq!(project_files(&fake, &project), FILES, "{name}");
        // Once: nothing waits at the next look, nor a design put here by
        // hand after the move went on.
        write(&dir, "by-hand.mitcad", empty_design().as_bytes());
        let status = ok(json!({"cmd": "status", "root": root}));
        assert_eq!(status["waiting_files"], 0, "{status}");
    }
}

/// The same move, with all saved history, where one design was saved in the
/// working copy before the update (mitcad#6664): it waits still, or was
/// uploaded alone. The others go with the next upload.
#[test]
fn a_move_stopped_at_a_release_goes_on_after_a_save() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let base = scratch("release-stopped-saved");
    let source = base.join("Lamp");
    let release = released_project(&source);
    for uploaded in [false, true] {
        let name = if uploaded { "Uploaded" } else { "Waiting" };
        let dir = base.join(name);
        let project = stopped_move(&fake, &source, &release, &dir, name);
        edit(&dir, DESIGNS[0], "saved since");
        if uploaded {
            let sent = save_upload(&dir, DESIGNS[0]);
            assert_eq!(sent["uploaded"]["sent"], json!([DESIGNS[0]]), "{sent}");
        }
        let mut state = read_state(&dir);
        earlier(&mut state);
        if uploaded {
            assert!(state["last_upload"].is_u64(), "{state}");
            assert_eq!(state["queue"], json!([]), "{state}");
        } else {
            state["last_upload"] = Value::Null;
            state["last_failure"] = json!("network");
            state["queue"] = json!([queued(DESIGNS[0])]);
        }
        write_state(&dir, &state);

        let rest = if uploaded {
            &DESIGNS[1..]
        } else {
            &DESIGNS[..]
        };
        let root = dir.to_string_lossy().into_owned();
        let status = ok(json!({"cmd": "status", "root": root}));
        assert_eq!(status["waiting_files"], rest.len(), "{name}: {status}");
        let sent = ok(json!({"cmd": "upload", "root": root}));
        assert_eq!(sent["uploaded"]["sent"], json!(rest), "{name}: {sent}");
        assert_eq!(sent["status"]["waiting_files"], 0, "{sent}");
        assert_eq!(project_files(&fake, &project), FILES, "{name}");
        // A design put here by hand afterwards is none of the move's.
        write(&dir, "by-hand.mitcad", empty_design().as_bytes());
        let status = ok(json!({"cmd": "status", "root": root}));
        assert_eq!(status["waiting_files"], 0, "{status}");
    }
}

/// What never goes: a design put by hand into a project opened from MitCad
/// Cloud, before it is saved there, and a file that is no design.
#[test]
fn only_what_the_service_takes_waits_for_an_upload() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "release-by-hand");
    write(&root, "by-hand.mitcad", empty_design().as_bytes());
    write(&root, "notes.txt", b"a note");
    let at = root.to_string_lossy().into_owned();
    let status = ok(json!({"cmd": "status", "root": at}));
    assert_eq!(status["waiting_files"], 0, "{status}");
    // Refused in words, and nothing of that save waits.
    let refused = cmd(json!({"cmd": "save", "root": at, "paths": ["by-hand.mitcad", "notes.txt"]}));
    assert_eq!(refused["error"]["class"], "invalid", "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("only designs")),
        "{refused}"
    );
    let status = ok(json!({"cmd": "status", "root": at}));
    assert_eq!(status["waiting_files"], 0, "{status}");
    let sent = save_upload(&root, "by-hand.mitcad");
    assert_eq!(
        sent["uploaded"]["sent"],
        json!(["by-hand.mitcad"]),
        "{sent}"
    );
    assert_eq!(versions_of(&fake, "by-hand.mitcad"), 1);
}

/// "Save as a new file" for the project's marker, which the service takes
/// at its own path only: mine is kept on this computer.
#[test]
fn a_second_marker_is_never_queued() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let dir = scratch("release-marker").within("Lamp");
    ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal(&fake),
               "name": "Marker", "dir": dir.to_string_lossy()}),
    );
    let theirs = std::fs::read(dir.join(PROJECT_MARKER)).expect("marker");
    let mut state = read_state(&dir);
    let mut waiting = queued(PROJECT_MARKER);
    for field in ["file_id", "base_version_id"] {
        let known = field.replace("base_", "");
        waiting[field] = state["files"][PROJECT_MARKER][known.as_str()].clone();
    }
    waiting["state"] = json!("conflict");
    state["queue"] = json!([waiting]);
    write_state(&dir, &state);
    // The application offers no second file (mitcad#6664).
    let status = ok(json!({"cmd": "status", "root": dir.to_string_lossy()}));
    assert_eq!(status["waiting"][0]["can_save_copy"], false, "{status}");
    let mine = b"{\"format\": \"mitcad-project\", \"version\": 1, \"mine\": 1}\n";
    write(&dir, PROJECT_MARKER, mine);
    let resolved = ok(
        json!({"cmd": "resolve", "root": dir.to_string_lossy(), "path": PROJECT_MARKER,
               "choice": "save_copy"}),
    );
    assert_eq!(resolved["status"]["waiting_files"], 0, "{resolved}");
    assert_eq!(resolved["resolved"]["choice"], "keep_local", "{resolved}");
    let copy = resolved["resolved"]["copy"].as_str().expect("copy");
    assert!(copy.starts_with(".mitcad/local/cloud-copies/"), "{copy}");
    assert_eq!(std::fs::read(dir.join(copy)).expect("mine"), mine);
    assert_eq!(
        std::fs::read(dir.join(PROJECT_MARKER)).expect("theirs"),
        theirs
    );
}
