// SPDX-License-Identifier: MIT
//! Tangent handles of fitted splines held by constraints and dimensions
//! (mitcad#3619): a fit point whose tangent is free adds two degrees of
//! freedom, which handle lengths, angles and directions take away; the
//! curve keeps passing through its fit points, an end a tangency takes
//! keeps only the tangent's length free, and a closed spline's seam keeps
//! its two handles aligned.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{EntityId, Handle, HandleDir, PointId, SplineEnd, System};
use std::f64::consts::PI;

const NATURAL: [SplineEnd; 2] = [SplineEnd::Natural, SplineEnd::Natural];

/// A spline through three fixed points (0, 0), (10, 5) and (20, 0), the
/// tangents of the points `free` says free, and a fixed horizontal line
/// below it.
fn spline(free: &[bool]) -> (System, EntityId, [PointId; 3], EntityId) {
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
        .add_fitted_spline_with_handles(&p, NATURAL, &[], free)
        .unwrap();
    let a = s.add_point(0.0, -10.0);
    let b = s.add_point(10.0, -10.0);
    s.add_constraint(FixPoint(a)).unwrap();
    s.add_constraint(FixPoint(b)).unwrap();
    let line = s.add_line(a, b).unwrap();
    (s, e, p, line)
}

fn handle(spline: EntityId, fit: usize, after: bool) -> Handle {
    Handle { spline, fit, after }
}

#[test]
fn free_tangents_keep_the_shape_and_add_two_degrees_of_freedom_each() {
    let (mut plain, e0, _, _) = spline(&[false, false, false]);
    solve_ok(&mut plain);
    assert_eq!(plain.analyze().dof, 0);
    let (mut s, e, _, _) = spline(&[true, true, false]);
    solve_ok(&mut s);
    assert_eq!(s.analyze().dof, 4, "two free tangents");
    // The automatic tangents are where the curve starts: the same curve.
    for t in [0.1, 0.3, 0.5, 0.7, 0.9] {
        let a = plain.spline_point(e0, t).unwrap();
        let b = s.spline_point(e, t).unwrap();
        assert!(dist(a, b) < 1e-9, "at {t}: {a:?} and {b:?}");
    }
    assert!(s.free_tangent(e, 0).is_some());
    assert!(s.free_tangent(e, 2).is_none(), "not free");
}

#[test]
fn handle_dimensions_and_directions_constrain_the_spline_fully() {
    let (mut s, e, p, line) = spline(&[true, true, false]);
    let start = handle(e, 0, true);
    let inner = handle(e, 1, true);
    s.add_constraint(HandleHorizontal(start)).unwrap();
    let length = s
        .add_constraint(HandleLength {
            handle: start,
            value: 3.0,
        })
        .unwrap();
    solve_ok(&mut s);
    assert_eq!(s.analyze().dof, 2);
    s.add_constraint(HandleLength {
        handle: inner,
        value: 2.0,
    })
    .unwrap();
    let angle = s
        .add_constraint(HandleAngle {
            handle: inner,
            to: HandleDir::Line(line),
            value: PI / 6.0,
            reverse: false,
        })
        .unwrap();
    solve_ok(&mut s);
    let an = s.analyze();
    assert_eq!(an.dof, 0, "fully constrained by the handles");
    assert!(an.redundant.is_empty(), "{:?}", an.redundant);
    assert!(an.conflicts.is_empty(), "{:?}", an.conflicts);
    assert_near(s.measure(length).unwrap(), 3.0, "the start's handle");
    assert_near(
        s.measure(angle).unwrap(),
        PI / 6.0,
        "the inner handle's angle",
    );
    // The start's handle tip is the clamped curve's second control point:
    // level with the start, three millimetres along.
    let g = s.spline(e).unwrap();
    assert_near(g.control_points[1][1], 0.0, "level");
    assert_near(dist(g.control_points[1], pt(&s, p[0])), 3.0, "its length");
    // Still through the fit points.
    assert!(dist(s.spline_point(e, 0.5).unwrap(), [10.0, 5.0]) < 1e-7);
    // A changed value moves the curve, not the fit points.
    s.set_dimension_value(length, 6.0).unwrap();
    solve_ok(&mut s);
    let g = s.spline(e).unwrap();
    assert_near(dist(g.control_points[1], [0.0, 0.0]), 6.0, "the new length");
    assert_pt(&s, p[1], 10.0, 5.0);
    assert!(dist(s.spline_point(e, 0.5).unwrap(), [10.0, 5.0]) < 1e-7);
}

