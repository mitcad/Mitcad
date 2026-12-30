// SPDX-License-Identifier: MIT
//! The CNC items in the user's library and in the project's (mitcad#7226):
//! every kind saved, listed, copied, renamed and deleted in both places
//! with the same commands; the project's used where both have the name; a
//! design outside a project; saves refused after another's; the cutting
//! data number by number; the project opened where the user has no library;
//! the cutters a design command can take.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::cam::library::{HolderFile, set_user_cam_library, write_holder};
use mitcad_model::testing::MockKernel;
use mitcad_model::testing::temp::{remove_temp, unique_temp_dir};
use mitcad_model::{Document, Project};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The user's library, a project beside it and the lock that keeps other
/// tests' libraries away.
struct Shop {
    user: PathBuf,
    project: PathBuf,
    _library: std::sync::MutexGuard<'static, ()>,
}

impl Shop {
    fn new(name: &str) -> Shop {
        let library = crate::USER_LIBRARY
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let user = unique_temp_dir(&format!("{name}-user"));
        let project = unique_temp_dir(&format!("{name}-project"));
        Project::init(&project).unwrap();
        set_user_cam_library(Some(user.clone()));
        Shop {
            user,
            project,
            _library: library,
        }
    }

    fn cam(&self, library: &str) -> PathBuf {
        match library {
            "project" => self.project.join("cam-library/cam"),
            _ => self.user.join("cam"),
        }
    }
}

impl Drop for Shop {
    fn drop(&mut self) {
        set_user_cam_library(None);
        remove_temp(&self.user);
        remove_temp(&self.project);
    }
}

fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel
}

const POST: &str = "my:shop-post";

/// A part, a jaw beside it, a router with one flat end mill and a setup
/// with a facing.
fn job() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 40],
             "length": 40, "width": 20, "height": 6, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "router",
                "machine": {
                    "name": "Shop router", "controller": "linuxcnc",
                    "travel": {"min": [0, 0, -200], "max": [800, 500, 0]},
                    "spindle": {"min_rpm": 100, "max_rpm": 24000,
                                "nose_diameter": 50, "nose_length": 80},
                    "max_feed": 10000, "rapid_feed": 12000,
                    "tool_changer": {"kind": "manual"}
                },
                "tools": {"tools": [
                    {"number": 1, "name": "10 mm flat", "shape": {"kind": "flat"},
                     "diameter": 10, "flute_length": 22, "length": 40,
                     "cutting": {"spindle_rpm": 6000, "feed": 900, "plunge_feed": 300}}
                ]}
            }},
            {"cmd": "cam_setup_add", "setup": {"machine": "router", "bodies": ["F1.b0"]}},
            {"cmd": "cam_operation_add", "setup": 1,
             "operation": {"kind": {"type": "facing"}, "tool": 1}},
        ]),
    );
    doc
}

/// `doc` as its file in the project opens, its bodies computed: reading a
/// design evaluates nothing, and a fixture is saved of the bodies' shapes.
fn in_project(doc: &Document<MockKernel>, project: &Path) -> Document<MockKernel> {
    let path = project.join("part.mitcad");
    let mut opened = Document::from_json_at(&doc.to_json(), &path, kernel()).unwrap();
    opened.recompute();
    opened
}

/// A holder named `name`, `radius` at its nose, in a library folder.
fn holder(folder: &Path, id: &str, name: &str, radius: f64) {
    let file = HolderFile::parse(&json!({
        "format": "mitcad-cam-holder", "version": 1, "name": name, "gauge_length": 60.0,
        "outline": [[0.0, 0.0], [radius, 0.0], [radius, 60.0], [0.0, 60.0]],
        "mesh": {"vertices": "", "triangles": ""}
    }))
    .unwrap();
    write_holder(folder, id, &file).unwrap();
}

fn nose(doc: &Document<MockKernel>, ask: &Value) -> f64 {
    query(doc, ask.clone())["holder"]["profile"][1][0]
        .as_f64()
        .unwrap()
}

