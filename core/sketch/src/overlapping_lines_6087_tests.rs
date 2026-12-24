// SPDX-License-Identifier: MIT
//! Of two overlapping lines turned apart, the one that goes on past the
//! shared piece bounds the regions there (mitcad#6087).
//!
//! In a reported design's sketch the line `c99`, 0.0002 mm long, joins the
//! end of the line `c96` to a circle, exactly in line with `c96`. The line
//! `c101` (7 mm, turned 1.3e-4 rad from both) starts at the same point of
//! the circle and runs over `c99` within 3e-8 mm. The piece they share was
//! named after `c99`, so the extrusion's side on it lay in the plane of the
//! side on `c96` and the two were one face. The file's body has that side
//! on the plane of `c101`, a face of its own.

use crate::geometry::Curve2;
use crate::ids::EntityUid;
use crate::own_area_sliver_5975_tests::{face_edge, sketch};
use crate::regions::{Region, RegionCurve, own_area_regions, regions};

fn line(id: u32, a: [f64; 2], b: [f64; 2]) -> RegionCurve {
    RegionCurve::new(EntityUid(id), Curve2::Line { a, b })
}

/// How many pieces of a curve bound each region it bounds, in order.
fn pieces_of(found: &[Region], curve: &str) -> Vec<usize> {
    let mut counts: Vec<usize> = found
        .iter()
        .map(|r| {
            r.profile
                .key
                .segments()
                .filter(|s| s.curve.to_string() == curve)
                .count()
        })
        .filter(|n| *n > 0)
        .collect();
    counts.sort_unstable();
    counts
}

#[test]
fn the_reported_sketch_s_shared_piece_is_the_longer_line_s() {
    let own = sketch();
    for found in [
        regions(&own),
        own_area_regions(&own, &[face_edge()]).regions,
    ] {
        assert_eq!(pieces_of(&found, "c99"), Vec::<usize>::new());
        // The short piece bounds the area inside the circle, the long one
        // the wedge beside `c96`, both the area beyond the line.
        assert_eq!(pieces_of(&found, "c101"), [1, 1, 2]);
        assert_eq!(pieces_of(&found, "c96"), [1, 1]);
    }
}

/// A square of 10 mm whose lower side is drawn twice: whole by `long`, and
/// its first 0.5 mm by `short`, whose far end lies `off` beside it.
fn square(short: u32, long: u32, off: f64) -> Vec<RegionCurve> {
    vec![
        line(short, [0.0, 0.0], [0.5, off]),
        line(long, [0.0, 0.0], [10.0, 0.0]),
        line(20, [10.0, 0.0], [10.0, 10.0]),
        line(21, [10.0, 10.0], [0.0, 10.0]),
        line(22, [0.0, 10.0], [0.0, 0.0]),
        // (From the short line's end, so that the shared piece ends there.)
        line(23, [0.5, off], [0.5, 10.0]),
    ]
}

#[test]
fn lines_meant_to_coincide_keep_the_lower_id() {
    // Turned by the rounding of its positions alone (2e-9 rad).
    for off in [0.0, 1e-9] {
        let found = regions(&square(3, 5, off));
        assert_eq!(found.len(), 2, "off {off:e}");
        assert_eq!(pieces_of(&found, "c3"), [1], "off {off:e}");
        assert_eq!(pieces_of(&found, "c5"), [1], "off {off:e}");
    }
}

#[test]
fn a_line_turned_from_the_longer_one_gives_way_to_it_whatever_the_ids() {
    // 4e-6 rad: 4e-5 mm off over the longer line's 10 mm.
    for (short, long) in [(3, 5), (5, 3)] {
        let found = regions(&square(short, long, 2e-6));
        assert_eq!(found.len(), 2);
        assert_eq!(pieces_of(&found, &format!("c{short}")), Vec::<usize>::new());
        assert_eq!(pieces_of(&found, &format!("c{long}")), [1, 1]);
        let area: f64 = found.iter().map(|r| r.area).sum();
        assert!((area - 100.0).abs() < 1e-3, "{area}");
    }
}
