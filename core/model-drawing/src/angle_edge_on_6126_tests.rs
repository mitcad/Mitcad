// SPDX-License-Identifier: MIT
//! An angle on a circle or an arc seen edge on (mitcad#6126): it is the
//! straight line the view draws, so the angle on it is laid out as the one
//! on a straight edge there: its value, arc, arrows, extension lines with
//! their gap, the sector of a placing click and Flip to Supplementary
//! Angle. A circle seen end on makes no angle, nor do parallel lines.

use crate::Standard;
use crate::annotate::{
    AnnotationType, Frame, Seen, ViewAnnotation, flip_supplementary, lay_out, measure,
    place_sector, placed_sector,
};
use crate::clip::ViewMap;
use crate::compose::{Bounds, EXTENSION_BEYOND, EXTENSION_GAP};
use crate::sheet::Item;

type P2 = [f64; 2];

/// View (0, 0) at sheet (100, 100), 1:1.
fn map() -> ViewMap {
    ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0])
}

fn frame(map: &ViewMap) -> Frame<'_> {
    let mut view_box = Bounds::empty();
    view_box.add([100.0, 98.0]);
    view_box.add([142.0, 140.0]);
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

/// The other flange's inner edge: up from (40, 3).
const UPRIGHT: Seen = Seen::Line([40.0, 3.0], [40.0, 40.0]);

/// The corner round's arc of radius 8 about (8, 0) seen edge on: drawn from
/// x 0 to x 8 on y 0.
fn round() -> Seen {
    Seen::Circle {
        center: [8.0, 0.0],
        radius: 8.0,
        end_on: false,
        across: [1.0, 0.0],
        arc: Some((-8.0, 0.0)),
    }
}

/// The straight edge that runs where [`round`] is drawn.
const STRAIGHT: Seen = Seen::Line([0.0, 0.0], [8.0, 0.0]);

fn angle() -> ViewAnnotation {
    ViewAnnotation::new(1, AnnotationType::Angle, Vec::new())
}

fn degrees(annotation: &ViewAnnotation, seen: &[Seen]) -> f64 {
    measure(annotation, seen)
        .expect("an angle")
        .expect("a value")
        .to_degrees()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn an_edge_on_arc_makes_the_angle_of_the_straight_line_it_is_drawn_as() {
    let map = map();
    let frame = frame(&map);
    let (arc, line) = ([round(), UPRIGHT], [STRAIGHT, UPRIGHT]);
    assert!(near(degrees(&angle(), &arc), 90.0));
    // In each of the four sectors about the corner (140, 100), its arc
    // short of the round, on it and beyond it.
    for way in [[-1.0, 1.0], [1.0, 1.0], [1.0, -1.0], [-1.0, -1.0]] {
        for radius in [15.0, 36.0, 60.0] {
            let at: P2 = [140.0 + 0.6 * radius * way[0], 100.0 + 0.8 * radius * way[1]];
            assert_eq!(
                placed_sector(&arc, &frame, at),
                Some((way[0] > 0.0, way[1] < 0.0)),
                "{at:?}"
            );
            let mut annotation = angle();
            place_sector(&mut annotation, &arc, &frame, at);
            annotation.line_offset = Some(radius);
            let on_arc = lay_out(&annotation, &arc, &frame, None, &[]).unwrap();
            let on_line = lay_out(&annotation, &line, &frame, None, &[]).unwrap();
            assert_eq!(on_arc.group, on_line.group, "{at:?}");
            // Flip to Supplementary Angle turns both the same way.
            let mut flipped = annotation.clone();
            flip_supplementary(&mut flipped, &arc, &frame).unwrap();
            flip_supplementary(&mut annotation, &line, &frame).unwrap();
            assert_eq!(flipped, annotation, "{at:?}");
        }
    }
}

#[test]
fn the_extension_line_starts_the_gap_past_the_edge_on_arcs_far_end() {
    let map = map();
    let frame = frame(&map);
    let mut annotation = angle();
    // The arc beyond the round's far end, 40 from the corner.
    annotation.line_offset = Some(50.0);
    let laid = lay_out(&annotation, &[round(), UPRIGHT], &frame, None, &[]).unwrap();
    assert!(
        laid.group.items.iter().any(|i| matches!(
            i,
            Item::Line { a, b, .. } if near(a[1], 100.0)
                && near(b[1], 100.0)
                && near(a[0], 100.0 - EXTENSION_GAP)
                && near(b[0], 90.0 - EXTENSION_BEYOND)
        )),
        "{:?}",
        laid.group.items
    );
}

#[test]
fn a_whole_circle_edge_on_reaches_over_its_diameter_and_end_on_makes_no_angle() {
    let map = map();
    let frame = frame(&map);
    let whole = |end_on: bool| Seen::Circle {
        center: [10.0, 0.0],
        radius: 6.0,
        end_on,
        across: [1.0, 0.0],
        arc: None,
    };
    let mut annotation = angle();
    annotation.line_offset = Some(50.0);
    let on_circle = lay_out(&annotation, &[whole(false), UPRIGHT], &frame, None, &[]).unwrap();
    let edge = Seen::Line([4.0, 0.0], [16.0, 0.0]);
    let on_line = lay_out(&annotation, &[edge, UPRIGHT], &frame, None, &[]).unwrap();
    assert_eq!(on_circle.group, on_line.group);
    // Seen as a circle it is no line; two edge-on circles in one direction
    // are parallel.
    assert!(measure(&angle(), &[whole(true), UPRIGHT]).is_err());
    assert!(measure(&angle(), &[whole(false), round()]).is_err());
}