/// One item of each kind in the user's library: (kind, id).
fn an_item_of_each_kind(
    doc: &mut Document<MockKernel>,
    shop: &Shop,
) -> Vec<(&'static str, String)> {
    holder(&shop.user, "shrink", "Shrink 20", 10.0);
    let mut post = query(
        doc,
        json!({"query": "cam_my_post_template", "dialect": "linuxcnc", "name": "Shop post"}),
    )["post"]
        .clone();
    post["name"] = json!("Shop post");
    command(
        doc,
        json!([
            {"cmd": "cam_my_post_put", "id": "shop-post", "post": post},
            {"cmd": "cam_my_post_to_library", "id": "shop-post", "library": "user"},
            {"cmd": "cam_machine_to_library", "machine": "router", "library": "user"},
            {"cmd": "cam_tool_library_put", "library": "user", "id": "shop", "name": "Shop tools",
             "new": true},
            {"cmd": "cam_tool_library_tool_put", "library": "user", "file": "shop",
             "tool": {"number": 1, "name": "6 mm flat", "shape": {"kind": "flat"},
                      "diameter": 6, "flute_length": 18, "length": 30}},
            {"cmd": "cam_fixture_save", "bodies": ["F2.b0"], "name": "Vise"},
        ]),
    );
    let template = command(
        doc,
        json!({"cmd": "cam_template_save", "name": "Face it", "operations": [2]}),
    );
    vec![
        ("machine", "router".to_owned()),
        ("post", "shop-post".to_owned()),
        ("tool_library", "shop".to_owned()),
        ("holder", "shrink".to_owned()),
        ("fixture", "Vise".to_owned()),
        ("template", template["id"].as_str().unwrap().to_owned()),
    ]
}

