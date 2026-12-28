// SPDX-License-Identifier: MIT
//! A center mark's and a centerline's ends and pattern set by hand
//! (mitcad#3466) as the sheet lays them out: zero is as always, each end
//! on its own, a curved slot's arc along itself, refused where ends would
//! cross or an arm collapse; the line a reference finds is the one drawn.

use std::f64::consts::TAU;

use crate::Standard;
use crate::annotate::{
    AnnotationType, CENTER_BEYOND, CENTER_DASH, CenterReach, Frame, MarkArm, PenPattern, Seen,
    ViewAnnotation, center_mark_arms, centerline_ends, centerline_ends_reaching, lay_out,
    run_on_ends, slot_arc_ends,
};
use crate::clip::ViewMap;
use crate::compose::Bounds;
use crate::sheet::{Group, Item, Pen, Sheet};
use crate::{dxf, svg};

/// View (0, 0) at sheet (100, 100), 1:2.
fn map() -> ViewMap {
    ViewMap::new(0.5, [0.0, 0.0], [100.0, 100.0])
}

fn frame(map: &ViewMap) -> Frame<'_> {
    let mut view_box = Bounds::empty();
    view_box.add([90.0, 90.0]);
    view_box.add([130.0, 120.0]);
    Frame {
        map,
        view_box,
        text: 3.5,
        standard: Standard::Iso,
        separator: crate::DecimalSeparator::Point,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
    }
}

fn hole(center: [f64; 2], radius: f64) -> Seen {
    Seen::Circle {
        center,
        radius,
        end_on: true,
        across: [1.0, 0.0],
        arc: None,
    }
}

fn laid(
    kind: AnnotationType,
    seen: &[Seen],
    reach: CenterReach,
    pattern: Option<PenPattern>,
) -> Result<Group, String> {
    let mut annotation = ViewAnnotation::new(1, kind, Vec::new());
    annotation.reach = reach;
    annotation.pattern = pattern;
    let map = map();
    lay_out(&annotation, seen, &frame(&map), None, &[]).map(|l| l.group)
}

