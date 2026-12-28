// SPDX-License-Identifier: MIT
//! Components in Rectangular, Circular and Path Pattern and Mirror, and
//! fastener sets that follow a pattern of holes (mitcad#3111): the copies
//! are occurrences of the same component, placed by the command's
//! directions, axis, path or plane (also picked on other occurrences) or at
//! the instances of the pattern they follow, and keep their identities. A
//! mirrored copy is turned about the plane through the centre of its
//! contents and fills the box its mirror image fills (mitcad#5135); a
//! mirror saved before keeps its copy until it is edited. A component
//! symmetric about none of its own planes gets a mirrored component of its
//! own, its exact mirror image (mitcad#5521); a mirrored assembly follows
//! moves inside its source, and a mirrored component deleted by hand stays
//! deleted (mitcad#5590).

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use mitcad_model_commands::prelude::*;
use serde_json::{Value, json};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(
        &doc.command(&value.to_string())
            .unwrap_or_else(|e| panic!("{value}: {e}")),
    )
    .unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

fn box_at(corner: [f64; 2], size: [f64; 3]) -> Value {
    json!({"type":"box", "plane":"xy", "corner":corner, "length":size[0],
        "width":size[1], "height":size[2], "operation":"new_body"})
}

/// A component with one 10 x 10 x 10 box at its origin, placed at `at` in
/// the root; the root active again.
fn make_part(
    doc: &mut Document<MockKernel>,
    name: &str,
    at: Transform,
) -> (ComponentUid, OccurrenceUid, BodyUid) {
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (component, occurrence) = doc.create_component(Some(name), at, true).unwrap();
    let body = BodyUid::new(add(doc, box_at([0.0, 0.0], [10.0, 10.0, 10.0])), 0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    (component, occurrence, body)
}

fn turn(angle: f64) -> Transform {
    Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], angle).unwrap()
}

/// Where the component's instances are, sorted by their places.
fn placed(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<Transform> {
    let mut out: Vec<Transform> = doc
        .instances()
        .into_iter()
        .filter(|i| i.component == component)
        .map(|i| i.transform)
        .collect();
    out.sort_by(|a, b| {
        let key = |t: &Transform| t.translation.map(|v| (v * 1e6).round() as i64);
        key(a).cmp(&key(b))
    });
    out
}

fn near(found: [f64; 3], wanted: [f64; 3]) -> bool {
    found.iter().zip(&wanted).all(|(a, b)| (a - b).abs() < 1e-6)
}

fn places(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<[f64; 3]> {
    placed(doc, component)
        .into_iter()
        .map(|t| t.translation.map(|v| (v * 1e6).round() / 1e6))
        .collect()
}

fn assert_places(doc: &Document<MockKernel>, component: ComponentUid, wanted: &[[f64; 3]]) {
    let found = places(doc, component);
    let mut wanted = wanted.to_vec();
    wanted.sort_by(|a, b| {
        let key = |t: &[f64; 3]| t.map(|v| (v * 1e6).round() as i64);
        key(a).cmp(&key(b))
    });
    assert_eq!(found.len(), wanted.len(), "{found:?} != {wanted:?}");
    for (f, w) in found.iter().zip(&wanted) {
        assert!(near(*f, *w), "{found:?} != {wanted:?}");
    }
}

/// The occurrence whose instance is at `at`.
fn occurrence_at(
    doc: &Document<MockKernel>,
    component: ComponentUid,
    at: [f64; 3],
) -> OccurrenceUid {
    doc.instances()
        .into_iter()
        .find(|i| i.component == component && near(i.transform.translation, at))
        .and_then(|i| i.path.last().copied())
        .unwrap_or_else(|| panic!("no instance at {at:?}"))
}

fn failed(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid) {
        Some(FeatureStatus::Failed(error)) => error.to_string(),
        other => panic!("{uid} did not fail: {other:?}"),
    }
}

fn rectangular(occurrences: &[OccurrenceUid], extra: Value) -> Value {
    let paths: Vec<String> = occurrences.iter().map(ToString::to_string).collect();
    let mut value = json!({"type":"rectangular_pattern",
        "objects":{"type":"components","occurrences":paths},
        "direction1":{"axis":"x","quantity":3,"distance":40},
        "distance_type":"extent"});
    for (key, field) in extra.as_object().unwrap() {
        value[key] = field.clone();
    }
    value
}

#[test]
fn rectangular_pattern_of_a_component_places_shared_occurrences_and_keeps_their_ids() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source, body) = make_part(&mut doc, "Part", Transform::IDENTITY);
    // Quantity 3 over a 40 mm extent: the original and two occurrences at
    // 20 mm steps, the same component (no new bodies).
    let uid = add(&mut doc, rectangular(&[source], json!({})));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(
        doc.bodies().len(),
        1,
        "the copies share the component's body"
    );
    assert_places(&doc, part, &[[0.0; 3], [20.0, 0.0, 0.0], [40.0, 0.0, 0.0]]);
    let first = occurrence_at(&doc, part, [20.0, 0.0, 0.0]);
    // A second direction makes a grid; the copies already made keep their
    // occurrences.
    doc.edit_feature(
        uid,
        &def(rectangular(
            &[source],
            json!({"direction2":{"axis":"y","quantity":2,"distance":15}}),
        )),
    )
    .unwrap();
    assert_places(
        &doc,
        part,
        &[
            [0.0; 3],
            [20.0, 0.0, 0.0],
            [40.0, 0.0, 0.0],
            [0.0, 15.0, 0.0],
            [20.0, 15.0, 0.0],
            [40.0, 15.0, 0.0],
        ],
    );
    assert_eq!(occurrence_at(&doc, part, [20.0, 0.0, 0.0]), first);
    // Editing the source component changes every copy.
    doc.edit_feature(body.feature, &def(box_at([0.0, 0.0], [10.0, 10.0, 25.0])))
        .unwrap();
    assert_eq!(placed(&doc, part).len(), 6);
    assert_eq!(
        doc.body_shape(body).unwrap().bounds.unwrap().max,
        [10.0, 10.0, 25.0]
    );
    // Reopened, the pattern and its occurrences are the same.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.instances(), doc.instances());
    assert_eq!(occurrence_at(&reopened, part, [20.0, 0.0, 0.0]), first);
    // A suppressed instance leaves its copy out.
    doc.edit_feature(
        uid,
        &def(rectangular(
            &[source],
            json!({"direction2":{"axis":"y","quantity":2,"distance":15},
                   "suppressed_elements":[4]}),
        )),
    )
    .unwrap();
    assert_eq!(placed(&doc, part).len(), 5);
    assert!(
        !places(&doc, part)
            .iter()
            .any(|p| near(*p, [20.0, 15.0, 0.0]))
    );
}

#[test]
fn a_quantity_parameter_changes_the_copies_of_components() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source, _) = make_part(&mut doc, "Part", Transform::IDENTITY);
    command(
        &mut doc,
        json!({"cmd":"add_parameter","name":"count","expression":"3","unit":""}),
    );
    add(
        &mut doc,
        rectangular(
            &[source],
            json!({"direction1":{"axis":"x","quantity":"count","distance":10},
                   "distance_type":"spacing"}),
        ),
    );
    assert_eq!(placed(&doc, part).len(), 3);
    doc.set_parameter("count", 5.0).unwrap();
    assert_places(
        &doc,
        part,
        &[
            [0.0; 3],
            [10.0, 0.0, 0.0],
            [20.0, 0.0, 0.0],
            [30.0, 0.0, 0.0],
            [40.0, 0.0, 0.0],
        ],
    );
    doc.set_parameter("count", 2.0).unwrap();
    assert_eq!(placed(&doc, part).len(), 2);
}

#[test]
fn a_direction_on_a_rotated_sibling_occurrence_is_carried_into_the_assembly() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source, _) = make_part(&mut doc, "Part", Transform::IDENTITY);
    // A rail turned a quarter round Z: its own X axis runs along the
    // design's Y.
    let (_, rail) = doc
        .create_component(
            Some("Rail"),
            Transform::translation([100.0, 0.0, 0.0]).after(&turn(FRAC_PI_2)),
            true,
        )
        .unwrap();
    let axis = add(
        &mut doc,
        json!({"type":"construction_axis",
               "definition":{"type":"fixed","origin":[0,0,0],"direction":[1,0,0]}}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let uid = add(
        &mut doc,
        rectangular(
            &[source],
            json!({"direction1":{"axis":axis.to_string(),"occurrence":rail.to_string(),
                                 "quantity":3,"distance":20},
                   "distance_type":"spacing"}),
        ),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_places(&doc, part, &[[0.0; 3], [0.0, 20.0, 0.0], [0.0, 40.0, 0.0]]);
    // The rail turned half a turn: its X axis along the design's −X.
    doc.set_occurrence_transform(rail, turn(PI), false).unwrap();
    assert_places(
        &doc,
        part,
        &[[0.0; 3], [-20.0, 0.0, 0.0], [-40.0, 0.0, 0.0]],
    );
}

#[test]
fn a_missing_source_fails_in_words_without_stale_copies() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source, _) = make_part(&mut doc, "Part", Transform::IDENTITY);
    let uid = add(&mut doc, rectangular(&[source], json!({})));
    assert_eq!(placed(&doc, part).len(), 3);
    doc.delete_occurrence(source).unwrap();
    let message = failed(&doc, uid);
    assert!(message.contains("no longer in the design"), "{message}");
    assert!(placed(&doc, part).is_empty(), "no stale copies");
    command(&mut doc, json!({"cmd":"undo"}));
    assert_eq!(placed(&doc, part).len(), 3);
}

