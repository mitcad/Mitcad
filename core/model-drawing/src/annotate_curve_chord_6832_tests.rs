// SPDX-License-Identifier: MIT
//! A curve that is no line and no circle drawn as the straight line between
//! its ends (mitcad#6832, [`curve_seen_as_chord`]): a corner cut round on a
//! bent flange, a quarter ellipse in the flange's plane, seen along the
//! bend. The view looks along y (its x the model's x and its y the model's
//! z). A curve that leaves its chord by more than 0.01 mm in the view, one
//! seen as a point and one that runs on past its ends are not.

use super::*;

/// The front view's projection: the model's x and z.
fn front(p: Vec3) -> P2 {
    [p[0], p[2]]
}

/// The top view's projection: the model's x and y.
fn top(p: Vec3) -> P2 {
    [p[0], p[1]]
}

/// A corner round of radius 8 seen from above, on a flange that rises 0.8
/// along x: from (10, 0, 8) round to (2, 8, 1.6), an ellipse's quarter.
fn corner() -> Vec<Vec3> {
    (0..=12)
        .map(|i| {
            let (s, c) = (f64::from(i) * PI / 24.0).sin_cos();
            let x = 10.0 - 8.0 * s;
            [x, 8.0 - 8.0 * c, 0.8 * x]
        })
        .collect()
}

/// Points along 10 mm of a curve in the view's plane that swings by `off`
/// to either side of its chord, an S.
fn swinging(off: f64) -> Vec<Vec3> {
    (0..=20)
        .map(|i| {
            let t = f64::from(i) / 20.0;
            [10.0 * t, 0.0, off * (TAU * t).sin()]
        })
        .collect()
}

#[test]
fn an_ellipse_in_a_plane_along_the_line_of_sight_is_its_chord() {
    let points = corner();
    let back: Vec<Vec3> = points.iter().rev().copied().collect();
    for points in [points, back] {
        assert!(curve_seen_as_chord(&points, front));
        // From above the same edge is round.
        assert!(!curve_seen_as_chord(&points, top));
    }
}

#[test]
fn a_curve_is_its_chord_within_the_tolerance_only() {
    assert!(curve_seen_as_chord(&swinging(0.009), front));
    assert!(!curve_seen_as_chord(&swinging(0.02), front));
    assert!(!curve_seen_as_chord(&swinging(1.0), front));
}

#[test]
fn a_curve_seen_as_a_point_or_past_its_ends_is_not_its_chord() {
    // Along the line of sight: a point.
    let along: Vec<Vec3> = (0..=4).map(|i| [3.0, f64::from(i), 5.0]).collect();
    assert!(!curve_seen_as_chord(&along, front));
    // A whole turn in a plane along the line of sight: its ends are one
    // point, the line drawn as long as the curve is wide.
    let turn = |to: f64| -> Vec<Vec3> {
        (0..=40)
            .map(|i| {
                let (s, c) = (to * f64::from(i) / 40.0).sin_cos();
                [5.0 * c, 5.0 * s, 0.0]
            })
            .collect()
    };
    assert!(!curve_seen_as_chord(&turn(TAU), front));
    // Three quarters: drawn on past its end.
    assert!(!curve_seen_as_chord(&turn(1.5 * PI), front));
    assert!(!curve_seen_as_chord(&[], front));
}
