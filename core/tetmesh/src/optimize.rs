// SPDX-License-Identifier: MIT
//! The finished mesh's nodes moved for the elements' radius ratio
//! (mitcad#5558).
//!
//! FieldCraft's improvement works on the elements' smallest dihedral angle
//! and leaves alone every element whose dihedral angles are all between 40°
//! and 140°, so the mesh's mean radius ratio and its worst one stay below a
//! surface mesher's that optimises the shape of every element (the
//! reference meshes of mitcad#1335 section 16: 0.75 to 0.86 mean). Here
//! each corner node that may move does so to lower the sum of its elements'
//! inverse radius ratios (a smooth measure that the worst element dominates,
//! as the mean-ratio optimisation of P. M. Knupp, *Algebraic mesh quality
//! metrics*, SIAM J. Sci. Comput. 23(1):193–218, 2001, and L. A. Freitag
//! and P. M. Knupp, *Tetrahedral mesh improvement via optimization of the
//! element condition number*, IJNME 53(6):1377–1391, 2002), by a few steps
//! of steepest descent with a backtracking line search, kept only when the
//! worst element round it does not get worse. A node whose worst element is
//! above 0.5, and above the body's worst by 0.05, moves for the mean radius
//! ratio of its elements instead, none of them falling below both
//! ([`goal`], mitcad#5950).
//!
//! The nodes that move: those inside the body, those on one face (on its
//! plane or its exact curved surface) and those on an edge between two
//! faces (along the line where two planes meet, or the curve where two
//! analytic surfaces do), between their neighbours on it. Their edges' mid
//! nodes go where they belong: the middle, or on the curved surface or
//! curve for a boundary edge there. A node on a free-form face, or on its
//! edge, moves on the body's reference triangulation where one of its
//! elements is below [`SPLIT_BELOW`] (mitcad#5949). Corners and nodes with
//! an edge kept straighter for its elements' validity stay, and a move that
//! would leave an element with a curved edge invalid by FieldCraft's
//! certified test is not made.
//!
//! Between the sweeps, among elements whose edges are straight, two
//! elements across a face become three round the line between their apexes,
//! or three round an edge become two across the face of their other
//! corners, where that raises the smallest radius ratio among them (the
//! 2-3 and 3-2 flips of B. M. Klingner and J. R. Shewchuk, *Aggressive
//! tetrahedral mesh improvement*, IMR 2007, on the radius ratio), and four
//! to seven round an interior edge become the best triangulation of the
//! ring of their other corners, each triangle with either end of the edge
//! (their edge removal, found by Klincsek's dynamic programme): the 3-2
//! flip alone reaches few of the elements whose connectivity holds the
//! mean radius ratio below the reference's (mitcad#5558). An edge inside
//! one plane face is removed the same way, its two to seven elements an
//! open ring closed by the face's other diagonal, which takes the edge's
//! place on the face (their boundary edge removal; the 2-2 flip with two):
//! the worst elements at the corners, whose nodes stay, often hang on such
//! a diagonal. Several faces between the same two corners are taken out
//! together, the elements on their two sides becoming those round the line
//! between the corners ([`multi_face`]). Among elements above 0.5 and above
//! the body's worst by 0.05 a flip is made where it raises the mesh's mean
//! radius ratio and leaves none below both, and the new elements are chosen
//! for the mean ([`goal`], mitcad#5950): by the smallest alone, the
//! connectivity that held the mean below the reference's was kept. Below
//! that a flip for the mean is made too where the smallest gets no lower.
//!
//! An element still below a radius ratio of 0.3 after these, or one of the
//! mesh's sixteen worst, has one of its edges split by a new node (each
//! element round the edge in two), the node placed by the same descent as
//! the smoothing, where that raises the smallest radius ratio round the
//! edge (Klingner and Shewchuk's vertex insertion, at an edge): a flat
//! element whose four corners lie on the boundary, across a thin wall or at
//! a corner, has no node that may move and often no flip that helps
//! (mitcad#5558). The edge may lie inside the body, inside one plane face
//! (the node then moves in the face's plane and both boundary triangles
//! along the edge are split) or where two plane faces meet (the node moves
//! along their line): the worst elements of many bodies had all their bad
//! edges on the boundary (mitcad#5949). The boundary edges this leaves, on
//! curved and free-form faces and between them or with a curved element
//! round them, and the moves of the worst elements' own nodes, are
//! `optimize/boundary.rs`'s. A poor element with an edge much shorter than
//! its longest is rid of it by none of these: that edge is collapsed, one of
//! its ends onto the other (`optimize/collapse.rs`), and so is one with a
//! flat triangle, whose middle node goes. Round the weak elements
//! the flips are made among elements with curved edges too
//! (`optimize/curved_flips.rs`).
//!
//! No move, flip, split or collapse leaves a dihedral angle beyond the body's smallest
//! and largest, or more elements under a radius ratio of 0.3 at its place
//! ([`goal`], mitcad#5949), and a pass that leaves the mesh worse by any of
//! the comparison's measures is undone ([`improve`]). The nodes are placed
//! in parallel ([`moves`]). Nodes and elements that were tried in vain are
//! not tried again until something round them has changed
//! ([`quiet`]), and the boundary nodes the volume mesher left off their
//! surfaces are tried again after each round
//! ([`crate::curved::snap_vertices`]), as the moves and flips make room for
//! them.

use fieldcraft_mesh::quality::{Validity, element_validity};
use fieldcraft_model::{ElementKind, progress};
use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_vec3::{self as v3, Vec3};

use fieldcraft_mesh::tet::geometry::AnalyticSurface;

use crate::fieldcraft::{analytic, project};
use crate::hash::{IdMap, IdSet};
use crate::onto::Onto;
use crate::stages;
use crate::surface::FaceSurface;
use crate::volume::{BoundaryTriangle, MeshControl, MeshError, VolumeMesh};

// The nodes on a curve between two faces that touch along it (mitcad#5949).
mod arcs;
// The splits of boundary edges on curved and free-form faces, the moves on
// free-form faces and the worst elements' own moves (mitcad#5949).
mod boundary;
// The short edges of needles and the middle nodes of flat triangles
// collapsed (mitcad#5949).
mod collapse;
// The flips among elements with curved edges (mitcad#5949).
mod curved_flips;
mod goal;
// The places of nodes without a common element, found in parallel
// (mitcad#5949).
mod moves;
mod multi_face;
// What was tried in vain, not tried again (mitcad#5949).
mod quiet;
// The finished mesh's worst elements and where they lie (mitcad#5949).
pub mod weakest;

use boundary::Aim;
use goal::{Care, FLIP_GAIN, Floors, Form, Goal, Judge, Place};
use moves::Moved;
use quiet::Quiet;

/// Sweeps over the nodes.
pub const SWEEPS: usize = 4;

/// A node whose elements all have at least this radius ratio is left as
/// it is. Kept with the move for the mean ([`Goal`], mitcad#5950): every
/// element there is already above every reference body's mean (0.65 to
/// 0.86), so moving the node adds little to the mesh's for its time.
const GOOD: f64 = 0.9;

/// Steps of steepest descent per node and sweep.
const STEPS: usize = 2;

/// The halvings of a line search's step.
const HALVINGS: usize = 6;

/// The difference step of the gradient, relative to the star's mean edge.
const DIFFERENCE: f64 = 1e-4;

/// A mid node within this of its edge's middle, relative to the edge's
/// length, is at the middle.
const STRAIGHT: f64 = 1e-9;

/// A mid node within this of where it belongs, relative to its edge's
/// length, is there (a projection onto a curved surface rounds a little
/// differently from the one that put it there).
const SNAPPED: f64 = 1e-7;

/// Two plane faces lie in one plane when their normals turn by less than
/// this (its cosine) and their offsets differ by less than [`STRAIGHT`]
/// times the mesh's size.
const COPLANAR_COS: f64 = 0.999_999_999;

/// How a node may move.
#[derive(Clone, Copy, Debug)]
enum Freedom {
    Free,
    /// In the plane through the node with this unit normal.
    Plane(Vec3),
    /// Along this unit direction, strictly between these parameters
    /// (from the node's own place).
    Line(Vec3, f64, f64),
    /// On this face's curved analytic surface.
    Surface(u32),
    /// On the curve where these two faces' analytic surfaces (not both
    /// planes) meet, strictly between these parameters along its tangent at
    /// the node.
    Curve(u32, u32, f64, f64),
    /// On this free-form face's reference triangulation: in the plane with
    /// this unit normal (the mean of the node's boundary triangles'), put
    /// back onto the triangulation (mitcad#5949).
    Facets(u32, Vec3),
    /// On the reference triangulation's edge between these two faces (one
    /// of them free-form): along this unit direction, strictly between
    /// these parameters, put back onto the edge (mitcad#5949).
    Polyline(u32, u32, Vec3, f64, f64),
    /// On the curve where these two faces' analytic surfaces touch, their
    /// normals the same: on the arc through the node and its neighbours
    /// there ([`arcs::free`], mitcad#5949).
    Arc(u32, u32, arcs::Arc),
    Fixed,
}

/// The mesh's faces' analytic surfaces and its boundary edges' faces.
struct Shape<'r> {
    surfaces: Vec<Option<AnalyticSurface>>,
    /// Each boundary edge (lower node first) and the faces of its two
    /// triangles.
    edge_face: IdMap<(usize, usize), (u32, u32)>,
    /// Whether each face is free-form (no analytic surface).
    free_form: Vec<bool>,
    /// The body's reference triangulation of its free-form faces.
    reference: Option<&'r crate::reference::Reference>,
}

impl<'r> Shape<'r> {
    fn new(
        mesh: &VolumeMesh,
        surfaces: &[FaceSurface],
        reference: Option<&'r crate::reference::Reference>,
    ) -> Self {
        let mut faces: IdMap<(usize, usize), Vec<u32>> = IdMap::default();
        for b in &mesh.boundary {
            let element = &mesh.elements[b.element];
            let tri = [0, 1, 2].map(|k| element[TET10_FACES[b.local][k]]);
            for k in 0..3 {
                let (a, c) = (tri[k], tri[(k + 1) % 3]);
                faces.entry((a.min(c), a.max(c))).or_default().push(b.face);
            }
        }
        let edge_face = faces
            .into_iter()
            .filter_map(|(edge, list)| match list[..] {
                [f, g] => Some((edge, (f.min(g), f.max(g)))),
                _ => None,
            })
            .collect();
        Self {
            surfaces: surfaces.iter().map(analytic).collect(),
            edge_face,
            free_form: surfaces.iter().map(|s| !s.is_analytic()).collect(),
            reference,
        }
    }

    /// Whether face `f` is free-form and the reference triangulation its
    /// nodes move on is there.
    fn loose(&self, f: u32) -> bool {
        self.reference.is_some() && self.free_form.get(f as usize).copied().unwrap_or(false)
    }

    /// Where the mid node of the edge between `a` and `b` belongs: on the
    /// curved surface for a boundary edge on one, otherwise at the middle.
    fn mid(&self, a: usize, b: usize, pa: Vec3, pb: Vec3) -> Option<Vec3> {
        self.mid_on(self.edge_face.get(&(a.min(b), a.max(b))).copied(), pa, pb)
    }

    /// Where the mid node of the edge from `pa` to `pb` belongs when its
    /// boundary triangles lie on `faces` (none for an edge inside the
    /// body). On a free-form face or its edge at the middle: the finish
    /// ([`crate::curved::place`]) puts it onto the reference triangulation.
    fn mid_on(&self, faces: Option<(u32, u32)>, pa: Vec3, pb: Vec3) -> Option<Vec3> {
        let middle = v3::scale(v3::add(pa, pb), 0.5);
        let surface = |f: u32| self.surfaces.get(f as usize).copied().flatten();
        let plane =
            |s: Option<AnalyticSurface>| matches!(s, Some(AnalyticSurface::Plane { .. }) | None);
        match faces {
            Some((f, g)) if self.loose(f) || self.loose(g) => Some(middle),
            Some((f, g)) if f == g => match surface(f) {
                s if plane(s) => Some(middle),
                Some(s) => project(&s, middle),
                None => Some(middle),
            },
            Some((f, g)) => match (surface(f), surface(g)) {
                (sf, sg) if plane(sf) && plane(sg) => Some(middle),
                (Some(sf), Some(sg)) => on_curve(&sf, &sg, middle, v3::distance(pa, pb)),
                // A curve of another surface: its mid node is not moved.
                _ => None,
            },
            None => Some(middle),
        }
    }
}

