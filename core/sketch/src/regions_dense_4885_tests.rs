// SPDX-License-Identifier: MIT
//! Regions of dense polyline drawings (mitcad#4885, GitHub
//! mitcad/Mitcad#1285): Insert DXF makes each polyline segment a line of
//! its own, so a detailed drawing is tens of thousands of curves. The
//! region search found the pairs of curves to intersect by trying every
//! pair, removed dangling pieces one layer per pass, and looked for a
//! half-edge's twin and a cycle's repeated vertices along the whole cycle:
//! each grew with the square of the curves or of a contour's segments. The
//! drawings here are generated: contours of thousands of segments, an open
//! polyline and a bridge of thousands that bound nothing, a contour that
//! touches itself, and a grid of polylines that cross mid-segment.

use std::collections::BTreeSet;
use std::f64::consts::{PI, TAU};
use std::time::Duration;

use super::EntityUid;
use super::geometry::{Curve2, P2};
use super::regions::{RegionCurve, for_near_pairs, regions};

/// The lines between consecutive points, curves from `first` on; closed
/// back to the first point when `closed`.
fn polyline(first: u32, points: &[P2], closed: bool) -> Vec<RegionCurve> {
    let n = points.len();
    let count = if closed { n } else { n - 1 };
    (0..count)
        .map(|k| {
            RegionCurve::new(
                EntityUid(first + k as u32),
                Curve2::Line {
                    a: points[k],
                    b: points[(k + 1) % n],
                },
            )
        })
        .collect()
}

/// `n` points around the origin at radius `r(angle)`, from angle 0
/// counter-clockwise; the first is exactly at (r(0), 0).
fn around(n: usize, r: impl Fn(f64) -> f64) -> Vec<P2> {
    (0..n)
        .map(|k| {
            if k == 0 {
                return [r(0.0), 0.0];
            }
            let angle = TAU * k as f64 / n as f64;
            [r(angle) * angle.cos(), r(angle) * angle.sin()]
        })
        .collect()
}

/// The wavy outer contour (radius 50 ± 5, twelve waves).
fn wavy(angle: f64) -> f64 {
    50.0 + 5.0 * (12.0 * angle).sin()
}

/// The area a closed polygon encloses (counter-clockwise positive).
fn polygon_area(points: &[P2]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|k| {
            let (a, b) = (points[k], points[(k + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// A wavy contour of `outer` segments around a round one of `inner`
/// segments (radius 20): a ring and the disk inside it.
fn ring(outer: usize, inner: usize) -> (Vec<RegionCurve>, Vec<P2>, Vec<P2>) {
    let outside = around(outer, wavy);
    let inside = around(inner, |_| 20.0);
    let mut curves = polyline(1, &outside, true);
    curves.extend(polyline(outer as u32 + 1, &inside, true));
    (curves, outside, inside)
}

#[test]
fn a_ring_of_twenty_thousand_segments_is_a_ring_and_a_disk() {
    let (curves, outside, inside) = ring(20_000, 2_000);
    let found = regions(&curves);
    assert_eq!(found.len(), 2);
    let ring = found
        .iter()
        .find(|r| r.profile.loops.len() == 2)
        .expect("the ring");
    assert_eq!(ring.profile.key.segments().count(), 20_000);
    assert_eq!(ring.profile.loops[1].segments.len(), 2_000);
    let expected = polygon_area(&outside) - polygon_area(&inside);
    assert!(
        (ring.area - expected).abs() < 1e-6 * expected,
        "{}",
        ring.area
    );
    // The polygon is close to the wavy curve's own area, π (50² + 5²/2).
    assert!((ring.area + polygon_area(&inside) - PI * 2512.5).abs() < 1e-3 * PI * 2512.5);
    let disk = found
        .iter()
        .find(|r| r.profile.loops.len() == 1)
        .expect("the disk");
    assert_eq!(disk.profile.key.segments().count(), 2_000);
    assert!((disk.area - polygon_area(&inside)).abs() < 1e-6 * disk.area);
}

/// One closed polyline around two lobes that touch at the origin (a figure
/// eight, 1 500 segments a lobe): its cycles pass the origin twice and are
/// split there, two regions.
#[test]
fn a_contour_that_touches_itself_is_two_regions() {
    let lobe = |centre: f64, from: f64| -> Vec<P2> {
        // From the origin around the circle of radius 10 about (centre, 0).
        (0..1_500)
            .map(|k| {
                if k == 0 {
                    return [0.0, 0.0];
                }
                let angle = from + TAU * k as f64 / 1_500.0;
                [centre + 10.0 * angle.cos(), 10.0 * angle.sin()]
            })
            .collect()
    };
    let mut points = lobe(10.0, PI);
    points.extend(lobe(-10.0, 0.0));
    let found = regions(&polyline(1, &points, true));
    assert_eq!(found.len(), 2);
    let circle = polygon_area(&lobe(10.0, PI));
    for region in &found {
        assert_eq!(region.profile.loops.len(), 1);
        assert_eq!(region.profile.key.segments().count(), 1_500);
        assert!(
            (region.area - circle).abs() < 1e-6 * circle,
            "{}",
            region.area
        );
    }
}

/// A small generator of numbers in [0, 1) (no randomness between runs).
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The pairs the sweep finds are those every pair compared finds,
/// including a curve whose bounds are not finite.
#[test]
fn the_sweep_finds_the_pairs_every_comparison_finds() {
    let mut numbers = Numbers(4885);
    let mut bounds: Vec<(P2, P2)> = (0..600)
        .map(|_| {
            let (x, y) = (100.0 * numbers.next(), 100.0 * numbers.next());
            let (w, h) = (8.0 * numbers.next(), 8.0 * numbers.next());
            ([x, y], [x + w, y + h])
        })
        .collect();
    bounds[17] = ([f64::NAN, 3.0], [f64::NAN, 9.0]);
    bounds[300] = ([1.0, 1.0], [f64::INFINITY, 2.0]);
    let reach = 0.5;
    let apart = |a: (P2, P2), b: (P2, P2)| {
        a.0[0] > b.1[0] + reach
            || b.0[0] > a.1[0] + reach
            || a.0[1] > b.1[1] + reach
            || b.0[1] > a.1[1] + reach
    };
    let mut every = BTreeSet::new();
    for i in 0..bounds.len() {
        for j in i + 1..bounds.len() {
            if !apart(bounds[i], bounds[j]) {
                every.insert((i, j));
            }
        }
    }
    let mut swept = Vec::new();
    for_near_pairs(&bounds, reach, |i, j| swept.push((i, j)));
    let count = swept.len();
    let swept: BTreeSet<(usize, usize)> = swept.into_iter().collect();
    assert_eq!(count, swept.len(), "a pair came twice");
    assert!(every.len() > 600, "too few pairs to tell: {}", every.len());
    assert_eq!(swept, every);
}

/// A guard against the region search growing with the square of the
/// curves again: a ring of 44 000 segments (the reported drawing has
/// about 22 000) cost some 4·10^9 steps in the pair search, the bridge
/// check and the cycle split before; the limits leave room for a loaded
/// machine.
#[test]
fn the_regions_of_a_dense_drawing_are_fast() {
    let (curves, _, _) = ring(40_000, 4_000);
    let limit = if cfg!(debug_assertions) {
        Duration::from_secs(20)
    } else {
        Duration::from_secs(4)
    };
    let start = mitcad_test_time::ThreadClock::start();
    let found = regions(&curves);
    let time = start.took();
    assert_eq!(found.len(), 2);
    mitcad_test_time::assert_within("the regions of 44 000 segments", time, limit);
}
