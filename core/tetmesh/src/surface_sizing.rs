// SPDX-License-Identifier: MIT
//! The surface sized to the field before the volume is meshed
//! (mitcad#5585).
//!
//! The kernel's triangulation follows the geometry only: a plane face with
//! holes is a fan of long, thin triangles from the holes to its far
//! corners, and a long face is a strip of triangles as long as the face.
//! The constrained Delaunay tetrahedralisation keeps every surface edge,
//! and an edge whose diametral sphere holds another surface point is not
//! Delaunay, so it is split until no point is that near. On a plate that
//! puts points at the plate's thickness along every long edge, many times
//! the points the size field asks for, which the volume mesher's
//! coarsening cannot take out of the boundary again; on a long profile it
//! exceeds the points the tetrahedralisation may add, and the body is
//! refused as if its mesh needed too many elements.
//!
//! So the surface is first made of triangles of the field's size, as a
//! surface mesher makes them before the volume. An edge longer than
//! [`SPLIT`] times the field's size at its middle is split there, the
//! longest against its size first (M.-C. Rivara, *New longest-edge
//! algorithms for the refinement and/or improvement of unstructured
//! triangulations*, IJNME 40(18):3313–3324, 1997), and the edges inside a
//! face are flipped to the Delaunay criterion (C. L. Lawson, *Software for
//! C¹ surface interpolation*, Mathematical Software III, Academic Press
//! 1977), round after round until no edge is too long. 4/3 is the split
//! bound of isotropic remeshing (M. Botsch and L. Kobbelt, *A remeshing
//! approach to multiresolution modeling*, SGP 2004).
//!
//! The surface keeps its shape within the triangulation's own tolerance. A
//! new point is the middle of an edge of the triangulation, so it lies on
//! the face's facets (on the edge between two faces for an edge there). An
//! edge is flipped only between two triangles of one face: two that lie in
//! one plane always (which changes how the plane is divided and not the
//! surface), two on a curved face only when the new pair lies within half
//! the triangulation's deviation of the old one and turns from it by less
//! than its angle ([`SurfaceTolerance`]). Without those flips a curved
//! face kept the kernel's needles (a strip along a fillet, three corners
//! nearly in line at a trim), split into more needles, and the
//! tetrahedralisation added points along them. Edges between faces and
//! sharp edges inside a face are never flipped. The volume mesher puts the
//! boundary points onto the exact surfaces afterwards, the new ones as the
//! kernel's own.
//!
//! Splits and flips alone leave the kernel's short edges and its points
//! where they were: a cylinder of a small radius kept its needles and was
//! refused for the points its tetrahedralisation needed (mitcad#5558). So
//! the sized surface is then remeshed isotropically, as Botsch and Kobbelt
//! do, for [`RELAX_ROUNDS`] rounds: an edge shorter than [`COLLAPSE`] times
//! the size is collapsed into one of its points (a point inside a face
//! anywhere in it, one on an edge between faces only along that edge,
//! corners never, and never the last triangle of a face: a face narrower
//! than the size otherwise lost its points to collapses along its edges
//! until it was gone from the mesh; only when no triangle round it turns
//! over or gets a smaller angle than it had or than 30°), long edges are
//! split and edges
//! flipped as above, and each point is moved towards the middle of its
//! neighbours (along its edge for one on an edge between faces) and put
//! back on the face's exact surface (FieldCraft's `Tessellation`), kept
//! only where no triangle round it gets worse. A collapse or a move whose
//! triangles would meet another triangle of the surface (the other side
//! of a wall thinner than the size, found through a grid of the triangles'
//! boxes and FieldCraft's exact triangle test) is not made, so the sheets of
//! a thin wall keep apart. After the rounds every point still off its
//! face's exact surface or its edge's curve (a split's middle whose
//! smoothing move was refused) is put onto it where its triangles keep
//! their way and cross no other triangle (mitcad#5951): left on a chord,
//! the volume mesher could not snap it where an element across a thin
//! wall would turn over, and on concave faces it lay outside the body. A
//! remeshed surface the volume mesher still
//! refuses is not used: the body is sized by splits and flips alone
//! (`unrelaxed`).

use std::collections::VecDeque;
use std::time::Instant;

use fieldcraft_mesh::predicates::Point3;
use fieldcraft_mesh::size::SizeField;
use fieldcraft_mesh::surface::intersect::surface_pair_intersects;
use fieldcraft_mesh::surface::{BoundarySurface, SurfaceOptions};
use fieldcraft_mesh::tet::geometry::{AnalyticSurface, Tessellation};
use fieldcraft_model::progress;
use mitcad_vec3::{self as v3, Vec3};

use crate::field::{FieldSettings, size_field};
use crate::hash::{IdMap, IdSet};
use crate::sizes::SurfaceTolerance;
use crate::stages;

/// An edge longer than this times the field's size at its middle is
/// split.
pub const SPLIT: f64 = 4.0 / 3.0;

/// An edge shorter than this times the field's size at its middle is
/// collapsed when that keeps the surface (mitcad#5558): the lower bound of
/// isotropic remeshing (Botsch and Kobbelt 2004), so that an edge's length
/// ends between this and [`SPLIT`] times the size.
pub const COLLAPSE: f64 = 4.0 / 5.0;

/// The rounds of collapses, flips and smoothing after the splits
/// (mitcad#5558, [`relax`]).
pub const RELAX_ROUNDS: usize = 6;

/// A smoothing move is kept when the smallest angle of the triangles round
/// the point does not fall, or stays above this (radians, 30°): a move
/// toward the middle of its neighbours that equalises a fan of good
/// triangles may take a little from the best of them.
const SMOOTH_GOOD: f64 = std::f64::consts::PI / 6.0;

/// A smoothing move shorter than this times the point's longest edge is not
/// made: it turns no edge by more than 0.6° and changes no triangle's angles
/// by more than that, while the last rounds spent most of their time on such
/// moves of a surface that had settled (mitcad#5585).
const STILL: f64 = 0.01;

/// A point slid along its face's exact surface is taken as it is within
/// this times its longest edge of the move asked for (an edge across a
/// quarter turn of a cylinder lies 0.21 of its length off it); further away
/// it is on another part of the surface.
const SLIDE_NEAR: f64 = 0.25;

/// The most points the sized surface may have: the volume mesher's own
/// limit on the points of a mesh (FieldCraft's `QualityOptions::max_points`
/// default). A surface that needs more is left with longer edges, and the
/// volume mesher refuses it at its limit.
pub const MAX_POINTS: usize = 1_000_000;

/// Two triangles lie in one plane when their normals turn by less than
/// this (radians): a flip between them changes the surface by less than a
/// thousandth of their size, far within the triangulation's own deviation
/// from the faces. The facets of a curved face turn by much more.
const PLANAR_TURN: f64 = 1e-3;

/// A triangle whose smallest angle is below this (radians, 5°) is a
/// needle: the diagnosis counts them before and after the sizing.
pub const NEEDLE: f64 = 5.0 * std::f64::consts::PI / 180.0;

/// A flip must make the two angles facing the edge add up to more than π
/// by this much (radians), so round-off cannot flip an edge back and
/// forth.
const DELAUNAY_SLACK: f64 = 1e-9;

/// The most passes of [`sized_boundary`]: the field is sampled at the
/// surface's points, so the kernel's few points on a long face miss a
/// curvature or a local size in its middle; each pass reads the field again from
/// the surface the last one made.
pub const PASSES: usize = 4;

/// The most rounds of splits and flips: each round halves the edges that
/// are too long, so 64 rounds take an edge from the size of the universe
/// down to an atom's.
const MAX_ROUNDS: usize = 64;

/// The most flips of one round, per edge of the surface.
const FLIPS_PER_EDGE: usize = 8;

/// The edges whose sizes one task looks up ([`Work::ratios`]).
const LOOK_UPS: usize = 512;

/// The short edges or the points one task tries ([`Work::may_collapse`],
/// [`Work::smooth`]).
const TRIES: usize = 64;

/// The points whose moves are found at once ([`Work::smooth`]): more, and
/// more of them have a neighbour moved before their turn and are found
/// again; fewer, and the threads wait for each other more often.
const AT_ONCE: usize = 2048;

/// No triangle: a free slot of an edge's pair.
const NONE: u32 = u32::MAX;

/// What sizing the surface did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceSizing {
    /// The surface as given (welded).
    pub given_points: usize,
    pub given_triangles: usize,
    /// The sized surface.
    pub points: usize,
    pub triangles: usize,
    pub splits: usize,
    pub flips: usize,
    pub rounds: usize,
    /// The passes, each with the field read from the last one's surface.
    pub passes: usize,
    /// Why it stopped with edges still longer than the bound; none when
    /// every edge is within it.
    pub stopped: Option<String>,
    /// The triangles with an angle below [`NEEDLE`], as given and as
    /// sized.
    pub given_needles: usize,
    pub needles: usize,
    /// Edges collapsed and points moved on their faces by the remeshing
    /// after the splits (mitcad#5558).
    pub collapses: usize,
    pub moves: usize,
    /// Whether the remeshing was left out because its surface crossed
    /// itself (a point moved through a thin wall).
    pub unrelaxed: bool,
    /// Points on free-form faces put onto their reference triangulation
    /// ([`Work::lift`]).
    pub lifted: usize,
    /// Points put onto their exact surfaces and curves after the remeshing
    /// ([`Work::snap`], mitcad#5951).
    pub snapped: usize,
}

/// Where a point of the surface goes on the finer reference triangulation
/// of the free-form faces (`crate::reference`): for the face `[f]` it lies
/// inside or the faces `[f, g]` whose edge it lies on (the canonical tags
/// of the surface being sized); none where those faces are analytic or the
/// surface has no reference.
pub(crate) type Onto<'a> = &'a dyn Fn(&[u32], Vec3) -> Option<Vec3>;

impl SurfaceSizing {
    /// This sizing followed by `next` on its surface.
    fn then(&mut self, next: &SurfaceSizing) {
        self.points = next.points;
        self.triangles = next.triangles;
        self.needles = next.needles;
        self.splits += next.splits;
        self.flips += next.flips;
        self.collapses += next.collapses;
        self.moves += next.moves;
        self.lifted += next.lifted;
        self.snapped += next.snapped;
        self.unrelaxed |= next.unrelaxed;
        self.rounds += next.rounds;
        self.passes += next.passes;
        self.stopped.clone_from(&next.stopped);
    }
}

