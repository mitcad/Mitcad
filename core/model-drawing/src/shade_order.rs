// SPDX-License-Identifier: MIT
//! A shaded view's faces in an order that shows the nearest face at each
//! point (mitcad#5141). The faces' triangles turned to the eye are painted
//! one over another as vector polygons (the sheet, the SVG and the PDF
//! paint them in order), so the order is the visibility: a triangle that
//! hides part of another must come after it.
//!
//! Sorting the triangles by their middles' depths is not enough: a long
//! thin triangle (a fillet's strip) whose middle lies far can still be in
//! front of a small one (a hole's wall) where the two overlap on paper.
//! Here each pair of triangles that overlap on paper is compared where
//! they overlap ([`visible`]): the one nearer the eye there is painted
//! after the other (a topological order, the farthest first among those
//! free to go). A triangle that passes through another (two bodies that
//! overlap) is first split along the line where they cross. Where the
//! order runs in a circle (three triangles each in front of the next), the
//! farthest triangle left is painted, and what lies behind it of the
//! triangles still waiting is cut away from them, so that they no longer
//! overlap it. The pieces are convex polygons, each painted with its
//! triangle's gradient, which is exact over any part of it.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};

use super::P2;

/// A triangle of a shaded view turned to the eye: its corners in view
/// coordinates and how far each lies toward the eye (larger is nearer).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Facet {
    pub points: [P2; 3],
    pub depths: [f64; 3],
}

impl Facet {
    /// Its middle's depth.
    pub fn middle_depth(&self) -> f64 {
        (self.depths[0] + self.depths[1] + self.depths[2]) / 3.0
    }
}

/// A facet's depth as an affine function of a point of the view.
#[derive(Debug, Clone, Copy)]
struct Plane {
    origin: P2,
    depth: f64,
    slope: [f64; 2],
}

impl Plane {
    /// None for a facet without area on paper (seen edge on).
    fn of(facet: &Facet) -> Option<Plane> {
        let [p0, p1, p2] = facet.points;
        let e1 = sub(p1, p0);
        let e2 = sub(p2, p0);
        let det = cross(e1, e2);
        let size = dot(e1, e1) + dot(e2, e2);
        if !det.is_finite() || !size.is_finite() || det.abs() <= 1e-12 * size {
            return None;
        }
        let d1 = facet.depths[1] - facet.depths[0];
        let d2 = facet.depths[2] - facet.depths[0];
        // The slope g in the view's plane: g·e1 = d1, g·e2 = d2.
        let slope = [
            (d1 * e2[1] - d2 * e1[1]) / det,
            (e1[0] * d2 - e2[0] * d1) / det,
        ];
        if !slope.iter().all(|v| v.is_finite()) || !facet.depths[0].is_finite() {
            return None;
        }
        Some(Plane {
            origin: p0,
            depth: facet.depths[0],
            slope,
        })
    }

