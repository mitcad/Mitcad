// SPDX-License-Identifier: MIT
//! Symmetry about a point (mitcad#3394): `SymmetricAbout` keeps two lines,
//! circles or arcs a half turn apart about a centre point, the centre the
//! middle of each pair of their defining points, a line's ends paired as
//! they are nearest when it is added; without `radii` the radii are left to
//! other constraints. Two points are `Rotated` by pi. A moved centre carries
//! the pairs with it, and a repeated symmetry is reported redundant.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{EntityId, PointId, System};
use std::f64::consts::PI;

fn line(s: &mut System, [x1, y1, x2, y2]: [f64; 4]) -> EntityId {
    let p = s.add_point(x1, y1);
    let q = s.add_point(x2, y2);
    s.add_line(p, q).unwrap()
}

fn arc(s: &mut System, c: [f64; 2], from: [f64; 2], to: [f64; 2]) -> (EntityId, [PointId; 3]) {
    let c = s.add_point(c[0], c[1]);
    let st = s.add_point(from[0], from[1]);
    let en = s.add_point(to[0], to[1]);
    (s.add_arc(c, st, en).unwrap(), [c, st, en])
}

/// The half-turn image of `p` about `o`.
fn turned(o: [f64; 2], p: [f64; 2]) -> [f64; 2] {
    [2.0 * o[0] - p[0], 2.0 * o[1] - p[1]]
}

fn assert_at(s: &System, p: PointId, at: [f64; 2], what: &str) {
    assert!(dist(pt(s, p), at) < EPS, "{what}: {:?} vs {at:?}", pt(s, p));
}

#[test]
fn lines_circles_and_arcs_are_a_half_turn_apart_about_the_origin() {
    let mut s = System::new();
    let o = s.add_point(0.0, 0.0);
    s.add_constraint(FixPoint(o)).unwrap();
    // The second line drawn the other way round: its end pairs with the
    // first one's start.
    let la = line(&mut s, [2.0, 1.0, 6.0, 4.0]);
    let lb = line(&mut s, [-6.5, -3.8, -2.2, -0.9]);
    let ca = s.add_point(-8.0, 3.0);
    let circ_a = s.add_circle(ca, 2.0).unwrap();
    let cb = s.add_point(7.6, -3.2);
    let circ_b = s.add_circle(cb, 1.7).unwrap();
    // A quarter arc about (5, 5) from (7, 5) to (5, 7), and a rough copy
    // near its half-turn image.
    let (arc_a, _) = arc(&mut s, [5.0, 5.0], [7.0, 5.0], [5.0, 7.0]);
    let (arc_b, [bc, bs, be]) = arc(&mut s, [-5.1, -4.9], [-7.2, -5.0], [-5.0, -6.8]);
    for e in [la, circ_a, arc_a] {
        s.add_constraint(FixEntity(e)).unwrap();
    }
    for (a, b) in [(la, lb), (circ_a, circ_b), (arc_a, arc_b)] {
        s.add_constraint(SymmetricAbout {
            a,
            b,
            center: o,
            radii: true,
        })
        .unwrap();
    }
    let an = s.analyze();
    assert_eq!(an.dof, 0, "the copies are fully held");
    assert!(an.redundant.is_empty(), "{:?}", an.redundant);
    solve_ok(&mut s);
    let (p, q) = ends(&s, lb);
    assert_near(dist(p, [-6.0, -4.0]), 0.0, "the second line's start");
    assert_near(dist(q, [-2.0, -1.0]), 0.0, "the second line's end");
    assert_pt(&s, cb, 8.0, -3.0);
    assert_near(s.radius(circ_b).unwrap(), 2.0, "the turned circle's radius");
    // A half turn keeps an arc's direction: start to start, end to end.
    assert_pt(&s, bc, -5.0, -5.0);
    assert_pt(&s, bs, -7.0, -5.0);
    assert_pt(&s, be, -5.0, -7.0);
}

#[test]
fn points_follow_a_moved_centre() {
    let mut s = System::new();
    let o = s.add_point(1.0, 2.0);
    s.add_constraint(FixPoint(o)).unwrap();
    let a = s.add_point(4.0, 3.0);
    s.add_constraint(FixPoint(a)).unwrap();
    let b = s.add_point(-1.5, 0.5);
    s.add_constraint(Rotated {
        center: o,
        a,
        b,
        angle: PI,
    })
    .unwrap();
    solve_ok(&mut s);
    assert_at(
        &s,
        b,
        turned([1.0, 2.0], [4.0, 3.0]),
        "turned about the centre",
    );
    // The centre moved: the point follows.
    s.set_point(o, [-3.0, 5.0]).unwrap();
    solve_ok(&mut s);
    assert_at(
        &s,
        b,
        turned([-3.0, 5.0], [4.0, 3.0]),
        "turned about the moved centre",
    );
    assert_eq!(s.analyze().dof, 0);
}

