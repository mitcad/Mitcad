// SPDX-License-Identifier: MIT
//! Symmetry about a point of two arcs under large drags (mitcad#3455): an
//! arc's end (and, without `radii`, its start) is held only by its
//! direction from the centre. Each drag below turns the dragged point by
//! more than a quarter turn in one call, where an equation that vanished
//! at the opposite direction too would let the other arc's point flip to
//! the far side of its circle. The two arcs stay a half turn apart.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{DragGoal, PointId, System};

/// The half-turn image of `p` about `o`.
fn turned(o: [f64; 2], p: [f64; 2]) -> [f64; 2] {
    [2.0 * o[0] - p[0], 2.0 * o[1] - p[1]]
}

/// `c` plus `r` in the direction of `degrees`.
fn on_circle(c: [f64; 2], r: f64, degrees: f64) -> [f64; 2] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [c[0] + r * cos, c[1] + r * sin]
}

/// The counter-clockwise sweep of the arc `c s e`, in degrees.
fn sweep(s: &System, [c, st, en]: [PointId; 3]) -> f64 {
    let (c, a, b) = (pt(s, c), pt(s, st), pt(s, en));
    let (u, v) = ([a[0] - c[0], a[1] - c[1]], [b[0] - c[0], b[1] - c[1]]);
    let theta = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
    theta.to_degrees().rem_euclid(360.0)
}

struct Pair {
    s: System,
    a: [PointId; 3],
    b: [PointId; 3],
}

/// A quarter arc about (5, 5) from (7, 5) to (5, 7), the two of its points
/// `fixed` names (0 centre, 1 start, 2 end) fixed there, and a rough copy
/// near its half-turn image about the fixed origin, the copy's radius held
/// by the symmetry (`radii`) or by a radius of its own. The points are
/// fixed before the first solve, which would otherwise move the first arc
/// toward the rough copy too.
fn pair(radii: bool, fixed: [usize; 2]) -> Pair {
    let mut s = System::new();
    let o = s.add_point(0.0, 0.0);
    s.add_constraint(FixPoint(o)).unwrap();
    let a = [
        s.add_point(5.0, 5.0),
        s.add_point(7.0, 5.0),
        s.add_point(5.0, 7.0),
    ];
    let arc_a = s.add_arc(a[0], a[1], a[2]).unwrap();
    for i in fixed {
        s.add_constraint(FixPoint(a[i])).unwrap();
    }
    let b = [
        s.add_point(-5.1, -4.9),
        s.add_point(-7.2, -5.0),
        s.add_point(-5.0, -6.8),
    ];
    let arc_b = s.add_arc(b[0], b[1], b[2]).unwrap();
    s.add_constraint(SymmetricAbout {
        a: arc_a,
        b: arc_b,
        center: o,
        radii,
    })
    .unwrap();
    if !radii {
        s.add_constraint(Radius {
            entity: arc_b,
            value: 2.0,
        })
        .unwrap();
    }
    solve_ok(&mut s);
    assert!(dist(pt(&s, a[0]), [5.0, 5.0]) < 1e-9, "the first arc kept");
    Pair { s, a, b }
}

/// Drags `moved` of the first arc to `degrees` (a pointer outside the
/// circle) in one call and checks that it went there and that the second
/// arc is the first's half-turn image, with the same sweep.
fn drag_and_check(p: &mut Pair, moved: PointId, degrees: f64, what: &str) {
    let target = on_circle([5.0, 5.0], 3.0, degrees);
    let r = p.s.drag(
        &[DragGoal::Point {
            point: moved,
            target,
        }],
        &opts(),
    );
    assert!(r.is_ok(), "{what}: drag to {degrees} failed: {r:?}");
    assert!(
        dist(pt(&p.s, moved), on_circle([5.0, 5.0], 2.0, degrees)) < 1e-4,
        "{what}: the dragged point at {degrees}: {:?}",
        pt(&p.s, moved)
    );
    for (i, name) in ["centre", "start", "end"].into_iter().enumerate() {
        let want = turned([0.0, 0.0], pt(&p.s, p.a[i]));
        assert!(
            dist(pt(&p.s, p.b[i]), want) < 1e-5,
            "{what}: after the drag to {degrees}, the second arc's {name} {:?} is not the \
             half-turn image {want:?} (flipped)",
            pt(&p.s, p.b[i])
        );
    }
    let (sa, sb) = (sweep(&p.s, p.a), sweep(&p.s, p.b));
    assert!(
        (sa - sb).abs() < 1e-4,
        "{what}: sweeps {sa} and {sb} after the drag to {degrees}"
    );
}

#[test]
fn a_large_drag_of_an_arc_end_keeps_the_other_arc_a_half_turn_away() {
    let mut p = pair(true, [0, 1]);
    // The end at 90 degrees, the start at 0; each drag turns the end by 115
    // to 140 degrees, never across the start.
    for degrees in [225.0, 340.0, 200.0, 60.0, 190.0] {
        let end = p.a[2];
        drag_and_check(&mut p, end, degrees, "end, radii held");
    }
}

#[test]
fn a_large_drag_of_an_arc_start_keeps_the_other_arc_a_half_turn_away_without_radii() {
    // Without `radii` the second arc's start is held by its direction too.
    let mut p = pair(false, [0, 2]);
    // The start at 0 degrees, the end fixed at 90; each drag turns the
    // start by 110 to 150 degrees, never across the end.
    for degrees in [230.0, 120.0, 330.0] {
        let start = p.a[1];
        drag_and_check(&mut p, start, degrees, "start, own radius");
    }
    let mut p = pair(false, [0, 1]);
    for degrees in [225.0, 340.0, 200.0] {
        let end = p.a[2];
        drag_and_check(&mut p, end, degrees, "end, own radius");
    }
}

#[test]
fn a_dragged_centre_carries_the_turned_arc_round() {
    // The arc's centre and start fixed, its end free: dragging the
    // symmetry's centre far moves the copy, which keeps its sweep.
    let mut s = System::new();
    let o = s.add_point(0.0, 0.0);
    let a = [
        s.add_point(5.0, 5.0),
        s.add_point(7.0, 5.0),
        s.add_point(5.0, 7.0),
    ];
    let arc_a = s.add_arc(a[0], a[1], a[2]).unwrap();
    for q in a {
        s.add_constraint(FixPoint(q)).unwrap();
    }
    let b = [
        s.add_point(-5.0, -5.0),
        s.add_point(-7.0, -5.0),
        s.add_point(-5.0, -7.0),
    ];
    let arc_b = s.add_arc(b[0], b[1], b[2]).unwrap();
    s.add_constraint(SymmetricAbout {
        a: arc_a,
        b: arc_b,
        center: o,
        radii: true,
    })
    .unwrap();
    solve_ok(&mut s);
    for at in [[12.0, 9.0], [-20.0, 4.0], [3.0, -15.0]] {
        let r = s.drag(
            &[DragGoal::Point {
                point: o,
                target: at,
            }],
            &opts(),
        );
        assert!(r.is_ok(), "drag of the centre to {at:?} failed: {r:?}");
        let c = pt(&s, o);
        assert!(dist(c, at) < 1e-5, "the centre at {c:?}, not {at:?}");
        for i in 0..3 {
            let want = turned(c, pt(&s, a[i]));
            assert!(
                dist(pt(&s, b[i]), want) < 1e-5,
                "point {i} of the copy {:?}, not {want:?}",
                pt(&s, b[i])
            );
        }
        assert!((sweep(&s, a) - sweep(&s, b)).abs() < 1e-4);
    }
}
