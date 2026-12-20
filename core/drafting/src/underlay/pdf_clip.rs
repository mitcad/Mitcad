// SPDX-License-Identifier: MIT
//! Areas of a PDF page (mitcad#5319): a page's clipping paths applied to
//! what it paints, and its dash patterns to its strokes.
//!
//! [`boolean`] works out the union, intersection or difference of two
//! areas, each rings under the even-odd or the non-zero rule, exactly (no
//! approximation): the plane is cut into horizontal slabs at every vertex
//! and every crossing of two edges, within which no two edges cross, so
//! that each slab's inside is a row of trapezoids between edges; the
//! trapezoids' outline (their sides on the edges, and the parts of the
//! slabs' borders covered on one side only) is linked into rings,
//! counter-clockwise round what is inside and clockwise round holes, an
//! area under either rule. [`clip_polyline`] keeps a stroke's parts
//! inside an area, [`clip_convex`] cuts a ring to a convex one (the common
//! clip, a rectangle), and [`dash`] cuts a stroke into its dashes.

use std::collections::HashMap;

use mitcad_geom2d::geometry::P2;

/// A closed ring of points (the first not repeated at the end).
pub(crate) type Ring = Vec<P2>;

/// A boolean of two areas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    Union,
    Intersect,
    /// The first less the second.
    Subtract,
}

/// An area: its rings and its rule.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Area<'a> {
    pub rings: &'a [Ring],
    pub even_odd: bool,
}

impl<'a> Area<'a> {
    pub(crate) fn even_odd(rings: &'a [Ring]) -> Self {
        Area {
            rings,
            even_odd: true,
        }
    }
}

/// An edge going up, from `lo` to `hi`; `wind` +1 when the ring runs up
/// along it, -1 when down.
#[derive(Clone, Copy, Debug)]
struct Edge {
    lo: P2,
    hi: P2,
    wind: i32,
    second: bool,
}

impl Edge {
    fn x_at(&self, y: f64) -> f64 {
        if y <= self.lo[1] {
            return self.lo[0];
        }
        if y >= self.hi[1] {
            return self.hi[0];
        }
        self.lo[0] + (y - self.lo[1]) * (self.hi[0] - self.lo[0]) / (self.hi[1] - self.lo[1])
    }
}

fn add_edges(rings: &[Ring], second: bool, out: &mut Vec<Edge>) {
    for ring in rings {
        let n = ring.len();
        if n < 3 {
            continue;
        }
        for k in 0..n {
            let (a, b) = (ring[k], ring[(k + 1) % n]);
            if !(a[0].is_finite() && a[1].is_finite() && b[0].is_finite() && b[1].is_finite()) {
                continue;
            }
            if a[1] == b[1] {
                continue;
            }
            let (lo, hi, wind) = if a[1] < b[1] { (a, b, 1) } else { (b, a, -1) };
            out.push(Edge {
                lo,
                hi,
                wind,
                second,
            });
        }
    }
}

/// The most slabs a slab between two vertices is cut into at crossings.
const MAX_CUTS: usize = 1 << 16;

