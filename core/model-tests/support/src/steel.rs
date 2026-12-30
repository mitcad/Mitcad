// SPDX-License-Identifier: MIT
//! A steel frame for the tests of frame plates, copes and frame welds
//! (mitcad#7286): square tubes 40 x 40 x 3 of the test library along the
//! lines of a sketch on XY or of a 3D sketch. The mock kernel measures them
//! on their bounds, with the tubes' walls where a segment crosses them.
//! Shared by the crates `build-frames` and `files-formats`.

use serde_json::{Value, json};

use crate::test_library::*;
use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::testing::MockKernel;
use mitcad_model_build::prelude::*;

pub type P3 = [f64; 3];

/// A design whose tubes and plates the mock kernel measures as boxes.
pub fn steel() -> Document<MockKernel> {
    let doc = design();
    measure_boxes(doc.kernel());
    doc
}

/// The settings of [`steel`]'s kernel.
pub fn measure_boxes(kernel: &MockKernel) {
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.extruded_boxes.set(true);
    kernel.copies_by_bounds.set(true);
    kernel.square_tube_walls.set(Some(3.0));
    kernel.box_booleans.set(true);
    kernel.half_space_cuts.set(true);
}

/// The old end faces of a member go with a cut of its ends, as they do in
/// the geometry kernel (a mock cut keeps every face otherwise).
pub fn lose_ends(doc: &Document<MockKernel>, member: &Value) {
    let part = derived(doc, uid(member));
    for end in ["end_a", "end_b"] {
        doc.kernel()
            .lose
            .borrow_mut()
            .push(format!("{part}:{end}").parse().unwrap());
    }
}

/// A sketch on XY of separate lines, each with its two points: line `i` is
/// the curve `c<n + i + 1>` after the points.
fn sketch_def(lines: &[([f64; 2], [f64; 2])]) -> Value {
    let points: Vec<[f64; 2]> = lines.iter().flat_map(|(a, b)| [*a, *b]).collect();
    let mut entities: Vec<Value> = points
        .iter()
        .enumerate()
        .map(|(i, p)| json!({"id": format!("p{}", i + 1), "type": "point", "at": p}))
        .collect();
    for i in 0..lines.len() {
        entities.push(
            json!({"id": format!("c{}", points.len() + i + 1), "type": "line",
                             "start": format!("p{}", 2 * i + 1),
                             "end": format!("p{}", 2 * i + 2)}),
        );
    }
    json!({"type": "sketch", "plane": "xy", "entities": entities})
}

/// Tubes along lines on XY, as drawn: the sketch and the members.
pub fn flat_frame(
    doc: &mut Document<MockKernel>,
    lines: &[([f64; 2], [f64; 2])],
) -> (String, Vec<Value>) {
    let added = command(doc, json!({"cmd": "add_feature", "def": sketch_def(lines)}))
        .unwrap_or_else(|e| panic!("sketch: {e}"));
    let sketch = added["uid"]
        .as_str()
        .or_else(|| added["feature"].as_str())
        .unwrap_or_else(|| panic!("no feature in {added}"))
        .to_owned();
    let curves: Vec<Value> = (0..lines.len())
        .map(|i| json!({"sketch": sketch, "curve": format!("c{}", 2 * lines.len() + i + 1)}))
        .collect();
    let members = tubes(doc, curves);
    (sketch, members)
}

/// Moves the lines of [`flat_frame`]'s sketch.
pub fn move_lines(doc: &mut Document<MockKernel>, sketch: &str, lines: &[([f64; 2], [f64; 2])]) {
    command(
        doc,
        json!({"cmd": "edit_feature", "uid": sketch, "def": sketch_def(lines)}),
    )
    .unwrap_or_else(|e| panic!("edit: {e}"));
    all_ok(doc);
}

