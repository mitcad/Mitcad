// SPDX-License-Identifier: MIT
//! A history state whose stored body has a face narrower than the geometric
//! tolerance (a band an operation of the file left between two edges that
//! run within micrometres of each other, mitcad#4822): when the items run on
//! that state, the face is taken out of a new body first (the stored body
//! stays as the file stores it), and the item that ran on it says so in its
//! note and its report.

use super::*;

/// A fillet the decoder gives no edges of falls back to the stored rounded
/// block, which has a narrow face (the mock kernel's role `sliver`); the
/// join after it runs on that state with the face taken out, and the file's
/// state after the join is the join of the cleaned body (as the file's own
/// later states have no such faces).
#[test]
fn an_item_on_a_stored_state_runs_without_its_narrow_faces_and_says_so() {
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        fillet_item(2),
        extrude(3, 0, "JoinFeatureOperation", "d2"),
    ];
    let mut reference = Document::new(TestKernel::default());
    import_design(
        &mut reference,
        &timeline_dump(items[..2].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    let block = shapes(&reference);
    let edge = "E{F2:side(c5[c8,c6])|F2:side(c6[c5,c7])}";
    add(
        &mut reference,
        json!({"type": "fillet", "body": "F2.b0", "edges": [edge], "radius": 2}),
    );
    // The file's rounded block, with a band of no width beside its rounding.
    let mut rounded = shapes(&reference);
    rounded[0]
        .faces
        .push(mitcad_model::FaceName::new(FeatureUid(3), "sliver", None));
    // The file's join: on the rounded block without the band.
    let cleaned = reference
        .kernel()
        .clean_sliver_faces(&rounded[0], 0.01)
        .unwrap()
        .expect("the band is narrower than the tolerance");
    assert_eq!(cleaned.faces, 1);
    reference.undo();
    reference
        .add_base_feature(BaseInput {
            replaces: vec![mitcad_model::BodyUid::new(FeatureUid(2), 0)],
            ..BaseInput::new(vec![ImportBody {
                name: None,
                color: None,
                shape: cleaned.body.clone(),
                face_colors: Vec::new(),
            }])
        })
        .unwrap();
    let region = "r{c5[c8,c6],c6[c5,c7],c7[c6,c8],c8[c7,c5]}";
    add(
        &mut reference,
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": region}],
               "extent": {"type": "distance", "distance": "d2"}, "flip": false,
               "operation": "join"}),
    );
    let joined = shapes(&reference);
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), block, rounded.clone(), joined],
        items: HashMap::from([(1, 1), (2, 2), (3, 3)]),
        ..TestGeometry::default()
    };

    let mut doc = Document::new(TestKernel::default());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    );
    let text = report.text();
    let outcomes: Vec<_> = report.items.iter().map(|i| i.outcome).collect();
    assert_eq!(
        outcomes,
        [
            Outcome::Partial,
            Outcome::Parametric,
            Outcome::Fallback,
            Outcome::Parametric
        ],
        "{text}"
    );
    // The join ran on the stored state without its band, and says so.
    assert_eq!(report.items[3].verified, Some(true), "{text}");
    assert_eq!(report.items[3].cleaned_faces, Some(1), "{text}");
    assert!(
        report.items[3].note.as_deref().is_some_and(|n| n.contains(
            "the stored state it ran on was cleaned of 1 face narrower than the import tolerance"
        )),
        "{text}"
    );
    // The fillet's fallback holds the cleaned body; no item before it ran
    // on a cleaned state.
    assert!(
        report.items[..3].iter().all(|i| i.cleaned_faces.is_none()),
        "{text}"
    );
    let fallback = doc.feature(FeatureUid(3)).unwrap();
    assert_eq!(fallback.name, "Fillet1", "{text}");
    assert!(matches!(fallback.def, FeatureDef::Base(_)), "{text}");
    // The cleaned body is the state's body: the join runs on it as it is,
    // no second base feature brings the state in again.
    assert_eq!(
        doc.features()
            .filter(|f| matches!(f.def, FeatureDef::Base(_)))
            .count(),
        1,
        "{text}"
    );
    assert!(
        !report
            .warnings
            .iter()
            .any(|w| w.contains("brings the bodies to the file's state")),
        "{text}"
    );
    // The file's stored body is as it was; the design's has no band.
    assert_eq!(geometry.states[2][0].faces, rounded[0].faces);
    assert!(
        geometry.states[2][0]
            .faces
            .iter()
            .any(|f| f.role == "sliver")
    );
    assert!(
        doc.bodies()[0]
            .shape
            .faces
            .iter()
            .all(|f| f.role != "sliver"),
        "{text}"
    );
}

/// Without a face narrower than the tolerance nothing is taken out, and no
/// note says so.
#[test]
fn a_stored_state_without_narrow_faces_comes_in_as_it_is() {
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        fillet_item(2),
    ];
    let mut reference = Document::new(TestKernel::default());
    import_design(
        &mut reference,
        &timeline_dump(items[..2].to_vec()),
        &mut NoGeometry,
        &Options::default(),
    );
    let block = shapes(&reference);
    let edge = "E{F2:side(c5[c8,c6])|F2:side(c6[c5,c7])}";
    add(
        &mut reference,
        json!({"type": "fillet", "body": "F2.b0", "edges": [edge], "radius": 2}),
    );
    let rounded = shapes(&reference);
    assert!(
        reference
            .kernel()
            .clean_sliver_faces(&rounded[0], 0.01)
            .unwrap()
            .is_none()
    );
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), block, rounded],
        items: HashMap::from([(1, 1), (2, 2)]),
        ..TestGeometry::default()
    };
    let mut doc = Document::new(TestKernel::default());
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut geometry,
        &Options::default(),
    );
    let text = report.text();
    assert!(
        report.items.iter().all(|i| i.cleaned_faces.is_none()
            && !i
                .note
                .as_deref()
                .is_some_and(|n| n.contains("narrower than the import tolerance"))),
        "{text}"
    );
}
