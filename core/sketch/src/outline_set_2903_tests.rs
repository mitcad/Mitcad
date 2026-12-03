// SPDX-License-Identifier: MIT
//! The outline set of a sketch on a rectangular face (mitcad#2903, GitHub
//! mitcad/Mitcad#908): the face's leftover about the drawn shapes, bounded
//! by the face's edges or by the outline projected when the sketch was
//! made, is no part of it while the drawn curves bound an area, and its
//! holes do not count. Before, the leftover bounded by the projected
//! outline was a plate with the drawn circle as its hole, so Extrude
//! started with the face less the disc: Cut through the body left a plug,
//! Intersect a hole, as if the two were swapped.

use std::f64::consts::PI;

use crate::geometry::Curve2;
use crate::ids::{EntityUid, FeatureUid};
use crate::outlines::outline_set;
use crate::regions::{RegionCurve, own_area_regions};
use crate::topo::{CurveId, EdgeName, FaceName};

fn circle(id: u32, center: [f64; 2], radius: f64) -> RegionCurve {
    RegionCurve::new(
        EntityUid(id),
        Curve2::Circle {
            center,
            radius,
            start: 0.0,
        },
    )
}

fn line(id: u32, a: [f64; 2], b: [f64; 2]) -> RegionCurve {
    RegionCurve::new(EntityUid(id), Curve2::Line { a, b })
}

fn rectangle(first: u32, lo: [f64; 2], hi: [f64; 2]) -> Vec<RegionCurve> {
    let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
    (0..4)
        .map(|i| line(first + i as u32, corners[i], corners[(i + 1) % 4]))
        .collect()
}

/// The automatic boundaries of a 60 x 40 face with a corner at the origin:
/// its four edges, and with `outline` also its outline projected when the
/// sketch was made (stored lines `c100` to `c103` on the edges).
fn automatic(outline: bool) -> Vec<RegionCurve> {
    let mut curves: Vec<RegionCurve> = rectangle(0, [0.0, 0.0], [60.0, 40.0])
        .into_iter()
        .enumerate()
        .map(|(i, mut curve)| {
            let edge = EdgeName::new(
                FaceName::new(FeatureUid(2), "end", None),
                FaceName::new(FeatureUid(2), "side", None),
            )
            .with_index(i as u32);
            curve.uid = CurveId::FaceEdge(Box::new(edge.into()));
            curve
        })
        .collect();
    if outline {
        curves.extend(rectangle(100, [0.0, 0.0], [60.0, 40.0]));
    }
    curves
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3 * b.abs().max(1.0)
}

#[test]
fn a_circle_inside_the_face_is_the_outline_set() {
    for outline in [false, true] {
        let own = vec![circle(1, [30.0, 20.0], 5.0)];
        let found = own_area_regions(&own, &automatic(outline));
        assert_eq!(found.regions.len(), 2, "{outline}: {:?}", found.regions);
        let set = outline_set(&found.regions, &found.layout);
        assert!(!set.crossing, "{outline}");
        // The disc alone: what Extrude starts with, so that Cut makes the
        // hole and Intersect keeps the cylinder.
        assert_eq!(set.regions.len(), 1, "{outline}: {set:?}");
        let disc = &found.regions[set.regions[0]];
        assert_eq!(disc.profile.key.to_string(), "r{c1}", "{outline}");
        assert!(close(disc.area, PI * 25.0), "{outline}: {}", disc.area);
        // The face less the disc is the leftover, left out.
        let leftover = found
            .regions
            .iter()
            .position(|r| r.profile.key.to_string() != "r{c1}")
            .unwrap();
        assert!(
            close(found.regions[leftover].area, 2400.0 - PI * 25.0),
            "{outline}: {}",
            found.regions[leftover].area
        );
        assert_eq!(
            set.leftover,
            if outline { vec![leftover] } else { vec![] },
            "{outline}: {set:?}"
        );
    }
}

#[test]
fn a_plate_with_a_hole_drawn_on_the_face_is_its_ring() {
    for outline in [false, true] {
        let mut own = rectangle(1, [10.0, 10.0], [50.0, 30.0]);
        own.push(circle(5, [30.0, 20.0], 5.0));
        let found = own_area_regions(&own, &automatic(outline));
        let set = outline_set(&found.regions, &found.layout);
        assert!(!set.crossing, "{outline}");
        // The ring, not the leftover with the disc inside its hole.
        assert_eq!(set.regions.len(), 1, "{outline}: {set:?}");
        let ring = &found.regions[set.regions[0]];
        assert_eq!(ring.profile.loops.len(), 2, "{outline}: {ring:?}");
        assert!(
            close(ring.area, 800.0 - PI * 25.0),
            "{outline}: {}",
            ring.area
        );
    }
}

#[test]
fn the_outline_alone_is_the_outline_set() {
    // Nothing drawn: the face's outline projected when the sketch was
    // made bounds the one region, which is the set, as before.
    let found = own_area_regions(&[], &automatic(true));
    let set = outline_set(&found.regions, &found.layout);
    assert_eq!(set.regions.len(), 1, "{set:?}");
    assert!(close(found.regions[set.regions[0]].area, 2400.0));
    assert!(set.leftover.is_empty(), "{set:?}");
    // Without the outline the face-bounded region is none, as before.
    let found = own_area_regions(&[], &automatic(false));
    let set = outline_set(&found.regions, &found.layout);
    assert!(set.regions.is_empty(), "{set:?}");
}

#[test]
fn a_line_across_the_face_keeps_both_halves() {
    // The drawn line bounds no area of its own: the halves the outline and
    // the line bound are the set, as before.
    let own = vec![line(1, [20.0, 0.0], [20.0, 40.0])];
    let found = own_area_regions(&own, &automatic(true));
    let set = outline_set(&found.regions, &found.layout);
    assert!(!set.crossing);
    assert_eq!(set.regions.len(), 2, "{set:?}");
    let mut areas: Vec<f64> = set.regions.iter().map(|&i| found.regions[i].area).collect();
    areas.sort_by(f64::total_cmp);
    assert!(
        close(areas[0], 800.0) && close(areas[1], 1600.0),
        "{areas:?}"
    );
    assert!(set.leftover.is_empty(), "{set:?}");
}
