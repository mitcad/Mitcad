// SPDX-License-Identifier: MIT
//! Deburr through the model, on the mock kernel (its bodies are boxes, or
//! have the mesh a test gives them):
//!
//! - With nothing picked a chamfer mill goes round the block's top, 0.5 mm
//!   wide, the upright corners told; only the picked edge; all but it.
//! - A bar with ramps given as its mesh is broken in one cut, the edge the
//!   tool cannot break told with the angle that can.
//! - It saves and reopens as it was.
//! - The other bodies, and a fixture at any copy of a pattern, are kept
//!   clear of.
//! - Its values and its name.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::TriangleMesh;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;

use crate::v_carve_5836_tests::{add, command, cuts, query};

const EDGE: &str = "E{F1:side1|F1:top}";

/// Boxes with faces, and the block's front edge at its top.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.named_curves.borrow_mut().insert(
        EDGE.into(),
        Curve3::Line {
            start: [0.0, 0.0, 10.0],
            end: [40.0, 0.0, 10.0],
        },
    );
    kernel
}

/// A block 40 x 30 x 10 with a named edge at its front, a second body
/// beside it for a fixture, a 90 degree chamfer mill (2) and a ball end
/// mill (3).
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [-5, 30],
             "length": 50, "width": 20, "height": 15, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "mill",
                "machine": {"name": "Mill", "controller": "linuxcnc",
                    "travel": {"min": [0, 0, -200], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 100, "max_rpm": 12000, "spin_up_seconds": 1,
                                "nose_diameter": 50, "nose_length": 80},
                    "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}},
                "tools": {"tools": [
                    {"number": 1, "name": "end mill", "shape": {"kind": "flat"}, "diameter": 6,
                     "flute_length": 20, "length": 40,
                     "cutting": {"spindle_rpm": 9000, "feed": 900, "plunge_feed": 200}},
                    {"number": 2, "name": "chamfer mill", "shape": {"kind": "chamfer", "angle": 90, "tip_diameter": 0},
                     "diameter": 6, "flute_length": 3, "length": 40,
                     "cutting": {"spindle_rpm": 9000, "feed": 900, "plunge_feed": 200}},
                    {"number": 3, "name": "ball", "shape": {"kind": "ball"}, "diameter": 6,
                     "flute_length": 12, "length": 40,
                     "cutting": {"spindle_rpm": 9000, "feed": 900, "plunge_feed": 200}},
                    {"number": 4, "name": "small ball", "shape": {"kind": "ball"}, "diameter": 2,
                     "flute_length": 2, "length": 40, "shank_diameter": 6,
                     "cutting": {"spindle_rpm": 9000, "feed": 900, "plunge_feed": 200}}
                ]}}},
            {"cmd": "cam_setup_add", "setup": {"bodies": ["F1.b0"],
                                               "stock": {"kind": "around_bodies"}}},
        ]),
    );
    doc
}

fn deburr(kind: Value) -> Value {
    let mut op = json!({"kind": {"type": "deburr"}, "tool": 2, "inputs": []});
    for (k, v) in kind.as_object().unwrap() {
        op["kind"][k] = v.clone();
    }
    op
}

