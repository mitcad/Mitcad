// SPDX-License-Identifier: MIT
//! Nest Parts' follow-up (mitcad#3698) through the JSON api on the mock
//! kernel: Router Edge milling in a nest setup runs its Router Edge's cut
//! where each copy of its body lies on the sheet (and refuses, in words, a
//! sheet without one), and a job design that links chosen parts of two
//! designs of two other projects nests them together, keeping each copy's
//! linked source, saved and opened again with its links followed.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::kernel::{Kernel, Plane};
use mitcad_model::testing::MockKernel;
use mitcad_model::testing::{remove_temp, unique_temp_path};
use mitcad_model::{BodyUid, Document, FileFormat, Project};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

fn point(value: &Value) -> [f64; 3] {
    [number(&value[0]), number(&value[1]), number(&value[2])]
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6)
}

/// A placement's (`{"linear", "translation"}`) point.
fn apply(t: &Value, p: [f64; 3]) -> [f64; 3] {
    let l = &t["linear"];
    let tr = &t["translation"];
    std::array::from_fn(|r| (0..3).map(|c| number(&l[r][c]) * p[c]).sum::<f64>() + number(&tr[r]))
}

fn nests(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_nests"}))["nests"].clone()
}

/// A box body `length` x `width` x `height` with its corner at (`x`, 0),
/// in the active component; its body's id.
fn board(doc: &mut Document<MockKernel>, x: f64, length: f64, width: f64, height: f64) -> String {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"},
            "corner": [x, 0], "length": length, "width": width, "height": height,
            "operation": "new_body"
        }}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned()
        + ".b0"
}

/// A bench router whose library has a flat end mill (1) and a 6 mm
/// roundover on a 12.7 mm bearing (2).
fn router() -> Value {
    json!({
        "id": "router",
        "machine": {
            "name": "Bench router",
            "controller": "grbl",
            "travel": {"min": [0, 0, -120], "max": [2500, 1300, 0]},
            "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000,
            "rapid_feed": 6000,
            "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
             "flute_length": 18, "length": 25,
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
            {"number": 2, "shape": {"kind": "router",
              "bit": {"profile": "roundover", "radius": 6, "bearing": 12.7}},
             "diameter": 24.7, "flute_length": 13, "length": 40,
             "cutting": {"spindle_rpm": 16000, "feed": 1500, "plunge_feed": 400}}
        ]}
    })
}

/// The ends of an operation's feed moves (plunges and cuts), in order.
fn cut_ends(op: &Value) -> Vec<[f64; 3]> {
    op["toolpath"]["moves"]
        .as_array()
        .unwrap_or_else(|| panic!("no toolpath: {op}"))
        .iter()
        .filter(|m| m["kind"] != json!("rapid"))
        .map(|m| point(&m["to"]))
        .collect()
}

/// A board 100 x 60 x 22 from the origin (F1.b0) with a Router Edge's 6 mm
/// roundover along its front edge (F2), and a panel 360 x 170 x 22 (F3.b0)
/// beside it; the router, and a template setup on it whose Router Edge
/// milling runs F2 with the library's roundover. Cuts keep their target's
/// box, so that both are 22 thick.
fn routed_job() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.box_edge_curves.set(true);
    kernel.box_face_outlines.set(true);
    kernel.copies_by_bounds.set(true);
    kernel.cuts_keep_bounds.set(true);
    let board_body = board(&mut doc, 0.0, 100.0, 60.0, 22.0);
    assert_eq!(board_body, "F1.b0");
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "router_edge", "body": "F1.b0", "face": "F1:top",
          "edges": ["E{F1:side0|F1:top}"], "profile": "roundover", "radius": 6, "bearing": 12.7}}),
    );
    let panel = board(&mut doc, 300.0, 360.0, 170.0, 22.0);
    assert_eq!(panel, "F3.b0");
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {"name": "Template", "machine": "router"}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "router_edge", "feature": "F2"}}},
        ]),
    );
    doc
}

