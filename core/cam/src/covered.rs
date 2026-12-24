// SPDX-License-Identifier: MIT
//! The area faces cover seen down the tool axis (mitcad#5415): the union
//! of their triangles laid flat on the work plane, as regions with
//! islands. A 3-axis operation's Boundary of curved or sloped faces is
//! that area (docs/cam.md, "3-axis machining").
//!
//! - Every triangle counts with its corners counter-clockwise, a face's
//!   underside as much as its top; a triangle seen edge-on (a vertical
//!   wall: its shadow less than a millionth of its own area) covers
//!   nothing.
//! - Points closer than [`WELD`] are one point, so that triangles that
//!   share an edge share it exactly and the edges inside a face, and
//!   between faces that meet, cancel out.
//! - The edges left are split where they cross or touch. A piece is on
//!   the area's edge where nothing covers the side to its right: the
//!   winding number there (the triangles over that side, counted along a
//!   ray) is 0. The pieces are joined into loops with the area on their
//!   left (outer outlines counter-clockwise, islands clockwise), turning
//!   as far left as possible where outlines touch at a point, so that
//!   each loop runs round one area. Each island goes into the smallest
//!   outline round it.

use std::collections::HashMap;

use crate::geom::{Contour, Region};

/// Points closer than this are one point (mm).
pub const WELD: f64 = 1e-4;

/// A loop enclosing less than this is left out (mm²).
const LEAST_AREA: f64 = 1e-5;

/// A triangle whose shadow is less than this share of its own area is
/// seen edge-on.
const EDGE_ON: f64 = 1e-6;

/// The area `triangles` (in work coordinates) cover seen down Z: one
/// region for each piece of it, with its islands; none when they cover
/// nothing.
pub fn covered_regions(triangles: &[[[f64; 3]; 3]]) -> Vec<Region> {
    let mut points = Points::default();
    // The edges' net count: + for the lower index to the higher.
    let mut net: HashMap<(usize, usize), i64> = HashMap::new();
    for t in triangles {
        if t.iter().flatten().any(|v| !v.is_finite()) {
            continue;
        }
        let u = sub3(t[1], t[0]);
        let v = sub3(t[2], t[0]);
        let own = norm3(cross3(u, v));
        let shadow = u[0] * v[1] - u[1] * v[0];
        if shadow.abs() <= EDGE_ON * own {
            continue;
        }
        let mut ids = t.map(|p| points.index([p[0], p[1]]));
        if ids[0] == ids[1] || ids[1] == ids[2] || ids[2] == ids[0] {
            continue;
        }
        let welded = cross2(
            sub2(points.at[ids[1]], points.at[ids[0]]),
            sub2(points.at[ids[2]], points.at[ids[0]]),
        );
        if welded == 0.0 {
            continue;
        }
        if welded < 0.0 {
            ids.swap(1, 2);
        }
        for (k, &id) in ids.iter().enumerate() {
            add_edge(&mut net, id, ids[(k + 1) % 3], 1);
        }
    }
    let edges = edges_of(net);
    let pieces = split(&mut points, &edges);
    let kept = boundary(&points.at, &pieces);
    let loops = chain(&points.at, &kept);
    nest(loops)
}

/// A directed edge between two points, counted `weight` times.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Edge {
    from: usize,
    to: usize,
    weight: i64,
}

/// The points met so far, those closer than [`WELD`] made one.
#[derive(Default)]
struct Points {
    at: Vec<[f64; 2]>,
    cells: HashMap<(i64, i64), Vec<usize>>,
}

impl Points {
    fn cell(p: [f64; 2]) -> (i64, i64) {
        ((p[0] / WELD).floor() as i64, (p[1] / WELD).floor() as i64)
    }

