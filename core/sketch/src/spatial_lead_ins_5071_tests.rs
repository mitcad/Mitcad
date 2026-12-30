// SPDX-License-Identifier: MIT
//! The 3D sketch's checks name a curve, relation or dimension in their
//! refusals' details by its id only, without its kind's type name as a
//! value (mitcad#5071): `k3: c4 is not an arc or circle`, not
//! `k3 (radius): …`.

use mitcad_model_base::notice::FeatureError;

use crate::parameters::Parameters;
use crate::spatial::*;
use crate::spatial_edit::*;

use SpatialPointInput::At;

/// A 3D sketch of one line, and the line.
fn one_line() -> (SpatialSketchDef, SegmentMade) {
    let mut params = Parameters::default();
    let mut e = SpatialEdit::new(
        SpatialSketchDef::default(),
        &mut params,
        crate::ids::FeatureUid(1),
        "Sketch1",
    );
    let ab = e
        .add_segment(&SegmentRequest::new(At([0.0; 3]), At([10.0, 0.0, 0.0])))
        .unwrap();
    let (def, _, _) = e.finish().unwrap();
    (def, ab)
}

/// The agents' detail of a refusal.
fn detail(error: &str) -> String {
    FeatureError::from_text(error).agent_text().to_owned()
}

#[test]
fn a_curve_added_by_the_edit_is_named_by_its_id_only() {
    let (def, ab) = one_line();
    let mut params = Parameters::default();
    let mut e = SpatialEdit::new(def, &mut params, crate::ids::FeatureUid(1), "Sketch1");
    let error = e
        .add_curve(
            SpatialCurveKind::Line {
                start: ab.start,
                end: ab.start,
            },
            false,
        )
        .unwrap_err();
    let named = detail(&error);
    assert!(named.starts_with('c'), "{named}");
    assert!(
        named.contains(": a line starts and ends at one point"),
        "{named}"
    );
    assert!(!named.starts_with("line "), "{named}");
}
