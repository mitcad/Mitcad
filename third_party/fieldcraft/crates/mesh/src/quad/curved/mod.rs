//! All-quadrilateral meshes of curved faces, on prescribed boundary nodes.
//!
//! The planar quad meshers ([`super::free_quad_mesh`], [`super::mapped_quad_mesh`]) run in a
//! flattening of the face, and their nodes are lifted back onto it:
//!
//! 1. **Flatten.** The face's tessellation is mapped to the plane by a least squares conformal
//!    map ([`flatten`]: Lévy, Petitjean, Ray and Maillot, SIGGRAPH 2002). A conformal map keeps
//!    angles, so a well-shaped quad in the plane is a well-shaped quad on the face; only the
//!    scale changes from place to place, and the size field is scaled by it (the flat triangle's
//!    area over the face's, square-rooted). Developable faces (planes, cylinders, cones) flatten
//!    without distortion. The flattening is checked with exact predicates: every flat triangle
//!    turns counterclockwise and no two boundary edges of the flat face cross. A face that wraps
//!    round (a whole tube, between two rims) or is too strongly doubly curved fails that check
//!    and is refused with a reason (split it first), never meshed folded.
//! 2. **Boundary.** Every prescribed boundary node is put on the nearest boundary edge of the
//!    tessellation and carried to the plane along it. Boundary nodes keep their exact positions
//!    in the result, so faces sharing an edge share its nodes.
//! 3. **Mesh in the plane**: mapped (transfinite interpolation) or free (CDT, Lee and Lo
//!    recombination, Catmull–Clark split; see [`super`]), with their own exact planar validity.
//! 4. **Lift.** Every interior node is located in a flat triangle and lifted by its barycentric
//!    coordinates onto the face's tessellated triangle, then projected onto the face's exact
//!    surface where it has one ([`AnalyticSurface`]), or left on the tessellation (within its
//!    chordal tolerance) where it does not.
//! 5. **Validity on the face.** Every corner of every quadrilateral must turn left about the
//!    face normal there: the sign of the tetrahedron (previous corner, corner, next corner,
//!    previous corner + normal) is decided exactly ([`crate::predicates`]). A mesh with a folded
//!    corner is an error that says where, never returned.
//!
//! The result is deterministic: every step runs in a fixed order with no hashing or threads.

mod face;
mod flatten;
mod locate;

pub use face::{BodyFace, FaceQuadMesh, face_quad_mesh};
#[cfg(test)]
mod tests;

use super::{Fold, MappedMesh, QuadMesh, QuadOptions, QuadStats};
use crate::predicates::{Point2, Sign, corner_turn_sign, orient2d, snap_to_domain};
use crate::quality::quad_axes;
use crate::size::SizeField;
use crate::tet::geometry::AnalyticSurface;
use crate::vec3::{P, add, cross, dist, dot, lerp, norm, scale, sub, unit};
use crate::{Error, Result};
use locate::{Grid, barycentric, segment_parameter};

/// The most points of a face's tessellation.
pub const MAX_FACE_POINTS: usize = 2_000_000;

/// One face to mesh: its tessellation (welded: neighbouring triangles share vertex indices;
/// counterclockwise about the face's outward normal) and its exact surface, if it has one.
#[derive(Debug, Clone, Copy)]
pub struct CurvedFace<'a> {
    pub points: &'a [[f64; 3]],
    pub triangles: &'a [[u32; 3]],
    pub surface: Option<AnalyticSurface>,
}

/// How the face was flattened.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Flattening {
    /// Conjugate gradient iterations of the conformal map.
    pub iterations: usize,
    /// The largest and smallest scale of the map (flat length over face length) over the
    /// face's triangles; their ratio is how unevenly a uniform size on the face is spread in
    /// the plane (1 for a developable face).
    pub max_scale: f64,
    pub min_scale: f64,
    /// The farthest a prescribed boundary node lies from the tessellation's boundary.
    pub boundary_gap: f64,
}