fn notes(doc: &mut Document<MockKernel>) -> Vec<String> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let ops = generated["setups"][0]["operations"].as_array().unwrap();
    ops.last().unwrap()["notes"]
        .as_array()
        .map(|n| n.iter().map(|n| n.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

/// The places the tip cuts at, below the top.
fn below(doc: &Document<MockKernel>) -> Vec<[f64; 3]> {
    let made = cuts(doc).unwrap();
    made.into_iter().filter(|p| p[2] < -1e-6).collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

/// `front`, `back`, `left` or `right`: whether the tool runs along that
/// side of the block, 0.5 mm off it.
fn sides(cut: &[[f64; 3]]) -> [bool; 4] {
    let along = |on: &dyn Fn(&[f64; 3]) -> bool| cut.iter().filter(|p| on(p)).count() > 1;
    [
        along(&|p| near(p[1], -0.5)),
        along(&|p| near(p[1], 30.5)),
        along(&|p| near(p[0], -0.5)),
        along(&|p| near(p[0], 40.5)),
    ]
}

#[test]
fn every_top_edge_or_only_the_picked_or_all_but_them() {
    let mut doc = block();
    let id = add(&mut doc, deburr(json!({})));
    let cut = below(&doc);
    assert!(cut.iter().all(|p| near(p[2], -1.0)), "{cut:?}");
    assert_eq!(sides(&cut), [true; 4], "{cut:?}");
    let told = notes(&mut doc);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].starts_with("4 upright corners are left"),
        "{told:?}"
    );
    // Its name, and the values its panel shows.
    let op = query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0].clone();
    assert_eq!(op["name"], "Deburr 1");
    let values = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": id}),
    )["values"]
        .clone();
    for (name, value, source) in [
        ("deburr_width", 0.5, "default"),
        ("deburr_tip_offset", 0.5, "sharp_tip"),
        ("deburr_min_angle", 40.0, "default"),
        ("deburr_clearance", 1.0, "default"),
    ] {
        assert_eq!(values[name], json!({"value": value, "source": source}));
    }
    assert!(values.get("step_down").is_none() && values.get("stepover").is_none());
    let picks = json!([{"kind": "edges", "body": "F1.b0", "edges": [EDGE]}]);
    let mut op = deburr(json!({}));
    op["inputs"] = picks.clone();
    add(&mut doc, op);
    assert_eq!(sides(&below(&doc)), [true, false, false, false]);
    let mut op = deburr(json!({"edges": "all_but"}));
    op["inputs"] = picks;
    add(&mut doc, op);
    assert_eq!(sides(&below(&doc)), [false, true, true, true]);
    // Wider, in two passes.
    add(&mut doc, deburr(json!({"width": 1, "passes": 2})));
    let mut deep: Vec<i64> = below(&doc)
        .iter()
        .map(|p| (p[2] * 1000.0).round() as i64)
        .collect();
    deep.dedup();
    assert_eq!(deep, [-1000, -1500]);
    // Saved and opened again as it was.
    let before = cuts(&doc).unwrap();
    let mut again = Document::from_json(&doc.to_json(), kernel()).unwrap();
    again.recompute();
    assert_eq!(cuts(&again).unwrap(), before);
}

/// A finished part as the setup's stock, with nothing in Bodies: the only
/// body is the one to deburr, and the one the check holds it against. A 3D
/// operation says what to pick.
#[test]
fn the_only_body_as_the_stock_is_deburred() {
    let mut doc = block();
    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F2"}));
    let bodies = |doc: &mut Document<MockKernel>, bodies: Value| {
        let changes = json!({"bodies": bodies, "stock": {"kind": "body", "body": "F1.b0"}});
        command(
            doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": changes}),
        );
    };
    bodies(&mut doc, json!(["F1.b0"]));
    add(&mut doc, deburr(json!({"width": 1.5})));
    let named = cuts(&doc).unwrap();
    assert!(below(&doc).len() > 4, "{named:?}");
    bodies(&mut doc, json!([]));
    assert_eq!(cuts(&doc).unwrap(), named);
    let played = query(&doc, json!({"query": "cam_playback", "setup": 1}));
    assert!(played.get("part").is_some(), "{}", played["problems"]);
    assert_eq!(crate::chamfer_2d_tests::gouging(&doc), Vec::<u64>::new());
    // A change of that body puts it out of date.
    let state = |doc: &Document<MockKernel>| {
        let ops = query(doc, json!({"query": "cam_operations", "setup": 1}));
        ops["operations"][0]["state"].clone()
    };
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(state(&doc), json!("up_to_date"));
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "d1", "value": 44}),
    );
    assert_eq!(state(&doc), json!("out_of_date"));
    let rough = json!({"kind": {"type": "roughing_3d"}, "tool": 1});
    add(&mut doc, rough);
    let e = cuts(&doc).unwrap_err();
    assert!(e.contains("pick the part in the setup's Bodies"), "{e}");
}

/// A bar 40 long whose top falls from 10 to 4 along X from 10 to 25.
fn ramp() -> TriangleMesh {
    falling(&[[0.0, 10.0], [10.0, 10.0], [25.0, 4.0], [40.0, 4.0]])
}

/// A bar 40 long with its top through the corners `[x, z]`.
fn falling(top: &[[f64; 2]]) -> TriangleMesh {
    let mut mesh = TriangleMesh::default();
    let mut quad = |p: [[f64; 3]; 4]| {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend_from_slice(&p);
        mesh.triangles.push([base, base + 1, base + 2]);
        mesh.triangles.push([base, base + 2, base + 3]);
    };
    let (y0, y1) = (0.0, 30.0);
    for w in top.windows(2) {
        let ([a, za], [b, zb]) = (w[0], w[1]);
        quad([[a, y0, za], [b, y0, zb], [b, y1, zb], [a, y1, za]]);
        quad([[a, y1, 0.0], [b, y1, 0.0], [b, y0, 0.0], [a, y0, 0.0]]);
        quad([[a, y0, 0.0], [b, y0, 0.0], [b, y0, zb], [a, y0, za]]);
        quad([[b, y1, 0.0], [a, y1, 0.0], [a, y1, za], [b, y1, zb]]);
    }
    let (first, last) = (top[0][1], top[top.len() - 1][1]);
    quad([
        [0.0, y1, 0.0],
        [0.0, y0, 0.0],
        [0.0, y0, first],
        [0.0, y1, first],
    ]);
    quad([
        [40.0, y0, 0.0],
        [40.0, y1, 0.0],
        [40.0, y1, last],
        [40.0, y0, last],
    ]);
    mesh
}

