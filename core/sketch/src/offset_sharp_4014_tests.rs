// SPDX-License-Identifier: MIT
//! Derived offsets with sharp outer corners of a chain with an elliptical
//! arc (mitcad#4014, the follow-up of mitcad#3977's chains with a spline):
//! where a line and an elliptical arc turn away from the offset, the
//! line's offset runs on along itself and the arc's straight along its end
//! tangent until they cross; the result spline takes the straight run as a
//! piece of its own, and every edit that fits the offset again keeps it.

use std::f64::consts::FRAC_PI_2;

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::{Curve2, P2, dist};
use crate::ids::FeatureUid;
use crate::offset::{Join, Made, compute_derived, made_curve};
use crate::parameters::Parameters;
use crate::values::ValueInput;

/// The line's start: from there to (20, 0) it runs along (0.6, 0.8).
const START: P2 = [11.0, -12.0];

/// The line to (20, 0) and, from its end, the elliptical arc about the
/// origin with radii 20 (along x) and 10 counter-clockwise to (0, 10):
/// the chain turns left at (20, 0), from (0.6, 0.8) to straight up.
fn chain() -> Vec<(Curve2, bool)> {
    vec![
        (
            Curve2::Line {
                a: START,
                b: [20.0, 0.0],
            },
            true,
        ),
        (
            Curve2::EllipticalArc {
                center: [0.0, 0.0],
                major: 20.0,
                minor: 10.0,
                rotation: 0.0,
                start: 0.0,
                end: FRAC_PI_2,
            },
            true,
        ),
    ]
}

/// Where the line's offset 3 to the right, through (22.4, -1.8) along
/// (0.6, 0.8), meets the straight run back from the start of the arc's
/// offset, (23, 0), down x = 23: an outer corner.
const CORNER: P2 = [23.0, -1.0];

fn name(i: usize) -> String {
    format!("c{i}")
}

/// The first inner knot of a spline: where its straight run ends.
fn first_inner_knot(curve: &Curve2) -> f64 {
    let Curve2::Nurbs(n) = curve else {
        panic!("a spline");
    };
    n.knots
        .iter()
        .copied()
        .find(|k| *k > n.knots[0])
        .expect("inner knots")
}

/// The result spline runs straight from `corner` to `start` and from there
/// is the exact offset of `source` at 3.
fn assert_sharp_run(curve: &Curve2, corner: P2, start: P2, source: &Curve2) {
    let (lo, hi) = curve.domain();
    assert!(
        dist(curve.point(lo), corner) < 1e-7,
        "{:?}",
        curve.point(lo)
    );
    let k1 = first_inner_knot(curve);
    assert!(dist(curve.point(k1), start) < 1e-7, "{:?}", curve.point(k1));
    let middle = [(corner[0] + start[0]) / 2.0, (corner[1] + start[1]) / 2.0];
    let half = curve.point((lo + k1) / 2.0);
    assert!(dist(half, middle) < 1e-7, "{half:?}");
    for k in 0..=40 {
        let t = k1 + (hi - k1) * f64::from(k) / 40.0;
        let (_, gap) = source.closest(curve.point(t));
        assert!((gap - 3.0).abs() < 1e-3, "{t}: {gap}");
    }
}

#[test]
fn a_sharp_outer_corner_runs_the_elliptical_arcs_offset_on_along_its_tangent() {
    let computed = compute_derived(&chain(), 3.0, false, None, true, &name).unwrap();
    assert!(computed.corners.is_empty());
    assert_eq!(computed.joins, vec![Join::Trim]);
    let Made::Line(a, b) = &computed.made[0] else {
        panic!("the line's offset is a line");
    };
    assert!(dist(*a, [13.4, -13.8]) < 1e-9, "{a:?}");
    assert!(dist(*b, CORNER) < 1e-9, "{b:?}");
    let Made::Spline { control, .. } = &computed.made[1] else {
        panic!("the elliptical arc's offset is a spline");
    };
    assert!(dist(control[0], CORNER) < 1e-9, "{:?}", control[0]);
    // It ends 3 out from the arc's end, (0, 10).
    let last = control[control.len() - 1];
    assert!(dist(last, [0.0, 13.0]) < 1e-9, "{last:?}");
    let curve = made_curve(&computed.made[1]);
    assert_sharp_run(&curve, CORNER, [23.0, 0.0], &chain()[1].0);
}

#[test]
fn a_derived_offset_of_an_elliptical_arc_without_sharp_keeps_its_round_corner() {
    let computed = compute_derived(&chain(), 3.0, false, None, false, &name).unwrap();
    assert_eq!(computed.joins, vec![Join::Round]);
    assert_eq!(computed.corners.len(), 1);
}

