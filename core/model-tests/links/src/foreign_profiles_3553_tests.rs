// SPDX-License-Identifier: MIT
//! Sketch profiles of another component (mitcad#3553) with the mock
//! kernel: a feature of the active component takes closed regions of a
//! sketch of another component through the occurrence they were picked at
//! (the profile reference's `link`). The body lies where the design shows
//! the picked regions and belongs to the active component, the sketch
//! stays where it is; the result follows the sketch's edits and both
//! occurrences' placements, keeps the exact occurrence (a second one, a
//! nested one) through edits and the design file, and a missing
//! occurrence or a policy that refuses the reference says so. The shared
//! profile path (Extrude), a loft section and a sheet profile consumer
//! (Sheet Face) are checked.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::policy::Policy;
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string()).unwrap_err().to_string()
}

/// Adds a feature through the api (with its policy checks) and returns
/// its uid.
fn add(doc: &mut Document<MockKernel>, definition: Value) -> FeatureUid {
    let added = command(doc, json!({"cmd": "add_feature", "def": definition}));
    serde_json::from_value(added["uid"].clone()).unwrap()
}

fn failure(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid).cloned().expect("recomputed") {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn quarter(axis: [f64; 3]) -> Transform {
    Transform::rotation([0.0; 3], axis, std::f64::consts::FRAC_PI_2).unwrap()
}

/// Support turned a quarter about Z and moved by `offset`: its (x, y, z)
/// is (offset.x - y, offset.y + x, offset.z + z) in the design.
fn support_at(offset: [f64; 3]) -> Transform {
    Transform::translation(offset).after(&quarter([0.0, 0.0, 1.0]))
}

/// Avant turned a quarter about X and moved by (0, 50, 0): its (x, y, z)
/// is (x, 50 - z, y) in the design, so a plane of Support's xy is none of
/// Avant's own planes.
fn avant_at() -> Transform {
    Transform::translation([0.0, 50.0, 0.0]).after(&quarter([1.0, 0.0, 0.0]))
}

/// The box of the eight corners of `min`..`max` moved by `placement`.
fn placed_box(placement: &Transform, min: [f64; 3], max: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for x in [min[0], max[0]] {
        for y in [min[1], max[1]] {
            for z in [min[2], max[2]] {
                let p = placement.apply_point([x, y, z]);
                for i in 0..3 {
                    lo[i] = lo[i].min(p[i]);
                    hi[i] = hi[i].max(p[i]);
                }
            }
        }
    }
    (lo, hi)
}

/// The box of the bodies a feature made, in the design (they are in
/// Avant's coordinates, Avant being active).
fn design_box(doc: &Document<MockKernel>, feature: FeatureUid) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut found = 0;
    for i in 0..8 {
        let Some(shape) = doc.body_shape(BodyUid::new(feature, i)) else {
            continue;
        };
        found += 1;
        let bounds = shape.bounds.expect("the mock body's bounds");
        let (min, max) = placed_box(&avant_at(), bounds.min, bounds.max);
        for k in 0..3 {
            lo[k] = lo[k].min(min[k]);
            hi[k] = hi[k].max(max[k]);
        }
    }
    assert!(found > 0, "{feature} made no body");
    (lo, hi)
}

fn assert_box(actual: ([f64; 3], [f64; 3]), expected: ([f64; 3], [f64; 3]), what: &str) {
    for i in 0..3 {
        assert!(
            (actual.0[i] - expected.0[i]).abs() < 1e-6
                && (actual.1[i] - expected.1[i]).abs() < 1e-6,
            "{what}: {actual:?}, expected {expected:?}"
        );
    }
}

struct Screenshot {
    doc: Document<MockKernel>,
    support: ComponentUid,
    support_occurrence: OccurrenceUid,
    avant: ComponentUid,
    avant_occurrence: OccurrenceUid,
    sketch: FeatureUid,
    regions: [String; 2],
}