/// The ids of a kind's items in `library`, as its query lists them.
fn listed(doc: &Document<MockKernel>, kind: &str, library: &str) -> Vec<String> {
    let (answer, list, id) = match kind {
        "machine" => (json!({"query": "cam_library"}), "machines", "id"),
        "post" => (json!({"query": "cam_library"}), "posts", "id"),
        "tool_library" => (json!({"query": "cam_tool_libraries"}), "libraries", "id"),
        "holder" => (json!({"query": "cam_holders", "all": true}), "own", "id"),
        "fixture" => (json!({"query": "cam_fixture_library"}), "fixtures", "name"),
        _ => (json!({"query": "cam_templates"}), "templates", "id"),
    };
    let mut ask = answer;
    if let Some(project) = doc.source_directory() {
        ask["project"] = json!(project);
    }
    query(doc, ask)[list]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["library"] == json!(library))
        .map(|i| i[id].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn every_kind_is_listed_copied_replaced_and_deleted_in_both_places() {
    let shop = Shop::new("cnc-places");
    let mut made = job();
    let items = an_item_of_each_kind(&mut made, &shop);
    let mut doc = in_project(&made, &shop.project);
    let (before, depth) = (doc.to_json(), doc.undo_depth());
    for (kind, id) in &items {
        let copy = |to: &str| json!({"cmd": "cam_item_copy", "kind": kind, "id": id, "library": "user", "to": to});
        assert!(listed(&doc, kind, "user").contains(id), "{kind}");
        assert!(listed(&doc, kind, "project").is_empty(), "{kind}");
        // To the project: the same id and file form there.
        let there = command(&mut doc, copy("project"));
        assert_eq!(there["id"], json!(id), "{there}");
        assert_eq!(there["replaced"], json!(false));
        assert!(Path::new(there["path"].as_str().unwrap()).starts_with(shop.cam("project")));
        assert_eq!(
            listed(&doc, kind, "project"),
            std::slice::from_ref(id),
            "{kind}"
        );
        // Again: only when asked to replace it, and not over another save.
        assert!(
            refused(&mut doc, copy("project")).contains("replace it"),
            "{kind}"
        );
        let mut replace = copy("project");
        replace["replace"] = json!(true);
        replace["expected_revision"] = json!("0000000000000000");
        let stale = refused(&mut doc, replace.clone());
        assert!(stale.contains("changed elsewhere"), "{kind}: {stale}");
        replace["expected_revision"] = there["revision"].clone();
        assert_eq!(command(&mut doc, replace)["replaced"], json!(true));
        // Beside itself: a name and an id of its own.
        let beside = command(&mut doc, copy("user"));
        assert_ne!(beside["id"], json!(id), "{beside}");
        assert!(
            beside["name"].as_str().unwrap().ends_with(" (2)"),
            "{beside}"
        );
        assert_eq!(listed(&doc, kind, "user").len(), 2, "{kind}");
        // Deleted where it is named, the other place's stays.
        let delete = |library: &str, id: &Value| json!({"cmd": "cam_item_delete", "kind": kind, "id": id, "library": library});
        let mut late = delete("user", &beside["id"]);
        late["expected_revision"] = json!("0000000000000000");
        assert!(
            refused(&mut doc, late).contains("changed elsewhere"),
            "{kind}"
        );
        command(&mut doc, delete("user", &beside["id"]));
        command(&mut doc, delete("user", &json!(id)));
        assert!(listed(&doc, kind, "user").is_empty(), "{kind}");
        assert_eq!(
            listed(&doc, kind, "project"),
            std::slice::from_ref(id),
            "{kind}"
        );
        // And back.
        command(
            &mut doc,
            json!({"cmd": "cam_item_copy", "kind": kind, "id": id, "library": "project",
                   "to": "user"}),
        );
        command(&mut doc, delete("project", &json!(id)));
        assert_eq!(
            listed(&doc, kind, "user"),
            std::slice::from_ref(id),
            "{kind}"
        );
        assert!(
            refused(&mut doc, delete("project", &json!(id))).contains("no such"),
            "{kind}"
        );
    }
    // The libraries' files alone changed.
    assert_eq!((doc.to_json(), doc.undo_depth()), (before, depth));
}

#[test]
fn a_design_outside_a_project_has_the_users_library_alone() {
    let shop = Shop::new("cnc-outside");
    let mut doc = job();
    let items = an_item_of_each_kind(&mut doc, &shop);
    for (kind, id) in &items {
        let why = refused(
            &mut doc,
            json!({"cmd": "cam_item_copy", "kind": kind, "id": id, "library": "user",
                   "to": "project"}),
        );
        assert!(why.contains("in no project"), "{kind}: {why}");
    }
    for save in [
        json!({"cmd": "cam_template_save", "name": "Another", "operations": [2],
               "library": "project"}),
        json!({"cmd": "cam_fixture_save", "bodies": ["F2.b0"], "name": "Another",
               "library": "project"}),
        json!({"cmd": "cam_cutting_data_put", "library": "project",
               "data": {"mill_materials": ["mdf"], "router_materials": ["mdf"]}}),
    ] {
        assert!(refused(&mut doc, save).contains("in no project"));
    }
    // The project named by the caller is read, as for the machines.
    let named = query(
        &doc,
        json!({"query": "cam_templates", "project": shop.project}),
    );
    assert_eq!(named["templates"].as_array().unwrap().len(), 1);
}

#[test]
fn of_one_name_the_projects_is_used_everywhere() {
    let shop = Shop::new("cnc-same-name");
    let project_library = shop.project.join("cam-library");
    holder(&shop.user, "shrink", "Shrink 20", 10.0);
    holder(&project_library, "shop-shrink", "shrink  20", 14.0);
    let mut doc = in_project(&job(), &shop.project);
    // The picker shows the project's, the user's behind it.
    let own = query(&doc, json!({"query": "cam_holders"}))["own"].clone();
    assert_eq!(own.as_array().unwrap().len(), 1, "{own}");
    assert_eq!(own[0]["library"], json!("project"));
    let all = query(&doc, json!({"query": "cam_holders", "all": true}))["own"].clone();
    assert_eq!(all[1]["library"], json!("user"), "{all}");
    assert_eq!(all[1]["shadowed"], json!(true));
    let ask = json!({"query": "cam_holders", "name": "Shrink 20"});
    assert!((nose(&doc, &ask) - 14.0).abs() < 1e-9);
    // Outside the project the user's.
    assert!((nose(&job(), &ask) - 10.0).abs() < 1e-9);
    // A tool given it: the simulation draws the project's, which the
    // design keeps when the library's changes, and says so.
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 1, "name": "10 mm flat", "shape": {"kind": "flat"}, "diameter": 10,
            "flute_length": 22, "length": 40, "holder": "Shrink 20"}}),
    );
    let drawn = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_tool_bodies", "setup": 1}))["operations"][0]["body"]
            ["holder"]["profile"][1][0]
            .as_f64()
            .unwrap()
    };
    assert!((drawn(&doc) - 14.0).abs() < 1e-9);
    holder(&project_library, "shop-shrink", "shrink 20", 18.0);
    assert!((drawn(&doc) - 14.0).abs() < 1e-9);
    let own = query(&doc, json!({"query": "cam_holders"}))["own"].clone();
    assert_eq!(own[0]["library"], json!("design"));
    assert_eq!(own[0]["changed"], json!(true), "{own}");
    assert_eq!(own[0]["source_library"], json!("project"));

    // Fixtures by name, templates by id: the project's first, either named
    // by its place.
    command(
        &mut doc,
        json!([
            {"cmd": "cam_fixture_save", "bodies": ["F2.b0"], "name": "Vise"},
            {"cmd": "cam_fixture_save", "bodies": ["F1.b0", "F2.b0"], "name": "vise",
             "library": "project"},
        ]),
    );
    let bodies = |library: Option<&str>| {
        let mut ask = json!({"query": "cam_fixture_library", "name": "VISE"});
        if let Some(library) = library {
            ask["library"] = json!(library);
        }
        query(&doc, ask)["fixture"]["bodies"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!((bodies(None), bodies(Some("user"))), (2, 1));
    let inserted = command(
        &mut doc,
        json!({"cmd": "cam_fixture_insert", "name": "Vise"}),
    );
    assert_eq!(inserted["bodies"].as_array().unwrap().len(), 2);
    let mine = command(
        &mut doc,
        json!({"cmd": "cam_fixture_insert", "name": "Vise", "library": "user"}),
    );
    assert_eq!(mine["bodies"].as_array().unwrap().len(), 1);
}

#[test]
fn a_save_after_anothers_is_refused_and_names_are_kept_apart() {
    let shop = Shop::new("cnc-stale");
    let mut doc = in_project(&job(), &shop.project);
    let save = |library: &str| json!({"cmd": "cam_fixture_save", "bodies": ["F2.b0"], "name": "Vise", "library": library});
    for library in ["user", "project"] {
        let first = command(&mut doc, save(library));
        let mut again = save(library);
        again["replace"] = json!(true);
        again["bodies"] = json!(["F1.b0", "F2.b0"]);
        again["expected_revision"] = first["revision"].clone();
        let second = command(&mut doc, again.clone());
        assert_ne!(second["revision"], first["revision"]);
        // The other window still has the first revision.
        assert!(refused(&mut doc, again).contains("changed elsewhere"));
        // A new name; the old file is gone, the same name twice refused.
        let renamed = command(
            &mut doc,
            json!({"cmd": "cam_item_rename", "kind": "fixture", "id": "Vise", "library": library,
                   "name": "Big vise", "expected_revision": second["revision"]}),
        );
        assert_eq!(renamed["name"], json!("Big vise"));
        assert!(!shop.cam(library).join("fixtures/Vise.mitcad").exists());
        command(&mut doc, save(library));
        let twice = refused(
            &mut doc,
            json!({"cmd": "cam_item_rename", "kind": "fixture", "id": "Vise", "library": library,
                   "name": "big VISE"}),
        );
        assert!(twice.contains("already"), "{twice}");
    }
    // A holder tools of a library's machine name keeps its name.
    holder(&shop.user, "shrink", "Shrink 20", 10.0);
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_to_library", "machine": "router", "library": "user"},
            {"cmd": "cam_library_tool_put", "library": "user", "machine": "router", "tool": {
                "number": 2, "name": "6 mm", "shape": {"kind": "flat"}, "diameter": 6,
                "flute_length": 18, "length": 30, "holder": "shrink 20"}},
        ]),
    );
    let uses = query(
        &doc,
        json!({"query": "cam_item_uses", "kind": "holder", "id": "shrink", "library": "user"}),
    );
    assert_eq!(
        uses["libraries"],
        json!(["T2 6 mm on Shop router"]),
        "{uses}"
    );
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "cam_item_rename", "kind": "holder", "id": "shrink",
                   "library": "user", "name": "Other"})
        )
        .contains("name this holder")
    );
}

