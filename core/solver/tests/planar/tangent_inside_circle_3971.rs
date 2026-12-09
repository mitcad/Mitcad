// SPDX-License-Identifier: MIT
//! A full circle's inside tangent distance (mitcad#3971): the side of the
//! line its cap is on, given with the constraint (`left`), holds when a
//! depth past the radius takes the centre across the line, also in a
//! system set up again from the solved positions (a sketch recomputed or
//! opened again). Without it, as stored before, the cap is taken away
//! from the centre, as mitcad#3901 left it.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{ConstraintId, PointId, System};

struct Cut {
    s: System,
    centre: PointId,
    depth: ConstraintId,
}

/// A fixed line along y = 0 running to +x (its left is +y), a circle of
/// radius 10 about `centre`, its radius and the centre's x held, and its
/// inside tangent distance `depth` with the cap's side `left`.
fn cut(centre: [f64; 2], depth: f64, left: Option<bool>) -> Cut {
    let mut s = System::new();
    let l1 = s.add_point(-30.0, 0.0);
    let l2 = s.add_point(30.0, 0.0);
    let line = s.add_line(l1, l2).unwrap();
    s.add_constraint(FixEntity(line)).unwrap();
    let a1 = s.add_point(0.0, -40.0);
    let a2 = s.add_point(0.0, 40.0);
    let axis = s.add_line(a1, a2).unwrap();
    s.add_constraint(FixEntity(axis)).unwrap();
    let c = s.add_point(centre[0], centre[1]);
    let circle = s.add_circle(c, 10.0).unwrap();
    s.add_constraint(Radius {
        entity: circle,
        value: 10.0,
    })
    .unwrap();
    s.add_constraint(PointOnCurve(c, axis)).unwrap();
    let depth = s
        .add_constraint(TangentDistance {
            circle,
            line,
            value: depth,
            far: false,
            inside: true,
            left,
        })
        .unwrap();
    Cut {
        s,
        centre: c,
        depth,
    }
}

#[test]
fn a_circle_with_its_cap_side_keeps_it_past_the_radius() {
    // The cap above the line (its left) and below it (its right): 4 deep
    // with the centre 6 across, then 15 deep, the centre 5 on the cap's
    // side.
    for (left, sign) in [(true, 1.0), (false, -1.0)] {
        let mut k = cut([0.0, -sign * 6.0], 4.0, Some(left));
        assert_near(k.s.measure(k.depth).unwrap(), 4.0, "10 - 6");
        k.s.set_dimension_value(k.depth, 15.0).unwrap();
        solve_ok(&mut k.s);
        let c = pt(&k.s, k.centre);
        assert_near(
            c[1],
            sign * 5.0,
            "the centre across the line on the cap's side",
        );
        assert_near(k.s.measure(k.depth).unwrap(), 15.0, "measured");

        // Set up again from the solved positions: the same cap, nothing
        // moves.
        let mut again = cut(c, 15.0, Some(left));
        assert_near(
            again.s.measure(again.depth).unwrap(),
            15.0,
            "measured as stored",
        );
        solve_ok(&mut again.s);
        assert_near(
            pt(&again.s, again.centre)[1],
            sign * 5.0,
            "the centre stays",
        );
        // And back within the radius on the same side.
        again.s.set_dimension_value(again.depth, 4.0).unwrap();
        solve_ok(&mut again.s);
        assert_near(pt(&again.s, again.centre)[1], -sign * 6.0, "back across");
        assert_near(again.s.measure(again.depth).unwrap(), 4.0, "measured");
    }
}

#[test]
fn a_circle_without_its_cap_side_takes_the_cap_away_from_its_centre() {
    // As a sketch stored without the side reads it: the centre 5 above the
    // line makes the cap the one below, 5 deep.
    let k = cut([0.0, 5.0], 15.0, None);
    assert_near(k.s.measure(k.depth).unwrap(), 5.0, "10 - 5 below the line");
}