/// The reported case: Support:1 (turned and moved by (100, 0, 7)) with
/// Sketch1 on its xy holding two closed regions, a 10 x 10 square at the
/// origin (its width the parameter `w`) and a 10 x 5 rectangle at
/// (0, 20); Avant:1 (turned and moved, see [`avant_at`]) active.
fn screenshot() -> Screenshot {
    let mut doc = Document::new(MockKernel::default());
    doc.add_parameter("w", 10.0, "").unwrap();
    let (support, support_occurrence) = doc
        .create_component(Some("Support"), support_at([100.0, 0.0, 7.0]), true)
        .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let square = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &mitcad_model::features::ValueInput::Name("w".to_owned()),
            &num(10.0),
        )
        .unwrap()
        .region;
    let bar = doc
        .add_rectangle(sketch, [0.0, 20.0], &num(10.0), &num(5.0))
        .unwrap()
        .region;
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (avant, avant_occurrence) = doc
        .create_component(Some("Avant"), avant_at(), true)
        .unwrap();
    assert_eq!(doc.active_component(), avant);
    Screenshot {
        doc,
        support,
        support_occurrence,
        avant,
        avant_occurrence,
        sketch,
        regions: [square.to_string(), bar.to_string()],
    }
}

impl Screenshot {
    /// The link of a pick at occurrence path `source` for a feature of
    /// Avant:1.
    fn link(&self, source: &str) -> Value {
        json!({"source": source, "target": self.avant_occurrence.to_string()})
    }

    /// Both regions as picked at `source`.
    fn profiles(&self, source: &str) -> Value {
        let link = self.link(source);
        json!(
            self.regions
                .iter()
                .map(|region| json!({"sketch": self.sketch, "region": region, "link": link}))
                .collect::<Vec<_>>()
        )
    }

    /// An Extrude of both regions picked at `source`, 5 mm, New Body.
    fn extrude(&self, source: &str) -> Value {
        json!({"type": "extrude", "profiles": self.profiles(source),
               "extent": {"type": "distance", "distance": 5},
               "operation": "new_body"})
    }
}