/// Iterations of alternating projection onto a curve.
const CURVE_ITERATIONS: usize = 30;

/// The point on the curve where two surfaces meet next to `p`, by
/// alternating projection onto each; none when it does not settle within
/// [`SNAPPED`] times `length`.
pub(crate) fn on_curve(
    f: &AnalyticSurface,
    g: &AnalyticSurface,
    p: Vec3,
    length: f64,
) -> Option<Vec3> {
    let mut q = p;
    for _ in 0..CURVE_ITERATIONS {
        q = project(g, project(f, q)?)?;
        if v3::distance(project(f, q)?, q) <= 0.01 * SNAPPED * length {
            return Some(q);
        }
    }
    None
}

/// The radius ratio of a tetrahedron (3 times its inscribed sphere's
/// radius over its circumscribed sphere's, 1 for a regular one); 0 or less
/// for one that is flat or turned over.
pub fn radius_ratio(x: &[Vec3; 4]) -> f64 {
    form(x).ratio
}

/// The sine of a regular tetrahedron's dihedral angles (70.53°).
const REGULAR_SINE: f64 = 0.942_809_041_582_063_4;

/// A tetrahedron's radius ratio ([`radius_ratio`]) and the sines of its
/// smallest and its largest dihedral angle over a regular one's; all 0 or
/// less for one that is flat or turned over.
pub(crate) fn form(x: &[Vec3; 4]) -> Form {
    let all = |x: f64| Form {
        ratio: x,
        sharp: x,
        blunt: x,
    };
    let (e1, e2, e3) = (
        v3::sub(x[1], x[0]),
        v3::sub(x[2], x[0]),
        v3::sub(x[3], x[0]),
    );
    let v6 = v3::dot(v3::cross(e1, e2), e3);
    if v6.is_nan() || v6 <= 0.0 {
        return all(if v6.is_finite() { v6.min(0.0) } else { 0.0 });
    }
    let normal = |a: Vec3, b: Vec3, c: Vec3| v3::cross(v3::sub(b, a), v3::sub(c, a));
    // The faces' outward normals, each opposite the corner of its number,
    // twice their areas long.
    let normals = [
        normal(x[1], x[2], x[3]),
        normal(x[0], x[3], x[2]),
        normal(x[0], x[1], x[3]),
        normal(x[0], x[2], x[1]),
    ];
    let s = normals.map(v3::norm);
    let s2 = s[0] + s[1] + s[2] + s[3];
    // The inscribed radius: 3 V / S = v6 / (2 S) = v6 / s2.
    let r_in = v6 / s2;
    let d = |i: usize, j: usize| v3::distance(x[i], x[j]);
    let (d01, d02, d03) = (d(0, 1), d(0, 2), d(0, 3));
    let (d12, d13, d23) = (d(1, 2), d(1, 3), d(2, 3));
    // The products of opposite edges' lengths.
    let (a, b, c) = (d01 * d23, d02 * d13, d03 * d12);
    let p = (a + b + c) * (a + b - c) * (a - b + c) * (-a + b + c);
    if p.is_nan() || p <= 0.0 {
        return all(0.0);
    }
    // R = sqrt(p) / (24 V) = sqrt(p) / (4 v6).
    let r_out = p.sqrt() / (4.0 * v6);
    let rr = 3.0 * r_in / r_out;
    // V = 2/3 A B sin(θ) / l for two faces of areas A and B at an edge of
    // length l, so sin(θ) = v6 l / (2A 2B); the faces opposite two corners
    // meet at the edge between the other two.
    // The angle is acute where the outward normals point away from each
    // other.
    let (mut sharp, mut blunt) = (1.0_f64, 1.0_f64);
    for (i, j, length) in [
        (0, 1, d23),
        (0, 2, d13),
        (0, 3, d12),
        (1, 2, d03),
        (1, 3, d02),
        (2, 3, d01),
    ] {
        let sine = v6 * length / (s[i] * s[j]);
        if v3::dot(normals[i], normals[j]) < 0.0 {
            sharp = sharp.min(sine);
        } else {
            blunt = blunt.min(sine);
        }
    }
    let finite = |x: f64| if x.is_finite() { x } else { 0.0 };
    Form {
        ratio: finite(rr),
        sharp: finite(sharp / REGULAR_SINE),
        blunt: finite(blunt / REGULAR_SINE),
    }
}

/// The elements round each node (by corner) and each element's corners.
struct Stars {
    of: IdMap<usize, Vec<usize>>,
}

impl Stars {
    fn new(mesh: &VolumeMesh) -> Self {
        let mut of: IdMap<usize, Vec<usize>> = IdMap::default();
        for (e, element) in mesh.elements.iter().enumerate() {
            for &n in &element[..4] {
                of.entry(n).or_default().push(e);
            }
        }
        Self { of }
    }
}

fn corners(mesh: &VolumeMesh, e: usize) -> [Vec3; 4] {
    corners4(&mesh.elements[e]).map(|n| mesh.nodes[n])
}

/// The shape of each element.
fn forms(mesh: &VolumeMesh) -> Vec<Form> {
    fieldcraft_parallel::map_grained(mesh.elements.len(), FORMS_GRAIN, |e| form_of(mesh, e))
}

/// The elements whose shapes one task finds.
const FORMS_GRAIN: usize = 4096;

/// The whole mesh by the comparison's measures.
fn measures(mesh: &VolumeMesh) -> Place {
    Place::of(forms(mesh))
}

/// The shape of element `e`.
fn form_of(mesh: &VolumeMesh, e: usize) -> Form {
    form(&corners(mesh, e))
}

/// The radius ratio of element `e`.
fn ratio_of(mesh: &VolumeMesh, e: usize) -> f64 {
    form_of(mesh, e).ratio
}

/// Each corner node's freedom, the nodes with an edge kept straighter
/// fixed.
fn freedoms(mesh: &VolumeMesh, surfaces: &[FaceSurface], shape: &Shape) -> Vec<Freedom> {
    let mut freedom = free_moves(mesh, surfaces, shape);
    // Nodes with an edge whose mid node is not where it belongs (kept
    // straighter for its elements' validity) stay.
    for element in &mesh.elements {
        for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
            let (a, b, m) = (element[*i], element[*j], element[4 + k]);
            let (pa, pb) = (mesh.nodes[a], mesh.nodes[b]);
            let belongs = shape.mid(a, b, pa, pb);
            if belongs.is_none_or(|q| {
                v3::distance(mesh.nodes[m], q) > SNAPPED * v3::distance(pa, pb).max(1e-300)
            }) {
                freedom[a] = Freedom::Fixed;
                freedom[b] = Freedom::Fixed;
            }
        }
    }
    freedom
}

/// Each corner node's freedom by the faces it lies on alone.
fn free_moves(mesh: &VolumeMesh, surfaces: &[FaceSurface], shape: &Shape) -> Vec<Freedom> {
    let mut freedom = vec![Freedom::Fixed; mesh.nodes.len()];
    let mut faces: IdMap<usize, Vec<u32>> = IdMap::default();
    let mut boundary_neighbours: IdMap<usize, Vec<usize>> = IdMap::default();
    // The normals of the triangles on free-form faces summed at their
    // nodes, twice their areas long: the plane such a node moves in.
    let mut normals: IdMap<usize, Vec3> = IdMap::default();
    for b in &mesh.boundary {
        let element = &mesh.elements[b.element];
        let tri = [0, 1, 2].map(|k| element[TET10_FACES[b.local][k]]);
        if shape.loose(b.face) {
            let normal = boundary::twice_area(tri.map(|n| mesh.nodes[n]));
            for n in tri {
                let sum = normals.entry(n).or_insert([0.0; 3]);
                *sum = v3::add(*sum, normal);
            }
        }
        for k in 0..3 {
            let list = faces.entry(tri[k]).or_default();
            if !list.contains(&b.face) {
                list.push(b.face);
            }
            for j in 0..3 {
                if j != k {
                    let list = boundary_neighbours.entry(tri[k]).or_default();
                    if !list.contains(&tri[j]) {
                        list.push(tri[j]);
                    }
                }
            }
        }
    }
    let plane = |f: u32| match surfaces.get(f as usize) {
        Some(FaceSurface::Plane { point, normal }) => {
            v3::unit(*normal).map(|n| (n, v3::dot(n, *point)))
        }
        _ => None,
    };
    let scale = mesh.size.max(1e-9);
    // The distinct planes of a node's faces; none when one is not a plane.
    let planes_of = |list: &[u32]| -> Option<Vec<(Vec3, f64)>> {
        let mut out: Vec<(Vec3, f64)> = Vec::new();
        for &f in list {
            let (n, d) = plane(f)?;
            let same = out.iter().any(|&(m, e)| {
                let c = v3::dot(n, m);
                (c >= COPLANAR_COS && (d - e).abs() <= STRAIGHT * scale)
                    || (c <= -COPLANAR_COS && (d + e).abs() <= STRAIGHT * scale)
            });
            if !same {
                out.push((n, d));
            }
        }
        Some(out)
    };
    for element in &mesh.elements {
        for &n in &element[..4] {
            if !matches!(freedom[n], Freedom::Fixed) {
                continue;
            }
            freedom[n] = match faces.get(&n) {
                None => Freedom::Free,
                Some(list) => match planes_of(list).as_deref() {
                    Some([(normal, _)]) if list.len() == 1 => Freedom::Plane(*normal),
                    Some([(n1, _), (n2, _)]) if list.len() == 2 => {
                        match v3::unit(v3::cross(*n1, *n2)) {
                            Some(dir) => {
                                // Its neighbours on the same line, one each way.
                                let at = mesh.nodes[n];
                                let on_line: Vec<f64> = boundary_neighbours
                                    .get(&n)
                                    .into_iter()
                                    .flatten()
                                    .filter(|w| {
                                        faces.get(w).is_some_and(|l| {
                                            l.len() >= 2 && list.iter().all(|f| l.contains(f))
                                        })
                                    })
                                    .map(|&w| v3::dot(v3::sub(mesh.nodes[w], at), dir))
                                    .collect();
                                let below: Vec<f64> =
                                    on_line.iter().copied().filter(|t| *t < 0.0).collect();
                                let above: Vec<f64> =
                                    on_line.iter().copied().filter(|t| *t > 0.0).collect();
                                match (below.as_slice(), above.as_slice()) {
                                    ([lo], [hi]) => Freedom::Line(dir, *lo, *hi),
                                    _ => Freedom::Fixed,
                                }
                            }
                            None => Freedom::Fixed,
                        }
                    }
                    Some(_) => Freedom::Fixed,
                    None => match list[..] {
                        [f] if shape.loose(f) => boundary::facet_freedom(f, normals.get(&n)),
                        [f, g] if shape.loose(f) || shape.loose(g) => boundary::polyline_freedom(
                            mesh,
                            n,
                            (f.min(g), f.max(g)),
                            &boundary_neighbours,
                            &faces,
                        ),
                        [f] if matches!(
                            shape.surfaces.get(f as usize),
                            Some(Some(s)) if !matches!(s, AnalyticSurface::Plane { .. })
                        ) =>
                        {
                            Freedom::Surface(f)
                        }
                        [f, g] => curve_freedom(
                            mesh,
                            shape,
                            n,
                            (f.min(g), f.max(g)),
                            &boundary_neighbours,
                            &faces,
                        ),
                        _ => Freedom::Fixed,
                    },
                },
            };
        }
    }
    freedom
}

