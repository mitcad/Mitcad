// SPDX-License-Identifier: MIT
//! Replace Component with a Circular Pattern, a Pattern on Path and a
//! Mirror of components whose axes, path and plane are picked on the
//! replaced occurrence (mitcad#6580), with the mock kernel:
//!
//! - they go to the replacement's axes, sketch and plane, and the copies to
//!   the places those give, in This one and in All occurrences;
//! - without a counterpart each is counted and said as unmatched, and the
//!   feature stays and fails in words;
//! - in This one, an axis picked on another occurrence of the old component
//!   stays there.
//!
//! The assembly: Part, a 10 mm cube at the origin, repeated about, along or
//! across the geometry of Old, placed at x = 100. New has the same kinds of
//! geometry elsewhere, Bare none.

use std::f64::consts::{PI, TAU};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    let reply = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&reply).unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

/// A component of the root placed `x` along X with a 10 mm cube, left
/// active.
fn cube(doc: &mut Document<MockKernel>, name: &str, x: f64) -> (ComponentUid, OccurrenceUid) {
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let placed = doc
        .create_component(Some(name), Transform::translation([x, 0.0, 0.0]), true)
        .unwrap();
    add(
        doc,
        json!({"type":"box", "plane":"xy", "corner":[0,0], "length":10,
               "width":10, "height":10, "operation":"new_body"}),
    );
    placed
}

/// What a component gives the features to pick.
struct Geometry {
    axes: [FeatureUid; 2],
    sketch: FeatureUid,
    curve: String,
    plane: FeatureUid,
}

/// In the active component: two axes along Z at `axes` on its X axis, a
/// circle about its origin and a plane across X at `plane`.
fn geometry(doc: &mut Document<MockKernel>, axes: [f64; 2], diameter: f64, plane: f64) -> Geometry {
    let axes = axes.map(|x| {
        add(
            doc,
            json!({"type":"construction_axis",
                   "definition":{"type":"fixed", "origin":[x, 0, 0], "direction":[0, 0, 1]}}),
        )
    });
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let circle = doc.add_circle(sketch, [0.0, 0.0], &num(diameter)).unwrap();
    let plane = add(
        doc,
        json!({"type":"construction_plane",
               "definition":{"type":"offset", "plane":"yz", "distance":plane}}),
    );
    Geometry {
        axes,
        sketch,
        curve: circle.curves[0].curve_name(),
        plane,
    }
}

struct Design {
    doc: Document<MockKernel>,
    old: OccurrenceUid,
    picks: Geometry,
    part: ComponentUid,
    source: OccurrenceUid,
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    // The replacements are made before what picks Old.
    cube(&mut doc, "New", 0.0);
    geometry(&mut doc, [10.0, 50.0], 200.0, 35.0);
    cube(&mut doc, "Bare", 0.0);
    let (_, old) = cube(&mut doc, "Old", 100.0);
    let picks = geometry(&mut doc, [0.0, 30.0], 100.0, 20.0);
    let (part, source) = cube(&mut doc, "Part", 0.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    Design {
        doc,
        old,
        picks,
        part,
        source,
    }
}

/// A feature that repeats Part by geometry of Old, and where its copies are
/// with Old's and with New's.
struct Case {
    def: Value,
    slots: &'static [&'static str],
    with_old: Vec<[f64; 3]>,
    with_new: Vec<[f64; 3]>,
    /// In the error once the replacement has no such geometry.
    said: &'static str,
}

impl Design {
    fn cases(&self) -> [Case; 3] {
        let objects = json!({"type":"components", "occurrences":[self.source.to_string()]});
        let old = self.old.to_string();
        let [first, second] = self.picks.axes.map(|a| a.to_string());
        [
            // Half turns about both axes, at x = 100 and 130 with Old's,
            // 110 and 150 with New's: x goes to 2 · 100, to 2 · 130 and
            // about both to 2 · (130 − 100).
            Case {
                def: json!({"type":"circular_pattern", "objects":objects,
                    "axis":first, "axis_occurrence":old, "quantity":2, "angle":TAU,
                    "axis2":{"axis":second, "occurrence":old, "quantity":2, "angle":TAU}}),
                slots: &["axis", "axis2"],
                with_old: vec![
                    [0.0; 3],
                    [60.0, 0.0, 0.0],
                    [200.0, 0.0, 0.0],
                    [260.0, 0.0, 0.0],
                ],
                with_new: vec![
                    [0.0; 3],
                    [80.0, 0.0, 0.0],
                    [220.0, 0.0, 0.0],
                    [300.0, 0.0, 0.0],
                ],
                said: "",
            },
            // 50 π along a circle from its +X point: half round Old's (radius
            // 50), a quarter round New's (radius 100).
            Case {
                def: json!({"type":"path_pattern", "objects":objects,
                    "path":{"sketch":self.picks.sketch.to_string(), "curve":self.picks.curve},
                    "path_occurrence":old, "quantity":2, "distance":50.0 * PI,
                    "distance_type":"extent"}),
                slots: &["path"],
                with_old: vec![[-100.0, 0.0, 0.0], [0.0; 3]],
                with_new: vec![[-100.0, 100.0, 0.0], [0.0; 3]],
                said: "give it another path",
            },
            // Across x = 120 with Old's plane and 135 with New's; the cube
            // turned half a turn fills the box its mirror image fills.
            Case {
                def: json!({"type":"mirror", "objects":objects,
                    "plane":self.picks.plane.to_string(), "plane_occurrence":old}),
                slots: &["plane"],
                with_old: vec![[0.0; 3], [240.0, 10.0, 0.0]],
                with_new: vec![[0.0; 3], [270.0, 10.0, 0.0]],
                said: "",
            },
        ]
    }