    fn at(&self, p: P2) -> f64 {
        self.depth
            + self.slope[0] * (p[0] - self.origin[0])
            + self.slope[1] * (p[1] - self.origin[1])
    }
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// A polygon's signed area, positive counter-clockwise.
fn area(poly: &[P2]) -> f64 {
    let n = poly.len();
    if n < 3 {
        return 0.0;
    }
    (0..n)
        .map(|i| cross(poly[i], poly[(i + 1) % n]))
        .sum::<f64>()
        / 2.0
}

/// A polygon's edges as pairs of its corners, the last back to the first.
fn edges<T: Copy>(poly: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    poly.iter()
        .copied()
        .zip(poly.iter().copied().cycle().skip(1))
}

/// The part of a convex polygon where the affine `f` is not negative
/// (Sutherland and Hodgman), without repeated corners.
fn keep(poly: &[P2], f: impl Fn(P2) -> f64) -> Vec<P2> {
    let n = poly.len();
    let mut out: Vec<P2> = Vec::with_capacity(n + 2);
    if n == 0 {
        return out;
    }
    let values: Vec<f64> = poly.iter().map(|p| f(*p)).collect();
    for ((a, b), (fa, fb)) in edges(poly).zip(edges(&values)) {
        if fa >= 0.0 {
            out.push(a);
        }
        if (fa >= 0.0) != (fb >= 0.0) {
            let t = fa / (fa - fb);
            if t.is_finite() {
                out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            }
        }
    }
    out.dedup();
    if out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    if out.len() < 3 {
        out.clear();
    }
    out
}

/// The left side of the line from `a` to `b` (inside a counter-clockwise
/// polygon's edge), as an affine function.
fn left_of(a: P2, b: P2) -> impl Fn(P2) -> f64 {
    let d = sub(b, a);
    move |p| cross(d, sub(p, a))
}

/// The common part of two convex counter-clockwise polygons.
fn overlap(a: &[P2], b: &[P2]) -> Vec<P2> {
    let mut out = a.to_vec();
    for (p, q) in edges(b) {
        out = keep(&out, left_of(p, q));
        if out.is_empty() {
            break;
        }
    }
    out
}

/// What of the convex polygon `y` lies outside the convex
/// counter-clockwise polygon `x`: convex pieces, one beyond each edge of
/// `x` in turn.
fn outside(y: &[P2], x: &[P2]) -> Vec<Vec<P2>> {
    let mut pieces = Vec::new();
    let mut rest = y.to_vec();
    for (a, b) in edges(x) {
        let inside = left_of(a, b);
        let beyond = keep(&rest, |p| -inside(p));
        if !beyond.is_empty() {
            pieces.push(beyond);
        }
        rest = keep(&rest, &inside);
        if rest.is_empty() {
            break;
        }
    }
    pieces
}

fn bounds(poly: &[P2]) -> (P2, P2) {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in poly {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    (lo, hi)
}

/// Two boxes' joint box.
fn joined((lo, hi): (P2, P2), (a, b): (P2, P2)) -> (P2, P2) {
    (
        [lo[0].min(a[0]), lo[1].min(a[1])],
        [hi[0].max(b[0]), hi[1].max(b[1])],
    )
}

/// No box yet.
const NO_BOX: (P2, P2) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);

/// What is too small to count: an overlap's area and a difference of
/// depths.
#[derive(Debug, Clone, Copy)]
struct Tolerance {
    area: f64,
    depth: f64,
}

/// A triangle or a piece of one: a convex counter-clockwise polygon.
#[derive(Debug, Clone)]
struct Node {
    poly: Vec<P2>,
    facet: usize,
    lo: P2,
    hi: P2,
}

impl Node {
    fn new(poly: Vec<P2>, facet: usize) -> Self {
        let (lo, hi) = bounds(&poly);
        Self {
            poly,
            facet,
            lo,
            hi,
        }
    }
}

/// How two polygons lie where they overlap on paper.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Relation {
    /// They do not overlap, or lie in one plane there.
    Apart,
    /// The first is nearer the eye.
    Front,
    /// The first is farther.
    Behind,
    /// One passes through the other; by how much the first is nearer
    /// (positive) or farther (negative) at most.
    Crossing(f64, f64),
}

fn relate(a: &Node, b: &Node, pa: &Plane, pb: &Plane, tol: Tolerance) -> Relation {
    if a.hi[0] <= b.lo[0] || b.hi[0] <= a.lo[0] || a.hi[1] <= b.lo[1] || b.hi[1] <= a.lo[1] {
        return Relation::Apart;
    }
    let common = overlap(&a.poly, &b.poly);
    if area(&common) <= tol.area {
        return Relation::Apart;
    }
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for p in &common {
        let d = pa.at(*p) - pb.at(*p);
        low = low.min(d);
        high = high.max(d);
    }
    match (high > tol.depth, low < -tol.depth) {
        (true, true) => Relation::Crossing(high, low),
        (true, false) => Relation::Front,
        (false, true) => Relation::Behind,
        (false, false) => Relation::Apart,
    }
}

/// A uniform grid over the view: which polygons cover each cell.
struct Grid {
    lo: P2,
    cell: f64,
    nx: usize,
    ny: usize,
    cells: Vec<Vec<u32>>,
}

impl Grid {
    fn new(lo: P2, hi: P2, cell: f64) -> Self {
        let count = |k: usize| (((hi[k] - lo[k]) / cell).floor().max(0.0) as usize + 1).min(4096);
        let (nx, ny) = (count(0), count(1));
        Self {
            lo,
            cell,
            nx,
            ny,
            cells: vec![Vec::new(); nx * ny],
        }
    }

    fn index(&self, v: f64, k: usize, n: usize) -> usize {
        let i = ((v - self.lo[k]) / self.cell).floor();
        if i.is_finite() && i > 0.0 {
            (i as usize).min(n - 1)
        } else {
            0
        }
    }

