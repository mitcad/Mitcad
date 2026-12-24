// SPDX-License-Identifier: MIT
//! Tangents keep the side of their contact through a dimension change
//! (mitcad#6145): the report's slot between two splines moved along them
//! keeps its shape, a circle on a spline or in an ellipse stays on its side
//! or the change is refused with the geometry left where it was, a rounded
//! corner's side still runs the other way when it shrinks past nothing, and
//! a contradiction is told as before.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{EntityId, PointId, SolveStatus, System};

/// Where a circle about `c` with radius `r` comes nearest to touching the
/// curve `at` over `range`: how far from touching it is there (0 for a
/// tangent circle) and the side of the curve its centre is on (left 1).
fn touching(at: impl Fn(f64) -> [f64; 2], range: (f64, f64), c: [f64; 2], r: f64) -> (f64, f64) {
    const H: f64 = 1e-6;
    let (lo, hi) = (range.0 + H, range.1 - H);
    let look = |t: f64| {
        let (p, a, b) = (at(t), at(t - H), at(t + H));
        let d = [b[0] - a[0], b[1] - a[1]];
        let q = [c[0] - p[0], c[1] - p[1]];
        let len = d[0].hypot(d[1]) * q[0].hypot(q[1]);
        let cos = (d[0] * q[0] + d[1] * q[1]) / len;
        let sin = (d[0] * q[1] - d[1] * q[0]) / len;
        ((dist(p, c) - r).hypot(cos * r), sin)
    };
    let n = 4000;
    let step = (hi - lo) / n as f64;
    let best = (0..=n)
        .map(|i| lo + step * i as f64)
        .min_by(|a, b| look(*a).0.total_cmp(&look(*b).0))
        .expect("samples");
    let (mut a, mut b) = ((best - step).max(lo), (best + step).min(hi));
    for _ in 0..80 {
        let (x, y) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
        if look(x).0 < look(y).0 {
            b = y;
        } else {
            a = x;
        }
    }
    let (off, side) = look(0.5 * (a + b));
    (off, side.signum())
}

pub fn assert_on_side(s: &System, spline: EntityId, c: PointId, r: f64, side: f64, what: &str) {
    let at = |t: f64| s.spline_point(spline, t).expect("spline");
    let (off, now) = touching(at, (0.0, 1.0), pt(s, c), r);
    assert!(off < 1e-5, "{what}: {off} off touching the spline");
    assert_eq!(now, side, "{what}: the side of the spline");
}

/// A fixed cubic control point spline.
pub fn fixed_spline(s: &mut System, ctrl: &[[f64; 2]]) -> (EntityId, PointId) {
    let points: Vec<PointId> = ctrl.iter().map(|c| s.add_point(c[0], c[1])).collect();
    let spline = s.add_bspline(3, &points, None, None).unwrap();
    s.add_constraint(FixEntity(spline)).unwrap();
    (spline, points[0])
}