/// The boolean of two areas (`b` None: `a` alone, its rings made into
/// ones of either rule), as rings: counter-clockwise round what is
/// inside, clockwise round holes.
pub(crate) fn boolean(a: Area<'_>, b: Option<Area<'_>>, op: Op) -> Vec<Ring> {
    let mut edges = Vec::new();
    add_edges(a.rings, false, &mut edges);
    let b_even_odd = b.is_some_and(|b| b.even_odd);
    let has_b = b.is_some();
    if let Some(b) = b {
        add_edges(b.rings, true, &mut edges);
    }
    if edges.is_empty() {
        return Vec::new();
    }
    let mut ys: Vec<f64> = edges.iter().flat_map(|e| [e.lo[1], e.hi[1]]).collect();
    ys.sort_by(f64::total_cmp);
    ys.dedup();
    let mut order: Vec<usize> = (0..edges.len()).collect();
    order.sort_by(|i, j| edges[*i].lo[1].total_cmp(&edges[*j].lo[1]));
    let inside = |wa: i32, wb: i32| {
        let ia = if a.even_odd { wa % 2 != 0 } else { wa != 0 };
        let ib = if b_even_odd { wb % 2 != 0 } else { wb != 0 };
        if !has_b {
            return ia;
        }
        match op {
            Op::Union => ia || ib,
            Op::Intersect => ia && ib,
            Op::Subtract => ia && !ib,
        }
    };
    let mut next = 0;
    let mut active: Vec<usize> = Vec::new();
    let mut outline = Outline::default();
    for w in ys.windows(2) {
        let (y0, y1) = (w[0], w[1]);
        while next < order.len() && edges[order[next]].lo[1] <= y0 {
            active.push(order[next]);
            next += 1;
        }
        active.retain(|i| edges[*i].hi[1] > y0);
        let mut ya = y0;
        let mut cuts = 0;
        while ya < y1 {
            let yb = if cuts < MAX_CUTS {
                first_crossing(&edges, &active, ya, y1)
            } else {
                y1
            };
            cuts += 1;
            let spans = spans_of(&edges, &active, ya, yb, &inside);
            outline.slab(&edges, ya, yb, &spans);
            ya = yb;
        }
    }
    outline.level(f64::INFINITY, &[]);
    outline.rings()
}

/// The lowest y above `ya` and below `yb` where two edges cross; `yb`
/// when none do.
fn first_crossing(edges: &[Edge], active: &[usize], ya: f64, yb: f64) -> f64 {
    if active.len() < 2 {
        return yb;
    }
    let mut at: Vec<(f64, f64)> = active
        .iter()
        .map(|i| (edges[*i].x_at(ya), edges[*i].x_at(yb)))
        .collect();
    at.sort_by(|p, q| p.0.total_cmp(&q.0).then(p.1.total_cmp(&q.1)));
    let mut lowest = yb;
    for w in at.windows(2) {
        let ((a0, a1), (b0, b1)) = (w[0], w[1]);
        let scale = 1.0 + a0.abs().max(b0.abs()).max(a1.abs()).max(b1.abs());
        if a1 <= b1 + 1e-12 * scale {
            continue;
        }
        let den = (a1 - a0) - (b1 - b0);
        if den.abs() <= 1e-300 {
            continue;
        }
        let t = (b0 - a0) / den;
        if t > 1e-9 && t < 1.0 - 1e-9 {
            lowest = lowest.min(ya + t * (yb - ya));
        }
    }
    lowest
}

/// The inside of a slab with no crossing in it: its spans, each between
/// a left and a right edge, left to right.
fn spans_of(
    edges: &[Edge],
    active: &[usize],
    ya: f64,
    yb: f64,
    inside: &impl Fn(i32, i32) -> bool,
) -> Vec<(usize, usize)> {
    let mid = 0.5 * (ya + yb);
    let mut sorted: Vec<(f64, usize)> = active.iter().map(|i| (edges[*i].x_at(mid), *i)).collect();
    sorted.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let (mut wa, mut wb) = (0, 0);
    let mut was = false;
    let mut left = 0;
    for (_, i) in sorted {
        let e = &edges[i];
        if e.second {
            wb += e.wind;
        } else {
            wa += e.wind;
        }
        let now = inside(wa, wb);
        if now && !was {
            left = i;
        } else if was && !now {
            spans.push((left, i));
        }
        was = now;
    }
    // Spans that touch along the whole slab are one; a span of no width
    // is none.
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (l, r) in spans {
        let (la, lb) = (edges[l].x_at(ya), edges[l].x_at(yb));
        let (ra, rb) = (edges[r].x_at(ya), edges[r].x_at(yb));
        if ra <= la && rb <= lb {
            continue;
        }
        if let Some(last) = out.last_mut() {
            let (pa, pb) = (edges[last.1].x_at(ya), edges[last.1].x_at(yb));
            if pa >= la && pb >= lb {
                last.1 = r;
                continue;
            }
        }
        out.push((l, r));
    }
    out
}

