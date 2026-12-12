// SPDX-License-Identifier: MIT
//! A sketch region's loop with micrometre gaps closed for a Face
//! (mitcad#4267): the reported design's outline, whose left side is two
//! lines 3e-6 mm apart, becomes a connected loop; gaps over the sketch's
//! resolution stay, and a loop already closed is unchanged.

use super::*;

fn line(slot: u32, start: [f64; 2], end: [f64; 2]) -> SheetSegment {
    SheetSegment {
        id: SheetCurveId::Generated {
            feature: crate::ids::FeatureUid(1),
            slot,
        },
        geometry: SegmentGeometry::Line { start, end },
    }
}

/// The reported outline (mm): top, the upper left side at x = -82.4999981,
/// the lower left side at x = -82.5000012 (drawn upwards, so taken
/// reversed), the bottom and the right side.
fn outline(lower_left_x: f64) -> Vec<SheetSegment> {
    vec![
        line(0, [82.5, 27.0], [-82.4999981, 27.0]),
        line(1, [-82.4999981, 27.0], [-82.4999981, -4.0]),
        line(2, [lower_left_x, -5.0], [lower_left_x, -4.0]),
        line(3, [lower_left_x, -5.0], [82.5, -5.0]),
        line(4, [82.5, -5.0], [82.5, 27.0]),
    ]
}

#[test]
fn a_loop_whose_lines_end_micrometres_apart_is_closed() {
    let mut segments = outline(-82.5000012);
    assert!(
        MaterialRegion::from_legacy(&SheetRegion {
            loops: vec![SheetLoop {
                segments: segments.clone()
            }],
        })
        .is_err(),
        "the gap fails the loop before"
    );
    close_loop_gaps(&mut segments);
    // The lower left side's upper end (its end, as it is taken reversed)
    // moved onto the upper side's lower end; nothing else moved.
    assert_eq!(
        segments[2].geometry,
        SegmentGeometry::Line {
            start: [-82.5000012, -5.0],
            end: [-82.4999981, -4.0],
        }
    );
    assert_eq!(segments[1], outline(-82.5000012)[1]);
    assert_eq!(segments[3], outline(-82.5000012)[3]);
    MaterialRegion::from_legacy(&SheetRegion {
        loops: vec![SheetLoop { segments }],
    })
    .expect("the loop is connected");
}

#[test]
fn gaps_over_the_sketch_resolution_and_closed_loops_stay() {
    // 3e-4 mm apart: over the resolution, not closed.
    let wide = outline(-82.5003);
    let mut segments = wide.clone();
    close_loop_gaps(&mut segments);
    assert_eq!(segments, wide);
    // Already closed: unchanged.
    let closed = outline(-82.4999981);
    let mut segments = closed.clone();
    close_loop_gaps(&mut segments);
    assert_eq!(segments, closed);
}
