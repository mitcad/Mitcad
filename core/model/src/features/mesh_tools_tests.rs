// SPDX-License-Identifier: MIT
//! The mesh edit features (mitcad#1871) on the mock kernel: each makes new
//! bodies of a mesh body, hides it in the same undo step, says what it did
//! and refuses what it cannot take. The mock kernel's mesh of a mesh body is
//! its box, 10 mm each way (12 triangles); the algorithms on synthetic
//! scanned meshes are tested in `mesh_tools/tests.rs`.

use serde_json::{Value, json};

use crate::exchange::{BaseInput, ImportBody};
use crate::features::FeatureDef;
use crate::ids::{BodyUid, FeatureUid};
use crate::test_support::{block, def, fails_and_leaves_redo, undo_a_step};
use crate::testing::{MockKernel, MockShape};
use crate::{Document, FeatureStatus};

/// Block (F2.b0) and a mesh body (F3.b0 from the base feature "scan").
fn block_and_mesh() -> (Document<MockKernel>, BodyUid) {
    let mut b = block();
    let imported = b
        .doc
        .add_base_feature(BaseInput {
            name: Some("scan".to_owned()),
            ..BaseInput::new(vec![ImportBody {
                name: Some("Scan".to_owned()),
                color: None,
                shape: MockShape::imported("mesh", 1),
                face_colors: Vec::new(),
            }])
        })
        .unwrap();
    let mesh = imported.bodies[0].uid;
    assert_eq!(mesh.to_string(), "F3.b0");
    (b.doc, mesh)
}

/// Adds a feature; it evaluates.
fn add(doc: &mut Document<MockKernel>, definition: Value) -> FeatureUid {
    let uid = doc.add_feature(&def(definition), None).unwrap().uid;
    assert!(
        matches!(doc.status(uid), Some(FeatureStatus::Ok)),
        "{:?}",
        doc.status(uid)
    );
    uid
}

/// A new mesh body (its one face named after the feature) and the mesh
/// body hidden, one undo step with the feature.
fn assert_new_mesh_body(
    doc: &mut Document<MockKernel>,
    mesh: BodyUid,
    uid: FeatureUid,
    name: &str,
) {
    assert_eq!(doc.feature(uid).unwrap().name, name);
    let made = BodyUid::new(uid, 0);
    let shape = doc.body_shape(made).unwrap();
    assert!(shape.history.contains(",mesh"), "{}", shape.history);
    assert_eq!(shape.faces[0].to_string(), format!("{uid}:import(0)"));
    assert!(doc.body_shape(mesh).is_some());
    assert!(!doc.body_attributes(mesh).visible);
    assert!(doc.body_attributes(made).visible);
    assert_eq!(doc.undo().as_deref(), Some(format!("Add {name}").as_str()));
    assert!(doc.feature(uid).is_none());
    assert!(doc.body_attributes(mesh).visible);
}

#[test]
fn decimate_makes_a_new_mesh_body_and_hides_the_scan() {
    let (mut doc, mesh) = block_and_mesh();
    let uid = add(
        &mut doc,
        json!({"type": "mesh_decimate", "body": "F3.b0", "triangles": 8}),
    );
    // A cube's corners are all sharp: nothing to take away.
    assert_eq!(
        doc.infos(uid),
        ["Decimated to 12 triangles (from 12); the surface moved up to 0 mm"]
    );
    assert_new_mesh_body(&mut doc, mesh, uid, "Decimate1");
}

#[test]
fn decimate_needs_a_count_or_a_tolerance_and_takes_mesh_bodies_only() {
    let (mut doc, mesh) = block_and_mesh();
    let error = doc
        .add_feature(
            &def(json!({"type": "mesh_decimate", "body": "F3.b0"})),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("a triangle count, a tolerance or both"),
        "{error}"
    );
    let error = doc
        .add_feature(
            &def(json!({"type": "mesh_decimate", "body": "F3.b0", "triangles": 2.5})),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("a whole number of at least 4"), "{error}");
    // The block is a solid: refused in words, the body named only for agents.
    let error = doc
        .add_feature(
            &def(json!({"type": "mesh_decimate", "body": "F2.b0", "tolerance": 0.1})),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("Decimate works on mesh bodies"), "{error}");
    assert!(doc.body_attributes(mesh).visible);
}