#[test]
fn circular_pattern_of_a_component_turns_occurrences_about_an_assembly_axis() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source, _) = make_part(&mut doc, "Part", Transform::translation([50.0, 0.0, 0.0]));
    let uid = add(
        &mut doc,
        json!({"type":"circular_pattern",
               "objects":{"type":"components","occurrences":[source.to_string()]},
               "axis":"z", "quantity":6, "angle":TAU}),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let found = placed(&doc, part);
    assert_eq!(found.len(), 6);
    for k in 0..6 {
        let angle = f64::from(k) * TAU / 6.0;
        let at = [50.0 * angle.cos(), 50.0 * angle.sin(), 0.0];
        let copy = found
            .iter()
            .find(|t| near(t.translation, at))
            .unwrap_or_else(|| panic!("no copy at {at:?}: {found:?}"));
        // Turned with its place.
        let x = [copy.linear[0][0], copy.linear[1][0], copy.linear[2][0]];
        assert!(near(x, [angle.cos(), angle.sin(), 0.0]), "{copy:?}");
    }
}

#[test]
fn path_pattern_of_a_component_places_occurrences_along_a_sketch() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source, _) = make_part(&mut doc, "Part", Transform::IDENTITY);
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    doc.add_rectangle(sketch, [0.0, 0.0], &num(60.0), &num(40.0))
        .unwrap();
    // Along the rectangle's first line, (0, 0) to (60, 0).
    let uid = add(
        &mut doc,
        json!({"type":"path_pattern",
               "objects":{"type":"components","occurrences":[source.to_string()]},
               "path":{"type":"sketch_curve","sketch":sketch.to_string(),"curve":"c1"},
               "quantity":3, "distance":60, "distance_type":"extent"}),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_places(&doc, part, &[[0.0; 3], [30.0, 0.0, 0.0], [60.0, 0.0, 0.0]]);
}

/// Pattern on Path of a component whose path is a sketch of another placed
/// component (mitcad#3461): the steps along the path are worked out in that
/// component's coordinates and carried into the design through its
/// occurrence, turned with it.
#[test]
fn a_path_on_a_rotated_sibling_occurrence_is_carried_into_the_assembly() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source, _) = make_part(&mut doc, "Part", Transform::translation([5.0, 5.0, 0.0]));
    // A rail at (100, 0, 0) turned a quarter round Z, with a sketch on its
    // own XY plane: a 60 x 40 rectangle whose first line runs from (0, 0)
    // to (60, 0) along the rail's X, the design's Y.
    let (_, rail) = doc
        .create_component(
            Some("Rail"),
            Transform::translation([100.0, 0.0, 0.0]).after(&turn(FRAC_PI_2)),
            true,
        )
        .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    doc.add_rectangle(sketch, [0.0, 0.0], &num(60.0), &num(40.0))
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let definition = |occurrence: Option<OccurrenceUid>| {
        let mut value = json!({"type":"path_pattern",
               "objects":{"type":"components","occurrences":[source.to_string()]},
               "path":{"type":"sketch_curve","sketch":sketch.to_string(),"curve":"c1"},
               "quantity":3, "distance":60, "distance_type":"extent"});
        if let Some(occurrence) = occurrence {
            value["path_occurrence"] = json!(occurrence.to_string());
        }
        value
    };
    // The rail's sketch without the occurrence it is picked on is not
    // geometry of the design's root.
    let error = doc
        .add_feature(&def(definition(None)), None)
        .unwrap_err()
        .to_string();
    assert!(error.contains("not geometry of the component"), "{error}");
    let uid = add(&mut doc, definition(Some(rail)));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    // Steps of 30 mm along the rail's X: the design's Y from the source.
    assert_places(
        &doc,
        part,
        &[[5.0, 5.0, 0.0], [5.0, 35.0, 0.0], [5.0, 65.0, 0.0]],
    );
    // Moved along a straight path, not turned.
    for copy in placed(&doc, part) {
        for (row, wanted) in copy.linear.iter().zip(&Transform::IDENTITY.linear) {
            assert!(near(*row, *wanted), "{copy:?}");
        }
    }
    let second = occurrence_at(&doc, part, [5.0, 35.0, 0.0]);
    // The rail turned half a turn about the design's origin: its X along
    // the design's −X, the copies with it, keeping their occurrences.
    doc.set_occurrence_transform(rail, turn(PI), false).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_places(
        &doc,
        part,
        &[[5.0, 5.0, 0.0], [-25.0, 5.0, 0.0], [-55.0, 5.0, 0.0]],
    );
    assert_eq!(occurrence_at(&doc, part, [-25.0, 5.0, 0.0]), second);
    // A 40 mm extent: 20 mm steps along the turned rail.
    doc.edit_feature(
        uid,
        &def(json!({"type":"path_pattern",
               "objects":{"type":"components","occurrences":[source.to_string()]},
               "path":{"type":"sketch_curve","sketch":sketch.to_string(),"curve":"c1"},
               "path_occurrence":rail.to_string(),
               "quantity":3, "distance":40, "distance_type":"extent"})),
    )
    .unwrap();
    assert_places(
        &doc,
        part,
        &[[5.0, 5.0, 0.0], [-15.0, 5.0, 0.0], [-35.0, 5.0, 0.0]],
    );
    // Reopened, the same.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.instances(), doc.instances());
}

#[test]
fn mirror_of_a_component_places_a_rigid_mirrored_occurrence() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source, _) = make_part(&mut doc, "Part", Transform::translation([20.0, 0.0, 0.0]));
    let uid = add(
        &mut doc,
        json!({"type":"mirror",
               "objects":{"type":"components","occurrences":[source.to_string()]},
               "plane":"yz"}),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let found = placed(&doc, part);
    assert_eq!(found.len(), 2);
    // Where the mirror image stands, the component turned half a turn
    // about Z (reflected in its own plane parallel to XZ through the
    // middle of its box, y = 5, the one at right angles to the mirror
    // plane, mitcad#5135), not mirrored: its box (x 20..30) fills
    // x -30..-20, y 0..10, its origin at (-20, 10, 0).
    let copy = found
        .iter()
        .find(|t| near(t.translation, [-20.0, 10.0, 0.0]))
        .unwrap_or_else(|| panic!("{found:?}"));
    let expected = [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]];
    for (row, wanted) in copy.linear.iter().zip(&expected) {
        assert!(near(*row, *wanted), "{copy:?}");
    }
}

/// A plate (100 x 60 x 10 about its origin) placed at `at`, with a hole at
/// (10, 5) and the pattern of the hole `pattern` (the hole's uid filled
/// in): its occurrence, the hole's uid and the hole pattern's.
fn plate(
    doc: &mut Document<MockKernel>,
    at: Transform,
    pattern: impl Fn(FeatureUid) -> Value,
) -> (OccurrenceUid, FeatureUid, FeatureUid) {
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, occurrence) = doc.create_component(Some("Plate"), at, true).unwrap();
    add(doc, box_at([-30.0, -30.0], [100.0, 60.0, 10.0]));
    let hole = add(
        doc,
        json!({"type":"hole", "placement":{"type":"plane","plane":"xy","points":[[10,5,0]]},
               "diameter":5, "flip":true, "extent":{"type":"distance","depth":10}}),
    );
    let holes = add(doc, pattern(hole));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    (occurrence, hole, holes)
}

fn hole_row(hole: FeatureUid, quantity: u32, spacing: f64, suppressed: &[u32]) -> Value {
    json!({"type":"rectangular_pattern",
           "objects":{"type":"features","features":[hole.to_string()]},
           "direction1":{"axis":"x","quantity":quantity,"distance":spacing},
           "distance_type":"spacing", "suppressed_elements":suppressed})
}