    /// The point's index: an earlier point's within [`WELD`].
    fn index(&mut self, p: [f64; 2]) -> usize {
        let (cx, cy) = Self::cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(list) = self.cells.get(&(cx + dx, cy + dy)) {
                    for &i in list {
                        let q = self.at[i];
                        if (q[0] - p[0]).hypot(q[1] - p[1]) <= WELD {
                            return i;
                        }
                    }
                }
            }
        }
        let i = self.at.len();
        self.at.push(p);
        self.cells.entry((cx, cy)).or_default().push(i);
        i
    }
}

/// Islands for an area to clear: the closed outlines `found`, each
/// grown outward by `by` (its corners rounded), joined with one another
/// and with the outlines `kept` where they overlap or touch, their holes
/// filled. Each of `kept` that nothing of `found` reaches is returned as
/// it is.
pub fn joined_islands(found: &[Contour], by: f64, kept: &[Contour]) -> Vec<Contour> {
    use cavalier_contours::polyline::{BooleanOp, PlineSource};
    let mut grown: Vec<Contour> = Vec::new();
    for c in found {
        let pline = c.oriented(true).to_pline();
        // Negative: outward of a counter-clockwise outline.
        for p in pline.parallel_offset(-by) {
            grown.push(Contour::from_pline(&p).oriented(true));
        }
    }
    let mut out: Vec<Contour> = kept.to_vec();
    for g in grown {
        let mut g = g;
        // Join with every outline already out that it overlaps, until it
        // overlaps none.
        loop {
            let hit = out.iter().position(|o| {
                let r = o
                    .oriented(true)
                    .to_pline()
                    .boolean(&g.to_pline(), BooleanOp::Or);
                r.pos_plines.len() == 1
            });
            let Some(k) = hit else { break };
            let o = out.remove(k);
            let r = o
                .oriented(true)
                .to_pline()
                .boolean(&g.to_pline(), BooleanOp::Or);
            g = Contour::from_pline(&r.pos_plines[0].pline).oriented(true);
        }
        out.push(g);
    }
    out
}

fn add_edge(net: &mut HashMap<(usize, usize), i64>, from: usize, to: usize, weight: i64) {
    if from < to {
        *net.entry((from, to)).or_default() += weight;
    } else {
        *net.entry((to, from)).or_default() -= weight;
    }
}

/// The edges that do not cancel out, each in the direction it counts in,
/// in a fixed order.
fn edges_of(net: HashMap<(usize, usize), i64>) -> Vec<Edge> {
    let mut edges: Vec<Edge> = net
        .into_iter()
        .filter(|(_, w)| *w != 0)
        .map(|((a, b), w)| {
            if w > 0 {
                Edge {
                    from: a,
                    to: b,
                    weight: w,
                }
            } else {
                Edge {
                    from: b,
                    to: a,
                    weight: -w,
                }
            }
        })
        .collect();
    edges.sort_by_key(|e| (e.from.min(e.to), e.from.max(e.to)));
    edges
}

