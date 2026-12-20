// SPDX-License-Identifier: MIT
//! The copies of a partial cosmetic taper pipe thread (mitcad#5546), with
//! the mock kernel: an Rc 3/4 20 long in a hole 22 across and 22 deep,
//! as reported (mitcad#5137), mirrored and patterned. Even a cosmetic
//! tapering thread cuts its cone out of the wall along its part, on the
//! original and on each copy alike, and what is left of the wall lies past
//! the cone. The `threads` query lists each copy with the original's span
//! on its cone, carried over to the copy: its `start` and `end` the image
//! of the original's, its `taper_from_end` the original's.
//!
//! The mock leaves the copies' faces whole; as the OCCT facade, each test
//! gives what is left of the original's wall at the marker (`face_spans`)
//! and of the copy's (`face_cylinders`, the image of the original's, its
//! axis the image of the original's axis).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const WALL: &str = "F3:hole0.wall";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    let uid = doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(doc.status(uid).cloned(), Some(FeatureStatus::Ok), "{uid}");
    uid
}

/// A hole's tapped thread: Rc 3/4, tapering, cosmetic, 20 long from the
/// hole's start.
fn rc() -> Value {
    json!({"standard": "iso_taper", "designation": "Rc 3/4", "taper": true, "length": 20})
}

/// A 100 x 40 x 22 block (Sketch1 F1, Extrude1 F2: F2.b0) with Hole1
/// (F3) 22 across at its middle (x 50, y 20) on its top, `thread` its
/// tapped thread (none: plain). The mock's wall runs about the block's
/// middle from z 0 to 22 along +z.
fn holed(thread: Option<Value>) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc
        .add_sketch(mitcad_model::features::SketchPlane::Xy)
        .unwrap()
        .uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(100.0), &num(40.0))
        .unwrap()
        .region;
    let block = doc
        .add_feature(&extrude(sketch, &[&region], 22.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    assert_eq!(block, FeatureUid(2));
    let mut hole = json!({"type": "hole", "diameter": 22,
        "extent": {"type": "distance", "depth": 22},
        "placement": {"type": "face", "body": "F2.b0", "face": TOP, "points": [[50, 20, 22]]}});
    if let Some(thread) = thread {
        hole["thread"] = thread;
    }
    assert_eq!(add(&mut doc, hole), FeatureUid(3));
    doc
}

/// What is left of the original wall on F2.b0 at the marker, from z `lo`
/// to `hi` (the mock's own after the thread, again after a later feature
/// changed the body).
fn left_of_original(doc: &Document<MockKernel>, lo: f64, hi: f64) {
    let body: BodyUid = "F2.b0".parse().unwrap();
    let history = doc.body_shape(body).unwrap().history.clone();
    doc.kernel()
        .face_spans
        .borrow_mut()
        .insert((history, WALL.to_owned()), (lo, hi));
}

/// What is left of the copy `face` at the marker: 2 long from `origin`
/// along `direction`.
fn left_of_copy(doc: &Document<MockKernel>, face: &str, origin: [f64; 3], direction: [f64; 3]) {
    doc.kernel().face_cylinders.borrow_mut().insert(
        face.to_owned(),
        Cylinder {
            axis: Axis { origin, direction },
            radius: 11.0,
            length: 2.0,
            internal: true,
        },
    );
}

/// The thread on `face` the `threads` query lists: its start, its end and
/// whether it starts at its end.
fn span_on(doc: &Document<MockKernel>, face: &str) -> ([f64; 3], [f64; 3], bool) {
    let threads = query(doc, json!({"query": "threads"}));
    let thread = threads
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["face"] == face)
        .unwrap_or_else(|| panic!("no thread on {face}: {threads}"));
    assert_eq!(thread["designation"], "Rc 3/4", "{thread}");
    assert_eq!(thread["taper"], 0.0625, "{thread}");
    assert_eq!(thread["modeled"], false, "{thread}");
    let point =
        |key: &str| -> [f64; 3] { std::array::from_fn(|i| thread[key][i].as_f64().unwrap()) };
    (
        point("start"),
        point("end"),
        thread["taper_from_end"].as_bool().unwrap(),
    )
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

fn assert_span(
    doc: &Document<MockKernel>,
    face: &str,
    (start, end, from_end): ([f64; 3], [f64; 3], bool),
) {
    let (s, e, f) = span_on(doc, face);
    assert!(
        near(s, start) && near(e, end) && f == from_end,
        "{face}: {s:?} to {e:?} from its end {f}, not {start:?} to {end:?} from its end {from_end}"
    );
}

/// Thread1 (F4) on Hole1's wall: Rc 3/4 20 long from its low end (z 0),
/// as reported (Thread Location Low End). Its cone takes the wall from z 0
/// to 20; what is left lies from z 20 to 22.
fn threaded() -> Document<MockKernel> {
    let mut doc = holed(None);
    let thread = add(
        &mut doc,
        json!({"type": "thread", "faces": [{"body": "F2.b0", "face": WALL}],
               "thread": {"standard": "iso_taper", "designation": "Rc 3/4"},
               "taper": true, "length": 20, "location": "low_end"}),
    );
    assert_eq!(thread, FeatureUid(4));
    doc
}

#[test]
fn a_mirrored_partial_cosmetic_taper_threads_copy_spans_its_cone() {
    let mut doc = threaded();
    let original = ([50.0, 20.0, 0.0], [50.0, 20.0, 20.0], false);
    assert_span(&doc, WALL, original);

    // Mirrored with its hole across the plane x = 65: the copy at x 80,
    // what is left of its wall from z 20 to 22 there.
    let copy = "F5:inst1(F3:hole0.wall)";
    add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "features", "features": ["F3", "F4"]},
               "plane": {"origin": [65, 0, 0], "normal": [1, 0, 0]}}),
    );
    left_of_original(&doc, 20.0, 22.0);
    left_of_copy(&doc, copy, [80.0, 20.0, 20.0], [0.0, 0.0, 1.0]);
    assert_span(&doc, WALL, original);
    // Its span is the cone's, from z 0 to 20 (before: what is left of the
    // wall, from z 20 to 22), starting where the original starts.
    assert_span(&doc, copy, ([80.0, 20.0, 0.0], [80.0, 20.0, 20.0], false));
}

