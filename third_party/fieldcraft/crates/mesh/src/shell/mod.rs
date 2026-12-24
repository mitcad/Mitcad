//! Shell meshing of surfaces: triangles of a target size on the faces of surface (open) bodies,
//! the midsurface models shell elements are made on, conforming wherever faces and bodies share
//! an edge.
//!
//! **Method.** Incremental isotropic remeshing of the face-tagged tessellation (Botsch and
//! Kobbelt, *A remeshing approach to multiresolution modeling*, SGP 2004, 185–192; the feature
//! handling of Botsch, Kobbelt, Pauly, Alliez and Lévy, *Polygon Mesh Processing*, AK Peters 2010,
//! §6.5.3). The tessellation is welded (the bodies' copies of a shared edge become one), then
//! every pass
//! 1. splits the edges longer than 4/3 of the target length at their midpoints,
//! 2. collapses the edges shorter than 4/5 of it, unless the collapse would make an edge longer
//!    than 4/3 or fold a triangle,
//! 3. flips edges inside a face where that brings the vertices' valences nearer 6 (4 on a curve),
//! 4. moves every vertex towards the average of its neighbours in its tangent plane,
//!
//! and puts every new or moved vertex back on the geometry. Last, edges inside faces are flipped
//! to the Delaunay criterion (the two angles facing an edge add up to at most 180°; Lawson,
//! *Software for C¹ surface interpolation*, Mathematical Software III, Academic Press 1977), which
//! removes the needles valence flips leave where curves crowd the mesh.
//!
//! **Features.** An edge of the tessellation is a *curve* edge where the B-rep face changes across
//! it, where it has one triangle (a free edge of a surface) or more than two (where three or more
//! sheets meet, a T-junction of a shell model). Curve edges chain into curves between *corners*:
//! vertices where the curves meet, end, change faces or turn by more than
//! [`ShellOptions::corner_angle`]. Corners never move; a curve vertex stays on its curve (the
//! input polyline of that curve, accurate to the tessellation's chordal tolerance); every other
//! vertex stays on its face (the exact surface when the kernel gives it, else the face's
//! triangles: [`Tessellation::project_trimmed`]). An edge is split or collapsed only along its
//! curve, so every curve keeps its ends and the faces on both sides of it keep sharing their
//! nodes: the mesh conforms across faces and bodies by construction.
//!
//! **Quadrilaterals** ([`ShellKind::Quad4`], [`quad`]): the triangles are remeshed at twice
//! the size, recombined in pairs and every element split once, which makes the mesh all-quad and
//! conforming wherever the triangles were.
//!
//! **Measures.** [`shell_quality`] gives the element counts, the spreads of corner angle, scaled
//! Jacobian, warp and η, the share of regular interior vertices (d4) and the size efficiency τ of
//! a finished mesh ([`measure`]).
//!
//! **Checks.** A collapse, flip, move or split that turns a triangle's normal by more than
//! [`FOLD_ANGLE`] against the triangle before it, turns it over or leaves it without area is not
//! made (a split whose midpoint would do so keeps the midpoint on the chord). Facing and area are
//! decided exactly (Shewchuk's predicates). The finished mesh is checked once more: a triangle
//! turned over against its face, or without area seen from it, fails the mesh rather than
//! reaching the model (docs/architecture.md, Quality). Every loop is bounded: passes, sub-passes,
//! and the element count ([`ShellOptions::max_elements`]); the report says which stopped early.

mod exact;
pub mod field;
mod imprint;
mod measure;
mod quad;
#[cfg(test)]
mod tests;

pub use imprint::Imprinted;
pub use measure::{PERCENTILES, ShellQuality, Spread, shell_quality};

use crate::predicates::Sign;
use crate::surface::weld::weld;
use crate::tet::geometry::{AnalyticSurface, Tessellation, closest_on_segment};
use crate::vec3::{add, cross, dist, dot, mid, norm, scale, sub};
use crate::{Error, Result};

type P = [f64; 3];

/// Most passes of [`ShellOptions::passes`].
pub const MAX_PASSES: usize = 50;
/// The defaults of [`ShellOptions`] (and of `mesh.shell`'s parameters).
pub const DEFAULT_CORNER_ANGLE: f64 = 30.0; // degrees
pub const DEFAULT_PASSES: usize = 8;
pub const DEFAULT_MAX_ELEMENTS: usize = 1_000_000;
/// Sub-passes of one operation (split or collapse) in a pass; each makes a set of operations that
/// do not touch each other.
const MAX_SUBPASSES: usize = 64;
/// Sub-passes of collapses and of valence flips in one pass: each rebuilds the edge list, and
/// the passes after it carry on, so a pass need not finish them (Botsch and Kobbelt make one
/// sweep of each per pass).
const COLLAPSE_SUBPASSES: usize = 8;
const FLIP_SUBPASSES: usize = 4;
/// Sub-passes of the closing Delaunay flips.
const DELAUNAY_SUBPASSES: usize = 16;
/// The largest turn (degrees) of a triangle's normal, against the triangle it replaces, that an
/// operation inside one face may make: a larger one is a fold, not the face's curvature. Twice
/// [`DEFAULT_CORNER_ANGLE`]: a face boundary turning by that much has a corner, so a mesh that
/// follows its faces turns by well under it from one triangle to the next.
pub const FOLD_ANGLE: f64 = 2.0 * DEFAULT_CORNER_ANGLE; // degrees
/// The cosine of [`FOLD_ANGLE`]: cos 60° = 1/2 exactly.
const FOLD_COSINE: f64 = 0.5; // the cosine of an angle
/// A triangle with an angle below this (degrees) is poor: Delaunay refinement guarantees every
/// angle above arcsin(1/(2√2)) ≈ 20.7° (J. Ruppert, *A Delaunay refinement algorithm for quality
/// 2-dimensional mesh generation*, J. Algorithms 18(3):548–585, 1995), so a mesh with one is worse
/// than refinement gives.
pub const POOR_ANGLE: f64 = 20.0; // degrees
/// Two angles facing an edge must add up to this much more than 180° (degrees) for a Delaunay
/// flip, so round-off cannot flip an edge back and forth.
const DELAUNAY_SLACK: f64 = 1e-6; // unit-factors: an angle in degrees
/// A triangle's area, relative to the target length squared, below which it has none: the
/// cross product of two edges of at most the target length has components with rounding error
/// below 4ε·size² (each a difference of two products), a normal below √3 of that (under 8ε·size²)
/// has no direction, and the area is half the normal.
const MIN_AREA: f64 = 4.0 * f64::EPSILON;

