// SPDX-License-Identifier: MIT
//! Repair of a mesh (mitcad#1871), in this order:
//!
//! 1. Vertices within the tolerance of a vertex kept before them are that
//!    vertex (the nearest; the first stays where it is). Where that would
//!    leave an edge on other than two triangles in a mesh whose every edge
//!    is on two as it is (walls thinner than the tolerance pressed
//!    together), the mesh keeps its topology instead, as Convert Mesh's
//!    Faceted solid welds it (mitcad#6190): only edges no longer than the
//!    tolerance collapse, so that the weld tears no hole into a closed mesh
//!    and pinches no piece off it.
//! 2. Triangles that welding left with two corners the same are taken out
//!    (degenerate), and of triangles on the same three vertices all but the
//!    first (duplicates).
//! 3. Manifold: at an edge of more than two triangles the two largest stay
//!    and the others are taken out; a vertex where separate fans of
//!    triangles touch (two cones tip to tip) becomes one vertex per fan.
//! 4. Orientation: the triangles are turned to agree with their neighbours
//!    across every edge, a closed shell outwards (a positive volume), an
//!    open surface the way most of its area already faced. A piece that
//!    cannot be oriented (a one-sided surface, mitcad#4291) is oriented
//!    from its largest triangle outwards, and across each edge where it
//!    then turns over onto its other side the smaller of the two triangles
//!    is taken out; the rest agrees across every edge and is oriented
//!    again, and the holes the cut left are filled in step 5 (then every
//!    closed shell is turned outwards once more).
//! 5. Holes (loops of edges of one triangle) up to `max_hole` across (the
//!    diagonal of the loop's box) are filled with triangles: ears clipped
//!    in the loop's plane, or a fan to its centre where no ear is free. A
//!    loop that passes a vertex twice is filled as the loops it makes
//!    there. No fill triangle lies on an edge the mesh already has, also
//!    not between vertices at the same points as that edge's (the copies
//!    step 3 made of a vertex where surfaces touched, which a later weld
//!    joins again, mitcad#4291): such an ear is not clipped.
//!
//!    The repaired mesh welded again at the tolerance (as Convert Mesh's
//!    Faceted solid welds it) keeps every edge on at most two triangles
//!    (mitcad#5980): the holes are found and filled with step 3's copies
//!    joined again, as such a weld joins them, so that a hole passing a
//!    point where surfaces touch is filled as the loops it makes there and
//!    no fan runs through two copies of one point; the vertices where
//!    separate fans still touch are then separated again. A fan's centre
//!    within the tolerance of a vertex (a hole about the tolerance across)
//!    would be welded into that vertex, so no such centre is made: the fan
//!    is one from a corner of the loop whose new edges are all free, and
//!    without one the hole is left open and counted. A triangle standing
//!    alone (none of its edges on another triangle) is removed before the
//!    fill: its rim filled would be the same triangle the other way round,
//!    two triangles on three points, which such a weld leaves as the one
//!    triangle with its three edges open.
//! 6. Closed pieces that are flat and enclose no volume are removed and
//!    counted (mitcad#6190): two layers of triangles, as the weld makes of
//!    a thin wall in a mesh that is open elsewhere, or the fill of a flat
//!    open piece in its own plane. No solid can have them. A mesh of
//!    nothing else is left as it is.
//!
//! What it did is counted in a [`RepairReport`], which says it in words,
//! with the edges of one triangle it left open (the rims of holes larger
//! than the size to fill, the widest of them, and edges on no closed loop).

use std::collections::{HashMap, HashSet};

use mitcad_vec3::{add, cross, dot, scale, sub};

use super::collapse::collapse_short_edges;
use super::flat_pieces::flat_pieces;
use super::{Point, TriangleMesh, area, corners, edge_key, edge_triangles, size, submesh};

/// The longest loop a hole fill takes (edges).
pub const MAX_HOLE_EDGES: usize = 4096;

/// What [`repair`] does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RepairOptions {
    /// Vertices closer than this are welded (mm).
    pub tolerance: f64,
    /// Holes up to this across are filled (mm); None fills none.
    pub max_hole: Option<f64>,
}

/// What [`repair`] did, counted.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RepairReport {
    pub welded: usize,
    pub degenerate: usize,
    pub duplicate: usize,
    /// Triangles taken out at edges of more than two triangles.
    pub non_manifold: usize,
    /// Vertices made one per fan where separate fans touched.
    pub split: usize,
    /// Triangles turned over.
    pub flipped: usize,
    /// Pieces left as they were because they could not be oriented
    /// (one-sided surfaces), after the cut of `one_sided`.
    pub unorientable: usize,
    /// Triangles taken out where a piece turned over onto its other side
    /// (mitcad#4291).
    pub one_sided: usize,
    /// Triangles taken out before the fill because none of their edges is
    /// on another triangle (mitcad#5980).
    pub lone: usize,
    /// Flat closed pieces without volume taken out (mitcad#6190).
    pub flat: usize,
    pub holes_filled: usize,
    /// Holes larger than the size left open.
    pub holes_left: usize,
    /// The widest of the holes larger than the size (the diagonal of the
    /// box of its rim, mm; 0 without one): a size to fill at least this
    /// fills them all (mitcad#5980).
    pub widest_left: f64,
    /// Holes of more than [`MAX_HOLE_EDGES`] edges left open.
    pub holes_too_long: usize,
    /// Holes about the tolerance across left open: a fan's centre would
    /// lie within the tolerance of a vertex, and no fan from a corner of
    /// the hole is free (mitcad#5980).
    pub holes_too_small: usize,
    /// Edges of one triangle on no closed loop (where open edges do not
    /// join up into a hole's rim), left open.
    pub unclosed_edges: usize,
    /// Edges of one triangle in the repaired mesh, its vertices at one
    /// point counted as one (as a later weld joins them): what Convert
    /// Mesh's Faceted solid finds open.
    pub open_edges: usize,
}

