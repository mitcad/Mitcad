// SPDX-License-Identifier: MIT
//! A point a sketch holds on a curve lies on the curve's carrier in the
//! file's regions, as the solver holds it (mitcad#4391).
//!
//! A hook's sketch: a band between two concentric arcs (radii 10 and 8)
//! and the lines tangent to them, the inner left line ending on the inner
//! arc's end where it touches the arc's circle by a double root (its sizes
//! put it 2e-7 mm off the circle; it ends 4.27e-3 mm short of the touch,
//! the arc's end 1.3e-6 mm off the line's). The arcs' centre is held on a
//! vertical construction line 8 to 10 mm above it. The region check moved
//! the centre to the construction line's end: the inner arc, about
//! another centre, crossed the outer one, and the file's regions came out
//! other than the sketch's, so a solve that kept the sketch's regions was
//! refused.

use super::*;

const ANGLE: f64 = 0.4115;
const BOTTOM: f64 = -5.0;

/// The unit normal of the tangent line at the outer arc's start (right)
/// or end (left).
fn normal(left: bool) -> [f64; 2] {
    let s = if left { -1.0 } else { 1.0 };
    [s * ANGLE.cos(), ANGLE.sin()]
}

/// The point at distance `r` from the centre along the normal, and the
/// point of the tangent line through it at the bottom.
fn tangent_line(left: bool, r: f64) -> ([f64; 2], [f64; 2]) {
    let n = normal(left);
    let foot = [r * n[0], r * n[1]];
    // Along the line, upwards.
    let t = if left {
        [ANGLE.sin(), ANGLE.cos()]
    } else {
        [-ANGLE.sin(), ANGLE.cos()]
    };
    let s = (BOTTOM - foot[1]) / t[1];
    (foot, [foot[0] + s * t[0], foot[1] + s * t[1]])
}

/// The sketch: `off` the inner left line's distance beyond 8 and `short`
/// how far it ends before its touch with the circle of 8 (both 0: the
/// exact sketch).
fn sketch(off: f64, short: f64) -> Vec<Value> {
    let point = |id: &str, at: [f64; 2]| json!({"id": id, "type": "point", "at": at});
    let line = |id: &str, a: &str, b: &str| json!({"id": id, "type": "line", "start": a, "end": b});
    let (outer_right, outer_right_low) = tangent_line(false, 10.0);
    let (outer_left, outer_left_low) = tangent_line(true, 10.0);
    let (inner_right, inner_right_low) = tangent_line(false, 8.0);
    let (foot, inner_left_low) = tangent_line(true, 8.0 + off);
    let up = [ANGLE.sin(), ANGLE.cos()];
    let inner_left = [foot[0] - short * up[0], foot[1] - short * up[1]];
    vec![
        point("p1", [0.0, 0.0]),
        point("p2", outer_right),
        point("p3", outer_left),
        point("p4", inner_right),
        point("p5", inner_left),
        point("p6", outer_right_low),
        point("p7", outer_left_low),
        point("p8", inner_right_low),
        point("p9", inner_left_low),
        point("p10", [0.0, 8.0]),
        point("p11", [0.0, 10.0]),
        json!({"id": "c12", "type": "arc", "center": "p1", "start": "p2", "end": "p3"}),
        json!({"id": "c13", "type": "arc", "center": "p1", "start": "p4", "end": "p5"}),
        line("c14", "p6", "p2"),
        line("c15", "p3", "p7"),
        line("c16", "p8", "p4"),
        line("c17", "p9", "p5"),
        line("c18", "p7", "p6"),
        json!({"id": "c19", "type": "line", "start": "p10", "end": "p11", "construction": true}),
    ]
}

fn centre_on_construction_line() -> Vec<Value> {
    vec![json!({"id": "k20", "type": "coincident", "point": "p1", "entity": "c19"})]
}

/// The file's regions with the centre held on the construction line's
/// extension are the exact sketch's: the inner area and the band, the
/// double root's line meeting the arc at its end.
#[test]
fn a_centre_held_on_a_construction_line_s_extension_stays_in_place() {
    let file = sketch(1.95e-7, 4.27e-3);
    let exact = region_keys(&sketch(0.0, 0.0), &[]);
    assert_eq!(exact.len(), 2, "{exact:?}");
    assert_eq!(region_keys(&file, &[]), exact);
    assert_eq!(region_keys(&file, &centre_on_construction_line()), exact);
}

