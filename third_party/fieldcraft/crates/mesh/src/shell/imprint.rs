//! Imprinting: a free edge of one face that lies on another face becomes an edge of that face
//! too, so the two meet in a T-junction (a leg trimmed against a wall it does not split).
//!
//! 1. **Vertices.** Each vertex of a free edge within the distance of a triangle of another face
//!    is put into that face's triangulation: it becomes the triangle's vertex it is nearest (when
//!    within the snap distance), splits the edge it lies on, or splits the triangle in three.
//! 2. **Segments.** Each free edge whose two ends went into other faces is recovered as a chain
//!    of their edges: from one end, the edge is followed through the fan of triangles round the
//!    current vertex (the one nearest its plane, where sheets meet); where it leaves the fan
//!    through an edge, that edge and the free edge are both split at the crossing (or at the
//!    vertex there, when the crossing is within the snap distance of it), until the far end is
//!    reached. The edge may cross from one face to the next on its way.
//!
//! Only free edges move or split, by at most the distance, and every split keeps the triangles'
//! orientation and faces; a segment that cannot be followed (it leaves the face) is left free and
//! counted. The walk is the straight walk through a triangulation (O. Devillers, S. Pion,
//! M. Teillaud, *Walking in a triangulation*, IJFCS 13(2):181–199, 2002), its crossings
//! inserted as Steiner points on the edges crossed, as a conforming triangulation inserts a
//! segment. Which edge it leaves through is decided by exact orientations ([`wedge`]).
//!
//! The nearest triangle is found in two steps: the input triangles near enough to have one split
//! from them within the distance, through a bounding-box tree over them (the projection's
//! [`Tree`]), whose size follows the triangles however unevenly the faces are tessellated; then in
//! each, the triangle split from it that holds its closest point, by a walk ([`Soup::locate`]),
//! and the search spreads from there ([`Soup::nearest_split`]).
//!
//! **Reach.** A corner of an input triangle ends within [`MAX_MOVE`] distances of where it was
//! given (a snap that would carry it, or the corners merged into it, further is not made), so a
//! split within the distance of `p` comes from an input triangle within `(1 + MAX_MOVE)` of it by
//! its given corners. Before any move the splits of input triangle `i` tile it. A split `s` within
//! the distance of `p` was within `1 + MAX_MOVE` distances unmoved, so the segment from `i`'s
//! closest point `qi` to a point of unmoved `s` stays within that (distance to `p` is convex), and
//! every split it meets is within `1 + 2·MAX_MOVE` of `p` after the moves, which is the bound of
//! the spread. The walk starts after the moves from the split holding `qi` in the projection,
//! whose point over `qi` is within `MAX_MOVE` of the plane, so it is inside the same bound.

use std::collections::{BTreeMap, BTreeSet};

use super::{FOLD_COSINE, P, index, normal};
use crate::predicates::{Axis, Point3, Sign, orient2d_projected, snap_to_domain};
use crate::tet::geometry::{Tree, closest_on_triangle};
use crate::vec3::{add, dist, dot, norm, scale, sub};
use crate::{Error, Result};

/// Most steps following one free edge through a face.
const MAX_WALK: usize = 100_000;
/// A vertex snaps onto a vertex or an edge of the triangle it lands in when within this fraction
/// of the triangle's shortest edge (and of the distance). Splitting an equilateral triangle's edge
/// a fifth from its end leaves a triangle with an 11° angle (the law of sines: sin C =
/// 0.2 sin 60° / √0.84); nearer the end it would be a sliver that the remesher only collapses.
const SNAP_FRACTION: f64 = 0.2;
/// A corner of an input triangle ends no further than this many distances from where it was
/// given, however many vertices were merged into one another on the way ([`Soup::attach`]).
const MAX_MOVE: f64 = 2.0;

#[cfg(test)]
thread_local! {
    /// Triangles imprinting has looked at on this thread (in the location walks and searches,
    /// and in the vertices' lists read to find an edge's triangles): the work a test bounds.
    pub(super) static LOCATED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Count `n` triangles looked at (tests only).
fn located(n: usize) {
    #[cfg(test)]
    LOCATED.with(|c| c.set(c.get() + n));
    #[cfg(not(test))]
    let _ = n;
}

/// The key of edge `u`–`v` in [`Soup`]'s edge lists: its ends in order.
fn edge_key(u: u32, v: u32) -> (u32, u32) {
    (u.min(v), u.max(v))
}

/// A free edge is followed through a triangle only when it lies within [`super::FOLD_ANGLE`] of
/// the triangle's plane: the sine of that angle, from its cosine.
pub(super) fn off_plane() -> f64 {
    (1.0 - FOLD_COSINE * FOLD_COSINE).sqrt()
}

/// What [`imprint`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Imprinted {
    /// Free-edge vertices put into another face.
    pub vertices: usize,
    /// Free edges recovered in another face (each now a junction of three triangles or more).
    pub edges: usize,
    /// Free edges with both ends put into other faces that could not be followed through them.
    pub left: usize,
    /// Searches that could not walk to the triangle a point lands in and compared every triangle
    /// split from an input triangle instead.
    pub scanned: usize,
}