impl RepairReport {
    /// What was repaired, in words for the person who asked: a line for
    /// each kind of repair, each a whole message for one and for several,
    /// the count a plural template's (mitcad#3077: no count in words put in
    /// as a value). The pieces that could not be oriented are the feature's
    /// warning, not said here.
    pub fn describe(&self) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let mut said = |n: usize, one: &str, many: String| match n {
            0 => {}
            1 => lines.push(one.to_owned()),
            _ => lines.push(many),
        };
        let plural_count = self.welded;
        said(
            plural_count,
            "Welded 1 vertex to another",
            format!("Welded {plural_count} vertices to others"),
        );
        let plural_count = self.degenerate;
        said(
            plural_count,
            "Removed 1 triangle without area",
            format!("Removed {plural_count} triangles without area"),
        );
        let plural_count = self.duplicate;
        said(
            plural_count,
            "Removed 1 triangle lying on another",
            format!("Removed {plural_count} triangles lying on another"),
        );
        let plural_count = self.non_manifold;
        said(
            plural_count,
            "Removed 1 triangle at an edge shared by more than two",
            format!("Removed {plural_count} triangles at edges shared by more than two"),
        );
        let plural_count = self.split;
        said(
            plural_count,
            "Separated 1 vertex where surfaces touched",
            format!("Separated {plural_count} vertices where surfaces touched"),
        );
        let plural_count = self.one_sided;
        said(
            plural_count,
            "Removed 1 triangle where the surface turned over onto its other side",
            format!(
                "Removed {plural_count} triangles where the surface turned over onto its other \
                 side"
            ),
        );
        let plural_count = self.flipped;
        said(
            plural_count,
            "Turned 1 triangle to face the same way as its neighbors",
            format!("Turned {plural_count} triangles to face the same way as their neighbors"),
        );
        let plural_count = self.lone;
        said(
            plural_count,
            "Removed 1 triangle standing alone (none of its edges on another triangle)",
            format!(
                "Removed {plural_count} triangles standing alone (none of their edges on another \
                 triangle)"
            ),
        );
        let plural_count = self.holes_filled;
        said(
            plural_count,
            "Filled 1 hole in the mesh",
            format!("Filled {plural_count} holes in the mesh"),
        );
        let plural_count = self.flat;
        said(
            plural_count,
            "Removed 1 flat piece with nothing inside",
            format!("Removed {plural_count} flat pieces with nothing inside"),
        );
        let plural_count = self.holes_left;
        said(
            plural_count,
            "1 hole larger than the size to fill was left open",
            format!("{plural_count} holes larger than the size to fill were left open"),
        );
        // What would fill them (mitcad#5980): the widest, rounded up to a
        // micrometre so that a size of that fills it.
        if self.holes_left > 0 {
            let widest = micrometres_up(self.widest_left);
            lines.push(format!(
                "The widest hole left open is {widest} mm across: a Largest Hole of at least that \
                 fills it"
            ));
        }
        let mut said = |n: usize, one: &str, many: String| match n {
            0 => {}
            1 => lines.push(one.to_owned()),
            _ => lines.push(many),
        };
        let plural_count = self.holes_too_long;
        said(
            plural_count,
            "1 hole with more than 4096 edges was left open",
            format!("{plural_count} holes with more than 4096 edges were left open"),
        );
        let plural_count = self.holes_too_small;
        said(
            plural_count,
            "1 hole too small to fill at the weld tolerance was left open",
            format!("{plural_count} holes too small to fill at the weld tolerance were left open"),
        );
        let unclosed = self.unclosed_edges;
        if unclosed > 0 {
            lines.push(format!(
                "Edges of one triangle only that make no closed rim, left open: {unclosed}"
            ));
        }
        let open = self.open_edges;
        if open > 0 {
            lines.push(format!(
                "Edges of one triangle only left in the mesh: {open}"
            ));
        }
        if lines.is_empty() {
            lines.push("the mesh needed no repair".to_owned());
        }
        lines
    }
}

/// A length in mm rounded up to a micrometre, without trailing zeros:
/// `12.346`, `10`; never less than the length as a size read back.
fn micrometres_up(mm: f64) -> String {
    let mut up = (mm * 1000.0).ceil();
    if up / 1000.0 < mm {
        up += 1.0;
    }
    let text = format!("{:.3}", up / 1000.0);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The vertices of a mesh in cells of the tolerance, to find those within
/// it of a point as a weld at the tolerance would (mitcad#5980).
struct Near {
    tolerance: f64,
    cells: HashMap<[i64; 3], Vec<u32>>,
}

impl Near {
    fn cell(&self, p: Point) -> [i64; 3] {
        std::array::from_fn(|i| (p[i] / self.tolerance).floor() as i64)
    }

    fn add(&mut self, v: u32, p: Point) {
        let cell = self.cell(p);
        self.cells.entry(cell).or_default().push(v);
    }

    /// The vertices within the tolerance of `p`, the nearest first.
    fn within(&self, points: &[Point], p: Point) -> Vec<u32> {
        let c = self.cell(p);
        let limit = self.tolerance * self.tolerance;
        let mut found: Vec<(f64, u32)> = Vec::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(near) = self.cells.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) else {
                        continue;
                    };
                    for &k in near {
                        let d = sub(p, points[k as usize]);
                        let d2 = dot(d, d);
                        if d2 <= limit {
                            found.push((d2, k));
                        }
                    }
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        found.into_iter().map(|(_, k)| k).collect()
    }
}