/// The feature's Decimate definition.
fn decimate_def(doc: &Document<MockKernel>, uid: FeatureUid) -> crate::features::MeshDecimateDef {
    let FeatureDef::MeshDecimate(decimate) = &doc.feature(uid).unwrap().def else {
        panic!("not a decimate");
    };
    decimate.clone()
}

#[test]
fn decimate_keeps_the_share_it_was_given() {
    // Decimate Mesh's Keep (%) is the feature's own input (mitcad#3528):
    // a share kept as given, its count worked out of the mesh.
    let (mut doc, mesh) = block_and_mesh();
    let uid = add(
        &mut doc,
        json!({"type": "mesh_decimate", "body": "F3.b0", "keep": "25", "sharp_angle": "30 deg"}),
    );
    let decimate = decimate_def(&doc, uid);
    assert!(decimate.triangles.is_none());
    let keep = doc.parameters().get(decimate.keep.unwrap()).unwrap();
    assert_eq!(keep.comment(), "Decimate1 keep");
    // A percentage: no unit.
    assert!(keep.unit().is_unitless());
    assert!(crate::parameters::slot_unit("keep").is_unitless());
    assert!((keep.value() - 25.0).abs() < 1e-12, "{}", keep.value());
    assert_eq!(
        doc.infos(uid),
        ["Decimated to 12 triangles (from 12); the surface moved up to 0 mm"]
    );
    // Changed to another share and back to a count: each edit holds.
    doc.edit_feature(
        uid,
        &def(json!({"type": "mesh_decimate", "body": "F3.b0", "keep": "40"})),
    )
    .unwrap();
    let decimate = decimate_def(&doc, uid);
    let keep = doc.parameters().get(decimate.keep.unwrap()).unwrap();
    assert!((keep.value() - 40.0).abs() < 1e-12, "{}", keep.value());
    doc.edit_feature(
        uid,
        &def(json!({"type": "mesh_decimate", "body": "F3.b0", "triangles": 8})),
    )
    .unwrap();
    let decimate = decimate_def(&doc, uid);
    assert!(decimate.keep.is_none());
    assert!(decimate.triangles.is_some());
    assert!(matches!(doc.status(uid), Some(FeatureStatus::Ok)));
    // Each edit is an undo step of its own: undone, the share is 25 again.
    assert!(doc.undo().is_some());
    assert!(doc.undo().is_some());
    let decimate = decimate_def(&doc, uid);
    assert!(decimate.triangles.is_none());
    let keep = doc.parameters().get(decimate.keep.unwrap()).unwrap();
    assert!((keep.value() - 25.0).abs() < 1e-12, "{}", keep.value());
    assert_new_mesh_body(&mut doc, mesh, uid, "Decimate1");
}

#[test]
fn decimate_share_counts_rounded_and_at_least_four() {
    // 25 percent of 145566 is 36391.5: rounded; shares that round to the
    // same count stay apart in the definition (the feature keeps its share).
    assert_eq!(super::keep_target(145_566, 25.0), 36_392);
    assert_eq!(super::keep_target(145_566, 25.0003), 36_392);
    assert_eq!(super::keep_target(145_566, 50.0), 72_783);
    assert_eq!(super::keep_target(145_566, 100.0), 145_566);
    assert_eq!(super::keep_target(12, 10.0), 4);
}

#[test]
fn decimate_refuses_a_share_out_of_range_or_beside_a_count() {
    let (mut doc, _) = block_and_mesh();
    for keep in ["0", "150"] {
        let error = doc
            .add_feature(
                &def(json!({"type": "mesh_decimate", "body": "F3.b0", "keep": keep})),
                None,
            )
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("the share of the triangles to keep must be more than 0"),
            "{error}"
        );
    }
    let error = doc
        .add_feature(
            &def(json!({"type": "mesh_decimate", "body": "F3.b0", "triangles": 8, "keep": "50"})),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("not both"), "{error}");
}

#[test]
fn repair_says_what_it_fixed() {
    let (mut doc, mesh) = block_and_mesh();
    let uid = add(
        &mut doc,
        json!({"type": "mesh_repair", "body": "F3.b0", "tolerance": 0.01, "max_hole": 5}),
    );
    assert_eq!(doc.infos(uid), ["the mesh needed no repair"]);
    assert!(doc.warnings(uid).is_empty());
    assert_new_mesh_body(&mut doc, mesh, uid, "Repair1");
}

