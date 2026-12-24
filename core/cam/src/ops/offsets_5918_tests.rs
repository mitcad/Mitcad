// SPDX-License-Identifier: MIT
//! Where pieces a few micrometres long cross, found in every operation that
//! offsets outlines (mitcad#5918, the follow-up of mitcad#5770).
//!
//! Pocket's rings found that the offsets' own intersection takes two pieces
//! a few micrometres long crossing at a small angle as parallel, so the
//! crossing that closes a fold off, or where the rings of two outlines
//! meet, was missed and whole rings were left out. Every operation that
//! offsets outlines now takes its offsets from Pocket's
//! ([`super::shape_offset`], [`super::open_offset`]), which find the
//! crossings by which side of each other the pieces' ends lie on, for arcs
//! as for straight pieces. Here, on the cases that broke Pocket (the
//! default font's "Lyz" at 8 to 20 mm and the counter of its o at 16 mm,
//! end mills of 1 to 6 mm, the outlines as given and as Pocket takes them)
//! and on two outlines whose rings meet in pieces a few micrometres long,
//! each operation keeps every pass a tool's radius off the outlines and
//! passes every place where the tool can touch them from its side: no ring
//! or pass left out, none through a letter.

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use cavalier_contours::polyline::internal::raw_pline_offset::{RawOffsetResult, create_raw_offset};
use cavalier_contours::polyline::{PlineSource, PlineVertex, Polyline};
use cavalier_contours::shape_algorithms::{Shape, ShapeOffsetOptions};
use cavalier_contours::static_aabb2d_index::{StaticAABB2DIndex, StaticAABB2DIndexBuilder};

use super::font_y_5770_tests::{
    L, L_ADVANCE, NEAR, O_COUNTER, Y_ADVANCE, Z, glyph_outline, letter, op, placed, plaque,
    y_outline,
};
use super::*;
use crate::collision::TriMesh;
use crate::geom::{Segment, Vertex};
use crate::ops::adaptive::Adaptive;
use crate::ops::contour::{ContourOp, Side, contour_loops};
use crate::ops::path::{Winding, seg_bounds, seg_distance};
use crate::ops::pocket_outside::far_box;
use crate::ops::rest::{RestOp, rest};
use crate::ops::roughing::{Roughing3dOp, roughing};
use crate::ops::surface::Surface;
use crate::toolpath::{Move, move_points};
use crate::turning::profile::{PV, tool_path};

/// How near a pass must come to where the tool touches an outline (mm);
/// the passes are taken every hundredth of a millimetre.
const TOUCH: f64 = 0.02;

/// The text heights and the end mills of the letter plaques.
const EMS: [f64; 4] = [8.0, 12.0, 16.0, 20.0];
const TOOLS: [f64; 4] = [1.0, 2.0, 3.175, 6.0];

/// The radius of the round islands whose rings meet (mm).
const ISLAND: f64 = 5.0;

/// The bottom of the letter plaques' pockets ([`op`]).
const BOTTOM: f64 = -2.5;

/// The outlines the tool keeps off: their pieces indexed by the box round
/// each, for the distance from a point, and where the tool may stand
/// (inside the outer outline, outside the islands), by winding numbers
/// that try only the pieces at the point's height. The checks ask both
/// for every hundredth of a millimetre of the passes, round islands of
/// thousands of arcs (mitcad#5987: an arc's box was its whole circle's,
/// and every point was tried against every piece).
struct Walls {
    segments: Vec<Segment>,
    index: Option<StaticAABB2DIndex<f64>>,
    outer: Option<Winding>,
    islands: Vec<Winding>,
}

impl Walls {
    /// Inside `outer` (none: everywhere) and outside the closed ones of
    /// `islands`, the tool kept off all of them.
    fn new(outer: Option<&Contour>, islands: &[Contour]) -> Walls {
        let segments: Vec<Segment> = outer
            .into_iter()
            .chain(islands)
            .flat_map(|c| c.segments())
            .collect();
        let mut builder = StaticAABB2DIndexBuilder::new(segments.len());
        for s in &segments {
            let (lo, hi) = seg_bounds(s);
            builder.add(lo[0], lo[1], hi[0], hi[1]);
        }
        Walls {
            index: builder.build().ok(),
            segments,
            outer: outer.map(|c| Winding::new(c.to_pline())),
            islands: islands
                .iter()
                .filter(|c| c.closed)
                .map(|c| Winding::new(c.to_pline()))
                .collect(),
        }
    }

    /// Whether the tool's center may stand at `q`: inside the outer
    /// outline, outside every island.
    fn free(&self, q: [f64; 2]) -> bool {
        let within = |w: &Winding| w.number(q) != 0;
        self.outer.as_ref().is_none_or(within) && !self.islands.iter().any(within)
    }

    /// The least distance from `q` to the outlines when it is under
    /// `limit`.
    fn nearer_than(&self, q: [f64; 2], limit: f64) -> Option<f64> {
        let near = |i: usize| Some(seg_distance(&self.segments[i], q)).filter(|&e| e < limit);
        let found: Vec<f64> = match &self.index {
            Some(index) if limit > 0.0 => index
                .query(q[0] - limit, q[1] - limit, q[0] + limit, q[1] + limit)
                .into_iter()
                .filter_map(near)
                .collect(),
            Some(_) => Vec::new(),
            None => (0..self.segments.len()).filter_map(near).collect(),
        };
        found.into_iter().reduce(f64::min)
    }

    /// Whether a tool center `d` from the outlines fits at `q`.
    fn clear(&self, q: [f64; 2], d: f64) -> bool {
        self.free(q) && self.nearer_than(q, d - 1e-6).is_none()
    }
}

