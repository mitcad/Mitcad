// SPDX-License-Identifier: MIT
//! The spaces and reorganizing in them (mitcad#2336) against the fake
//! service: the spaces with the plan and their storage; a folder made, a
//! project moved into it and back, renamed, a name already there refused;
//! a folder never into itself; private projects refused without paid
//! plans (`always_public`) and without Pro (`pro_required`), made public
//! with a licence (`licence_required` without one); a delete with
//! everything below it into the trash, taken back by the restore, refused
//! while someone else edits in it; a personal space's folder without
//! grants or Restricted (mitcad#2386); a move refused without the Manager
//! role; a new private project; Download a Copy as a plain local folder;
//! Move to MitCad Cloud as a project per folder.

use std::path::Path;

use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, scratch, sign_in};
use crate::fake::{FakeService, seeded_groups, seeded_groups_pro};

/// The personal space's root id.
fn personal_root(fake: &FakeService) -> String {
    let spaces = ok(json!({"cmd": "spaces", "service": fake.address}));
    spaces["spaces"]
        .as_array()
        .expect("spaces")
        .iter()
        .find(|s| s["kind"] == "personal")
        .and_then(|s| s["root_id"].as_str())
        .expect("personal space")
        .to_owned()
}

fn children(fake: &FakeService, id: &str) -> Vec<Value> {
    ok(json!({"cmd": "children", "service": fake.address, "id": id}))["items"]
        .as_array()
        .expect("items")
        .clone()
}

fn names(items: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = items
        .iter()
        .map(|item| item["name"].as_str().unwrap_or_default().to_owned())
        .collect();
    out.sort();
    out
}

fn child(fake: &FakeService, parent: &str, name: &str) -> Value {
    children(fake, parent)
        .into_iter()
        .find(|item| item["name"] == name)
        .unwrap_or_else(|| panic!("{name} is not in {parent}"))
}

fn class(answer: &Value) -> &str {
    answer["error"]["class"].as_str().unwrap_or_default()
}

#[test]
fn the_spaces_come_with_the_plan_and_their_storage() {
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let spaces = ok(json!({"cmd": "spaces", "service": fake.address}));
    assert_eq!(spaces["plan"], "community", "{spaces}");
    let list = spaces["spaces"].as_array().expect("spaces");
    let personal = list
        .iter()
        .find(|s| s["kind"] == "personal")
        .expect("personal");
    assert_eq!(
        personal["usage"]["limit_bytes"], 5_000_000_000_u64,
        "{spaces}"
    );
    assert!(personal["usage"]["used_bytes"].as_u64().is_some());
    let organisation = list
        .iter()
        .find(|s| s["name"] == "Example Machines")
        .expect("organisation");
    assert_eq!(organisation["kind"], "organisation");
    assert!(organisation["usage"].is_object(), "{spaces}");
    assert_eq!(
        names(&children(&fake, &personal_root(&fake))),
        ["Archive", "Lamp shade", "Terrace", "Workshop"]
    );
    // Projects in a personal space on the free plan are public.
    let terrace = child(&fake, &personal_root(&fake), "Terrace");
    assert_eq!(terrace["private"], false, "{terrace}");

    let pro = FakeService::start(seeded_groups_pro());
    sign_in(&pro);
    let spaces = ok(json!({"cmd": "spaces", "service": pro.address}));
    assert_eq!(spaces["plan"], "pro");
    let jig = child(&pro, &personal_root(&pro), "Prototype jig");
    assert_eq!(jig["private"], true, "{jig}");
}

