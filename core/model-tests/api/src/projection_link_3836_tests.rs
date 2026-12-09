// SPDX-License-Identifier: MIT
//! Projection Link of projected geometry (mitcad#3836, GitHub
//! mitcad/Mitcad#1337) with the mock kernel: a later sketch projects the
//! bottom line of a 60 × 40 rectangle. Projected with Projection Link off
//! and `keep_source`, it stays where it is when the rectangle widens, its
//! source remembered; Projection Link on makes it follow (its ids and the
//! line drawn from its end stay), off again keeps it, both through a save
//! and reopen, each one undo step. A projection made unlinked without
//! `keep_source` (the model API's default, older designs) and one whose
//! source line was deleted are refused in words, the geometry intact.
//! Project reports the sketch's entities a projection used instead of new
//! ones (`reused`), which the application's per-pick Project keeps.

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{EntityUid, FeatureUid};
use mitcad_model::sketch::Ref;
use mitcad_model::sketch::edit::PointInput;
use mitcad_model::sketch::geometry::Curve2;
use mitcad_model::test_support::num;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-6;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The line `curve` of `sketch` as it last solved: its two ends.
fn line(doc: &Document<MockKernel>, sketch: FeatureUid, curve: EntityUid) -> [[f64; 2]; 2] {
    match doc.sketch_output(sketch).unwrap().solved.curves.get(&curve) {
        Some(Curve2::Line { a, b }) => [*a, *b],
        other => panic!("c{} is no line: {other:?}", curve.0),
    }
}

/// Whether a line spans x = 0 to x = `x` on y = 0, either way.
fn spans(ends: [[f64; 2]; 2], x: f64) -> bool {
    let at = |p: [f64; 2], to: f64| (p[0] - to).abs() <= TOL && p[1].abs() <= TOL;
    (at(ends[0], 0.0) && at(ends[1], x)) || (at(ends[0], x) && at(ends[1], 0.0))
}

/// The id of the one curve among the names an answer lists (`c<n>`).
fn curve_of(names: &Value) -> EntityUid {
    let curves: Vec<EntityUid> = names
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n.as_str()?.strip_prefix('c')?.parse().ok())
        .map(EntityUid)
        .collect();
    assert_eq!(curves.len(), 1, "{names}");
    curves[0]
}

/// The projections of `sketch`: (linked, with Projection Link off).
fn records(doc: &Document<MockKernel>, sketch: FeatureUid) -> (usize, usize) {
    match &doc.feature(sketch).unwrap().def {
        FeatureDef::Sketch(def) => (def.projections.len(), def.unlinked_projections.len()),
        _ => panic!("{sketch} is no sketch"),
    }
}

/// A rectangle sketch (60 × 40 at the origin, its width `d1`) and the id
/// of its bottom line.
fn rectangle(doc: &mut Document<MockKernel>) -> (FeatureUid, EntityUid) {
    let source = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let made = doc
        .add_rectangle(source, [0.0, 0.0], &num(60.0), &num(40.0))
        .unwrap();
    let bottom = *made
        .curves
        .iter()
        .find(|c| spans(line(doc, source, **c), 60.0))
        .expect("the bottom line");
    (source, bottom)
}