/// How far apart two pieces' ends may be and still be linked: the same
/// border worked out from two edges (a crossing, a slab's top and the
/// next one's bottom) can differ in its last bits.
const LINK: f64 = 1e-7;

/// The cell of a point on a grid of `LINK`, for finding the pieces that
/// start near it (the cells round it are looked in too).
fn key(p: P2) -> (i64, i64) {
    ((p[0] / LINK).round() as i64, (p[1] / LINK).round() as i64)
}

/// Whether two ends are one point for linking.
fn same_end(a: P2, b: P2) -> bool {
    (a[0] - b[0]).abs() <= LINK && (a[1] - b[1]).abs() <= LINK
}

/// The outline of the slabs' trapezoids as directed pieces.
#[derive(Default)]
struct Outline {
    pieces: Vec<(P2, P2)>,
    /// The spans' tops of the slab last added, and where.
    tops: Vec<(f64, f64)>,
    top_y: f64,
}

impl Outline {
    fn slab(&mut self, edges: &[Edge], ya: f64, yb: f64, spans: &[(usize, usize)]) {
        let bottoms: Vec<(f64, f64)> = spans
            .iter()
            .map(|(l, r)| (edges[*l].x_at(ya), edges[*r].x_at(ya)))
            .collect();
        self.level(ya, &bottoms);
        for (l, r) in spans {
            let (l, r) = (&edges[*l], &edges[*r]);
            // The left side down, the right side up: inside on the left.
            let (lt, lb) = ([l.x_at(yb), yb], [l.x_at(ya), ya]);
            if lt != lb {
                self.pieces.push((lt, lb));
            }
            let (rb, rt) = ([r.x_at(ya), ya], [r.x_at(yb), yb]);
            if rb != rt {
                self.pieces.push((rb, rt));
            }
        }
        self.tops = spans
            .iter()
            .map(|(l, r)| (edges[*l].x_at(yb), edges[*r].x_at(yb)))
            .collect();
        self.top_y = yb;
    }

    /// The border at `y` between the slab below (its tops, when it ends
    /// there) and the one above (`above`, its spans' bottoms): where one
    /// side only is covered, westwards over what is below, eastwards under
    /// what is above.
    fn level(&mut self, y: f64, above: &[(f64, f64)]) {
        let below: Vec<(f64, f64)> = if self.top_y == y || y.is_infinite() {
            std::mem::take(&mut self.tops)
        } else {
            let tops = std::mem::take(&mut self.tops);
            let at = self.top_y;
            // The slab below ended lower: its tops are a border alone.
            for (a, b) in tops {
                if a != b {
                    self.pieces.push(([b, at], [a, at]));
                }
            }
            Vec::new()
        };
        if y.is_infinite() {
            let at = self.top_y;
            for (a, b) in below {
                if a != b {
                    self.pieces.push(([b, at], [a, at]));
                }
            }
            return;
        }
        let mut xs: Vec<f64> = below
            .iter()
            .chain(above.iter())
            .flat_map(|(a, b)| [*a, *b])
            .collect();
        xs.sort_by(f64::total_cmp);
        xs.dedup();
        let covered = |list: &[(f64, f64)], x: f64| list.iter().any(|(a, b)| *a <= x && x <= *b);
        // Runs of one direction, merged.
        let mut west: Vec<(f64, f64)> = Vec::new();
        let mut east: Vec<(f64, f64)> = Vec::new();
        for w in xs.windows(2) {
            let (x0, x1) = (w[0], w[1]);
            let m = 0.5 * (x0 + x1);
            let (b, a) = (covered(&below, m), covered(above, m));
            let list = match (b, a) {
                (true, false) => &mut west,
                (false, true) => &mut east,
                _ => continue,
            };
            match list.last_mut() {
                Some(last) if last.1 == x0 => last.1 = x1,
                _ => list.push((x0, x1)),
            }
        }
        for (x0, x1) in west {
            self.pieces.push(([x1, y], [x0, y]));
        }
        for (x0, x1) in east {
            self.pieces.push(([x0, y], [x1, y]));
        }
    }