#[test]
fn a_folder_made_a_project_moved_into_it_renamed_and_moved_back() {
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let root = personal_root(&fake);
    let made = ok(
        json!({"cmd": "folder_create", "service": fake.address, "parent_id": root,
                         "name": "  Garden  "}),
    );
    let garden = made["resource"]["id"].as_str().expect("folder").to_owned();
    assert_eq!(made["resource"]["name"], "Garden");
    assert_eq!(made["resource"]["kind"], "folder");
    // The same name again in the same place is refused.
    let again = cmd(
        json!({"cmd": "folder_create", "service": fake.address, "parent_id": root,
                           "name": "Garden"}),
    );
    assert_eq!(class(&again), "name_taken", "{again}");

    let shade = child(&fake, &root, "Lamp shade")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let terrace = child(&fake, &root, "Terrace")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let moved = ok(json!({"cmd": "resource_move", "service": fake.address,
                          "ids": [shade, terrace], "parent_id": garden}));
    let list = moved["moved"].as_array().expect("moved");
    assert_eq!(list.len(), 2, "{moved}");
    assert_eq!(list[0]["name"], "Lamp shade");
    assert_eq!(list[0]["from"], root.as_str());
    assert!(moved["refused"].is_null());
    assert_eq!(names(&children(&fake, &garden)), ["Lamp shade", "Terrace"]);
    // The project keeps its files (its history goes with it).
    assert_eq!(
        names(&children(&fake, &shade)),
        [".mitcad/project.json", "shade.mitcad"]
    );

    let renamed = ok(
        json!({"cmd": "resource_rename", "service": fake.address, "id": shade,
                            "name": "Lamp shades"}),
    );
    assert_eq!(renamed["resource"]["name"], "Lamp shades");
    let taken = cmd(
        json!({"cmd": "resource_rename", "service": fake.address, "id": shade,
                           "name": "Terrace"}),
    );
    assert_eq!(class(&taken), "name_taken", "{taken}");
    let slash = cmd(
        json!({"cmd": "resource_rename", "service": fake.address, "id": shade,
                           "name": "a/b"}),
    );
    assert_eq!(class(&slash), "invalid", "{slash}");

    // Undo: back where it was.
    ok(json!({"cmd": "resource_move", "service": fake.address, "ids": [shade], "parent_id": root}));
    assert_eq!(names(&children(&fake, &garden)), ["Terrace"]);
    assert!(names(&children(&fake, &root)).contains(&"Lamp shades".to_owned()));

    // A folder never goes into itself or below itself.
    let inner = ok(
        json!({"cmd": "folder_create", "service": fake.address, "parent_id": garden,
                          "name": "Beds"}),
    )["resource"]["id"]
        .as_str()
        .expect("folder")
        .to_owned();
    let into_itself = cmd(json!({"cmd": "resource_move", "service": fake.address,
                                 "ids": [garden], "parent_id": inner}));
    assert_eq!(class(&into_itself), "bad_request", "{into_itself}");
    // A second one that cannot move: the first stays moved, the refusal said.
    let workshop = child(&fake, &root, "Workshop")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let partly = ok(json!({"cmd": "resource_move", "service": fake.address,
                           "ids": [workshop, garden], "parent_id": inner}));
    assert_eq!(
        partly["moved"].as_array().map(Vec::len),
        Some(1),
        "{partly}"
    );
    assert_eq!(partly["refused"]["error"]["class"], "bad_request");
}

#[test]
fn private_projects_need_pro_and_go_public_with_a_licence() {
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let root = personal_root(&fake);
    let terrace = child(&fake, &root, "Terrace")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    // The service runs without paid plans (mitcad#2386): every project of
    // a personal space is public, `always_public`.
    let refused = cmd(
        json!({"cmd": "resource_private", "service": fake.address, "id": terrace,
                             "private": true}),
    );
    assert_eq!(class(&refused), "always_public", "{refused}");
    assert_eq!(refused["error"]["detail"]["status"], 400, "{refused}");
    let new_private = cmd(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": root,
                                 "name": "Secret", "private": true,
                                 "dir": scratch("private-free").within("Secret").to_string_lossy()}),
    );
    assert_eq!(class(&new_private), "always_public", "{new_private}");

    // With the paid tiers on, a free account is pointed to Pro.
    let mut tiers = seeded_groups();
    tiers.paid_tiers = true;
    let tiers = FakeService::start(tiers);
    sign_in(&tiers);
    let terrace_there = child(&tiers, &personal_root(&tiers), "Terrace")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let free = cmd(
        json!({"cmd": "resource_private", "service": tiers.address, "id": terrace_there,
                          "private": true}),
    );
    assert_eq!(class(&free), "pro_required", "{free}");

    let pro = FakeService::start(seeded_groups_pro());
    sign_in(&pro);
    let root = personal_root(&pro);
    let terrace = child(&pro, &root, "Terrace")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let made = ok(
        json!({"cmd": "resource_private", "service": pro.address, "id": terrace,
                         "private": true}),
    );
    assert_eq!(made["resource"]["private"], true, "{made}");
    // Made public again: its licence is asked for.
    let without = cmd(
        json!({"cmd": "resource_private", "service": pro.address, "id": terrace,
                             "private": false}),
    );
    assert_eq!(class(&without), "invalid", "{without}");
    let public = ok(
        json!({"cmd": "resource_private", "service": pro.address, "id": terrace,
                           "private": false, "licence": "CC-BY-SA-4.0"}),
    );
    assert_eq!(public["resource"]["private"], false);
    assert_eq!(public["resource"]["licence"], "CC-BY-SA-4.0");
    let created = ok(
        json!({"cmd": "create_project", "service": pro.address, "parent_id": root,
                            "name": "Secret", "private": true,
                            "dir": scratch("private-pro").within("Secret").to_string_lossy()}),
    );
    assert_eq!(created["project"]["private"], true, "{created}");
}

