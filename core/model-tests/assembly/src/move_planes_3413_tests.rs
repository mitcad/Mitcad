// SPDX-License-Identifier: MIT
//! Construction planes moved into an existing component placed
//! differently (mitcad#3413, GitHub mitcad/Mitcad#1141 and #1143) with the
//! mock kernel: the plane keeps its place and orientation in the design
//! for coincident, translated and rotated destinations, parent to child,
//! into the root and between peers; an Offset Plane stays parametric and
//! follows its reference; what is made on the plane goes with it in one
//! undo step; a plane whose axes would turn, or a construction axis, is
//! refused with its reason and nothing changes.

use serde_json::{Value, json};

use mitcad_model::datum::Datum;
use mitcad_model::features::construction::PlaneDefinition;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::test_support::{block, def, extrude, num};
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

fn all_ok(doc: &Document<MockKernel>) {
    for item in doc.timeline() {
        assert_eq!(
            item.status,
            Some(&FeatureStatus::Ok),
            "{}: {:?}",
            item.entry.name,
            item.status
        );
    }
}

/// The placements the destination is tried with: coincident, translated,
/// and turned about a slanted axis and moved.
fn placements() -> [Transform; 3] {
    [
        Transform::IDENTITY,
        Transform::translation([15.0, -8.0, 30.0]),
        Transform::translation([5.0, 6.0, -7.0])
            .after(&Transform::rotation([1.0, 2.0, 3.0], [0.6, 0.0, 0.8], 0.9).unwrap()),
    ]
}

/// A destination turned a quarter about Z and moved, for the tests with
/// bodies: the mock kernel keeps a body as the box around its corners and
/// reads an end face as facing +Z (`face_plane`), so a body is exact only in
/// coordinates whose axes are the design's, turned by quarter turns about
/// Z (as move_features_tests' destinations). A slanted turn would show the
/// mock's box, not the move.
fn turned_about_z() -> Transform {
    Transform::translation([40.0, -20.0, 5.0]).after(
        &Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2).unwrap(),
    )
}

/// The plane's frame as the design places it, from `path`: its origin, x
/// axis and y axis.
fn world(doc: &Document<MockKernel>, plane: FeatureUid, path: &[OccurrenceUid]) -> [[f64; 3]; 3] {
    let Some(Datum::Plane(datum)) = doc.datum(plane) else {
        panic!("{plane} has no plane");
    };
    let frame = doc.path_transform(path).apply_frame(&datum.frame());
    [frame.origin, frame.x_axis, frame.y_axis]
}

fn same_frame(actual: [[f64; 3]; 3], expected: [[f64; 3]; 3]) {
    for (a, e) in actual.iter().flatten().zip(expected.iter().flatten()) {
        assert!((a - e).abs() < 1e-9, "{actual:?} != {expected:?}");
    }
}

fn normal(frame: [[f64; 3]; 3]) -> [f64; 3] {
    let [_, x, y] = frame;
    [
        x[1] * y[2] - x[2] * y[1],
        x[2] * y[0] - x[0] * y[2],
        x[0] * y[1] - x[1] * y[0],
    ]
}

/// The same plane in the design: the same normal, the origin of one on the
/// other (the axes in it may differ).
fn same_plane(actual: [[f64; 3]; 3], expected: [[f64; 3]; 3]) {
    let (n, m) = (normal(actual), normal(expected));
    let gap: f64 = (0..3).map(|i| (actual[0][i] - expected[0][i]) * m[i]).sum();
    assert!(gap.abs() < 1e-9, "{actual:?} is off {expected:?} by {gap}");
    for (a, e) in n.iter().zip(&m) {
        assert!(
            (a - e).abs() < 1e-9,
            "{actual:?} faces away from {expected:?}"
        );
    }
}

/// Every visible body's box as the design places it.
fn placed(doc: &Document<MockKernel>) -> Vec<(BodyUid, BoundingBox)> {
    let mut out: Vec<(BodyUid, BoundingBox)> = doc
        .instances()
        .into_iter()
        .filter(|i| i.visible)
        .map(|i| {
            let shape = doc.body_shape(i.body).unwrap();
            let moved = doc
                .kernel()
                .transform_shape(shape, &i.transform, None)
                .unwrap();
            (i.body, moved.bounds.unwrap())
        })
        .collect();
    out.sort_by_key(|(b, _)| *b);
    out
}

