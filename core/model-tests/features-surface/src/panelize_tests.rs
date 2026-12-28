// SPDX-License-Identifier: MIT
//! Panelize (mitcad#2005) with the mock kernel, its boxes measured by
//! their bounds: a cabinet of a 600 x 400 x 300 box with 18 mm panels in
//! three steps (the sides, the back, the top and bottom with Remove
//! Remainder), the panels' volumes, names and material; two faces that
//! meet at an edge refused in one step; Result Components; a thickness
//! parameter changed; a cabinet drawn as one body, whose uprights become
//! bodies once its top and bottom are off (mitcad#7514). The geometry on
//! OCCT runs in the UI test (`tools/ui-scripts/panelize.mitcad-ui`).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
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

/// A box F1 of 600 x 400 x 300 from the origin (body F1.b0): bottom (−Z),
/// top (+Z), side0 (−Y), side1 (+X), side2 (+Y), side3 (−X).
fn cabinet_box() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_booleans.set(true);
    kernel.measures.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 600, "width": 400, "height": 300, "operation": "new_body"}}),
    );
    doc
}

fn face(role: &str) -> String {
    format!("F1:{role}")
}

/// Adds a Panelize step; its uid.
fn panelize(doc: &mut Document<MockKernel>, faces: &[&str], extra: Value) -> String {
    let mut def = json!({"type": "panelize", "body": "F1.b0",
                         "faces": faces.iter().map(|f| face(f)).collect::<Vec<_>>(),
                         "thickness": "t"});
    for (key, value) in extra.as_object().into_iter().flatten() {
        def[key] = value.clone();
    }
    let reply = command(doc, json!({"cmd": "add_feature", "def": def}));
    assert!(reply.get("failed_features").is_none(), "{reply}");
    reply["uid"].as_str().unwrap().to_owned()
}

/// The bodies by name: their volumes.
fn volumes(doc: &Document<MockKernel>) -> BTreeMap<String, f64> {
    doc.bodies()
        .into_iter()
        .map(|b| {
            let volume = doc.kernel().mass_properties(b.shape).unwrap().volume;
            (b.name, volume)
        })
        .collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

/// The three steps of a cabinet: the sides, the back, then the top and
/// bottom with Remove Remainder.
fn cabinet(doc: &mut Document<MockKernel>, extra: Value) -> [String; 3] {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": "t", "expression": "18 mm", "unit": "mm"}),
    );
    let sides = panelize(doc, &["side3", "side1"], extra.clone());
    let back = panelize(doc, &["side2"], extra.clone());
    let mut last = extra;
    last["remove_remainder"] = json!(true);
    let ends = panelize(doc, &["top", "bottom"], last);
    [sides, back, ends]
}

fn expect_cabinet(doc: &Document<MockKernel>, t: f64) {
    let volumes = volumes(doc);
    let side = 400.0 * 300.0 * t;
    let back = (600.0 - 2.0 * t) * 300.0 * t;
    let end = (600.0 - 2.0 * t) * (400.0 - t) * t;
    let expected = [
        ("Left", side),
        ("Right", side),
        ("Back", back),
        ("Top", end),
        ("Bottom", end),
    ];
    assert_eq!(
        volumes.len(),
        5,
        "five panels and no remainder: {volumes:?}"
    );
    for (name, volume) in expected {
        let found = volumes.get(name).copied();
        assert!(
            found.is_some_and(|v| near(v, volume)),
            "{name}: {found:?}, expected {volume}"
        );
    }
}

#[test]
fn a_cabinet_in_three_steps() {
    let mut doc = cabinet_box();
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": "aluminum"}),
    );
    cabinet(&mut doc, json!({}));
    expect_cabinet(&doc, 18.0);
    // The volumes the ticket names, to the cubic millimetre.
    let volumes = volumes(&doc);
    assert!(near(volumes["Left"], 2_160_000.0));
    assert!(near(volumes["Back"], 3_045_600.0));
    assert!(near(volumes["Top"], 3_878_064.0));
    // No remainder: the box's own body is gone.
    let bodies = query(&doc, json!({"query": "bodies"}));
    let uids: Vec<&str> = bodies
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["uid"].as_str().unwrap())
        .collect();
    assert!(!uids.contains(&"F1.b0"), "{uids:?}");
    // The panels keep the body's material.
    for body in bodies.as_array().unwrap() {
        assert_eq!(body["material"], json!("aluminum"), "{body}");
    }
}

#[test]
fn each_step_leaves_the_rest_of_the_body() {
    let mut doc = cabinet_box();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "t", "expression": "18 mm", "unit": "mm"}),
    );
    panelize(&mut doc, &["side3", "side1"], json!({}));
    let volumes = volumes(&doc);
    assert_eq!(volumes.len(), 3, "{volumes:?}");
    // The rest of the box, Body1, between the sides.
    assert!(near(volumes["Body1"], 564.0 * 400.0 * 300.0), "{volumes:?}");
}