struct Soup<'a> {
    points: &'a mut Vec<P>,
    tris: Vec<[u32; 3]>,
    face: Vec<u32>,
    alive: Vec<bool>,
    /// Per vertex, the triangles (alive or not) that use it.
    vt: Vec<Vec<u32>>,
    /// The tree over the input triangles' boxes (as given).
    tree: Tree,
    /// Per triangle, the input triangle it was split from; per input triangle, those split from
    /// it (alive or not), its corners as given, and the last triangle split from it (where a
    /// search for a point in it starts).
    origin: Vec<u32>,
    children: Vec<Vec<u32>>,
    input: Vec<[P; 3]>,
    last: Vec<u32>,
    distance: f64,
    max_elements: usize,
    live: usize,
    /// Per vertex merged into another ([`Soup::merge`]), the vertex it went into.
    merged: BTreeMap<u32, u32>,
    /// Per edge (its ends in order), the live triangles with it.
    edges: BTreeMap<(u32, u32), Vec<u32>>,
    /// Per vertex, where it was given.
    home: Vec<P>,
    /// Per vertex, the vertices (itself included) now at its place.
    members: Vec<Vec<u32>>,
    /// Searches in the triangles split from an input triangle that compared them all.
    scanned: std::cell::Cell<usize>,
}

impl<'a> Soup<'a> {
    /// The soup of triangles `tris` (of faces `face`) over `points`, each its own input triangle.
    fn new(points: &'a mut Vec<P>, tris: &[[u32; 3]], face: &[u32], distance: f64, max_elements: usize) -> Result<Soup<'a>> {
        let input: Vec<[P; 3]> = tris.iter().map(|tri| tri.map(|v| points.get(v as usize).copied().unwrap_or([0.0; 3]))).collect();
        let boxes: Vec<(P, P)> = input
            .iter()
            .map(|x| ([0, 1, 2].map(|k| x[0][k].min(x[1][k]).min(x[2][k])), [0, 1, 2].map(|k| x[0][k].max(x[1][k]).max(x[2][k]))))
            .collect();
        let n = points.len();
        let home = points.clone();
        let members = (0..index(n)?).map(|v| vec![v]).collect();
        let mut soup = Soup {
            points,
            tris: Vec::with_capacity(tris.len()),
            face: Vec::with_capacity(tris.len()),
            alive: Vec::with_capacity(tris.len()),
            vt: vec![Vec::new(); n],
            tree: Tree::build(&boxes),
            origin: Vec::with_capacity(tris.len()),
            children: vec![Vec::new(); tris.len()],
            input,
            last: vec![0; tris.len()],
            distance,
            max_elements,
            live: 0,
            merged: BTreeMap::new(),
            edges: BTreeMap::new(),
            home,
            members,
            scanned: std::cell::Cell::new(0),
        };
        for (i, (tri, f)) in tris.iter().zip(face.iter()).enumerate() {
            soup.add_tri(*tri, *f, index(i)?)?;
        }
        Ok(soup)
    }
}

impl Soup<'_> {
    fn pt(&self, v: u32) -> P {
        self.points.get(v as usize).copied().unwrap_or([0.0; 3])
    }

    fn tri(&self, t: u32) -> Option<[u32; 3]> {
        if self.alive.get(t as usize) == Some(&true) { self.tris.get(t as usize).copied() } else { None }
    }

    fn face_of(&self, t: u32) -> u32 {
        self.face.get(t as usize).copied().unwrap_or(u32::MAX)
    }

    /// Add triangle `tri` of face `f`, split from input triangle `from`.
    fn add_tri(&mut self, tri: [u32; 3], f: u32, from: u32) -> Result<()> {
        if self.live >= self.max_elements {
            return Err(Error::Limit(format!("imprinting reached the {} elements allowed", self.max_elements)));
        }
        let t = index(self.tris.len())?;
        self.tris.push(tri);
        self.link(t, tri);
        self.face.push(f);
        self.alive.push(true);
        self.live += 1;
        for v in tri {
            if let Some(l) = self.vt.get_mut(v as usize) {
                l.push(t);
            }
        }
        self.origin.push(from);
        if let Some(c) = self.children.get_mut(from as usize) {
            c.push(t);
        }
        if let Some(l) = self.last.get_mut(from as usize) {
            *l = t;
        }
        Ok(())
    }

