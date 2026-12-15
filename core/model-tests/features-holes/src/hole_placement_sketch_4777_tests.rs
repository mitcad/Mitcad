// SPDX-License-Identifier: MIT
//! Holes on every point of their sketch and the placement sketch Hole makes
//! of points clicked on one face (mitcad#4777, GitHub mitcad/Mitcad#1639),
//! with the mock kernel, on the 60 × 40 × 20 block (its top face at z =
//! 20, the profile sketch F1's lines c1 along y = 0 and c4 along x = 0):
//!
//! - `sketch_points` with `all` takes the sketch's points that no curve
//!   uses, construction points and an axis's end left out; a point added to
//!   the sketch adds a hole, one removed takes its hole away, a dimension
//!   changed moves its hole; listed points beside `all` and `all` alone in
//!   a design saved before are refused or left as they were;
//! - `add_feature` with `placement_sketch` adds the sketch on the face (its
//!   points at the places, each with its two distances as dimensions to the
//!   lines projected into it) and the hole on every point of it in one undo
//!   step, the reply naming the sketch; a dimension changed there moves
//!   the hole; Undo takes both back; a place on another face, and the field
//!   with another feature, are refused with nothing added.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::features::hole::placement_points;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FaceName, FeatureDef, FeatureStatus, FeatureUid};
use mitcad_model_api::DocumentApi;

const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const FRONT: &str = "F2:side(c1[c4,c2])";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

/// The last hole the kernel was asked for.
fn hole_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|spec| spec.starts_with("hole "))
        .cloned()
        .unwrap_or_default()
}

/// How many holes the last hole spec has on the block's top.
fn holes_on_top(doc: &Document<MockKernel>) -> usize {
    hole_spec(doc).matches(", 20.0], [").count()
}

/// The positions as the hole spec writes them: `([x, y, 20.0],`.
fn at(x: f64, y: f64) -> String {
    format!("([{x:?}, {y:?}, 20.0],")
}

/// A sketch's definition as the document stores it.
fn sketch_def(doc: &Document<MockKernel>, uid: FeatureUid) -> mitcad_model::features::SketchDef {
    match &doc.feature(uid).unwrap().def {
        FeatureDef::Sketch(sketch) => sketch.clone(),
        _ => panic!("{uid} is no sketch"),
    }
}

/// A through hole of 5 mm with `placement`.
fn hole(placement: Value) -> Value {
    json!({"type": "hole", "placement": placement, "diameter": 5,
           "extent": {"type": "through_all"}})
}

