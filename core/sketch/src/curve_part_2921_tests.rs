// SPDX-License-Identifier: MIT
//! A projection of a part of its source curve (mitcad#2921,
//! [`Projection::part`]): [`curve_part`] cuts a line, a conic and a
//! B-spline in space between fractions of their parameter range, the
//! B-spline's piece passing through the same points at the same
//! parameters; a projection with a part reads from and to its file form.

use crate::Projection;
use crate::geometry::{Curve2, dist};
use crate::kernel::Curve3;
use crate::profile::SketchFrame;
use crate::project::{Projected, curve_part, project};

/// The curve seen from above (x, y) and from the front (x, -z).
fn seen(curve: &Curve3) -> (Curve2, Curve2) {
    let front = SketchFrame {
        origin: [0.0; 3],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 0.0, -1.0],
    };
    let one = |frame: &SketchFrame| match project(std::slice::from_ref(curve), frame).pop() {
        Some(Projected::Curve(c)) => c,
        other => panic!("{other:?}"),
    };
    (one(&SketchFrame::XY), one(&front))
}

#[test]
fn a_b_spline_s_part_passes_through_its_points() {
    // A cubic in space of three spans, rational.
    let whole = Curve3::BSpline {
        degree: 3,
        poles: vec![
            [0.0, 0.0, 0.0],
            [1.0, 2.0, 0.5],
            [2.0, -1.0, 1.0],
            [3.0, 1.5, 0.2],
            [4.0, 0.0, -0.4],
            [5.0, 1.0, 0.0],
        ],
        weights: vec![1.0, 0.8, 1.2, 1.0, 0.9, 1.0],
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.5, 4.0, 4.0, 4.0, 4.0],
    };
    let part = curve_part(&whole, [0.2, 0.75]).unwrap();
    let Curve3::BSpline { degree, knots, .. } = &part else {
        panic!("{part:?}");
    };
    assert_eq!(*degree, 3);
    // From 0.8 to 3.0 of the whole's 0 to 4.
    let (first, last) = (knots[3], knots[knots.len() - 4]);
    assert!(
        (first - 0.8).abs() < 1e-12 && (last - 3.0).abs() < 1e-12,
        "{knots:?}"
    );
    let (top, front) = seen(&whole);
    let (part_top, part_front) = seen(&part);
    for k in 0..=20 {
        let t = 0.8 + 2.2 * f64::from(k) / 20.0;
        assert!(dist(top.point(t), part_top.point(t)) < 1e-12, "{t}");
        assert!(dist(front.point(t), part_front.point(t)) < 1e-12, "{t}");
    }
}

#[test]
fn a_line_s_and_an_arc_s_parts() {
    let line = Curve3::Line {
        start: [0.0, 0.0, 0.0],
        end: [10.0, 0.0, 4.0],
    };
    assert_eq!(
        curve_part(&line, [0.25, 0.5]),
        Some(Curve3::Line {
            start: [2.5, 0.0, 1.0],
            end: [5.0, 0.0, 2.0],
        })
    );
    let circle = Curve3::Conic {
        center: [0.0; 3],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 2.0,
        minor: 2.0,
        start: 0.0,
        end: std::f64::consts::TAU,
        closed: true,
    };
    let Some(Curve3::Conic {
        start, end, closed, ..
    }) = curve_part(&circle, [0.0, 0.25])
    else {
        panic!();
    };
    assert!(!closed);
    assert_eq!(start, 0.0);
    assert!((end - std::f64::consts::FRAC_PI_2).abs() < 1e-15);
    // The wrong way round, a point: none.
    assert_eq!(curve_part(&line, [0.5, 0.25]), None);
    assert_eq!(curve_part(&Curve3::Point([0.0; 3]), [0.0, 0.5]), None);
}

#[test]
fn a_line_s_and_a_conic_s_part_may_reach_past_their_ends() {
    // A line goes on along itself (mitcad#2921: a corner a fraction of a
    // micrometre past the replay's edge).
    let line = Curve3::Line {
        start: [0.0, 0.0, 0.0],
        end: [10.0, 0.0, 0.0],
    };
    assert_eq!(
        curve_part(&line, [-0.1, 0.5]),
        Some(Curve3::Line {
            start: [-1.0, 0.0, 0.0],
            end: [5.0, 0.0, 0.0],
        })
    );
    // An arc goes on along its circle, past either end.
    let arc = Curve3::Conic {
        center: [0.0; 3],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 2.0,
        minor: 2.0,
        start: 0.0,
        end: std::f64::consts::FRAC_PI_2,
        closed: false,
    };
    let Some(Curve3::Conic { start, end, .. }) = curve_part(&arc, [-0.5, 1.5]) else {
        panic!();
    };
    assert!((start + std::f64::consts::FRAC_PI_4).abs() < 1e-15);
    assert!((end - 3.0 * std::f64::consts::FRAC_PI_4).abs() < 1e-15);
    // Over the seam of a whole circle: from three quarters on to a quarter
    // past it.
    let circle = Curve3::Conic {
        center: [0.0; 3],
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: 2.0,
        minor: 2.0,
        start: 0.0,
        end: 0.0,
        closed: true,
    };
    let Some(Curve3::Conic { start, end, .. }) = curve_part(&circle, [0.75, 1.25]) else {
        panic!();
    };
    assert!((start - 1.5 * std::f64::consts::PI).abs() < 1e-12);
    assert!((end - 2.5 * std::f64::consts::PI).abs() < 1e-12);
    let Some(Projected::Curve(Curve2::Arc { .. })) = project(
        &[curve_part(&circle, [0.75, 1.25]).unwrap()],
        &SketchFrame::XY,
    )
    .pop() else {
        panic!();
    };
    // More than a turn: none.
    assert_eq!(curve_part(&circle, [0.0, 1.5]), None);
    // A helix and a B-spline stay within their ends.
    let helix = Curve3::Helix {
        center: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        radius: 1.0,
        pitch: 1.0,
        start: 0.0,
        end: 6.0,
    };
    assert_eq!(curve_part(&helix, [-0.1, 0.5]), None);
    let spline = Curve3::BSpline {
        degree: 1,
        poles: vec![[0.0; 3], [1.0, 0.0, 0.0]],
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 1.0, 1.0],
    };
    assert_eq!(curve_part(&spline, [0.5, 1.1]), None);
}

#[test]
fn a_projection_s_part_is_read_and_written() {
    let p: Projection = serde_json::from_value(serde_json::json!({
        "source": "E{F2:import(14)|F2:import(5)}",
        "entities": [],
        "part": [0.125, 0.5],
    }))
    .unwrap();
    assert_eq!(p.part, Some([0.125, 0.5]));
    let back = serde_json::to_value(&p).unwrap();
    assert_eq!(back["part"], serde_json::json!([0.125, 0.5]));
    // Without a part none is written.
    let whole: Projection = serde_json::from_value(serde_json::json!({
        "source": "E{F2:import(14)|F2:import(5)}",
        "entities": [],
    }))
    .unwrap();
    assert!(serde_json::to_value(&whole).unwrap().get("part").is_none());
}