    /// The cells a convex polygon covers: row by row, the columns its part
    /// in the row's band spans.
    fn footprint(&self, node: &Node) -> Vec<usize> {
        let mut out = Vec::new();
        let r0 = self.index(node.lo[1], 1, self.ny);
        let r1 = self.index(node.hi[1], 1, self.ny);
        for r in r0..=r1 {
            let (c0, c1) = if r0 == r1 {
                (node.lo[0], node.hi[0])
            } else {
                let y0 = self.lo[1] + r as f64 * self.cell;
                let y1 = y0 + self.cell;
                let band = keep(&keep(&node.poly, |p| p[1] - y0), |p| y1 - p[1]);
                if band.is_empty() {
                    // Touched along the band's edge only: the polygon's
                    // own span, to be safe.
                    (node.lo[0], node.hi[0])
                } else {
                    let (lo, hi) = bounds(&band);
                    (lo[0], hi[0])
                }
            };
            let c0 = self.index(c0, 0, self.nx);
            let c1 = self.index(c1, 0, self.nx);
            out.extend((c0..=c1).map(|c| r * self.nx + c));
        }
        out
    }

    fn insert(&mut self, cells: &[usize], id: u32) {
        for c in cells {
            self.cells[*c].push(id);
        }
    }
}

/// A node by its depth, the farthest first out of a [`BinaryHeap`] (ties
/// by the node's number, for an order that does not vary).
#[derive(Debug, Clone, Copy)]
struct Far {
    depth: f64,
    node: u32,
}

impl PartialEq for Far {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Far {}

impl PartialOrd for Far {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Far {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .depth
            .total_cmp(&self.depth)
            .then(other.node.cmp(&self.node))
    }
}

/// The working set of [`visible`]: the polygons, the grid over them and
/// which must be painted after which.
struct Order<'a> {
    facets: &'a [Facet],
    planes: Vec<Option<Plane>>,
    tol: Tolerance,
    nodes: Vec<Node>,
    alive: Vec<bool>,
    grid: Grid,
    /// Those in front of each (painted after it).
    over: Vec<Vec<u32>>,
    /// Those behind each (painted before it).
    under: Vec<Vec<u32>>,
    stamp: Vec<u32>,
    mark: u32,
}

