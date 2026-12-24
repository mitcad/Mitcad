//! The B-rep topology recovered from a face-tagged boundary surface: faces (their triangles,
//! geometry and boundary loops), edges (chains of face-boundary feature edges between the same
//! two faces) and vertices (where three or more faces meet, or where the pair of faces along a
//! chain changes).
//!
//! The hex meshers reason on this topology the way B-rep sweepers do (Blacker, *The Cooper
//! tool*, Proc. 5th International Meshing Roundtable, 1996): which faces are sources, targets and
//! linking faces, and which edges bound them.
//!
//! **Virtual topology.** [`Brep::composite`] joins faces that meet smoothly along all of their
//! common boundary (the two halves of a cylinder the kernel splits at a seam, a plane running
//! tangentially into a fillet, coplanar pieces) into one composite face, so their seam is no edge
//! of the mesher's topology: the composite surfaces of virtual topology (A. Sheffer, M. Bercovier,
//! T. Blacker, J. Clements, *Virtual topology operators for meshing*, IJCGA 10(3):309–331, 2000).
//! A composite face keeps an analytic surface when every member lies on the first member's;
//! otherwise nodes go onto its triangles.
//!
//! **Seams.** A kernel that gives a closed face whole (a cylinder's side, a torus, a sphere; the
//! kernel behind SolidCraft from v0.40) leaves no change of face tag where the face meets
//! itself. The kernel's seams, marked on the surface ([`BoundarySurface::with_seams`]), are kept
//! as edges from the face to itself (`faces` equal), used twice in the face's loop, once each
//! way: a cylinder's side is then the bottom circle, the seam, the top circle and the seam back,
//! the logically rectangular linking face a sweeper takes (Blacker 1996). Its loop is walked
//! through the face's own triangles round each vertex, since the seam's ends are passed more
//! than once.

use std::borrow::Cow;
use std::collections::BTreeMap;

use super::geom::{Surface, add, dist, scale, unit};
use crate::surface::{BoundarySurface, FeatureKind};
use crate::vec3::{P, cross, dot, norm, sub};
use crate::{Error, Result};

/// A face is flat when its points lie on its plane within this, relative to their distance.
const FLAT: f64 = 1e-9; // unit-factors: relative to the distance

/// A B-rep face.
#[derive(Debug, Clone)]
pub(crate) struct Face {
    /// The B-rep face tag (`tri_face`).
    pub id: u32,
    pub triangles: Vec<u32>,
    /// Surface vertices of the face (sorted).
    pub vertices: Vec<u32>,
    pub area: f64,
    /// Its analytic surface, when the geometry gave one.
    pub surface: Option<Surface>,
    /// The surface its own vertices lie on: what nodes snap to (`project_to_face`). The claimed
    /// [`Face::surface`] is classification — an absorbed face keeps the surface of the face it
    /// was absorbed into (#546), which its vertices on the absorbed piece do not lie on — so it
    /// snaps to its triangles instead.
    pub snap: Option<Surface>,
    /// Without a [`Face::snap`] (a composite face, an absorbed face): each B-rep face among its
    /// triangles (`tri_face`) whose own vertices lie on its own analytic surface, with that
    /// surface. A node placed on one of their triangles snaps to it (`project_to_face`).
    pub members: Vec<(u32, Surface)>,
    /// When the face is planar: a point and the outward unit normal.
    pub plane: Option<(P, P)>,
    /// Boundary loops: oriented edges `(edge, forward)` with the face on the left.
    pub loops: Vec<Vec<(usize, bool)>>,
}

/// A B-rep edge: a chain of surface vertices along the boundary between two faces.
#[derive(Debug, Clone)]
pub(crate) struct Edge {
    /// In order; a closed edge repeats its first point at the end.
    pub points: Vec<u32>,
    /// Face indices: `faces[0]` traverses the edge forwards (has it on its counter-clockwise
    /// boundary seen from outside), `faces[1]` backwards.
    pub faces: [usize; 2],
}

impl Edge {
    pub fn first(&self) -> u32 {
        self.points.first().copied().unwrap_or(0)
    }
    pub fn last(&self) -> u32 {
        self.points.last().copied().unwrap_or(0)
    }
    pub fn closed(&self) -> bool {
        self.first() == self.last()
    }
    /// The other face of the edge.
    pub fn other(&self, face: usize) -> usize {
        if self.faces[0] == face { self.faces[1] } else { self.faces[0] }
    }
}