fn lines(g: &Group) -> Vec<(Pen, [f64; 2], [f64; 2])> {
    g.items
        .iter()
        .filter_map(|i| match i {
            Item::Line { pen, a, b } => Some((*pen, *a, *b)),
            _ => None,
        })
        .collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// How far the lines reach from `center` toward a direction of the sheet.
fn reach_toward(drawn: &[(Pen, [f64; 2], [f64; 2])], center: [f64; 2], toward: [f64; 2]) -> f64 {
    drawn
        .iter()
        .flat_map(|(_, a, b)| [*a, *b])
        .map(|p| (p[0] - center[0]) * toward[0] + (p[1] - center[1]) * toward[1])
        .fold(f64::NEG_INFINITY, f64::max)
}

#[test]
fn zero_reach_and_auto_draw_as_always() {
    let sides = [
        Seen::Line([0.0, 0.0], [0.0, 20.0]),
        Seen::Line([40.0, 0.0], [40.0, 20.0]),
    ];
    let plain = laid(
        AnnotationType::Centerline,
        &sides,
        CenterReach::default(),
        None,
    )
    .unwrap();
    // Linked alone changes nothing drawn.
    let linked = CenterReach {
        linked: true,
        ..CenterReach::default()
    };
    assert_eq!(
        laid(AnnotationType::Centerline, &sides, linked, None)
            .unwrap()
            .items,
        plain.items
    );
    let cross = laid(
        AnnotationType::CenterMark,
        &[hole([10.0, 10.0], 10.0)],
        linked,
        None,
    )
    .unwrap();
    let mut always = Group::new("center-mark");
    crate::annotate::center_mark(&mut always, [105.0, 105.0], 5.0);
    assert_eq!(cross.items, always.items);
}

#[test]
fn a_centerline_reaches_further_at_one_end_alone() {
    // Halfway between two upright edges: at sheet x 110 from y 100 - 2.5
    // to 110 + 2.5.
    let sides = [
        Seen::Line([0.0, 0.0], [0.0, 20.0]),
        Seen::Line([40.0, 0.0], [40.0, 20.0]),
    ];
    let reach = CenterReach {
        start: 4.0,
        ..CenterReach::default()
    };
    let g = laid(
        AnnotationType::Centerline,
        &sides,
        reach,
        Some(PenPattern::Phantom),
    )
    .unwrap();
    // One fitted chain from its lower end to its upper one (mitcad#4238):
    // 19 mm drawn, two long dashes with the gaps and both dots between.
    let drawn = lines(&g);
    assert_eq!(drawn.len(), 4, "{drawn:?}");
    assert!(drawn.iter().all(|(pen, _, _)| *pen == Pen::Phantom));
    let (from, to) = (drawn[0].1, drawn[drawn.len() - 1].2);
    assert!(near(from[1], 100.0 - CENTER_BEYOND - 4.0), "{from:?}");
    assert!(near(to[1], 110.0 + CENTER_BEYOND), "{to:?}");
    // The line a reference finds (view mm, 1:2): the same ends.
    let (a, b) = centerline_ends_reaching(&sides, CENTER_BEYOND / 0.5, [4.0 / 0.5, 0.0]).unwrap();
    assert!(near(a[1], -(CENTER_BEYOND + 4.0) / 0.5), "{a:?}");
    assert!(near(b[1], 20.0 + CENTER_BEYOND / 0.5), "{b:?}");
    assert_eq!(
        centerline_ends_reaching(&sides, 5.0, [0.0, 0.0]),
        centerline_ends(&sides, 5.0)
    );
    // Shortened past its other end: refused, and found nowhere.
    let crossed = CenterReach {
        start: -20.0,
        end: -3.0,
        ..CenterReach::default()
    };
    let why = laid(AnnotationType::Centerline, &sides, crossed, None).unwrap_err();
    assert!(why.contains("past one another"), "{why}");
    assert_eq!(centerline_ends_reaching(&sides, 5.0, [-40.0, -10.0]), None);
    assert!(run_on_ends([0.0, 0.0], [0.0, 0.0], 1.0, 1.0, 0.1).is_err());
}

#[test]
fn a_cross_takes_each_arm_on_its_own() {
    // A circle of 10 mm radius, 5 on the sheet: each arm 7.5 from the
    // centre at sheet (105, 105).
    let reach = CenterReach {
        right: 3.0,
        bottom: -2.0,
        ..CenterReach::default()
    };
    let g = laid(
        AnnotationType::CenterMark,
        &[hole([10.0, 10.0], 10.0)],
        reach,
        Some(PenPattern::Dashed),
    )
    .unwrap();
    // Drawn in dashes (mitcad#4238): each arm reaches as far as its
    // farthest piece.
    let drawn = lines(&g);
    assert!(drawn.len() > 4, "{drawn:?}");
    let length = |toward: [f64; 2]| reach_toward(&drawn, [105.0, 105.0], toward);
    assert!(near(length([1.0, 0.0]), 10.5));
    assert!(near(length([-1.0, 0.0]), 7.5));
    assert!(near(length([0.0, 1.0]), 7.5));
    assert!(near(length([0.0, -1.0]), 5.5));
    assert!(drawn.iter().all(|(pen, _, _)| *pen == Pen::Hidden));
    // Collapsed: refused in words.
    let collapsed = CenterReach {
        left: -7.5,
        ..CenterReach::default()
    };
    let why = laid(
        AnnotationType::CenterMark,
        &[hole([10.0, 10.0], 10.0)],
        collapsed,
        None,
    )
    .unwrap_err();
    assert!(why.contains("past its center"), "{why}");
}

#[test]
fn a_curved_slots_arc_reaches_along_itself() {
    // A quarter arc of radius 20 from 0 to 90 degrees, its ends' radius 2.
    let (from, to) = slot_arc_ends(0.0, TAU / 4.0, 20.0, 2.0, 0.0, 0.0).unwrap();
    assert!(near(from, -(2.0 + CENTER_BEYOND) / 20.0));
    assert!(near(to, TAU / 4.0 + (2.0 + CENTER_BEYOND) / 20.0));
    let (from, to) = slot_arc_ends(0.0, TAU / 4.0, 20.0, 2.0, 5.0, -1.0).unwrap();
    assert!(near(from, -(2.0 + CENTER_BEYOND + 5.0) / 20.0));
    assert!(near(to, TAU / 4.0 + (2.0 + CENTER_BEYOND - 1.0) / 20.0));
    // At most once round; a whole circle stays whole.
    let (from, to) = slot_arc_ends(0.0, TAU * 0.9, 20.0, 2.0, 50.0, 50.0).unwrap();
    assert!(near(to - from, TAU));
    assert_eq!(
        slot_arc_ends(0.0, TAU, 20.0, 2.0, -100.0, 0.0),
        Ok((0.0, TAU))
    );
    // Its ends past one another: refused.
    let why = slot_arc_ends(0.0, TAU / 4.0, 20.0, 2.0, -25.0, -25.0).unwrap_err();
    assert!(why.contains("past its other end"), "{why}");
}

#[test]
fn a_reach_is_checked_and_given_by_the_drawing() {
    let mut annotation = ViewAnnotation::new(1, AnnotationType::Linear, Vec::new());
    annotation.along = Some(crate::annotate::Along::Horizontal);
    annotation.pattern = Some(PenPattern::Dashed);
    let why = annotation.check().unwrap_err();
    assert!(why.contains("ends and a pattern of its own"), "{why}");
    let reach = CenterReach {
        start: 1e6,
        ..CenterReach::default()
    };
    assert!(reach.check().is_err());
    let mut line = ViewAnnotation::new(2, AnnotationType::Centerline, Vec::new());
    line.reach.start = 2.0;
    let defaults = mitcad_model::drawing::def::DrawingDefaults {
        center_pattern: Some(PenPattern::Chain),
        center_reach: Some(1.0),
        ..Default::default()
    };
    let drawn = line.with_drawing_defaults(&defaults);
    assert_eq!(drawn.pattern, Some(PenPattern::Chain));
    assert!(near(drawn.reach.start, 3.0) && near(drawn.reach.end, 1.0));
    // Its own pattern wins.
    line.pattern = Some(PenPattern::Phantom);
    assert_eq!(
        line.with_drawing_defaults(&defaults).pattern,
        Some(PenPattern::Phantom)
    );
}

// Center marks and centerlines drawn in their pattern fitted to their
// length (mitcad#4238, GitHub #1464): no solid cross on a middle-sized
// hole, no short centerline as one stroke.

/// View (0, 0) at sheet (100, 100), 1:1.
fn full_size() -> ViewMap {
    ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0])
}

