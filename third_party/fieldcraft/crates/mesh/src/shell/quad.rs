//! All-quadrilateral shell meshes (#1267): the triangle mesh remeshed at twice the size, its
//! triangles recombined into quadrilaterals and every element split once, as the planar free
//! mesher does ([`crate::quad`]): greedy recombination of adjacent triangles of one face, best
//! first by the smaller corner scaled Jacobian about the face normal (Lee and Lo, *A new scheme
//! for the generation of a graded quadrilateral mesh*, Computers & Structures 52(5):847–857,
//! 1994), then every quadrilateral split into four and every leftover triangle into three through
//! its edge midpoints and centre (the Catmull–Clark topology, Catmull and Clark, CAD 10(6),
//! 1978). The split makes the mesh all-quad whatever the recombination found, and halves the
//! edges back to the size.
//!
//! Conformity is that of the triangle mesh: a midpoint belongs to its edge, so the faces and
//! bodies on both sides of an edge (or the three or more at a junction) share it; a midpoint of a
//! curve edge goes onto the curve, any other onto its face, and a centre onto its face. Smoothing
//! moves a face node to the mean of its neighbours and a curve node to the mean of its neighbours
//! along the curve, back on the geometry, and keeps a move only when no corner around the node
//! turns over and the smallest scaled Jacobian around it does not drop (Freitag, *On combining
//! Laplacian and optimization-based mesh smoothing techniques*, AMD 220, ASME 1997). Every corner
//! of the result is checked to turn left about its face's normal, exactly.

use super::{Place, Rows, ShellMesh, Work, edge_groups, edge_list, index};
use crate::predicates::{Sign, corner_turn_sign};
use crate::vec3::{add, cross, dot, norm, scale, sub};
use crate::{Error, Result};

type P = [f64; 3];

/// One element before the split: its corners (counterclockwise seen from its face's side) and
/// its face.
struct Element {
    corners: Vec<u32>,
    face: u32,
}