fn same_boxes(actual: &[(BodyUid, BoundingBox)], expected: &[(BodyUid, BoundingBox)]) {
    assert_eq!(actual.len(), expected.len());
    for ((a, actual), (b, expected)) in actual.iter().zip(expected) {
        assert_eq!(a, b);
        for axis in 0..3 {
            assert!(
                (actual.min[axis] - expected.min[axis]).abs() < 1e-7
                    && (actual.max[axis] - expected.max[axis]).abs() < 1e-7,
                "{actual:?} != {expected:?}"
            );
        }
    }
}

fn offset_plane(doc: &mut Document<MockKernel>, plane: Value, distance: f64) -> FeatureUid {
    doc.add_feature(
        &def(json!({"type": "construction_plane", "definition": {
            "type": "offset", "plane": plane, "distance": distance}})),
        None,
    )
    .unwrap()
    .uid
}

/// The name of an Offset Plane's distance parameter.
fn distance_of(doc: &Document<MockKernel>, plane: FeatureUid) -> String {
    let FeatureDef::ConstructionPlane(def) = &doc.feature(plane).unwrap().def else {
        panic!("{plane} is not a construction plane");
    };
    let PlaneDefinition::Offset { distance, .. } = &def.definition else {
        panic!("{plane} is not an Offset Plane");
    };
    doc.parameters().get(*distance).unwrap().name().to_owned()
}

/// Moves `features` of `component` (at `from`) into the existing
/// `target` at `to`.
fn move_into(
    doc: &mut Document<MockKernel>,
    component: ComponentUid,
    from: &str,
    features: &[FeatureUid],
    target: ComponentUid,
    to: &str,
) -> Value {
    command(
        doc,
        json!({"cmd": "move_to_component", "component": component, "features": features,
               "source_occurrence": from,
               "destination": {"kind": "existing", "component": target, "occurrence": to}}),
    )
}

fn refused_unchanged(doc: &mut Document<MockKernel>, command: Value, reason: &str) {
    let before = doc.to_json();
    let depth = doc.undo_depth();
    let error = doc.command(&command.to_string()).unwrap_err().to_string();
    assert!(error.contains(reason), "{error}");
    assert_eq!(doc.to_json(), before);
    assert_eq!(doc.undo_depth(), depth);
}

#[test]
fn an_offset_plane_keeps_its_place_in_coincident_translated_and_rotated_components() {
    for placement in placements() {
        let mut doc = Document::new(MockKernel::default());
        let plane = offset_plane(&mut doc, json!("xy"), 7.0);
        let (target, occurrence) = doc
            .create_component(Some("Child"), placement, false)
            .unwrap();
        let before = world(&doc, plane, &[]);
        let saved = doc.to_json();
        let depth = doc.undo_depth();
        // The picker's row, the Browser's drop and the Timeline's entry
        // share this check: the child is eligible, the plane's own
        // component is not.
        let plan = query(
            &doc,
            json!({"query": "move_to_component", "component": "C0", "features": [plane],
                   "source_occurrence": ""}),
        );
        let row = |occurrence: &str| {
            plan["destinations"]
                .as_array()
                .unwrap()
                .iter()
                .find(|d| d["occurrence"] == occurrence)
                .unwrap()
                .clone()
        };
        assert_eq!(row(&occurrence.to_string())["eligible"], true, "{plan}");
        assert!(
            row("")["reason"].as_str().unwrap().contains("already owns"),
            "{plan}"
        );
        assert_eq!(
            plan["groups"][0]["features"].as_array().unwrap().len(),
            1,
            "{plan}"
        );
        let moved = move_into(
            &mut doc,
            ComponentUid::ROOT,
            "",
            &[plane],
            target,
            &occurrence.to_string(),
        );
        assert_eq!(moved["components"][0]["features"], json!([plane]));
        assert_eq!(doc.feature(plane).unwrap().component, target);
        assert_eq!(doc.undo_depth(), depth + 1);
        same_frame(world(&doc, plane, &[occurrence]), before);
        all_ok(&doc);
        // One undo step.
        let after = doc.to_json();
        doc.undo();
        assert_eq!(doc.to_json(), saved);
        assert_eq!(doc.undo_depth(), depth);
        doc.redo();
        assert_eq!(doc.to_json(), after);
        // Still an Offset Plane: a new distance moves it along its normal.
        let distance = distance_of(&doc, plane);
        doc.set_parameter(&distance, 12.0).unwrap();
        let n = normal(before);
        let mut shifted = before;
        for (i, along) in n.iter().enumerate() {
            shifted[0][i] += 5.0 * along;
        }
        same_frame(world(&doc, plane, &[occurrence]), shifted);
    }
}

