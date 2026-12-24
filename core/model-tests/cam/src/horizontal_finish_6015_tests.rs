// SPDX-License-Identifier: MIT
//! Horizontal Finishing (mitcad#6015) through the JSON api on the mock
//! kernel: a stepped part (a 40 x 30 base 6 high and a block of 16 x 30
//! on its left 12 high) roughed with its own stock to leave on the walls
//! and on the floors, its two level areas then finished each at its own
//! height, nothing left on them by Simulate; a picked face and a sketch
//! profile limit it; what it refuses.

use serde_json::{Value, json};

use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, EdgeName, FaceName};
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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(done) => panic!("{command} was taken: {done}"),
        Err(e) => e.to_string(),
    }
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

/// The base's level top, as an input.
fn base_top() -> Value {
    json!({"kind": "face", "body": "F2.b0", "face": format!("F2:end({R})")})
}

/// The stepped part (see the module), a third sketch's rectangle over the
/// right 10 mm of the base (F5), a router with a flat (1) and a ball (3)
/// end mill, and a setup with 2 mm of stock beside the part and 1 mm above
/// it: in work coordinates the block's top is at -1 and the base's at -7,
/// from X 18 to 42 and Y 2 to 32.
fn stepped() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    let face = |name: String| name.parse::<FaceName>().unwrap();
    let corners = [
        [0.0, 0.0, 6.0],
        [40.0, 0.0, 6.0],
        [40.0, 30.0, 6.0],
        [0.0, 30.0, 6.0],
    ];
    let top = format!("F2:end({R})");
    let boundary: Vec<(EdgeName, Curve3)> = (0..4)
        .map(|i| {
            let name = EdgeName::new(face(top.clone()), face(format!("F2:side(c{})", i + 1)));
            let curve = Curve3::Line {
                start: corners[i],
                end: corners[(i + 1) % 4],
            };
            (name, curve)
        })
        .collect();
    kernel.face_boundaries.borrow_mut().insert(top, boundary);
    let mut doc = Document::new(kernel);
    let extrude = |sketch: &str, height: f64| {
        json!({"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": sketch, "region": R}],
            "extent": {"type": "distance", "distance": height}, "operation": "new_body"}})
    };
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            extrude("F1", 6.0),
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 0], "width": 16, "height": 30},
            extrude("F3", 12.0),
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [30, 0], "width": 10, "height": 30},
        ]),
    );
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
                 "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
                {"number": 3, "shape": {"kind": "ball"}, "diameter": 6, "flute_length": 18, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 1500, "plunge_feed": 400}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "side": 2, "top": 1}}}),
    );
    doc
}

fn add(doc: &mut Document<MockKernel>, operation: Value) -> Value {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    )["operation"]
        .clone()
}

/// Generates the setup: its operations' states.
fn generate(doc: &mut Document<MockKernel>) -> Vec<Value> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .clone()
}

/// Points along operation `index`'s cuts that stay at one height: a line's
/// at most 1 mm apart, an arc's end.
fn level_cuts(doc: &Document<MockKernel>, index: usize) -> Vec<[f64; 3]> {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let mut out = Vec::new();
    let mut at = [0.0, 0.0, f64::INFINITY];
    for m in paths["operations"][index]["toolpath"]["moves"]
        .as_array()
        .unwrap()
    {
        let to = [0, 1, 2].map(|k| number(&m["to"][k]));
        if m["kind"] != json!("rapid") && (to[2] - at[2]).abs() < 1e-9 {
            if m["kind"] == json!("line") {
                let n = (to[0] - at[0]).hypot(to[1] - at[1]).ceil().max(1.0) as usize;
                for k in 0..n {
                    let t = k as f64 / n as f64;
                    out.push([
                        at[0] + (to[0] - at[0]) * t,
                        at[1] + (to[1] - at[1]) * t,
                        to[2],
                    ]);
                }
            }
            out.push(to);
        }
        at = to;
    }
    assert!(!out.is_empty());
    out
}

/// Whether a point is beside the step's wall, not off its ends.
fn beside_the_wall(p: &[f64; 3]) -> bool {
    p[2] < -2.0 && p[1] > 5.0 && p[1] < 29.0
}

/// The heights the cuts are at, highest first, each once.
fn levels(cuts: &[[f64; 3]]) -> Vec<f64> {
    let mut out: Vec<f64> = cuts.iter().map(|p| (p[2] * 1e6).round() / 1e6).collect();
    out.sort_by(|a, b| b.total_cmp(a));
    out.dedup();
    out
}

