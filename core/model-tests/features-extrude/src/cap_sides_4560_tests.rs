// SPDX-License-Identifier: MIT
//! The later features keep their faces when an Extrude or a Revolve is
//! edited between one side and two (mitcad#4560, cloud report #1790).
//!
//! With one side `start(<region>)` is the cap on the sketch plane and
//! `end(<region>)` the far cap; with two sides `start(<region>)` is the
//! far cap of side one and `end(<region>)` that of side two. The edit
//! swaps the two names in what refers to the caps (a fillet's edge, a
//! sketch's face, a face extrusion's profile, and a name inside another
//! name), so each keeps its place, and swaps them back on the way back. A
//! change that keeps the number of sides leaves the names alone. The mock
//! kernel names the caps by these names only, so the tests read the names
//! the features keep and that every feature still computes, without a
//! warning.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{Block, block, def, num, top_edge};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::FaceName;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

/// Feature `uid`'s definition as the design file writes it.
fn written(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let feature = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.to_string())
        .expect("the feature")
        .clone();
    feature.to_string()
}

/// Every feature computes without a warning.
fn all_ok(doc: &Document<MockKernel>) {
    for entry in doc.features() {
        assert_eq!(
            doc.status(entry.uid).cloned(),
            Some(FeatureStatus::Ok),
            "{}",
            entry.name
        );
    }
}

/// The block's Extrude1 with `extent`.
fn block_extrude(b: &Block, extent: Value) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": b.sketch, "region": b.region}],
           "extent": extent, "operation": "new_body"})
}

fn distance(d: f64) -> Value {
    json!({"type": "distance", "distance": d})
}

fn two_sides(d1: f64, d2: f64) -> Value {
    json!({"type": "two_sides", "signed": true,
           "side1": {"type": "distance", "distance": d1},
           "side2": {"type": "distance", "distance": d2}})
}

/// A new body extruded from `face` of `body`.
fn face_extrusion(body: BodyUid, face: &str, d: f64) -> Value {
    json!({"type": "extrude", "profile_face": {"body": body, "face": face},
           "extent": distance(d), "operation": "new_body"})
}

/// A sketch on `face` of `body` with a small rectangle.
fn sketch_on(doc: &mut Document<MockKernel>, body: BodyUid, face: &str) -> FeatureUid {
    let sketch = doc
        .add_sketch(SketchPlane::Face {
            face: Box::new(face.parse::<FaceName>().unwrap()),
            body: Some(body),
            placed: None,
        })
        .unwrap()
        .uid;
    doc.add_rectangle(sketch, [5.0, 5.0], &num(4.0), &num(4.0))
        .unwrap();
    sketch
}

/// The block (Extrude1 one side, 20 mm) with a fillet of an edge of its
/// far cap (F3), a sketch on that cap (F4), a body extruded from it (F5)
/// and a sketch on that body's far cap (F6), whose name holds the block's
/// cap.
struct Capped {
    b: Block,
    fillet: FeatureUid,
    sketch: FeatureUid,
    lift: FeatureUid,
    on_lift: FeatureUid,
}

fn capped() -> Capped {
    let mut b = block();
    let top = format!("F2:end({})", b.region);
    let edge = top_edge(b.extrude, 1, &b.region, 0);
    let fillet = b.fillet(&[&edge], 2.0);
    let body = b.body;
    let sketch = sketch_on(&mut b.doc, body, &top);
    let lift = add(&mut b.doc, face_extrusion(body, &top, 5.0));
    let lift_top = format!("{lift}:end({top})");
    let on_lift = sketch_on(&mut b.doc, BodyUid::new(lift, 0), &lift_top);
    all_ok(&b.doc);
    Capped {
        b,
        fillet,
        sketch,
        lift,
        on_lift,
    }
}

/// That every later feature names the block's cap `cap` (`start` or
/// `end`), and not the other one.
fn on_cap(c: &Capped, cap: &str) {
    let other = if cap == "start" { "end" } else { "start" };
    let (own, not) = (
        format!("F2:{cap}({})", c.b.region),
        format!("F2:{other}({})", c.b.region),
    );
    for uid in [c.fillet, c.sketch, c.lift, c.on_lift] {
        let text = written(&c.b.doc, uid);
        assert!(text.contains(&own), "{uid} names {own}: {text}");
        assert!(!text.contains(&not), "{uid} names {not}: {text}");
    }
    // The name inside the other body's cap.
    let text = written(&c.b.doc, c.on_lift);
    assert!(
        text.contains(&format!("{}:end({own})", c.lift)),
        "{}: {text}",
        c.on_lift
    );
}

