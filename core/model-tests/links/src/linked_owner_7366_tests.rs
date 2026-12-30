// SPDX-License-Identifier: MIT
//! Picks on a linked body whose id changed (mitcad#7366), with the mock
//! kernel: a joint on a face and a balloon on an edge of a linked block
//! follow it when the feature that made it in the design was replaced, and
//! stay when it was not; the preview says what the update does, and the
//! design opened and updated again stays as it is.
//!
//! And what a joint says whose geometry was not found: its body is not
//! there, or its face is marked. A person reads that another body may have
//! the geometry, or that it was not found, and to pick it again; the ids are
//! in the detail. Picked again, the same joint holds. Which picks are
//! followed is `linked_faces/owner.rs`'s unit tests, the whole way with the
//! kernel `cli.link_body_replaced`.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::{BaseBody, FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model::{Document, FeatureStatus, FileFormat, InsertOptions};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = doc.command(&command.to_string()).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// What a person reads of the feature's failure, and its detail.
fn failure(doc: &Document<MockKernel>, uid: FeatureUid) -> (String, String) {
    match doc.status(uid) {
        Some(FeatureStatus::Failed(error)) => (error.message.clone(), error.detail.clone()),
        other => panic!("{uid} did not fail: {other:?}"),
    }
}

const PART: &str = "blocks.mitcad";

/// A mock kernel to which every face of a linked body is a plane.
fn planes() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    for feature in 1..8 {
        for number in 0..40 {
            kernel.surfaces.borrow_mut().insert(
                format!("F{feature}:import({number})"),
                SurfaceGeometry::Plane {
                    origin: [0.0; 3],
                    normal: [0.0, 0.0, -1.0],
                },
            );
        }
    }
    kernel
}

/// A design of two blocks, `height` high, saved into the folder.
fn blocks(dir: &Path, height: f64) {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    for x in [0, 20] {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [x, 0],
                   "length": 10, "width": 10, "height": height, "operation": "new_body"}}),
        );
    }
    std::fs::write(dir.join(PART), doc.to_json()).unwrap();
}

fn opened(saved: &str, dir: &Path) -> Document<MockKernel> {
    let mut doc = Document::from_json_at(saved, &dir.join("holder.mitcad"), planes()).unwrap();
    doc.recompute();
    doc
}

/// The joint's pick, the balloon's, and what else the design keeps of them.
fn picks(doc: &Document<MockKernel>) -> (Value, Value, Value) {
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let features = saved["features"].as_array().unwrap();
    let mut joint = features
        .iter()
        .find(|f| f["type"] == "joint")
        .unwrap()
        .clone();
    let geometry = joint["a"]["geometry"].take();
    let view = &saved["drawings"][0]["sheets"][0]["views"][0];
    (geometry, view["annotations"][0]["picks"][0].clone(), joint)
}

/// The names in the linked design of the faces that a pick names.
fn names(doc: &Document<MockKernel>, pick: &Value) -> Vec<Vec<String>> {
    let body: BodyUid = pick["body"].as_str().unwrap().parse().unwrap();
    let state = doc.state();
    let feature = state.features.iter().find(|f| f.uid == body.feature);
    let FeatureDef::Base(base) = &feature.unwrap().def else {
        panic!("{body} is not linked");
    };
    let record = |body: &BaseBody| body.source.clone().unwrap().faces;
    let first: usize = base
        .bodies
        .iter()
        .take_while(|b| !std::ptr::eq(*b, base.body_numbered(body.index).unwrap()))
        .map(|b| record(b).len())
        .sum();
    let faces = record(base.body_numbered(body.index).unwrap());
    let text = pick.to_string();
    (0..faces.len())
        .filter(|i| text.contains(&format!(":import({})", first + i)))
        .map(|i| faces[i].clone())
        .collect()
}