#[test]
fn a_tangent_end_keeps_its_direction_and_leaves_the_length_free() {
    let mut s = System::new();
    let a = s.add_point(-10.0, 0.0);
    let p = [
        s.add_point(0.0, 0.0),
        s.add_point(10.0, 5.0),
        s.add_point(20.0, 0.0),
    ];
    for q in [a, p[0], p[1], p[2]] {
        s.add_constraint(FixPoint(q)).unwrap();
    }
    let line = s.add_line(a, p[0]).unwrap();
    let e = s
        .add_fitted_spline_with_handles(&p, NATURAL, &[], &[true, false, false])
        .unwrap();
    s.add_constraint(Tangent(line, e)).unwrap();
    solve_ok(&mut s);
    assert_eq!(s.analyze().dof, 1, "the tangent's length");
    let length = s
        .add_constraint(HandleLength {
            handle: handle(e, 0, true),
            value: 4.0,
        })
        .unwrap();
    solve_ok(&mut s);
    assert_eq!(s.analyze().dof, 0);
    assert_near(s.measure(length).unwrap(), 4.0, "the handle's length");
    let d = s.free_tangent(e, 0).unwrap();
    assert_near(d[1], 0.0, "along the line");
    assert!(d[0] > 0.0, "into the curve");
    // A direction the tangency holds already is redundant.
    s.add_constraint(HandleHorizontal(handle(e, 0, true)))
        .unwrap();
    solve_ok(&mut s);
    assert!(!s.analyze().redundant.is_empty());
}

#[test]
fn a_closed_spline_keeps_its_seam_handles_aligned() {
    let mut s = System::new();
    let p = [
        s.add_point(0.0, 0.0),
        s.add_point(10.0, 0.0),
        s.add_point(10.0, 10.0),
        s.add_point(0.0, 10.0),
    ];
    for q in p {
        s.add_constraint(FixPoint(q)).unwrap();
    }
    let e = s
        .add_fitted_spline_with_handles(
            &p,
            [SplineEnd::Periodic, SplineEnd::Periodic],
            &[],
            &[true, false, false, false],
        )
        .unwrap();
    solve_ok(&mut s);
    assert_eq!(s.analyze().dof, 2);
    let before = handle(e, 0, false);
    let after = handle(e, 0, true);
    let aligned = s
        .add_constraint(HandleParallel(before, HandleDir::Handle(after)))
        .unwrap();
    solve_ok(&mut s);
    assert!(
        !s.analyze().redundant.is_empty(),
        "the two sides share one tangent"
    );
    s.remove_constraint(aligned).unwrap();
    s.add_constraint(HandleVertical(after)).unwrap();
    s.add_constraint(HandleLength {
        handle: before,
        value: 2.0,
    })
    .unwrap();
    solve_ok(&mut s);
    let an = s.analyze();
    assert_eq!(an.dof, 0);
    assert!(an.redundant.is_empty(), "{:?}", an.redundant);
    let d = s.free_tangent(e, 0).unwrap();
    assert_near(d[0], 0.0, "plumb");
}

#[test]
fn equal_handles_and_handles_parallel_to_lines() {
    let (mut s, e, _, line) = spline(&[true, true, false]);
    let start = handle(e, 0, true);
    let inner = handle(e, 1, false);
    s.add_constraint(HandleLength {
        handle: start,
        value: 3.0,
    })
    .unwrap();
    s.add_constraint(HandleEqual(start, HandleDir::Handle(inner)))
        .unwrap();
    s.add_constraint(HandleParallel(start, HandleDir::Line(line)))
        .unwrap();
    s.add_constraint(HandlePerpendicular(inner, HandleDir::Line(line)))
        .unwrap();
    solve_ok(&mut s);
    let an = s.analyze();
    assert_eq!(an.dof, 0);
    assert!(an.redundant.is_empty(), "{:?}", an.redundant);
    let a = s.free_tangent(e, 0).unwrap();
    let b = s.free_tangent(e, 1).unwrap();
    assert_near(a[1], 0.0, "the start's handle along the line");
    assert_near(b[0], 0.0, "the inner handle across it");
    // Measured as it was solved: as long as the start's.
    let length = s
        .add_constraint(HandleLength {
            handle: inner,
            value: 3.0,
        })
        .unwrap();
    assert_near(s.measure(length).unwrap(), 3.0, "the inner handle's length");
}

#[test]
fn handles_without_a_free_tangent_or_side_are_refused() {
    let (mut s, e, _, _) = spline(&[true, false, false]);
    assert!(
        s.add_constraint(HandleHorizontal(handle(e, 1, true)))
            .is_err(),
        "the inner tangent is not free"
    );
    assert!(
        s.add_constraint(HandleHorizontal(handle(e, 0, false)))
            .is_err(),
        "an open spline's start has no handle before it"
    );
    assert!(
        s.add_constraint(HandleLength {
            handle: handle(e, 0, true),
            value: -1.0,
        })
        .is_err()
    );
}