/// The chain as sketch entities: the line's start, the corner, the
/// ellipse's centre, its major point and the arc's end; the line and the
/// arc.
fn sketch(edit: &mut SketchEdit<'_>) -> ([EntityUid; 5], [EntityUid; 2]) {
    let start = edit.add_point(START);
    let corner = edit.add_point([20.0, 0.0]);
    let center = edit.add_point([0.0, 0.0]);
    let major = edit.add_point([20.0, 0.0]);
    let end = edit.add_point([0.0, 10.0]);
    let line = edit.add_curve(EntityKind::Line {
        start,
        end: corner,
        centerline: false,
    });
    let arc = edit.add_curve(EntityKind::EllipticalArc {
        center,
        major,
        minor_radius: 10.0,
        start: corner,
        end,
    });
    ([start, corner, center, major, end], [line, arc])
}

/// Moves the point `p` of the edit's sketch to `to`.
fn put(edit: &mut SketchEdit<'_>, p: EntityUid, to: P2) {
    if let Some(EntityKind::Point { at }) = edit.def.entity_mut(p).map(|e| &mut e.kind) {
        *at = to;
    }
}

/// The line's offset end and the arc's offset start: one point.
fn shared_corner(def: &SketchDef, results: &[EntityUid]) -> EntityUid {
    let Some(EntityKind::Line { end: shared, .. }) = def.entity(results[0]).map(|e| e.kind.clone())
    else {
        panic!("the line's offset is a line");
    };
    let Some(EntityKind::Spline { control, .. }) = def.entity(results[1]).map(|e| e.kind.clone())
    else {
        panic!("the elliptical arc's offset is a spline");
    };
    assert_eq!(control[0], shared);
    shared
}

#[test]
fn a_sharp_derived_offset_of_an_elliptical_arc_follows_its_source() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let ([start, ..], [line, arc]) = sketch(&mut edit);
    let (id, results) = edit
        .derived_offset(
            &[(line, true), (arc, true)],
            false,
            &ValueInput::Number(3.0),
            3.0,
            true,
        )
        .unwrap();
    let offset = edit.def.offsets.iter().find(|o| o.id == id).unwrap();
    assert!(offset.derived && offset.sharp && !offset.left);
    assert!(offset.corners.is_empty());
    let shared = shared_corner(&edit.def, &results);
    let solved = edit.solved().unwrap();
    assert!(dist(solved.points[&shared], CORNER) < 1e-9);
    // The line's start moves to (4, -12): the line runs along (0.8, 0.6),
    // its offset through (21.8, -2.4), and the sharp corner follows down
    // x = 23 to (23, -1.5).
    put(&mut edit, start, [4.0, -12.0]);
    let solved = edit.solved().unwrap();
    let want = [23.0, -1.5];
    assert!(
        dist(solved.points[&shared], want) < 1e-9,
        "{:?}",
        solved.points[&shared]
    );
    // The edit's finish fits the offset again: still sharp, the spline
    // straight from the moved corner to (23, 0) and on 3 from the arc.
    let (def, _) = edit.finish().unwrap();
    let offset = def.offsets.iter().find(|o| o.id == id).unwrap();
    assert!(offset.sharp && offset.corners.is_empty());
    assert_eq!(shared_corner(&def, &results), shared);
    let edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let solved = edit.solved().unwrap();
    let curve = &solved.curves[&results[1]];
    assert_sharp_run(curve, want, [23.0, 0.0], &solved.curves[&arc]);
}

/// An edit that changes the arc's shape fits its offset again: the major
/// radius grows to 24 (the centre moves to (-4, 0), the arc's end with it
/// to (-4, 10)); the corner, where the arc starts straight up, stays, the
/// spline runs straight to (23, 0) and on 3 from the new arc to (-4, 13).
#[test]
fn a_sharp_derived_offset_of_an_elliptical_arc_is_refit_sharp() {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch1");
    let ([_, _, center, _, end], [line, arc]) = sketch(&mut edit);
    let (id, results) = edit
        .derived_offset(
            &[(line, true), (arc, true)],
            false,
            &ValueInput::Number(3.0),
            3.0,
            true,
        )
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    put(&mut edit, center, [-4.0, 0.0]);
    put(&mut edit, end, [-4.0, 10.0]);
    let (def, _) = edit.finish().unwrap();
    let offset = def.offsets.iter().find(|o| o.id == id).unwrap();
    assert!(offset.derived && offset.sharp && offset.corners.is_empty());
    assert_eq!(offset.results, results);
    let shared = shared_corner(&def, &results);
    let edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let solved = edit.solved().unwrap();
    assert!(
        dist(solved.points[&shared], CORNER) < 1e-9,
        "{:?}",
        solved.points[&shared]
    );
    let source = &solved.curves[&arc];
    let Curve2::EllipticalArc { major, .. } = source else {
        panic!("an elliptical arc");
    };
    assert!((major - 24.0).abs() < 1e-9, "{major}");
    let curve = &solved.curves[&results[1]];
    assert_sharp_run(curve, CORNER, [23.0, 0.0], source);
    let (_, hi) = curve.domain();
    assert!(
        dist(curve.point(hi), [-4.0, 13.0]) < 1e-9,
        "{:?}",
        curve.point(hi)
    );
}
