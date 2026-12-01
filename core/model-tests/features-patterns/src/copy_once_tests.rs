// SPDX-License-Identifier: MIT
//! Patterns of identical copies built once (mitcad#2694), and the copies of
//! a grid named by their cells (and of a path by their steps, mitcad#2815),
//! with the mock kernel. The OCCT side (the
//! bodies of a grid of chamfered sockets against the copy-by-copy build) is
//! `core/tests/test_bridge.cpp`.

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{block, def, num, top_edge};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

/// Each body's id with its face names, sorted.
fn bodies(doc: &Document<MockKernel>) -> Vec<(String, Vec<String>)> {
    doc.bodies()
        .iter()
        .map(|body| {
            let shape = doc.body_shape(body.uid).expect("a shape");
            let mut faces: Vec<String> = shape.faces.iter().map(ToString::to_string).collect();
            faces.sort();
            (body.uid.to_string(), faces)
        })
        .collect()
}

/// The block (Extrude1, F2, a new body) with a chamfer on a top edge
/// (Chamfer1, F3), patterned three times along x 100 mm apart
/// (RectangularPattern1, F4); `measures`: whether the mock kernel measures
/// volumes and areas, which the build-once needs to check its result.
fn chamfered_blocks(measures: bool, compute: &str) -> (Document<MockKernel>, FeatureUid, String) {
    let mut b = block();
    b.doc.kernel().measures.set(measures);
    let edge = top_edge(b.extrude, 1, &b.region, 0);
    let added = b
        .doc
        .add_feature(
            &def(json!({"type": "chamfer", "body": "F2.b0", "edges": [edge],
                       "size": {"type": "equal_distance", "distance": 1}})),
            None,
        )
        .unwrap();
    let (chamfer, size) = (added.uid, added.parameters[0].clone());
    assert_eq!(status(&b.doc, chamfer), FeatureStatus::Ok);
    let pattern = add(
        &mut b.doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "features", "features": [b.extrude, chamfer]},
               "direction1": {"axis": "x", "quantity": 3, "distance": 100},
               "distance_type": "spacing", "compute": compute}),
    );
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    (b.doc, pattern, size)
}

#[test]
fn a_pattern_of_a_chamfered_new_body_copies_the_body_once() {
    for compute in ["adjust", "identical"] {
        let chamfers = |doc: &Document<MockKernel>| doc.kernel().count("chamfer");
        // Copy by copy: the mock does not measure, so the copies are built
        // as before, the chamfer worked out on them.
        let (one_by_one, _, _) = chamfered_blocks(false, compute);
        // Built once: the chamfered block copied, no chamfer on a copy.
        let (once, pattern, _) = chamfered_blocks(true, compute);
        assert_eq!(chamfers(&once), 1, "{compute}");
        assert!(chamfers(&one_by_one) > 1, "{compute}");
        // The same bodies, with the same ids and face names.
        assert_eq!(bodies(&once), bodies(&one_by_one), "{compute}");
        let ids: Vec<String> = bodies(&once).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, ["F2.b0", "F4.b0", "F4.b1"], "{compute}");
        // The copies' chamfers are the pattern's, on the copies' edges.
        let copy = once
            .body_shape(BodyUid::new(pattern, 1))
            .expect("the second copy")
            .faces
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        assert!(
            copy.iter()
                .any(|f| f.starts_with("F4:chamfer(") && f.contains("F4:inst2(F2:")),
            "{copy:?}"
        );
        assert!(once.warnings(pattern).is_empty(), "{compute}");
    }
}

#[test]
fn a_pattern_built_once_follows_its_features() {
    let (mut doc, pattern, size) = chamfered_blocks(true, "adjust");
    // The chamfer's size recomputes the pattern, its copies too.
    doc.set_parameter(&size, 2.0).unwrap();
    assert!(doc.stats().evaluated.contains(&pattern));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_eq!(doc.bodies().len(), 3);
}