/// Where the tool's center touches the straight pieces of `c` from one
/// side, `d` from them: the middle of each piece and points every quarter
/// of a millimetre along a longer one, moved `d` along the piece's normal
/// to its left (`left`) or right; only those where the tool fits
/// (`clear`), `d` from everything else.
fn touch_points(
    c: &Contour,
    d: f64,
    left: bool,
    clear: impl Fn([f64; 2]) -> bool,
) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for s in c.segments() {
        if s.arc.is_some() {
            continue;
        }
        let (dx, dy) = (s.end[0] - s.start[0], s.end[1] - s.start[1]);
        let len = dx.hypot(dy);
        if len < 1e-9 {
            continue;
        }
        let n = if left {
            [-dy / len, dx / len]
        } else {
            [dy / len, -dx / len]
        };
        let k = (len / 0.25).ceil().max(1.0) as usize;
        for i in 0..k {
            let t = (i as f64 + 0.5) / k as f64;
            let q = [
                s.start[0] + dx * t + d * n[0],
                s.start[1] + dy * t + d * n[1],
            ];
            if clear(q) {
                out.push(q);
            }
        }
    }
    out
}

/// Where the tool's center touches a round island of radius [`ISLAND`]
/// from outside, `d` from it, every quarter of a millimetre round it;
/// only those where the tool fits (`clear`).
fn circle_touch(center: [f64; 2], d: f64, clear: impl Fn([f64; 2]) -> bool) -> Vec<[f64; 2]> {
    let r = ISLAND + d;
    let n = (TAU * r / 0.25).ceil() as usize;
    (0..n)
        .map(|k| {
            let a = TAU * k as f64 / n as f64;
            [center[0] + r * a.cos(), center[1] + r * a.sin()]
        })
        .filter(|&q| clear(q))
        .collect()
}

/// The passes' points, looked up in cells [`TOUCH`] wide.
struct Passes(HashMap<(i64, i64), Vec<[f64; 2]>>);

fn cell(p: [f64; 2]) -> (i64, i64) {
    ((p[0] / TOUCH).floor() as i64, (p[1] / TOUCH).floor() as i64)
}

impl Passes {
    fn new(points: &[[f64; 2]]) -> Passes {
        let mut map: HashMap<(i64, i64), Vec<[f64; 2]>> = HashMap::new();
        for &p in points {
            map.entry(cell(p)).or_default().push(p);
        }
        Passes(map)
    }

    /// Whether a pass comes within [`TOUCH`] of `q`.
    fn near(&self, q: [f64; 2]) -> bool {
        let (i, j) = cell(q);
        (i - 1..=i + 1).any(|a| {
            (j - 1..=j + 1).any(|b| {
                self.0
                    .get(&(a, b))
                    .is_some_and(|v| v.iter().any(|p| (p[0] - q[0]).hypot(p[1] - q[1]) <= TOUCH))
            })
        })
    }
}

/// Points along outlines (the tool center's loops) every hundredth of a
/// millimetre.
fn loop_points(loops: &[Contour]) -> Vec<[f64; 2]> {
    loops
        .iter()
        .flat_map(|l| Path::of(l).samples(0.01))
        .collect()
}

/// Points of a toolpath's cutting moves at `z` (lines and arcs, both ends
/// at `z`) every hundredth of a millimetre.
fn cuts_at(p: &Toolpath, z: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let mut at: Option<[f64; 3]> = None;
    for m in &p.moves {
        if let (Some(from), Move::Line { .. } | Move::Arc { .. }) = (at, m) {
            let mut prev = from;
            for q in move_points(from, m, 1e-5) {
                if (prev[2] - z).abs() < 1e-9 && (q[2] - z).abs() < 1e-9 {
                    let n = ((q[0] - prev[0]).hypot(q[1] - prev[1]) / 0.01)
                        .ceil()
                        .max(1.0) as usize;
                    for k in 0..=n {
                        let t = k as f64 / n as f64;
                        out.push([
                            prev[0] + (q[0] - prev[0]) * t,
                            prev[1] + (q[1] - prev[1]) * t,
                        ]);
                    }
                }
                prev = q;
            }
        }
        at = Some(m.to());
    }
    out
}

/// No pass where the tool may not stand nor nearer the outlines than `d`
/// (less the offsets' half micrometre and the micrometre within which
/// they take finely sampled curves, [`NEAR`]).
fn assert_kept_off(walls: &Walls, d: f64, points: &[[f64; 2]], what: &str) {
    assert_kept_off_or(walls, d, points, what, String::new);
}

/// [`assert_kept_off`], with what `report` tells when a pass is too near.
fn assert_kept_off_or(
    walls: &Walls,
    d: f64,
    points: &[[f64; 2]],
    what: &str,
    report: impl FnOnce() -> String,
) {
    assert!(!points.is_empty(), "{what}: nothing cut");
    for &q in points {
        assert!(
            walls.free(q),
            "{what}: a pass inside an island or outside the outline at {q:?}"
        );
        if let Some(e) = walls.nearer_than(q, d - NEAR) {
            panic!(
                "{what}: a pass {e} mm from an outline at {q:?}, {d} mm wanted; {}",
                report()
            );
        }
    }
}

/// Every place in `touch` passed within [`TOUCH`]: no ring or pass left
/// out.
fn assert_touched(touch: &[[f64; 2]], passes: &Passes, what: &str) {
    assert_touched_or(touch, passes, what, String::new);
}

/// [`assert_touched`], with what `report` tells when places are missed.
fn assert_touched_or(
    touch: &[[f64; 2]],
    passes: &Passes,
    what: &str,
    report: impl FnOnce() -> String,
) {
    assert!(
        !touch.is_empty(),
        "{what}: the tool touches the outline nowhere"
    );
    let missed: Vec<[f64; 2]> = touch.iter().copied().filter(|&q| !passes.near(q)).collect();
    if !missed.is_empty() {
        panic!(
            "{what}: {} of {} places where the tool touches the outline are not passed, the \
             first at {:?}; {}",
            missed.len(),
            touch.len(),
            missed.first(),
            report()
        );
    }
}

