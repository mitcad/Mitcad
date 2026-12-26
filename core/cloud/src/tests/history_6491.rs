// SPDX-License-Identifier: MIT
//! Move to MitCad Cloud with all saved history, interrupted (mitcad#6491):
//! the connection lost, the storage full, cancelled. The working copy's next
//! upload goes on with the saved versions not stored yet and brings every
//! design; versions that cannot go any more are left out, the design named.
//! A save made while the saved versions go waits too (mitcad#6838).

use std::path::{Path, PathBuf};

use mitcad_vcs::remote::Control;
use serde_json::{Value, json};

use super::{Scratch, edit, file_id, ok, scratch, sign_in, versions_of};
use crate::fake::{Action, FakeService, Rule, Trigger, seeded};
use crate::workcopy::sha256_hex;

/// Longer than any test runs: a test ends the outage itself.
const OUTAGE_SECONDS: u64 = 3600;

/// The stand-in with Ada signed in, where storing her `nth` version of a
/// design sets off `then`.
fn service_that(nth: usize, then: Action) -> FakeService {
    let mut world = seeded();
    let ada = world.accounts[0].id.clone();
    world.rules = vec![Rule {
        by: ada.clone(),
        on: Trigger::Version { nth },
        actor: ada,
        then,
        done: false,
    }];
    let fake = FakeService::start(world);
    sign_in(&fake);
    fake
}

/// A local project with version history: each design of `designs` with its
/// saved versions' texts, oldest first.
fn local_project(name: &str, designs: &[(&str, &[&str])]) -> Scratch {
    let source = scratch(name).within("Lamp");
    let author = mitcad_vcs::Identity::new("Ada Example", "ada@example.invalid").expect("author");
    let (repo, _) = mitcad_vcs::ProjectRepo::init(&source, Some(&author)).expect("project");
    for (path, texts) in designs {
        let design = source.join(path);
        std::fs::create_dir_all(design.parent().expect("folder")).expect("folder");
        std::fs::write(&design, mitcad_model::file::empty_design()).expect("design");
        for text in *texts {
            edit(&source, path, text);
            repo.commit(std::slice::from_ref(&design), text, &author)
                .expect("commit");
        }
    }
    source
}

/// The command that moves `source` with all its saved history into `dir`.
fn move_command(fake: &FakeService, source: &Path, dir: &Path) -> Value {
    let browse = ok(json!({"cmd": "browse", "service": fake.address}));
    json!({"cmd": "create_project", "service": fake.address,
           "parent_id": browse["spaces"][0]["root_id"], "name": "Lamp",
           "dir": dir.to_string_lossy(), "source": source.to_string_lossy(),
           "history": "all", "licence": "CC-BY-4.0"})
}

fn upload(root: &Path) -> Value {
    ok(json!({"cmd": "upload", "root": root.to_string_lossy()}))
}

