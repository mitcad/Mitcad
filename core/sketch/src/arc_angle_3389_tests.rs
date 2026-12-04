// SPDX-License-Identifier: MIT
//! An arc's sweep as a dimension (mitcad#3389): `arc_angle` reads and
//! writes its file form, takes more than 0 and less than 360 degrees
//! (refusals: core/model-tests/sketch-constraints), and drives the sweep counter-clockwise from the arc's start to its end, also
//! at 180 degrees and more, taking one degree of freedom away.

use std::f64::consts::FRAC_PI_2;

use super::solve::{DimensionInput, measure, solve};
use super::*;

/// Arc c1 about p2 (0, 0) from p3 (10, 0) to p4, drawn at a quarter turn;
/// the centre and the start fixed, so that only the end is free.
fn arc() -> Vec<Entity> {
    let mut centre = Entity::point(EntityUid(2), [0.0, 0.0]);
    centre.fixed = true;
    let mut start = Entity::point(EntityUid(3), [10.0, 0.0]);
    start.fixed = true;
    vec![
        Entity::new(
            EntityUid(1),
            EntityKind::Arc {
                center: EntityUid(2),
                start: EntityUid(3),
                end: EntityUid(4),
            },
        ),
        centre,
        start,
        Entity::point(EntityUid(4), [0.0, 10.0]),
    ]
}

fn sweep_kind() -> DimensionKind {
    DimensionKind::ArcAngle { arc: EntityUid(1) }
}

#[test]
fn the_sweep_reads_and_writes_its_file_form() {
    let d: Dimension<String> =
        serde_json::from_str(r#"{"id": "k5", "type": "arc_angle", "arc": "c1", "value": "d1"}"#)
            .unwrap();
    assert_eq!(d.kind, sweep_kind());
    assert_eq!(d.kind.type_name(), "arc_angle");
    assert_eq!(d.slot(), "dimensions[k5].arc_angle");
    assert_eq!(d.kind.refs(), vec![Ref::Curve(EntityUid(1))]);
    assert_eq!(d.kind.range(), ValueRange::Sweep);
    assert!(d.kind.is_angular());
    assert!(
        DimensionKind::Angle {
            a: EntityUid(1),
            b: EntityUid(2),
            reverse_a: None,
            reverse_b: None
        }
        .is_angular()
    );
    assert!(!DimensionKind::ArcLength { arc: EntityUid(1) }.is_angular());
    assert_eq!(
        serde_json::to_value(&d).unwrap(),
        serde_json::json!({"id": "k5", "type": "arc_angle", "arc": "c1", "value": "d1"})
    );
}

#[test]
fn the_sweep_drives_the_end_round_also_past_180_degrees() {
    let entities = arc();
    let kind = sweep_kind();
    for degrees in [90.0_f64, 180.0, 270.0, 359.0, 1.0] {
        let value = degrees.to_radians();
        let dims = [DimensionInput {
            id: ConstraintUid(5),
            kind: &kind,
            value: Some(value),
        }];
        let solved = solve(&entities, &[], &dims).unwrap();
        let end = solved.points[&EntityUid(4)];
        assert!(
            (end[0] - 10.0 * value.cos()).abs() < 1e-6
                && (end[1] - 10.0 * value.sin()).abs() < 1e-6,
            "{degrees}: the end at {end:?}"
        );
        let measured = measure(&kind, &solved).unwrap();
        assert!(
            (measured - value).abs() < 1e-9,
            "{degrees}: measured {measured}"
        );
        // The centre and the start fixed, the end on the circle: the sweep
        // takes the last degree of freedom.
        assert_eq!(solved.status.dof, 0, "{degrees}");
        assert!(solved.status.conflicts.is_empty(), "{degrees}");
    }
}

#[test]
fn without_the_sweep_the_end_keeps_one_degree_of_freedom() {
    let solved = solve(&arc(), &[], &[]).unwrap();
    assert_eq!(solved.status.dof, 1);
    let measured = measure(&sweep_kind(), &solved).unwrap();
    assert!((measured - FRAC_PI_2).abs() < 1e-9, "{measured}");
}
