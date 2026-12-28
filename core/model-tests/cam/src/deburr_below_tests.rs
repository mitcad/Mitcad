// SPDX-License-Identifier: MIT
//! Deburr from below through the model, on the mock kernel: a plate 40 x 30
//! x 10 with a Ø12 hole through it (its mesh is given), and a lollipop of
//! 8 mm on a neck of 4.
//!
//! - The hole's lower rim is broken once the hole is drilled through, by an
//!   earlier operation or in the finished part as the stock; else it is
//!   left and told. Moving the drill puts it out of date. In a pattern the
//!   drilling is in the pattern too.
//! - Stock left on the hole's wall, which the neck passes and the head would
//!   cut from below: left and told.
//! - Stock under the part, a short neck, no neck: told or refused in words.
//! - A dovetail mill does it too. Nothing else cuts with either.
//! - It is played and posted, and neither gouges nor rapids into stock. A tip
//!   that goes into the machine's table holds Post Process.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::TriangleMesh;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

use crate::v_carve_5836_tests::{add, command, cuts, query};

const HOLE: [f64; 2] = [20.0, 15.0];

/// The plate with the hole through its middle.
fn plate() -> TriangleMesh {
    let mut mesh = TriangleMesh::default();
    let mut quad = |p: [[f64; 3]; 4]| {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend_from_slice(&p);
        mesh.triangles.push([base, base + 1, base + 2]);
        mesh.triangles.push([base, base + 2, base + 3]);
    };
    let n = 96;
    let round = |k: usize| {
        let a = std::f64::consts::TAU * k as f64 / n as f64;
        [a.cos(), a.sin()]
    };
    let rim = |k: usize| [HOLE[0] + 6.0 * round(k)[0], HOLE[1] + 6.0 * round(k)[1]];
    // (A corner of the plate every quarter, at the same share of each side.)
    let side = |k: usize| {
        let [x, y] = round(k);
        let s = 1.0 / x.abs().max(y.abs());
        [HOLE[0] + 20.0 * x * s, HOLE[1] + 15.0 * y * s]
    };
    let up = |p: [f64; 2], z: f64| [p[0], p[1], z];
    for k in 0..n {
        let (a, b, c, d) = (rim(k), rim(k + 1), side(k + 1), side(k));
        quad([up(a, 10.0), up(d, 10.0), up(c, 10.0), up(b, 10.0)]);
        quad([up(a, 0.0), up(b, 0.0), up(c, 0.0), up(d, 0.0)]);
        quad([up(a, 0.0), up(a, 10.0), up(b, 10.0), up(b, 0.0)]);
        quad([up(d, 0.0), up(c, 0.0), up(c, 10.0), up(d, 10.0)]);
    }
    mesh
}

fn lollipop(neck: Value) -> Value {
    json!({"number": 3, "name": "lollipop", "shape": {"kind": "lollipop"}, "diameter": 8,
           "flute_length": 8, "length": 40, "shank_diameter": 8, "neck": neck,
           "cutting": {"spindle_rpm": 6000, "feed": 600, "plunge_feed": 200}})
}

/// The plate in a setup with its top at Z0, a Ø12 drill (1), an end mill
/// (2), the lollipop (3) and a dovetail mill (4).
fn doc_with(neck: Value) -> Document<MockKernel> {
    doc_on(neck, Value::Null)
}