impl Order<'_> {
    fn plane(&self, node: u32) -> &Plane {
        // Only facets with a plane become nodes.
        self.planes[self.nodes[node as usize].facet]
            .as_ref()
            .expect("a node's facet has a plane")
    }

    fn add(&mut self, poly: Vec<P2>, facet: usize) -> u32 {
        let node = Node::new(poly, facet);
        let id = self.nodes.len() as u32;
        let cells = self.grid.footprint(&node);
        self.grid.insert(&cells, id);
        self.nodes.push(node);
        self.alive.push(true);
        self.over.push(Vec::new());
        self.under.push(Vec::new());
        self.stamp.push(0);
        id
    }

    /// The live nodes sharing a cell with `node` that `wanted` accepts.
    fn near(&mut self, node: u32, wanted: impl Fn(u32) -> bool) -> Vec<u32> {
        self.mark = self.mark.wrapping_add(1);
        if self.mark == 0 {
            self.stamp.iter_mut().for_each(|s| *s = 0);
            self.mark = 1;
        }
        let cells = self.grid.footprint(&self.nodes[node as usize]);
        let mut out = Vec::new();
        for c in cells {
            for &other in &self.grid.cells[c] {
                let o = other as usize;
                if other == node || self.stamp[o] == self.mark {
                    continue;
                }
                self.stamp[o] = self.mark;
                if self.alive[o] && wanted(other) {
                    out.push(other);
                }
            }
        }
        out.sort_unstable();
        out
    }

    fn relation(&self, a: u32, b: u32) -> Relation {
        relate(
            &self.nodes[a as usize],
            &self.nodes[b as usize],
            self.plane(a),
            self.plane(b),
            self.tol,
        )
    }

    /// `behind` is painted before `front`.
    fn edge(&mut self, behind: u32, front: u32) {
        self.over[behind as usize].push(front);
        self.under[front as usize].push(behind);
    }

    /// Every pair that overlaps on paper related, a polygon that passes
    /// through another split where they cross.
    fn relate_all(&mut self) {
        let mut done = vec![false; self.nodes.len()];
        let mut queue: VecDeque<u32> = (0..self.nodes.len() as u32).collect();
        while let Some(i) = queue.pop_front() {
            if !self.alive[i as usize] {
                continue;
            }
            // Each pair once: with those related before.
            let near = self.near(i, |j| done.get(j as usize).copied().unwrap_or(false));
            let mut found = Vec::with_capacity(near.len());
            let mut crossing = None;
            for j in near {
                match self.relation(i, j) {
                    Relation::Apart => {}
                    Relation::Front => found.push((j, true)),
                    Relation::Behind => found.push((j, false)),
                    Relation::Crossing(..) => {
                        crossing = Some(j);
                        break;
                    }
                }
            }
            if let Some(j) = crossing {
                // Split where the two planes meet: each piece then lies on
                // one side of the other.
                let (pi, pj) = (*self.plane(i), *self.plane(j));
                let facet = self.nodes[i as usize].facet;
                let poly = self.nodes[i as usize].poly.clone();
                self.alive[i as usize] = false;
                let nearer = keep(&poly, |p| pi.at(p) - pj.at(p));
                let farther = keep(&poly, |p| pj.at(p) - pi.at(p));
                for piece in [nearer, farther] {
                    if area(&piece) > self.tol.area {
                        let id = self.add(piece, facet);
                        done.push(false);
                        queue.push_back(id);
                    }
                }
                continue;
            }
            for (j, front) in found {
                if front {
                    self.edge(j, i);
                } else {
                    self.edge(i, j);
                }
            }
            done[i as usize] = true;
        }
    }

    fn depth(&self, node: u32) -> f64 {
        self.facets[self.nodes[node as usize].facet].middle_depth()
    }

    /// The nodes in a topological order, the farthest first among those
    /// free to go; a circle broken by cutting away what lies behind its
    /// farthest node of those still waiting.
    fn paint(mut self) -> Vec<(Vec<P2>, usize)> {
        let n = self.nodes.len();
        let mut painted = vec![false; n];
        let mut count: Vec<u32> = (0..n)
            .map(|x| {
                if self.alive[x] {
                    self.under[x]
                        .iter()
                        .filter(|b| self.alive[**b as usize])
                        .count() as u32
                } else {
                    0
                }
            })
            .collect();
        let mut ready = BinaryHeap::new();
        let mut waiting = BinaryHeap::new();
        let mut left = 0usize;
        for x in 0..n as u32 {
            if !self.alive[x as usize] {
                continue;
            }
            left += 1;
            let far = Far {
                depth: self.depth(x),
                node: x,
            };
            waiting.push(far);
            if count[x as usize] == 0 {
                ready.push(far);
            }
        }
        let mut out = Vec::with_capacity(left);
        while left > 0 {
            if let Some(Far { node: x, .. }) = ready.pop() {
                let xi = x as usize;
                if !self.alive[xi] || painted[xi] || count[xi] != 0 {
                    continue;
                }
                painted[xi] = true;
                left -= 1;
                out.push((self.nodes[xi].poly.clone(), self.nodes[xi].facet));
                for &z in &self.over[xi] {
                    let zi = z as usize;
                    if self.alive[zi] && !painted[zi] {
                        count[zi] -= 1;
                        if count[zi] == 0 {
                            ready.push(Far {
                                depth: self.depth(z),
                                node: z,
                            });
                        }
                    }
                }
                continue;
            }
            // A circle: the farthest node still waiting goes next, with
            // what it hides of those behind it cut away from them.
            let Some(x) = std::iter::from_fn(|| waiting.pop())
                .map(|f| f.node)
                .find(|x| self.alive[*x as usize] && !painted[*x as usize])
            else {
                break;
            };
            let behind: Vec<u32> = self.under[x as usize]
                .iter()
                .copied()
                .filter(|y| self.alive[*y as usize] && !painted[*y as usize])
                .collect();
            for y in behind {
                let yi = y as usize;
                let pieces = outside(&self.nodes[yi].poly, &self.nodes[x as usize].poly);
                let facet = self.nodes[yi].facet;
                self.alive[yi] = false;
                left -= 1;
                for &z in &self.over[yi] {
                    let zi = z as usize;
                    if self.alive[zi] && !painted[zi] {
                        count[zi] -= 1;
                        if count[zi] == 0 && z != x {
                            ready.push(Far {
                                depth: self.depth(z),
                                node: z,
                            });
                        }
                    }
                }
                for piece in pieces {
                    if area(&piece) <= self.tol.area {
                        continue;
                    }
                    let p = self.add(piece, facet);
                    painted.push(false);
                    count.push(0);
                    left += 1;
                    let near = self.near(p, |z| z != x && !painted[z as usize]);
                    for z in near {
                        let front = match self.relation(p, z) {
                            Relation::Apart => continue,
                            Relation::Front => true,
                            Relation::Behind => false,
                            // A piece of a polygon that passed through
                            // none: only by rounding, the larger side.
                            Relation::Crossing(high, low) => high >= -low,
                        };
                        let zi = z as usize;
                        if front {
                            self.edge(z, p);
                            count[p as usize] += 1;
                        } else {
                            self.edge(p, z);
                            count[zi] += 1;
                        }
                    }
                    let far = Far {
                        depth: self.depth(p),
                        node: p,
                    };
                    waiting.push(far);
                    if count[p as usize] == 0 {
                        ready.push(far);
                    }
                }
            }
            count[x as usize] = 0;
            ready.push(Far {
                depth: self.depth(x),
                node: x,
            });
        }
        out
    }
}