#[test]
fn a_patterned_partial_cosmetic_taper_threads_copy_spans_its_cone() {
    let mut doc = threaded();
    let copy = "F5:inst1(F3:hole0.wall)";
    add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "features", "features": ["F3", "F4"]},
               "direction1": {"axis": "x", "quantity": 2, "distance": 30},
               "distance_type": "spacing"}),
    );
    left_of_original(&doc, 20.0, 22.0);
    left_of_copy(&doc, copy, [80.0, 20.0, 20.0], [0.0, 0.0, 1.0]);
    assert_span(&doc, WALL, ([50.0, 20.0, 0.0], [50.0, 20.0, 20.0], false));
    assert_span(&doc, copy, ([80.0, 20.0, 0.0], [80.0, 20.0, 20.0], false));
}

#[test]
fn a_body_mirrored_upside_down_keeps_the_span_where_its_cone_is() {
    // The body mirrored across the plane z = -5: a body of its own, its
    // wall's axis turned (z' = -10 - z), what is left of its wall from z
    // -30 down to -32. The copy's span is the image of the original's:
    // from z -10 (the image of z 0, where it starts) to -30.
    let mut doc = threaded();
    let mirror = add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "bodies", "bodies": ["F2.b0"]},
               "plane": {"origin": [0, 0, -5], "normal": [0, 0, 1]}}),
    );
    let copy = format!("{mirror}:inst1(F3:hole0.wall)");
    left_of_original(&doc, 20.0, 22.0);
    left_of_copy(&doc, &copy, [50.0, 20.0, -30.0], [0.0, 0.0, -1.0]);
    assert_span(&doc, WALL, ([50.0, 20.0, 0.0], [50.0, 20.0, 20.0], false));
    assert_span(
        &doc,
        &copy,
        ([50.0, 20.0, -10.0], [50.0, 20.0, -30.0], false),
    );
}

#[test]
fn a_mirrored_tapped_taper_holes_copy_spans_its_cone_from_its_start() {
    // Tapped: 20 long from the hole's start, the high end of the mock
    // wall's axis (z 22), where the taper starts: the cone from z 2 to 22,
    // what is left of the wall from z 0 to 2.
    let mut doc = holed(Some(rc()));
    let original = ([50.0, 20.0, 2.0], [50.0, 20.0, 22.0], true);
    assert_span(&doc, WALL, original);
    // A tapering hole has no tool body to repeat (its cone is cut with
    // it, mitcad#733): its body is mirrored across x = 65, the copy's wall
    // about x 80, its axis along +z as the original's.
    let copy = "F4:inst1(F3:hole0.wall)";
    add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "bodies", "bodies": ["F2.b0"]},
               "plane": {"origin": [65, 0, 0], "normal": [1, 0, 0]}}),
    );
    left_of_original(&doc, 0.0, 2.0);
    left_of_copy(&doc, copy, [80.0, 20.0, 0.0], [0.0, 0.0, 1.0]);
    assert_span(&doc, WALL, original);
    assert_span(&doc, copy, ([80.0, 20.0, 2.0], [80.0, 20.0, 22.0], true));
}