/// Each point's welded point and the welded points: a point within
/// `tolerance` of one kept before it (the nearest) is that one.
pub(crate) fn weld(points: &[Point], tolerance: f64) -> (Vec<Point>, Vec<u32>) {
    if tolerance <= 0.0 {
        return (points.to_vec(), (0..points.len() as u32).collect());
    }
    let cell =
        |p: Point| -> [i64; 3] { std::array::from_fn(|i| (p[i] / tolerance).floor() as i64) };
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let mut kept: Vec<Point> = Vec::new();
    let mut map = Vec::with_capacity(points.len());
    let limit = tolerance * tolerance;
    for p in points {
        let c = cell(*p);
        let mut best: Option<(f64, u32)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(near) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) else {
                        continue;
                    };
                    for &k in near {
                        let d = sub(*p, kept[k as usize]);
                        let d2 = dot(d, d);
                        if d2 <= limit && best.is_none_or(|(b, _)| d2 < b) {
                            best = Some((d2, k));
                        }
                    }
                }
            }
        }
        let index = match best {
            Some((_, k)) => k,
            None => {
                let k = kept.len() as u32;
                kept.push(*p);
                grid.entry(c).or_default().push(k);
                k
            }
        };
        map.push(index);
    }
    (kept, map)
}

/// The loops of open edges (edges of one triangle), each in the direction
/// a fill runs: against the triangle's edge, so that triangles made in the
/// loop's order face as their neighbours do. Sorted by their first vertex.
pub(crate) fn boundary_loops(triangles: &[[u32; 3]]) -> Vec<Vec<u32>> {
    let edges = edge_triangles(triangles);
    // Fill edges b -> a of each open edge a -> b of its triangle.
    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut open: Vec<(u32, u32)> = Vec::new();
    for tri in triangles {
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            if edges.get(&edge_key(a, b)).is_some_and(|t| t.len() == 1) {
                next.entry(b).or_default().push(a);
                open.push((b, a));
            }
        }
    }
    open.sort_unstable();
    for targets in next.values_mut() {
        targets.sort_unstable();
    }
    let mut used: HashSet<(u32, u32)> = HashSet::new();
    let mut loops = Vec::new();
    for &(start, second) in &open {
        if used.contains(&(start, second)) {
            continue;
        }
        let mut lp = vec![start];
        used.insert((start, second));
        let mut at = second;
        let mut closed = false;
        for _ in 0..open.len() {
            if at == start {
                closed = true;
                break;
            }
            lp.push(at);
            let Some(to) = next
                .get(&at)
                .and_then(|t| t.iter().copied().find(|&to| !used.contains(&(at, to))))
            else {
                break;
            };
            used.insert((at, to));
            at = to;
        }
        if closed && lp.len() >= 3 {
            loops.push(lp);
        }
    }
    loops
}

/// The edges a fill may not make again (mitcad#4291): the mesh's and those
/// fills made, each by the points at its ends, so that vertices at the
/// same point (the copies [`split_fans`] makes, which a later weld joins
/// again) count as one.
pub(crate) struct FillEdges {
    /// Each vertex's first vertex at the same point.
    point: Vec<u32>,
    taken: HashSet<(u32, u32)>,
    /// With a tolerance above 0, the mesh's vertices and the fans' centres
    /// made, so that no centre is made within the tolerance of a vertex
    /// (which a weld at the tolerance would join to it, mitcad#5980).
    near: Option<Near>,
}

impl FillEdges {
    /// The edges of `mesh`; with `tolerance` above 0 no fan's centre is
    /// made within it of a vertex of the mesh or of another centre.
    pub(crate) fn new(mesh: &TriangleMesh, tolerance: f64) -> Self {
        let point = same_points(&mesh.vertices);
        let near = (tolerance > 0.0).then(|| {
            let mut near = Near {
                tolerance,
                cells: HashMap::new(),
            };
            let used: HashSet<u32> = mesh.triangles.iter().flatten().copied().collect();
            let mut used: Vec<u32> = used.into_iter().collect();
            used.sort_unstable();
            for v in used {
                near.add(v, mesh.vertices[v as usize]);
            }
            near
        });
        let mut edges = Self {
            point,
            taken: HashSet::new(),
            near,
        };
        edges.add(&mesh.triangles);
        edges
    }

    /// The vertex standing for `v`'s point (a vertex added after
    /// [`FillEdges::new`], a fan's centre, stands for itself).
    fn point(&self, v: u32) -> u32 {
        self.point.get(v as usize).copied().unwrap_or(v)
    }

    fn key(&self, a: u32, b: u32) -> (u32, u32) {
        edge_key(self.point(a), self.point(b))
    }

    fn add(&mut self, triangles: &[[u32; 3]]) {
        for tri in triangles {
            for k in 0..3 {
                let key = self.key(tri[k], tri[(k + 1) % 3]);
                self.taken.insert(key);
            }
        }
    }

