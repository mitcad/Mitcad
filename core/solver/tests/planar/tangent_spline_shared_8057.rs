// SPDX-License-Identifier: MIT
//! A line, arc or circle tangent to a spline at a point it shares with the
//! inside of the spline already (mitcad#8057, GitHub mitcad/Mitcad#2119):
//! the point keeps its place on the spline as the one contact and the
//! tangent adds the direction there, one degree of freedom less. Before, the
//! tangent brought a contact of its own at the same place, which took no
//! freedom away. A tangent that touches the spline elsewhere stays there.

use crate::common::*;
use crate::tangent_contact_sides_6145::fixed_spline;
use mitcad_solver::Constraint::*;
use mitcad_solver::{Constraint, EntityId, PointId, SplineEnd, System};

/// A cubic whose middle runs down between two bends; `x` is `30 t`.
const BENDS: [[f64; 2]; 4] = [[0.0, 0.0], [10.0, 16.0], [20.0, -16.0], [30.0, 0.0]];

#[derive(Clone, Copy, Debug)]
enum Shape {
    Line,
    Arc,
    Circle,
}

/// A curve with its point `at` on the spline. `far` is a line's other end or
/// the centre of an arc or circle.
struct Held {
    curve: EntityId,
    at: PointId,
    far: PointId,
    round: bool,
}

/// The unit direction of the spline at `t`.
fn along(s: &System, spline: EntityId, t: f64) -> [f64; 2] {
    let h = 1e-5;
    let p = s.spline_point(spline, t - h).unwrap();
    let q = s.spline_point(spline, t + h).unwrap();
    let len = dist(p, q);
    [(q[0] - p[0]) / len, (q[1] - p[1]) / len]
}

fn turned(v: [f64; 2], degrees: f64) -> [f64; 2] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [v[0] * cos - v[1] * sin, v[0] * sin + v[1] * cos]
}

fn plus(p: [f64; 2], v: [f64; 2], k: f64) -> [f64; 2] {
    [p[0] + k * v[0], p[1] + k * v[1]]
}

/// The shape with its point at the spline's `t`, off the tangent there.
fn shape(s: &mut System, kind: Shape, spline: EntityId, t: f64) -> Held {
    let p = s.spline_point(spline, t).unwrap();
    let u = along(s, spline, t);
    let at = s.add_point(p[0], p[1]);
    if let Shape::Line = kind {
        let q = plus(p, turned(u, 20.0), 12.0);
        let far = s.add_point(q[0], q[1]);
        let curve = s.add_line(at, far).unwrap();
        return Held {
            curve,
            at,
            far,
            round: false,
        };
    }
    let c = plus(p, turned(u, 96.0), 8.0);
    let far = s.add_point(c[0], c[1]);
    let curve = if let Shape::Arc = kind {
        let e = plus(c, turned(u, 0.0), 8.0);
        let end = s.add_point(e[0], e[1]);
        s.add_arc(far, at, end).unwrap()
    } else {
        let circle = s.add_circle(far, 8.0).unwrap();
        s.add_constraint(PointOnCurve(at, circle)).unwrap();
        circle
    };
    Held {
        curve,
        at,
        far,
        round: true,
    }
}

/// How far the point `at` is from the spline, and the sine of the angle
/// between the curve and the spline there. The splines here run from x = 0
/// about evenly to their end.
fn off(s: &System, held: &Held, spline: EntityId) -> (f64, f64) {
    let p = pt(s, held.at);
    let near = p[0] / s.spline_point(spline, 1.0).unwrap()[0];
    let d = |t: f64| dist(s.spline_point(spline, t).unwrap(), p);
    let (mut lo, mut hi) = (near - 0.15, near + 0.15);
    for _ in 0..90 {
        let (x, y) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if d(x) < d(y) { hi = y } else { lo = x }
    }
    let t = 0.5 * (lo + hi);
    let u = along(s, spline, t);
    let q = pt(s, held.far);
    let v = [(q[0] - p[0]) / dist(p, q), (q[1] - p[1]) / dist(p, q)];
    let turn = if held.round {
        u[0] * v[0] + u[1] * v[1]
    } else {
        u[0] * v[1] - u[1] * v[0]
    };
    (d(t), turn)
}

/// A fixed fit point spline and its middle fit point.
fn fixed_fitted(s: &mut System) -> (EntityId, PointId) {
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
    let natural = [SplineEnd::Natural, SplineEnd::Natural];
    (s.add_fitted_spline(&fit, natural).unwrap(), fit[2])
}