/// How long sizing a surface took, by its parts (seconds; the diagnosis
/// reads them, mitcad#5585): the size fields read from the surfaces
/// (`field`), the splits and flips to the field (`split`), the remeshing
/// rounds after them (`relax`) and the volume mesher's check of each sized
/// surface (`check`). Apart from [`SurfaceSizing`], whose counts are the
/// same on every run.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SizingSeconds {
    pub field: f64,
    pub split: f64,
    pub relax: f64,
    pub check: f64,
}

impl SizingSeconds {
    fn add(&mut self, other: &SizingSeconds) {
        self.field += other.field;
        self.split += other.split;
        self.relax += other.relax;
        self.check += other.check;
    }
}

/// A sized surface: points, counterclockwise triangles seen from outside
/// and each triangle's face, with what was done.
pub struct SizedSurface {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub tri_face: Vec<u32>,
    pub report: SurfaceSizing,
    /// How long its splits and its remeshing took.
    pub seconds: SizingSeconds,
}

fn key(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

fn middle(a: Vec3, b: Vec3) -> Vec3 {
    v3::scale(v3::add(a, b), 0.5)
}

/// The angle at `c` between the directions to `a` and to `b` (radians).
fn angle_at(c: Vec3, a: Vec3, b: Vec3) -> f64 {
    let (u, w) = (v3::sub(a, c), v3::sub(b, c));
    v3::norm(v3::cross(u, w)).atan2(v3::dot(u, w))
}

/// The unit normal of the triangle `a`, `b`, `c` (counterclockwise), none
/// for a triangle with no area against its edges' lengths.
fn normal(a: Vec3, b: Vec3, c: Vec3) -> Option<Vec3> {
    let (u, w) = (v3::sub(b, a), v3::sub(c, a));
    let n = v3::cross(u, w);
    let area = v3::norm(n);
    let scale = v3::norm(u) * v3::norm(w);
    (area > 1e-12 * scale && area.is_finite()).then(|| v3::scale(n, 1.0 / area))
}

/// The working surface: its triangles by edge, and the edges that stay.
#[derive(Default)]
struct Work {
    points: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    face: Vec<u32>,
    /// Each edge's two triangles.
    edges: IdMap<(u32, u32), [u32; 2]>,
    /// The edges between faces and the sharp edges inside one.
    fixed: IdSet<(u32, u32)>,
    /// The edges of the triangles made or moved since the last flips
    /// ([`Work::delaunay`]): only they can have become worth one.
    changed: Vec<(u32, u32)>,
    /// Which faces are planes, by tag (faces past its end are not).
    plane: Vec<bool>,
    planar_cos: f64,
    /// How far a flip on a curved face may move the surface (mm), and the
    /// cosine of how far it may turn a facet.
    gap: f64,
    turn_cos: f64,
}

/// The distance between the lines through `a`–`b` and `c`–`d`: how far
/// flipping the diagonal `a`–`b` of the quadrilateral `a`, `d`, `b`, `c`
/// to `c`–`d` moves its surface (infinite for parallel diagonals).
fn diagonal_gap(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> f64 {
    let n = v3::cross(v3::sub(b, a), v3::sub(d, c));
    let length = v3::norm(n);
    if length > 0.0 && length.is_finite() {
        v3::dot(v3::sub(c, a), n).abs() / length
    } else {
        f64::INFINITY
    }
}

/// The smallest angle of the triangle `a`, `b`, `c` (radians).
pub fn smallest_angle(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    angle_at(a, b, c)
        .min(angle_at(b, c, a))
        .min(angle_at(c, a, b))
}

impl Work {
    fn point(&self, v: u32) -> Vec3 {
        self.points.get(v as usize).copied().unwrap_or_default()
    }

    fn triangle(&self, t: u32) -> [u32; 3] {
        self.triangles.get(t as usize).copied().unwrap_or([NONE; 3])
    }

    fn face_of(&self, t: u32) -> u32 {
        self.face.get(t as usize).copied().unwrap_or(NONE)
    }

    fn link(&mut self, t: u32) {
        let tri = self.triangle(t);
        for k in 0..3 {
            let e = key(tri[k], tri[(k + 1) % 3]);
            self.changed.push(e);
            let slot = self.edges.entry(e).or_insert([NONE, NONE]);
            if slot[0] == NONE {
                slot[0] = t;
            } else {
                slot[1] = t;
            }
        }
    }

    fn unlink(&mut self, t: u32) {
        let tri = self.triangle(t);
        for k in 0..3 {
            let e = key(tri[k], tri[(k + 1) % 3]);
            if let Some(slot) = self.edges.get_mut(&e) {
                for s in slot.iter_mut() {
                    if *s == t {
                        *s = NONE;
                    }
                }
                if *slot == [NONE, NONE] {
                    self.edges.remove(&e);
                }
            }
        }
    }

    fn set(&mut self, t: u32, tri: [u32; 3]) {
        if let Some(x) = self.triangles.get_mut(t as usize) {
            *x = tri;
        }
    }

    /// The triangle that runs along edge `a`→`b`, and its third corner.
    fn along(&self, a: u32, b: u32) -> Option<(u32, u32)> {
        let slot = self.edges.get(&key(a, b))?;
        slot.iter().filter(|&&t| t != NONE).find_map(|&t| {
            let tri = self.triangle(t);
            (0..3)
                .find(|&k| tri[k] == a && tri[(k + 1) % 3] == b)
                .map(|k| (t, tri[(k + 2) % 3]))
        })
    }

    /// Split edge `a`–`b` at its middle; false when the edge does not have
    /// a triangle along each way.
    fn split(&mut self, a: u32, b: u32) -> bool {
        let (Some((t1, c)), Some((t2, d))) = (self.along(a, b), self.along(b, a)) else {
            return false;
        };
        let Ok(m) = u32::try_from(self.points.len()) else {
            return false;
        };
        let Ok(n1) = u32::try_from(self.triangles.len()) else {
            return false;
        };
        let n2 = n1 + 1;
        self.points.push(middle(self.point(a), self.point(b)));
        let (f1, f2) = (self.face_of(t1), self.face_of(t2));
        self.unlink(t1);
        self.unlink(t2);
        // a→b→c becomes a→m→c and m→b→c; b→a→d becomes b→m→d and m→a→d.
        self.set(t1, [a, m, c]);
        self.set(t2, [b, m, d]);
        self.triangles.push([m, b, c]);
        self.face.push(f1);
        self.triangles.push([m, a, d]);
        self.face.push(f2);
        for t in [t1, t2, n1, n2] {
            self.link(t);
        }
        if self.fixed.remove(&key(a, b)) {
            self.fixed.insert(key(a, m));
            self.fixed.insert(key(m, b));
        }
        true
    }

    /// Whether two unit normals point the same way within
    /// [`PLANAR_TURN`].
    fn same_plane(&self, n: Option<Vec3>, m: Option<Vec3>) -> bool {
        match (n, m) {
            (Some(n), Some(m)) => v3::dot(n, m) >= self.planar_cos,
            _ => false,
        }
    }

    /// Flip edge `a`–`b` to the other diagonal of its two triangles when
    /// they lie on one face, the other diagonal is not an edge yet, the
    /// angles facing `a`–`b` add up to more than π (the Delaunay
    /// criterion), and the new pair keeps the surface: both new triangles
    /// have area and face the old pair's way (the quadrilateral is convex),
    /// in the old pair's plane when it is one, else within the gap and the
    /// turn the surface's tolerance allows ([`size_surface`]). Returns the
    /// four edges round it when it flipped.
    fn flip(&mut self, a: u32, b: u32) -> Option<[(u32, u32); 4]> {
        if self.fixed.contains(&key(a, b)) {
            return None;
        }
        let (t1, c) = self.along(a, b)?;
        let (t2, d) = self.along(b, a)?;
        if c == d || self.face_of(t1) != self.face_of(t2) || self.edges.contains_key(&key(c, d)) {
            return None;
        }
        let (pa, pb, pc, pd) = (self.point(a), self.point(b), self.point(c), self.point(d));
        if angle_at(pc, pa, pb) + angle_at(pd, pb, pa) <= std::f64::consts::PI + DELAUNAY_SLACK {
            return None;
        }
        // The quadrilateral a, d, b, c counterclockwise: a→d→c and d→b→c.
        let (m1, m2) = (normal(pa, pd, pc), normal(pd, pb, pc));
        let (n1, n2) = (normal(pa, pb, pc), normal(pb, pa, pd));
        let keeps = if self.same_plane(n1, n2) {
            self.same_plane(n1, m1) && self.same_plane(n1, m2)
        } else {
            // The old pair's way, weighted by area, so that a needle's
            // uncertain normal counts for little.
            let way = v3::add(
                v3::cross(v3::sub(pb, pa), v3::sub(pc, pa)),
                v3::cross(v3::sub(pa, pb), v3::sub(pd, pb)),
            );
            let length = v3::norm(way);
            let turns_within = |m: Option<Vec3>| {
                m.is_some_and(|m| length > 0.0 && v3::dot(m, way) >= self.turn_cos * length)
            };
            turns_within(m1) && turns_within(m2) && diagonal_gap(pa, pb, pc, pd) <= self.gap
        };
        if !keeps {
            return None;
        }
        self.unlink(t1);
        self.unlink(t2);
        self.set(t1, [a, d, c]);
        self.set(t2, [d, b, c]);
        self.link(t1);
        self.link(t2);
        Some([key(a, d), key(d, b), key(b, c), key(c, a)])
    }

    /// The edges of the triangles `ring`, whose corners moved, are looked
    /// at by the next flips.
    fn touch(&mut self, ring: &[u32]) {
        for &t in ring {
            let tri = self.triangle(t);
            for k in 0..3 {
                self.changed.push(key(tri[k], tri[(k + 1) % 3]));
            }
        }
    }

    /// Lawson's flips from every edge inside a face whose triangles were
    /// made or moved since the last ones; returns the flips. Whether an edge
    /// is flipped depends on its two triangles alone, so the others stay as
    /// they were left: looking at every edge of the surface again after each
    /// round of splits, collapses and moves was most of the flips' time
    /// (mitcad#5585).
    fn delaunay(&mut self) -> Result<usize, fieldcraft_mesh::Error> {
        let _piece = stages::piece("flips");
        let mut queue = std::mem::take(&mut self.changed);
        queue.sort_unstable();
        queue.dedup();
        queue.retain(|e| !self.fixed.contains(e) && self.edges.contains_key(e));
        let cap = FLIPS_PER_EDGE.saturating_mul(self.edges.len());
        let mut queue: VecDeque<(u32, u32)> = queue.into();
        let mut flips = 0usize;
        while let Some((a, b)) = queue.pop_front() {
            if flips >= cap {
                break;
            }
            if let Some(round) = self.flip(a, b) {
                flips += 1;
                if flips.is_multiple_of(4096) {
                    progress::check()?;
                }
                queue.extend(round);
            }
        }
        // The flips' own triangles were looked at above; what the cap left
        // is for the next ones.
        self.changed.clear();
        self.changed.extend(queue);
        Ok(flips)
    }

    /// The triangles with an angle below [`NEEDLE`].
    fn needles(&self) -> usize {
        self.triangles
            .iter()
            .filter(|&&[a, b, c]| {
                a != NONE && smallest_angle(self.point(a), self.point(b), self.point(c)) < NEEDLE
            })
            .count()
    }

    /// Every edge with its length against the field's size at its middle
    /// (not a number where the field has none), in no order. The field is
    /// read in parallel: each value is one look-up's own, the same on any
    /// number of threads.
    fn ratios(&self, field: &(dyn SizeField + Sync)) -> Vec<(f64, u32, u32)> {
        let _piece = stages::piece("look-ups");
        let edges: Vec<(u32, u32)> = self.edges.keys().copied().collect();
        fieldcraft_parallel::map_grained(edges.len(), LOOK_UPS, |i| {
            let (a, b) = edges[i];
            let (pa, pb) = (self.point(a), self.point(b));
            let h = field.size(middle(pa, pb));
            let ratio = if h > 0.0 && h.is_finite() {
                v3::distance(pa, pb) / h
            } else {
                f64::NAN
            };
            (ratio, a, b)
        })
    }

    /// The edges longer than [`SPLIT`] times the field's size at their
    /// middles, the longest against its size first.
    fn too_long(&self, field: &(dyn SizeField + Sync)) -> Vec<(f64, u32, u32)> {
        let mut out = self.ratios(field);
        out.retain(|&(ratio, ..)| ratio > SPLIT);
        out.sort_unstable_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
        out
    }
}

/// The working surface's triangles by the cells of a uniform grid their
/// boxes overlap, to find the triangles near a changed one: a collapse or a
/// smoothing move must not make the surface cross another sheet of it
/// (mitcad#5558: a collapse along an edge 0.035 mm from the other side of a
/// thin wall crossed it, and the whole body lost its remeshing). Entries are
/// only added, a triangle that changes in the cells its new box overlaps and
/// its last one did not; a triangle found is tested with its corners as they
/// are.
struct Near {
    cell: f64,
    cells: IdMap<[i64; 3], Vec<u32>>,
}

/// The box of three corners.
fn corner_box(corners: &[Vec3; 3]) -> (Vec3, Vec3) {
    let mut lo = corners[0];
    let mut hi = corners[0];
    for p in &corners[1..] {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

/// Whether two boxes overlap (closed).
fn boxes_meet((lo, hi): (Vec3, Vec3), (lo2, hi2): (Vec3, Vec3)) -> bool {
    (0..3).all(|k| lo[k] <= hi2[k] && lo2[k] <= hi[k])
}

/// Three corners as the exact predicates take them; none for a coordinate
/// they refuse.
fn exact(corners: &[Vec3; 3]) -> Option<[Point3; 3]> {
    let [a, b, c] = corners.map(|p| Point3::try_from(p).ok());
    Some([a?, b?, c?])
}

/// Whether triangle `t` lies strictly on one side of triangle `s`'s plane,
/// apart from the corners they share, by more than round-off could hide: then
/// the two meet in what they share at most. Most pairs near each other on a
/// curved face, and those of two sheets, are told apart by this without the
/// exact test.
fn one_side(s_ids: &[u32; 3], s: &[Vec3; 3], t_ids: &[u32; 3], t: &[Vec3; 3]) -> bool {
    let (u, w) = (v3::sub(s[1], s[0]), v3::sub(s[2], s[0]));
    let n = v3::cross(u, w);
    let scale = SIDE_MARGIN * v3::norm(u) * v3::norm(w);
    let mut side = 0.0;
    for (id, p) in t_ids.iter().zip(t) {
        if s_ids.contains(id) {
            continue;
        }
        let d = v3::sub(*p, s[0]);
        let h = v3::dot(n, d);
        // Also false when it is not a number.
        let clear = h.abs() > scale * v3::norm(d);
        if !clear || h * side < 0.0 {
            return false;
        }
        side = h.signum();
    }
    side != 0.0
}

/// Whether triangle `t` lies strictly beyond one side of triangle `s`: in
/// front of the plane that stands on `s` along that side, apart from the
/// corners of the side they share, by more than round-off could hide, with
/// `s`'s third corner behind it. The two then meet in what they share at
/// most. Two triangles of one plane that do not overlap are always told
/// apart by a side of one of them, where [`one_side`] never does it: on a
/// plate those round each point of its edges went to the exact test, which
/// is slowest for them (its quick filter cannot tell a zero), 24 a move, and
/// made most of the surface's sizing (mitcad#6539).
fn beyond_a_side(s_ids: &[u32; 3], s: &[Vec3; 3], t_ids: &[u32; 3], t: &[Vec3; 3]) -> bool {
    let n = v3::cross(v3::sub(s[1], s[0]), v3::sub(s[2], s[0]));
    (0..3).any(|k| {
        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
        if t_ids.contains(&s_ids[j]) {
            return false;
        }
        // Outward from the side k–i, along the plane of `s`.
        let out = v3::cross(v3::sub(s[i], s[k]), n);
        let scale = SIDE_MARGIN * v3::norm(out);
        // How far in front, and how far the rounding may reach.
        let front = |p: Vec3| {
            let d = v3::sub(p, s[k]);
            (v3::dot(out, d), scale * v3::norm(d))
        };
        let (third, margin) = front(s[j]);
        // Each comparison is false when it is not a number.
        third < -margin
            && t_ids.iter().zip(t).all(|(id, p)| {
                let (h, margin) = front(*p);
                *id == s_ids[k] || *id == s_ids[i] || h > margin
            })
    })
}

/// How far off a triangle's plane, relative to its sides and the corner's
/// distance, a corner must lie to count as on one side of it
/// ([`one_side`]), or in front of a plane on one of its sides
/// ([`beyond_a_side`]): far above the rounding of coordinates a million times
/// as large as the triangles.
const SIDE_MARGIN: f64 = 1e-9;

/// The cells of a box, by axis.
type Cells = [std::ops::RangeInclusive<i64>; 3];

impl Near {
    /// The cells a box overlaps, none when it is not finite.
    fn cells_of(&self, (lo, hi): (Vec3, Vec3)) -> Option<Cells> {
        let index = |x: f64| {
            let i = (x / self.cell).floor();
            i.is_finite().then_some(i as i64)
        };
        Some([
            index(lo[0])?..=index(hi[0])?,
            index(lo[1])?..=index(hi[1])?,
            index(lo[2])?..=index(hi[2])?,
        ])
    }

    /// Lists triangle `t` in the cells its box overlaps.
    fn insert(&mut self, t: u32, corners: &[Vec3; 3]) {
        self.list(t, corners, None);
    }

    /// Lists triangle `t`, listed with the corners `was`, in the cells its
    /// box overlaps now and did not then: listed again at every small move, a
    /// cell had each triangle several times (mitcad#6539).
    fn moved(&mut self, t: u32, was: &[Vec3; 3], corners: &[Vec3; 3]) {
        let listed = self.cells_of(corner_box(was));
        self.list(t, corners, listed);
    }

    /// Lists triangle `t` in the cells its box overlaps but those `listed`.
    fn list(&mut self, t: u32, corners: &[Vec3; 3], listed: Option<Cells>) {
        let Some([xs, ys, zs]) = self.cells_of(corner_box(corners)) else {
            return;
        };
        for x in xs {
            for y in ys.clone() {
                for z in zs.clone() {
                    let already = listed.as_ref().is_some_and(|[a, b, c]| {
                        a.contains(&x) && b.contains(&y) && c.contains(&z)
                    });
                    if !already {
                        self.cells.entry([x, y, z]).or_default().push(t);
                    }
                }
            }
        }
    }

    /// Whether `test` holds for a triangle listed in the cells a box
    /// overlaps, one in several of them asked about again.
    fn any(&self, area: (Vec3, Vec3), mut test: impl FnMut(u32) -> bool) -> bool {
        let Some([xs, ys, zs]) = self.cells_of(area) else {
            return false;
        };
        for x in xs {
            for y in ys.clone() {
                for z in zs.clone() {
                    if let Some(listed) = self.cells.get(&[x, y, z])
                        && listed.iter().any(|&t| test(t))
                    {
                        return true;
                    }
                }
            }
        }
        false
    }
}

impl Work {
    /// The grid of the surface's triangles ([`Near`]), its cell the mean
    /// longest edge of a triangle.
    fn near(&self) -> Near {
        let mut total = 0.0;
        let mut count = 0usize;
        for &tri in &self.triangles {
            if tri[0] == NONE {
                continue;
            }
            let p = tri.map(|w| self.point(w));
            total += (0..3)
                .map(|k| v3::distance(p[k], p[(k + 1) % 3]))
                .fold(0.0, f64::max);
            count += 1;
        }
        let cell = total / count.max(1) as f64;
        let mut near = Near {
            cell: if cell > 0.0 && cell.is_finite() {
                cell
            } else {
                1.0
            },
            cells: IdMap::default(),
        };
        for (t, &tri) in self.triangles.iter().enumerate() {
            if let (false, Ok(t)) = (tri[0] == NONE, u32::try_from(t)) {
                near.insert(t, &tri.map(|w| self.point(w)));
            }
        }
        near
    }

    /// Whether triangles `new` (their corners' ids and places) would meet
    /// a triangle of the surface other than those `replaced` anywhere but
    /// in the corners and edges they share (FieldCraft's exact test, the
    /// one the volume mesher's surface check makes).
    fn crosses(&self, near: &Near, new: &[([u32; 3], [Vec3; 3])], replaced: &[u32]) -> bool {
        // The triangles tested against the one at hand.
        let mut seen: Vec<u32> = Vec::new();
        new.iter().any(|(ids, corners)| {
            let mut own = None;
            let area = corner_box(corners);
            seen.clear();
            near.any(area, |u| {
                let tri = self.triangle(u);
                if tri[0] == NONE {
                    return false;
                }
                let other = tri.map(|w| self.point(w));
                if !boxes_meet(area, corner_box(&other))
                    || replaced.contains(&u)
                    || seen.contains(&u)
                {
                    return false;
                }
                seen.push(u);
                if one_side(ids, corners, &tri, &other)
                    || one_side(&tri, &other, ids, corners)
                    || beyond_a_side(ids, corners, &tri, &other)
                    || beyond_a_side(&tri, &other, ids, corners)
                {
                    return false;
                }
                if own.is_none() {
                    own = exact(corners);
                }
                let Some(s) = &own else {
                    return true;
                };
                let Some(t) = exact(&other) else {
                    return false;
                };
                surface_pair_intersects([*ids, tri], [&s[0], &s[1], &s[2]], [&t[0], &t[1], &t[2]])
            })
        })
    }

    /// Whether a point of role `role` is inside a plane face. The triangles
    /// round it, each turned the way it was ([`Self::ring_with`]) after it
    /// moves in the plane or is collapsed into a neighbour, cover what they
    /// covered before, so they can cross no other triangle and need no test
    /// for it.
    fn stays_in_plane(&self, role: Role) -> bool {
        matches!(role, Role::Face(f) if self.plane.get(f as usize).copied().unwrap_or(false))
    }

    /// The triangles `ring` with point `v` at `at`: their corners' ids and
    /// places.
    fn moved(&self, v: u32, at: Vec3, ring: &[u32]) -> Vec<([u32; 3], [Vec3; 3])> {
        ring.iter()
            .map(|&t| {
                let tri = self.triangle(t);
                (tri, tri.map(|w| if w == v { at } else { self.point(w) }))
            })
            .collect()
    }
}

/// What a collapse changes ([`Work::collapsible`]).
struct Collapse {
    /// The two triangles on the edge, which go, and the corners facing it.
    gone: [u32; 2],
    facing: [u32; 2],
    /// The other triangles of the point that goes.
    kept: Vec<u32>,
    /// The points next to it.
    around: Vec<u32>,
}

/// What a point of the working surface may do while it is relaxed
/// ([`relax`]).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    /// Inside one face: it moves on the face.
    Face(u32),
    /// On an edge between two faces (or a sharp edge inside one, the same
    /// face twice): it moves along the edge.
    Curve([u32; 2]),
    /// Where edges meet or end, or anything else: it stays.
    Corner,
    /// Collapsed into another point.
    Gone,
}

impl Work {
    /// Each point's triangles.
    fn rings(&self) -> Vec<Vec<u32>> {
        let mut rings = vec![Vec::new(); self.points.len()];
        for (t, tri) in self.triangles.iter().enumerate() {
            if tri[0] == NONE {
                continue;
            }
            for &v in tri {
                if let (Some(r), Ok(t)) = (rings.get_mut(v as usize), u32::try_from(t)) {
                    r.push(t);
                }
            }
        }
        rings
    }

    /// The faces on either side of edge `a`–`b`, in order.
    fn pair(&self, a: u32, b: u32) -> Option<[u32; 2]> {
        let slot = self.edges.get(&key(a, b))?;
        if slot.contains(&NONE) {
            return None;
        }
        let (f, g) = (self.face_of(slot[0]), self.face_of(slot[1]));
        Some([f.min(g), f.max(g)])
    }

    /// The points next to `v` (once each).
    fn neighbours(&self, v: u32, ring: &[u32]) -> Vec<u32> {
        let mut out: Vec<u32> = ring
            .iter()
            .flat_map(|&t| self.triangle(t))
            .filter(|&w| w != v && w != NONE)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Each point's role ([`Role`]), from the fixed edges and the faces
    /// round it.
    fn roles(&self, rings: &[Vec<u32>]) -> Vec<Role> {
        fieldcraft_parallel::map_grained(self.points.len(), LOOK_UPS, |v| {
            let Ok(v) = u32::try_from(v) else {
                return Role::Corner;
            };
            let ring = &rings[v as usize];
            if ring.is_empty() {
                return Role::Gone;
            }
            let fixed: Vec<u32> = self
                .neighbours(v, ring)
                .into_iter()
                .filter(|&w| self.fixed.contains(&key(v, w)))
                .collect();
            let mut faces: Vec<u32> = ring.iter().map(|&t| self.face_of(t)).collect();
            faces.sort_unstable();
            faces.dedup();
            match (fixed.as_slice(), faces.as_slice()) {
                ([], [f]) => Role::Face(*f),
                ([w1, w2], _) if faces.len() <= 2 => match (self.pair(v, *w1), self.pair(v, *w2)) {
                    (Some(p), Some(q)) if p == q => Role::Curve(p),
                    _ => Role::Corner,
                },
                _ => Role::Corner,
            }
        })
    }

    /// The smallest angle of the triangles `ring` with point `v` at `at`
    /// (radians), and whether each keeps its way: its normal turns from
    /// the one it has now by less than the surface's angle. None when one
    /// would have no area or turn too far.
    fn ring_with(&self, v: u32, at: Vec3, ring: &[u32]) -> Option<f64> {
        let mut smallest = f64::INFINITY;
        for &t in ring {
            let tri = self.triangle(t);
            let old = tri.map(|w| self.point(w));
            let new = tri.map(|w| if w == v { at } else { self.point(w) });
            let n_old = normal(old[0], old[1], old[2])?;
            let n_new = normal(new[0], new[1], new[2])?;
            if v3::dot(n_old, n_new) < self.turn_cos {
                return None;
            }
            smallest = smallest.min(smallest_angle(new[0], new[1], new[2]));
        }
        Some(smallest)
    }

    /// The smallest angle of the triangles `ring` as they are (radians).
    fn ring_angle(&self, ring: &[u32]) -> f64 {
        ring.iter()
            .map(|&t| {
                let [a, b, c] = self.triangle(t).map(|w| self.point(w));
                smallest_angle(a, b, c)
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// Whether the triangles `kept`, of those of point `v` (`ring`), keep
    /// their way with `v` at `at` ([`Self::ring_with`]) and their smallest
    /// angle is no smaller than the ring's now, or than [`SMOOTH_GOOD`].
    fn no_worse(&self, v: u32, at: Vec3, kept: &[u32], ring: &[u32]) -> bool {
        self.ring_with(v, at, kept)
            .is_some_and(|after| after >= SMOOTH_GOOD || after >= self.ring_angle(ring))
    }

    /// Whether triangle `a`, `b`, `third` is all that is left of its face:
    /// each of its edges is an edge between faces (or a sharp edge inside
    /// one). A collapse of `a`–`b` would take the face off the surface, and
    /// the volume mesh then lacked it (mitcad#5558: seven faces of a body
    /// lost, each narrower than the size, its points collapsed along its
    /// edges until one triangle was left, then that one).
    fn last_of_face(&self, a: u32, b: u32, third: u32) -> bool {
        [key(a, b), key(b, third), key(third, a)]
            .iter()
            .all(|e| self.fixed.contains(e))
    }

    /// What a collapse of point `b` into `a` along their edge changes, when
    /// `b` may go (inside a face, or along the edge between faces it lies on,
    /// into a point of that edge), neither triangle on the edge is the last
    /// of its face ([`Self::last_of_face`]), the two points share no
    /// neighbour but the corners facing the edge (the surface stays a
    /// manifold), and the triangles that keep `b`'s place for `a` keep their
    /// way, have no edge longer than [`SPLIT`] times the size and no smaller
    /// angle than those replaced had or [`SMOOTH_GOOD`]. It reads the
    /// triangles and edges of `a` and of `b` only.
    fn collapsible(
        &self,
        a: u32,
        b: u32,
        rings: &[Vec<u32>],
        roles: &[Role],
        field: &(dyn SizeField + Sync),
    ) -> Option<Collapse> {
        let fixed = self.fixed.contains(&key(a, b));
        let may = match (roles[b as usize], roles[a as usize]) {
            (Role::Face(_), Role::Gone) | (_, Role::Gone) => false,
            (Role::Face(_), _) => !fixed,
            (Role::Curve(p), Role::Curve(q)) => fixed && p == q,
            (Role::Curve(_), Role::Corner) => fixed,
            _ => false,
        };
        if !may {
            return None;
        }
        let ((t1, c), (t2, d)) = (self.along(a, b)?, self.along(b, a)?);
        if c == d || self.last_of_face(a, b, c) || self.last_of_face(a, b, d) {
            return None;
        }
        let around_a = self.neighbours(a, &rings[a as usize]);
        let around = self.neighbours(b, &rings[b as usize]);
        let shared = around
            .iter()
            .filter(|w| around_a.binary_search(w).is_ok())
            .count();
        if shared != 2 {
            return None;
        }
        let pa = self.point(a);
        let kept: Vec<u32> = rings[b as usize]
            .iter()
            .copied()
            .filter(|&t| t != t1 && t != t2)
            .collect();
        if !self.no_worse(b, pa, &kept, &rings[b as usize]) {
            return None;
        }
        for &w in &around {
            if w == a {
                continue;
            }
            let pw = self.point(w);
            let h = field.size(middle(pa, pw));
            if !(h > 0.0 && h.is_finite()) || v3::distance(pa, pw) > SPLIT * h {
                return None;
            }
        }
        Some(Collapse {
            gone: [t1, t2],
            facing: [c, d],
            kept,
            around,
        })
    }

    /// Collapse point `b` into `a` along their edge when it may be
    /// ([`Self::collapsible`]) and the triangles that take `a` cross no
    /// other triangle of the surface ([`Self::crosses`]). Returns the points
    /// that were next to `b` when it collapsed.
    fn collapse(
        &mut self,
        a: u32,
        b: u32,
        rings: &mut [Vec<u32>],
        roles: &mut [Role],
        field: &(dyn SizeField + Sync),
        near: &mut Near,
    ) -> Option<Vec<u32>> {
        let Collapse {
            gone,
            facing,
            kept,
            around,
        } = self.collapsible(a, b, rings, roles, field)?;
        let new: Vec<([u32; 3], [Vec3; 3])> = self
            .moved(b, self.point(a), &kept)
            .into_iter()
            .map(|(tri, corners)| (tri.map(|w| if w == b { a } else { w }), corners))
            .collect();
        if !self.stays_in_plane(roles[b as usize]) && self.crosses(near, &new, &rings[b as usize]) {
            return None;
        }
        // Apply: the two triangles on the edge go, the others take `a`.
        for &t in &rings[b as usize] {
            self.unlink(t);
        }
        for t in gone {
            self.set(t, [NONE; 3]);
        }
        for &t in &kept {
            let old = self.triangle(t);
            let tri = old.map(|w| if w == b { a } else { w });
            self.set(t, tri);
            self.link(t);
            let was = old.map(|w| self.point(w));
            near.moved(t, &was, &tri.map(|w| self.point(w)));
        }
        // `b`'s fixed edges are among its edges to its neighbours: looked
        // up there, not by a scan of every fixed edge, which made each
        // collapse as slow as the surface's edges between faces are many
        // (mitcad#5585).
        let moved: Vec<(u32, u32)> = around
            .iter()
            .map(|&w| key(b, w))
            .filter(|e| self.fixed.contains(e))
            .collect();
        for (x, y) in moved {
            self.fixed.remove(&(x, y));
            let w = if x == b { y } else { x };
            if w != a {
                self.fixed.insert(key(a, w));
            }
        }
        rings[b as usize].clear();
        rings[a as usize].retain(|t| !gone.contains(t));
        rings[a as usize].extend(kept.iter().copied());
        for (t, w) in gone.into_iter().zip(facing) {
            rings[w as usize].retain(|&u| u != t);
        }
        roles[b as usize] = Role::Gone;
        Some(around)
    }

    /// Whether each of the edges `short` may be collapsed into its first
    /// point and into its second ([`Self::collapsible`]), found in parallel.
    fn may_collapse(
        &self,
        short: &[(f64, u32, u32)],
        rings: &[Vec<u32>],
        roles: &[Role],
        field: &(dyn SizeField + Sync),
    ) -> Vec<[bool; 2]> {
        fieldcraft_parallel::map_grained(short.len(), TRIES, |i| {
            let (_, a, b) = short[i];
            [(a, b), (b, a)].map(|(a, b)| self.collapsible(a, b, rings, roles, field).is_some())
        })
    }

    /// The edges `short` collapsed in their order where they may be
    /// ([`Self::collapse`]). `may` says which may be on the surface as it is
    /// now ([`Self::may_collapse`]): one refused there is tried again only
    /// when a collapse before it changed a triangle of one of its points,
    /// as nothing else can change the answer. Returns the collapses.
    fn collapse_each(
        &mut self,
        short: &[(f64, u32, u32)],
        may: &[[bool; 2]],
        rings: &mut [Vec<u32>],
        roles: &mut [Role],
        field: &(dyn SizeField + Sync),
    ) -> usize {
        let mut near = self.near();
        // The points a triangle of which changed since `may` was found.
        let mut touched = vec![false; self.points.len()];
        let mut done = 0;
        for (&(_, a, b), may) in short.iter().zip(may) {
            if !self.edges.contains_key(&(a, b)) {
                continue;
            }
            let as_found = !touched[a as usize] && !touched[b as usize];
            for ((a, b), may) in [(a, b), (b, a)].into_iter().zip(may) {
                if as_found && !may {
                    continue;
                }
                if let Some(around) = self.collapse(a, b, rings, roles, field, &mut near) {
                    for w in around.into_iter().chain([b]) {
                        touched[w as usize] = true;
                    }
                    done += 1;
                    break;
                }
            }
        }
        done
    }

    /// The edges shorter than [`COLLAPSE`] times the size collapsed where
    /// they may be ([`Self::collapse`]), the shortest against its size
    /// first. Returns the collapses. Most of the short edges of a settled
    /// surface may not be, and asking each of them again one after another in
    /// every round was most of the sizing's time (mitcad#6539).
    fn collapse_short(&mut self, field: &(dyn SizeField + Sync)) -> usize {
        let _piece = stages::piece("collapses");
        let mut rings = self.rings();
        let mut roles = self.roles(&rings);
        let mut short = self.ratios(field);
        short.retain(|&(ratio, ..)| ratio < COLLAPSE);
        short.sort_unstable_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
        let may = self.may_collapse(&short, &rings, &roles, field);
        self.collapse_each(&short, &may, &mut rings, &mut roles, field)
    }

    /// Every point inside a face moved toward the middle of its neighbours
    /// in the face's tangent plane and put back on the face (`geometry`:
    /// the face's exact surface where it has one, else the triangulation
    /// as the kernel gave it), and every point of an edge between faces
    /// toward the middle of its two neighbours along the edge, each move
    /// kept only when its triangles keep their way, their smallest angle
    /// does not fall below what it was or [`SMOOTH_GOOD`] and they cross no
    /// other triangle of the surface ([`Self::crosses`]). Returns the
    /// moves.
    fn smooth(&mut self, geometry: &Tessellation) -> usize {
        self.smooth_by(geometry, AT_ONCE)
    }

    /// [`Self::smooth`], the points in order: where each goes is found in
    /// parallel for `at_once` of them ([`Self::smoothed`]) on the surface as
    /// those before left it, then they move one after another. A point whose
    /// neighbour has moved in between is found again, so the surface is the
    /// same for any number at once (mitcad#6539).
    fn smooth_by(&mut self, geometry: &Tessellation, at_once: usize) -> usize {
        let _piece = stages::piece("smoothing");
        let rings = self.rings();
        let roles = self.roles(&rings);
        let mut near = self.near();
        let mut moved = 0;
        // Where the points from `first` on go, and which of them have had a
        // neighbour moved since that was found.
        let (mut first, mut found, mut touched) = (0, Vec::new(), Vec::new());
        for v in 0..self.points.len() {
            let Ok(v) = u32::try_from(v) else { break };
            let ring = &rings[v as usize];
            let p = self.point(v);
            let target = |work: &Self, v: usize| {
                let id = u32::try_from(v).ok()?;
                work.smoothed(id, &rings[v], roles[v], geometry)
            };
            if v as usize >= first + found.len() {
                first = v as usize;
                let count = at_once.max(1).min(self.points.len() - first);
                found = fieldcraft_parallel::map_grained(count, TRIES, |i| target(self, first + i));
                touched = vec![false; count];
            }
            let goes = if touched[v as usize - first] {
                target(self, v as usize)
            } else {
                found[v as usize - first]
            };
            let Some(q) = goes else { continue };
            if self.stays_in_plane(roles[v as usize])
                || !self.crosses(&near, &self.moved(v, q, ring), ring)
            {
                if let Some(x) = self.points.get_mut(v as usize) {
                    *x = q;
                }
                for &t in ring {
                    let tri = self.triangle(t);
                    let was = tri.map(|w| if w == v { p } else { self.point(w) });
                    near.moved(t, &was, &tri.map(|w| self.point(w)));
                    for w in tri {
                        let ahead = (w as usize).checked_sub(first);
                        if let Some(x) = ahead.and_then(|i| touched.get_mut(i)) {
                            *x = true;
                        }
                    }
                }
                self.touch(ring);
                moved += 1;
            }
        }
        moved
    }

    /// Where the smoothing moves point `v`, of role `role` and with the
    /// triangles `ring` ([`Self::smooth`]), before the test that it crosses
    /// nothing: none for a point that stays, a move too short to make
    /// ([`STILL`]) or one that makes its triangles worse. It reads the places
    /// of `v` and its neighbours only.
    fn smoothed(&self, v: u32, ring: &[u32], role: Role, geometry: &Tessellation) -> Option<Vec3> {
        if matches!(role, Role::Corner | Role::Gone) {
            return None;
        }
        let p = self.point(v);
        let around = self.neighbours(v, ring);
        let longest = around
            .iter()
            .map(|&w| v3::distance(p, self.point(w)))
            .fold(0.0, f64::max);
        let q = match role {
            Role::Face(f) => {
                if around.is_empty() {
                    return None;
                }
                let sum = around
                    .iter()
                    .fold([0.0; 3], |s, &w| v3::add(s, self.point(w)));
                let mid = v3::scale(sum, 1.0 / around.len() as f64);
                let d = v3::sub(mid, p);
                let surface = geometry.analytic(f);
                let n = surface
                    .and_then(|s| s.normal_at(p))
                    .or_else(|| geometry.face_normal(f, p))?;
                let d = v3::sub(d, v3::scale(n, v3::dot(d, n)));
                // On the exact surface itself where that stays near the
                // move asked for: `slide_face` first looks for the
                // nearest of the kernel's triangles, on a plane face
                // with many holes most of its long, thin ones
                // (mitcad#5585).
                surface
                    .and_then(|s| s.slide(p, d))
                    .filter(|q| v3::distance(*q, v3::add(p, d)) <= SLIDE_NEAR * longest)
                    .or_else(|| geometry.slide_face(f, p, d))
            }
            Role::Curve(pair) => {
                let along: Vec<u32> = around
                    .iter()
                    .copied()
                    .filter(|&w| self.fixed.contains(&key(v, w)))
                    .collect();
                let &[w1, w2] = along.as_slice() else {
                    return None;
                };
                let mid = middle(self.point(w1), self.point(w2));
                geometry.slide_curve(pair, p, v3::sub(mid, p))
            }
            Role::Corner | Role::Gone => None,
        }?;
        let goes = q.iter().all(|x| x.is_finite())
            && v3::distance(p, q) > STILL * longest
            && self.no_worse(v, q, ring, ring);
        goes.then_some(q)
    }

    /// Every point inside a free-form face, or on an edge of one, put onto
    /// the face's finer reference triangulation (`onto`), each kept only
    /// where its triangles keep their way and cross no other triangle of
    /// the surface. A split's middle lies on the kernel's facets, as far
    /// inside a curved free-form face as the triangulation's deviation, and
    /// so did the elements' corners there; the analytic faces' points are
    /// put onto their exact surfaces by the volume mesher. Corners stay: they
    /// are the kernel's own points. Returns the points put there.
    fn lift(&mut self, onto: Onto<'_>) -> usize {
        self.put_onto(&|role, p| match role {
            Role::Face(f) => onto(&[f], p),
            Role::Curve([f, g]) if f == g => onto(&[f], p),
            Role::Curve(pair) => onto(&pair, p),
            Role::Corner | Role::Gone => None,
        })
    }

    /// Every point inside a face, or on an edge between faces, put onto the
    /// face's exact surface or the edge's curve (`geometry`, as the
    /// smoothing puts the points it moves), each kept only where its
    /// triangles keep their way and cross no other triangle of the surface
    /// (mitcad#5951). A split's middle lies on a chord of the kernel's
    /// facets, and the smoothing puts a point back on its surface only where
    /// its move keeps the triangles' angles; the points left on chords were
    /// for the volume mesher to snap, which it cannot do where an element
    /// across a thin wall would turn over: on a thin-walled body over a
    /// thousand stayed off their surfaces, those of its concave faces
    /// outside the body, and the mesh's volume was 7 to 8 % above the
    /// body's. Returns the points put there.
    fn snap(&mut self, geometry: &Tessellation) -> usize {
        self.put_onto(&|role, p| {
            match role {
                // A plane has one closest point, whatever its triangles.
                Role::Face(f) => match geometry.analytic(f) {
                    Some(plane @ AnalyticSurface::Plane { .. }) => plane.project(p),
                    _ => geometry.slide_face(f, p, [0.0; 3]),
                },
                Role::Curve(pair) => geometry.slide_curve(pair, p, [0.0; 3]),
                Role::Corner | Role::Gone => None,
            }
            // A point on its surface already (to rounding) stays.
            .filter(|q| v3::distance(*q, p) > 1e-12 * (1.0 + v3::norm(p)))
        })
    }

    /// Every point that `target` gives a place for (by its role) moved
    /// there, where its triangles keep their way and cross no other
    /// triangle of the surface; returns the points moved.
    fn put_onto(&mut self, target: &dyn Fn(Role, Vec3) -> Option<Vec3>) -> usize {
        let _piece = stages::piece("snapping");
        let rings = self.rings();
        let roles = self.roles(&rings);
        let mut near = self.near();
        let mut lifted = 0;
        for v in 0..self.points.len() {
            let Ok(v) = u32::try_from(v) else { break };
            let p = self.point(v);
            let Some(q) = target(roles[v as usize], p) else {
                continue;
            };
            if !q.iter().all(|x| x.is_finite()) || v3::distance(p, q) == 0.0 {
                continue;
            }
            let ring = &rings[v as usize];
            if self.ring_with(v, q, ring).is_some()
                && !self.crosses(&near, &self.moved(v, q, ring), ring)
            {
                if let Some(x) = self.points.get_mut(v as usize) {
                    *x = q;
                }
                for &t in ring {
                    let tri = self.triangle(t);
                    let was = tri.map(|w| if w == v { p } else { self.point(w) });
                    near.moved(t, &was, &tri.map(|w| self.point(w)));
                }
                self.touch(ring);
                lifted += 1;
            }
        }
        lifted
    }

    /// The surface without the collapsed points and triangles, its points
    /// numbered again in order.
    fn compact(&mut self) {
        let mut number = vec![NONE; self.points.len()];
        let mut points = Vec::with_capacity(self.points.len());
        let mut triangles = Vec::with_capacity(self.triangles.len());
        let mut face = Vec::with_capacity(self.triangles.len());
        for (t, tri) in self.triangles.iter().enumerate() {
            if tri[0] == NONE {
                continue;
            }
            let mut out = [NONE; 3];
            for k in 0..3 {
                let v = tri[k] as usize;
                if number[v] == NONE {
                    number[v] = u32::try_from(points.len()).unwrap_or(NONE);
                    points.push(self.points[v]);
                }
                out[k] = number[v];
            }
            triangles.push(out);
            face.push(self.face.get(t).copied().unwrap_or(NONE));
        }
        self.points = points;
        self.triangles = triangles;
        self.face = face;
    }
}

/// The rounds of isotropic remeshing after the splits (mitcad#5558; M.
/// Botsch and L. Kobbelt, *A remeshing approach to multiresolution
/// modeling*, SGP 2004): edges shorter than [`COLLAPSE`] times the size
/// collapsed, edges longer than [`SPLIT`] split, the Delaunay flips, and
/// the points smoothed on their faces and edges. Splitting alone leaves
/// the kernel's points where they were and adds midpoints, so a face's
/// triangles keep the kernel's needles and right angles, and the volume
/// mesher's constrained Delaunay tetrahedralisation splits the edges facing
/// an obtuse angle wherever the opposite side of a wall is near (on a
/// plate, thousands of points on its faces' edges), and its elements on
/// such triangles are flat. Then, with `onto`, the points on free-form faces
/// are put onto their reference triangulation ([`Work::lift`]), before the
/// surface is numbered again. Counts what it did in `report`.
fn relax(
    work: &mut Work,
    field: &(dyn SizeField + Sync),
    geometry: &Tessellation,
    onto: Option<Onto<'_>>,
    report: &mut SurfaceSizing,
) -> Result<(), fieldcraft_mesh::Error> {
    for _ in 0..RELAX_ROUNDS {
        progress::check()?;
        let collapsed = work.collapse_short(field);
        report.collapses += collapsed;
        let mut split = 0usize;
        for (_, a, b) in work.too_long(field) {
            if work.points.len() >= MAX_POINTS {
                break;
            }
            if work.edges.contains_key(&(a, b)) && work.split(a, b) {
                split += 1;
            }
        }
        report.splits += split;
        report.flips += work.delaunay()?;
        let moved = work.smooth(geometry);
        report.moves += moved;
        report.flips += work.delaunay()?;
        if collapsed + split + moved == 0 {
            break;
        }
    }
    // The points still on chords onto their exact surfaces and curves
    // (mitcad#5951).
    report.snapped += work.snap(geometry);
    if let Some(onto) = onto {
        report.lifted += work.lift(onto);
    }
    work.compact();
    Ok(())
}

/// The surface of `boundary` with its edges split to the size field
/// `field` and flipped (see the module). A flip on a curved face moves the
/// surface by at most half `tolerance`'s deviation and turns a facet by
/// less than its angle.
pub fn size_surface(
    boundary: &BoundarySurface,
    field: &(dyn SizeField + Sync),
    tolerance: &SurfaceTolerance,
) -> Result<SizedSurface, fieldcraft_mesh::Error> {
    size_surface_on(boundary, field, tolerance, None)
}

/// [`size_surface`], then with `geometry` (the faces' exact surfaces and
/// the surface as the kernel gave it) the rounds of remeshing that collapse
/// the edges too short and smooth the points on their faces ([`relax`],
/// mitcad#5558).
pub fn size_surface_on(
    boundary: &BoundarySurface,
    field: &(dyn SizeField + Sync),
    tolerance: &SurfaceTolerance,
    geometry: Option<&Tessellation>,
) -> Result<SizedSurface, fieldcraft_mesh::Error> {
    size_surface_with(boundary, field, tolerance, geometry, None)
}

/// [`size_surface_on`], the points on free-form faces then put onto their
/// finer reference triangulation with `onto` ([`Work::lift`]).
fn size_surface_with(
    boundary: &BoundarySurface,
    field: &(dyn SizeField + Sync),
    tolerance: &SurfaceTolerance,
    geometry: Option<&Tessellation>,
    onto: Option<Onto<'_>>,
) -> Result<SizedSurface, fieldcraft_mesh::Error> {
    let started = Instant::now();
    let triangles = boundary.triangles().to_vec();
    let face = boundary.tri_face().to_vec();
    let mut work = Work {
        points: boundary.points().to_vec(),
        triangles,
        face,
        edges: IdMap::default(),
        fixed: IdSet::default(),
        changed: Vec::new(),
        plane: Vec::new(),
        planar_cos: PLANAR_TURN.cos(),
        gap: (tolerance.deviation / 2.0).max(0.0),
        turn_cos: tolerance
            .angle
            .clamp(0.0, std::f64::consts::FRAC_PI_2)
            .cos(),
    };
    if let Some(geometry) = geometry {
        let faces = work.face.iter().max().map_or(0, |f| f.saturating_add(1));
        work.plane = (0..faces)
            .map(|f| matches!(geometry.analytic(f), Some(AnalyticSurface::Plane { .. })))
            .collect();
    }
    let mut report = SurfaceSizing {
        given_points: work.points.len(),
        given_triangles: work.triangles.len(),
        given_needles: work.needles(),
        ..SurfaceSizing::default()
    };
    for t in 0..work.triangles.len() {
        if let Ok(t) = u32::try_from(t) {
            work.link(t);
        }
    }
    let between: Vec<(u32, u32)> = work
        .edges
        .iter()
        .filter(|(_, pair)| work.face_of(pair[0]) != work.face_of(pair[1]))
        .map(|(e, _)| *e)
        .collect();
    work.fixed.extend(between);
    work.fixed.extend(
        boundary
            .feature_edges()
            .iter()
            .map(|e| key(e.vertices[0], e.vertices[1])),
    );
    report.flips += work.delaunay()?;
    loop {
        let long = work.too_long(field);
        if long.is_empty() {
            break;
        }
        if report.rounds >= MAX_ROUNDS {
            report.stopped = Some(format!(
                "{} edges were still longer than the size after {MAX_ROUNDS} rounds",
                long.len()
            ));
            break;
        }
        report.rounds += 1;
        progress::check()?;
        let mut split = 0usize;
        for (_, a, b) in long {
            if work.points.len() >= MAX_POINTS {
                break;
            }
            if work.edges.contains_key(&(a, b)) && work.split(a, b) {
                split += 1;
                if split.is_multiple_of(4096) {
                    progress::check()?;
                }
            }
        }
        report.splits += split;
        report.flips += work.delaunay()?;
        if work.points.len() >= MAX_POINTS {
            report.stopped = Some(format!(
                "the surface reached {MAX_POINTS} points with edges still longer than the size"
            ));
            break;
        }
        if split == 0 {
            report.stopped = Some("edges longer than the size could not be split".to_owned());
            break;
        }
    }
    let split_seconds = started.elapsed().as_secs_f64();
    let relaxing = Instant::now();
    match geometry {
        Some(geometry) => relax(&mut work, field, geometry, onto, &mut report)?,
        None => {
            if let Some(onto) = onto {
                report.lifted += work.lift(onto);
            }
        }
    }
    report.points = work.points.len();
    report.triangles = work.triangles.len();
    report.needles = work.needles();
    report.passes = 1;
    Ok(SizedSurface {
        points: work.points,
        triangles: work.triangles,
        tri_face: work.face,
        report,
        seconds: SizingSeconds {
            split: split_seconds,
            relax: relaxing.elapsed().as_secs_f64(),
            ..SizingSeconds::default()
        },
    })
}

/// The boundary `given` sized to the field the volume mesher takes from it
/// with its `settings` ([`size_field`]), in passes: each reads the field
/// from the surface the last one made (see [`PASSES`]), until a pass splits
/// nothing. `canonical` gives each face's exact surface, `smooth` the faces
/// whose sharp edges inside are the tessellation's (as the mesher's own
/// boundary has them), `tolerance` the
/// triangulation's ([`size_surface`]), `onto` the free-form faces' reference
/// ([`Work::lift`]).
pub(crate) fn sized_boundary(
    given: &BoundarySurface,
    canonical: &[Option<AnalyticSurface>],
    smooth: &[bool],
    settings: &FieldSettings<'_>,
    tolerance: &SurfaceTolerance,
    onto: Option<Onto<'_>>,
) -> Result<(BoundarySurface, SurfaceSizing, SizingSeconds), fieldcraft_mesh::Error> {
    let mut seconds = SizingSeconds::default();
    let mut boundary = given.clone();
    let mut report: Option<SurfaceSizing> = None;
    let started = Instant::now();
    let exact = Tessellation::new(given, canonical.to_vec());
    seconds.field += started.elapsed().as_secs_f64();
    let mut relaxing = true;
    for _ in 0..PASSES {
        let started = Instant::now();
        let piece = stages::piece("field");
        let geometry = Tessellation::new(&boundary, canonical.to_vec());
        let field = size_field(&boundary, &geometry, settings);
        drop(piece);
        seconds.field += started.elapsed().as_secs_f64();
        let surface = |sized: &SizedSurface, seconds: &mut SizingSeconds| {
            let started = Instant::now();
            let _piece = stages::piece("check");
            let made = BoundarySurface::new(
                &sized.points,
                &sized.triangles,
                &sized.tri_face,
                &SurfaceOptions::default(),
            )
            .map(|b| b.smooth_inside(smooth));
            seconds.check += started.elapsed().as_secs_f64();
            made
        };
        let mut sized = size_surface_with(
            &boundary,
            &field,
            tolerance,
            relaxing.then_some(&exact),
            onto,
        )?;
        seconds.add(&sized.seconds);
        let mut made = surface(&sized, &mut seconds);
        if relaxing && made.is_err() {
            // The remeshing moved a point through a thin wall or folded a
            // triangle over: this pass and the rest without it.
            relaxing = false;
            sized = size_surface_with(&boundary, &field, tolerance, None, onto)?;
            seconds.add(&sized.seconds);
            sized.report.unrelaxed = true;
            made = surface(&sized, &mut seconds);
        }
        let report_of = &sized.report;
        let changed = report_of.splits
            + report_of.flips
            + report_of.collapses
            + report_of.moves
            + report_of.lifted
            + report_of.snapped
            > 0;
        let more = sized.report.splits > 0 && sized.report.stopped.is_none();
        match report.as_mut() {
            Some(r) => r.then(&sized.report),
            None => report = Some(sized.report.clone()),
        }
        if changed {
            boundary = made?;
        }
        if !more {
            break;
        }
    }
    Ok((boundary, report.unwrap_or_default(), seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two sheets 0.035 mm apart, a triangle each, as the two sides of a
    /// thin wall.
    fn two_sheets() -> Work {
        let gap = 0.035;
        let mut work = Work {
            points: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, gap],
                [0.0, 1.0, gap],
                [1.0, 0.0, gap],
            ],
            triangles: vec![[0, 1, 2], [3, 4, 5]],
            face: vec![0, 1],
            planar_cos: PLANAR_TURN.cos(),
            gap: 0.0,
            turn_cos: (std::f64::consts::PI / 8.0).cos(),
            ..Work::default()
        };
        for t in 0..2 {
            work.link(t);
        }
        work
    }

    /// The triangles listed in the cells the box of `corners` overlaps, each
    /// as often as it is listed.
    fn listed(near: &Near, corners: &[Vec3; 3]) -> Vec<u32> {
        let mut out = Vec::new();
        near.any(corner_box(corners), |t| {
            out.push(t);
            false
        });
        out.sort_unstable();
        out
    }

    /// A move that takes a corner of one sheet through the other crosses
    /// it; one that stays on its side, or one of the triangle replaced
    /// itself, does not (mitcad#5558).
    #[test]
    fn a_move_through_the_other_side_of_a_thin_wall_crosses_it() {
        let work = two_sheets();
        let near = work.near();
        assert_eq!(listed(&near, &[[0.2, 0.2, 0.0]; 3]), vec![0, 1]);
        let through = work.moved(2, [0.0, 1.0, 0.07], &[0]);
        assert!(work.crosses(&near, &through, &[0]));
        let short = work.moved(2, [0.0, 1.0, 0.02], &[0]);
        assert!(!work.crosses(&near, &short, &[0]));
        // The other sheet's own triangle replaced: nothing left to cross.
        assert!(!work.crosses(&near, &through, &[0, 1]));
    }

    /// The quick test tells apart what lies on one side of a triangle's
    /// plane, the corners they share aside, and leaves everything else to the
    /// exact one (mitcad#5585).
    #[test]
    fn triangles_on_one_side_are_told_apart_without_the_exact_test() {
        let s = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let ids = [0, 1, 2];
        // The other side of a wall 0.035 mm thick, and the same tilted
        // through the plane.
        let above = [[0.1, 0.1, 0.035], [0.1, 0.9, 0.035], [0.9, 0.1, 0.035]];
        assert!(one_side(&ids, &s, &[3, 4, 5], &above));
        let through = [[0.1, 0.1, 0.035], [0.1, 0.9, 0.035], [0.9, 0.1, -0.035]];
        assert!(!one_side(&ids, &s, &[3, 4, 5], &through));
        // A neighbour across an edge: bent by 0.1 mm its far corner is off
        // the plane; flat, it is not.
        let bent = [s[1], s[0], [0.5, -1.0, 0.1]];
        assert!(one_side(&ids, &s, &[1, 0, 3], &bent));
        let flat = [s[1], s[0], [0.5, -1.0, 0.0]];
        assert!(!one_side(&ids, &s, &[1, 0, 3], &flat));
        // The same three corners share everything.
        assert!(!one_side(&ids, &s, &[2, 1, 0], &[s[2], s[1], s[0]]));
        let nan = [[0.1, 0.1, f64::NAN], above[1], above[2]];
        assert!(!one_side(&ids, &s, &[3, 4, 5], &nan));
    }

    /// The flips look at the triangles made or moved since the last ones:
    /// none again once they are done, those round a point that moved after
    /// it (mitcad#5585).
    #[test]
    fn flips_look_again_only_where_the_surface_changed() {
        let mut work = bent_pair(0.0, 0.0);
        assert!(!work.changed.is_empty());
        assert_eq!(work.delaunay().expect("not canceled"), 1);
        assert!(work.changed.is_empty());
        assert_eq!(work.delaunay().expect("not canceled"), 0);
        // The two far corners pulled apart: the new diagonal faces the
        // larger angles now, and is flipped back.
        work.points[2] = [-3.0, 0.0, 0.0];
        work.points[3] = [3.0, 0.0, 0.0];
        assert_eq!(work.delaunay().expect("not canceled"), 0);
        work.touch(&[0, 1]);
        assert_eq!(work.delaunay().expect("not canceled"), 1);
        assert!(work.edges.contains_key(&(0, 1)));
    }

    /// A point inside a plane face needs no test against other sheets; one
    /// on a curved face or on an edge does.
    #[test]
    fn only_points_inside_a_plane_face_stay_in_it() {
        let work = Work {
            plane: vec![true, false],
            ..Work::default()
        };
        assert!(work.stays_in_plane(Role::Face(0)));
        for role in [
            Role::Face(1),
            Role::Face(7),
            Role::Curve([0, 0]),
            Role::Corner,
        ] {
            assert!(!work.stays_in_plane(role), "{role:?}");
        }
    }

    /// A point left in the middle of a chord of a cylinder of radius 1 (at
    /// 0.99 from its axis, as a split leaves it), its six neighbours on the
    /// cylinder, the cap closed by a fan to a point inside: the snap puts it
    /// onto the cylinder, and nothing else moves (mitcad#5951).
    #[test]
    fn a_point_left_on_a_chord_is_snapped_onto_its_cylinder() {
        let on = |a: f64, z: f64| [a.cos(), a.sin(), z];
        let points = vec![
            [0.99, 0.0, 0.0],
            on(0.2, 0.0),
            on(0.1, 0.3),
            on(-0.1, 0.3),
            on(-0.2, 0.0),
            on(-0.1, -0.3),
            on(0.1, -0.3),
            [0.5, 0.0, 0.0],
        ];
        let mut triangles: Vec<[u32; 3]> = (1..=6).map(|i| [0, i, i % 6 + 1]).collect();
        triangles.extend((1..=6).map(|i| [7, i % 6 + 1, i]));
        let face: Vec<u32> = [0; 6].into_iter().chain([1; 6]).collect();
        let boundary = BoundarySurface::new(&points, &triangles, &face, &SurfaceOptions::default())
            .expect("a closed surface");
        let geometry = Tessellation::new(
            &boundary,
            vec![
                Some(AnalyticSurface::Cylinder {
                    origin: [0.0; 3],
                    axis: [0.0, 0.0, 1.0],
                    radius: 1.0,
                }),
                None,
            ],
        );
        let mut work = Work {
            points: points.clone(),
            triangles,
            face,
            planar_cos: PLANAR_TURN.cos(),
            gap: 0.0,
            turn_cos: (std::f64::consts::PI / 8.0).cos(),
            ..Work::default()
        };
        for t in 0..12 {
            work.link(t);
        }
        assert_eq!(work.snap(&geometry), 1);
        let p = work.points[0];
        assert!((p[0].hypot(p[1]) - 1.0).abs() < 1e-9, "{p:?}");
        assert!(p[1].abs() < 1e-9 && p[2].abs() < 1e-9, "{p:?}");
        assert_eq!(&work.points[1..], &points[1..]);
    }

    /// Two triangles of one curved face, bent by `bend` mm at the far
    /// corner, whose shared edge (0–1) faces two angles of about 147°: not
    /// Delaunay.
    fn bent_pair(bend: f64, gap: f64) -> Work {
        let mut work = Work {
            points: vec![
                [0.0, -1.0, 0.0],
                [0.0, 1.0, 0.0],
                [-0.3, 0.0, 0.0],
                [0.3, 0.0, bend],
            ],
            triangles: vec![[0, 1, 2], [1, 0, 3]],
            face: vec![0, 0],
            planar_cos: PLANAR_TURN.cos(),
            gap,
            turn_cos: (std::f64::consts::PI / 8.0).cos(),
            ..Work::default()
        };
        for t in 0..2 {
            work.link(t);
        }
        work
    }

    /// A flip across a bend of a curved face moves the surface by half the
    /// bend (the distance between the two diagonals): made within the gap
    /// the tolerance allows, refused beyond it and with no gap at all.
    #[test]
    fn a_flip_across_a_facet_is_made_within_the_tolerance_only() {
        // A bend of 0.02 mm: the diagonals 0.01 mm apart.
        let mut within = bent_pair(0.02, 0.02);
        assert!(within.flip(0, 1).is_some());
        assert!(within.edges.contains_key(&(2, 3)));
        assert!(!within.edges.contains_key(&(0, 1)));
        assert!(bent_pair(0.02, 0.0).flip(0, 1).is_none());
        // A bend of 0.1 mm: 0.05 mm apart, beyond the gap.
        assert!(bent_pair(0.1, 0.02).flip(0, 1).is_none());
        // The same pair flat flips as a plane, whatever the gap.
        assert!(bent_pair(0.0, 0.0).flip(0, 1).is_some());
    }

    /// A triangle bounded by edges between faces on all three sides is the
    /// last of its face, and a collapse of one of its edges is refused;
    /// with one side inside the face (another triangle of it beyond) it is
    /// not (mitcad#5558: faces narrower than the size were lost).
    #[test]
    fn the_last_triangle_of_a_face_is_never_collapsed_away() {
        let mut work = bent_pair(0.0, 0.0);
        work.face = vec![0, 1];
        for (a, b) in [(0, 1), (1, 2), (2, 0)] {
            work.fixed.insert(key(a, b));
        }
        assert!(work.last_of_face(0, 1, 2));
        assert!(work.last_of_face(1, 0, 2));
        // The other triangle's sides 1–3 and 3–0 are inside its face.
        assert!(!work.last_of_face(1, 0, 3));
        work.fixed.remove(&key(1, 2));
        assert!(!work.last_of_face(0, 1, 2));
    }

    /// A triangle inserted again under its new box is found there.
    #[test]
    fn a_changed_triangle_is_found_under_its_new_box() {
        let work = two_sheets();
        let mut near = work.near();
        let far = [[10.0, 10.0, 0.0], [11.0, 10.0, 0.0], [10.0, 11.0, 0.0]];
        assert!(listed(&near, &far).is_empty());
        near.moved(0, &work.triangle(0).map(|w| work.point(w)), &far);
        assert_eq!(listed(&near, &far), vec![0]);
        // Moved a little within the same cells: not listed twice.
        let beside = far.map(|p| [p[0] + 1e-6, p[1], p[2]]);
        near.moved(0, &far, &beside);
        assert_eq!(listed(&near, &beside), vec![0]);
    }

    /// A cube of 10 mm whose faces are grids of uneven triangles, five of them
    /// planes and the top a wave without an exact surface, with the faces it
    /// is put back on.
    fn uneven_cube() -> (Work, Tessellation) {
        const CELLS: usize = 8;
        let mut seed = 5u64;
        let mut jitter = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            0.6 * ((seed >> 33) as f64 / (1u64 << 31) as f64 - 0.5)
        };
        let mut number = std::collections::BTreeMap::new();
        let mut points: Vec<Vec3> = Vec::new();
        let mut triangles = Vec::new();
        let mut face = Vec::new();
        for tag in 0..6u32 {
            let (axis, far) = (tag as usize / 2, tag % 2 == 1);
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let mut corner = |i: usize, j: usize| -> u32 {
                let mut at = [0; 3];
                (at[axis], at[u], at[v]) = (if far { CELLS } else { 0 }, i, j);
                *number.entry(at).or_insert_with(|| {
                    // Off the grid along the faces it lies on, never off them.
                    let mut p = at.map(|k| {
                        let off = if k == 0 || k == CELLS { 0.0 } else { jitter() };
                        1.25 * k as f64 + off
                    });
                    if at[2] == CELLS {
                        let wave = p[0] * (10.0 - p[0]) * p[1] * (10.0 - p[1]) / 625.0;
                        p[2] += 0.2 * wave * p[0].sin();
                    }
                    points.push(p);
                    points.len() as u32 - 1
                })
            };
            for i in 0..CELLS {
                for j in 0..CELLS {
                    let (a, b) = (corner(i, j), corner(i + 1, j));
                    let (c, d) = (corner(i + 1, j + 1), corner(i, j + 1));
                    for [x, y, z] in [[a, b, c], [a, c, d]] {
                        triangles.push(if far { [x, y, z] } else { [x, z, y] });
                        face.push(tag);
                    }
                }
            }
        }
        let boundary = BoundarySurface::new(&points, &triangles, &face, &SurfaceOptions::default())
            .expect("a closed surface");
        let surfaces = (0..6usize)
            .map(|tag| {
                let (mut normal, far) = ([0.0; 3], tag % 2 == 1);
                normal[tag / 2] = if far { 1.0 } else { -1.0 };
                let point = if far { [10.0; 3] } else { [0.0; 3] };
                (tag != 5).then_some(AnalyticSurface::Plane { normal, point })
            })
            .collect();
        let mut work = Work {
            points,
            triangles,
            face,
            plane: (0..6).map(|tag| tag != 5).collect(),
            planar_cos: PLANAR_TURN.cos(),
            gap: 0.0,
            turn_cos: (std::f64::consts::PI / 8.0).cos(),
            ..Work::default()
        };
        for t in 0..work.triangles.len() as u32 {
            work.link(t);
        }
        let between: Vec<(u32, u32)> = work
            .edges
            .iter()
            .filter(|(_, pair)| work.face_of(pair[0]) != work.face_of(pair[1]))
            .map(|(e, _)| *e)
            .collect();
        work.fixed.extend(between);
        (work, Tessellation::new(&boundary, surfaces))
    }

    /// The collapses with the refusals found beforehand are those of asking
    /// every short edge again in its turn, although each collapse changes what
    /// was found for the edges round it (mitcad#6539).
    #[test]
    fn collapses_refused_beforehand_are_those_refused_in_their_turn() {
        let size = |_: [f64; 3]| 2.2;
        let (mut work, _) = uneven_cube();
        let (mut plain, _) = uneven_cube();
        let done = work.collapse_short(&size);
        let mut rings = plain.rings();
        let mut roles = plain.roles(&rings);
        let mut short = plain.ratios(&size);
        short.retain(|&(ratio, ..)| ratio < COLLAPSE);
        short.sort_unstable_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
        let refused = plain
            .may_collapse(&short, &rings, &roles, &size)
            .iter()
            .filter(|may| **may == [false; 2])
            .count();
        assert!(refused > 0 && refused < short.len(), "{refused}");
        let every = vec![[true; 2]; short.len()];
        let one_by_one = plain.collapse_each(&short, &every, &mut rings, &mut roles, &size);
        assert!(done > 1, "{done}");
        assert_eq!(done, one_by_one);
        assert_eq!(work.triangles, plain.triangles);
        assert_eq!(work.fixed, plain.fixed);
    }

    /// The smoothing moves every point to the same place, to the bit, whether
    /// their moves are found one at a time or many at once (mitcad#6539).
    #[test]
    fn points_smoothed_at_once_move_as_one_after_another() {
        let (mut one, geometry) = uneven_cube();
        let moved = one.smooth_by(&geometry, 1);
        assert!(moved > 100, "{moved}");
        for at_once in [7, 100, AT_ONCE] {
            let (mut many, _) = uneven_cube();
            assert_eq!(many.smooth_by(&geometry, at_once), moved, "{at_once}");
            assert_eq!(many.points, one.points, "{at_once}");
        }
    }

    /// Two triangles of one plane, sharing none, one or two corners: the
    /// test by their sides tells apart exactly those the exact test finds
    /// not to meet, and in a tilted plane, whose rounded corners are not
    /// quite in it, never two that meet (mitcad#6539).
    #[test]
    fn triangles_of_one_plane_are_told_apart_by_a_side() {
        let mut seed = 11u64;
        let mut next = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        let (mut apart, mut meeting) = ([0usize; 3], [0usize; 3]);
        for round in 0..3000 {
            let shared = round % 3;
            let flat: Vec<[f64; 2]> = (0..6).map(|_| [next(), next()]).collect();
            for (across, along) in [(0.0, 0.0), (0.3, 0.7)] {
                let at = |i: usize| {
                    let [x, y] = flat[i];
                    [x, y, across * x + along * y]
                };
                // The second triangle takes `shared` corners of the first.
                let ids = [0u32, 1, 2];
                let others = [0, 1, 2].map(|k| if k < shared { k as u32 } else { 3 + k as u32 });
                let (s, t) = (ids.map(|i| at(i as usize)), others.map(|i| at(i as usize)));
                let told =
                    beyond_a_side(&ids, &s, &others, &t) || beyond_a_side(&others, &t, &ids, &s);
                let (x, y) = (exact(&s).expect("points"), exact(&t).expect("points"));
                let meet = surface_pair_intersects(
                    [ids, others],
                    [&x[0], &x[1], &x[2]],
                    [&y[0], &y[1], &y[2]],
                );
                assert!(!(told && meet), "{s:?} {t:?}");
                if across == 0.0 {
                    assert_eq!(told, !meet, "{s:?} {t:?}");
                    let count = if meet { &mut meeting } else { &mut apart };
                    count[shared] += 1;
                }
            }
        }
        assert!(
            apart.iter().chain(&meeting).all(|&n| n > 50),
            "{apart:?} {meeting:?}"
        );
        // Not a number: left to the exact test.
        let s = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let t = [[f64::NAN, -1.0, 0.0], [1.0, -1.0, 0.0], [0.5, -2.0, 0.0]];
        assert!(!beyond_a_side(&[0, 1, 2], &s, &[3, 4, 5], &t));
    }
}