    /// The pieces linked into rings, points along one line merged.
    fn rings(self) -> Vec<Ring> {
        let mut from: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (i, (a, _)) in self.pieces.iter().enumerate() {
            from.entry(key(*a)).or_default().push(i);
        }
        let mut used = vec![false; self.pieces.len()];
        let mut out = Vec::new();
        for start in 0..self.pieces.len() {
            if used[start] {
                continue;
            }
            used[start] = true;
            let first = self.pieces[start].0;
            let mut ring = vec![first];
            let mut at = self.pieces[start].1;
            let mut closed = false;
            for _ in 0..self.pieces.len() {
                if same_end(at, first) {
                    closed = true;
                    break;
                }
                ring.push(at);
                let (cx, cy) = key(at);
                let found = (-1..=1)
                    .flat_map(|dx| (-1..=1).map(move |dy| (cx + dx, cy + dy)))
                    .filter_map(|cell| from.get(&cell))
                    .flatten()
                    .copied()
                    .find(|i| !used[*i] && same_end(self.pieces[*i].0, at));
                let Some(i) = found else {
                    break;
                };
                used[i] = true;
                at = self.pieces[i].1;
            }
            if closed {
                let ring = simplify(ring);
                if ring.len() >= 3 {
                    out.push(ring);
                }
            }
        }
        out
    }
}

/// A ring with its points on a line through their neighbours, and points
/// on top of one another, left out.
fn simplify(ring: Ring) -> Ring {
    let mut pts: Ring = Vec::with_capacity(ring.len());
    for p in ring {
        if pts
            .last()
            .is_none_or(|q: &P2| (q[0] - p[0]).abs() + (q[1] - p[1]).abs() > 1e-12)
        {
            pts.push(p);
        }
    }
    let same_ends = |pts: &Ring| {
        let (f, l) = (pts[0], pts[pts.len() - 1]);
        (f[0] - l[0]).abs() + (f[1] - l[1]).abs() <= 1e-12
    };
    while pts.len() >= 2 && same_ends(&pts) {
        pts.pop();
    }
    let mut changed = true;
    while changed && pts.len() >= 3 {
        changed = false;
        let n = pts.len();
        let mut keep = Vec::with_capacity(n);
        for k in 0..n {
            let (a, p, b) = (pts[(k + n - 1) % n], pts[k], pts[(k + 1) % n]);
            let (u, v) = ([p[0] - a[0], p[1] - a[1]], [b[0] - p[0], b[1] - p[1]]);
            let cross = u[0] * v[1] - u[1] * v[0];
            let dot = u[0] * v[0] + u[1] * v[1];
            let size = u[0].hypot(u[1]) * v[0].hypot(v[1]);
            if cross.abs() <= 1e-12 * size && dot > 0.0 {
                changed = true;
                continue;
            }
            keep.push(p);
        }
        if keep.len() < 3 {
            return keep;
        }
        pts = keep;
    }
    pts
}