    fn origin_of(&self, t: u32) -> u32 {
        self.origin.get(t as usize).copied().unwrap_or(u32::MAX)
    }

    fn kill(&mut self, t: u32) {
        if let Some(tri) = self.tri(t) {
            self.unlink(t, tri);
        }
        if let Some(a) = self.alive.get_mut(t as usize)
            && *a
        {
            *a = false;
            self.live -= 1;
        }
    }

    /// Add triangle `t` (corners `tri`) to its edges' lists.
    fn link(&mut self, t: u32, tri: [u32; 3]) {
        for k in 0..3 {
            self.edges.entry(edge_key(tri[k], tri[(k + 1) % 3])).or_default().push(t);
        }
    }

    /// Take triangle `t` (corners `tri`) off its edges' lists.
    fn unlink(&mut self, t: u32, tri: [u32; 3]) {
        for k in 0..3 {
            let key = edge_key(tri[k], tri[(k + 1) % 3]);
            if let Some(l) = self.edges.get_mut(&key) {
                l.retain(|&s| s != t);
                if l.is_empty() {
                    self.edges.remove(&key);
                }
            }
        }
    }

    fn add_point(&mut self, p: P) -> Result<u32> {
        let v = index(self.points.len())?;
        self.points.push(p);
        self.vt.push(Vec::new());
        self.home.push(p);
        self.members.push(vec![v]);
        Ok(v)
    }

    /// The live triangles with edge `u`–`v`, lowest first: one lookup in the edges' lists, so
    /// finding them costs the same however many triangles were made at `u` or `v`.
    fn edge_tris(&self, u: u32, v: u32) -> Vec<u32> {
        let mut l = self.edges.get(&edge_key(u, v)).cloned().unwrap_or_default();
        located(l.len());
        l.retain(|&t| self.tri(t).is_some());
        l.sort_unstable();
        l
    }

    /// Split every triangle on edge `u`–`v` through vertex `x`.
    fn split_edge(&mut self, u: u32, v: u32, x: u32) -> Result<()> {
        for t in self.edge_tris(u, v) {
            let Some(tri) = self.tri(t) else { continue };
            let Some(k) = (0..3).find(|&k| {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                (a == u && b == v) || (a == v && b == u)
            }) else {
                continue;
            };
            let (a, b, c) = (tri[k], tri[(k + 1) % 3], tri[(k + 2) % 3]);
            let (f, from) = (self.face_of(t), self.origin_of(t));
            self.kill(t);
            self.add_tri([a, x, c], f, from)?;
            self.add_tri([x, b, c], f, from)?;
        }
        Ok(())
    }

    /// Split triangle `t` in three through vertex `x`.
    fn split_tri(&mut self, t: u32, x: u32) -> Result<()> {
        let Some([a, b, c]) = self.tri(t) else { return Ok(()) };
        let (f, from) = (self.face_of(t), self.origin_of(t));
        self.kill(t);
        self.add_tri([a, b, x], f, from)?;
        self.add_tri([b, c, x], f, from)?;
        self.add_tri([c, a, x], f, from)
    }

    /// Make vertex `from` vertex `into`: its triangles use `into`, those that collapse go.
    fn merge(&mut self, from: u32, into: u32) {
        let list = self.vt.get(from as usize).cloned().unwrap_or_default();
        let mut collapsed = Vec::new();
        for t in list {
            let Some(tri) = self.tri(t) else { continue };
            if tri.contains(&into) {
                collapsed.push(self.origin_of(t));
                self.kill(t);
                continue;
            }
            let moved = tri.map(|v| if v == from { into } else { v });
            self.unlink(t, tri);
            self.link(t, moved);
            if let Some(slot) = self.tris.get_mut(t as usize) {
                *slot = moved;
            }
            if let Some(l) = self.vt.get_mut(into as usize) {
                l.push(t);
            }
        }
        if let Some(l) = self.vt.get_mut(from as usize) {
            l.clear();
        }
        // Where a collapse killed the last triangle split from an input triangle, a live one at
        // `into` takes its place (the walk starts there).
        for o in collapsed {
            if self.last.get(o as usize).is_some_and(|&l| self.tri(l).is_none())
                && let Some(&t) = self.vt.get(into as usize).into_iter().flatten().find(|&&t| self.tri(t).is_some() && self.origin_of(t) == o)
                && let Some(l) = self.last.get_mut(o as usize)
            {
                *l = t;
            }
        }
        let moved = self.members.get_mut(from as usize).map(std::mem::take).unwrap_or_default();
        if let Some(l) = self.members.get_mut(into as usize) {
            l.extend(moved);
        }
        self.merged.insert(from, into);
    }