#[test]
fn a_delete_takes_everything_below_and_needs_the_manager_role() {
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let root = personal_root(&fake);
    let workshop = child(&fake, &root, "Workshop")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    ok(json!({"cmd": "resource_delete", "service": fake.address, "id": workshop}));
    assert!(!names(&children(&fake, &root)).contains(&"Workshop".to_owned()));
    assert!(!fake.world().state_has_project("Roof trusses"));

    // In the organisation Ada is an Editor: she may not move or delete.
    let spaces = ok(json!({"cmd": "spaces", "service": fake.address}));
    let org_root = spaces["spaces"]
        .as_array()
        .expect("spaces")
        .iter()
        .find(|s| s["name"] == "Example Machines")
        .and_then(|s| s["root_id"].as_str())
        .expect("organisation")
        .to_owned();
    let drivetrain = child(&fake, &org_root, "Drivetrain")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let rename = cmd(
        json!({"cmd": "resource_rename", "service": fake.address, "id": drivetrain,
                            "name": "Gears"}),
    );
    assert_eq!(class(&rename), "forbidden", "{rename}");
    let delete = cmd(json!({"cmd": "resource_delete", "service": fake.address, "id": drivetrain}));
    assert_eq!(class(&delete), "forbidden", "{delete}");
    // Nor between spaces.
    let terrace = child(&fake, &root, "Terrace")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let across = cmd(
        json!({"cmd": "resource_move", "service": fake.address, "ids": [terrace],
                            "parent_id": drivetrain}),
    );
    assert_eq!(class(&across), "forbidden", "{across}");
}

/// A direct call of the service's API as the signed-in account (for what
/// the commands refuse before sending).
fn api_call<T>(
    fake: &FakeService,
    call: impl FnMut(&crate::http::Api) -> crate::error::Result<T>,
) -> crate::error::Result<T> {
    let service = crate::http::Service::parse(&fake.address).expect("service");
    crate::session::with_api(&service, call)
}