/// Twice a ring's signed area (counter-clockwise positive).
pub(crate) fn signed_area2(ring: &[P2]) -> f64 {
    let n = ring.len();
    (0..n)
        .map(|k| {
            let (a, b) = (ring[k], ring[(k + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum()
}

/// The bounds of rings: lower left and upper right; None when empty.
pub(crate) fn bounds(rings: &[Ring]) -> Option<[f64; 4]> {
    let mut it = rings.iter().flatten();
    let first = it.next()?;
    let mut b = [first[0], first[1], first[0], first[1]];
    for p in it {
        b = [
            b[0].min(p[0]),
            b[1].min(p[1]),
            b[2].max(p[0]),
            b[3].max(p[1]),
        ];
    }
    Some(b)
}

fn within(inner: &[f64; 4], outer: &[f64; 4]) -> bool {
    inner[0] >= outer[0] && inner[1] >= outer[1] && inner[2] <= outer[2] && inner[3] <= outer[3]
}

fn apart(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[2] < b[0] || b[2] < a[0] || a[3] < b[1] || b[3] < a[1]
}

/// Whether a ring is convex (either way round, its turns all one way).
pub(crate) fn is_convex(ring: &[P2]) -> bool {
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let mut sign = 0.0f64;
    for k in 0..n {
        let (a, b, c) = (ring[k], ring[(k + 1) % n], ring[(k + 2) % n]);
        let cross = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
        if cross.abs() <= 1e-300 {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return false;
        }
    }
    sign != 0.0
}

/// A ring cut to a convex ring (counter-clockwise), Sutherland and
/// Hodgman's way: the winding of every point inside the convex ring is
/// kept.
pub(crate) fn clip_convex(ring: &[P2], convex: &[P2]) -> Ring {
    let side = |a: P2, b: P2, p: P2| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let mut out: Ring = ring.to_vec();
    let n = convex.len();
    for k in 0..n {
        if out.is_empty() {
            break;
        }
        let (a, b) = (convex[k], convex[(k + 1) % n]);
        let input = std::mem::take(&mut out);
        let m = input.len();
        for i in 0..m {
            let (p, q) = (input[(i + m - 1) % m], input[i]);
            let (sp, sq) = (side(a, b, p), side(a, b, q));
            let cut = |p: P2, q: P2| {
                let t = sp / (sp - sq);
                [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]
            };
            match (sp >= 0.0, sq >= 0.0) {
                (true, true) => out.push(q),
                (true, false) => out.push(cut(p, q)),
                (false, true) => {
                    out.push(cut(p, q));
                    out.push(q);
                }
                (false, false) => {}
            }
        }
    }
    out
}

/// A clipping area of a page: its rings (even-odd, as [`boolean`] gives
/// them), its bounds, and the ring itself when it is one convex ring
/// (counter-clockwise).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ClipArea {
    pub rings: Vec<Ring>,
    pub bounds: [f64; 4],
    pub convex: Option<Ring>,
}

impl ClipArea {
    /// The area of a path's rings under its rule; None when it is empty.
    pub(crate) fn of(rings: &[Ring], even_odd: bool) -> Option<ClipArea> {
        let usable: Vec<Ring> = rings.iter().filter(|r| r.len() >= 3).cloned().collect();
        if usable.len() == 1 && is_convex(&usable[0]) {
            let mut ring = usable[0].clone();
            if signed_area2(&ring) < 0.0 {
                ring.reverse();
            }
            return ClipArea::made(vec![ring]);
        }
        let area = Area {
            rings: &usable,
            even_odd,
        };
        ClipArea::made(boolean(area, None, Op::Union))
    }

    fn made(rings: Vec<Ring>) -> Option<ClipArea> {
        let bounds = bounds(&rings)?;
        let convex = (rings.len() == 1 && is_convex(&rings[0])).then(|| rings[0].clone());
        Some(ClipArea {
            rings,
            bounds,
            convex,
        })
    }

    /// This area within another; None when nothing is left.
    pub(crate) fn and(&self, other: &ClipArea) -> Option<ClipArea> {
        if apart(&self.bounds, &other.bounds) {
            return None;
        }
        if let (Some(a), Some(b)) = (&self.convex, &other.convex) {
            let cut = clip_convex(a, b);
            if cut.len() < 3 || signed_area2(&cut).abs() <= 1e-300 {
                return None;
            }
            return ClipArea::made(vec![cut]);
        }
        let rings = boolean(
            Area::even_odd(&self.rings),
            Some(Area::even_odd(&other.rings)),
            Op::Intersect,
        );
        ClipArea::made(rings)
    }

    /// Whether a point is inside.
    pub(crate) fn contains(&self, p: P2) -> bool {
        if p[0] < self.bounds[0]
            || p[0] > self.bounds[2]
            || p[1] < self.bounds[1]
            || p[1] > self.bounds[3]
        {
            return false;
        }
        let mut odd = false;
        for ring in &self.rings {
            if inside_ring(ring, p) {
                odd = !odd;
            }
        }
        odd
    }

    /// A fill's rings cut to the area: as they are when they lie within
    /// it, none when they lie apart, else the cut rings (`even_odd` the
    /// rule they are filled by: kept when cut to one convex ring, even-odd
    /// otherwise). Returns the rings and their rule.
    pub(crate) fn cut_fill(&self, rings: Vec<Ring>, even_odd: bool) -> (Vec<Ring>, bool) {
        let Some(b) = bounds(&rings) else {
            return (Vec::new(), even_odd);
        };
        if apart(&b, &self.bounds) {
            return (Vec::new(), even_odd);
        }
        if let Some(convex) = &self.convex {
            if within(&b, &self.bounds) && rings.iter().flatten().all(|p| inside_convex(convex, *p))
            {
                return (rings, even_odd);
            }
            let out: Vec<Ring> = rings
                .iter()
                .map(|r| clip_convex(r, convex))
                .filter(|r| r.len() >= 3 && signed_area2(r).abs() > 1e-300)
                .collect();
            return (out, even_odd);
        }
        let out = boolean(
            Area {
                rings: &rings,
                even_odd,
            },
            Some(Area::even_odd(&self.rings)),
            Op::Intersect,
        );
        (out, true)
    }

    /// A stroke's parts inside the area.
    pub(crate) fn cut_stroke(&self, points: &[P2]) -> Vec<Vec<P2>> {
        let Some(b) = bounds(&[points.to_vec()]) else {
            return Vec::new();
        };
        if apart(&b, &self.bounds) {
            return Vec::new();
        }
        if let Some(convex) = &self.convex
            && within(&b, &self.bounds)
            && points.iter().all(|p| inside_convex(convex, *p))
        {
            return vec![points.to_vec()];
        }
        clip_polyline(points, self)
    }
}

/// Whether a point is inside a ring (even-odd).
pub(crate) fn inside_ring(ring: &[P2], p: P2) -> bool {
    let mut odd = false;
    let n = ring.len();
    for k in 0..n {
        let (a, b) = (ring[k], ring[(k + n - 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                odd = !odd;
            }
        }
    }
    odd
}

/// Whether a point is inside or on a convex ring (counter-clockwise).
fn inside_convex(ring: &[P2], p: P2) -> bool {
    let n = ring.len();
    (0..n).all(|k| {
        let (a, b) = (ring[k], ring[(k + 1) % n]);
        let c = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let size = (b[0] - a[0]).abs() + (b[1] - a[1]).abs();
        c >= -1e-9 * size
    })
}

/// The parts of a polyline inside an area: each segment cut where it
/// crosses the area's rings, its pieces kept by their middles, the kept
/// pieces joined.
pub(crate) fn clip_polyline(points: &[P2], area: &ClipArea) -> Vec<Vec<P2>> {
    let mut out: Vec<Vec<P2>> = Vec::new();
    let mut run: Vec<P2> = Vec::new();
    for w in points.windows(2) {
        let (p, q) = (w[0], w[1]);
        let d = [q[0] - p[0], q[1] - p[1]];
        let mut ts = vec![0.0, 1.0];
        let seg = [
            p[0].min(q[0]),
            p[1].min(q[1]),
            p[0].max(q[0]),
            p[1].max(q[1]),
        ];
        if !apart(&seg, &area.bounds) {
            for ring in &area.rings {
                let n = ring.len();
                for k in 0..n {
                    let (a, b) = (ring[k], ring[(k + 1) % n]);
                    let e = [b[0] - a[0], b[1] - a[1]];
                    let den = d[0] * e[1] - d[1] * e[0];
                    if den.abs() < 1e-300 {
                        continue;
                    }
                    let f = [a[0] - p[0], a[1] - p[1]];
                    let t = (f[0] * e[1] - f[1] * e[0]) / den;
                    let s = (f[0] * d[1] - f[1] * d[0]) / den;
                    if t > 0.0 && t < 1.0 && (0.0..=1.0).contains(&s) {
                        ts.push(t);
                    }
                }
            }
        }
        ts.sort_by(f64::total_cmp);
        ts.dedup();
        let at = |t: f64| [p[0] + d[0] * t, p[1] + d[1] * t];
        for pair in ts.windows(2) {
            let (t0, t1) = (pair[0], pair[1]);
            if t1 - t0 <= 1e-12 {
                continue;
            }
            if area.contains(at(0.5 * (t0 + t1))) {
                if run.is_empty() {
                    run.push(at(t0));
                }
                if t1 >= 1.0 {
                    run.push(q);
                }
            } else if !run.is_empty() {
                run.push(at(t0));
                if run.len() >= 2 {
                    out.push(std::mem::take(&mut run));
                }
                run.clear();
            }
        }
    }
    if run.len() >= 2 {
        out.push(run);
    }
    out
}

/// A stroke's dashes: `pattern` the lengths on and off (an odd count
/// repeated), `phase` how far into it the stroke starts, `length` a
/// segment's length in the units of the pattern. A pattern of no length
/// keeps the stroke whole.
pub(crate) fn dash(
    points: &[P2],
    pattern: &[f64],
    phase: f64,
    length: impl Fn(P2, P2) -> f64,
) -> Vec<Vec<P2>> {
    let mut lengths: Vec<f64> = pattern.iter().map(|v| v.max(0.0)).collect();
    if lengths.len() % 2 == 1 {
        lengths.extend(lengths.clone());
    }
    let total: f64 = lengths.iter().sum();
    if lengths.is_empty()
        || total.is_nan()
        || total <= 0.0
        || !total.is_finite()
        || points.len() < 2
    {
        return vec![points.to_vec()];
    }
    // Where in the pattern the stroke starts.
    let mut at = phase.rem_euclid(total);
    let mut index = 0;
    while at >= lengths[index] {
        at -= lengths[index];
        index = (index + 1) % lengths.len();
    }
    let mut left = lengths[index] - at;
    let mut on = index % 2 == 0;
    let mut out: Vec<Vec<P2>> = Vec::new();
    let mut run: Vec<P2> = if on { vec![points[0]] } else { Vec::new() };
    // A cap on the dashes of one stroke.
    let mut dashes = 0usize;
    for w in points.windows(2) {
        let (p, q) = (w[0], w[1]);
        let l = length(p, q);
        if l.is_nan() || l <= 0.0 || !l.is_finite() {
            if on {
                run.push(q);
            }
            continue;
        }
        let mut done = 0.0;
        while l - done > left {
            done += left;
            let t = done / l;
            let point = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
            if on {
                run.push(point);
                out.push(std::mem::take(&mut run));
            } else {
                run = vec![point];
            }
            on = !on;
            index = (index + 1) % lengths.len();
            left = lengths[index];
            dashes += 1;
            if dashes > 1_000_000 {
                return vec![points.to_vec()];
            }
        }
        left -= l - done;
        if on {
            run.push(q);
        }
    }
    if on && run.len() >= 2 {
        out.push(run);
    }
    out
}