#[test]
fn a_plane_keeps_its_place_parent_to_child_into_peers_and_into_the_root() {
    let mut doc = Document::new(MockKernel::default());
    let [_, translated, rotated] = placements();
    let (a, a_o) = doc
        .add_component(Some("Arm"), ComponentUid::ROOT, rotated)
        .unwrap();
    let (child, child_o) = doc.add_component(Some("Pin"), a, translated).unwrap();
    let (peer, peer_o) = doc
        .add_component(
            Some("Base"),
            ComponentUid::ROOT,
            Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], 2.0).unwrap(),
        )
        .unwrap();
    doc.activate_component(a).unwrap();
    // A plane through three fixed points: its axes come from them alone.
    let plane = doc
        .add_feature(
            &def(json!({"type": "construction_plane", "definition": {
                "type": "three_points", "point1": {"point": [1, 2, 3]},
                "point2": {"point": [9, 2, 4]}, "point3": {"point": [2, 7, -1]}}})),
            None,
        )
        .unwrap()
        .uid;
    let before = world(&doc, plane, &[a_o]);
    let child_path = format!("{a_o}/{child_o}");
    // Parent to child.
    move_into(&mut doc, a, &a_o.to_string(), &[plane], child, &child_path);
    same_frame(world(&doc, plane, &[a_o, child_o]), before);
    // Child to a peer of its parent.
    move_into(
        &mut doc,
        child,
        &child_path,
        &[plane],
        peer,
        &peer_o.to_string(),
    );
    same_frame(world(&doc, plane, &[peer_o]), before);
    // Into the root.
    move_into(
        &mut doc,
        peer,
        &peer_o.to_string(),
        &[plane],
        ComponentUid::ROOT,
        "",
    );
    same_frame(world(&doc, plane, &[]), before);
    all_ok(&doc);
    // Saved and opened again: where it was.
    let mut loaded = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    loaded.recompute();
    same_frame(world(&loaded, plane, &[]), before);
}

