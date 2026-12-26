// SPDX-License-Identifier: MIT
//! The tip of a fitted spline's tangent handle as a point (mitcad#6707): a
//! point held at the tip adds nothing to the freedom, takes the relations
//! of any point, and with the fit point makes a line that stands in for
//! the handle: collinear with a line, tangent to a circle; a handle as
//! long as a line.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{EntityId, Handle, HandleDir, PointId, SplineEnd, System};

const NATURAL: [SplineEnd; 2] = [SplineEnd::Natural, SplineEnd::Natural];

/// A spline through the fixed points (0, 0), (10, 5) and (20, 0) with the
/// start's tangent free, and the point held at the start handle's tip.
fn spline() -> (System, EntityId, PointId, PointId) {
    let mut s = System::new();
    let p = [
        s.add_point(0.0, 0.0),
        s.add_point(10.0, 5.0),
        s.add_point(20.0, 0.0),
    ];
    for q in p {
        s.add_constraint(FixPoint(q)).unwrap();
    }
    let e = s
        .add_fitted_spline_with_handles(&p, NATURAL, &[], &[true, false, false])
        .unwrap();
    let at = s.handle_tip(start(e)).expect("the start's handle");
    let tip = s.add_point(at[0], at[1]);
    s.add_constraint(HandleTip(start(e), tip)).unwrap();
    (s, e, p[0], tip)
}

fn start(spline: EntityId) -> Handle {
    Handle {
        spline,
        fit: 0,
        after: true,
    }
}

/// Fully constrained, nothing redundant or in conflict.
fn assert_full(s: &mut System) {
    let an = s.analyze();
    assert_eq!(an.dof, 0);
    assert!(an.redundant.is_empty(), "{:?}", an.redundant);
    assert!(an.conflicts.is_empty(), "{:?}", an.conflicts);
}

/// The clamped curve's second control point: the start handle's tip.
fn curve_tip(s: &System, e: EntityId) -> [f64; 2] {
    s.spline(e).unwrap().control_points[1]
}

#[test]
fn the_point_at_a_tip_follows_the_handle_and_adds_no_freedom() {
    let (mut s, e, _, tip) = spline();
    solve_ok(&mut s);
    assert_eq!(s.analyze().dof, 2, "the free tangent alone");
    assert!(dist(pt(&s, tip), curve_tip(&s, e)) < EPS);
    // Held on another point the tip goes there, and the curve with it.
    let target = s.add_point(2.0, 4.0);
    s.add_constraint(FixPoint(target)).unwrap();
    s.add_constraint(Coincident(tip, target)).unwrap();
    solve_ok(&mut s);
    assert_full(&mut s);
    assert!(dist(curve_tip(&s, e), [2.0, 4.0]) < EPS);
    assert!(dist(s.spline_point(e, 0.0).unwrap(), [0.0, 0.0]) < EPS);
}

#[test]
fn a_tip_takes_distances_and_lies_on_curves() {
    let (mut s, e, from, tip) = spline();
    s.add_constraint(HorizontalDistance {
        a: from,
        b: tip,
        value: 3.0,
        signed: true,
    })
    .unwrap();
    let c = s.add_point(3.0, 0.0);
    s.add_constraint(FixPoint(c)).unwrap();
    let circle = s.add_circle(c, 2.0).unwrap();
    s.add_constraint(Radius {
        entity: circle,
        value: 2.0,
    })
    .unwrap();
    s.add_constraint(PointOnCurve(tip, circle)).unwrap();
    solve_ok(&mut s);
    assert_full(&mut s);
    let at = curve_tip(&s, e);
    assert_near(at[0], 3.0, "three to the right");
    assert_near(at[1].abs(), 2.0, "on the circle");
}

#[test]
fn a_handle_is_as_long_as_a_line_and_collinear_with_one() {
    let (mut s, e, from, tip) = spline();
    let ends = [
        s.add_point(0.0, -10.0),
        s.add_point(4.0, -7.0),
        s.add_point(-6.0, -6.0),
        s.add_point(-3.0, -3.0),
    ];
    for q in ends {
        s.add_constraint(FixPoint(q)).unwrap();
    }
    // Five long, and one along the diagonal through the start.
    let long = s.add_line(ends[0], ends[1]).unwrap();
    let along = s.add_line(ends[2], ends[3]).unwrap();
    s.add_constraint(HandleEqual(start(e), HandleDir::Line(long)))
        .unwrap();
    solve_ok(&mut s);
    assert_eq!(s.analyze().dof, 1, "the length taken");
    // The start is on the diagonal already, by its place: the handle's
    // direction alone is new.
    let handle = s.add_line(from, tip).unwrap();
    s.add_constraint(Parallel(handle, along)).unwrap();
    solve_ok(&mut s);
    assert_full(&mut s);
    let at = curve_tip(&s, e);
    assert_near(at[0], at[1], "along the diagonal");
    assert_near(dist(at, [0.0, 0.0]), 5.0, "as long as the line");
}

#[test]
fn a_handle_is_tangent_to_a_circle() {
    let (mut s, e, from, tip) = spline();
    let handle = s.add_line(from, tip).unwrap();
    let c = s.add_point(10.0, 12.0);
    s.add_constraint(FixPoint(c)).unwrap();
    let circle = s.add_circle(c, 4.0).unwrap();
    s.add_constraint(Radius {
        entity: circle,
        value: 4.0,
    })
    .unwrap();
    s.add_constraint(Tangent(handle, circle)).unwrap();
    s.add_constraint(HandleLength {
        handle: start(e),
        value: 6.0,
    })
    .unwrap();
    solve_ok(&mut s);
    assert_full(&mut s);
    let at = curve_tip(&s, e);
    assert_near(dist(at, [0.0, 0.0]), 6.0, "its length");
    let across = (at[0] * 12.0 - at[1] * 10.0).abs() / 6.0;
    assert_near(across, 4.0, "the circle's centre a radius off its line");
}

#[test]
fn a_tip_without_a_free_tangent_is_refused() {
    let (mut s, e, _, tip) = spline();
    let inner = Handle {
        spline: e,
        fit: 1,
        after: true,
    };
    assert!(s.handle_tip(inner).is_none());
    assert!(s.add_constraint(HandleTip(inner, tip)).is_err());
}