#[test]
fn cutting_data_counts_the_projects_numbers_then_the_users() {
    let shop = Shop::new("cnc-cutting");
    let mut doc = in_project(&job(), &shop.project);
    let put = |library: &str, shop: Value, lists: Value| {
        json!({"cmd": "cam_cutting_data_put", "library": library, "expected_version": 0,
               "data": {"mill_materials": lists, "router_materials": ["mdf"], "shop": shop}})
    };
    command(
        &mut doc,
        put(
            "user",
            json!({"brass_c360": {"carbide_drill_vc": 40, "carbide_drill_f10": 0.11}}),
            json!(["steel_1040"]),
        ),
    );
    command(
        &mut doc,
        put(
            "project",
            json!({"brass_c360": {"carbide_drill_vc": 30}}),
            json!(["brass_c360"]),
        ),
    );
    assert!(shop.cam("project").join("cutting-data.json").is_file());
    let data = query(
        &doc,
        json!({"query": "cam_cutting_data", "library": "project"}),
    );
    assert_eq!(data["library"], json!("project"));
    assert_eq!(
        data["shop"],
        json!({"brass_c360": {"carbide_drill_vc": 30.0}})
    );
    let used = &data["used"];
    assert_eq!(
        used["shop"]["brass_c360"],
        json!({"carbide_drill_vc": 30.0, "carbide_drill_f10": 0.11})
    );
    assert_eq!(
        used["from"]["brass_c360"],
        json!({"carbide_drill_vc": "project", "carbide_drill_f10": "user"})
    );
    assert_eq!(used["mill_materials"], json!(["brass_c360"]));
    assert_eq!(used["lists_from"], json!("project"));
    // Without a place the user's file, as before.
    let mine = query(&doc, json!({"query": "cam_cutting_data"}));
    assert_eq!(mine["shop"]["brass_c360"]["carbide_drill_vc"], json!(40.0));
    // The calculator uses what the tab shows.
    let drill = json!({"number": 5, "name": "Drill", "shape": {"kind": "drill"}, "diameter": 10,
                       "flute_length": 40, "length": 60, "tool_material": "carbide"});
    let vc = |doc: &Document<MockKernel>| {
        query(
            doc,
            json!({"query": "cam_cutting_calculate", "material": "brass_c360", "tool": drill,
                   "machine": {"max_rpm": 24000, "max_feed": 10000}}),
        )["vc"]
            .as_f64()
            .unwrap()
    };
    assert!((vc(&doc) - 30.0).abs() < 1.0, "{}", vc(&doc));
    assert!((vc(&job()) - 40.0).abs() < 1.0, "{}", vc(&job()));
    let stale = refused(&mut doc, put("project", json!({}), json!(["mdf"])));
    assert!(stale.contains("exists already"), "{stale}");
}