/// A solve that keeps the line tangent at the arc's end exactly (the
/// sketch's solved curves) bounds the file's regions.
#[test]
fn the_solved_double_root_bounds_the_file_s_regions() {
    let arc = |radius: f64| Curve2::Arc {
        center: [0.0, 0.0],
        radius,
        start: ANGLE,
        end: std::f64::consts::PI - ANGLE,
    };
    let (outer_right, outer_right_low) = tangent_line(false, 10.0);
    let (outer_left, outer_left_low) = tangent_line(true, 10.0);
    let (inner_right, inner_right_low) = tangent_line(false, 8.0);
    let (inner_left, inner_left_low) = tangent_line(true, 8.0);
    let l = |a: [f64; 2], b: [f64; 2]| Curve2::Line { a, b };
    let curves: std::collections::BTreeMap<EntityUid, Curve2> = [
        (12, arc(10.0)),
        (13, arc(8.0)),
        (14, l(outer_right_low, outer_right)),
        (15, l(outer_left, outer_left_low)),
        (16, l(inner_right_low, inner_right)),
        (17, l(inner_left_low, inner_left)),
        (18, l(outer_left_low, outer_right_low)),
    ]
    .into_iter()
    .map(|(n, c)| (EntityUid(n), c))
    .collect();
    assert!(regions_kept_by_curves(
        &sketch(1.95e-7, 4.27e-3),
        &centre_on_construction_line(),
        &curves
    ));
}

/// A slot's end: two circles of 5, centres 1 apart, joined at the top and
/// the bottom by lines tangent to both, each end held on its circle. The
/// file's numbers put the top line's start on its circle 2.9e-5 mm before
/// the touch (the line tangent within 8e-11 mm, a double root): its
/// regions are the exact sketch's, the start taken to the touch.
#[test]
fn a_line_s_end_held_on_a_circle_it_touches_is_the_touch() {
    let sketch = |before: f64| {
        let point = |id: &str, at: [f64; 2]| json!({"id": id, "type": "point", "at": at});
        let line =
            |id: &str, a: &str, b: &str| json!({"id": id, "type": "line", "start": a, "end": b});
        // On the circle of 5 about (0, 0), `before` left of its top.
        let start = [-before, (25.0 - before * before).sqrt()];
        vec![
            point("p1", [0.0, 0.0]),
            point("p2", [1.0, 0.0]),
            json!({"id": "c3", "type": "circle", "center": "p1", "radius": 5.0}),
            json!({"id": "c4", "type": "circle", "center": "p2", "radius": 5.0}),
            point("p5", start),
            point("p6", [1.0, 5.0]),
            point("p7", [0.0, -5.0]),
            point("p8", [1.0, -5.0]),
            line("c9", "p5", "p6"),
            line("c10", "p7", "p8"),
        ]
    };
    let on = |point: &str, entity: &str, id: &str| json!({"id": id, "type": "coincident", "point": point, "entity": entity});
    let constraints = vec![
        on("p5", "c3", "k11"),
        on("p6", "c4", "k12"),
        on("p7", "c3", "k13"),
        on("p8", "c4", "k14"),
    ];
    // The lens, the two crescents and the two slivers between the lines
    // and the circles' tops and bottoms.
    let exact = region_keys(&sketch(0.0), &constraints);
    assert_eq!(exact.len(), 5, "{exact:?}");
    assert_eq!(
        exact.iter().filter(|k| k.contains("c9[")).count(),
        1,
        "{exact:?}"
    );
    assert_eq!(region_keys(&sketch(2.9e-5), &constraints), exact);
}

/// The carrier's nearest point: a line's extension, an arc's full circle,
/// an elliptical arc's full ellipse.
#[test]
fn a_point_on_a_curve_lies_on_its_carrier() {
    let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6;
    let line = Curve2::Line {
        a: [0.0, 0.0],
        b: [1.0, 0.0],
    };
    assert!(near(on_carrier(&line, [5.0, 2.0]), [5.0, 0.0]));
    let arc = Curve2::Arc {
        center: [0.0, 0.0],
        radius: 2.0,
        start: 0.0,
        end: std::f64::consts::FRAC_PI_2,
    };
    assert!(near(on_carrier(&arc, [-3.0, 0.0]), [-2.0, 0.0]));
    let elliptical = Curve2::EllipticalArc {
        center: [0.0, 0.0],
        major: 4.0,
        minor: 2.0,
        rotation: 0.0,
        start: 0.0,
        end: 0.5,
    };
    assert!(near(on_carrier(&elliptical, [-6.0, 0.0]), [-4.0, 0.0]));
}
