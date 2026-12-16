// SPDX-License-Identifier: MIT
//! The 3D sketch's checks name a curve, relation or dimension in their
//! refusals' details by its id only, without its kind's type name as a
//! value (mitcad#5071): `k3: c4 is not an arc or circle`, not
//! `k3 (radius): …`.

use mitcad_model_base::notice::FeatureError;

use crate::ConstraintUid;
use crate::ids::EntityUid;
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
fn a_dimension_is_named_by_its_id_only() {
    let (mut def, ab) = one_line();
    let k = ConstraintUid(90);
    def.dimensions.push(SpatialDimension::new(
        k,
        SpatialDimensionKind::Radius { curve: ab.line },
        None,
    ));
    let error = def.check_definition().unwrap_err();
    let named = detail(&error);
    assert!(
        named.starts_with(&format!("{k}: c{} is not an arc or circle", ab.line.0)),
        "{named}"
    );
    assert!(!named.contains("radius"), "{named}");
    // The person's message says what is wanted, in words.
    assert!(
        error.starts_with("a radius or diameter takes an arc or circle"),
        "{error}"
    );
}

#[test]
fn a_relation_is_named_by_its_id_only() {
    let (mut def, ab) = one_line();
    let k = ConstraintUid(91);
    def.constraints.push(SpatialConstraintDef {
        id: k,
        kind: SpatialConstraintKind::Coincident {
            a: ab.start,
            b: ab.start,
        },
    });
    let named = detail(&def.check_definition().unwrap_err());
    assert!(
        named.starts_with(&format!("{k}: a point cannot coincide with itself")),
        "{named}"
    );
    assert!(!named.contains("coincident"), "{named}");
}

#[test]
fn a_curve_is_named_by_its_id_only() {
    let (mut def, ab) = one_line();
    let missing = EntityUid(99);
    def.curves.push(SpatialCurve::new(
        EntityUid(98),
        SpatialCurveKind::Line {
            start: ab.start,
            end: missing,
        },
        false,
    ));
    let named = detail(&def.check_definition().unwrap_err());
    assert!(
        named.starts_with("c98: point p99 does not exist"),
        "{named}"
    );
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