#[test]
fn a_project_brings_its_cnc_items_to_another_computer() {
    let shop = Shop::new("cnc-colleague");
    let mut doc = in_project(&job(), &shop.project);
    let items = an_item_of_each_kind(&mut doc, &shop);
    // The machine writes with the shop's post and its tool sits in the
    // shop's holder: both are the user's only.
    let mut machine = query(&doc, json!({"query": "cam_machines"}))["machines"][0].clone();
    machine["machine"]["controller"] = json!(POST);
    machine["tools"]["tools"][0]["holder"] = json!("Shrink 20");
    let saved = command(
        &mut doc,
        json!({"cmd": "cam_library_put", "library": "project", "project": shop.project,
               "machine": {"id": "router", "machine": machine["machine"],
                           "tools": machine["tools"]}}),
    );
    assert_eq!(
        saved["brought"],
        json!([{"kind": "holder", "name": "Shrink 20"}, {"kind": "post", "name": "Shop post"}]),
        "{saved}"
    );
    for (kind, id) in &items {
        if ["fixture", "template"].contains(kind) {
            command(
                &mut doc,
                json!({"cmd": "cam_item_copy", "kind": kind, "id": id, "library": "user",
                       "to": "project"}),
            );
        }
    }
    // Another computer: the project alone, the library empty.
    let theirs = unique_temp_dir("cnc-colleague-theirs");
    set_user_cam_library(Some(theirs.clone()));
    let mut next = in_project(&Document::new(kernel()), &shop.project);
    command(
        &mut next,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_from_library", "library": "project", "project": shop.project,
             "id": "router"},
            {"cmd": "cam_setup_add", "setup": {"machine": "router", "bodies": ["F1.b0"]}},
            {"cmd": "cam_template_insert", "template": items[5].1, "setup": 1,
             "tools": [{"tool": 1, "choice": {"use": 1}}]},
            {"cmd": "cam_fixture_insert", "name": "Vise", "setup": 1},
        ]),
    );
    let bodies = query(&next, json!({"query": "cam_tool_bodies", "setup": 1}));
    let shown = &bodies["operations"][0]["body"]["holder"];
    assert_eq!(shown["name"], json!("Shrink 20"), "{bodies}");
    assert_eq!(shown["own"], json!(true));
    let held = query(&next, json!({"query": "cam_fixtures", "setup": 1}));
    assert_eq!(held["fixtures"].as_array().unwrap().len(), 1, "{held}");
    assert_eq!(next.cam().posts.len(), 1);
    set_user_cam_library(Some(shop.user.clone()));
    remove_temp(&theirs);
}