/// Sketch2 (F3) with a 2 mm circle at (10, 10), cut 5 mm up into the block
/// from its bottom by Extrude2 (F4): a pocket with a floor, and the
/// floor's name.
fn pocket(doc: &mut Document<MockKernel>) -> (FeatureUid, String) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_circle(sketch, [10.0, 10.0], &num(2.0))
        .unwrap()
        .region;
    let cut = add(
        doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "distance", "distance": 5}, "operation": "cut"}),
    );
    (cut, format!("{cut}:end({region})"))
}

fn grid(columns: u32, rows: u32, objects: &[FeatureUid]) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": objects},
           "direction1": {"axis": "x", "quantity": columns, "distance": 15},
           "direction2": {"axis": "y", "quantity": rows, "distance": 12},
           "distance_type": "spacing"})
}

/// [`grid`] naming its copies by their cells.
fn grid_of_cells(columns: u32, rows: u32, objects: &[FeatureUid]) -> Value {
    let mut value = grid(columns, rows, objects);
    value["cell_names"] = json!(true);
    value
}

#[test]
fn a_grid_names_its_copies_by_element_number_unless_asked() {
    let mut b = block();
    let (cut, floor) = pocket(&mut b.doc);
    let pattern = add(&mut b.doc, grid(3, 2, &[cut]));
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    // Copy (2, 1) is element 5, as designs and scripts made before name it.
    let names = face_names(&b.doc);
    let numbered = format!("{pattern}:inst5({floor})");
    assert!(names.contains(&numbered), "{numbered}: {names:?}");
    assert!(!names.iter().any(|n| n.contains(":copy")), "{names:?}");
}