#[test]
fn one_side_to_two_sides_and_back_keeps_each_reference_on_its_face() {
    let mut c = capped();
    on_cap(&c, "end");
    let extrude = c.b.extrude;
    // Two Sides: the far cap of side one is `start` now.
    let edit = block_extrude(&c.b, two_sides(20.0, 15.0));
    c.b.doc.edit_feature(extrude, &def(edit)).unwrap();
    on_cap(&c, "start");
    all_ok(&c.b.doc);
    // The edit and the swap are one undo step.
    c.b.doc.undo();
    on_cap(&c, "end");
    all_ok(&c.b.doc);
    c.b.doc.redo();
    on_cap(&c, "start");
    // Back to One Side: `end` again.
    let edit = block_extrude(&c.b, distance(20.0));
    c.b.doc.edit_feature(extrude, &def(edit)).unwrap();
    on_cap(&c, "end");
    all_ok(&c.b.doc);
}

#[test]
fn symmetric_counts_as_two_sides_and_other_changes_keep_the_names() {
    let mut c = capped();
    let extrude = c.b.extrude;
    // Another distance, one side still: the names stay.
    let edit = block_extrude(&c.b, distance(25.0));
    c.b.doc.edit_feature(extrude, &def(edit)).unwrap();
    on_cap(&c, "end");
    // Symmetric is two sides.
    let edit = block_extrude(&c.b, json!({"type": "symmetric", "distance": 10}));
    c.b.doc.edit_feature(extrude, &def(edit)).unwrap();
    on_cap(&c, "start");
    all_ok(&c.b.doc);
    // Symmetric to Two Sides keeps two sides: the names stay.
    let edit = block_extrude(&c.b, two_sides(10.0, 10.0));
    c.b.doc.edit_feature(extrude, &def(edit)).unwrap();
    on_cap(&c, "start");
    all_ok(&c.b.doc);
    // Up to an object is one side, or two with `both_sides` (mitcad#6958).
    for (both_sides, cap) in [(false, "end"), (true, "start")] {
        let edit = block_extrude(
            &c.b,
            json!({"type": "to_object", "both_sides": both_sides,
                   "object": {"type": "plane", "plane": {"origin": [0, 0, 20], "normal": [0, 0, 1]}}}),
        );
        c.b.doc.edit_feature(extrude, &def(edit)).unwrap();
        on_cap(&c, cap);
        all_ok(&c.b.doc);
    }
}

#[test]
fn a_face_extrusion_switched_to_two_sides_keeps_the_references_to_its_caps() {
    let mut c = capped();
    let (lift, lift_body) = (c.lift, BodyUid::new(c.lift, 0));
    let top = format!("F2:end({})", c.b.region);
    let lift_top = format!("{lift}:end({top})");
    let lift_start = format!("{lift}:start({top})");
    // The face extrusion with two sides: the sketch on its far cap follows
    // to `start`, its key (the block's cap) stays.
    let mut edit = face_extrusion(c.b.body, &top, 5.0);
    edit["extent"] = two_sides(5.0, 3.0);
    c.b.doc.edit_feature(lift, &def(edit)).unwrap();
    let text = written(&c.b.doc, c.on_lift);
    assert!(text.contains(&lift_start), "{text}");
    assert!(!text.contains(&lift_top), "{text}");
    assert_eq!(
        c.b.doc
            .body_shape(lift_body)
            .map(|s| s.faces.iter().any(|f| f.to_string() == lift_start)),
        Some(true)
    );
    all_ok(&c.b.doc);
    // And back.
    let edit = face_extrusion(c.b.body, &top, 5.0);
    c.b.doc.edit_feature(lift, &def(edit)).unwrap();
    let text = written(&c.b.doc, c.on_lift);
    assert!(text.contains(&lift_top), "{text}");
    all_ok(&c.b.doc);
}

