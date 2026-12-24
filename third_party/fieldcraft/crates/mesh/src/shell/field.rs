//! An orientation (cross) field over a whole shell: at every vertex of a triangle mesh, four
//! tangent directions 90° apart (a 4-RoSy field), as smooth as the surface allows and following
//! the mesh's curves. The aligned quad meshers place their points along it (#1353, steps 4 and 5).
//!
//! **Method.** The extrinsic 4-RoSy smoothing of W. Jakob, M. Tarini, D. Panozzo and
//! O. Sorkine-Hornung, *Instant field-aligned meshes*, ACM TOG 34(6), 2015
//! (DOI [10.1145/2816795.2818078](https://doi.org/10.1145/2816795.2818078)),
//! implemented from the paper (its code belongs to a meshing application, which AGENTS.md
//! forbids adapting). A vertex `i` with unit normal `nᵢ` carries one unit tangent `oᵢ`; the cross
//! is `oᵢ` turned by 0°, 90°, 180° and 270° about `nᵢ`, where a turn by 90° is `nᵢ × oᵢ`. Two
//! neighbours are compared *extrinsically*, in 3D: of the representatives of the two crosses, the
//! pair that agrees best (the largest `|a · b|`), with no parallel transport. The energy
//! `Σ ‖aᵢⱼ − bᵢⱼ‖²` over the mesh edges is then zero across a sharp crease whose edge the cross
//! follows, and lower where one direction of the cross follows a principal curvature direction,
//! so the field aligns with features and curvature without detecting either (§3.2).
//!
//! **Solver.** Nonlinear Gauss–Seidel: a vertex's new direction is the weighted average of
//! its neighbours' best-matching representatives, accumulated one neighbour at a time (each
//! matched against the average so far), put back in the tangent plane and scaled to unit length.
//! It runs on a multiresolution hierarchy: each level pairs neighbouring vertices greedily
//! and collapses each pair into one vertex (a vertex left over joins a neighbour's pair, so each
//! level at most halves the last), about log₂|V| levels down to one vertex per connected piece
//! (a vertex with no neighbour left, such as a piece already collapsed to one vertex, leaves
//! the hierarchy and keeps its start direction);
//! the field is solved on the coarsest level, then carried to each finer level and smoothed
//! there.
//!
//! **What differs from the paper, and why.**
//! - *Curves are hard constraints.* At a vertex inside a curve of the mesh (a B-rep edge, a free
//!   edge, a junction), one direction of the cross is the curve's tangent, exactly; its normal is
//!   turned to lie square to the tangent. The paper's boundary constraints are soft.
//!   Corners (where curves meet or end) are free: two curves meeting at an angle that is not a
//!   multiple of 90° cannot both be followed there.
//! - *A deterministic start* in place of the paper's random one: on the coarsest level the
//!   constrained vertices' tangents spread breadth first, each vertex taking the direction of the
//!   neighbour that reached it, put in its own tangent plane.
//! - *Determinism.* The hierarchy pairs vertices in a sorted order with index tie-breaks; each
//!   level's vertices are coloured greedily in index order so no two neighbours share a colour,
//!   and each colour is updated as one phase through `fieldcraft-parallel`: the vertices of a
//!   phase read only other colours, so the result does not depend on the thread count. The
//!   arithmetic is `+ − × ÷` and `√` (cross products for the 90° turns, dot products, unit
//!   vectors), each correctly rounded by IEEE 754, with no maths-library function: the field is
//!   the same bit for bit on every platform (AGENTS.md, Determinism). This CPU field is the
//!   reference and the default.
//! - *Ready for a GPU device.* Each level is flat arrays (normals, fixed directions, and the
//!   weighted neighbour rows in one compressed array), and a sweep is its colour phases in order,
//!   each phase a pure function of the directions of other colours (`Level::update`). So a phase
//!   maps one to one onto a compute dispatch, as `project::device` already does for projection
//!   smoothing (`fieldcraft-mesh-gpu`). A device would be opt-in (a `backend: "gpu"` beside the
//!   CPU default), in single precision, deterministic per device, and checked against this field
//!   within a stated tolerance. The mesh built on its field would still be certified on the CPU
//!   (#1353's plan).
//! - *Bounded.* Each level sweeps at most [`FieldOptions::max_sweeps`] times and stops sooner when
//!   the directions turn by less than [`FieldOptions::tolerance`] in a sweep (root mean square,
//!   so the few vertices by a singularity, which drift slowly over a nearly flat energy, do not
//!   hold up the rest); the report counts the levels that reached the cap. The hierarchy has at
//!   most [`MAX_LEVELS`] levels.
//!
//! **Singularities.** The index of a triangle (Ray, Vallet, Li and Lévy, *N-symmetry direction
//! field design*, ACM TOG 27(2), 2008, DOI [10.1145/1356682.1356683](https://doi.org/10.1145/1356682.1356683)),
//! measured on the surface's own normals (the cross carried there from a curve's turned normal,
//! which alone could fold the normals' spherical triangles and lose whole turns),
//! adds the cross's turns along the triangle's edges, each measured once per edge (the direction
//! at one end carried to the other by the smallest rotation between their normals, the discrete
//! Levi-Civita connection, and turned to the nearest representative there; at a 45° tie, the
//! counter-clockwise one), and the turn of that connection around the triangle (its angle defect,
//! whole turns included: the signed area of the spherical triangle of its normals): a whole
//! number of quarter turns. Two triangles sharing an edge then count it alike with opposite
//! signs, so over a closed surface the indices add up to its Euler characteristic χ, 4χ quarter
//! turns (Poincaré–Hopf). Over a surface whose boundary the field follows, the boundary's turns
//! at its corners count too (Gauss–Bonnet): a corner whose curves meet at an interior angle θ
//! takes (π − θ)/(π/2) quarter turns off the sum, so a smooth rim leaves 4χ (a disc: four) and a
//! square's four right-angled corners take all four (a square has no singularity). The field is
//! free at a corner, so this holds exactly where θ is a multiple of 90°; elsewhere the triangles
//! at the corner round the remainder to whole quarter turns. F. Knöppel, K. Crane, U. Pinkall and
//! P. Schröder, *Globally optimal direction fields*, ACM TOG 32(4), 2013
//! (DOI [10.1145/2461912.2462005](https://doi.org/10.1145/2461912.2462005)), state both.

