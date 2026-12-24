// SPDX-License-Identifier: MIT
//! Mirrors and patterns of features repeat face drafts on the copies
//! (mitcad#3069): a boss with a drafted side mirrored gets its image's side
//! drafted about the image of the draft's fixed plane, pulled along the
//! image of its pull direction (a face's from the face into the material),
//! with the draft's angle. With the mock kernel, the tests check what the
//! kernel is asked to draft (`MockKernel::drafts`).

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{block, def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::FaceName;
use mitcad_model::{Document, FeatureStatus};
use serde_json::{Value, json};

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn faces(doc: &Document<MockKernel>) -> Vec<String> {
    let body: BodyUid = "F2.b0".parse().unwrap();
    doc.body_shape(body)
        .expect("the block")
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// What the kernel was asked to draft for `feature`.
fn drafts(doc: &Document<MockKernel>, feature: FeatureUid) -> Vec<String> {
    doc.kernel()
        .drafts
        .borrow()
        .iter()
        .filter(|d| d.starts_with(&format!("{feature}: ")))
        .cloned()
        .collect()
}

/// The block (60 x 40 x 20, `F2.b0`, its top face a plane at z = 20 out
/// along +Z) with a round boss on its top at (10, 10), joined, and the
/// boss's side drafted by 0.05 rad about `plane` (the top face when null),
/// pulled the other way with `flip`: the document, the boss, its side and
/// the draft.
fn drafted_boss(
    plane: Value,
    flip: bool,
) -> (Document<MockKernel>, FeatureUid, FaceName, FeatureUid) {
    drafted_boss_pulled(plane, flip, Value::Null)
}

/// [`drafted_boss`] with the draft's `pull` (mitcad#4619; none when null).
fn drafted_boss_pulled(
    plane: Value,
    flip: bool,
    pull: Value,
) -> (Document<MockKernel>, FeatureUid, FaceName, FeatureUid) {
    drafted_boss_with(plane, flip, pull, json!({}))
}

/// [`drafted_boss_pulled`] with more of the draft's fields (`extra`).
fn drafted_boss_with(
    plane: Value,
    flip: bool,
    pull: Value,
    extra: Value,
) -> (Document<MockKernel>, FeatureUid, FaceName, FeatureUid) {
    let mut b = block();
    let top = FaceName::end(b.extrude, b.region.clone());
    b.doc.kernel().surfaces.borrow_mut().insert(
        top.to_string(),
        SurfaceGeometry::Plane {
            origin: [0.0, 0.0, 20.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_circle(sketch, [10.0, 10.0], &num(5.0))
        .unwrap()
        .region;
    let boss = add(
        &mut b.doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "start": {"type": "offset", "offset": 20},
               "extent": {"type": "distance", "distance": 10},
               "operation": "join", "participants": ["F2.b0"]}),
    );
    let side: FaceName = faces(&b.doc)
        .iter()
        .find(|f| f.starts_with(&format!("{boss}:side(")))
        .expect("the boss's side")
        .parse()
        .unwrap();
    let plane = match plane {
        Value::Null => json!({"body": "F2.b0", "face": top}),
        plane => plane,
    };
    let mut value = json!({"type": "draft", "body": "F2.b0", "faces": [side], "plane": plane,
                           "angle": 0.05, "flip": flip});
    if !pull.is_null() {
        value["pull"] = pull;
    }
    for (k, v) in extra.as_object().expect("fields") {
        value[k] = v.clone();
    }
    let draft = add(&mut b.doc, value);
    assert_eq!(status(&b.doc, draft), FeatureStatus::Ok);
    (b.doc, boss, side, draft)
}

/// A draft with a pull direction of its own (mitcad#4619): its image pulls
/// along the image of that direction, about the image of the plane.
#[test]
fn a_mirrored_draft_pulls_along_the_image_of_its_own_pull_direction() {
    let pull = json!({"type": "fixed", "origin": [0, 0, 0], "direction": [0.6, 0, 0.8]});
    let (mut doc, boss, side, draft) = drafted_boss_pulled(Value::Null, false, pull);
    let own = drafts(&doc, draft);
    assert_eq!(own.len(), 1, "{own:?}");
    assert!(
        own[0].starts_with(&format!("{draft}: {side} about face F2:end("))
            && own[0].ends_with(", pull (0.6, 0, 0.8)"),
        "{own:?}"
    );
    let uid = add(&mut doc, mirror(&[boss, draft]));
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(
        drafts(&doc, uid),
        [format!(
            "{uid}: {uid}:inst1({side}) about (60, 0, 20) (0, 0, -1), pull (-0.6, 0, 0.8)"
        )]
    );
}

fn mirror(objects: &[FeatureUid]) -> Value {
    json!({"type": "mirror", "objects": {"type": "features", "features": objects},
           "plane": {"type": "fixed", "origin": [30, 0, 0], "normal": [1, 0, 0]}})
}

#[test]
fn a_mirror_of_a_drafted_boss_drafts_the_image_about_the_mirrored_plane() {
    // Drafted about the block's top face: pulled from it into the block.
    let (mut doc, boss, side, draft) = drafted_boss(Value::Null, false);
    let own = drafts(&doc, draft);
    assert_eq!(own.len(), 1, "{own:?}");
    assert!(
        own[0].starts_with(&format!("{draft}: {side} about face F2:end(")),
        "{own:?}"
    );
    let uid = add(&mut doc, mirror(&[boss, draft]));
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
    // The image's side, drafted in one operation about the top face's
    // plane mirrored across x = 30, still pulled down into the block.
    let image = format!("{uid}:inst1({side})");
    assert!(faces(&doc).contains(&image), "{image}: {:?}", faces(&doc));
    assert_eq!(
        drafts(&doc, uid),
        [format!("{uid}: {image} about (60, 0, 20) (0, 0, -1)")]
    );
}

#[test]
fn copies_of_a_draft_turn_about_the_moved_plane_and_pull_direction() {
    // A fixed plane tilted towards +X: its image across x = 30 tilts
    // towards -X, the flip kept.
    let plane = json!({"type": "fixed", "origin": [10, 0, 20], "normal": [0.6, 0, 0.8]});
    let (mut doc, boss, side, draft) = drafted_boss(plane.clone(), true);
    let uid = add(&mut doc, mirror(&[boss, draft]));
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(
        drafts(&doc, uid),
        [format!(
            "{uid}: {uid}:inst1({side}) about (50, 0, 20) (-0.6, 0, 0.8), flip"
        )]
    );

    // A pattern of the drafted boss along X: each copy about the plane
    // moved there, one element after another.
    let (mut doc, boss, side, draft) = drafted_boss(plane, false);
    let pattern = add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "features", "features": [boss, draft]},
               "direction1": {"axis": "x", "quantity": 3, "distance": 20},
               "distance_type": "spacing"}),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_eq!(
        drafts(&doc, pattern),
        [
            format!("{pattern}: {pattern}:inst1({side}) about (30, 0, 20) (0.6, 0, 0.8)"),
            format!("{pattern}: {pattern}:inst2({side}) about (50, 0, 20) (0.6, 0, 0.8)"),
        ]
    );
}