/// The freedom of node `n` on the curve between faces `f` and `g`: along
/// it, between its neighbours on it.
fn curve_freedom(
    mesh: &VolumeMesh,
    shape: &Shape,
    n: usize,
    (f, g): (u32, u32),
    boundary_neighbours: &IdMap<usize, Vec<usize>>,
    faces: &IdMap<usize, Vec<u32>>,
) -> Freedom {
    let (Some(Some(sf)), Some(Some(sg))) = (
        shape.surfaces.get(f as usize),
        shape.surfaces.get(g as usize),
    ) else {
        return Freedom::Fixed;
    };
    let at = mesh.nodes[n];
    let (Some(nf), Some(ng)) = (sf.normal_at(at), sg.normal_at(at)) else {
        return Freedom::Fixed;
    };
    // Surfaces meeting at a small angle: the curve is not well defined.
    let Some(dir) = v3::unit_above(v3::cross(nf, ng), MIN_CURVE_SINE) else {
        return Freedom::Fixed;
    };
    let on: Vec<f64> = boundary_neighbours
        .get(&n)
        .into_iter()
        .flatten()
        .filter(|w| {
            faces
                .get(w)
                .is_some_and(|l| l.contains(&f) && l.contains(&g))
        })
        .map(|&w| v3::dot(v3::sub(mesh.nodes[w], at), dir))
        .collect();
    let below: Vec<f64> = on.iter().copied().filter(|t| *t < 0.0).collect();
    let above: Vec<f64> = on.iter().copied().filter(|t| *t > 0.0).collect();
    match (below.as_slice(), above.as_slice()) {
        ([lo], [hi]) => Freedom::Curve(f, g, *lo, *hi),
        _ => Freedom::Fixed,
    }
}

/// The smallest sine of the angle between two surfaces whose curve's
/// nodes move.
const MIN_CURVE_SINE: f64 = 0.2;

/// Whether an element has a mid node off its edge's middle.
pub(crate) fn curved(mesh: &VolumeMesh, e: usize) -> bool {
    let element = &mesh.elements[e];
    TET10_EDGES.iter().enumerate().any(|(k, [i, j])| {
        let (pa, pb) = (mesh.nodes[element[*i]], mesh.nodes[element[*j]]);
        let middle = v3::scale(v3::add(pa, pb), 0.5);
        v3::distance(mesh.nodes[element[4 + k]], middle)
            > STRAIGHT * v3::distance(pa, pb).max(1e-300)
    })
}

fn valid(mesh: &VolumeMesh, e: usize) -> bool {
    let points: Vec<Vec3> = mesh.elements[e].iter().map(|&n| mesh.nodes[n]).collect();
    element_validity(ElementKind::Tet10, &points).is_ok_and(|c| c.validity == Validity::Valid)
}

/// The node's directions of motion.
fn basis(freedom: Freedom) -> Vec<Vec3> {
    match freedom {
        Freedom::Free => vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        Freedom::Plane(n) => {
            let a = if n[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let u = v3::unit(v3::sub(a, v3::scale(n, v3::dot(a, n)))).unwrap_or([0.0; 3]);
            vec![u, v3::cross(n, u)]
        }
        Freedom::Line(d, _, _) | Freedom::Polyline(_, _, d, _, _) => vec![d],
        Freedom::Facets(_, n) => basis(Freedom::Plane(n)),
        // Set for each step from the surfaces' normals or the arc.
        Freedom::Surface(_) | Freedom::Curve(..) | Freedom::Arc(..) | Freedom::Fixed => Vec::new(),
    }
}

/// What the passes of the improvement work with.
#[derive(Clone, Copy)]
struct Run<'a> {
    surfaces: &'a [FaceSurface],
    /// The free-form faces' reference triangulation, on which their nodes
    /// move.
    reference: Option<&'a crate::reference::Reference>,
    control: &'a MeshControl,
    /// What a pass may give up at a place.
    care: Care,
}

/// Moves the mesh's nodes for its elements' radius ratio (see the module),
/// those on free-form faces on the reference triangulation; returns the
/// moves. A node that `quiet` says did not move before, with the same round
/// it, is left out, and so is one that did not move in this call until a
/// node next to it does.
fn smooth(mesh: &mut VolumeMesh, run: &Run, quiet: &mut Quiet) -> Result<usize, MeshError> {
    let stars = Stars::new(mesh);
    let shape = Shape::new(mesh, run.surfaces, run.reference);
    let mut freedom = freedoms(mesh, run.surfaces, &shape);
    let curved_elements: Vec<bool> = (0..mesh.elements.len()).map(|e| curved(mesh, e)).collect();
    let mut nodes: Vec<usize> = stars
        .of
        .keys()
        .copied()
        .filter(|&n| match freedom[n] {
            Freedom::Fixed => false,
            // Each try of a node on a free-form face looks up the reference
            // triangulation: only where an element round it is weak, so
            // that the time per body stays bounded (mitcad#5949).
            Freedom::Facets(..) | Freedom::Polyline(..) => stars.of[&n]
                .iter()
                .any(|&e| ratio_of(mesh, e) < SPLIT_BELOW),
            _ => true,
        })
        .collect();
    nodes.sort_unstable();
    let classes = moves::classes(mesh, &stars, &nodes);
    // The floors each node was last tried with in vain, nothing round it
    // changed since.
    let mut asleep = quiet.asleep(mesh);
    let mut moves = 0;
    for _ in 0..SWEEPS {
        run.control.check()?;
        // The body's worst elements as the sweep begins: the nodes far above
        // them move for the mean ([`Goal`], mitcad#5950).
        let floors = Floors::of(&measures(mesh), run.care);
        let mut moved_now = 0;
        for class in &classes {
            let awake: Vec<usize> = class
                .iter()
                .copied()
                .filter(|&n| {
                    !matches!(freedom[n], Freedom::Fixed)
                        && asleep[n].is_none_or(|tried| !floors.covers(&tried))
                })
                .collect();
            let still: &VolumeMesh = mesh;
            let results = fieldcraft_parallel::map_grained(awake.len(), moves::GRAIN, |i| {
                let n = awake[i];
                let at = (n, freedom[n]);
                moves::moved(still, &shape, &stars.of[&n], at, &floors, &curved_elements)
            });
            for (n, result) in awake.into_iter().zip(results) {
                // Until it moves.
                asleep[n] = Some(floors);
                let nodes = match result {
                    Moved::Stays => continue,
                    Moved::Held => {
                        // By an element's validity, not by the floors.
                        freedom[n] = Freedom::Fixed;
                        asleep[n] = None;
                        continue;
                    }
                    Moved::To(nodes) => nodes,
                };
                for (m, p) in nodes {
                    mesh.nodes[m] = p;
                }
                let star = &stars.of[&n];
                moved_now += 1;
                for &e in star {
                    for c in corners4(&mesh.elements[e]) {
                        asleep[c] = None;
                    }
                }
            }
        }
        moves += moved_now;
        if moved_now == 0 {
            break;
        }
    }
    // Only the nodes that were tried: another may move next time (one on a
    // free-form face whose elements were not weak).
    let mut tried = vec![false; mesh.nodes.len()];
    for &n in &nodes {
        tried[n] = true;
    }
    for (floors, tried) in asleep.iter_mut().zip(tried) {
        if !tried {
            *floors = None;
        }
    }
    quiet.keep(mesh, &asleep);
    Ok(moves)
}

/// Rounds of flips and smoothing.
pub const ROUNDS: usize = 4;

