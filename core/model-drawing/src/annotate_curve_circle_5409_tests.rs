// SPDX-License-Identifier: MIT
//! A curve that is no line and no circle seen as the circle it lies on
//! (mitcad#5409, [`curve_seen_as_circle`]): a bend's inner edge where a cut
//! wrapped over the bend meets it, a B-spline on the bend's round face of
//! radius 9 about the axis through (20, 0, 10) along y, rising along the
//! axis as it turns. The view looks along the bend (from -y, its x the
//! model's x and its y the model's z) and sees it end on as the bend's
//! quarter circle; a free-form curve on no circle keeps its chord.

use super::*;

const ORIGIN: Vec3 = [20.0, 0.0, 10.0];
const AXIS: Vec3 = [0.0, 1.0, 0.0];
const TOWARD_EYE: Vec3 = [0.0, -1.0, 0.0];

/// The front view's projection: the model's x and z.
fn front(p: Vec3) -> P2 {
    [p[0], p[2]]
}

/// Points along the bend's inner edge, from the bend's start (x 11, z 10)
/// round to its end (x 20, z 1), rising 2 mm along the axis.
fn bend_edge() -> Vec<Vec3> {
    (0..=10)
        .map(|i| {
            let s = f64::from(i) / 10.0;
            let t = PI + s * PI / 2.0;
            [20.0 + 9.0 * t.cos(), 2.0 * s, 10.0 + 9.0 * t.sin()]
        })
        .collect()
}

/// How the front view sees a curve given by its points (as an edge that is
/// no line and no circle, its ends the first and the last point) bounding
/// these round faces.
fn seen(points: &[Vec3], rounds: &[(Vec3, Vec3, f64)]) -> Seen {
    let curve =
        curve_seen_as_circle(points, rounds, TOWARD_EYE).unwrap_or_else(|| CurveGeometry::Other {
            kind: "bspline".to_owned(),
            start: points[0],
            end: points[points.len() - 1],
        });
    seen_curve(&curve, None, front, TOWARD_EYE).unwrap()
}

/// A circle seen end on: its centre, radius and arc.
fn end_on(seen: &Seen) -> (P2, f64, Option<(f64, f64)>) {
    match *seen {
        Seen::Circle {
            center,
            radius,
            end_on: true,
            arc,
            ..
        } => (center, radius, arc),
        ref other => panic!("not a circle seen end on: {other:?}"),
    }
}

#[test]
fn a_curve_on_a_round_face_seen_along_its_axis_is_the_faces_circle() {
    let rounds = [(ORIGIN, AXIS, 9.0)];
    for points in [bend_edge(), bend_edge().into_iter().rev().collect()] {
        let seen = seen(&points, &rounds);
        let (center, radius, arc) = end_on(&seen);
        // The face's own radius, its axis the centre.
        assert_eq!(radius, 9.0, "{seen:?}");
        assert!(len2(sub2(center, [20.0, 10.0])) < 1e-9, "{seen:?}");
        // A quarter round the bend's inside, not the other three.
        let (from, to) = arc.expect("an arc");
        assert!((to - from - PI / 2.0).abs() < 1e-9, "{seen:?}");
        assert!(in_sweep(-3.0 * PI / 4.0, from, to), "{seen:?}");
        assert!(!in_sweep(PI / 4.0, from, to), "{seen:?}");
        // A click beside the arc's middle finds it there.
        let middle = [20.0 - 9.0 * FRAC_1_SQRT_2, 10.0 - 9.0 * FRAC_1_SQRT_2];
        assert!(seen.distance(middle) < 1e-9, "{seen:?}");
    }
}

#[test]
fn a_closed_curve_round_a_round_face_seen_along_its_axis_is_its_whole_circle() {
    let points: Vec<Vec3> = (0..=40)
        .map(|i| {
            let t = TAU * f64::from(i) / 40.0;
            [20.0 + 9.0 * t.cos(), 3.0 * t.sin(), 10.0 + 9.0 * t.sin()]
        })
        .collect();
    let (_, radius, arc) = end_on(&seen(&points, &[(ORIGIN, AXIS, 9.0)]));
    assert_eq!(radius, 9.0);
    assert_eq!(arc, None);
}

#[test]
fn a_round_face_seen_from_the_side_gives_no_circle() {
    // The same edge seen along x: the face's axis lies across the view, and
    // the points, a quarter of a sine wave in the view, fit no circle.
    let points = bend_edge();
    let side = curve_seen_as_circle(&points, &[(ORIGIN, AXIS, 9.0)], [1.0, 0.0, 0.0]);
    assert_eq!(side, None);
}

