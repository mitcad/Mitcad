// SPDX-License-Identifier: MIT
//! A chat conversation saved with a single-file design (mitcad#3289) never
//! goes to MitCad Cloud: a design copied into a cloud project's folder with
//! one is saved and uploaded without it, and the folder's file matches the
//! version uploaded. Before the folder's file is written without it, the
//! conversation is kept in a single-file copy outside the project
//! (mitcad#3620): on a save, an upload and a folder made a project; files
//! copied from a local project that keeps its own are not copied again. A
//! part of a local project whose saved history cannot go is refused before a
//! project is made for it (mitcad#6461).

use serde_json::{Value, json};

use mitcad_model::file::conversation;

use super::{file_id, open_gearbox, save_upload, sign_in};
use crate::fake::{FakeService, seeded};

#[test]
fn a_design_with_a_saved_conversation_is_uploaded_without_it() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "conversation");
    let full = root.join("housing.mitcad");
    let mut design: Value =
        serde_json::from_slice(&std::fs::read(&full).expect("design")).expect("JSON");
    design["conversation"] = json!({
        "format": conversation::FORMAT, "version": 1, "saved": "2026-12-04T12:30:00Z",
        "entries": [{"v": 1, "role": "user", "text": "a housing with four bolt holes"}]});
    std::fs::write(&full, serde_json::to_string_pretty(&design).expect("text")).expect("write");

    let answer = save_upload(&root, "housing.mitcad");
    assert_eq!(
        answer["uploaded"]["sent"],
        json!(["housing.mitcad"]),
        "{answer}"
    );
    let local = std::fs::read_to_string(&full).expect("design");
    assert!(!conversation::has_conversation(&local));
    let id = file_id(&fake, "housing.mitcad");
    let world = fake.world();
    let newest = world.versions[&id].last().expect("a version");
    let uploaded = world
        .blobs
        .iter()
        .find(|((_, sha), _)| *sha == newest.content.0)
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        .expect("the uploaded design");
    assert!(!conversation::has_conversation(&uploaded));
    assert!(!uploaded.contains("four bolt holes"));
    assert_eq!(uploaded, local);
}

#[test]
fn a_saved_history_that_holds_a_conversation_is_not_moved() {
    let saved = |text: &str| crate::workcopy::Saved {
        content: text.as_bytes().to_vec(),
        stored: Vec::new(),
        message: String::new(),
    };
    let clean = "{\"format\": \"mitcad\", \"version\": 2}";
    let holding = "{\"format\": \"mitcad\", \"version\": 2, \"conversation\": {}}";
    let history = vec![
        ("lamp.mitcad".to_owned(), vec![saved(clean)]),
        // Not a design: its text is no conversation of one.
        ("notes.json".to_owned(), vec![saved(holding)]),
    ];
    assert!(crate::workcopy::refuse_conversations(&history).is_ok());
    let history = vec![("lamp.mitcad".to_owned(), vec![saved(clean), saved(holding)])];
    let refused = crate::workcopy::refuse_conversations(&history).expect_err("refused");
    assert!(refused.message.contains("chat conversation"), "{refused:?}");
}

/// The conversation the mitcad#3620 tests save in a design file.
fn snapshot() -> Value {
    json!({"format": conversation::FORMAT, "version": 1, "saved": "2026-12-06T09:00:00Z",
           "entries": [{"v": 1, "role": "user", "text": "a shaft with two keyways"}]})
}

/// Writes `snapshot()` into the design file `full`, as a single-file
/// design copied over it would have it.
fn put_conversation(full: &std::path::Path) {
    let mut design: Value =
        serde_json::from_slice(&std::fs::read(full).expect("design")).expect("JSON");
    design["conversation"] = snapshot();
    std::fs::write(full, serde_json::to_string_pretty(&design).expect("text")).expect("write");
}

/// The copy `kept` names (an answer's `kept` entry for `path`): a single
/// file in no project, in the folder that holds `root`, named after the
/// design, that opens with the chat.
fn check_kept_copy(kept: &Value, path: &str, root: &std::path::Path) -> std::path::PathBuf {
    use mitcad_model::testing::MockKernel;
    assert_eq!(kept["path"], path, "{kept}");
    let copy = std::path::PathBuf::from(kept["copy"].as_str().expect("copy"));
    let stem = path.trim_end_matches(".mitcad");
    assert_eq!(
        copy.file_name().expect("name").to_string_lossy(),
        format!("{stem} with conversation.mitcad")
    );
    assert_eq!(
        std::fs::canonicalize(copy.parent().expect("folder")).expect("folder"),
        std::fs::canonicalize(root.parent().expect("holder")).expect("holder")
    );
    assert!(mitcad_model::Project::find(&copy).is_none());
    let opened =
        mitcad_model::Document::load_design(&copy, MockKernel::default()).expect("the copy opens");
    assert_eq!(opened.design_conversation(), Some(snapshot()));
    copy
}