fn trash_paths(fake: &FakeService) -> Vec<String> {
    control(fake, "spaces", &json!({}))["trash"]
        .as_array()
        .expect("trash")
        .iter()
        .map(|t| t["path"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn a_delete_goes_to_the_trash_and_the_restore_takes_it_back() {
    // The service v0.7 (mitcad#2386): a delete goes to the trash with
    // everything below it, `restoreResource` takes it back.
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let root = personal_root(&fake);
    let workshop = child(&fake, &root, "Workshop")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    ok(json!({"cmd": "resource_delete", "service": fake.address, "id": workshop}));
    assert!(!names(&children(&fake, &root)).contains(&"Workshop".to_owned()));
    assert!(!fake.world().state_has_project("Roof trusses"));
    assert_eq!(trash_paths(&fake), ["Ada Example/Workshop"]);

    let restored = ok(json!({"cmd": "resource_restore", "service": fake.address, "id": workshop}));
    assert_eq!(restored["resource"]["name"], "Workshop", "{restored}");
    assert_eq!(restored["resource"]["parent_id"], root.as_str());
    assert!(names(&children(&fake, &root)).contains(&"Workshop".to_owned()));
    let trusses = child(&fake, &workshop, "Roof trusses");
    // Its project came back with its files and versions.
    let files = children(&fake, trusses["id"].as_str().expect("id"));
    assert!(
        files
            .iter()
            .any(|f| f["name"] == "truss.mitcad" && f["head_version_id"].is_string()),
        "{files:?}"
    );
    assert!(trash_paths(&fake).is_empty());
    // Taken back once: a second restore finds nothing.
    let again = cmd(json!({"cmd": "resource_restore", "service": fake.address, "id": workshop}));
    assert_eq!(class(&again), "not_found", "{again}");

    // Its name taken in the meantime: refused, the trash keeps it.
    let terrace = child(&fake, &root, "Terrace")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    ok(json!({"cmd": "resource_delete", "service": fake.address, "id": terrace}));
    ok(
        json!({"cmd": "folder_create", "service": fake.address, "parent_id": root, "name": "Terrace"}),
    );
    let taken = cmd(json!({"cmd": "resource_restore", "service": fake.address, "id": terrace}));
    assert_eq!(class(&taken), "name_taken", "{taken}");
    assert_eq!(trash_paths(&fake), ["Ada Example/Terrace"]);

    // Its folder deleted too: that first.
    let trusses = trusses["id"].as_str().expect("id").to_owned();
    ok(json!({"cmd": "resource_delete", "service": fake.address, "id": trusses}));
    ok(json!({"cmd": "resource_delete", "service": fake.address, "id": workshop}));
    let orphan = cmd(json!({"cmd": "resource_restore", "service": fake.address, "id": trusses}));
    assert_eq!(
        orphan["error"]["detail"]["code"], "parent_deleted",
        "{orphan}"
    );
    ok(json!({"cmd": "resource_restore", "service": fake.address, "id": workshop}));
    ok(json!({"cmd": "resource_restore", "service": fake.address, "id": trusses}));
    assert_eq!(names(&children(&fake, &workshop)), ["Roof trusses"]);
}

#[test]
fn a_delete_waits_for_someone_elses_edit_lock() {
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let root = personal_root(&fake);
    let shade = child(&fake, &root, "Lamp shade")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let taken = control(
        &fake,
        "lock",
        &json!({"as": "ben@example.invalid", "path": "shade.mitcad"}),
    );
    assert!(taken["lock"].is_object(), "{taken}");
    let refused = cmd(json!({"cmd": "resource_delete", "service": fake.address, "id": shade}));
    assert_eq!(class(&refused), "locked", "{refused}");
    assert!(names(&children(&fake, &root)).contains(&"Lamp shade".to_owned()));
    control(&fake, "unlock", &json!({"path": "shade.mitcad"}));
    ok(json!({"cmd": "resource_delete", "service": fake.address, "id": shade}));
}

#[test]
fn a_project_made_public_needs_a_licence() {
    // Prototype jig (seeded_groups_pro) is private without a licence.
    let pro = FakeService::start(seeded_groups_pro());
    sign_in(&pro);
    let jig = child(&pro, &personal_root(&pro), "Prototype jig")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let refused = api_call(&pro, |api| {
        api.update_resource(&jig, json!({"private": false}))
    })
    .expect_err("refused");
    assert_eq!(refused.code(), Some("licence_required"), "{refused:?}");
    assert_eq!(refused.class, crate::error::ErrorClass::BadRequest);
    assert_eq!(
        child(&pro, &personal_root(&pro), "Prototype jig")["private"],
        true
    );
    // The licence in the same request makes it public.
    let public = ok(
        json!({"cmd": "resource_private", "service": pro.address, "id": jig,
                           "private": false, "licence": "CC0-1.0"}),
    );
    assert_eq!(public["resource"]["private"], false, "{public}");
    assert_eq!(public["resource"]["licence"], "CC0-1.0");
}

#[test]
fn a_personal_spaces_folder_takes_no_grants_and_no_restricted() {
    // mitcad-cloud#52: a personal space's folder is its owner's own place.
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let root = personal_root(&fake);
    let workshop = child(&fake, &root, "Workshop")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let grant = api_call(&fake, |api| {
        api.create_grant(
            &workshop,
            json!({"subject_kind": "account", "subject_email": "ben@example.invalid",
                   "role": "reader"}),
        )
    })
    .expect_err("refused");
    assert_eq!(
        grant.class,
        crate::error::ErrorClass::BadRequest,
        "{grant:?}"
    );
    let restricted = api_call(&fake, |api| {
        api.update_resource(&workshop, json!({"restricted": true}))
    })
    .expect_err("refused");
    assert_eq!(
        restricted.class,
        crate::error::ErrorClass::BadRequest,
        "{restricted:?}"
    );
    assert!(fake.world().grants.iter().all(|g| g.resource != workshop));
    // A project in it takes them.
    let trusses = child(&fake, &workshop, "Roof trusses")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    api_call(&fake, |api| {
        api.create_grant(
            &trusses,
            json!({"subject_kind": "account", "subject_email": "ben@example.invalid",
                   "role": "reader"}),
        )
    })
    .expect("a project's grant");
    // An organisation's folder may be Restricted.
    let spaces = ok(json!({"cmd": "spaces", "service": fake.address}));
    let org_root = spaces["spaces"]
        .as_array()
        .expect("spaces")
        .iter()
        .find(|s| s["name"] == "Example Machines")
        .and_then(|s| s["root_id"].as_str())
        .expect("organisation")
        .to_owned();
    let drivetrain = child(&fake, &org_root, "Drivetrain")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    {
        // Ada a Manager there for this.
        let mut world = fake.world();
        let ada = world.accounts[0].id.clone();
        if let Some(space) = world.spaces.iter_mut().find(|s| s.id == org_root) {
            space.members.insert(ada, crate::types::Role::Manager);
        }
    }
    let made = api_call(&fake, |api| {
        api.update_resource(&drivetrain, json!({"restricted": true}))
    })
    .expect("an organisation's folder restricted");
    assert!(made.restricted, "{made:?}");
}

#[test]
fn a_downloaded_copy_is_a_plain_local_folder() {
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let root = personal_root(&fake);
    let terrace = child(&fake, &root, "Terrace")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let dir = scratch("download-copy").within("Terrace");
    let copied = ok(
        json!({"cmd": "download_copy", "service": fake.address, "id": terrace,
                           "dir": dir.to_string_lossy()}),
    );
    assert_eq!(copied["copy"], true);
    assert!(dir.join("deck.mitcad").is_file());
    assert!(dir.join(".mitcad/project.json").is_file());
    assert!(!dir.join(crate::workcopy::STATE_FILE).exists());
    // A folder that is not empty is refused before anything is fetched.
    let again = cmd(
        json!({"cmd": "download_copy", "service": fake.address, "id": terrace,
                           "dir": dir.to_string_lossy()}),
    );
    assert_eq!(class(&again), "invalid", "{again}");
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("folder");
    std::fs::write(path, text).expect("file");
}

#[test]
fn a_local_project_moves_as_a_project_per_folder() {
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let root = personal_root(&fake);
    let base = scratch("split");
    let source = base.join("Workbench");
    write(
        &source.join(".mitcad/project.json"),
        "{\"format\": \"mitcad-project\", \"version\": 1}\n",
    );
    let design = mitcad_model::file::empty_design();
    write(&source.join("legs/leg.mitcad"), &design);
    write(&source.join("top/board.mitcad"), &design);
    write(&source.join("bench.mitcad"), &design);
    let folder = ok(
        json!({"cmd": "folder_create", "service": fake.address, "parent_id": root,
                           "name": "Workbench"}),
    )["resource"]["id"]
        .as_str()
        .expect("folder")
        .to_owned();
    for (part, name) in [("legs", "legs"), ("top", "top"), ("/", "Workbench")] {
        let dir = base.join("copies").join(name);
        let made = ok(
            json!({"cmd": "create_project", "service": fake.address, "parent_id": folder,
                             "name": name, "licence": "CC-BY-4.0", "source": source.to_string_lossy(),
                             "part": part, "dir": dir.to_string_lossy()}),
        );
        assert!(made["project"]["id"].is_string(), "{made}");
    }
    let copies = base.join("copies");
    assert!(copies.join("legs/leg.mitcad").is_file());
    assert!(!copies.join("legs/legs").exists());
    assert!(!copies.join("legs/bench.mitcad").exists());
    assert!(copies.join("top/board.mitcad").is_file());
    assert!(copies.join("Workbench/bench.mitcad").is_file());
    assert!(!copies.join("Workbench/legs").exists());
    assert_eq!(
        names(&children(&fake, &folder)),
        ["Workbench", "legs", "top"]
    );
    let legs = child(&fake, &folder, "legs")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    assert!(names(&children(&fake, &legs)).contains(&"leg.mitcad".to_owned()));
    // A part is a top-level folder.
    let bad = cmd(
        json!({"cmd": "create_project", "service": fake.address, "parent_id": folder,
                         "name": "bad", "source": source.to_string_lossy(), "part": "legs/inner",
                         "dir": base.join("copies/bad").to_string_lossy()}),
    );
    assert!(!bad["error"].is_null(), "{bad}");
}

#[test]
fn the_stand_in_never_shows_an_owners_folders_to_others() {
    // mitcad-cloud#52: a personal space's folders organise its owner's
    // projects; anyone else sees a project at the space's top, its path
    // from the project down. (The client's own part is the folder made
    // and the project moved into it.)
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let root = personal_root(&fake);
    let garden = ok(
        json!({"cmd": "folder_create", "service": fake.address, "parent_id": root,
                           "name": "Garden"}),
    )["resource"]["id"]
        .as_str()
        .expect("folder")
        .to_owned();
    let terrace = child(&fake, &root, "Terrace")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    ok(
        json!({"cmd": "resource_move", "service": fake.address, "ids": [terrace], "parent_id": garden}),
    );
    let mut world = fake.world();
    let ada = world.accounts[0].id.clone();
    let ben = world.accounts[1].id.clone();
    let mine = world.resource_json(&ada, &terrace);
    assert_eq!(mine["parent_id"], garden.as_str(), "{mine}");
    assert!(
        mine["path"].as_str().unwrap_or_default().contains("Garden"),
        "{mine}"
    );
    world.grant(&terrace, &ben, crate::types::Role::Reader);
    let theirs = world.resource_json(&ben, &terrace);
    assert_eq!(theirs["parent_id"], root.as_str(), "{theirs}");
    assert_eq!(theirs["path"], "Terrace", "{theirs}");
    let folder = world.resource_json(&ben, &garden);
    assert!(folder["access"].is_null(), "{folder}");
}

#[test]
fn a_projects_tags_are_set_normalized_listed_and_suggested() {
    // mitcad-cloud#52: a project's tags, the whole list replaced; the
    // service keeps them lower case with hyphens, without repeats.
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let root = personal_root(&fake);
    let terrace = child(&fake, &root, "Terrace")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let set = ok(
        json!({"cmd": "resource_tags", "service": fake.address, "id": terrace,
                        "tags": ["Garden", "outdoor furniture", "garden"]}),
    );
    assert_eq!(
        set["resource"]["tags"],
        json!(["garden", "outdoor-furniture"]),
        "{set}"
    );
    assert_eq!(
        child(&fake, &root, "Terrace")["tags"],
        json!(["garden", "outdoor-furniture"])
    );
    let shade = child(&fake, &root, "Lamp shade")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    ok(
        json!({"cmd": "resource_tags", "service": fake.address, "id": shade, "tags": ["garden", "lighting"]}),
    );
    let suggested = ok(json!({"cmd": "tags_suggest", "service": fake.address, "q": "ga"}));
    assert_eq!(
        suggested["tags"],
        json!([{"tag": "garden", "uses": 2}]),
        "{suggested}"
    );
    // Only projects have tags.
    let garden = ok(
        json!({"cmd": "folder_create", "service": fake.address, "parent_id": root,
                           "name": "Garden"}),
    )["resource"]["id"]
        .as_str()
        .expect("folder")
        .to_owned();
    let refused =
        cmd(json!({"cmd": "resource_tags", "service": fake.address, "id": garden, "tags": ["x"]}));
    assert_eq!(class(&refused), "bad_request", "{refused}");
}
