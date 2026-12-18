// SPDX-License-Identifier: MIT
//! A planar face's own outline (mitcad#5281): its edges joined into loops
//! whatever order and direction they come in, exteriors counter-clockwise
//! and holes clockwise, lines, arcs and circles kept, ellipses and
//! B-splines written as B-splines; a tilted face, a rotated and a mirrored
//! placement; edges that do not close refused in words.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use mitcad_model::Transform;

use super::*;

fn frame(transform: Transform, normal: [f64; 3]) -> MarkFrame {
    let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
    let normal = normal.map(|v| v / length);
    let (toward_eye, x) = crate::section_axes(normal);
    MarkFrame {
        transform: Some(transform),
        origin: [0.0; 3],
        x,
        y: cross3(toward_eye, x),
        mirror: false,
    }
}

fn top() -> MarkFrame {
    frame(Transform::IDENTITY, [0.0, 0.0, 1.0])
}

fn line(a: [f64; 3], b: [f64; 3]) -> Curve3 {
    Curve3::Line { start: a, end: b }
}

fn arc(center: [f64; 3], radius: f64, from: f64, to: f64) -> Curve3 {
    Curve3::Conic {
        center,
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: radius,
        minor: radius,
        start: from,
        end: to,
        closed: false,
    }
}

fn circle(center: [f64; 3], radius: f64) -> Curve3 {
    Curve3::Conic {
        center,
        normal: [0.0, 0.0, 1.0],
        x_axis: [1.0, 0.0, 0.0],
        major: radius,
        minor: radius,
        start: 0.0,
        end: TAU,
        closed: true,
    }
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn near2(a: P2, b: P2) -> bool {
    dist(a, b) <= 1e-9
}

/// A plate's top seen from above: 20..80 by 10..50 at z 3, its corner at
/// (80, 50) rounded by 5, a hole of radius 8 at (50, 30); its edges in
/// another order, some reversed.
fn plate_top() -> Vec<Curve3> {
    let p = |x: f64, y: f64| [x, y, 3.0];
    vec![
        circle(p(50.0, 30.0), 8.0),
        line(p(75.0, 50.0), p(20.0, 50.0)),
        line(p(80.0, 10.0), p(20.0, 10.0)),
        arc(p(75.0, 45.0), 5.0, 0.0, FRAC_PI_2),
        line(p(80.0, 10.0), p(80.0, 45.0)),
        Curve3::Point(p(0.0, 0.0)),
        line(p(20.0, 10.0), p(20.0, 50.0)),
    ]
}

/// Every loop's pieces end to end and closed.
fn assert_closed(view: &PartView) {
    for l in &view.outline.loops {
        let n = l.pieces.len();
        for i in 0..n {
            let (end, next) = (l.pieces[i].end(), l.pieces[(i + 1) % n].start());
            assert!(near2(end, next), "{end:?} then {next:?} in {l:?}");
        }
    }
}

fn arcs(l: &OutlineLoop) -> Vec<(P2, f64, f64)> {
    l.pieces
        .iter()
        .filter_map(|piece| match piece {
            Piece::Arc {
                center,
                radius,
                sweep,
                ..
            } => Some((*center, *radius, *sweep)),
            _ => None,
        })
        .collect()
}

/// The plate's top seen through `frame`: one exterior with its four lines
/// and the corner's arc, one hole, a circle running clockwise, inside the
/// box `lo`..`hi` with the hole's centre at `hole`.
fn assert_plate(view: &PartView, lo: P2, hi: P2, hole: P2) {
    assert_eq!(view.face, "F1:top");
    assert_eq!((view.outline.outer(), view.outline.inner()), (1, 1));
    assert_closed(view);
    let outer = &view.outline.loops[0];
    assert!(outer.outer);
    assert_eq!(outer.pieces.len(), 5, "{outer:?}");
    let lines = outer
        .pieces
        .iter()
        .filter(|p| matches!(p, Piece::Line(..)))
        .count();
    assert_eq!(lines, 4);
    let corner = arcs(outer);
    assert_eq!(corner.len(), 1);
    assert!(near(corner[0].1, 5.0, 1e-12) && near(corner[0].2.abs(), FRAC_PI_2, 1e-12));
    // 60 x 40 less the corner's 5 x 5 square outside its quarter circle;
    // the polygon has the arc in steps of 2 degrees.
    let area = 2400.0 - 25.0 + 25.0 * PI / 4.0;
    assert!(
        near(outer.signed_area(), area, 0.01),
        "{}",
        outer.signed_area()
    );
    let hole_loop = &view.outline.loops[1];
    assert!(!hole_loop.outer);
    let circle = arcs(hole_loop);
    assert_eq!(circle.len(), 1);
    assert!(near2(circle[0].0, hole), "{:?}", circle[0].0);
    assert!(near(circle[0].1, 8.0, 1e-12) && near(circle[0].2, -TAU, 1e-12));
    let (found_lo, found_hi) = view.outline.bounds().unwrap();
    assert!(
        dist(found_lo, lo) < 1e-9 && dist(found_hi, hi) < 1e-9,
        "{found_lo:?} {found_hi:?}"
    );
}

#[test]
fn the_edges_join_into_an_exterior_and_a_hole_whatever_their_order() {
    let view = face_part_view("F1:top", &plate_top(), top()).unwrap();
    assert_plate(&view, [20.0, 10.0], [80.0, 50.0], [50.0, 30.0]);
    assert!(view.frame.is_some());
}

#[test]
fn a_rotated_or_mirrored_placement_moves_the_face_and_keeps_its_loops_turning_right() {
    // A quarter turn about z, then 200 along x: (x, y) to (200 - y, x).
    let turned = Transform::translation([200.0, 0.0, 0.0])
        .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap());
    let view = face_part_view("F1:top", &plate_top(), frame(turned, [0.0, 0.0, 1.0])).unwrap();
    assert_plate(&view, [150.0, 20.0], [190.0, 80.0], [170.0, 50.0]);
    // Mirrored across x = 0: the arcs turn the other way in the frame,
    // the exterior still counter-clockwise and the hole clockwise.
    let mirrored = Transform {
        linear: [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [0.0; 3],
    };
    let view = face_part_view("F1:top", &plate_top(), frame(mirrored, [0.0, 0.0, 1.0])).unwrap();
    assert_plate(&view, [-80.0, 10.0], [-20.0, 50.0], [-50.0, 30.0]);
}

#[test]
fn a_tilted_face_is_seen_square_on() {
    // The triangle a corner of a 40 x 30 x 20 block cut off at 5 along
    // each edge leaves, seen along (1, 1, 1).
    let (a, b, c) = ([35.0, 30.0, 20.0], [40.0, 25.0, 20.0], [40.0, 30.0, 15.0]);
    let curves = vec![line(a, b), line(c, b), line(c, a)];
    let view = face_part_view(
        "F3:corner",
        &curves,
        frame(Transform::IDENTITY, [1.0, 1.0, 1.0]),
    )
    .unwrap();
    assert_eq!((view.outline.outer(), view.outline.inner()), (1, 0));
    assert_closed(&view);
    let l = &view.outline.loops[0];
    assert_eq!(l.pieces.len(), 3);
    for piece in &l.pieces {
        assert!(matches!(piece, Piece::Line(..)));
        assert!(near(piece.length(), 50f64.sqrt(), 1e-9), "{piece:?}");
    }
    assert!(near(l.signed_area(), 25.0 * 3f64.sqrt() / 2.0, 1e-9));
    // A side of the same block, parallel to z: its own five edges.
    let side = vec![
        line([40.0, 0.0, 0.0], [40.0, 30.0, 0.0]),
        line([40.0, 30.0, 0.0], [40.0, 30.0, 15.0]),
        line([40.0, 30.0, 15.0], [40.0, 25.0, 20.0]),
        line([40.0, 25.0, 20.0], [40.0, 0.0, 20.0]),
        line([40.0, 0.0, 20.0], [40.0, 0.0, 0.0]),
    ];
    let view = face_part_view(
        "F2:side",
        &side,
        frame(Transform::IDENTITY, [1.0, 0.0, 0.0]),
    )
    .unwrap();
    assert_closed(&view);
    assert_eq!(view.outline.loops[0].pieces.len(), 5);
    assert!(near(
        view.outline.loops[0].signed_area(),
        600.0 - 12.5,
        1e-9
    ));
}

#[test]
fn an_ellipse_and_a_b_spline_are_written_as_the_b_splines_they_are() {
    let square = |s: f64| {
        vec![
            line([0.0, 0.0, 0.0], [s, 0.0, 0.0]),
            line([s, 0.0, 0.0], [s, s, 0.0]),
            line([0.0, s, 0.0], [0.0, 0.0, 0.0]),
        ]
    };
    let mut curves = square(100.0);
    // The top edge a cubic B-spline bulging up.
    curves.push(Curve3::BSpline {
        degree: 3,
        poles: vec![
            [100.0, 100.0, 0.0],
            [66.0, 110.0, 0.0],
            [33.0, 110.0, 0.0],
            [0.0, 100.0, 0.0],
        ],
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
    });
    // A hole: an ellipse 20 by 10 about (50, 30), turned 30 degrees.
    let turn = PI / 6.0;
    curves.push(Curve3::Conic {
        center: [50.0, 30.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        x_axis: [turn.cos(), turn.sin(), 0.0],
        major: 10.0,
        minor: 5.0,
        start: 0.0,
        end: TAU,
        closed: true,
    });
    let view = face_part_view("F1:top", &curves, top()).unwrap();
    assert_eq!((view.outline.outer(), view.outline.inner()), (1, 1));
    assert_closed(&view);
    let outer = &view.outline.loops[0];
    assert_eq!(
        outer
            .pieces
            .iter()
            .filter(|p| matches!(p, Piece::Spline { .. }))
            .count(),
        1
    );
    let hole = &view.outline.loops[1];
    let [Piece::Spline { curve, from, to }] = hole.pieces.as_slice() else {
        panic!("the ellipse is no one B-spline: {hole:?}");
    };
    assert!(curve.spline.is_rational());
    for k in 0..=64 {
        let p = curve.spline.point(from + (to - from) * f64::from(k) / 64.0);
        let (dx, dy) = (p[0] - 50.0, p[1] - 30.0);
        let (u, v) = (
            dx * turn.cos() + dy * turn.sin(),
            -dx * turn.sin() + dy * turn.cos(),
        );
        assert!(
            near((u / 10.0).powi(2) + (v / 5.0).powi(2), 1.0, 1e-12),
            "{p:?}"
        );
    }
    // The polygon has the curve within its points' 1e-3 mm.
    assert!(
        near(hole.signed_area(), -50.0 * PI, 0.1),
        "{}",
        hole.signed_area()
    );
}

#[test]
fn split_pieces_and_an_island_in_a_hole_are_exteriors() {
    let square = |lo: f64, hi: f64, at: f64| {
        vec![
            line([at + lo, lo, 0.0], [at + hi, lo, 0.0]),
            line([at + hi, lo, 0.0], [at + hi, hi, 0.0]),
            line([at + hi, hi, 0.0], [at + lo, hi, 0.0]),
            line([at + lo, hi, 0.0], [at + lo, lo, 0.0]),
        ]
    };
    let mut curves = square(0.0, 100.0, 0.0);
    curves.extend(square(20.0, 80.0, 0.0));
    curves.extend(square(40.0, 60.0, 0.0));
    curves.extend(square(0.0, 10.0, 150.0));
    let view = face_part_view("F1:top", &curves, top()).unwrap();
    assert_eq!((view.outline.outer(), view.outline.inner()), (3, 1));
    assert_closed(&view);
    // The exteriors first, the largest first.
    let areas: Vec<f64> = view
        .outline
        .loops
        .iter()
        .map(OutlineLoop::signed_area)
        .collect();
    assert!(
        near(areas[0], 10000.0, 1e-9)
            && near(areas[1], 400.0, 1e-9)
            && near(areas[2], 100.0, 1e-9)
            && near(areas[3], -3600.0, 1e-9),
        "{areas:?}"
    );
}

#[test]
fn edges_that_do_not_close_or_no_edges_are_refused_in_words() {
    let open = vec![
        line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
        line([10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
        line([10.0, 10.0, 0.0], [0.0, 10.0, 0.0]),
    ];
    let error = face_part_view("F1:top", &open, top()).unwrap_err();
    assert_eq!(error, "its edges do not close into loops");
    let error = face_part_view("F1:top", &[Curve3::Point([0.0; 3])], top()).unwrap_err();
    assert_eq!(error, "it has no edges");
    // Ends a tenth of a micrometre apart are one corner.
    let nearly = vec![
        line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
        line([10.0, 1e-7, 0.0], [10.0, 10.0, 0.0]),
        line([10.0, 10.0, 0.0], [0.0, 10.0, 0.0]),
        line([0.0, 10.0, 0.0], [0.0, 0.0, 0.0]),
    ];
    let view = face_part_view("F1:top", &nearly, top()).unwrap();
    assert_closed(&view);
    assert!(near(view.outline.loops[0].signed_area(), 100.0, 1e-5));
}