/// The edges split where they cross each other or where a point of one
/// lies on another, the pieces that then lie on top of each other added
/// up (and cancelled out where they run both ways).
fn split(points: &mut Points, edges: &[Edge]) -> Vec<Edge> {
    let mut cuts: Vec<Vec<usize>> = vec![Vec::new(); edges.len()];
    let bounds = |e: &Edge, at: &[[f64; 2]]| {
        let (a, b) = (at[e.from], at[e.to]);
        (
            [a[0].min(b[0]) - WELD, a[1].min(b[1]) - WELD],
            [a[0].max(b[0]) + WELD, a[1].max(b[1]) + WELD],
        )
    };
    let mut order: Vec<usize> = (0..edges.len()).collect();
    let boxes: Vec<([f64; 2], [f64; 2])> = edges.iter().map(|e| bounds(e, &points.at)).collect();
    order.sort_by(|&i, &j| boxes[i].0[0].total_cmp(&boxes[j].0[0]));
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[k + 1..] {
            if boxes[j].0[0] > boxes[i].1[0] {
                break;
            }
            if boxes[j].0[1] > boxes[i].1[1] || boxes[i].0[1] > boxes[j].1[1] {
                continue;
            }
            let (ei, ej) = (edges[i], edges[j]);
            // A point of one on the other.
            for (on, other) in [(i, ej), (j, ei)] {
                let e = edges[on];
                for p in [other.from, other.to] {
                    if p != e.from
                        && p != e.to
                        && inside_segment(points.at[e.from], points.at[e.to], points.at[p])
                    {
                        cuts[on].push(p);
                    }
                }
            }
            // A crossing inside both.
            if let Some(x) = crossing(
                points.at[ei.from],
                points.at[ei.to],
                points.at[ej.from],
                points.at[ej.to],
            ) {
                let p = points.index(x);
                for (on, e) in [(i, ei), (j, ej)] {
                    if p != e.from && p != e.to {
                        cuts[on].push(p);
                    }
                }
            }
        }
    }
    let mut net: HashMap<(usize, usize), i64> = HashMap::new();
    for (e, mut at) in edges.iter().zip(cuts) {
        let (a, b) = (points.at[e.from], points.at[e.to]);
        let d = sub2(b, a);
        let along = |p: usize| dot2(sub2(points.at[p], a), d);
        at.sort_by(|&p, &q| along(p).total_cmp(&along(q)));
        at.dedup();
        let mut from = e.from;
        for p in at.into_iter().chain(std::iter::once(e.to)) {
            if p != from {
                add_edge(&mut net, from, p, e.weight);
                from = p;
            }
        }
    }
    edges_of(net)
}