#[test]
fn remove_region_by_triangles_brush_and_lasso() {
    let (mut doc, mesh) = block_and_mesh();
    let uid = add(
        &mut doc,
        json!({"type": "mesh_remove", "body": "F3.b0", "triangles": [0, 1], "fill": true}),
    );
    // A line for each count, each a whole message (mitcad#3077).
    assert_eq!(
        doc.infos(uid),
        [
            "Removed 2 triangles from the mesh",
            "Filled 1 hole in the mesh"
        ]
    );
    assert_new_mesh_body(&mut doc, mesh, uid, "RemoveRegion1");
    // A lasso round the top seen from above, and a brush at a corner.
    let uid = add(
        &mut doc,
        json!({"type": "mesh_remove", "body": "F3.b0",
               "lassos": [{"normal": [0, 0, 1],
                           "points": [[-1, -1, 20], [11, -1, 20], [11, 11, 20], [-1, 11, 20]]}]}),
    );
    assert_eq!(doc.infos(uid), ["Removed 2 triangles from the mesh"]);
    doc.undo();
    let uid = add(
        &mut doc,
        json!({"type": "mesh_remove", "body": "F3.b0", "brush": [[0, 0, 0]], "radius": "8 mm"}),
    );
    assert!(
        doc.infos(uid)[0].starts_with("Removed "),
        "{:?}",
        doc.infos(uid)
    );
    doc.undo();
    // Nothing picked, and a brush without a radius: refused.
    let error = doc
        .add_feature(&def(json!({"type": "mesh_remove", "body": "F3.b0"})), None)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("needs a lasso, a brush stroke or triangles"),
        "{error}"
    );
    let error = doc
        .add_feature(
            &def(json!({"type": "mesh_remove", "body": "F3.b0", "brush": [[0, 0, 0]]})),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("a brush needs its radius"), "{error}");
    let error = doc
        .add_feature(
            &def(json!({"type": "mesh_remove", "body": "F3.b0", "triangles": [500]})),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("picks no triangle"), "{error}");
}

#[test]
fn segment_makes_a_body_per_region() {
    let (mut doc, mesh) = block_and_mesh();
    let uid = add(
        &mut doc,
        json!({"type": "mesh_segment", "body": "F3.b0", "angle": "20 deg", "tolerance": 0.05}),
    );
    assert_eq!(
        doc.infos(uid),
        ["Found 6 regions of the mesh; planes: 6, cylinders: 0, free-form: 0"]
    );
    for k in 0..6 {
        let shape = doc.body_shape(BodyUid::new(uid, k)).unwrap();
        assert_eq!(shape.faces[0].to_string(), format!("{uid}:import({k})"));
    }
    assert!(doc.body_shape(BodyUid::new(uid, 6)).is_none());
    assert!(!doc.body_attributes(mesh).visible);
    let error = doc
        .add_feature(
            &def(
                json!({"type": "mesh_segment", "body": "F3.b0", "angle": "120 deg",
                        "tolerance": 0.05}),
            ),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("at most 90 degrees"), "{error}");
}

#[test]
fn fit_surface_makes_a_surface_body() {
    let (mut doc, mesh) = block_and_mesh();
    // A cube is no plane: the chosen plane is built with a warning.
    let uid = add(
        &mut doc,
        json!({"type": "mesh_fit_surface", "body": "F3.b0", "surface": "plane", "tolerance": 0.05}),
    );
    let made = BodyUid::new(uid, 0);
    let shape = doc.body_shape(made).unwrap();
    assert!(shape.history.contains("boundary"), "{}", shape.history);
    assert!(doc.kernel().count("boundary_body") >= 1);
    assert!(
        doc.infos(uid)[0].starts_with("Fitted a plane; the mesh lies within 5 mm"),
        "{:?}",
        doc.infos(uid)
    );
    assert_eq!(
        doc.warnings(uid),
        ["the fitted plane lies up to 5 mm from the mesh, more than the tolerance 0.05 mm"]
    );
    assert!(!doc.body_attributes(mesh).visible);
    doc.undo();
    // Auto: a cube's eight corners lie on a cylinder (tried before a
    // sphere) about an axis through two faces' middles.
    let uid = add(
        &mut doc,
        json!({"type": "mesh_fit_surface", "body": "F3.b0", "tolerance": 0.05}),
    );
    assert!(
        doc.infos(uid)[0].starts_with("Fitted a cylinder of radius 7.0711 mm"),
        "{:?}",
        doc.infos(uid)
    );
    assert!(doc.warnings(uid).is_empty());
}

