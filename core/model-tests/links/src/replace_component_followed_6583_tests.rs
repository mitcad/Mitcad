// SPDX-License-Identifier: MIT
//! Replace Component with a pattern of components that follows a hole
//! pattern of the replaced occurrence (mitcad#6583), with the mock kernel:
//!
//! - a Rectangular, a Circular and a Path Pattern go to the replacement's
//!   hole pattern, their copies to its holes, in This one and in All
//!   occurrences; one undo step brings the old ones back;
//! - without such a pattern the one followed is counted and said as
//!   unmatched, the feature stays, fails in words and is saved so; a
//!   replacement without bodies is not refused for it;
//! - in This one, a pattern followed on another occurrence stays;
//! - a pattern of a component inside the replaced one goes to that of the
//!   replacement's component in its place;
//! - a replacement made after the feature is refused, as for other picks.
//!
//! The assembly: a bolt at the first hole of the plate Old, placed at
//! x = 100, whose three holes are 20 mm apart. New has four holes 15 mm
//! apart, Bare a body without holes and Empty nothing.

use std::f64::consts::TAU;

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

fn try_run(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|reply| serde_json::from_str(&reply).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    try_run(doc, command).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

/// A component placed `at` in `parent`, left active.
fn component(
    doc: &mut Document<MockKernel>,
    parent: ComponentUid,
    name: &str,
    at: [f64; 3],
) -> (ComponentUid, OccurrenceUid) {
    doc.activate_component(parent).unwrap();
    doc.create_component(Some(name), Transform::translation(at), true)
        .unwrap()
}

fn block(doc: &mut Document<MockKernel>, corner: [f64; 2], size: [f64; 3]) {
    add(
        doc,
        json!({"type":"box", "plane":"xy", "corner":corner, "length":size[0],
               "width":size[1], "height":size[2], "operation":"new_body"}),
    );
}

/// In the active component: a plate with a hole at (10, 5) and `quantity`
/// of it along X, `spacing` apart; the hole pattern.
fn holes(doc: &mut Document<MockKernel>, quantity: u32, spacing: f64) -> FeatureUid {
    block(doc, [-30.0, -30.0], [100.0, 60.0, 10.0]);
    let hole = add(
        doc,
        json!({"type":"hole", "placement":{"type":"plane","plane":"xy","points":[[10,5,0]]},
               "diameter":5, "flip":true, "extent":{"type":"distance","depth":10}}),
    );
    add(
        doc,
        json!({"type":"rectangular_pattern",
               "objects":{"type":"features","features":[hole.to_string()]},
               "direction1":{"axis":"x","quantity":quantity,"distance":spacing},
               "distance_type":"spacing"}),
    )
}

struct Design {
    doc: Document<MockKernel>,
    old: OccurrenceUid,
    holes: FeatureUid,
    bolt: ComponentUid,
    source: OccurrenceUid,
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    // The replacements are made before what follows Old's pattern.
    component(&mut doc, ComponentUid::ROOT, "New", [0.0; 3]);
    holes(&mut doc, 4, 15.0);
    component(&mut doc, ComponentUid::ROOT, "Bare", [0.0; 3]);
    block(&mut doc, [0.0, 0.0], [10.0; 3]);
    component(&mut doc, ComponentUid::ROOT, "Empty", [0.0; 3]);
    let (_, old) = component(&mut doc, ComponentUid::ROOT, "Old", [100.0, 0.0, 0.0]);
    let holes = holes(&mut doc, 3, 20.0);
    let (bolt, source) = component(&mut doc, ComponentUid::ROOT, "Bolt", [110.0, 5.0, 0.0]);
    block(&mut doc, [0.0, 0.0], [5.0; 3]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    Design {
        doc,
        old,
        holes,
        bolt,
        source,
    }
}

/// The patterns of components that can follow another.
const KINDS: [&str; 3] = ["rectangular_pattern", "circular_pattern", "path_pattern"];

/// The bolt's places at the first hole and at `others` along X.
fn at(others: &[f64]) -> Vec<[f64; 3]> {
    std::iter::once(&110.0)
        .chain(others)
        .map(|x| [*x, 5.0, 0.0])
        .collect()
}

const OLD_HOLES: [f64; 2] = [130.0, 150.0];
const NEW_HOLES: [f64; 3] = [125.0, 140.0, 155.0];

impl Design {
    /// A pattern of `kind` of the bolt that follows `feature` on the
    /// occurrence at `path`; its own rows are the origin's or the root's.
    fn follow(&mut self, kind: &str, feature: FeatureUid, path: &str) -> FeatureUid {
        let mut value = match kind {
            "rectangular_pattern" => json!({
                "direction1":{"axis":"x","quantity":2,"distance":20},
                "distance_type":"spacing"}),
            "circular_pattern" => json!({"axis":"z", "quantity":2, "angle":TAU}),
            _ => {
                let sketch = self.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
                let circle = self
                    .doc
                    .add_circle(sketch, [0.0, 0.0], &num(100.0))
                    .unwrap();
                json!({"path":{"type":"sketch_curve", "sketch":sketch.to_string(),
                               "curve":circle.curves[0].curve_name()},
                       "quantity":2, "distance":50, "distance_type":"extent"})
            }
        };
        value["type"] = json!(kind);
        value["objects"] = json!({"type":"components", "occurrences":[self.source.to_string()]});
        value["follow"] = json!({"feature":feature.to_string(), "occurrence":path});
        add(&mut self.doc, value)
    }

    fn follow_old(&mut self, kind: &str) -> FeatureUid {
        let (holes, old) = (self.holes, self.old.to_string());
        self.follow(kind, holes, &old)
    }

    fn assert_places(&self, wanted: &[[f64; 3]], what: &str) {
        let found: Vec<[f64; 3]> = self
            .doc
            .instances()
            .into_iter()
            .filter(|i| i.component == self.bolt)
            .map(|i| i.transform.translation)
            .collect();
        let near = |a: &[f64; 3], b: &[f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
        assert!(
            found.len() == wanted.len() && wanted.iter().all(|w| found.iter().any(|f| near(f, w))),
            "{what}: {found:?}, expected {wanted:?}"
        );
    }

    /// The bolt's occurrences: the source and the copies.
    fn bolts(&self) -> Vec<OccurrenceUid> {
        self.doc
            .assembly()
            .occurrences_of(self.bolt)
            .map(|o| o.uid)
            .collect()
    }

    fn replace(&mut self, with: &str, all: bool) -> Value {
        let command = json!({"cmd":"replace_component", "occurrence":self.old.to_string(),
                             "all":all, "with":with});
        run(&mut self.doc, command)
    }

    fn ok(&self, uid: FeatureUid, what: &str) {
        assert_eq!(self.doc.status(uid), Some(&FeatureStatus::Ok), "{what}");
    }
}

/// The reply's rows of the feature `uid`.
fn rows(reply: &Value, uid: FeatureUid) -> Vec<&Value> {
    reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["feature"] == uid.to_string())
        .collect()
}

fn failed(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid) {
        Some(FeatureStatus::Failed(error)) => error.to_string(),
        other => panic!("{uid} did not fail: {other:?}"),
    }
}

#[test]
fn the_pattern_followed_goes_to_the_replacement_and_the_bolts_to_its_holes() {
    for all in [false, true] {
        for kind in KINDS {
            let what = format!("{kind}, all: {all}");
            let mut d = design();
            let uid = d.follow_old(kind);
            d.ok(uid, &what);
            d.assert_places(&at(&OLD_HOLES), &what);
            let before = d.bolts();

            let reply = d.replace("New", all);
            assert_eq!(reply["unmatched"], 0, "{what}: {reply}");
            let rows = rows(&reply, uid);
            assert_eq!(rows.len(), 1, "{what}: {reply}");
            assert_eq!(rows[0]["slot"], "follow", "{what}: {reply}");
            assert_eq!(rows[0]["matched"], "name", "{what}: {reply}");
            d.ok(uid, &what);
            d.assert_places(&at(&NEW_HOLES), &what);
            // The copies there were keep their occurrences.
            let after = d.bolts();
            assert!(before.iter().all(|o| after.contains(o)), "{what}");

            run(&mut d.doc, json!({"cmd":"undo"}));
            d.ok(uid, &what);
            d.assert_places(&at(&OLD_HOLES), &what);
        }
    }
}

#[test]
fn without_a_pattern_on_the_replacement_it_is_counted_and_the_feature_says_so() {
    for all in [false, true] {
        for (kind, with) in KINDS
            .into_iter()
            .map(|kind| (kind, "Bare"))
            .chain([(KINDS[0], "Empty")])
        {
            let what = format!("{kind}, {with}, all: {all}");
            let mut d = design();
            let uid = d.follow_old(kind);

            let reply = d.replace(with, all);
            assert_eq!(reply["unmatched"], 1, "{what}: {reply}");
            let rows = rows(&reply, uid);
            assert_eq!(rows.len(), 1, "{what}: {reply}");
            assert_eq!(rows[0]["slot"], "follow", "{what}: {reply}");
            assert_eq!(rows[0]["matched"], Value::Null, "{what}: {reply}");
            let message = rows[0]["message"].as_str().unwrap();
            assert!(message.contains("has no pattern"), "{what}: {message}");
            let error = failed(&d.doc, uid);
            assert!(
                error.contains("give them another pattern to follow"),
                "{what}: {error}"
            );
            d.assert_places(&at(&[]), &what);

            // Saved and read as it is.
            let mut opened = Document::from_json(&d.doc.to_json(), MockKernel::default()).unwrap();
            opened.recompute();
            assert_eq!(failed(&opened, uid), error, "{what}");

            run(&mut d.doc, json!({"cmd":"undo"}));
            d.ok(uid, &what);
            d.assert_places(&at(&OLD_HOLES), &what);
        }
    }
}

#[test]
fn a_pattern_followed_on_an_occurrence_that_keeps_the_component_stays() {
    let mut d = design();
    // Old again where it is: its holes at the same places.
    let copied = run(
        &mut d.doc,
        json!({"cmd":"copy_occurrence", "occurrence":d.old.to_string(),
               "transform":{"translation":[100.0, 0.0, 0.0]}}),
    );
    let (holes, kept) = (d.holes, copied["occurrence"].as_str().unwrap().to_owned());
    let uid = d.follow(KINDS[0], holes, &kept);
    d.ok(uid, "made");

    let reply = d.replace("New", false);
    assert_eq!(reply["unmatched"], 0, "{reply}");
    assert!(rows(&reply, uid).is_empty(), "{reply}");
    d.ok(uid, "replaced");
    d.assert_places(&at(&OLD_HOLES), "replaced");
}

#[test]
fn a_pattern_followed_inside_the_component_goes_to_the_component_in_its_place() {
    for all in [false, true] {
        let what = format!("all: {all}");
        let mut doc = Document::new(MockKernel::default());
        let (new_unit, _) = component(&mut doc, ComponentUid::ROOT, "New Unit", [0.0; 3]);
        component(&mut doc, new_unit, "New Plate", [0.0, 0.0, 30.0]);
        holes(&mut doc, 4, 15.0);
        let (unit, old) = component(&mut doc, ComponentUid::ROOT, "Unit", [100.0, 0.0, -30.0]);
        let (_, plate) = component(&mut doc, unit, "Plate", [0.0, 0.0, 30.0]);
        let holes = holes(&mut doc, 3, 20.0);
        let (bolt, source) = component(&mut doc, ComponentUid::ROOT, "Bolt", [110.0, 5.0, 0.0]);
        block(&mut doc, [0.0, 0.0], [5.0; 3]);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let mut d = Design {
            doc,
            old,
            holes,
            bolt,
            source,
        };
        let uid = d.follow(KINDS[0], holes, &format!("{old}/{plate}"));
        d.ok(uid, &what);
        d.assert_places(&at(&OLD_HOLES), &what);

        let reply = d.replace("New Unit", all);
        assert_eq!(reply["unmatched"], 0, "{what}: {reply}");
        assert_eq!(rows(&reply, uid).len(), 1, "{what}: {reply}");
        d.ok(uid, &what);
        d.assert_places(&at(&NEW_HOLES), &what);
    }
}

#[test]
fn a_replacement_made_after_the_feature_is_refused_in_words() {
    let mut d = design();
    let uid = d.follow_old(KINDS[0]);
    component(&mut d.doc, ComponentUid::ROOT, "Late", [0.0; 3]);
    holes(&mut d.doc, 4, 15.0);
    d.doc.activate_component(ComponentUid::ROOT).unwrap();
    let command = json!({"cmd":"replace_component", "occurrence":d.old.to_string(),
                         "all":false, "with":"Late"});
    let error = try_run(&mut d.doc, command).unwrap_err();
    assert!(error.contains("Late is made after"), "{error}");
    d.ok(uid, "refused");
    d.assert_places(&at(&OLD_HOLES), "refused");
}