#[test]
fn a_tangent_at_a_point_held_inside_a_spline_takes_one_degree_of_freedom() {
    for kind in [Shape::Line, Shape::Arc, Shape::Circle] {
        for place in ["control points", "between fit points", "fit point"] {
            for how in 0..4 {
                let what = format!("{kind:?}, {place}, {how}");
                let mut s = System::new();
                let ((spline, point), t) = match place {
                    "control points" => (fixed_spline(&mut s, &BENDS), 0.3),
                    "between fit points" => (fixed_fitted(&mut s), 0.4),
                    _ => (fixed_fitted(&mut s), 0.5),
                };
                let held = shape(&mut s, kind, spline, t);
                s.add_constraint(if place == "fit point" {
                    Coincident(held.at, point)
                } else {
                    PointOnCurve(held.at, spline)
                })
                .unwrap();
                solve_ok(&mut s);
                assert!(off(&s, &held, spline).1.abs() > 0.05, "{what}: tangent");
                let free = s.analyze().dof;

                let tangent = || -> Constraint {
                    let (a, b) = (held.curve, spline);
                    match how {
                        0 => Tangent(a, b),
                        1 => Tangent(b, a),
                        2 => TangentAt { a, b, at: held.at },
                        // A point that is not on both curves chooses none.
                        _ => TangentAt { a, b, at: held.far },
                    }
                };
                s.add_constraint(tangent()).unwrap();
                solve_ok(&mut s);
                let (gap, turn) = off(&s, &held, spline);
                assert!(gap < 1e-6, "{what}: {gap} off the spline");
                assert!(turn.abs() < 1e-6, "{what}: {turn} off its direction");
                assert_eq!(s.analyze().dof, free - 1, "{what}");

                // The same tangent again has nothing left to take.
                s.add_constraint(tangent()).unwrap();
                solve_ok(&mut s);
                assert_eq!(s.analyze().dof, free - 1, "{what}: twice");
            }
        }
    }
}

#[test]
fn a_tangent_of_a_line_with_both_ends_on_a_spline_holds_at_the_chosen_end() {
    for first in [true, false] {
        let mut s = System::new();
        let (spline, _) = fixed_spline(&mut s, &BENDS);
        let ends = [0.35, 0.65].map(|t| {
            let p = s.spline_point(spline, t).unwrap();
            let q = s.add_point(p[0], p[1]);
            s.add_constraint(PointOnCurve(q, spline)).unwrap();
            q
        });
        let curve = s.add_line(ends[0], ends[1]).unwrap();
        let end = |at: PointId, far: PointId| Held {
            curve,
            at,
            far,
            round: false,
        };
        let near = [end(ends[0], ends[1]), end(ends[1], ends[0])];
        let (chosen, other) = if first { (0, 1) } else { (1, 0) };
        s.add_constraint(TangentAt {
            a: curve,
            b: spline,
            at: ends[chosen],
        })
        .unwrap();
        solve_ok(&mut s);
        let (_, there) = off(&s, &near[chosen], spline);
        assert!(there.abs() < 1e-6, "end {chosen}: {there}");
        let (_, elsewhere) = off(&s, &near[other], spline);
        assert!(elsewhere.abs() > 1e-2, "end {other}: {elsewhere}");
        assert_eq!(s.analyze().dof, 1);
    }
}

/// The line touches the spline at `x = 12` and crosses it at `x = 21`, where
/// its end is held: the tangent stays at the touching place, whichever
/// constraint is first, also after the spline has moved.
#[test]
fn a_line_that_touches_a_spline_away_from_its_held_end_stays_there() {
    for tangent_first in [true, false] {
        let mut s = System::new();
        let (spline, start) = fixed_spline(&mut s, &BENDS);
        let at = s.add_point(21.0, -4.032);
        let far = s.add_point(4.0, 7.936);
        let curve = s.add_line(at, far).unwrap();
        let mut both = [Tangent(curve, spline), PointOnCurve(at, spline)];
        if !tangent_first {
            both.reverse();
        }
        for c in both {
            s.add_constraint(c).unwrap();
        }
        let held = Held {
            curve,
            at,
            far,
            round: false,
        };
        // The least distance and turn between the line and the spline round
        // the touching place.
        let touching = |s: &System| {
            let (p, q) = (pt(s, at), pt(s, far));
            let v = [(q[0] - p[0]) / dist(p, q), (q[1] - p[1]) / dist(p, q)];
            (2500..5000)
                .map(|i| {
                    let t = f64::from(i) * 1e-4;
                    let c = s.spline_point(spline, t).unwrap();
                    let u = along(s, spline, t);
                    let away = v[0] * (c[1] - p[1]) - v[1] * (c[0] - p[0]);
                    away.hypot(v[0] * u[1] - v[1] * u[0])
                })
                .fold(f64::INFINITY, f64::min)
        };
        solve_ok(&mut s);
        assert_pt(&s, at, 21.0, -4.032);
        assert_pt(&s, far, 4.0, 7.936);
        assert_eq!(s.analyze().dof, 2);

        s.set_point(start, [0.0, 1.0]).unwrap();
        solve_ok(&mut s);
        let gap = touching(&s);
        assert!(gap < 1e-3, "the line left the spline: {gap}");
        let (_, turn) = off(&s, &held, spline);
        assert!(turn.abs() > 0.1, "the tangent went to the held end: {turn}");
    }
}