/// An annotation of `kind` on `seen` laid out at 1:1, in `pattern`.
fn laid_full(kind: AnnotationType, seen: &[Seen], pattern: Option<PenPattern>) -> Group {
    let mut annotation = ViewAnnotation::new(1, kind, Vec::new());
    annotation.pattern = pattern;
    let map = full_size();
    lay_out(&annotation, seen, &frame(&map), None, &[])
        .unwrap_or_else(|e| panic!("{kind:?}: {e}"))
        .group
}

/// The pieces of the lines drawn along the line from `from` along the
/// unit `d` (sheet): each one's start and end along it, in order.
fn along(drawn: &[(Pen, [f64; 2], [f64; 2])], from: [f64; 2], d: [f64; 2]) -> Vec<[f64; 2]> {
    let off = |p: [f64; 2]| (d[0] * (p[1] - from[1]) - d[1] * (p[0] - from[0])).abs();
    let t = |p: [f64; 2]| d[0] * (p[0] - from[0]) + d[1] * (p[1] - from[1]);
    let mut out: Vec<[f64; 2]> = drawn
        .iter()
        .filter(|(_, a, b)| off(*a) < 1e-9 && off(*b) < 1e-9)
        .map(|(_, a, b)| [t(*a).min(t(*b)), t(*a).max(t(*b))])
        .collect();
    out.sort_by(|p, q| p[0].total_cmp(&q[0]));
    out
}

fn same_pieces(drawn: &[[f64; 2]], expected: &[[f64; 2]]) -> bool {
    drawn.len() == expected.len()
        && drawn
            .iter()
            .zip(expected)
            .all(|(p, q)| near(p[0], q[0]) && near(p[1], q[1]))
}