pub(crate) struct Brep<'a> {
    pub surface: &'a BoundarySurface,
    /// The face tag of each triangle: the surface's own tags, or for composite faces the smallest
    /// tag of the composite.
    tags: Cow<'a, [u32]>,
    pub faces: Vec<Face>,
    pub edges: Vec<Edge>,
    /// Whether each surface vertex is a B-rep vertex.
    pub is_vertex: Vec<bool>,
    /// The two triangles of each face-boundary segment, by its vertices (low, high).
    edge_triangles: BTreeMap<(u32, u32), [u32; 2]>,
    /// Length of the bounding-box diagonal.
    pub diagonal: f64,
}

/// Relative geometric tolerance (of the bounding-box diagonal).
pub(crate) const RELATIVE_EPS: f64 = 1e-7;

/// Largest angle (radians) between the surface normals of two faces along their common boundary
/// for them to join into a composite face: 1°.
pub(crate) const SMOOTH_ANGLE: f64 = 0.017_453_292_519_943_295;
/// Distance from a member's vertices to the first member's analytic surface (relative to the
/// bounding-box diagonal) within which a composite face keeps that surface.
const RELATIVE_ON_SURFACE: f64 = 1e-6; // unit-factors: relative to the diagonal

impl<'a> Brep<'a> {
    /// Recover the topology. `surfaces[tag]` is the analytic surface of B-rep face `tag`, if any.
    pub(crate) fn new(surface: &'a BoundarySurface, surfaces: &[Option<Surface>]) -> Result<Self> {
        Self::build(surface, surfaces, Cow::Borrowed(surface.tri_face()), false)
    }

    /// [`Brep::new`] with smoothly meeting faces joined into composite faces (virtual topology).
    pub(crate) fn composite(surface: &'a BoundarySurface, surfaces: &[Option<Surface>]) -> Result<Self> {
        let tags = composite_tags(surface, surfaces);
        Self::build(surface, surfaces, Cow::Owned(tags), true)
    }