    /// Whether every vertex now at `v`'s place, put at `x`, stays within [`MAX_MOVE`] distances
    /// of where it was given.
    fn may_move(&self, v: u32, x: P) -> bool {
        let limit = MAX_MOVE * self.distance;
        self.members.get(v as usize).into_iter().flatten().all(|&m| self.home.get(m as usize).is_some_and(|&h| dist(h, x) <= limit))
    }

    /// The live vertex `v` went into, following its merges.
    fn resolve(&self, mut v: u32) -> u32 {
        for _ in 0..=self.merged.len() {
            match self.merged.get(&v) {
                Some(&to) if to != v => v = to,
                _ => break,
            }
        }
        v
    }

    /// The faces of the live triangles at `v`.
    fn faces_at(&self, v: u32) -> Vec<u32> {
        let mut f: Vec<u32> = self.vt.get(v as usize).into_iter().flatten().filter(|&&t| self.tri(t).is_some()).map(|&t| self.face_of(t)).collect();
        f.sort_unstable();
        f.dedup();
        f
    }

    /// The nearest live triangle within the distance of `p` on a face not in `skip`, with the
    /// closest point on it; only the triangles split from the input triangles near `p` (by their
    /// corners as given, [`MAX_MOVE`] allowed for) are compared.
    fn nearest(&self, p: P, skip: &[u32]) -> Option<(u32, P)> {
        // Every triangle split from an input triangle has its face.
        let accept = |i: u32| !skip.contains(&self.face_of(i));
        let reach = (1.0 + MAX_MOVE) * self.distance;
        let mut best: Option<(f64, u32, P)> = None;
        for i in self.tree.within(p, reach, &accept) {
            let Some(x) = self.input.get(i as usize) else { continue };
            let qi = closest_on_triangle(p, x[0], x[1], x[2]);
            if dist(p, qi) > reach {
                continue;
            }
            let Some(t) = self.locate(i, qi, p) else { continue };
            let Some((d, t, q)) = self.nearest_split(i, t, p, reach + MAX_MOVE * self.distance) else { continue };
            if d <= self.distance && best.is_none_or(|(b, bt, _)| d < b || (d == b && t < bt)) {
                best = Some((d, t, q));
            }
        }
        best.map(|(_, t, q)| (t, q))
    }

    /// The nearest live triangle split from input triangle `i` to `p` (the lowest on a tie), with
    /// its distance and closest point, searched from `t` across edges past those beyond `bound`.
    fn nearest_split(&self, i: u32, t: u32, p: P, bound: f64) -> Option<(f64, u32, P)> {
        let mut best: Option<(f64, u32, P)> = None;
        let mut seen = BTreeSet::from([t]);
        let mut stack = vec![t];
        while let Some(s) = stack.pop() {
            located(1);
            let Some(tri) = self.tri(s) else { continue };
            let y = tri.map(|v| self.pt(v));
            let q = closest_on_triangle(p, y[0], y[1], y[2]);
            let d = dist(p, q);
            if best.is_none_or(|(b, bs, _)| d < b || (d == b && s < bs)) {
                best = Some((d, s, q));
            }
            if d > bound && s != t {
                continue;
            }
            for k in 0..3 {
                for n in self.edge_tris(tri[k], tri[(k + 1) % 3]) {
                    if self.origin_of(n) == i && seen.insert(n) {
                        stack.push(n);
                    }
                }
            }
        }
        best
    }

