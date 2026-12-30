// SPDX-License-Identifier: MIT
//! A projection whose source's curves are stored as splines but run on
//! circles (mitcad#7442): each of its entities follows the form it is, a
//! circle the circle and a spline of an earlier version the spline, in one
//! projection too, and a new projection takes the circles.

use super::*;
use crate::def::SketchDef;
use crate::geometry::P2;
use crate::kernel::Curve3;
use crate::profile::SketchFrame;
use crate::project::{Found, entities, follow_links_with, project, read_curves};

/// A circle as it runs.
fn circle([x, y]: P2, radius: f64) -> Curve3 {
    Curve3::Conic {
        center: [x, y, 0.0],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: radius,
        minor: radius,
        start: 0.0,
        end: std::f64::consts::TAU,
        closed: true,
    }
}

/// The same circle as a rebuilt sheet stores it: a rational quadratic
/// B-spline in quarters.
fn stored([x, y]: P2, radius: f64) -> Curve3 {
    let around = [
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        [-1.0, 1.0],
        [-1.0, 0.0],
        [-1.0, -1.0],
        [0.0, -1.0],
        [1.0, -1.0],
        [1.0, 0.0],
    ];
    let half = std::f64::consts::FRAC_1_SQRT_2;
    Curve3::BSpline {
        degree: 2,
        poles: around
            .iter()
            .map(|[u, v]| [x + radius * u, y + radius * v, 0.0])
            .collect(),
        weights: vec![1.0, half, 1.0, half, 1.0, half, 1.0, half, 1.0],
        knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 4.0],
    }
}

#[test]
fn each_entity_follows_the_form_its_source_is_stored_or_runs_in() {
    // One hole's rim came in as a circle, the other's as the spline an
    // earlier version made of it.
    let (left, right) = ([0.0, 0.0], [20.0, 0.0]);
    let mut next = 0;
    let made = entities(
        &project(&[circle(left, 4.0), stored(right, 4.0)], &SketchFrame::XY),
        &mut || {
            next += 1;
            EntityUid(next)
        },
    );
    let mut projection: Projection = serde_json::from_value(serde_json::json!({
        "source": "F2:end(r{c1})",
        "entities": [],
        "by_geometry": true,
    }))
    .unwrap();
    projection.entities = crate::project::refs(&made);
    let def = SketchDef {
        entities: made,
        projections: vec![projection],
        ..SketchDef::default()
    };
    // Both are stored as splines now, listed the other way round, wider.
    let curves = vec![stored(right, 5.0), stored(left, 5.0)];
    let recognised = vec![circle(right, 5.0), circle(left, 5.0)];
    let followed = follow_links_with(&def, &SketchFrame::XY, &mut |_| {
        Ok(Found {
            curves: curves.clone(),
            recognised: recognised.clone(),
            ..Found::default()
        })
    })
    .unwrap();
    assert!(followed.reports.is_empty(), "{:?}", followed.reports);
    let after = followed.def.expect("the holes were made wider");
    let index = EntityIndex::new(&after.entities);
    let mut kinds = Vec::new();
    for entity in &after.entities {
        match &entity.kind {
            EntityKind::Circle { center, radius, .. } => {
                assert_eq!(index.point(*center), Some(left));
                assert!((radius - 5.0).abs() < 1e-9, "{radius}");
                kinds.push("circle");
            }
            EntityKind::Spline { control, .. } => {
                assert_eq!(index.point(control[0]), Some([25.0, 0.0]));
                kinds.push("spline");
            }
            _ => {}
        }
    }
    kinds.sort_unstable();
    assert_eq!(kinds, ["circle", "spline"]);
    // A new projection of the two takes the circles.
    assert_eq!(
        read_curves(&curves, &recognised, &SketchFrame::XY, &[], &|_| None),
        recognised
    );
}