    /// The topology of `surface` over the per-triangle face `tags`: a face per tag with its
    /// claimed surface ([`Face::surface`], classification) and its vertex-verified snap target
    /// ([`Face::snap`]), its plane, and the edges between the faces oriented as the
    /// lower-indexed face traverses them. `composite` says the tags join smoothly meeting
    /// faces into composite faces ([`Brep::composite`]).
    fn build(surface: &'a BoundarySurface, surfaces: &[Option<Surface>], tags: Cow<'a, [u32]>, composite: bool) -> Result<Self> {
        if tags.len() != surface.triangles().len() {
            return Err(Error::Failed("a face tag per triangle is needed".into()));
        }
        let pts = surface.points();
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in pts {
            for ((l, h), x) in lo.iter_mut().zip(hi.iter_mut()).zip(p) {
                *l = l.min(*x);
                *h = h.max(*x);
            }
        }
        let diagonal = dist(lo, hi);
        if !(diagonal > 0.0 && diagonal.is_finite()) {
            return Err(Error::Invalid("the boundary surface is empty or degenerate".into()));
        }
        let eps = RELATIVE_EPS * diagonal;
        // Faces in tag order.
        let mut by_tag: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for (t, &f) in tags.iter().enumerate() {
            by_tag.entry(f).or_default().push(t as u32);
        }
        let index: BTreeMap<u32, usize> = by_tag.keys().enumerate().map(|(i, &f)| (f, i)).collect();
        let mut faces = Vec::with_capacity(by_tag.len());
        for (&id, tris) in &by_tag {
            let mut verts = Vec::with_capacity(tris.len() * 3);
            let (mut area, mut nsum) = (0.0, [0.0; 3]);
            for &t in tris {
                let tri = surface.triangles().get(t as usize).copied().unwrap_or([0; 3]);
                verts.extend(tri);
                let [a, b, c] = tri.map(|v| pts.get(v as usize).copied().unwrap_or([0.0; 3]));
                let n = cross(sub(b, a), sub(c, a));
                area += 0.5 * norm(n);
                nsum = add(nsum, scale(n, 0.5));
            }
            verts.sort_unstable();
            verts.dedup();
            // What nodes snap to: the claimed surface only where the face's own vertices lie on
            // it — the check a composite face's surface always passed. A claimed surface the
            // face is not on (an absorbed face's kept surface, #546) is classification
            // (`Face::surface`) only.
            let snap = verified_surface(surface, surfaces, tris, RELATIVE_ON_SURFACE * diagonal);
            let members = if snap.is_some() { Vec::new() } else { member_surfaces(surface, surfaces, tris, RELATIVE_ON_SURFACE * diagonal) };
            let analytic = if composite { snap } else { own_surface(surfaces, id) };
            let normal = unit(nsum).unwrap_or([0.0; 3]);
            let plane = planarity(pts, &verts, normal, analytic, eps);
            faces.push(Face { id, triangles: tris.clone(), vertices: verts, area, surface: analytic, snap, members, plane, loops: Vec::new() });
        }
        let face_of = |t: u32| tags.get(t as usize).and_then(|f| index.get(f)).copied();
        // Oriented boundary segments: `from → to` with face `left` traversing it.
        struct Seg {
            from: u32,
            to: u32,
            left: usize,
            right: usize,
        }
        let mut segs = Vec::new();
        let mut edge_triangles = BTreeMap::new();
        // Segments of the kernel's seams: inside one face, between two of its own triangles.
        let mut seams: Vec<(u32, u32, usize)> = Vec::new();
        let raw = surface.tri_face();
        for fe in surface.feature_edges().iter().filter(|e| e.kind == FeatureKind::FaceBoundary) {
            let (Some(left), Some(right)) = (face_of(fe.triangles[0]), face_of(fe.triangles[1])) else {
                return Err(Error::Failed("feature edge without faces".into()));
            };
            let [lo, hi] = fe.vertices;
            if left == right {
                // The seam between the members of a composite face is no edge; the kernel's own
                // seam of a closed face is (both triangles on the one B-rep face).
                if raw.get(fe.triangles[0] as usize) != raw.get(fe.triangles[1] as usize) {
                    continue;
                }
                edge_triangles.insert((lo, hi), fe.triangles);
                seams.push((lo, hi, left));
                continue;
            }
            // Orient each segment as the lower-indexed face traverses it, so that the segments of
            // one edge chain head to tail.
            edge_triangles.insert((lo, hi), fe.triangles);
            segs.push(if left < right { Seg { from: lo, to: hi, left, right } } else { Seg { from: hi, to: lo, left: right, right: left } });
        }
        // A seam has the face on both sides, so no face orders its segments: they are oriented
        // along their chains instead, so that the segments of one seam chain head to tail.
        for (from, to, face) in orient_seams(&seams) {
            segs.push(Seg { from, to, left: face, right: face });
        }
        let mut incident: Vec<Vec<usize>> = vec![Vec::new(); pts.len()];
        for (i, s) in segs.iter().enumerate() {
            for v in [s.from, s.to] {
                incident.get_mut(v as usize).ok_or_else(|| Error::Failed("vertex index".into()))?.push(i);
            }
        }
        let pair = |s: &Seg| (s.left, s.right);
        let mut is_vertex = vec![false; pts.len()];
        for (v, inc) in incident.iter().enumerate() {
            let vertex = match inc.as_slice() {
                [] => false,
                [a, b] => match (segs.get(*a), segs.get(*b)) {
                    (Some(a), Some(b)) => {
                        pair(a) != pair(b) || !((a.to == v as u32 && b.from == v as u32) || (b.to == v as u32 && a.from == v as u32))
                    }
                    _ => true,
                },
                _ => true,
            };
            if let Some(x) = is_vertex.get_mut(v) {
                *x = vertex;
            }
        }
        // The segment leaving `v` along the chain that arrived through segment `s`.
        let next = |s: usize, v: u32| -> Option<usize> {
            incident.get(v as usize)?.iter().copied().find(|&o| o != s && segs.get(o).is_some_and(|x| x.from == v))
        };
        let mut visited = vec![false; segs.len()];
        let mut edges = Vec::new();
        for pass in 0..2 {
            for start in 0..segs.len() {
                let Some(s0) = segs.get(start) else { continue };
                if visited.get(start).copied().unwrap_or(true) || (pass == 0 && !is_vertex.get(s0.from as usize).copied().unwrap_or(false)) {
                    continue;
                }
                let mut points = vec![s0.from];
                let mut s = start;
                // A chain has at most one step per segment.
                for _ in 0..=segs.len() {
                    if let Some(x) = visited.get_mut(s) {
                        *x = true;
                    }
                    let Some(seg) = segs.get(s) else { break };
                    points.push(seg.to);
                    if is_vertex.get(seg.to as usize).copied().unwrap_or(true) || seg.to == s0.from {
                        break;
                    }
                    match next(s, seg.to) {
                        Some(n) if !visited.get(n).copied().unwrap_or(true) => s = n,
                        _ => break,
                    }
                }
                edges.push(Edge { points, faces: [s0.left, s0.right] });
            }
        }
        // Loops of each face from its oriented edges.
        let mut uses: Vec<Vec<(usize, bool)>> = vec![Vec::new(); faces.len()];
        for (e, edge) in edges.iter().enumerate() {
            if let Some(u) = uses.get_mut(edge.faces[0]) {
                u.push((e, true));
            }
            if let Some(u) = uses.get_mut(edge.faces[1]) {
                u.push((e, false));
            }
        }
        // Each directed triangle edge's triangle, for walking round a vertex inside a face.
        let any_seam = edges.iter().any(|x| x.faces[0] == x.faces[1]);
        let mut directed: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        if any_seam {
            for (t, tri) in surface.triangles().iter().enumerate() {
                for k in 0..3 {
                    directed.insert((tri[k], tri[(k + 1) % 3]), t as u32);
                }
            }
        }
        let tri_count = surface.triangles().len();
        // The boundary segment leaving `v` next round the face, after the segment `a → v` it
        // arrived by (the face on the left of both): pivot through the face's triangles round
        // `v` until a boundary segment (a face boundary or seam) is reached.
        let next_segment = |a: u32, v: u32| -> Option<(u32, u32)> {
            let mut t = *directed.get(&(a, v))?;
            for _ in 0..=tri_count {
                let tri = surface.triangles().get(t as usize)?;
                let k = (0..3).find(|&k| tri[k] == v)?;
                let c = tri[(k + 1) % 3];
                if edge_triangles.contains_key(&(v.min(c), v.max(c))) {
                    return Some((v, c));
                }
                t = *directed.get(&(c, v))?;
            }
            None
        };
        let vertices_of = |(e, fwd): (usize, bool)| -> Vec<u32> {
            let mut v = edges.get(e).map(|x| x.points.clone()).unwrap_or_default();
            if !fwd {
                v.reverse();
            }
            v
        };
        for (f, u) in uses.iter().enumerate() {
            let seamed = u.iter().any(|&(e, _)| edges.get(e).is_some_and(|x| x.faces[0] == x.faces[1]));
            let ends = |(e, fwd): (usize, bool)| -> (u32, u32) {
                let edge = edges.get(e);
                let (a, b) = (edge.map_or(0, Edge::first), edge.map_or(0, Edge::last));
                if fwd { (a, b) } else { (b, a) }
            };
            let mut used = vec![false; u.len()];
            let mut loops = Vec::new();
            for start in 0..u.len() {
                if used.get(start).copied().unwrap_or(true) {
                    continue;
                }
                let Some(&first) = u.get(start) else { continue };
                let origin = ends(first).0;
                let mut lp = Vec::new();
                let mut cur = start;
                for _ in 0..=u.len() {
                    if let Some(x) = used.get_mut(cur) {
                        *x = true;
                    }
                    let Some(&oe) = u.get(cur) else { break };
                    lp.push(oe);
                    let end = ends(oe).1;
                    let free = |k: usize| !used.get(k).copied().unwrap_or(true) && u.get(k).is_some_and(|&x| ends(x).0 == end);
                    let next = if seamed {
                        // A face with a seam passes the seam's ends more than once (a cylinder's
                        // loop is bottom, seam, top, seam back): the next edge is the one the
                        // face's own triangles reach first round the vertex.
                        let pts = vertices_of(oe);
                        let seg = pts.len().checked_sub(2).and_then(|i| Some((*pts.get(i)?, *pts.get(i + 1)?)));
                        let out = seg.and_then(|(a, v)| next_segment(a, v));
                        (0..u.len()).find(|&k| {
                            free(k)
                                && u.get(k).is_some_and(|&x| {
                                    let w = vertices_of(x);
                                    out.is_some_and(|(v, c)| w.first() == Some(&v) && w.get(1) == Some(&c))
                                })
                        })
                    } else {
                        (0..u.len()).find(|&k| free(k))
                    };
                    if end == origin && next.is_none() {
                        break;
                    }
                    match next {
                        Some(k) => cur = k,
                        None => return Err(Error::Failed(format!("face {} has an open boundary loop", faces.get(f).map_or(0, |x| x.id)))),
                    }
                }
                loops.push(lp);
            }
            if let Some(face) = faces.get_mut(f) {
                if let Some((_, normal)) = face.plane {
                    outer_first(&mut loops, normal, |oe| vertices_of(oe).iter().map(|&v| pts.get(v as usize).copied().unwrap_or([0.0; 3])).collect());
                }
                face.loops = loops;
            }
        }
        Ok(Brep { surface, tags, faces, edges, is_vertex, edge_triangles, diagonal })
    }