#[test]
fn faces_that_meet_at_an_edge_are_refused_in_one_step() {
    let mut doc = cabinet_box();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "t", "expression": "18 mm", "unit": "mm"}),
    );
    let reply = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "panelize", "body": "F1.b0",
               "faces": [face("side1"), face("top")], "thickness": "t"}}),
    );
    let failed = &reply["failed_features"][0];
    let message = failed["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("the panels of two faces overlap"),
        "{reply}"
    );
    // In words: no face names in what a person reads; the faces painted.
    assert!(!message.contains("F1:"), "{message}");
    assert_eq!(
        failed["places"].as_array().map(Vec::len),
        Some(2),
        "{reply}"
    );
    // The box stays as it was.
    let volumes = volumes(&doc);
    assert_eq!(volumes.len(), 1, "{volumes:?}");
}

#[test]
fn result_components_gives_a_component_per_panel() {
    let mut doc = cabinet_box();
    cabinet(&mut doc, json!({"result": "components"}));
    expect_cabinet(&doc, 18.0);
    let components = query(&doc, json!({"query": "components"}));
    let names: Vec<&str> = components["components"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["uid"] != json!(ComponentUid::ROOT.to_string()))
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(
        sorted,
        ["Back", "Bottom", "Left", "Right", "Top"],
        "{components}"
    );
    // Each panel is in its own component.
    for body in doc.bodies() {
        assert!(
            doc.body_component(body.uid).is_some_and(|c| !c.is_root()),
            "{} in the root",
            body.name
        );
    }
}

#[test]
fn result_bodies_again_removes_the_components() {
    let mut doc = cabinet_box();
    let [sides, ..] = cabinet(&mut doc, json!({"result": "components"}));
    let reply = command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": sides, "def": {"type": "panelize", "body": "F1.b0",
               "faces": [face("side3"), face("side1")], "thickness": "t"}}),
    );
    assert!(reply.get("failed_features").is_none(), "{reply}");
    let components = query(&doc, json!({"query": "components"}));
    let names: Vec<&str> = components["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(
        !names.contains(&"Left") && !names.contains(&"Right"),
        "{names:?}"
    );
    assert!(names.contains(&"Back"), "{names:?}");
    expect_cabinet(&doc, 18.0);
}

#[test]
fn a_thickness_change_updates_the_panels() {
    let mut doc = cabinet_box();
    cabinet(&mut doc, json!({}));
    expect_cabinet(&doc, 18.0);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "t", "expression": "19 mm"}),
    );
    expect_cabinet(&doc, 19.0);
}

#[test]
fn a_zero_thickness_is_refused() {
    let mut doc = cabinet_box();
    let refused = doc
        .command(
            &json!({"cmd": "add_feature", "def": {"type": "panelize", "body": "F1.b0",
                    "faces": [face("top")], "thickness": 0}})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("the panel thickness must be greater than zero"),
        "{refused}"
    );
}

// The loose pieces left of the body (mitcad#7514).

/// Where the uprights of [`shelf_cabinet`] start along X; the third is at
/// the parameter `x3`.
const UPRIGHTS: [i64; 6] = [0, 400, 800, 1250, 1700, 2148];

