// SPDX-License-Identifier: MIT
//! A tangent distance to a line that cuts the circle (mitcad#3901): with
//! `inside`, the depth of the cap across the line, the radius minus the
//! centre's distance. An arc whose ends are held on a fixed line,
//! symmetric about a fixed vertical axis, 50 apart, takes its radius from
//! that depth: 10 gives 36.25 and no freedom left; other depths keep the
//! span and the arc's side, also past the radius, where the centre goes
//! across the line, and a system set up again from the solved positions
//! (a reopened sketch) keeps the side.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{ConstraintId, EntityId, PointId, System};

struct Chord {
    s: System,
    arc: EntityId,
    centre: PointId,
    start: PointId,
    end: PointId,
    depth: ConstraintId,
}

/// The chord along y = 0 and the arc over it (under it when `below`),
/// drawn from the positions given (the right end first, the centre and the
/// ends as `[right, left]`); `depth` its inside
/// tangent distance.
fn chord(below: bool, centre: [f64; 2], ends: [[f64; 2]; 2], depth: f64) -> Chord {
    let mut s = System::new();
    let l1 = s.add_point(-60.0, 0.0);
    let l2 = s.add_point(60.0, 0.0);
    let line = s.add_line(l1, l2).unwrap();
    s.add_constraint(FixEntity(line)).unwrap();
    let a1 = s.add_point(0.0, -80.0);
    let a2 = s.add_point(0.0, 80.0);
    let axis = s.add_line(a1, a2).unwrap();
    s.add_constraint(FixEntity(axis)).unwrap();
    let c = s.add_point(centre[0], centre[1]);
    // Counter-clockwise: from the right end over the top, or from the
    // left end under the bottom.
    let (first, second) = if below {
        (ends[1], ends[0])
    } else {
        (ends[0], ends[1])
    };
    let start = s.add_point(first[0], first[1]);
    let end = s.add_point(second[0], second[1]);
    let arc = s.add_arc(c, start, end).unwrap();
    s.add_constraint(PointOnCurve(start, line)).unwrap();
    s.add_constraint(SymmetricPoints {
        a: start,
        b: end,
        axis,
    })
    .unwrap();
    s.add_constraint(Distance {
        a: start,
        b: end,
        value: 50.0,
    })
    .unwrap();
    let depth = s
        .add_constraint(TangentDistance {
            circle: arc,
            line,
            value: depth,
            far: false,
            inside: true,
            left: None,
        })
        .unwrap();
    Chord {
        s,
        arc,
        centre: c,
        start,
        end,
        depth,
    }
}

/// The radius a depth `h` over a span of 50 makes.
fn radius_of(h: f64) -> f64 {
    (25.0 * 25.0 + h * h) / (2.0 * h)
}

fn assert_chord(k: &Chord, below: bool, h: f64) {
    let sign = if below { -1.0 } else { 1.0 };
    let r = radius_of(h);
    assert_near(k.s.radius(k.arc).unwrap(), r, "the radius");
    let c = pt(&k.s, k.centre);
    assert_near(c[0], 0.0, "the centre on the axis");
    assert_near(c[1], sign * (h - r), "the centre");
    let (a, b) = (pt(&k.s, k.start), pt(&k.s, k.end));
    assert_near(a[1], 0.0, "the start on the line");
    assert_near(b[1], 0.0, "the end on the line");
    assert_near(dist(a, b), 50.0, "the span");
    assert_near(k.s.measure(k.depth).unwrap(), h, "the measured depth");
}

#[test]
fn a_depth_from_the_chord_sets_the_radius_with_no_freedom_left() {
    for below in [false, true] {
        let sign = if below { -1.0 } else { 1.0 };
        // Drawn as a person leaves it: a little off, the centre 20 from
        // the line on the other side.
        let mut k = chord(
            below,
            [0.0, -sign * 20.0],
            [[24.0, sign * 0.5], [-26.0, 0.0]],
            10.0,
        );
        solve_ok(&mut k.s);
        assert_chord(&k, below, 10.0);
        assert_near(k.s.radius(k.arc).unwrap(), 36.25, "the reported radius");
        let an = k.s.analyze();
        assert_eq!(an.dof, 0, "below {below}: nothing left free");
        assert!(an.conflicts.is_empty(), "{:?}", an.conflicts);
        // Other depths: smaller, and past the radius, where the centre is
        // across the line too, and back.
        for h in [15.0, 5.0, 25.0, 30.0, 40.0, 12.0] {
            k.s.set_dimension_value(k.depth, h).unwrap();
            solve_ok(&mut k.s);
            assert_chord(&k, below, h);
        }
    }
}

#[test]
fn set_up_again_from_its_positions_the_depth_keeps_the_side() {
    // A depth of 30 over 50 has the centre across the line on the arc's
    // side: a system made again from the solved positions (the sketch
    // opened again) measures the same cap and moves nothing.
    for below in [false, true] {
        let sign = if below { -1.0 } else { 1.0 };
        let mut k = chord(
            below,
            [0.0, -sign * 20.0],
            [[25.0, 0.0], [-25.0, 0.0]],
            30.0,
        );
        solve_ok(&mut k.s);
        assert_chord(&k, below, 30.0);
        let c = pt(&k.s, k.centre);
        let (a, b) = (pt(&k.s, k.start), pt(&k.s, k.end));
        let (right, left) = if below { (b, a) } else { (a, b) };
        let mut again = chord(below, c, [right, left], 30.0);
        assert_near(
            again.s.measure(again.depth).unwrap(),
            30.0,
            "measured as stored",
        );
        solve_ok(&mut again.s);
        assert_chord(&again, below, 30.0);
        assert_near(pt(&again.s, again.centre)[1], c[1], "the centre stays");
    }
}

#[test]
fn a_circle_cut_by_a_line_takes_the_cap_away_from_its_centre() {
    // A fixed line along y = 0 and a circle of radius 10 about (0, -6): the
    // cap above the line is 4 deep; 7 moves the centre to -3.
    let mut s = System::new();
    let l1 = s.add_point(-30.0, 0.0);
    let l2 = s.add_point(30.0, 0.0);
    let line = s.add_line(l1, l2).unwrap();
    s.add_constraint(FixEntity(line)).unwrap();
    let c = s.add_point(0.0, -6.0);
    let circle = s.add_circle(c, 10.0).unwrap();
    s.add_constraint(Radius {
        entity: circle,
        value: 10.0,
    })
    .unwrap();
    let depth = s
        .add_constraint(TangentDistance {
            circle,
            line,
            value: 4.0,
            far: false,
            inside: true,
            left: None,
        })
        .unwrap();
    assert_near(s.measure(depth).unwrap(), 4.0, "10 - 6");
    s.set_dimension_value(depth, 7.0).unwrap();
    solve_ok(&mut s);
    assert_near(pt(&s, c)[1], -3.0, "10 - 7 below the line");
    assert_near(s.measure(depth).unwrap(), 7.0, "measured");
    // Not negative.
    assert!(s.set_dimension_value(depth, -1.0).is_err());
}