/// How [`shell_mesh`] meshes.
#[derive(Debug, Clone, PartialEq)]
pub struct ShellOptions {
    /// The target edge length.
    pub size: f64,
    /// A curve turning more than this (degrees) at a vertex has a corner there.
    pub corner_angle: f64,
    /// Remeshing passes (each splits, collapses, flips and smooths).
    pub passes: usize,
    /// Most elements, at any time.
    pub max_elements: usize,
    /// Triangles, or quadrilaterals ([`quad`]: the triangles remeshed at twice the size,
    /// recombined in pairs and split).
    pub kind: ShellKind,
}

/// The elements of a shell mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShellKind {
    #[default]
    Tri3,
    Quad4,
}

impl Default for ShellOptions {
    fn default() -> Self {
        ShellOptions {
            size: 1.0,
            corner_angle: DEFAULT_CORNER_ANGLE,
            passes: DEFAULT_PASSES,
            max_elements: DEFAULT_MAX_ELEMENTS,
            kind: ShellKind::Tri3,
        }
    }
}

/// The surface to mesh: a face-tagged triangle soup (all the bodies together, faces numbered
/// across them), triangles counter-clockwise seen from the side the shell's normal points to.
#[derive(Debug, Clone, Copy)]
pub struct ShellInput<'a> {
    pub positions: &'a [P],
    pub triangles: &'a [[u32; 3]],
    /// Each triangle's face, numbered from 0 densely (below the number of triangles or of
    /// analytic surfaces).
    pub tri_face: &'a [u32],
    /// Copies of one point closer than this are the same point.
    pub weld_distance: f64,
    /// Per face, its exact surface when known.
    pub analytic: &'a [Option<AnalyticSurface>],
    /// A free edge within this of another face is imprinted on it (0: none is).
    pub imprint_distance: f64,
}

/// A curve of the input: the faces it bounds and its polyline (closed curves repeat no point).
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    /// The faces of the triangles along it, ascending, without repeats.
    pub faces: Vec<u32>,
    pub points: Vec<P>,
    pub closed: bool,
}

/// What [`shell_mesh`] did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShellReport {
    pub passes: usize,
    pub splits: usize,
    pub collapses: usize,
    pub flips: usize,
    pub curves: usize,
    pub corners: usize,
    /// The smallest and largest element corner angles, in degrees.
    pub min_angle: f64,
    pub max_angle: f64,
    /// Elements with an angle below [`POOR_ANGLE`].
    pub poor: usize,
    /// Quadrilateral meshes: triangle pairs recombined before the split.
    pub recombined: usize,
    /// Edges with one triangle (free edges) and with more than two (junctions).
    pub free_edges: usize,
    pub junction_edges: usize,
    /// Free edges joined to the faces they lie on.
    pub imprinted: Imprinted,
    /// The sub-pass caps reached, each in the last pass that ran it.
    pub stopped: Stopped,
}

/// Which sub-pass caps [`shell_mesh`] reached, each in the
/// last pass that ran it: the mesh is valid, but that operation had more to do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stopped {
    /// Splits: edges may be left longer than asked.
    pub split: bool,
    /// Collapses: edges may be left shorter than asked.
    pub collapse: bool,
    /// Valence flips: valences may be further from 6 than they could be.
    pub flip: bool,
    /// The closing Delaunay flips: a few triangles may be thinner than they could be.
    pub delaunay: bool,
}

impl Stopped {
    /// Whether any cap was reached.
    pub fn any(&self) -> bool {
        self.split || self.collapse || self.flip || self.delaunay
    }
}

/// A shell mesh of triangles (tri3) or quadrilaterals (quad4): one list is empty.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShellMesh {
    pub points: Vec<P>,
    /// Counter-clockwise seen from the input triangles' side.
    pub triangles: Vec<[u32; 3]>,
    pub tri_face: Vec<u32>,
    /// Counter-clockwise seen from the input triangles' side.
    pub quads: Vec<[u32; 4]>,
    pub quad_face: Vec<u32>,
    pub curves: Vec<Curve>,
    /// The element edges on curves: (element, edge number from 1 (edge k joins corners k and
    /// k + 1), curve).
    pub curve_edges: Vec<(u32, u8, u32)>,
    pub report: ShellReport,
}

/// Where a vertex may go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Face(u32),
    Curve(u32),
    Corner,
}

fn index(n: usize) -> Result<u32> {
    u32::try_from(n).map_err(|_| Error::Limit(format!("{n} items exceed the mesh's index range")))
}

fn normal(a: P, b: P, c: P) -> P {
    cross(sub(b, a), sub(c, a))
}

/// The edges of `tris` as (smaller vertex, larger vertex, triangle), sorted: bucketed by the
/// smaller vertex (linear in the edges), each bucket (a vertex's few edges) sorted.
fn edge_list(tris: &[[u32; 3]]) -> Vec<(u32, u32, u32)> {
    let n = tris.iter().flatten().max().map_or(0, |&v| v as usize + 1);
    let all = || tris.iter().enumerate().flat_map(|(t, tri)| (0..3).map(move |k| (tri[k], tri[(k + 1) % 3], t as u32)));
    let mut start = vec![0usize; n + 1];
    for (a, b, _) in all() {
        if let Some(c) = start.get_mut(a.min(b) as usize + 1) {
            *c += 1;
        }
    }
    for i in 0..n {
        let before = start.get(i).copied().unwrap_or(0);
        if let Some(c) = start.get_mut(i + 1) {
            *c += before;
        }
    }
    let mut next = start.clone();
    let mut edges = vec![(0u32, 0u32, 0u32); tris.len() * 3];
    for (a, b, t) in all() {
        if let Some(slot) = next.get_mut(a.min(b) as usize)
            && let Some(e) = edges.get_mut(*slot)
        {
            *e = (a.min(b), a.max(b), t);
            *slot += 1;
        }
    }
    for w in start.windows(2) {
        if let Some(bucket) = edges.get_mut(w[0]..w[1]) {
            bucket.sort_unstable();
        }
    }
    edges
}

/// Runs of `edges` with the same vertices: (a, b, range).
fn edge_groups(edges: &[(u32, u32, u32)]) -> Vec<(u32, u32, std::ops::Range<usize>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < edges.len() {
        let (a, b, _) = edges[i];
        let mut j = i + 1;
        while edges.get(j).is_some_and(|e| e.0 == a && e.1 == b) {
            j += 1;
        }
        out.push((a, b, i..j));
        i = j;
    }
    out
}