/// What the offsets make of the closed outline `c` shrunk by `d` as
/// Contour inside takes it, for a failure's report: the raw offset, the
/// outline's own loops ([`islands::own_offset_steps`], each loop's vertex
/// count, area and length), the offsets' own loops and the region's.
fn inside_report(c: &Contour, d: f64) -> String {
    let options = ShapeOffsetOptions::default();
    let shape = Shape::from_plines([c.oriented(true).to_pline()]);
    let Some(p) = shape.ccw_plines.first() else {
        return "no outline".to_string();
    };
    let raw: RawOffsetResult<Polyline<f64>> =
        create_raw_offset(&p.polyline, d, options.pos_equal_eps);
    let (own, steps) = islands::own_offset_steps(p, d, &options);
    let library = p.parallel_offset_for_shape(d, &options);
    let region = islands::region_offset(&shape, d);
    let sum = |l: &Polyline<f64>| (l.vertex_count(), l.area(), l.path_length());
    format!(
        "raw offset: {} vertices, {} folded pieces; own loops {steps:?}: {:?}; the offsets' own \
         loops: {:?}; the region's: {:?}",
        raw.polyline.vertex_count(),
        raw.invalid_segment_indexes.len(),
        own.iter().map(sum).collect::<Vec<_>>(),
        library.iter().map(sum).collect::<Vec<_>>(),
        region
            .ccw_plines
            .iter()
            .chain(&region.cw_plines)
            .map(|l| sum(&l.polyline))
            .collect::<Vec<_>>()
    )
}

/// What the offsets make of `shape` `d` in from its outlines, for a
/// failure's report: each outline's own loops
/// ([`islands::own_offset_steps`], each loop's vertex count, area and
/// length) and the region's loops.
fn region_report(shape: &Shape<f64>, d: f64) -> String {
    let options = ShapeOffsetOptions::default();
    let sum = |l: &Polyline<f64>| (l.vertex_count(), l.area(), l.path_length());
    let mut out = String::new();
    for (k, p) in shape.ccw_plines.iter().chain(&shape.cw_plines).enumerate() {
        let (own, steps) = islands::own_offset_steps(p, d, &options);
        out.push_str(&format!(
            "outline {k} ({} vertices): own loops {steps:?}: {:?}; ",
            p.polyline.vertex_count(),
            own.iter().map(sum).collect::<Vec<_>>()
        ));
    }
    let region = islands::region_offset(shape, d);
    out.push_str(&format!(
        "the region's loops: {:?}",
        region
            .ccw_plines
            .iter()
            .chain(&region.cw_plines)
            .map(|l| sum(&l.polyline))
            .collect::<Vec<_>>()
    ));
    out
}

/// An outline as Pocket takes it: its finely sampled curves in fewer
/// pieces within a micrometre ([`islands::simplified`]), the pieces of
/// uneven length that folded the offsets (mitcad#5770).
fn as_taken(c: &Contour) -> Contour {
    Contour::from_pline(&islands::simplified(&c.to_pline()))
}

/// The L, the y and the z of the default font, `em` mm high.
fn letters(em: f64) -> Vec<Contour> {
    vec![
        letter(&L, 0.0, em),
        y_outline(em),
        letter(&Z, L_ADVANCE + Y_ADVANCE, em),
    ]
}

/// The counter of the default font's o at 16 mm text, each curve in
/// `steps` steps.
fn counter(steps: u32) -> Contour {
    glyph_outline(&O_COUNTER, steps, 0.0, 16.0)
}

/// A circle of `n` arcs, counter-clockwise.
fn arc_circle(center: [f64; 2], r: f64, n: usize) -> Contour {
    let sweep = TAU / n as f64;
    let bulge = (sweep / 4.0).tan();
    Contour::closed(
        (0..n)
            .map(|k| {
                let a = sweep * k as f64;
                Vertex::new(center[0] + r * a.cos(), center[1] + r * a.sin(), bulge)
            })
            .collect(),
    )
}

/// A circle of `n` straight pieces, counter-clockwise.
fn polygon_circle(center: [f64; 2], r: f64, n: usize) -> Contour {
    let points: Vec<[f64; 2]> = (0..n)
        .map(|k| {
            let a = TAU * k as f64 / n as f64;
            [center[0] + r * a.cos(), center[1] + r * a.sin()]
        })
        .collect();
    Contour::polygon(&points)
}

/// Two round islands of radius [`ISLAND`], each of `n` arcs, whose rings
/// `wall` from them meet at a fifth of a radian in a rectangle: the
/// region, the islands' centers and the two points where the rings meet
/// (each `wall` from both islands).
fn two_islands(wall: f64, n: usize) -> (Region, [[f64; 2]; 2], [[f64; 2]; 2]) {
    let ring = ISLAND + wall;
    let half: f64 = 0.1;
    let apart = 2.0 * ring * half.cos();
    let across = ring * half.sin();
    let centers = [[0.0, 0.0], [apart, 0.0]];
    let m = ring + 6.0;
    let region = Region::new(
        Contour::rectangle([-m, -m], [apart + m, m]),
        centers.iter().map(|&c| arc_circle(c, ISLAND, n)).collect(),
    );
    let meet = [[apart / 2.0, across], [apart / 2.0, -across]];
    (region, centers, meet)
}

/// Where the tool touches the two islands of [`two_islands`] from
/// outside, and the two points where their rings meet.
fn two_islands_touch(
    walls: &Walls,
    wall: f64,
    centers: [[f64; 2]; 2],
    meet: [[f64; 2]; 2],
) -> Vec<[f64; 2]> {
    let mut touch: Vec<[f64; 2]> = centers
        .iter()
        .flat_map(|&c| circle_touch(c, wall, |q| walls.clear(q, wall)))
        .collect();
    touch.extend(meet);
    touch
}

/// A contour of `contours` on `side`, from 0 down to -6.
fn contour_op(contours: Vec<Contour>, side: Side) -> ContourOp {
    ContourOp {
        contours,
        side,
        direction: Direction::Climb,
        depths: Depths {
            top: 0.0,
            bottom: -6.0,
            step_down: 3.0,
        },
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        stock_to_leave: 0.0,
        cutting: Cutting {
            spindle_rpm: 18000.0,
            feed: 1000.0,
            plunge_feed: 300.0,
            ramp_feed: None,
        },
        entry: Entry::Plunge,
        tabs: None,
        ramp: None,
        lead: None,
        extension: 0.0,
        sides: Vec::new(),
        finishing: None,
        finish_feed: None,
        repeat_finishing: false,
        finishing_overlap: 0.0,
        finishing_stepdowns: None,
        finish_at_final_depth: false,
        order_by_depth: false,
        lead_out: None,
        entry_points: Vec::new(),
    }
}