/// The texts of a design's versions in the stand-in, oldest first.
fn texts_of(fake: &FakeService, path: &str) -> Vec<String> {
    let id = file_id(fake, path);
    let world = fake.world();
    let space = world.resources[&id].space.clone();
    world
        .versions
        .get(&id)
        .into_iter()
        .flatten()
        .map(|version| {
            let data = &world.blobs[&(space.clone(), version.content.0.clone())];
            let design: Value = serde_json::from_slice(data).expect("design");
            design["comment_for_test"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

/// The waiting saves' paths of an answer's `status`.
fn waiting(answer: &Value) -> Vec<&str> {
    answer["status"]["waiting"]
        .as_array()
        .expect("waiting")
        .iter()
        .filter_map(|w| w["path"].as_str())
        .collect()
}

const DESIGNS: [(&str, &[&str]); 2] = [
    ("lamp.mitcad", &["lamp 1", "lamp 2"]),
    ("parts/shade.mitcad", &["shade 1", "shade 2"]),
];

// The connection is lost after the first design's versions: the project is
// made, so the move answers with its working copy, which holds what waits;
// the next upload brings the other design's versions, its unsaved change and
// a design without a saved version.
#[test]
fn an_interrupted_move_goes_on_at_the_next_upload() {
    let fake = service_that(
        2,
        Action::GoOffline {
            seconds: OUTAGE_SECONDS,
        },
    );
    let source = local_project("interrupted-source", &DESIGNS);
    edit(&source, "parts/shade.mitcad", "shade unsaved");
    std::fs::write(
        source.join("hook.mitcad"),
        mitcad_model::file::empty_design(),
    )
    .expect("design");
    let dir = scratch("interrupted-copy").within("Lamp");
    let moved = ok(move_command(&fake, &source, &dir));
    assert_eq!(moved["uploaded"]["stopped"]["class"], "network", "{moved}");
    assert_eq!(moved["root"], json!(dir.to_string_lossy()));
    assert_eq!(moved["status"]["last_failure"], "network", "{moved}");
    assert_eq!(
        moved["status"]["history_waiting"],
        json!(["parts/shade.mitcad"]),
        "{moved}"
    );
    assert_eq!(waiting(&moved), ["hook.mitcad", "parts/shade.mitcad"]);
    assert_eq!(
        moved["queued"],
        json!(["hook.mitcad", "parts/shade.mitcad"])
    );
    assert_eq!(texts_of(&fake, "lamp.mitcad"), ["lamp 1", "lamp 2"]);

    // Still offline: everything goes on waiting.
    let offline = upload(&dir);
    assert_eq!(
        offline["uploaded"]["stopped"]["class"], "network",
        "{offline}"
    );
    assert_eq!(waiting(&offline), ["hook.mitcad", "parts/shade.mitcad"]);

    fake.world().offline_until = None;
    let done = upload(&dir);
    assert!(done["uploaded"]["stopped"].is_null(), "{done}");
    assert_eq!(
        done["uploaded"]["sent"],
        json!(["hook.mitcad", "parts/shade.mitcad"]),
        "{done}"
    );
    // The two designs' versions, and the project's own files'.
    assert!(
        done["uploaded"]["history_versions"]
            .as_u64()
            .is_some_and(|n| n >= 4),
        "{done}"
    );
    assert!(done["uploaded"]["history_left_out"].is_null(), "{done}");
    assert_eq!(done["status"]["waiting_files"], 0, "{done}");
    assert_eq!(done["status"]["history_waiting"], json!([]), "{done}");
    assert_eq!(done["status"]["last_failure"], Value::Null, "{done}");
    assert_eq!(texts_of(&fake, "lamp.mitcad"), ["lamp 1", "lamp 2"]);
    assert_eq!(
        texts_of(&fake, "parts/shade.mitcad"),
        ["shade 1", "shade 2", "shade unsaved"]
    );
    assert_eq!(versions_of(&fake, "hook.mitcad"), 1);
    // Told once: another upload has nothing to send.
    let again = upload(&dir);
    assert!(again["uploaded"]["history_versions"].is_null(), "{again}");
    assert_eq!(again["uploaded"]["sent"], json!([]), "{again}");
}

// The storage fills up in the middle of a design's versions, and the local
// project is moved away before there is room: the newest version of every
// design goes, and the answer names the designs without their earlier ones.
#[test]
fn versions_that_cannot_be_read_any_more_leave_the_newest() {
    let fake = service_that(
        1,
        Action::FillStorage {
            seconds: OUTAGE_SECONDS,
        },
    );
    let source = local_project("full-source", &DESIGNS);
    let dir = scratch("full-copy").within("Lamp");
    let moved = ok(move_command(&fake, &source, &dir));
    assert_eq!(
        moved["uploaded"]["stopped"]["class"], "quota_exceeded",
        "{moved}"
    );
    assert_eq!(moved["status"]["last_failure"], "quota_exceeded", "{moved}");
    assert_eq!(moved["status"]["waiting"][0]["path"], "lamp.mitcad");
    assert_eq!(moved["status"]["waiting"][0]["state"], "quota_full");
    assert_eq!(
        moved["status"]["history_waiting"],
        json!(["lamp.mitcad", "parts/shade.mitcad"]),
        "{moved}"
    );
    fake.world().full_until = None;
    let away: PathBuf = source.with_file_name("Lamp elsewhere");
    std::fs::rename(&*source, &away).expect("moved away");
    let done = upload(&dir);
    assert_eq!(
        done["uploaded"]["history_left_out"],
        json!(["lamp.mitcad", "parts/shade.mitcad"]),
        "{done}"
    );
    assert_eq!(
        done["uploaded"]["sent"],
        json!(["lamp.mitcad", "parts/shade.mitcad"]),
        "{done}"
    );
    assert_eq!(done["status"]["waiting_files"], 0, "{done}");
    assert_eq!(texts_of(&fake, "lamp.mitcad"), ["lamp 1", "lamp 2"]);
    assert_eq!(texts_of(&fake, "parts/shade.mitcad"), ["shade 2"]);
}

// Someone else saved the design before the move went on: older versions
// never go on theirs. That design waits for the user's choice, as any lost
// race, and the other one goes with all its versions.
#[test]
fn older_versions_never_go_on_someone_elses() {
    let fake = service_that(
        1,
        Action::GoOffline {
            seconds: OUTAGE_SECONDS,
        },
    );
    let source = local_project("raced-source", &DESIGNS);
    let dir = scratch("raced-copy").within("Lamp");
    let moved = ok(move_command(&fake, &source, &dir));
    assert_eq!(moved["uploaded"]["stopped"]["class"], "network", "{moved}");
    let lamp = file_id(&fake, "lamp.mitcad");
    {
        let ben = super::ben(&fake);
        let mut world = fake.world();
        world.put_version(&lamp, &ben, b"{\"comment_for_test\": \"Ben's\"}", &[]);
        world.offline_until = None;
    }
    let done = upload(&dir);
    assert_eq!(
        done["uploaded"]["history_left_out"],
        json!(["lamp.mitcad"]),
        "{done}"
    );
    assert_eq!(done["uploaded"]["held"], json!(["lamp.mitcad"]), "{done}");
    assert_eq!(done["status"]["waiting"][0]["state"], "conflict", "{done}");
    assert_eq!(texts_of(&fake, "lamp.mitcad"), ["lamp 1", "Ben's"]);
    assert_eq!(
        texts_of(&fake, "parts/shade.mitcad"),
        ["shade 1", "shade 2"]
    );
}

// One part of a project (mitcad#2336) goes on from its own folder of the
// local project, without the versions saved there since the move; a version
// that was stored while its answer was lost does not go twice.
#[test]
fn a_part_goes_on_and_no_version_goes_twice() {
    let fake = service_that(
        1,
        Action::GoOffline {
            seconds: OUTAGE_SECONDS,
        },
    );
    let path = "parts/shade.mitcad";
    let source = local_project("part-source", &[(path, &["shade 1", "shade 2", "shade 3"])]);
    let second = {
        let history = crate::workcopy::local_history(&source, &[path.to_owned()]).expect("history");
        history[0].1[1].content.clone()
    };
    let dir = scratch("part-copy").within("Parts");
    let mut command = move_command(&fake, &source, &dir);
    command["part"] = json!("parts");
    let moved = ok(command);
    assert_eq!(moved["uploaded"]["stopped"]["class"], "network", "{moved}");
    assert_eq!(moved["history_versions"], 1, "{moved}");
    {
        let shade = file_id(&fake, "shade.mitcad");
        let mut world = fake.world();
        let ada = world.accounts[0].id.clone();
        world.put_version(&shade, &ada, &second, &[]);
        world.offline_until = None;
    }
    edit(&source, path, "shade after the move");
    let author = mitcad_vcs::Identity::new("Ada Example", "ada@example.invalid").expect("author");
    mitcad_vcs::ProjectRepo::open(&source)
        .expect("project")
        .commit(&[source.join(path)], "After the move", &author)
        .expect("commit");
    let done = upload(&dir);
    assert_eq!(done["uploaded"]["history_versions"], 3, "{done}");
    assert_eq!(
        done["uploaded"]["sent"],
        json!([".mitcad/project.json"]),
        "{done}"
    );
    assert_eq!(done["status"]["waiting_files"], 0, "{done}");
    assert_eq!(
        texts_of(&fake, "shade.mitcad"),
        ["shade 1", "shade 2", "shade 3"]
    );
}

// Cancelled before its first version: the project is made, so the move
// answers with the working copy, and the next upload brings everything.
#[test]
fn a_cancelled_move_goes_on_at_the_next_upload() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let source = local_project("cancelled-source", &DESIGNS);
    let dir = scratch("cancelled-copy").within("Lamp");
    let control = Control::new();
    control.cancel();
    let command = move_command(&fake, &source, &dir);
    let moved: Value =
        serde_json::from_str(&crate::api::run(&command.to_string(), Some(&control))).expect("JSON");
    assert!(moved["error"].is_null(), "{moved}");
    assert_eq!(
        moved["uploaded"]["stopped"]["class"], "cancelled",
        "{moved}"
    );
    assert_eq!(moved["history_versions"], 0, "{moved}");
    let done = upload(&dir);
    assert_eq!(done["status"]["waiting_files"], 0, "{done}");
    for (path, texts) in DESIGNS {
        assert_eq!(texts_of(&fake, path), texts, "{path}");
    }
    // The contents are the saved versions' own.
    let lamp = std::fs::read(source.join("lamp.mitcad")).expect("design");
    let world_newest = {
        let id = file_id(&fake, "lamp.mitcad");
        fake.world().versions[&id]
            .last()
            .map(|v| v.content.0.clone())
    };
    assert_eq!(world_newest, Some(sha256_hex(&lamp)));
}

// Another window saves a design of the working copy while the service still
// answers about the first saved version, and the connection is lost then:
// the save waits with the rest and goes with the next upload (mitcad#6838).
#[test]
fn a_save_made_while_the_saved_versions_go_waits_too() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let source = local_project("saving-source", &DESIGNS);
    let dir = scratch("saving-copy").within("Lamp");
    let command = move_command(&fake, &source, &dir);
    let missing = "/blobs/missing";
    fake.world().hold_answers = Some(missing.to_owned());
    let moving = std::thread::spawn(move || ok(command));
    let since = std::time::Instant::now();
    while !fake.world().log.iter().any(|line| line.contains(missing)) {
        assert!(
            since.elapsed() < std::time::Duration::from_secs(20),
            "no saved version went"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let hook = "hook.mitcad";
    std::fs::write(dir.join(hook), mitcad_model::file::empty_design()).expect("design");
    ok(json!({"cmd": "save", "root": dir.to_string_lossy(), "paths": [hook]}));
    {
        let mut world = fake.world();
        world.offline = true;
        world.hold_answers = None;
    }
    let moved = moving.join().expect("the move's thread");
    assert_eq!(moved["uploaded"]["stopped"]["class"], "network", "{moved}");
    assert!(waiting(&moved).contains(&hook), "{moved}");
    let status = ok(json!({"cmd": "status", "root": dir.to_string_lossy()}));
    assert!(
        waiting(&json!({"status": status})).contains(&hook),
        "{status}"
    );
    fake.world().offline = false;
    let done = upload(&dir);
    assert_eq!(done["uploaded"]["sent"], json!([hook]), "{done}");
    assert_eq!(done["status"]["waiting_files"], 0, "{done}");
    for (path, texts) in DESIGNS {
        assert_eq!(texts_of(&fake, path), texts, "{path}");
    }
}