fn face_names(doc: &Document<MockKernel>) -> Vec<String> {
    doc.body_shape("F2.b0".parse().unwrap())
        .expect("the block")
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn a_pocket_in_copy_2_1_of_a_grid_survives_a_change_of_the_counts() {
    let mut b = block();
    let (cut, floor) = pocket(&mut b.doc);
    let pattern = add(&mut b.doc, grid_of_cells(3, 2, &[cut]));
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    // With `cell_names` a grid's copies are named by their cells; the
    // first row keeps its element numbers, which are its steps.
    let saved: Value = serde_json::from_str(
        &b.doc
            .query(&format!(r#"{{"query": "feature", "uid": "{pattern}"}}"#))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(saved["def"]["cell_names"], json!(true));
    let copy = format!("{pattern}:copy2.1({floor})");
    let names = face_names(&b.doc);
    assert!(names.contains(&copy), "{copy}: {names:?}");
    assert!(
        names.contains(&format!("{pattern}:inst2({floor})")),
        "{names:?}"
    );
    // (Element 5 is copy (2, 1): its number names no face.)
    assert!(
        !names
            .iter()
            .any(|n| n.starts_with(&format!("{pattern}:inst5(")))
    );

    // A pocket on the floor of copy (2, 1) (the mock kernel's plane of the
    // floor: 5 mm up, facing down into the pocket's opening).
    b.doc.kernel().surfaces.borrow_mut().insert(
        copy.clone(),
        SurfaceGeometry::Plane {
            origin: [40.0, 22.0, 5.0],
            normal: [0.0, 0.0, -1.0],
        },
    );
    let result = b
        .doc
        .command(
            &json!({"cmd": "sketch.create", "plane": {"face": copy, "body": "F2.b0"}}).to_string(),
        )
        .unwrap();
    let sketch: FeatureUid = serde_json::from_str::<Value>(&result).unwrap()["uid"]
        .as_str()
        .expect("the sketch's uid")
        .parse()
        .unwrap();
    let region = b
        .doc
        .add_circle(sketch, [40.0, 22.0], &num(1.0))
        .unwrap()
        .region;
    let deeper = add(
        &mut b.doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "distance", "distance": 2}, "operation": "cut"}),
    );
    assert_eq!(status(&b.doc, sketch), FeatureStatus::Ok);
    assert_eq!(status(&b.doc, deeper), FeatureStatus::Ok);

    // 3 × 2 to 4 × 3 (an edit that leaves `cell_names` out keeps it): copy
    // (2, 1) is still there by its name, and the pocket on it with it, with
    // nothing found under another name.
    b.doc
        .edit_feature(pattern, &def(grid(4, 3, &[cut])))
        .unwrap();
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    let names = face_names(&b.doc);
    assert!(names.contains(&copy), "{copy}: {names:?}");
    assert!(
        names.contains(&format!("{pattern}:copy3.2({floor})")),
        "{names:?}"
    );
    for uid in [sketch, deeper] {
        assert_eq!(status(&b.doc, uid), FeatureStatus::Ok, "{uid}");
        assert!(
            b.doc.warnings(uid).is_empty(),
            "{uid}: {:?}",
            b.doc.warnings(uid)
        );
    }
    // The edit keeps the cell names.
    let saved: Value = serde_json::from_str(
        &b.doc
            .query(&format!(r#"{{"query": "feature", "uid": "{pattern}"}}"#))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(saved["def"]["cell_names"], json!(true));
}

/// The names of the hole's side faces on the block, sorted.
fn hole_sides(doc: &Document<MockKernel>) -> Vec<String> {
    let mut names: Vec<String> = face_names(doc)
        .into_iter()
        .filter(|f| f.contains("side(c1)"))
        .collect();
    names.sort();
    names
}

/// A symmetric path pattern of `objects` along the block's line c1 (from
/// (0, 0) to (60, 0)) from its middle, `quantity` copies 10 apart.
fn symmetric_along_c1(objects: &[FeatureUid], quantity: u32) -> Value {
    json!({"type": "path_pattern",
        "objects": {"type": "features", "features": objects},
        "path": {"type": "sketch_curve", "sketch": "F1", "curve": "c1"},
        "quantity": quantity, "distance": 10, "distance_type": "spacing",
        "start": 0.5, "symmetric": true, "compute": "identical"})
}

#[test]
fn a_path_pattern_names_its_copies_by_their_steps_when_asked() {
    let mut b = block();
    // A hole at (30, 10) through the block (Sketch2 F3, Extrude2 F4).
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_circle(sketch, [30.0, 10.0], &num(5.0))
        .unwrap()
        .region;
    let cut = add(
        &mut b.doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "through_all"}, "operation": "cut"}),
    );
    // Three on both sides of the original: steps 0, 1, -1.
    let mut value = symmetric_along_c1(&[cut], 3);
    value["cell_names"] = json!(true);
    let pattern = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    // The copy after the original keeps its element number, which is its
    // step; the one before it is named by its step, not as element 2.
    assert_eq!(
        hole_sides(&b.doc),
        [
            "F4:side(c1)".to_owned(),
            format!("{pattern}:copyn1.0(F4:side(c1))"),
            format!("{pattern}:inst1(F4:side(c1))"),
        ]
    );

    // Five (an edit that leaves `cell_names` out keeps it): steps 0, 1, 2,
    // -1, -2. Element 2 is now the copy two steps after the original; the
    // copy one step before it keeps its name.
    b.doc
        .edit_feature(pattern, &def(symmetric_along_c1(&[cut], 5)))
        .unwrap();
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    assert_eq!(
        hole_sides(&b.doc),
        [
            "F4:side(c1)".to_owned(),
            format!("{pattern}:copyn1.0(F4:side(c1))"),
            format!("{pattern}:copyn2.0(F4:side(c1))"),
            format!("{pattern}:inst1(F4:side(c1))"),
            format!("{pattern}:inst2(F4:side(c1))"),
        ]
    );
    let saved: Value = serde_json::from_str(
        &b.doc
            .query(&format!(r#"{{"query": "feature", "uid": "{pattern}"}}"#))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(saved["def"]["cell_names"], json!(true));
}

#[test]
fn a_path_pattern_names_its_copies_by_element_number_unless_asked() {
    let mut b = block();
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_circle(sketch, [30.0, 10.0], &num(5.0))
        .unwrap()
        .region;
    let cut = add(
        &mut b.doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "through_all"}, "operation": "cut"}),
    );
    let pattern = add(&mut b.doc, symmetric_along_c1(&[cut], 3));
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    // As designs and scripts made before name them: the copy one step
    // before the original is element 2.
    assert_eq!(
        hole_sides(&b.doc),
        [
            "F4:side(c1)".to_owned(),
            format!("{pattern}:inst1(F4:side(c1))"),
            format!("{pattern}:inst2(F4:side(c1))"),
        ]
    );
}
