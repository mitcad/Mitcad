// SPDX-License-Identifier: MIT
//! A Contour's holding tabs placed at picked points and triangular tabs
//! (mitcad#6197, GitHub mitcad/Mitcad#1870) through the JSON api on the
//! mock kernel: two points on a rectangle's outline give exactly two tabs
//! centered there on every pass below their top, in the toolpath and the
//! posted program; the fields are kept, saved and read back; tabs that
//! overlap are refused in words; a nest's copies each get theirs.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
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

fn router() -> Value {
    json!({
        "id": "router",
        "machine": {
            "name": "Bench router", "controller": "grbl",
            "travel": {"min": [-100, -100, -120], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}
        },
        "tools": {"tools": [
            {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
             "flute_length": 18, "length": 25,
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}
        ]}
    })
}

/// A 200 x 100 rectangle extruded 10 with a router's setup, its work Z 0
/// at the part's top.
fn part() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 200, "height": 100},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}},
        ]),
    );
    doc
}

fn at(x: f64, y: f64) -> Value {
    json!({"kind": "point", "at": {"point": [x, y, 10]}})
}

/// A Contour outside the rectangle in passes at -2, -4 and -6, with the
/// tabs given.
fn contour(tabs: Value) -> Value {
    json!({"kind": {"type": "contour", "side": "outside"}, "tool": 1,
        "inputs": [{"kind": "region", "sketch": "F1", "region": R}],
        "depths": {"bottom": -6, "step_down": 2},
        "tabs": tabs})
}

fn add(doc: &mut Document<MockKernel>, operation: Value) {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
}

/// The first operation after Generate.
fn generate(doc: &mut Document<MockKernel>, setup: &Value) -> Value {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": setup}));
    generated["setups"][0]["operations"][0].clone()
}

/// The model point `p` in the work coordinates (XY).
fn work(doc: &Document<MockKernel>, p: [f64; 2]) -> [f64; 2] {
    let w = &query(doc, json!({"query": "cam_setups"}))["setups"][0]["work"];
    let o = &w["origin"];
    [p[0] - number(&o[0]), p[1] - number(&o[1])]
}

/// The first operation's feed moves as (from, to).
fn cuts(doc: &Document<MockKernel>, setup: &Value) -> Vec<([f64; 3], [f64; 3])> {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": setup}));
    let op = &paths["operations"][0];
    assert!(op.get("error").is_none(), "{op}");
    let mut from = [0.0, 0.0, 100.0];
    let mut out = Vec::new();
    for m in op["toolpath"]["moves"].as_array().unwrap() {
        let to = [
            number(&m["to"][0]),
            number(&m["to"][1]),
            number(&m["to"][2]),
        ];
        if m["kind"] != json!("rapid") {
            out.push((from, to));
        }
        from = to;
    }
    out
}

fn is(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn upright(from: [f64; 3], to: [f64; 3]) -> bool {
    is(from[0], to[0]) && is(from[1], to[1])
}

/// The flat tabs' middles over the pass at `z`: between each straight rise
/// from it to `top` and the way straight down again.
fn flat_tabs(cuts: &[([f64; 3], [f64; 3])], z: f64, top: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let mut up = [0.0; 3];
    for &(from, to) in cuts {
        if upright(from, to) && is(from[2], z) && is(to[2], top) {
            up = from;
        }
        if upright(from, to) && is(from[2], top) && is(to[2], z) {
            out.push([(up[0] + to[0]) / 2.0, (up[1] + to[1]) / 2.0]);
        }
    }
    out
}

fn holds(found: &[[f64; 2]], wanted: [f64; 2]) -> bool {
    found
        .iter()
        .any(|p| (p[0] - wanted[0]).hypot(p[1] - wanted[1]) < 1e-3)
}

#[test]
fn two_points_on_a_rectangle_give_exactly_two_tabs_there() {
    let mut doc = part();
    let tabs =
        json!({"positions": [at(70.0, 0.0), at(200.0, 35.0)], "width": "4 mm", "height": 2.5});
    add(&mut doc, contour(tabs));
    let op = generate(&mut doc, &json!(1));
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let moves = cuts(&doc, &json!(1));
    assert!(flat_tabs(&moves, -2.0, -3.5).is_empty());
    for z in [-4.0, -6.0] {
        let found = flat_tabs(&moves, z, -3.5);
        assert_eq!(found.len(), 2, "{z}: {found:?}");
        // The tool's radius outside the outline where it was clicked.
        for p in [[70.0, -3.0], [203.0, 35.0]] {
            assert!(holds(&found, work(&doc, p)), "{z}: {p:?} {found:?}");
        }
    }
    // The posted program goes to the tabs' top for each on both passes.
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = post["text"].as_str().unwrap();
    let rises = text.lines().filter(|l| l.contains("Z-3.5")).count();
    assert_eq!(rises, 4, "{text}");
}

#[test]
fn triangular_tabs_are_ramped_over_with_no_move_straight_up() {
    for layout in ["positions", "count", "spacing"] {
        let mut doc = part();
        let mut tabs = json!({"width": 4, "height": 2.5, "shape": "triangular"});
        tabs[layout] = match layout {
            "positions" => json!([at(70.0, 0.0), at(200.0, 35.0)]),
            "count" => json!(2),
            _ => json!(300),
        };
        add(&mut doc, contour(tabs));
        let op = generate(&mut doc, &json!(1));
        assert_eq!(op["state"], json!("up_to_date"), "{layout}: {op}");
        let moves = cuts(&doc, &json!(1));
        assert!(
            !moves
                .iter()
                .any(|(from, to)| upright(*from, *to) && to[2] > from[2] + 1e-6),
            "{layout}: a move straight up"
        );
        // Two peaks on each of the two passes below the tabs' top.
        let peaks: Vec<[f64; 2]> = moves
            .iter()
            .filter(|(from, to)| is(to[2], -3.5) && from[2] < -3.5 - 1e-6)
            .map(|(_, to)| [to[0], to[1]])
            .collect();
        assert_eq!(peaks.len(), 4, "{layout}: {peaks:?}");
        if layout == "positions" {
            for p in [[70.0, -3.0], [203.0, 35.0]] {
                assert!(holds(&peaks, work(&doc, p)), "{peaks:?}");
            }
        }
    }
}

#[test]
fn positions_and_shape_are_saved_read_back_and_edited() {
    let mut doc = part();
    let tabs = json!({"positions": [at(70.0, 0.0)], "width": "4 mm", "height": 2.5,
        "shape": "triangular"});
    add(&mut doc, contour(tabs));
    generate(&mut doc, &json!(1));
    let kept = json!({"positions": [{"kind": "point", "at": {"point": [70.0, 0.0, 10.0]}}],
        "width": "4 mm", "height": 2.5, "shape": "triangular"});
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["cam"]["setups"][0]["operations"][0]["tabs"], kept);
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    reopened.recompute();
    let op = query(&reopened, json!({"query": "cam_setups"}))["setups"][0]["operations"][0].clone();
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    assert_eq!(cuts(&reopened, &json!(1)), cuts(&doc, &json!(1)));
    // Another place leaves the toolpath out of date; back to a count and
    // flat, the fields are those of before.
    let id = op["id"].clone();
    let edit = |doc: &mut Document<MockKernel>, tabs: Value| {
        command(
            doc,
            json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"tabs": tabs}}),
        );
        query(doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0].clone()
    };
    let moved = edit(
        &mut reopened,
        json!({"positions": [at(90.0, 0.0)], "width": 4, "height": 2.5}),
    );
    assert_ne!(moved["state"], json!("up_to_date"), "{moved}");
    let back = edit(
        &mut reopened,
        json!({"count": 4, "width": 4, "height": 2.5, "shape": "flat"}),
    );
    assert_eq!(
        back["tabs"],
        json!({"count": 4, "width": 4.0, "height": 2.5}),
        "{back}"
    );
}