/// The report's sketch, read from its pictures: a slot 8 wide between an
/// upper and a lower spline, its arcs tangent to them, 150 from the left
/// edge, moved to 250 and back. It came out 16 wide with one side line
/// crossing over from one arc's right to the other's left, every constraint
/// met. In both directions the slot can be drawn and both orders its width
/// can be picked in.
#[test]
fn a_slot_between_two_splines_keeps_its_shape_as_it_moves_along_them() {
    for (up_first, swapped) in [(false, false), (false, true), (true, false), (true, true)] {
        let what = format!("upper centre first {up_first}, width swapped {swapped}");
        let mut s = System::new();
        let (upper, _) = fixed_spline(
            &mut s,
            &[
                [9.5, 112.3],
                [86.8, 85.9],
                [110.7, 119.3],
                [251.2, 106.4],
                [254.0, 150.0],
                [312.6, 114.1],
            ],
        );
        let (lower, _) = fixed_spline(
            &mut s,
            &[
                [12.6, 22.4],
                [43.6, 41.4],
                [160.0, 113.0],
                [260.6, 41.9],
                [287.4, 23.0],
            ],
        );
        let (o, h) = (s.add_point(0.0, 0.0), s.add_point(0.0, 169.0));
        let edge = s.add_line(o, h).unwrap();
        s.add_constraint(FixEntity(edge)).unwrap();

        // As the Center to Center Slot makes it: from `a` to `b`, the side
        // lines to the left and the right of that direction.
        let (top, bottom) = ([150.0, 107.6], [150.0, 81.2]);
        let (at_a, at_b) = if up_first {
            (top, bottom)
        } else {
            (bottom, top)
        };
        let left = if up_first { 4.0 } else { -4.0 };
        let a = s.add_point(at_a[0], at_a[1]);
        let b = s.add_point(at_b[0], at_b[1]);
        let p1 = s.add_point(at_a[0] + left, at_a[1]);
        let p2 = s.add_point(at_b[0] + left, at_b[1]);
        let p3 = s.add_point(at_b[0] - left, at_b[1]);
        let p4 = s.add_point(at_a[0] - left, at_a[1]);
        let l1 = s.add_line(p2, p1).unwrap();
        let arc_b = s.add_arc(b, p3, p2).unwrap();
        let l2 = s.add_line(p4, p3).unwrap();
        let arc_a = s.add_arc(a, p1, p4).unwrap();
        let axis = s.add_line(a, b).unwrap();
        for c in [
            Tangent(l1, arc_b),
            Tangent(l1, arc_a),
            Tangent(l2, arc_b),
            Tangent(l2, arc_a),
            Equal(arc_b, arc_a),
            Vertical(axis),
        ] {
            s.add_constraint(c).unwrap();
        }
        let ((up_arc, up), (low_arc, low)) = if up_first {
            ((arc_a, a), (arc_b, b))
        } else {
            ((arc_b, b), (arc_a, a))
        };
        s.add_constraint(Tangent(up_arc, upper)).unwrap();
        s.add_constraint(Tangent(low_arc, lower)).unwrap();
        let along = s
            .add_constraint(LineDistance {
                a: edge,
                b: axis,
                value: 150.0,
            })
            .unwrap();
        let (first, second) = if swapped { (l2, l1) } else { (l1, l2) };
        let width = s
            .add_constraint(LineDistance {
                a: first,
                b: second,
                value: 8.0,
            })
            .unwrap();
        solve_ok(&mut s);

        let check = |s: &System, x: f64| {
            let what = format!("{what}, at {x}");
            assert_near(s.radius(arc_a).unwrap(), 4.0, &format!("{what}: radius"));
            assert_near(s.radius(arc_b).unwrap(), 4.0, &format!("{what}: radius"));
            assert_near(s.measure(width).unwrap(), 8.0, &format!("{what}: width"));
            // The side lines are upright, each on its own side.
            for (p, side) in [(p1, left), (p2, left), (p3, -left), (p4, -left)] {
                assert_near(pt(s, p)[0], x + side, &format!("{what}: a side line"));
            }
            // The upper spline is over its arc, the lower one under it.
            assert_on_side(s, upper, up, 4.0, -1.0, &what);
            assert_on_side(s, lower, low, 4.0, 1.0, &what);
        };
        check(&s, 150.0);
        let before = [pt(&s, up), pt(&s, low)];
        for x in [250.0, 150.0] {
            s.set_dimension_value(along, x).unwrap();
            solve_ok(&mut s);
            check(&s, x);
        }
        for (p, was) in [up, low].into_iter().zip(before) {
            assert_pt(&s, p, was[0], was[1]);
        }
    }
}