    pub(crate) fn point(&self, v: u32) -> P {
        self.surface.points().get(v as usize).copied().unwrap_or([0.0; 3])
    }

    /// The points of an oriented edge.
    pub(crate) fn edge_points(&self, e: usize, forward: bool) -> Vec<P> {
        let mut pts: Vec<P> = self.edges.get(e).map(|x| x.points.iter().map(|&v| self.point(v)).collect()).unwrap_or_default();
        if !forward {
            pts.reverse();
        }
        pts
    }

    /// The oriented edge's surface vertices.
    pub(crate) fn edge_vertices(&self, e: usize, forward: bool) -> Vec<u32> {
        let mut v = self.edges.get(e).map(|x| x.points.clone()).unwrap_or_default();
        if !forward {
            v.reverse();
        }
        v
    }

    /// The vertices of face `f`'s triangles on edge `e`'s first segment that are not on the edge:
    /// one, or two for a seam (one on each side of it).
    pub(crate) fn third_vertices(&self, e: usize, f: usize) -> Vec<u32> {
        let Some(edge) = self.edges.get(e) else { return Vec::new() };
        let (Some(&a), Some(&b)) = (edge.points.first(), edge.points.get(1)) else { return Vec::new() };
        let Some(tris) = self.edge_triangles.get(&(a.min(b), a.max(b))) else { return Vec::new() };
        tris.iter()
            .copied()
            .filter(|&t| self.face_of_triangle(t) == Some(f))
            .filter_map(|t| self.surface.triangles().get(t as usize)?.iter().copied().find(|&v| v != a && v != b))
            .collect()
    }