    /// Whether a fill may join `a` and `c` by a new edge.
    fn free(&self, a: u32, c: u32) -> bool {
        self.point(a) != self.point(c) && !self.taken.contains(&self.key(a, c))
    }
}

/// Each vertex's first vertex at the same point (-0.0 and 0.0 one point).
fn same_points(points: &[Point]) -> Vec<u32> {
    let mut first: HashMap<[u64; 3], u32> = HashMap::with_capacity(points.len());
    points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            *first
                .entry(p.map(|c| (c + 0.0).to_bits()))
                .or_insert(i as u32)
        })
        .collect()
}

/// The loop as loops that pass each vertex once: where it comes back to a
/// vertex, the part since it was there is a loop of its own (in the same
/// direction). A loop that does not is itself.
pub(crate) fn simple_loops(lp: &[u32]) -> Vec<Vec<u32>> {
    let mut loops = Vec::new();
    let mut stack: Vec<u32> = Vec::with_capacity(lp.len());
    let mut at: HashMap<u32, usize> = HashMap::new();
    for &v in lp {
        if let Some(&i) = at.get(&v) {
            let mut part = vec![v];
            part.extend(stack.drain(i + 1..));
            for w in &part[1..] {
                at.remove(w);
            }
            if part.len() >= 3 {
                loops.push(part);
            }
        } else {
            at.insert(v, stack.len());
            stack.push(v);
        }
    }
    if stack.len() >= 3 {
        loops.push(stack);
    }
    loops
}

/// Why [`fill_loop`] left a loop open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unfilled {
    /// Fewer than 3 or more than [`MAX_HOLE_EDGES`] edges.
    TooLong,
    /// No ear free, and the fan's centre would lie within the tolerance
    /// of a vertex with no fan from a corner free (mitcad#5980).
    TooSmall,
}