/// The reported cabinet, one body of 12 mm boards, 2160 x 610 x 2239 mm
/// outside: the box F1 (of aluminum) with a room between each two of its
/// six uprights (F3 to F7, on the plane F2 on top of the bottom), and its
/// top taken off by the Panelize F8.
fn shelf_cabinet(extra: &Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_booleans.set(true);
    kernel.box_rooms.set(true);
    kernel.measures.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "x3", "expression": "800 mm", "unit": "mm"}),
    );
    let mut add = |def: Value| {
        let reply = command(&mut doc, json!({"cmd": "add_feature", "def": def}));
        assert!(reply.get("failed_features").is_none(), "{reply}");
    };
    add(
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 2160, "width": 610,
               "height": 2239, "operation": "new_body"}),
    );
    add(json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 12}}));
    for (from, length) in [
        (json!(12), json!(388)),
        (json!(412), json!("x3 - 412 mm")),
        (json!("x3 + 12 mm"), json!("1238 mm - x3")),
        (json!(1262), json!(438)),
        (json!(1712), json!(436)),
    ] {
        add(
            json!({"type": "box", "plane": "F2", "corner": [from, 0], "length": length,
                   "width": 610, "height": 2215, "operation": "cut"}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": "aluminum"}),
    );
    take_off(&mut doc, "F1.b0", &["F1:top"], 12, extra);
    doc
}

/// A Panelize of a shelf cabinet's body.
fn step(body: &str, faces: &[&str], thickness: i32, extra: &Value) -> Value {
    let mut def = json!({"type": "panelize", "body": body, "faces": faces,
                         "thickness": thickness});
    for (key, value) in extra.as_object().into_iter().flatten() {
        def[key] = value.clone();
    }
    def
}

fn take_off(
    doc: &mut Document<MockKernel>,
    body: &str,
    faces: &[&str],
    thickness: i32,
    extra: &Value,
) -> String {
    let def = step(body, faces, thickness, extra);
    let reply = command(doc, json!({"cmd": "add_feature", "def": def}));
    assert!(reply.get("failed_features").is_none(), "{reply}");
    reply["uid"].as_str().unwrap().to_owned()
}

/// The bodies of an upright's size, by where they start along X: their
/// ids and names.
fn uprights(doc: &Document<MockKernel>) -> BTreeMap<i64, (String, String)> {
    doc.bodies()
        .into_iter()
        .filter_map(|b| {
            let bounds = doc.kernel().bounding_box(b.shape).unwrap().unwrap();
            let size: [f64; 3] = std::array::from_fn(|k| bounds.max[k] - bounds.min[k]);
            (near(size[0], 12.0) && near(size[1], 610.0) && near(size[2], 2215.0))
                .then(|| (bounds.min[0].round() as i64, (b.uid.to_string(), b.name)))
        })
        .collect()
}

#[test]
fn loose_uprights_become_bodies() {
    let split = json!({"split_remainder": true});
    let mut doc = shelf_cabinet(&split);
    // The uprights still stand on the bottom: one body beside the top.
    assert_eq!(doc.bodies().len(), 2);
    take_off(&mut doc, "F1.b0", &["F1:bottom"], 12, &split);
    let volumes = volumes(&doc);
    assert_eq!(volumes.len(), 8, "{volumes:?}");
    for (name, volume) in &volumes {
        let expected = match name.as_str() {
            "Top" | "Bottom" => 15_811_200.0,
            _ => 16_213_800.0,
        };
        assert!(near(*volume, expected), "{name}: {volume}");
    }
    let found = uprights(&doc);
    assert_eq!(found.keys().copied().collect::<Vec<_>>(), UPRIGHTS);
    // One of them is the cabinet's body still.
    assert!(
        found
            .values()
            .any(|(uid, name)| uid == "F1.b0" && name == "Body1"),
        "{found:?}"
    );
    // A panel of an upright has the cabinet's material too, as all have.
    let (upright, _) = &found[&800];
    take_off(&mut doc, upright, &["F5:side3"], 5, &split);
    let bodies = query(&doc, json!({"query": "bodies"}));
    let bodies = bodies.as_array().unwrap();
    assert_eq!(bodies.len(), 9);
    for body in bodies {
        assert_eq!(body["material"], json!("aluminum"), "{body}");
    }
}

#[test]
fn edits_keep_the_uprights_ids_and_names() {
    let split = json!({"split_remainder": true});
    let mut doc = shelf_cabinet(&split);
    let bottom = take_off(&mut doc, "F1.b0", &["F1:bottom"], 12, &split);
    let before = uprights(&doc);
    assert_eq!(before.len(), 6);
    let edit = |doc: &mut Document<MockKernel>, faces: &[&str]| {
        let def = step("F1.b0", faces, 12, &split);
        let reply = command(
            doc,
            json!({"cmd": "edit_feature", "uid": bottom, "def": def}),
        );
        assert!(reply.get("failed_features").is_none(), "{reply}");
    };
    // The third upright's face makes it a panel: the others stay.
    edit(&mut doc, &["F1:bottom", "F5:side3"]);
    let mut after = uprights(&doc);
    let (panel, _) = after.remove(&800).unwrap();
    assert_eq!(panel, format!("{bottom}.b1"));
    let mut others = before.clone();
    others.remove(&800);
    assert_eq!(after, others);
    // Without it, the third upright is the body it was.
    edit(&mut doc, &["F1:bottom"]);
    assert_eq!(uprights(&doc), before);
    // The third upright moved 100 mm.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "x3", "expression": "700 mm"}),
    );
    let mut moved = before;
    let third = moved.remove(&800).unwrap();
    moved.insert(700, third);
    assert_eq!(uprights(&doc), moved);
}

#[test]
fn a_saved_panelize_keeps_what_is_left_one_body() {
    let mut doc = shelf_cabinet(&json!({}));
    take_off(&mut doc, "F1.b0", &["F1:bottom"], 12, &json!({}));
    let bodies = doc.bodies();
    let names: Vec<&str> = bodies.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(bodies.len(), 3, "{names:?}");
    let left = bodies
        .iter()
        .find(|b| b.uid.to_string() == "F1.b0")
        .unwrap();
    assert_eq!(doc.kernel().solids(left.shape).unwrap().len(), 6);
}