    /// Whether edge `e` is a seam: the one face on both of its sides.
    pub(crate) fn is_seam(&self, e: usize) -> bool {
        self.edges.get(e).is_some_and(|x| x.faces[0] == x.faces[1])
    }

    /// The face's name for messages: its tag.
    pub(crate) fn face_tag(&self, f: usize) -> u32 {
        self.faces.get(f).map_or(u32::MAX, |x| x.id)
    }

    /// The faces that use the triangle's tag (index into `faces`).
    pub(crate) fn face_of_triangle(&self, t: u32) -> Option<usize> {
        let tag = *self.tags.get(t as usize)?;
        self.faces.binary_search_by_key(&tag, |f| f.id).ok()
    }

    /// The face tag of triangle `t` in this topology (a composite face's tag for its members).
    pub(crate) fn tag(&self, t: u32) -> Option<u32> {
        self.tags.get(t as usize).copied()
    }
}

/// Put a planar face's outer loop first, as every planar-region mesher takes it (the rest keep
/// their order). The loops run with the face on their left, so seen along the face's outward
/// `normal` the outer loop is counter-clockwise and the holes clockwise: the outer loop is the
/// one with the largest signed area about `normal`. The order the loops are walked in follows
/// the surface's vertex numbering, which says nothing about which is outer.
fn outer_first(loops: &mut [Vec<(usize, bool)>], normal: P, points: impl Fn((usize, bool)) -> Vec<P>) {
    let area = |lp: &[(usize, bool)]| {
        let mut s = [0.0; 3];
        for &oe in lp {
            for w in points(oe).windows(2) {
                if let [a, b] = w {
                    s = add(s, cross(*a, *b));
                }
            }
        }
        0.5 * dot(s, normal)
    };
    let outer = loops.iter().enumerate().map(|(k, lp)| (area(lp), k)).max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, k)| k);
    if let Some(head) = outer.and_then(|k| loops.get_mut(..=k)) {
        head.rotate_right(1);
    }
}