/// Triangles that close the loop (vertex indices into `points`, in the
/// loop's fill direction); `points` gains a centre vertex when no ear is
/// free. An ear whose new edge `edges` does not leave free, or with two
/// corners at one point, is not free. Where the centre would lie within
/// `edges`' tolerance of a vertex, the fan is one from a corner of what is
/// left of the loop whose new edges are free, the nearest to the centre
/// first; without one the loop is left open, as is a loop too long to fill.
pub(crate) fn fill_loop(
    points: &mut Vec<Point>,
    lp: &[u32],
    edges: &mut FillEdges,
) -> Result<Vec<[u32; 3]>, Unfilled> {
    let n = lp.len();
    if !(3..=MAX_HOLE_EDGES).contains(&n) {
        return Err(Unfilled::TooLong);
    }
    if n == 3 {
        return Ok(vec![[lp[0], lp[1], lp[2]]]);
    }
    // The loop's plane by Newell's method; its normal follows the loop.
    let mut normal = [0.0; 3];
    for i in 0..n {
        let a = points[lp[i] as usize];
        let b = points[lp[(i + 1) % n] as usize];
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let normal = mitcad_vec3::unit(normal).unwrap_or([0.0, 0.0, 1.0]);
    let u = super::perpendicular(normal);
    let v = cross(normal, u);
    let flat: Vec<[f64; 2]> = lp
        .iter()
        .map(|&k| {
            let p = points[k as usize];
            [dot(p, u), dot(p, v)]
        })
        .collect();
    let mut remaining: Vec<usize> = (0..n).collect();
    let mut triangles = Vec::with_capacity(n - 2);
    // The ears' new edges, given back when the loop is left open.
    let mut diagonals: Vec<(u32, u32)> = Vec::new();
    let cross2 = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    while remaining.len() > 3 {
        let m = remaining.len();
        let mut best: Option<(f64, usize)> = None;
        for i in 0..m {
            let (a, b, c) = (
                remaining[(i + m - 1) % m],
                remaining[i],
                remaining[(i + 1) % m],
            );
            let (pa, pb, pc) = (flat[a], flat[b], flat[c]);
            let turn = cross2(pa, pb, pc);
            if turn <= 1e-15 {
                continue;
            }
            // A new edge on one the mesh has makes an edge of more than two
            // triangles, now or when a weld joins vertices at one point.
            let (va, vb, vc) = (lp[a], lp[b], lp[c]);
            if !edges.free(va, vc)
                || edges.point(va) == edges.point(vb)
                || edges.point(vb) == edges.point(vc)
            {
                continue;
            }
            let inside = remaining.iter().any(|&k| {
                k != a
                    && k != b
                    && k != c
                    && cross2(pa, pb, flat[k]) >= 0.0
                    && cross2(pb, pc, flat[k]) >= 0.0
                    && cross2(pc, pa, flat[k]) >= 0.0
            });
            if inside {
                continue;
            }
            // The sharpest ear first: its angle's cosine, largest.
            let e1 = [pa[0] - pb[0], pa[1] - pb[1]];
            let e2 = [pc[0] - pb[0], pc[1] - pb[1]];
            let lengths = (e1[0].hypot(e1[1]) * e2[0].hypot(e2[1])).max(1e-300);
            let cosine = (e1[0] * e2[0] + e1[1] * e2[1]) / lengths;
            if best.is_none_or(|(c, _)| cosine > c) {
                best = Some((cosine, i));
            }
        }
        let Some((_, i)) = best else {
            // No free ear (the loop folds in its plane): a fan to its centre.
            let rest: Vec<u32> = remaining.iter().map(|&k| lp[k]).collect();
            return match fan(points, &rest, edges) {
                Some(fan) => {
                    triangles.extend(fan);
                    Ok(triangles)
                }
                None => {
                    for diagonal in &diagonals {
                        edges.taken.remove(diagonal);
                    }
                    Err(Unfilled::TooSmall)
                }
            };
        };
        let (a, b, c) = (
            remaining[(i + m - 1) % m],
            remaining[i],
            remaining[(i + 1) % m],
        );
        triangles.push([lp[a], lp[b], lp[c]]);
        let diagonal = edges.key(lp[a], lp[c]);
        edges.taken.insert(diagonal);
        diagonals.push(diagonal);
        remaining.remove(i);
    }
    triangles.push([lp[remaining[0]], lp[remaining[1]], lp[remaining[2]]]);
    Ok(triangles)
}

/// A fan of triangles from a new vertex at the loop's centre; where a weld
/// at `edges`' tolerance would join that centre to a vertex (mitcad#5980),
/// a fan from a corner of the loop whose new edges are free instead, the
/// corners nearest to the centre tried first; None without one.
fn fan(points: &mut Vec<Point>, lp: &[u32], edges: &mut FillEdges) -> Option<Vec<[u32; 3]>> {
    let mut centre = [0.0; 3];
    for &k in lp {
        centre = add(centre, points[k as usize]);
    }
    let centre = scale(centre, 1.0 / lp.len() as f64);
    if let Some(near) = &edges.near
        && !near.within(points, centre).is_empty()
    {
        let mut corners: Vec<(f64, usize)> = lp
            .iter()
            .enumerate()
            .map(|(at, &v)| {
                let d = sub(points[v as usize], centre);
                (dot(d, d), at)
            })
            .collect();
        corners.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        return corners
            .into_iter()
            .find_map(|(_, at)| corner_fan(lp, at, edges));
    }
    let c = points.len() as u32;
    points.push(centre);
    if let Some(near) = &mut edges.near {
        near.add(c, centre);
    }
    Some(
        (0..lp.len())
            .map(|i| [lp[i], lp[(i + 1) % lp.len()], c])
            .collect(),
    )
}

/// The fan of triangles from the loop's corner `at` to each of its edges
/// that do not end there, in the loop's fill direction; None where a new
/// edge from the corner is not free or a triangle would have two corners
/// at one point.
fn corner_fan(lp: &[u32], at: usize, edges: &FillEdges) -> Option<Vec<[u32; 3]>> {
    let n = lp.len();
    let apex = lp[at];
    let next = lp[(at + 1) % n];
    let previous = lp[(at + n - 1) % n];
    if edges.point(next) == edges.point(apex) || edges.point(previous) == edges.point(apex) {
        return None;
    }
    // Every corner but the apex and its two neighbours gets a new edge.
    if !(2..n - 1).all(|j| edges.free(apex, lp[(at + j) % n])) {
        return None;
    }
    Some(
        (1..n - 1)
            .map(|j| [lp[(at + j) % n], lp[(at + j + 1) % n], apex])
            .collect(),
    )
}

/// The diagonal of the box of the loop's points: how large a hole is.
pub(crate) fn loop_size(points: &[Point], lp: &[u32]) -> f64 {
    let pts: Vec<Point> = lp.iter().map(|&k| points[k as usize]).collect();
    size(&pts)
}

/// Which holes a fill takes besides their size (a loop's vertices).
pub(crate) type HoleFilter<'a> = &'a dyn Fn(&[u32]) -> bool;

/// What [`fill_holes`] did: the holes filled and those left open, by why.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct HoleFill {
    pub filled: usize,
    /// Holes larger than the size to fill.
    pub too_large: usize,
    /// The widest of them (the diagonal of the box of its rim, mm).
    pub widest: f64,
    /// Holes of more than [`MAX_HOLE_EDGES`] edges.
    pub too_long: usize,
    /// Holes too small to fill at the tolerance ([`Unfilled::TooSmall`]).
    pub too_small: usize,
    /// Edges of one triangle on no closed loop (not filled).
    pub unclosed: usize,
}

/// Fills the holes of the mesh up to `max_hole` across (those `only` takes,
/// all when None), no fan's centre within `tolerance` of a vertex (none
/// checked at 0); what it filled and left.
pub(crate) fn fill_holes(
    mesh: &mut TriangleMesh,
    max_hole: f64,
    tolerance: f64,
    only: Option<HoleFilter<'_>>,
) -> HoleFill {
    let open = edge_triangles(&mesh.triangles)
        .values()
        .filter(|t| t.len() == 1)
        .count();
    let loops = boundary_loops(&mesh.triangles);
    let on_loops: usize = loops.iter().map(Vec::len).sum();
    let mut fill = HoleFill {
        unclosed: open.saturating_sub(on_loops),
        ..HoleFill::default()
    };
    let mut edges = FillEdges::new(mesh, tolerance);
    for whole in loops {
        if only.is_some_and(|only| !only(&whole)) {
            continue;
        }
        for lp in simple_loops(&whole) {
            let size = loop_size(&mesh.vertices, &lp);
            if size > max_hole {
                fill.too_large += 1;
                fill.widest = fill.widest.max(size);
                continue;
            }
            match fill_loop(&mut mesh.vertices, &lp, &mut edges) {
                Ok(mut triangles) => {
                    edges.add(&triangles);
                    mesh.triangles.append(&mut triangles);
                    fill.filled += 1;
                }
                Err(Unfilled::TooLong) => fill.too_long += 1,
                Err(Unfilled::TooSmall) => fill.too_small += 1,
            }
        }
    }
    fill
}