/// A circle of radius 2 touching a wavy spline, moved along it: it came out
/// on the spline's other side.
#[test]
fn a_circle_on_a_spline_stays_on_its_side() {
    let wave = [
        [0.0, 0.0],
        [20.0, 0.0],
        [30.0, 40.0],
        [45.0, -30.0],
        [60.0, 35.0],
        [75.0, 0.0],
        [100.0, 5.0],
    ];
    for (centre, side, to, y) in [
        ([54.54, 10.99], 1.0, 62.0, 17.580),
        ([43.15, -2.66], 1.0, 34.0, 17.255),
        ([25.45, 12.39], -1.0, 18.0, 4.501),
    ] {
        let mut s = System::new();
        let (spline, origin) = fixed_spline(&mut s, &wave);
        let c = s.add_point(centre[0], centre[1]);
        let circle = s.add_circle(c, 2.0).unwrap();
        s.add_constraint(Radius {
            entity: circle,
            value: 2.0,
        })
        .unwrap();
        s.add_constraint(Tangent(circle, spline)).unwrap();
        let x = s
            .add_constraint(HorizontalDistance {
                a: origin,
                b: c,
                value: centre[0],
                signed: false,
            })
            .unwrap();
        solve_ok(&mut s);
        let what = format!("from {} to {to}", centre[0]);
        assert_on_side(&s, spline, c, 2.0, side, &what);
        s.set_dimension_value(x, to).unwrap();
        solve_ok(&mut s);
        assert_on_side(&s, spline, c, 2.0, side, &what);
        let now = pt(&s, c);
        assert!(
            (now[0] - to).abs() < EPS && (now[1] - y).abs() < 1e-3,
            "{what}: the centre at {now:?}"
        );
    }
}

/// A circle over an arch cannot come to touch it from below without
/// leaving its side: the change is refused, as a line's tangent circle is,
/// and leaves the circle where it was.
#[test]
fn a_circle_is_not_taken_across_its_spline() {
    let mut s = System::new();
    let (arch, origin) = fixed_spline(
        &mut s,
        &[[0.0, 0.0], [20.0, 15.0], [40.0, 15.0], [60.0, 0.0]],
    );
    let c = s.add_point(30.0, 16.0);
    let circle = s.add_circle(c, 4.75).unwrap();
    s.add_constraint(Tangent(circle, arch)).unwrap();
    s.add_constraint(HorizontalDistance {
        a: origin,
        b: c,
        value: 30.0,
        signed: false,
    })
    .unwrap();
    let height = s
        .add_constraint(VerticalDistance {
            a: origin,
            b: c,
            value: 16.0,
            signed: false,
        })
        .unwrap();
    solve_ok(&mut s);
    for below in [8.0, 4.0] {
        s.set_dimension_value(height, below).unwrap();
        let r = s.solve(&opts());
        assert!(!r.is_ok(), "to {below}: {r:?}");
        assert_pt(&s, c, 30.0, 16.0);
        assert_near(s.radius(circle).unwrap(), 4.75, "radius");
    }
    // The arch's top is at 11.25.
    s.set_dimension_value(height, 14.0).unwrap();
    solve_ok(&mut s);
    assert_pt(&s, c, 30.0, 14.0);
    assert_near(s.radius(circle).unwrap(), 2.75, "radius");
    assert_on_side(&s, arch, c, 2.75, 1.0, "over the arch");
}

/// The same in an ellipse: a circle touching it from inside moves along it,
/// and past its end it is refused instead of coming out.
#[test]
fn a_circle_in_an_ellipse_stays_inside() {
    let (major, minor) = (20.0, 6.0);
    let mut s = System::new();
    let o = s.add_point(0.0, 0.0);
    let m = s.add_point(major, 0.0);
    let ellipse = s.add_ellipse(o, m, minor).unwrap();
    s.add_constraint(FixEntity(ellipse)).unwrap();
    let c = s.add_point(15.9, 2.01);
    let circle = s.add_circle(c, 1.5).unwrap();
    s.add_constraint(Radius {
        entity: circle,
        value: 1.5,
    })
    .unwrap();
    s.add_constraint(Tangent(circle, ellipse)).unwrap();
    let x = s
        .add_constraint(HorizontalDistance {
            a: o,
            b: c,
            value: 15.9,
            signed: false,
        })
        .unwrap();
    solve_ok(&mut s);
    let inside = |s: &System, what: &str| {
        let at = |t: f64| [major * t.cos(), minor * t.sin()];
        let around = (-std::f64::consts::PI, std::f64::consts::PI);
        let (off, side) = touching(at, around, pt(s, c), 1.5);
        assert!(off < 1e-5, "{what}: {off} off touching the ellipse");
        assert_eq!(side, 1.0, "{what}: inside");
    };
    inside(&s, "at the start");
    let before = pt(&s, c);
    s.set_dimension_value(x, 21.0).unwrap();
    let r = s.solve(&opts());
    assert!(!r.is_ok(), "past the end: {r:?}");
    assert_pt(&s, c, before[0], before[1]);
    s.set_dimension_value(x, 4.0).unwrap();
    solve_ok(&mut s);
    assert_near(pt(&s, c)[0], 4.0, "moved along");
    inside(&s, "moved along");
}

