// SPDX-License-Identifier: MIT
//! A center mark's and a centerline's ends and pattern set by hand
//! (mitcad#3466) as the sheet lays them out: zero is as always, each end
//! on its own, a curved slot's arc along itself, refused where ends would
//! cross or an arm collapse; the line a reference finds is the one drawn.

use std::f64::consts::TAU;

use crate::Standard;
use crate::annotate::{
    AnnotationType, CENTER_BEYOND, CenterReach, Frame, PenPattern, Seen, ViewAnnotation,
    centerline_ends, centerline_ends_reaching, lay_out, run_on_ends, slot_arc_ends,
};
use crate::clip::ViewMap;
use crate::compose::Bounds;
use crate::sheet::{Group, Item, Pen};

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
    let drawn = lines(&g);
    assert_eq!(drawn.len(), 2);
    assert!(drawn.iter().all(|(pen, _, _)| *pen == Pen::Phantom));
    let (from, to) = (drawn[0].2, drawn[1].2);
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
    let drawn = lines(&g);
    assert_eq!(drawn.len(), 4);
    let length = |toward: [f64; 2]| {
        drawn
            .iter()
            .map(|(_, a, b)| [b[0] - a[0], b[1] - a[1]])
            .find(|d| d[0] * toward[0] + d[1] * toward[1] > 0.0)
            .map(|d| d[0].hypot(d[1]))
            .unwrap()
    };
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
    assert!(annotation.check().is_err());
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
