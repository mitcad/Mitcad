// SPDX-License-Identifier: MIT
//! An arc's sweep (mitcad#3389): `ArcSweep` holds the angle from the arc's
//! start to its end, counter-clockwise, anywhere in `(0, 2 pi)`, takes one
//! degree of freedom away, measures what it holds, follows a changed value
//! across 180 degrees in either direction and refuses a value outside its
//! range.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{EntityId, PointId, System};
use std::f64::consts::{PI, TAU};

/// An arc about a fixed centre at the origin from a fixed start (10, 0) to
/// an end drawn at a quarter turn: only the end is free.
fn arc() -> (System, EntityId, PointId) {
    let mut s = System::new();
    let c = s.add_point(0.0, 0.0);
    let st = s.add_point(10.0, 0.0);
    let en = s.add_point(0.0, 10.0);
    let arc = s.add_arc(c, st, en).unwrap();
    s.add_constraint(FixPoint(c)).unwrap();
    s.add_constraint(FixPoint(st)).unwrap();
    (s, arc, en)
}

fn assert_end(s: &System, en: PointId, sweep: f64) {
    assert_pt(s, en, 10.0 * sweep.cos(), 10.0 * sweep.sin());
}

#[test]
fn a_sweep_holds_the_end_also_at_180_degrees_and_more() {
    for degrees in [1.0_f64, 90.0, 179.0, 180.0, 181.0, 270.0, 359.0] {
        let (mut s, arc, en) = arc();
        assert_eq!(s.analyze().dof, 1, "the end is free on its circle");
        let value = degrees.to_radians();
        let sweep = s.add_constraint(ArcSweep { arc, value }).unwrap();
        solve_ok(&mut s);
        assert_end(&s, en, value);
        assert_near(s.measure(sweep).unwrap(), value, "the measured sweep");
        let an = s.analyze();
        assert_eq!(an.dof, 0, "{degrees}: the sweep takes the end's freedom");
        assert!(an.redundant.is_empty(), "{degrees}: {:?}", an.redundant);
        assert!(an.conflicts.is_empty(), "{degrees}: {:?}", an.conflicts);
    }
}

#[test]
fn a_changed_sweep_crosses_180_degrees_both_ways() {
    let (mut s, arc, en) = arc();
    let sweep = s
        .add_constraint(ArcSweep {
            arc,
            value: PI / 2.0,
        })
        .unwrap();
    solve_ok(&mut s);
    for degrees in [270.0_f64, 100.0, 359.0, 10.0, 200.0, 45.0] {
        let value = degrees.to_radians();
        s.set_dimension_value(sweep, value).unwrap();
        solve_ok(&mut s);
        assert_end(&s, en, value);
        assert_near(s.measure(sweep).unwrap(), value, "the measured sweep");
    }
}

#[test]
fn a_sweep_with_a_radius_leaves_the_arc_free_to_turn_only() {
    let mut s = System::new();
    let c = s.add_point(0.0, 0.0);
    let st = s.add_point(8.0, 1.0);
    let en = s.add_point(-1.0, -8.0);
    let arc = s.add_arc(c, st, en).unwrap();
    s.add_constraint(FixPoint(c)).unwrap();
    s.add_constraint(Radius {
        entity: arc,
        value: 12.0,
    })
    .unwrap();
    let sweep = s
        .add_constraint(ArcSweep {
            arc,
            value: 1.5 * PI,
        })
        .unwrap();
    solve_ok(&mut s);
    assert_near(s.radius(arc).unwrap(), 12.0, "radius");
    assert_near(s.measure(sweep).unwrap(), 1.5 * PI, "sweep");
    // Its turn about the centre is left.
    assert_eq!(s.analyze().dof, 1);
}

#[test]
fn a_sweep_outside_0_to_2_pi_is_refused() {
    for value in [0.0, -0.5, TAU, 7.0] {
        let (mut s, arc, _) = arc();
        assert!(
            s.add_constraint(ArcSweep { arc, value }).is_err(),
            "{value} refused"
        );
    }
    let (mut s, arc, _) = arc();
    let sweep = s.add_constraint(ArcSweep { arc, value: 1.0 }).unwrap();
    assert!(s.set_dimension_value(sweep, TAU).is_err());
    // Only an arc has a sweep.
    let mut s = System::new();
    let a = s.add_point(0.0, 0.0);
    let b = s.add_point(5.0, 0.0);
    let line = s.add_line(a, b).unwrap();
    assert!(
        s.add_constraint(ArcSweep {
            arc: line,
            value: 1.0
        })
        .is_err()
    );
}
