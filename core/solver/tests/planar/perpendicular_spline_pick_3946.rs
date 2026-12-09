// SPDX-License-Identifier: MIT
//! Perpendicular between a line and a spline at a picked place
//! (mitcad#3946): `System::seat_perpendicular_contact` starts the relation's
//! own contact at the crossing nearest the spline's point at the picked
//! parameter, or at that point where the line crosses the spline nowhere,
//! and the solve keeps that crossing.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{ConstraintId, EntityId, SplineEnd, System};

const NATURAL: [SplineEnd; 2] = [SplineEnd::Natural, SplineEnd::Natural];

/// A hump of fixed fit points, crossed twice by a line along it.
fn fixed_hump(s: &mut System) -> EntityId {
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
    s.add_fitted_spline(&fit, NATURAL).unwrap()
}

/// The parameter (in `[0, 1]`) of the spline's point nearest to `p`.
fn nearest(s: &System, e: EntityId, p: [f64; 2]) -> f64 {
    let d = |t: f64| dist(s.spline_point(e, t).unwrap(), p);
    (0..=20000)
        .map(|k| k as f64 / 20000.0)
        .min_by(|a, b| d(*a).total_cmp(&d(*b)))
        .unwrap()
}

/// The places where the endless line crosses the spline at right angles.
fn right_angles(s: &System, line: EntityId, spline: EntityId) -> Vec<[f64; 2]> {
    let (a, b) = ends(s, line);
    let u = [b[0] - a[0], b[1] - a[1]];
    let at = |t: f64| s.spline_point(spline, t).unwrap();
    let side = |t: f64| {
        let p = at(t);
        (u[0] * (p[1] - a[1]) - u[1] * (p[0] - a[0])) / u[0].hypot(u[1])
    };
    let n = 4000;
    let mut out = Vec::new();
    for i in 0..n {
        let (mut t0, mut t1) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
        if side(t0) * side(t1) > 0.0 || (side(t1) == 0.0 && i + 1 < n) {
            continue;
        }
        for _ in 0..80 {
            let m = 0.5 * (t0 + t1);
            if side(t0) * side(m) <= 0.0 {
                t1 = m;
            } else {
                t0 = m;
            }
        }
        let t = 0.5 * (t0 + t1);
        let h = 1e-6;
        let (p, q) = (at((t - h).max(0.0)), at((t + h).min(1.0)));
        let d = [q[0] - p[0], q[1] - p[1]];
        let cos = (u[0] * d[0] + u[1] * d[1]) / (u[0].hypot(u[1]) * d[0].hypot(d[1]));
        if cos.abs() < 1e-6 {
            out.push(at(t));
        }
    }
    out
}

/// A line along the hump with its Perpendicular, which has not solved yet.
fn crossing_twice(s: &mut System) -> (EntityId, EntityId, ConstraintId) {
    let spline = fixed_hump(s);
    let (a, b) = (s.add_point(-2.0, 1.5), s.add_point(26.0, 1.8));
    let line = s.add_line(a, b).unwrap();
    let id = s.add_constraint(Perpendicular(line, spline)).unwrap();
    (line, spline, id)
}

#[test]
fn the_picked_place_chooses_either_crossing() {
    for (left, near) in [(true, [3.0, 1.6]), (false, [21.0, 1.6])] {
        let mut s = System::new();
        let (line, spline, id) = crossing_twice(&mut s);
        let t = nearest(&s, spline, near);
        s.seat_perpendicular_contact(id, t).unwrap();
        solve_ok(&mut s);
        let found = right_angles(&s, line, spline);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0][0] < 12.0, left, "{found:?} for {near:?}");
        assert!(dist(found[0], near) < 3.0, "{found:?} for {near:?}");
    }
}

#[test]
fn a_line_that_crosses_nowhere_goes_to_the_picked_place() {
    let mut s = System::new();
    let spline = fixed_hump(&mut s);
    let (a, b) = (s.add_point(2.0, 9.0), s.add_point(22.0, 10.0));
    let line = s.add_line(a, b).unwrap();
    let id = s.add_constraint(Perpendicular(line, spline)).unwrap();
    let near = [18.0, 3.2];
    let t = nearest(&s, spline, near);
    let place = s.spline_point(spline, t).unwrap();
    s.seat_perpendicular_contact(id, t).unwrap();
    solve_ok(&mut s);
    let found = right_angles(&s, line, spline);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(dist(found[0], place) < 2.0, "{found:?} from {place:?}");
}

#[test]
fn seating_leaves_other_constraints_as_they_are() {
    let mut s = System::new();
    let (a, b) = (s.add_point(0.0, 0.0), s.add_point(10.0, 1.0));
    let (c, d) = (s.add_point(0.0, 5.0), s.add_point(1.0, 15.0));
    let (l1, l2) = (s.add_line(a, b).unwrap(), s.add_line(c, d).unwrap());
    let id = s.add_constraint(Perpendicular(l1, l2)).unwrap();
    s.seat_perpendicular_contact(id, 0.5).unwrap();
    solve_ok(&mut s);
    let ((p, q), (r, t)) = (ends(&s, l1), ends(&s, l2));
    let dot = (q[0] - p[0]) * (t[0] - r[0]) + (q[1] - p[1]) * (t[1] - r[1]);
    assert!(dot.abs() < 1e-9, "{dot}");
    s.remove_constraint(id).unwrap();
    assert!(s.seat_perpendicular_contact(id, 0.5).is_err());
}