/// A list per vertex, all in one array (compressed rows): building `Vec<Vec<_>>` for a million
/// vertices every sub-pass costs more than the remeshing itself.
struct Rows<T = u32> {
    start: Vec<usize>,
    items: Vec<T>,
}

impl<T: Copy + Default> Rows<T> {
    /// The rows of `n` vertices from (vertex, item) pairs, each row in the pairs' order.
    fn build<I: Iterator<Item = (u32, T)>>(n: usize, pairs: impl Fn() -> I) -> Rows<T> {
        let mut start = vec![0usize; n + 1];
        for (v, _) in pairs() {
            if let Some(c) = start.get_mut(v as usize + 1) {
                *c += 1;
            }
        }
        for i in 0..n {
            let before = start.get(i).copied().unwrap_or(0);
            if let Some(c) = start.get_mut(i + 1) {
                *c += before;
            }
        }
        let mut next = start.clone();
        let mut items = vec![T::default(); start.last().copied().unwrap_or(0)];
        for (v, x) in pairs() {
            if let Some(slot) = next.get_mut(v as usize)
                && let Some(item) = items.get_mut(*slot)
            {
                *item = x;
                *slot += 1;
            }
        }
        Rows { start, items }
    }

    fn of(&self, v: u32) -> &[T] {
        match (self.start.get(v as usize), self.start.get(v as usize + 1)) {
            (Some(&a), Some(&b)) => self.items.get(a..b).unwrap_or(&[]),
            _ => &[],
        }
    }
}

/// Vertices smoothed and midpoints projected per parallel task (a constant of the algorithm,
/// so the result does not depend on the thread count).
const GRAIN: usize = 1024;

/// The working mesh.
struct Work<'a> {
    points: Vec<P>,
    place: Vec<Place>,
    tris: Vec<[u32; 3]>,
    face: Vec<u32>,
    curves: Vec<Curve>,
    /// The curves that end at each corner (by vertex), sorted.
    corner_curves: std::collections::BTreeMap<u32, Vec<u32>>,
    target: &'a Tessellation,
    size: f64,
    max_elements: usize,
    report: ShellReport,
}

/// Mesh the faces of `input` with triangles of about `options.size`.
pub fn shell_mesh(input: &ShellInput, options: &ShellOptions) -> Result<ShellMesh> {
    let size = options.size;
    // Quadrilaterals split the triangles' edges in two: remesh at twice the size.
    let remesh = match options.kind {
        ShellKind::Tri3 => size,
        ShellKind::Quad4 => 2.0 * size,
    };
    if !(size > 0.0 && size.is_finite() && size <= fieldcraft_model::MAX_COORD) {
        return Err(Error::invalid(crate::message!["the element size must be a positive length, got ", crate::message::length(size)]));
    }
    if !(options.corner_angle > 0.0 && options.corner_angle <= 180.0) {
        return Err(Error::Invalid(format!("the corner angle must be in (0, 180] degrees, got {}", options.corner_angle)));
    }
    if options.passes > MAX_PASSES {
        return Err(Error::Invalid(format!("at most {MAX_PASSES} passes, got {}", options.passes)));
    }
    if input.triangles.is_empty() {
        return Err(Error::Invalid("the surface has no triangles".into()));
    }
    if input.tri_face.len() != input.triangles.len() {
        return Err(Error::Invalid(format!("{} face tags for {} triangles", input.tri_face.len(), input.triangles.len())));
    }
    // Faces are numbered densely (the projection target keeps one search tree per number).
    let faces = input.triangles.len().max(input.analytic.len());
    if let Some(f) = input.tri_face.iter().find(|&&f| f as usize >= faces) {
        return Err(Error::Invalid(format!("face tag {f} for a surface of {faces} faces at most (tags number the faces from 0)")));
    }
    if input.triangles.len() > options.max_elements {
        return Err(Error::Limit(format!(
            "the surface has {} triangles, more than the {} elements allowed",
            input.triangles.len(),
            options.max_elements
        )));
    }
    let n = input.positions.len();
    if input.positions.iter().flatten().any(|c| !c.is_finite() || c.abs() > fieldcraft_model::MAX_COORD) {
        return Err(Error::Invalid("a surface coordinate is not a finite number within the model's limits".into()));
    }
    if input.triangles.iter().flatten().any(|&v| v as usize >= n) {
        return Err(Error::Invalid("a triangle refers to a vertex that does not exist".into()));
    }
    if !(input.weld_distance >= 0.0 && input.weld_distance.is_finite()) {
        return Err(Error::Invalid("the weld distance must be a length of at least 0".into()));
    }
    if !(input.imprint_distance >= 0.0 && input.imprint_distance.is_finite()) {
        return Err(Error::Invalid("the imprint distance must be a length of at least 0".into()));
    }
    let welded = weld(input.positions, input.triangles, 0.0, input.weld_distance)?;
    let face: Vec<u32> = welded.source_triangle.iter().map(|&t| input.tri_face.get(t as usize).copied().unwrap_or(0)).collect();
    // Triangles with no area (collinear corners after welding) carry no face.
    let (mut tris, mut tface) = (Vec::with_capacity(welded.triangles.len()), Vec::with_capacity(welded.triangles.len()));
    let pts = &welded.points;
    let pt = |v: u32| pts.get(v as usize).copied().unwrap_or([0.0; 3]);
    for (tri, f) in welded.triangles.iter().zip(&face) {
        if !exact::collinear(pt(tri[0]), pt(tri[1]), pt(tri[2])) {
            tris.push(*tri);
            tface.push(*f);
        }
    }
    if tris.is_empty() {
        return Err(Error::Invalid("every triangle of the surface has no area".into()));
    }
    if tris.len() > options.max_elements {
        return Err(Error::Limit(format!(
            "the surface has {} triangles after welding, more than the {} elements allowed",
            tris.len(),
            options.max_elements
        )));
    }
    let mut points = welded.points;
    let imprinted = imprint::imprint(&mut points, &mut tris, &mut tface, input.imprint_distance, options.max_elements)?;
    let pts = &points;
    let pt = |v: u32| pts.get(v as usize).copied().unwrap_or([0.0; 3]);
    // The estimated element count, from the area.
    let area: f64 = tris.iter().map(|t| 0.5 * norm(normal(pt(t[0]), pt(t[1]), pt(t[2])))).sum();
    let estimate = match options.kind {
        ShellKind::Tri3 => area / (size * size * 3f64.sqrt() / 4.0),
        ShellKind::Quad4 => area / (size * size),
    };
    if estimate > options.max_elements as f64 {
        return Err(Error::limit(crate::message![
            format!(
                "about {estimate:.0} {} of ",
                match options.kind {
                    ShellKind::Tri3 => "triangles",
                    ShellKind::Quad4 => "quadrilaterals",
                }
            ),
            crate::message::length(size),
            format!(" cover the surface, more than the {} elements allowed: mesh coarser or allow more", options.max_elements)
        ]));
    }
    let target = Tessellation::of_faces(points.clone(), tris.clone(), tface.clone(), input.analytic.to_vec());
    let mut w = Work {
        points,
        place: Vec::new(),
        tris,
        face: tface,
        curves: Vec::new(),
        corner_curves: Default::default(),
        target: &target,
        size: remesh,
        max_elements: options.max_elements,
        report: ShellReport { imprinted, ..ShellReport::default() },
    };
    w.classify(options.corner_angle)?;
    for _ in 0..options.passes {
        fieldcraft_model::progress::stage("shell: remesh", None, "");
        w.split()?;
        w.collapse()?;
        w.flip(false);
        w.smooth();
        w.report.passes += 1;
    }
    // Needles left where curves and junctions crowd the mesh go by Delaunay flips.
    w.flip(true);
    w.smooth();
    w.flip(true);
    match options.kind {
        ShellKind::Tri3 => w.finish(),
        ShellKind::Quad4 => w.quadrangulate(crate::quad::QuadOptions::default().smoothing_sweeps),
    }
}

