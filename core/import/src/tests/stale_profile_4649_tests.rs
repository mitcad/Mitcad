// SPDX-License-Identifier: MIT
//! An extrusion whose profile names a curve its sketch no longer has, where
//! no region of the sketch gives the result the file stores (mitcad#4649):
//! it comes in as the bodies the file stores, and its note says why in
//! words.

use super::*;

/// The two rectangles extruded as a new body, whose one profile record
/// names a curve the sketch no longer has (no curve id of the sketch: the
/// sketch was edited after the item was made), against a history whose
/// state after it is a body none of the sketch's regions, alone or
/// together, gives.
#[test]
fn a_profile_whose_curve_is_gone_keeps_the_stored_bodies_and_says_why() {
    let mut items = vec![
        two_rectangles(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
    ];
    items[1]["detail"]["_f3d_profile_loops"] = json!([{"loops": [{"outer": true, "curves": [
        {"primary": 228, "secondary": 0, "tag": 3, "reversed": false,
         "piece": 1, "pieces": 1}]}], "children": []}]);
    // The file's body: made by a profile older than the sketch's curves,
    // which no extrusion of the sketch as it is now makes.
    let mut stored = shapes(&reference(vec![extrusion_of(LARGE)]));
    for body in &mut stored {
        body.history = "stored(older profile)".to_owned();
    }
    let mut geometry = TestGeometry {
        states: vec![Vec::new(), stored],
        items: HashMap::from([(1, 1)]),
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
    assert_eq!(report.items[1].outcome, Outcome::Fallback, "{text}");
    let note = report.items[1].note.clone().unwrap_or_default();
    assert!(
        note.starts_with(
            "no profile in the file rebuilds its stored result: the curve its profile names \
             is no longer in its sketch (the sketch was edited after the item was made)"
        ),
        "{text}"
    );
    // The file's body came in for it, as a base feature named after it.
    assert_eq!(doc.bodies().len(), 1, "{text}");
    let base = doc
        .features()
        .find(|f| f.name == "Extrude1")
        .expect("the item's feature");
    assert!(matches!(base.def, FeatureDef::Base(_)), "{text}");
}