/// Two pieces a few micrometres long, one of them or both arcs, that
/// cross at a small angle (a ring's joining arcs round finely sampled
/// curves, the rings of round islands drawn as arcs): found crossing at
/// the one point, and pieces moved a hair apart found apart.
#[test]
fn arc_pieces_a_few_micrometres_long_are_found_crossing() {
    // How near the origin the crossing is found (mm): an arc's center
    // comes from its chord of 5 um and its bulge, some 1e-11 mm off, which
    // moves a crossing at 0.005 rad by some 1e-8 mm along it.
    const AT: f64 = 1e-7;
    // An arc of 5 um on the circle of radius 1 round (0, -1), its middle
    // at the origin, counter-clockwise.
    let half: f64 = 2.5e-6;
    let arc = |center: [f64; 2], mid: f64, lift: f64| {
        let at = |a: f64| PlineVertex::new(center[0] + a.cos(), center[1] + a.sin() + lift, 0.0);
        let mut v1 = at(mid - half);
        v1.bulge = (half / 2.0).tan();
        (v1, at(mid + half))
    };
    let (a1, a2) = arc([0.0, -1.0], PI / 2.0, 0.0);
    // A straight piece of 8 um through the origin at 0.005 rad.
    let (l1, l2) = (
        PlineVertex::new(-4e-6, -2e-8, 0.0),
        PlineVertex::new(4e-6, 2e-8, 0.0),
    );
    for found in [
        islands::crossings(l1, l2, a1, a2, 1e-5),
        islands::crossings(a1, a2, l1, l2, 1e-5),
    ] {
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].x.abs() < AT && found[0].y.abs() < AT, "{found:?}");
    }
    // Lifted by 0.1 um the line meets the circle 20 um away: apart.
    let (m1, m2) = (
        PlineVertex::new(-4e-6, -2e-8 + 1e-7, 0.0),
        PlineVertex::new(4e-6, 2e-8 + 1e-7, 0.0),
    );
    assert!(islands::crossings(m1, m2, a1, a2, 1e-5).is_empty());
    // An arc of the circle of radius 1 through the origin tilted by 0.005
    // rad: the two arcs cross at the origin.
    let s: f64 = 0.005;
    let tilted = [s, -(1.0 - s * s).sqrt()];
    let (b1, b2) = arc(tilted, (-tilted[1]).atan2(-tilted[0]), 0.0);
    let found = islands::crossings(a1, a2, b1, b2, 1e-5);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].x.abs() < AT && found[0].y.abs() < AT, "{found:?}");
    // Lifted by 1 um the circles meet 200 um away: apart.
    let (c1, c2) = arc(tilted, (-tilted[1]).atan2(-tilted[0]), 1e-6);
    assert!(islands::crossings(a1, a2, c1, c2, 1e-5).is_empty());
}

/// The area two discs of radii `r1` and `r2`, `d` apart, have in common.
fn lens_area(r1: f64, r2: f64, d: f64) -> f64 {
    let a1 = r1 * r1 * ((d * d + r1 * r1 - r2 * r2) / (2.0 * d * r1)).acos();
    let a2 = r2 * r2 * ((d * d + r2 * r2 - r1 * r1) / (2.0 * d * r2)).acos();
    let k = ((-d + r1 + r2) * (d + r1 - r2) * (d - r1 + r2) * (d + r1 + r2)).sqrt();
    a1 + a2 - k / 2.0
}

/// The rings of two outlines that meet at a small angle in pieces a few
/// micrometres long (round islands of 15000 straight pieces, their rings
/// with joining arcs shorter still, or of 15000 arcs; a round outline
/// round a round island near it): the region's offset makes them one
/// ring, every point of it the ring's distance from the nearer outline,
/// round the area the two discs cover together.
#[test]
fn the_rings_of_two_outlines_meeting_in_micrometre_pieces_are_one() {
    let d = 1.0;
    let n = 15000;
    let ring = ISLAND + d;
    let half: f64 = 0.15;
    let apart = 2.0 * ring * half.cos();
    for arcs in [false, true] {
        let circle = |c: [f64; 2], r: f64| {
            if arcs {
                arc_circle(c, r, n)
            } else {
                polygon_circle(c, r, n)
            }
        };
        let what = if arcs { "arcs" } else { "straight pieces" };
        // Two islands.
        let outer = Contour::rectangle([-20.0, -20.0], [40.0, 20.0]);
        let shape = Shape::from_plines([
            outer.oriented(true).to_pline(),
            circle([0.0, 0.0], ISLAND).oriented(false).to_pline(),
            circle([apart, 0.0], ISLAND).oriented(false).to_pline(),
        ]);
        let offset = islands::region_offset(&shape, d);
        assert_eq!(offset.cw_plines.len(), 1, "{what}: the islands' rings");
        assert_eq!(offset.ccw_plines.len(), 1, "{what}: the outer outline's");
        let joined = &offset.cw_plines[0].polyline;
        let union = 2.0 * PI * ring * ring - lens_area(ring, ring, apart);
        assert!(
            (joined.area().abs() - union).abs() < 1e-4 * union,
            "{what}: the ring round both islands holds {} mm², {union} wanted",
            joined.area().abs()
        );
        for q in offsets_detail::samples(&Contour::from_pline(joined)) {
            let e = [
                q[0].hypot(q[1]) - ISLAND,
                (q[0] - apart).hypot(q[1]) - ISLAND,
            ];
            assert!(
                e[0] >= d - 1e-3 && e[1] >= d - 1e-3 && (e[0].min(e[1]) - d).abs() <= 1e-3,
                "{what}: the ring is {e:?} mm from the islands at {q:?}"
            );
        }
        // A round outline and a round island near its wall.
        let big = 20.0;
        let near = big - d - ring + 0.1;
        let shape = Shape::from_plines([
            circle([0.0, 0.0], big).oriented(true).to_pline(),
            circle([near, 0.0], ISLAND).oriented(false).to_pline(),
        ]);
        let offset = islands::region_offset(&shape, d);
        assert_eq!(offset.ccw_plines.len(), 1, "{what}: the outline's ring");
        assert!(
            offset.cw_plines.is_empty(),
            "{what}: the island's ring is one with it"
        );
        let wall = &offset.ccw_plines[0].polyline;
        let inside = big - d;
        let area = PI * inside * inside - lens_area(inside, ring, near);
        assert!(
            (wall.area() - area).abs() < 1e-4 * area,
            "{what}: the ring holds {} mm², {area} wanted",
            wall.area()
        );
        for q in offsets_detail::samples(&Contour::from_pline(wall)) {
            let e = [big - q[0].hypot(q[1]), (q[0] - near).hypot(q[1]) - ISLAND];
            assert!(
                e[0] >= d - 1e-3 && e[1] >= d - 1e-3 && (e[0].min(e[1]) - d).abs() <= 1e-3,
                "{what}: the ring is {e:?} mm from the outlines at {q:?}"
            );
        }
    }
}

