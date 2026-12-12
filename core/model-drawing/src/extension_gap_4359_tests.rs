// SPDX-License-Identifier: MIT
//! A drawing's Extension Line Gap and extension lines from a marked hole
//! centre (mitcad#4359, GitHub mitcad/Mitcad#1463) as the sheet lays them
//! out: with the default every extension line starts 1 mm off as before;
//! with 2 mm a linear, an ordinate and an angular dimension's start 2 mm
//! off; from a 10 mm hole's centre along a centre mark's arm the line
//! starts past the arm's tip (its own offset counted) plus the gap, the
//! value unchanged; across the arms, or without a mark, the gap off the
//! centre; within the arm and its gap, none.

use crate::Standard;
use crate::annotate::{
    Along, AnnotationType, CENTER_BEYOND, CenterReach, Frame, MarkTips, Seen, ViewAnnotation,
    center_mark_arms, lay_out, measure,
};
use crate::clip::ViewMap;
use crate::compose::{Bounds, EXTENSION_GAP};
use crate::sheet::{Group, Item};

type P2 = [f64; 2];

/// View (0, 0) at sheet (100, 100), 1:1.
fn map() -> ViewMap {
    ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0])
}

fn frame<'a>(map: &'a ViewMap, gap: f64, marks: &'a [MarkTips]) -> Frame<'a> {
    let mut view_box = Bounds::empty();
    view_box.add([60.0, 60.0]);
    view_box.add([160.0, 140.0]);
    Frame {
        map,
        view_box,
        text: 3.5,
        standard: Standard::Iso,
        separator: crate::DecimalSeparator::Point,
        extension_gap: gap,
        marks,
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn same(a: P2, b: P2) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

/// A hole of diameter 10 at view (0, 0), seen end on.
fn hole() -> Seen {
    Seen::Circle {
        center: [0.0, 0.0],
        radius: 5.0,
        end_on: true,
        across: [1.0, 0.0],
        arc: None,
    }
}

/// The hole's centre mark on the sheet with `reach`, as a view draws it.
fn mark(reach: &CenterReach) -> MarkTips {
    let centre = [100.0, 100.0];
    (centre, center_mark_arms(centre, 5.0, reach).unwrap())
}

/// The lines of a group, each from its start to its end.
fn lines(g: &Group) -> Vec<(P2, P2)> {
    g.items
        .iter()
        .filter_map(|i| match i {
            Item::Line { a, b, .. } => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

/// Whether a line of the group starts at `at`.
fn starts_at(g: &Group, at: P2) -> bool {
    lines(g).iter().any(|(a, _)| same(*a, at))
}

/// The lines of the group running up or down along sheet x `x`.
fn upright_at(g: &Group, x: f64) -> Vec<(P2, P2)> {
    lines(g)
        .into_iter()
        .filter(|(a, b)| near(a[0], x) && near(b[0], x) && !near(a[1], b[1]))
        .collect()
}

fn dimension(kind: AnnotationType, along: Option<Along>, offset: f64) -> ViewAnnotation {
    let mut d = ViewAnnotation::new(1, kind, Vec::new());
    d.along = along;
    d.line_offset = Some(offset);
    d
}

fn laid(annotation: &ViewAnnotation, seen: &[Seen], gap: f64, marks: &[MarkTips]) -> Group {
    let map = map();
    lay_out(annotation, seen, &frame(&map, gap, marks), None, &[])
        .unwrap()
        .group
}

/// Two upright edges 40 apart, from view y 0 to 20.
fn sides() -> [Seen; 2] {
    [
        Seen::Line([0.0, 0.0], [0.0, 20.0]),
        Seen::Line([40.0, 0.0], [40.0, 20.0]),
    ]
}

/// The horizontal dimension from the hole's centre to a corner at view
/// (30, 10), its line 25 above the picks' middle (sheet y 130): its
/// extension line from the hole runs up, along the mark's upper arm.
fn centre_to_corner() -> (ViewAnnotation, [Seen; 2]) {
    (
        dimension(AnnotationType::Linear, Some(Along::Horizontal), 25.0),
        [hole(), Seen::Point([30.0, 10.0])],
    )
}

#[test]
fn without_a_gap_of_its_own_every_extension_line_starts_one_millimetre_off() {
    assert!(near(EXTENSION_GAP, 1.0));
    // A linear dimension between two edges, its line above them: from
    // their upper ends, 1 mm up.
    let linear = dimension(AnnotationType::Linear, Some(Along::Horizontal), 25.0);
    let g = laid(&linear, &sides(), EXTENSION_GAP, &[]);
    assert!(starts_at(&g, [100.0, 121.0]), "{:?}", lines(&g));
    assert!(starts_at(&g, [140.0, 121.0]), "{:?}", lines(&g));
    // From a corner: 1 mm off it.
    let (d, seen) = centre_to_corner();
    let g = laid(&d, &seen, EXTENSION_GAP, &[]);
    assert!(starts_at(&g, [130.0, 111.0]), "{:?}", lines(&g));
    // An edge extension of one edge: 1 mm beyond each end.
    let extension = ViewAnnotation::new(1, AnnotationType::EdgeExtension, Vec::new());
    let g = laid(
        &extension,
        &[Seen::Line([0.0, 0.0], [20.0, 0.0])],
        EXTENSION_GAP,
        &[],
    );
    assert!(starts_at(&g, [99.0, 100.0]), "{:?}", lines(&g));
    assert!(starts_at(&g, [121.0, 100.0]), "{:?}", lines(&g));
}

#[test]
fn a_gap_of_two_millimetres_starts_linear_ordinate_and_angular_extension_lines_two_off() {
    let linear = dimension(AnnotationType::Linear, Some(Along::Horizontal), 25.0);
    let g = laid(&linear, &sides(), 2.0, &[]);
    assert!(starts_at(&g, [100.0, 122.0]), "{:?}", lines(&g));
    assert!(starts_at(&g, [140.0, 122.0]), "{:?}", lines(&g));
    // An ordinate from an origin at view (0, 0) to a point at (30, 10),
    // its level 25 above the origin: from the point 2 mm up to the level.
    let ordinate = dimension(AnnotationType::Ordinate, None, 25.0);
    let g = laid(
        &ordinate,
        &[Seen::Point([0.0, 0.0]), Seen::Point([30.0, 10.0])],
        2.0,
        &[],
    );
    assert!(
        lines(&g)
            .iter()
            .any(|(a, b)| same(*a, [130.0, 112.0]) && same(*b, [130.0, 125.0])),
        "{:?}",
        lines(&g)
    );
    // An angle between two edges from a corner at view (0, 0), each 20
    // long, its arc of radius 30 beyond them: each ray's extension line
    // from 2 mm past the edge's far end.
    let angle = dimension(AnnotationType::Angle, None, 30.0);
    let g = laid(
        &angle,
        &[
            Seen::Line([0.0, 0.0], [20.0, 0.0]),
            Seen::Line([0.0, 0.0], [0.0, 20.0]),
        ],
        2.0,
        &[],
    );
    assert!(starts_at(&g, [122.0, 100.0]), "{:?}", lines(&g));
    assert!(starts_at(&g, [100.0, 122.0]), "{:?}", lines(&g));
}

#[test]
fn from_a_marked_hole_centre_the_extension_line_starts_past_the_arm_it_runs_along() {
    let (d, seen) = centre_to_corner();
    let marks = [mark(&CenterReach::default())];
    let g = laid(&d, &seen, 2.0, &marks);
    // The upper arm's tip: the rim (5), 2.5 beyond, and the gap of 2.
    let start = 5.0 + CENTER_BEYOND + 2.0;
    let from_hole = upright_at(&g, 100.0);
    assert_eq!(from_hole.len(), 1, "{:?}", lines(&g));
    assert!(
        same(from_hole[0].0, [100.0, 100.0 + start]),
        "{from_hole:?}"
    );
    // On to 2 mm past the dimension line, as always.
    assert!(same(from_hole[0].1, [100.0, 132.0]), "{from_hole:?}");
    // The corner's starts the gap off the corner.
    assert!(starts_at(&g, [130.0, 112.0]), "{:?}", lines(&g));
    // The value is still the centre's.
    assert_eq!(measure(&d, &seen).unwrap(), Some(30.0));
    // The arm 3 mm longer by its own offset: 3 mm further.
    let longer = [mark(&CenterReach {
        top: 3.0,
        ..CenterReach::default()
    })];
    let g = laid(&d, &seen, 2.0, &longer);
    let from_hole = upright_at(&g, 100.0);
    assert!(
        same(from_hole[0].0, [100.0, 100.0 + start + 3.0]),
        "{from_hole:?}"
    );
    // The default gap: past the tip by 1 mm.
    let g = laid(&d, &seen, EXTENSION_GAP, &marks);
    let from_hole = upright_at(&g, 100.0);
    assert!(
        same(from_hole[0].0, [100.0, 100.0 + 5.0 + CENTER_BEYOND + 1.0]),
        "{from_hole:?}"
    );
}

#[test]
fn an_ordinate_to_a_marked_hole_centre_starts_past_the_arm_too() {
    // From an origin at view (-30, -20) to the hole's centre, its level 40
    // above the origin (sheet y 120): up along the upper arm.
    let ordinate = dimension(AnnotationType::Ordinate, None, 40.0);
    let seen = [Seen::Point([-30.0, -20.0]), hole()];
    let marks = [mark(&CenterReach::default())];
    let g = laid(&ordinate, &seen, 2.0, &marks);
    let from_hole = upright_at(&g, 100.0);
    assert_eq!(from_hole.len(), 1, "{:?}", lines(&g));
    assert!(
        same(from_hole[0].0, [100.0, 100.0 + 5.0 + CENTER_BEYOND + 2.0]),
        "{from_hole:?}"
    );
    assert!(same(from_hole[0].1, [100.0, 120.0]), "{from_hole:?}");
}

#[test]
fn across_the_arms_or_without_a_mark_the_line_starts_the_gap_off_the_centre() {
    // An aligned dimension from the hole's centre to a point at view
    // (30, 30): its extension lines run at 135 degrees, along no arm.
    let aligned = dimension(AnnotationType::Linear, Some(Along::Aligned), 10.0);
    let seen = [hole(), Seen::Point([30.0, 30.0])];
    let marks = [mark(&CenterReach::default())];
    let g = laid(&aligned, &seen, 2.0, &marks);
    let off = 2.0 / std::f64::consts::SQRT_2;
    assert!(starts_at(&g, [100.0 - off, 100.0 + off]), "{:?}", lines(&g));
    // Along the upper arm but no mark drawn: the gap off the centre.
    let (d, seen) = centre_to_corner();
    let g = laid(&d, &seen, 2.0, &[]);
    assert!(starts_at(&g, [100.0, 102.0]), "{:?}", lines(&g));
    // A mark at another centre changes nothing here.
    let elsewhere = [(
        [160.0, 100.0],
        center_mark_arms([160.0, 100.0], 5.0, &CenterReach::default()).unwrap(),
    )];
    let g = laid(&d, &seen, 2.0, &elsewhere);
    assert!(starts_at(&g, [100.0, 102.0]), "{:?}", lines(&g));
}

#[test]
fn a_dimension_line_within_the_arm_and_its_gap_has_no_extension_line_from_the_hole() {
    // The line 2 above the picks' middle: sheet y 107, short of the arm's
    // tip (107.5) and its gap.
    let d = dimension(AnnotationType::Linear, Some(Along::Horizontal), 2.0);
    let seen = [hole(), Seen::Point([30.0, 10.0])];
    let marks = [mark(&CenterReach::default())];
    let g = laid(&d, &seen, 2.0, &marks);
    assert!(upright_at(&g, 100.0).is_empty(), "{:?}", lines(&g));
    // Without the mark it has one, from 2 mm above the centre.
    let g = laid(&d, &seen, 2.0, &[]);
    assert_eq!(upright_at(&g, 100.0).len(), 1, "{:?}", lines(&g));
}