use crate::vec3::{add, atan2, cross, dot, norm, scale, sub, unit};
use crate::{Error, Result};

use super::ShellMesh;

type P = [f64; 3];

/// Most levels of the hierarchy: pairing halves a level's vertices, so 64 levels reach one vertex
/// from more vertices than an index can count; a level that pairs nothing ends it sooner.
pub const MAX_LEVELS: usize = 64;
/// The default of [`FieldOptions::max_sweeps`]. Jakob et al. run six sweeps per level; a
/// hundred let a shell pinned by its curves settle to [`DEFAULT_TOLERANCE`] on most levels, and
/// where they do not, singularities are still drifting over an energy that has stopped falling
/// (the sphere cap of this module's tests: within 1% of a run ten times as long).
pub const DEFAULT_MAX_SWEEPS: usize = 100;
/// The default of [`FieldOptions::tolerance`]: directions that turn by less than 10⁻⁴ radian in a
/// sweep have settled. A point placed one element away along the field then moves by 10⁻⁴ of an
/// element, far below what a mesher resolves, while 1 − cos of that angle (5·10⁻⁹) is still far
/// above the round-off of a unit vector's dot product (about 10⁻¹⁶).
pub const DEFAULT_TOLERANCE: f64 = 1e-4; // radians
pub const DEFAULT_MAX_ELEMENTS: usize = super::DEFAULT_MAX_ELEMENTS;
/// Most sweeps per level [`FieldOptions::max_sweeps`] may ask for.
pub const MAX_SWEEPS: usize = 10_000;
/// Vertices updated per parallel task (a constant of the algorithm, so the result does not depend
/// on the thread count).
const GRAIN: usize = 1024;

/// How [`cross_field`] smooths.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldOptions {
    /// Most Gauss–Seidel sweeps on each level (0 keeps the start: the coarse level's field carried
    /// down, unsmoothed, and every level with a free vertex counts as stopped).
    pub max_sweeps: usize,
    /// A level has settled when its directions turn by less than this in a sweep (radians, root
    /// mean square).
    pub tolerance: f64,
    /// Most triangles, and most vertices.
    pub max_elements: usize,
}

impl Default for FieldOptions {
    fn default() -> Self {
        FieldOptions { max_sweeps: DEFAULT_MAX_SWEEPS, tolerance: DEFAULT_TOLERANCE, max_elements: DEFAULT_MAX_ELEMENTS }
    }
}

/// The mesh the field is made on.
#[derive(Debug, Clone, Copy)]
pub struct FieldInput<'a> {
    pub points: &'a [P],
    /// Counter-clockwise seen from the side the normals point to (singularity indices count turns
    /// that way).
    pub triangles: &'a [[u32; 3]],
    /// The mesh edges on curves, (vertex, vertex, curve): a vertex with two edges of one curve is
    /// inside it and the field follows the curve there; one with any other number, or with edges
    /// of different curves, is a corner, and the field is free there.
    pub curve_edges: &'a [(u32, u32, u32)],
    /// Vertices where curves end, ascending ([`corners`] of a shell mesh): corners too, so the
    /// field is free there even with two edges of one curve (the one corner of a loop, whose
    /// curve starts and ends there).
    pub corners: &'a [u32],
}