/// Pocket round two islands of 6000 arcs each whose rings meet in arcs a
/// few micrometres long: made, kept off both islands, and passing every
/// place the tool touches them and both points where the rings meet.
#[test]
fn pocket_round_two_islands_whose_rings_meet_in_micrometre_arcs() {
    for diameter in [2.0, 6.0] {
        let what = format!("{diameter} mm tool round two islands");
        let tool = Tool::flat_end_mill(1, diameter);
        let wall = tool.radius();
        let (region, centers, meet) = two_islands(wall, 6000);
        let walls = Walls::new(Some(&region.outer), &region.islands);
        let p =
            pocket(&op(region.clone()), &tool).unwrap_or_else(|e| panic!("{what}: {}", e.message));
        let points = cuts_at(&p, BOTTOM);
        assert_kept_off(&walls, wall, &points, &what);
        let touch = two_islands_touch(&walls, wall, centers, meet);
        assert_touched(&touch, &Passes::new(&points), &what);
    }
}

/// Contour outside the letters of "Lyz", as given and as Pocket takes
/// them, at every text height and end mill: the loops keep off every
/// letter and pass every place the tool touches the y from outside; and
/// outside two round islands whose rings meet in micrometre arcs.
#[test]
fn contour_outside_the_letters_goes_round_each_and_keeps_off_them() {
    for em in EMS {
        let given = letters(em);
        let walls_of = Walls::new(None, &given);
        for taken in [false, true] {
            let outlines: Vec<Contour> = if taken {
                given.iter().map(as_taken).collect()
            } else {
                given.clone()
            };
            for diameter in TOOLS {
                let what = format!(
                    "{em} mm text{}, {diameter} mm tool",
                    if taken { " as Pocket takes it" } else { "" }
                );
                let tool = Tool::flat_end_mill(1, diameter);
                let d = tool.radius();
                let loops = contour_loops(&contour_op(outlines.clone(), Side::Outside), &tool)
                    .unwrap_or_else(|e| panic!("{what}: {}", e.message));
                let points = loop_points(&loops);
                assert_kept_off_or(&walls_of, d, &points, &what, || {
                    let shape =
                        Shape::from_plines(outlines.iter().map(|c| c.oriented(true).to_pline()));
                    region_report(&shape, -d)
                });
                let y = &given[1];
                let touch = touch_points(y, d, !y.is_ccw(), |q| walls_of.clear(q, d));
                assert_touched(&touch, &Passes::new(&points), &what);
            }
        }
    }
    for diameter in [2.0, 6.0] {
        let what = format!("{diameter} mm tool outside two islands");
        let tool = Tool::flat_end_mill(1, diameter);
        let d = tool.radius();
        let (region, centers, meet) = two_islands(d, 6000);
        let walls = Walls::new(None, &region.islands);
        let loops = contour_loops(&contour_op(region.islands.clone(), Side::Outside), &tool)
            .unwrap_or_else(|e| panic!("{what}: {}", e.message));
        let points = loop_points(&loops);
        assert_kept_off(&walls, d, &points, &what);
        let touch = two_islands_touch(&walls, d, centers, meet);
        assert_touched(&touch, &Passes::new(&points), &what);
    }
}

/// Contour inside the counter of the o at 16 mm text, its curves in 48,
/// 150 and 400 steps, as given and as Pocket takes it (its pieces of
/// uneven length fold the offset by a micrometre or so): one ring kept
/// inside and off the counter, passing every place the tool touches it.
#[test]
fn contour_inside_the_os_counter_keeps_its_ring() {
    for steps in [48, 150, 400] {
        let given = counter(steps);
        let walls = Walls::new(Some(&given), &[]);
        for taken in [false, true] {
            let outline = if taken {
                as_taken(&given)
            } else {
                given.clone()
            };
            for diameter in [1.0, 2.0, 3.0, 3.175] {
                let what = format!(
                    "the o's counter in {steps} steps{}, {diameter} mm tool",
                    if taken { " as Pocket takes it" } else { "" }
                );
                let tool = Tool::flat_end_mill(1, diameter);
                let d = tool.radius();
                let loops = contour_loops(&contour_op(vec![outline.clone()], Side::Inside), &tool)
                    .unwrap_or_else(|e| {
                        panic!("{what}: {}; {}", e.message, inside_report(&outline, d))
                    });
                let points = loop_points(&loops);
                assert_kept_off(&walls, d, &points, &what);
                let touch = touch_points(&given, d, given.is_ccw(), |q| walls.clear(q, d));
                assert_touched_or(&touch, &Passes::new(&points), &what, || {
                    inside_report(&outline, d)
                });
            }
        }
    }
}

/// Contour along the y's outline taken as an open one (as Pocket takes
/// its curves), on either side: the loops keep off the outline and pass
/// every place the tool touches it from that side.
#[test]
fn contour_along_an_open_outline_keeps_to_its_side() {
    for em in [8.0, 16.0] {
        let y = as_taken(&y_outline(em));
        let open = Contour::open(y.vertices.clone());
        let walls = Walls::new(None, std::slice::from_ref(&open));
        for side in [Side::Outside, Side::Inside] {
            for diameter in TOOLS {
                let what = format!("the y at {em} mm open, {side:?}, {diameter} mm tool");
                let tool = Tool::flat_end_mill(1, diameter);
                let d = tool.radius();
                let loops = contour_loops(&contour_op(vec![open.clone()], side), &tool)
                    .unwrap_or_else(|e| panic!("{what}: {}", e.message));
                let points = loop_points(&loops);
                assert_kept_off(&walls, d, &points, &what);
                // Outside offsets to the outline's right, inside to its left.
                let touch = touch_points(&open, d, side == Side::Inside, |q| walls.clear(q, d));
                assert_touched(&touch, &Passes::new(&points), &what);
            }
        }
    }
}

