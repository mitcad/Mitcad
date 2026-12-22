// SPDX-License-Identifier: MIT
//! What the offsets make of a pocket's region, in words, for the tests of
//! a refused pocket (mitcad#5770): which of the offsets' steps went wrong
//! when a pocket's passes come into an island.

use cavalier_contours::polyline::internal::raw_pline_offset::{RawOffsetResult, create_raw_offset};
use cavalier_contours::polyline::{PlineSource, Polyline};
use cavalier_contours::shape_algorithms::{IndexedPolyline, ShapeOffsetOptions};

use super::islands::{offset_shape, own_offset_steps, region_offset};
use crate::geom::{Contour, Region};
use crate::toolpath::arc_sweep;

/// What the offsets make of a region at the rings a pocket cuts (`wall`,
/// then `stepover` apart, for 2.5 mm): each outline's points as given and
/// as the offsets take it (`islands::simplified`); at each ring, each
/// outline's own offset alone where the offsets' own step and
/// `islands::own_offset` give different loops or a loop is not all the
/// ring's distance from it (a stretch lost or kept wrongly): the loops'
/// counts and areas both ways, the raw offset's folded pieces, the wrong
/// loops' points, areas and distances; and the pieces of the region's
/// offset (`islands::region_offset`) that come
/// nearer an outline than the ring, with how far they are from the refused
/// place `at`. Outline 0 is the outer one, then the islands in order.
pub(crate) fn offsets_detail(
    region: &Region,
    wall: f64,
    stepover: f64,
    at: Option<[f64; 3]>,
) -> String {
    const OFF: f64 = 1e-3;
    let options = ShapeOffsetOptions::default();
    let shape = offset_shape(region);
    let given: Vec<&Contour> = std::iter::once(&region.outer)
        .chain(region.islands.iter())
        .collect();
    let mut lines = Vec::new();
    let counts: Vec<String> = given.iter().map(|c| c.vertices.len().to_string()).collect();
    let taken: Vec<String> = shape
        .ccw_plines
        .iter()
        .chain(shape.cw_plines.iter())
        .map(|p| p.polyline.vertex_count().to_string())
        .collect();
    lines.push(format!(
        "outlines' points as given [{}], as the offsets take them [{}] (outer and floors first, \
         then the islands)",
        counts.join(", "),
        taken.join(", ")
    ));
    if let Some(p) = at {
        let d: Vec<String> = given
            .iter()
            .map(|c| format!("{:.4}", c.distance_to([p[0], p[1]])))
            .collect();
        lines.push(format!(
            "the refused place {p:?} is [{}] mm from the outlines",
            d.join(", ")
        ));
    }
    let sources: Vec<(&IndexedPolyline<f64>, Contour)> = shape
        .ccw_plines
        .iter()
        .chain(shape.cw_plines.iter())
        .map(|p| (p, Contour::from_pline(&p.polyline)))
        .collect();
    let steps = if stepover > 1e-6 {
        (2.5 / stepover).ceil() as usize
    } else {
        0
    };
    let mut d = wall;
    for _ in 0..=steps.min(25) {
        for (j, (p, source)) in sources.iter().enumerate() {
            // The offsets' own step, the raw offset's folded pieces and
            // the loops the offsets now take (`islands::own_offset`).
            let library = p.parallel_offset_for_shape(d, &options);
            let raw: RawOffsetResult<Polyline<f64>> =
                create_raw_offset(&p.polyline, d, options.pos_equal_eps);
            let folds = raw.invalid_segment_indexes.len();
            let (own, how) = own_offset_steps(p, d, &options);
            let mut wrong = Vec::new();
            for (k, l) in own.iter().enumerate() {
                let (mut nearest, mut near_at, mut farthest) = (f64::INFINITY, [0.0; 2], 0.0f64);
                for q in samples(&Contour::from_pline(l)) {
                    let e = source.distance_to(q);
                    farthest = farthest.max(e);
                    if e < nearest {
                        (nearest, near_at) = (e, q);
                    }
                }
                if nearest < d - OFF || farthest > d + OFF {
                    wrong.push(format!(
                        "loop {k} ({} points, area {:.4} mm2) runs {nearest:.4} to {farthest:.4} \
                         mm from it, nearest at {near_at:?}",
                        l.vertex_count(),
                        l.area()
                    ));
                }
            }
            let areas = |ls: &[Polyline<f64>]| -> String {
                let a: Vec<String> = ls.iter().map(|l| format!("{:.4}", l.area())).collect();
                a.join(", ")
            };
            if !wrong.is_empty() || areas(&library) != areas(&own) {
                lines.push(format!(
                    "ring {d:.4}: outline {j} alone: the offsets' own step gives {} loops \
                     (areas [{}]), its raw offset has {folds} folded pieces, the offsets now \
                     take {} loops (areas [{}]: {} crossings, {} stretches, {} kept, {} dead \
                     ends, {} loops, {} folds){}{}",
                    library.len(),
                    areas(&library),
                    own.len(),
                    areas(&own),
                    how.cuts,
                    how.stretches,
                    how.kept,
                    how.dead_ends,
                    how.loops,
                    how.folds,
                    if wrong.is_empty() { "" } else { "; " },
                    wrong.join("; ")
                ));
            }
        }
        let s = region_offset(&shape, d);
        for (k, l) in s.ccw_plines.iter().chain(s.cw_plines.iter()).enumerate() {
            let pts = samples(&Contour::from_pline(&l.polyline));
            for (j, o) in given.iter().enumerate() {
                let Some((lo, hi)) = o.bounds() else {
                    continue;
                };
                let mut nearest: Option<(f64, [f64; 2])> = None;
                for &q in &pts {
                    if q[0] < lo[0] - d || q[1] < lo[1] - d || q[0] > hi[0] + d || q[1] > hi[1] + d
                    {
                        continue;
                    }
                    let e = o.distance_to(q);
                    if nearest.is_none_or(|(n, _)| e < n) {
                        nearest = Some((e, q));
                    }
                }
                if let Some((e, q)) = nearest
                    && e < d - OFF
                {
                    let from_at = at.map_or(f64::NAN, |a| (q[0] - a[0]).hypot(q[1] - a[1]));
                    lines.push(format!(
                        "ring {d:.4}: the region's offset loop {k} ({} points) comes {e:.4} mm \
                         from outline {j} at {q:?}, {from_at:.3} mm from the refused place",
                        l.polyline.vertex_count()
                    ));
                }
            }
        }
        d += stepover;
    }
    if lines.len() == 1 + usize::from(at.is_some()) {
        lines.push("every ring is at its distance from every outline".to_string());
    }
    lines.truncate(40);
    lines.join("\n")
}

/// Points along an outline: each piece's start and three more points
/// along it (on the arc for an arc).
pub(crate) fn samples(c: &Contour) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for s in c.segments() {
        for k in 0..4 {
            let t = f64::from(k) / 4.0;
            out.push(match s.arc {
                Some((center, ccw)) => {
                    let sweep = arc_sweep(s.start, s.end, center, ccw);
                    let r = (s.start[0] - center[0]).hypot(s.start[1] - center[1]);
                    let a = (s.start[1] - center[1]).atan2(s.start[0] - center[0]) + sweep * t;
                    [center[0] + r * a.cos(), center[1] + r * a.sin()]
                }
                None => [
                    s.start[0] + (s.end[0] - s.start[0]) * t,
                    s.start[1] + (s.end[1] - s.start[1]) * t,
                ],
            });
        }
    }
    out
}