/// An all-quadrilateral mesh of a curved face.
#[derive(Debug, Clone, PartialEq)]
pub struct CurvedQuadMesh {
    /// Node coordinates; `nodes[..boundary_nodes]` are the prescribed boundary nodes, exactly as
    /// given, in input order.
    pub nodes: Vec<[f64; 3]>,
    /// Corner node ids, counterclockwise about the face's outward normal (the `Quad4` order).
    pub quads: Vec<[u32; 4]>,
    pub boundary_nodes: usize,
    /// Quality measured on the face (corner scaled Jacobians about the face normal, skew and
    /// aspect ratio of the 3D quadrilaterals); the recombination counts are the planar mesher's.
    pub stats: QuadStats,
    pub flattening: Flattening,
}

/// A mapped mesh of a curved face with its structure (as [`MappedMesh`]).
#[derive(Debug, Clone, PartialEq)]
pub struct CurvedMappedMesh {
    pub mesh: CurvedQuadMesh,
    pub nu: usize,
    pub nv: usize,
    pub grid: Vec<u32>,
}

/// Free all-quadrilateral mesh of a curved face. The loop enclosing the most (in the flattening)
/// is the outer boundary, the others are holes; each lists its nodes once, in either
/// orientation, with an even count (as [`super::free_quad_mesh`]), and lies on the face's
/// boundary. `size` is the target size on the face (3D lengths at 3D points).
pub fn curved_free_quad_mesh(face: &CurvedFace, loops: &[Vec<[f64; 3]>], size: &dyn SizeField, opts: &QuadOptions) -> Result<CurvedQuadMesh> {
    Flat::new(face)?.free(loops, size, opts)
}

/// Mapped all-quadrilateral mesh of a four-sided curved face: `boundary` lists its nodes once (on
/// the face's boundary, either orientation) and `corners` the positions of its four corners in
/// that list, as [`super::mapped_quad_mesh`]. Transfinite interpolation runs in the flattening.
pub fn curved_mapped_quad_mesh(face: &CurvedFace, boundary: &[[f64; 3]], corners: [usize; 4], opts: &QuadOptions) -> Result<CurvedMappedMesh> {
    Flat::new(face)?.mapped(boundary, corners, opts)?.map_err(Fold::into_error)
}

/// A face's flattening for meshers that work in its plane themselves (the sweep's curved
/// source): points of the face's boundary into the plane, and points of the plane back onto the
/// face's tessellation. Counterclockwise in the plane is counterclockwise about the face's
/// normal (the triangles' orientation).
pub(crate) struct Chart<'a>(Flat<'a>);

impl<'a> Chart<'a> {
    pub(crate) fn new(face: &'a CurvedFace<'a>) -> Result<Chart<'a>> {
        Ok(Chart(Flat::new(face)?))
    }

    /// Points on the face's boundary (within [`Flat::boundary`]'s reach of it), in the plane.
    pub(crate) fn to_plane(&self, points: &[P]) -> Result<Vec<[f64; 2]>> {
        Ok(self.0.boundary(&[points.to_vec()])?.concat().iter().map(|b| b.uv).collect())
    }

    /// The point of the face's tessellation at `q`, and the map's scale there (plane length over
    /// face length).
    pub(crate) fn to_face(&self, q: [f64; 2]) -> Result<(P, f64)> {
        let (p, _, s) = self.0.lift(q)?;
        Ok((p, s))
    }
}

/// A face, its flattening and the search structures between them.
struct Flat<'a> {
    face: &'a CurvedFace<'a>,
    uv: Vec<[f64; 2]>,
    /// Per triangle: unit normal on the face, and the map's scale (flat over face length).
    normal: Vec<P>,
    scale: Vec<f64>,
    flat_grid: Grid<2>,
    /// Boundary edges `(a, b, triangle)` in the triangles' direction, and a grid over them in 3D.
    boundary: Vec<(u32, u32, u32)>,
    edge_grid: Grid<3>,
    iterations: usize,
    diagonal: f64,
    /// Per boundary edge: half the longest boundary edge at either end of it ([`Flat::boundary`]'s
    /// reach for a node nearest to it).
    reach: Vec<f64>,
}