#[test]
fn a_revolve_given_a_second_angle_keeps_the_references_to_its_caps() {
    let mut b = block();
    let revolve = |extent: Value| {
        json!({"type": "revolve", "profiles": [{"sketch": "F1", "region": b.region}],
               "axis": "y", "extent": extent, "operation": "new_body"})
    };
    let turn = add(&mut b.doc, revolve(json!({"type": "angle", "angle": 1.0})));
    let body = BodyUid::new(turn, 0);
    let (end, start) = (
        format!("{turn}:end({})", b.region),
        format!("{turn}:start({})", b.region),
    );
    // (The mock's revolution has no bounds, so a sketch on its cap finds no
    // plane there: the face extrusion is the reference followed here.)
    let lift = add(&mut b.doc, face_extrusion(body, &end, 5.0));
    all_ok(&b.doc);
    let names = |doc: &Document<MockKernel>, cap: &str, other: &str| {
        let text = written(doc, lift);
        assert!(text.contains(cap) && !text.contains(other), "{text}");
    };
    // A second angle: the far cap of side one is `start`.
    let edit = revolve(json!({"type": "two_sides", "angle1": 1.0, "angle2": 0.5}));
    b.doc.edit_feature(turn, &def(edit)).unwrap();
    names(&b.doc, &start, &end);
    all_ok(&b.doc);
    // A second angle of nothing is one side: back to `end`.
    let edit = revolve(json!({"type": "two_sides", "angle1": 1.0, "angle2": 0}));
    b.doc.edit_feature(turn, &def(edit)).unwrap();
    names(&b.doc, &end, &start);
    all_ok(&b.doc);
    // Symmetric, then one angle again.
    let edit = revolve(json!({"type": "symmetric", "angle": 0.5}));
    b.doc.edit_feature(turn, &def(edit)).unwrap();
    names(&b.doc, &start, &end);
    let edit = revolve(json!({"type": "angle", "angle": 1.0}));
    b.doc.edit_feature(turn, &def(edit)).unwrap();
    names(&b.doc, &end, &start);
    all_ok(&b.doc);
}

/// The looks of the block's faces: the appearance by the face's name.
fn looks(b: &Block) -> Vec<(String, String)> {
    b.doc
        .body_attributes(b.body)
        .face_appearances
        .into_iter()
        .collect()
}

/// A cap whose colour follows a parameter keeps following it, and the
/// other cap stays without one (mitcad#6473).
#[test]
fn a_cap_whose_colour_follows_a_parameter_keeps_it_through_two_sides() {
    let mut b = block();
    let (start, end) = (
        format!("F2:start({})", b.region),
        format!("F2:end({})", b.region),
    );
    let run = |b: &mut Block, command: Value| {
        b.doc
            .command(&command.to_string())
            .unwrap_or_else(|e| panic!("{command}: {e}"));
    };
    run(
        &mut b,
        json!({"cmd": "add_parameter", "name": "Color", "expression": "'paint_red'"}),
    );
    run(
        &mut b,
        json!({"cmd": "set_face_appearance", "uid": "F2.b0", "faces": [end],
               "expression": "Color"}),
    );
    assert_eq!(looks(&b), [(end.clone(), "paint_red".to_owned())]);

    // Two sides: the far cap is `start` now, the only coloured one.
    let edit = block_extrude(&b, two_sides(20.0, 15.0));
    b.doc.edit_feature(b.extrude, &def(edit)).unwrap();
    assert_eq!(looks(&b), [(start.clone(), "paint_red".to_owned())]);
    let set_blue = json!({"cmd": "set_parameter", "name": "Color", "expression": "'paint_blue'"});
    run(&mut b, set_blue);
    assert_eq!(looks(&b), [(start, "paint_blue".to_owned())]);

    // One side again: back on `end`, still following.
    let edit = block_extrude(&b, distance(20.0));
    b.doc.edit_feature(b.extrude, &def(edit)).unwrap();
    assert_eq!(looks(&b), [(end.clone(), "paint_blue".to_owned())]);
    let set_red = json!({"cmd": "set_parameter", "name": "Color", "expression": "'paint_red'"});
    run(&mut b, set_red);
    assert_eq!(looks(&b), [(end, "paint_red".to_owned())]);
}