impl Work<'_> {
    fn pt(&self, v: u32) -> P {
        self.points.get(v as usize).copied().unwrap_or([0.0; 3])
    }

    /// Twice this is the least area a triangle may keep.
    fn min_area(&self) -> f64 {
        MIN_AREA * self.size * self.size
    }

    fn tri_normal(&self, t: &[u32; 3]) -> P {
        normal(self.pt(t[0]), self.pt(t[1]), self.pt(t[2]))
    }

    fn place_of(&self, v: u32) -> Place {
        self.place.get(v as usize).copied().unwrap_or(Place::Corner)
    }

    /// Classify the vertices and chain the curve edges into curves.
    fn classify(&mut self, corner_angle: f64) -> Result<()> {
        let edges = edge_list(&self.tris);
        let n = self.points.len();
        // Curve edges with their faces.
        let mut curve_edges: Vec<(u32, u32, Vec<u32>)> = Vec::new();
        for (a, b, r) in edge_groups(&edges) {
            let Some(group) = edges.get(r.clone()) else { continue };
            let mut faces: Vec<u32> = group.iter().filter_map(|e| self.face.get(e.2 as usize).copied()).collect();
            faces.sort_unstable();
            faces.dedup();
            if self.is_curve_edge(group) {
                curve_edges.push((a, b, faces));
            }
        }
        // Per vertex, its curve edges.
        let mut at: Vec<Vec<u32>> = vec![Vec::new(); n];
        for (i, (a, b, _)) in curve_edges.iter().enumerate() {
            for v in [a, b] {
                if let Some(list) = at.get_mut(*v as usize) {
                    list.push(i as u32);
                }
            }
        }
        let other = |e: u32, v: u32| curve_edges.get(e as usize).map_or(v, |(a, b, _)| if *a == v { *b } else { *a });
        let faces_of = |e: u32| curve_edges.get(e as usize).map(|c| c.2.as_slice()).unwrap_or(&[]);
        let cos_corner = libm::cos(corner_angle.to_radians());
        let mut corner = vec![false; n];
        for (v, list) in at.iter().enumerate() {
            let v32 = v as u32;
            match list.as_slice() {
                [] => {}
                [e1, e2] if faces_of(*e1) == faces_of(*e2) => {
                    let p = self.pt(v32);
                    let (d1, d2) = (sub(p, self.pt(other(*e1, v32))), sub(self.pt(other(*e2, v32)), p));
                    let l = norm(d1) * norm(d2);
                    corner[v] = !(l > 0.0 && dot(d1, d2) >= cos_corner * l);
                }
                _ => corner[v] = true,
            }
        }
        // Chain the curve edges: from every corner, then the closed loops left.
        let mut used = vec![false; curve_edges.len()];
        let mut place = vec![Place::Corner; n];
        let starts: Vec<(u32, u32)> = (0..n as u32)
            .filter(|v| corner.get(*v as usize) == Some(&true))
            .flat_map(|v| at.get(v as usize).into_iter().flatten().map(move |&e| (v, e)))
            .collect();
        let loops: Vec<(u32, u32)> = curve_edges.iter().enumerate().map(|(i, (a, _, _))| (*a, i as u32)).collect();
        for (start, first) in starts.into_iter().chain(loops) {
            if used.get(first as usize) != Some(&false) {
                continue;
            }
            let curve = index(self.curves.len())?;
            let faces = faces_of(first).to_vec();
            let mut points = vec![self.pt(start)];
            let (mut v, mut e) = (start, first);
            let mut closed = false;
            let mut end = start;
            for _ in 0..=curve_edges.len() {
                if let Some(u) = used.get_mut(e as usize) {
                    *u = true;
                }
                let next = other(e, v);
                end = next;
                if next == start {
                    closed = !corner.get(start as usize).copied().unwrap_or(true);
                    if !closed {
                        points.push(self.pt(next));
                    }
                    break;
                }
                points.push(self.pt(next));
                if corner.get(next as usize).copied().unwrap_or(true) {
                    break;
                }
                if let Some(p) = place.get_mut(next as usize) {
                    *p = Place::Curve(curve);
                }
                let Some(&cont) = at.get(next as usize).into_iter().flatten().find(|&&x| x != e && used.get(x as usize) == Some(&false)) else {
                    break;
                };
                v = next;
                e = cont;
            }
            if closed {
                // A loop with no corner: its start is a curve vertex too.
                if let Some(p) = place.get_mut(start as usize) {
                    *p = Place::Curve(curve);
                }
            } else {
                for v in [start, end] {
                    self.corner_curves.entry(v).or_default().push(curve);
                }
            }
            self.curves.push(Curve { faces, points, closed });
        }
        for list in self.corner_curves.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        // The rest lie on their faces; a vertex two faces share with no curve to follow (fans
        // welded at a point) stays where it is, on both.
        let mut shared = vec![false; n];
        for (t, tri) in self.tris.iter().enumerate() {
            let f = self.face.get(t).copied().unwrap_or(0);
            for &v in tri {
                if let Some(p) = place.get_mut(v as usize)
                    && at.get(v as usize).is_some_and(Vec::is_empty)
                {
                    match *p {
                        Place::Face(g) if g != f => {
                            if let Some(x) = shared.get_mut(v as usize) {
                                *x = true;
                            }
                        }
                        _ => *p = Place::Face(f),
                    }
                }
            }
        }
        for (p, s) in place.iter_mut().zip(&shared) {
            if *s {
                *p = Place::Corner;
            }
        }
        self.place = place;
        self.report.curves = self.curves.len();
        self.report.corners = corner.iter().filter(|c| **c).count();
        Ok(())
    }

    /// The closest point to `p` on curve `c`.
    fn on_curve(&self, c: u32, p: P) -> P {
        let Some(curve) = self.curves.get(c as usize) else { return p };
        let pts = &curve.points;
        let segs = if curve.closed { pts.len() } else { pts.len().saturating_sub(1) };
        let mut best = (f64::INFINITY, p);
        for i in 0..segs {
            let (Some(&a), Some(&b)) = (pts.get(i), pts.get((i + 1) % pts.len())) else { continue };
            let q = closest_on_segment(p, a, b);
            let d = dist(p, q);
            if d < best.0 {
                best = (d, q);
            }
        }
        best.1
    }

    /// `p` put back on the geometry of a vertex placed `place`.
    fn on_geometry(&self, place: Place, p: P) -> P {
        match place {
            Place::Face(f) => self.target.project_trimmed(f, p).unwrap_or(p),
            Place::Curve(c) => self.on_curve(c, p),
            Place::Corner => p,
        }
    }

    /// The curve the curve edge `a`–`b` lies on, if it is one.
    fn edge_curve(&self, a: u32, b: u32) -> Option<u32> {
        match (self.place_of(a), self.place_of(b)) {
            (Place::Curve(c), _) | (_, Place::Curve(c)) => Some(c),
            (Place::Corner, Place::Corner) => {
                // Both ends are corners: a curve ending at both, the nearest to the midpoint when
                // several do (two arcs between the same corners).
                let ca = self.corner_curves.get(&a)?;
                let cb = self.corner_curves.get(&b)?;
                let m = mid(self.pt(a), self.pt(b));
                ca.iter().filter(|c| cb.contains(c)).map(|&c| (dist(self.on_curve(c, m), m), c)).min_by(|x, y| x.0.total_cmp(&y.0)).map(|x| x.1)
            }
            _ => None,
        }
    }

    /// Whether the edge with triangles `group` is a curve edge.
    fn is_curve_edge(&self, group: &[(u32, u32, u32)]) -> bool {
        if group.len() != 2 {
            return true;
        }
        let f = |i: usize| group.get(i).and_then(|e| self.face.get(e.2 as usize));
        f(0) != f(1)
    }

    /// Split every edge longer than 4/3 of the size.
    fn split(&mut self) -> Result<()> {
        let long = 4.0 / 3.0 * self.size;
        self.report.stopped.split = false;
        for _ in 0..MAX_SUBPASSES {
            let edges = edge_list(&self.tris);
            let mut candidates: Vec<(f64, u32, u32, std::ops::Range<usize>)> = edge_groups(&edges)
                .into_iter()
                .filter_map(|(a, b, r)| {
                    let l = dist(self.pt(a), self.pt(b));
                    (l > long).then_some((l, a, b, r))
                })
                .collect();
            if candidates.is_empty() {
                return Ok(());
            }
            candidates.sort_by(|x, y| y.0.total_cmp(&x.0).then((x.1, x.2).cmp(&(y.1, y.2))));
            let mut busy = vec![false; self.tris.len()];
            let mut chosen = Vec::new();
            for (_, a, b, r) in candidates {
                let Some(group) = edges.get(r) else { continue };
                if group.iter().any(|e| busy.get(e.2 as usize) != Some(&false)) {
                    continue;
                }
                for e in group {
                    if let Some(x) = busy.get_mut(e.2 as usize) {
                        *x = true;
                    }
                }
                chosen.push((a, b, group.iter().map(|e| e.2).collect::<Vec<_>>(), self.is_curve_edge(group)));
            }
            let added: usize = chosen.iter().map(|c| c.2.len()).sum();
            if self.tris.len() + added > self.max_elements {
                return Err(Error::Limit(format!("refining reached the {} elements allowed: mesh coarser or allow more", self.max_elements)));
            }
            // Each midpoint's place and position (in parallel: the projection is the cost).
            let this = &*self;
            let mids = fieldcraft_parallel::map_grained(chosen.len(), GRAIN, |i| {
                let Some((a, b, tris, curve_edge)) = chosen.get(i) else { return (Place::Corner, [0.0; 3]) };
                let place = if *curve_edge {
                    // A curve edge on no known curve: its midpoint stays on the chord.
                    this.edge_curve(*a, *b).map_or(Place::Corner, Place::Curve)
                } else {
                    Place::Face(tris.first().and_then(|&t| this.face.get(t as usize)).copied().unwrap_or(0))
                };
                let chord = mid(this.pt(*a), this.pt(*b));
                let m = this.on_geometry(place, chord);
                // The halves of every triangle on the edge must keep facing its way with area;
                // where the projected midpoint would fold one (on a hole's rim it may pass the
                // opposite vertex), it stays on the chord, which halves them exactly.
                let keeps = tris.iter().all(|&t| this.tris.get(t as usize).is_none_or(|tri| this.splits_cleanly(tri, *a, *b, m)));
                (place, if keeps { m } else { chord })
            });
            for ((a, b, tris, _), (place, m)) in chosen.into_iter().zip(mids) {
                let mv = index(self.points.len())?;
                self.points.push(m);
                self.place.push(place);
                for t in tris {
                    let Some(tri) = self.tris.get(t as usize).copied() else { continue };
                    let Some(k) = (0..3).find(|&k| {
                        let (u, v) = (tri[k], tri[(k + 1) % 3]);
                        (u == a && v == b) || (u == b && v == a)
                    }) else {
                        continue;
                    };
                    let (u, v, x) = (tri[k], tri[(k + 1) % 3], tri[(k + 2) % 3]);
                    let f = self.face.get(t as usize).copied().unwrap_or(0);
                    if let Some(slot) = self.tris.get_mut(t as usize) {
                        *slot = [u, mv, x];
                    }
                    self.tris.push([mv, v, x]);
                    self.face.push(f);
                }
                self.report.splits += 1;
            }
        }
        self.report.stopped.split = true;
        Ok(())
    }

    /// Whether splitting the edge `a`–`b` of `tri` at `m` leaves two triangles that face as
    /// `tri` does, unfolded and with area.
    fn splits_cleanly(&self, tri: &[u32; 3], a: u32, b: u32, m: P) -> bool {
        let Some(k) = (0..3).find(|&k| {
            let (u, v) = (tri[k], tri[(k + 1) % 3]);
            (u == a && v == b) || (u == b && v == a)
        }) else {
            return true;
        };
        let (u, v, x) = (tri[k], tri[(k + 1) % 3], tri[(k + 2) % 3]);
        let before = tri.map(|w| self.pt(w));
        [[self.pt(u), m, self.pt(x)], [m, self.pt(v), self.pt(x)]].into_iter().all(|after| self.keeps(before, after))
    }

    /// Whether triangle `after`, replacing `before`, keeps area, turns by at most
    /// [`FOLD_ANGLE`] and faces the same way (exactly).
    fn keeps(&self, before: [P; 3], after: [P; 3]) -> bool {
        let (nb, na) = (normal(before[0], before[1], before[2]), normal(after[0], after[1], after[2]));
        let (lb, la) = (norm(nb), norm(na));
        0.5 * la > self.min_area() && dot(nb, na) > FOLD_COSINE * lb * la && exact::same_facing(before, after)
    }

    /// Per vertex, the triangles around it.
    fn vertex_tris(&self) -> Rows {
        Rows::build(self.points.len(), || self.tris.iter().enumerate().flat_map(|(t, tri)| tri.iter().map(move |&v| (v, t as u32))))
    }

    /// Whether moving vertex `v` to `p` keeps every triangle of `around` (those not removed)
    /// unfolded and with area.
    fn keeps_triangles(&self, v: u32, p: P, around: &[u32], skip: &[u32]) -> bool {
        around.iter().filter(|t| !skip.contains(t)).all(|&t| {
            let Some(tri) = self.tris.get(t as usize) else { return true };
            self.keeps(tri.map(|u| self.pt(u)), tri.map(|u| if u == v { p } else { self.pt(u) }))
        })
    }

    /// Collapse every edge shorter than 4/5 of the size where that is safe.
    fn collapse(&mut self) -> Result<()> {
        let (short, long) = (0.8 * self.size, 4.0 / 3.0 * self.size);
        self.report.stopped.collapse = false;
        for _ in 0..COLLAPSE_SUBPASSES {
            let edges = edge_list(&self.tris);
            let groups = edge_groups(&edges);
            let mut candidates: Vec<(f64, u32, u32, std::ops::Range<usize>)> = groups
                .into_iter()
                .filter_map(|(a, b, r)| {
                    let l = dist(self.pt(a), self.pt(b));
                    (l < short).then_some((l, a, b, r))
                })
                .collect();
            if candidates.is_empty() {
                return Ok(());
            }
            candidates.sort_by(|x, y| x.0.total_cmp(&y.0).then((x.1, x.2).cmp(&(y.1, y.2))));
            let around = self.vertex_tris();
            let neighbours = |v: u32| -> Vec<u32> {
                let mut n: Vec<u32> = around.of(v).iter().filter_map(|&t| self.tris.get(t as usize)).flatten().copied().filter(|&u| u != v).collect();
                n.sort_unstable();
                n.dedup();
                n
            };
            let mut locked = vec![false; self.points.len()];
            let mut remap: Vec<(u32, u32)> = Vec::new();
            for (_, a, b, r) in candidates {
                let Some(group) = edges.get(r) else { continue };
                if locked.get(a as usize) != Some(&false) || locked.get(b as usize) != Some(&false) {
                    continue;
                }
                let curve_edge = self.is_curve_edge(group);
                let edge_tris: Vec<u32> = group.iter().map(|e| e.2).collect();
                // Which end goes: one that may move onto the other.
                let may_go = |from: u32, to: u32| -> bool {
                    match self.place_of(from) {
                        Place::Corner => false,
                        Place::Face(_) => !curve_edge,
                        Place::Curve(c) => {
                            curve_edge
                                && match self.place_of(to) {
                                    Place::Curve(d) => c == d,
                                    Place::Corner => self.corner_curves.get(&to).is_some_and(|l| l.contains(&c)),
                                    Place::Face(_) => false,
                                }
                        }
                    }
                };
                let (na, nb) = (neighbours(a), neighbours(b));
                // The link condition: the common neighbours are the edge's opposite vertices.
                let common: Vec<u32> = na.iter().copied().filter(|v| nb.binary_search(v).is_ok()).collect();
                if common.len() != group.len() {
                    continue;
                }
                let ta = around.of(a);
                let tb = around.of(b);
                // ...and no edge between two of them is in both links (a, u, w and b, u, w both
                // triangles: collapsing would leave two copies of u, w's triangle).
                let link_edges = |v: u32, other: u32, tris: &[u32]| -> Vec<(u32, u32)> {
                    let mut l: Vec<(u32, u32)> = tris
                        .iter()
                        .filter_map(|&t| self.tris.get(t as usize))
                        .filter(|tri| !tri.contains(&other))
                        .filter_map(|tri| {
                            let mut rest = tri.iter().copied().filter(|&u| u != v);
                            let (u, w) = (rest.next()?, rest.next()?);
                            (common.contains(&u) && common.contains(&w)).then_some((u.min(w), u.max(w)))
                        })
                        .collect();
                    l.sort_unstable();
                    l
                };
                // A collapse that would leave neither end a triangle removes the last of their
                // component (a lone triangle).
                if ta.iter().chain(tb).all(|t| edge_tris.contains(t)) {
                    continue;
                }
                let la = link_edges(a, b, ta);
                if !la.is_empty() && link_edges(b, a, tb).iter().any(|e| la.binary_search(e).is_ok()) {
                    continue;
                }
                let fits = |from: u32, to: u32, n_from: &[u32], t_from: &[u32]| {
                    let p = self.pt(to);
                    may_go(from, to)
                        && n_from.iter().all(|&u| u == to || dist(self.pt(u), p) <= long)
                        && self.keeps_triangles(from, p, t_from, &edge_tris)
                };
                let pair = if fits(a, b, &na, ta) {
                    (a, b)
                } else if fits(b, a, &nb, tb) {
                    (b, a)
                } else {
                    continue;
                };
                for v in na.iter().chain(&nb).chain([&a, &b]) {
                    if let Some(l) = locked.get_mut(*v as usize) {
                        *l = true;
                    }
                }
                remap.push(pair);
            }
            if remap.is_empty() {
                return Ok(());
            }
            let mut to: Vec<u32> = (0..self.points.len() as u32).collect();
            for &(from, onto) in &remap {
                if let Some(x) = to.get_mut(from as usize) {
                    *x = onto;
                }
            }
            self.report.collapses += remap.len();
            let (tris, face) = (std::mem::take(&mut self.tris), std::mem::take(&mut self.face));
            for (tri, f) in tris.into_iter().zip(face) {
                let t = tri.map(|v| to.get(v as usize).copied().unwrap_or(v));
                if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
                    self.tris.push(t);
                    self.face.push(f);
                }
            }
            // The vertices collapsed away stay, unused, until `finish` drops them.
        }
        // The next pass goes on where this one stopped.
        self.report.stopped.collapse = true;
        Ok(())
    }

    /// Drop the vertices no triangle uses.
    fn compact(&mut self) -> Result<()> {
        let mut used = vec![false; self.points.len()];
        for v in self.tris.iter().flatten() {
            if let Some(u) = used.get_mut(*v as usize) {
                *u = true;
            }
        }
        let mut new = vec![u32::MAX; self.points.len()];
        let (mut points, mut place) = (Vec::new(), Vec::new());
        let mut corner_curves = std::collections::BTreeMap::new();
        for (v, u) in used.iter().enumerate() {
            if *u {
                let nv = index(points.len())?;
                if let Some(slot) = new.get_mut(v) {
                    *slot = nv;
                }
                points.push(self.pt(v as u32));
                place.push(self.place_of(v as u32));
                if let Some(l) = self.corner_curves.get(&(v as u32)) {
                    corner_curves.insert(nv, l.clone());
                }
            }
        }
        for tri in &mut self.tris {
            *tri = tri.map(|v| new.get(v as usize).copied().unwrap_or(v));
        }
        self.points = points;
        self.place = place;
        self.corner_curves = corner_curves;
        Ok(())
    }

    /// Flip the edges inside faces where that evens out the valences (`delaunay` false), or
    /// where the two angles facing the edge add up to more than 180° (true: the Delaunay
    /// criterion, which removes needles).
    fn flip(&mut self, delaunay: bool) {
        let mut capped = true;
        for _ in 0..if delaunay { DELAUNAY_SUBPASSES } else { FLIP_SUBPASSES } {
            let edges = edge_list(&self.tris);
            let groups = edge_groups(&edges);
            let mut valence = vec![0i64; self.points.len()];
            for &(a, b, _) in &groups {
                for v in [a, b] {
                    if let Some(x) = valence.get_mut(v as usize) {
                        *x += 1;
                    }
                }
            }
            let ideal = |v: u32| match self.place_of(v) {
                Place::Face(_) => Some(6),
                Place::Curve(_) => Some(4),
                Place::Corner => None,
            };
            let val = |v: u32| valence.get(v as usize).copied().unwrap_or(0);
            let deviation = |v: u32, delta: i64| ideal(v).map_or(0, |i| (val(v) + delta - i).abs());
            let mut locked = vec![false; self.points.len()];
            let mut flips: Vec<(u32, u32, [u32; 3], [u32; 3])> = Vec::new();
            for (a, b, r) in groups {
                let Some(group) = edges.get(r) else { continue };
                if self.is_curve_edge(group) {
                    continue;
                }
                let (Some(&(_, _, t1)), Some(&(_, _, t2))) = (group.first(), group.get(1)) else { continue };
                let (Some(&tri1), Some(&tri2)) = (self.tris.get(t1 as usize), self.tris.get(t2 as usize)) else { continue };
                // Orient: tri1 runs a → b, tri2 runs b → a.
                let runs = |t: &[u32; 3], u: u32, v: u32| (0..3).find(|&k| t[k] == u && t[(k + 1) % 3] == v).map(|k| t[(k + 2) % 3]);
                let (u, v, c, d) = match (runs(&tri1, a, b), runs(&tri2, b, a), runs(&tri1, b, a), runs(&tri2, a, b)) {
                    (Some(c), Some(d), _, _) => (a, b, c, d),
                    (_, _, Some(c), Some(d)) => (b, a, c, d),
                    _ => continue,
                };
                if c == d || [u, v, c, d].iter().any(|x| locked.get(*x as usize) != Some(&false)) {
                    continue;
                }
                if delaunay {
                    let face = self.face.get(t1 as usize).copied().unwrap_or(0);
                    let flat = exact::PlaneFrame::of(self.target.analytic(face));
                    let angle = |at: u32| crate::vec3::angle_deg(sub(self.pt(u), self.pt(at)), sub(self.pt(v), self.pt(at)));
                    let unfit = match flat {
                        // On a plane, exactly: d inside the circle through u, v, c.
                        Some(frame) => !frame.in_circle(self.pt(u), self.pt(v), self.pt(c), self.pt(d)),
                        // On a curved face, the angles in space (no plane holds the four points).
                        None => angle(c) + angle(d) <= 180.0 + DELAUNAY_SLACK,
                    };
                    if unfit {
                        continue;
                    }
                } else {
                    let before = deviation(u, 0) + deviation(v, 0) + deviation(c, 0) + deviation(d, 0);
                    let after = deviation(u, -1) + deviation(v, -1) + deviation(c, 1) + deviation(d, 1);
                    if after >= before {
                        continue;
                    }
                }
                // The new edge c–d must not exist already.
                let key = (c.min(d), c.max(d));
                if edges.get(edges.partition_point(|e| (e.0, e.1) < key)).is_some_and(|e| (e.0, e.1) == key) {
                    continue;
                }
                let (n1, n2) = (self.tri_normal(&tri1), self.tri_normal(&tri2));
                let old = add(scale(n1, 1.0 / norm(n1).max(f64::MIN_POSITIVE)), scale(n2, 1.0 / norm(n2).max(f64::MIN_POSITIVE)));
                let new1 = [c, u, d];
                let new2 = [c, d, v];
                let (m1, m2) = (self.tri_normal(&new1), self.tri_normal(&new2));
                let kept = |n: P| 0.5 * norm(n) > self.min_area() && dot(n, old) > FOLD_COSINE * norm(n) * norm(old);
                // ...and neither new triangle turns over against either one it replaces (exactly).
                let at = |t: &[u32; 3]| t.map(|x| self.pt(x));
                let turned = [new1, new2].iter().any(|m| [tri1, tri2].iter().any(|o| !exact::same_facing(at(o), at(m))));
                if !kept(m1) || !kept(m2) || turned || dot(m1, m2) <= FOLD_COSINE * norm(m1) * norm(m2) {
                    continue;
                }
                for x in [u, v, c, d] {
                    if let Some(l) = locked.get_mut(x as usize) {
                        *l = true;
                    }
                }
                flips.push((t1, t2, new1, new2));
            }
            if flips.is_empty() {
                capped = false;
                break;
            }
            self.report.flips += flips.len();
            for (t1, t2, n1, n2) in flips {
                if let Some(s) = self.tris.get_mut(t1 as usize) {
                    *s = n1;
                }
                if let Some(s) = self.tris.get_mut(t2 as usize) {
                    *s = n2;
                }
            }
        }
        // The next pass goes on where this one stopped.
        if delaunay {
            self.report.stopped.delaunay = capped;
        } else {
            self.report.stopped.flip = capped;
        }
    }

    /// Move each vertex towards its neighbours' average in its tangent plane (along its curve
    /// for a curve vertex), back onto the geometry, where no triangle folds.
    fn smooth(&mut self) {
        let around = self.vertex_tris();
        let edges = edge_list(&self.tris);
        // Per vertex, its neighbours, and for a curve vertex its neighbours along curve edges.
        let groups: Vec<(u32, u32, bool)> =
            edge_groups(&edges).into_iter().map(|(a, b, r)| (a, b, edges.get(r).is_some_and(|g| self.is_curve_edge(g)))).collect();
        let n = self.points.len();
        let nbr = Rows::build(n, || groups.iter().flat_map(|&(a, b, _)| [(a, b), (b, a)]));
        let along = Rows::build(n, || groups.iter().filter(|g| g.2).flat_map(|&(a, b, _)| [(a, b), (b, a)]));
        // Where each vertex would go, from the positions before the sweep (in parallel: the
        // projection is the cost), then each move made in vertex order where nothing folds.
        let this = &*self;
        let moves = fieldcraft_parallel::map_grained(n, GRAIN, |v| {
            let v = v as u32;
            let place = this.place_of(v);
            let list = match place {
                Place::Corner => return None,
                Place::Face(_) => nbr.of(v),
                Place::Curve(_) => along.of(v),
            };
            if list.is_empty() {
                return None;
            }
            let p = this.pt(v);
            let avg = scale(list.iter().fold([0.0; 3], |s, &u| add(s, this.pt(u))), 1.0 / list.len() as f64);
            let q = match place {
                Place::Face(_) => {
                    // The vertex normal, area-weighted.
                    let n = around.of(v).iter().filter_map(|&t| this.tris.get(t as usize)).fold([0.0; 3], |s, t| add(s, this.tri_normal(t)));
                    let l = norm(n);
                    if l <= 0.0 {
                        return None;
                    }
                    let n = scale(n, 1.0 / l);
                    let d = sub(avg, p);
                    add(p, sub(d, scale(n, dot(d, n))))
                }
                _ => avg,
            };
            Some(this.on_geometry(place, q))
        });
        for (v, q) in moves.into_iter().enumerate() {
            let Some(q) = q else { continue };
            if self.keeps_triangles(v as u32, q, around.of(v as u32), &[])
                && let Some(x) = self.points.get_mut(v)
            {
                *x = q;
            }
        }
    }

    /// The mesh with its curve edges and quality.
    fn finish(mut self) -> Result<ShellMesh> {
        self.compact()?;
        let edges = edge_list(&self.tris);
        let mut curve_edges = Vec::new();
        for (a, b, r) in edge_groups(&edges) {
            let Some(group) = edges.get(r) else { continue };
            // Counted on the final mesh, its boundary split as the size asks.
            if group.len() == 1 {
                self.report.free_edges += 1;
            } else if group.len() > 2 {
                self.report.junction_edges += 1;
            }
            if !self.is_curve_edge(group) {
                continue;
            }
            let Some(c) = self.edge_curve(a, b) else { continue };
            for &(_, _, t) in group {
                let Some(tri) = self.tris.get(t as usize) else { continue };
                if let Some(k) = (0..3).find(|&k| {
                    let (u, v) = (tri[k], tri[(k + 1) % 3]);
                    (u.min(v), u.max(v)) == (a, b)
                }) {
                    curve_edges.push((t, k as u8 + 1, c));
                }
            }
        }
        curve_edges.sort_unstable();
        let (mut lo, mut hi, mut poor) = (180.0f64, 0.0f64, 0usize);
        for tri in &self.tris {
            let x = tri.map(|v| self.pt(v));
            let mut least = 180.0f64;
            for k in 0..3 {
                let (u, v) = (sub(x[(k + 1) % 3], x[k]), sub(x[(k + 2) % 3], x[k]));
                let a = crate::vec3::angle_deg(u, v);
                least = least.min(a);
                lo = lo.min(a);
                hi = hi.max(a);
            }
            if least < POOR_ANGLE {
                poor += 1;
            }
        }
        self.check_facing()?;
        self.report.min_angle = lo;
        self.report.max_angle = hi;
        self.report.poor = poor;
        Ok(ShellMesh {
            points: self.points,
            triangles: self.tris,
            tri_face: self.face,
            quads: Vec::new(),
            quad_face: Vec::new(),
            curves: self.curves,
            curve_edges,
            report: self.report,
        })
    }

    /// Fails on the first triangle (in order) that is turned over against its face, has no area
    /// seen from it, or has no face normal to be checked against: the face's normal at the
    /// triangle's centroid, from the input tessellation (oriented as its nearest input triangle)
    /// or the exact surface, decided exactly ([`exact::facing`]).
    fn check_facing(&self) -> Result<()> {
        let this = self;
        // Per triangle, what is wrong with it (`None`: no normal) and where.
        let wrong = fieldcraft_parallel::map_grained(self.tris.len(), GRAIN, |t| {
            let Some(tri) = this.tris.get(t) else { return Some((None, [0.0; 3])) };
            let x = tri.map(|v| this.pt(v));
            let c = exact::centroid(x);
            let f = this.face.get(t).copied().unwrap_or(u32::MAX);
            let Some(n) = this.target.face_normal(f, c) else { return Some((None, c)) };
            let sign = exact::facing(x, add(c, scale(n, this.size)));
            (sign != Sign::Positive).then_some((Some(sign), c))
        });
        match wrong.into_iter().flatten().next() {
            None => Ok(()),
            Some((sign, at)) => Err(Error::failed(crate::message![
                match sign {
                    None => "a shell element whose face has no normal there to check it against",
                    Some(Sign::Zero) => "a shell element with no area",
                    Some(_) => "a shell element turned over against its face",
                },
                " at ",
                crate::message::point(at),
                ": the remeshing went wrong there; mesh with another size or tolerance"
            ])),
        }
    }
}
