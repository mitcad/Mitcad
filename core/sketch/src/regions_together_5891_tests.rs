// SPDX-License-Identifier: MIT
//! Regions picked together and found again together after a change
//! (mitcad#5891, GitHub mitcad/Mitcad#1837): a slot whose lower centre lies
//! on a wide arc, the arc cutting the slot in two and both pieces picked.
//! Moved past the arc's crest, the arc leaves the slot through its other
//! side, neither piece's own key traces an outline any longer, and the
//! piece below the arc (the slot's rounded end) was found as the piece
//! above it: the cut lost its end. The outline the two pieces made
//! together still traces the whole slot.

use std::sync::Arc;

use crate::EntityUid;
use crate::def::SketchOutput;
use crate::geometry::Curve2;
use crate::profile::SketchFrame;
use crate::regions::{RegionCurve, joined_outline, regions_and_layout};
use crate::solve::Solved;
use crate::topo::RegionKey;

/// The slot's upper centre lies this high.
const TOP: f64 = 80.0;
/// The slot's width is twice this.
const HALF: f64 = 4.0;
/// The wide arc: its centre and radius, its crest at x = 60, y = 40.
const ARC_CENTRE: [f64; 2] = [60.0, -100.0];
const ARC_RADIUS: f64 = 140.0;

/// Where the arc is at `x`: the slot's lower centre.
fn on_arc(x: f64) -> f64 {
    let dx = x - ARC_CENTRE[0];
    ARC_CENTRE[1] + (ARC_RADIUS * ARC_RADIUS - dx * dx).sqrt()
}

/// A vertical slot centred at `x`, its upper centre at TOP and its lower
/// centre on the arc: c1 its left side (upwards), c2 its upper end, c3 its
/// right side (downwards), c4 its lower end; with the arc c5 when `arc`.
fn slot(x: f64, arc: bool) -> Vec<RegionCurve> {
    let low = on_arc(x);
    let mut curves = vec![
        RegionCurve::new(
            EntityUid(1),
            Curve2::Line {
                a: [x - HALF, low],
                b: [x - HALF, TOP],
            },
        ),
        RegionCurve::new(
            EntityUid(2),
            Curve2::Arc {
                center: [x, TOP],
                radius: HALF,
                start: 0.0,
                end: std::f64::consts::PI,
            },
        ),
        RegionCurve::new(
            EntityUid(3),
            Curve2::Line {
                a: [x + HALF, TOP],
                b: [x + HALF, low],
            },
        ),
        RegionCurve::new(
            EntityUid(4),
            Curve2::Arc {
                center: [x, low],
                radius: HALF,
                start: std::f64::consts::PI,
                end: std::f64::consts::TAU,
            },
        ),
    ];
    if arc {
        curves.push(RegionCurve::new(
            EntityUid(5),
            Curve2::Arc {
                center: ARC_CENTRE,
                radius: ARC_RADIUS,
                start: 60f64.to_radians(),
                end: 120f64.to_radians(),
            },
        ));
    }
    curves
}

/// The evaluated sketch of the curves, as features find regions in it.
fn output(curves: &[RegionCurve]) -> SketchOutput {
    let (info, layout) = regions_and_layout(curves);
    SketchOutput {
        frame: SketchFrame::XY,
        plane: SketchFrame::XY,
        base: SketchFrame::XY,
        regions: info.iter().map(|r| r.profile.clone()).collect(),
        region_info: info,
        layout: Arc::new(layout),
        solved: Arc::new(Solved::default()),
        texts: Default::default(),
        moved: Default::default(),
        follow: Default::default(),
        offset_point_aliases: Default::default(),
        own: Default::default(),
        retrimmed: None,
        developed: None,
    }
}

/// The slot's area at `x`: its straight part and its two half discs.
fn slot_area(x: f64) -> f64 {
    2.0 * HALF * (TOP - on_arc(x)) + std::f64::consts::PI * HALF * HALF
}

fn keys(sketch: &SketchOutput) -> Vec<RegionKey> {
    sketch
        .region_info
        .iter()
        .map(|r| r.profile.key.clone())
        .collect()
}

#[test]
fn the_pieces_of_a_slot_picked_together_outline_the_slot() {
    // Left of the crest the arc rises to the right: it leaves the slot
    // through its right side, and cuts its lower end on the left.
    let picked = output(&slot(30.0, true));
    assert_eq!(picked.region_info.len(), 2, "{:?}", keys(&picked));
    let keys = keys(&picked);
    let both: Vec<&RegionKey> = keys.iter().collect();
    // Together they outline the slot as it is without the arc: the arc's
    // piece between them left out, the pieces of each side and of the
    // lower end joined where the arc met them.
    let alone = output(&slot(30.0, false));
    assert_eq!(alone.region_info.len(), 1);
    assert_eq!(
        joined_outline(&both).as_ref(),
        Some(&alone.region_info[0].profile.key)
    );
    // The same sketch: both pieces, the whole slot.
    let found = picked.found_together(&both).expect("the slot's outline");
    assert_eq!(found.len(), 2);

    // Past the crest (the slot's distance from the left stepped from 30
    // to 90 mm): the arc falls to the right and leaves the slot through
    // its left side. The pieces' own keys are gone; the outline they made
    // together finds both pieces again, the whole slot with its lower end.
    let moved = output(&slot(90.0, true));
    assert_eq!(moved.region_info.len(), 2);
    for key in &keys {
        assert!(moved.region(key).is_none(), "{key} is still a region");
    }
    let found = moved.found_together(&both).expect("the slot's outline");
    assert_eq!(found.len(), 2);
    let area: f64 = found.iter().map(|r| r.area.abs()).sum();
    let whole = slot_area(90.0);
    assert!(
        (area - whole).abs() < 0.01 * whole,
        "{area} of the slot's {whole}"
    );
}

#[test]
fn a_piece_picked_alone_or_pieces_apart_have_no_outline_together() {
    let picked = output(&slot(30.0, true));
    let keys = keys(&picked);
    // A part of the slot picked on purpose: no outline of its own besides.
    assert!(joined_outline(&[&keys[0]]).is_none());
    // Two slots apart share no segment.
    let mut other = slot(30.0, false);
    for (i, curve) in other.iter_mut().enumerate() {
        curve.uid = EntityUid(11 + i as u32).into();
    }
    let apart = output(&other);
    let other_key = apart.region_info[0].profile.key.clone();
    let alone = output(&slot(30.0, false));
    assert!(joined_outline(&[&alone.region_info[0].profile.key, &other_key]).is_none());
    // The same piece twice is no outline.
    assert!(joined_outline(&[&keys[0], &keys[0]]).is_none());
}
