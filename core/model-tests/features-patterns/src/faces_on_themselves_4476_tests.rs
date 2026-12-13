// SPDX-License-Identifier: MIT
//! Mirrors of faces whose copy lands where the faces are (mitcad#4476): a
//! pocket symmetric about the mirror plane, mirrored onto itself, touches
//! the body only where the pocket is and changes nothing; the mirror says
//! so in a warning instead of failing as if its copy reached no body. A
//! copy elsewhere that reaches no body still fails. With the mock kernel:
//! the tool of the faces has the block's bounds, booleans touch nothing
//! (`MockKernel::touch`), and copies are compared by their bounds
//! (`MockKernel::copies_by_bounds`).

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use serde_json::json;

const ON_ITSELF: &str =
    "every copy of the faces lands where the faces are, so the body does not change";

/// The block (60 x 40 x 20, `F2.b0`) with a face of it mirrored as a
/// pocket's faces across the plane x = `x`: the document and the mirror.
/// The block stays as it was.
fn mirrored_faces(x: f64) -> (Document<MockKernel>, FeatureUid) {
    let mut b = block();
    let face = b
        .doc
        .body_shape(b.body)
        .expect("the block")
        .faces
        .first()
        .expect("a face")
        .to_string();
    let before = b.history(b.body);
    {
        let kernel = b.doc.kernel();
        kernel.voids.set(true);
        kernel.measures.set(true);
        kernel.copies_by_bounds.set(true);
        *kernel.touch.borrow_mut() = Some(vec![false]);
    }
    let uid = b
        .doc
        .add_feature(
            &def(json!({"type": "mirror",
                        "objects": {"type": "faces", "body": b.body.to_string(), "faces": [face]},
                        "plane": {"type": "fixed", "origin": [x, 0, 0], "normal": [1, 0, 0]}})),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(b.history(b.body), before);
    (b.doc, uid)
}

#[test]
fn faces_mirrored_onto_themselves_warn() {
    let (doc, uid) = mirrored_faces(30.0);
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(doc.warnings(uid), [ON_ITSELF]);
}

#[test]
fn faces_mirrored_elsewhere_reaching_no_body_fail() {
    let (doc, uid) = mirrored_faces(40.0);
    assert!(
        matches!(doc.status(uid), Some(FeatureStatus::Failed(e))
            if e.message.contains("no copy of the faces reaches the body")),
        "{:?}",
        doc.status(uid)
    );
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
}
