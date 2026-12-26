// SPDX-License-Identifier: MIT
//! Where a flange's first bend ends beside a side of the panel that leans
//! outward while the wall keeps the edge's width (mitcad#6439).

use super::*;

/// An edge of 34 mm, the panel 0.536 mm wider at the bend's start past the
/// edge's end: the wall ends at the edge's end where its width is kept, and
/// with the panel where it is not; an end short of the edge's stays.
#[test]
fn a_kept_end_stops_at_the_edges_own_end() {
    let span = [-0.536, 34.536];
    assert_eq!(kept_span(span, 34.0, (false, false)), span);
    assert_eq!(kept_span(span, 34.0, (true, false)), [0.0, 34.536]);
    assert_eq!(kept_span(span, 34.0, (false, true)), [-0.536, 34.0]);
    assert_eq!(kept_span(span, 34.0, (true, true)), [0.0, 34.0]);
    assert_eq!(kept_span([0.5, 33.0], 34.0, (true, true)), [0.5, 33.0]);
}

/// The strip's two tangent lines (its curves `slot + 3` on the panel and
/// `slot + 1` on the wall) cover the bend's spans there, measured from the
/// wall's start, and its ends join them.
#[test]
fn a_slanted_strip_covers_the_panel_and_the_wall() {
    let feature = FeatureUid(7);
    let strip = SheetPatch {
        domain: SheetDomainRef::Bend(BendId { feature, slot: 0 }),
        regions: vec![slanted_strip(feature, 40, 0.75, [-0.5, 34.25], [0.0, 34.0]).unwrap()],
        embedding: SheetEmbedding::Plane {
            front_frame: SketchFrame {
                origin: [0.0; 3],
                x_axis: [1.0, 0.0, 0.0],
                y_axis: [0.0, 1.0, 0.0],
            },
            front_to_back_sign: MaterialParity::Positive,
        },
    };
    let covers = |slot: u32| {
        let piece = generated(feature, slot);
        coverage(&side(&strip, &piece, Isometry2::IDENTITY).unwrap())
    };
    assert_eq!(covers(43), [-0.5, 34.25]);
    assert_eq!(covers(41), [0.0, 34.0]);
    let ends: Vec<_> = strip.regions[0].loops[0]
        .edges
        .iter()
        .map(|e| line(e).unwrap())
        .collect();
    assert_eq!(ends[0], ([0.0, -0.5], [0.75, 0.0]));
    assert_eq!(ends[2], ([0.75, 34.0], [0.0, 34.25]));
}