#[test]
fn a_ramp_is_followed_down_and_an_edge_left_is_told() {
    let mut doc = block();
    let history = doc
        .body_shape("F1.b0".parse().unwrap())
        .unwrap()
        .history
        .clone();
    doc.kernel()
        .shape_meshes
        .borrow_mut()
        .insert(history, ramp());
    add(&mut doc, deburr(json!({})));
    let cut = below(&doc);
    // Along the front: 1 mm under the top, and under the bottom of the
    // ramp, and between them as the ramp falls.
    let front: Vec<_> = cut.iter().filter(|p| near(p[1], -0.5)).collect();
    assert!(front.iter().any(|p| p[0] < 9.0 && near(p[2], -1.0)));
    assert!(front.iter().any(|p| p[0] > 26.0 && near(p[2], -7.0)));
    // (The box of stock over the ramp is told too: nothing cut it.)
    let told = notes(&mut doc);
    assert!(
        told.iter()
            .all(|n| n.contains("upright") || n.starts_with("Stock that")),
        "{told:?}"
    );
    // With the sharp bend at the ramp's top asked for too, which this
    // tool's side cannot lie on.
    add(&mut doc, deburr(json!({"min_angle": "15 deg"})));
    let told = notes(&mut doc);
    assert!(
        told.iter()
            .any(|n| n.contains("1 edge is left (30 mm)") && n.contains("90° tool")),
        "{told:?}"
    );
}

/// Stock over the edges that no operation has cut is told; what one before
/// it cuts is not, and a change of that one puts the Deburr out of date.
#[test]
fn stock_over_the_edges_is_told_until_it_is_cut() {
    let mut doc = block();
    let words = "Stock that no operation of this setup has cut before it";
    let stock = json!({"stock": {"kind": "around_bodies", "top": 1}});
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": stock}),
    );
    let first = add(&mut doc, deburr(json!({})));
    let told = notes(&mut doc);
    assert!(told[0].starts_with(words), "{told:?}");
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": first}),
    );
    let facing = add(&mut doc, json!({"kind": {"type": "facing"}, "tool": 1}));
    add(&mut doc, deburr(json!({})));
    let told = notes(&mut doc);
    assert!(!told.iter().any(|n| n.starts_with(words)), "{told:?}");
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": facing,
               "changes": {"suppressed": true}}),
    );
    let ops = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    assert_eq!(ops["operations"][1]["state"], json!("out_of_date"));
    let told = notes(&mut doc);
    assert!(told[0].starts_with(words), "{told:?}");
}

/// With a body picked the setup's others are in the way: the tool ran
/// through the one that stands along the back.
#[test]
fn the_bodies_not_picked_are_kept_clear_of() {
    let mut doc = block();
    let bodies = json!({"bodies": ["F1.b0", "F2.b0"]});
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": bodies}),
    );
    let mut op = deburr(json!({}));
    op["inputs"] = json!([{"kind": "body", "body": "F1.b0"}]);
    add(&mut doc, op);
    let cut = cuts(&doc).unwrap();
    // The block's top is 5 mm under the other's: nothing up there is cut.
    // The other stands out 5 mm to the left, where the setup's zero is.
    let cut: Vec<_> = cut
        .into_iter()
        .filter(|p| p[2] < -5.5)
        .map(|p| [p[0] - 5.0, p[1], p[2]])
        .collect();
    assert_eq!(sides(&cut), [true, false, true, true], "{cut:?}");
    // The tool's 3 mm of radius off the other's front, at Y30.
    assert!(cut.iter().all(|p| p[1] <= 27.0 + 1e-6), "{cut:?}");
}

/// A fixture beside the second copy of a pattern is in the way of all of
/// them, as one toolpath cuts them.
#[test]
fn a_fixture_at_another_copy_is_kept_clear_of() {
    let mut doc = block();
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [95, 30],
             "length": 50, "width": 20, "height": 15, "operation": "new_body"}},
            {"cmd": "cam_setup_edit", "setup": 1, "changes": {"fixtures": ["F3.b0"]}},
        ]),
    );
    let id = add(&mut doc, deburr(json!({})));
    assert_eq!(sides(&below(&doc)), [true; 4]);
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
            {"name": "Plates", "operations": [id],
             "kind": {"type": "linear", "count": 2, "spacing": 100}}]}}),
    );
    let cut = below(&doc);
    assert_eq!(sides(&cut), [true, false, true, true], "{cut:?}");
}