/// Sections of the mesh into sketches on a plane 5 above XY and two more
/// 2 apart: a square of four lines each, one undo step; a solid body is
/// refused and leaves nothing behind.
#[test]
fn mesh_sections_into_a_series_of_sketches() {
    use crate::features::SketchPlane;
    use crate::{MeshSectionRequest, SectionTarget};
    let (mut doc, mesh) = block_and_mesh();
    let plane = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 5}}),
    );
    let depth = doc.undo_depth();
    let made = doc
        .mesh_sections(&MeshSectionRequest {
            target: SectionTarget::Plane(SketchPlane::Construction(plane)),
            body: mesh,
            tolerance: 0.05,
            count: 3,
            spacing: 2.0,
        })
        .unwrap();
    assert_eq!(made.sketches.len(), 3);
    assert_eq!(
        (made.lines, made.arcs, made.circles, made.missed),
        (12, 0, 0, 0)
    );
    for sketch in &made.sketches {
        let FeatureDef::Sketch(def) = &doc.feature(*sketch).unwrap().def else {
            panic!("{sketch} is no sketch");
        };
        let lines = def
            .entities
            .iter()
            .filter(|e| matches!(e.kind, crate::sketch::EntityKind::Line { .. }))
            .count();
        assert_eq!(lines, 4, "{sketch}");
    }
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo().as_deref(), Some("Mesh Sections"));
    assert!(made.sketches.iter().all(|s| doc.feature(*s).is_none()));

    // A plane beyond the mesh in the series: no sketch for it.
    let made = doc
        .mesh_sections(&MeshSectionRequest {
            target: SectionTarget::Plane(SketchPlane::Construction(plane)),
            body: mesh,
            tolerance: 0.05,
            count: 2,
            spacing: 20.0,
        })
        .unwrap();
    assert_eq!((made.sketches.len(), made.missed), (1, 1));
    doc.undo();

    let features = doc.features().count();
    let error = doc
        .mesh_sections(&MeshSectionRequest {
            target: SectionTarget::Plane(SketchPlane::Construction(plane)),
            body: BodyUid::new(FeatureUid(2), 0),
            tolerance: 0.05,
            count: 1,
            spacing: 0.0,
        })
        .unwrap_err()
        .to_string();
    assert!(error.contains("Mesh Section cuts mesh bodies"), "{error}");
    assert_eq!(doc.features().count(), features);
    assert_eq!(doc.undo_depth(), depth);
}