/// [`doc_with`] on a machine with `table`.
fn doc_on(neck: Value, table: Value) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    let cutting = json!({"spindle_rpm": 3000, "feed": 300, "plunge_feed": 100});
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "mill",
                "machine": {"name": "Mill", "controller": "linuxcnc",
                    "travel": {"min": [0, 0, -200], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 100, "max_rpm": 12000, "spin_up_seconds": 1,
                                "nose_diameter": 50, "nose_length": 80},
                    "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"},
                    "table": table},
                "tools": {"tools": [
                    {"number": 1, "name": "drill", "shape": {"kind": "drill", "point_angle": 118},
                     "diameter": 12, "flute_length": 40, "length": 60, "cutting": cutting},
                    {"number": 2, "name": "end mill", "shape": {"kind": "flat"}, "diameter": 6,
                     "flute_length": 20, "length": 40, "cutting": cutting},
                    lollipop(neck),
                    {"number": 4, "name": "back chamfer", "shape": {"kind": "dovetail_mill", "angle": 45},
                     "diameter": 6, "flute_length": 1.5, "length": 40, "shank_diameter": 6,
                     "neck": {"diameter": 3, "length": 20}, "cutting": cutting},
                    {"number": 5, "name": "wide shank", "shape": {"kind": "dovetail_mill", "angle": 45},
                     "diameter": 6, "flute_length": 1.5, "length": 60, "shank_diameter": 10,
                     "neck": {"diameter": 3, "length": 11}, "cutting": cutting},
                    {"number": 6, "name": "drill 11", "shape": {"kind": "drill", "point_angle": 118},
                     "diameter": 11, "flute_length": 40, "length": 60, "cutting": cutting},
                ]}}},
            {"cmd": "cam_setup_add", "setup": {"bodies": ["F1.b0"],
                                               "stock": {"kind": "around_bodies"}}},
        ]),
    );
    let uid = "F1.b0".parse().unwrap();
    let history = doc.body_shape(uid).unwrap().history.clone();
    let meshes = &doc.kernel().shape_meshes;
    meshes.borrow_mut().insert(history, plate());
    doc
}

fn doc() -> Document<MockKernel> {
    doc_with(json!({"diameter": 4, "length": 20}))
}

fn drill(bottom: f64) -> Value {
    json!({"kind": {"type": "drill", "canned_cycle": false}, "tool": 1,
           "inputs": [{"kind": "point", "at": {"point": [HOLE[0], HOLE[1], 10]}}], "depths": {"bottom": bottom}})
}

fn deburr(tool: u32) -> Value {
    json!({"kind": {"type": "deburr", "only": "holes"}, "tool": tool, "inputs": []})
}

fn setup(doc: &mut Document<MockKernel>, changes: Value) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": changes}),
    );
}

fn notes(doc: &mut Document<MockKernel>) -> Vec<String> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let ops = generated["setups"][0]["operations"].as_array().unwrap();
    ops.last().unwrap()["notes"]
        .as_array()
        .map(|n| n.iter().map(|n| n.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

fn lowest(cut: &[[f64; 3]]) -> f64 {
    cut.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min)
}

#[test]
fn the_lower_rim_is_broken_once_the_hole_is_drilled_through() {
    let mut doc = doc();
    let alone = add(&mut doc, deburr(3));
    let e = cuts(&doc).unwrap_err();
    assert!(
        e.starts_with("Deburr breaks no edge. 1 hole is left (Ø12)") && e.contains("Drill through"),
        "{e}"
    );
    // Not through: the drill's point is still in the plate.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": alone}),
    );
    let first = add(&mut doc, drill(-11.0));
    let id = add(&mut doc, deburr(3));
    let e = cuts(&doc).unwrap_err();
    assert!(e.contains("still stock in the tool's way"), "{e}");
    let state = |doc: &Document<MockKernel>| {
        let ops = query(doc, json!({"query": "cam_operations", "setup": 1}));
        ops["operations"][1]["state"].clone()
    };
    let deeper = |doc: &mut Document<MockKernel>, z: f64| {
        command(
            doc,
            json!({"cmd": "cam_operation_edit", "operation": first,
                   "changes": {"depths": {"bottom": z}}}),
        );
    };
    deeper(&mut doc, -16.0);
    let cut = cuts(&doc).unwrap();
    assert!((lowest(&cut) + 16.57).abs() < 0.03, "{}", lowest(&cut));
    let told = notes(&mut doc);
    assert!(
        told.len() == 1 && told[0].contains("6.6 mm below the part"),
        "{told:?}"
    );
    // It follows the drilling.
    assert_eq!(state(&doc), json!("up_to_date"));
    deeper(&mut doc, -17.0);
    assert_eq!(state(&doc), json!("out_of_date"));
    // Its values: the ball has no Tip Offset.
    let values = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": id}),
    )["values"]
        .clone();
    assert_eq!(values["deburr_width"]["value"], json!(0.5), "{values}");
    assert_eq!(values["deburr_tip_offset"]["source"], json!("ball"));
}