#[test]
fn projection_link_turns_off_and_on_with_the_source_remembered() {
    let mut doc = Document::new(MockKernel::default());
    let (source, bottom) = rectangle(&mut doc);
    let later = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let projected = command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": later.to_string(),
               "source": {"sketch": source.to_string(), "curve": Ref::Curve(bottom).to_string()},
               "linked": false, "keep_source": true}),
    );
    let made = curve_of(&projected["entities"]);
    assert_eq!(records(&doc, later), (0, 1));
    // The sketch query lists the remembered source.
    let answer = query(&doc, json!({"query": "sketch", "uid": later.to_string()}));
    assert_eq!(
        answer["unlinked_projections"].as_array().map(Vec::len),
        Some(1),
        "{answer}"
    );
    // A line of the later sketch's own from the projected line's end.
    let end = match doc.sketch_output(later).unwrap().solved.curves.get(&made) {
        Some(Curve2::Line { a, .. }) => *a,
        other => panic!("{other:?}"),
    };
    let own = doc
        .edit_sketch(later, "Add Line", |e| {
            let at = e
                .def
                .entities
                .iter()
                .find(|x| {
                    x.is_point()
                        && matches!(x.kind, mitcad_model::sketch::EntityKind::Point { at }
                            if (at[0] - end[0]).abs() <= TOL && (at[1] - end[1]).abs() <= TOL)
                })
                .map(|x| x.id)
                .expect("the projected end");
            e.add_line(
                PointInput::Existing(at),
                PointInput::At([end[0], 20.0]),
                false,
                false,
            )
        })
        .unwrap()
        .0;

    // Unlinked: the rectangle widens, the projection stays.
    doc.set_parameter("d1", 80.0).unwrap();
    assert!(spans(line(&doc, later, made), 60.0));

    // Projection Link on: it follows, its id kept, one undo step.
    let on = command(
        &mut doc,
        json!({"cmd": "sketch.set_projection_link", "sketch": later.to_string(),
               "entities": [Ref::Curve(made).to_string()], "linked": true}),
    );
    assert_eq!(on["projections"], json!(1), "{on}");
    assert_eq!(records(&doc, later), (1, 0));
    assert!(spans(line(&doc, later, made), 80.0));
    assert_eq!(doc.status(later), Some(&FeatureStatus::Ok));
    assert!(
        doc.sketch_output(later)
            .unwrap()
            .solved
            .curves
            .contains_key(&own)
    );
    let undone = doc.undo().expect("an undo step");
    assert!(undone.starts_with("Projection Link On in "), "{undone}");
    assert_eq!(records(&doc, later), (0, 1));
    assert!(spans(line(&doc, later, made), 60.0));
    assert!(doc.redo().is_some());
    assert_eq!(records(&doc, later), (1, 0));

    // On already: refused in words.
    let again = refused(
        &mut doc,
        json!({"cmd": "sketch.set_projection_link", "sketch": later.to_string(),
               "entities": [Ref::Curve(made).to_string()], "linked": true}),
    );
    assert!(again.contains("follows its source already"), "{again}");

    // Off again: it keeps its place when the rectangle changes.
    command(
        &mut doc,
        json!({"cmd": "sketch.set_projection_link", "sketch": later.to_string(),
               "entities": [Ref::Curve(made).to_string()], "linked": false}),
    );
    doc.set_parameter("d1", 70.0).unwrap();
    assert!(spans(line(&doc, later, made), 80.0));

    // Saved and reopened: the source is still remembered, and links.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(records(&reopened, later), (0, 1));
    assert!(spans(line(&reopened, later, made), 80.0));
    command(
        &mut reopened,
        json!({"cmd": "sketch.set_projection_link", "sketch": later.to_string(),
               "entities": [Ref::Curve(made).to_string()], "linked": true}),
    );
    assert!(spans(line(&reopened, later, made), 70.0));
    assert_eq!(reopened.status(later), Some(&FeatureStatus::Ok));
}

#[test]
fn projection_link_refuses_a_missing_or_unrecorded_source() {
    let mut doc = Document::new(MockKernel::default());
    let (source, bottom) = rectangle(&mut doc);
    let later = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let reference = json!({"sketch": source.to_string(), "curve": Ref::Curve(bottom).to_string()});

    // Unlinked without keep_source (the default, as before): no source.
    let plain = command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": later.to_string(), "source": reference,
               "linked": false}),
    );
    let made = curve_of(&plain["entities"]);
    assert_eq!(records(&doc, later), (0, 0));
    let unrecorded = refused(
        &mut doc,
        json!({"cmd": "sketch.set_projection_link", "sketch": later.to_string(),
               "entities": [Ref::Curve(made).to_string()], "linked": true}),
    );
    assert!(unrecorded.contains("no recorded source"), "{unrecorded}");
    assert!(spans(line(&doc, later, made), 60.0));

    // Remembered, then its source line deleted: refused, nothing changes.
    let third = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let kept = command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": third.to_string(), "source": reference,
               "linked": false, "keep_source": true}),
    );
    let kept = curve_of(&kept["entities"]);
    command(
        &mut doc,
        json!({"cmd": "sketch.remove", "sketch": source.to_string(),
               "items": [Ref::Curve(bottom).to_string()]}),
    );
    let before = doc.to_json();
    let gone = refused(
        &mut doc,
        json!({"cmd": "sketch.set_projection_link", "sketch": third.to_string(),
               "entities": [Ref::Curve(kept).to_string()], "linked": true}),
    );
    assert!(gone.contains("is gone"), "{gone}");
    assert_eq!(doc.to_json(), before);
    assert_eq!(records(&doc, third), (0, 1));
    assert!(spans(line(&doc, third, kept), 60.0));
}

#[test]
fn project_reports_the_entities_it_reused() {
    let mut doc = Document::new(MockKernel::default());
    let (source, bottom) = rectangle(&mut doc);
    let later = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    // The whole rectangle, then its bottom line again: nothing new, the
    // line already there reused.
    let whole = command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": later.to_string(),
               "source": {"sketch": source.to_string()}, "linked": true}),
    );
    // The rectangle's corner at the origin joins the sketch's own origin
    // point, which may be listed as reused; no curve is.
    let reused_curves = whole
        .get("reused")
        .and_then(Value::as_array)
        .map_or(0, |names| {
            names
                .iter()
                .filter(|n| n.as_str().is_some_and(|n| n.starts_with('c')))
                .count()
        });
    assert_eq!(reused_curves, 0, "{whole}");
    let again = command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": later.to_string(),
               "source": {"sketch": source.to_string(), "curve": Ref::Curve(bottom).to_string()},
               "linked": true}),
    );
    let made: Vec<Value> = again["entities"].as_array().unwrap().clone();
    assert!(made.is_empty(), "{again}");
    let reused = curve_of(&again["reused"]);
    let listed: Vec<String> = whole["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    assert!(listed.contains(&Ref::Curve(reused).to_string()), "{again}");
}