#[test]
fn tabs_that_cannot_stand_and_wrong_layouts_are_refused_in_words() {
    for (positions, wanted) in [
        (
            json!([at(70.0, 0.0), at(75.0, 0.0)]),
            "Two placed tabs overlap; move them apart or make the tabs narrower.",
        ),
        (
            json!([at(70.0, 0.0), at(70.0, 0.0)]),
            "Two placed tabs overlap; move them apart or make the tabs narrower.",
        ),
    ] {
        let mut doc = part();
        add(
            &mut doc,
            contour(json!({"positions": positions, "width": 4, "height": 2.5})),
        );
        let op = generate(&mut doc, &json!(1));
        assert_eq!(op["state"], json!("failed"), "{op}");
        let error = op["error"].as_str().unwrap();
        assert!(error.contains(wanted), "{op}");
    }
    let mut doc = part();
    for (tabs, wanted) in [
        (
            json!({"positions": [], "width": 4, "height": 2.5}),
            "Holding tabs placed at positions need at least one position.",
        ),
        (
            json!({"positions": [at(70.0, 0.0)], "count": 4, "width": 4, "height": 2.5}),
            "Holding tabs placed at positions have no count and no spacing.",
        ),
        (
            json!({"positions": [{"kind": "region", "sketch": "F1", "region": R}],
                "width": 4, "height": 2.5}),
            "A tab position is a point: pick a place on an outline, a vertex or a sketch point.",
        ),
    ] {
        let add = json!({"cmd": "cam_operation_add", "setup": 1, "operation": contour(tabs)});
        match doc.command(&add.to_string()) {
            Ok(result) => panic!("{add} was taken: {result}"),
            Err(e) => assert_eq!(e.to_string(), wanted),
        }
    }
}

#[test]
fn every_copy_on_a_nest_sheet_has_its_placed_tab() {
    // A 40 x 30 block 10 thick whose outline is drawn in a sketch, two of
    // it on a sheet.
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
              "corner": [0, 0], "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {"name": "Template"}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "contour", "side": "outside"}, "tool": 1,
                "inputs": [{"kind": "region", "sketch": "F2", "region": R}],
                "depths": {"bottom": -4, "step_down": 4},
                "tabs": {"positions": [at(15.0, 0.0)], "width": 4, "height": 1}}},
        ]),
    );
    let nested = command(
        &mut doc,
        json!({"cmd": "nest_parts", "spacing": 20, "parts": [{"body": "F1.b0", "count": 2}],
               "stocks": [{"kind": "rectangle", "width": 300, "height": 200}],
               "template": 1}),
    );
    let setup = nested["setups"][0].clone();
    let op = generate(&mut doc, &setup);
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    let found = flat_tabs(&cuts(&doc, &setup), -4.0, -3.0);
    assert_eq!(found.len(), 2, "{found:?}");
    let apart = (found[0][0] - found[1][0]).hypot(found[0][1] - found[1][1]);
    assert!(apart > 10.0, "{found:?}");
}