/// A bolt, a washer and a nut at the hole (10, 5) of the plate.
fn fasteners(doc: &mut Document<MockKernel>, at: Transform) -> Vec<(ComponentUid, OccurrenceUid)> {
    ["Bolt", "Washer", "Nut"]
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let lifted = at.after(&Transform::translation([10.0, 5.0, 4.0 * i as f64]));
            let (component, occurrence, _) = make_part(doc, name, lifted);
            (component, occurrence)
        })
        .collect()
}

fn following(
    set: &[(ComponentUid, OccurrenceUid)],
    holes: FeatureUid,
    plate: OccurrenceUid,
) -> Value {
    let paths: Vec<String> = set.iter().map(|(_, o)| o.to_string()).collect();
    json!({"type":"rectangular_pattern",
           "objects":{"type":"components","occurrences":paths},
           "direction1":{"axis":"x","quantity":2,"distance":20},
           "distance_type":"spacing",
           "follow":{"feature":holes.to_string(),"occurrence":plate.to_string()}})
}

#[test]
fn a_fastener_set_follows_a_rectangular_pattern_of_holes() {
    let mut doc = Document::new(MockKernel::default());
    let (plate_at, hole, holes) = plate(&mut doc, Transform::IDENTITY, |hole| {
        hole_row(hole, 3, 20.0, &[])
    });
    let set = fasteners(&mut doc, Transform::IDENTITY);
    let uid = add(&mut doc, following(&set, holes, plate_at));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let (bolt, _) = set[0];
    let (nut, _) = set[2];
    // At the two other holes, none on the original set.
    assert_places(
        &doc,
        bolt,
        &[[10.0, 5.0, 0.0], [30.0, 5.0, 0.0], [50.0, 5.0, 0.0]],
    );
    assert_places(
        &doc,
        nut,
        &[[10.0, 5.0, 8.0], [30.0, 5.0, 8.0], [50.0, 5.0, 8.0]],
    );
    let second = occurrence_at(&doc, bolt, [30.0, 5.0, 0.0]);
    // The hole pattern's spacing and quantity: the sets move and are added.
    doc.edit_feature(holes, &def(hole_row(hole, 4, 15.0, &[])))
        .unwrap();
    assert_places(
        &doc,
        bolt,
        &[
            [10.0, 5.0, 0.0],
            [25.0, 5.0, 0.0],
            [40.0, 5.0, 0.0],
            [55.0, 5.0, 0.0],
        ],
    );
    assert_eq!(occurrence_at(&doc, bolt, [25.0, 5.0, 0.0]), second);
    // A suppressed hole loses its set.
    doc.edit_feature(holes, &def(hole_row(hole, 4, 15.0, &[2])))
        .unwrap();
    assert_places(
        &doc,
        bolt,
        &[[10.0, 5.0, 0.0], [25.0, 5.0, 0.0], [55.0, 5.0, 0.0]],
    );
    // The plate turned in the assembly, the set at its first hole with it:
    // the copies stay in their holes.
    let quarter = turn(FRAC_PI_2);
    doc.set_occurrence_transform(plate_at, quarter, false)
        .unwrap();
    for (i, (_, occurrence)) in set.iter().enumerate() {
        let at = quarter.after(&Transform::translation([10.0, 5.0, 4.0 * i as f64]));
        doc.set_occurrence_transform(*occurrence, at, false)
            .unwrap();
    }
    assert_places(
        &doc,
        bolt,
        &[[-5.0, 10.0, 0.0], [-5.0, 25.0, 0.0], [-5.0, 55.0, 0.0]],
    );
    // Reopened, the same.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.instances(), doc.instances());
    // The hole pattern removed: a plain message, no copies left.
    doc.delete_feature(holes, false).unwrap();
    let message = failed(&doc, uid);
    assert!(message.contains("no longer in the design"), "{message}");
    assert_eq!(placed(&doc, bolt).len(), 1);
    command(&mut doc, json!({"cmd":"undo"}));
    assert_eq!(placed(&doc, bolt).len(), 3);
}

#[test]
fn a_fastener_set_follows_a_circular_pattern_of_holes() {
    let mut doc = Document::new(MockKernel::default());
    let circle = |quantity: u32| {
        move |hole: FeatureUid| {
            json!({"type":"circular_pattern",
                   "objects":{"type":"features","features":[hole.to_string()]},
                   "axis":"z", "quantity":quantity, "angle":TAU})
        }
    };
    let (plate_at, hole, holes) = plate(&mut doc, Transform::IDENTITY, circle(4));
    let set = fasteners(&mut doc, Transform::IDENTITY);
    let uid = add(&mut doc, following(&set, holes, plate_at));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let (bolt, _) = set[0];
    // (10, 5) turned by quarters about Z.
    assert_places(
        &doc,
        bolt,
        &[
            [10.0, 5.0, 0.0],
            [-5.0, 10.0, 0.0],
            [-10.0, -5.0, 0.0],
            [5.0, -10.0, 0.0],
        ],
    );
    // Turned with their holes.
    let copy = placed(&doc, bolt)
        .into_iter()
        .find(|t| near(t.translation, [-5.0, 10.0, 0.0]))
        .unwrap();
    assert!(
        near([copy.linear[0][0], copy.linear[1][0], 0.0], [0.0, 1.0, 0.0]),
        "{copy:?}"
    );
    // Six holes: six sets.
    doc.edit_feature(holes, &def(circle(6)(hole))).unwrap();
    assert_eq!(placed(&doc, bolt).len(), 6);
    doc.delete_feature(holes, false).unwrap();
    assert!(failed(&doc, uid).contains("no longer in the design"));
    assert_eq!(placed(&doc, bolt).len(), 1);
}

#[test]
fn patterns_of_components_refuse_what_only_bodies_and_features_take() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source, body) = make_part(&mut doc, "Part", Transform::IDENTITY);
    for (extra, words) in [
        (json!({"scale":2}), "scaled"),
        (json!({"combine":true}), "joined"),
    ] {
        let error = doc
            .add_feature(&def(rectangular(&[source], extra)), None)
            .unwrap_err()
            .to_string();
        assert!(error.contains(words), "{error}");
    }
    // A pattern of bodies takes no occurrence of its own references.
    doc.activate_component(part).unwrap();
    let error = doc
        .add_feature(
            &def(json!({"type":"rectangular_pattern",
                "objects":{"type":"bodies","bodies":[body.to_string()]},
                "direction1":{"axis":"x","quantity":2,"distance":20,"occurrence":source.to_string()},
                "distance_type":"spacing"})),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("patterns of components"), "{error}");
}

// Mirror of Components about the centre of the contents (mitcad#5135).

/// A box from `min` to `max` in a component's coordinates.
type Bounds = ([f64; 3], [f64; 3]);