/// A mesh's triangles on welded vertices, those with two corners the same
/// and all but the first on the same three vertices left out.
struct Distinct {
    triangles: Vec<[u32; 3]>,
    /// Each triangle's number in the mesh.
    source: Vec<usize>,
    /// Triangles left out with two corners the same.
    degenerate: usize,
    /// Triangles left out on the same three vertices as one before them.
    duplicate: usize,
}

impl Distinct {
    /// The triangles of `mesh` on the vertices `map` gives each of its own.
    fn of(mesh: &TriangleMesh, map: &[u32]) -> Self {
        let mut distinct = Self {
            triangles: Vec::with_capacity(mesh.triangles.len()),
            source: Vec::with_capacity(mesh.triangles.len()),
            degenerate: 0,
            duplicate: 0,
        };
        let mut seen: HashSet<[u32; 3]> = HashSet::new();
        for (t, tri) in mesh.triangles.iter().enumerate() {
            let w = tri.map(|v| map[v as usize]);
            if w[0] == w[1] || w[1] == w[2] || w[0] == w[2] {
                distinct.degenerate += 1;
                continue;
            }
            let mut key = w;
            key.sort_unstable();
            if !seen.insert(key) {
                distinct.duplicate += 1;
                continue;
            }
            distinct.triangles.push(w);
            distinct.source.push(t);
        }
        distinct
    }
}

/// Whether every edge is on exactly two of at least four triangles.
fn is_closed(triangles: &[[u32; 3]]) -> bool {
    triangles.len() >= 4 && edge_triangles(triangles).values().all(|t| t.len() == 2)
}

/// The mesh repaired (see the module docs), with what was done.
pub fn repair(
    mesh: &TriangleMesh,
    options: &RepairOptions,
) -> Result<(TriangleMesh, RepairReport), String> {
    if mesh.triangles.is_empty() {
        return Err("the mesh has no triangles".to_owned());
    }
    let mut report = RepairReport::default();
    // 1. Weld; 2. degenerate and duplicate triangles out.
    let (mut points, mut map) = weld(&mesh.vertices, options.tolerance);
    let mut distinct = Distinct::of(mesh, &map);
    if options.tolerance > 0.0 && !is_closed(&distinct.triangles) {
        // The weld leaves the mesh open or not manifold: one closed as it
        // is keeps its topology, only its short edges collapse
        // (mitcad#6190). Any other keeps the weld, and is mended below.
        let same = same_points(&mesh.vertices);
        let exact = Distinct::of(mesh, &same);
        if is_closed(&exact.triangles) {
            let kept = collapse_short_edges(&mesh.vertices, &exact.triangles, options.tolerance);
            points = kept.points;
            map = same.iter().map(|&v| kept.vertex[v as usize]).collect();
            distinct = Distinct {
                triangles: kept.triangles,
                source: kept.source.iter().map(|&t| exact.source[t]).collect(),
                degenerate: exact.degenerate + 2 * kept.collapsed,
                duplicate: exact.duplicate,
            };
        }
    }
    let used: HashSet<u32> = mesh.triangles.iter().flatten().copied().collect();
    let welded_used: HashSet<u32> = used.iter().map(|&v| map[v as usize]).collect();
    report.welded = used.len() - welded_used.len();
    report.degenerate = distinct.degenerate;
    report.duplicate = distinct.duplicate;
    // `source` keeps each kept triangle's input number for the orientation
    // count.
    let Distinct {
        triangles,
        mut source,
        ..
    } = distinct;
    let mut out = TriangleMesh {
        vertices: points,
        triangles,
    };
    // 3. Edges of more than two triangles: the two largest stay.
    let areas: Vec<f64> = (0..out.triangles.len())
        .map(|t| area(&corners(&out, t)))
        .collect();
    let mut removed = vec![false; out.triangles.len()];
    let mut crowded: Vec<Vec<usize>> = edge_triangles(&out.triangles)
        .into_values()
        .filter(|t| t.len() > 2)
        .collect();
    crowded.sort_unstable();
    for mut on in crowded {
        on.retain(|&t| !removed[t]);
        on.sort_by(|&a, &b| areas[b].total_cmp(&areas[a]).then(a.cmp(&b)));
        for &t in on.iter().skip(2) {
            removed[t] = true;
            report.non_manifold += 1;
        }
    }
    if report.non_manifold > 0 {
        let keep: Vec<usize> = (0..out.triangles.len()).filter(|&t| !removed[t]).collect();
        out.triangles = keep.iter().map(|&t| out.triangles[t]).collect();
        source = keep.iter().map(|&t| source[t]).collect();
    }
    let mut copies = split_fans(&mut out);
    report.split = copies.len();
    // 4. Orientation; a piece that cannot be oriented loses the triangles
    // where it turns over onto its other side, and the rest is oriented
    // again.
    let (mut flips, mut unorientable, seam) = orient(&out);
    if !seam.is_empty() {
        report.one_sided = seam.len();
        let mut cut = vec![false; out.triangles.len()];
        for &t in &seam {
            cut[t] = true;
        }
        let keep: Vec<usize> = (0..out.triangles.len()).filter(|&t| !cut[t]).collect();
        out.triangles = keep.iter().map(|&t| out.triangles[t]).collect();
        source = keep.iter().map(|&t| source[t]).collect();
        (flips, unorientable, _) = orient(&out);
    }
    report.unorientable = unorientable;
    turn_over(&mut out, &flips);
    // 5. Holes, found and filled with the copies joined again, as a weld at
    // the tolerance joins them (mitcad#5980): a hole that passes a point
    // where surfaces touch is filled as the loops it makes there, and no
    // fan runs through two copies of one point. Where separate fans still
    // touch after the fill, their vertex is separated again.
    if let Some(max_hole) = options.max_hole {
        join_copies(&mut out, &copies);
        // A triangle standing alone is no hole's rim: filled, its rim would
        // be the triangle again the other way round, which a weld leaves as
        // the one triangle, its edges open (mitcad#5980). It is removed.
        let alone = standing_alone(&out.triangles);
        report.lone = alone.iter().filter(|&&a| a).count();
        if report.lone > 0 {
            let keep: Vec<usize> = (0..out.triangles.len()).filter(|&t| !alone[t]).collect();
            out.triangles = keep.iter().map(|&t| out.triangles[t]).collect();
            source = keep.iter().map(|&t| source[t]).collect();
        }
        let fill = fill_holes(&mut out, max_hole, options.tolerance, None);
        report.holes_filled = fill.filled;
        report.holes_left = fill.too_large;
        report.widest_left = fill.widest;
        report.holes_too_long = fill.too_long;
        report.holes_too_small = fill.too_small;
        report.unclosed_edges = fill.unclosed;
        copies = split_fans(&mut out);
        report.split = copies.len();
    }
    // The cut made a piece open, so it was oriented as an open one: closed
    // again by the fills, it is turned outwards.
    if report.one_sided > 0 {
        let (flips, left, _) = orient(&out);
        report.unorientable = report.unorientable.max(left);
        turn_over(&mut out, &flips);
    }
    // Turned from the input: the welded input triangle runs the other way
    // (the fills come after the input's triangles; a separated copy of a
    // vertex is that vertex).
    let original: HashMap<u32, u32> = copies.iter().copied().collect();
    // 6. Flat closed pieces without volume out (mitcad#6190).
    let (flat, pieces) = flat_pieces(&out, options.tolerance);
    report.flat = pieces;
    report.flipped = source
        .iter()
        .zip(&out.triangles)
        .zip(&flat)
        .filter(|((s, tri), flat)| {
            let input = mesh.triangles[**s].map(|v| map[v as usize]);
            let output = tri.map(|v| original.get(&v).copied().unwrap_or(v));
            !**flat && !same_turn(&input, &output)
        })
        .count();
    let out = submesh(&out, |t| !flat[t]);
    if out.triangles.is_empty() {
        return Err("no triangles are left after the repair".to_owned());
    }
    report.open_edges = open_edges_at_points(&out);
    Ok((out, report))
}

