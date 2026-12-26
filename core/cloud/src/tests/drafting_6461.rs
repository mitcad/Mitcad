// SPDX-License-Identifier: MIT
//! A design's 2D drafting goes to MitCad Cloud with it (mitcad#6461): the
//! drafting files a design in a project names (`.mitcad/drafting`) go as
//! blob references of its version, as its B-rep files do, from a save, a
//! project moved, one part of it, its saved history and a published design,
//! and come back at their places on another computer, in an older version's
//! folder and in a publication opened. The service takes no drafting file as
//! a file of a project (the stand-in's rule is the service's).

use std::path::Path;

use mitcad_model::Sha256;
use mitcad_model::file::{brep_path, chunk_path, empty_design};
use serde_json::{Value, json};

use super::{cmd, edit, file_id, ok, open_gearbox, project_files, save_upload, scratch, sign_in};
use crate::fake::{FakeService, seeded, seeded_community};
use crate::workcopy::{STATE_FILE, sha256_hex};

/// A drafting file's content, told apart by `name`.
fn chunk(name: &str) -> Vec<u8> {
    format!("{{\"format\": \"mitcad-drafting-chunk\", \"for_test\": \"{name}\"}}\n").into_bytes()
}

/// The path of the drafting file `data` in a project.
fn chunk_at(data: &[u8]) -> String {
    chunk_path(&Sha256::of(data))
}

/// The blob the service stores for the drafting file `data`.
fn packed(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}

/// A design whose drawing's model space is in the drafting file `data`.
fn drafted(data: &[u8]) -> String {
    let mut design: Value = serde_json::from_str(&empty_design()).expect("design");
    design["drawings"] = json!([{"name": "Drawing1", "drafting": {
        "model": [{"sha256": Sha256::of(data).to_string()}]}}]);
    design.to_string()
}

fn write(root: &Path, path: &str, data: &[u8]) {
    let full = root.join(path);
    std::fs::create_dir_all(full.parent().expect("folder")).expect("folder");
    std::fs::write(full, data).expect("file");
}

/// Writes the design `path` with its drafting file `data` into `root`.
fn draft(root: &Path, path: &str, data: &[u8]) {
    write(root, &chunk_at(data), data);
    write(root, path, drafted(data).as_bytes());
}

fn marker(root: &Path) {
    write(
        root,
        mitcad_model::file::PROJECT_MARKER,
        b"{\"format\": \"mitcad-project\", \"version\": 1}\n",
    );
}

/// The blob references of version `at` (from 0) of the design `name`.
fn refs(fake: &FakeService, name: &str, at: usize) -> Vec<(String, u64)> {
    let id = file_id(fake, name);
    fake.world().versions[&id][at].refs.clone()
}

/// The blob reference the drafting file `data` goes as.
fn reference(data: &[u8]) -> (String, u64) {
    let blob = packed(data);
    (sha256_hex(&blob), blob.len() as u64)
}

fn personal(fake: &FakeService) -> Value {
    ok(json!({"cmd": "browse", "service": fake.address}))["spaces"][0]["root_id"].clone()
}

#[test]
fn a_saves_drafting_comes_to_another_computer() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "drafting");
    let data = chunk("a save");
    let path = chunk_at(&data);
    draft(&root, "parts/plan.mitcad", &data);
    let sent = save_upload(&root, "parts/plan.mitcad");
    assert_eq!(
        sent["uploaded"]["sent"],
        json!(["parts/plan.mitcad"]),
        "{sent}"
    );
    assert_eq!(refs(&fake, "parts/plan.mitcad", 0), [reference(&data)]);
    let other = open_gearbox(&fake, "drafting-other");
    assert_eq!(std::fs::read(other.join(&path)).expect("drafting"), data);
    assert!(!other.join(brep_path(&Sha256::of(&data))).exists());
    // Saved again on that computer, it still goes along.
    edit(&other, "parts/plan.mitcad", "changed there");
    let again = save_upload(&other, "parts/plan.mitcad");
    assert_eq!(again["status"]["waiting_files"], 0, "{again}");
    assert_eq!(refs(&fake, "parts/plan.mitcad", 1), [reference(&data)]);

    // Damaged or missing, the save is refused in words and waits.
    let root = other;
    for (state, content) in [("damaged", Some("not it")), ("missing", None)] {
        match content {
            Some(text) => write(&root, &path, text.as_bytes()),
            None => std::fs::remove_file(root.join(&path)).expect("removed"),
        }
        edit(&root, "parts/plan.mitcad", state);
        let refused = save_upload(&root, "parts/plan.mitcad");
        let stopped = &refused["uploaded"]["stopped"];
        assert_eq!(stopped["class"], "invalid", "{refused}");
        let message = stopped["message"].as_str().expect("message");
        assert!(message.contains("2D drafting"), "{state}: {message}");
        assert_eq!(refused["status"]["waiting_files"], 1);
    }
}

