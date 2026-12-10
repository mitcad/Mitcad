// SPDX-License-Identifier: MIT
//! Print Regions (mitcad#3837) on the mock kernel: a mesh body (the mock's
//! 10 mm box of 12 triangles) and a solid block painted by a height band,
//! as one body coloured by region or split into closed pieces, each region
//! in its colour, the body it was made from hidden in the same undo step;
//! what it cannot do refused in words. The algorithms on finer meshes are
//! tested in `mesh_tools/print_regions_tests.rs`.

use serde_json::{Value, json};

use crate::exchange::{BaseInput, ImportBody};
use crate::ids::{BodyUid, FeatureUid};
use crate::test_support::{block, def};
use crate::testing::{MockKernel, MockShape};
use crate::topo::{FaceName, RoleKey};
use crate::{Document, FeatureStatus};

const RED: [f64; 3] = [1.0, 0.0, 0.0];
const BLUE: [f64; 3] = [0.0, 0.0, 1.0];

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

/// One region of the body: the band from z 3 to z 7 in `color`.
fn band(body: &str, split: bool, color: [f64; 3]) -> Value {
    json!({
        "type": "print_regions",
        "body": body,
        "split": split,
        "regions": [{"color": color, "picks": [{"height": {"from": 3.0, "to": 7.0}}]}],
    })
}

fn add(doc: &mut Document<MockKernel>, definition: Value) -> FeatureUid {
    let uid = doc.add_feature(&def(definition), None).unwrap().uid;
    assert!(
        matches!(doc.status(uid), Some(FeatureStatus::Ok)),
        "{:?}",
        doc.status(uid)
    );
    uid
}

fn import_face(feature: FeatureUid, i: u32) -> String {
    FaceName::new(feature, "import", Some(RoleKey::Index(i))).to_string()
}

/// The name and colour of an appearance.
fn look(doc: &Document<MockKernel>, id: &str) -> (String, [f64; 3]) {
    let appearance = doc.appearance(id).expect("the appearance");
    (appearance.name.clone(), appearance.display_color())
}

#[test]
fn a_band_colors_its_face_of_one_new_body_and_hides_the_mesh() {
    let (mut doc, mesh) = block_and_mesh();
    let uid = add(&mut doc, band("F3.b0", false, RED));
    assert_eq!(doc.infos(uid), ["Colored 1 region of the body"]);
    let made = BodyUid::new(uid, 0);
    let shape = doc.body_shape(made).unwrap();
    let faces: Vec<String> = shape.faces.iter().map(ToString::to_string).collect();
    assert!(faces.contains(&import_face(uid, 0)), "{faces:?}");
    assert!(faces.contains(&import_face(uid, 1)), "{faces:?}");
    assert!(doc.body_shape(BodyUid::new(uid, 1)).is_none());
    // The region's face in its colour; the rest as the mesh it came from.
    let painted = doc.face_appearances(made);
    assert_eq!(painted.len(), 1, "{painted:?}");
    assert_eq!(painted[0].face, import_face(uid, 1));
    assert_eq!(
        look(&doc, &painted[0].appearance),
        ("Print color 255 0 0".to_owned(), RED)
    );
    assert_eq!(doc.made_from(made), Some(mesh));
    assert!(!doc.body_attributes(mesh).visible);
    assert!(doc.body_attributes(made).visible);
    // One undo step, the appearance with it.
    assert!(doc.undo().is_some());
    assert!(doc.feature(uid).is_none());
    assert!(doc.body_attributes(mesh).visible);
    assert!(doc.custom_appearances().is_empty());
}

#[test]
fn an_edited_color_follows_and_the_same_color_is_one_appearance() {
    let (mut doc, _) = block_and_mesh();
    let uid = add(&mut doc, band("F3.b0", false, RED));
    doc.edit_feature(uid, &def(band("F3.b0", false, BLUE)))
        .unwrap();
    let made = BodyUid::new(uid, 0);
    let painted = doc.face_appearances(made);
    assert_eq!(painted.len(), 1);
    assert_eq!(
        look(&doc, &painted[0].appearance),
        ("Print color 0 0 255".to_owned(), BLUE)
    );
    // Back to red: the red appearance made before.
    doc.edit_feature(uid, &def(band("F3.b0", false, RED)))
        .unwrap();
    let reds = doc
        .custom_appearances()
        .iter()
        .filter(|a| a.name == "Print color 255 0 0")
        .count();
    assert_eq!(reds, 1);
}

