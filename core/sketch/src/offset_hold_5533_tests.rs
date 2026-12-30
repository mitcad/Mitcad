// SPDX-License-Identifier: MIT
//! A point of the sketch at a trimmed inner corner of a derived offset
//! (mitcad#5533): where the offsets of a line and a spline cross and both
//! are cut, the point is held on both exact offsets, so it stays at their
//! crossing as the source moves and has no freedom of its own. At a sharp
//! corner the spline's offset runs on straight past its end along the end
//! tangent to cross the line's, and the point is held on that run on.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, dist};
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::values::ValueInput;

/// A line from (0, 0) to (10, 0) and a fitted spline from there through
/// (15, -5) to (20, -12), offset 2 to the right of the chain (below the
/// line): the chain turns toward the offset at (10, 0), so the two offsets
/// cross there and are cut. The spline's middle point, the line, the
/// spline and the offset's results.
fn turning(edit: &mut SketchEdit<'_>) -> (EntityUid, EntityUid, EntityUid, Vec<EntityUid>) {
    let a = edit.add_point([0.0, 0.0]);
    let b = edit.add_point([10.0, 0.0]);
    let c = edit.add_point([15.0, -5.0]);
    let e = edit.add_point([20.0, -12.0]);
    let line = edit.add_curve(EntityKind::Line {
        start: a,
        end: b,
        centerline: false,
    });
    let spline = edit.add_curve(EntityKind::FittedSpline {
        points: vec![b, c, e],
        closed: false,
        tangents: Vec::new(),
    });
    let (_, results) = edit
        .offset(&[line, spline], &ValueInput::Number(2.0))
        .unwrap();
    assert!(edit.def.offsets[0].derived);
    (c, line, spline, results)
}

/// How far `at` is from the curve `id` as solved.
fn off(solved: &crate::solve::Solved, id: EntityUid, at: P2) -> f64 {
    let curve: &Curve2 = &solved.curves[&id];
    curve.closest(at).1
}

#[test]
fn a_point_at_a_trimmed_inner_corner_stays_where_the_offsets_cross() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (c, line, spline, results) = turning(&mut edit);
    let Some(EntityKind::Line { end: corner, .. }) =
        edit.def.entity(results[0]).map(|e| e.kind.clone())
    else {
        panic!("the line's offset is a line");
    };
    let own = edit.add_point([9.0, -1.0]);
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(own),
        entity: Ref::Point(corner),
    });
    let solved = edit.solved().unwrap();
    let at = solved.points[&own];
    // Cut short of the line's end: the corner is trimmed, not a join.
    assert!(at[0] < 10.0 - 1e-3, "{at:?}");
    assert!((at[1] + 2.0).abs() < 1e-7, "{at:?}");
    assert!((off(&solved, line, at) - 2.0).abs() < 1e-7);
    assert!((off(&solved, spline, at) - 2.0).abs() < 1e-6);
    assert!(dist(solved.points[&corner], at) < 1e-6);
    // Held at the crossing: no freedom of its own.
    let source_only = {
        let mut params = Parameters::default();
        let mut alone =
            SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
        turning(&mut alone);
        alone.solved().unwrap().status.dof
    };
    assert_eq!(solved.status.dof, source_only);
    // The spline's middle point moves: the corner moves along both
    // offsets, and the point with it.
    if let Some(EntityKind::Point { at: place }) = edit.def.entity_mut(c).map(|e| &mut e.kind) {
        *place = [14.0, -7.0];
    }
    let solved = edit.solved().unwrap();
    let moved = solved.points[&own];
    assert!(dist(moved, at) > 1e-3, "{moved:?}");
    assert!((moved[1] + 2.0).abs() < 1e-7, "{moved:?}");
    assert!((off(&solved, spline, moved) - 2.0).abs() < 1e-6);
    assert!(dist(solved.points[&corner], moved) < 1e-6);
    edit.finish().unwrap();
}
