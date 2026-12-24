// SPDX-License-Identifier: MIT
//! Round Finishing through the JSON api on the mock kernel (mitcad#6017):
//! a block whose whole top is a dome finished by a spiral and by radii,
//! Simulate finding no gouge and only the scallops left; the kind kept as
//! given, a picked center followed when its sketch point moves, the values
//! an empty field takes, the refusals in words.
//!
//! The mock kernel meshes the block as its box: the test gives it the
//! dome's mesh (`shape_meshes`), which the toolpaths and Simulate's part
//! both read.

use serde_json::{Value, json};

use mitcad_model::exchange::TriangleMesh;
use mitcad_model::testing::MockKernel;
use mitcad_model::{BodyUid, Document};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The dome over the 20 x 16 block: a sphere of this radius, its top in
/// the block's middle at z = 10.
const SPHERE_RADIUS: f64 = 25.0;
/// The stock round the block (mm): the work zero is at its front left
/// corner, so a point of the design is this much farther in work X and Y.
const SIDE: f64 = 4.0;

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

/// The dome over the block, a grid of 2 mm.
fn dome_mesh() -> TriangleMesh {
    let (nx, ny) = (10u32, 8u32);
    let mut mesh = TriangleMesh::default();
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = (f64::from(i) * 2.0, f64::from(j) * 2.0);
            let r2 = (x - 10.0).powi(2) + (y - 8.0).powi(2);
            let z = 10.0 - SPHERE_RADIUS + (SPHERE_RADIUS * SPHERE_RADIUS - r2).sqrt();
            mesh.vertices.push([x, y, z]);
        }
    }
    let at = |i: u32, j: u32| j * (nx + 1) + i;
    for j in 0..ny {
        for i in 0..nx {
            mesh.triangles
                .push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            mesh.triangles
                .push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    mesh
}

/// The domed block (F2.b0), a router with a 6 mm ball end mill (1) and a
/// setup.
fn domed() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 16},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "router",
                "machine": {"name": "Bench router", "controller": "grbl",
                    "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                                "nose_diameter": 50, "nose_length": 80},
                    "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}},
                "tools": {"tools": [
                    {"number": 1, "name": "6 mm ball end mill", "shape": {"kind": "ball"}, "diameter": 6,
                     "flute_length": 18, "length": 25,
                     "cutting": {"spindle_rpm": 18000, "feed": 1500, "plunge_feed": 400}}]}}},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "side": SIDE, "top": 1}}},
        ]),
    );
    let body: BodyUid = serde_json::from_value(json!("F2.b0")).unwrap();
    let shape = doc.body_shape(body).unwrap().clone();
    doc.kernel()
        .shape_meshes
        .borrow_mut()
        .insert(shape.history.clone(), dome_mesh());
    doc
}

fn add(operation: Value) -> Value {
    json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation})
}

fn operation(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0].clone()
}

/// Generates the one operation and gives the ends of its moves at a feed,
/// in the work plane.
fn cuts(doc: &mut Document<MockKernel>) -> Vec<[f64; 2]> {
    let answer = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let op = &answer["setups"][0]["operations"][0];
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    query(doc, json!({"query": "cam_toolpaths", "setup": 1}))["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] == json!("line"))
        .map(|m| [0, 1].map(|k| m["to"][k].as_f64().unwrap()))
        .collect()
}

/// How far a point of the work plane is from a point of the design's XY.
fn away(work: [f64; 2], design: [f64; 2]) -> f64 {
    (work[0] - design[0] - SIDE).hypot(work[1] - design[1] - SIDE)
}

#[test]
fn a_dome_finished_by_a_spiral_and_by_radii_simulates_without_a_gouge() {
    for pattern in ["spiral", "radial"] {
        let mut doc = domed();
        command(
            &mut doc,
            add(
                json!({"kind": {"type": "round_finish", "pattern": pattern}, "tool": 1, "stepover": 0.4}),
            ),
        );
        let op = operation(&doc);
        assert_eq!(op["name"], json!("Round Finishing 1"));
        assert_eq!(
            op["kind"],
            json!({"type": "round_finish", "pattern": pattern})
        );
        // From the center of the stock's outline, the block's middle.
        let start = cuts(&mut doc)[0];
        assert!(away(start, [10.0, 8.0]) < 0.4, "{pattern}: {start:?}");
        // What may be left: the ball's scallops between passes 0.4 mm
        // apart (0.01 mm on the dome's slope) and the path's own 0.01 mm,
        // measured straight down.
        let sim = query(
            &doc,
            json!({"query": "cam_simulate", "setup": 1, "result": "remaining", "tolerance": 0.04}),
        );
        let left = &sim["remaining"];
        assert_eq!(sim["rapid_cuts"], json!([]), "{pattern}");
        assert_eq!(left["gouge"], json!(0.0), "{pattern}: {left}");
        assert!(left["max"].as_f64().unwrap() <= 0.04, "{pattern}: {left}");
        assert!(sim["removed"].as_f64().unwrap() > 300.0, "{pattern}");
    }
}

#[test]
fn a_picked_center_is_followed_when_its_point_moves() {
    let mut doc = domed();
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "cx", "value": 7},
            {"cmd": "sketch.create"},
        ]),
    );
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.add_point", "sketch": "F3", "at": ["cx", "6"]}),
    );
    let point = &made["coordinates"][0]["point"];
    let kind = json!({
        "type": "round_finish", "pattern": "spiral", "outside_in": true, "slope": 80.0,
        "center": {"kind": "point", "at": {"sketch": "F3", "point": point}}
    });
    command(
        &mut doc,
        add(json!({"kind": kind, "tool": 1, "stepover": 1, "direction": "conventional"})),
    );
    assert_eq!(operation(&doc)["kind"], kind);
    // Outside in, the spiral ends at its center.
    let end = *cuts(&mut doc).last().unwrap();
    assert!(away(end, [7.0, 6.0]) < 1e-6, "{end:?}");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "cx", "value": 12}),
    );
    assert_eq!(operation(&doc)["state"], json!("out_of_date"));
    let end = *cuts(&mut doc).last().unwrap();
    assert!(away(end, [12.0, 6.0]) < 1e-6, "{end:?}");
}

#[test]
fn a_round_finishings_empty_fields_and_refusals() {
    let mut doc = domed();
    let auto = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1,
               "changes": {"kind": {"type": "round_finish"}, "tool": 1}}),
    );
    let values = &auto["values"];
    // A tenth of the diameter, down to the stock's bottom; no levels.
    let stepover = values["stepover"]["value"].as_f64().unwrap();
    assert!((stepover - 0.6).abs() < 1e-9, "{values}");
    assert_eq!(values["bottom"]["source"], json!("stock_bottom"));
    assert!(values.get("step_down").is_none(), "{values}");

    let top = format!("F2:end({R})");
    let cases = [
        (
            json!({"kind": {"type": "round_finish",
                            "center": {"kind": "face", "body": "F2.b0", "face": top}}, "tool": 1}),
            "The Center of a Round Finishing is a point: pick a vertex, a round edge or a sketch point.",
        ),
        (
            json!({"kind": {"type": "round_finish", "pattern": "radial", "stepover_radius": 0},
                   "tool": 1}),
            "The Stepover Radius must be more than 0.",
        ),
        (
            json!({"kind": {"type": "round_finish"}, "tool": 1,
                   "entry": {"kind": "ramp", "angle": 3}}),
            "Ramp and helix entries are for contours and the clearing operations.",
        ),
    ];
    for (operation, message) in cases {
        assert_eq!(refused(&mut doc, add(operation.clone())), message);
    }
}
