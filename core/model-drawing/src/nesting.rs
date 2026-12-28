// SPDX-License-Identifier: MIT
//! Nesting parts on stock sheets: for a CNC router (mitcad#3362,
//! `docs/cam.md`, "Nest Parts") and on cut sheets (mitcad#7222, "Sheet
//! cutting"), and the router job's PDF of the sheets.
//!
//! [`nest`] packs parts' outlines (each a polygon of its outer outline in
//! its own coordinates, with the turns it may take) on stock contours:
//! rectangles of several sizes, as many of each as needed or as given, and
//! drawn offcuts, concave ones too. A part keeps `spacing` from every
//! other part and `edge` from its stock's boundary; its material lies
//! within the stock's contour. A cut sheet's part is the path its cut
//! takes, with half the kerf as its `margin`: what the cut takes away is
//! then kept apart, not the parts.
//!
//! A part given with its `holes` can hold others: a part that fits in a
//! hole of one already on the sheet goes there first (the lowest, then
//! leftmost such place). A part given without them is solid.
//!
//! The parts are placed largest first. Each goes on the first sheet
//! already in use where it fits, at the lowest, then leftmost place found
//! (bottom-left fill): the places tried are those where the part's box
//! touches the stock's edge clearance or the spacing of a part already
//! there, each slid down and to the left as far as it stays valid. The
//! offcuts are in use from the start, so they fill before a new sheet is
//! taken. A part that fits none of the sheets in use takes a new one: of
//! the stock sizes left on which it fits, the one the parts that follow
//! fill best (the share of its area they cover, tried on an empty sheet),
//! the smaller one when they fill two as well. A part that fits no stock
//! even empty, and one left when the stock has run out, are listed.
//!
//! [`pdf_pages`] draws each sheet on a page of its own (A3 landscape):
//! the stock and the parts to scale, each part's key, name and cut size
//! inside it when they fit, else its key alone, and a list of every key
//! on the page with its part's name and size.

use std::collections::HashSet;

use super::P2;
use super::sheet::{Anchor, Group, Item, Pen, Sheet, text_width};

/// A part to nest: one copy.
#[derive(Debug, Clone, PartialEq)]
pub struct NestItem {
    /// Its outer outline, in its own coordinates (mm).
    pub polygon: Vec<P2>,
    /// The turns it may take, degrees counter-clockwise.
    pub angles: Vec<f64>,
    /// The same for every copy of one part: a shape that did not fit on a
    /// sheet is not tried there again.
    pub shape: usize,
    /// Its holes that other parts may lie in, in its own coordinates.
    pub holes: Vec<Vec<P2>>,
    /// How far what is cut away reaches past its outline and into its
    /// holes, mm: added to the spacing and to the edge clearance.
    pub margin: f64,
}

/// A kind of stock.
#[derive(Debug, Clone, PartialEq)]
pub struct NestStock {
    /// Its usable contour, counter-clockwise (mm).
    pub contour: Vec<P2>,
    /// How many there are; as many as needed when none.
    pub count: Option<u32>,
    /// An offcut: in use from the start, filled before new sheets.
    pub offcut: bool,
}

/// The clearances, mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NestRules {
    /// Between parts.
    pub spacing: f64,
    /// Between a part and its stock's boundary.
    pub edge: f64,
}

/// A part placed: its point `p` lies at `R(degrees)·p + at` on its sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NestPlacement {
    pub item: usize,
    pub sheet: usize,
    pub at: P2,
    pub degrees: f64,
}

/// Why a part is not placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unplaced {
    /// It fits on no stock, even an empty one.
    FitsNoStock,
    /// The stock it fits on has run out.
    NoStockLeft,
}

/// The layout: the sheets used (each its stock's index, in the order
/// taken, offcuts left empty not among them), the parts placed and those
/// not.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NestResult {
    pub sheets: Vec<usize>,
    pub placed: Vec<NestPlacement>,
    pub unplaced: Vec<(usize, Unplaced)>,
}

/// How far a nesting has come ([`nest_watched`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NestStep {
    /// Parts done, of how many.
    pub done: usize,
    pub total: usize,
    /// The one being placed; none at the end.
    pub item: Option<usize>,
}

// --- Polygons ----------------------------------------------------------------

const EPS: f64 = 1e-7;
/// Boundaries no farther apart than this touch, mm.
const TOUCHING: f64 = 1e-6;
/// How close a slide gets to the last valid place, mm.
const SLIDE_STEP: f64 = 0.05;
/// How many of the parts that follow try a new sheet of each size.
const LOOK_AHEAD: usize = 48;

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// The polygon's signed area, positive counter-clockwise.
pub fn polygon_area(polygon: &[P2]) -> f64 {
    let n = polygon.len();
    (0..n)
        .map(|i| cross(polygon[i], polygon[(i + 1) % n]))
        .sum::<f64>()
        / 2.0
}