    /// The live triangle split from input triangle `i` that holds `q` (a point of it) seen along
    /// the axis most nearly its normal: a walk from the last triangle split from it across the
    /// edge `q` lies beyond, by exact orientations (Devillers, Pion and Teillaud 2002); where the
    /// splits end, the triangle the walk is in. A walk that cannot decide (a dead start, a flat
    /// projected split, a cycle) compares every split with `p` instead, and is counted.
    fn locate(&self, i: u32, q: P, p: P) -> Option<u32> {
        let children = self.children.get(i as usize)?;
        let corners = self.input.get(i as usize)?;
        let drop = dominant(normal(corners[0], corners[1], corners[2]));
        let point = |x: P| Point3::new(snap_to_domain(x[0]), snap_to_domain(x[1]), snap_to_domain(x[2])).ok();
        if let (Some(target), Some(&start)) = (point(q), self.last.get(i as usize)) {
            let mut t = start;
            for _ in 0..children.len() {
                located(1);
                let Some(tri) = self.tri(t) else { break };
                let Some(x) = tri.iter().map(|&v| point(self.pt(v))).collect::<Option<Vec<_>>>() else { break };
                let o = orient2d_projected(&x[0], &x[1], &x[2], drop);
                if o == Sign::Zero {
                    break;
                }
                let Some(k) = (0..3).find(|&k| orient2d_projected(&x[k], &x[(k + 1) % 3], &target, drop) == -o) else {
                    return Some(t);
                };
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                match self.edge_tris(a, b).into_iter().find(|&n| n != t && self.origin_of(n) == i) {
                    Some(next) => t = next,
                    None => return Some(t),
                }
            }
        }
        self.scanned.set(self.scanned.get() + 1);
        // The nearest of all the live triangles split from `i`, the lowest on a tie.
        let mut best: Option<(f64, u32)> = None;
        for &t in children {
            located(1);
            let Some(tri) = self.tri(t) else { continue };
            let x = tri.map(|v| self.pt(v));
            let d = dist(p, closest_on_triangle(p, x[0], x[1], x[2]));
            if best.is_none_or(|(b, _)| d < b) {
                best = Some((d, t));
            }
        }
        best.map(|(_, t)| t)
    }

    /// How close to a vertex or edge a point snaps onto it, near edges of length `shortest`.
    fn snap(&self, shortest: f64) -> f64 {
        self.distance.min(SNAP_FRACTION * shortest)
    }

    /// Put free vertex `v` into the nearest other face; returns the vertex it became.
    fn attach(&mut self, v: u32) -> Result<Option<u32>> {
        let own = self.faces_at(v);
        if own.is_empty() {
            return Ok(None);
        }
        let p = self.pt(v);
        let Some((t, q)) = self.nearest(p, &own) else { return Ok(None) };
        let Some(tri) = self.tri(t) else { return Ok(None) };
        let x = tri.map(|u| self.pt(u));
        let snap = self.snap(dist(x[0], x[1]).min(dist(x[1], x[2])).min(dist(x[2], x[0])));
        // Snaps move the vertex no further than the distance from where it was.
        let reach = self.distance;
        if let Some(k) = (0..3)
            .filter(|&k| dist(q, x[k]) <= snap && dist(p, x[k]) <= reach && self.may_move(v, x[k]))
            .min_by(|&a, &b| dist(q, x[a]).total_cmp(&dist(q, x[b])))
        {
            let w = tri[k];
            self.merge(v, w);
            return Ok(Some(w));
        }
        let on_edge = (0..3)
            .map(|k| {
                let (a, b) = (x[k], x[(k + 1) % 3]);
                (crate::tet::geometry::closest_on_segment(q, a, b), k)
            })
            .filter(|(c, _)| dist(*c, q) <= snap && dist(*c, p) <= reach && self.may_move(v, *c))
            .min_by(|a, b| dist(a.0, q).total_cmp(&dist(b.0, q)));
        // Where the vertex would go must keep every corner merged into it within reach.
        if !self.may_move(v, on_edge.map_or(q, |(c, _)| c)) {
            return Ok(None);
        }
        if let Some(pv) = self.points.get_mut(v as usize) {
            *pv = on_edge.map_or(q, |(c, _)| c);
        }
        match on_edge {
            Some((_, k)) => self.split_edge(tri[k], tri[(k + 1) % 3], v)?,
            None => self.split_tri(t, v)?,
        }
        Ok(Some(v))
    }