#[test]
fn a_moved_project_with_drafting_uploads_whole() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let base = scratch("drafting-move");
    let source = base.join("Site");
    let data = chunk("a moved project");
    let path = chunk_at(&data);
    marker(&source);
    draft(&source, "plan.mitcad", &data);
    let dir = base.join("copy");
    let moved = ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": personal(&fake),
               "name": "Site", "dir": dir.to_string_lossy(), "source": source.to_string_lossy()}),
    );
    let files = [".mitcad/project.json", "plan.mitcad"];
    assert_eq!(moved["uploaded"]["sent"], json!(files), "{moved}");
    assert!(moved["uploaded"]["stopped"].is_null(), "{moved}");
    assert_eq!(moved["status"]["waiting_files"], 0, "{moved}");
    let project = moved["project"]["id"].as_str().expect("id").to_owned();
    assert_eq!(project_files(&fake, &project), files);
    assert_eq!(refs(&fake, "plan.mitcad", 0), [reference(&data)]);
    assert_eq!(std::fs::read(dir.join(&path)).expect("drafting"), data);

    // The service takes no drafting file as a file of the project.
    let service = crate::http::Service::parse(fake.address.as_str()).expect("service");
    crate::session::with_api(&service, |api| api.create_resource(&project, "file", &path))
        .expect_err("refused");

    // A project an earlier MitCad moved: its drafting waits as a file of
    // its own before the design. The next upload sends the design with it.
    let state_file = dir.join(STATE_FILE);
    let mut state: Value =
        serde_json::from_slice(&std::fs::read(&state_file).expect("state")).expect("JSON");
    state["queue"] = json!([{"path": path, "file_id": null, "base_version_id": null, "saves": 1,
                             "size": data.len(), "first_saved": 1, "last_saved": 1,
                             "state": "waiting"}]);
    std::fs::write(&state_file, state.to_string()).expect("state");
    edit(&dir, "plan.mitcad", "changed");
    let sent = save_upload(&dir, "plan.mitcad");
    assert_eq!(sent["uploaded"]["sent"], json!(["plan.mitcad"]), "{sent}");
    assert_eq!(sent["status"]["waiting_files"], 0, "{sent}");
    assert_eq!(refs(&fake, "plan.mitcad", 1), [reference(&data)]);
}

#[test]
fn a_published_design_and_a_moved_part_take_their_drafting() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let base = scratch("drafting-parts");
    let source = base.join("Site");
    let (house, yard) = (chunk("the house"), chunk("the yard"));
    marker(&source);
    draft(&source, "house/house.mitcad", &house);
    draft(&source, "yard/yard.mitcad", &yard);
    let space = personal(&fake);

    let design = source.join("house/house.mitcad");
    let dir = base.join("published");
    let publish = |name: &str, dir: &Path| {
        cmd(
            json!({"cmd": "create_project", "service": fake.address, "parent_id": space,
                   "name": name, "dir": dir.to_string_lossy(),
                   "design": design.to_string_lossy()}),
        )
    };
    let made = publish("House", &dir);
    assert_eq!(
        made["uploaded"]["sent"],
        json!([".mitcad/project.json", "house.mitcad"]),
        "{made}"
    );
    assert_eq!(refs(&fake, "house.mitcad", 0), [reference(&house)]);
    assert_eq!(
        std::fs::read(dir.join(chunk_at(&house))).expect("drafting"),
        house
    );
    assert!(!dir.join(chunk_at(&yard)).exists());

    let dir = base.join("part");
    let moved = ok(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": space,
               "name": "Yard", "dir": dir.to_string_lossy(),
               "source": source.to_string_lossy(), "part": "yard"}),
    );
    assert_eq!(
        moved["uploaded"]["sent"],
        json!([".mitcad/project.json", "yard.mitcad"]),
        "{moved}"
    );
    assert_eq!(refs(&fake, "yard.mitcad", 0), [reference(&yard)]);
    assert_eq!(
        std::fs::read(dir.join(chunk_at(&yard))).expect("drafting"),
        yard
    );

    // Its drafting missing, the design is refused before anything is made.
    std::fs::remove_file(source.join(chunk_at(&house))).expect("removed");
    let refused = publish("House 2", &base.join("refused"));
    assert_eq!(refused["error"]["class"], "invalid", "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("2D drafting")),
        "{refused}"
    );
    assert!(!fake.world().state_has_project("House 2"));
}