#[test]
fn a_hole_on_every_point_of_its_sketch_follows_the_sketch() {
    let mut b = block();
    let top = FaceName::end(b.extrude, b.region.clone());
    let sketch = b
        .doc
        .add_sketch(SketchPlane::on_face(top, Some(b.body)))
        .unwrap()
        .uid;
    let point = |doc: &mut Document<MockKernel>, xy: [f64; 2]| -> String {
        let reply = command(
            doc,
            json!({"cmd": "sketch.add_point", "sketch": sketch, "at": xy}),
        );
        reply["entities"][0].as_str().unwrap().to_owned()
    };
    let first = point(&mut b.doc, [10.0, 10.0]);
    point(&mut b.doc, [50.0, 10.0]);
    let third = point(&mut b.doc, [50.0, 30.0]);
    // F1's line c1 (y = 0) projected, linked, to measure from: it stays
    // where it is when a dimension moves a point (a free line of the sketch
    // would move and turn too), and its ends place no holes.
    let projected = command(
        &mut b.doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "linked": true,
               "source": {"sketch": "F1", "curve": "c1"}}),
    );
    let line = ["entities", "reused"]
        .iter()
        .filter_map(|key| projected[*key].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .find(|name| name.starts_with('c'))
        .unwrap_or_else(|| panic!("no projected line: {projected}"))
        .to_owned();
    assert_eq!(placement_points(&sketch_def(&b.doc, sketch)).len(), 3);

    let uid = b
        .doc
        .add_feature(
            &def(hole(
                json!({"type": "sketch_points", "sketch": sketch, "all": true}),
            )),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    let spec = hole_spec(&b.doc);
    for (x, y) in [(10.0, 10.0), (50.0, 10.0), (50.0, 30.0)] {
        assert!(spec.contains(&at(x, y)), "{spec}");
    }
    assert!(
        !spec.contains(&at(0.0, 0.0)),
        "a line's end placed a hole: {spec}"
    );
    assert_eq!(holes_on_top(&b.doc), 3, "{spec}");
    // Saved with `all` and no points of its own.
    let saved = query(&b.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    assert_eq!(
        saved["placement"],
        json!({"type": "sketch_points", "sketch": sketch.to_string(), "all": true})
    );

    // A point added adds a hole.
    point(&mut b.doc, [30.0, 20.0]);
    assert_eq!(holes_on_top(&b.doc), 4, "{}", hole_spec(&b.doc));
    assert!(hole_spec(&b.doc).contains(&at(30.0, 20.0)));

    // A point removed takes its hole away.
    command(
        &mut b.doc,
        json!({"cmd": "sketch.remove", "sketch": sketch, "items": [third]}),
    );
    assert_eq!(holes_on_top(&b.doc), 3, "{}", hole_spec(&b.doc));
    assert!(!hole_spec(&b.doc).contains(&at(50.0, 30.0)));

    // A dimension changed moves its hole.
    let added = command(
        &mut b.doc,
        json!({"cmd": "sketch.add_dimension", "sketch": sketch,
               "dimension": {"type": "point_line_distance", "point": first, "line": line},
               "value": 10}),
    );
    let dimension = added["dimensions"][0].as_str().unwrap().to_owned();
    command(
        &mut b.doc,
        json!({"cmd": "sketch.set_dimension", "sketch": sketch, "dimension": dimension,
               "value": 15}),
    );
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    let spec = hole_spec(&b.doc);
    assert!(hole_near(&spec, 10.0, 15.0), "{spec}");
    assert_eq!(holes_on_top(&b.doc), 3, "{spec}");
}

/// Whether the hole spec has a hole on the top within 1 µm of (`x`, `y`),
/// as the solver places a dimensioned point to its tolerance.
fn hole_near(spec: &str, x: f64, y: f64) -> bool {
    spec.split("([").skip(1).any(|rest| {
        let mut numbers = rest
            .split(']')
            .next()
            .unwrap_or_default()
            .split(',')
            .map(|number| number.trim().parse::<f64>());
        match (numbers.next(), numbers.next(), numbers.next()) {
            (Some(Ok(at_x)), Some(Ok(at_y)), Some(Ok(at_z))) => {
                (at_x - x).abs() < 1e-3 && (at_y - y).abs() < 1e-3 && (at_z - 20.0).abs() < 1e-9
            }
            _ => false,
        }
    })
}

#[test]
fn a_hole_on_every_point_lists_none_of_its_own() {
    let mut b = block();
    let top = FaceName::end(b.extrude, b.region.clone());
    let sketch = b
        .doc
        .add_sketch(SketchPlane::on_face(top, Some(b.body)))
        .unwrap()
        .uid;
    command(
        &mut b.doc,
        json!({"cmd": "sketch.add_point", "sketch": sketch, "at": [10, 10]}),
    );
    let refused = b
        .doc
        .add_feature(
            &def(hole(
                json!({"type": "sketch_points", "sketch": sketch, "points": [[5, 5]], "all": true}),
            )),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(refused.contains("lists no points of its own"), "{refused}");
    // A sketch without such points: the hole fails, saying why.
    let empty = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let uid = b
        .doc
        .add_feature(
            &def(hole(
                json!({"type": "sketch_points", "sketch": empty, "all": true}),
            )),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(
        b.doc.status(uid),
        Some(&FeatureStatus::failed(
            "the hole's sketch has no points for the holes"
        ))
    );
}

/// A place on the block's top at `offset1` from F1's line c1 (y = 0) and
/// `offset2` from its line c4 (x = 0).
fn place(offset1: Value, offset2: Value) -> Value {
    json!({"face": {"body": "F2.b0", "face": TOP},
           "edge1": {"sketch": "F1", "curve": "c1"}, "offset1": offset1,
           "edge2": {"sketch": "F1", "curve": "c4"}, "offset2": offset2})
}

#[test]
fn a_placement_sketch_and_its_hole_are_one_undo_step() {
    let mut b = block();
    let features = b.doc.features().count();
    let depth = b.doc.undo_depth();
    // The holes at the clicked points, as the preview shows them; OK
    // replaces the placement with the sketch's.
    let reply = command(
        &mut b.doc,
        json!({"cmd": "add_feature",
               "def": hole(json!({"type": "face", "body": "F2.b0", "face": TOP,
                                  "points": [[12, 10, 20], [40, 25, 20]]})),
               "placement_sketch": [place(json!(10), json!(12)), place(json!("25 mm"), json!(40))]}),
    );
    let uid: FeatureUid = reply["uid"].as_str().unwrap().parse().unwrap();
    let sketch: FeatureUid = reply["sketch"].as_str().unwrap().parse().unwrap();
    assert_eq!(b.doc.features().count(), features + 2);
    assert_eq!(b.doc.undo_depth(), depth + 1, "one undo step");
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(b.doc.status(sketch), Some(&FeatureStatus::Ok));
    let saved = query(&b.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    assert_eq!(
        saved["placement"],
        json!({"type": "sketch_points", "sketch": sketch.to_string(), "all": true})
    );
    let spec = hole_spec(&b.doc);
    assert!(spec.contains(&at(12.0, 10.0)), "{spec}");
    assert!(spec.contains(&at(40.0, 25.0)), "{spec}");
    assert_eq!(holes_on_top(&b.doc), 2, "{spec}");

    // The sketch: on the top face, two points, each with two driving
    // distances to the two lines projected into it.
    let stored = sketch_def(&b.doc, sketch);
    assert_eq!(placement_points(&stored).len(), 2);
    let dimensions = query(&b.doc, json!({"query": "feature", "uid": sketch}))["def"]["dimensions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let distances: Vec<&Value> = dimensions
        .iter()
        .filter(|d| d["type"] == "point_line_distance" && d.get("driven").is_none())
        .collect();
    assert_eq!(distances.len(), 4, "{dimensions:?}");
    assert_eq!(stored.projections.len(), 2, "each line projected once");

    // A distance changed moves its hole: the first hole's from c1, 10 mm.
    let ten = distances
        .iter()
        .find(|d| {
            let value = &d["value"];
            value.as_f64().or_else(|| {
                let id = b.doc.parameters().find(value.as_str()?)?;
                b.doc.parameters().value(id)
            }) == Some(10.0)
        })
        .map(|d| d["id"].as_str().unwrap().to_owned())
        .expect("the first hole's 10 mm");
    command(
        &mut b.doc,
        json!({"cmd": "sketch.set_dimension", "sketch": sketch, "dimension": ten, "value": 20}),
    );
    assert!(
        hole_spec(&b.doc).contains(&at(12.0, 20.0)),
        "{}",
        hole_spec(&b.doc)
    );
    b.doc.undo();

    // Undo takes back the sketch and the hole together.
    b.doc.undo();
    assert_eq!(b.doc.features().count(), features);
    assert_eq!(b.doc.undo_depth(), depth);
}

#[test]
fn a_placement_sketch_is_refused_off_one_face_or_without_a_hole() {
    let mut b = block();
    let features = b.doc.features().count();
    let depth = b.doc.undo_depth();
    let mut other = place(json!(10), json!(12));
    other["face"] = json!({"body": "F2.b0", "face": FRONT});
    let refused = b
        .doc
        .command(
            &json!({"cmd": "add_feature",
                    "def": hole(json!({"type": "face", "body": "F2.b0", "face": TOP,
                                       "points": [[12, 10, 20]]})),
                    "placement_sketch": [place(json!(10), json!(12)), other]})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(refused.contains("placed on one face"), "{refused}");
    let refused = b
        .doc
        .command(
            &json!({"cmd": "add_feature",
                    "def": {"type": "sketch", "plane": "xy"},
                    "placement_sketch": [place(json!(10), json!(12))]})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(refused.contains("a hole's"), "{refused}");
    assert_eq!(b.doc.features().count(), features);
    assert_eq!(b.doc.undo_depth(), depth);
}