#[test]
fn a_moved_line_carries_its_pair_with_it() {
    let mut s = System::new();
    let o = s.add_point(0.0, 0.0);
    s.add_constraint(FixPoint(o)).unwrap();
    let la = line(&mut s, [1.0, 1.0, 5.0, 2.0]);
    let lb = line(&mut s, [-1.0, -1.0, -5.0, -2.0]);
    s.add_constraint(SymmetricAbout {
        a: la,
        b: lb,
        center: o,
        radii: true,
    })
    .unwrap();
    let pa = s.entity_points(la).unwrap();
    s.add_constraint(FixPoint(pa[0])).unwrap();
    s.add_constraint(FixPoint(pa[1])).unwrap();
    s.set_point(pa[1], [3.0, 7.0]).unwrap();
    solve_ok(&mut s);
    let (p, q) = ends(&s, lb);
    assert_near(dist(p, [-1.0, -1.0]), 0.0, "start pairs with start");
    assert_near(dist(q, [-3.0, -7.0]), 0.0, "end pairs with end");
}

#[test]
fn positions_only_leave_the_radii_to_other_constraints() {
    let mut s = System::new();
    let o = s.add_point(0.0, 0.0);
    s.add_constraint(FixPoint(o)).unwrap();
    let ca = s.add_point(-8.0, 3.0);
    let circ_a = s.add_circle(ca, 2.0).unwrap();
    let cb = s.add_point(7.6, -3.2);
    let circ_b = s.add_circle(cb, 1.0).unwrap();
    let (arc_a, _) = arc(&mut s, [5.0, 5.0], [7.0, 5.0], [5.0, 7.0]);
    let (arc_b, [bc, bs, be]) = arc(&mut s, [-5.1, -4.9], [-6.1, -5.0], [-5.0, -5.8]);
    for e in [circ_a, arc_a] {
        s.add_constraint(FixEntity(e)).unwrap();
    }
    for (a, b) in [(circ_a, circ_b), (arc_a, arc_b)] {
        s.add_constraint(SymmetricAbout {
            a,
            b,
            center: o,
            radii: false,
        })
        .unwrap();
    }
    assert_eq!(s.analyze().dof, 2, "each radius stays free");
    for e in [circ_b, arc_b] {
        s.add_constraint(Radius {
            entity: e,
            value: 1.0,
        })
        .unwrap();
    }
    let an = s.analyze();
    assert_eq!(an.dof, 0);
    assert!(an.redundant.is_empty(), "{:?}", an.redundant);
    solve_ok(&mut s);
    assert_pt(&s, cb, 8.0, -3.0);
    assert_near(s.radius(circ_b).unwrap(), 1.0, "the circle's own radius");
    assert_pt(&s, bc, -5.0, -5.0);
    assert_pt(&s, bs, -6.0, -5.0);
    assert_pt(&s, be, -5.0, -6.0);
}

#[test]
fn a_repeated_symmetry_is_redundant() {
    let mut s = System::new();
    let o = s.add_point(0.0, 0.0);
    s.add_constraint(FixPoint(o)).unwrap();
    let la = line(&mut s, [1.0, 1.0, 5.0, 2.0]);
    let lb = line(&mut s, [-1.0, -1.0, -5.0, -2.0]);
    let sym = SymmetricAbout {
        a: la,
        b: lb,
        center: o,
        radii: true,
    };
    s.add_constraint(sym.clone()).unwrap();
    s.add_constraint(sym).unwrap();
    assert!(
        !s.analyze().redundant.is_empty(),
        "the second one repeats the first"
    );
}

#[test]
fn other_kinds_are_refused() {
    let mut s = System::new();
    let o = s.add_point(0.0, 0.0);
    let la = line(&mut s, [1.0, 1.0, 5.0, 2.0]);
    let c = s.add_point(-3.0, -1.0);
    let circ = s.add_circle(c, 1.0).unwrap();
    assert!(
        s.add_constraint(SymmetricAbout {
            a: la,
            b: circ,
            center: o,
            radii: true,
        })
        .is_err()
    );
}
