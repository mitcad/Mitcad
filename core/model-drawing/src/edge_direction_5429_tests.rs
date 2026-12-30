// SPDX-License-Identifier: MIT
//! A linear dimension Parallel to Edge or Perpendicular to Edge
//! (mitcad#5429): the distance between its two picks projected along a
//! straight edge of its view that it does not measure, or square to it,
//! drawn in that direction. The edge comes as the view sees it after the
//! two picks (`seen[2]`), so the value and the direction follow the model
//! and the view's turn. The case reported: two corners of a tilted bracket
//! and its edge at 30°. A dimension without the edge, or with one not
//! straight in the view, says why; the direction and the edge round-trip,
//! and a file without them reads as before.

use crate::Standard;
use crate::annotate::{
    Along, AnnotationType, Frame, Seen, ViewAnnotation, lay_out, linear_axes, measure,
    seen_with_reference,
};
use crate::clip::ViewMap;
use crate::compose::{Bounds, EXTENSION_GAP};
use crate::sheet::Item;

type P2 = [f64; 2];

/// View (0, 0) at sheet (100, 100), 1:1.
fn map() -> ViewMap {
    ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0])
}

fn frame(map: &ViewMap) -> Frame<'_> {
    let mut view_box = Bounds::empty();
    view_box.add([80.0, 80.0]);
    view_box.add([150.0, 140.0]);
    Frame {
        map,
        view_box,
        text: 3.5,
        standard: Standard::Iso,
        separator: crate::DecimalSeparator::Point,
        extension_gap: EXTENSION_GAP,
        marks: &[],
    }
}

/// The bracket's edge at 30° from (0, 0), 40 long.
fn edge() -> Seen {
    let (s, c) = 30f64.to_radians().sin_cos();
    Seen::Line([0.0, 0.0], [40.0 * c, 40.0 * s])
}

/// Two corners off the edge, (0, 10) and (30, 5), and the edge after
/// them.
fn picks() -> Vec<Seen> {
    seen_with_reference(
        vec![Seen::Point([0.0, 10.0]), Seen::Point([30.0, 5.0])],
        Some(edge()),
    )
}

fn linear(along: Along) -> ViewAnnotation {
    let mut d = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
    d.along = Some(along);
    d
}

fn value(annotation: &ViewAnnotation, seen: &[Seen]) -> f64 {
    measure(annotation, seen)
        .expect("a length")
        .expect("a value")
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn two_corners_measure_along_and_square_to_the_edge() {
    let seen = picks();
    let (s, c) = 30f64.to_radians().sin_cos();
    // (30, -5) between the corners: along the edge 30·cos30 - 5·sin30,
    // square to it 30·sin30 + 5·cos30.
    let along = 30.0 * c - 5.0 * s;
    let across = 30.0 * s + 5.0 * c;
    let parallel = linear(Along::ParallelToEdge);
    let perpendicular = linear(Along::PerpendicularToEdge);
    assert!(near(value(&parallel, &seen), along), "{along}");
    assert!(near(value(&perpendicular, &seen), across), "{across}");
    // Their squares add up to the corners' distance squared.
    assert!(near(
        along * along + across * across,
        30.0 * 30.0 + 5.0 * 5.0
    ));
    // The directions: the edge's and its normal.
    let (_, d) = linear_axes(parallel.along, None, &seen).unwrap();
    assert!(near(d[0], c) && near(d[1], s), "{d:?}");
    let (_, n) = linear_axes(perpendicular.along, None, &seen).unwrap();
    assert!(near(n[0], -s) && near(n[1], c), "{n:?}");
    // Horizontal, Vertical and Aligned measure as before, the edge after
    // the picks or not.
    let plain = &seen[..2];
    for (along, expected) in [
        (Along::Horizontal, 30.0),
        (Along::Vertical, 5.0),
        (Along::Aligned, (30.0f64 * 30.0 + 5.0 * 5.0).sqrt()),
    ] {
        assert!(near(value(&linear(along), plain), expected), "{along:?}");
    }
}

#[test]
fn the_dimension_is_drawn_along_its_direction() {
    let map = map();
    let frame = frame(&map);
    let seen = picks();
    for along in [Along::ParallelToEdge, Along::PerpendicularToEdge] {
        let mut annotation = linear(along);
        // Clear of both picks in either direction: across the
        // perpendicular one's line they lie 11.74 mm either side of their
        // middle, and an extension line shorter than its gap is not drawn.
        annotation.line_offset = Some(25.0);
        let (_, d) = linear_axes(annotation.along, None, &seen).unwrap();
        let measured = value(&annotation, &seen);
        let laid = lay_out(&annotation, &seen, &frame, None, &[]).unwrap();
        let lines: Vec<(P2, P2)> = laid
            .group
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Line { a, b, .. } => Some((*a, *b)),
                _ => None,
            })
            .collect();
        let cross = |u: P2, v: P2| u[0] * v[1] - u[1] * v[0];
        let length = |a: P2, b: P2| (b[0] - a[0]).hypot(b[1] - a[1]);
        // Its dimension line along the direction, as long as the value
        // between its extension lines at least.
        assert!(
            lines.iter().any(|(a, b)| {
                let u = [b[0] - a[0], b[1] - a[1]];
                cross(u, d).abs() < 1e-9 * length(*a, *b).max(1.0)
                    && length(*a, *b) >= measured - 1e-9
            }),
            "{along:?}: {lines:?}"
        );
        // Its two extension lines square to it.
        let square = lines
            .iter()
            .filter(|(a, b)| {
                let u = [b[0] - a[0], b[1] - a[1]];
                length(*a, *b) > 1e-6 && (u[0] * d[0] + u[1] * d[1]).abs() < 1e-9
            })
            .count();
        assert!(square >= 2, "{along:?}: {lines:?}");
    }
}

#[test]
fn a_missing_or_curved_reference_edge_says_why() {
    let corners = [Seen::Point([0.0, 10.0]), Seen::Point([30.0, 5.0])];
    let annotation = linear(Along::ParallelToEdge);
    let gone = measure(&annotation, &corners).unwrap_err();
    assert!(gone.contains("no reference edge"), "{gone}");
    let circle = seen_with_reference(
        corners.to_vec(),
        Some(Seen::Circle {
            center: [20.0, 20.0],
            radius: 5.0,
            end_on: true,
            across: [1.0, 0.0],
            arc: None,
        }),
    );
    let curved = measure(&annotation, &circle).unwrap_err();
    assert!(curved.contains("not straight"), "{curved}");
    let end_on = seen_with_reference(
        corners.to_vec(),
        Some(Seen::Line([20.0, 20.0], [20.0, 20.0])),
    );
    let point = measure(&annotation, &end_on).unwrap_err();
    assert!(point.contains("end on"), "{point}");
}
