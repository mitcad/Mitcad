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
    Along, AnnotationType, Frame, Seen, ViewAnnotation, ViewPick, lay_out, linear_axes, measure,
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

fn pick(edge: &str) -> ViewPick {
    ViewPick {
        body: "F2.b0".parse().unwrap(),
        occurrence: None,
        edge: Some(edge.parse().unwrap()),
        face: None,
        point: None,
        on_face: None,
        on_cut: None,
        drawn: None,
        side: None,
        outline: None,
        extreme: None,
        bend: None,
        crossing: None,
        along: None,
        leg: None,
    }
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

/// The view turned `degrees` counter-clockwise about its origin.
fn turned(seen: &[Seen], degrees: f64) -> Vec<Seen> {
    let (s, c) = degrees.to_radians().sin_cos();
    let r = |p: P2| [c * p[0] - s * p[1], s * p[0] + c * p[1]];
    seen.iter()
        .map(|v| match *v {
            Seen::Point(p) => Seen::Point(r(p)),
            Seen::Line(a, b) => Seen::Line(r(a), r(b)),
            other => other,
        })
        .collect()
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
fn a_turned_view_turns_the_direction_and_keeps_the_value() {
    let seen = picks();
    for along in [Along::ParallelToEdge, Along::PerpendicularToEdge] {
        let annotation = linear(along);
        let before = value(&annotation, &seen);
        let (_, d) = linear_axes(annotation.along, None, &seen).unwrap();
        for degrees in [90.0, 37.0, -120.0] {
            let now = turned(&seen, degrees);
            assert!(
                near(value(&annotation, &now), before),
                "{along:?} {degrees}"
            );
            let (_, e) = linear_axes(annotation.along, None, &now).unwrap();
            let (s, c) = f64::to_radians(degrees).sin_cos();
            let expected = [c * d[0] - s * d[1], s * d[0] + c * d[1]];
            assert!(
                near(e[0], expected[0]) && near(e[1], expected[1]),
                "{along:?} {degrees}: {e:?}"
            );
        }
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

#[test]
fn the_direction_and_its_edge_round_trip_and_are_checked() {
    let a = pick("E{F2:start|F2:side(c1[c4,c2])}");
    let b = pick("E{F2:end|F2:side(c1[c4,c2])}");
    let reference = pick("E{F2:start|F2:side(c2[c1,c3])}");
    let mut d = ViewAnnotation::new(1, AnnotationType::Linear, vec![a.clone(), b.clone()]);
    d.along = Some(Along::ParallelToEdge);
    // Without its edge: refused in words.
    let why = d.check().unwrap_err();
    assert!(why.contains("needs that edge"), "{why}");
    d.reference = Some(reference.clone());
    d.check().unwrap();
    let json = serde_json::to_value(&d).unwrap();
    assert_eq!(json["along"], "parallel_to_edge");
    assert!(json["reference"]["edge"].is_string(), "{json}");
    let read: ViewAnnotation = serde_json::from_value(json).unwrap();
    assert_eq!(read, d);
    d.along = Some(Along::PerpendicularToEdge);
    let json = serde_json::to_value(&d).unwrap();
    assert_eq!(json["along"], "perpendicular_to_edge");
    assert_eq!(serde_json::from_value::<ViewAnnotation>(json).unwrap(), d);
    // No turn of its own: its edge turns with the view.
    d.turn = Some(30.0);
    assert!(d.check().is_err());
    d.turn = None;
    // The edge picked whole, not a point of it.
    let mut point = reference.clone();
    point.point = Some(crate::annotate::PickPoint::Start);
    d.reference = Some(point);
    assert!(d.check().unwrap_err().contains("picked whole"));
    // Another direction keeps no edge.
    d.reference = Some(reference.clone());
    d.along = Some(Along::Horizontal);
    let why = d.check().unwrap_err();
    assert!(why.contains("keeps a reference edge"), "{why}");
    // An ordinate measures along the view's x or y only.
    let mut ordinate = ViewAnnotation::new(2, AnnotationType::Ordinate, vec![a.clone(), b.clone()]);
    ordinate.along = Some(Along::ParallelToEdge);
    ordinate.reference = Some(reference);
    assert!(ordinate.check().unwrap_err().contains("x or y"));
    // A file written before: no edge, left out when written again.
    let plain: ViewAnnotation = serde_json::from_value(serde_json::json!({
        "id": 3, "type": "linear", "picks": [a, b], "along": "aligned"
    }))
    .unwrap();
    assert!(plain.reference.is_none());
    plain.check().unwrap();
    assert!(
        serde_json::to_value(&plain)
            .unwrap()
            .get("reference")
            .is_none()
    );
}