/// The bottom's cuts of a pocket-like toolpath in `region` keep off its
/// outlines by `wall` and pass every place in `touch`.
fn assert_round(
    region: &Region,
    wall: f64,
    p: &Toolpath,
    touch: impl Fn(&Walls) -> Vec<[f64; 2]>,
    what: &str,
) {
    let walls = Walls::new(Some(&region.outer), &region.islands);
    let points = cuts_at(p, BOTTOM);
    assert_kept_off(&walls, wall, &points, what);
    assert_touched(&touch(&walls), &Passes::new(&points), what);
}

/// Where the tool touches the y (or another letter) from outside, `wall`
/// from it.
fn y_touch(y: &Contour, wall: f64) -> impl Fn(&Walls) -> Vec<[f64; 2]> + '_ {
    move |walls: &Walls| touch_points(y, wall, !y.is_ccw(), |q| walls.clear(q, wall))
}

/// Adaptive Clearing round "Lyz", inside the o's counter and round two
/// islands whose rings meet in micrometre arcs: kept off every outline and
/// passing every place the tool touches the y, the counter and the
/// islands (its last loops run along the walls).
#[test]
fn adaptive_clearing_round_the_letters_keeps_off_them_and_passes_their_walls() {
    for (em, diameter) in [(8.0, 2.0), (8.0, 6.0), (16.0, 3.175), (20.0, 6.0)] {
        let what = format!("adaptive, {em} mm text, {diameter} mm tool");
        let (region, y) = plaque(em, diameter);
        let tool = Tool::flat_end_mill(1, diameter);
        let mut o = op(region.clone());
        o.adaptive = Some(Adaptive::default());
        let p = pocket(&o, &tool).unwrap_or_else(|e| {
            // The walls Adaptive runs along, as it takes them.
            let walls = region_report(&region_shape(&region), tool.radius());
            panic!("{what}: {}; the walls: {walls}", e.message)
        });
        assert_round(
            &region,
            tool.radius(),
            &p,
            y_touch(&y, tool.radius()),
            &what,
        );
    }
    for diameter in [1.0, 2.0, 3.175] {
        let what = format!("adaptive in the o's counter, {diameter} mm tool");
        let outline = counter(48);
        let region = Region::new(outline.clone(), Vec::new());
        let tool = Tool::flat_end_mill(1, diameter);
        let wall = tool.radius();
        let mut o = op(region.clone());
        o.adaptive = Some(Adaptive::default());
        let p = pocket(&o, &tool).unwrap_or_else(|e| panic!("{what}: {}", e.message));
        let touch = |walls: &Walls| {
            touch_points(&outline, wall, outline.is_ccw(), |q| walls.clear(q, wall))
        };
        assert_round(&region, wall, &p, touch, &what);
    }
    let what = "adaptive round two islands, 2 mm tool";
    let tool = Tool::flat_end_mill(1, 2.0);
    let wall = tool.radius();
    let (region, centers, meet) = two_islands(wall, 6000);
    let mut o = op(region.clone());
    o.adaptive = Some(Adaptive::default());
    let p = pocket(&o, &tool).unwrap_or_else(|e| panic!("{what}: {}", e.message));
    assert_round(
        &region,
        wall,
        &p,
        |walls| two_islands_touch(walls, wall, centers, meet),
        what,
    );
}

/// The pocket `o` cleared from outside its region's outline in (Stock
/// Contours): the region's outline moved out round the stock, which is
/// the region's own box.
fn from_outside(o: &mut PocketOp, tool: &Tool) {
    let (lo, hi) = o.region.outer.bounds().expect("the region has an outline");
    let stock = [lo, hi];
    let [flo, fhi] = far_box(stock, tool.radius());
    o.region = Region::new(Contour::rectangle(flo, fhi), o.region.islands.clone());
    o.finish.stock_contours = Some(stock);
}

/// Stock Contours round each letter of "Lyz" and round two islands whose
/// rings meet in micrometre arcs: kept off the letter and the islands and
/// passing every place the tool touches them. Each letter stands in a
/// stock of its own, 4 mm and the tool's diameter round it: with all three
/// in one, the rings round the L and the y close the L's inside corner
/// off from outside the stock, which Stock Contours refuses by design.
#[test]
fn stock_contours_round_the_letters_keep_off_them_and_pass_their_walls() {
    for em in EMS {
        for diameter in TOOLS {
            let tool = Tool::flat_end_mill(1, diameter);
            let wall = tool.radius();
            for (name, outline) in ["L", "y", "z"].iter().zip(letters(em)) {
                let what =
                    format!("Stock Contours round the {name}, {em} mm text, {diameter} mm tool");
                let (lo, hi) = outline.bounds().expect("a letter has points");
                let margin = 4.0 + diameter;
                let region = Region::new(
                    Contour::rectangle(
                        [lo[0] - margin, lo[1] - margin],
                        [hi[0] + margin, hi[1] + margin],
                    ),
                    vec![outline.clone()],
                );
                let mut o = op(region);
                from_outside(&mut o, &tool);
                let p = pocket(&o, &tool).unwrap_or_else(|e| panic!("{what}: {}", e.message));
                assert_round(&o.region, wall, &p, y_touch(&outline, wall), &what);
            }
        }
    }
    let what = "Stock Contours round two islands, 2 mm tool";
    let tool = Tool::flat_end_mill(1, 2.0);
    let wall = tool.radius();
    let (region, centers, meet) = two_islands(wall, 6000);
    let mut o = op(region);
    from_outside(&mut o, &tool);
    let p = pocket(&o, &tool).unwrap_or_else(|e| panic!("{what}: {}", e.message));
    assert_round(
        &o.region,
        wall,
        &p,
        |walls| two_islands_touch(walls, wall, centers, meet),
        what,
    );
}