/// After 3D Roughing with 0.5 mm left on the walls and 0.2 mm on the
/// floors, Horizontal Finishing without a pick cuts both level areas, each
/// at its own height: Simulate finds nothing left over the part, no gouge
/// and no rapid through the stock.
#[test]
fn a_stepped_parts_level_areas_are_finished_after_3d_roughing() {
    let mut doc = stepped();
    add(
        &mut doc,
        json!({"kind": {"type": "roughing_3d"}, "tool": 1, "stock_to_leave": 0.5,
               "axial_stock_to_leave": "0.2 mm"}),
    );
    add(
        &mut doc,
        json!({"kind": {"type": "horizontal_finish"}, "tool": 1}),
    );
    let states = generate(&mut doc);
    for op in &states {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    assert_eq!(states[1]["name"], json!("Horizontal Finishing 1"));
    let rough = level_cuts(&doc, 0);
    let lowest = rough.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    assert!(
        (lowest + 6.8).abs() < 1e-9,
        "the base's top roughed to {lowest}"
    );
    let near = rough
        .iter()
        .filter(|p| beside_the_wall(p))
        .map(|p| p[0] - 21.0)
        .fold(f64::INFINITY, f64::min);
    assert!(
        (0.5 - 1e-6..0.53).contains(&near),
        "the wall roughed to {near}"
    );
    let finish = level_cuts(&doc, 1);
    assert_eq!(levels(&finish), [-1.0, -7.0]);
    for p in finish.iter().filter(|p| beside_the_wall(p)) {
        assert!(p[0] >= 21.0 - 1e-6, "into the step's wall at {p:?}");
    }
    // Out over the open edge on the right by the tool's radius.
    let out = finish.iter().map(|p| p[0]).fold(0.0, f64::max);
    assert!(
        (44.9..=45.0).contains(&out),
        "the open edge run over to {out}"
    );
    let sim = query(&doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(sim["rapid_cuts"], json!([]), "{}", sim["rapid_cuts"]);
    let left = &sim["remaining"];
    assert!(number(&left["max"]) <= 0.01, "{left}");
    assert_eq!(left["gouge"], json!(0.0), "{left}");
}

/// A picked face is the only floor finished, its open edges run over; a
/// sketch profile keeps the tool's center inside it.
#[test]
fn a_picked_face_or_a_profile_limits_it() {
    let mut doc = stepped();
    add(
        &mut doc,
        json!({"kind": {"type": "horizontal_finish"}, "tool": 1, "inputs": [base_top()]}),
    );
    add(
        &mut doc,
        json!({"kind": {"type": "horizontal_finish"}, "tool": 1, "axial_stock_to_leave": 0.1,
               "inputs": [{"kind": "region", "sketch": "F5", "region": R}]}),
    );
    // A wall is no floor: its outline is not level.
    add(
        &mut doc,
        json!({"kind": {"type": "horizontal_finish"}, "tool": 1, "inputs": [
            {"kind": "face", "body": "F2.b0", "face": "F2:side(c1)"}]}),
    );
    let states = generate(&mut doc);
    assert_eq!(states[0]["state"], json!("up_to_date"), "{}", states[0]);
    assert_eq!(states[1]["state"], json!("up_to_date"), "{}", states[1]);
    assert_eq!(states[2]["state"], json!("failed"), "{}", states[2]);
    let face = level_cuts(&doc, 0);
    assert_eq!(levels(&face), [-7.0]);
    assert!(face.iter().any(|p| p[0] > 44.9), "the open edge run over");
    let profile = level_cuts(&doc, 1);
    assert_eq!(levels(&profile), [-6.9]);
    for p in &profile {
        assert!(
            p[0] >= 32.0 - 1e-6 && p[0] <= 42.0 + 1e-6 && p[1] >= 2.0 - 1e-6 && p[1] <= 32.0 + 1e-6,
            "the center outside the profile at {p:?}"
        );
    }
}

/// Its empty fields' values, and what it refuses in words: a ball end
/// mill, a ramp, and a floor's own stock to leave on Raster Finishing.
#[test]
fn its_auto_values_and_refusals() {
    let mut doc = stepped();
    let asked = json!({"query": "cam_operation_auto", "setup": 1,
                       "changes": {"kind": {"type": "horizontal_finish"}, "tool": 1}});
    let values = query(&doc, asked)["values"].clone();
    assert!((number(&values["stepover"]["value"]) - 2.4).abs() < 1e-9);
    assert_eq!(values["stepover"]["of"], json!("flat"));
    assert_eq!(values["bottom"]["source"], json!("stock_bottom"));
    assert_eq!(values["step_down"], json!(null));
    add(
        &mut doc,
        json!({"kind": {"type": "horizontal_finish"}, "tool": 3}),
    );
    let states = generate(&mut doc);
    assert_eq!(states[0]["state"], json!("failed"), "{}", states[0]);
    let why = states[0]["error"].as_str().unwrap_or_default();
    assert!(
        why.contains("needs a flat or bull nose end mill"),
        "{}",
        states[0]
    );
    let ramp = refused(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "horizontal_finish"}, "tool": 1,
            "entry": {"kind": "ramp", "angle": 3}}}),
    );
    assert_eq!(
        ramp,
        "Ramp and helix entries are for contours and the clearing operations."
    );
    let floors = refused(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "raster_finish"}, "tool": 3, "axial_stock_to_leave": 0.1}}),
    );
    assert_eq!(
        floors,
        "Axial (floor) Stock to Leave is for contours, pockets, adaptive clearing, rest machining, 3D roughing, horizontal finishing and helical bores."
    );
}
