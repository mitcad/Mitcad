// SPDX-License-Identifier: MIT
//! An angle dimension's sector (mitcad#4500): of the four the lines of its
//! two edges make, the one the placing click is in, kept as `reverse_a` /
//! `reverse_b`; Flip to Supplementary Angle turns it to the one beside it.
//! The case reported: a 45° chamfer against the line of a bore, which
//! measured 135° wherever its value was placed, measures 45° from the
//! bore line's extension when placed outside. An angle without the fields
//! (every drawing before) keeps the far ends' sector and its value; the
//! flags round-trip and are left out when false. An edge extension's line
//! as a reference runs on from its edge as the sheet draws it.

use crate::Standard;
use crate::annotate::{
    AnnotationType, Frame, Seen, ViewAnnotation, angle_rays, extension_line, flip_supplementary,
    lay_out, measure, place_sector, placed_sector,
};
use crate::clip::ViewMap;
use crate::compose::{Bounds, EXTENSION_BEYOND, EXTENSION_GAP};
use crate::sheet::Item;
use std::f64::consts::FRAC_PI_4;

type P2 = [f64; 2];

/// View (0, 0) at sheet (100, 100), 1:1.
fn map() -> ViewMap {
    ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0])
}

fn frame(map: &ViewMap) -> Frame<'_> {
    let mut view_box = Bounds::empty();
    view_box.add([60.0, 60.0]);
    view_box.add([160.0, 140.0]);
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

/// The bore's edge along x from 0 to 30 and a 45° chamfer from its end at
/// (30, 0) up to (35, 5): their corner at (30, 0), sheet (130, 100). The
/// far ends' rays point back along the bore and up the chamfer: 135°.
fn chamfer() -> [Seen; 2] {
    [
        Seen::Line([0.0, 0.0], [30.0, 0.0]),
        Seen::Line([30.0, 0.0], [35.0, 5.0]),
    ]
}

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
fn an_angle_without_a_sector_keeps_the_far_ends() {
    let seen = chamfer();
    let annotation = angle();
    assert!(near(degrees(&annotation, &seen), 135.0));
    let (c, r1, r2) = angle_rays(&annotation, &seen).unwrap();
    assert!(near(c[0], 30.0) && near(c[1], 0.0), "{c:?}");
    assert!(near(r1[0], -1.0) && near(r1[1], 0.0), "{r1:?}");
    assert!(near(r2[0], r2[1]) && r2[0] > 0.0, "{r2:?}");
    // Left out of the file when false; a file without them reads false.
    let json = serde_json::to_value(&annotation).unwrap();
    assert!(
        json.get("reverse_a").is_none() && json.get("reverse_b").is_none(),
        "{json}"
    );
    let read: ViewAnnotation =
        serde_json::from_value(serde_json::json!({"id": 1, "type": "angle", "picks": []})).unwrap();
    assert!(!read.reverse_a && !read.reverse_b);
    assert_eq!(read, annotation);
}

#[test]
fn the_flags_round_trip() {
    let mut annotation = angle();
    annotation.reverse_a = true;
    let json = serde_json::to_value(&annotation).unwrap();
    assert_eq!(json["reverse_a"], serde_json::json!(true));
    assert!(json.get("reverse_b").is_none(), "{json}");
    let read: ViewAnnotation = serde_json::from_value(json).unwrap();
    assert_eq!(read, annotation);
    annotation.reverse_b = true;
    let read: ViewAnnotation =
        serde_json::from_value(serde_json::to_value(&annotation).unwrap()).unwrap();
    assert!(read.reverse_a && read.reverse_b);
    // Another type takes no sector.
    let mut linear = ViewAnnotation::new(2, AnnotationType::Linear, Vec::new());
    linear.reverse_b = true;
    assert!(linear.check().is_err());
}

#[test]
fn the_placing_click_chooses_one_of_four_sectors() {
    let map = map();
    let frame = frame(&map);
    let seen = chamfer();
    // From the corner (130, 100): up between the bore and the chamfer, out
    // beyond the bore's end under the chamfer, down, and back under the
    // bore.
    let cases: [(P2, (bool, bool), f64); 4] = [
        ([130.0, 110.0], (false, false), 135.0),
        ([140.0, 104.0], (true, false), 45.0),
        ([130.0, 90.0], (true, true), 135.0),
        ([120.0, 96.0], (false, true), 45.0),
    ];
    for (at, sector, value) in cases {
        assert_eq!(placed_sector(&seen, &frame, at), Some(sector), "{at:?}");
        let mut annotation = angle();
        place_sector(&mut annotation, &seen, &frame, at);
        assert_eq!((annotation.reverse_a, annotation.reverse_b), sector);
        assert!(
            near(degrees(&annotation, &seen), value),
            "{at:?}: {}",
            degrees(&annotation, &seen)
        );
        // The value sits in the sector clicked: the arc's middle points
        // at the click.
        let (_, r1, r2) = angle_rays(&annotation, &seen).unwrap();
        let middle = [r1[0] + r2[0], r1[1] + r2[1]];
        let towards = [at[0] - 130.0, at[1] - 100.0];
        assert!(
            middle[0] * towards[0] + middle[1] * towards[1] > 0.0,
            "{at:?}"
        );
    }
    // Parallel edges make no corner: nothing chosen.
    let parallel = [
        Seen::Line([0.0, 0.0], [30.0, 0.0]),
        Seen::Line([0.0, 5.0], [30.0, 5.0]),
    ];
    assert_eq!(placed_sector(&parallel, &frame, [110.0, 110.0]), None);
}