/// Whether `p` lies on the segment from `a` to `b`, within [`WELD`] of it
/// and between its ends.
fn inside_segment(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> bool {
    let d = sub2(b, a);
    let length2 = dot2(d, d);
    if length2 <= 0.0 {
        return false;
    }
    let t = dot2(sub2(p, a), d) / length2;
    let length = length2.sqrt();
    if t * length <= WELD || (1.0 - t) * length <= WELD {
        return false;
    }
    cross2(d, sub2(p, a)).abs() / length <= WELD
}

/// Where the segments `a`–`b` and `c`–`d` cross, away from their ends.
fn crossing(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> Option<[f64; 2]> {
    let r = sub2(b, a);
    let s = sub2(d, c);
    let denominator = cross2(r, s);
    if denominator == 0.0 {
        return None;
    }
    let q = sub2(c, a);
    let t = cross2(q, s) / denominator;
    let u = cross2(q, r) / denominator;
    let (lr, ls) = (dot2(r, r).sqrt(), dot2(s, s).sqrt());
    let away = |f: f64, length: f64| f * length > WELD && (1.0 - f) * length > WELD;
    (away(t, lr) && away(u, ls)).then(|| [a[0] + r[0] * t, a[1] + r[1] * t])
}

/// The pieces on the area's edge: nothing on their right.
fn boundary(at: &[[f64; 2]], pieces: &[Edge]) -> Vec<Edge> {
    let rows = Bands::new(at, pieces, 1);
    let columns = Bands::new(at, pieces, 0);
    pieces
        .iter()
        .enumerate()
        .filter(|(k, e)| {
            let (a, b) = (at[e.from], at[e.to]);
            let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            let d = sub2(b, a);
            // The winding number on the side the ray from the middle
            // leaves into, the piece itself left out; then the one on its
            // right.
            let right = if d[1].abs() >= d[0].abs() {
                // A ray towards +X: a piece upwards has its right there.
                let beyond = rows.winding_along_x(at, pieces, *k, m);
                if d[1] > 0.0 {
                    beyond
                } else {
                    beyond - e.weight
                }
            } else {
                // A ray towards +Y: a piece leftwards has its right there.
                let beyond = columns.winding_along_y(at, pieces, *k, m);
                if d[0] < 0.0 {
                    beyond
                } else {
                    beyond - e.weight
                }
            };
            right == 0
        })
        .map(|(_, e)| *e)
        .collect()
}

/// The pieces sorted into bands across one axis (`axis` 1: rows of Y, 0:
/// columns of X), for the rays along the other.
struct Bands {
    axis: usize,
    low: f64,
    size: f64,
    bands: Vec<Vec<usize>>,
}

impl Bands {
    fn new(at: &[[f64; 2]], pieces: &[Edge], axis: usize) -> Bands {
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for e in pieces {
            for p in [at[e.from], at[e.to]] {
                low = low.min(p[axis]);
                high = high.max(p[axis]);
            }
        }
        let count = ((pieces.len() as f64).sqrt().ceil() as usize).max(1);
        let size = if high > low {
            (high - low) / count as f64
        } else {
            1.0
        };
        let mut bands = vec![Vec::new(); count];
        for (k, e) in pieces.iter().enumerate() {
            let (a, b) = (at[e.from][axis], at[e.to][axis]);
            let first = Self::band_of(low, size, count, a.min(b));
            let last = Self::band_of(low, size, count, a.max(b));
            for band in &mut bands[first..=last] {
                band.push(k);
            }
        }
        Bands {
            axis,
            low,
            size,
            bands,
        }
    }

    fn band_of(low: f64, size: f64, count: usize, v: f64) -> usize {
        (((v - low) / size).floor().max(0.0) as usize).min(count - 1)
    }

    fn band(&self, v: f64) -> &[usize] {
        &self.bands[Self::band_of(self.low, self.size, self.bands.len(), v)]
    }

    /// The winding number of the pieces but `skip` at the end of a ray
    /// from `m` towards +X: each piece crossing it counted up the way it
    /// runs, each end counted on its upper side only.
    fn winding_along_x(&self, at: &[[f64; 2]], pieces: &[Edge], skip: usize, m: [f64; 2]) -> i64 {
        debug_assert_eq!(self.axis, 1);
        let mut winding = 0;
        for &k in self.band(m[1]) {
            if k == skip {
                continue;
            }
            let e = pieces[k];
            let (p, q) = (at[e.from], at[e.to]);
            if (p[1] > m[1]) != (q[1] > m[1]) {
                let x = p[0] + (m[1] - p[1]) / (q[1] - p[1]) * (q[0] - p[0]);
                if x > m[0] {
                    winding += if q[1] > p[1] { e.weight } else { -e.weight };
                }
            }
        }
        winding
    }

    /// As [`Bands::winding_along_x`] along a ray towards +Y: each piece
    /// crossing it counted leftwards.
    fn winding_along_y(&self, at: &[[f64; 2]], pieces: &[Edge], skip: usize, m: [f64; 2]) -> i64 {
        debug_assert_eq!(self.axis, 0);
        let mut winding = 0;
        for &k in self.band(m[0]) {
            if k == skip {
                continue;
            }
            let e = pieces[k];
            let (p, q) = (at[e.from], at[e.to]);
            if (p[0] > m[0]) != (q[0] > m[0]) {
                let y = p[1] + (m[0] - p[0]) / (q[0] - p[0]) * (q[1] - p[1]);
                if y > m[1] {
                    winding += if q[0] < p[0] { e.weight } else { -e.weight };
                }
            }
        }
        winding
    }
}

/// The pieces joined into closed loops, each turning as far left as it
/// can where several go on from a point; pieces that close no loop are
/// left out.
fn chain(at: &[[f64; 2]], pieces: &[Edge]) -> Vec<Vec<[f64; 2]>> {
    let mut leaving: HashMap<usize, Vec<usize>> = HashMap::new();
    for (k, e) in pieces.iter().enumerate() {
        leaving.entry(e.from).or_default().push(k);
    }
    let mut used = vec![false; pieces.len()];
    let mut loops = Vec::new();
    for first in 0..pieces.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let mut points = vec![at[pieces[first].from]];
        let mut current = first;
        let closed = loop {
            let e = pieces[current];
            let back = sub2(at[e.from], at[e.to]);
            let next = leaving
                .get(&e.to)
                .into_iter()
                .flatten()
                .copied()
                .filter(|&k| !used[k] || k == first)
                .min_by(|&p, &q| {
                    let turn =
                        |k: usize| clockwise(back, sub2(at[pieces[k].to], at[pieces[k].from]));
                    turn(p).total_cmp(&turn(q))
                });
            match next {
                Some(k) if k == first => break true,
                Some(k) => {
                    used[k] = true;
                    points.push(at[e.to]);
                    current = k;
                }
                None => break false,
            }
        };
        if closed {
            loops.push(points);
        }
    }
    loops
}

/// The angle from `from` clockwise to `to`, in (0, 2π].
fn clockwise(from: [f64; 2], to: [f64; 2]) -> f64 {
    let ccw = cross2(from, to).atan2(dot2(from, to));
    let cw = -ccw;
    if cw <= 0.0 {
        cw + 2.0 * std::f64::consts::PI
    } else {
        cw
    }
}

/// The loops as regions: the counter-clockwise ones outer outlines, each
/// clockwise one an island of the smallest outline round it.
fn nest(loops: Vec<Vec<[f64; 2]>>) -> Vec<Region> {
    let mut outers: Vec<(Contour, f64)> = Vec::new();
    let mut holes: Vec<(Contour, [f64; 2])> = Vec::new();
    for points in loops {
        let points = without_straight_corners(points);
        if points.len() < 3 {
            continue;
        }
        let contour = Contour::polygon(&points);
        let area = contour.area();
        if area.abs() <= LEAST_AREA {
            continue;
        }
        if area > 0.0 {
            outers.push((contour, area));
        } else {
            // The middle of its longest side: on no other loop.
            let n = points.len();
            let longest = (0..n)
                .max_by(|&i, &j| {
                    let length = |k: usize| {
                        let d = sub2(points[(k + 1) % n], points[k]);
                        dot2(d, d)
                    };
                    length(i).total_cmp(&length(j))
                })
                .unwrap_or(0);
            let (a, b) = (points[longest], points[(longest + 1) % n]);
            holes.push((contour, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]));
        }
    }
    let mut islands: Vec<Vec<Contour>> = vec![Vec::new(); outers.len()];
    for (hole, probe) in holes {
        let owner = outers
            .iter()
            .enumerate()
            .filter(|(_, (outer, _))| outer.contains(probe))
            .min_by(|a, b| a.1.1.total_cmp(&b.1.1))
            .map(|(k, _)| k);
        if let Some(k) = owner {
            islands[k].push(hole);
        }
    }
    outers
        .into_iter()
        .zip(islands)
        .map(|((outer, _), islands)| Region::new(outer, islands))
        .collect()
}

/// The loop without the corners that lie on the line between their
/// neighbours (where a piece was split).
fn without_straight_corners(points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    // Whether `p` lies on the line from `a` to `b`, between them.
    let straight = |a: [f64; 2], p: [f64; 2], b: [f64; 2]| {
        let d = sub2(b, a);
        let length = dot2(d, d).sqrt();
        length > 0.0
            && cross2(d, sub2(p, a)).abs() / length <= 1e-9
            && dot2(sub2(p, a), d) > 0.0
            && dot2(sub2(b, p), d) > 0.0
    };
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(points.len());
    for p in points {
        while out.len() >= 2 && straight(out[out.len() - 2], out[out.len() - 1], p) {
            out.pop();
        }
        out.push(p);
    }
    // Round the loop's start.
    loop {
        let n = out.len();
        if n < 3 {
            return out;
        }
        if straight(out[n - 2], out[n - 1], out[0]) {
            out.pop();
        } else if straight(out[n - 1], out[0], out[1]) {
            out.remove(0);
        } else {
            return out;
        }
    }
}

fn sub2(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot2(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross2(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm3(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