/// A point and outward normal of a planar face: the analytic plane, or the plane fitted through
/// the face's vertices when they all lie within `eps` of it.
fn planarity(pts: &[P], verts: &[u32], normal: P, analytic: Option<Surface>, eps: f64) -> Option<(P, P)> {
    let first = pts.get(*verts.first()? as usize).copied()?;
    let (point, n) = match analytic {
        Some(Surface::Plane { point, normal: an }) => (point, if dot(an, normal) < 0.0 { scale(an, -1.0) } else { an }),
        Some(_) => return None,
        None => {
            if norm(normal) == 0.0 {
                return None;
            }
            (first, normal)
        }
    };
    let flat = verts.iter().all(|&v| pts.get(v as usize).is_some_and(|p| dot(sub(*p, point), n).abs() <= eps.max(FLAT * norm(sub(*p, point)))));
    // An analytic plane is trusted within a looser bound: its vertices lie on it to the kernel's
    // tolerance, not to ours.
    (flat || matches!(analytic, Some(Surface::Plane { .. }))).then_some((point, n))
}

/// The analytic surface of face `tag` from the geometry, checked.
fn own_surface(surfaces: &[Option<Surface>], tag: u32) -> Option<Surface> {
    surfaces.get(tag as usize).copied().flatten().and_then(|s| s.checked())
}

/// The analytic surface a face's triangles `tris` lie on: the claimed surface of the first
/// member, when the vertices of every member lie on it within `tol`.
fn verified_surface(surface: &BoundarySurface, surfaces: &[Option<Surface>], tris: &[u32], tol: f64) -> Option<Surface> {
    let tri_face = surface.tri_face();
    let first = tris.iter().filter_map(|&t| tri_face.get(t as usize)).min()?;
    let s = own_surface(surfaces, *first)?;
    let pts = surface.points();
    let on = |v: u32| pts.get(v as usize).is_some_and(|&p| s.project(p).is_some_and(|q| dist(p, q) <= tol));
    tris.iter().all(|&t| surface.triangles().get(t as usize).is_some_and(|tri| tri.iter().all(|&v| on(v)))).then_some(s)
}

/// The B-rep faces among triangles `tris` whose own vertices lie on their own analytic surface
/// within `tol`, with that surface, in tag order.
fn member_surfaces(surface: &BoundarySurface, surfaces: &[Option<Surface>], tris: &[u32], tol: f64) -> Vec<(u32, Surface)> {
    let tri_face = surface.tri_face();
    let mut by_member: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &t in tris {
        if let Some(&m) = tri_face.get(t as usize) {
            by_member.entry(m).or_default().push(t);
        }
    }
    by_member.iter().filter_map(|(&m, own)| verified_surface(surface, surfaces, own, tol).map(|s| (m, s))).collect()
}

