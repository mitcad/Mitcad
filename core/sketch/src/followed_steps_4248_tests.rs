// SPDX-License-Identifier: MIT
//! A linked projection that moved far in a sketch with a short aligned
//! distance is solved in the steps of the sketch's size first, as up to
//! 0.84 (mitcad#4248, GitHub mitcad/Mitcad#1475). The finer steps of
//! mitcad#3766 (a step less than half the shortest aligned distance) are
//! taken only when those turn such a distance round
//! (`followed_point_distance_3766_tests`). A reported design's sketch on a
//! face followed a 5 mm move with a 0.2 mm distance in it; 0.85 solved it
//! in 16 steps instead of one, which ended a few millionths of a millimetre
//! elsewhere (its projected geometry was not exact), a sweep of its profile
//! then joined a 0.2 mm side face into its neighbour, and nine later
//! features failed.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::geometry::dist;
use crate::ids::FeatureUid;
use crate::parameters::Parameters;
use crate::project::{FollowSteps, follow_steps, solve_followed};
use crate::values::ValueInput;

/// The stored sketch, its projection moved 5 mm across its line, and the
/// free point held 0.2 mm from the line's start: (stored, followed, point,
/// parameters).
fn moved_across() -> (SketchDef, SketchDef, EntityUid, Parameters) {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Sketch78");
    // The sketch spans 72 mm (its origin and a far corner among its points),
    // so a tenth of it is more than the move.
    let origin = edit.add_point([0.0, 0.0]);
    let corner = edit.add_point([60.0, 40.0]);
    let (start, end) = (edit.add_point([30.0, 20.0]), edit.add_point([32.0, 20.0]));
    let line = edit.add_curve(EntityKind::Line {
        start,
        end,
        centerline: false,
    });
    let point = edit.add_point([29.8, 20.0]);
    let drawn = edit.add_curve(EntityKind::Line {
        start: point,
        end: start,
        centerline: false,
    });
    edit.add_constraint(ConstraintKind::Horizontal { line: drawn });
    edit.add_dimension(
        DimensionKind::Distance {
            a: crate::Ref::Point(start),
            b: crate::Ref::Point(point),
        },
        Some(&ValueInput::Number(0.2)),
        false,
        None,
    )
    .unwrap();
    let mut stored = edit.def.clone();
    // The corners and the projected line are fixed, as a projection's are.
    for e in &mut stored.entities {
        if [origin, corner, start, end, line].contains(&e.id) {
            e.fixed = true;
        }
    }
    // The projection followed its source 5 mm across the line.
    let mut followed = stored.clone();
    for e in &mut followed.entities {
        if (e.id == start || e.id == end)
            && let EntityKind::Point { at } = &mut e.kind
        {
            at[1] += 5.0;
        }
    }
    (stored, followed, point, params)
}

#[test]
fn a_far_move_with_a_short_distance_is_counted_both_ways() {
    let (stored, followed, _, _) = moved_across();
    assert_eq!(
        follow_steps(&stored, &followed),
        FollowSteps {
            by_size: 1,
            by_reach: 16,
        }
    );
}

#[test]
fn a_far_move_that_keeps_a_short_distance_round_is_solved_as_up_to_0_84() {
    let (stored, followed, point, params) = moved_across();
    let solved = solve_followed(
        &stored,
        &followed,
        &mut |id| params.value(id).ok_or_else(String::new),
        &|id| params.name(id),
    )
    .unwrap_or_else(|e| panic!("{}", e.message));
    let at = solved.points[&point];
    assert!(dist(at, [29.8, 25.0]) < 1e-9, "{at:?}");
    // One solve from the moved projection, as the steps of the sketch's
    // size alone take it: not the 16 steps of the short distance.
    let once = followed
        .solve_oriented(
            &mut |id| params.value(id).ok_or_else(String::new),
            &|id| params.name(id),
            &stored.entities,
        )
        .unwrap_or_else(|e| panic!("{}", e.message));
    for (id, p) in &once.points {
        let q = solved.points[id];
        assert!(dist(*p, q) < 1e-12, "{id:?}: {q:?}, one solve {p:?}");
    }
}