impl Work<'_> {
    /// The face normal at `p` on face `f`, from the input tessellation or the exact surface.
    fn face_normal_at(&self, f: u32, p: P) -> Option<P> {
        self.target.face_normal(f, p)
    }

    /// The smallest corner scaled Jacobian of a quadrilateral, each corner about the face
    /// normal there, `n[i]` (negative when a corner turns over).
    fn quad_quality(&self, q: [u32; 4], n: [P; 4]) -> f64 {
        let c = q.map(|v| self.pt(v));
        (0..4)
            .map(|i| {
                let (a, b) = (sub(c[(i + 1) % 4], c[i]), sub(c[(i + 3) % 4], c[i]));
                dot(cross(a, b), n[i]) / (norm(a) * norm(b)).max(f64::MIN_POSITIVE)
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// Whether every corner of `q` turns left about the face normal there, `n[i]`, decided
    /// exactly.
    fn quad_valid(&self, q: [u32; 4], n: [P; 4]) -> Result<bool> {
        let c = q.map(|v| self.pt(v));
        for i in 0..4 {
            let (prev, cur, next) = (c[(i + 3) % 4], c[i], c[(i + 1) % 4]);
            if corner_turn_sign(prev, cur, next, n[i])? != Sign::Positive {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The normal of face `f` at each corner of `q` (on a curved face the normal turns across
    /// the element, so each corner is checked against its own).
    fn quad_normal(&self, q: [u32; 4], f: u32) -> Option<[P; 4]> {
        let [a, b, c, d] = q.map(|v| self.face_normal_at(f, self.pt(v)));
        Some([a?, b?, c?, d?])
    }

    /// Recombine, split, smooth and check: the all-quad shell mesh.
    pub(super) fn quadrangulate(mut self, sweeps: usize) -> Result<ShellMesh> {
        fieldcraft_model::progress::stage("shell: quadrilaterals", None, "");
        fieldcraft_model::progress::check()?;
        self.compact()?;
        let edges = edge_list(&self.tris);
        let groups = edge_groups(&edges);

        // Recombination candidates: an edge inside a face with its two triangles.
        let mut candidates: Vec<(f64, u32, u32, u32, u32, [u32; 4])> = Vec::new();
        for (a, b, r) in &groups {
            let Some(group) = edges.get(r.clone()) else { continue };
            if self.is_curve_edge(group) {
                continue;
            }
            let (Some(&(_, _, t1)), Some(&(_, _, t2))) = (group.first(), group.get(1)) else { continue };
            let (Some(x), Some(y)) = (self.tris.get(t1 as usize), self.tris.get(t2 as usize)) else { continue };
            // Turn the first triangle to run u → v → c1 along the shared edge; the second runs
            // v → u → c2, and the quadrilateral u, c2, v, c1 keeps both orientations.
            let Some(k) = (0..3).find(|&k| (x[k] == *a && x[(k + 1) % 3] == *b) || (x[k] == *b && x[(k + 1) % 3] == *a)) else { continue };
            let (u, v, c1) = (x[k], x[(k + 1) % 3], x[(k + 2) % 3]);
            let Some(c2) = y.iter().copied().find(|&w| w != u && w != v) else { continue };
            let quad = [u, c2, v, c1];
            let f = self.face.get(t1 as usize).copied().unwrap_or(0);
            let Some(n) = self.quad_normal(quad, f) else { continue };
            let q = self.quad_quality(quad, n);
            if q > 0.0 && self.quad_valid(quad, n)? {
                candidates.push((q, *a, *b, t1, t2, quad));
            }
        }
        candidates.sort_by(|x, y| y.0.total_cmp(&x.0).then((x.1, x.2).cmp(&(y.1, y.2))));
        let mut used = vec![false; self.tris.len()];
        let mut elements: Vec<Element> = Vec::with_capacity(self.tris.len());
        let mut recombined = 0usize;
        for &(_, _, _, t1, t2, quad) in &candidates {
            let (i, j) = (t1 as usize, t2 as usize);
            if used.get(i).copied().unwrap_or(true) || used.get(j).copied().unwrap_or(true) {
                continue;
            }
            used[i] = true;
            used[j] = true;
            elements.push(Element { corners: quad.to_vec(), face: self.face.get(i).copied().unwrap_or(0) });
            recombined += 1;
        }
        for (t, tri) in self.tris.iter().enumerate() {
            if !used[t] {
                elements.push(Element { corners: tri.to_vec(), face: self.face.get(t).copied().unwrap_or(0) });
            }
        }
        let count = elements.iter().map(|e| e.corners.len()).sum::<usize>();
        if count > self.max_elements {
            return Err(Error::Limit(format!(
                "the split would make {count} quadrilaterals, more than the {} elements allowed: mesh coarser or allow more",
                self.max_elements
            )));
        }

        // Which triangle edges are curve edges, and on which curve.
        let mut curve_of: std::collections::BTreeMap<(u32, u32), Option<u32>> = std::collections::BTreeMap::new();
        for (a, b, r) in &groups {
            let Some(group) = edges.get(r.clone()) else { continue };
            if self.is_curve_edge(group) {
                curve_of.insert((*a, *b), self.edge_curve(*a, *b));
            }
        }

        fieldcraft_model::progress::check()?;
        // The split: one midpoint per edge, one centre per element.
        let mut mids: std::collections::BTreeMap<(u32, u32), u32> = std::collections::BTreeMap::new();
        let mut quads: Vec<[u32; 4]> = Vec::with_capacity(count);
        let mut quad_face: Vec<u32> = Vec::with_capacity(count);
        let mut curve_edges: Vec<(u32, u8, u32)> = Vec::new();
        for e in &elements {
            let n = e.corners.len();
            let mut m = Vec::with_capacity(n);
            for k in 0..n {
                let (a, b) = (e.corners[k], e.corners[(k + 1) % n]);
                let key = (a.min(b), a.max(b));
                let id = match mids.get(&key) {
                    Some(&id) => id,
                    None => {
                        // A curve edge's midpoint goes onto its curve; a curve edge whose curve
                        // is not known (a crease between corners no one curve joins) keeps its
                        // midpoint on the chord, fixed like a corner, so smoothing cannot pull it
                        // off the crease onto one face; any other onto the element's face.
                        let place = match curve_of.get(&key) {
                            Some(Some(c)) => Place::Curve(*c),
                            Some(None) => Place::Corner,
                            None => Place::Face(e.face),
                        };
                        let p = self.on_geometry(place, scale(add(self.pt(a), self.pt(b)), 0.5));
                        let id = index(self.points.len())?;
                        self.points.push(p);
                        self.place.push(place);
                        mids.insert(key, id);
                        id
                    }
                };
                m.push(id);
            }
            let centre = scale(e.corners.iter().fold([0.0; 3], |s, &v| add(s, self.pt(v))), 1.0 / n as f64);
            let z = index(self.points.len())?;
            self.points.push(self.on_geometry(Place::Face(e.face), centre));
            self.place.push(Place::Face(e.face));
            for k in 0..n {
                let q = index(quads.len())?;
                quads.push([e.corners[k], m[k], z, m[(k + n - 1) % n]]);
                quad_face.push(e.face);
                // Edge 1 (corner to the next midpoint) and edge 4 (the previous midpoint back to
                // the corner) halve the element's edges k and k − 1.
                let edge_curve = |i: usize| {
                    let (a, b) = (e.corners[i], e.corners[(i + 1) % n]);
                    curve_of.get(&(a.min(b), a.max(b))).copied().flatten()
                };
                if let Some(c) = edge_curve(k) {
                    curve_edges.push((q, 1, c));
                }
                if let Some(c) = edge_curve((k + n - 1) % n) {
                    curve_edges.push((q, 4, c));
                }
            }
        }
        curve_edges.sort_unstable();
        self.smooth_quads(&quads, &quad_face, sweeps)?;

        // Every corner turns left about its face's normal, or the mesh is refused.
        for (q, &f) in quads.iter().zip(&quad_face) {
            let ok = match self.quad_normal(*q, f) {
                Some(n) => self.quad_valid(*q, n)?,
                None => false,
            };
            if !ok {
                let at = self.pt(q[0]);
                return Err(Error::failed(crate::message![
                    "a quadrilateral shell element turned over against its face at ",
                    crate::message::point(at),
                    "; mesh with another size or tolerance"
                ]));
            }
        }

        // Quality and edge counts on the final mesh. Corner angles are quality's (a reflex corner
        // reads over 180°), so the report agrees with the reply's spread and with mesh.quality.
        let (mut lo, mut hi, mut poor) = (360.0f64, 0.0f64, 0usize);
        for q in &quads {
            let mut least = 360.0f64;
            for a in crate::quality::shape::quad_corner_angles(q.map(|v| self.pt(v))) {
                least = least.min(a);
                lo = lo.min(a);
                hi = hi.max(a);
            }
            if least < super::POOR_ANGLE {
                poor += 1;
            }
        }
        let mut uses: std::collections::BTreeMap<(u32, u32), usize> = std::collections::BTreeMap::new();
        for q in &quads {
            for k in 0..4 {
                let (a, b) = (q[k], q[(k + 1) % 4]);
                *uses.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        self.report.free_edges = uses.values().filter(|&&n| n == 1).count();
        self.report.junction_edges = uses.values().filter(|&&n| n > 2).count();
        self.report.min_angle = lo;
        self.report.max_angle = hi;
        self.report.poor = poor;
        self.report.recombined = recombined;
        Ok(ShellMesh {
            points: self.points,
            triangles: Vec::new(),
            tri_face: Vec::new(),
            quads,
            quad_face,
            curves: self.curves,
            curve_edges,
            report: self.report,
        })
    }

    /// Constrained Laplacian smoothing of the split mesh, `sweeps` times, in node order.
    fn smooth_quads(&mut self, quads: &[[u32; 4]], quad_face: &[u32], sweeps: usize) -> Result<()> {
        let n = self.points.len();
        let mut pairs: Vec<(u32, u32, bool)> = Vec::with_capacity(4 * quads.len());
        for q in quads {
            for k in 0..4 {
                let (a, b) = (q[k], q[(k + 1) % 4]);
                pairs.push((a.min(b), a.max(b), false));
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        // An edge is along a curve when both its ends are on that curve or one is a corner.
        let on_curve = |a: u32, b: u32| match (self.place_of(a), self.place_of(b)) {
            (Place::Curve(x), Place::Curve(y)) => x == y,
            (Place::Curve(_), Place::Corner) | (Place::Corner, Place::Curve(_)) => true,
            _ => false,
        };
        for p in pairs.iter_mut() {
            p.2 = on_curve(p.0, p.1);
        }
        let nbr = Rows::build(n, || pairs.iter().flat_map(|&(a, b, _)| [(a, b), (b, a)]));
        let along = Rows::build(n, || pairs.iter().filter(|p| p.2).flat_map(|&(a, b, _)| [(a, b), (b, a)]));
        let around = Rows::build(n, || quads.iter().enumerate().flat_map(|(e, q)| q.map(|v| (v, e as u32))));
        for _ in 0..sweeps {
            for v in 0..n as u32 {
                if (v as usize).is_multiple_of(super::GRAIN) {
                    fieldcraft_model::progress::check()?;
                }
                let place = self.place_of(v);
                let list = match place {
                    Place::Corner => continue,
                    Place::Face(_) => nbr.of(v),
                    Place::Curve(_) => along.of(v),
                };
                if list.is_empty() {
                    continue;
                }
                let avg = scale(list.iter().fold([0.0; 3], |s, &u| add(s, self.pt(u))), 1.0 / list.len() as f64);
                let target = self.on_geometry(place, avg);
                // The worst corner of the quadrilaterals around `v`, each against its face's
                // normal at that corner where it is now (a curved face's normal moves with it);
                // `None` when one has no normal or a corner turns over.
                let incident: Vec<usize> = around.of(v).iter().map(|&e| e as usize).collect();
                let worst = |w: &Work| -> Result<Option<f64>> {
                    let mut least = f64::INFINITY;
                    for &e in &incident {
                        let (Some(&q), Some(&f)) = (quads.get(e), quad_face.get(e)) else { return Ok(None) };
                        let Some(nrm) = w.quad_normal(q, f) else { return Ok(None) };
                        if !w.quad_valid(q, nrm)? {
                            return Ok(None);
                        }
                        least = least.min(w.quad_quality(q, nrm));
                    }
                    Ok(Some(least))
                };
                let before = worst(self)?;
                let old = self.pt(v);
                if let Some(x) = self.points.get_mut(v as usize) {
                    *x = target;
                }
                let keep = match (before, worst(self)?) {
                    (Some(b), Some(a)) => a >= b,
                    (None, Some(_)) => true,
                    (_, None) => false,
                };
                if !keep && let Some(x) = self.points.get_mut(v as usize) {
                    *x = old;
                }
            }
        }
        Ok(())
    }
}