/// Pieces of a line from 0 to `length` in a pattern fitted to it: from end
/// to end, apart (gaps between every two), none longer than `long`, with
/// `dots` pieces of a dot's length; the piece the centre (`centre` along
/// it, if any) lies on, its start and end.
fn assert_fitted(
    pieces: &[[f64; 2]],
    length: f64,
    long: f64,
    dots: usize,
    centre: Option<f64>,
) -> Option<[f64; 2]> {
    assert!(near(pieces[0][0], 0.0), "{pieces:?}");
    assert!(near(pieces[pieces.len() - 1][1], length), "{pieces:?}");
    for pair in pieces.windows(2) {
        assert!(pair[1][0] > pair[0][1] + 0.4, "no gap: {pieces:?}");
    }
    assert!(
        pieces.iter().all(|p| p[1] - p[0] <= long + 1e-9),
        "a dash longer than the pen's: {pieces:?}"
    );
    let dotted = pieces.iter().filter(|p| near(p[1] - p[0], 0.5)).count();
    assert_eq!(dotted, dots, "{pieces:?}");
    centre.map(|c| {
        *pieces
            .iter()
            .find(|p| p[0] < c - 0.1 && p[1] > c + 0.1)
            .unwrap_or_else(|| panic!("the centre at {c} is on no dash: {pieces:?}"))
    })
}

#[test]
fn a_middle_sized_holes_cross_shows_its_gaps_and_dots() {
    // The reported case: a hole of 10 mm at 1:1, its arms 7.5 mm, which
    // drew as one unbroken dash each. Each of its two lines: a long dash
    // from the end, a dot, a short dash of 2 mm about the centre, a dot,
    // a long dash to the other end.
    let expected = [
        [0.0, 3.0],
        [4.5, 5.0],
        [6.5, 8.5],
        [10.0, 10.5],
        [12.0, 15.0],
    ];
    for g in [
        laid_full(AnnotationType::CenterMark, &[hole([0.0, 0.0], 5.0)], None),
        {
            let mut g = Group::new("center-mark");
            crate::annotate::center_mark(&mut g, [100.0, 100.0], 5.0);
            g
        },
    ] {
        let drawn = lines(&g);
        assert!(
            drawn.iter().all(|(pen, _, _)| *pen == Pen::Chain),
            "{drawn:?}"
        );
        assert_eq!(drawn.len(), 10, "{drawn:?}");
        let level = along(&drawn, [92.5, 100.0], [1.0, 0.0]);
        let upright = along(&drawn, [100.0, 92.5], [0.0, 1.0]);
        assert!(same_pieces(&level, &expected), "{level:?}");
        assert!(same_pieces(&upright, &expected), "{upright:?}");
        let centre = assert_fitted(&level, 15.0, 12.0, 2, Some(7.5)).unwrap();
        assert!(near(centre[1] - centre[0], CENTER_DASH));
    }
}

#[test]
fn a_larger_holes_cross_fits_its_long_dashes_on_each_side() {
    // A hole of 30 mm at 1:1, arms of 17.5 mm: on each side of the centre
    // dash a dot, then two long dashes of 4.75 mm with a dot between.
    let g = laid_full(AnnotationType::CenterMark, &[hole([0.0, 0.0], 15.0)], None);
    let drawn = lines(&g);
    assert!(drawn.iter().all(|(pen, _, _)| *pen == Pen::Chain));
    let expected = [
        [0.0, 4.75],
        [6.25, 6.75],
        [8.25, 13.0],
        [14.5, 15.0],
        [16.5, 18.5],
        [20.0, 20.5],
        [22.0, 26.75],
        [28.25, 28.75],
        [30.25, 35.0],
    ];
    for pieces in [
        along(&drawn, [82.5, 100.0], [1.0, 0.0]),
        along(&drawn, [100.0, 82.5], [0.0, 1.0]),
    ] {
        assert!(same_pieces(&pieces, &expected), "{pieces:?}");
        assert_fitted(&pieces, 35.0, 12.0, 4, Some(17.5));
    }
    assert_eq!(drawn.len(), 18);
    // Every size of hole drawn long-dash dotted, 8 to 60 mm: gaps and
    // dots, the centre on its short dash, no dash longer than the pen's.
    let mut diameter = 8.0;
    while diameter <= 60.0 {
        let mut g = Group::new("center-mark");
        crate::annotate::center_mark(&mut g, [0.0, 0.0], diameter / 2.0);
        let reach = diameter / 2.0 + CENTER_BEYOND;
        let pieces = along(&lines(&g), [-reach, 0.0], [1.0, 0.0]);
        let centre = assert_fitted(&pieces, 2.0 * reach, 12.0, pieces.len() / 2, Some(reach))
            .unwrap_or_else(|| panic!("{diameter}"));
        assert!(near(centre[1] - centre[0], CENTER_DASH), "{diameter}");
        diameter += 0.9;
    }
}