impl<'a> Flat<'a> {
    fn new(face: &'a CurvedFace<'a>) -> Result<Flat<'a>> {
        let (points, triangles) = (face.points, face.triangles);
        if points.len() > MAX_FACE_POINTS {
            return Err(Error::Limit(format!("the face's tessellation has {} points; the limit is {MAX_FACE_POINTS}", points.len())));
        }
        if triangles.is_empty() {
            return Err(Error::Invalid("the face has no triangles".into()));
        }
        if triangles.len() > 2 * MAX_FACE_POINTS {
            return Err(Error::Limit(format!("the face's tessellation has {} triangles", triangles.len())));
        }
        if points.iter().flatten().any(|x| !x.is_finite() || x.abs() > fieldcraft_model::MAX_COORD) {
            return Err(Error::Invalid("the face's tessellation has a point that is not finite or beyond the model limit".into()));
        }
        if let Some(t) = triangles.iter().find(|t| t.iter().any(|&v| v as usize >= points.len()) || t[0] == t[1] || t[1] == t[2] || t[0] == t[2]) {
            return Err(Error::Invalid(format!("the face's triangle {t:?} is out of range or repeats a point")));
        }
        let (edges, used) = edges(points.len(), triangles)?;
        let boundary: Vec<(u32, u32, u32)> = edges.iter().filter(|e| e.uses == 1).map(|e| (e.a, e.b, e.triangle)).collect();
        if boundary.is_empty() {
            return Err(Error::Unsupported("the face is closed (a whole sphere or torus); split it so that it has a boundary".into()));
        }
        // One piece: every used point reachable from the first triangle.
        if !connected(points.len(), triangles) {
            return Err(Error::Invalid("the face's tessellation is in more than one piece".into()));
        }
        // Points on no triangle are left where they are (they are never located).
        let first = boundary.iter().map(|e| e.0.min(e.1)).min().unwrap_or(0) as usize;
        let far = boundary
            .iter()
            .flat_map(|e| [e.0, e.1])
            .map(|v| v as usize)
            .fold((first, -1.0), |(best, d), v| {
                let dv = dist(points[v], points[first]);
                if dv > d || (dv == d && v < best) { (v, dv) } else { (best, d) }
            })
            .0;
        if far == first {
            return Err(Error::Invalid("the face's boundary has no extent".into()));
        }
        let mut start = flatten::planar_start(points, [first, far]);
        // The start keeps the triangles counterclockwise (mirror it otherwise).
        let signed: f64 = triangles.iter().map(|t| area2(t.map(|v| start[v as usize]))).sum();
        if signed < 0.0 {
            start.iter_mut().for_each(|q| q[1] = -q[1]);
        }
        let mut solved = flatten::lscm(points, triangles, &used, [first, far], &start)?;
        for q in solved.uv.iter_mut() {
            *q = [snap_to_domain(q[0]), snap_to_domain(q[1])];
        }
        let uv = solved.uv;

        // Exact checks: no folded flat triangle, no crossing boundary edges.
        let pt = |k: u32| Point2::new(uv[k as usize][0], uv[k as usize][1]);
        for t in triangles {
            if orient2d(&pt(t[0])?, &pt(t[1])?, &pt(t[2])?) != Sign::Positive {
                return Err(wraps(points[t[0] as usize]));
            }
        }
        let seg_boxes: Vec<([f64; 2], [f64; 2])> = boundary
            .iter()
            .map(|&(a, b, _)| {
                let (p, q) = (uv[a as usize], uv[b as usize]);
                ([p[0].min(q[0]), p[1].min(q[1])], [p[0].max(q[0]), p[1].max(q[1])])
            })
            .collect();
        let seg_grid = Grid::new(&seg_boxes)?;
        let mut near = Vec::new();
        for (i, &(a, b, _)) in boundary.iter().enumerate() {
            seg_grid.query(seg_boxes[i].0, seg_boxes[i].1, &mut near);
            for &j in near.iter().filter(|&&j| j as usize > i) {
                let (c, d, _) = boundary[j as usize];
                if crosses([a, b], [c, d], &pt)? {
                    return Err(wraps(points[a as usize]));
                }
            }
        }

