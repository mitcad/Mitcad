// SPDX-License-Identifier: MIT
//! Portions of sketch curves and profiles assembled across sketches
//! (mitcad#3212, `core/model/src/features/curve_loop.rs`): Boundary
//! Surface's loop cut at the joins that close it, the portion chosen where
//! it could close more than one way, and solid and surface extrusions,
//! revolutions and loft sections of curves of several sketches.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|error| panic!("{value}: {error}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// A sketch on the XY plane with these entities; its uid.
fn sketch(doc: &mut Document<MockKernel>, entities: Value) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": entities}}),
    );
    added["uid"].as_str().unwrap().to_owned()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    let status = doc.status(uid).cloned().expect("recomputed");
    assert!(status.is_ok(), "{uid}: {status:?}");
}

/// The person's message and the agent's text of a failed feature.
fn failure(doc: &Document<MockKernel>, uid: FeatureUid) -> (String, String) {
    match doc.status(uid).cloned().expect("recomputed") {
        FeatureStatus::Failed(message) => {
            (message.message.clone(), message.agent_text().to_owned())
        }
        other => panic!("{uid} did not fail: {other:?}"),
    }
}

fn specs(doc: &Document<MockKernel>, prefix: &str) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(prefix))
        .cloned()
        .collect()
}

/// Sketch1: a line from (0, 0) to (30, 0). Sketch2: a line up from (0, 0)
/// to (0, 10) and one down from there to (20, 0), which ends inside the
/// first sketch's line (the reported arc and longer line, with lines).
fn line_and_roof(doc: &mut Document<MockKernel>) -> (String, String) {
    let long = sketch(
        doc,
        json!([
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [30, 0]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]),
    );
    let roof = sketch(
        doc,
        json!([
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [0, 10]},
            {"id": "p3", "type": "point", "at": [20, 0]},
            {"id": "c4", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c5", "type": "line", "start": "p2", "end": "p3"}]),
    );
    (long, roof)
}

/// The point `id` of a sketch where the `sketch` query has it.
fn point(doc: &Document<MockKernel>, sketch: &str, id: &str) -> [f64; 2] {
    let s = query(doc, json!({"query": "sketch", "uid": sketch}));
    let e = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
        .clone();
    [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()]
}

/// The reported case (mitcad#3212): a curve of one sketch ends inside a
/// longer curve of another. Fill a Loop fills to the join, the line's
/// tail beyond it left out, the source line as it was; a change of the
/// sketch that moves the join recomputes; one that leaves a gap reports
/// it.
#[test]
fn a_boundary_loop_fills_to_the_join_inside_a_longer_curve() {
    let mut doc = Document::new(MockKernel::default());
    let (long, roof) = line_and_roof(&mut doc);
    let uid = add(
        &mut doc,
        json!({"type": "boundary_surface", "boundary": [
            {"sketch": long, "curves": ["c3"]},
            {"sketch": roof, "curves": ["c4", "c5"]}]}),
    );
    ok(&doc, uid);
    let made = specs(&doc, "boundary_surface");
    assert_eq!(made.len(), 1, "{made:?}");
    assert!(
        made[0].contains("curves c3 g0") && made[0].contains("c4>c5"),
        "{made:?}"
    );
    // The source line keeps its far end.
    assert_eq!(point(&doc, &long, "p2"), [30.0, 0.0]);
    // The join moved along the line: the loop follows it.
    command(
        &mut doc,
        json!({"cmd": "sketch.drag", "sketch": roof, "entity": "p3", "to": [24, 0]}),
    );
    ok(&doc, uid);
    // Past the line's end: the boundary is open, and says so.
    command(
        &mut doc,
        json!({"cmd": "sketch.drag", "sketch": roof, "entity": "p3", "to": [35, 0]}),
    );
    let (message, detail) = failure(&doc, uid);
    assert!(message.contains("do not close into a loop"), "{message}");
    assert!(detail.contains("do not close into a loop"), "{detail}");
}

/// A circle of one sketch and a chord across it of another (mitcad#3212):
/// the loop closes with either arc, so it needs the portion to keep; the
/// chosen portion is saved, reopened and changed by an edit. Whole curves
/// joined at their ends (the network, guides) take no portions.
#[test]
fn a_chord_across_a_circle_keeps_the_chosen_arc() {
    let mut doc = Document::new(MockKernel::default());
    let circle = doc.add_sketch(SketchPlane::Xy).unwrap().uid.to_string();
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": circle, "center": [0, 0], "diameter": 20}),
    );
    let chord = sketch(
        &mut doc,
        json!([
            {"id": "p1", "type": "point", "at": [-8, 6]},
            {"id": "p2", "type": "point", "at": [8, 6]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]),
    );
    let circle_curve = query(&doc, json!({"query": "sketch", "uid": circle}))["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "circle")
        .expect("the circle")["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let boundary = |portion: Option<[f64; 3]>| {
        let mut first = json!({"sketch": circle, "curves": [circle_curve]});
        if let Some(at) = portion {
            first["portions"] = json!([{"curve": circle_curve, "at": at}]);
        }
        json!({"type": "boundary_surface",
               "boundary": [first, {"sketch": chord, "curves": ["c3"]}]})
    };
    let undecided = add(&mut doc, boundary(None));
    let (message, detail) = failure(&doc, undecided);
    assert!(
        message.contains("more than one way") && !message.contains(&circle),
        "{message}"
    );
    assert!(detail.contains(&circle_curve), "{detail}");
    doc.undo();
    // The arc above the chord.
    let uid = add(&mut doc, boundary(Some([0.0, 10.0, 0.0])));
    ok(&doc, uid);
    // Saved and reopened with its portion.
    let saved = doc.to_json();
    assert!(saved.contains("\"portions\""), "{saved}");
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    ok(&reopened, uid);
    assert_eq!(reopened.to_json(), saved);
    // Edited to the arc below.
    command(
        &mut reopened,
        json!({"cmd": "edit_feature", "uid": uid.to_string(),
               "def": boundary(Some([0.0, -10.0, 0.0]))}),
    );
    ok(&reopened, uid);
    // A portion of a curve the entry does not have, and one in a network.
    let refused = doc
        .add_feature(
            &def(json!({"type": "boundary_surface", "boundary": [
                {"sketch": circle, "curves": [circle_curve],
                 "portions": [{"curve": "c99", "at": [0, 0, 0]}]},
                {"sketch": chord, "curves": ["c3"]}]})),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(refused.contains("not among the curves"), "{refused}");
    let refused = doc
        .add_feature(
            &def(json!({"type": "boundary_surface",
                        "u": [{"sketch": chord, "curves": ["c3"],
                               "portions": [{"curve": "c3", "at": [0, 6, 0]}]},
                              {"sketch": circle, "curves": [circle_curve]}]})),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("network runs through whole curves"),
        "{refused}"
    );
}

/// A 20 x 10 rectangle of four lines: in one sketch, or its bottom and
/// right side in one sketch and its top and left side in another.
fn rectangle_lines(doc: &mut Document<MockKernel>) -> (String, String, String) {
    let whole = sketch(
        doc,
        json!([
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [20, 0]},
            {"id": "p3", "type": "point", "at": [20, 10]},
            {"id": "p4", "type": "point", "at": [0, 10]},
            {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
            {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
            {"id": "c8", "type": "line", "start": "p4", "end": "p1"}]),
    );
    let lower = sketch(
        doc,
        json!([
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [20, 0]},
            {"id": "p3", "type": "point", "at": [20, 10]},
            {"id": "c4", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c5", "type": "line", "start": "p2", "end": "p3"}]),
    );
    // The top runs on past the right side: its tail is left out.
    let upper = sketch(
        doc,
        json!([
            {"id": "p1", "type": "point", "at": [25, 10]},
            {"id": "p2", "type": "point", "at": [0, 10]},
            {"id": "p3", "type": "point", "at": [0, 0]},
            {"id": "c4", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c5", "type": "line", "start": "p2", "end": "p3"}]),
    );
    (whole, lower, upper)
}

fn bounds(doc: &Document<MockKernel>, body: &str) -> ([f64; 3], [f64; 3]) {
    let shape = doc.body_shape(body.parse().unwrap()).expect("the body");
    let b = shape.bounds.as_ref().expect("bounds");
    (b.min, b.max)
}

/// A closed coplanar profile assembled from two sketches (mitcad#3212)
/// extrudes as the same profile drawn in one sketch does: the same body,
/// its sides named after the curves (another sketch's `s<n>.c<k>`); a
/// surface extrusion sweeps an open chain of two sketches' curves.
#[test]
fn a_profile_of_two_sketches_extrudes_as_one_sketch_does() {
    let mut doc = Document::new(MockKernel::default());
    let (whole, lower, upper) = rectangle_lines(&mut doc);
    let region = query(&doc, json!({"query": "profiles", "sketch": whole}))[0]["region"]
        .as_str()
        .unwrap()
        .to_owned();
    let one = add(
        &mut doc,
        json!({"type": "extrude", "profiles": [{"sketch": whole, "region": region}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}),
    );
    ok(&doc, one);
    let two = add(
        &mut doc,
        json!({"type": "extrude",
               "profile_curves": [{"sketch": lower, "curves": ["c4", "c5"]},
                                  {"sketch": upper, "curves": ["c4", "c5"]}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}),
    );
    ok(&doc, two);
    let (a, b) = (format!("{one}.b0"), format!("{two}.b0"));
    assert_eq!(bounds(&doc, &a), bounds(&doc, &b));
    let shape = doc.body_shape(b.parse().unwrap()).unwrap();
    assert_eq!(shape.faces.len(), 6, "{:?}", shape.faces);
    let upper_number = &upper[1..];
    assert!(
        shape
            .faces
            .iter()
            .any(|f| f.to_string().contains(&format!("side(s{upper_number}.c4["))),
        "{:?}",
        shape.faces
    );
    // Saved and reopened, the same.
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    ok(&reopened, two);
    assert_eq!(bounds(&reopened, &b), bounds(&doc, &a));
    // Open curves cannot bound a solid's profile.
    let open = add(
        &mut doc,
        json!({"type": "extrude",
               "profile_curves": [{"sketch": lower, "curves": ["c4", "c5"]}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}),
    );
    let (message, _) = failure(&doc, open);
    assert!(message.contains("do not close"), "{message}");
    // A surface extrusion takes the open chain of the two sketches' curves.
    let sheet = add(
        &mut doc,
        json!({"type": "extrude", "surface": true,
               "profile_curves": [{"sketch": lower, "curves": ["c4"]},
                                  {"sketch": upper, "curves": ["c5"]}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}),
    );
    ok(&doc, sheet);
    let swept = specs(&doc, "extrude_sheet");
    assert!(
        swept
            .last()
            .is_some_and(|s| s.contains(&format!("s{upper_number}.c5>c4"))
                || s.contains(&format!("c4>s{upper_number}.c5"))),
        "{swept:?}"
    );
    // Mixed with profiles: refused.
    let refused = doc
        .add_feature(
            &def(
                json!({"type": "extrude", "profiles": [{"sketch": whole, "region": region}],
                        "profile_curves": [{"sketch": lower, "curves": ["c4"]}],
                        "extent": {"type": "distance", "distance": 5},
                        "operation": "new_body"}),
            ),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(refused.contains("goes alone"), "{refused}");
}

/// A revolution and a loft section of a profile of two sketches' curves
/// (mitcad#3212), as of one sketch's profile.
#[test]
fn a_profile_of_two_sketches_revolves_and_lofts() {
    let mut doc = Document::new(MockKernel::default());
    let (_, lower, upper) = rectangle_lines(&mut doc);
    let curves = json!([{"sketch": lower, "curves": ["c4", "c5"]},
                        {"sketch": upper, "curves": ["c4", "c5"]}]);
    // About the y axis, along the rectangle's left side.
    let turned = add(
        &mut doc,
        json!({"type": "revolve", "profile_curves": curves, "axis": "y",
               "extent": {"type": "full"}, "operation": "new_body"}),
    );
    ok(&doc, turned);
    let made = specs(&doc, "revolve");
    assert_eq!(made.len(), 1, "{made:?}");
    let lofted = add(
        &mut doc,
        json!({"type": "loft", "sections": [
            {"type": "profile_curves", "entries": curves},
            {"type": "point", "point": {"point": [10, 5, 20]}}],
            "operation": "new_body"}),
    );
    ok(&doc, lofted);
}