#[test]
fn saved_history_takes_each_versions_drafting() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let space = personal(&fake);
    let base = scratch("drafting-history");
    let source = base.join("Site");
    let author = mitcad_vcs::Identity::new("Ada Example", "ada@example.invalid").expect("author");
    let (repo, _) = mitcad_vcs::ProjectRepo::init(&source, Some(&author)).expect("project");
    let design = source.join("plan.mitcad");
    let (first, second) = (chunk("the first"), chunk("the second"));
    for data in [&first, &second] {
        draft(&source, "plan.mitcad", data);
        repo.commit(std::slice::from_ref(&design), "Plan", &author)
            .expect("commit");
    }
    // The second version dropped the first one's drafting.
    assert!(!source.join(chunk_at(&first)).exists());
    let move_as = |name: &str| {
        cmd(
            json!({"cmd": "create_project", "service": fake.address, "parent_id": space,
                   "name": name, "dir": base.join(name).to_string_lossy(),
                   "source": source.to_string_lossy(), "history": "all"}),
        )
    };
    let moved = move_as("Moved");
    assert!(moved["error"].is_null(), "{moved}");
    assert_eq!(moved["status"]["waiting_files"], 0, "{moved}");
    assert_eq!(refs(&fake, "plan.mitcad", 0), [reference(&first)]);
    assert_eq!(refs(&fake, "plan.mitcad", 1), [reference(&second)]);

    // The older version opened from a link: a folder with its drafting.
    let old = base.join("old");
    let id = file_id(&fake, "plan.mitcad");
    ok(
        json!({"cmd": "link_version", "root": base.join("Moved").to_string_lossy(),
               "file": id, "version": 1, "dir": old.to_string_lossy()}),
    );
    assert_eq!(
        std::fs::read(old.join(chunk_at(&first))).expect("drafting"),
        first
    );
    assert!(!old.join(".mitcad/brep").exists());

    // A version whose drafting is missing from the history: refused before
    // anything is made.
    std::fs::write(&design, drafted(b"drafting that is nowhere")).expect("design");
    repo.commit(std::slice::from_ref(&design), "Nowhere", &author)
        .expect("commit");
    let refused = move_as("Refused");
    assert_eq!(refused["error"]["class"], "invalid", "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .is_some_and(|message| message.contains("2D drafting")),
        "{refused}"
    );
    assert!(!fake.world().state_has_project("Refused"));
}

/// An earlier MitCad knows B-rep files only: it keeps a drafting file it
/// fetches in the B-rep store, under the same SHA-256. The next pull of this
/// one puts it into its place, though the design has no newer version.
#[test]
fn drafting_an_earlier_mitcad_fetched_is_put_in_its_place() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "drafting-earlier");
    let data = chunk("fetched before");
    let path = chunk_at(&data);
    draft(&root, "plan.mitcad", &data);
    save_upload(&root, "plan.mitcad");
    std::fs::remove_file(root.join(&path)).expect("removed");
    write(&root, &brep_path(&Sha256::of(&data)), &packed(&data));
    let state_file = root.join(STATE_FILE);
    let mut state: Value =
        serde_json::from_slice(&std::fs::read(&state_file).expect("state")).expect("JSON");
    state
        .as_object_mut()
        .expect("state")
        .remove("drafting_placed");
    std::fs::write(&state_file, state.to_string()).expect("state");
    ok(json!({"cmd": "pull", "root": root.to_string_lossy()}));
    assert_eq!(std::fs::read(root.join(&path)).expect("drafting"), data);
}

/// A publication's package names every blob reference as a B-rep file: the
/// drafting is put into its place when the publication is opened.
#[test]
fn a_publication_opens_with_its_drafting() {
    const GEARS: &str = "planetary-gear-set.mitcad";
    let fake = FakeService::start(seeded_community());
    let data = chunk("a publication");
    let id = file_id(&fake, GEARS);
    {
        let mut world = fake.world();
        let cleo = world
            .account_by_email("cleo@example.invalid")
            .map(|a| a.id.clone())
            .expect("seeded");
        world.put_version(&id, &cleo, drafted(&data).as_bytes(), &[packed(&data)]);
    }
    let cache = scratch("drafting-community");
    let opened = ok(
        json!({"cmd": "publication_open", "service": fake.address, "ref": "p1",
               "dir": cache.to_string_lossy()}),
    );
    let root = Path::new(opened["root"].as_str().expect("root"));
    assert_eq!(
        std::fs::read(root.join(chunk_at(&data))).expect("drafting"),
        data
    );
}