        let mut normal = Vec::with_capacity(triangles.len());
        let mut scales = Vec::with_capacity(triangles.len());
        let mut tri_boxes = Vec::with_capacity(triangles.len());
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for t in triangles {
            let [a, b, c] = t.map(|v| points[v as usize]);
            let n = cross(sub(b, a), sub(c, a));
            normal.push(unit(n).ok_or_else(|| Error::Invalid("the face's tessellation has a degenerate triangle".into()))?);
            let flat_area = area2(t.map(|v| uv[v as usize]));
            scales.push((flat_area / norm(n).max(f64::MIN_POSITIVE)).sqrt());
            let q = t.map(|v| uv[v as usize]);
            tri_boxes.push((
                [q[0][0].min(q[1][0]).min(q[2][0]), q[0][1].min(q[1][1]).min(q[2][1])],
                [q[0][0].max(q[1][0]).max(q[2][0]), q[0][1].max(q[1][1]).max(q[2][1])],
            ));
            for p in [a, b, c] {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        let mut at_vertex: std::collections::BTreeMap<u32, f64> = std::collections::BTreeMap::new();
        for &(a, b, _) in &boundary {
            let length = dist(points[a as usize], points[b as usize]);
            for v in [a, b] {
                let longest = at_vertex.entry(v).or_insert(0.0);
                *longest = longest.max(length);
            }
        }
        let reach: Vec<f64> = boundary
            .iter()
            .map(|&(a, b, _)| 0.5 * at_vertex.get(&a).copied().unwrap_or(0.0).max(at_vertex.get(&b).copied().unwrap_or(0.0)))
            .collect();
        let edge_boxes: Vec<([f64; 3], [f64; 3])> = boundary
            .iter()
            .map(|&(a, b, _)| {
                let (p, q) = (points[a as usize], points[b as usize]);
                (std::array::from_fn(|k| p[k].min(q[k])), std::array::from_fn(|k| p[k].max(q[k])))
            })
            .collect();
        Ok(Flat {
            face,
            uv,
            normal,
            scale: scales,
            flat_grid: Grid::new(&tri_boxes)?,
            edge_grid: Grid::new(&edge_boxes)?,
            boundary,
            iterations: solved.iterations,
            diagonal: dist(lo, hi),
            reach,
        })
    }

    fn free(&self, loops: &[Vec<P>], size: &dyn SizeField, opts: &QuadOptions) -> Result<CurvedQuadMesh> {
        let located = self.boundary(loops)?;
        let uv: Vec<Vec<[f64; 2]>> = located.iter().map(|l| l.iter().map(|b| b.uv).collect()).collect();
        // The size field cannot fail: a point outside the flat face is kept and reported after.
        let failure = std::cell::RefCell::new(None);
        let scaled = |q: [f64; 3]| -> f64 {
            match self.lift([q[0], q[1]]) {
                Ok((p, _, s)) => size.size(p) * s,
                Err(e) => {
                    failure.borrow_mut().get_or_insert(e);
                    f64::NAN
                }
            }
        };
        let planar = super::free_quad_mesh(&uv, &scaled, opts);
        if let Some(e) = failure.into_inner() {
            return Err(e);
        }
        let planar = planar?;
        self.finish(planar, &located.concat())?.map_err(Fold::into_error)
    }

    /// The mapped mesh; a grid that folds in the plane or on the face is the inner [`Fold`].
    fn mapped(&self, boundary: &[P], corners: [usize; 4], opts: &QuadOptions) -> Result<std::result::Result<CurvedMappedMesh, Fold>> {
        let located: Vec<Located> = self.boundary(std::slice::from_ref(&boundary.to_vec()))?.concat();
        let uv: Vec<[f64; 2]> = located.iter().map(|b| b.uv).collect();
        let MappedMesh { mesh, nu, nv, grid } = match super::mapped_or_fold(&uv, corners, opts)? {
            Ok(m) => m,
            Err(fold) => return Ok(Err(fold)),
        };
        Ok(self.finish(mesh, &located)?.map(|mesh| CurvedMappedMesh { mesh, nu, nv, grid }))
    }

    /// Each prescribed boundary node located on the nearest boundary edge of the tessellation:
    /// its place in the plane and the triangle on that edge. A node farther from it than
    /// half the longest tessellation edge at either end of its nearest boundary edge is an
    /// error. This assumes the boundary curve between two tessellation vertices is no more
    /// bulged than a circular arc of at most a half circle (a chordal-tolerance tessellation
    /// keeps it far flatter): such an arc bulges from its chord by at most half the chord
    /// (sagitta over chord is `tan(θ/4)/2` for the arc's angle `θ ≤ π`).
    fn boundary(&self, loops: &[Vec<P>]) -> Result<Vec<Vec<Located>>> {
        let mut out = Vec::with_capacity(loops.len());
        let mut near = Vec::new();
        for l in loops {
            let mut located = Vec::with_capacity(l.len());
            for &p in l {
                if p.iter().any(|x| !x.is_finite() || x.abs() > fieldcraft_model::MAX_COORD) {
                    return Err(Error::Invalid("a boundary node is not finite or beyond the model limit".into()));
                }
                let mut r = self.edge_grid.cell_size().max(self.diagonal * 1e-9); // unit-factors: a relative floor, not a conversion
                let mut best: Option<Located> = None;
                // Grow the search until it holds an edge within its radius.
                for _ in 0..64 {
                    self.edge_grid.query(sub(p, [r; 3]), add(p, [r; 3]), &mut near);
                    for &e in &near {
                        let (a, b, triangle) = self.boundary[e as usize];
                        let (pa, pb) = (self.face.points[a as usize], self.face.points[b as usize]);
                        let t = segment_parameter(p, pa, pb);
                        let gap = dist(p, lerp(pa, pb, t));
                        if best.as_ref().is_none_or(|b| gap < b.gap) {
                            let (ua, ub) = (self.uv[a as usize], self.uv[b as usize]);
                            let uv = [snap_to_domain(ua[0] + t * (ub[0] - ua[0])), snap_to_domain(ua[1] + t * (ub[1] - ua[1]))];
                            best = Some(Located { p, uv, triangle: triangle as usize, gap, edge: e as usize });
                        }
                    }
                    match &best {
                        Some(b) if b.gap <= r => break,
                        _ => r *= 2.0,
                    }
                }
                let b = best.ok_or_else(|| Error::Failed("a boundary node found no boundary edge of the face".into()))?;
                let reach = self.reach.get(b.edge).copied().unwrap_or(0.0);
                if b.gap > reach {
                    return Err(Error::Invalid(format!(
                        "a boundary node lies {:e} from the face's boundary, more than {reach:e} (half the longest tessellation edge beside it); the nodes must lie on the face's edges",
                        b.gap
                    )));
                }
                located.push(b);
            }
            out.push(located);
        }
        Ok(out)
    }

    /// The point of the face at `q` of the plane, the face normal there, and the map's scale.
    fn lift(&self, q: [f64; 2]) -> Result<(P, P, f64)> {
        let mut near = Vec::new();
        // Start at the round-off of a coordinate of a cell, which reaches a point on a shared edge.
        let mut r = self.flat_grid.cell_size() * f64::EPSILON;
        let mut best: Option<(f64, usize, [f64; 3])> = None;
        for _ in 0..64 {
            self.flat_grid.query([q[0] - r, q[1] - r], [q[0] + r, q[1] + r], &mut near);
            for &t in &near {
                let tri = self.face.triangles[t as usize];
                if let Some(l) = barycentric(tri.map(|v| self.uv[v as usize]), q) {
                    let worst = l[0].min(l[1]).min(l[2]);
                    if best.is_none_or(|(w, _, _)| worst > w) {
                        best = Some((worst, t as usize, l));
                    }
                }
            }
            if best.is_some_and(|(w, _, _)| w >= 0.0) || (best.is_some() && r > self.flat_grid.cell_size()) {
                break;
            }
            r *= 4.0;
        }
        let Some((_, t, l)) = best else {
            return Err(Error::Failed(format!("a point ({:e}, {:e}) of the flattening lies in no flat triangle", q[0], q[1])));
        };
        // Clamp onto the triangle (a point just outside the flat face, from round-off).
        let c = l.map(|x| x.max(0.0));
        let s = (c[0] + c[1] + c[2]).max(f64::MIN_POSITIVE);
        let tri = self.face.triangles[t];
        let mut p = [0.0; 3];
        for (k, &v) in tri.iter().enumerate() {
            p = add(p, scale(self.face.points[v as usize], c[k] / s));
        }
        Ok((p, self.normal[t], self.scale[t]))
    }

    /// The exact surface's normal at `p` (on the surface), turned to agree with the
    /// tessellation's `n`; `n` without an exact surface.
    fn exact_normal(&self, p: P, n: P) -> Result<P> {
        let Some(surface) = self.face.surface else { return Ok(n) };
        let m = surface.normal_at(p).ok_or_else(|| Error::Failed("the face's exact surface has no normal at a node".into()))?;
        Ok(if dot(m, n) < 0.0 { scale(m, -1.0) } else { m })
    }

    /// Lift a planar mesh onto the face (its first nodes are `boundary`, kept exactly), check
    /// every corner and measure the result.
    fn finish(&self, planar: QuadMesh, boundary: &[Located]) -> Result<std::result::Result<CurvedQuadMesh, Fold>> {
        if planar.boundary_nodes != boundary.len() {
            return Err(Error::Failed("the planar mesh changed the boundary".into()));
        }
        let mut nodes = Vec::with_capacity(planar.nodes.len());
        let mut normals = Vec::with_capacity(planar.nodes.len());
        for b in boundary {
            nodes.push(b.p);
            normals.push(self.exact_normal(b.p, self.normal[b.triangle])?);
        }
        for &q in &planar.nodes[boundary.len()..] {
            let (p, n, _) = self.lift(q)?;
            let p = project_exact(self.face.surface, p)?;
            nodes.push(p);
            normals.push(self.exact_normal(p, n)?);
        }
        let mut stats = planar.stats;
        let (mut worst_j, mut worst_skew, mut worst_aspect) = (f64::INFINITY, 0.0_f64, 1.0_f64);
        let (mut folded, mut first_fold) = (0usize, None);
        for (e, quad) in planar.quads.iter().enumerate() {
            let corner = |v: u32| -> Result<(P, P)> {
                let (p, n) = (nodes.get(v as usize), normals.get(v as usize));
                p.zip(n).map(|(p, n)| (*p, *n)).ok_or_else(|| Error::Failed("the planar mesh names a node it does not have".into()))
            };
            let [(c0, m0), (c1, m1), (c2, m2), (c3, m3)] = [corner(quad[0])?, corner(quad[1])?, corner(quad[2])?, corner(quad[3])?];
            let (c, m) = ([c0, c1, c2, c3], [m0, m1, m2, m3]);
            for i in 0..4 {
                let (prev, cur, next) = (c[(i + 3) % 4], c[i], c[(i + 1) % 4]);
                if corner_turn_sign(prev, cur, next, m[i])? != Sign::Positive {
                    folded += 1;
                    first_fold.get_or_insert((e, cur));
                    break;
                }
                let (a, b) = (sub(next, cur), sub(prev, cur));
                worst_j = worst_j.min(dot(cross(a, b), m[i]) / (norm(a) * norm(b)).max(f64::MIN_POSITIVE));
            }
            let (aspect, skew) = quad_axes(c);
            worst_aspect = worst_aspect.max(aspect);
            worst_skew = worst_skew.max(skew);
        }
        if let Some((e, at)) = first_fold {
            return Ok(Err(Fold(Error::Failed(format!(
                "{folded} quadrilateral(s) fold on the curved face, the first (element {e}) at ({:e}, {:e}, {:e}); a finer size or a split face may help",
                at[0], at[1], at[2]
            )))));
        }
        stats.min_scaled_jacobian = if planar.quads.is_empty() { 1.0 } else { worst_j };
        stats.max_skew = worst_skew;
        stats.max_aspect_ratio = worst_aspect;
        let (min_scale, max_scale) = self.scale.iter().fold((f64::INFINITY, 0.0_f64), |(l, h), &s| (l.min(s), h.max(s)));
        let boundary_gap = boundary.iter().fold(0.0_f64, |g, b| g.max(b.gap));
        Ok(Ok(CurvedQuadMesh {
            nodes,
            quads: planar.quads,
            boundary_nodes: boundary.len(),
            stats,
            flattening: Flattening { iterations: self.iterations, max_scale, min_scale, boundary_gap },
        }))
    }
}

/// A prescribed boundary node on the tessellation's boundary: its point, its place in the
/// plane, the triangle on its boundary edge, and its distance from that edge.
#[derive(Debug, Clone, Copy)]
struct Located {
    p: P,
    uv: [f64; 2],
    triangle: usize,
    gap: f64,
    /// The boundary edge it lies on, as an index of `Flat::boundary`.
    edge: usize,
}

/// `p` on the exact `surface`, if the face has one; a face with a surface that cannot project
/// the point is an error.
fn project_exact(surface: Option<AnalyticSurface>, p: P) -> Result<P> {
    match surface {
        None => Ok(p),
        Some(s) => s.project(p).ok_or_else(|| Error::Failed("a node could not be projected onto the face's exact surface".into())),
    }
}

fn wraps(at: P) -> Error {
    Error::Unsupported(format!(
        "the face cannot be flattened without folding near ({:e}, {:e}, {:e}): it wraps round (a whole tube between two rims) or is too strongly curved; split it (geometry.face.split) and mesh the pieces",
        at[0], at[1], at[2]
    ))
}

/// Twice the signed area of a flat triangle.
fn area2(t: [[f64; 2]; 3]) -> f64 {
    (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[1][1] - t[0][1]) * (t[2][0] - t[0][0])
}

/// Do the flat segments `s` and `t` (vertex ids) cross or touch anywhere but a shared end?
fn crosses(s: [u32; 2], t: [u32; 2], pt: &dyn Fn(u32) -> Result<Point2>) -> Result<bool> {
    let shared = s.iter().filter(|v| t.contains(v)).count();
    if shared == 2 {
        return Ok(true); // the same edge twice: the tessellation is not a disk with holes
    }
    let [a, b] = [pt(s[0])?, pt(s[1])?];
    let [c, d] = [pt(t[0])?, pt(t[1])?];
    let (o1, o2) = (orient2d(&a, &b, &c), orient2d(&a, &b, &d));
    let (o3, o4) = (orient2d(&c, &d, &a), orient2d(&c, &d, &b));
    if shared == 1 {
        // Adjacent edges overlap only when collinear and folding back on each other.
        if o1 == Sign::Zero && o2 == Sign::Zero {
            let (pa, pb, pc, pd) = (a.coords(), b.coords(), c.coords(), d.coords());
            let (shared_p, x, y) = if s[0] == t[0] {
                (pa, pb, pd)
            } else if s[0] == t[1] {
                (pa, pb, pc)
            } else if s[1] == t[0] {
                (pb, pa, pd)
            } else {
                (pb, pa, pc)
            };
            let dx = [x[0] - shared_p[0], x[1] - shared_p[1]];
            let dy = [y[0] - shared_p[0], y[1] - shared_p[1]];
            return Ok(dx[0] * dy[0] + dx[1] * dy[1] > 0.0);
        }
        return Ok(false);
    }
    if o1 != o2 && o3 != o4 && o1 != Sign::Zero && o2 != Sign::Zero && o3 != Sign::Zero && o4 != Sign::Zero {
        return Ok(true);
    }
    // Touching or collinear overlap: any endpoint on the other segment.
    let on = |p: &Point2, q: &Point2, r: &Point2, o: Sign| {
        let (p, q, r) = (p.coords(), q.coords(), r.coords());
        o == Sign::Zero && r[0] >= p[0].min(q[0]) && r[0] <= p[0].max(q[0]) && r[1] >= p[1].min(q[1]) && r[1] <= p[1].max(q[1])
    };
    Ok(on(&a, &b, &c, o1) || on(&a, &b, &d, o2) || on(&c, &d, &a, o3) || on(&c, &d, &b, o4))
}

struct Edge {
    a: u32,
    b: u32,
    triangle: u32,
    uses: u32,
}

/// The edges of the triangles, sorted by their vertex pair, each with the first triangle that
/// uses it (in its direction) and how many do; and which points are used. An edge used more
/// than twice, or twice in the same direction, is an error.
fn edges(n: usize, triangles: &[[u32; 3]]) -> Result<(Vec<Edge>, Vec<bool>)> {
    let mut used = vec![false; n];
    let mut all: Vec<(u32, u32, u32, u32)> = Vec::with_capacity(3 * triangles.len());
    for (k, t) in triangles.iter().enumerate() {
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            used[a as usize] = true;
            all.push((a.min(b), a.max(b), k as u32, u32::from(a < b)));
        }
    }
    all.sort_unstable();
    let mut out: Vec<Edge> = Vec::with_capacity(all.len() / 2 + 1);
    let mut i = 0;
    while i < all.len() {
        let (lo, hi, t, forward) = all[i];
        let mut j = i + 1;
        while j < all.len() && all[j].0 == lo && all[j].1 == hi {
            j += 1;
        }
        let uses = (j - i) as u32;
        if uses > 2 || (uses == 2 && all[i].3 == all[i + 1].3) {
            return Err(Error::Invalid(
                "the face's tessellation is not an oriented surface (an edge has more than two triangles, or two in the same direction)".into(),
            ));
        }
        let (a, b) = if forward == 1 { (lo, hi) } else { (hi, lo) };
        out.push(Edge { a, b, triangle: t, uses });
        i = j;
    }
    Ok((out, used))
}

/// Are the triangles one edge- or vertex-connected piece?
fn connected(n: usize, triangles: &[[u32; 3]]) -> bool {
    // Union–find over points.
    let mut parent: Vec<u32> = (0..n as u32).collect();
    fn find(parent: &mut [u32], mut x: u32) -> u32 {
        while parent[x as usize] != x {
            let up = parent[parent[x as usize] as usize];
            parent[x as usize] = up;
            x = up;
        }
        x
    }
    for t in triangles {
        for i in 1..3 {
            let (a, b) = (find(&mut parent, t[0]), find(&mut parent, t[i]));
            if a != b {
                parent[a.max(b) as usize] = a.min(b);
            }
        }
    }
    let root = find(&mut parent, triangles[0][0]);
    triangles.iter().all(|t| find(&mut parent, t[0]) == root)
}