/// The triangles' copies of vertices (each `(copy, vertex)`) back to their
/// vertices; the copies stay in the list of vertices, unused.
fn join_copies(mesh: &mut TriangleMesh, copies: &[(u32, u32)]) {
    if copies.is_empty() {
        return;
    }
    let original: HashMap<u32, u32> = copies.iter().copied().collect();
    for tri in &mut mesh.triangles {
        for corner in tri.iter_mut() {
            if let Some(&v) = original.get(corner) {
                *corner = v;
            }
        }
    }
}

/// Whether each triangle stands alone: none of its edges is on another.
fn standing_alone(triangles: &[[u32; 3]]) -> Vec<bool> {
    let edges = edge_triangles(triangles);
    triangles
        .iter()
        .map(|tri| (0..3).all(|k| edges[&edge_key(tri[k], tri[(k + 1) % 3])].len() == 1))
        .collect()
}

/// Edges of one triangle, vertices at one point counted as one (as a weld
/// joins the copies of a vertex), triangles with two corners at one point
/// left out.
fn open_edges_at_points(mesh: &TriangleMesh) -> usize {
    let point = same_points(&mesh.vertices);
    let at_points: Vec<[u32; 3]> = mesh
        .triangles
        .iter()
        .map(|tri| tri.map(|v| point[v as usize]))
        .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
        .collect();
    edge_triangles(&at_points)
        .values()
        .filter(|t| t.len() == 1)
        .count()
}

/// The triangles `flips` marks turned over.
fn turn_over(mesh: &mut TriangleMesh, flips: &[bool]) {
    for (t, flip) in flips.iter().enumerate() {
        if *flip {
            mesh.triangles[t].swap(1, 2);
        }
    }
}

/// Whether two triangles on the same vertices run the same way round.
fn same_turn(a: &[u32; 3], b: &[u32; 3]) -> bool {
    (0..3).any(|k| b[k] == a[0] && b[(k + 1) % 3] == a[1] && b[(k + 2) % 3] == a[2])
}