#[test]
fn router_edge_milling_in_a_nest_setup_runs_the_cut_on_each_copy_on_its_sheet() {
    let mut doc = routed_job();
    // Two boards and the panel on 400 x 200 sheets: the panel fills one
    // sheet (it is nested first, the larger), the boards share the next.
    let nested = command(
        &mut doc,
        json!({"cmd": "nest_parts",
               "parts": [{"body": "F1.b0", "count": 2, "face": "F1:top"},
                         {"body": "F3.b0", "face": "F3:top"}],
               "stocks": [{"kind": "rectangle", "width": 400, "height": 200}],
               "spacing": 6, "edge": 10, "template": 1}),
    );
    assert_eq!(nested["copies"], json!(3), "{nested}");
    assert_eq!(nested["sheets"].as_array().unwrap().len(), 2, "{nested}");
    let nest = nests(&doc)[0].clone();
    let copies = nest["layout"]["copies"].as_array().unwrap().clone();
    let sheet_of = |body: &str| -> String {
        copies
            .iter()
            .find(|c| c["body"] == json!(body))
            .unwrap_or_else(|| panic!("no copy of {body}: {nest}"))["sheet"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (boards_sheet, panel_sheet) = (sheet_of("F1.b0"), sheet_of("F3.b0"));
    assert_ne!(boards_sheet, panel_sheet, "{nest}");
    let setup_of = |sheet: &str| -> u64 {
        nest["setups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["sheet"] == json!(sheet))
            .and_then(|s| s["setup"].as_u64())
            .unwrap_or_else(|| panic!("no setup of {sheet}: {nest}"))
    };

    // The boards' sheet: the roundover's centre line (6.35 out from the
    // front edge, run on 13.35 past the board's ends, 6 below its top) where
    // each board lies, in the sheet's work coordinates.
    let setup = setup_of(&boards_sheet);
    command(&mut doc, json!({"cmd": "cam_generate", "setup": setup}));
    let setups = query(&doc, json!({"query": "cam_setups"}))["setups"].clone();
    let work = setups
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == json!(setup))
        .unwrap()["work"]
        .clone();
    assert!(work.get("error").is_none(), "{work}");
    for (axis, want) in [
        ("x", [1.0, 0.0, 0.0]),
        ("y", [0.0, 1.0, 0.0]),
        ("z", [0.0, 0.0, 1.0]),
    ] {
        assert!(near(point(&work[axis]), want), "{work}");
    }
    let origin = point(&work["origin"]);
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": setup}));
    let op = &paths["operations"][0];
    assert!(op.get("error").is_none(), "{op}");
    assert_eq!(op["tool"]["number"], json!(2), "{op}");
    let ends = cut_ends(op);
    assert_eq!(ends.len(), 4, "two cuts, one per board: {ends:?}");
    let boards: Vec<&Value> = copies.iter().filter(|c| c["body"] == "F1.b0").collect();
    assert_eq!(boards.len(), 2);
    for copy in boards {
        for end in [[-13.35, -6.35, 16.0], [113.35, -6.35, 16.0]] {
            let at = apply(&copy["placement"], end);
            let want = [at[0] - origin[0], at[1] - origin[1], at[2] - origin[2]];
            assert!(
                ends.iter().any(|e| near(*e, want)),
                "{want:?} of {} not among {ends:?}",
                copy["key"]
            );
        }
    }
    // Every cut 6 below the sheet's top.
    assert!(ends.iter().all(|e| (e[2] + 6.0).abs() < 1e-6), "{ends:?}");

    // The panel's sheet has no copy of the board: refused in words.
    let setup = setup_of(&panel_sheet);
    command(&mut doc, json!({"cmd": "cam_generate", "setup": setup}));
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": setup}));
    let error = paths["operations"][0]["error"]
        .as_str()
        .unwrap_or_else(|| panic!("{paths}"));
    assert!(
        error.contains("No part on this nest sheet has the Router Edge"),
        "{error}"
    );

    // Nested again farther apart: the second board lies elsewhere, so the
    // boards' cut is out of date until it is generated again.
    let boards_setup = setup_of(&boards_sheet);
    let state = |doc: &Document<MockKernel>| -> Value {
        query(doc, json!({"query": "cam_setups"}))["setups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == json!(boards_setup))
            .unwrap_or_else(|| panic!("the boards' setup is gone"))["operations"][0]["state"]
            .clone()
    };
    assert_eq!(state(&doc), json!("up_to_date"));
    let again = command(
        &mut doc,
        json!({"cmd": "nest_parts", "nest": 1, "spacing": 20}),
    );
    assert_eq!(again["copies"], json!(3), "{again}");
    let moved = nests(&doc)[0]["layout"]["copies"].clone();
    let moved_boards: Vec<&Value> = moved
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["body"] == "F1.b0")
        .collect();
    assert!(
        moved_boards
            .iter()
            .all(|c| c["sheet"] == json!(boards_sheet)),
        "{moved}"
    );
    assert_eq!(state(&doc), json!("out_of_date"), "{moved}");
}

/// A design file in a project of its own (`<dir>/<project>/<file>`): a
/// component `name` with a box `length` x `width` x 18, placed once or
/// twice; the file's path and the component's occurrences.
fn shop_design(
    dir: &Path,
    project: &str,
    file: &str,
    name: &str,
    size: [f64; 2],
    twice: bool,
) -> (std::path::PathBuf, Vec<String>) {
    let folder = dir.join(project);
    Project::init(&folder).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let made = command(&mut doc, json!({"cmd": "create_component", "name": name}));
    board(&mut doc, 0.0, size[0], size[1], 18.0);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let mut occurrences = vec![made["occurrence"].as_str().unwrap().to_owned()];
    if twice {
        let second = command(
            &mut doc,
            json!({"cmd": "copy_occurrence", "occurrence": made["occurrence"]}),
        );
        occurrences.push(second["occurrence"].as_str().unwrap().to_owned());
    }
    let path = folder.join(file);
    doc.save_file(&path, FileFormat::Project).unwrap();
    (path, occurrences)
}

/// An instance's occurrence path as `nest_parts` takes it (`O1/O4`).
fn path_text(path: &Value) -> String {
    path.as_array()
        .map(|steps| {
            steps
                .iter()
                .map(|s| s.as_str().map_or_else(|| s.to_string(), str::to_owned))
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_else(|| path.as_str().unwrap_or_default().to_owned())
}

#[test]
fn chosen_parts_linked_from_two_projects_nest_together_and_keep_their_sources() {
    let dir = unique_temp_path("nest-3698-projects");
    // Two projects of the shop: a cabinet whose side is placed twice, and a
    // desk; the job in a third project links chosen parts of both.
    let (cabinet, sides) = shop_design(
        &dir,
        "kitchen",
        "cabinet.mitcad",
        "Side",
        [700.0, 400.0],
        true,
    );
    let (desk, tops) = shop_design(&dir, "office", "desk.mitcad", "Top", [1200.0, 600.0], false);
    let shop = dir.join("shop");
    Project::init(&shop).unwrap();
    let designs = shop.join("designs");
    std::fs::create_dir_all(&designs).unwrap();
    let base = designs.to_string_lossy().into_owned();
    let mut job = Document::new(MockKernel::default());
    let cabinet_link = command(
        &mut job,
        json!({"cmd": "insert_component", "path": cabinet.to_string_lossy(), "base": base,
               "copy_into_project": true, "name": "Cabinet",
               "parts": {"occurrences": sides}}),
    );
    let desk_link = command(
        &mut job,
        json!({"cmd": "insert_component", "path": desk.to_string_lossy(), "base": base,
               "copy_into_project": true, "name": "Desk",
               "parts": {"occurrences": tops}}),
    );
    let (cabinet_c, desk_c) = (
        cabinet_link["component"].as_str().unwrap().to_owned(),
        desk_link["component"].as_str().unwrap().to_owned(),
    );

    // The linked bodies as placed. The mock kernel reads a linked body as a
    // box (its bounds) with faces of its own; its first face is given as
    // its top and its second as its underside, on the box's top and bottom,
    // so that each is one blank as thick as its box. Outlines and the
    // material behind them are the boxes' (`box_faces`).
    let instances = query(&job, json!({"query": "instances"}));
    let instances = instances.as_array().unwrap().clone();
    assert_eq!(instances.len(), 3, "two sides and a top: {instances:?}");
    job.kernel().measures_selections.set(true);
    job.kernel().box_faces.set(true);
    let mut parts = Vec::new();
    let mut thickness = None;
    for instance in &instances {
        let body = instance["body"].as_str().unwrap().to_owned();
        let uid: BodyUid = body.parse().unwrap();
        let shape = job
            .body_shape(uid)
            .unwrap_or_else(|| panic!("no shape of {body}"));
        let faces = job.kernel().faces(shape).unwrap();
        assert!(faces.len() >= 2, "{body}: {} faces", faces.len());
        let (top, bottom) = (faces[0].names[0].clone(), faces[1].names[0].clone());
        let bounds = job
            .kernel()
            .bounding_box(shape)
            .unwrap()
            .unwrap_or_else(|| panic!("{body} has no box"));
        let middle = |z: f64| {
            [
                (bounds.min[0] + bounds.max[0]) / 2.0,
                (bounds.min[1] + bounds.max[1]) / 2.0,
                z,
            ]
        };
        let height = bounds.max[2] - bounds.min[2];
        assert!(
            thickness.is_none_or(|t: f64| (t - height).abs() < 1e-9),
            "{body}: {height}"
        );
        thickness = Some(height);
        let mut planes = job.kernel().side_planes.borrow_mut();
        planes.insert(
            top.clone(),
            Plane {
                origin: middle(bounds.max[2]),
                normal: [0.0, 0.0, 1.0],
            },
        );
        planes.insert(
            bottom,
            Plane {
                origin: middle(bounds.min[2]),
                normal: [0.0, 0.0, -1.0],
            },
        );
        let of_desk = instance["component"] == json!(desk_c);
        parts.push(
            json!({"body": body, "occurrence": path_text(&instance["path"]), "face": top,
                          "count": if of_desk { 2 } else { 1 }}),
        );
    }
    let nested = command(
        &mut job,
        json!({"cmd": "nest_parts", "name": "Shop job", "parts": parts,
               "stocks": [{"kind": "rectangle", "width": 200, "height": 100}]}),
    );
    assert_eq!(nested["copies"], json!(4), "{nested}");
    assert_eq!(nested["warnings"], json!([]), "{nested}");
    let thickness = thickness.unwrap();
    assert!(
        (number(&nested["thickness"]) - thickness).abs() < 1e-9,
        "{nested}"
    );
    let before = nests(&job);
    let layout = &before[0]["layout"];
    let copies = layout["copies"].as_array().unwrap();
    assert_eq!(copies.len(), 4, "{layout}");
    // Each copy keeps its linked source: the body and the occurrence of its
    // part, named by its linked component.
    let mut from = (0, 0);
    for copy in copies {
        let part = &before[0]["parts"][number(&copy["part"]) as usize];
        assert_eq!(copy["body"], part["body"], "{copy}");
        let occurrence = copy["occurrence"].as_str().unwrap_or_default();
        assert_eq!(
            occurrence,
            part["occurrence"].as_str().unwrap_or_default(),
            "{copy}"
        );
        let instance = instances
            .iter()
            .find(|i| i["body"] == copy["body"] && path_text(&i["path"]) == occurrence)
            .unwrap_or_else(|| panic!("{copy} is no linked body as placed"));
        let name = copy["name"].as_str().unwrap();
        if instance["component"] == json!(cabinet_c) {
            from.0 += 1;
            assert!(name.starts_with("Cabinet"), "{name}");
        } else {
            assert_eq!(instance["component"], json!(desk_c), "{instance}");
            from.1 += 1;
            assert!(name.starts_with("Desk"), "{name}");
        }
    }
    assert_eq!(from, (2, 2), "both sides and two tops");
    for sheet in before[0]["setups"].as_array().unwrap() {
        assert!(sheet["setup"].is_u64(), "{sheet}");
    }

    // Saved and opened again: the links are followed and the nest is as it
    // was, its sources, sizes, sheets and placements.
    let path = designs.join("job.mitcad");
    job.save_file(&path, FileFormat::Project).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json_at(&text, &path, MockKernel::default()).unwrap();
    let messages = opened.update_links(path.parent()).unwrap();
    opened.recompute();
    assert!(messages.is_empty(), "{messages:?}");
    let links = query(&opened, json!({"query": "links", "base": base}));
    let links = links["links"].as_array().unwrap();
    assert_eq!(links.len(), 2, "{links:?}");
    for link in links {
        assert_eq!(link["problem"], Value::Null, "{link}");
    }
    assert_eq!(nests(&opened), before);
    let setups = query(&opened, json!({"query": "cam_setups"}))["setups"].clone();
    for sheet in before[0]["setups"].as_array().unwrap() {
        assert!(
            setups
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["id"] == sheet["setup"] && s["nest"]["sheet"] == sheet["sheet"]),
            "{sheet}"
        );
    }
    remove_temp(&dir);
}
