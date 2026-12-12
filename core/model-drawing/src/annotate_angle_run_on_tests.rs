// SPDX-License-Identifier: MIT
//! An angle's value moved beyond its arc's ends by its text offset
//! (mitcad#4437, GitHub mitcad/Mitcad#1541): the arc runs on from its
//! nearer end to the value's middle, beyond either end, under ISO and
//! ASME, and past an outside arrow's run-on; a value within the sweep
//! draws the arc as before.

use super::{AnnotationType, ArrowSide, Frame, Seen, ValueText, ViewAnnotation, lay_out};
use crate::Standard;
use crate::clip::ViewMap;
use crate::compose::{ARROW_LENGTH, Bounds};
use crate::sheet::{Group, Item, text_width};
use std::f64::consts::{FRAC_PI_2, TAU};

/// An arc as drawn: its centre, radius, start and end (radians,
/// counter-clockwise).
type Arc = ([f64; 2], f64, f64, f64);

/// The angle of two edges at right angles meeting at the view's origin,
/// its value "90°" moved by `offset`, laid out at scale 1 under `standard`
/// with this arrow choice.
fn laid(offset: Option<[f64; 2]>, arrows: Option<ArrowSide>, standard: Standard) -> Group {
    let edges = [
        Seen::Line([0.0, 0.0], [30.0, 0.0]),
        Seen::Line([0.0, 0.0], [0.0, 30.0]),
    ];
    let mut annotation = ViewAnnotation::new(1, AnnotationType::Angle, Vec::new());
    annotation.text_offset = offset;
    annotation.arrows = arrows;
    let value = ValueText {
        text: "90°".to_owned(),
        main: "90°".to_owned(),
        ..ValueText::default()
    };
    let map = ViewMap::new(1.0, [0.0, 0.0], [100.0, 100.0]);
    let mut view_box = Bounds::empty();
    view_box.add([100.0, 100.0]);
    view_box.add([140.0, 120.0]);
    let frame = Frame {
        map: &map,
        view_box,
        text: 3.5,
        standard,
        separator: crate::DecimalSeparator::Point,
        extension_gap: crate::compose::EXTENSION_GAP,
        marks: &[],
    };
    lay_out(&annotation, &edges, &frame, Some(&value), &[])
        .unwrap_or_else(|e| panic!("{offset:?}: {e}"))
        .group
}

/// The arcs drawn, in order.
fn arcs(group: &Group) -> Vec<Arc> {
    group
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
        .collect()
}

/// The same direction, whatever whole turns lie between.
fn same(a: f64, b: f64) -> bool {
    let d = (a - b).rem_euclid(TAU);
    d < 1e-9 || TAU - d < 1e-9
}

/// The baseline's middle of the single text drawn: the value's middle an
/// angle's value is written about under ISO.
fn text_middle(group: &Group) -> [f64; 2] {
    let texts: Vec<_> = group
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Text {
                at,
                height,
                angle,
                text,
                ..
            } => Some((*at, *height, *angle, text.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(texts.len(), 1, "{texts:?}");
    let (at, height, angle, text) = &texts[0];
    let half = text_width(text, *height) / 2.0;
    [at[0] + angle.cos() * half, at[1] + angle.sin() * half]
}

#[test]
fn a_value_within_the_sweep_draws_the_arc_as_before() {
    for offset in [None, Some([0.0, 0.0]), Some([2.0, 1.0]), Some([-2.0, 3.0])] {
        // ISO: the one arc of the whole sweep.
        let drawn = arcs(&laid(offset, None, Standard::Iso));
        assert_eq!(drawn.len(), 1, "{offset:?}: {drawn:?}");
        assert!(((drawn[0].3 - drawn[0].2) - FRAC_PI_2).abs() < 1e-9);
        // ASME: the arc broken for the value, every piece within the sweep.
        let drawn = arcs(&laid(offset, None, Standard::Asme));
        let first = drawn[0].2;
        for arc in &drawn {
            assert!(
                arc.2 >= first - 1e-9 && arc.3 <= first + FRAC_PI_2 + 1e-9,
                "{offset:?}: {drawn:?}"
            );
        }
    }
}

#[test]
fn a_value_beyond_either_arrow_gets_the_arc_run_on_to_it() {
    for standard in [Standard::Iso, Standard::Asme] {
        for arrows in [None, Some(ArrowSide::Outside)] {
            let outside = arrows == Some(ArrowSide::Outside);
            let mut from_end = Vec::new();
            for u in [60.0, -60.0] {
                let case = format!("{u}, {arrows:?}, {standard:?}");
                let group = laid(Some([u, 0.0]), arrows, standard);
                let drawn = arcs(&group);
                // The arc (with outside arrows, its run-on past each
                // arrow too) and the run-on to the value, last; a value
                // this far off the arc's circle breaks neither.
                assert_eq!(
                    drawn.len(),
                    if outside { 4 } else { 2 },
                    "{case}: {drawn:?}"
                );
                let arc = drawn[0];
                let run = drawn[drawn.len() - 1];
                assert!(
                    ((arc.3 - arc.2) - FRAC_PI_2).abs() < 1e-9,
                    "{case}: {arc:?}"
                );
                assert_eq!(
                    (run.0, run.1),
                    (arc.0, arc.1),
                    "{case}: about the arc's centre"
                );
                // Past the outside arrows' own run-on (an arrow and 2 mm).
                let past = if outside {
                    (ARROW_LENGTH + 2.0) / arc.1
                } else {
                    0.0
                };
                // On from the arc's end, or back to its start.
                let leaves_end = same(run.2, arc.3 + past);
                let leaves_start = same(run.3, arc.2 - past);
                assert!(leaves_end != leaves_start, "{case}: {arc:?} {run:?}");
                assert!(run.3 > run.2 + 1e-3, "{case}: {run:?}");
                from_end.push(leaves_end);
                if standard == Standard::Iso {
                    // To the value's middle.
                    let m = text_middle(&group);
                    let to = (m[1] - arc.0[1]).atan2(m[0] - arc.0[0]);
                    let far = if leaves_end { run.3 } else { run.2 };
                    assert!(same(far, to), "{case}: run on to {far}, the value at {to}");
                }
            }
            // One offset beyond each end.
            assert!(from_end[0] != from_end[1], "{arrows:?}, {standard:?}");
        }
    }
}