#[test]
fn a_draft_mirrored_without_its_boss_finds_no_faces_to_draft() {
    let (mut doc, _, _, draft) = drafted_boss(Value::Null, false);
    let uid = add(&mut doc, mirror(&[draft]));
    assert!(
        matches!(status(&doc, uid), FeatureStatus::Failed(m)
            if m.contains("no copy of the faces Draft1 drafts is on a body")),
        "{:?}",
        status(&doc, uid)
    );
}

/// Move Parting Line (mitcad#5972): the mirror's image of the draft is
/// asked of the kernel with the option too, so that its faces turn about
/// their own far end as the original's do.
#[test]
fn a_mirrored_draft_moves_the_parting_line_as_the_original() {
    let (mut doc, boss, side, draft) = drafted_boss_with(
        Value::Null,
        false,
        Value::Null,
        json!({"move_parting_line": true}),
    );
    let own = drafts(&doc, draft);
    assert_eq!(own.len(), 1, "{own:?}");
    assert!(own[0].ends_with(", move parting line"), "{own:?}");
    let uid = add(&mut doc, mirror(&[boss, draft]));
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_eq!(
        drafts(&doc, uid),
        [format!(
            "{uid}: {uid}:inst1({side}) about (60, 0, 20) (0, 0, -1), move parting line"
        )]
    );
}