    /// Where Part's instances are.
    fn assert_places(&self, wanted: &[[f64; 3]], what: &str) {
        let found: Vec<[f64; 3]> = self
            .doc
            .instances()
            .into_iter()
            .filter(|i| i.component == self.part)
            .map(|i| i.transform.translation)
            .collect();
        let near = |a: &[f64; 3], b: &[f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
        assert!(
            found.len() == wanted.len() && wanted.iter().all(|w| found.iter().any(|f| near(f, w))),
            "{what}: {found:?}, expected {wanted:?}"
        );
    }

    /// Part's occurrences: the source and the copies.
    fn occurrences(&self) -> Vec<OccurrenceUid> {
        let mut found: Vec<OccurrenceUid> = self
            .doc
            .assembly()
            .occurrences_of(self.part)
            .map(|o| o.uid)
            .collect();
        found.sort();
        found
    }

    fn replace(&mut self, with: &str, all: bool) -> Value {
        let command = json!({"cmd":"replace_component", "occurrence":self.old.to_string(),
                             "all":all, "with":with});
        run(&mut self.doc, command)
    }
}

/// The reply's rows of the feature `uid`, and their slots in order.
fn rows(reply: &Value, uid: FeatureUid) -> (Vec<Value>, Vec<String>) {
    let rows: Vec<Value> = reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["feature"] == uid.to_string())
        .cloned()
        .collect();
    let mut slots: Vec<String> = rows
        .iter()
        .map(|r| r["slot"].as_str().unwrap().to_owned())
        .collect();
    slots.sort();
    (rows, slots)
}

fn failed(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid) {
        Some(FeatureStatus::Failed(error)) => error.message.clone(),
        other => panic!("{uid} did not fail: {other:?}"),
    }
}

#[test]
fn the_axes_path_and_plane_go_to_the_replacement_and_the_copies_with_them() {
    for all in [false, true] {
        for i in 0..3 {
            let mut d = design();
            let case = d.cases().into_iter().nth(i).unwrap();
            let what = format!("{}, all: {all}", case.def["type"]);
            let uid = add(&mut d.doc, case.def);
            assert_eq!(d.doc.status(uid), Some(&FeatureStatus::Ok), "{what}");
            d.assert_places(&case.with_old, &what);
            let before = d.occurrences();

            let reply = d.replace("New", all);
            assert_eq!(reply["unmatched"], 0, "{what}: {reply}");
            let (rows, slots) = rows(&reply, uid);
            assert_eq!(slots, case.slots, "{what}: {reply}");
            assert!(rows.iter().all(|r| r["matched"] == "name"), "{reply}");
            assert_eq!(d.doc.status(uid), Some(&FeatureStatus::Ok), "{what}");
            d.assert_places(&case.with_new, &what);
            assert_eq!(d.occurrences(), before, "{what}: the copies' occurrences");
        }
    }
}

#[test]
fn without_a_counterpart_they_are_counted_and_the_feature_says_so() {
    for all in [false, true] {
        for i in 0..3 {
            let mut d = design();
            let case = d.cases().into_iter().nth(i).unwrap();
            let what = format!("{}, all: {all}", case.def["type"]);
            let uid = add(&mut d.doc, case.def);

            let reply = d.replace("Bare", all);
            assert_eq!(reply["unmatched"], case.slots.len(), "{what}: {reply}");
            let (rows, slots) = rows(&reply, uid);
            assert_eq!(slots, case.slots, "{what}: {reply}");
            for row in rows {
                assert_eq!(row["matched"], Value::Null, "{what}: {row}");
                let message = row["message"].as_str().unwrap();
                assert!(message.contains("marked as broken"), "{what}: {message}");
            }
            let error = failed(&d.doc, uid);
            assert!(error.contains(case.said), "{what}: {error}");
            d.assert_places(&[[0.0; 3]], &what);
            // Bare is placed already, as Bare:1: the replaced occurrence
            // has a number of its own, or the design does not open again.
            let name = d.doc.assembly().occurrence_name(d.old);
            assert_eq!(name, "Bare:2", "{what}");

            // The marked pick is saved and read as it is.
            let mut opened = Document::from_json(&d.doc.to_json(), MockKernel::default())
                .unwrap_or_else(|e| panic!("{what}: {e:?}"));
            opened.recompute();
            assert_eq!(failed(&opened, uid), error, "{what}");
            assert_eq!(opened.assembly().occurrence_name(d.old), name, "{what}");

            d.doc.undo();
            assert_eq!(d.doc.status(uid), Some(&FeatureStatus::Ok), "{what}");
            d.assert_places(&case.with_old, &what);
        }
    }
}

#[test]
fn an_axis_on_an_occurrence_that_keeps_the_component_stays_there() {
    let mut d = design();
    // Old again, 300 mm along X: its second axis at x = 330.
    let copied = run(
        &mut d.doc,
        json!({"cmd":"copy_occurrence", "occurrence":d.old.to_string(),
               "transform":{"translation":[300.0, 0.0, 0.0]}}),
    );
    let mut pattern = d.cases().into_iter().next().unwrap().def;
    pattern["axis2"]["occurrence"] = copied["occurrence"].clone();
    let uid = add(&mut d.doc, pattern);
    let at = |x: f64| [x, 0.0, 0.0];
    d.assert_places(&[at(0.0), at(200.0), at(660.0), at(460.0)], "Old");

    let reply = d.replace("New", false);
    assert_eq!(reply["unmatched"], 0, "{reply}");
    assert_eq!(rows(&reply, uid).1, ["axis"], "{reply}");
    assert_eq!(d.doc.status(uid), Some(&FeatureStatus::Ok));
    d.assert_places(&[at(0.0), at(220.0), at(660.0), at(440.0)], "New and Old");
}