/// The facets in the order to paint them (mitcad#5141): convex
/// counter-clockwise polygons, each a facet or a piece of one with the
/// facet's index, such that at each point of the view the nearest facet
/// covering it is painted last there. A facet without area on paper is
/// left out; facets that do not overlap keep the order of their middles'
/// depths, the farthest first.
pub fn visible(facets: &[Facet]) -> Vec<(Vec<P2>, usize)> {
    let planes: Vec<Option<Plane>> = facets.iter().map(Plane::of).collect();
    let mut polys = Vec::new();
    for (k, facet) in facets.iter().enumerate() {
        if planes[k].is_none() {
            continue;
        }
        let mut poly = facet.points.to_vec();
        if area(&poly) < 0.0 {
            poly.reverse();
        }
        polys.push((poly, k));
    }
    if polys.is_empty() {
        return Vec::new();
    }
    let mut whole = NO_BOX;
    let mut deepest: f64 = 0.0;
    for (poly, k) in &polys {
        whole = joined(whole, bounds(poly));
        for d in facets[*k].depths {
            deepest = deepest.max(d.abs());
        }
    }
    let (lo, hi) = whole;
    let extent = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-9);
    let scale = extent.max(deepest).max(1.0);
    let tol = Tolerance {
        area: extent * extent * 1e-12,
        depth: scale * 1e-9,
    };
    // Cells about twice a triangle's size, at most 512 along the view.
    let total: f64 = polys.iter().map(|(p, _)| area(p)).sum();
    let typical = (total / polys.len() as f64).sqrt();
    let mut cell = (2.0 * typical).max(extent / 512.0);
    if !cell.is_finite() || cell <= 0.0 {
        cell = extent;
    }
    let mut order = Order {
        facets,
        planes,
        tol,
        nodes: Vec::with_capacity(polys.len()),
        alive: Vec::with_capacity(polys.len()),
        grid: Grid::new(lo, hi, cell),
        over: Vec::with_capacity(polys.len()),
        under: Vec::with_capacity(polys.len()),
        stamp: Vec::with_capacity(polys.len()),
        mark: 0,
    };
    for (poly, k) in polys {
        order.add(poly, k);
    }
    order.relate_all();
    order.paint()
}

/// How well a painted order shows the nearest facets (mitcad#5141),
/// sampled at points across the facets' extent.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct OrderCheck {
    /// The sample points inside some facet.
    pub samples: usize,
    /// Those where the polygon painted last belongs to a facet behind the
    /// nearest one there.
    pub hidden_shown: usize,
    /// Those where nothing is painted.
    pub unpainted: usize,
    /// The most by which a painted facet lies behind the nearest one, view
    /// millimetres.
    pub worst: f64,
}

/// Whether a point lies inside a convex polygon by `margin` at least
/// (negative: within that much outside), the polygon either way round.
fn inside(poly: &[P2], p: P2, margin: f64) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let sign = if area(poly) < 0.0 { -1.0 } else { 1.0 };
    edges(poly).all(|(a, b)| {
        let d = sub(b, a);
        let length = dot(d, d).sqrt();
        length > 0.0 && sign * cross(d, sub(p, a)) >= margin * length
    })
}

/// The facet nearest the eye at a point of the view, by its index: the one
/// [`visible`] shows there; none where no facet is.
pub fn nearest_at(facets: &[Facet], at: P2) -> Option<usize> {
    let mut best: Option<(f64, usize)> = None;
    for (i, facet) in facets.iter().enumerate() {
        if !inside(&facet.points, at, 0.0) {
            continue;
        }
        let Some(plane) = Plane::of(facet) else {
            continue;
        };
        let depth = plane.at(at);
        if best.is_none_or(|(d, _)| depth > d) {
            best = Some((depth, i));
        }
    }
    best.map(|(_, i)| i)
}

