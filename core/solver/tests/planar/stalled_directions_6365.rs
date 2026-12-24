// SPDX-License-Identifier: MIT
//! Perpendicular between parallel lines, and Parallel between perpendicular
//! ones (mitcad#6365): the equation has no slope to turn a line by there, so
//! that a line beside a fixed one was refused, or shrank to a point when it
//! was the second pick. One line is turned a quarter turn first; a
//! direction constraint that keeps it from turning is named in the conflict.

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{ConstraintId, EntityId, PointId, SolveStatus, System};

/// A fixed horizontal line from (0, 40) to (60, 40) with its fixes.
fn fixed_edge(s: &mut System) -> (EntityId, [ConstraintId; 2]) {
    let (a, b) = (s.add_point(0.0, 40.0), s.add_point(60.0, 40.0));
    let edge = s.add_line(a, b).unwrap();
    let fixes = [a, b].map(|p| s.add_constraint(FixPoint(p)).unwrap());
    (edge, fixes)
}

fn line(s: &mut System, a: [f64; 2], b: [f64; 2]) -> (EntityId, PointId, PointId) {
    let (p, q) = (s.add_point(a[0], a[1]), s.add_point(b[0], b[1]));
    (s.add_line(p, q).unwrap(), p, q)
}

#[test]
fn a_line_parallel_to_a_fixed_one_turns_perpendicular_about_its_middle() {
    for edge_first in [false, true] {
        let mut s = System::new();
        let (edge, _) = fixed_edge(&mut s);
        let (l, p, q) = line(&mut s, [10.0, 12.0], [24.0, 12.0]);
        let picks = if edge_first { (edge, l) } else { (l, edge) };
        s.add_constraint(Perpendicular(picks.0, picks.1)).unwrap();
        let r = solve_ok(&mut s);
        assert!(r.degenerate.is_empty(), "{r:?}");
        assert_pt(&s, p, 17.0, 5.0);
        assert_pt(&s, q, 17.0, 19.0);
        // It stays there when solved again.
        solve_ok(&mut s);
        assert_pt(&s, p, 17.0, 5.0);
    }
}

#[test]
fn a_line_perpendicular_to_a_fixed_one_turns_parallel() {
    for edge_first in [false, true] {
        let mut s = System::new();
        let (edge, _) = fixed_edge(&mut s);
        let (l, p, q) = line(&mut s, [17.0, 5.0], [17.0, 19.0]);
        let picks = if edge_first { (edge, l) } else { (l, edge) };
        s.add_constraint(Parallel(picks.0, picks.1)).unwrap();
        solve_ok(&mut s);
        assert_pt(&s, p, 24.0, 12.0);
        assert_pt(&s, q, 10.0, 12.0);
    }
}

#[test]
fn a_line_with_a_fixed_end_turns_about_it() {
    let mut s = System::new();
    let (edge, _) = fixed_edge(&mut s);
    let (l, p, q) = line(&mut s, [10.0, 12.0], [24.0, 12.0]);
    s.add_constraint(FixPoint(p)).unwrap();
    s.add_constraint(Perpendicular(l, edge)).unwrap();
    solve_ok(&mut s);
    assert_pt(&s, p, 10.0, 12.0);
    assert_pt(&s, q, 10.0, 26.0);
}

#[test]
fn two_free_parallel_lines_keep_their_lengths() {
    let mut s = System::new();
    let (a, ..) = line(&mut s, [0.0, 0.0], [10.0, 0.0]);
    let (b, ..) = line(&mut s, [0.0, 5.0], [20.0, 5.0]);
    s.add_constraint(Perpendicular(a, b)).unwrap();
    let r = solve_ok(&mut s);
    assert!(r.degenerate.is_empty(), "{r:?}");
    assert_near(line_len(&s, a), 10.0, "the first line");
    assert_near(line_len(&s, b), 20.0, "the second line");
    assert_near(
        (line_angle(&s, a) - line_angle(&s, b)).cos(),
        0.0,
        "the angle between them",
    );
}

#[test]
fn the_horizontal_that_keeps_a_line_from_turning_is_in_the_conflict() {
    for edge_first in [false, true] {
        let mut s = System::new();
        let (edge, fixes) = fixed_edge(&mut s);
        let (l, p, q) = line(&mut s, [10.0, 12.0], [24.0, 12.0]);
        let h = s.add_constraint(Horizontal(l)).unwrap();
        solve_ok(&mut s);
        let picks = if edge_first { (edge, l) } else { (l, edge) };
        let k = s.add_constraint(Perpendicular(picks.0, picks.1)).unwrap();
        let r = s.solve(&opts());
        assert_eq!(r.status, SolveStatus::Conflicting, "{r:?}");
        assert_eq!(r.conflicting(), vec![fixes[0], fixes[1], h, k]);
        assert_pt(&s, p, 10.0, 12.0);
        assert_pt(&s, q, 24.0, 12.0);

        // Without it the line turns.
        s.remove_constraint(h).unwrap();
        solve_ok(&mut s);
        assert_pt(&s, p, 17.0, 5.0);
        assert_pt(&s, q, 17.0, 19.0);
    }
}