#[test]
fn a_free_form_curve_on_no_circle_keeps_its_chord() {
    // A parabola in the view's plane, bounding no round face.
    let points: Vec<Vec3> = (0..=12)
        .map(|i| {
            let x = f64::from(i) / 4.0;
            [x, 0.0, x * x]
        })
        .collect();
    assert_eq!(curve_seen_as_circle(&points, &[], TOWARD_EYE), None);
    assert_eq!(
        seen(&points, &[]),
        Seen::Line([0.0, 0.0], [3.0, 9.0]),
        "the chord between its ends"
    );
    // Its two ends alone fit no circle either.
    let ends = [points[0], points[12]];
    assert_eq!(curve_seen_as_circle(&ends, &[], TOWARD_EYE), None);
}

#[test]
fn a_nearly_straight_curve_fits_no_circle() {
    // 10 mm of a circle of radius 10 000: within the tolerance of a line.
    let points: Vec<Vec3> = (0..=10)
        .map(|i| {
            let t = f64::from(i) * 1e-4;
            [1e4 * t.sin(), 0.0, 1e4 * (1.0 - t.cos())]
        })
        .collect();
    assert_eq!(curve_seen_as_circle(&points, &[], TOWARD_EYE), None);
}

#[test]
fn a_curve_on_no_round_face_whose_points_fit_a_circle_is_that_circle() {
    // A third of a circle of radius 5 about (2, 0, 3), its points at
    // several depths along the eye, bounding no round face; and the same
    // beside a round face of another radius, whose circle it misses.
    let points: Vec<Vec3> = (0..=12)
        .map(|i| {
            let t = 0.5 + f64::from(i) / 12.0 * TAU / 3.0;
            [2.0 + 5.0 * t.cos(), 0.1 * f64::from(i), 3.0 + 5.0 * t.sin()]
        })
        .collect();
    for rounds in [vec![], vec![([2.0, 0.0, 3.0], AXIS, 9.0)]] {
        let seen = seen(&points, &rounds);
        let (center, radius, arc) = end_on(&seen);
        assert!((radius - 5.0).abs() < 1e-6, "{seen:?}");
        assert!(len2(sub2(center, [2.0, 3.0])) < 1e-6, "{seen:?}");
        let (from, to) = arc.expect("an arc");
        assert!((to - from - TAU / 3.0).abs() < 1e-6, "{seen:?}");
    }
}

/// The edge of a hole of radius 4.5 where it leaves through a round of
/// radius 10 about the axis along y through (30, 0, 20), square to it and
/// halfway along the round (mitcad#6952): closed, from its point at the
/// angle `from` round the hole.
fn notch_edge(from: f64) -> Vec<Vec3> {
    (0..=60)
        .map(|i| {
            let a = from + TAU * f64::from(i) / 60.0;
            let across = 4.5 * a.cos();
            let along = (100.0 - across * across).sqrt();
            [
                30.0 + (along + across) * FRAC_1_SQRT_2,
                15.0 + 4.5 * a.sin(),
                20.0 + (along - across) * FRAC_1_SQRT_2,
            ]
        })
        .collect()
}

#[test]
fn a_closed_curve_out_and_back_over_a_round_is_the_arc_it_covers() {
    let round = ([30.0, 0.0, 20.0], AXIS, 10.0);
    // Wherever the edge starts, and whether the round's own circle or the
    // one its points fit is taken.
    for from in [0.0, 0.7, 2.9] {
        for rounds in [vec![round], vec![]] {
            let points = notch_edge(from);
            let seen = seen(&points, &rounds);
            let (center, radius, arc) = end_on(&seen);
            assert!((radius - 10.0).abs() < 1e-6, "{seen:?}");
            assert!(len2(sub2(center, [30.0, 20.0])) < 1e-6, "{seen:?}");
            // About 45 degrees, asin(0.45) to either side (the points'
            // steps miss the ends a little).
            let (start, end) = arc.expect("an arc");
            let half = 0.45_f64.asin();
            assert!((end - start - 2.0 * half).abs() < 5e-3, "{seen:?}");
            let middle = ((start + end) / 2.0 - PI / 4.0).rem_euclid(TAU);
            assert!(middle.min(TAU - middle) < 5e-3, "{seen:?}");
            // Picked on the notch, not where the rest of the circle runs.
            let on = |a: f64| [30.0 + 10.0 * a.cos(), 20.0 + 10.0 * a.sin()];
            assert!(seen.distance(on(PI / 4.0)) < 1e-6, "{seen:?}");
            assert!(seen.distance(on(PI)) > 5.0, "{seen:?}");
        }
    }
}