#[test]
fn an_offset_of_a_moved_plane_follows_it_with_its_sketch_and_body_in_one_step() {
    let rotated = turned_about_z();
    let mut doc = Document::new(MockKernel::default());
    let first = offset_plane(&mut doc, json!("xy"), 10.0);
    let second = offset_plane(&mut doc, json!(first), 5.0);
    let sketch = doc
        .add_sketch(SketchPlane::Construction(second))
        .unwrap()
        .uid;
    let region = doc
        .add_rectangle(sketch, [1.0, 2.0], &num(4.0), &num(3.0))
        .unwrap()
        .region;
    let made = doc
        .add_feature(&extrude(sketch, &[&region], 2.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let (target, occurrence) = doc
        .create_component(Some("Target"), rotated, false)
        .unwrap();
    let before = world(&doc, second, &[]);
    let boxes = placed(&doc);
    let saved = doc.to_json();
    let depth = doc.undo_depth();
    // What goes with it: the plane it is made on, the sketch on it and the
    // extrusion; the dialog lists them before the move.
    let destination = json!({"kind": "existing", "component": target, "occurrence": occurrence});
    let plan = query(
        &doc,
        json!({"query": "move_to_component", "features": [second], "source_occurrence": "",
               "destination": destination}),
    );
    assert_eq!(plan["problems"], json!([]), "{plan}");
    let going: Vec<Value> = plan["groups"][0]["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["uid"].clone())
        .collect();
    assert_eq!(
        going,
        vec![json!(first), json!(second), json!(sketch), json!(made)]
    );
    move_into(
        &mut doc,
        ComponentUid::ROOT,
        "",
        &[second],
        target,
        &occurrence.to_string(),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    for f in [first, second, sketch, made] {
        assert_eq!(doc.feature(f).unwrap().component, target);
    }
    same_frame(world(&doc, second, &[occurrence]), before);
    same_boxes(&placed(&doc), &boxes);
    all_ok(&doc);
    // One undo step for the move.
    let after = doc.to_json();
    doc.undo();
    assert_eq!(doc.to_json(), saved);
    doc.redo();
    assert_eq!(doc.to_json(), after);
    // A later change to the plane it is offset from moves it and the body
    // with it along the normal.
    let distance = distance_of(&doc, first);
    doc.set_parameter(&distance, 14.0).unwrap();
    let n = normal(before);
    let mut shifted = before;
    for (i, along) in n.iter().enumerate() {
        shifted[0][i] += 4.0 * along;
    }
    same_frame(world(&doc, second, &[occurrence]), shifted);
    let moved = placed(&doc);
    for (axis, along) in n.iter().enumerate() {
        let offset = moved[0].1.min[axis] - boxes[0].1.min[axis];
        assert!((offset - 4.0 * along).abs() < 1e-7, "{moved:?}");
    }
    all_ok(&doc);
}

#[test]
fn a_plane_on_a_face_keeps_its_place_and_is_refused_once_a_sketch_uses_its_axes() {
    let rotated = turned_about_z();
    let mut b = block();
    let top = format!("{}:end({})", b.extrude, b.region);
    let plane = offset_plane(&mut b.doc, json!({"body": b.body, "face": top}), 5.0);
    let (target, occurrence) = b
        .doc
        .create_component(Some("Target"), rotated, false)
        .unwrap();
    let before = world(&b.doc, plane, &[]);
    let boxes = placed(&b.doc);
    let destination = json!({"kind": "existing", "component": target, "occurrence": occurrence});
    let mut tried = Document::from_json(&b.doc.to_json(), MockKernel::default()).unwrap();
    tried.recompute();
    // The body it is made on goes with it; the plane stays on its face.
    command(
        &mut tried,
        json!({"cmd": "move_to_component", "features": [plane], "destination": destination}),
    );
    assert_eq!(tried.feature(b.extrude).unwrap().component, target);
    same_plane(world(&tried, plane, &[occurrence]), before);
    same_boxes(&placed(&tried), &boxes);
    all_ok(&tried);
    // A sketch on it would move in it: refused, saying why.
    b.doc.add_sketch(SketchPlane::Construction(plane)).unwrap();
    refused_unchanged(
        &mut b.doc,
        json!({"cmd": "move_to_component", "features": [plane], "destination": destination}),
        "its axes in the plane follow the component's",
    );
    // The same destination without a change of placement takes it.
    let (same, same_o) = b
        .doc
        .create_component(Some("Coincident"), Transform::IDENTITY, false)
        .unwrap();
    command(
        &mut b.doc,
        json!({"cmd": "move_to_component", "features": [plane],
               "destination": {"kind": "existing", "component": same, "occurrence": same_o}}),
    );
    same_frame(world(&b.doc, plane, &[same_o]), before);
    all_ok(&b.doc);
}

#[test]
fn construction_axes_keep_their_placement_safeguard() {
    let [_, translated, _] = placements();
    let mut doc = Document::new(MockKernel::default());
    let axis = doc
        .add_feature(
            &def(
                json!({"type": "construction_axis", "definition": {"type": "two_planes",
                "plane1": "xz", "plane2": "yz"}}),
            ),
            None,
        )
        .unwrap()
        .uid;
    let (target, occurrence) = doc
        .create_component(Some("Target"), translated, false)
        .unwrap();
    refused_unchanged(
        &mut doc,
        json!({"cmd": "move_to_component", "features": [axis],
               "destination": {"kind": "existing", "component": target, "occurrence": occurrence}}),
        "cannot yet preserve its geometry",
    );
    let (same, same_o) = doc
        .create_component(Some("Coincident"), Transform::IDENTITY, false)
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "move_to_component", "features": [axis],
               "destination": {"kind": "existing", "component": same, "occurrence": same_o}}),
    );
    assert_eq!(doc.feature(axis).unwrap().component, same);
}
