// SPDX-License-Identifier: MIT
//! Publishing a project (mitcad#2363) against the fake service: the
//! pictures uploaded as blobs into the project's space and the publication
//! made with them, listed newest first on the project's public page; the
//! same pictures not uploaded twice; a missing title, category or licence
//! refused before anything is sent, a category the gallery lacks refused by
//! the service, and publishing refused without the Manager role. The
//! project card's details (mitcad#2387): a project's description and a
//! design's tags (mitcad-cloud#55), Publish… starting with the project's
//! description, a project published from its draft, and the 3D view: the
//! designs' `.glb` files joined into one and uploaded with the pictures.

use std::path::Path;

use serde_json::{Value, json};

use super::{cmd, ok, scratch, sign_in};
use crate::fake::{FakeService, seeded_groups};

/// The space and root of the account's space named `name` (the personal
/// one when `name` is empty).
fn space(fake: &FakeService, name: &str) -> (String, String) {
    let spaces = ok(json!({"cmd": "spaces", "service": fake.address}));
    let entry = spaces["spaces"]
        .as_array()
        .expect("spaces")
        .iter()
        .find(|s| {
            if name.is_empty() {
                s["kind"] == "personal"
            } else {
                s["name"] == name
            }
        })
        .expect("the space")
        .clone();
    (
        entry["id"].as_str().expect("id").to_owned(),
        entry["root_id"].as_str().expect("root").to_owned(),
    )
}

