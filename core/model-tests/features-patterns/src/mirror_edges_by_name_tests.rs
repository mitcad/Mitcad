// SPDX-License-Identifier: MIT
//! A mirror whose images of its fillets and chamfers round only the edges
//! they have by their names (mitcad#3108, `edges_by_name`): an edge no
//! image has by its name is left out there, not looked for at its mirrored
//! place, and that is no failure; edges the images have by their names are
//! rounded as before. With the mock kernel, edges found by their place are
//! those whose middles the test gives (`MockKernel::middles`).

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{block, def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, RegionKey};
use mitcad_model::transform::Instance;
use mitcad_model::{Document, FeatureDef, FeatureStatus};
use serde_json::{Value, json};

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn faces(doc: &Document<MockKernel>) -> Vec<FaceName> {
    doc.body_shape("F2.b0".parse().unwrap())
        .expect("the block")
        .faces
        .clone()
}

/// A mirror of `objects` across x = 30, by names only with `by_name`.
fn mirror(objects: Value, by_name: bool) -> Value {
    let mut value = json!({"type": "mirror", "objects": {"type": "features", "features": objects},
                           "plane": {"origin": [30, 0, 0], "normal": [1, 0, 0]}});
    if by_name {
        value["edges_by_name"] = json!(true);
    }
    value
}

/// The block with a hole (a 5 mm circle at (10, 10) cut through all), its
/// image across x = 30 made by a mirror of the hole alone, and a chamfer on
/// the original's rim: the document, the hole, its region, the hole's
/// mirror and the chamfer. The rims' middles are given, (15, 10, 20) and
/// its image (45, 10, 20), so that the image's rim is found by its place.
fn chamfered_hole() -> (
    Document<MockKernel>,
    FeatureUid,
    RegionKey,
    FeatureUid,
    FeatureUid,
) {
    let mut b = block();
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_circle(sketch, [10.0, 10.0], &num(5.0))
        .unwrap()
        .region;
    let cut = add(
        &mut b.doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "through_all"}, "operation": "cut"}),
    );
    let holes = add(&mut b.doc, mirror(json!([cut]), false));
    assert_eq!(status(&b.doc, holes), FeatureStatus::Ok);
    for (inst, x) in [(None, 15.0), (Some(holes), 45.0)] {
        b.doc
            .kernel()
            .middles
            .borrow_mut()
            .insert(rim(cut, &region, inst).to_string(), [x, 10.0, 20.0]);
    }
    let chamfer = add(
        &mut b.doc,
        json!({"type": "chamfer", "body": "F2.b0", "edges": [rim(cut, &region, None)],
               "size": {"type": "equal_distance", "distance": 1}}),
    );
    assert_eq!(status(&b.doc, chamfer), FeatureStatus::Ok);
    (b.doc, cut, region, holes, chamfer)
}

/// The hole's rim, or its image by mirror `inst`.
fn rim(cut: FeatureUid, region: &RegionKey, inst: Option<FeatureUid>) -> EdgeName {
    let wrap = |face: FaceName| match inst {
        Some(mirror) => Instance::new(mirror, 1).face(face),
        None => face,
    };
    EdgeName::new(
        wrap(format!("{cut}:side(c1)").parse().unwrap()),
        wrap(FaceName::end(cut, region.clone())),
    )
}

#[test]
fn a_chamfer_mirrored_by_names_leaves_out_the_edge_found_only_at_its_place() {
    // By default the chamfer mirrored alone goes on the rim at its mirrored
    // place, the image of the hole that the earlier mirror made.
    let (mut doc, cut, region, holes, chamfer) = chamfered_hole();
    let placed = add(&mut doc, mirror(json!([chamfer]), false));
    assert_eq!(status(&doc, placed), FeatureStatus::Ok);
    let bevel = FaceName::chamfer(placed, rim(cut, &region, Some(holes)));
    assert!(faces(&doc).contains(&bevel), "{bevel}: {:?}", faces(&doc));
    doc.undo();

    // By names: no image of the chamfer has its edge by that name, so the
    // chamfer is repeated nowhere, with no failure and no warning.
    let named = add(&mut doc, mirror(json!([chamfer]), true));
    assert_eq!(status(&doc, named), FeatureStatus::Ok);
    assert!(doc.warnings(named).is_empty(), "{:?}", doc.warnings(named));
    let bevel = FaceName::chamfer(named, rim(cut, &region, Some(holes)));
    assert!(!faces(&doc).contains(&bevel), "{bevel}: {:?}", faces(&doc));
}

#[test]
fn a_mirror_by_names_still_rounds_the_edges_its_images_have_by_name() {
    // The hole and its chamfer mirrored together: the image's rim is the
    // copy of the chamfered edge by its name, chamfered there.
    let (mut doc, cut, region, _, chamfer) = chamfered_hole();
    let both = add(&mut doc, mirror(json!([cut, chamfer]), true));
    assert_eq!(status(&doc, both), FeatureStatus::Ok);
    let bevel = FaceName::chamfer(both, rim(cut, &region, Some(both)));
    assert!(faces(&doc).contains(&bevel), "{bevel}: {:?}", faces(&doc));
}

#[test]
fn a_mirror_keeps_edges_by_name_in_its_definition() {
    let (mut doc, _, _, _, chamfer) = chamfered_hole();
    let by_name = |doc: &Document<MockKernel>, uid: FeatureUid| match &doc
        .feature(uid)
        .expect("the mirror")
        .def
    {
        FeatureDef::Mirror(m) => m.edges_by_name,
        other => panic!("not a mirror: {other:?}"),
    };
    let named = add(&mut doc, mirror(json!([chamfer]), true));
    assert!(by_name(&doc, named));
    let plain = add(&mut doc, mirror(json!([chamfer]), false));
    assert!(!by_name(&doc, plain));
}