/// mitcad#3620: a design file of a cloud project's folder that holds a
/// saved conversation (a single-file design copied in) keeps it in a
/// single-file copy outside the project before the folder's file is
/// written without it: the save names the copy, which opens with the chat;
/// the folder's file and the version uploaded hold none, and saving again
/// makes no other copy.
#[test]
fn a_save_keeps_the_conversation_outside_the_cloud_project() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "conversation-kept");
    let full = root.join("shaft.mitcad");
    put_conversation(&full);

    let saved = super::ok(
        json!({"cmd": "save", "root": root.to_string_lossy(), "paths": ["shaft.mitcad"]}),
    );
    assert_eq!(saved["queued"], json!(["shaft.mitcad"]), "{saved}");
    let kept = saved["kept"].as_array().expect("kept");
    assert_eq!(kept.len(), 1, "{saved}");
    let copy = check_kept_copy(&kept[0], "shaft.mitcad", &root);
    let local = std::fs::read_to_string(&full).expect("design");
    assert!(!conversation::has_conversation(&local));

    let uploaded = super::ok(json!({"cmd": "upload", "root": root.to_string_lossy()}));
    assert_eq!(
        uploaded["uploaded"]["sent"],
        json!(["shaft.mitcad"]),
        "{uploaded}"
    );
    assert!(uploaded["uploaded"]["kept"].is_null(), "{uploaded}");
    let id = file_id(&fake, "shaft.mitcad");
    let world = fake.world();
    let newest = world.versions[&id].last().expect("a version");
    let sent = world
        .blobs
        .iter()
        .find(|((_, sha), _)| *sha == newest.content.0)
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        .expect("the uploaded design");
    drop(world);
    assert!(!conversation::has_conversation(&sent));
    assert!(!sent.contains("two keyways"));
    // The version uploaded is the folder's file.
    assert_eq!(sent, std::fs::read_to_string(&full).expect("design"));

    let again = super::ok(
        json!({"cmd": "save", "root": root.to_string_lossy(), "paths": ["shaft.mitcad"]}),
    );
    assert!(again["kept"].is_null(), "{again}");
    let second = copy.with_file_name("shaft with conversation 2.mitcad");
    assert!(!second.exists());
}

/// mitcad#3620: a design file given a saved conversation after its save was
/// queued keeps it outside the project when the upload takes it out: the
/// upload's answer names the copy.
#[test]
fn an_upload_keeps_the_conversation_outside_the_cloud_project() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "conversation-upload");
    // A change that keeps the design as it was (the copy outside the
    // project is made of a design MitCad reads whole).
    let full = root.join("shaft.mitcad");
    let text = std::fs::read_to_string(&full).expect("design");
    std::fs::write(&full, format!("{text}\n")).expect("write");
    let saved = super::ok(
        json!({"cmd": "save", "root": root.to_string_lossy(), "paths": ["shaft.mitcad"]}),
    );
    assert!(saved["kept"].is_null(), "{saved}");
    put_conversation(&full);

    let uploaded = super::ok(json!({"cmd": "upload", "root": root.to_string_lossy()}));
    assert_eq!(
        uploaded["uploaded"]["sent"],
        json!(["shaft.mitcad"]),
        "{uploaded}"
    );
    let kept = uploaded["uploaded"]["kept"].as_array().expect("kept");
    assert_eq!(kept.len(), 1, "{uploaded}");
    check_kept_copy(&kept[0], "shaft.mitcad", &root);
    let local = std::fs::read_to_string(&full).expect("design");
    assert!(!conversation::has_conversation(&local));
}

/// mitcad#3620: a folder of single-file designs made a MitCad Cloud project
/// (`upload_existing`): a design's saved conversation is kept in a copy
/// outside the project, which the answer names; the folder's file and the
/// version hold none. A project moved from a local one (`source`) leaves
/// the conversation of its copy out without another copy, as the file it
/// was copied from keeps it.
#[test]
fn a_folder_made_a_cloud_project_keeps_a_conversation_outside_it() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let browse = super::ok(json!({"cmd": "browse", "service": fake.address}));
    let personal = browse["spaces"][0]["root_id"].clone();
    let holder = super::scratch("conversation-folder");
    let folder = holder.join("Lamp");
    std::fs::create_dir_all(&folder).expect("folder");
    let full = folder.join("lamp.mitcad");
    std::fs::write(&full, mitcad_model::file::empty_design()).expect("design");
    put_conversation(&full);

    let made = super::ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
               "name": "Lamp", "dir": folder.to_string_lossy(), "upload_existing": true}),
    );
    let sent = made["uploaded"]["sent"].as_array().expect("sent");
    assert!(sent.contains(&json!("lamp.mitcad")), "{made}");
    let kept = made["kept"].as_array().expect("kept");
    assert_eq!(kept.len(), 1, "{made}");
    check_kept_copy(&kept[0], "lamp.mitcad", &folder);
    let local = std::fs::read_to_string(&full).expect("design");
    assert!(!conversation::has_conversation(&local));

    // Moved from a local project whose design file holds one: the local
    // file keeps it, and nothing is kept beside the new project's folder.
    let source = super::scratch("conversation-source").within("Shelf");
    std::fs::create_dir_all(source.join(".mitcad")).expect("source");
    std::fs::write(
        source.join(mitcad_model::file::PROJECT_MARKER),
        "{\"format\": \"mitcad-project\", \"version\": 1}\n",
    )
    .expect("marker");
    let original = source.join("shelf.mitcad");
    std::fs::write(&original, mitcad_model::file::empty_design()).expect("design");
    put_conversation(&original);
    let before = std::fs::read(&original).expect("design");
    let target_holder = super::scratch("conversation-moved");
    let target = target_holder.join("Shelf");
    let moved = super::ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
               "name": "Shelf", "dir": target.to_string_lossy(),
               "source": source.to_string_lossy()}),
    );
    assert!(moved["kept"].is_null(), "{moved}");
    assert!(
        !target_holder
            .join("shelf with conversation.mitcad")
            .exists()
    );
    assert_eq!(std::fs::read(&original).expect("design"), before);
    let copied = std::fs::read_to_string(target.join("shelf.mitcad")).expect("copy");
    assert!(!conversation::has_conversation(&copied));
}