/// Whole Mesh (mitcad#5968): the mock kernel's mesh, a 10 mm box from
/// z 0 to 10, and a plane 5 below XY that misses it. From Plane fails
/// there and leaves nothing; Whole Mesh with five sections makes five new
/// sketches, each a square, at z 1, 3, 5, 7 and 9 (steps of 2, the ends
/// half a step inside the box), and no sketch on the plane itself.
#[test]
fn mesh_sections_over_the_whole_mesh() {
    use crate::features::SketchPlane;
    use crate::{MeshSectionRequest, SectionTarget};
    let (mut doc, mesh) = block_and_mesh();
    let below = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": -5}}),
    );
    let features = doc.features().count();
    let depth = doc.undo_depth();
    let error = doc
        .mesh_sections(&MeshSectionRequest {
            target: SectionTarget::Plane(SketchPlane::Construction(below)),
            body: mesh,
            tolerance: 0.05,
            count: 1,
            spacing: 0.0,
        })
        .unwrap_err()
        .to_string();
    assert!(error.contains("does not cut the mesh"), "{error}");
    assert_eq!(doc.features().count(), features);
    assert_eq!(doc.undo_depth(), depth);

    let made = doc
        .mesh_sections(&MeshSectionRequest {
            target: SectionTarget::WholeMesh(SketchPlane::Construction(below)),
            body: mesh,
            tolerance: 0.05,
            count: 5,
            // Not used by Whole Mesh.
            spacing: 0.0,
        })
        .unwrap();
    assert_eq!(made.sketches.len(), 5);
    assert_eq!(
        (made.lines, made.arcs, made.circles, made.missed),
        (20, 0, 0, 0)
    );
    assert_eq!(doc.features().count(), features + 5);
    let mut heights = Vec::new();
    for sketch in &made.sketches {
        let FeatureDef::Sketch(def) = &doc.feature(*sketch).unwrap().def else {
            panic!("{sketch} is no sketch");
        };
        assert!(
            matches!(doc.status(*sketch), Some(FeatureStatus::Ok)),
            "{sketch}"
        );
        let lines = def
            .entities
            .iter()
            .filter(|e| matches!(e.kind, crate::sketch::EntityKind::Line { .. }))
            .count();
        assert_eq!(lines, 4, "{sketch}");
        let frame = def.frame.as_ref().expect("a frame of its own");
        let near = |a: [f64; 3], b: [f64; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9);
        assert!(near(frame.x_axis, [1.0, 0.0, 0.0]), "{:?}", frame.x_axis);
        assert!(near(frame.y_axis, [0.0, 1.0, 0.0]), "{:?}", frame.y_axis);
        assert!(frame.origin[0].abs() < 1e-9 && frame.origin[1].abs() < 1e-9);
        heights.push(frame.origin[2]);
    }
    for (height, wanted) in heights.iter().zip([1.0, 3.0, 5.0, 7.0, 9.0]) {
        assert!((height - wanted).abs() < 1e-9, "{heights:?}");
    }
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo().as_deref(), Some("Mesh Sections"));
    assert_eq!(doc.features().count(), features);

    // The XY plane, on the box's bottom: the same five heights.
    let made = doc
        .mesh_sections(&MeshSectionRequest {
            target: SectionTarget::WholeMesh(SketchPlane::Xy),
            body: mesh,
            tolerance: 0.05,
            count: 5,
            spacing: 0.0,
        })
        .unwrap();
    assert_eq!((made.sketches.len(), made.missed), (5, 0));
    let FeatureDef::Sketch(last) = &doc.feature(made.sketches[4]).unwrap().def else {
        panic!("no sketch");
    };
    assert!((last.frame.as_ref().unwrap().origin[2] - 9.0).abs() < 1e-9);
    doc.undo();

    // A solid body is refused and leaves nothing behind.
    let error = doc
        .mesh_sections(&MeshSectionRequest {
            target: SectionTarget::WholeMesh(SketchPlane::Xy),
            body: BodyUid::new(FeatureUid(2), 0),
            tolerance: 0.05,
            count: 5,
            spacing: 0.0,
        })
        .unwrap_err()
        .to_string();
    assert!(error.contains("Mesh Section cuts mesh bodies"), "{error}");
    assert_eq!(doc.features().count(), features);
    assert_eq!(doc.undo_depth(), depth);
}

/// A Mesh Section whose plane misses the mesh fails when its sketch is
/// made: the sketch goes, and Redo offers the user's step, not the sketch
/// (mitcad#6778).
#[test]
fn a_mesh_section_that_fails_leaves_redo() {
    use crate::features::SketchPlane;
    use crate::{MeshSectionRequest, SectionTarget};
    let (mut doc, mesh) = block_and_mesh();
    let below = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": -5}}),
    );
    undo_a_step(&mut doc);
    let error = fails_and_leaves_redo(&mut doc, |doc| {
        doc.mesh_sections(&MeshSectionRequest {
            target: SectionTarget::Plane(SketchPlane::Construction(below)),
            body: mesh,
            tolerance: 0.05,
            count: 1,
            spacing: 0.0,
        })
    });
    assert!(error.contains("does not cut the mesh"), "{error}");
}

/// A refused section leaves none of its steps for Redo, and the step undone
/// before it can still be redone (mitcad#6473: Redo made the refused
/// command's empty sketch).
#[test]
fn a_refused_mesh_section_keeps_the_redo_steps() {
    use crate::features::SketchPlane;
    use crate::{MeshSectionRequest, SectionTarget};
    let (mut doc, mesh) = block_and_mesh();
    let offset = |distance: i32| {
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": distance}})
    };
    let below = add(&mut doc, offset(-5));
    add(&mut doc, offset(50));
    doc.undo().unwrap();
    let state = |doc: &Document<MockKernel>| {
        (
            doc.to_json(),
            doc.undo_depth(),
            doc.redo_label().map(str::to_owned),
            doc.redo_revision(),
        )
    };
    let before = state(&doc);
    assert!(before.2.is_some());
    let error = doc
        .mesh_sections(&MeshSectionRequest {
            target: SectionTarget::Plane(SketchPlane::Construction(below)),
            body: mesh,
            tolerance: 0.05,
            count: 1,
            spacing: 0.0,
        })
        .unwrap_err()
        .to_string();
    assert!(error.contains("does not cut the mesh"), "{error}");
    assert_eq!(state(&doc), before);
}