/// The curve edges of a shell mesh as [`FieldInput::curve_edges`] takes them: each mesh edge on
/// a curve once, ascending. It reads the triangles of a tri3 mesh only (`ShellMesh::triangles`);
/// a quad4 mesh's curves are not read until the field takes quadrilaterals.
pub fn curve_edges(mesh: &ShellMesh) -> Vec<(u32, u32, u32)> {
    let mut out: Vec<(u32, u32, u32)> = mesh
        .curve_edges
        .iter()
        .filter_map(|&(t, k, c)| {
            let tri = mesh.triangles.get(t as usize)?;
            let (a, b) = (*tri.get(usize::from(k).checked_sub(1)?)?, *tri.get(usize::from(k) % 3)?);
            Some((a.min(b), a.max(b), c))
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The corners of a shell mesh as [`FieldInput::corners`] takes them: the vertices on curve edges
/// where an open curve starts or ends (corners never move, so they keep the curve's end points
/// exactly), ascending. Like [`curve_edges`], it reads a tri3 mesh's triangles only.
pub fn corners(mesh: &ShellMesh) -> Vec<u32> {
    let mut out: Vec<u32> = curve_edges(mesh)
        .into_iter()
        .flat_map(|(a, b, c)| [(a, c), (b, c)])
        .filter(|&(v, c)| {
            let (Some(p), Some(curve)) = (mesh.points.get(v as usize), mesh.curves.get(c as usize)) else { return false };
            !curve.closed && (curve.points.first() == Some(p) || curve.points.last() == Some(p))
        })
        .map(|(v, _)| v)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// What [`cross_field`] did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FieldReport {
    /// Levels of the hierarchy, the mesh itself included.
    pub levels: usize,
    /// Gauss–Seidel sweeps, over all levels.
    pub sweeps: usize,
    /// Colours (parallel phases) of the mesh's own level.
    pub colours: usize,
    /// Vertices whose direction a curve fixes, and corners.
    pub constrained: usize,
    pub corners: usize,
    /// Levels whose sweeps reached [`FieldOptions::max_sweeps`] before settling (with no sweeps,
    /// every level with a free vertex): the field is valid, but smoother with more sweeps. A closed surface no curve pins (a whole sphere) may
    /// stop so: turning its whole field barely changes the energy, and the sweeps creep.
    pub stopped: usize,
    /// The directions' turn (radians, root mean square) in the last sweep on the mesh's own level.
    pub change: f64,
}

/// A cross field: per vertex, a unit normal and one unit tangent of the cross.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CrossField {
    /// The unit normal each cross turns about: the surface's, except at a vertex a curve
    /// constrains, where it is turned square to the curve.
    pub normals: Vec<P>,
    /// The surface's own unit normals (area-weighted), which [`CrossField::singularities`]
    /// measures on: a curve's turned normals alone could fold their spherical triangles and lose
    /// whole turns. A vertex without one here measures on [`CrossField::normals`].
    pub surface_normals: Vec<P>,
    /// One direction of each cross (unit, square to its normal); the others are it turned about
    /// the normal by 90°, 180° and 270°.
    pub directions: Vec<P>,
    /// Whether a curve fixes the vertex's direction (its tangent, exactly).
    pub constrained: Vec<bool>,
    pub report: FieldReport,
}

/// A triangle the field turns around.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Singularity {
    pub triangle: u32,
    /// Its index in quarter turns: 1 (index +¼, a valence-3 vertex of a quad mesh), −1 (−¼,
    /// valence 5), and further from 0 on coarse meshes where the field turns more.
    pub quarter_turns: i8,
}

/// `o` turned by 90° about `n`.
fn turn(o: P, n: P) -> P {
    cross(n, o)
}

/// `v` put in the plane square to the unit `n` (its length kept).
fn flat(v: P, n: P) -> P {
    sub(v, scale(n, dot(v, n)))
}

/// `v` put in the plane square to the unit `n`, at unit length (`None` when it has no direction
/// there).
fn tangent(v: P, n: P) -> Option<P> {
    unit(flat(v, n))
}

/// The representatives of two crosses that agree best (extrinsically, in 3D): a representative of
/// `(a, na)` and one of `(b, nb)` with a non-negative dot product (the first pair of the largest
/// `|a · b|` on ties).
fn compat(a: P, na: P, b: P, nb: P) -> (P, P) {
    let (a1, b1) = (turn(a, na), turn(b, nb));
    let (mut best, mut score) = ((a, b), f64::NEG_INFINITY);
    for (x, y) in [(a, b), (a, b1), (a1, b), (a1, b1)] {
        let d = dot(x, y).abs();
        if d > score {
            (best, score) = ((x, y), d);
        }
    }
    let (x, y) = best;
    (x, if dot(x, y) < 0.0 { scale(y, -1.0) } else { y })
}

/// The representative of the cross `(b, nb)` nearest `q`. At a tie (`q` 45° from two of them) it
/// is the one counter-clockwise of `q` about `nb`, so the answer depends on the cross and not on
/// which of its representatives `b` is.
fn nearest(q: P, b: P, nb: P) -> P {
    let b1 = turn(b, nb);
    let (d0, d1) = (dot(q, b), dot(q, b1));
    let toward = |v: P, d: f64| if d < 0.0 { scale(v, -1.0) } else { v };
    let (c0, c1) = (toward(b, d0), toward(b1, d1));
    match d0.abs().total_cmp(&d1.abs()) {
        std::cmp::Ordering::Greater => c0,
        std::cmp::Ordering::Less => c1,
        std::cmp::Ordering::Equal => {
            if dot(cross(q, c1), nb) > 0.0 && dot(cross(q, c0), nb) <= 0.0 {
                c1
            } else {
                c0
            }
        }
    }
}

/// `x` turned by the smallest rotation that takes the unit normal `from` to the unit normal `to`
/// (the discrete Levi-Civita transport between two tangent planes):
/// `x c + k × x + k (k · x)/(1 + c)` with `k = from × to` and `c = from · to`, Rodrigues' formula
/// with the angle's sine and cosine written as `|k|` and `c`. The division loses ε/(1 + c) of
/// relative precision, so normals nearer opposite than 1 + c = √ε take the same smallest rotation
/// about the unit axis `k/|k|` instead, `x c + (a × x) s + a (a · x)(1 − c)`, which divides by
/// nothing small: the transport stays the geometric one, so the holonomy around a thin part's
/// triangles keeps its turns. Only when `|k|` is below √ε (normals within 1.5·10⁻⁸ rad of
/// opposite) has the rotation no axis worth the name: then a half turn about [`any_tangent`] of
/// one normal, `p`, which takes `p` to `−p`, and the smallest rotation from there to the other
/// normal, now nearly the same. `p` is the normal first in coordinate order, whichever way the
/// transport runs, and `to × from` is exactly `−(from × to)`, so the transport back is the
/// inverse of the transport there (as the smallest rotation's is).
fn transport(x: P, from: P, to: P) -> P {
    let c = dot(from, to);
    if 1.0 + c > f64::EPSILON.sqrt() {
        return rotate(x, from, to);
    }
    let k = cross(from, to);
    let s = norm(k);
    if s > f64::EPSILON.sqrt() {
        // Cosine and sine put back on the unit circle, so the rotation is proper to rounding.
        let r = (c * c + s * s).sqrt();
        let (c, s, a) = (c / r, s / r, scale(k, 1.0 / s));
        return add(add(scale(x, c), scale(cross(a, x), s)), scale(a, dot(a, x) * (1.0 - c)));
    }
    let half = |x: P, a: P| sub(scale(a, 2.0 * dot(a, x)), x);
    let first = from.iter().zip(&to).map(|(a, b)| a.total_cmp(b)).find(|o| o.is_ne()) != Some(std::cmp::Ordering::Greater);
    if first { rotate(half(x, any_tangent(from)), scale(from, -1.0), to) } else { half(rotate(x, from, scale(to, -1.0)), any_tangent(to)) }
}

/// `x` turned by the smallest rotation that takes the unit normal `from` to the unit normal `to`,
/// for normals not nearly opposite (see [`transport`]).
fn rotate(x: P, from: P, to: P) -> P {
    let (c, k) = (dot(from, to), cross(from, to));
    add(add(scale(x, c), cross(k, x)), scale(k, dot(k, x) / (1.0 + c)))
}

/// The cross `(o, from)` carried to the tangent plane of `to` for a start (the coarsest level's,
/// or a coarse level's field carried down): the representative that keeps the most length there,
/// put in the plane at unit length. Unlike [`transport`], it is defined for any two normals, and a
/// start needs no more.
fn carry(o: P, from: P, to: P) -> P {
    let (p0, p1) = (flat(o, to), flat(turn(o, from), to));
    let v = if dot(p0, p0) >= dot(p1, p1) { p0 } else { p1 };
    unit(v).unwrap_or_else(|| any_tangent(to))
}

/// How far a direction moved, as 1 − cos of the turn (the cross's representatives considered).
fn moved(old: P, new: P, n: P) -> f64 {
    // Never below 0, though rounding can put a unit vector's dot product above 1.
    (1.0 - dot(old, new).abs().max(dot(turn(old, n), new).abs())).max(0.0)
}

/// A unit vector square to the unit `n`, from the coordinate axis least along it.
fn any_tangent(n: P) -> P {
    let k = (0..3).fold(0, |k, i| if n[i].abs() < n[k].abs() { i } else { k });
    let mut e = [0.0; 3];
    e[k] = 1.0;
    tangent(e, n).unwrap_or(X)
}

/// The fallbacks of lookups that cannot miss (every per-vertex list of a level has its length).
const X: P = [1.0, 0.0, 0.0];
const Z: P = [0.0, 0.0, 1.0];

/// A vertex's place on the next coarser level when it has none (see [`Level::coarsen`]).
const ISOLATED: u32 = u32::MAX;

/// The distinct edges of `tris`, (smaller vertex, larger vertex) ascending, without degenerate
/// ones.
fn mesh_edges(tris: &[[u32; 3]]) -> Vec<(u32, u32)> {
    super::edge_groups(&super::edge_list(tris)).into_iter().filter(|(a, b, _)| a != b).map(|(a, b, _)| (a, b)).collect()
}

/// Adjacency with weights, neighbours ascending.
type Graph = super::Rows<(u32, f64)>;

/// The graph of `n` vertices and the edges `(a, b, w)`, a < b, ascending: each row holds its
/// smaller neighbours (from edges (u, v), in order of u) before its larger ones (edges (v, w)).
fn graph(n: usize, edges: &[(u32, u32, f64)]) -> Graph {
    Graph::build(n, || edges.iter().flat_map(|&(a, b, w)| [(a, (b, w)), (b, (a, w))]))
}

/// The edges (a, b, w), a < b, ascending, of a graph of `n` vertices.
fn graph_edges(g: &Graph, n: usize) -> Vec<(u32, u32, f64)> {
    (0..n as u32).flat_map(|a| g.of(a).iter().filter(move |(b, _)| *b > a).map(move |&(b, w)| (a, b, w))).collect()
}

/// One level of the hierarchy.
struct Level {
    normals: Vec<P>,
    areas: Vec<f64>,
    graph: Graph,
    /// The direction a curve fixes, square to the normal.
    fixed: Vec<Option<P>>,
}

impl Level {
    fn len(&self) -> usize {
        self.normals.len()
    }

    fn normal(&self, v: u32) -> P {
        self.normals.get(v as usize).copied().unwrap_or(Z)
    }

    fn area(&self, v: u32) -> f64 {
        self.areas.get(v as usize).copied().unwrap_or(0.0)
    }

    /// How well `a` and `b` suit merging: normals that agree and areas alike score highest (so
    /// coarse vertices stay about one size and do not straddle creases).
    fn score(&self, a: u32, b: u32) -> f64 {
        let (x, y) = (self.area(a), self.area(b));
        let alike = if x.max(y) > 0.0 { x.min(y) / x.max(y) } else { 1.0 };
        dot(self.normal(a), self.normal(b)) * alike
    }

    /// The next coarser level and each vertex's vertex on it: neighbours paired greedily, the
    /// best-scored pairs first, ties by index, and each vertex left over joined to its
    /// best-scored neighbour's pair; `None` when no vertex has a neighbour left. A vertex with no
    /// neighbour (on no edge, or a piece already collapsed to one vertex) has nothing to smooth
    /// against: it maps to [`ISOLATED`] and leaves the hierarchy, so a mesh of many such vertices
    /// does not carry them through every level.
    fn coarsen(&self) -> Option<(Level, Vec<u32>)> {
        let n = self.len();
        let edges = graph_edges(&self.graph, n);
        let mut scored: Vec<(f64, u32, u32)> = edges.iter().map(|&(a, b, _)| (self.score(a, b), a, b)).collect();
        scored.sort_unstable_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
        let mut mate: Vec<Option<u32>> = vec![None; n];
        for &(_, a, b) in &scored {
            if mate.get(a as usize) == Some(&None) && mate.get(b as usize) == Some(&None) {
                mate[a as usize] = Some(b);
                mate[b as usize] = Some(a);
            }
        }
        if mate.iter().all(Option::is_none) {
            return None;
        }
        // A vertex left over has only paired neighbours (the pairing is maximal): it joins its
        // best neighbour's pair, so every vertex with a neighbour merges and each level has at
        // most half the vertices of the last.
        let mut root: Vec<u32> = mate.iter().enumerate().map(|(v, m)| m.map_or(v as u32, |m| m.min(v as u32))).collect();
        for v in 0..n as u32 {
            if mate.get(v as usize).copied().flatten().is_some() {
                continue;
            }
            let best = self.graph.of(v).iter().fold(None, |best: Option<(u32, f64)>, &(u, _)| {
                let s = self.score(v, u);
                if best.is_some_and(|(_, b)| b >= s) { best } else { Some((u, s)) }
            });
            if let Some(r) = best.and_then(|(u, _)| root.get(u as usize).copied()) {
                root[v as usize] = r;
            }
        }
        // Coarse vertices numbered in the order of their first member, members ascending.
        let mut id = vec![u32::MAX; n];
        let mut up = Vec::with_capacity(n);
        let mut members: Vec<Vec<u32>> = Vec::new();
        for (v, &r) in root.iter().enumerate() {
            if self.graph.of(v as u32).is_empty() {
                up.push(ISOLATED);
                continue;
            }
            let slot = &mut id[r as usize];
            if *slot == u32::MAX {
                *slot = members.len() as u32;
                members.push(Vec::new());
            }
            up.push(*slot);
            if let Some(list) = members.get_mut(*slot as usize) {
                list.push(v as u32);
            }
        }
        let (mut normals, mut areas, mut fixed) = (Vec::new(), Vec::new(), Vec::new());
        for list in &members {
            let sum = |f: &dyn Fn(u32) -> P| list.iter().fold([0.0; 3], |s, &x| add(s, f(x)));
            let nc = unit(sum(&|x| scale(self.normal(x), self.area(x)))).or_else(|| unit(sum(&|x| self.normal(x)))).unwrap_or(Z);
            // A coarse constraint: the members' constraints averaged as crosses, in the coarse
            // tangent plane.
            let average = list.iter().filter_map(|&x| self.fixed.get(x as usize).copied().flatten().and_then(|t| tangent(t, nc))).fold(
                None,
                |s: Option<P>, t| {
                    Some(s.map_or(t, |s| {
                        let (a, b) = compat(s, nc, t, nc);
                        add(a, b)
                    }))
                },
            );
            normals.push(nc);
            areas.push(list.iter().map(|&x| self.area(x)).sum::<f64>());
            fixed.push(average.and_then(|s| tangent(s, nc)));
        }
        // Coarse edges: the fine edges between different coarse vertices, weights added in the
        // fine edges' order (a stable sort).
        let mut coarse: Vec<(u32, u32, f64)> = edges
            .iter()
            .filter_map(|&(a, b, w)| {
                let (x, y) = (*up.get(a as usize)?, *up.get(b as usize)?);
                (x != y).then_some((x.min(y), x.max(y), w))
            })
            .collect();
        coarse.sort_by_key(|x| (x.0, x.1));
        let mut merged: Vec<(u32, u32, f64)> = Vec::with_capacity(coarse.len());
        for (a, b, w) in coarse {
            match merged.last_mut() {
                Some(last) if last.0 == a && last.1 == b => last.2 += w,
                _ => merged.push((a, b, w)),
            }
        }
        let graph = graph(normals.len(), &merged);
        Some((Level { normals, areas, graph, fixed }, up))
    }

    /// The colour phases: vertices coloured greedily in index order (each the smallest colour no
    /// smaller neighbour has), the free vertices of each colour ascending.
    fn phases(&self) -> Vec<Vec<u32>> {
        let mut colour = vec![0usize; self.len()];
        let mut phases: Vec<Vec<u32>> = Vec::new();
        let mut taken: Vec<bool> = Vec::new();
        for v in 0..self.len() {
            let row = self.graph.of(v as u32);
            // One of the first degree + 1 colours is free.
            taken.clear();
            taken.resize(row.len() + 1, false);
            for &(u, _) in row.iter().filter(|(u, _)| (*u as usize) < v) {
                if let Some(t) = colour.get(u as usize).and_then(|&c| taken.get_mut(c)) {
                    *t = true;
                }
            }
            let c = taken.iter().position(|t| !t).unwrap_or(row.len());
            colour[v] = c;
            if phases.len() <= c {
                phases.resize(c + 1, Vec::new());
            }
            if self.fixed.get(v).is_some_and(Option::is_none) {
                phases[c].push(v as u32);
            }
        }
        phases
    }

    /// Vertex `v`'s new direction: its neighbours' representatives averaged, each matched against
    /// the average so far (the first against `v`'s own), in the tangent plane at unit length.
    fn update(&self, v: u32, dirs: &[P]) -> P {
        let n = self.normal(v);
        let (mut q, mut sum) = (dirs.get(v as usize).copied().unwrap_or(X), 0.0);
        for &(u, w) in self.graph.of(v) {
            let Some(&o) = dirs.get(u as usize) else { continue };
            let (a, b) = compat(q, n, o, self.normal(u));
            let next = add(scale(a, sum), scale(b, w));
            sum += w;
            q = tangent(next, n).unwrap_or(a);
        }
        q
    }

    /// Gauss–Seidel sweeps over `phases` until the mean of 1 − cos of the directions' turns in a
    /// sweep is at most `tolerance` or `max_sweeps` have run: (sweeps, settled, the last sweep's
    /// mean). Cancellable between sweeps ([`fieldcraft_model::progress::check`]).
    fn smooth(&self, phases: &[Vec<u32>], dirs: &mut [P], max_sweeps: usize, tolerance: f64) -> Result<(usize, bool, f64)> {
        let free: usize = phases.iter().map(Vec::len).sum();
        let mut scratch: Vec<(P, f64)> = vec![(X, 0.0); phases.iter().map(Vec::len).max().unwrap_or(0)];
        let mut last = 0.0;
        for sweep in 0..max_sweeps {
            fieldcraft_model::progress::check()?;
            let mut total = 0.0;
            for phase in phases {
                let Some(out) = scratch.get_mut(..phase.len()) else { continue };
                // Each phase reads only other colours, so its updates and turns are independent.
                let read: &[P] = dirs;
                fieldcraft_parallel::chunks_mut(out, GRAIN, |k, chunk| {
                    for (i, slot) in chunk.iter_mut().enumerate() {
                        let v = phase.get(k * GRAIN + i).copied().unwrap_or(0);
                        let d = self.update(v, read);
                        *slot = (d, moved(read.get(v as usize).copied().unwrap_or(X), d, self.normal(v)));
                    }
                });
                for (&v, &(d, turned)) in phase.iter().zip(out.iter()) {
                    total += turned;
                    if let Some(slot) = dirs.get_mut(v as usize) {
                        *slot = d;
                    }
                }
            }
            last = if free > 0 { total / free as f64 } else { 0.0 };
            if last <= tolerance {
                return Ok((sweep + 1, true, last));
            }
        }
        // No sweep at all leaves a level with free vertices unsmoothed: it has not settled.
        Ok((max_sweeps, free == 0, last))
    }

    /// The deterministic start on the coarsest level: fixed directions where curves fix them,
    /// spread breadth first (from the fixed vertices in index order, then from the first vertex of
    /// each piece no curve reaches), each vertex taking its first visitor's direction carried to
    /// its own tangent plane.
    fn start(&self) -> Vec<P> {
        let n = self.len();
        let mut dirs: Vec<P> = self.normals.iter().map(|&m| any_tangent(m)).collect();
        let mut seen = vec![false; n];
        let mut queue = std::collections::VecDeque::new();
        for (v, t) in self.fixed.iter().enumerate() {
            if let Some(t) = t {
                (dirs[v], seen[v]) = (*t, true);
                queue.push_back(v as u32);
            }
        }
        for root in 0..=n {
            while let Some(v) = queue.pop_front() {
                let from = dirs.get(v as usize).copied().unwrap_or(X);
                for &(u, _) in self.graph.of(v) {
                    if let Some(s) = seen.get_mut(u as usize)
                        && !*s
                    {
                        *s = true;
                        dirs[u as usize] = carry(from, self.normal(v), self.normal(u));
                        queue.push_back(u);
                    }
                }
            }
            if let Some(s) = seen.get_mut(root)
                && !*s
            {
                *s = true;
                queue.push_back(root as u32);
            }
        }
        dirs
    }
}

/// The cross field of `input` (see the module docs).
pub fn cross_field(input: &FieldInput, options: &FieldOptions) -> Result<CrossField> {
    if options.max_sweeps > MAX_SWEEPS {
        return Err(Error::Invalid(format!("at most {MAX_SWEEPS} sweeps per level, got {}", options.max_sweeps)));
    }
    if !(options.tolerance >= 0.0 && options.tolerance.is_finite()) {
        return Err(Error::Invalid("the field's tolerance must be an angle of at least 0".into()));
    }
    let n = input.points.len();
    if n > options.max_elements || input.triangles.len() > options.max_elements {
        return Err(Error::Limit(format!("{} vertices and {} triangles, more than the {} allowed", n, input.triangles.len(), options.max_elements)));
    }
    if input.curve_edges.len() > options.max_elements.saturating_mul(3) {
        return Err(Error::Limit(format!("{} curve edges, more than the mesh can have", input.curve_edges.len())));
    }
    if input.points.iter().flatten().any(|c| !c.is_finite() || c.abs() > fieldcraft_model::MAX_COORD) {
        return Err(Error::Invalid("a point is not a finite number within the model's limits".into()));
    }
    if input.triangles.iter().flatten().chain(input.curve_edges.iter().flat_map(|e| [&e.0, &e.1])).any(|&v| v as usize >= n) {
        return Err(Error::Invalid("a triangle or curve edge refers to a vertex that does not exist".into()));
    }
    // Every index below is checked against `n`.
    let pt = |v: u32| input.points[v as usize];
    fieldcraft_model::progress::stage("cross field", None, "");

    // Normals (area-weighted: the sum of the triangles' cross products) and areas (a third of each
    // triangle's) per vertex; a vertex whose sum vanishes (sheets facing apart at a junction) takes
    // its first triangle with area's normal, and one in no triangle the z axis.
    let mut sums = vec![[0.0; 3]; n];
    let mut first: Vec<Option<P>> = vec![None; n];
    let mut areas = vec![0.0; n];
    for tri in input.triangles {
        let c = super::normal(pt(tri[0]), pt(tri[1]), pt(tri[2]));
        for &v in tri {
            let v = v as usize;
            sums[v] = add(sums[v], c);
            first[v] = first[v].or(unit(c));
            areas[v] += norm(c) / 6.0;
        }
    }
    let mut normals: Vec<P> = sums.iter().zip(&first).map(|(s, f)| unit(*s).or(*f).unwrap_or(Z)).collect();
    let surface_normals = normals.clone();

    // Constraints: a vertex with exactly two curve edges, both of one curve, and not a declared
    // corner, follows the curve (its tangent the chord between its two curve neighbours); others
    // on curves are corners.
    let mut ends: Vec<(u32, u32, u32)> = input.curve_edges.iter().filter(|e| e.0 != e.1).flat_map(|&(a, b, c)| [(a, b, c), (b, a, c)]).collect();
    ends.sort_unstable();
    ends.dedup();
    let mut fixed: Vec<Option<P>> = vec![None; n];
    let mut corners = 0;
    for group in ends.chunk_by(|x, y| x.0 == y.0) {
        let v = group[0].0 as usize;
        match group {
            [(_, p, c), (_, q, d)] if c == d && input.corners.binary_search(&(v as u32)).is_err() && unit(sub(pt(*q), pt(*p))).is_some() => {
                let t = unit(sub(pt(*q), pt(*p))).unwrap_or(X);
                // The normal turned square to the tangent; the tangent kept exactly. A normal along
                // the chord leaves only rounding once flattened (relative to its length, below the
                // √ε that [`transport`] trusts too), whose direction is noise: any tangent then.
                let f = flat(normals[v], t);
                normals[v] = if norm(f) > f64::EPSILON.sqrt() * norm(normals[v]) { unit(f) } else { None }.unwrap_or_else(|| any_tangent(t));
                fixed[v] = Some(t);
            }
            _ => corners += 1,
        }
    }

    // Unit weights on the mesh's edges.
    let edges: Vec<(u32, u32, f64)> = mesh_edges(input.triangles).into_iter().map(|(a, b)| (a, b, 1.0)).collect();
    let constrained: Vec<bool> = fixed.iter().map(Option::is_some).collect();
    // Each level with the map of its vertices to the next coarser level's (empty on the last).
    let mut levels = vec![(Level { normals, areas, graph: graph(n, &edges), fixed }, Vec::new())];
    while levels.len() < MAX_LEVELS {
        let Some((next, up)) = levels.last().and_then(|(l, _)| l.coarsen()) else { break };
        if let Some(last) = levels.last_mut() {
            last.1 = up;
        }
        levels.push((next, Vec::new()));
    }

    // The sweeps compare the mean of 1 − cos θ = 2 sin²(θ/2) with the tolerance's, taking
    // sin(θ/2) as θ/2 (no maths library: relative error θ²/24, 4·10⁻¹⁰ at the default); the mean
    // of θ²/2 is the root-mean-square turn squared over two.
    let tolerance = {
        let s = 0.5 * options.tolerance.min(std::f64::consts::PI);
        2.0 * s * s
    };
    let mut report = FieldReport { levels: levels.len(), constrained: constrained.iter().filter(|c| **c).count(), corners, ..FieldReport::default() };
    let mut dirs: Vec<P> = Vec::new();
    let mut coarse: Option<&Level> = None;
    for (k, (level, up)) in levels.iter().enumerate().rev() {
        dirs = match coarse {
            None => level.start(),
            // Carried down from the coarser level; fixed directions where curves fix them.
            Some(c) => (0..level.len() as u32)
                .map(|v| match level.fixed.get(v as usize).copied().flatten() {
                    Some(t) => t,
                    // A vertex that left the hierarchy keeps the start a lone vertex takes.
                    None if up.get(v as usize).is_none_or(|&u| u == ISOLATED) => any_tangent(level.normal(v)),
                    None => {
                        let u = up.get(v as usize).copied().unwrap_or(0);
                        carry(dirs.get(u as usize).copied().unwrap_or(X), c.normal(u), level.normal(v))
                    }
                })
                .collect(),
        };
        let phases = level.phases();
        let (sweeps, settled, change) = level.smooth(&phases, &mut dirs, options.max_sweeps, tolerance)?;
        report.sweeps += sweeps;
        if !settled {
            report.stopped += 1;
        }
        if k == 0 {
            // Back from the mean of 1 − cos θ to the root-mean-square turn the same way.
            report.change = 2.0 * (0.5 * change).sqrt();
            report.colours = phases.len();
        }
        coarse = Some(level);
    }
    let normals = levels.into_iter().next().map(|(l, _)| l.normals).unwrap_or_default();
    Ok(CrossField { normals, surface_normals, directions: dirs, constrained, report })
}

impl CrossField {
    fn at(&self, v: u32) -> (P, P) {
        (self.directions.get(v as usize).copied().unwrap_or(X), self.normals.get(v as usize).copied().unwrap_or(Z))
    }

    /// The cross at `v` as the singularity indices measure it: carried by [`transport`] from its
    /// own normal to the surface's. The two are never more than 90° apart (a constrained normal is
    /// the surface's turned square to the curve's tangent, or a tangent of it if the curve runs
    /// along the normal), so the transport is the smallest rotation, and the cross keeps its turn.
    fn on_surface(&self, v: u32) -> (P, P) {
        let (o, n) = self.at(v);
        match self.surface_normals.get(v as usize) {
            Some(&m) if m != n => (transport(o, n, m), m),
            _ => (o, n),
        }
    }

    /// The signed angle (radians) the cross turns along the edge from `u` to `v`: `u`'s direction
    /// carried to `v` by [`transport`], then turned to `v`'s representative nearest it (at most
    /// 45° either way). Resolved once per edge, from its smaller vertex, and negated the other way,
    /// so every triangle (and either traversal) sees one value per edge, ties included.
    fn edge_turn(&self, u: u32, v: u32) -> f64 {
        if u > v {
            return -self.edge_turn(v, u);
        }
        let ((o, n), (b, m)) = (self.on_surface(u), self.on_surface(v));
        let t = transport(o, n, m);
        let q = nearest(t, b, m);
        atan2(dot(cross(t, q), m), dot(t, q))
    }

    /// The quarter turns the cross makes around triangle `tri`, counter-clockwise positive: the
    /// turns along its three edges plus the turn of the transport itself around it (its holonomy,
    /// the triangle's angle defect, whole turns included: the area of the spherical triangle of
    /// its normals), whose sum is a whole number of quarter turns, rounded. Not
    /// reduced modulo four. Measured in one order of the corners (the smallest vertex first, the
    /// others ascending) and negated when `tri` runs the other way, so it is the same from
    /// whichever corner the triangle starts, even where the measure is a tie (a half turn of
    /// the transport around normals half a sphere apart).
    pub fn quarter_turns(&self, tri: [u32; 3]) -> i8 {
        let k = (0..3).fold(0, |k, i| if tri[i] < tri[k] { i } else { k });
        let [a, b, c] = [tri[k], tri[(k + 1) % 3], tri[(k + 2) % 3]];
        if b <= c { self.ordered_quarter_turns([a, b, c]) } else { -self.ordered_quarter_turns([a, c, b]) }
    }

    /// [`CrossField::quarter_turns`] in the order given.
    fn ordered_quarter_turns(&self, tri: [u32; 3]) -> i8 {
        let [a, b, c] = tri;
        let (o, n) = self.on_surface(a);
        let (nb, nc) = (self.on_surface(b).1, self.on_surface(c).1);
        let around = transport(transport(transport(o, n, nb), nb, nc), nc, n);
        // The transport's turn around the triangle is known only modulo a full turn; the
        // spherical triangle of the three normals has the whole of it as its signed area
        // (Van Oosterom and Strackee, *The solid angle of a plane triangle*, IEEE Trans. Biomed.
        // Eng. 30(2):125–126, 1983: tan(Ω/2) = a · (b × c) / (1 + a · b + b · c + c · a)), in
        // (−2π, 2π]. The transport's own angle is taken at the full turn nearest that area, so it
        // stays consistent with the edges' transports.
        let turned = atan2(dot(cross(o, around), n), dot(o, around));
        let area = 2.0 * atan2(dot(n, cross(nb, nc)), 1.0 + dot(n, nb) + dot(nb, nc) + dot(nc, n));
        let full = 2.0 * std::f64::consts::PI;
        let holonomy = turned + full * ((area - turned) / full).round();
        let total = self.edge_turn(a, b) + self.edge_turn(b, c) + self.edge_turn(c, a) + holonomy;
        (total / std::f64::consts::FRAC_PI_2).round().clamp(-8.0, 8.0) as i8
    }

    /// The triangles the field turns around, ascending.
    pub fn singularities(&self, triangles: &[[u32; 3]]) -> Vec<Singularity> {
        triangles
            .iter()
            .enumerate()
            .filter_map(|(t, &tri)| {
                let quarter_turns = self.quarter_turns(tri);
                (quarter_turns != 0).then_some(Singularity { triangle: t as u32, quarter_turns })
            })
            .collect()
    }

    /// The field's smoothness: the mean over the mesh's edges of 1 − cos of the angle between the
    /// best-matching representatives at the two ends (0 for a field that is the same across every
    /// edge).
    /// Triangles with a vertex the field does not have are left out.
    pub fn energy(&self, triangles: &[[u32; 3]]) -> f64 {
        let n = self.directions.len().min(self.normals.len());
        let known: Vec<[u32; 3]> = triangles.iter().copied().filter(|t| t.iter().all(|&v| (v as usize) < n)).collect();
        let edges = mesh_edges(&known);
        if edges.is_empty() {
            return 0.0;
        }
        let sum: f64 = edges
            .iter()
            .map(|&(a, b)| {
                let ((oa, na), (ob, nb)) = (self.at(a), self.at(b));
                let (x, y) = compat(oa, na, ob, nb);
                1.0 - dot(x, y)
            })
            .sum();
        sum / edges.len() as f64
    }

    /// The field drawn as line segments: per vertex, the cross's two lines through the vertex,
    /// each `length` long (a debug view for `ui.render` or an export).
    pub fn segments(&self, points: &[P], length: f64) -> Result<Vec<[P; 2]>> {
        if !(length > 0.0 && length.is_finite()) {
            return Err(Error::Invalid("the field's line length must be a positive length".into()));
        }
        let h = 0.5 * length;
        let mut out = Vec::with_capacity(2 * points.len().min(self.directions.len()));
        for (v, &p) in points.iter().enumerate().take(self.directions.len()) {
            let (o, n) = self.at(v as u32);
            for d in [o, turn(o, n)] {
                out.push([sub(p, scale(d, h)), add(p, scale(d, h))]);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests;
