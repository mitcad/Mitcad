// SPDX-License-Identifier: MIT
//! Midsurface (mitcad#2643) with the mock kernel: the walls searched for
//! give a new surface body of `<feature>:mid(<face>)` faces and the
//! patches' thicknesses (the `midsurface_patches` query); picked pairs go
//! to the kernel as picked; the thickness follows a parameter change; a
//! face without an opposite face is a warning that paints it; the
//! definition's refusals. The geometry is checked with OCCT by
//! `geometry/tests/test_midsurface.cpp` (`geometry.midsurface`: a shelled
//! box, a ribbed plate and an L bracket within 1e-6 mm) and
//! `tools/cli/tests/midsurface.json` (`cli.midsurface`).

use serde_json::{Value, json};

use mitcad_model::exchange::BodyKind;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::notice::NoticePlace;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.add_feature(&def(value.clone()), None) {
        Ok(added) => panic!("{value} was added as {}", added.uid),
        Err(e) => e.to_string(),
    }
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    let status = doc.status(uid).cloned().expect("recomputed");
    assert!(status.is_ok(), "{uid}: {status:?}");
}

fn failure(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid).cloned().expect("recomputed") {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("{uid} did not fail: {other:?}"),
    }
}

fn faces(doc: &Document<MockKernel>, body: BodyUid) -> Vec<String> {
    doc.body_shape(body)
        .expect("the body")
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn body(text: &str) -> BodyUid {
    text.parse().unwrap()
}

fn patches(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let query = json!({"query": "midsurface_patches", "uid": uid.to_string()});
    let result: Value = serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap();
    result["patches"].clone()
}

#[test]
fn the_walls_found_give_a_surface_body_and_their_thicknesses() {
    let mut b = block();
    let uid = add(&mut b.doc, json!({"type": "midsurface", "body": b.body}));
    ok(&b.doc, uid);
    // A new surface body of the feature; the solid stays.
    let mid = body("F3.b0");
    let shape = b.doc.body_shape(mid).expect("the mid-surface");
    assert_eq!(b.doc.kernel().body_kind(shape).unwrap(), BodyKind::Sheet);
    let solid = faces(&b.doc, b.body);
    assert_eq!(solid.len(), 6);
    // The mock pairs the block's six faces two at a time.
    assert_eq!(
        faces(&b.doc, mid),
        [
            format!("F3:mid({})", solid[0]),
            format!("F3:mid({})", solid[2]),
            format!("F3:mid({})", solid[4])
        ]
    );
    assert_eq!(
        b.doc.kernel().specs.borrow().last().unwrap(),
        "midsurface(F3: 3 walls)"
    );
    assert!(b.doc.warnings(uid).is_empty(), "{:?}", b.doc.warnings(uid));
    // The patches with their walls and thicknesses: the block's least
    // extent, its height 20.
    let found = patches(&b.doc, uid);
    assert_eq!(found.as_array().unwrap().len(), 3, "{found}");
    assert_eq!(found[0]["face"], format!("F3:mid({})", solid[0]));
    assert_eq!(found[0]["first"], json!([solid[0]]));
    assert_eq!(found[0]["second"], json!([solid[1]]));
    assert_eq!(found[0]["thickness"], 20.0);
    assert_eq!(found[0]["min_thickness"], 20.0);
    assert_eq!(found[0]["max_thickness"], 20.0);
    // The mid-surface follows the block: 8 high, its walls 8 thick.
    b.doc.set_parameter("d3", 8.0).unwrap();
    ok(&b.doc, uid);
    assert_eq!(patches(&b.doc, uid)[1]["thickness"], 8.0);
}

#[test]
fn picked_pairs_go_to_the_kernel_as_picked() {
    let mut b = block();
    let solid = faces(&b.doc, b.body);
    let uid = add(
        &mut b.doc,
        json!({"type": "midsurface", "body": b.body,
               "pairs": [{"face": solid[2], "opposite": solid[3]}]}),
    );
    ok(&b.doc, uid);
    assert_eq!(
        faces(&b.doc, body("F3.b0")),
        [format!("F3:mid({})", solid[2])]
    );
    assert_eq!(
        b.doc.kernel().specs.borrow().last().unwrap(),
        "midsurface(F3: 1 walls)"
    );
    let found = patches(&b.doc, uid);
    assert_eq!(found[0]["first"], json!([solid[2]]));
    assert_eq!(found[0]["second"], json!([solid[3]]));
}

#[test]
fn a_face_without_an_opposite_face_is_a_painted_warning() {
    let mut doc = Document::new(MockKernel::default());
    // A cylinder's three faces: its ends pair, its side is left out.
    let cylinder = add(
        &mut doc,
        json!({"type": "cylinder", "plane": {"type": "origin", "plane": "xy"},
               "center": [0, 0], "diameter": 20, "height": 30, "operation": "new_body"}),
    );
    ok(&doc, cylinder);
    let solid = body(&format!("{cylinder}.b0"));
    let uid = add(&mut doc, json!({"type": "midsurface", "body": solid}));
    ok(&doc, uid);
    let warnings = doc.warnings(uid).to_vec();
    assert_eq!(
        warnings,
        [
            "a face of the body has no opposite face across a thin wall; the mid-surface leaves it out"
        ]
    );
    // Painted on hover: the face on the solid, in words without its name.
    let places = doc.warning_places(uid).to_vec();
    assert_eq!(places.len(), 1, "{places:?}");
    assert_eq!(
        places[0].1,
        [NoticePlace::Face {
            body: Some(solid.to_string()),
            name: format!("{cylinder}:side0"),
        }]
    );
    assert!(!warnings[0].contains(&cylinder.to_string()));
}

#[test]
fn the_definitions_refusals() {
    let mut b = block();
    let solid = faces(&b.doc, b.body);
    // The same face twice in a pair.
    let same = refused(
        &mut b.doc,
        json!({"type": "midsurface", "body": b.body,
               "pairs": [{"face": solid[0], "opposite": solid[0]}]}),
    );
    assert!(same.contains("names the same face twice"), "{same}");
    // A pair listed twice.
    let twice = refused(
        &mut b.doc,
        json!({"type": "midsurface", "body": b.body,
               "pairs": [{"face": solid[0], "opposite": solid[1]},
                         {"face": solid[0], "opposite": solid[1]}]}),
    );
    assert!(twice.contains("listed more than once"), "{twice}");
    // Unknown fields.
    let command = json!({"cmd": "add_feature",
                         "def": {"type": "midsurface", "body": b.body, "thickness": 2}});
    let unknown = match b.doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(error) => error.to_string(),
    };
    assert!(unknown.contains("thickness"), "{unknown}");
    // A surface body is no thin-walled solid.
    let walls = add(
        &mut b.doc,
        json!({"type": "extrude", "profiles": [{"sketch": b.sketch, "region": b.region}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body",
               "surface": true}),
    );
    ok(&b.doc, walls);
    let uid = add(
        &mut b.doc,
        json!({"type": "midsurface", "body": body(&format!("{walls}.b0"))}),
    );
    let message = failure(&b.doc, uid);
    assert!(message.contains("needs a solid body"), "{message}");
}
