// SPDX-License-Identifier: MIT
//! Perpendicular between a line and a spline, and a line at right angles to
//! the offset of a curve (mitcad#3902): one relation at the contact, which
//! removes one degree of freedom. The contact is a place the line meets
//! already (a point held on the spline, a spline end or fit point, a point
//! held on the same offset) or one of the relation's own on the line.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{EntityId, OffsetAt, PointId, SplineEnd, System};

const NATURAL: [SplineEnd; 2] = [SplineEnd::Natural, SplineEnd::Natural];

/// The spline's point and derivative at `t` (central differences inside
/// the range `[0, 1]`).
fn frame(s: &System, e: EntityId, t: f64) -> ([f64; 2], [f64; 2]) {
    let h = 1e-6;
    let (a, b) = ((t - h).max(0.0), (t + h).min(1.0));
    let (p, q) = (s.spline_point(e, a).unwrap(), s.spline_point(e, b).unwrap());
    (
        s.spline_point(e, t).unwrap(),
        [(q[0] - p[0]) / (b - a), (q[1] - p[1]) / (b - a)],
    )
}

/// The parameter of the spline's point nearest to `p`, and how near.
fn nearest(s: &System, e: EntityId, p: [f64; 2]) -> (f64, f64) {
    let d = |t: f64| dist(s.spline_point(e, t).unwrap(), p);
    let mut best = (0.0, f64::INFINITY);
    for k in 0..=20000 {
        let t = k as f64 / 20000.0;
        if d(t) < best.1 {
            best = (t, d(t));
        }
    }
    let (mut lo, mut hi) = ((best.0 - 1e-4).max(0.0), (best.0 + 1e-4).min(1.0));
    for _ in 0..100 {
        let (x1, x2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if d(x1) < d(x2) {
            hi = x2;
        } else {
            lo = x1;
        }
    }
    let t = 0.5 * (lo + hi);
    (t, d(t))
}

/// The cosine of the angle between the line and the spline's tangent at the
/// point of the spline nearest to `at`, and how far `at` is from it.
fn across(s: &System, line: EntityId, spline: EntityId, at: [f64; 2]) -> (f64, f64) {
    let (a, b) = ends(s, line);
    let (t, gap) = nearest(s, spline, at);
    let (_, d) = frame(s, spline, t);
    let u = [b[0] - a[0], b[1] - a[1]];
    let cos = (u[0] * d[0] + u[1] * d[1]) / (u[0].hypot(u[1]) * d[0].hypot(d[1]));
    (cos, gap)
}

fn fixed_fitted(s: &mut System) -> EntityId {
    fixed_fitted_points(s).0
}

/// A fit point spline whose fit points are fixed, and its fit points.
fn fixed_fitted_points(s: &mut System) -> (EntityId, Vec<PointId>) {
    let at = [
        [0.0, 0.0],
        [6.0, 3.0],
        [12.0, 4.0],
        [18.0, 3.0],
        [24.0, 0.0],
    ];
    let fit: Vec<_> = at.iter().map(|p| s.add_point(p[0], p[1])).collect();
    for p in &fit {
        s.add_constraint(FixPoint(*p)).unwrap();
    }
    (s.add_fitted_spline(&fit, NATURAL).unwrap(), fit)
}

#[test]
fn a_line_held_on_a_spline_turns_about_its_contact() {
    let mut s = System::new();
    let spline = fixed_fitted(&mut s);
    let (a, b) = (s.add_point(9.0, 3.7), s.add_point(10.0, -3.0));
    let line = s.add_line(a, b).unwrap();
    s.add_constraint(PointOnCurve(a, spline)).unwrap();
    solve_ok(&mut s);
    let free = s.analyze().dof;
    let contact = pt(&s, a);
    s.add_constraint(Perpendicular(line, spline)).unwrap();
    solve_ok(&mut s);
    let (cos, gap) = across(&s, line, spline, pt(&s, a));
    assert!(gap < 1e-7, "{gap}");
    assert!(cos.abs() < 1e-7, "{cos}");
    // The contact is the held point's, which may slide along the spline as
    // the solve shares the motion with the line's free end: it stays on the
    // stretch between the fit points (6, 3) and (12, 4) it started on, and
    // one degree of freedom less.
    let moved = pt(&s, a);
    assert!(
        (6.0..12.0).contains(&moved[0]) && dist(moved, contact) < 1.0,
        "{moved:?} from {contact:?}"
    );
    assert_eq!(s.analyze().dof, free - 1);
}

#[test]
fn a_line_at_a_fit_point_or_an_end_is_across_there() {
    for (index, at) in [(2usize, [12.0, 4.0]), (4, [24.0, 0.0])] {
        let mut s = System::new();
        let (spline, points) = fixed_fitted_points(&mut s);
        let a = s.add_point(at[0] + 0.2, at[1] + 0.1);
        let b = s.add_point(at[0] + 1.0, at[1] + 6.0);
        let line = s.add_line(a, b).unwrap();
        let fit = points[index];
        s.add_constraint(Coincident(a, fit)).unwrap();
        solve_ok(&mut s);
        let free = s.analyze().dof;
        // The spline first.
        s.add_constraint(Perpendicular(spline, line)).unwrap();
        solve_ok(&mut s);
        let (cos, gap) = across(&s, line, spline, at);
        assert!(gap < 1e-7 && dist(pt(&s, a), at) < 1e-9, "{gap}");
        assert!(cos.abs() < 1e-6, "fit point {index}: {cos}");
        assert_eq!(s.analyze().dof, free - 1, "fit point {index}");
    }
}

#[test]
fn a_line_crossing_a_spline_is_across_where_it_crosses() {
    let mut s = System::new();
    let spline = fixed_fitted(&mut s);
    let (a, b) = (s.add_point(11.0, -3.0), s.add_point(13.5, 9.0));
    let line = s.add_line(a, b).unwrap();
    let free = s.analyze().dof;
    s.add_constraint(Perpendicular(line, spline)).unwrap();
    solve_ok(&mut s);
    assert_eq!(s.analyze().dof, free - 1);
    // Where the line crosses: on the line and across.
    let (pa, pb) = ends(&s, line);
    let mut crossing = None;
    let side = |t: f64| {
        let p = s.spline_point(spline, t).unwrap();
        (pb[0] - pa[0]) * (p[1] - pa[1]) - (pb[1] - pa[1]) * (p[0] - pa[0])
    };
    let n = 2000;
    for k in 0..n {
        let (mut lo, mut hi) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
        if side(lo) * side(hi) > 0.0 {
            continue;
        }
        for _ in 0..80 {
            let m = 0.5 * (lo + hi);
            if side(lo) * side(m) <= 0.0 {
                hi = m;
            } else {
                lo = m;
            }
        }
        crossing = Some(0.5 * (lo + hi));
    }
    let t = crossing.expect("the line crosses the spline");
    let (_, d) = frame(&s, spline, t);
    let u = [pb[0] - pa[0], pb[1] - pa[1]];
    let cos = (u[0] * d[0] + u[1] * d[1]) / (u[0].hypot(u[1]) * d[0].hypot(d[1]));
    assert!(cos.abs() < 1e-6, "{cos}");
}

#[test]
fn a_line_held_on_an_offset_is_along_the_normal_there() {
    let mut s = System::new();
    let at = [
        [0.0, 0.0],
        [10.0, 8.0],
        [20.0, -4.0],
        [30.0, 6.0],
        [40.0, 0.0],
    ];
    let ctrl: Vec<_> = at.iter().map(|p| s.add_point(p[0], p[1])).collect();
    let spline = s.add_bspline(3, &ctrl, None, None).unwrap();
    for c in &ctrl {
        s.add_constraint(FixPoint(*c)).unwrap();
    }
    let (a, b) = (s.add_point(18.0, 6.0), s.add_point(19.0, 12.0));
    let line = s.add_line(a, b).unwrap();
    s.add_constraint(PointOnOffset {
        point: a,
        curve: spline,
        left: 1.0,
        at: OffsetAt::Along {
            t: 0.45,
            range: Some((0.0, 1.0)),
        },
    })
    .unwrap();
    solve_ok(&mut s);
    let free = s.analyze().dof;
    s.add_constraint(OffsetPerpendicular {
        line,
        curve: spline,
        left: 1.0,
        at: OffsetAt::Along {
            t: 0.45,
            range: Some((0.0, 1.0)),
        },
    })
    .unwrap();
    solve_ok(&mut s);
    // The held point's contact: one degree of freedom less, the line along
    // the spline's normal at the point the offset point comes from.
    assert_eq!(s.analyze().dof, free - 1);
    let (cos, gap) = across(&s, line, spline, pt(&s, a));
    assert!((gap - 1.0).abs() < 1e-6, "{gap}");
    assert!(cos.abs() < 1e-6, "{cos}");
    // The spline moves: the line follows.
    s.set_point(ctrl[2], [20.0, -9.0]).unwrap();
    solve_ok(&mut s);
    let (cos, gap) = across(&s, line, spline, pt(&s, a));
    assert!((gap - 1.0).abs() < 1e-6, "{gap}");
    assert!(cos.abs() < 1e-6, "{cos}");
}

#[test]
fn a_spline_with_anything_but_a_line_is_refused() {
    let mut s = System::new();
    let spline = fixed_fitted(&mut s);
    let c = s.add_point(0.0, 20.0);
    let circle = s.add_circle(c, 3.0).unwrap();
    assert!(s.add_constraint(Perpendicular(spline, circle)).is_err());
    assert!(s.add_constraint(Perpendicular(spline, spline)).is_err());
}