/// Tubes along lines in space, as drawn.
pub fn frame3d(doc: &mut Document<MockKernel>, lines: &[(P3, P3)]) -> Vec<Value> {
    let created = command(doc, json!({"cmd": "sketch3d.create"}))
        .unwrap_or_else(|e| panic!("3D sketch: {e}"));
    let sketch = created["uid"].as_str().unwrap().to_owned();
    let mut curves = Vec::new();
    for (a, b) in lines {
        let made = command(
            doc,
            json!({"cmd": "sketch3d.add_line", "sketch": sketch, "start": a, "end": b}),
        )
        .unwrap_or_else(|e| panic!("line: {e}"));
        let curve = match &made["made"] {
            Value::Array(list) => list[0].clone(),
            one => one.clone(),
        };
        curves.push(json!({"sketch": sketch, "curve": curve}));
    }
    tubes(doc, curves)
}

fn tubes(doc: &mut Document<MockKernel>, curves: Vec<Value>) -> Vec<Value> {
    let answer = place(
        doc,
        json!({"part": part("tube40"), "lines": {"curves": curves, "corners": "none"}}),
    );
    all_ok(doc);
    answer["members"]
        .as_array()
        .unwrap_or_else(|| panic!("no members: {answer}"))
        .to_vec()
}

/// A component's uid as an answer gives it.
pub fn uid(value: &Value) -> ComponentUid {
    value.as_str().unwrap().parse().unwrap()
}

/// Where a point of a component's own coordinates is in the design.
pub fn seen(doc: &Document<MockKernel>, component: &Value, p: P3) -> P3 {
    let path = doc.placed_in_host(uid(component)).unwrap();
    doc.path_transform(&path).apply_point(p)
}

/// How a member's body came to be, for the words of a failed check: its
/// bounds and history (a half-space cut's tool with a point of its plane),
/// where its origin and axis are now, what the kernel was asked to extrude
/// for the features of its component, and the timeline.
pub fn made_of(doc: &Document<MockKernel>, member: &Value) -> String {
    let component = uid(member);
    let shape = doc.body_shape(BodyUid::new(derived(doc, component), 0));
    let own: Vec<String> = doc
        .features()
        .filter(|f| f.component == component)
        .map(|f| f.uid.to_string())
        .collect();
    let timeline: Vec<String> = doc
        .features()
        .map(|f| format!("{} {} in {}", f.uid, f.name, f.component))
        .collect();
    let extruded: Vec<String> = doc
        .kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| own.iter().any(|f| s.starts_with(&format!("extrude {f} "))))
        .cloned()
        .collect();
    format!(
        "bounds {:?}\nhistory {:?}\norigin at {:?}, 100 along it at {:?}\nextruded {extruded:?}\n\
         timeline {timeline:?}",
        shape.and_then(|s| s.bounds),
        shape.map(|s| s.history.clone()),
        seen(doc, member, [0.0; 3]),
        seen(doc, member, [0.0, 0.0, 100.0]),
    )
}

/// A member's row of `build_parts`.
pub fn row(doc: &Document<MockKernel>, component: &Value) -> Value {
    query(doc, json!({"query": "build_parts"}))["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["component"] == *component)
        .cloned()
        .unwrap_or_else(|| panic!("no part {component}"))
}

pub fn cut_list(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "build_cut_list"}))
}

/// The cut list's row of a member.
pub fn cut_row(doc: &Document<MockKernel>, member: &Value) -> Value {
    let list = cut_list(doc);
    list["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["components"].as_array().unwrap().contains(member))
        .cloned()
        .unwrap_or_else(|| panic!("no row of {member}: {list}"))
}

pub fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("not a number: {value}"))
}

pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// How many features of a type the design has.
pub fn count(doc: &Document<MockKernel>, is: fn(&FeatureDef) -> bool) -> usize {
    doc.features().filter(|f| is(&f.def)).count()
}

/// Runs `cmd` with `fields`: the answer, or the refusal in words. An answer
/// leaves one undo step and no failed feature.
pub fn run(doc: &mut Document<MockKernel>, cmd: &str, fields: Value) -> Result<Value, String> {
    let depth = doc.undo_depth();
    let mut fields = fields;
    fields["cmd"] = json!(cmd);
    let answer = command(doc, fields);
    match &answer {
        Ok(_) => {
            all_ok(doc);
            assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
        }
        Err(_) => assert_eq!(doc.undo_depth(), depth, "nothing stays of a refusal"),
    }
    answer
}