/// A rest clean-up of `region` after a 6 mm end mill.
fn rest_op(region: Region) -> RestOp {
    let o = op(region.clone());
    RestOp {
        region,
        previous_diameter: 6.0,
        previous_stock_to_leave: 0.0,
        direction: Direction::Climb,
        depths: o.depths,
        heights: o.heights,
        stock_to_leave: 0.0,
        cutting: o.cutting,
        entry: Entry::Plunge,
    }
}

/// Rest Machining after a 6 mm end mill round "Lyz" and round two islands
/// whose rings meet in micrometre arcs: kept off the letters and the
/// islands, into the L's inside corner, which the 6 mm tool left, and
/// through both points where the islands' rings meet. The corner is
/// checked where the tool fits in it touching both its edges (at 8 mm text
/// the y's left arm comes nearer than a 3.175 mm tool's radius there).
#[test]
fn rest_machining_round_the_letters_keeps_off_them_and_reaches_the_corners() {
    let mut corners = 0;
    for em in EMS {
        for diameter in [1.0, 2.0, 3.175] {
            let what = format!("rest, {em} mm text, {diameter} mm tool");
            let (region, _) = plaque(em, diameter);
            let tool = Tool::flat_end_mill(1, diameter);
            let wall = tool.radius();
            let p = rest(&rest_op(region.clone()), &tool)
                .unwrap_or_else(|e| panic!("{what}: {}", e.message));
            // The L's inside corner: its stem's right edge and its foot's
            // top.
            let corner = placed([385.0, 166.0], 0.0, em);
            let q = [corner[0] + wall, corner[1] + wall];
            let walls = Walls::new(Some(&region.outer), &region.islands);
            if walls.clear(q, wall) {
                corners += 1;
                assert_round(&region, wall, &p, |_| vec![q], &what);
            } else {
                assert_kept_off(&walls, wall, &cuts_at(&p, BOTTOM), &what);
            }
        }
    }
    assert!(
        corners >= 8,
        "the tool fits in the L's corner in only {corners} cases"
    );
    let what = "rest round two islands, 2 mm tool";
    let tool = Tool::flat_end_mill(1, 2.0);
    let wall = tool.radius();
    let (region, _, meet) = two_islands(wall, 6000);
    let p =
        rest(&rest_op(region.clone()), &tool).unwrap_or_else(|e| panic!("{what}: {}", e.message));
    assert_round(&region, wall, &p, |_| meet.to_vec(), what);
}

/// A closed box between two corners, its triangles facing out.
fn cuboid(mesh: &mut TriMesh, lo: [f64; 3], hi: [f64; 3]) {
    let base = mesh.vertices.len() as u32;
    for i in 0..8 {
        mesh.vertices.push([
            if i & 1 == 1 { hi[0] } else { lo[0] },
            if i & 2 == 2 { hi[1] } else { lo[1] },
            if i & 4 == 4 { hi[2] } else { lo[2] },
        ]);
    }
    for q in [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ] {
        mesh.triangles.push([base + q[0], base + q[1], base + q[2]]);
        mesh.triangles.push([base + q[0], base + q[2], base + q[3]]);
    }
}

/// 3D Roughing inside a boundary of "Lyz" (and of two islands whose rings
/// meet in micrometre arcs) over a floor below its bottom: the tool's
/// center never on a letter or an island or outside the boundary
/// (mitcad#1829), and down to the bottom in the middle of the y's fork
/// and beside both islands.
#[test]
fn roughing_inside_a_boundary_of_letters_keeps_the_center_off_them() {
    let rough = |boundary: Region, tool: &Tool, what: &str| -> Vec<[f64; 2]> {
        let (lo, hi) = boundary
            .outer
            .bounds()
            .expect("the boundary has an outline");
        let mut mesh = TriMesh::default();
        cuboid(
            &mut mesh,
            [lo[0] - 10.0, lo[1] - 10.0, -20.0],
            [hi[0] + 10.0, hi[1] + 10.0, -10.0],
        );
        let surface = Surface::new(&mesh).expect("a box is a surface");
        let o = op(boundary.clone());
        let r = Roughing3dOp {
            boundary: Some(boundary.clone()),
            stepover: None,
            direction: Direction::Climb,
            depths: o.depths,
            heights: o.heights,
            stock_to_leave: 0.0,
            floor_stock: None,
            cutting: o.cutting,
            entry: Entry::Plunge,
            adaptive: None,
            tolerance: None,
            stock_contours: None,
            stock_offset: None,
            fine_step_down: None,
            deep_first: false,
            wide_where_shallow: false,
        };
        let p = roughing(&r, &surface, tool).unwrap_or_else(|e| panic!("{what}: {}", e.message));
        let walls = Walls::new(Some(&boundary.outer), &boundary.islands);
        let points = cuts_at(&p, BOTTOM);
        assert!(!points.is_empty(), "{what}: nothing cut at the bottom");
        for &q in &points {
            assert!(
                walls.free(q),
                "{what}: the tool's center on a letter or outside at {q:?}"
            );
        }
        points
    };
    let reached = |points: &[[f64; 2]], at: [f64; 2], within: f64| {
        points
            .iter()
            .any(|q| (q[0] - at[0]).hypot(q[1] - at[1]) <= within)
    };
    for (em, diameter) in [(8.0, 2.0), (8.0, 6.0), (20.0, 2.0), (20.0, 6.0)] {
        let what = format!("roughing, {em} mm text, {diameter} mm tool");
        let (region, _) = plaque(em, diameter);
        let tool = Tool::flat_end_mill(1, diameter);
        let points = rough(region, &tool, &what);
        // The middle of the y's fork, as in `font_y_5770_tests`.
        let fork = placed([502.0, 1000.0], L_ADVANCE, em);
        assert!(
            reached(&points, fork, tool.radius() + 0.05),
            "{what}: the middle of the fork at {fork:?} is not cut"
        );
    }
    let what = "roughing round two islands, 2 mm tool";
    let tool = Tool::flat_end_mill(1, 2.0);
    let (region, centers, _) = two_islands(tool.radius(), 6000);
    let points = rough(region, &tool, what);
    for c in centers {
        for side in [-1.0, 1.0] {
            let at = [c[0], c[1] + side * (ISLAND + 1.0)];
            assert!(
                reached(&points, at, tool.radius() + 0.05),
                "{what}: nothing cut at {at:?}"
            );
        }
    }
}

