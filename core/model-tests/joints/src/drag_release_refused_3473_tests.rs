// SPDX-License-Identifier: MIT
//! The release check of a drag (mitcad#3345) reached on its own
//! (mitcad#3473): the preview is accepted, and the recompute in timeline
//! order puts an occurrence the drag moved elsewhere. The release is then
//! refused, naming the relation that does not hold where the drag leaves
//! the occurrences, with no undo step and the design as it was; a release
//! the recompute keeps is kept in one undo step. The check covers the
//! occurrences inside flexible occurrences too.
//!
//! - Top level: an Arm turns on an as-built hinge whose axis is a point of
//!   a Marker, and the Marker slides along the Arm. A drag does not know
//!   that the axis follows the Marker: turning the Arm slides the Marker
//!   off the axis, so the recompute turns the Arm about another axis. A
//!   drag of the Marker along the Arm, with the Arm where the hinge
//!   recorded it, keeps the Arm where it is wherever the axis is.
//! - Inside a flexible occurrence: a Puck held flat on the Holder's xy
//!   plane by a constraint row only (no joint values keep where it is in
//!   the occurrence) goes back where it is placed when recomputed; an Arm
//!   on a hinge of the Holder keeps its turn as the occurrence's own value.
//!
//! The components have no bodies: the joints are on fixed points and
//! planes of their coordinates.

use serde_json::{Value, json};

use mitcad_model::datum::Vec3;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::{DocumentApi, ScriptApi};

fn query(doc: &Document<MockKernel>, query: Value) -> Result<Value, String> {
    doc.query(&query.to_string())
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => panic!("{text} to be refused, got {result}"),
        Err(e) => e.to_string(),
    }
}

fn assert_near(found: Vec3, wanted: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (found[i] - wanted[i]).abs() < 1e-6),
        "{what}: {found:?}, not {wanted:?}"
    );
}

/// An origin on a point of an occurrence's component.
fn pin(occurrence: &str, p: Vec3) -> Value {
    json!({"occurrence": occurrence, "geometry": {"point": p}})
}

/// The Arm on its as-built hinge about a point of the Marker, the Marker
/// sliding along the Arm.
struct Pivot {
    doc: Document<MockKernel>,
    arm: OccurrenceUid,
    marker: OccurrenceUid,
    hinge: FeatureUid,
}

impl Pivot {
    fn translation(&self, o: OccurrenceUid) -> Vec3 {
        self.doc.placement(o).unwrap().translation
    }
}

fn pivot() -> Pivot {
    let mut doc = Document::new(MockKernel::default());
    let (_, arm) = doc
        .create_component(Some("Arm"), Transform::IDENTITY, false)
        .unwrap();
    let (_, marker) = doc
        .create_component(
            Some("Marker"),
            Transform::translation([100.0, 0.0, 0.0]),
            false,
        )
        .unwrap();
    // Joint1: the Marker slides along x on the Arm, both frames at x = 50
    // of the root.
    let slider = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": pin("Marker:1", [-50.0, 0.0, 0.0]),
               "b": pin("Arm:1", [50.0, 0.0, 0.0])}),
    );
    assert_eq!(slider["error"], Value::Null, "{slider}");
    // AsBuiltJoint1: the Arm turns about the root's z through a point of
    // the Marker, at the root's origin to begin with.
    let hinge = run(
        &mut doc,
        json!({"cmd": "add_as_built_joint", "kind": "revolute", "a": "Arm:1", "b": "",
               "origin": pin("Marker:1", [-100.0, 0.0, 0.0])}),
    );
    assert_eq!(hinge["error"], Value::Null, "{hinge}");
    let hinge: FeatureUid = hinge["uid"].as_str().unwrap().parse().unwrap();
    let pivot = Pivot {
        doc,
        arm,
        marker,
        hinge,
    };
    assert_eq!(pivot.doc.status(hinge), Some(&FeatureStatus::Ok));
    assert_near(pivot.translation(arm), [0.0; 3], "the arm");
    assert_near(pivot.translation(marker), [100.0, 0.0, 0.0], "the marker");
    pivot
}