/// Runs git in `root`; false when git is not installed.
fn git(root: &std::path::Path, args: &[&str]) -> bool {
    let Ok(output) = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "user.name=Ada Example"])
        .args(["-c", "user.email=ada@example.invalid"])
        .args(args)
        .output()
    else {
        return false;
    };
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    true
}

/// mitcad#6461: one part of a local project moved with all its saved
/// history. A saved version that holds a conversation (committed by another
/// program; MitCad records none), or whose B-rep data is missing from the
/// history, is refused before anything is made: no project in MitCad Cloud,
/// nothing in the new folder, so a second try into it works. Another part
/// of the same project, whose own files' history is fine, moves.
#[test]
fn a_part_whose_history_cannot_go_is_refused_before_a_project_is_made() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let browse = super::ok(json!({"cmd": "browse", "service": fake.address}));
    let personal = browse["spaces"][0]["root_id"].clone();
    let base = super::scratch("conversation-part");
    let source = base.join("Workbench");
    let author = mitcad_vcs::Identity::new("Ada Example", "ada@example.invalid").expect("author");
    let (repo, _) = mitcad_vcs::ProjectRepo::init(&source, Some(&author)).expect("project");
    let empty = mitcad_model::file::empty_design();
    let mut bodiless: Value = serde_json::from_str(&empty).expect("design");
    bodiless["features"] = json!([{"type": "base", "bodies": [{"brep": {
        "sha256": mitcad_model::Sha256::of(b"a body that is nowhere").to_string()}}]}]);
    let designs = [
        ("legs/leg.mitcad", empty.clone()),
        ("top/board.mitcad", empty.clone()),
        ("vise/jaw.mitcad", bodiless.to_string()),
    ];
    for (path, text) in &designs {
        let full = source.join(path);
        std::fs::create_dir_all(full.parent().expect("folder")).expect("folder");
        std::fs::write(full, text).expect("design");
    }
    let saved: Vec<std::path::PathBuf> =
        designs.iter().map(|(path, _)| source.join(path)).collect();
    repo.commit(&saved, "Workbench", &author).expect("commit");
    // The leg's second version holds a conversation, its file now does not.
    put_conversation(&source.join("legs/leg.mitcad"));
    let recorded = git(&source, &["add", "legs/leg.mitcad"])
        && git(&source, &["commit", "-q", "-m", "With a chat"]);
    std::fs::write(source.join("legs/leg.mitcad"), &empty).expect("design");
    if !recorded {
        eprintln!("git is not installed: the version with a conversation is skipped");
    }

    let copies = base.join("copies");
    let move_part = |part: &str| {
        super::cmd(
            json!({"cmd": "create_project", "service": fake.address, "parent_id": personal,
                   "name": part, "source": source.to_string_lossy(), "part": part,
                   "history": "all", "dir": copies.join(part).to_string_lossy()}),
        )
    };
    let mut refusals = vec![("vise", "B-rep data")];
    if recorded {
        refusals.push(("legs", "chat conversation"));
    }
    for (part, why) in refusals {
        let refused = move_part(part);
        assert_eq!(refused["error"]["class"], "invalid", "{refused}");
        assert!(
            refused["error"]["message"]
                .as_str()
                .is_some_and(|message| message.contains(why)),
            "{refused}"
        );
        assert!(
            !fake.world().state_has_project(part),
            "a project was made for {part}"
        );
        assert!(!copies.join(part).exists(), "a folder was made for {part}");
    }

    let moved = move_part("top");
    assert!(moved["error"].is_null(), "{moved}");
    assert_eq!(moved["history_versions"], 1, "{moved}");
    assert!(copies.join("top/board.mitcad").is_file());
    assert_eq!(super::versions_of(&fake, "board.mitcad"), 1);
}
