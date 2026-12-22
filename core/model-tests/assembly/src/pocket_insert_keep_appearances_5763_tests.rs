// SPDX-License-Identifier: MIT
//! Pocket Insert's Keep Appearances (mitcad#5763, after Combine's,
//! mitcad#5759): the pocket's faces that came from the seated part keep
//! the part's look in the target of another component; the target's own
//! faces keep the target's. Off (left out), the pocket shows the target's
//! look alone, as before.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;

use crate::pocket_insert_3672_tests::sample;

const WHITE: &str = "paint_white";
const BLACK: &str = "paint_black";

/// The names of a body's faces.
fn names(doc: &Document<MockKernel>, body: BodyUid) -> Vec<String> {
    doc.kernel()
        .faces(doc.body_shape(body).expect("the body"))
        .unwrap()
        .into_iter()
        .map(|face| face.names[0].clone())
        .collect()
}

/// The sample's pocket in a white target by a black part, without a
/// clearance (the part's faces as they are): the document, the target and
/// the part.
fn pocket(keep: bool) -> (Document<MockKernel>, BodyUid, BodyUid) {
    let (mut doc, mut input, target, part, _) = sample();
    doc.set_body_appearance(target, Some(WHITE)).unwrap();
    doc.set_body_appearance(part, Some(BLACK)).unwrap();
    if let Value::Object(fields) = &mut input {
        fields.remove("clearance");
    }
    if keep {
        input["keep_appearances"] = json!(true);
    }
    let uid = doc.add_feature(&def(input), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    (doc, target, part)
}

#[test]
fn the_pocket_keeps_the_seated_part_look() {
    let (doc, target, part) = pocket(true);
    let part_faces: BTreeSet<String> = names(&doc, part).into_iter().collect();
    let from_part: BTreeSet<String> = names(&doc, target)
        .into_iter()
        .filter(|face| part_faces.contains(face))
        .collect();
    assert!(!from_part.is_empty(), "the pocket holds the part's faces");
    let looks = doc.kept_face_looks(target);
    for look in &looks {
        assert_eq!(look.appearance, BLACK, "{look:?}");
        assert_eq!(look.from, part, "{look:?}");
    }
    let kept: BTreeSet<String> = looks.into_iter().map(|look| look.face).collect();
    assert_eq!(kept, from_part);
    assert!(doc.to_json().contains("keep_appearances"));
}

#[test]
fn the_pocket_with_the_option_off_keeps_no_look() {
    let (doc, target, _) = pocket(false);
    assert!(doc.kept_face_looks(target).is_empty());
    assert!(!doc.to_json().contains("keep_appearances"));
}