/// At the other copies of a pattern only its own operations have cut: the
/// tool goes down there only when the drilling is in the pattern too.
#[test]
fn a_pattern_s_copies_need_the_drilling_in_the_pattern() {
    let mut doc = doc();
    let first = add(&mut doc, drill(-16.0));
    let id = add(&mut doc, deburr(3));
    let in_pattern = |doc: &mut Document<MockKernel>, operations: Value| {
        setup(
            doc,
            json!({"patterns": [{"name": "Plates", "operations": operations,
                                 "kind": {"type": "linear", "count": 2}}]}),
        );
    };
    assert!(notes(&mut doc).len() == 1);
    in_pattern(&mut doc, json!([id]));
    let ops = query(&doc, json!({"query": "cam_operations", "setup": 1}));
    assert_eq!(ops["operations"][1]["state"], json!("out_of_date"));
    let e = cuts(&doc).unwrap_err();
    assert!(
        e.contains("1 hole is left (Ø12)") && e.contains("Drill through in the pattern Plates too"),
        "{e}"
    );
    in_pattern(&mut doc, json!([first, id]));
    assert!((lowest(&cuts(&doc).unwrap()) + 16.57).abs() < 0.03);
}

#[test]
fn it_is_played_and_posted_without_gouging() {
    let mut doc = doc();
    add(&mut doc, drill(-16.0));
    add(&mut doc, deburr(3));
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);
    assert_eq!(crate::chamfer_2d_tests::gouging(&doc), Vec::<u64>::new());
    let played = query(&doc, json!({"query": "cam_playback", "setup": 1}));
    assert_eq!(
        played["problems"].as_array().map_or(0, Vec::len),
        0,
        "{}",
        played["problems"]
    );
}

/// The tip goes 6.6 mm below the part: into a table 5 mm under it, not into
/// one 20 mm under it. Without the setup's place nobody knows.
#[test]
fn a_tip_into_the_machine_s_table_holds_the_program() {
    let neck = json!({"diameter": 4, "length": 20});
    for (under, placed, held) in [(5.0, true, true), (20.0, true, false), (5.0, false, false)] {
        // (The work zero is on top of the 10 mm plate, at Z-100.)
        let table = json!({"kind": "bed", "size": [600, 400, 20],
                           "position": [0, 0, -110.0 - under]});
        let mut doc = doc_on(neck.clone(), table);
        if placed {
            setup(&mut doc, json!({"placement": [200, 200, -100]}));
        }
        add(&mut doc, drill(-14.0));
        let id = add(&mut doc, deburr(3));
        let told = notes(&mut doc);
        let said = told.iter().any(|n| n.contains("into the machine's table"));
        assert_eq!(said, held, "{told:?}");
        let posted = query(
            &doc,
            json!({"query": "cam_post", "setup": 1, "check": true}),
        );
        assert_eq!(posted["blocked"] == json!(true), held, "{posted}");
        if held {
            let checks = posted["checks"].as_array().unwrap();
            assert_eq!(checks.len(), 1, "{checks:?}");
            assert_eq!(checks[0]["kind"], json!("table"));
            assert_eq!(checks[0]["operation"], json!(id));
            assert!(checks[0]["at"][2].as_f64().unwrap() < -15.0, "{checks:?}");
        }
    }
}

