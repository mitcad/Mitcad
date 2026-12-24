// SPDX-License-Identifier: MIT
//! A point of the sketch at a trimmed inner corner of a derived offset
//! (mitcad#5533): where the offsets of a line and a spline cross and both
//! are cut, the point is held on both exact offsets, so it stays at their
//! crossing as the source moves and has no freedom of its own. At a sharp
//! corner the spline's offset runs on straight past its end along the end
//! tangent to cross the line's, and the point is held on that run on.

use std::f64::consts::SQRT_2;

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

/// The spline's control points: it leaves (7.5, 20) at 45 degrees up and
/// to the right and bends gently on up (as `offset_sharp_3977_tests`).
const SPLINE: [P2; 4] = [[7.5, 20.0], [12.5, 25.0], [17.5, 35.0], [17.5, 45.0]];

/// A line up x = 7.5 from y 5 to 20 and a spline on from its end, offset 3
/// to the left with sharp corners: the line's offset (x = 4.5) runs on
/// past its end and the spline's straight back along its start tangent
/// until they cross at (4.5, 17 + 3√2). The control points, the line's
/// result's end (the corner) and the sketch's own point held there.
fn sharp(edit: &mut SketchEdit<'_>) -> (Vec<EntityUid>, EntityUid) {
    let a = edit.add_point([7.5, 5.0]);
    let control: Vec<EntityUid> = SPLINE.iter().map(|p| edit.add_point(*p)).collect();
    let line = edit.add_curve(EntityKind::Line {
        start: a,
        end: control[0],
        centerline: false,
    });
    let spline = edit.add_curve(EntityKind::Spline {
        degree: 3,
        control: control.clone(),
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
    });
    let (_, results) = edit
        .derived_offset(
            &[(line, true), (spline, true)],
            false,
            &ValueInput::Number(3.0),
            -3.0,
            true,
        )
        .unwrap();
    let Some(EntityKind::Line { end: corner, .. }) =
        edit.def.entity(results[0]).map(|e| e.kind.clone())
    else {
        panic!("the line's offset is a line");
    };
    (control, corner)
}

#[test]
fn a_point_at_a_sharp_corner_past_a_spline_s_end_stays_on_its_run_on() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let (control, corner) = sharp(&mut edit);
    let source_only = edit.solved().unwrap().status.dof;
    let own = edit.add_point([5.0, 21.0]);
    edit.add_constraint(ConstraintKind::Coincident {
        point: Ref::Point(own),
        entity: Ref::Point(corner),
    });
    let solved = edit.solved().unwrap();
    let want = [4.5, 17.0 + 3.0 * SQRT_2];
    assert!(
        dist(solved.points[&own], want) < 1e-7,
        "{:?}",
        solved.points[&own]
    );
    assert_eq!(solved.status.dof, source_only);
    // The source's corner and the spline's start move up 2 together (its
    // tangent stays): the corner and the point follow, 2 higher.
    for p in [control[0], control[1]] {
        if let Some(EntityKind::Point { at }) = edit.def.entity_mut(p).map(|e| &mut e.kind) {
            at[1] += 2.0;
        }
    }
    let solved = edit.solved().unwrap();
    let want = [4.5, 19.0 + 3.0 * SQRT_2];
    assert!(
        dist(solved.points[&own], want) < 1e-7,
        "{:?}",
        solved.points[&own]
    );
    // The spline's start tangent turns: the point stays at the offset's
    // own corner, still on the line's offset.
    if let Some(EntityKind::Point { at }) = edit.def.entity_mut(control[1]).map(|e| &mut e.kind) {
        *at = [11.5, 27.0];
    }
    let solved = edit.solved().unwrap();
    let at = solved.points[&own];
    assert!((at[0] - 4.5).abs() < 1e-7, "{at:?}");
    assert!(dist(solved.points[&corner], at) < 1e-6, "{at:?}");
    edit.finish().unwrap();
}