fn child(fake: &FakeService, parent: &str, name: &str) -> String {
    ok(json!({"cmd": "children", "service": fake.address, "id": parent}))["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["name"] == name)
        .and_then(|item| item["id"].as_str())
        .unwrap_or_else(|| panic!("{name} is not in {parent}"))
        .to_owned()
}

fn class(answer: &Value) -> &str {
    answer["error"]["class"].as_str().unwrap_or_default()
}

/// A picture file of its own bytes (the service takes it as a blob).
fn picture(dir: &Path, name: &str, seed: u8) -> String {
    let mut data = b"\x89PNG\r\n\x1a\n".to_vec();
    data.extend((0..64).map(|n: u8| n.wrapping_mul(seed)));
    let path = dir.join(name);
    std::fs::write(&path, data).expect("picture written");
    path.to_str().expect("a path in UTF-8").to_owned()
}

fn blob_uploads(fake: &FakeService) -> usize {
    fake.world()
        .log
        .iter()
        .filter(|line| line.starts_with("PUT /api/v1/spaces/") && line.contains("/blobs/"))
        .count()
}

fn publications_sent(fake: &FakeService) -> usize {
    fake.world()
        .log
        .iter()
        .filter(|line| {
            line.starts_with("POST /api/v1/projects/") && line.ends_with("/publications")
        })
        .count()
}

#[test]
fn a_project_is_published_with_its_pictures_and_listed_on_its_page() {
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let (space_id, root) = space(&fake, "");
    let terrace = child(&fake, &root, "Terrace");
    let categories = ok(json!({"cmd": "community", "service": fake.address}))["categories"].clone();
    assert!(
        categories
            .as_array()
            .is_some_and(|c| c.iter().any(|c| c == "Household")),
        "{categories}"
    );
    let dir = scratch("publish");
    let images = [picture(&dir, "view.png", 3), picture(&dir, "detail.png", 7)];

    let published = ok(json!({"cmd": "publish", "service": fake.address,
                              "project_id": terrace, "space_id": space_id,
                              "title": "Garden terrace", "description": "A deck for the garden.",
                              "tags": ["Garden", "deck"], "category": "Household",
                              "licence": "CC-BY-SA-4.0", "images": images}));
    let publication = &published["publication"];
    assert_eq!(publication["title"], "Garden terrace", "{published}");
    assert_eq!(
        publication["tags"],
        json!(["garden", "deck"]),
        "{published}"
    );
    assert_eq!(publication["category"], "Household");
    assert_eq!(publication["licence"], "CC-BY-SA-4.0");
    assert_eq!(publication["project_id"], terrace.as_str());
    assert_eq!(publication["current"], true);
    // The thumbnail and the second picture.
    assert_eq!(publication["files"].as_array().map(Vec::len), Some(2));
    assert!(
        publication["url"]
            .as_str()
            .is_some_and(|url| url.starts_with(&fake.address)),
        "{published}"
    );
    assert_eq!(blob_uploads(&fake), 2);
    let first = publication["short_id"]
        .as_str()
        .expect("short id")
        .to_owned();

    // The project's licence is the publication's now.
    let page = ok(json!({"cmd": "project_public", "service": fake.address,
                         "project_id": terrace}));
    let project = &page["project"];
    assert_eq!(project["name"], "Terrace", "{page}");
    assert_eq!(project["licence"], "CC-BY-SA-4.0");
    assert_eq!(project["files"][0]["path"], "deck.mitcad", "{page}");
    let listed = project["publications"].as_array().expect("publications");
    assert_eq!(listed.len(), 1, "{page}");
    assert_eq!(listed[0]["short_id"], first.as_str());
    assert_eq!(listed[0]["title"], "Garden terrace");
    assert!(listed[0]["created_at"].is_string());
    assert_eq!(project["current_short_id"], first.as_str());

    // Published again with the same pictures: none uploaded again, and the
    // new one first; the project's tags when the command sends none.
    ok(
        json!({"cmd": "resource_tags", "service": fake.address, "id": terrace,
              "tags": ["outdoor"]}),
    );
    let again = ok(json!({"cmd": "publish", "service": fake.address,
                          "project_id": terrace, "space_id": space_id,
                          "title": "Garden terrace, wider", "category": "Household",
                          "licence": "CC-BY-SA-4.0", "images": images}));
    assert_eq!(again["publication"]["tags"], json!(["outdoor"]), "{again}");
    assert_eq!(blob_uploads(&fake), 2);
    let page = ok(json!({"cmd": "project_public", "service": fake.address,
                         "project_id": terrace}));
    let titles: Vec<&str> = page["project"]["publications"]
        .as_array()
        .expect("publications")
        .iter()
        .filter_map(|p| p["title"].as_str())
        .collect();
    assert_eq!(
        titles,
        ["Garden terrace, wider", "Garden terrace"],
        "{page}"
    );
    assert_eq!(page["project"]["publications"][0]["current"], true);
    assert_eq!(page["project"]["publications"][1]["current"], false);
    // The gallery lists the current one only.
    let gallery = ok(json!({"cmd": "publications", "service": fake.address, "q": "terrace"}));
    assert_eq!(gallery["total"], 1, "{gallery}");
}

#[test]
fn a_publication_without_its_fields_or_the_right_is_refused() {
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let (space_id, root) = space(&fake, "");
    let terrace = child(&fake, &root, "Terrace");
    let base = json!({"cmd": "publish", "service": fake.address, "project_id": terrace,
                      "space_id": space_id, "title": "Terrace", "category": "Household",
                      "licence": "CC-BY-4.0"});
    // Checked here, before anything is sent.
    for (field, word) in [
        ("title", "title"),
        ("category", "category"),
        ("licence", "license"),
    ] {
        let mut command = base.clone();
        command[field] = json!("  ");
        let refused = cmd(command);
        assert_eq!(class(&refused), "invalid", "{field}: {refused}");
        assert!(
            refused["error"]["message"]
                .as_str()
                .is_some_and(|m| m.contains(word)),
            "{refused}"
        );
    }
    assert_eq!(publications_sent(&fake), 0);
    // A category the gallery does not have, a licence the service does not take.
    let mut command = base.clone();
    command["category"] = json!("Spaceships");
    assert_eq!(class(&cmd(command)), "bad_request");
    let mut command = base.clone();
    command["licence"] = json!("GPL-3.0");
    assert_eq!(class(&cmd(command)), "bad_request");

    // In the organisation Ada is an Editor: only a Manager publishes.
    let (org_space, org_root) = space(&fake, "Example Machines");
    let drivetrain = child(&fake, &org_root, "Drivetrain");
    let gearbox = child(&fake, &drivetrain, "Gearbox");
    let mut command = base;
    command["project_id"] = json!(gearbox);
    command["space_id"] = json!(org_space);
    let refused = cmd(command);
    assert_eq!(class(&refused), "forbidden", "{refused}");
    // Nothing was published.
    let page = ok(json!({"cmd": "project_public", "service": fake.address,
                         "project_id": terrace}));
    assert_eq!(page["project"]["publications"], json!([]), "{page}");
}

/// A design's file id on the project's public page.
fn design_id(fake: &FakeService, project: &str, path: &str) -> String {
    let page = ok(json!({"cmd": "project_public", "service": fake.address,
                         "project_id": project}));
    page["project"]["files"]
        .as_array()
        .expect("files")
        .iter()
        .find(|f| f["path"] == path)
        .and_then(|f| f["file_id"].as_str())
        .unwrap_or_else(|| panic!("{path} is not on the page: {page}"))
        .to_owned()
}

#[test]
fn a_project_is_described_and_its_designs_tagged_from_the_card() {
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let (space_id, root) = space(&fake, "");
    let terrace = child(&fake, &root, "Terrace");
    // A draft from its first save, without a description.
    let page = ok(json!({"cmd": "project_public", "service": fake.address,
                         "project_id": terrace}));
    assert_eq!(page["project"]["state"], "draft", "{page}");
    assert_eq!(page["project"]["description"], "", "{page}");

    // The description, as the card's pencil sets it (mitcad-cloud#55).
    let described = ok(
        json!({"cmd": "resource_description", "service": fake.address,
                              "id": terrace, "description": "  A deck for the garden.\n"}),
    );
    assert_eq!(
        described["resource"]["description"], "A deck for the garden.",
        "{described}"
    );
    let listed = ok(json!({"cmd": "children", "service": fake.address, "id": root}));
    let item = listed["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|i| i["name"] == "Terrace")
        .expect("Terrace")
        .clone();
    assert_eq!(item["description"], "A deck for the garden.", "{listed}");
    let page = ok(json!({"cmd": "project_public", "service": fake.address,
                         "project_id": terrace}));
    assert_eq!(page["project"]["description"], "A deck for the garden.");
    assert_eq!(
        page["project"]["page_description"],
        "A deck for the garden."
    );
    // Too long, refused before anything is sent.
    let long = "x".repeat(crate::spaces::MAX_DESCRIPTION + 1);
    let refused = cmd(
        json!({"cmd": "resource_description", "service": fake.address,
                             "id": terrace, "description": long}),
    );
    assert_eq!(class(&refused), "invalid", "{refused}");

    // A design's tags (mitcad-cloud#55), on the page's files.
    let deck = design_id(&fake, &terrace, "deck.mitcad");
    let tagged = ok(
        json!({"cmd": "resource_tags", "service": fake.address, "id": deck,
                           "tags": ["Deck Boards", "outdoor"]}),
    );
    assert_eq!(
        tagged["resource"]["tags"],
        json!(["deck-boards", "outdoor"]),
        "{tagged}"
    );
    assert_eq!(
        design_id(&fake, &terrace, "deck.mitcad"),
        deck,
        "the same file"
    );
    let page = ok(json!({"cmd": "project_public", "service": fake.address,
                         "project_id": terrace}));
    assert_eq!(
        page["project"]["files"][0]["tags"],
        json!(["deck-boards", "outdoor"]),
        "{page}"
    );
    // The tags in use count the designs'.
    let suggested = ok(json!({"cmd": "tags_suggest", "service": fake.address, "q": "deck"}));
    assert_eq!(suggested["tags"][0]["tag"], "deck-boards", "{suggested}");
    // A folder has none; a project's other files neither.
    let workshop = child(&fake, &root, "Workshop");
    let refused = cmd(
        json!({"cmd": "resource_tags", "service": fake.address, "id": workshop,
                             "tags": ["x"]}),
    );
    assert_eq!(class(&refused), "bad_request", "{refused}");
    let marker = fake
        .world()
        .resources
        .values()
        .find(|r| r.parent.as_deref() == Some(terrace.as_str()) && r.name.starts_with(".mitcad/"))
        .map(|r| r.id.clone())
        .expect("the project's marker");
    let refused = cmd(
        json!({"cmd": "resource_tags", "service": fake.address, "id": marker,
                             "tags": ["x"]}),
    );
    assert_eq!(class(&refused), "bad_request", "{refused}");
    // A design has no description.
    let refused = cmd(
        json!({"cmd": "resource_description", "service": fake.address,
                             "id": deck, "description": "a deck"}),
    );
    assert_eq!(class(&refused), "bad_request", "{refused}");

    // Publish… without its own description starts with the project's, and
    // the project is published by it.
    let published = ok(json!({"cmd": "publish", "service": fake.address,
                              "project_id": terrace, "space_id": space_id,
                              "title": "Terrace", "description": "",
                              "category": "Household", "licence": "CC-BY-4.0"}));
    assert_eq!(
        published["publication"]["description"], "A deck for the garden.",
        "{published}"
    );
    assert_eq!(
        published["publication"]["designs"][0]["tags"],
        json!(["deck-boards", "outdoor"]),
        "{published}"
    );
    let page = ok(json!({"cmd": "project_public", "service": fake.address,
                         "project_id": terrace}));
    assert_eq!(page["project"]["state"], "published", "{page}");
    assert!(page["project"]["published_at"].is_string(), "{page}");

    // An empty description clears it.
    let cleared = ok(
        json!({"cmd": "resource_description", "service": fake.address,
                            "id": terrace, "description": ""}),
    );
    assert!(
        cleared["resource"]["description"]
            .as_str()
            .is_none_or(str::is_empty),
        "{cleared}"
    );
    assert!(!fake.world().descriptions.contains_key(&terrace));
}

#[test]
fn an_editor_tags_a_design_but_only_a_manager_describes_the_project() {
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    // In the organisation Ada is an Editor.
    let (_, org_root) = space(&fake, "Example Machines");
    let drivetrain = child(&fake, &org_root, "Drivetrain");
    let gearbox = child(&fake, &drivetrain, "Gearbox");
    let housing = design_id(&fake, &gearbox, "housing.mitcad");
    let tagged = ok(
        json!({"cmd": "resource_tags", "service": fake.address, "id": housing,
                           "tags": ["cast"]}),
    );
    assert_eq!(tagged["resource"]["tags"], json!(["cast"]), "{tagged}");
    let refused = cmd(
        json!({"cmd": "resource_description", "service": fake.address,
                             "id": gearbox, "description": "The gearbox."}),
    );
    assert_eq!(class(&refused), "forbidden", "{refused}");
    let refused = cmd(
        json!({"cmd": "resource_tags", "service": fake.address, "id": gearbox,
                             "tags": ["gears"]}),
    );
    assert_eq!(class(&refused), "forbidden", "{refused}");
}

/// A design's `.glb` file: one box of `size` metres.
fn glb(dir: &Path, name: &str, size: [f32; 3]) -> String {
    use mitcad_gltf::testfile::{self, Form, TestMesh, TestNode, TestScene};
    let scene = TestScene {
        nodes: vec![TestNode::named("Body", Some(0), &[])],
        roots: vec![0],
        meshes: vec![TestMesh {
            name: Some("body".into()),
            primitives: vec![testfile::box_primitive(size, None)],
        }],
        ..TestScene::default()
    };
    let path = dir.join(name);
    std::fs::write(&path, testfile::write(&scene, &Form::Glb).0).expect("glb written");
    path.to_str().expect("a path in UTF-8").to_owned()
}

#[test]
fn a_publication_carries_one_3d_view_of_its_designs() {
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let (space_id, root) = space(&fake, "");
    let terrace = child(&fake, &root, "Terrace");
    let dir = scratch("publish-viewer");
    let images = [picture(&dir, "deck.png", 5)];
    let viewer = [
        glb(&dir, "deck.glb", [2.0, 0.1, 1.0]),
        glb(&dir, "railing.glb", [2.0, 1.0, 0.05]),
    ];
    let published = ok(json!({"cmd": "publish", "service": fake.address,
                              "project_id": terrace, "space_id": space_id,
                              "title": "Terrace", "category": "Household",
                              "licence": "CC-BY-4.0", "images": images,
                              "viewer": viewer}));
    let files = published["publication"]["files"]
        .as_array()
        .expect("files")
        .clone();
    let view = files
        .iter()
        .find(|f| f["kind"] == "viewer")
        .unwrap_or_else(|| panic!("no 3D view: {published}"));
    assert_eq!(view["name"], crate::publish::VIEWER_NAME);
    assert_eq!(view["media_type"], "model/gltf-binary");
    // The picture and the joined view, uploaded once each.
    assert_eq!(blob_uploads(&fake), 2);
    assert!(
        fake.world()
            .community
            .publications
            .last()
            .is_some_and(|p| p.viewer.is_some())
    );

    // The view as the web reads it: one scene with each design's node.
    let kept = dir.join("view-read.glb");
    ok(json!({"cmd": "publication_file", "service": fake.address,
              "ref": published["publication"]["short_id"], "ord": view["ord"],
              "path": kept.to_str().expect("UTF-8")}));
    let gltf = mitcad_gltf::read_file(&kept).expect("a glTF file");
    let roots: Vec<Option<&str>> = gltf
        .roots
        .iter()
        .map(|r| gltf.nodes[*r].name.as_deref())
        .collect();
    assert_eq!(roots, vec![Some("deck"), Some("railing")]);
    assert_eq!(gltf.meshes.len(), 2);
}

#[test]
fn a_damaged_3d_view_is_refused_before_anything_is_sent() {
    let fake = FakeService::start(seeded_groups());
    sign_in(&fake);
    let (space_id, root) = space(&fake, "");
    let terrace = child(&fake, &root, "Terrace");
    let dir = scratch("publish-viewer-damaged");
    let good = glb(&dir, "deck.glb", [2.0, 0.1, 1.0]);
    let broken = dir.join("broken.glb");
    std::fs::write(&broken, b"glTF\x02\x00\x00\x00\xff\x00\x00\x00").expect("written");
    let refused = cmd(json!({"cmd": "publish", "service": fake.address,
                             "project_id": terrace, "space_id": space_id,
                             "title": "Terrace", "category": "Household",
                             "licence": "CC-BY-4.0",
                             "viewer": [good, broken.to_str().expect("UTF-8")]}));
    assert_eq!(class(&refused), "other", "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("3D view")),
        "{refused}"
    );
    assert_eq!(publications_sent(&fake), 0);
    assert_eq!(blob_uploads(&fake), 0);
}