/// Drilled only Ø11: 0.5 mm stands on the wall. The 3 mm neck passes it,
/// the head would cut it from below.
#[test]
fn stock_left_on_the_wall_is_in_the_head_s_way() {
    for (drilled_with, open) in [(6, false), (1, true)] {
        let mut doc = doc_with(json!({"diameter": 3, "length": 20}));
        let mut first = drill(-16.0);
        first["tool"] = json!(drilled_with);
        add(&mut doc, first);
        add(&mut doc, deburr(3));
        match cuts(&doc) {
            Ok(_) => assert!(open, "the head goes into the wall's stock"),
            Err(e) => assert!(
                !open && e.contains("1 hole is left (Ø12)") && e.contains("still stock"),
                "{e}"
            ),
        }
    }
}

#[test]
fn the_finished_part_as_the_stock_is_open() {
    let mut doc = doc();
    setup(
        &mut doc,
        json!({"stock": {"kind": "body", "body": "F1.b0"}}),
    );
    add(&mut doc, deburr(3));
    assert!((lowest(&cuts(&doc).unwrap()) + 16.57).abs() < 0.03);
}

#[test]
fn stock_under_the_part_leaves_the_edge() {
    let mut doc = doc();
    setup(
        &mut doc,
        json!({"stock": {"kind": "around_bodies", "bottom": 3}}),
    );
    add(&mut doc, drill(-20.0));
    add(&mut doc, deburr(3));
    let e = cuts(&doc).unwrap_err();
    assert!(e.contains("there is stock under it"), "{e}");
}

#[test]
fn the_neck_decides_how_far_it_reaches() {
    // Too short: told with the length it needs.
    let mut short = doc_with(json!({"diameter": 4, "length": 5}));
    add(&mut short, drill(-16.0));
    add(&mut short, deburr(3));
    let e = cuts(&short).unwrap_err();
    assert!(
        e.contains("shank would touch") && e.contains("9.5 mm long"),
        "{e}"
    );
    // None, and a shank as wide as the head: how far is not known.
    let mut none = doc_with(Value::Null);
    add(&mut none, drill(-16.0));
    add(&mut none, deburr(3));
    let e = cuts(&none).unwrap_err();
    assert!(e.contains("Tool 3 has no neck"), "{e}");
}

/// A Ø10 shank over a Ø6 head stays over the part, but not over stock that
/// is still on it.
#[test]
fn a_shank_wider_than_the_head_needs_its_room_too() {
    for (top, open) in [(0, true), (8, false)] {
        let mut doc = doc();
        setup(
            &mut doc,
            json!({"stock": {"kind": "around_bodies", "top": top}}),
        );
        add(&mut doc, drill(-26.0));
        add(&mut doc, deburr(5));
        match cuts(&doc) {
            Ok(_) => assert!(open),
            Err(e) => assert!(!open && e.contains("still stock in the tool's way"), "{e}"),
        }
    }
}

#[test]
fn a_dovetail_mill_breaks_it_too() {
    let mut doc = doc();
    add(&mut doc, drill(-16.0));
    let id = add(&mut doc, deburr(4));
    let cut = cuts(&doc).unwrap();
    assert!((-12.5..-10.0).contains(&lowest(&cut)), "{}", lowest(&cut));
    let values = query(
        &doc,
        json!({"query": "cam_operation_auto", "setup": 1, "operation": id}),
    )["values"]
        .clone();
    assert_eq!(values["deburr_tip_offset"]["value"], json!(0.5));
}

#[test]
fn no_other_operation_cuts_with_them() {
    let mut doc = doc();
    for tool in [3, 4] {
        let op = json!({"kind": {"type": "roughing_3d"}, "tool": tool});
        let said = doc
            .command(&json!({"cmd": "cam_operation_add", "setup": 1, "operation": op}).to_string());
        let e = match said {
            Ok(_) => cuts(&doc).unwrap_err(),
            Err(e) => e.to_string(),
        };
        assert!(e.contains("only a Deburr cuts with it"), "{e}");
    }
}
