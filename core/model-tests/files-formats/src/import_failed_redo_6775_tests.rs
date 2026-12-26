// SPDX-License-Identifier: MIT
//! A glTF or `.serp` file whose import fails half-way is taken back as a
//! whole (mitcad#6775), with the mock kernel: the design and Undo are as
//! before it, and Redo offers the step the user had undone, not the import
//! that failed. The other formats, Move to origin and Find Repeated Parts
//! are in `files-exchange`.

use std::sync::Arc;

use serde_json::json;

use mitcad_gltf::testfile as gltf;
use mitcad_model::testing::MockKernel;
use mitcad_model::{ComponentUid, Document, RecomputeMonitor, Transform};
use mitcad_model_api::DocumentApi;
use mitcad_serp::testfile as serp;

fn add(doc: &mut Document<MockKernel>, name: &str) {
    doc.add_component(Some(name), ComponentUid::ROOT, Transform::IDENTITY)
        .expect("the component is added");
}

/// `data` written as `name` into a folder of these tests' own.
fn written(data: &[u8], name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("mitcad-redo-6775-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, data).unwrap();
    path.to_string_lossy().into_owned()
}

/// Imports the file at `path` into a component of its own in a design where
/// the user undid a step; the import is cancelled when it adds the file's
/// bodies, after the component was made. The design, Undo and Redo must be
/// as before it, and Redo brings the user's step back.
fn cancelled_half_way_leaves_redo(path: &str) {
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, "Mine");
    add(&mut doc, "Undone");
    doc.undo().expect("a step to undo");
    let state = |doc: &Document<MockKernel>| {
        (
            doc.to_json(),
            doc.revision(),
            doc.undo_depth(),
            doc.redo_label().map(str::to_owned),
            doc.redo_revision(),
        )
    };
    let before = state(&doc);
    assert!(doc.redo_label().is_some());

    let monitor = Arc::new(RecomputeMonitor::new());
    *doc.kernel().cancel_on.borrow_mut() = Some(("adopt", Arc::clone(&monitor)));
    doc.set_monitor(Some(monitor));
    let import = json!({"cmd": "import_file", "path": path, "wrap": true});
    let error = doc
        .command(&import.to_string())
        .expect_err("the import fails")
        .to_string();
    assert_eq!(error, "the computation was canceled");
    assert_eq!(state(&doc), before);

    doc.set_monitor(None);
    assert!(doc.redo().is_some());
    let names: Vec<&str> = doc
        .assembly()
        .components
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["Mine", "Undone"]);
    assert_eq!(doc.redo_label(), None);
}

#[test]
fn a_gltf_file_that_fails_half_way_leaves_redo() {
    // The sample's plate alone: one body.
    let scene = gltf::TestScene {
        nodes: vec![gltf::TestNode::named("Plate", Some(0), &[])],
        roots: vec![0],
        ..gltf::assembly()
    };
    let (bytes, _) = gltf::write(&scene, &gltf::Form::Glb);
    cancelled_half_way_leaves_redo(&written(&bytes, "plate.glb"));
}

#[test]
fn a_serp_file_that_fails_half_way_leaves_redo() {
    let scene = serp::TestScene {
        layers: vec![serp::TestLayer::named("l1", "Solids", [0.8, 0.1, 0.1])],
        objects: vec![serp::TestObject::new(
            "Block",
            "l1",
            serp::TestShape::Bytes(b"6 box".to_vec()),
        )],
        ..serp::TestScene::default()
    };
    cancelled_half_way_leaves_redo(&written(&serp::write(&scene), "block.serp"));
}