/// A pass of the improvement; returns its flips, splits and collapses, and
/// its moves.
type Pass = fn(&mut VolumeMesh, &Run<'_>, &mut Quiet) -> Result<(usize, usize), MeshError>;

/// The smoothing alone.
fn settling(
    mesh: &mut VolumeMesh,
    run: &Run<'_>,
    quiet: &mut Quiet,
) -> Result<(usize, usize), MeshError> {
    let moves = smooth(mesh, run, quiet)?;
    stages::mark("moves");
    Ok((0, moves))
}

/// The worst elements' own moves, for the radius ratio and then for the
/// angles, up to `passes` times each.
fn lifting(
    mesh: &mut VolumeMesh,
    run: &Run<'_>,
    quiet: &mut Quiet,
    passes: usize,
) -> Result<usize, MeshError> {
    let moves = boundary::lift(mesh, run, Aim::Ratio, passes, quiet)?
        + boundary::lift(mesh, run, Aim::Angles, passes, quiet)?;
    stages::mark("worst-elements-moves");
    Ok(moves)
}

/// The worst elements' own moves, the collapses of short edges, the flips
/// and splits, and the smoothing of what they left.
fn round(
    mesh: &mut VolumeMesh,
    run: &Run<'_>,
    quiet: &mut Quiet,
) -> Result<(usize, usize), MeshError> {
    let mut moves = lifting(mesh, run, quiet, 1)?;
    let mut flips = collapse::collapse(mesh, run, quiet);
    stages::mark("short-edges");
    flips += flip_and_split(mesh, run, Some(&mut *quiet));
    flips += curved_flips::flip(mesh, run);
    stages::mark("flips-and-splits");
    flips += boundary::split(mesh, run, quiet);
    stages::mark("boundary-splits");
    if flips > 0 {
        // Smoothed as usual after a trial of the worst elements: no node
        // elsewhere is woken for it.
        let care = match run.care {
            Care::Worst => Care::Usual,
            care => care,
        };
        moves += settling(mesh, &Run { care, ..*run }, quiet)?.1;
    }
    Ok((flips, moves))
}

/// The worst elements' moves to their end, and the smoothing round them,
/// which gives back what they took from the mean.
fn finish(
    mesh: &mut VolumeMesh,
    run: &Run<'_>,
    quiet: &mut Quiet,
) -> Result<(usize, usize), MeshError> {
    let mut moves = lifting(mesh, run, quiet, boundary::LIFT_PASSES)?;
    if moves > 0 {
        moves += settling(mesh, run, quiet)?.1;
    }
    Ok((0, moves))
}

/// Runs `pass`, and undoes it when the mesh is worse after it by any of the
/// comparison's measures ([`Place::no_worse_than`]); what it did, or none
/// when it was undone.
fn kept(
    mesh: &mut VolumeMesh,
    run: &Run<'_>,
    quiet: &mut Quiet,
    pass: Pass,
) -> Result<Option<(usize, usize)>, MeshError> {
    let (before, copy) = (measures(mesh), mesh.clone());
    let done = pass(mesh, run, quiet)?;
    if measures(mesh).no_worse_than(&before) {
        return Ok(Some(done));
    }
    *mesh = copy;
    stages::mark("undone");
    Ok(None)
}

/// [`kept`]; a pass that was undone runs again with the mean kept at every
/// place too ([`Care::Mean`]), so that only the places that cost it are left
/// as they were.
fn kept_with_care(
    mesh: &mut VolumeMesh,
    run: &Run<'_>,
    quiet: &mut Quiet,
    pass: Pass,
) -> Result<(usize, usize), MeshError> {
    if let Some(done) = kept(mesh, run, quiet, pass)? {
        return Ok(done);
    }
    let careful = Run {
        care: Care::Mean,
        ..*run
    };
    Ok(kept(mesh, &careful, quiet, pass)?.unwrap_or_default())
}

/// Improves the mesh for its elements' radius ratio: rounds of flips
/// (two elements across a face become three round a new edge, three round
/// an edge become two across a new face) among elements whose edges are
/// straight, collapses of poor elements' short edges
/// ([`collapse::collapse`]) and splits of the weakest elements' edges, those
/// on curved and free-form faces too ([`boundary::split`]), each followed by
/// smoothing
/// (see the module) and the worst elements' own moves ([`boundary::lift`]).
/// The nodes of free-form faces move on `reference`. Returns the flips and
/// splits, and the moves.
///
/// Each of these passes is kept only when the mesh is no worse after it by
/// the measures it is compared with the reference mesh by: its worst radius
/// ratio, its mean, its elements under 0.3 and its smallest and largest
/// dihedral angle, where they are not clear of every reference mesh's
/// ([`kept`], mitcad#5949). While elements are under 0.3, a last round may
/// split and flip the body's worst ones into more such elements; it too is
/// kept only when the smoothing after it left none more.
pub fn improve(
    mesh: &mut VolumeMesh,
    surfaces: &[FaceSurface],
    reference: Option<&crate::reference::Reference>,
    control: &MeshControl,
) -> Result<(usize, usize), MeshError> {
    let run = Run {
        surfaces,
        reference,
        control,
        care: Care::Usual,
    };
    let onto = Onto::new(surfaces, reference);
    let mut quiet = Quiet::default();
    // The rounds from 1, for who watches the meshing (mitcad#6747).
    let mut rounds = 0_u32;
    let mut next = || {
        rounds += 1;
        progress::count(f64::from(rounds));
    };
    next();
    let (mut flips, mut moves) = kept_with_care(mesh, &run, &mut quiet, settling)?;
    for _ in 0..ROUNDS {
        next();
        control.check()?;
        snap_again(mesh, &onto)?;
        let (flipped, moved) = kept_with_care(mesh, &run, &mut quiet, round)?;
        flips += flipped;
        moves += moved;
        if flipped == 0 {
            break;
        }
    }
    snap_again(mesh, &onto)?;
    if measures(mesh).poor > 0 {
        next();
        let trial = Run {
            care: Care::Worst,
            ..run
        };
        let (flipped, moved) = kept(mesh, &trial, &mut quiet, round)?.unwrap_or_default();
        flips += flipped;
        moves += moved;
    }
    next();
    moves += kept_with_care(mesh, &run, &mut quiet, finish)?.1;
    // Also the nodes of what was taken out before
    // ([`crate::hollows::peel`]).
    compact(mesh);
    Ok((flips, moves))
}

/// The boundary's nodes still off their surfaces put onto them where the
/// moves and flips since have made room, no element taken below
/// [`SPLIT_BELOW`] for it: what is wrong with the shape is mended late only
/// where it costs no weak element (mitcad#5949, mitcad#5951).
fn snap_again(mesh: &mut VolumeMesh, onto: &Onto) -> Result<(), MeshError> {
    if mesh.unsnapped > 0 {
        mesh.unsnapped = crate::curved::snap_vertices(mesh, onto, SPLIT_BELOW)?;
        stages::mark("nodes-onto-their-surfaces");
    }
    Ok(())
}

fn key3(mut t: [usize; 3]) -> [usize; 3] {
    t.sort_unstable();
    t
}

fn signed(x: &[Vec3; 4]) -> f64 {
    let (e1, e2, e3) = (
        v3::sub(x[1], x[0]),
        v3::sub(x[2], x[0]),
        v3::sub(x[3], x[0]),
    );
    v3::dot(v3::cross(e1, e2), e3)
}

/// [`flip_and_split`] without what was tried before.
#[cfg(test)]
fn flip(mesh: &mut VolumeMesh, surfaces: &[FaceSurface], split: bool) -> usize {
    let control = MeshControl::new();
    let run = Run {
        surfaces,
        reference: None,
        control: &control,
        care: Care::Usual,
    };
    let mut quiet = Quiet::default();
    flip_and_split(mesh, &run, split.then_some(&mut quiet))
}

/// One pass of flips over the straight elements, then, with `quiet` (what
/// was tried in vain before), the splits of the weakest elements' edges;
/// returns how many were made. The boundary's triangles stay as they are,
/// but for the two of an edge inside one plane face, which may be turned to
/// the quadrilateral's other diagonal (boundary edge removal), and those of
/// a boundary edge that is split, each in two.
fn flip_and_split(mesh: &mut VolumeMesh, run: &Run, mut quiet: Option<&mut Quiet>) -> usize {
    let surfaces = run.surfaces;
    let split = quiet.is_some();
    // The boundary's faces by their corners, to find them again after.
    let mut tags: IdMap<[usize; 3], u32> = mesh
        .boundary
        .iter()
        .map(|b| {
            let element = &mesh.elements[b.element];
            (
                key3([0, 1, 2].map(|k| element[TET10_FACES[b.local][k]])),
                b.face,
            )
        })
        .collect();
    let mut mids: IdMap<(usize, usize), usize> = IdMap::default();
    for element in &mesh.elements {
        for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
            let (a, b) = (element[*i], element[*j]);
            mids.insert((a.min(b), a.max(b)), element[4 + k]);
        }
    }
    let straight: Vec<bool> = (0..mesh.elements.len()).map(|e| !curved(mesh, e)).collect();
    let mut alive = vec![true; mesh.elements.len()];
    let mut added: Vec<[usize; 4]> = Vec::new();
    let mut flips = 0;
    let form_at = |nodes: &[Vec3], c: [usize; 4]| form(&c.map(|n| nodes[n]));
    let forms_at = |nodes: &[Vec3], list: &[[usize; 4]]| -> Vec<Form> {
        list.iter().map(|&c| form_at(nodes, c)).collect()
    };
    // Each element's shape as the pass begins, and the judge of its
    // flips: for the worst near the body's worst, for the mesh's mean above
    // it (mitcad#5950). By the smallest alone, a flip that raises the mean
    // but not the smallest was never made, and the mean stayed below the
    // reference's where the connectivity held it.
    let shapes = forms(mesh);
    let judge = Judge::new(&shapes, run.care);
    let better = |nodes: &[Vec3], old: &[[usize; 4]], new: &[[usize; 4]]| -> bool {
        judge.better(&forms_at(nodes, old), &forms_at(nodes, new))
    };
    // The elements that replace those round an edge `u`-`v` of the ring
    // `ring` (closed, or open with its ends joined): the triangulation best
    // by the first goal that makes them better ([`best_removal`]), filling
    // what the old ones did.
    let removal = |nodes: &[Vec3], old: &[[usize; 4]], ring: &[usize], u: usize, v: usize| {
        let volume = |c: &[usize; 4]| signed(&c.map(|n| nodes[n]));
        let old_volume: f64 = old.iter().map(volume).sum();
        judge
            .goals(Place::of(forms_at(nodes, old)).low.ratio)
            .into_iter()
            .find_map(|goal| {
                let (_, new) = best_removal(nodes, ring, u, v, goal)?;
                let new_volume: f64 = new.iter().map(volume).sum();
                ((new_volume - old_volume).abs() <= 1e-9 * old_volume.abs()
                    && better(nodes, old, &new))
                .then_some(new)
            })
    };
    let oriented = |nodes: &[Vec3], c: [usize; 4]| {
        if signed(&c.map(|n| nodes[n])) < 0.0 {
            [c[1], c[0], c[2], c[3]]
        } else {
            c
        }
    };
    // Two to five faces between the same two corners taken out, the
    // elements on their two sides becoming those round the line between the
    // corners (the multi-face removal of Klingner and Shewchuk, with two
    // faces the 4-4 flip; [`multi_face::removals`], mitcad#5950). First, as
    // it is the 2-3 flip's generalisation, and it lowers the element count.
    flips += multi_face::removals(
        mesh, &tags, &straight, &shapes, &judge, &mut alive, &mut added,
    );
    // Two elements across an interior face become three.
    let mut by_face: IdMap<[usize; 3], Vec<usize>> = IdMap::default();
    for (e, element) in mesh.elements.iter().enumerate() {
        if straight[e] {
            for face in TET10_FACES {
                let key = key3([0, 1, 2].map(|k| element[face[k]]));
                if !tags.contains_key(&key) {
                    by_face.entry(key).or_default().push(e);
                }
            }
        }
    }
    let mut faces: Vec<([usize; 3], usize, usize)> = by_face
        .into_iter()
        .filter_map(|(key, list)| match list[..] {
            [e, f] => Some((key, e, f)),
            _ => None,
        })
        .collect();
    faces.sort_unstable();
    for (key, e, f) in faces {
        if !alive[e] || !alive[f] {
            continue;
        }
        let apex = |x: usize| {
            mesh.elements[x][..4]
                .iter()
                .copied()
                .find(|n| !key.contains(n))
        };
        let (Some(a), Some(b)) = (apex(e), apex(f)) else {
            continue;
        };
        let old = [corners4(&mesh.elements[e]), corners4(&mesh.elements[f])];
        let new = [
            [a, b, key[0], key[1]],
            [a, b, key[1], key[2]],
            [a, b, key[2], key[0]],
        ]
        .map(|c| oriented(&mesh.nodes, c));
        // The line between the apexes through the face: the new elements
        // fill what the old ones did.
        let volume = |c: [usize; 4]| signed(&c.map(|n| mesh.nodes[n]));
        let old_volume = volume(old[0]) + volume(old[1]);
        let new_volume: f64 = new.iter().map(|&c| volume(c)).sum();
        if (new_volume - old_volume).abs() > 1e-9 * old_volume.abs() {
            continue;
        }
        if better(&mesh.nodes, &old, &new) {
            alive[e] = false;
            alive[f] = false;
            added.extend(new);
            flips += 1;
        }
    }
    // Three elements round an interior edge become two.
    let mut by_edge: IdMap<(usize, usize), Vec<usize>> = IdMap::default();
    for (e, element) in mesh.elements.iter().enumerate() {
        if straight[e] && alive[e] {
            for [i, j] in TET10_EDGES {
                let (a, b) = (element[i], element[j]);
                by_edge.entry((a.min(b), a.max(b))).or_default().push(e);
            }
        }
    }
    // Edges on the boundary stay.
    let mut boundary_edges: IdSet<(usize, usize)> = IdSet::default();
    for key in tags.keys() {
        for k in 0..3 {
            let (a, b) = (key[k], key[(k + 1) % 3]);
            boundary_edges.insert((a.min(b), a.max(b)));
        }
    }
    // The number of elements round each edge in the whole mesh.
    let mut round: IdMap<(usize, usize), usize> = IdMap::default();
    for element in &mesh.elements {
        for [i, j] in TET10_EDGES {
            let (a, b) = (element[i], element[j]);
            *round.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut edges: Vec<((usize, usize), Vec<usize>)> = by_edge
        .iter()
        .filter(|(edge, list)| {
            list.len() == 3 && round.get(edge) == Some(&3) && !boundary_edges.contains(edge)
        })
        .map(|(edge, list)| (*edge, list.clone()))
        .collect();
    edges.sort_unstable();
    for ((u, v), list) in edges {
        if list.iter().any(|&e| !alive[e]) {
            continue;
        }
        let mut ring: Vec<usize> = list
            .iter()
            .flat_map(|&e| mesh.elements[e][..4].iter().copied())
            .filter(|&n| n != u && n != v)
            .collect();
        ring.sort_unstable();
        ring.dedup();
        let [x, y, z] = ring[..] else { continue };
        let old: Vec<[usize; 4]> = list.iter().map(|&e| corners4(&mesh.elements[e])).collect();
        let new = [[x, y, z, u], [x, y, z, v]].map(|c| oriented(&mesh.nodes, c));
        // Both new elements on their own side of the new face.
        let volume = |c: [usize; 4]| signed(&c.map(|n| mesh.nodes[n]));
        let old_volume: f64 = old.iter().map(|&c| volume(c)).sum();
        let new_volume: f64 = new.iter().map(|&c| volume(c)).sum();
        if (new_volume - old_volume).abs() > 1e-9 * old_volume.abs() {
            continue;
        }
        if better(&mesh.nodes, &old, &new) {
            for &e in &list {
                alive[e] = false;
            }
            added.extend(new);
            flips += 1;
        }
    }
    // Four to seven elements round an interior edge become the best
    // triangulation of the ring of their other corners, each triangle with
    // either end of the edge (edge removal).
    let mut rings: Vec<((usize, usize), Vec<usize>)> = by_edge
        .iter()
        .filter(|(edge, list)| {
            (4..=MAX_RING).contains(&list.len())
                && round.get(edge) == Some(&list.len())
                && !boundary_edges.contains(edge)
        })
        .map(|(edge, list)| (*edge, list.clone()))
        .collect();
    rings.sort_unstable();
    for ((u, v), list) in rings {
        if list.iter().any(|&e| !alive[e]) {
            continue;
        }
        let Some(ring) = ring_round(mesh, &list, u, v) else {
            continue;
        };
        let old: Vec<[usize; 4]> = list.iter().map(|&e| corners4(&mesh.elements[e])).collect();
        if let Some(new) = removal(&mesh.nodes, &old, &ring, u, v) {
            for &e in &list {
                alive[e] = false;
            }
            added.extend(new);
            flips += 1;
        }
    }
    // Two to seven elements round an edge inside one plane face become the
    // best triangulation of the open ring of their other corners, closed by
    // the line between the far corners of the edge's two boundary
    // triangles: that line becomes the face's diagonal there instead of the
    // edge (the boundary edge removal of Klingner and Shewchuk; with two
    // elements, the 2-2 flip). The worst elements at corners, whose nodes
    // never move, are often held by such a diagonal (mitcad#5558). On a
    // plane the new boundary triangles cover what the old two did when the
    // quadrilateral is convex; when it is not, one new element turns over
    // and the triangulation is refused ([`best_removal`]).
    let planar = |f: u32| matches!(surfaces.get(f as usize), Some(FaceSurface::Plane { .. }));
    // Each boundary edge's triangles: their face and far corner.
    let mut sides_of: IdMap<(usize, usize), Vec<(u32, usize)>> = IdMap::default();
    for (key, &f) in &tags {
        for k in 0..3 {
            let (a, b) = (key[k], key[(k + 1) % 3]);
            sides_of
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push((f, key[(k + 2) % 3]));
        }
    }
    // Each edge with its elements, its face and the far corners of its two
    // triangles.
    type Side = ((usize, usize), Vec<usize>, u32, [usize; 2]);
    let mut sides: Vec<Side> = by_edge
        .iter()
        .filter_map(|(edge, list)| {
            if !(2..=MAX_RING).contains(&list.len()) || round.get(edge) != Some(&list.len()) {
                return None;
            }
            let [(f, a), (g, b)] = sides_of.get(edge)?[..] else {
                return None;
            };
            // The ring from the lower far corner: the map's order changes
            // from run to run, and a tie in the triangulation must not.
            (f == g && planar(f)).then(|| (*edge, list.clone(), f, [a.min(b), a.max(b)]))
        })
        .collect();
    sides.sort_unstable();
    let mut new_tags: Vec<([usize; 3], u32)> = Vec::new();
    for ((u, v), list, f, [a, b]) in sides {
        if list.iter().any(|&e| !alive[e]) {
            continue;
        }
        let Some(ring) = ring_open(mesh, &list, u, v, a, b) else {
            continue;
        };
        let old: Vec<[usize; 4]> = list.iter().map(|&e| corners4(&mesh.elements[e])).collect();
        if let Some(new) = removal(&mesh.nodes, &old, &ring, u, v) {
            for &e in &list {
                alive[e] = false;
            }
            added.extend(new);
            new_tags.push((key3([a, b, u]), f));
            new_tags.push((key3([a, b, v]), f));
            flips += 1;
        }
    }
    tags.extend(new_tags);
    // An element still below [`SPLIT_BELOW`] after the smoothing and the
    // flips, or one of the [`WORST_SPLITS`] worst below the floor over the
    // body's worst (a split makes more elements, mostly below the mean, and
    // above the floor only the mean counts): one of its edges split by a new
    // node, each element round the edge in two, the node placed for
    // the smallest sum of the new elements' inverse radius ratios
    // ([`settle_split`]), where it raises the smallest radius ratio round
    // the edge most (the vertex insertion of Klingner and Shewchuk, at an
    // edge). A flat element whose four corners lie on the boundary (across a
    // thin wall, at a corner) has no node that the smoothing may move and
    // often no flip that helps; the new node is one that moves
    // (mitcad#5558). An edge on the boundary is split too where the node can
    // stay on it (mitcad#5949): an edge inside one plane face, the node
    // moving in the face's plane and both boundary triangles split with the
    // edge, and an edge where two plane faces meet, the node moving along
    // their line. The worst elements of many bodies have all their bad edges
    // on the boundary, which the split inside the body never reached.
    let plane_normal = |f: u32| match surfaces.get(f as usize) {
        Some(FaceSurface::Plane { normal, .. }) => v3::unit(*normal),
        _ => None,
    };
    // The directions a split's node on the edge `u`-`v` may move in, and
    // the edge's boundary triangles (face, far corner); none for an edge on
    // the boundary whose node could leave it.
    type Directions = (Vec<Vec3>, Vec<(u32, usize)>);
    let split_directions = |nodes: &[Vec3], (u, v): (usize, usize)| -> Option<Directions> {
        if !boundary_edges.contains(&(u, v)) {
            return Some((AXES.to_vec(), Vec::new()));
        }
        let sides = sides_of.get(&(u, v))?;
        let [(f, _), (g, _)] = sides[..] else {
            return None;
        };
        if f == g {
            let n = plane_normal(f)?;
            let a = if n[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let s = v3::unit(v3::sub(a, v3::scale(n, v3::dot(a, n))))?;
            Some((vec![s, v3::cross(n, s)], sides.clone()))
        } else {
            plane_normal(f)?;
            plane_normal(g)?;
            let along = v3::unit(v3::sub(nodes[v], nodes[u]))?;
            Some((vec![along], sides.clone()))
        }
    };
    // Every element round each edge, curved ones too: an interior edge of
    // an element with a curved boundary face is split as well, its new
    // elements kept only when they are valid with the face's curved mid
    // nodes (FieldCraft's certified test). The worst elements of bodies with
    // many curved faces lay at them, which only straight elements' flips
    // and splits never reached (mitcad#5949: a largest dihedral angle of
    // 172° against the reference's 159°).
    let mut round_all: IdMap<(usize, usize), Vec<usize>> = IdMap::default();
    if split {
        for (e, element) in mesh.elements.iter().enumerate() {
            for [i, j] in TET10_EDGES {
                let (a, b) = (element[i], element[j]);
                round_all.entry((a.min(b), a.max(b))).or_default().push(e);
            }
        }
    }
    // A split's new elements with node `m` at `p`, as tet10 elements: the
    // mid nodes of the edges there are, the middle of the new ones.
    let split_valid = |nodes: &[Vec3], star: &[[usize; 4]], m: usize, p: Vec3| -> bool {
        let point_of = |n: usize| if n == m { p } else { nodes[n] };
        star.iter().all(|c| {
            let mut points = [[0.0; 3]; 10];
            for k in 0..4 {
                points[k] = point_of(c[k]);
            }
            for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                let (x, y) = (c[*i], c[*j]);
                points[4 + k] = match mids.get(&(x.min(y), x.max(y))) {
                    Some(&mid) if x != m && y != m => nodes[mid],
                    _ => v3::scale(v3::add(point_of(x), point_of(y)), 0.5),
                };
            }
            element_validity(ElementKind::Tet10, &points)
                .is_ok_and(|check| check.validity == Validity::Valid)
        })
    };
    let mut ranked: Vec<(f64, usize)> = (0..mesh.elements.len())
        .filter(|&e| split && alive[e])
        .map(|e| (shapes[e].ratio, e))
        .collect();
    ranked.sort_unstable_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
    let weak: Vec<usize> = ranked
        .iter()
        .enumerate()
        .take_while(|&(k, &(rr, _))| {
            rr < judge.floors.ratio && (rr < SPLIT_BELOW || k < WORST_SPLITS)
        })
        .map(|(_, &(_, e))| e)
        .collect();
    // What is round each weak element: one that had no edge worth
    // splitting in an earlier round, with the same round it, is left out.
    let round_weak = boundary::round_corners(mesh, &weak);
    let floors = judge.floors;
    let mut split_tags: Vec<([usize; 3], u32)> = Vec::new();
    for e in weak {
        if !alive[e] {
            continue;
        }
        let key = quiet::corners_key(&mesh.elements[e]);
        let signature = boundary::round_element(mesh, &round_weak, e);
        if quiet
            .as_ref()
            .is_some_and(|q| q.split.in_vain(&key, signature, floors))
        {
            continue;
        }
        // Whether every edge could be tried, none next to an element this
        // pass has replaced.
        let mut whole = true;
        let c = corners4(&mesh.elements[e]);
        // The best split's worst radius ratio, its node's place, the
        // elements it replaces, the new ones and the boundary triangles it
        // splits.
        type Split = (
            f64,
            Vec3,
            Vec<usize>,
            Vec<[usize; 4]>,
            (usize, usize),
            Vec<(u32, usize)>,
        );
        let mut best: Option<Split> = None;
        for [i, j] in TET10_EDGES {
            let edge = (c[i].min(c[j]), c[i].max(c[j]));
            let Some((directions, sides)) = split_directions(&mesh.nodes, edge) else {
                continue;
            };
            let Some(list) = round_all.get(&edge) else {
                continue;
            };
            if list.len() > MAX_SPLIT_RING {
                continue;
            }
            if list.iter().any(|&f| !alive[f]) {
                whole = false;
                continue;
            }
            // Round a boundary edge only straight elements: the boundary
            // triangles split with it must be flat.
            let curved_round = list.iter().any(|&f| !straight[f]);
            if curved_round && !sides.is_empty() {
                continue;
            }
            let before = Place::of(list.iter().map(|&f| shapes[f]));
            // Each element round the edge in two: the new node in place of
            // either end (its place given at `m`, past the nodes there are).
            let m = mesh.nodes.len();
            let star: Vec<[usize; 4]> = list
                .iter()
                .flat_map(|&f| {
                    let element = corners4(&mesh.elements[f]);
                    [edge.0, edge.1].map(|end| element.map(|n| if n == end { m } else { n }))
                })
                .collect();
            let start = v3::scale(v3::add(mesh.nodes[edge.0], mesh.nodes[edge.1]), 0.5);
            let Some((p, after)) = settle_split(&mesh.nodes, &star, m, start, &directions, &floors)
            else {
                continue;
            };
            if after.low.ratio > before.low.ratio + FLIP_GAIN
                && floors.keeps(&after, &before)
                && best.as_ref().is_none_or(|b| after.low.ratio > b.0)
                && (!curved_round || split_valid(&mesh.nodes, &star, m, p))
            {
                best = Some((after.low.ratio, p, list.clone(), star, edge, sides));
            }
        }
        if let Some((_, p, list, star, (u, v), sides)) = best {
            let m = mesh.nodes.len();
            mesh.nodes.push(p);
            for &f in &list {
                alive[f] = false;
            }
            added.extend(star);
            // The edge's boundary triangles, each in two at the new node.
            for (face, far) in sides {
                split_tags.push((key3([u, m, far]), face));
                split_tags.push((key3([m, v, far]), face));
            }
            flips += 1;
        } else if whole && let Some(quiet) = quiet.as_mut() {
            quiet.split.remember(key, signature, floors);
        }
    }
    tags.extend(split_tags);
    if flips == 0 {
        return 0;
    }
    let mut elements: Vec<[usize; 10]> = mesh
        .elements
        .iter()
        .zip(&alive)
        .filter(|(_, a)| **a)
        .map(|(e, _)| *e)
        .collect();
    for c in added {
        let mut element = [0usize; 10];
        element[..4].copy_from_slice(&c);
        for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
            let (a, b) = (c[*i], c[*j]);
            element[4 + k] = *mids.entry((a.min(b), a.max(b))).or_insert_with(|| {
                mesh.nodes
                    .push(v3::scale(v3::add(mesh.nodes[a], mesh.nodes[b]), 0.5));
                mesh.nodes.len() - 1
            });
        }
        elements.push(element);
    }
    mesh.elements = elements;
    mesh.boundary = mesh
        .elements
        .iter()
        .enumerate()
        .flat_map(|(e, element)| {
            let tags = &tags;
            TET10_FACES
                .iter()
                .enumerate()
                .filter_map(move |(local, face)| {
                    tags.get(&key3([0, 1, 2].map(|k| element[face[k]])))
                        .map(|&face| BoundaryTriangle {
                            element: e,
                            local,
                            face,
                        })
                })
        })
        .collect();
    flips
}

fn corners4(element: &[usize; 10]) -> [usize; 4] {
    [element[0], element[1], element[2], element[3]]
}

/// The most elements round an edge that edge removal replaces: a ring of
/// seven becomes ten elements; Klingner and Shewchuk find larger rings
/// rarely worth their cost.
pub const MAX_RING: usize = 7;

/// An element whose radius ratio is below this after the smoothing and the
/// flips has an edge split where that helps ([`flip_and_split`]). The reference
/// meshes' worst elements (mitcad#1335 section 16) are mostly above 0.2,
/// but their share of elements under 0.3 is one of the comparison's checks.
/// At 0.2 the elements between 0.2 and 0.3 were left to moves and flips
/// alone, and some bodies kept a few more of them than the reference
/// (models-48880139, parts-e57f3bb9 at 0.298; mitcad#5949).
pub const SPLIT_BELOW: f64 = 0.3;

/// The mesh's worst elements whose edges are split where that helps,
/// whatever their radius ratio ([`flip_and_split`]): a body whose worst element is
/// above [`SPLIT_BELOW`] may still be worse than the reference there
/// (design-08b70d3a at 0.4998 against 0.524; mitcad#5949).
pub const WORST_SPLITS: usize = 16;

/// The directions a split's node moves in inside the body.
const AXES: [Vec3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// The most elements round an edge that is split.
const MAX_SPLIT_RING: usize = 12;

/// Steepest descent steps that place a split's node.
const SPLIT_STEPS: usize = 12;

/// Where the node `m` of a split goes: from `start`, steps of steepest
/// descent of the sum of the inverse radius ratios of `star` (elements of
/// `nodes` and `m`) with a backtracking line search, as [`smooth`] moves a
/// node inside the body, each step kept only when the worst element does
/// not get worse and `floors` keep the rest; with the new elements'
/// measures there. The node moves along
/// `directions` only (unit vectors: the three axes inside the body, two in
/// a plane face's plane, one along the line two plane faces meet in, so a
/// node on the boundary stays on it, mitcad#5949). None when an element is
/// flat or turned over at the start.
fn settle_split(
    nodes: &[Vec3],
    star: &[[usize; 4]],
    m: usize,
    start: Vec3,
    directions: &[Vec3],
    floors: &Floors,
) -> Option<(Vec3, Place)> {
    let at = |n: usize, p: Vec3| if n == m { p } else { nodes[n] };
    let energy = |p: Vec3| -> Option<(f64, Place)> {
        let (mut sum, mut there) = (0.0, Place::of([]));
        for c in star {
            let shape = form(&c.map(|n| at(n, p)));
            if shape.ratio.is_nan() || shape.ratio <= 1e-9 {
                return None;
            }
            sum += 1.0 / shape.ratio;
            there.add(shape);
        }
        Some((sum, there))
    };
    let mean_edge = {
        let (mut s, mut count) = (0.0, 0usize);
        for c in star {
            for [i, j] in TET10_EDGES {
                s += v3::distance(at(c[i], start), at(c[j], start));
                count += 1;
            }
        }
        s / count.max(1) as f64
    };
    if !(mean_edge > 0.0 && mean_edge.is_finite()) {
        return None;
    }
    let h = DIFFERENCE * mean_edge;
    let (mut p, (mut e0, mut now)) = (start, energy(start)?);
    for _ in 0..SPLIT_STEPS {
        let mut g = [0.0; 3];
        for &d in directions {
            let (Some((ep, _)), Some((em, _))) = (
                energy(v3::add_scaled(p, d, h)),
                energy(v3::add_scaled(p, d, -h)),
            ) else {
                return Some((p, now));
            };
            g = v3::add_scaled(g, d, (ep - em) / (2.0 * h));
        }
        let length = v3::norm(g);
        if length.is_nan() || length <= 0.0 {
            break;
        }
        let mut step = 0.2 * mean_edge / length;
        let mut taken = false;
        for _ in 0..HALVINGS {
            let q = v3::add_scaled(p, g, -step);
            if let Some((e1, new)) = energy(q)
                && e1 < e0
                && new.low.ratio >= now.low.ratio.min(GOOD)
                && floors.keeps(&new, &now)
            {
                (p, e0, now) = (q, e1, new);
                taken = true;
                break;
            }
            step *= 0.5;
        }
        if !taken {
            break;
        }
    }
    Some((p, now))
}

/// The corners of elements `list` other than `u` and `v`, in their order
/// round the edge `u`–`v`; none when the elements do not close one ring
/// round it.
fn ring_round(mesh: &VolumeMesh, list: &[usize], u: usize, v: usize) -> Option<Vec<usize>> {
    let mut links: Vec<[usize; 2]> = Vec::with_capacity(list.len());
    for &e in list {
        let others: Vec<usize> = mesh.elements.get(e)?[..4]
            .iter()
            .copied()
            .filter(|&n| n != u && n != v)
            .collect();
        let [a, b] = others[..] else {
            return None;
        };
        links.push([a, b]);
    }
    let first = *links.first()?;
    let mut used = vec![false; links.len()];
    used[0] = true;
    let mut ring = vec![first[0], first[1]];
    while ring.len() < links.len() {
        let last = *ring.last()?;
        let (i, link) = links
            .iter()
            .enumerate()
            .find(|(i, link)| !used[*i] && link.contains(&last))?;
        used[i] = true;
        ring.push(if link[0] == last { link[1] } else { link[0] });
    }
    // The one link left closes the ring.
    let (start, end) = (ring[0], *ring.last()?);
    let (_, closing) = links.iter().enumerate().find(|(i, _)| !used[*i])?;
    if !(closing.contains(&start) && closing.contains(&end)) {
        return None;
    }
    let mut distinct = ring.clone();
    distinct.sort_unstable();
    distinct.dedup();
    (distinct.len() == ring.len()).then_some(ring)
}

/// The corners of elements `list` other than `u` and `v`, in their order
/// round the edge `u`–`v` from `first` to `last` (the far corners of the
/// edge's two boundary triangles); none when the elements do not make one
/// open ring between them.
fn ring_open(
    mesh: &VolumeMesh,
    list: &[usize],
    u: usize,
    v: usize,
    first: usize,
    last: usize,
) -> Option<Vec<usize>> {
    let mut links: Vec<[usize; 2]> = Vec::with_capacity(list.len());
    for &e in list {
        let others: Vec<usize> = mesh.elements.get(e)?[..4]
            .iter()
            .copied()
            .filter(|&n| n != u && n != v)
            .collect();
        let [a, b] = others[..] else {
            return None;
        };
        links.push([a, b]);
    }
    let mut used = vec![false; links.len()];
    let mut ring = vec![first];
    while ring.len() <= links.len() {
        let at = *ring.last()?;
        let (i, link) = links
            .iter()
            .enumerate()
            .find(|(i, link)| !used[*i] && link.contains(&at))?;
        used[i] = true;
        ring.push(if link[0] == at { link[1] } else { link[0] });
    }
    let mut distinct = ring.clone();
    distinct.sort_unstable();
    distinct.dedup();
    (ring.last() == Some(&last) && distinct.len() == ring.len()).then_some(ring)
}

/// The triangulation of the ring `w` round the edge `u`–`v` whose elements
/// (each triangle with `u` and with `v`) are the best by `goal` (the
/// largest smallest radius ratio, or the largest sum with none below its
/// floor, mitcad#5950), found by Klincsek's dynamic programme over the
/// ring's chords (G. T. Klincsek, *Minimal triangulations of polygonal
/// domains*, Annals of Discrete Mathematics 9:121–123, 1980; as edge removal
/// in J. R. Shewchuk, *Two discrete optimization algorithms for the topological
/// improvement of tetrahedral meshes*, 2002): that value and the elements,
/// positively oriented; none when no triangulation has only elements on
/// the ring's own side (each triangle's elements turned the way the ring's
/// fan's volume is).
fn best_removal(
    nodes: &[Vec3],
    w: &[usize],
    u: usize,
    v: usize,
    goal: Goal,
) -> Option<(f64, Vec<[usize; 4]>)> {
    let n = w.len();
    if n < 3 {
        return None;
    }
    let at = |i: usize| nodes[w[i]];
    let (pu, pv) = (*nodes.get(u)?, *nodes.get(v)?);
    // The closed surface of the triangles round u and round v: its volume's
    // sign is the way every element of a valid triangulation turns.
    let mut turn = 0.0;
    for i in 1..n - 1 {
        turn += signed(&[at(0), at(i), at(i + 1), pu]) + signed(&[at(i + 1), at(i), at(0), pv]);
    }
    if turn == 0.0 || !turn.is_finite() {
        return None;
    }
    let elements = |i: usize, j: usize, k: usize| -> [[usize; 4]; 2] {
        let (a, b) = ([w[i], w[j], w[k], u], [w[k], w[j], w[i], v]);
        if turn > 0.0 {
            [a, b]
        } else {
            [[a[1], a[0], a[2], a[3]], [b[1], b[0], b[2], b[3]]]
        }
    };
    let quality = |i: usize, j: usize, k: usize| {
        goal.value(&elements(i, j, k).map(|c| radius_ratio(&c.map(|x| nodes[x]))))
    };
    // best[i][j]: the triangulation of the ring from i to j closed by the
    // chord i–j; a side of the ring needs none.
    let mut best = vec![vec![goal.nothing(); n]; n];
    let mut split = vec![vec![usize::MAX; n]; n];
    for gap in 2..n {
        for i in 0..n - gap {
            let j = i + gap;
            let mut value = f64::NEG_INFINITY;
            let mut choice = usize::MAX;
            for k in i + 1..j {
                let q = goal.join(quality(i, k, j), goal.join(best[i][k], best[k][j]));
                if q > value {
                    value = q;
                    choice = k;
                }
            }
            best[i][j] = value;
            split[i][j] = choice;
        }
    }
    let result = best[0][n - 1];
    if result.is_nan() || result <= 0.0 {
        return None;
    }
    let mut out = Vec::with_capacity(2 * (n - 2));
    let mut pending = vec![(0, n - 1)];
    while let Some((i, j)) = pending.pop() {
        if j < i + 2 {
            continue;
        }
        let k = split[i][j];
        if k == usize::MAX {
            return None;
        }
        out.extend(elements(i, k, j));
        pending.push((i, k));
        pending.push((k, j));
    }
    Some((result, out))
}

/// Drops the nodes no element uses any more.
fn compact(mesh: &mut VolumeMesh) {
    let mut used = vec![false; mesh.nodes.len()];
    for element in &mesh.elements {
        for &n in element {
            used[n] = true;
        }
    }
    let mut new_index = vec![usize::MAX; mesh.nodes.len()];
    let mut nodes = Vec::new();
    for (n, p) in mesh.nodes.iter().enumerate() {
        if used[n] {
            new_index[n] = nodes.len();
            nodes.push(*p);
        }
    }
    mesh.nodes = nodes;
    for element in &mut mesh.elements {
        for n in element.iter_mut() {
            *n = new_index[*n];
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{
        AXES, Care, Floors, Goal, Pass, Place, Quiet, Run, best_removal, flip, form, forms, kept,
        kept_with_care, key3, radius_ratio, ring_round, settle_split, signed,
    };
    use crate::surface::FaceSurface;
    use crate::volume::{BoundaryTriangle, MeshControl, MeshError, VolumeMesh};
    use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
    use mitcad_vec3 as v3;

    /// The straight tet10 mesh of the corners `tets` of `nodes`, each turned
    /// the right way, a mid node at the middle of each edge; no boundary.
    pub(super) fn straight_mesh(mut nodes: Vec<v3::Vec3>, tets: &[[usize; 4]]) -> VolumeMesh {
        let mut mids: HashMap<(usize, usize), usize> = HashMap::new();
        let mut elements = Vec::with_capacity(tets.len());
        for &c in tets {
            let c = if signed(&c.map(|x| nodes[x])) < 0.0 {
                [c[1], c[0], c[2], c[3]]
            } else {
                c
            };
            let mut element = [0usize; 10];
            element[..4].copy_from_slice(&c);
            for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                let (a, b) = (c[*i].min(c[*j]), c[*i].max(c[*j]));
                element[4 + k] = *mids.entry((a, b)).or_insert_with(|| {
                    nodes.push(v3::scale(v3::add(nodes[a], nodes[b]), 0.5));
                    nodes.len() - 1
                });
            }
            elements.push(element);
        }
        VolumeMesh {
            nodes,
            elements,
            boundary: Vec::new(),
            size: 1.0,
            straightened: 0,
            unsnapped: 0,
            notes: Vec::new(),
        }
    }

    /// `n` elements round the edge from (0, 0, h) to (0, 0, -h), their
    /// other corners a ring of radius 1, listed backwards.
    fn ring_mesh(n: usize, h: f64) -> VolumeMesh {
        let mut nodes: Vec<[f64; 3]> = (0..n)
            .map(|i| {
                let a = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
                [a.cos(), a.sin(), 0.0]
            })
            .collect();
        nodes.push([0.0, 0.0, h]);
        nodes.push([0.0, 0.0, -h]);
        let (u, v) = (n, n + 1);
        let elements = (0..n)
            .rev()
            .map(|i| {
                let c = [i, (i + 1) % n, u, v];
                let c = if signed(&c.map(|x| nodes[x])) < 0.0 {
                    [c[1], c[0], c[2], c[3]]
                } else {
                    c
                };
                [c[0], c[1], c[2], c[3], 0, 0, 0, 0, 0, 0]
            })
            .collect();
        VolumeMesh {
            nodes,
            elements,
            boundary: Vec::new(),
            size: 1.0,
            straightened: 0,
            unsnapped: 0,
            notes: Vec::new(),
        }
    }

    fn worst(mesh: &VolumeMesh) -> f64 {
        mesh.elements
            .iter()
            .map(|e| radius_ratio(&[e[0], e[1], e[2], e[3]].map(|x| mesh.nodes[x])))
            .fold(f64::INFINITY, f64::min)
    }

    /// A pass that leaves the mesh worse is undone, with or without care for
    /// the mean; one that leaves it better stays.
    #[test]
    fn a_pass_that_makes_the_mesh_worse_is_undone() {
        // The ring's ends from their height to `h`.
        fn ends_to(mesh: &mut VolumeMesh, h: f64) -> Result<(usize, usize), MeshError> {
            mesh.nodes[5][2] = h;
            mesh.nodes[6][2] = -h;
            Ok((0, 2))
        }
        let control = MeshControl::new();
        let run = Run {
            surfaces: &[],
            reference: None,
            control: &control,
            care: Care::Usual,
        };
        let mut quiet = Quiet::default();
        let start = ring_mesh(5, 1.0);
        let mut mesh = start.clone();
        let farther: Pass = |mesh, _, _| ends_to(mesh, 2.0);
        assert_eq!(kept(&mut mesh, &run, &mut quiet, farther), Ok(None));
        assert_eq!(mesh, start);
        let done = kept_with_care(&mut mesh, &run, &mut quiet, farther);
        assert_eq!(done, Ok((0, 0)));
        assert_eq!(mesh, start);

        let mut mesh = ring_mesh(5, 2.0);
        let nearer: Pass = |mesh, _, _| ends_to(mesh, 1.0);
        let done = kept_with_care(&mut mesh, &run, &mut quiet, nearer);
        assert_eq!(done, Ok((0, 2)));
        assert_eq!(mesh, start);
    }

    /// The ring's corners come in their order round the edge, whatever
    /// order the elements are listed in; a ring with an element missing is
    /// none.
    #[test]
    fn the_corners_round_an_edge_come_in_order() {
        let mesh = ring_mesh(5, 2.0);
        let list: Vec<usize> = (0..5).collect();
        let ring = ring_round(&mesh, &list, 5, 6).expect("a ring");
        assert_eq!(ring.len(), 5);
        for k in 0..5 {
            let (a, b) = (ring[k], ring[(k + 1) % 5]);
            assert!((a + 1) % 5 == b || (b + 1) % 5 == a, "{ring:?}");
        }
        assert!(ring_round(&mesh, &list[..4], 5, 6).is_none());
    }

    /// Five long elements round a long edge (worst radius ratio 0.32)
    /// become six round no edge, their worst 0.62; round a short edge
    /// (0.81) the best triangulation is worse, so it is not an improvement.
    #[test]
    fn edge_removal_replaces_long_elements_round_a_long_edge() {
        let mesh = ring_mesh(5, 2.0);
        let before = worst(&mesh);
        assert!(before < 0.35, "{before}");
        let ring = ring_round(&mesh, &(0..5).collect::<Vec<_>>(), 5, 6).expect("a ring");
        let (after, new) =
            best_removal(&mesh.nodes, &ring, 5, 6, Goal::Worst).expect("a triangulation");
        assert_eq!(new.len(), 6);
        assert!(after > 0.6, "{after}");
        let volume = |c: &[usize; 4]| signed(&c.map(|x| mesh.nodes[x]));
        assert!(new.iter().all(|c| volume(c) > 0.0));
        let old: f64 = mesh
            .elements
            .iter()
            .map(|e| volume(&[e[0], e[1], e[2], e[3]]))
            .sum();
        let replaced: f64 = new.iter().map(volume).sum();
        assert!((old - replaced).abs() < 1e-12 * old, "{old} {replaced}");

        let short = ring_mesh(5, 1.0);
        let ring = ring_round(&short, &(0..5).collect::<Vec<_>>(), 5, 6).expect("a ring");
        let (after, _) =
            best_removal(&short.nodes, &ring, 5, 6, Goal::Worst).expect("a triangulation");
        assert!(after < worst(&short), "{after}");
    }

    /// Of the five triangulations of an uneven ring of five, the one with
    /// the largest smallest radius ratio (0.618) has a mean of 0.703, the
    /// one chosen for the mean 0.802 with its smallest at 0.594: judged by
    /// the smallest alone, edge removal gave a tenth of the mean away
    /// (mitcad#5950). With a floor above 0.594 the first is the one left.
    #[test]
    fn a_ring_is_triangulated_for_the_mean_above_the_floor() {
        let nodes: Vec<[f64; 3]> = vec![
            [0.8, 0.0, -0.2],
            [0.1, 1.0, 0.2],
            [-0.6, 0.5, -0.1],
            [-0.9, -0.8, 0.1],
            [0.0, -0.9, -0.2],
            [0.0, 0.0, 1.2],
            [0.0, 0.0, -1.2],
        ];
        let choose = |goal: Goal| -> (f64, f64) {
            let (_, new) = best_removal(&nodes, &[0, 1, 2, 3, 4], 5, 6, goal).expect("elements");
            assert_eq!(new.len(), 6);
            let ratios: Vec<f64> = new
                .iter()
                .map(|c| radius_ratio(&c.map(|x| nodes[x])))
                .collect();
            (
                ratios.iter().copied().fold(f64::INFINITY, f64::min),
                ratios.iter().sum::<f64>() / 6.0,
            )
        };
        let close = |(low, mean): (f64, f64), (l, m): (f64, f64)| {
            assert!(
                (low - l).abs() < 1e-3 && (mean - m).abs() < 1e-3,
                "{low} {mean}"
            );
        };
        close(choose(Goal::Worst), (0.618, 0.7028));
        close(choose(Goal::Mean { floor: 0.5 }), (0.5943, 0.8022));
        close(choose(Goal::Mean { floor: 0.6 }), (0.618, 0.7028));
        assert!(best_removal(&nodes, &[0, 1, 2, 3, 4], 5, 6, Goal::Mean { floor: 0.7 }).is_none());
    }

    /// Five long elements round a long edge (worst radius ratio 0.32) split
    /// at the edge: ten elements round the new node, which stays at the
    /// middle by symmetry, all turned the right way and better than before;
    /// a start where an element is turned over is refused.
    #[test]
    fn a_split_long_edge_makes_better_elements_round_its_new_node() {
        let mesh = ring_mesh(5, 2.0);
        let before = worst(&mesh);
        let m = mesh.nodes.len();
        let star: Vec<[usize; 4]> = mesh
            .elements
            .iter()
            .flat_map(|e| {
                let c = [e[0], e[1], e[2], e[3]];
                [5, 6].map(|end| c.map(|n| if n == end { m } else { n }))
            })
            .collect();
        assert_eq!(star.len(), 10);
        let floors = Floors::of(&Place::of(forms(&mesh)), Care::Usual);
        let (p, after) =
            settle_split(&mesh.nodes, &star, m, [0.0, 0.0, 0.0], &AXES, &floors).expect("a place");
        assert!(after.low.ratio > before, "{before} {after:?}");
        assert!(v3::norm(p) < 1e-6, "{p:?}");
        let at = |n: usize| if n == m { p } else { mesh.nodes[n] };
        assert!(star.iter().all(|c| signed(&c.map(at)) > 0.0));
        assert!(settle_split(&mesh.nodes, &star, m, [0.0, 0.0, 3.0], &AXES, &floors).is_none());
    }

    /// Two straight tet10 elements on the plane z = 0 round the
    /// quadrilateral's diagonal from (-l, 0, 0) to (l, 0, 0), the other
    /// corners (0, ∓w, 0), the apex (0, 0, 1): every face a boundary face,
    /// the two on the plane of face 0, the four others of faces 1 to 4, all
    /// plane faces.
    fn on_a_plane(l: f64, w: f64) -> (VolumeMesh, Vec<FaceSurface>) {
        let mut nodes: Vec<[f64; 3]> = vec![
            [-l, 0.0, 0.0],
            [l, 0.0, 0.0],
            [0.0, -w, 0.0],
            [0.0, w, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let mut elements = Vec::new();
        for c in [[0, 1, 2, 4], [0, 1, 4, 3]] {
            let c = if signed(&c.map(|x| nodes[x])) < 0.0 {
                [c[1], c[0], c[2], c[3]]
            } else {
                c
            };
            let mut element = [0usize; 10];
            element[..4].copy_from_slice(&c);
            for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                let (a, b) = (nodes[c[*i]], nodes[c[*j]]);
                nodes.push([0, 1, 2].map(|d| 0.5 * (a[d] + b[d])));
                element[4 + k] = nodes.len() - 1;
            }
            elements.push(element);
        }
        let tags: HashMap<[usize; 3], u32> = [
            ([0, 1, 2], 0),
            ([0, 1, 3], 0),
            ([0, 2, 4], 1),
            ([1, 2, 4], 2),
            ([0, 3, 4], 3),
            ([1, 3, 4], 4),
        ]
        .into_iter()
        .collect();
        let mut boundary = Vec::new();
        for (e, element) in elements.iter().enumerate() {
            for (local, face) in TET10_FACES.iter().enumerate() {
                if let Some(&face) = tags.get(&key3([0, 1, 2].map(|k| element[face[k]]))) {
                    boundary.push(BoundaryTriangle {
                        element: e,
                        local,
                        face,
                    });
                }
            }
        }
        let plane = |point: [f64; 3], normal: [f64; 3]| FaceSurface::Plane { point, normal };
        let surfaces = vec![
            plane([0.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
            plane([0.0, 0.0, 1.0], [-w, -l, l * w]),
            plane([0.0, 0.0, 1.0], [w, -l, l * w]),
            plane([0.0, 0.0, 1.0], [-w, l, l * w]),
            plane([0.0, 0.0, 1.0], [w, l, l * w]),
        ];
        let mesh = VolumeMesh {
            nodes,
            elements,
            boundary,
            size: 1.0,
            straightened: 0,
            unsnapped: 0,
            notes: Vec::new(),
        };
        (mesh, surfaces)
    }

    /// The faces of the boundary by their corners and face.
    fn boundary_faces(mesh: &VolumeMesh) -> Vec<([usize; 3], u32)> {
        let mut faces: Vec<([usize; 3], u32)> = mesh
            .boundary
            .iter()
            .map(|b| {
                let element = &mesh.elements[b.element];
                (
                    key3([0, 1, 2].map(|k| element[TET10_FACES[b.local][k]])),
                    b.face,
                )
            })
            .collect();
        faces.sort_unstable();
        faces
    }

    /// Two elements on a plane face round its quadrilateral's long diagonal
    /// (worst radius ratio 0.29) are turned round the short one (0.80):
    /// the face keeps two triangles, now on the other diagonal, the
    /// boundary otherwise as it was, the volume the same and every edge's
    /// mid node at its middle. Round the short diagonal nothing is turned.
    #[test]
    fn an_edge_inside_a_plane_face_is_turned_to_the_other_diagonal() {
        let (mut mesh, surfaces) = on_a_plane(2.0, 1.0);
        let before = worst(&mesh);
        assert!(before < 0.3, "{before}");
        let volume = |mesh: &VolumeMesh| -> f64 {
            mesh.elements
                .iter()
                .map(|e| signed(&[e[0], e[1], e[2], e[3]].map(|x| mesh.nodes[x])))
                .sum()
        };
        let old_volume = volume(&mesh);
        assert_eq!(flip(&mut mesh, &surfaces, false), 1);
        assert_eq!(mesh.elements.len(), 2);
        let after = worst(&mesh);
        assert!(after > 0.79, "{after}");
        assert!((volume(&mesh) - old_volume).abs() < 1e-12 * old_volume);
        let faces = boundary_faces(&mesh);
        let expected: Vec<([usize; 3], u32)> = vec![
            ([0, 2, 3], 0),
            ([0, 2, 4], 1),
            ([0, 3, 4], 3),
            ([1, 2, 3], 0),
            ([1, 2, 4], 2),
            ([1, 3, 4], 4),
        ];
        assert_eq!(faces, expected);
        for element in &mesh.elements {
            for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                let (a, b) = (mesh.nodes[element[*i]], mesh.nodes[element[*j]]);
                let middle = [0, 1, 2].map(|d| 0.5 * (a[d] + b[d]));
                assert_eq!(mesh.nodes[element[4 + k]], middle);
            }
        }

        let (mut short, surfaces) = on_a_plane(1.0, 2.0);
        assert_eq!(flip(&mut short, &surfaces, false), 0);
    }

    /// Two straight tet10 elements across the triangle (0, 0, 0), (1, 0, 0),
    /// (0.5, √3/2, 0), radius ratios 0.547 and 0.718: the three round the
    /// line between their apexes have a smaller smallest one (0.540) but a
    /// higher mean (0.655 against 0.633), so they replace the two
    /// (mitcad#5950); by the smallest alone they did not. A poorer element
    /// apart from them (0.342) is the body's worst, by its dihedral angles
    /// too (their smallest sine 0.355 of a regular one's, the flip's 0.495),
    /// which the flip leaves.
    #[test]
    fn a_flip_that_keeps_the_worst_above_the_floor_is_made_for_the_mean() {
        let h = 3f64.sqrt() / 6.0;
        let corners: [[f64; 3]; 9] = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.5, 3f64.sqrt() / 2.0, 0.0],
            [0.3, h - 0.1, 0.3],
            [0.5, h, -0.4],
            [10.0, 0.0, 0.0],
            [11.0, 0.0, 0.0],
            [10.5, 0.9, 0.0],
            [11.4, 0.2, 0.4],
        ];
        let mut nodes: Vec<[f64; 3]> = corners.to_vec();
        let mut elements = Vec::new();
        for c in [[0, 1, 2, 3], [0, 1, 2, 4], [5, 6, 7, 8]] {
            let c = if signed(&c.map(|x| nodes[x])) < 0.0 {
                [c[1], c[0], c[2], c[3]]
            } else {
                c
            };
            let mut element = [0usize; 10];
            element[..4].copy_from_slice(&c);
            for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
                let (a, b) = (nodes[c[*i]], nodes[c[*j]]);
                nodes.push([0, 1, 2].map(|d| 0.5 * (a[d] + b[d])));
                element[4 + k] = nodes.len() - 1;
            }
            elements.push(element);
        }
        let tags: HashMap<[usize; 3], u32> = [
            ([0, 1, 3], 0),
            ([1, 2, 3], 1),
            ([0, 2, 3], 2),
            ([0, 1, 4], 3),
            ([1, 2, 4], 4),
            ([0, 2, 4], 5),
        ]
        .into_iter()
        .collect();
        let mut boundary = Vec::new();
        for (e, element) in elements.iter().enumerate() {
            for (local, face) in TET10_FACES.iter().enumerate() {
                if let Some(&face) = tags.get(&key3([0, 1, 2].map(|k| element[face[k]]))) {
                    boundary.push(BoundaryTriangle {
                        element: e,
                        local,
                        face,
                    });
                }
            }
        }
        let surfaces: Vec<FaceSurface> = (0..6)
            .map(|_| FaceSurface::Plane {
                point: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
            })
            .collect();
        let mut mesh = VolumeMesh {
            nodes,
            elements,
            boundary,
            size: 1.0,
            straightened: 0,
            unsnapped: 0,
            notes: Vec::new(),
        };
        // The radius ratios of the elements at the triangle, in order.
        let ratios = |mesh: &VolumeMesh| -> Vec<f64> {
            let mut ratios: Vec<f64> = mesh
                .elements
                .iter()
                .filter(|e| e[..4].iter().all(|&n| n < 5))
                .map(|e| radius_ratio(&[e[0], e[1], e[2], e[3]].map(|x| mesh.nodes[x])))
                .collect();
            ratios.sort_unstable_by(f64::total_cmp);
            ratios
        };
        let mean = |r: &[f64]| r.iter().sum::<f64>() / r.len() as f64;
        let before = ratios(&mesh);
        assert!((before[0] - 0.5467).abs() < 1e-3, "{before:?}");
        assert!((worst(&mesh) - 0.3418).abs() < 1e-3, "{}", worst(&mesh));
        assert_eq!(flip(&mut mesh, &surfaces, false), 1);
        let after = ratios(&mesh);
        assert_eq!(after.len(), 3, "{after:?}");
        assert!((after[0] - 0.5397).abs() < 1e-3, "{after:?}");
        assert!(mean(&after) > mean(&before) + 0.02, "{before:?} {after:?}");
        assert_eq!(mesh.elements.len(), 4);
        assert_eq!(boundary_faces(&mesh).len(), 6);
    }

    /// One straight tet10 element, every face a plane face of its own, its
    /// edge from (0, 0, 0) to (4, 0, 0) twice as long as the others (radius
    /// ratio 0.35, above the split's threshold but the mesh's worst): that
    /// edge, on the line where faces 0 and 1 meet, is split by a node on
    /// the line (mitcad#5949), at its middle by symmetry; each half has a
    /// radius ratio of 0.66, and both boundary triangles along the edge are
    /// split with it. Without the splits nothing is done.
    #[test]
    fn a_boundary_edge_between_two_planes_is_split_on_their_line() {
        let corners: [[f64; 3]; 4] = [
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
            [2.0, 0.5, 1.0],
        ];
        let c = if signed(&corners) < 0.0 {
            [1, 0, 2, 3]
        } else {
            [0, 1, 2, 3]
        };
        let mut nodes: Vec<[f64; 3]> = corners.to_vec();
        let mut element = [0usize; 10];
        element[..4].copy_from_slice(&c);
        for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
            let (a, b) = (nodes[c[*i]], nodes[c[*j]]);
            nodes.push([0, 1, 2].map(|d| 0.5 * (a[d] + b[d])));
            element[4 + k] = nodes.len() - 1;
        }
        let tags: HashMap<[usize; 3], u32> = [
            ([0, 1, 2], 0),
            ([0, 1, 3], 1),
            ([0, 2, 3], 2),
            ([1, 2, 3], 3),
        ]
        .into_iter()
        .collect();
        let boundary = TET10_FACES
            .iter()
            .enumerate()
            .filter_map(|(local, face)| {
                tags.get(&key3([0, 1, 2].map(|k| element[face[k]])))
                    .map(|&face| BoundaryTriangle {
                        element: 0,
                        local,
                        face,
                    })
            })
            .collect();
        let plane = |point: [f64; 3], normal: [f64; 3]| FaceSurface::Plane { point, normal };
        let surfaces = vec![
            plane([0.0; 3], [0.0, 0.0, -1.0]),
            plane([0.0; 3], [0.0, -4.0, 2.0]),
            plane([0.0; 3], [1.0, -2.0, -1.0]),
            plane([4.0, 0.0, 0.0], [1.0, 2.0, 1.0]),
        ];
        let mesh = VolumeMesh {
            nodes,
            elements: vec![element],
            boundary,
            size: 2.0,
            straightened: 0,
            unsnapped: 0,
            notes: Vec::new(),
        };
        let before = worst(&mesh);
        assert!((before - 0.348).abs() < 1e-3, "{before}");
        let mut unsplit = mesh.clone();
        assert_eq!(flip(&mut unsplit, &surfaces, false), 0);

        let mut mesh = mesh;
        assert_eq!(flip(&mut mesh, &surfaces, true), 1);
        assert_eq!(mesh.elements.len(), 2);
        let after = worst(&mesh);
        assert!(after > 0.66, "{after}");
        // The new node: the first one past the element's, on the line.
        let m = 10;
        assert!(
            v3::distance(mesh.nodes[m], [2.0, 0.0, 0.0]) < 1e-9,
            "{:?}",
            mesh.nodes[m]
        );
        let expected: Vec<([usize; 3], u32)> = vec![
            ([0, 2, 3], 2),
            ([0, 2, m], 0),
            ([0, 3, m], 1),
            ([1, 2, 3], 3),
            ([1, 2, m], 0),
            ([1, 3, m], 1),
        ];
        assert_eq!(boundary_faces(&mesh), expected);
    }

    #[test]
    fn a_regular_tetrahedron_has_a_radius_ratio_of_one() {
        let s = 1.0 / 2f64.sqrt();
        let x = [
            [1.0, 0.0, -s],
            [-1.0, 0.0, -s],
            [0.0, 1.0, s],
            [0.0, -1.0, s],
        ];
        // Positively oriented either way round.
        let x = if radius_ratio(&x) > 0.0 {
            x
        } else {
            [x[1], x[0], x[2], x[3]]
        };
        assert!((radius_ratio(&x) - 1.0).abs() < 1e-12);
        assert!((form(&x).sharp - 1.0).abs() < 1e-12);
    }

    /// The corner of a cube cut off: three dihedral angles of 90° and three
    /// of 54.74° (sine √(2/3)); with its apex at a tenth of the height,
    /// the smallest is 8.05° (tangent 0.1 √2).
    #[test]
    fn the_smallest_sine_of_the_dihedral_angles_is_a_tetrahedrons() {
        let corner = |h: f64| {
            [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, h],
            ]
        };
        let regular = 8f64.sqrt() / 3.0;
        let whole = form(&corner(1.0)).sine() * regular;
        assert!((whole - (2.0f64 / 3.0).sqrt()).abs() < 1e-12, "{whole}");
        let low = form(&corner(0.1)).sine() * regular;
        assert!(
            (low - (2f64.sqrt() * 0.1).atan().sin()).abs() < 1e-12,
            "{low}"
        );
    }

    #[test]
    fn a_flat_tetrahedron_has_none() {
        let x = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ];
        assert!(radius_ratio(&x) <= 0.0);
    }
}