    /// Follow free edge `a`–`b` (of faces `own`) from `a` through the other faces; whether it
    /// got to `b`.
    fn walk(&mut self, a: u32, b: u32, own: &[u32]) -> Result<bool> {
        let other = |s: &Self, t: u32| s.tri(t).is_some() && !own.contains(&s.face_of(t));
        let mut cur = a;
        for _ in 0..MAX_WALK {
            if cur == b || self.edge_tris(cur, b).iter().any(|&t| other(self, t)) {
                return Ok(true);
            }
            let target = self.pt(b);
            let c = self.pt(cur);
            let d = sub(target, c);
            if norm(d) <= 0.0 {
                return Ok(false);
            }
            // The triangle of the fan round `cur` the edge leaves through: of those whose corner
            // at `cur` it passes through, the one nearest its plane (where sheets meet, the
            // others lie across it).
            let fan: Vec<u32> = self.vt.get(cur as usize).into_iter().flatten().copied().filter(|&t| other(self, t)).collect();
            let mut exit: Option<(f64, u32, u32, P, f64)> = None;
            let off_plane = off_plane();
            for t in fan {
                let Some(tri) = self.tri(t) else { continue };
                let Some(k) = (0..3).find(|&k| tri[k] == cur) else { continue };
                let (p, q) = (tri[(k + 1) % 3], tri[(k + 2) % 3]);
                let (pp, qp) = (self.pt(p), self.pt(q));
                let n = normal(c, pp, qp);
                let off = dot(d, n).abs() / (norm(d) * norm(n)).max(f64::MIN_POSITIVE);
                if off > off_plane || exit.is_some_and(|e| e.0 <= off) {
                    continue;
                }
                let Some(u) = crossing(c, pp, qp, target, n) else { continue };
                let x = add(pp, scale(sub(qp, pp), u));
                // The crossing must lie on what is left of the free edge. It is ahead of `cur`:
                // the exact `wedge` put the target inside the corner at `cur`, so the edge leaves
                // through `p`–`q`, which does not touch `cur`. It must not be beyond `b`: exactly
                // as the projection along the normal decides it ([`reaches`]).
                if !reaches(c, pp, qp, target, n) {
                    continue;
                }
                exit = Some((off, p, q, x, dist(pp, qp)));
            }
            let Some((_, p, q, x, len)) = exit else { return Ok(false) };
            let snap = self.snap(len);
            let next = if dist(x, self.pt(p)) <= snap {
                p
            } else if dist(x, self.pt(q)) <= snap {
                q
            } else {
                let nv = self.add_point(x)?;
                self.split_edge(p, q, nv)?;
                nv
            };
            if next == cur {
                return Ok(false);
            }
            // The free edge goes through the crossing too.
            self.split_edge(cur, b, next)?;
            cur = next;
        }
        Ok(false)
    }
}

/// Imprint the free edges of `tris` on the other faces they lie on within `distance`.
pub fn imprint(points: &mut Vec<P>, tris: &mut Vec<[u32; 3]>, face: &mut Vec<u32>, distance: f64, max_elements: usize) -> Result<Imprinted> {
    let mut report = Imprinted::default();
    if !(distance > 0.0 && distance.is_finite()) {
        return Ok(report);
    }
    // The free edges, each with the face of its one triangle.
    let edges = super::edge_list(tris);
    let free: Vec<(u32, u32, u32)> = super::edge_groups(&edges)
        .into_iter()
        .filter(|(_, _, r)| r.len() == 1)
        .filter_map(|(a, b, r)| Some((a, b, *face.get(edges.get(r.start)?.2 as usize)?)))
        .collect();
    if free.is_empty() {
        return Ok(report);
    }
    let mut soup = Soup::new(points, tris, face, distance, max_elements)?;
    // 1. Vertices.
    let mut vertices: Vec<u32> = free.iter().flat_map(|&(a, b, _)| [a, b]).collect();
    vertices.sort_unstable();
    vertices.dedup();
    let mut became: BTreeMap<u32, u32> = BTreeMap::new();
    for v in vertices {
        if let Some(to) = soup.attach(v)? {
            became.insert(v, to);
            report.vertices += 1;
        }
    }
    // 2. Segments.
    for (a, b, f) in free {
        // An end that went into another face, or one already shared with another face (a corner
        // the two faces have in common); followed to the vertex it is now.
        let end = |v: u32| became.get(&v).copied().or_else(|| soup.faces_at(v).iter().any(|&g| g != f).then_some(v)).map(|v| soup.resolve(v));
        let (Some(va), Some(vb)) = (end(a), end(b)) else { continue };
        // Two shared corners and no attachment: the edge was never put into another face.
        if !became.contains_key(&a) && !became.contains_key(&b) {
            continue;
        }
        if va == vb {
            continue;
        }
        if soup.walk(va, vb, &[f])? {
            report.edges += 1;
        } else {
            report.left += 1;
        }
    }
    report.scanned = soup.scanned.get();
    let (mut new_tris, mut new_face) = (Vec::new(), Vec::new());
    for (t, tri) in soup.tris.iter().enumerate() {
        if soup.alive.get(t) == Some(&true) {
            new_tris.push(*tri);
            new_face.push(soup.face.get(t).copied().unwrap_or(0));
        }
    }
    *tris = new_tris;
    *face = new_face;
    Ok(report)
}