#[test]
fn a_release_the_recompute_puts_elsewhere_is_refused_and_changes_nothing() {
    let mut p = pivot();
    let before = p.doc.to_json();
    let depth = p.doc.undo_depth();
    let moving = [p.arm, p.marker];
    let placements = |d: &Document<MockKernel>| moving.map(|o| d.placement(o).unwrap());
    let was = placements(&p.doc);

    // The Arm a quarter turn about the hinge: the preview is accepted, and
    // it slides the Marker along the Arm, so the point the hinge's axis
    // goes through leaves the axis.
    let drag = json!({"occurrence": "Arm:1", "point": [10, 0, 0], "target": [0, 10, 0]});
    let mut preview = drag.clone();
    preview["query"] = json!("joint_drag");
    let preview = query(&p.doc, preview).expect("the preview is accepted");
    assert!(
        preview["placements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["occurrence"] == p.arm.to_string()),
        "the preview turns the arm: {preview}"
    );

    // The release: recomputed in timeline order, the hinge's axis is where
    // the Marker is, and the Arm would turn about it, elsewhere than the
    // preview showed it. Refused, naming the hinge.
    let mut release = drag;
    release["cmd"] = json!("drag_occurrence");
    let error = refused(&mut p.doc, release.clone());
    assert!(error.contains("Arm:1 was not moved"), "{error}");
    assert!(error.contains("recomputed in timeline order"), "{error}");
    assert!(error.contains("AsBuiltJoint1"), "{error}");
    assert!(error.contains("where the drag leaves it"), "{error}");

    // Atomic: no undo step, every occurrence where it was, the design the
    // same.
    assert_eq!(p.doc.undo_depth(), depth);
    assert_eq!(placements(&p.doc), was);
    assert_eq!(p.doc.status(p.hinge), Some(&FeatureStatus::Ok));
    assert_eq!(p.doc.to_json(), before);

    // A script says the same (`mitcad-cli run`, tools/cli/tests/
    // drag_release_refused.json): the command expected refused, leaving
    // everything where it was.
    let script = json!([
        {"expect": {"command": release, "error_contains": "AsBuiltJoint1"}}
    ]);
    p.doc.run_script(&script.to_string()).unwrap();
    assert_eq!(p.doc.undo_depth(), depth);
}

#[test]
fn a_release_the_recompute_keeps_is_kept_in_one_undo_step() {
    let mut p = pivot();
    let depth = p.doc.undo_depth();
    // The Marker 10 along the Arm: the hinge's axis follows it, and the
    // Arm, where the hinge recorded it, stays where it is about any axis.
    run(
        &mut p.doc,
        json!({"cmd": "drag_occurrence", "occurrence": "Marker:1",
               "point": [50, 0, 0], "target": [60, 0, 0]}),
    );
    assert_eq!(p.doc.undo_depth(), depth + 1);
    assert_near(p.translation(p.marker), [110.0, 0.0, 0.0], "the marker");
    assert_near(p.translation(p.arm), [0.0; 3], "the arm");
    assert_eq!(p.doc.status(p.hinge), Some(&FeatureStatus::Ok));
    p.doc.undo();
    assert_near(p.translation(p.marker), [100.0, 0.0, 0.0], "undone");
}

/// The Arm's tip in its coordinates.
const TIP: Vec3 = [50.0, 0.0, 0.0];

/// The Holder, flexible and grounded at the root's origin, with a Puck
/// held flat on its xy plane by a constraint row and an Arm on a hinge at
/// its origin.
struct Holder {
    doc: Document<MockKernel>,
    holder: OccurrenceUid,
    puck: OccurrenceUid,
    arm: OccurrenceUid,
}

impl Holder {
    fn at(&self, part: OccurrenceUid, p: Vec3) -> Vec3 {
        self.doc.path_transform(&[self.holder, part]).apply_point(p)
    }

    fn path(&self, part: OccurrenceUid) -> String {
        format!("{}/{part}", self.holder)
    }
}

fn holder() -> Holder {
    let mut doc = Document::new(MockKernel::default());
    let (component, holder) = doc
        .create_component(Some("Holder"), Transform::IDENTITY, true)
        .unwrap();
    let (_, puck) = doc
        .create_component(Some("Puck"), Transform::IDENTITY, false)
        .unwrap();
    let (_, arm) = doc
        .create_component(Some("Arm"), Transform::IDENTITY, false)
        .unwrap();
    doc.activate_component(component).unwrap();
    let hinge = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute",
               "a": {"occurrence": "Arm:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [0, 0, 0]}}}),
    );
    assert_eq!(hinge["error"], Value::Null, "{hinge}");
    let flat = run(
        &mut doc,
        json!({"cmd": "add_constraint_set", "rows": [
            {"type": "align", "flip": true,
             "a": {"occurrence": "Puck:1", "geometry": "xy"}, "b": {"geometry": "xy"}}]}),
    );
    assert_eq!(flat["error"], Value::Null, "{flat}");
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_flexible(holder, true).unwrap();
    doc.set_occurrence_grounded(holder, true).unwrap();
    let h = Holder {
        doc,
        holder,
        puck,
        arm,
    };
    assert_near(h.at(arm, TIP), TIP, "the arm's tip");
    h
}

#[test]
fn a_part_of_a_flexible_occurrence_the_recompute_puts_back_is_refused() {
    let mut h = holder();
    let before = h.doc.to_json();
    let depth = h.doc.undo_depth();
    let puck = h.at(h.puck, [10.0, 0.0, 0.0]);

    // The Puck 20 along y on the Holder's plane: the preview moves it in
    // the Holder for that occurrence alone.
    let path = h.path(h.puck);
    let drag = json!({"occurrence": path, "point": puck,
                      "target": [puck[0], puck[1] + 20.0, puck[2]]});
    let mut preview = drag.clone();
    preview["query"] = json!("joint_drag");
    let preview = query(&h.doc, preview).expect("the preview is accepted");
    let flexed = preview["flexed"].as_array().unwrap();
    assert_eq!(flexed.len(), 1, "{preview}");
    assert_eq!(flexed[0]["flexible"], h.holder.to_string(), "{preview}");

    // The release: nothing keeps where a constraint row leaves a part
    // inside a flexible occurrence, so the recompute puts the Puck back
    // where it is placed. Refused, naming it with its path.
    let mut release = drag;
    release["cmd"] = json!("drag_occurrence");
    let error = refused(&mut h.doc, release);
    assert!(error.contains("Puck:1 was not moved"), "{error}");
    assert!(error.contains("Holder:1/Puck:1"), "{error}");
    assert!(error.contains("where the drag leaves it"), "{error}");
    assert_eq!(h.doc.undo_depth(), depth);
    assert_near(h.at(h.puck, [10.0, 0.0, 0.0]), puck, "the puck stays");
    assert_eq!(h.doc.to_json(), before);
}

#[test]
fn a_part_of_a_flexible_occurrence_the_recompute_keeps_is_kept() {
    let mut h = holder();
    let depth = h.doc.undo_depth();
    // The Arm a quarter turn on its hinge: the turn is kept as the
    // Holder's own value of the hinge, and the recompute puts the Arm
    // where the drag left it.
    let path = h.path(h.arm);
    run(
        &mut h.doc,
        json!({"cmd": "drag_occurrence", "occurrence": path, "point": TIP,
               "target": [0, 50, 0]}),
    );
    assert_eq!(h.doc.undo_depth(), depth + 1);
    assert_near(h.at(h.arm, TIP), [0.0, 50.0, 0.0], "the arm dragged");
    h.doc.undo();
    assert_near(h.at(h.arm, TIP), TIP, "undone");
}