/// `local` placed by `t`: the box around its placed corners.
fn placed_box(t: &Transform, local: Bounds) -> Bounds {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for i in 0..8 {
        let corner: [f64; 3] = std::array::from_fn(|k| {
            if i & (1 << k) == 0 {
                local.0[k]
            } else {
                local.1[k]
            }
        });
        let p = t.apply_point(corner);
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    (min, max)
}

fn assert_box(found: Bounds, wanted: Bounds, what: &str) {
    assert!(
        near(found.0, wanted.0) && near(found.1, wanted.1),
        "{what}: {found:?} != {wanted:?}"
    );
}

/// A component placed at `at` in the active component, with a box of
/// `size` from `corner` (on its XY plane, z from 0) for each of `boxes`:
/// its occurrence and the boxes' features. The component active before
/// is active again.
fn part_with_boxes(
    doc: &mut Document<MockKernel>,
    name: &str,
    at: Transform,
    boxes: &[([f64; 2], [f64; 3])],
) -> (ComponentUid, OccurrenceUid, Vec<FeatureUid>) {
    let parent = doc.active_component();
    let (component, occurrence) = doc.create_component(Some(name), at, true).unwrap();
    let features = boxes
        .iter()
        .map(|(corner, size)| add(doc, box_at(*corner, *size)))
        .collect();
    doc.activate_component(parent).unwrap();
    (component, occurrence, features)
}

/// The transform of the instance of `body` the occurrence path ending in
/// `occurrence` shows; with `other`, of the instance of `body` whose path
/// ends elsewhere (the mirror's copy).
fn instance_of(
    doc: &Document<MockKernel>,
    body: BodyUid,
    occurrence: OccurrenceUid,
    other: bool,
) -> Transform {
    let found: Vec<Transform> = doc
        .instances()
        .into_iter()
        .filter(|i| i.body == body && (i.path.last() == Some(&occurrence)) != other)
        .map(|i| i.transform)
        .collect();
    assert_eq!(found.len(), 1, "{body} at {occurrence} (other: {other})");
    found[0]
}

fn mirror_of(source: OccurrenceUid, plane: &str, extra: Value) -> Value {
    let mut value = json!({"type":"mirror",
        "objects":{"type":"components","occurrences":[source.to_string()]},
        "plane":plane});
    for (key, field) in extra.as_object().unwrap() {
        value[key] = field.clone();
    }
    value
}

/// The box a body of the reported design's kind fills: 5 x 5 x 5 at x
/// 10..15, y 14..19 of its component, well off its origin.
const OFF: ([f64; 2], [f64; 3]) = ([10.0, 14.0], [5.0, 5.0, 5.0]);
const OFF_BOX: Bounds = ([10.0, 14.0, 0.0], [15.0, 19.0, 5.0]);

#[test]
fn mirror_of_a_component_off_its_origin_fills_the_mirror_images_box() {
    // As reported: a component at the parent's origin whose contents lie
    // at x 10..15, y 14..19, mirrored in YZ, comes out at x -15..-10, the
    // same y and z (not at y -19..-14, as when it was turned about its
    // origin plane); in XY and XZ likewise, and turned or moved sources
    // too.
    let quarter = Transform::translation([30.0, -5.0, 2.0]).after(&turn(FRAC_PI_2));
    for (at, plane, normal) in [
        (Transform::IDENTITY, "yz", [1.0, 0.0, 0.0]),
        (Transform::IDENTITY, "xy", [0.0, 0.0, 1.0]),
        (Transform::IDENTITY, "xz", [0.0, 1.0, 0.0]),
        (quarter, "yz", [1.0, 0.0, 0.0]),
        (quarter, "xz", [0.0, 1.0, 0.0]),
    ] {
        let mut doc = Document::new(MockKernel::default());
        let (_, source, features) = part_with_boxes(&mut doc, "Part", at, &[OFF]);
        let uid = add(&mut doc, mirror_of(source, plane, json!({})));
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{plane}");
        let body = BodyUid::new(features[0], 0);
        let original = placed_box(&instance_of(&doc, body, source, false), OFF_BOX);
        let image = placed_box(&Transform::mirror([0.0; 3], normal).unwrap(), original);
        let copy = instance_of(&doc, body, source, true);
        assert!(copy.is_rigid(), "{plane}: {copy:?}");
        assert_box(placed_box(&copy, OFF_BOX), image, plane);
    }
    // The reported case in numbers.
    let mut doc = Document::new(MockKernel::default());
    let (_, source, features) = part_with_boxes(&mut doc, "Part", Transform::IDENTITY, &[OFF]);
    add(&mut doc, mirror_of(source, "yz", json!({})));
    let copy = instance_of(&doc, BodyUid::new(features[0], 0), source, true);
    assert_box(
        placed_box(&copy, OFF_BOX),
        ([-15.0, 14.0, 0.0], [-10.0, 19.0, 5.0]),
        "reported",
    );
    // A plane of another component: a wall's YZ plane at x = 100.
    let (_, wall, _) = part_with_boxes(
        &mut doc,
        "Wall",
        Transform::translation([100.0, 0.0, 0.0]),
        &[([0.0, 0.0], [1.0, 1.0, 1.0])],
    );
    let (_, source, features) = part_with_boxes(
        &mut doc,
        "Other",
        Transform::translation([0.0, 30.0, 0.0]),
        &[OFF],
    );
    let uid = add(
        &mut doc,
        mirror_of(source, "yz", json!({"plane_occurrence": wall.to_string()})),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let copy = instance_of(&doc, BodyUid::new(features[0], 0), source, true);
    assert_box(
        placed_box(&copy, OFF_BOX),
        ([185.0, 44.0, 0.0], [190.0, 49.0, 5.0]),
        "a wall's plane",
    );
}

#[test]
fn a_component_symmetric_about_its_middle_is_its_exact_mirror_image() {
    // Two boxes side by side along X (not symmetric about any plane
    // across X), both at y 14..19: symmetric about y = 16.5 through the
    // middle of the contents, not about the component's XZ plane. Mirrored
    // in YZ each box lands on its own mirror image.
    let mut doc = Document::new(MockKernel::default());
    let boxes = [
        ([10.0, 14.0], [2.0, 5.0, 5.0]),
        ([13.0, 14.0], [7.0, 5.0, 3.0]),
    ];
    let (_, source, features) = part_with_boxes(
        &mut doc,
        "Part",
        Transform::translation([0.0, 0.0, 4.0]),
        &boxes,
    );
    let uid = add(&mut doc, mirror_of(source, "yz", json!({})));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let mirror = Transform::mirror([0.0; 3], [1.0, 0.0, 0.0]).unwrap();
    for (feature, (corner, size)) in features.iter().zip(&boxes) {
        let local: Bounds = (
            [corner[0], corner[1], 0.0],
            [corner[0] + size[0], corner[1] + size[1], size[2]],
        );
        let body = BodyUid::new(*feature, 0);
        let original = placed_box(&instance_of(&doc, body, source, false), local);
        let copy = instance_of(&doc, body, source, true);
        assert_box(
            placed_box(&copy, local),
            placed_box(&mirror, original),
            &format!("{feature}"),
        );
    }
}

#[test]
fn a_mirrored_copy_follows_its_contents_and_an_assemblys_occurrences() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source, features) = part_with_boxes(&mut doc, "Part", Transform::IDENTITY, &[OFF]);
    let uid = add(&mut doc, mirror_of(source, "yz", json!({})));
    let body = BodyUid::new(features[0], 0);
    // The box moved to y 24..29 in its component: the copy follows, as the
    // mirror image would.
    doc.activate_component(part).unwrap();
    doc.edit_feature(features[0], &def(box_at([10.0, 24.0], [5.0, 5.0, 5.0])))
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let moved: Bounds = ([10.0, 24.0, 0.0], [15.0, 29.0, 5.0]);
    assert_box(
        placed_box(&instance_of(&doc, body, source, true), moved),
        ([-15.0, 24.0, 0.0], [-10.0, 29.0, 5.0]),
        "followed",
    );
    // An assembly with no bodies of its own: the middle of its
    // occurrences' bodies.
    let (assembly, holder) = doc
        .create_component(Some("Assembly"), Transform::IDENTITY, true)
        .unwrap();
    let (_, inner, features) = part_with_boxes(
        &mut doc,
        "Inner",
        Transform::translation([0.0, 10.0, 0.0]),
        &[OFF],
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let uid = add(&mut doc, mirror_of(holder, "yz", json!({})));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let found: Vec<Transform> = doc
        .instances()
        .into_iter()
        .filter(|i| i.body == BodyUid::new(features[0], 0) && i.path.first() != Some(&holder))
        .map(|i| i.transform)
        .collect();
    assert_eq!(found.len(), 1, "{assembly}'s copy of {inner}");
    assert_box(
        placed_box(&found[0], OFF_BOX),
        ([-15.0, 24.0, 0.0], [-10.0, 29.0, 5.0]),
        "an assembly",
    );
}

#[test]
fn a_mirror_of_components_saved_before_keeps_its_copy_until_edited() {
    let mut doc = Document::new(MockKernel::default());
    let (_, source, features) = part_with_boxes(&mut doc, "Part", Transform::IDENTITY, &[OFF]);
    let definition = mirror_of(source, "yz", json!({}));
    let uid = add(&mut doc, definition.clone());
    let body = BodyUid::new(features[0], 0);
    let now = ([-15.0, 14.0, 0.0], [-10.0, 19.0, 5.0]);
    let before = ([-15.0, -19.0, 0.0], [-10.0, -14.0, 5.0]);
    // Saved with the rule; written as a design of an earlier version
    // without it.
    let mut saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let mirror = saved["features"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["type"] == "mirror")
        .unwrap();
    assert_eq!(mirror["about_centre"], json!(true), "{mirror}");
    mirror.as_object_mut().unwrap().remove("about_centre");
    let mut opened = Document::from_json(&saved.to_string(), MockKernel::default()).unwrap();
    opened.recompute();
    // As it was: turned about the component's origin plane.
    assert_box(
        placed_box(&instance_of(&opened, body, source, true), OFF_BOX),
        before,
        "opened",
    );
    // Edited (the same definition): the rule now.
    opened.edit_feature(uid, &def(definition)).unwrap();
    assert_eq!(opened.status(uid), Some(&FeatureStatus::Ok));
    assert_box(
        placed_box(&instance_of(&opened, body, source, true), OFF_BOX),
        now,
        "edited",
    );
    // An explicit `false` keeps turning about the origin plane.
    opened
        .edit_feature(
            uid,
            &def(mirror_of(source, "yz", json!({"about_centre": false}))),
        )
        .unwrap();
    assert_box(
        placed_box(&instance_of(&opened, body, source, true), OFF_BOX),
        before,
        "false",
    );
    // A mirror of bodies keeps no flag.
    let mut doc = Document::new(MockKernel::default());
    let (part, _, features) = part_with_boxes(&mut doc, "Part", Transform::IDENTITY, &[OFF]);
    doc.activate_component(part).unwrap();
    let bodies = add(
        &mut doc,
        json!({"type":"mirror",
               "objects":{"type":"bodies","bodies":[BodyUid::new(features[0], 0).to_string()]},
               "plane":"yz"}),
    );
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let mirror = saved["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(bodies.to_string()))
        .unwrap();
    assert!(mirror.get("about_centre").is_none(), "{mirror}");
}

// Mirror of Components in the component's own plane of symmetry
// (mitcad#5446).

/// An L of two 5 mm boxes, as a flat plate of the reported design's kind:
/// x 10..20, y 14..16 and x 10..12, y 16..22, both z 0..5. Symmetric
/// about its own Z mid-plane through the middle of its contents (z = 2.5)
/// only, not about the planes across X or Y there.
const ELL: [([f64; 2], [f64; 3]); 2] = [
    ([10.0, 14.0], [10.0, 2.0, 5.0]),
    ([10.0, 16.0], [2.0, 6.0, 5.0]),
];

/// A box of `ELL` in its component's coordinates.
fn ell_box((corner, size): ([f64; 2], [f64; 3])) -> Bounds {
    (
        [corner[0], corner[1], 0.0],
        [corner[0] + size[0], corner[1] + size[1], size[2]],
    )
}

#[test]
fn a_component_symmetric_about_one_own_plane_mirrors_to_its_exact_image() {
    // Mirrored in XY, YZ and XZ, at the origin and moved and turned a
    // quarter about Z: each box of the copy fills its own mirror image
    // (the copy reflected in the L's Z mid-plane), not a half turn of it
    // (reflected in its plane at right angles to the mirror plane, the
    // rule before, which the L is not symmetric about).
    let quarter = Transform::translation([30.0, -5.0, 2.0]).after(&turn(FRAC_PI_2));
    for (at, plane, normal) in [
        (Transform::IDENTITY, "xy", [0.0, 0.0, 1.0]),
        (Transform::IDENTITY, "yz", [1.0, 0.0, 0.0]),
        (Transform::IDENTITY, "xz", [0.0, 1.0, 0.0]),
        (quarter, "xy", [0.0, 0.0, 1.0]),
        (quarter, "yz", [1.0, 0.0, 0.0]),
        (quarter, "xz", [0.0, 1.0, 0.0]),
    ] {
        let mut doc = Document::new(MockKernel::default());
        let (_, source, features) = part_with_boxes(&mut doc, "Ell", at, &ELL);
        let uid = add(&mut doc, mirror_of(source, plane, json!({})));
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{plane}");
        let mirror = Transform::mirror([0.0; 3], normal).unwrap();
        for (feature, part) in features.iter().zip(ELL) {
            let body = BodyUid::new(*feature, 0);
            let original = placed_box(&instance_of(&doc, body, source, false), ell_box(part));
            let copy = instance_of(&doc, body, source, true);
            assert!(copy.is_rigid(), "{plane}: {copy:?}");
            assert_box(
                placed_box(&copy, ell_box(part)),
                placed_box(&mirror, original),
                &format!("{plane} at {at:?}: {feature}"),
            );
        }
    }
}

#[test]
fn a_plane_the_symmetry_test_cannot_decide_is_passed_over() {
    // mitcad#5459: the kernel cannot class the L's faces about its own X
    // and Y planes (lettering whose letters nearly match across them); the
    // Z mid-plane, tested after them, is still found, and each box of the
    // copy fills its own mirror image in XY, YZ and XZ.
    for (plane, normal) in [
        ("xy", [0.0, 0.0, 1.0]),
        ("yz", [1.0, 0.0, 0.0]),
        ("xz", [0.0, 1.0, 0.0]),
    ] {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel()
            .symmetry_undecided
            .borrow_mut()
            .extend([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
        let (_, source, features) = part_with_boxes(&mut doc, "Ell", Transform::IDENTITY, &ELL);
        let uid = add(&mut doc, mirror_of(source, plane, json!({})));
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{plane}");
        let mirror = Transform::mirror([0.0; 3], normal).unwrap();
        for (feature, part) in features.iter().zip(ELL) {
            let body = BodyUid::new(*feature, 0);
            let original = placed_box(&instance_of(&doc, body, source, false), ell_box(part));
            let copy = instance_of(&doc, body, source, true);
            assert!(copy.is_rigid(), "{plane}: {copy:?}");
            assert_box(
                placed_box(&copy, ell_box(part)),
                placed_box(&mirror, original),
                &format!("{plane}: {feature}"),
            );
        }
    }
}

#[test]
fn a_symmetry_test_the_kernel_cannot_make_keeps_the_rule_before() {
    // The kernel's symmetry test fails: the feature still builds, the L
    // reflected in its plane at right angles to the mirror plane (in YZ
    // its plane across Y through y = 18): its long box at y 20..22, x
    // negated, a half turn of the mirror image.
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().fail.borrow_mut().insert("symmetry_faces");
    let (_, source, features) = part_with_boxes(&mut doc, "Ell", Transform::IDENTITY, &ELL);
    let uid = add(&mut doc, mirror_of(source, "yz", json!({})));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let body = BodyUid::new(features[0], 0);
    assert_box(
        placed_box(&instance_of(&doc, body, source, true), ell_box(ELL[0])),
        ([-20.0, 20.0, 0.0], [-10.0, 22.0, 5.0]),
        "the rule before",
    );
}

// Mirror of Components of a component symmetric about none of its own
// planes: a mirrored component of its own (mitcad#5521, GitHub
// mitcad/Mitcad#1760).

/// An L of two boxes, the upright one lower (x 10..20, y 14..16, z 0..5
/// and x 10..12, y 16..22, z 0..3), with a fillet on one edge of the long
/// box only: symmetric about none of its own planes, as the reported
/// retainer with its edges rounded on one side.
const ASYMMETRIC: [([f64; 2], [f64; 3]); 2] = [
    ([10.0, 14.0], [10.0, 2.0, 5.0]),
    ([10.0, 16.0], [2.0, 6.0, 3.0]),
];

/// A component of `ASYMMETRIC` named `name`, placed at `at` in the active
/// component, its long box rounded on one edge: its uid, its occurrence,
/// the boxes' features and the fillet.
fn asymmetric_part(
    doc: &mut Document<MockKernel>,
    name: &str,
    at: Transform,
) -> (ComponentUid, OccurrenceUid, Vec<FeatureUid>, FeatureUid) {
    let parent = doc.active_component();
    let (part, occurrence, features) = part_with_boxes(doc, name, at, &ASYMMETRIC);
    doc.activate_component(part).unwrap();
    let long = features[0];
    let fillet = add(
        doc,
        json!({"type":"fillet", "body":BodyUid::new(long, 0).to_string(),
               "edges":[format!("E{{{long}:top|{long}:side0}}")], "radius":1}),
    );
    doc.activate_component(parent).unwrap();
    (part, occurrence, features, fillet)
}

fn component_named(doc: &Document<MockKernel>, name: &str) -> Option<ComponentUid> {
    doc.assembly()
        .components
        .iter()
        .find(|c| c.name == name)
        .map(|c| c.uid)
}

/// The boxes the bodies of `component` fill where the design shows them,
/// in order of their corners.
fn shown_boxes(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<Bounds> {
    let mut out: Vec<Bounds> = doc
        .instances()
        .into_iter()
        .filter(|i| i.component == component)
        .map(|i| {
            let b = doc.body_shape(i.body).unwrap().bounds.unwrap();
            placed_box(&i.transform, (b.min, b.max))
        })
        .collect();
    sort_boxes(&mut out);
    out
}

fn sort_boxes(boxes: &mut [Bounds]) {
    let key = |b: &Bounds| {
        let mut k = [0i64; 6];
        for i in 0..3 {
            k[i] = (b.0[i] * 1e6).round() as i64;
            k[i + 3] = (b.1[i] * 1e6).round() as i64;
        }
        k
    };
    boxes.sort_by_key(key);
}

/// `boxes` reflected in the plane through the origin with `normal`.
fn reflected(boxes: &[Bounds], normal: [f64; 3]) -> Vec<Bounds> {
    let mirror = Transform::mirror([0.0; 3], normal).unwrap();
    let mut out: Vec<Bounds> = boxes.iter().map(|b| placed_box(&mirror, *b)).collect();
    sort_boxes(&mut out);
    out
}

/// What a failed check of a mirrored component shows: its features with
/// their kinds and outcomes, and its bodies.
fn explain(doc: &Document<MockKernel>, component: ComponentUid) -> String {
    let features: Vec<String> = doc
        .features()
        .filter(|f| f.component == component)
        .map(|f| format!("{} {} {:?}", f.uid, f.def.type_name(), doc.status(f.uid)))
        .collect();
    format!(
        "features {features:?}, bodies {:?}",
        doc.component_bodies(component)
    )
}

fn assert_boxes(found: &[Bounds], wanted: &[Bounds], what: &str) {
    assert_eq!(found.len(), wanted.len(), "{what}: {found:?} != {wanted:?}");
    for (f, w) in found.iter().zip(wanted) {
        assert_box(*f, *w, what);
    }
}

#[test]
fn an_asymmetric_component_mirrors_into_a_mirrored_component_of_its_own() {
    // Mirrored in XY, YZ and XZ, at the origin and moved and turned a
    // quarter about Z: a new component, "Ell Mirrored", holds the copy, and
    // its bodies fill the mirror images of the L's (the fillet on the
    // mirrored side), not a half turn of them.
    let quarter = Transform::translation([30.0, -5.0, 2.0]).after(&turn(FRAC_PI_2));
    for (at, plane, normal) in [
        (Transform::IDENTITY, "xy", [0.0, 0.0, 1.0]),
        (Transform::IDENTITY, "yz", [1.0, 0.0, 0.0]),
        (Transform::IDENTITY, "xz", [0.0, 1.0, 0.0]),
        (quarter, "xy", [0.0, 0.0, 1.0]),
        (quarter, "yz", [1.0, 0.0, 0.0]),
        (quarter, "xz", [0.0, 1.0, 0.0]),
    ] {
        let what = format!("{plane} at {:?}", at.translation);
        let mut doc = Document::new(MockKernel::default());
        let (part, source, _, _) = asymmetric_part(&mut doc, "Ell", at);
        let uid = add(&mut doc, mirror_of(source, plane, json!({})));
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{what}");
        let mirrored = component_named(&doc, "Ell Mirrored")
            .unwrap_or_else(|| panic!("{what}: no mirrored component"));
        // The copy is the mirror's occurrence of the new component; the
        // L itself is shown once, where it was.
        let copies: Vec<_> = doc
            .assembly()
            .occurrences
            .iter()
            .filter(|o| o.pattern.as_ref().is_some_and(|p| p.feature == uid))
            .collect();
        assert_eq!(copies.len(), 1, "{what}");
        assert_eq!(copies[0].component, mirrored, "{what}");
        let original = shown_boxes(&doc, part);
        assert_eq!(original.len(), 2, "{what}");
        let image = shown_boxes(&doc, mirrored);
        assert_boxes(
            &image,
            &reflected(&original, normal),
            &format!("{what}, added: {}", explain(&doc, mirrored)),
        );
        assert!(
            doc.instances()
                .iter()
                .filter(|i| i.component == mirrored)
                .all(|i| i.transform.is_rigid()),
            "{what}"
        );
        // Messages say so, naming both.
        assert!(
            doc.infos(uid)
                .iter()
                .any(|m| m.contains("Ell") && m.contains("Ell Mirrored")),
            "{what}: {:?}",
            doc.infos(uid)
        );
        // Reopened, the same.
        let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        reopened.recompute();
        assert_eq!(reopened.status(uid), Some(&FeatureStatus::Ok), "{what}");
        assert_boxes(
            &shown_boxes(&reopened, mirrored),
            &image,
            &format!("{what}, reopened: {}", explain(&reopened, mirrored)),
        );
    }
    // A component symmetric about one of its own planes (the L of equal
    // heights, mitcad#5446) still gives an occurrence of the same
    // component, its exact mirror image.
    let mut doc = Document::new(MockKernel::default());
    let (part, source, _) = part_with_boxes(&mut doc, "Ell", Transform::IDENTITY, &ELL);
    let uid = add(&mut doc, mirror_of(source, "yz", json!({})));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(component_named(&doc, "Ell Mirrored"), None);
    let copy = doc
        .assembly()
        .occurrences
        .iter()
        .find(|o| o.pattern.as_ref().is_some_and(|p| p.feature == uid))
        .unwrap();
    assert_eq!(copy.component, part);
    assert!(doc.infos(uid).is_empty(), "{:?}", doc.infos(uid));
}

#[test]
fn a_mirrored_component_follows_its_source_and_goes_with_its_mirror() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source, features, fillet) =
        asymmetric_part(&mut doc, "Ell", Transform::translation([5.0, 0.0, 0.0]));
    let normal = [1.0, 0.0, 0.0];
    let uid = add(&mut doc, mirror_of(source, "yz", json!({})));
    let mirrored = component_named(&doc, "Ell Mirrored").unwrap();
    let image: Vec<BodyUid> = doc.component_bodies(mirrored);
    assert_eq!(image.len(), 2, "{image:?}");
    // A larger fillet: the image changes with it.
    let versions: Vec<_> = image.iter().map(|b| doc.body_version(*b)).collect();
    let long = features[0];
    doc.activate_component(part).unwrap();
    doc.edit_feature(
        fillet,
        &def(
            json!({"type":"fillet", "body":BodyUid::new(long, 0).to_string(),
                    "edges":[format!("E{{{long}:top|{long}:side0}}")], "radius":2}),
        ),
    )
    .unwrap();
    assert_ne!(
        versions,
        image
            .iter()
            .map(|b| doc.body_version(*b))
            .collect::<Vec<_>>()
    );
    // The upright box taller: the image follows.
    doc.edit_feature(features[1], &def(box_at([10.0, 16.0], [2.0, 6.0, 4.0])))
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_boxes(
        &shown_boxes(&doc, mirrored),
        &reflected(&shown_boxes(&doc, part), normal),
        "followed",
    );
    // The mirror moved to a plane 50 mm along X: the same component, its
    // copy placed at the new image.
    let wall = component_wall(&mut doc);
    doc.edit_feature(
        uid,
        &def(mirror_of(
            source,
            "yz",
            json!({"plane_occurrence": wall.to_string()}),
        )),
    )
    .unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(component_named(&doc, "Ell Mirrored"), Some(mirrored));
    let wall = Transform::mirror([50.0, 0.0, 0.0], normal).unwrap();
    let mut wanted: Vec<Bounds> = shown_boxes(&doc, part)
        .iter()
        .map(|b| placed_box(&wall, *b))
        .collect();
    sort_boxes(&mut wanted);
    assert_boxes(&shown_boxes(&doc, mirrored), &wanted, "another plane");
    // Undo of the mirror takes its component away in the same step; redo
    // brings both back.
    let mut doc = Document::new(MockKernel::default());
    let (_, source, _, _) = asymmetric_part(&mut doc, "Ell", Transform::IDENTITY);
    let count = doc.features().count();
    let components = doc.assembly().components.len();
    let uid = add(&mut doc, mirror_of(source, "yz", json!({})));
    assert_eq!(doc.features().count(), count + 4);
    assert_eq!(doc.assembly().components.len(), components + 1);
    doc.undo();
    assert!(doc.status(uid).is_none());
    assert_eq!(doc.features().count(), count);
    assert_eq!(doc.assembly().components.len(), components);
    assert_eq!(component_named(&doc, "Ell Mirrored"), None);
    doc.redo();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(component_named(&doc, "Ell Mirrored").is_some());
    // Deleting the mirror deletes its component and its features.
    let mut doc = Document::new(MockKernel::default());
    let (_, source, _, _) = asymmetric_part(&mut doc, "Ell", Transform::IDENTITY);
    let uid = add(&mut doc, mirror_of(source, "yz", json!({})));
    let mirrored = component_named(&doc, "Ell Mirrored").unwrap();
    let theirs = doc.features().filter(|f| f.component == mirrored).count();
    assert_eq!(theirs, 3);
    let count = doc.features().count();
    doc.delete_feature(uid, false).unwrap();
    assert_eq!(component_named(&doc, "Ell Mirrored"), None);
    assert_eq!(doc.features().count(), count - 1 - theirs);
    // Undo brings both back, in one step.
    doc.undo();
    assert_eq!(component_named(&doc, "Ell Mirrored"), Some(mirrored));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    // An edit that mirrors another component instead deletes it too.
    let (_, other, _) = part_with_boxes(
        &mut doc,
        "Block",
        Transform::translation([0.0, 40.0, 0.0]),
        &[OFF],
    );
    doc.edit_feature(uid, &def(mirror_of(other, "yz", json!({}))))
        .unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(component_named(&doc, "Ell Mirrored"), None);
    assert_eq!(component_named(&doc, "Block Mirrored"), None);
}

/// A wall: a component whose YZ plane lies at x = 50 in the root.
fn component_wall(doc: &mut Document<MockKernel>) -> OccurrenceUid {
    let parent = doc.active_component();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, wall, _) = part_with_boxes(
        doc,
        "Wall",
        Transform::translation([50.0, 0.0, 0.0]),
        &[([0.0, 0.0], [1.0, 1.0, 1.0])],
    );
    doc.activate_component(parent).unwrap();
    wall
}

#[test]
fn an_asymmetric_assembly_mirrors_into_mirrored_components() {
    // An assembly with no bodies of its own holding the L twice, the
    // second turned a quarter: a mirrored assembly holding the mirrored L
    // twice, each where the mirror image of its L is.
    let mut doc = Document::new(MockKernel::default());
    let (assembly, holder) = doc
        .create_component(Some("Assembly"), Transform::IDENTITY, true)
        .unwrap();
    let (part, first, _, _) = asymmetric_part(&mut doc, "Ell", Transform::IDENTITY);
    let second = doc
        .add_occurrence(
            part,
            assembly,
            Transform::translation([0.0, 40.0, 0.0]).after(&turn(FRAC_PI_2)),
        )
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let uid = add(&mut doc, mirror_of(holder, "yz", json!({})));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let top = component_named(&doc, "Assembly Mirrored").unwrap();
    let inner = component_named(&doc, "Ell Mirrored").unwrap();
    assert_eq!(doc.assembly().children(top).count(), 2);
    assert!(doc.assembly().children(top).all(|o| o.component == inner));
    let original: Vec<Bounds> = shown_boxes(&doc, part);
    assert_eq!(original.len(), 4, "{first} and {second}");
    assert_boxes(
        &shown_boxes(&doc, inner),
        &reflected(&original, [1.0, 0.0, 0.0]),
        "the assembly",
    );
}

#[test]
fn a_mirror_saved_before_keeps_its_turned_copy_until_edited() {
    // A design written before: the mirror without `mirror_images` keeps
    // its copy an occurrence of the L, turned; edited, it gets the
    // mirrored component. An explicit `false` stays turned.
    let mut doc = Document::new(MockKernel::default());
    let (part, source, _, _) = asymmetric_part(&mut doc, "Ell", Transform::IDENTITY);
    let uid = add(
        &mut doc,
        mirror_of(source, "yz", json!({"mirror_images": false})),
    );
    assert_eq!(component_named(&doc, "Ell Mirrored"), None);
    let mut saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let mirror = saved["features"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["type"] == "mirror")
        .unwrap();
    assert_eq!(mirror["mirror_images"], json!(false), "{mirror}");
    mirror.as_object_mut().unwrap().remove("mirror_images");
    let mut opened = Document::from_json(&saved.to_string(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(component_named(&opened, "Ell Mirrored"), None);
    // Its copy is the L, turned: the image's boxes reflected once more, in
    // the L's own plane across Y through the middle of its contents, y = 18.
    let turned = shown_boxes(&opened, part);
    assert_eq!(turned.len(), 4);
    assert_boxes(
        &turned[..2],
        &[
            ([-20.0, 20.0, 0.0], [-10.0, 22.0, 5.0]),
            ([-12.0, 14.0, 0.0], [-10.0, 20.0, 3.0]),
        ],
        "turned",
    );
    // Edited (the same definition): the mirrored component.
    opened
        .edit_feature(uid, &def(mirror_of(source, "yz", json!({}))))
        .unwrap();
    let mirrored = component_named(&opened, "Ell Mirrored").unwrap();
    let original = shown_boxes(&opened, part);
    assert_eq!(original.len(), 2);
    assert_boxes(
        &shown_boxes(&opened, mirrored),
        &reflected(&original, [1.0, 0.0, 0.0]),
        "edited",
    );
    // An explicit `false` again: the turned copy, the component gone.
    opened
        .edit_feature(
            uid,
            &def(mirror_of(source, "yz", json!({"mirror_images": false}))),
        )
        .unwrap();
    assert_eq!(component_named(&opened, "Ell Mirrored"), None);
    assert_eq!(shown_boxes(&opened, part).len(), 4);
}

#[test]
fn the_preview_of_a_mirror_shows_the_mirrored_component() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source, _, _) = asymmetric_part(&mut doc, "Ell", Transform::IDENTITY);
    let report = doc
        .preview_add(&def(mirror_of(source, "yz", json!({}))), None)
        .unwrap();
    assert!(
        report.infos.iter().any(|m| m.contains("Ell Mirrored")),
        "{:?}",
        report.infos
    );
    // Its new instances are the two bodies of another component than the
    // L, where the L's mirror image is.
    assert_eq!(report.instances.len(), 2, "{:?}", report.instances);
    let mut image: Vec<Bounds> = Vec::new();
    for i in &report.instances {
        assert_ne!(i.component, part, "{i:?}");
        let b = doc.preview_body(i.body).unwrap().bounds.unwrap();
        image.push(placed_box(&i.transform, (b.min, b.max)));
    }
    sort_boxes(&mut image);
    assert_boxes(
        &image,
        &reflected(&shown_boxes(&doc, part), [1.0, 0.0, 0.0]),
        "previewed",
    );
    // Nothing is made before OK.
    assert_eq!(component_named(&doc, "Ell Mirrored"), None);
}

// A mirrored assembly's occurrences follow their sources, and a mirrored
// component deleted by hand stays deleted (mitcad#5590).

/// The copy the mirror `uid` makes (its only one).
fn mirror_copy(doc: &Document<MockKernel>, uid: FeatureUid) -> OccurrenceUid {
    let copies: Vec<OccurrenceUid> = doc
        .assembly()
        .occurrences
        .iter()
        .filter(|o| o.pattern.as_ref().is_some_and(|p| p.feature == uid))
        .map(|o| o.uid)
        .collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
    copies[0]
}

#[test]
fn a_mirrored_assembly_follows_moves_inside_its_source() {
    // The assembly of two Ls mirrored in YZ, then an L inside it moved and
    // turned about Z, the other tilted about X, the assembly itself moved:
    // each time the mirrored Ls are where the mirror images of the Ls are
    // (to 1e-6 mm, well within 0.01 mm), on the recompute of the move.
    let mut doc = Document::new(MockKernel::default());
    let (assembly, holder) = doc
        .create_component(
            Some("Assembly"),
            Transform::translation([20.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    let (part, first, _, _) = asymmetric_part(&mut doc, "Ell", Transform::IDENTITY);
    let second = doc
        .add_occurrence(
            part,
            assembly,
            Transform::translation([0.0, 40.0, 0.0]).after(&turn(FRAC_PI_2)),
        )
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let uid = add(&mut doc, mirror_of(holder, "yz", json!({})));
    let top = component_named(&doc, "Assembly Mirrored").unwrap();
    let inner = component_named(&doc, "Ell Mirrored").unwrap();
    let normal = [1.0, 0.0, 0.0];
    let follows = |doc: &Document<MockKernel>, what: &str| {
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{what}");
        assert_eq!(doc.assembly().children(top).count(), 2, "{what}");
        let original = shown_boxes(doc, part);
        assert_eq!(original.len(), 4, "{what}");
        assert_boxes(
            &shown_boxes(doc, inner),
            &reflected(&original, normal),
            &format!("{what}: {}", explain(doc, inner)),
        );
        assert!(
            doc.instances()
                .iter()
                .filter(|i| i.component == inner)
                .all(|i| i.transform.is_rigid()),
            "{what}"
        );
    };
    follows(&doc, "made");
    let moved = Transform::translation([-6.0, 25.0, 4.0]).after(&turn(PI / 3.0));
    doc.set_occurrence_transform(second, moved, false).unwrap();
    follows(&doc, "moved and turned");
    let tilt = Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], FRAC_PI_2).unwrap();
    doc.set_occurrence_transform(
        first,
        Transform::translation([3.0, -8.0, 0.0]).after(&tilt),
        false,
    )
    .unwrap();
    follows(&doc, "tilted");
    doc.set_occurrence_transform(holder, Transform::translation([35.0, 5.0, 0.0]), false)
        .unwrap();
    follows(&doc, "the assembly moved");
    // Reopened, the same.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    follows(&reopened, "reopened");
    // And it follows there too.
    reopened
        .set_occurrence_transform(second, Transform::translation([0.0, 60.0, 0.0]), false)
        .unwrap();
    follows(&reopened, "moved after reopening");
    // Undo of a move puts the image back with its source.
    doc.undo();
    follows(&doc, "undone");
}

#[test]
fn a_mirrored_component_deleted_by_hand_stays_deleted() {
    // Delete on the mirror's copy of the asymmetric L deletes its mirrored
    // component with its three features; the copy is the same occurrence,
    // of the L again and turned as before mitcad#5521, and Messages say
    // why. It stays so after a recompute, an edit of the mirror and save
    // and reopen; undo brings the component back.
    let mut doc = Document::new(MockKernel::default());
    let (part, source, _, _) = asymmetric_part(&mut doc, "Ell", Transform::IDENTITY);
    let count = doc.features().count();
    let uid = add(&mut doc, mirror_of(source, "yz", json!({})));
    let mirrored = component_named(&doc, "Ell Mirrored").unwrap();
    let copy = mirror_copy(&doc, uid);
    let image = shown_boxes(&doc, mirrored);
    doc.delete_occurrence(copy).unwrap();
    let deleted = |doc: &Document<MockKernel>, what: &str| {
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{what}");
        assert_eq!(component_named(doc, "Ell Mirrored"), None, "{what}");
        assert_eq!(doc.features().count(), count + 1, "{what}");
        assert_eq!(mirror_copy(doc, uid), copy, "{what}");
        let o = doc.assembly().occurrence(copy).unwrap();
        assert_eq!(o.component, part, "{what}");
        assert_ne!(o.number, 1, "{what}: the copy is named on from the L's");
        // The L and its turned copy.
        assert_eq!(shown_boxes(doc, part).len(), 4, "{what}");
        assert!(
            doc.infos(uid)
                .iter()
                .any(|m| m.contains("Ell") && m.contains("mirrored component was deleted")),
            "{what}: {:?}",
            doc.infos(uid)
        );
    };
    deleted(&doc, "deleted");
    // Undo brings it back, with its copy; redo deletes it again.
    doc.undo();
    assert_eq!(component_named(&doc, "Ell Mirrored"), Some(mirrored));
    assert_eq!(doc.assembly().occurrence(copy).unwrap().component, mirrored);
    assert_boxes(&shown_boxes(&doc, mirrored), &image, "undone");
    doc.redo();
    deleted(&doc, "redone");
    doc.recompute();
    deleted(&doc, "recomputed");
    // Saved and reopened.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    deleted(&reopened, "reopened");
    // An edit of the mirror (its panel leaves `mirrored` out) keeps it so.
    reopened
        .edit_feature(uid, &def(mirror_of(source, "xz", json!({}))))
        .unwrap();
    assert_eq!(component_named(&reopened, "Ell Mirrored"), None);
    assert_eq!(
        reopened.assembly().occurrence(copy).unwrap().component,
        part
    );

    // Released from the mirror and then deleted: also not made again.
    let mut doc = Document::new(MockKernel::default());
    let (_, source, _, _) = asymmetric_part(&mut doc, "Ell", Transform::IDENTITY);
    let uid = add(&mut doc, mirror_of(source, "yz", json!({})));
    let copy = mirror_copy(&doc, uid);
    doc.release_pattern_copy(copy).unwrap();
    doc.delete_occurrence(copy).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(component_named(&doc, "Ell Mirrored"), None);
    doc.recompute();
    assert_eq!(component_named(&doc, "Ell Mirrored"), None);

    // A mirrored assembly deleted by hand takes the mirrored components
    // only it holds with it.
    let mut doc = Document::new(MockKernel::default());
    let (_, holder) = doc
        .create_component(Some("Assembly"), Transform::IDENTITY, true)
        .unwrap();
    let (part, _, _, _) = asymmetric_part(&mut doc, "Ell", Transform::IDENTITY);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let uid = add(&mut doc, mirror_of(holder, "yz", json!({})));
    assert!(component_named(&doc, "Ell Mirrored").is_some());
    doc.delete_occurrence(mirror_copy(&doc, uid)).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(component_named(&doc, "Assembly Mirrored"), None);
    assert_eq!(component_named(&doc, "Ell Mirrored"), None);
    // The assembly's L and its turned copy.
    assert_eq!(shown_boxes(&doc, part).len(), 4);
}

// The symmetry test asked once and within a limit (mitcad#6117).

fn symmetry_asked(doc: &Document<MockKernel>) -> usize {
    let calls = doc.kernel().calls.borrow();
    calls.get("symmetric_plane").copied().unwrap_or_default()
}

#[test]
fn the_symmetry_of_a_source_is_asked_once_for_the_preview_and_ok() {
    // The preview asks the kernel about the L; OK, a recompute and a second
    // preview take its answer. A source that changed is asked about again,
    // and so is one that gets a mirrored component, once.
    let mut doc = Document::new(MockKernel::default());
    let (part, source, features) = part_with_boxes(&mut doc, "Ell", Transform::IDENTITY, &ELL);
    let definition = def(mirror_of(source, "yz", json!({})));
    doc.preview_add(&definition, None).unwrap();
    assert_eq!(symmetry_asked(&doc), 1, "the preview");
    let uid = add(&mut doc, mirror_of(source, "yz", json!({})));
    assert_eq!(symmetry_asked(&doc), 1, "OK");
    doc.recompute();
    doc.preview_edit(uid, &definition).unwrap();
    assert_eq!(symmetry_asked(&doc), 1, "again");
    doc.activate_component(part).unwrap();
    doc.edit_feature(features[0], &def(box_at([10.0, 14.0], [12.0, 2.0, 5.0])))
        .unwrap();
    assert_eq!(symmetry_asked(&doc), 2, "changed");
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));

    let mut doc = Document::new(MockKernel::default());
    let (_, source, _, _) = asymmetric_part(&mut doc, "Ell", Transform::IDENTITY);
    doc.preview_add(&def(mirror_of(source, "yz", json!({}))), None)
        .unwrap();
    add(&mut doc, mirror_of(source, "yz", json!({})));
    assert_eq!(symmetry_asked(&doc), 1, "asymmetric");
    assert!(component_named(&doc, "Ell Mirrored").is_some());
}

#[test]
fn a_source_too_detailed_to_test_gets_a_mirrored_component_and_says_so() {
    // The kernel's test runs out of its limit: the source counts as
    // symmetric about none of its planes, so its image is a mirrored
    // component, exact all the same, and Messages say why, also after save
    // and reopen.
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().symmetry_runs_out.set(true);
    let (part, source, _) = part_with_boxes(&mut doc, "Ell", Transform::IDENTITY, &ELL);
    let uid = add(&mut doc, mirror_of(source, "yz", json!({})));
    let says = |doc: &Document<MockKernel>, words: &str| {
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
        assert!(
            doc.infos(uid)
                .iter()
                .any(|m| m.contains("too detailed for a quick symmetry check") && m.contains(words)),
            "{:?}",
            doc.infos(uid)
        );
    };
    let mirrored = component_named(&doc, "Ell Mirrored").unwrap();
    says(&doc, "Ell Mirrored");
    assert_boxes(
        &shown_boxes(&doc, mirrored),
        &reflected(&shown_boxes(&doc, part), [1.0, 0.0, 0.0]),
        "the image",
    );
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    says(&opened, "Ell Mirrored");

    // A mirror that makes no mirrored components: the copy is turned.
    doc.edit_feature(
        uid,
        &def(mirror_of(source, "yz", json!({"mirror_images": false}))),
    )
    .unwrap();
    assert_eq!(component_named(&doc, "Ell Mirrored"), None);
    says(&doc, "its copy is turned, not mirrored");
}

#[test]
fn a_mirrored_component_has_no_mount_frames_so_its_flow_data_are_not_calculated() {
    // Flow data name mount frames (mitcad#7193): the mirror image of a part
    // that has them has none of its own.
    let mut doc = Document::new(MockKernel::default());
    let (part, source, _, _) = asymmetric_part(&mut doc, "Ell", Transform::IDENTITY);
    doc.activate_component(part).unwrap();
    for (name, z) in [("end_a", 0), ("end_b", 10)] {
        add(
            &mut doc,
            json!({"type": "joint_origin",
                   "geometry": {"origin": [0, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
                   "mount": {"name": name, "kind": "face"}}),
        );
    }
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.command(
        &json!({"cmd": "set_flow_data", "component": part, "data": {
            "ends": {"end_a": {"bore": 20}, "end_b": {"bore": 20}},
            "paths": [{"id": "main", "from": "end_a", "to": "end_b",
                       "laws": [{"kind": "kv", "kv": 4}]}]}})
        .to_string(),
    )
    .unwrap();
    add(&mut doc, mirror_of(source, "yz", json!({})));
    let mirrored = component_named(&doc, "Ell Mirrored").unwrap();
    let ask = |component: ComponentUid| -> Value {
        let query = json!({"query": "flow_data", "component": component});
        serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
    };
    assert_eq!(ask(part)["not_calculated"], json!([]));
    let entry = ask(mirrored);
    assert_eq!(entry["origin"], "mirrored");
    let why = entry["not_calculated"][0]["text"].as_str().unwrap();
    assert!(
        why.contains("mirror image of Ell") && why.contains("no mount frames"),
        "{why}"
    );
    // What the design uses says it too.
    assert_eq!(doc.flow_components().len(), 2);
}