#[test]
fn picks_stay_on_a_linked_body_whose_id_changed_as_on_one_that_kept_it() {
    let dir = mitcad_model::testing::unique_temp_dir("linked-owner-follow-7366");
    std::fs::create_dir_all(&dir).unwrap();
    blocks(&dir, 10.0);
    let mut doc = Document::new(planes());
    let reply = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": PART, "name": "Blocks",
               "base": dir.to_string_lossy()}),
    );
    let component: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let occurrence = reply["occurrence"].clone();
    let bodies = doc.component_bodies(component);
    let second = *bodies.iter().max().unwrap();
    assert_eq!((bodies.len(), second.index), (2, 1));
    // A joint on a face of the second block, a balloon on an edge of it.
    let shape = doc.body_shape(second).unwrap();
    let face = shape.faces[2].to_string();
    let edge = EdgeName::new(shape.faces[2].clone(), shape.faces[3].clone()).to_string();
    let joint = command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": occurrence, "geometry": {"body": second, "face": face}},
               "b": {"geometry": {"point": [0, 0, 0]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    let uid: FeatureUid = joint["uid"].as_str().unwrap().parse().unwrap();
    for step in [
        json!({"cmd": "add_drawing", "size": "A3"}),
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "balloon",
               "picks": [{"body": second, "occurrence": occurrence, "edge": edge}]}),
    ] {
        command(&mut doc, step);
    }
    let saved = doc.to_json();
    let before = picks(&doc);
    let (on_face, on_edge) = (names(&doc, &before.0), names(&doc, &before.1));
    assert_eq!((on_face.len(), on_edge.len()), (1, 2));

    blocks(&dir, 15.0);
    for replaced in [false, true] {
        // As when another feature of the design made the second block
        // before: the block's record names that feature's body.
        let mut state = opened(&saved, &dir).state().clone();
        for f in state.features.iter_mut().filter(|_| replaced) {
            if f.uid == second.feature
                && let FeatureDef::Base(base) = &mut Arc::make_mut(f).def
            {
                base.bodies[1].source.as_mut().unwrap().body = "F9.b0".to_owned();
            }
        }
        let mut doc = Document::from_state(planes(), state);
        doc.recompute();
        let preview = doc
            .link_update_preview(Some(component), Some(&dir))
            .unwrap();
        assert_eq!(preview.updated, [component], "{replaced}: {preview:?}");
        assert!(preview.broken.is_empty(), "{replaced}: {preview:?}");
        assert_eq!(picks(&doc), before, "{replaced}: the preview changed it");
        let done = doc.update_link(Some(component), Some(&dir)).unwrap();
        assert!(done.broken.is_empty(), "{replaced}: {done:?}");
        assert_eq!(done.messages, preview.messages, "{replaced}");

        // The body: a new id where it was replaced, never a vacant one.
        let after = picks(&doc);
        let expected = BodyUid::new(second.feature, if replaced { 2 } else { 1 });
        for pick in [&after.0, &after.1] {
            assert_eq!(pick["body"], json!(expected), "{replaced}: {pick}");
            assert!(!pick.to_string().contains(":replaced("), "{pick}");
        }
        assert_eq!(names(&doc, &after.0), on_face, "{replaced}");
        assert_eq!(names(&doc, &after.1), on_edge, "{replaced}");
        assert_eq!(after.2, before.2, "{replaced}: more of the joint changed");
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{replaced}");

        // Opened and updated again: as it is.
        let mut again = opened(&doc.to_json(), &dir);
        let done = again.update_links_done(Some(&dir)).unwrap();
        assert!(done.updated.is_empty(), "{replaced}: {done:?}");
        let done = again.update_link(Some(component), Some(&dir)).unwrap();
        assert!(done.updated.is_empty(), "{replaced}: {done:?}");
        assert_eq!(picks(&again), after, "{replaced}");
    }
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_joint_whose_linked_geometry_was_not_found_says_to_pick_it_again() {
    // A block linked, joined by its first face to a point.
    let dir = mitcad_model::testing::unique_temp_dir("linked-owner-7366");
    std::fs::create_dir_all(&dir).unwrap();
    let mut source = Document::new(MockKernel::default());
    let sketch = source.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = source
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    source
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    source
        .save_file(&dir.join("block.mitcad"), FileFormat::Auto)
        .unwrap();
    let mut doc = Document::new(MockKernel::default());
    let options = InsertOptions {
        link: true,
        base: Some(dir.clone()),
        ..InsertOptions::default()
    };
    let (component, occurrence) = doc.insert_component("block.mitcad", &options).unwrap();
    let feature = doc
        .state()
        .assembly
        .component(component)
        .and_then(|c| c.link.as_ref())
        .map(|l| l.feature)
        .unwrap();
    let name = doc.assembly().name(component);
    let face = format!("{feature}:import(0)");
    let surfaces = |doc: &Document<MockKernel>| {
        doc.kernel().surfaces.borrow_mut().insert(
            face.clone(),
            SurfaceGeometry::Plane {
                origin: [5.0, 5.0, 5.0],
                normal: [0.0, 0.0, 1.0],
            },
        );
    };
    surfaces(&doc);
    let joint = |body: String, face: &str| json!({"occurrence": occurrence.to_string(), "geometry": {"body": body, "face": face}});
    let reply = command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid", "a": joint(format!("{feature}.b0"), &face),
               "b": {"geometry": {"point": [0.0, 0.0, 0.0]}}}),
    );
    let uid: FeatureUid = reply["uid"].as_str().unwrap().parse().unwrap();
    assert!(
        !matches!(doc.status(uid), Some(FeatureStatus::Failed(_))),
        "{:?}",
        doc.status(uid)
    );

    // The body comes in under another number, as after its feature in the
    // design was replaced.
    let mut state = doc.state().clone();
    for f in &mut state.features {
        if f.uid == feature
            && let FeatureDef::Base(base) = &mut Arc::make_mut(f).def
        {
            base.bodies[0].number = Some(3);
        }
    }
    let mut doc = Document::from_state(MockKernel::default(), state);
    surfaces(&doc);
    doc.recompute();
    let (said, detail) = failure(&doc, uid);
    assert!(
        said.contains(&format!("no longer in the linked design of {name}"))
            && said.contains("another body may have its geometry now, so pick the geometry again"),
        "{said}"
    );
    assert!(!said.contains(".b0") && !said.contains("import("), "{said}");
    assert!(detail.contains(&format!("{feature}.b0")), "{detail}");

    // On the body as it is, a face marked by the update: it was not found.
    let mut def = command_def(&doc, uid);
    def["a"]["geometry"] = json!({"body": format!("{feature}.b3"),
                                  "face": format!("{feature}:replaced({face})")});
    let _ = doc.command(&json!({"cmd": "edit_feature", "uid": uid, "def": def}).to_string());
    let (said, detail) = failure(&doc, uid);
    assert!(
        said.contains(&format!(
            "the face it uses was not found when the linked design of {name} was read again: pick \
             the face again"
        )),
        "{said}"
    );
    assert!(!said.contains("replaced("), "{said}");
    assert!(detail.contains(":replaced("), "{detail}");

    // Picked again: the same joint holds.
    def["a"]["geometry"] = json!({"body": format!("{feature}.b3"), "face": face});
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": def}),
    );
    assert!(
        !matches!(doc.status(uid), Some(FeatureStatus::Failed(_))),
        "{:?}",
        doc.status(uid)
    );
    mitcad_model::testing::remove_temp(&dir);
}

/// A feature's definition as the `feature` query gives it.
fn command_def(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let text = doc
        .query(&json!({"query": "feature", "uid": uid}).to_string())
        .unwrap();
    serde_json::from_str::<Value>(&text).unwrap()["def"].clone()
}
