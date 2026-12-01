// SPDX-License-Identifier: MIT
//! Radial rows of sketch circular patterns (mitcad#2693): `MovedOut`
//! places a copy turned about a centre and moved outward along the line
//! from the centre through the middle of the source's points, and
//! `TurnedVector` keeps the copy's other points next to it as the source's
//! are. The copies follow the source and the centre, keep their size, and
//! add no freedom.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{PointId, System};
use std::f64::consts::FRAC_PI_4;

fn turn(p: [f64; 2], angle: f64) -> [f64; 2] {
    let (s, c) = angle.sin_cos();
    [c * p[0] - s * p[1], s * p[0] + c * p[1]]
}

fn assert_at(s: &System, p: PointId, want: [f64; 2]) {
    assert_pt(s, p, want[0], want[1]);
}

#[test]
fn a_circle_moved_out_keeps_its_size_on_the_line_from_the_centre() {
    let mut s = System::new();
    let center = s.add_point(0.0, 0.0);
    s.add_constraint(FixPoint(center)).unwrap();
    let k = s.add_point(20.0, 0.0);
    let circle = s.add_circle(k, 2.0).unwrap();
    // The copy two rows out and turned by 45 degrees, roughly placed.
    let k2 = s.add_point(20.0, 21.0);
    let circle2 = s.add_circle(k2, 2.6).unwrap();
    s.add_constraint(MovedOut {
        center,
        a: k,
        b: k2,
        angle: FRAC_PI_4,
        distance: 10.0,
        middle: vec![k],
    })
    .unwrap();
    s.add_constraint(EqualSize(circle, circle2)).unwrap();
    solve_ok(&mut s);
    // The original is free, so the solve moves it as well as the copy (as
    // little as possible in all): the copy is checked against where the
    // original ended up, 10 mm farther out along its line from the centre
    // and turned by 45 degrees.
    let at = pt(&s, k);
    let r = at[0].hypot(at[1]);
    let out = [at[0] * (r + 10.0) / r, at[1] * (r + 10.0) / r];
    assert_at(&s, k2, turn(out, FRAC_PI_4));
    assert_near(
        s.radius(circle2).unwrap(),
        s.radius(circle).unwrap(),
        "the copy's radius",
    );
    let an = s.analyze();
    assert_eq!(an.dof, 3, "only the original circle is free");
    assert!(an.redundant.is_empty(), "{:?}", an.redundant);
    // The original turns about the centre: the row turns with it.
    s.add_constraint(Distance {
        a: center,
        b: k,
        value: 25.0,
    })
    .unwrap();
    s.add_constraint(VerticalPoints(center, k)).unwrap();
    solve_ok(&mut s);
    let at = pt(&s, k);
    assert!(
        at[0].abs() < EPS && (at[1].abs() - 25.0).abs() < EPS,
        "{at:?}"
    );
    let want = turn([0.0, 35.0 * at[1].signum()], FRAC_PI_4);
    assert_at(&s, k2, want);
}

#[test]
fn the_other_points_of_a_copy_keep_their_places_next_to_the_first() {
    let mut s = System::new();
    let center = s.add_point(1.0, 1.0);
    s.add_constraint(FixPoint(center)).unwrap();
    // A line from (11, 1) to (11, 5): its middle is 10 mm right of and
    // 2 mm above the centre.
    let (a1, a2) = (s.add_point(11.0, 1.0), s.add_point(11.0, 5.0));
    s.add_line(a1, a2).unwrap();
    s.add_constraint(FixPoint(a1)).unwrap();
    s.add_constraint(FixPoint(a2)).unwrap();
    let (b1, b2) = (s.add_point(15.0, 3.0), s.add_point(14.0, 8.0));
    s.add_line(b1, b2).unwrap();
    s.add_constraint(MovedOut {
        center,
        a: a1,
        b: b1,
        angle: 0.0,
        distance: 5.0,
        middle: vec![a1, a2],
    })
    .unwrap();
    s.add_constraint(TurnedVector {
        a0: a1,
        a: a2,
        b0: b1,
        b: b2,
        angle: 0.0,
    })
    .unwrap();
    solve_ok(&mut s);
    let len = 10f64.hypot(2.0);
    let out = [5.0 * 10.0 / len, 5.0 * 2.0 / len];
    assert_at(&s, b1, [11.0 + out[0], 1.0 + out[1]]);
    assert_at(&s, b2, [11.0 + out[0], 5.0 + out[1]]);
    let an = s.analyze();
    assert_eq!(an.dof, 0);
    assert!(an.redundant.is_empty(), "{:?}", an.redundant);
}

#[test]
fn a_middle_at_the_centre_is_refused() {
    let mut s = System::new();
    let center = s.add_point(0.0, 0.0);
    let a = s.add_point(0.0, 0.0);
    let b = s.add_point(5.0, 0.0);
    assert!(
        s.add_constraint(MovedOut {
            center,
            a,
            b,
            angle: 0.0,
            distance: 5.0,
            middle: vec![a],
        })
        .is_err()
    );
    assert!(
        s.add_constraint(MovedOut {
            center,
            a,
            b,
            angle: 0.0,
            distance: 5.0,
            middle: Vec::new(),
        })
        .is_err()
    );
}
