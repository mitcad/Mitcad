// SPDX-License-Identifier: MIT
//! Curves in space (mitcad#6979): where a line, an arc and a spline meet,
//! what only seems to cross, touching and overlapping curves, a spline's
//! piece and its extension along its end.

use std::f64::consts::{FRAC_PI_2, TAU};

use mitcad_vec3::distance;

use crate::space_curve::{SpaceCurve, SpaceSpline, meets};

const REACH: f64 = 1e-5;

fn line(a: [f64; 3], b: [f64; 3]) -> SpaceCurve {
    SpaceCurve::Line { a, b }
}

/// About Z at `center`, from `start` to `end` (radians).
fn arc(center: [f64; 3], radius: f64, start: f64, end: f64) -> SpaceCurve {
    SpaceCurve::Round {
        center,
        x: [1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
        axis: [0.0, 0.0, 1.0],
        major: radius,
        minor: radius,
        rise: 0.0,
        start,
        end,
        closed: (end - start - TAU).abs() < 1e-12,
    }
}

/// A cubic with a pole off every frame plane.
fn cubic() -> SpaceSpline {
    SpaceSpline::new(
        3,
        &[
            [0.0, 0.0, 0.0],
            [10.0, 20.0, 5.0],
            [20.0, -10.0, 15.0],
            [30.0, 10.0, 10.0],
            [40.0, 0.0, 0.0],
        ],
        &[],
        &[0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0],
    )
    .unwrap()
}

#[test]
fn lines_meet_only_where_they_cross_in_space() {
    let a = line([0.0, 0.0, 3.0], [10.0, 0.0, 3.0]);
    let hits = meets(&a, &line([4.0, -5.0, 3.0], [4.0, 5.0, 3.0]), REACH);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!((hits[0].ta - 0.4).abs() < 1e-9 && (hits[0].tb - 0.5).abs() < 1e-9);
    // The same seen from above, 0.01 mm over it.
    assert!(meets(&a, &line([4.0, -5.0, 3.01], [4.0, 5.0, 3.01]), REACH).is_empty());
    // End to end, and past the end.
    assert_eq!(
        meets(&a, &line([10.0, 0.0, 3.0], [10.0, 5.0, 8.0]), REACH).len(),
        1
    );
    assert!(meets(&a, &line([10.1, 0.0, 3.0], [10.1, 5.0, 8.0]), REACH).is_empty());
}

#[test]
fn a_circle_is_cut_twice_and_touched_once() {
    let circle = arc([0.0, 0.0, 0.0], 5.0, 0.0, TAU);
    let through = meets(&circle, &line([-9.0, 3.0, 0.0], [9.0, 3.0, 0.0]), REACH);
    assert_eq!(through.len(), 2, "{through:?}");
    for hit in &through {
        assert!(hit.gap <= 1e-9);
        assert!((circle.point(hit.ta)[1] - 3.0).abs() <= 1e-9);
    }
    // Through the circle's plane at one place on it.
    let across = meets(&circle, &line([5.0, 0.0, -4.0], [5.0, 0.0, 4.0]), REACH);
    assert_eq!(across.len(), 1, "{across:?}");
    let touching = meets(&circle, &line([-9.0, 5.0, 0.0], [9.0, 5.0, 0.0]), REACH);
    assert_eq!(touching.len(), 1, "{touching:?}");
    assert!((circle.closest([0.0, 7.0, 1.0]).0 - FRAC_PI_2).abs() < 1e-6);
}

#[test]
fn curves_that_lie_on_each_other_meet_nowhere_along_it() {
    let a = line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]);
    assert!(meets(&a, &line([4.0, 0.0, 0.0], [15.0, 0.0, 0.0]), REACH).is_empty());
    let circle = arc([0.0, 0.0, 0.0], 5.0, 0.0, TAU);
    assert!(meets(&arc([0.0, 0.0, 0.0], 5.0, 0.5, 2.0), &circle, REACH).is_empty());
}

#[test]
fn a_line_through_a_spline_meets_it_there() {
    let spline = SpaceCurve::Spline(cubic());
    let at = spline.point(0.3);
    let cutting = line(
        [at[0] - 3.0, at[1] - 2.0, at[2] + 6.0],
        [at[0] + 3.0, at[1] + 2.0, at[2] - 6.0],
    );
    let hits = meets(&spline, &cutting, REACH);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!((hits[0].ta - 0.3).abs() < 1e-7, "{hits:?}");
}

#[test]
fn a_splines_piece_lies_on_it_and_keeps_the_poles_away_from_the_cut() {
    let spline = cubic();
    let whole = SpaceCurve::Spline(spline.clone());
    let piece = spline.piece(0.0, 0.7).unwrap();
    assert_eq!(piece.poles()[..2], spline.poles()[..2]);
    let part = SpaceCurve::Spline(piece);
    for k in 0..=20 {
        let t = 0.7 * f64::from(k) / 20.0;
        assert!(distance(part.point(t), whole.point(t)) < 1e-12);
    }
}

#[test]
fn a_spline_extended_along_its_end_stays_itself_and_ends_smoothly() {
    let whole = SpaceCurve::Spline(cubic());
    for at_start in [false, true] {
        let (end, along) = whole.eval(if at_start { 0.0 } else { 1.0 });
        let sign = if at_start { -0.2 } else { 0.2 };
        let to = [0, 1, 2].map(|k| end[k] + sign * along[k]);
        let longer = SpaceCurve::Spline(cubic().with_line(at_start, to).unwrap());
        let (lo, hi) = longer.domain();
        let reached = longer.point(if at_start { lo } else { hi });
        assert!(distance(reached, to) < 1e-9, "{reached:?} {to:?}");
        for k in 0..=20 {
            let p = whole.point(f64::from(k) / 20.0);
            assert!(longer.closest(p).1 < 1e-7);
        }
        // Halfway along the new piece it is on the straight line.
        let middle = [0, 1, 2].map(|k| 0.5 * (end[k] + to[k]));
        assert!(longer.closest(middle).1 < 1e-7);
    }
}