/// A side that ends in a rounded corner of radius 5, shrunk from 20 to 3:
/// no solution keeps the arc on the same side of it, and it runs the other
/// way as before.
#[test]
fn a_rounded_corner_s_side_shrinks_past_nothing() {
    let mut s = System::new();
    let a = s.add_point(0.0, 0.0);
    let e = s.add_point(15.0, 0.0);
    let c = s.add_point(15.0, 5.0);
    let f = s.add_point(20.0, 5.0);
    let b = s.add_point(20.0, 30.0);
    let level = s.add_line(a, e).unwrap();
    let corner = s.add_arc(c, e, f).unwrap();
    let upright = s.add_line(f, b).unwrap();
    for k in [
        FixPoint(a),
        Horizontal(level),
        Vertical(upright),
        Tangent(level, corner),
        Tangent(upright, corner),
        Radius {
            entity: corner,
            value: 5.0,
        },
        VerticalDistance {
            a,
            b,
            value: 30.0,
            signed: false,
        },
    ] {
        s.add_constraint(k).unwrap();
    }
    let width = s
        .add_constraint(HorizontalDistance {
            a,
            b,
            value: 20.0,
            signed: false,
        })
        .unwrap();
    solve_ok(&mut s);
    s.set_dimension_value(width, 3.0).unwrap();
    solve_ok(&mut s);
    assert_pt(&s, e, -2.0, 0.0);
    assert_pt(&s, c, -2.0, 5.0);
    assert_pt(&s, f, 3.0, 5.0);
    assert_pt(&s, b, 3.0, 30.0);
}

/// A changed dimension two fixed points contradict is told with the
/// constraints it contradicts, and the part of the sketch that can follow
/// its own change does so in full: halving the failing step changes
/// neither, for a change of one step and of several.
#[test]
fn a_contradiction_is_told_and_other_parts_are_solved_in_full() {
    for (wrong, other) in [(11.0, 21.0), (30.0, 60.0)] {
        let mut s = System::new();
        let (p, q) = (s.add_point(0.0, 0.0), s.add_point(10.0, 0.0));
        s.add_constraint(FixPoint(p)).unwrap();
        s.add_constraint(FixPoint(q)).unwrap();
        let held = s
            .add_constraint(Distance {
                a: p,
                b: q,
                value: 10.0,
            })
            .unwrap();
        let (u, v) = (s.add_point(0.0, 50.0), s.add_point(20.0, 50.0));
        s.add_constraint(FixPoint(u)).unwrap();
        s.add_constraint(HorizontalPoints(u, v)).unwrap();
        let free = s
            .add_constraint(Distance {
                a: u,
                b: v,
                value: 20.0,
            })
            .unwrap();
        solve_ok(&mut s);
        s.set_dimension_value(held, wrong).unwrap();
        s.set_dimension_value(free, other).unwrap();
        let r = s.solve(&opts());
        assert_eq!(r.status, SolveStatus::Conflicting, "{r:?}");
        assert!(r.conflicting().contains(&held), "{r:?}");
        assert!(!r.conflicting().contains(&free), "{r:?}");
        assert_pt(&s, q, 10.0, 0.0);
        assert_pt(&s, v, other, 50.0);
    }
}
