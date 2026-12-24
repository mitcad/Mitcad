// SPDX-License-Identifier: MIT
//! Waterline Finishing's Ramp (mitcad#6016) through the JSON api on the
//! mock kernel: a block whose sides lean out (its mesh given to the
//! kernel), the ramp kept with the operation as typed, generated in one
//! descent round it, posted and simulated: no gouge, no rapid into the
//! stock, and on the walls no more left than the ramp's stepdown; cleared
//! by an edit; bad values refused by Generate.

use serde_json::{Value, json};

use mitcad_model::exchange::TriangleMesh;
use mitcad_model::testing::MockKernel;
use mitcad_model::{BodyUid, Document};
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

/// The 40 x 30 block 10 high with its sides leaning out: its top 3 mm in
/// from its foot all round.
fn leaning_block() -> TriangleMesh {
    let mut mesh = TriangleMesh::default();
    for (z, by) in [(10.0, 3.0), (0.0, 0.0)] {
        for (x, y) in [
            (by, by),
            (40.0 - by, by),
            (40.0 - by, 30.0 - by),
            (by, 30.0 - by),
        ] {
            mesh.vertices.push([x, y, z]);
        }
    }
    mesh.triangles = vec![[0, 1, 2], [0, 2, 3]];
    for k in 0..4 {
        let next = (k + 1) % 4;
        mesh.triangles.push([k, 4 + k, 4 + next]);
        mesh.triangles.push([k, 4 + next, next]);
    }
    mesh
}

/// The block, a router with a 6 mm flat end mill and a setup whose stock's
/// top is the block's, 5 mm wider all round.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    let body: BodyUid = serde_json::from_value(json!("F2.b0")).unwrap();
    let shape = doc.body_shape(body).unwrap().clone();
    doc.kernel()
        .shape_meshes
        .borrow_mut()
        .insert(shape.history.clone(), leaning_block());
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "router",
            "machine": {
                "name": "Bench router",
                "controller": "grbl",
                "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                            "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000,
                "rapid_feed": 6000,
                "tool_changer": {"kind": "manual"}
            },
            "tools": {"tools": [
                {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
                 "flute_length": 18, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "side": 5, "top": 0}}}),
    );
    doc
}

fn add(doc: &mut Document<MockKernel>, kind: Value) -> u64 {
    let added = command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": kind, "tool": 1, "depths": {"step_down": "1 mm"}}}),
    );
    added["operation"].as_u64().unwrap()
}

/// The generated operation's state and error.
fn generate(doc: &mut Document<MockKernel>) -> Value {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    generated["setups"][0]["operations"][0].clone()
}

#[test]
fn waterline_ramps_down_the_leaning_walls_without_a_gouge() {
    let mut doc = block();
    let ramp = json!({"angle": "3 deg", "max_stepdown": "0.5 mm", "feed": "700 mm"});
    let id = add(
        &mut doc,
        json!({"type": "waterline_finish", "ramp": ramp.clone()}),
    );
    // Kept as typed.
    let operations = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    assert_eq!(
        operations["operations"][0]["kind"],
        json!({"type": "waterline_finish", "ramp": ramp}),
        "{operations}"
    );
    let op = generate(&mut doc);
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let steepest = 3.0_f64.to_radians().tan();
    let mut at: Option<[f64; 3]> = None;
    let (mut plunges, mut ramped, mut lowest) = (0, 0.0, f64::INFINITY);
    for m in paths["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
    {
        let to = [0, 1, 2].map(|k| number(&m["to"][k]));
        if let Some(from) = at
            && m["kind"] != json!("rapid")
        {
            let way = (to[0] - from[0]).hypot(to[1] - from[1]);
            let fall = from[2] - to[2];
            assert!(fall >= 0.0, "goes up at {m}");
            if way < 1e-9 {
                plunges += 1;
                assert_eq!(to[2], 0.0, "only down to the top: {m}");
                assert_eq!(number(&m["feed"]), 300.0);
            } else {
                assert!(fall <= steepest * way + 1e-9, "{m}");
                if fall > 1e-9 {
                    assert_eq!(number(&m["feed"]), 700.0, "{m}");
                    ramped += fall;
                } else {
                    assert_eq!(number(&m["feed"]), 1200.0, "{m}");
                }
            }
            lowest = lowest.min(to[2]);
        }
        at = Some(to);
    }
    // One descent from the top to the stock's bottom.
    assert_eq!(plunges, 1);
    assert!((ramped - 10.0).abs() < 1e-6, "{ramped}");
    assert!((lowest + 10.0).abs() < 1e-9, "{lowest}");
    let posted = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert!(posted["text"].as_str().unwrap().contains("F700"));
    // Simulated: the first lap comes down beside the wall from the top to
    // the first level (1 mm), below it the laps are half a millimetre
    // apart; the path's tolerance (0.01 mm) is 0.034 mm up these walls.
    let sim = query(
        &doc,
        json!({"query": "cam_simulate", "setup": 1, "tolerance": 0.54, "result": "remaining"}),
    );
    assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);
    let left = &sim["remaining"];
    assert_eq!(left["gouges"], json!([]), "{left}");
    assert!(number(&left["max"]) <= 1.04, "{left}");
    for place in left["thickest"].as_array().unwrap() {
        assert!(number(&place["at"][2]) > -1.04, "left on the wall: {place}");
    }
    // A finer look for gouges.
    let sim = query(
        &doc,
        json!({"query": "cam_simulate", "setup": 1, "tolerance": 0.05, "result": "remaining"}),
    );
    assert_eq!(sim["remaining"]["gouges"], json!([]), "{sim}");
    // Constant Z again: level by level, a plunge each.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": id,
               "changes": {"kind": {"type": "waterline_finish"}}}),
    );
    let op = generate(&mut doc);
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let levels = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let plunged = levels["operations"][0]["toolpath"]["moves"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["kind"] != json!("rapid") && m["feed"] == json!(300.0))
        .count();
    assert_eq!(plunged, 10);
}

#[test]
fn bad_ramp_values_fail_the_operation_in_words() {
    for (ramp, wanted) in [
        (
            json!({"angle": "90 deg"}),
            "The ramping angle must be more than 0 and less than 90 degrees.",
        ),
        (
            json!({"angle": 2, "feed": 0}),
            "The ramp feedrate must be more than zero.",
        ),
        (
            json!({"angle": 2, "max_stepdown": "20 mm"}),
            "The maximum ramp stepdown is deeper than the tool's flutes are long.",
        ),
    ] {
        let mut doc = block();
        add(
            &mut doc,
            json!({"type": "waterline_finish", "ramp": ramp.clone()}),
        );
        let op = generate(&mut doc);
        assert_eq!(op["state"], json!("failed"), "{ramp}: {op}");
        assert!(
            op["error"].as_str().unwrap().contains(wanted),
            "{ramp}: {op}"
        );
    }
}