/// A vertex where separate fans of triangles touch becomes one vertex per
/// fan (the first fan keeps it); the vertices added, each `(copy, vertex)`.
fn split_fans(mesh: &mut TriangleMesh) -> Vec<(u32, u32)> {
    let edges = edge_triangles(&mesh.triangles);
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); mesh.vertices.len()];
    for (t, tri) in mesh.triangles.iter().enumerate() {
        for &v in tri {
            around[v as usize].push(t);
        }
    }
    // The fans are found on the triangles as they are, then renamed.
    let mut renames: Vec<(usize, u32, u32)> = Vec::new();
    let mut points = mesh.vertices.clone();
    let mut added: Vec<(u32, u32)> = Vec::new();
    for (v, fan) in around.iter().enumerate() {
        if fan.len() < 2 {
            continue;
        }
        // Union of the triangles at v across the edges at v they share.
        let mut parent: Vec<usize> = (0..fan.len()).collect();
        for (i, &t) in fan.iter().enumerate() {
            for &w in &mesh.triangles[t] {
                if w as usize == v {
                    continue;
                }
                let Some(on) = edges.get(&edge_key(v as u32, w)) else {
                    continue;
                };
                if on.len() != 2 {
                    continue;
                }
                for &other in on {
                    if let Some(j) = fan.iter().position(|&f| f == other) {
                        let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                        if a != b {
                            parent[a.max(b)] = a.min(b);
                        }
                    }
                }
            }
        }
        let groups: Vec<usize> = (0..fan.len()).map(|i| root(&mut parent, i)).collect();
        let first = groups[0];
        let mut copies: HashMap<usize, u32> = HashMap::new();
        for (i, &t) in fan.iter().enumerate() {
            let g = groups[i];
            if g == first {
                continue;
            }
            let copy = *copies.entry(g).or_insert_with(|| {
                points.push(points[v]);
                let copy = (points.len() - 1) as u32;
                added.push((copy, v as u32));
                copy
            });
            renames.push((t, v as u32, copy));
        }
    }
    mesh.vertices = points;
    for (t, v, copy) in renames {
        for corner in &mut mesh.triangles[t] {
            if *corner == v {
                *corner = copy;
            }
        }
    }
    added
}

/// The root of `i` in a union-find forest, its path halved.
fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Which triangles to turn over so that each connected piece agrees with
/// itself across its edges of two triangles, a closed piece outwards and
/// an open one the way most of its area faces; how many pieces could not
/// be made to agree (they are left as they were); and their seam
/// (mitcad#4291): oriented from its largest triangle outwards, across each
/// edge where such a piece then disagrees with itself the smaller of its
/// two triangles (of equal ones the later), in their order. Without the
/// seam's triangles every such piece agrees with itself.
pub(crate) fn orient(mesh: &TriangleMesh) -> (Vec<bool>, usize, Vec<usize>) {
    let n = mesh.triangles.len();
    let edges = edge_triangles(&mesh.triangles);
    let areas: Vec<f64> = (0..n).map(|t| area(&corners(mesh, t))).collect();
    let mut flip = vec![false; n];
    let mut seen = vec![false; n];
    let mut unorientable = 0;
    let mut in_seam = vec![false; n];
    // Seeds: the largest triangles first.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| areas[b].total_cmp(&areas[a]).then(a.cmp(&b)));
    for seed in order {
        if seen[seed] {
            continue;
        }
        let mut piece = vec![seed];
        let mut queue = std::collections::VecDeque::from([seed]);
        seen[seed] = true;
        let mut consistent = true;
        let mut disagree: Vec<(usize, usize)> = Vec::new();
        let mut closed = true;
        while let Some(t) = queue.pop_front() {
            let tri = oriented(&mesh.triangles[t], flip[t]);
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                let on = &edges[&edge_key(a, b)];
                if on.len() != 2 {
                    closed = false;
                    continue;
                }
                let other = if on[0] == t { on[1] } else { on[0] };
                // Agreeing neighbours run the edge b -> a.
                let runs_back = |f: bool| {
                    let o = oriented(&mesh.triangles[other], f);
                    (0..3).any(|j| o[j] == b && o[(j + 1) % 3] == a)
                };
                if seen[other] {
                    if !runs_back(flip[other]) {
                        consistent = false;
                        disagree.push((t, other));
                    }
                } else {
                    flip[other] = !runs_back(false);
                    seen[other] = true;
                    piece.push(other);
                    queue.push_back(other);
                }
            }
        }
        if !consistent {
            unorientable += 1;
            for (t, other) in disagree {
                let smaller = match areas[t].total_cmp(&areas[other]) {
                    std::cmp::Ordering::Less => t,
                    std::cmp::Ordering::Greater => other,
                    std::cmp::Ordering::Equal => t.max(other),
                };
                // One of the two out is enough for the edge.
                if !in_seam[t] && !in_seam[other] {
                    in_seam[smaller] = true;
                }
            }
            for &t in &piece {
                flip[t] = false;
            }
            continue;
        }
        let turn_all = if closed {
            let volume: f64 = piece
                .iter()
                .map(|&t| {
                    let tri = oriented(&mesh.triangles[t], flip[t]);
                    let p = tri.map(|v| mesh.vertices[v as usize]);
                    dot(p[0], cross(p[1], p[2]))
                })
                .sum();
            volume < 0.0
        } else {
            let turned: f64 = piece.iter().filter(|&&t| flip[t]).map(|&t| areas[t]).sum();
            let total: f64 = piece.iter().map(|&t| areas[t]).sum();
            turned > 0.5 * total
        };
        if turn_all {
            for &t in &piece {
                flip[t] = !flip[t];
            }
        }
    }
    let seam = (0..n).filter(|&t| in_seam[t]).collect();
    (flip, unorientable, seam)
}

fn oriented(tri: &[u32; 3], flip: bool) -> [u32; 3] {
    if flip { [tri[0], tri[2], tri[1]] } else { *tri }
}