/// The coordinate axis most nearly along `n`: dropping it projects a plane of normal `n` with the
/// least distortion.
fn dominant(n: P) -> Axis {
    if n[0].abs() >= n[1].abs() && n[0].abs() >= n[2].abs() {
        Axis::X
    } else if n[1].abs() >= n[2].abs() {
        Axis::Y
    } else {
        Axis::Z
    }
}

/// When the direction from `c` to `target` lies in the corner of triangle `c, p, q` (normal `n`)
/// at `c`, its edges included, the exact orientations of `p` and of `q` against the line from
/// `c` to `target` (opposite, or one of them zero) and the axis dropped: exact orientation tests
/// ([`crate::predicates`]) in the coordinate plane most nearly the triangle's, the target
/// projected into it.
fn wedge(c: P, p: P, q: P, target: P, n: P) -> Option<(Sign, Sign, Axis)> {
    let drop = dominant(n);
    let point = |x: P| Point3::new(snap_to_domain(x[0]), snap_to_domain(x[1]), snap_to_domain(x[2])).ok();
    let (c, p, q, t) = (point(c)?, point(p)?, point(q)?, point(target)?);
    let o = orient2d_projected(&c, &p, &q, drop);
    let (sp, sq) = (orient2d_projected(&c, &t, &p, drop), orient2d_projected(&c, &t, &q, drop));
    // In the corner: p on the line's right of o's sense or on it, q on its left or on it.
    (o != Sign::Zero && sp != o && sq != -o).then_some((sp, sq, drop))
}

/// Whether the segment from `c` to `target` reaches edge `p`–`q` of triangle `c, p, q` (normal
/// `n`): `target` is not strictly on `c`'s side of the line through it, by exact orientations in
/// the projection along the normal's dominant axis.
fn reaches(c: P, p: P, q: P, target: P, n: P) -> bool {
    let drop = dominant(n);
    let point = |x: P| Point3::new(snap_to_domain(x[0]), snap_to_domain(x[1]), snap_to_domain(x[2])).ok();
    let (Some(c), Some(p), Some(q), Some(t)) = (point(c), point(p), point(q), point(target)) else { return false };
    orient2d_projected(&p, &q, &t, drop) != orient2d_projected(&p, &q, &c, drop)
}