#[test]
fn design_commands_list_the_cutters_that_suit_them() {
    let shop = Shop::new("cnc-cutters");
    let mut made = job();
    an_item_of_each_kind(&mut made, &shop);
    let mut doc = in_project(&made, &shop.project);
    command(
        &mut doc,
        json!([
            {"cmd": "cam_item_copy", "kind": "tool_library", "id": "shop", "library": "user",
             "to": "project"},
            {"cmd": "cam_tool_library_tool_put", "library": "user", "file": "shop",
             "tool": {"number": 1, "name": "V 60", "shape": {"kind": "engraver", "angle": 60},
                      "diameter": 12, "flute_length": 10, "length": 30}},
        ]),
    );
    let groups = |command: &str, design: bool| -> Vec<(String, String, usize)> {
        query(
            &doc,
            json!({"query": "cam_cutters", "for": command, "design": design}),
        )["groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| {
                (
                    g["place"].as_str().unwrap().to_owned(),
                    g["name"].as_str().unwrap().to_owned(),
                    g["tools"].as_array().unwrap().len(),
                )
            })
            .collect()
    };
    let row = |place: &str, name: &str, n: usize| (place.to_owned(), name.to_owned(), n);
    assert_eq!(
        groups("dogbone", true),
        [
            row("design", "Shop router", 1),
            row("project", "Shop tools", 1),
            row("user", "Shop tools", 1),
            row("user", "Shop router", 1),
        ]
    );
    assert_eq!(groups("kerf_cuts", false)[1], row("user", "Shop tools", 2));
    assert!(groups("router_edge", true).is_empty());
    // What a feature keeps of one: its name, its place and its sizes.
    let all = query(
        &doc,
        json!({"query": "cam_cutters", "for": "mortise_tenon", "design": false}),
    );
    let cutter = &all["groups"][0]["tools"][0]["cutter"];
    assert!(
        cutter["key"]
            .as_str()
            .unwrap()
            .starts_with("project/library/shop/t-"),
        "{cutter}"
    );
    assert_eq!(
        cutter["sizes"],
        json!({"diameter": 6.0, "flute_length": 18.0})
    );
}

/// Files saved before the project had these items: read and written as
/// they are, their formats unchanged for an older MitCad beside this one.
#[test]
fn old_files_are_read_as_they_are_and_their_format_stays() {
    let shop = Shop::new("cnc-old-files");
    let mut doc = in_project(&job(), &shop.project);
    holder(&shop.user, "shrink", "Shrink 20", 10.0);
    let old = std::fs::read(shop.cam("user").join("holders/shrink.json")).unwrap();
    command(
        &mut doc,
        json!({"cmd": "cam_item_copy", "kind": "holder", "id": "shrink", "library": "user",
               "to": "project"}),
    );
    let copied = std::fs::read(shop.cam("project").join("holders/shrink.json")).unwrap();
    assert_eq!(copied, old);
    let data = json!({"format": "mitcad-cam-cutting-data", "version": 4,
                      "mill_materials": ["steel_1040"], "router_materials": ["mdf"],
                      "shop": {"mdf": {"hss_vc": 90.0}}});
    std::fs::write(shop.cam("user").join("cutting-data.json"), data.to_string()).unwrap();
    let read = query(&doc, json!({"query": "cam_cutting_data"}));
    assert_eq!(read["version"], json!(4));
    assert_eq!(read["used"]["from"]["mdf"]["hss_vc"], json!("user"));
    command(
        &mut doc,
        json!({"cmd": "cam_cutting_data_put", "expected_version": 4,
               "data": {"mill_materials": ["steel_1040"], "router_materials": ["mdf"]}}),
    );
    let written: Value =
        serde_json::from_slice(&std::fs::read(shop.cam("user").join("cutting-data.json")).unwrap())
            .unwrap();
    let keys: Vec<&String> = written.as_object().unwrap().keys().collect();
    assert_eq!(keys.len(), 5, "{keys:?}");
}