/// Checks a painted order of `facets` (`painted` as [`visible`] gives it:
/// polygons with their facets' indices, painted in order) on a grid of
/// `across` points along the longer side of the facets' extent: at each
/// point inside a facet, whether the polygon painted last there is of the
/// nearest facet. Points on a facet's edge are left out.
pub fn check(facets: &[Facet], painted: &[(Vec<P2>, usize)], across: usize) -> OrderCheck {
    let planes: Vec<Option<Plane>> = facets.iter().map(Plane::of).collect();
    let (lo, hi) = facets
        .iter()
        .zip(&planes)
        .filter(|(_, plane)| plane.is_some())
        .fold(NO_BOX, |b, (facet, _)| joined(b, bounds(&facet.points)));
    let mut out = OrderCheck::default();
    if lo[0] > hi[0] || lo[1] > hi[1] || across == 0 {
        return out;
    }
    let extent = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-9);
    let grid = Samples::new(lo, hi, extent / across as f64);
    let margin = grid.step * 1e-3;
    let mut nearest = vec![f64::NEG_INFINITY; grid.nx * grid.ny];
    for (facet, plane) in facets.iter().zip(&planes) {
        let Some(plane) = plane else {
            continue;
        };
        grid.each_inside(&facet.points, margin, |s, p| {
            nearest[s] = nearest[s].max(plane.at(p));
        });
    }
    let mut top = vec![usize::MAX; grid.nx * grid.ny];
    let touch = -extent * 1e-12;
    for (k, (poly, _)) in painted.iter().enumerate() {
        grid.each_inside(poly, touch, |s, _| top[s] = k);
    }
    let deepest = facets
        .iter()
        .flat_map(|f| f.depths)
        .fold(0.0f64, |m, d| m.max(d.abs()));
    let tol = extent.max(deepest).max(1.0) * 1e-6;
    for (s, (near, painted_last)) in nearest.iter().zip(&top).enumerate() {
        if !near.is_finite() {
            continue;
        }
        out.samples += 1;
        let plane = painted
            .get(*painted_last)
            .and_then(|(_, facet)| planes.get(*facet))
            .and_then(|p| p.as_ref());
        let Some(plane) = plane else {
            out.unpainted += 1;
            continue;
        };
        let behind = near - plane.at(grid.point(s));
        if behind > tol {
            out.hidden_shown += 1;
            out.worst = out.worst.max(behind);
        }
    }
    out
}

/// The sample points of [`check`]: the middles of square cells `step`
/// wide from `lo`, row by row.
struct Samples {
    lo: P2,
    step: f64,
    nx: usize,
    ny: usize,
}

impl Samples {
    fn new(lo: P2, hi: P2, step: f64) -> Self {
        let count = |k: usize| ((hi[k] - lo[k]) / step).floor() as usize + 1;
        Self {
            lo,
            step,
            nx: count(0),
            ny: count(1),
        }
    }

    /// The sample point of number `s`.
    fn point(&self, s: usize) -> P2 {
        let (i, j) = (s % self.nx, s / self.nx);
        [
            self.lo[0] + (i as f64 + 0.5) * self.step,
            self.lo[1] + (j as f64 + 0.5) * self.step,
        ]
    }

    /// The first and last sample along axis `k` from `a` to `b`; None for
    /// none.
    fn range(&self, a: f64, b: f64, k: usize) -> Option<(usize, usize)> {
        let n = if k == 0 { self.nx } else { self.ny };
        let first = ((a - self.lo[k]) / self.step - 0.5).ceil().max(0.0);
        let last = ((b - self.lo[k]) / self.step - 0.5).floor();
        if last < 0.0 || first > last || !first.is_finite() || !last.is_finite() {
            return None;
        }
        Some((first as usize, (last as usize).min(n - 1)))
    }

    /// `each` of the sample points inside a polygon by `margin`.
    fn each_inside(&self, poly: &[P2], margin: f64, mut each: impl FnMut(usize, P2)) {
        let (a, b) = bounds(poly);
        let (Some((i0, i1)), Some((j0, j1))) =
            (self.range(a[0], b[0], 0), self.range(a[1], b[1], 1))
        else {
            return;
        };
        for j in j0..=j1 {
            for i in i0..=i1 {
                let s = j * self.nx + i;
                let p = self.point(s);
                if inside(poly, p, margin) {
                    each(s, p);
                }
            }
        }
    }
}