#[test]
fn a_band_splits_the_mesh_into_closed_pieces_in_their_colors() {
    let (mut doc, mesh) = block_and_mesh();
    let uid = add(&mut doc, band("F3.b0", true, RED));
    assert_eq!(
        doc.infos(uid),
        ["Split the body into 3 closed pieces; the smallest holds 300 mm³"]
    );
    let pieces: Vec<BodyUid> = (0..3).map(|i| BodyUid::new(uid, i)).collect();
    for piece in &pieces {
        assert!(doc.body_shape(*piece).is_some());
        assert!(doc.face_appearances(*piece).is_empty());
    }
    assert!(doc.body_shape(BodyUid::new(uid, 3)).is_none());
    // The band's piece in red, the pieces above and below it as the mesh.
    let red = doc.body_attributes(pieces[0]).appearance.expect("red");
    assert_eq!(look(&doc, &red), ("Print color 255 0 0".to_owned(), RED));
    assert_eq!(doc.body_appearance(pieces[1]), None);
    assert_eq!(doc.made_from(pieces[1]), Some(mesh));
    assert_eq!(doc.made_from(pieces[2]), Some(mesh));
    assert!(!doc.body_attributes(mesh).visible);
    // Edited back to colors: one body, no piece's red left on it.
    doc.edit_feature(uid, &def(band("F3.b0", false, RED)))
        .unwrap();
    assert_eq!(doc.body_attributes(pieces[0]).appearance, None);
    assert_eq!(doc.face_appearances(pieces[0]).len(), 1);
}

#[test]
fn a_solid_is_meshed_at_the_medium_refinement() {
    let (mut doc, _) = block_and_mesh();
    let uid = add(&mut doc, band("F2.b0", false, RED));
    assert_eq!(doc.infos(uid), ["Colored 1 region of the body"]);
    let tolerances = doc.kernel().mesh_tolerances.borrow().clone();
    assert!(
        tolerances
            .iter()
            .any(|t| (t.deviation - 0.03).abs() < 1e-12),
        "{tolerances:?}"
    );
    assert!(!doc.body_attributes(BodyUid::new(FeatureUid(2), 0)).visible);
}

#[test]
fn what_cannot_be_painted_or_split_is_refused_in_words() {
    let (mut doc, mesh) = block_and_mesh();
    let refused = |doc: &mut Document<MockKernel>, definition: Value| {
        doc.add_feature(&def(definition), None)
            .unwrap_err()
            .to_string()
    };
    // The top alone is flat: no piece of its own.
    let top = json!({
        "type": "print_regions",
        "body": "F3.b0",
        "split": true,
        "regions": [{"color": RED, "picks": [
            {"angle": {"seed": [5.0, 5.0, 10.0], "angle": 0.3}},
        ]}],
    });
    let error = refused(&mut doc, top);
    assert!(error.contains("flat area"), "{error}");
    // A region whose picks take out what they added.
    let empty = json!({
        "type": "print_regions",
        "body": "F3.b0",
        "regions": [
            {"color": RED, "picks": [{"height": {"from": 3.0, "to": 7.0}}]},
            {"color": BLUE, "picks": [
                {"height": {"from": 3.0, "to": 7.0}},
                {"height": {"from": 3.0, "to": 7.0}, "remove": true},
            ]},
        ],
    });
    let error = refused(&mut doc, empty);
    assert!(error.contains("Region 2 takes none of the body"), "{error}");
    // A pick of two kinds, a brush without its radius, a band upside down.
    for (pick, said) in [
        (
            json!({"height": {"from": 3.0, "to": 7.0}, "brush": [[0.0, 0.0, 0.0]]}),
            "each pick is one of",
        ),
        (json!({"brush": [[0.0, 0.0, 0.0]]}), "the brush's radius"),
        (
            json!({"height": {"from": 7.0, "to": 3.0}}),
            "bottom must lie below its top",
        ),
    ] {
        let definition = json!({
            "type": "print_regions",
            "body": "F3.b0",
            "regions": [{"color": RED, "picks": [pick]}],
        });
        let error = refused(&mut doc, definition);
        assert!(error.contains(said), "{error}");
    }
    // Nothing changed.
    assert!(doc.body_attributes(mesh).visible);
    assert!(doc.custom_appearances().is_empty());
}