/// Where the line from `c` towards `target` leaves triangle `c, p, q` (normal `n`) through its
/// edge `p`–`q`, as the fraction `u` of the way from `p` to `q`; none when the direction is not in
/// the triangle's corner at `c` ([`wedge`]). The side each end lies on is exact; the values of
/// the orientations (`u = a / (a − b)` for `a`, `b` those of `p` and `q`) only place the point.
fn crossing(c: P, p: P, q: P, target: P, n: P) -> Option<f64> {
    let (sp, sq, drop) = wedge(c, p, q, target, n)?;
    match (sp, sq) {
        // The target is `c` itself, seen along the axis.
        (Sign::Zero, Sign::Zero) => None,
        (Sign::Zero, _) => Some(0.0),
        (_, Sign::Zero) => Some(1.0),
        _ => {
            let (i, j) = drop.projected();
            let orient = |x: P| (target[i] - c[i]) * (x[j] - c[j]) - (target[j] - c[j]) * (x[i] - c[i]);
            let (a, b) = (orient(p), orient(q));
            // Rounding can make them both zero although their signs are not: no crossing is
            // placed then (the walk tries the fan's other triangles, else leaves the edge free).
            let u = a / (a - b);
            u.is_finite().then(|| u.clamp(0.0, 1.0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_finds_a_moved_split_whose_input_triangle_ranks_second() {
        // Face 0 lies 0.15 above p, out of reach (0.1). Face 1 was given 0.16 below p, ranking it
        // second by its corners as given, but its corners have since moved 0.08 towards p (an
        // earlier imprint), which brings it within reach.
        let mut points = vec![[-1.0, -1.0, 0.15], [1.0, -1.0, 0.15], [0.0, 1.0, 0.15], [-1.0, -1.0, -0.16], [1.0, -1.0, -0.16], [0.0, 1.0, -0.16]];
        let soup = Soup::new(&mut points, &[[0, 1, 2], [3, 4, 5]], &[0, 1], 0.1, 100).unwrap();
        for v in 3..6 {
            soup.points[v][2] = -0.08;
        }
        let (t, q) = soup.nearest([0.0, 0.0, 0.0], &[2]).unwrap();
        assert_eq!(t, 1);
        assert!((q[2] + 0.08).abs() < 1e-12, "{q:?}");
        // Out of every face's reach, nothing.
        assert!(soup.nearest([0.0, 0.0, 0.5], &[2]).is_none());
    }

    #[test]
    fn nearest_compares_the_splits_beside_the_one_holding_the_closest_point_in_the_plane() {
        // Input triangle a, b, c split at x, then c moved 0.1 out of the plane (an earlier
        // imprint). p's closest point in the plane lies in a, b, x (0.10005 from p, out of
        // reach), but the split b, c, x beside it, bent towards p, is 0.0997 from it.
        let mut points = vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
        let mut soup = Soup::new(&mut points, &[[0, 1, 2]], &[0], 0.1, 100).unwrap();
        let x = soup.add_point([0.5, 0.5, 0.0]).unwrap();
        soup.split_tri(0, x).unwrap();
        soup.points[2] = [0.0, 2.0, 0.1];
        let p = [0.75, 0.4166, 0.10005];
        let (t, q) = soup.nearest(p, &[1]).unwrap();
        assert_eq!(soup.tri(t), Some([1, 2, x]));
        assert!(dist(p, q) < 0.0998, "{q:?}");
    }

    #[test]
    fn an_edges_triangles_are_found_without_reading_its_ends_histories() {
        // a–b is shared by two triangles; 1000 vertices are put one after another into the
        // triangle beside it that keeps a–b, so a and b gain a triangle each time, but a–b's
        // triangles are still found by looking at two.
        let mut points = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.5, 1.0, 0.0], [0.5, -1.0, 0.0]];
        let mut soup = Soup::new(&mut points, &[[0, 1, 2], [1, 0, 3]], &[0, 0], 0.1, 10_000).unwrap();
        let mut t = 0;
        for k in 1..=1000 {
            let x = soup.add_point([0.5, 0.5 / f64::from(k), 0.0]).unwrap();
            soup.split_tri(t, x).unwrap();
            t = soup.edge_tris(0, 1).into_iter().find(|&s| soup.origin_of(s) == 0).unwrap();
        }
        LOCATED.with(|c| c.set(0));
        let found = soup.edge_tris(0, 1);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(LOCATED.with(std::cell::Cell::get), 2);
    }

    #[test]
    fn locating_where_corners_moved_inward_leaves_the_splits_without_scanning() {
        // Input triangle a, b, c split at x; a then moved inward (an earlier imprint), so the
        // closest point of the given triangle to p lies beyond the splits' edge. The walk ends
        // in the split it left through and no search compares every split.
        let mut points = vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        let mut soup = Soup::new(&mut points, &[[0, 1, 2]], &[0], 0.1, 100).unwrap();
        let x = soup.add_point([1.0, 1.0, 0.0]).unwrap();
        soup.split_tri(0, x).unwrap();
        soup.points[0] = [0.12, 0.05, 0.0];
        let p = [0.1, 0.04, 0.03];
        let (t, q) = soup.nearest(p, &[1]).unwrap();
        assert_eq!(soup.scanned.get(), 0);
        let brute = (0..soup.tris.len() as u32)
            .filter_map(|s| soup.tri(s).map(|tri| (s, tri.map(|v| soup.pt(v)))))
            .map(|(s, y)| (dist(p, closest_on_triangle(p, y[0], y[1], y[2])), s))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        assert_eq!(t, brute.1);
        assert!((dist(p, q) - brute.0).abs() < 1e-12);
    }

    #[test]
    fn a_chain_of_merges_never_carries_a_corner_beyond_the_reach() {
        // Four sheets each with a corner 0.08 from the next's (the distance is 0.1): the first
        // corner merges into the second's, that into the third's; the third would carry the first
        // 0.24 from where it was given, past twice the distance, so it stays.
        let (d, step) = (0.1, 0.08);
        let mut points = Vec::new();
        let mut tris = Vec::new();
        for k in 0..4u32 {
            let x = step * f64::from(k);
            points.extend([[x, 0.0, 0.0], [x + 1.0, 1.0, 0.0], [x, 1.0, 0.5]]);
            tris.push([3 * k, 3 * k + 1, 3 * k + 2]);
        }
        let mut soup = Soup::new(&mut points, &tris, &[0, 1, 2, 3], d, 1000).unwrap();
        assert_eq!(soup.attach(0).unwrap(), Some(3));
        assert_eq!(soup.attach(3).unwrap(), Some(6));
        assert_eq!(soup.attach(6).unwrap(), None);
        for (v, home) in soup.home.clone().into_iter().enumerate().take(12) {
            assert!(dist(home, soup.pt(soup.resolve(v as u32))) <= MAX_MOVE * d, "vertex {v}");
        }
    }
}