#[test]
fn a_small_holes_cross_stays_continuous_and_thin() {
    // A hole of 6 mm at 1:1: four thin arms from the centre, 5.5 mm each.
    let g = laid_full(AnnotationType::CenterMark, &[hole([0.0, 0.0], 3.0)], None);
    let drawn = lines(&g);
    assert_eq!(drawn.len(), 4, "{drawn:?}");
    for (pen, a, b) in &drawn {
        assert_eq!(*pen, Pen::Thin);
        assert!(near(a[0], 100.0) && near(a[1], 100.0), "{a:?}");
        assert!(near((b[0] - a[0]).hypot(b[1] - a[1]), 5.5), "{b:?}");
    }
    // Continuous by hand on a larger one: the same four arms.
    let g = laid_full(
        AnnotationType::CenterMark,
        &[hole([0.0, 0.0], 15.0)],
        Some(PenPattern::Continuous),
    );
    let drawn = lines(&g);
    assert_eq!(drawn.len(), 4, "{drawn:?}");
    assert!(
        drawn
            .iter()
            .all(|(pen, a, _)| *pen == Pen::Thin && near(a[0], 100.0) && near(a[1], 100.0))
    );
}

#[test]
fn a_short_centerline_added_by_hand_shows_its_gap_and_dot() {
    // Halfway between two upright edges 15 mm long at 1:1: 20 mm drawn, at
    // sheet x 120 from y 97.5 to 117.5; two long dashes and a dot, where
    // from its middle out it was two strokes of 10 mm.
    let sides = [
        Seen::Line([0.0, 0.0], [0.0, 15.0]),
        Seen::Line([40.0, 0.0], [40.0, 15.0]),
    ];
    let expected = [[0.0, 8.25], [9.75, 10.25], [11.75, 20.0]];
    for pattern in [None, Some(PenPattern::Chain)] {
        let g = laid_full(AnnotationType::Centerline, &sides, pattern);
        let drawn = lines(&g);
        assert!(drawn.iter().all(|(pen, _, _)| *pen == Pen::Chain));
        let pieces = along(&drawn, [120.0, 97.5], [0.0, 1.0]);
        assert_eq!(pieces.len(), drawn.len(), "{drawn:?}");
        assert!(same_pieces(&pieces, &expected), "{pieces:?}");
        assert_fitted(&pieces, 20.0, 12.0, 1, None);
    }
    // Its ends set by hand keep working: 3 mm further at its lower end.
    let mut annotation = ViewAnnotation::new(1, AnnotationType::Centerline, Vec::new());
    annotation.reach.start = 3.0;
    let map = full_size();
    let g = lay_out(&annotation, &sides, &frame(&map), None, &[])
        .unwrap()
        .group;
    let pieces = along(&lines(&g), [120.0, 94.5], [0.0, 1.0]);
    assert_fitted(&pieces, 23.0, 12.0, 1, None);
    // Continuous: one line.
    let g = laid_full(
        AnnotationType::Centerline,
        &sides,
        Some(PenPattern::Continuous),
    );
    let drawn = lines(&g);
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    let (pen, a, b) = drawn[0];
    assert_eq!(pen, Pen::Thin);
    assert!(near(a[0], 120.0) && near(a[1], 97.5), "{a:?}");
    assert!(near(b[0], 120.0) && near(b[1], 117.5), "{b:?}");
}