#[test]
fn an_extrude_takes_the_regions_of_another_components_sketch_where_they_were_picked() {
    let mut s = screenshot();
    let source = s.support_occurrence.to_string();
    // Without a link the sketch's local frame is not the feature's: still
    // refused, as before.
    let mut unlinked = s.extrude(&source);
    for profile in unlinked["profiles"].as_array_mut().unwrap() {
        profile.as_object_mut().unwrap().remove("link");
    }
    let error = rejected(&mut s.doc, json!({"cmd": "add_feature", "def": unlinked}));
    assert!(
        error.contains("a feature of Avant cannot use it"),
        "{error}"
    );
    let picked = s.extrude(&source);
    let uid = add(&mut s.doc, picked);
    assert_eq!(s.doc.status(uid), Some(&FeatureStatus::Ok));
    // The feature and its bodies are Avant's; Sketch1 stays Support's.
    let feature = query(&s.doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(
        feature["component"],
        json!(s.avant.to_string()),
        "{feature}"
    );
    let sketch = query(&s.doc, json!({"query": "feature", "uid": s.sketch}));
    assert_eq!(
        sketch["component"],
        json!(s.support.to_string()),
        "{sketch}"
    );
    assert!(
        s.doc
            .component_bodies(s.avant)
            .contains(&BodyUid::new(uid, 0))
    );
    assert!(s.doc.component_bodies(s.support).is_empty());
    // Where the design shows the regions: Support's x 0..10, y 0..25, z
    // 0..5 (5 along its sketch's normal).
    let support_box = |offset: [f64; 3], width: f64| {
        placed_box(
            &support_at(offset),
            [0.0, 0.0, 0.0],
            [width.max(10.0), 25.0, 5.0],
        )
    };
    assert_box(
        design_box(&s.doc, uid),
        support_box([100.0, 0.0, 7.0], 10.0),
        "as picked",
    );
    // The preview agrees with the body.
    s.doc
        .preview_add(&def(s.extrude(&source)), None)
        .expect("a preview");
    let bounds = s
        .doc
        .preview_tool()
        .expect("the preview's tool")
        .bounds
        .expect("the preview's bounds");
    assert_box(
        placed_box(&avant_at(), bounds.min, bounds.max),
        support_box([100.0, 0.0, 7.0], 10.0),
        "preview",
    );
    s.doc.clear_preview();
    // The link is kept as given.
    assert_eq!(feature["def"]["profiles"], s.profiles(&source), "{feature}");

    // Support:1 moves: the body follows it.
    s.doc
        .set_occurrence_transform(s.support_occurrence, support_at([100.0, 0.0, 20.0]), false)
        .unwrap();
    assert_eq!(s.doc.status(uid), Some(&FeatureStatus::Ok));
    assert_box(
        design_box(&s.doc, uid),
        support_box([100.0, 0.0, 20.0], 10.0),
        "Support moved",
    );
    // Avant:1 moves: the body stays under the regions in the design.
    s.doc
        .set_occurrence_transform(
            s.avant_occurrence,
            Transform::translation([0.0, 80.0, 0.0]).after(&quarter([1.0, 0.0, 0.0])),
            false,
        )
        .unwrap();
    let moved = Transform::translation([0.0, 80.0, 0.0]).after(&quarter([1.0, 0.0, 0.0]));
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for i in 0..2 {
        if let Some(shape) = s.doc.body_shape(BodyUid::new(uid, i)) {
            let b = shape.bounds.unwrap();
            let (min, max) = placed_box(&moved, b.min, b.max);
            for k in 0..3 {
                lo[k] = lo[k].min(min[k]);
                hi[k] = hi[k].max(max[k]);
            }
        }
    }
    assert_box(
        (lo, hi),
        support_box([100.0, 0.0, 20.0], 10.0),
        "Avant moved",
    );
    s.doc
        .set_occurrence_transform(s.avant_occurrence, avant_at(), false)
        .unwrap();
    // An earlier edit of the sketch: the square grows to 40 wide.
    s.doc.set_parameter("w", 40.0).unwrap();
    assert_eq!(s.doc.status(uid), Some(&FeatureStatus::Ok));
    assert_box(
        design_box(&s.doc, uid),
        support_box([100.0, 0.0, 20.0], 40.0),
        "the square widened",
    );
}

#[test]
fn the_picked_occurrence_is_kept_through_edits_and_the_design_file() {
    let mut s = screenshot();
    // Support placed again in the root (Support:2), and in Rack (Rack:1
    // holding Support:3): each pick keeps the occurrence it was made at.
    let second = s
        .doc
        .add_occurrence(s.support, ComponentUid::ROOT, support_at([0.0, -40.0, 3.0]))
        .unwrap();
    s.doc.activate_component(ComponentUid::ROOT).unwrap();
    let (rack, rack_occurrence) = s
        .doc
        .create_component(
            Some("Rack"),
            Transform::translation([0.0, 0.0, 60.0]),
            false,
        )
        .unwrap();
    let inner_at = support_at([10.0, 0.0, 0.0]);
    let inner = s.doc.add_occurrence(s.support, rack, inner_at).unwrap();
    s.doc.activate_component(s.avant).unwrap();
    let picked = s.extrude(&second.to_string());
    let at_second = add(&mut s.doc, picked);
    assert_eq!(s.doc.status(at_second), Some(&FeatureStatus::Ok));
    assert_box(
        design_box(&s.doc, at_second),
        placed_box(
            &support_at([0.0, -40.0, 3.0]),
            [0.0, 0.0, 0.0],
            [10.0, 25.0, 5.0],
        ),
        "Support:2",
    );
    let nested = format!("{rack_occurrence}/{inner}");
    let picked = s.extrude(&nested);
    let at_nested = add(&mut s.doc, picked);
    assert_eq!(s.doc.status(at_nested), Some(&FeatureStatus::Ok));
    assert_box(
        design_box(&s.doc, at_nested),
        placed_box(
            &Transform::translation([0.0, 0.0, 60.0]).after(&inner_at),
            [0.0, 0.0, 0.0],
            [10.0, 25.0, 5.0],
        ),
        "Rack:1 / Support:3",
    );
    // An edit (a new distance) keeps the pick's occurrence.
    let feature = query(&s.doc, json!({"query": "feature", "uid": at_nested}));
    let mut edited = s.extrude(&nested);
    edited["extent"]["distance"] = json!(8);
    command(
        &mut s.doc,
        json!({"cmd": "edit_feature", "uid": at_nested, "def": edited}),
    );
    let after = query(&s.doc, json!({"query": "feature", "uid": at_nested}));
    assert_eq!(
        after["def"]["profiles"], feature["def"]["profiles"],
        "{after}"
    );
    assert_eq!(
        after["def"]["profiles"][0]["link"]["source"],
        json!(nested),
        "{after}"
    );
    // The design file keeps both links; reopened, the bodies are where
    // they were.
    let before = design_box(&s.doc, at_second);
    let saved = s.doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    let reopened = query(&loaded, json!({"query": "feature", "uid": at_second}));
    assert_eq!(
        reopened["def"]["profiles"][0]["link"]["source"],
        json!(second.to_string()),
        "{reopened}"
    );
    assert_eq!(loaded.status(at_second), Some(&FeatureStatus::Ok));
    assert_box(design_box(&loaded, at_second), before, "reopened");

    // Support:2 deleted: the feature picked there fails and says why,
    // without taking another occurrence of Support in its place.
    s.doc.delete_occurrence(second).unwrap();
    let error = failure(&s.doc, at_second);
    assert!(
        error.contains("the occurrence the profiles were picked at is no longer in the design"),
        "{error}"
    );
    assert_eq!(s.doc.status(at_nested), Some(&FeatureStatus::Ok));
}

#[test]
fn a_policy_that_refuses_references_refuses_the_pick() {
    let mut s = screenshot();
    let source = s.support_occurrence.to_string();
    let picked = s.extrude(&source);
    s.doc
        .set_policy(
            s.avant,
            Policy {
                reference_others: false,
                ..Policy::GENERAL
            },
        )
        .unwrap();
    let error = rejected(
        &mut s.doc,
        json!({"cmd": "add_feature", "def": picked.clone()}),
    );
    assert!(
        error.contains("cannot reference geometry of Support"),
        "{error}"
    );
    s.doc.set_policy(s.avant, Policy::GENERAL).unwrap();
    s.doc
        .set_policy(
            s.support,
            Policy {
                references_from_others: false,
                ..Policy::GENERAL
            },
        )
        .unwrap();
    let error = rejected(&mut s.doc, json!({"cmd": "add_feature", "def": picked}));
    assert!(
        error.contains("cannot reference geometry of Support"),
        "{error}"
    );
    // Regions of one sketch picked at two places are refused in words.
    s.doc.set_policy(s.support, Policy::GENERAL).unwrap();
    let second = s
        .doc
        .add_occurrence(s.support, ComponentUid::ROOT, support_at([0.0, -40.0, 3.0]))
        .unwrap();
    let mut mixed = s.extrude(&source);
    mixed["profiles"][1]["link"] = s.link(&second.to_string());
    let error = rejected(&mut s.doc, json!({"cmd": "add_feature", "def": mixed}));
    assert!(
        error.contains("the profiles of one sketch must be picked at one place of the design"),
        "{error}"
    );
}

#[test]
fn a_loft_section_and_a_sheet_face_take_another_components_regions() {
    let mut s = screenshot();
    let source = s.support_occurrence.to_string();
    // A second sketch of Support, 30 mm above Sketch1, with a square.
    s.doc.activate_component(s.support).unwrap();
    let plane = s
        .doc
        .add_feature(
            &def(json!({"type": "construction_plane",
                        "definition": {"type": "offset", "plane": "xy", "distance": 30}})),
            None,
        )
        .unwrap()
        .uid;
    let upper = s
        .doc
        .add_sketch(SketchPlane::Construction(plane))
        .unwrap()
        .uid;
    let upper_region = s
        .doc
        .add_rectangle(upper, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region
        .to_string();
    s.doc.activate_component(s.avant).unwrap();
    let link = s.link(&source);
    let loft = |linked: bool| {
        let mut sections = json!([
            {"type": "profile", "sketch": s.sketch, "region": s.regions[0]},
            {"type": "profile", "sketch": upper, "region": upper_region}]);
        if linked {
            for section in sections.as_array_mut().unwrap() {
                section["link"] = link.clone();
            }
        }
        json!({"type": "loft", "sections": sections, "operation": "new_body"})
    };
    let error = rejected(
        &mut s.doc,
        json!({"cmd": "add_feature", "def": loft(false)}),
    );
    assert!(
        error.contains("a feature of Avant cannot use it"),
        "{error}"
    );
    let lofted = add(&mut s.doc, loft(true));
    assert_eq!(s.doc.status(lofted), Some(&FeatureStatus::Ok));
    let feature = query(&s.doc, json!({"query": "feature", "uid": lofted}));
    assert_eq!(
        feature["component"],
        json!(s.avant.to_string()),
        "{feature}"
    );
    assert_eq!(feature["def"]["sections"][0]["link"], link, "{feature}");
    // The sections lie where the design shows Support's sketches.
    let sections: Vec<[f64; 3]> = s
        .doc
        .kernel()
        .loft_frames
        .borrow()
        .iter()
        .rfind(|(feature, _)| *feature == lofted)
        .map(|(_, frames)| frames.iter().map(|f| avant_at().apply_point(f.origin)))
        .expect("the loft reached the kernel")
        .collect();
    assert_eq!(sections.len(), 2, "{sections:?}");
    for (at, z) in sections.iter().zip([7.0, 37.0]) {
        assert!(
            (0..3).all(|i| (at[i] - [100.0, 0.0, z][i]).abs() < 1e-6),
            "{sections:?}"
        );
    }

    // Sheet Face: Avant's rules, Support's square as the panel, 1 thick.
    let rules = add(
        &mut s.doc,
        json!({"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
               "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
               "bend_relief": {"type": "round", "width": 1, "depth": 3},
               "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}),
    );
    let face = add(
        &mut s.doc,
        json!({"type": "sheet_face", "rules": rules,
               "profiles": [{"sketch": s.sketch, "region": s.regions[0], "link": link}]}),
    );
    assert_eq!(s.doc.status(face), Some(&FeatureStatus::Ok));
    // Support's square 0..10 x 0..10 is the design's x 90..100, y 0..10;
    // the panel is 1 thick across the sketch's plane (z = 7), on one side
    // of it.
    let (lo, hi) = design_box(&s.doc, face);
    assert!(
        (lo[0] - 90.0).abs() < 1e-6 && (hi[0] - 100.0).abs() < 1e-6,
        "{lo:?} {hi:?}"
    );
    assert!(
        lo[1].abs() < 1e-6 && (hi[1] - 10.0).abs() < 1e-6,
        "{lo:?} {hi:?}"
    );
    assert!((hi[2] - lo[2] - 1.0).abs() < 1e-6, "{lo:?} {hi:?}");
    assert!(
        (lo[2] - 7.0).abs() < 1e-6 || (hi[2] - 7.0).abs() < 1e-6,
        "{lo:?} {hi:?}"
    );
}