#[test]
fn a_designs_holder_and_an_example_machine_go_into_a_library() {
    let shop = Shop::new("cnc-into-library");
    holder(&shop.user, "shrink", "Shrink 20", 10.0);
    let mut doc = in_project(&job(), &shop.project);
    command(
        &mut doc,
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": 1, "name": "10 mm flat", "shape": {"kind": "flat"}, "diameter": 10,
            "flute_length": 22, "length": 40, "holder": "Shrink 20"}}),
    );
    // The library's holder changes: the design keeps the one it was given,
    // which goes into the project as the design has it.
    holder(&shop.user, "shrink", "Shrink 20", 18.0);
    let own = query(&doc, json!({"query": "cam_holders"}))["own"][0].clone();
    assert_eq!(own["library"], json!("design"), "{own}");
    let (before, depth) = (doc.to_json(), doc.undo_depth());
    let copy = json!({"cmd": "cam_item_copy", "kind": "holder", "id": own["id"],
                      "library": "design", "to": "project"});
    let there = command(&mut doc, copy.clone());
    assert_eq!(there["name"], json!("Shrink 20"));
    let ask = json!({"query": "cam_holders", "name": "Shrink 20"});
    assert!((nose(&in_project(&job(), &shop.project), &ask) - 10.0).abs() < 1e-9);
    assert!(refused(&mut doc, copy.clone()).contains("replace it"));
    let mut again = copy;
    again["replace"] = json!(true);
    again["expected_revision"] = there["revision"].clone();
    assert_eq!(command(&mut doc, again)["replaced"], json!(true));
    refused(
        &mut doc,
        json!({"cmd": "cam_item_copy", "kind": "holder", "id": "none", "library": "design",
               "to": "user"}),
    );

    // One of MitCad's machines, with its tools.
    let machines = query(&doc, json!({"query": "cam_library"}))["machines"].clone();
    let example = machines
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["library"] == json!("examples"))
        .unwrap()
        .clone();
    let copy = |to: &str, name: Option<&str>| {
        let mut copy = json!({"cmd": "cam_item_copy", "kind": "machine", "id": example["id"],
                              "library": "examples", "to": to});
        if let Some(name) = name {
            copy["name"] = json!(name);
        }
        copy
    };
    let made = command(&mut doc, copy("project", None));
    assert_eq!(made["id"], example["id"]);
    assert_eq!(made["name"], example["name"]);
    assert_eq!(
        listed(&doc, "machine", "project"),
        [example["id"].as_str().unwrap()]
    );
    assert!(refused(&mut doc, copy("project", None)).contains("replace it"));
    // Under another name it stands beside the first.
    let second = command(&mut doc, copy("project", Some("Our mill")));
    assert_ne!(second["id"], made["id"]);
    assert_eq!(listed(&doc, "machine", "project").len(), 2);
    assert_eq!((doc.to_json(), doc.undo_depth()), (before, depth));
}

#[test]
fn a_change_of_a_librarys_machine_names_the_version_it_read() {
    let shop = Shop::new("cnc-machine-version");
    let mut doc = in_project(&job(), &shop.project);
    for library in ["user", "project"] {
        command(
            &mut doc,
            json!({"cmd": "cam_machine_to_library", "machine": "router", "library": library,
                   "project": shop.project}),
        );
        let tool = |number: u32, version: u32| {
            json!({"cmd": "cam_library_tool_put", "library": library, "project": shop.project,
                   "machine": "router", "expected_version": version, "tool": {
                       "number": number, "name": "6 mm", "shape": {"kind": "flat"},
                       "diameter": 6, "flute_length": 18, "length": 30}})
        };
        // Read by two at version 1: the first save makes it 2.
        assert_eq!(command(&mut doc, tool(2, 1))["version"], json!(2));
        let late = refused(&mut doc, tool(3, 1));
        assert!(late.contains("changed elsewhere"), "{late}");
        for mut change in [
            json!({"cmd": "cam_library_tool_delete", "machine": "router", "number": 2}),
            json!({"cmd": "cam_library_delete", "id": "router"}),
        ] {
            change["library"] = json!(library);
            change["project"] = json!(shop.project);
            change["expected_version"] = json!(1);
            let late = refused(&mut doc, change.clone());
            assert!(late.contains("changed elsewhere"), "{late}");
            // Without a version it is as it always was.
            change.as_object_mut().unwrap().remove("expected_version");
            command(&mut doc, change);
        }
        assert!(listed(&doc, "machine", library).is_empty());
    }
}