#[test]
fn the_outer_sector_draws_from_the_bore_lines_extension() {
    let map = map();
    let frame = frame(&map);
    let seen = chamfer();
    let mut annotation = angle();
    annotation.line_offset = Some(15.0);
    annotation.reverse_a = true;
    let laid = lay_out(&annotation, &seen, &frame, None, &[]).unwrap();
    // The arc from the bore line's extension (0°) up to the chamfer (45°).
    let arcs: Vec<(P2, f64, f64, f64)> = laid
        .group
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Arc {
                center,
                radius,
                start,
                end,
                ..
            } => Some((*center, *radius, *start, *end)),
            _ => None,
        })
        .collect();
    assert!(
        arcs.iter().any(|(c, r, s, e)| near(c[0], 130.0)
            && near(c[1], 100.0)
            && near(*r, 15.0)
            && near(*s, 0.0)
            && near(*e, FRAC_PI_4)),
        "{arcs:?}"
    );
    // The bore's line run on past the corner to the arc: from the gap off
    // the bore's end to beyond the arc.
    let lines: Vec<(P2, P2)> = laid
        .group
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Line { a, b, .. } => Some((*a, *b)),
            _ => None,
        })
        .collect();
    assert!(
        lines.iter().any(|(a, b)| near(a[1], 100.0)
            && near(b[1], 100.0)
            && near(a[0], 130.0 + EXTENSION_GAP)
            && near(b[0], 145.0 + EXTENSION_BEYOND)),
        "{lines:?}"
    );
    // Without the flag the same arc radius lies between the far ends,
    // as always.
    annotation.reverse_a = false;
    let laid = lay_out(&annotation, &seen, &frame, None, &[]).unwrap();
    assert!(laid.group.items.iter().any(|i| matches!(
        i,
        Item::Arc { start, end, .. } if near(*start, FRAC_PI_4) && near(*end, std::f64::consts::PI)
    )));
}

#[test]
fn flip_to_supplementary_turns_the_value_and_back() {
    let map = map();
    let frame = frame(&map);
    let seen = chamfer();
    let mut annotation = angle();
    assert!(near(degrees(&annotation, &seen), 135.0));
    // Its value in the middle of its arc: the first ray turns, then back.
    flip_supplementary(&mut annotation, &seen, &frame).unwrap();
    assert_eq!((annotation.reverse_a, annotation.reverse_b), (true, false));
    assert!(near(degrees(&annotation, &seen), 45.0));
    flip_supplementary(&mut annotation, &seen, &frame).unwrap();
    assert_eq!((annotation.reverse_a, annotation.reverse_b), (false, false));
    assert!(near(degrees(&annotation, &seen), 135.0));
    // A value moved along its arc towards the bore turns the ray that
    // keeps the arc nearer it: the chamfer's, into the sector under the
    // bore.
    annotation.text_offset = Some([10.0, 0.0]);
    flip_supplementary(&mut annotation, &seen, &frame).unwrap();
    assert_eq!((annotation.reverse_a, annotation.reverse_b), (false, true));
    assert!(near(degrees(&annotation, &seen), 45.0));
    // Edges that make no angle are refused.
    let parallel = [
        Seen::Line([0.0, 0.0], [30.0, 0.0]),
        Seen::Line([0.0, 5.0], [30.0, 5.0]),
    ];
    assert!(flip_supplementary(&mut angle(), &parallel, &frame).is_err());
}

#[test]
fn an_edge_extensions_line_runs_on_from_its_edge() {
    // One edge: its reach (10 mm) and the gap (1 mm) beyond both ends, at
    // 1:2 twice as long in the view.
    let edge = [([0.0, 0.0], [30.0, 0.0])];
    let (a, b) = extension_line(&edge, 0, 10.0, 1.0, 0.5).unwrap();
    assert!(near(a[0], -22.0) && near(b[0], 52.0), "{a:?} {b:?}");
    // Two edges: from each edge's far end to 2 mm past their crossing.
    let corner = [([0.0, 0.0], [30.0, 0.0]), ([35.0, 5.0], [35.0, 20.0])];
    let (a0, b0) = extension_line(&corner, 0, 10.0, 1.0, 1.0).unwrap();
    assert!(
        near(a0[0], 0.0) && near(b0[0], 35.0 + EXTENSION_BEYOND),
        "{a0:?} {b0:?}"
    );
    let (a1, b1) = extension_line(&corner, 1, 10.0, 1.0, 1.0).unwrap();
    assert!(
        near(a1[1], 20.0) && near(b1[1], -EXTENSION_BEYOND),
        "{a1:?} {b1:?}"
    );
    // An angle between the two lines measures at their crossing, as one
    // between the edges does.
    let seen = [Seen::Line(a0, b0), Seen::Line(a1, b1)];
    assert!(near(degrees(&angle(), &seen), 90.0));
    let (c, _, _) = angle_rays(&angle(), &seen).unwrap();
    assert!(near(c[0], 35.0) && near(c[1], 0.0), "{c:?}");
    assert!(extension_line(&corner, 2, 10.0, 1.0, 1.0).is_err());
}