fn rotated(polygon: &[P2], degrees: f64) -> Vec<P2> {
    let (s, c) = degrees.to_radians().sin_cos();
    polygon
        .iter()
        .map(|p| [c * p[0] - s * p[1], s * p[0] + c * p[1]])
        .collect()
}

fn bounds(polygon: &[P2]) -> (P2, P2) {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in polygon {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

/// Whether a point lies inside the polygon (even-odd).
fn inside(polygon: &[P2], p: P2) -> bool {
    let n = polygon.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn point_segment(p: P2, a: P2, b: P2) -> f64 {
    let d = sub(b, a);
    let l2 = dot(d, d);
    let t = if l2 > 0.0 {
        (dot(sub(p, a), d) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = [a[0] + t * d[0], a[1] + t * d[1]];
    let e = sub(p, q);
    dot(e, e).sqrt()
}

/// Whether two segments cross inside both (touching is no crossing).
fn crosses(p0: P2, p1: P2, q0: P2, q1: P2) -> bool {
    let d1 = sub(p1, p0);
    let d2 = sub(q1, q0);
    let den = cross(d1, d2);
    if den.abs() <= 1e-12 * dot(d1, d1).sqrt() * dot(d2, d2).sqrt() {
        return false;
    }
    let w = sub(q0, p0);
    let u = cross(w, d2) / den;
    let v = cross(w, d1) / den;
    u > EPS && u < 1.0 - EPS && v > EPS && v < 1.0 - EPS
}

/// The least distance between two segments that do not cross.
fn segments_apart(p0: P2, p1: P2, q0: P2, q1: P2) -> f64 {
    point_segment(p0, q0, q1)
        .min(point_segment(p1, q0, q1))
        .min(point_segment(q0, p0, p1))
        .min(point_segment(q1, p0, p1))
}

/// The room between two closed boundaries: the least distance between
/// their segments, negative when they cross.
fn room(a: &[P2], b: &[P2]) -> f64 {
    let mut least = f64::INFINITY;
    let (n, m) = (a.len(), b.len());
    for i in 0..n {
        let (p0, p1) = (a[i], a[(i + 1) % n]);
        for j in 0..m {
            let (q0, q1) = (b[j], b[(j + 1) % m]);
            if crosses(p0, p1, q0, q1) {
                return -1.0;
            }
            least = least.min(segments_apart(p0, p1, q0, q1));
        }
    }
    least
}

/// Points just inside a counter-clockwise polygon: left of the middle of
/// each of its sides.
fn inside_points(polygon: &[P2]) -> impl Iterator<Item = P2> + '_ {
    let n = polygon.len();
    (0..n).filter_map(move |i| {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        let d = sub(b, a);
        let l = dot(d, d).sqrt();
        (l > 0.0).then(|| {
            let off = (l / 4.0).min(1e-3) / l;
            [
                (a[0] + b[0]) / 2.0 - d[1] * off,
                (a[1] + b[1]) / 2.0 + d[0] * off,
            ]
        })
    })
}

/// Whether two counter-clockwise polygons whose boundaries do not cross
/// share material: one inside the other, or (when they touch) the
/// material just inside one's sides in the other.
fn share(a: &[P2], b: &[P2], touching: bool) -> bool {
    if touching {
        // (A point outside the box is not inside the polygon.)
        let within = |polygon: &[P2], (lo, hi): (P2, P2), p: P2| {
            (0..2).all(|k| p[k] >= lo[k] && p[k] <= hi[k]) && inside(polygon, p)
        };
        let (of_a, of_b) = (bounds(a), bounds(b));
        inside_points(a).any(|p| within(b, of_b, p)) || inside_points(b).any(|p| within(a, of_a, p))
    } else {
        inside(b, a[0]) || inside(a, b[0])
    }
}

/// Counter-clockwise.
fn ccw(mut polygon: Vec<P2>) -> Vec<P2> {
    if polygon_area(&polygon) < 0.0 {
        polygon.reverse();
    }
    polygon
}

/// How many sides of a polygon have a box together ([`Placed::boxes`]).
const RUN: usize = 16;

/// A part's polygon placed on a sheet, or to be placed there, its holes
/// with it.
#[derive(Debug, Clone)]
struct Placed {
    points: Vec<P2>,
    holes: Vec<Vec<P2>>,
    margin: f64,
    lo: P2,
    hi: P2,
    /// The box of each [`RUN`] sides in a row, so that only those near
    /// another polygon are measured to it: a curved outline has hundreds.
    boxes: Vec<(P2, P2)>,
}

/// Whether two boxes are more than `far` apart along an axis.
fn beyond((alo, ahi): (P2, P2), (blo, bhi): (P2, P2), far: f64) -> bool {
    (0..2).any(|k| ahi[k] + far < blo[k] || bhi[k] + far < alo[k])
}

fn moved(p: P2, by: P2) -> P2 {
    [p[0] + by[0], p[1] + by[1]]
}

fn shifted(polygon: &[P2], by: P2) -> Vec<P2> {
    polygon.iter().map(|p| moved(*p, by)).collect()
}

impl Placed {
    fn new(points: Vec<P2>, holes: Vec<Vec<P2>>, margin: f64) -> Self {
        let (lo, hi) = bounds(&points);
        let n = points.len();
        let boxes = (0..n)
            .step_by(RUN)
            .map(|first| {
                let last = (first + RUN).min(n);
                let (lo, hi) = bounds(&points[first..last]);
                // The end of its last side.
                let end = points[last % n];
                (
                    [lo[0].min(end[0]), lo[1].min(end[1])],
                    [hi[0].max(end[0]), hi[1].max(end[1])],
                )
            })
            .collect();
        Placed {
            points,
            holes,
            margin,
            lo,
            hi,
            boxes,
        }
    }

    /// An item turned by `degrees`, moved by `by`.
    fn of(item: &NestItem, degrees: f64, by: P2) -> Self {
        let turned = |polygon: &Vec<P2>| shifted(&rotated(polygon, degrees), by);
        Placed::new(
            turned(&item.polygon),
            item.holes.iter().map(turned).collect(),
            item.margin,
        )
    }

    /// The part moved by `by`, its holes with it.
    fn shifted_by(&self, by: P2) -> Self {
        Placed::new(
            shifted(&self.points, by),
            self.holes.iter().map(|h| shifted(h, by)).collect(),
            self.margin,
        )
    }

    /// Its sides from the box `run`, each with its ends.
    fn sides(&self, run: usize) -> impl Iterator<Item = (P2, P2)> + '_ {
        let n = self.points.len();
        (run * RUN..((run + 1) * RUN).min(n))
            .map(move |i| (self.points[i], self.points[(i + 1) % n]))
    }

    /// The room between its boundary, moved by `by`, and another's: the
    /// least distance between their sides. None when they cross or are less
    /// than `clear` apart (but for [`TOUCHING`]). Only what is within
    /// `clear` is measured, so of more room it says no more than that.
    fn room(&self, by: P2, other: &Placed, clear: f64) -> Option<f64> {
        let far = clear.max(TOUCHING) + EPS;
        let mut least = f64::INFINITY;
        for (i, (lo, hi)) in self.boxes.iter().enumerate() {
            let near = (moved(*lo, by), moved(*hi, by));
            if beyond(near, (other.lo, other.hi), far) {
                continue;
            }
            for (j, there) in other.boxes.iter().enumerate() {
                if beyond(near, *there, far) {
                    continue;
                }
                for (p0, p1) in self.sides(i) {
                    let (p0, p1) = (moved(p0, by), moved(p1, by));
                    let side = bounds(&[p0, p1]);
                    if beyond(side, *there, far) {
                        continue;
                    }
                    for (q0, q1) in other.sides(j) {
                        if beyond(side, bounds(&[q0, q1]), far) {
                            continue;
                        }
                        if crosses(p0, p1, q0, q1) {
                            return None;
                        }
                        least = least.min(segments_apart(p0, p1, q0, q1));
                        if least < clear - TOUCHING {
                            return None;
                        }
                    }
                }
            }
        }
        Some(least)
    }

    /// Whether it lies in one of the holes of `other`, `s` away from the
    /// hole's edge.
    fn in_a_hole_of(&self, other: &Placed, s: f64) -> bool {
        other.holes.iter().any(|hole| {
            let (lo, hi) = bounds(hole);
            let within = (0..2).all(|k| self.lo[k] >= lo[k] - EPS && self.hi[k] <= hi[k] + EPS);
            if !within {
                return false;
            }
            let r = room(&self.points, hole);
            r >= 0.0
                && r >= s - 1e-6
                && if r <= 1e-6 {
                    inside_points(&self.points).all(|p| inside(hole, p))
                } else {
                    self.points.first().is_some_and(|p| inside(hole, *p))
                }
        })
    }
}

/// How many corners of a hole give places to try; a rounder hole's are
/// taken evenly.
const HOLE_CORNERS: usize = 32;

/// A sheet in use.
#[derive(Debug, Clone)]
struct OpenSheet {
    stock: usize,
    contour: Placed,
    parts: Vec<Placed>,
    /// The shapes that did not fit: they do not fit later either.
    failed: HashSet<usize>,
}

impl OpenSheet {
    fn new(stock: usize, contour: &[P2]) -> Self {
        OpenSheet {
            stock,
            contour: Placed::new(contour.to_vec(), Vec::new(), 0.0),
            parts: Vec::new(),
            failed: HashSet::new(),
        }
    }

    /// Whether the part `shape` may lie moved by `at`: in the stock with
    /// its edge clearance, apart from the other parts by the spacing, or in
    /// a hole of one of them.
    fn valid(&self, shape: &Placed, at: P2, rules: NestRules) -> bool {
        let edge = rules.edge + shape.margin;
        let (lo, hi) = (moved(shape.lo, at), moved(shape.hi, at));
        if lo[0] < self.contour.lo[0] + edge - EPS
            || lo[1] < self.contour.lo[1] + edge - EPS
            || hi[0] > self.contour.hi[0] - edge + EPS
            || hi[1] > self.contour.hi[1] - edge + EPS
        {
            return false;
        }
        // The other parts first: most places tried are too near to one.
        let mut near: Vec<(&Placed, f64, bool)> = Vec::new();
        for other in &self.parts {
            let s = rules.spacing + shape.margin + other.margin;
            if hi[0] + s <= other.lo[0] + EPS
                || other.hi[0] + s <= lo[0] + EPS
                || hi[1] + s <= other.lo[1] + EPS
                || other.hi[1] + s <= lo[1] + EPS
            {
                continue;
            }
            match shape.room(at, other, s) {
                Some(r) => near.push((other, s, r <= TOUCHING)),
                None => return false,
            }
        }
        // In the stock: a point inside, the boundaries apart by the edge
        // clearance (a simple contour round it cannot reach into it then).
        let Some(r) = shape.room(at, &self.contour, edge) else {
            return false;
        };
        let points = shifted(&shape.points, at);
        let Some(first) = points.first() else {
            return false;
        };
        let contour = &self.contour.points;
        let within = if r <= TOUCHING {
            inside_points(&points).all(|p| inside(contour, p))
        } else {
            inside(contour, *first)
        };
        if !within {
            return false;
        }
        near.iter().all(|&(other, s, touching)| {
            if !share(&points, &other.points, touching) {
                return true;
            }
            let part = shape.shifted_by(at);
            part.in_a_hole_of(other, s) || other.in_a_hole_of(&part, s)
        })
    }

    /// The first of the places `xs` × `ys` where the part may lie, the
    /// lowest, then leftmost, slid towards `floor`. `go` says whether to go
    /// on, asked for each row.
    fn first_place(
        &self,
        shape: &Placed,
        rules: NestRules,
        (mut xs, mut ys): (Vec<f64>, Vec<f64>),
        (floor, ceiling): (P2, P2),
        go: &dyn Fn() -> bool,
    ) -> Option<P2> {
        let keep = |v: &mut Vec<f64>, k: usize| {
            v.retain(|x| *x >= floor[k] - EPS && *x <= ceiling[k] + EPS);
            v.sort_by(f64::total_cmp);
            v.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        };
        keep(&mut xs, 0);
        keep(&mut ys, 1);
        for &y in &ys {
            if !go() {
                return None;
            }
            for &x in &xs {
                if self.valid(shape, [x, y], rules) {
                    return Some(self.slid([x, y], shape, rules, floor));
                }
            }
        }
        None
    }

    /// The lowest, then leftmost place of the part in a hole of a part on
    /// the sheet.
    fn place_in_hole(&self, shape: &Placed, rules: NestRules, go: &dyn Fn() -> bool) -> Option<P2> {
        let size = [shape.hi[0], shape.hi[1]];
        let mut best: Option<P2> = None;
        for part in &self.parts {
            let s = rules.spacing + shape.margin + part.margin;
            for hole in &part.holes {
                let (lo, hi) = bounds(hole);
                let floor = [lo[0] + s, lo[1] + s];
                let ceiling = [hi[0] - s - size[0], hi[1] - s - size[1]];
                if (0..2).any(|k| ceiling[k] < floor[k] - EPS) {
                    continue;
                }
                // Its box's corners, its middle (the one place of a part
                // that hardly fits a round hole) and its corners.
                let every = hole.len().div_ceil(HOLE_CORNERS).max(1);
                let along = |k: usize| {
                    let mut out = vec![floor[k], ceiling[k], (floor[k] + ceiling[k]) / 2.0];
                    for v in hole.iter().step_by(every) {
                        out.push(v[k] + s);
                        out.push(v[k] - size[k] - s);
                    }
                    // Beside the parts already in it.
                    for p in &self.parts {
                        if (0..2).all(|k| p.lo[k] >= lo[k] - EPS && p.hi[k] <= hi[k] + EPS) {
                            let s = rules.spacing + shape.margin + p.margin;
                            out.push(p.hi[k] + s);
                            out.push(p.lo[k]);
                        }
                    }
                    out
                };
                let places = (along(0), along(1));
                if let Some(at) = self.first_place(shape, rules, places, (floor, ceiling), go)
                    && best.is_none_or(|b| lower(at, b))
                {
                    best = Some(at);
                }
            }
        }
        best
    }

    /// The lowest, then leftmost valid place of the part turned by
    /// `degrees` (its points as turned, the lower left corner of their box
    /// at the origin): the place's offset.
    fn place(&self, shape: &Placed, rules: NestRules, go: &dyn Fn() -> bool) -> Option<P2> {
        let (w, h) = (shape.hi[0], shape.hi[1]);
        let e = rules.edge + shape.margin;
        let (lo, hi) = (self.contour.lo, self.contour.hi);
        if w > hi[0] - lo[0] - 2.0 * e + EPS || h > hi[1] - lo[1] - 2.0 * e + EPS {
            return None;
        }
        let mut xs = vec![lo[0] + e];
        let mut ys = vec![lo[1] + e];
        for v in &self.contour.points {
            xs.push(v[0] + e);
            xs.push(v[0] - w - e);
            ys.push(v[1] + e);
            ys.push(v[1] - h - e);
        }
        for p in &self.parts {
            let s = rules.spacing + shape.margin + p.margin;
            xs.push(p.hi[0] + s);
            xs.push(p.lo[0]);
            ys.push(p.hi[1] + s);
            ys.push(p.lo[1]);
        }
        let floor = [lo[0] + e, lo[1] + e];
        let ceiling = [hi[0] - e - w, hi[1] - e - h];
        self.first_place(shape, rules, (xs, ys), (floor, ceiling), go)
    }

    /// A valid place slid down, then left, as far as it stays valid
    /// (halving the step), twice over, no further than `floor`.
    fn slid(&self, mut at: P2, shape: &Placed, rules: NestRules, floor: P2) -> P2 {
        for _ in 0..2 {
            for axis in [1, 0] {
                let mut step = at[axis] - floor[axis];
                while step > SLIDE_STEP {
                    let mut tried = at;
                    tried[axis] -= step;
                    if self.valid(shape, tried, rules) {
                        at = tried;
                    } else {
                        step /= 2.0;
                    }
                }
            }
        }
        at
    }

    /// The best place of an item on this sheet: in a hole of a part there
    /// when it fits in one, else on the stock; the lowest, then leftmost
    /// over its turns. Its turn and the offset of its turned points.
    fn best(&self, item: &NestItem, rules: NestRules, go: &dyn Fn() -> bool) -> Option<(f64, P2)> {
        let turns: Vec<(f64, P2, Placed)> = item
            .angles
            .iter()
            .map(|&degrees| {
                let (lo, _) = bounds(&rotated(&item.polygon, degrees));
                let shape = Placed::of(item, degrees, [-lo[0], -lo[1]]);
                (degrees, lo, shape)
            })
            .collect();
        let over_turns = |place: &dyn Fn(&Placed) -> Option<P2>| {
            let mut best: Option<(f64, P2, P2)> = None;
            for (degrees, lo, shape) in &turns {
                if let Some(at) = place(shape)
                    && best.is_none_or(|(_, b, _)| lower(at, b))
                {
                    best = Some((*degrees, at, *lo));
                }
            }
            best
        };
        let holed = self.parts.iter().any(|p| !p.holes.is_empty());
        let in_hole = holed
            .then(|| over_turns(&|shape| self.place_in_hole(shape, rules, go)))
            .flatten();
        in_hole
            .or_else(|| over_turns(&|shape| self.place(shape, rules, go)))
            .map(|(degrees, at, lo)| (degrees, sub(at, lo)))
    }

    fn put(&mut self, item: &NestItem, degrees: f64, by: P2) {
        self.parts.push(Placed::of(item, degrees, by));
    }
}

/// Whether a place is lower than another, or as low and further left.
fn lower(at: P2, than: P2) -> bool {
    at[1] < than[1] - 1e-6 || ((at[1] - than[1]).abs() <= 1e-6 && at[0] < than[0] - 1e-6)
}

/// Whether there is more of a stock to take.
fn left(stocks: &[NestStock], taken: &[u32], k: usize) -> bool {
    stocks[k].count.is_none_or(|n| taken[k] < n)
}

/// The parts laid out on the stock (see the module's text).
pub fn nest(items: &[NestItem], stocks: &[NestStock], rules: NestRules) -> NestResult {
    nest_watched(items, stocks, rules, &|_| true).unwrap_or_default()
}

/// [`nest`], telling `watch` how far it has come, often while a part is
/// placed too; it answers whether to go on. None when it did not.
pub fn nest_watched(
    items: &[NestItem],
    stocks: &[NestStock],
    rules: NestRules,
    watch: &dyn Fn(NestStep) -> bool,
) -> Option<NestResult> {
    // Counter-clockwise outlines and contours.
    let items: Vec<NestItem> = items
        .iter()
        .map(|i| NestItem {
            polygon: ccw(i.polygon.clone()),
            ..i.clone()
        })
        .collect();
    let stocks: Vec<NestStock> = stocks
        .iter()
        .map(|s| NestStock {
            contour: ccw(s.contour.clone()),
            ..s.clone()
        })
        .collect();
    let (items, stocks) = (items.as_slice(), stocks.as_slice());
    let area = |item: &NestItem| polygon_area(&item.polygon).abs();
    let mut order: Vec<usize> = (0..items.len())
        .filter(|i| items[*i].polygon.len() >= 3 && !items[*i].angles.is_empty())
        .collect();
    order.sort_by(|a, b| area(&items[*b]).total_cmp(&area(&items[*a])).then(a.cmp(b)));
    let mut result = NestResult::default();
    for (i, item) in items.iter().enumerate() {
        if item.polygon.len() < 3 || item.angles.is_empty() {
            result.unplaced.push((i, Unplaced::FitsNoStock));
        }
    }
    let mut sheets: Vec<OpenSheet> = Vec::new();
    let mut taken = vec![0u32; stocks.len()];
    // The offcuts are in use from the start.
    for (k, stock) in stocks.iter().enumerate() {
        if !stock.offcut || stock.contour.len() < 3 {
            continue;
        }
        // An offcut without a count is one offcut.
        for _ in 0..stock.count.unwrap_or(1) {
            sheets.push(OpenSheet::new(k, &stock.contour));
        }
        taken[k] = stock.count.unwrap_or(1);
    }
    let empty: Vec<OpenSheet> = stocks
        .iter()
        .enumerate()
        .map(|(k, s)| OpenSheet::new(k, &s.contour))
        .collect();
    let mut placed: Vec<(usize, usize, f64, P2)> = Vec::new();
    for (n, &i) in order.iter().enumerate() {
        let step = NestStep {
            done: n,
            total: order.len(),
            item: Some(i),
        };
        let go = || watch(step);
        if !go() {
            return None;
        }
        let item = &items[i];
        let mut done = false;
        for (s, sheet) in sheets.iter_mut().enumerate() {
            if sheet.failed.contains(&item.shape) {
                continue;
            }
            match sheet.best(item, rules, &go) {
                Some((degrees, by)) => {
                    sheet.put(item, degrees, by);
                    placed.push((i, s, degrees, by));
                    done = true;
                    break;
                }
                None => {
                    sheet.failed.insert(item.shape);
                }
            }
        }
        if done {
            continue;
        }
        // A new sheet: of the sizes left on which it fits, the one the
        // parts that follow fill best.
        let fits: Vec<usize> = (0..stocks.len())
            .filter(|k| !stocks[*k].offcut && stocks[*k].contour.len() >= 3)
            .filter(|k| empty[*k].best(item, rules, &go).is_some())
            .collect();
        let anywhere = !fits.is_empty()
            || stocks.iter().enumerate().any(|(k, s)| {
                s.offcut && s.contour.len() >= 3 && empty[k].best(item, rules, &go).is_some()
            });
        let usable: Vec<usize> = fits
            .iter()
            .copied()
            .filter(|k| left(stocks, &taken, *k))
            .collect();
        let chosen = if usable.len() > 1 {
            let next: Vec<usize> = order[n + 1..].iter().copied().take(LOOK_AHEAD).collect();
            usable
                .iter()
                .copied()
                .map(|k| {
                    let mut trial = empty[k].clone();
                    let mut covered = area(item);
                    if let Some((d, by)) = trial.best(item, rules, &go) {
                        trial.put(item, d, by);
                    }
                    for &j in &next {
                        if trial.failed.contains(&items[j].shape) {
                            continue;
                        }
                        match trial.best(&items[j], rules, &go) {
                            Some((d, by)) => {
                                trial.put(&items[j], d, by);
                                covered += area(&items[j]);
                            }
                            None => {
                                trial.failed.insert(items[j].shape);
                            }
                        }
                    }
                    let whole = polygon_area(&stocks[k].contour).abs().max(EPS);
                    (k, covered / whole, whole)
                })
                .fold(None::<(usize, f64, f64)>, |best, c| match best {
                    Some(b) if b.1 > c.1 + 1e-9 => Some(b),
                    Some(b) if (b.1 - c.1).abs() <= 1e-9 && b.2 <= c.2 => Some(b),
                    _ => Some(c),
                })
                .map(|(k, _, _)| k)
        } else {
            usable.first().copied()
        };
        match chosen {
            Some(k) => {
                let mut sheet = OpenSheet::new(k, &stocks[k].contour);
                taken[k] += 1;
                if let Some((degrees, by)) = sheet.best(item, rules, &go) {
                    sheet.put(item, degrees, by);
                    placed.push((i, sheets.len(), degrees, by));
                }
                sheets.push(sheet);
            }
            None if anywhere => result.unplaced.push((i, Unplaced::NoStockLeft)),
            None => result.unplaced.push((i, Unplaced::FitsNoStock)),
        }
    }
    // Stopped while the last part was placed.
    let end = NestStep {
        done: order.len(),
        total: order.len(),
        item: None,
    };
    if !watch(end) {
        return None;
    }
    // The sheets with parts, in the order taken.
    let mut number = vec![usize::MAX; sheets.len()];
    for (s, sheet) in sheets.iter().enumerate() {
        if !sheet.parts.is_empty() {
            number[s] = result.sheets.len();
            result.sheets.push(sheet.stock);
        }
    }
    result.placed = placed
        .into_iter()
        .map(|(item, s, degrees, at)| NestPlacement {
            item,
            sheet: number[s],
            at,
            degrees,
        })
        .collect();
    result.placed.sort_by_key(|p| (p.sheet, p.item));
    result.unplaced.sort_by_key(|u| u.0);
    Some(result)
}

/// Where a part goes that is added by hand to a sheet with `others` on it
/// (as they lie): the highest, then leftmost free place, at its first turn.
/// The offset of its turned points; None when there is no room. The others
/// are solid, their holes not used.
pub fn free_place(
    contour: &[P2],
    others: &[NestItem],
    item: &NestItem,
    rules: NestRules,
) -> Option<P2> {
    // The lowest place on the sheet seen upside down.
    let flipped = |polygon: &[P2]| ccw(polygon.iter().map(|p| [p[0], -p[1]]).collect());
    let degrees = item.angles.first().copied().unwrap_or(0.0);
    let turned = |item: &NestItem, degrees: f64| NestItem {
        polygon: flipped(&rotated(&item.polygon, degrees)),
        angles: vec![0.0],
        shape: 0,
        holes: Vec::new(),
        margin: item.margin,
    };
    if contour.len() < 3 || item.polygon.len() < 3 {
        return None;
    }
    let mut sheet = OpenSheet::new(0, &flipped(contour));
    for other in others.iter().filter(|o| o.polygon.len() >= 3) {
        sheet.put(&turned(other, 0.0), 0.0, [0.0, 0.0]);
    }
    let (_, at) = sheet.best(&turned(item, degrees), rules, &|| true)?;
    Some([at[0], -at[1]])
}

/// Whether a polygon lies within a stock's contour (touching its edge is
/// within).
pub fn lies_in(contour: &[P2], polygon: &[P2]) -> bool {
    if contour.len() < 3 || polygon.len() < 3 {
        return false;
    }
    let polygon = ccw(polygon.to_vec());
    room(&polygon, contour) >= 0.0 && inside_points(&polygon).all(|p| inside(contour, p))
}

/// The point `p` of a part where a placement puts it.
pub fn placed_point(p: P2, degrees: f64, at: P2) -> P2 {
    let (s, c) = degrees.to_radians().sin_cos();
    [c * p[0] - s * p[1] + at[0], s * p[0] + c * p[1] + at[1]]
}

/// The turns a part may take: any quarter turn when its grain is free,
/// else those that lay its grain (degrees from its x axis) along the
/// stock's (0 along the stock's width, 90 along its height).
pub fn grain_angles(part_grain: Option<f64>, stock_grain: f64) -> Vec<f64> {
    match part_grain {
        None => vec![0.0, 90.0, 180.0, 270.0],
        Some(g) => {
            let first = (stock_grain - g).rem_euclid(360.0);
            vec![first, (first + 180.0).rem_euclid(360.0)]
        }
    }
}

// --- The PDF -------------------------------------------------------------------

/// A part on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct PagePart {
    /// Its key, unique in the job (`S03-7`).
    pub key: String,
    /// Its source component's or body's name.
    pub name: String,
    /// Its cut size in the design's units (`720 × 560 × 18 mm`).
    pub size: String,
    /// Its outline on the sheet (mm): loops, the outer first.
    pub loops: Vec<Vec<P2>>,
}

/// A sheet of the job on its page.
#[derive(Debug, Clone, PartialEq)]
pub struct PageSheet {
    /// The page's title: the job and the sheet's id.
    pub title: String,
    /// The stock and its grain, a line under the title.
    pub info: String,
    /// The stock's contour on the sheet (mm).
    pub stock: Vec<P2>,
    pub parts: Vec<PagePart>,
}

/// A page: A3 landscape, mm.
const PAGE: P2 = [420.0, 297.0];
const MARGIN: f64 = 10.0;
/// The list of keys on the right.
const LIST_WIDTH: f64 = 125.0;
const HEADER: f64 = 22.0;
/// Texts in the parts: their height, and the least a key may have.
const LABEL: f64 = 2.5;
const SMALLEST: f64 = 1.5;

/// Each sheet on a page of its own (see the module's text).
pub fn pdf_pages(sheets: &[PageSheet]) -> Vec<Sheet> {
    let total = sheets.len();
    sheets
        .iter()
        .enumerate()
        .map(|(n, s)| page(s, n + 1, total))
        .collect()
}

fn page(s: &PageSheet, number: usize, total: usize) -> Sheet {
    let mut groups = Vec::new();
    let mut frame = Group::new("frame");
    frame.rect(
        Pen::Frame,
        [MARGIN / 2.0; 2],
        [PAGE[0] - MARGIN / 2.0, PAGE[1] - MARGIN / 2.0],
    );
    groups.push(frame);
    let mut head = Group::new("title-block");
    head.text(
        [MARGIN, PAGE[1] - MARGIN - 5.0],
        5.0,
        0.0,
        Anchor::Start,
        s.title.clone(),
    );
    head.text(
        [PAGE[0] - MARGIN, PAGE[1] - MARGIN - 5.0],
        3.5,
        0.0,
        Anchor::End,
        format!("Page {number} of {total}"),
    );
    head.text(
        [MARGIN, PAGE[1] - MARGIN - 12.0],
        3.0,
        0.0,
        Anchor::Start,
        s.info.clone(),
    );
    groups.push(head);

    // The stock to scale in the area left of the list.
    let area_lo = [MARGIN, MARGIN];
    let area_hi = [
        PAGE[0] - MARGIN - LIST_WIDTH - MARGIN,
        PAGE[1] - MARGIN - HEADER,
    ];
    let (lo, hi) = bounds(&s.stock);
    let size = [(hi[0] - lo[0]).max(EPS), (hi[1] - lo[1]).max(EPS)];
    let scale = ((area_hi[0] - area_lo[0]) / size[0]).min((area_hi[1] - area_lo[1]) / size[1]);
    let to_page = |p: P2| {
        [
            area_lo[0] + (p[0] - lo[0]) * scale,
            area_lo[1] + (p[1] - lo[1]) * scale,
        ]
    };
    let mut stock = Group::new("view");
    stock.id = Some("stock".to_owned());
    stock.items.push(Item::Polyline {
        pen: Pen::Thin,
        points: s.stock.iter().map(|p| to_page(*p)).collect(),
        closed: true,
    });
    groups.push(stock);
    for part in &s.parts {
        let mut group = Group::new("view");
        group.id = Some(part.key.clone());
        for l in &part.loops {
            group.items.push(Item::Polyline {
                pen: Pen::Thick,
                points: l.iter().map(|p| to_page(*p)).collect(),
                closed: true,
            });
        }
        groups.push(group);
        let Some(outer) = part.loops.first() else {
            continue;
        };
        let (plo, phi) = bounds(&outer.iter().map(|p| to_page(*p)).collect::<Vec<_>>());
        let (w, h) = (phi[0] - plo[0], phi[1] - plo[1]);
        let middle = [(plo[0] + phi[0]) / 2.0, (plo[1] + phi[1]) / 2.0];
        let mut label = Group::new("view-label");
        label.id = Some(format!("{}-label", part.key));
        let lines = [part.key.clone(), part.name.clone(), part.size.clone()];
        let widest = lines
            .iter()
            .map(|t| text_width(t, LABEL))
            .fold(0.0, f64::max);
        if widest <= 0.9 * w && 3.0 * 1.6 * LABEL <= 0.9 * h {
            for (k, text) in lines.iter().enumerate() {
                let y = middle[1] + 1.6 * LABEL * (1.0 - k as f64) - LABEL / 2.0;
                label.text([middle[0], y], LABEL, 0.0, Anchor::Middle, text.clone());
            }
        } else {
            // A keyed label: the key alone, as large as fits.
            let fit = (0.9 * w / text_width(&part.key, 1.0).max(EPS))
                .min(0.9 * h)
                .clamp(SMALLEST, LABEL);
            label.text(
                [middle[0], middle[1] - fit / 2.0],
                fit,
                0.0,
                Anchor::Middle,
                part.key.clone(),
            );
        }
        groups.push(label);
    }

    // The list of keys.
    let mut list = Group::new("parts-list");
    let left = PAGE[0] - MARGIN - LIST_WIDTH;
    let top = PAGE[1] - MARGIN - HEADER;
    let rows = s.parts.len() + 1;
    let row = ((top - MARGIN) / rows as f64).min(4.5);
    let text = (row / 1.6).min(2.5);
    let columns = [left, left + 18.0, left + LIST_WIDTH];
    list.text(
        [columns[0], top - row + 1.0],
        text,
        0.0,
        Anchor::Start,
        "Key",
    );
    list.text(
        [columns[1], top - row + 1.0],
        text,
        0.0,
        Anchor::Start,
        "Component",
    );
    list.text(
        [columns[2], top - row + 1.0],
        text,
        0.0,
        Anchor::End,
        "Cut size",
    );
    list.items.push(Item::Line {
        pen: Pen::Thin,
        a: [left, top - row],
        b: [left + LIST_WIDTH, top - row],
    });
    for (r, part) in s.parts.iter().enumerate() {
        let y = top - row * (r as f64 + 2.0) + 1.0;
        list.text([columns[0], y], text, 0.0, Anchor::Start, part.key.clone());
        let room_for_name = LIST_WIDTH - 18.0 - text_width(&part.size, text) - 3.0;
        list.text(
            [columns[1], y],
            text,
            0.0,
            Anchor::Start,
            shortened(&part.name, text, room_for_name),
        );
        list.text([columns[2], y], text, 0.0, Anchor::End, part.size.clone());
    }
    groups.push(list);
    Sheet {
        width: PAGE[0],
        height: PAGE[1],
        title: s.title.clone(),
        groups,
        widths: Default::default(),
    }
}

/// A text cut to fit a width, ending in an ellipsis when cut.
fn shortened(text: &str, height: f64, width: f64) -> String {
    if text_width(text, height) <= width {
        return text.to_owned();
    }
    let mut out: String = text.to_owned();
    while !out.is_empty() && text_width(&format!("{out}..."), height) > width {
        out.pop();
    }
    format!("{out}...")
}

#[cfg(test)]
#[path = "nesting_tests.rs"]
mod tests;