/// Face tags with smoothly meeting faces joined: two faces join when, at every boundary segment
/// between them, their analytic surfaces' normals are within [`SMOOTH_ANGLE`] of parallel and the
/// two triangles there face the same side. Each composite face takes its smallest member tag.
fn composite_tags(surface: &BoundarySurface, surfaces: &[Option<Surface>]) -> Vec<u32> {
    let tri_face = surface.tri_face();
    let pts = surface.points();
    let point = |v: u32| pts.get(v as usize).copied().unwrap_or([0.0; 3]);
    let tri_normal = |t: u32| {
        surface.triangles().get(t as usize).and_then(|tri| {
            let [a, b, c] = tri.map(point);
            unit(cross(sub(b, a), sub(c, a)))
        })
    };
    let cos_min = libm::cos(SMOOTH_ANGLE);
    // Per pair of faces (low tag, high tag): whether every segment between them is smooth.
    let mut pairs: BTreeMap<(u32, u32), bool> = BTreeMap::new();
    for fe in surface.feature_edges().iter().filter(|e| e.kind == FeatureKind::FaceBoundary) {
        let (Some(&a), Some(&b)) = (tri_face.get(fe.triangles[0] as usize), tri_face.get(fe.triangles[1] as usize)) else { continue };
        if a == b {
            continue;
        }
        let m = scale(add(point(fe.vertices[0]), point(fe.vertices[1])), 0.5);
        let normals = (own_surface(surfaces, a).and_then(|s| s.normal(m)), own_surface(surfaces, b).and_then(|s| s.normal(m)));
        let same_side = match (tri_normal(fe.triangles[0]), tri_normal(fe.triangles[1])) {
            (Some(x), Some(y)) => dot(x, y) > 0.0,
            _ => false,
        };
        let smooth = same_side && matches!(normals, (Some(x), Some(y)) if dot(x, y).abs() >= cos_min);
        let entry = pairs.entry((a.min(b), a.max(b))).or_insert(true);
        *entry = *entry && smooth;
    }
    // Union–find over tags, the root always the smaller tag.
    let mut parent: BTreeMap<u32, u32> = BTreeMap::new();
    fn root(parent: &BTreeMap<u32, u32>, mut x: u32) -> u32 {
        // Each step goes to a smaller tag, so this ends.
        while let Some(&p) = parent.get(&x) {
            if p == x {
                break;
            }
            x = p;
        }
        x
    }
    for (&(a, b), &smooth) in &pairs {
        if smooth {
            let (ra, rb) = (root(&parent, a), root(&parent, b));
            if ra != rb {
                parent.insert(ra.max(rb), ra.min(rb));
            }
        }
    }
    tri_face.iter().map(|&f| root(&parent, f)).collect()
}

/// The seam segments `(a, b, face)` oriented along their chains: each chain of segments of one
/// face, joined where exactly two of them meet at a vertex, runs from its lower-numbered end (a
/// closed chain from its lowest vertex, towards the lower of its two neighbours there), so
/// consecutive segments head to tail. Deterministic: segments and vertices are visited in sorted
/// order.
fn orient_seams(seams: &[(u32, u32, usize)]) -> Vec<(u32, u32, usize)> {
    let mut at: BTreeMap<(usize, u32), Vec<usize>> = BTreeMap::new();
    for (i, &(a, b, f)) in seams.iter().enumerate() {
        at.entry((f, a)).or_default().push(i);
        at.entry((f, b)).or_default().push(i);
    }
    let degree = |f: usize, v: u32| at.get(&(f, v)).map_or(0, Vec::len);
    let other = |i: usize, v: u32| seams.get(i).map_or(v, |&(a, b, _)| if a == v { b } else { a });
    let mut done = vec![false; seams.len()];
    let mut out = Vec::with_capacity(seams.len());
    // Open chains first, from their ends (vertices where other than two segments meet), then the
    // closed ones.
    let mut starts: Vec<(usize, u32, usize)> = Vec::new();
    for (&(f, v), list) in &at {
        if list.len() != 2 {
            starts.extend(list.iter().map(|&i| (f, v, i)));
        }
    }
    let closed: Vec<(usize, u32, usize)> = at
        .iter()
        .filter(|(_, l)| l.len() == 2)
        .filter_map(|(&(f, v), l)| l.iter().copied().min_by_key(|&i| other(i, v)).map(|i| (f, v, i)))
        .collect();
    for (f, v0, i0) in starts.into_iter().chain(closed) {
        let (mut v, mut i) = (v0, i0);
        // A chain has at most one step per segment.
        for _ in 0..=seams.len() {
            if done.get(i).copied().unwrap_or(true) {
                break;
            }
            if let Some(d) = done.get_mut(i) {
                *d = true;
            }
            let w = other(i, v);
            out.push((v, w, f));
            if degree(f, w) != 2 {
                break;
            }
            match at.get(&(f, w)).and_then(|l| l.iter().copied().find(|&j| j != i)) {
                Some(j) => (v, i) = (w, j),
                None => break,
            }
        }
    }
    out
}