/// A turned groove of radius 2 drawn in pieces of 10 and 1 um by turns
/// (the short ones fold the nose's offset by a hair), between two
/// stretches of 20 mm diameter: with noses of 0.4 to 1.9 mm the nose's
/// center keeps its radius off the profile and passes every place where
/// it touches it from the air.
#[test]
fn a_turned_groove_of_micrometre_pieces_keeps_the_nose_on_its_ring() {
    let mut chain = vec![PV::new(10.0, 0.0), PV::new(10.0, -8.0)];
    let (mut angle, mut short) = (0.0_f64, false);
    loop {
        angle += if short { 0.5e-3 } else { 5e-3 };
        short = !short;
        if angle >= PI - 1e-4 {
            break;
        }
        chain.push(PV::new(10.0 - 2.0 * angle.sin(), -10.0 + 2.0 * angle.cos()));
    }
    chain.push(PV::new(10.0, -12.0));
    chain.push(PV::new(10.0, -20.0));
    // The profile in the plane the offset works in: Z across, X up.
    let profile = Contour::open(chain.iter().map(|v| Vertex::line(v.z, v.x)).collect());
    let walls = Walls::new(None, std::slice::from_ref(&profile));
    for r in [0.4, 0.8, 1.5, 1.9] {
        let what = format!("a nose of {r} mm round the groove");
        let path = tool_path(&chain, false, r, 0.0, 0.0);
        // The nose's center: the controlled point moved back by the
        // nose's offset (outside, X and Z both up by the radius).
        let centers = Contour::open(
            path.iter()
                .map(|v| Vertex::new(v.z + r, v.x + r, v.bulge))
                .collect(),
        );
        let points = loop_points(&[centers]);
        assert_kept_off(&walls, r, &points, &what);
        // The air is on the profile's right as it runs towards the chuck.
        let touch = touch_points(&profile, r, false, |q| walls.clear(q, r));
        assert_touched(&touch, &Passes::new(&points), &what);
    }
}

/// The counter of the o at 16 mm text as given, in 150 and 400 steps a
/// curve: its pieces, 0.025 mm long at 150 steps where it bends most,
/// turn so little that the offsets' own raw offset joins them as lying on
/// one line, the join's point 0.13 µm nearer the counter than a ring 1.5
/// mm in, and the ring was left out (Contour inside: "the tool does not
/// fit"). Its raw offset trimmed where the offset lines meet gives one
/// ring, the ring's distance from the counter all round.
#[test]
fn the_os_counter_as_given_keeps_its_ring_where_its_pieces_are_taken_as_parallel() {
    let options = ShapeOffsetOptions::default();
    for steps in [150, 400] {
        let given = counter(steps);
        let shape = Shape::from_plines([given.oriented(true).to_pline()]);
        for d in [1.5, 1.5875] {
            let (loops, how) = islands::own_offset_steps(&shape.ccw_plines[0], d, &options);
            assert_eq!(loops.len(), 1, "{steps} steps, {d} mm: {how:?}");
            assert!(loops[0].area() > 0.0, "{steps} steps, {d} mm: turned round");
            for q in offsets_detail::samples(&Contour::from_pline(&loops[0])) {
                let e = given.distance_to(q);
                assert!(
                    (e - d).abs() <= 1e-6,
                    "{steps} steps, {d} mm: the ring {e} mm from the counter at {q:?}; {how:?}"
                );
            }
        }
    }
}

/// A pocket closed in by four islands whose rings meet across the gaps
/// between them (narrower than the tool), as the y's arm, its tail and the
/// L's foot close one in at 16 mm text with a 3.175 mm tool. Its area for
/// the tool's center lies inside the hole the islands' rings make: the
/// area of the offsets counts it (it left it out, so Adaptive planned no
/// front there and only went round it by the walls' loops, each plunged
/// into it, far over the engagement), and Adaptive clears it, kept off the
/// islands and passing every place the tool touches them.
#[test]
fn adaptive_clears_a_pocket_closed_in_by_islands_whose_rings_meet() {
    let bars = [
        ([13.0, 7.0], [27.0, 12.0]),
        ([13.0, 28.0], [27.0, 33.0]),
        ([7.0, 13.0], [12.0, 27.0]),
        ([28.0, 13.0], [33.0, 27.0]),
    ];
    let islands: Vec<Contour> = bars
        .iter()
        .map(|&(lo, hi)| Contour::rectangle(lo, hi))
        .collect();
    let region = Region::new(
        Contour::rectangle([0.0, 0.0], [40.0, 40.0]),
        islands.clone(),
    );
    let tool = Tool::flat_end_mill(1, 3.0);
    let wall = tool.radius();
    let reach = shape_offset(&region_shape(&region), wall);
    // The plaque's ring, the islands' one ring round them all, and the
    // pocket's ring inside it.
    assert_eq!(
        (reach.ccw_plines.len(), reach.cw_plines.len()),
        (2, 1),
        "the rings"
    );
    let area = crate::ops::path::Area::of_shape(&reach);
    assert!(area.contains([20.0, 20.0]), "the closed-in pocket");
    assert!(area.contains([3.0, 3.0]), "round the islands");
    assert!(!area.contains([10.0, 20.0]), "an island");
    assert!(!area.contains([12.5, 12.5]), "a gap the tool does not fit");
    let what = "adaptive in a pocket closed in by islands, 3 mm tool";
    let mut o = op(region.clone());
    o.adaptive = Some(Adaptive::default());
    let p = pocket(&o, &tool).unwrap_or_else(|e| {
        let walls = region_report(&region_shape(&region), wall);
        panic!("{what}: {}; the walls: {walls}", e.message)
    });
    let touch = |walls: &Walls| {
        islands
            .iter()
            .flat_map(|i| touch_points(i, wall, !i.is_ccw(), |q| walls.clear(q, wall)))
            .collect::<Vec<_>>()
    };
    assert_round(&region, wall, &p, touch, what);
}