#[test]
fn a_cross_in_a_pattern_of_its_own_is_fitted_too() {
    // A hole of 30 mm at 1:1 dashed: dashes of 2.4 mm with gaps of 1, a
    // dash of 1 mm about the centre, no dots.
    let g = laid_full(
        AnnotationType::CenterMark,
        &[hole([0.0, 0.0], 15.0)],
        Some(PenPattern::Dashed),
    );
    let drawn = lines(&g);
    assert!(drawn.iter().all(|(pen, _, _)| *pen == Pen::Hidden));
    let pieces = along(&drawn, [82.5, 100.0], [1.0, 0.0]);
    let centre = assert_fitted(&pieces, 35.0, 3.0, 0, Some(17.5)).unwrap();
    assert!(near(centre[1] - centre[0], 1.0), "{pieces:?}");
    assert_eq!(pieces.len(), 11, "{pieces:?}");
    // Long dash double dotted: both dots on each side of the centre.
    let g = laid_full(
        AnnotationType::CenterMark,
        &[hole([0.0, 0.0], 15.0)],
        Some(PenPattern::Phantom),
    );
    let drawn = lines(&g);
    assert!(drawn.iter().all(|(pen, _, _)| *pen == Pen::Phantom));
    let pieces = along(&drawn, [100.0, 82.5], [0.0, 1.0]);
    let centre = assert_fitted(&pieces, 35.0, 12.0, 4, Some(17.5)).unwrap();
    assert!(near(centre[1] - centre[0], CENTER_DASH), "{pieces:?}");
    // Its arms each on their own still cross on the dash at the centre.
    let reach = CenterReach {
        right: 6.0,
        left: -4.0,
        ..CenterReach::default()
    };
    let mut annotation = ViewAnnotation::new(1, AnnotationType::CenterMark, Vec::new());
    annotation.reach = reach;
    let map = full_size();
    let g = lay_out(
        &annotation,
        &[hole([0.0, 0.0], 15.0)],
        &frame(&map),
        None,
        &[],
    )
    .unwrap()
    .group;
    let pieces = along(&lines(&g), [86.5, 100.0], [1.0, 0.0]);
    // 13.5 mm left of the centre (a long dash, a dot), 23.5 right of it
    // (a dot, then two long dashes with a dot between).
    let centre = assert_fitted(&pieces, 13.5 + 23.5, 12.0, 3, Some(13.5)).unwrap();
    assert!(near(centre[1] - centre[0], CENTER_DASH), "{pieces:?}");
    // What a pick takes as each arm: whole, from the centre out.
    let arms = center_mark_arms([100.0, 100.0], 15.0, &reach).unwrap();
    assert_eq!(arms[0], (MarkArm::Right, [123.5, 100.0]));
    assert_eq!(arms[1], (MarkArm::Left, [86.5, 100.0]));
    assert_eq!(arms[2], (MarkArm::Up, [100.0, 117.5]));
    assert_eq!(arms[3], (MarkArm::Down, [100.0, 82.5]));
}

#[test]
fn the_files_draw_the_pieces_the_sheet_draws() {
    let sides = [
        Seen::Line([0.0, 0.0], [0.0, 15.0]),
        Seen::Line([40.0, 0.0], [40.0, 15.0]),
    ];
    let mark = laid_full(AnnotationType::CenterMark, &[hole([0.0, 0.0], 5.0)], None);
    let line = laid_full(AnnotationType::Centerline, &sides, None);
    let pieces: Vec<_> = lines(&mark).into_iter().chain(lines(&line)).collect();
    assert_eq!(pieces.len(), 13);
    let sheet = Sheet {
        width: 297.0,
        height: 210.0,
        title: "Center marks".to_owned(),
        groups: vec![mark, line],
        widths: Default::default(),
    };
    // The SVG (and the print): each piece a line in the long-dash dotted
    // pen, none longer than its first dash, so drawn whole.
    let svg = svg::write(&sheet);
    let chained = svg
        .lines()
        .filter(|l| l.starts_with("<line ") && l.contains(r#"stroke-dasharray="12 1.5 0.5 1.5""#))
        .count();
    assert_eq!(chained, pieces.len(), "{svg}");
    // The DXF: the same pieces on the long-dash dotted layer.
    let drawing = dxf::drawing(&sheet);
    let written: Vec<([f64; 2], [f64; 2])> = drawing
        .entities
        .iter()
        .filter(|e| e.layer == Pen::Chain.layer())
        .filter_map(|e| match &e.geometry {
            mitcad_dxf::Geometry::Line { start, end } => Some(([start.x, start.y], [end.x, end.y])),
            _ => None,
        })
        .collect();
    let drawn: Vec<([f64; 2], [f64; 2])> = pieces.iter().map(|(_, a, b)| (*a, *b)).collect();
    assert_eq!(written, drawn);
}
