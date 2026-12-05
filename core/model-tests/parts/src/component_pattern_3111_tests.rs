// SPDX-License-Identifier: MIT
//! Components in Rectangular, Circular and Path Pattern and Mirror, and
//! fastener sets that follow a pattern of holes (mitcad#3111): the copies
//! are occurrences of the same component, placed by the command's
//! directions, axis, path or plane (also picked on other occurrences) or at
//! the instances of the pattern they follow, and keep their identities.

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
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
    // The mirror image of its place, the component turned half a turn
    // about Z (reflected in its own XZ plane, the one at right angles to
    // the mirror plane), not mirrored.
    let copy = found
        .iter()
        .find(|t| near(t.translation, [-20.0, 0.0, 0.0]))
        .unwrap_or_else(|| panic!("{found:?}"));
    let expected = [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]];
    for (row, wanted) in copy.linear.iter().zip(&expected) {
        assert!(near(*row, *wanted), "{copy:?}");
    }
    // A plane picked on another occurrence: a wall's YZ plane at x = 100.
    let (_, wall, _) = make_part(&mut doc, "Wall", Transform::translation([100.0, 0.0, 0.0]));
    doc.edit_feature(
        uid,
        &def(json!({"type":"mirror",
               "objects":{"type":"components","occurrences":[source.to_string()]},
               "plane":"yz", "plane_occurrence":wall.to_string()})),
    )
    .unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(
        placed(&doc, part)
            .iter()
            .any(|t| near(t.translation, [180.0, 0.0, 0.0])),
        "{:?}",
        places(&doc, part)
    );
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
