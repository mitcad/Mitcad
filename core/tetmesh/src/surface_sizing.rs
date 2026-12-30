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
//! An edge inside a face whose middle lies right beside a corner facing it
//! waits for the flips ([`Work::crowded`], mitcad#7364). Of the two long
//! edges of a needle one is split; the flips then turn the other to the new
//! point, or it is split once nothing else changes. With both split at once
//! every round made three needles of one where its half length asks for two:
//! the roundings along a tube of 950 mm came to nearly twenty times the
//! triangles their size asked for, and the tetrahedralisation of the body to
//! more points than it may add.
//!
//! The surface keeps its shape within the triangulation's own tolerance. A
//! new point is the middle of an edge of the triangulation, so it lies on
//! the face's facets (on the edge between two faces for an edge there). An
//! edge is flipped only between two triangles of one face: two that lie in
//! one plane always (which changes how the plane is divided and not the
//! surface), two on a curved face only when the new pair lies within half
//! the triangulation's deviation of the old one and turns from it by less
//! than its angle ([`SurfaceTolerance`]), crosses no other triangle and
//! leaves the next sheet its room ([`Work::no_room`]). Without those flips a curved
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
//! a thin wall keep apart; nor is a collapse or a flip that takes a facet of
//! a curved face so far under its exact surface that the next sheet is no
//! farther beyond it than it went (mitcad#7364: each step is small against
//! the last one's facets, and many of them made one facet of a whole rounding,
//! which on a tube lay in the plane of the one inside it). Where one triangle fills a narrow tip of a face,
//! its two points beside the corner are kept at the same distance from it
//! ([`Work::level`], mitcad#5949). After the rounds every point still off its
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

mod sweep;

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

/// A face has a narrow tip at a corner where one triangle fills it with an
/// angle below this (radians, 45°): that triangle has an obtuse angle as soon
/// as one of its two edges from the corner is less than 0.7 of the other
/// ([`Work::level`], mitcad#5949).
const TIP: f64 = std::f64::consts::FRAC_PI_4;

/// The parts of the way to the farther point that a tip's nearer one tries
/// ([`Work::level`]).
const LEVEL_PARTS: [f64; 4] = [1.0, 0.75, 0.5, 0.25];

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

/// The short edges or the points one task tries ([`Work::find_collapses`],
/// [`Work::sweep`]).
const TRIES: usize = 64;

/// A triangle whose box overlaps more cells of the grid than this is listed
/// apart, asked about wherever one looks ([`Near`]): the surface as the
/// kernel gives it has triangles as long as the body beside those of its
/// smallest faces.
const WIDE: f64 = 4096.0;

/// A facet at most this much deeper under its exact surface, relative to the
/// deepest it replaces, is as deep ([`Work::no_room`]).
const AS_DEEP: f64 = 1e-6;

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
pub(crate) type Onto<'a> = &'a (dyn Fn(&[u32], Vec3) -> Option<Vec3> + Sync);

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

/// The edges `edges` of a surface of `points` points, once each, in order: by
/// their first points, then each point's few by their second.
fn in_order(edges: &[(u32, u32)], points: usize) -> Vec<(u32, u32)> {
    let mut from = vec![0usize; points + 1];
    for &(a, _) in edges {
        from[a as usize + 1] += 1;
    }
    for i in 1..from.len() {
        from[i] += from[i - 1];
    }
    let mut next = from.clone();
    let mut ends = vec![0; edges.len()];
    for &(a, b) in edges {
        ends[next[a as usize]] = b;
        next[a as usize] += 1;
    }
    let mut out: Vec<(u32, u32)> = Vec::with_capacity(edges.len());
    for (a, range) in from.windows(2).enumerate() {
        let ends = &mut ends[range[0]..range[1]];
        ends.sort_unstable();
        for (i, &b) in ends.iter().enumerate() {
            if i == 0 || ends[i - 1] != b {
                out.push((a as u32, b));
            }
        }
    }
    out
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

/// The shape of the triangle `a`, `b`, `c`: twice its inscribed circle's
/// radius over its circumscribed circle's, 1 for an equilateral one and 0 for
/// a flat one.
fn shape(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    let (x, y, z) = (v3::distance(a, b), v3::distance(b, c), v3::distance(c, a));
    let doubled = v3::norm(v3::cross(v3::sub(b, a), v3::sub(c, a)));
    let around = (x + y + z) * x * y * z;
    if around > 0.0 && around.is_finite() {
        4.0 * doubled * doubled / around
    } else {
        0.0
    }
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
    /// The faces' exact surfaces, by tag (none for a free-form face, and past
    /// its end).
    exact: Vec<Option<AnalyticSurface>>,
    planar_cos: f64,
    /// How far a flip on a curved face may move the surface (mm), and the
    /// cosine of how far it may turn a facet.
    gap: f64,
    turn_cos: f64,
    /// The grid of the triangles ([`Work::take_grid`]), once one was asked
    /// for: every change of a triangle lists it where it is then.
    grid: Option<Near>,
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

/// The triangles of an edge that was flipped and the edges round them.
type Flipped = ([u32; 2], [(u32, u32); 4]);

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
        // The two halves that keep their triangles' numbers lie in boxes
        // listed already.
        if let Some(mut grid) = self.grid.take() {
            for t in [n1, n2] {
                grid.insert(t, &self.triangle(t).map(|v| self.point(v)));
            }
            self.grid = Some(grid);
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

    /// The two triangles along the edge `a`–`b`, each with its corner facing
    /// it.
    fn sides(&self, a: u32, b: u32) -> Option<[(u32, u32); 2]> {
        Some([self.along(a, b)?, self.along(b, a)?])
    }

    /// Whether the edge `a`–`b` is worth a flip by its two triangles, `sides`,
    /// alone ([`Self::flip`]): they lie on one face, the angles facing the
    /// edge add up to more than π, and the new pair keeps the surface.
    fn turns(&self, a: u32, b: u32, sides: [(u32, u32); 2]) -> bool {
        let [(t1, c), (t2, d)] = sides;
        if c == d || self.face_of(t1) != self.face_of(t2) {
            return false;
        }
        let (pa, pb, pc, pd) = (self.point(a), self.point(b), self.point(c), self.point(d));
        if angle_at(pc, pa, pb) + angle_at(pd, pb, pa) <= std::f64::consts::PI + DELAUNAY_SLACK {
            return false;
        }
        // The quadrilateral a, d, b, c counterclockwise: a→d→c and d→b→c.
        let (m1, m2) = (normal(pa, pd, pc), normal(pd, pb, pc));
        let (n1, n2) = (normal(pa, pb, pc), normal(pb, pa, pd));
        if self.same_plane(n1, n2) {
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
        }
    }

    /// Flip edge `a`–`b` to the other diagonal of its two triangles when
    /// they lie on one face, the other diagonal is not an edge yet, the
    /// angles facing `a`–`b` add up to more than π (the Delaunay
    /// criterion), and the new pair keeps the surface: both new triangles
    /// have area and face the old pair's way (the quadrilateral is convex),
    /// in the old pair's plane when it is one, else within the gap and the
    /// turn the surface's tolerance allows ([`size_surface`]), where they
    /// cross no other triangle ([`Self::crosses`]) and leave the next sheet
    /// its room ([`Self::no_room`]). `near` is the grid of the triangles, made
    /// when the first flip on a face that is no plane asks for it. Returns the
    /// two triangles and the four edges round them when it flipped.
    fn flip(&mut self, a: u32, b: u32, near: &mut Option<Near>) -> Option<Flipped> {
        if self.fixed.contains(&key(a, b)) {
            return None;
        }
        let sides = self.sides(a, b)?;
        let [(t1, c), (t2, d)] = sides;
        if self.edges.contains_key(&key(c, d)) || !self.turns(a, b, sides) {
            return None;
        }
        let (old, new) = ([t1, t2], [[a, d, c], [d, b, c]]);
        let made = new.map(|tri| (tri, tri.map(|v| self.point(v))));
        let face = self.face_of(t1);
        if !self.in_plane(face) {
            let near = near.get_or_insert_with(|| self.near());
            if self.crosses(near, &made, &old)
                || made
                    .iter()
                    .any(|(_, corners)| self.no_room(near, corners, face, &old))
            {
                return None;
            }
        }
        if let Some(near) = near {
            for (t, (_, corners)) in old.into_iter().zip(&made) {
                near.moved(t, &self.triangle(t).map(|v| self.point(v)), corners);
            }
        }
        self.unlink(t1);
        self.unlink(t2);
        self.set(t1, new[0]);
        self.set(t2, new[1]);
        self.link(t1);
        self.link(t2);
        Some((old, [key(a, d), key(d, b), key(b, c), key(c, a)]))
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
    /// (mitcad#5585). Those not worth one by their triangles are found
    /// beforehand, in parallel, and looked at in their turn only where a flip
    /// changed one of the two (mitcad#7201).
    fn delaunay(&mut self) -> Result<usize, fieldcraft_mesh::Error> {
        let _piece = stages::piece("flips");
        let edges = in_order(&std::mem::take(&mut self.changed), self.points.len());
        let found = {
            let work = &*self;
            fieldcraft_parallel::map_grained(edges.len(), LOOK_UPS, |i| {
                let (a, b) = edges[i];
                if work.fixed.contains(&(a, b)) || !work.edges.contains_key(&(a, b)) {
                    return None;
                }
                // The triangles by which it is not worth a flip.
                let stays = work
                    .sides(a, b)
                    .filter(|&sides| !work.turns(a, b, sides))
                    .map(|sides| sides.map(|(t, _)| t));
                Some(((a, b), stays))
            })
        };
        let mut found = found.into_iter().flatten();
        let mut turned = vec![false; self.triangles.len()];
        let cap = FLIPS_PER_EDGE.saturating_mul(self.edges.len());
        // The edges round the flips, after all of those.
        let mut queue: VecDeque<(u32, u32)> = VecDeque::new();
        let mut flips = 0usize;
        let triangles = self.triangles.len();
        let mut near = self.grid.take().filter(|near| near.fits(triangles));
        while flips < cap {
            let (a, b) = match found.next() {
                Some((_, Some(pair))) if pair.iter().all(|&t| !turned[t as usize]) => continue,
                Some((edge, _)) => edge,
                None => match queue.pop_front() {
                    Some(edge) => edge,
                    None => break,
                },
            };
            if let Some((pair, round)) = self.flip(a, b, &mut near) {
                flips += 1;
                if flips.is_multiple_of(4096) {
                    progress::check()?;
                }
                for t in pair {
                    turned[t as usize] = true;
                }
                queue.extend(round);
            }
        }
        self.grid = near;
        // The flips' own triangles were looked at above; what the cap left
        // is for the next ones.
        self.changed.clear();
        self.changed.extend(found.map(|(edge, _)| edge));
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
        let edges: Vec<(u32, u32)> = self.edges.keys().copied().collect();
        self.ratios_of(&edges, field)
    }

    /// [`Self::ratios`] of the edges `edges`, in their order.
    fn ratios_of(
        &self,
        edges: &[(u32, u32)],
        field: &(dyn SizeField + Sync),
    ) -> Vec<(f64, u32, u32)> {
        let _piece = stages::piece("look-ups");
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

    /// Whether the middle of the edge `a`–`b`, `ratio` times as long as the
    /// size there, lies nearer to a corner facing it than an edge may be
    /// short ([`COLLAPSE`]): a point there would be one too many
    /// (mitcad#7364).
    fn crowded(&self, a: u32, b: u32, ratio: f64) -> bool {
        let (pa, pb) = (self.point(a), self.point(b));
        let (at, least) = (middle(pa, pb), COLLAPSE * v3::distance(pa, pb) / ratio);
        [self.along(a, b), self.along(b, a)]
            .into_iter()
            .flatten()
            .any(|(_, c)| v3::distance(self.point(c), at) < least)
    }

    /// The edges longer than [`SPLIT`] times the field's size at their
    /// middles, the longest against its size first.
    fn too_long(&self, field: &(dyn SizeField + Sync)) -> Vec<(f64, u32, u32)> {
        Self::longest_first(self.ratios(field))
    }

    /// Those of `out`, edges with their ratios, that are too long
    /// ([`Self::too_long`]).
    fn longest_first(mut out: Vec<(f64, u32, u32)>) -> Vec<(f64, u32, u32)> {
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
    /// The triangles over more than [`WIDE`] cells, in none of them.
    wide: Vec<u32>,
    /// The surface's triangles when it was made, the times it listed one then
    /// and those it has since.
    triangles: usize,
    first: usize,
    listings: usize,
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

/// Where a sweep moves a point, and whether to ask what it crosses; None
/// leaves it.
type Goes<'a> = &'a (dyn Fn(&Work, u32) -> Option<(Vec3, bool)> + Sync);

/// The cells of a box, by axis.
type Cells = [std::ops::RangeInclusive<i64>; 3];

/// Whether there are more than [`WIDE`] of them.
fn wide(cells: &Cells) -> bool {
    let count: f64 = cells
        .iter()
        .map(|along| *along.end() as f64 - *along.start() as f64 + 1.0)
        .product();
    count > WIDE
}

/// Whether the segment from `p` to `q` meets the triangle `t`, not lying in
/// its plane (T. Moeller and B. Trumbore, *Fast, minimum storage ray-triangle
/// intersection*, Journal of Graphics Tools 2(1):21–28, 1997).
fn segment_meets(p: Vec3, q: Vec3, t: &[Vec3; 3]) -> bool {
    let (way, u, w) = (v3::sub(q, p), v3::sub(t[1], t[0]), v3::sub(t[2], t[0]));
    let h = v3::cross(way, w);
    let volume = v3::dot(u, h);
    let from = v3::sub(p, t[0]);
    let k = v3::cross(from, u);
    // Not numbers, and so nowhere in the triangle, in its plane.
    let (x, y) = (v3::dot(from, h) / volume, v3::dot(way, k) / volume);
    let along = v3::dot(w, k) / volume;
    x >= 0.0 && y >= 0.0 && x + y <= 1.0 && (0.0..=1.0).contains(&along)
}

impl Near {
    /// One of no triangles.
    fn empty(cell: f64) -> Self {
        Self {
            cell,
            cells: IdMap::default(),
            wide: Vec::new(),
            triangles: 0,
            first: 0,
            listings: 0,
        }
    }

    /// Whether it still serves a surface of `triangles` triangles: one of
    /// twice as many has smaller ones than its cells are for, and one that
    /// lists each twice has them in cells they left. What is found is the
    /// same with any.
    fn fits(&self, triangles: usize) -> bool {
        triangles <= 2 * self.triangles && self.listings <= 2 * self.first
    }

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
        self.list(t, corner_box(corners), None);
    }

    /// Lists triangle `t`, listed with the corners `was`, in the cells its
    /// box overlaps now and did not then: listed again at every small move, a
    /// cell had each triangle several times (mitcad#6539).
    fn moved(&mut self, t: u32, was: &[Vec3; 3], corners: &[Vec3; 3]) {
        let listed = self.cells_of(corner_box(was));
        self.list(t, corner_box(corners), listed);
    }

    /// Lists triangle `t`, listed with the corners `was`, wherever it is as
    /// its corners go to `corners` one after another: in the cells the box
    /// round both overlaps.
    fn spread(&mut self, t: u32, was: &[Vec3; 3], corners: &[Vec3; 3]) {
        let from = corner_box(was);
        let to = corner_box(corners);
        let both = (
            [0, 1, 2].map(|k| from.0[k].min(to.0[k])),
            [0, 1, 2].map(|k| from.1[k].max(to.1[k])),
        );
        let listed = self.cells_of(from);
        self.list(t, both, listed);
    }

    /// Lists triangle `t` in the cells the box `area` overlaps but those
    /// `listed`. One listed as [`wide`] once is found from everywhere.
    fn list(&mut self, t: u32, area: (Vec3, Vec3), listed: Option<Cells>) {
        if listed.as_ref().is_some_and(wide) {
            return;
        }
        let Some(cells) = self.cells_of(area) else {
            return;
        };
        if wide(&cells) {
            self.listings += 1;
            self.wide.push(t);
            return;
        }
        let [xs, ys, zs] = cells;
        for x in xs {
            for y in ys.clone() {
                for z in zs.clone() {
                    let already = listed.as_ref().is_some_and(|[a, b, c]| {
                        a.contains(&x) && b.contains(&y) && c.contains(&z)
                    });
                    if !already {
                        self.listings += 1;
                        self.cells.entry([x, y, z]).or_default().push(t);
                    }
                }
            }
        }
    }

    /// Whether `test` holds for a triangle listed in the cells a box
    /// overlaps, one in several of them asked about again, or for one that is
    /// [`wide`]. In a box that is wide itself every triangle is asked about.
    fn any(&self, area: (Vec3, Vec3), mut test: impl FnMut(u32) -> bool) -> bool {
        let Some(cells) = self.cells_of(area) else {
            return false;
        };
        if self.wide.iter().any(|&t| test(t)) {
            return true;
        }
        if wide(&cells) {
            return self.cells.values().flatten().any(|&t| test(t));
        }
        let [xs, ys, zs] = cells;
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
        let mut near = Near::empty(if cell > 0.0 && cell.is_finite() {
            cell
        } else {
            1.0
        });
        for (t, &tri) in self.triangles.iter().enumerate() {
            if let (false, Ok(t)) = (tri[0] == NONE, u32::try_from(t)) {
                near.insert(t, &tri.map(|w| self.point(w)));
            }
        }
        near.triangles = self.triangles.len();
        near.first = near.listings;
        near
    }

    /// The grid kept from the last change of the surface, or a new one where
    /// there is none or it no longer fits. Whoever takes it lists the
    /// triangles it changes and puts it back: made again for each of the five
    /// steps of a round, it was a large part of the sizing's time
    /// (mitcad#7201).
    fn take_grid(&mut self) -> Near {
        match self.grid.take() {
            Some(near) if near.fits(self.triangles.len()) => near,
            _ => self.near(),
        }
    }

    /// Whether triangles `new` (their corners' ids and places) would meet
    /// a triangle of the surface other than those `replaced` anywhere but
    /// in the corners and edges they share (FieldCraft's exact test, the
    /// one the volume mesher's surface check makes).
    fn crosses(&self, near: &Near, new: &[([u32; 3], [Vec3; 3])], replaced: &[u32]) -> bool {
        self.crossed(near, new, replaced, |w| self.point(w), |_| true)
            .is_some()
    }

    /// A triangle [`Self::crosses`] finds, of the surface's triangles `among`
    /// holds for, their corners where `at` says.
    fn crossed(
        &self,
        near: &Near,
        new: &[([u32; 3], [Vec3; 3])],
        replaced: &[u32],
        at: impl Fn(u32) -> Vec3,
        among: impl Fn(u32) -> bool,
    ) -> Option<u32> {
        // The triangles tested against the one at hand.
        let mut seen: Vec<u32> = Vec::new();
        new.iter().find_map(|(ids, corners)| {
            let mut own = None;
            let mut met = None;
            let area = corner_box(corners);
            seen.clear();
            near.any(area, |u| {
                if !among(u) {
                    return false;
                }
                let tri = self.triangle(u);
                if tri[0] == NONE {
                    return false;
                }
                let other = tri.map(&at);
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
                let crosses = match (&own, exact(&other)) {
                    (None, _) => true,
                    (_, None) => false,
                    (Some(s), Some(t)) => surface_pair_intersects(
                        [*ids, tri],
                        [&s[0], &s[1], &s[2]],
                        [&t[0], &t[1], &t[2]],
                    ),
                };
                if crosses {
                    met = Some(u);
                }
                crosses
            });
            met
        })
    }

    /// Whether a point of role `role` is inside a plane face. The triangles
    /// round it, each turned the way it was ([`Self::ring_with`]) after it
    /// moves in the plane or is collapsed into a neighbour, cover what they
    /// covered before, so they can cross no other triangle and need no test
    /// for it.
    fn stays_in_plane(&self, role: Role) -> bool {
        matches!(role, Role::Face(f) if self.in_plane(f))
    }

    /// Whether face `f` is a plane.
    fn in_plane(&self, f: u32) -> bool {
        self.plane.get(f as usize).copied().unwrap_or(false)
    }

    /// The point of the exact surface of face `f` at the middle of a triangle
    /// on it, and the way from there to that middle; none for a free-form
    /// face.
    fn under(&self, corners: &[Vec3; 3], f: u32) -> Option<(Vec3, Vec3)> {
        let surface = self.exact.get(f as usize)?.as_ref()?;
        let [a, b, c] = *corners;
        let mid = v3::scale(v3::add(v3::add(a, b), c), 1.0 / 3.0);
        let on = surface.project(mid)?;
        Some((on, v3::sub(mid, on)))
    }

    /// Whether a triangle on face `f` would leave the next sheet of the
    /// surface too little room (mitcad#7364): its middle lies deeper under the
    /// face's exact surface than those of the triangles `replaced`, and
    /// another triangle lies between that surface and twice the depth.
    ///
    /// A flip or a collapse is judged against the triangles it replaces, so a
    /// row of them could take a facet any way from its surface, each a small
    /// one. The roundings of a tube, 4.5 mm outside and 1.5 mm inside a wall
    /// of 1.5 mm, came to one facet each over their quarter turn, and those
    /// two lie in one plane: no wall was left between them. A facet that is
    /// no deeper than the ones it replaces is not asked, as the two sides of
    /// a thin tube lie equally deep under their surfaces from the start.
    fn no_room(&self, near: &Near, corners: &[Vec3; 3], f: u32, replaced: &[u32]) -> bool {
        self.next_sheet(near, corners, f, replaced, |_| true)
            .is_some()
    }

    /// The triangle that lies too near ([`Self::no_room`]), of those `among`
    /// holds for.
    fn next_sheet(
        &self,
        near: &Near,
        corners: &[Vec3; 3],
        f: u32,
        replaced: &[u32],
        among: impl Fn(u32) -> bool,
    ) -> Option<u32> {
        if self.in_plane(f) {
            return None;
        }
        let (on, way) = self.under(corners, f)?;
        let deepest = replaced
            .iter()
            .filter(|&&t| self.face_of(t) == f)
            .filter_map(|&t| self.under(&self.triangle(t).map(|v| self.point(v)), f))
            .map(|(_, way)| v3::norm(way))
            .fold(0.0, f64::max);
        if v3::norm(way) <= deepest * (1.0 + AS_DEEP) {
            return None;
        }
        let end = v3::add_scaled(on, way, 2.0);
        let area = corner_box(&[on, end, end]);
        let mut met = None;
        near.any(area, |u| {
            if !among(u) || replaced.contains(&u) {
                return false;
            }
            let tri = self.triangle(u);
            if tri[0] == NONE {
                return false;
            }
            let other = tri.map(|v| self.point(v));
            let meets = boxes_meet(area, corner_box(&other)) && segment_meets(on, end, &other);
            if meets {
                met = Some(u);
            }
            meets
        });
        met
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

/// What is known of a collapse before its turn ([`Work::find_collapses`]).
enum Found {
    /// Nothing: it is asked in its turn.
    Unasked,
    /// It may not be ([`Work::collapsible`]).
    No,
    /// It may be, but this triangle is in its way ([`Work::blocked`]).
    Blocked(Collapse, u32),
    /// It may be, and nothing is in its way.
    Clear(Collapse),
}

/// Each point's triangles and what it may do ([`Work::around`]).
struct Around {
    rings: Vec<Vec<u32>>,
    roles: Vec<Role>,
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

/// A narrow tip of a face ([`TIP`]): the triangle that fills it, between two
/// edges that stay.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tip {
    corner: u32,
    /// The two points beside the corner, one on each edge, the nearer to it
    /// first (the lower one of two as near).
    near: u32,
    far: u32,
}

impl Work {
    /// Each point's triangles.
    fn rings(&self) -> Vec<Vec<u32>> {
        // Six round most points, and few more than eight.
        let mut rings: Vec<Vec<u32>> = (0..self.points.len())
            .map(|_| Vec::with_capacity(8))
            .collect();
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

    /// Each point's triangles and what it may do.
    fn around(&self) -> Around {
        let rings = self.rings();
        let roles = self.roles(&rings);
        Around { rings, roles }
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

    /// A triangle in the way of the collapse `plan` of point `b` into `a`, of
    /// those `among` holds for: one that the triangles that take `a` would
    /// cross ([`Self::crosses`]) or that they leave no room
    /// ([`Self::no_room`]).
    fn blocked(
        &self,
        near: &Near,
        (a, b): (u32, u32),
        plan: &Collapse,
        Around { rings, roles }: &Around,
        among: impl Fn(u32) -> bool + Copy,
    ) -> Option<u32> {
        let ring = &rings[b as usize];
        let new: Vec<([u32; 3], [Vec3; 3])> = self
            .moved(b, self.point(a), &plan.kept)
            .into_iter()
            .map(|(tri, corners)| (tri.map(|w| if w == b { a } else { w }), corners))
            .collect();
        if !self.stays_in_plane(roles[b as usize])
            && let Some(by) = self.crossed(near, &new, ring, |w| self.point(w), among)
        {
            return Some(by);
        }
        plan.kept.iter().zip(&new).find_map(|(&t, (_, corners))| {
            self.next_sheet(near, corners, self.face_of(t), ring, among)
        })
    }

    /// Collapse point `b` into `a` along their edge as `plan` says
    /// ([`Self::collapsible`]). Returns the points that were next to `b`.
    fn collapse(
        &mut self,
        (a, b): (u32, u32),
        plan: Collapse,
        Around { rings, roles }: &mut Around,
        near: &mut Near,
    ) -> Vec<u32> {
        let Collapse {
            gone,
            facing,
            kept,
            around,
        } = plan;
        // The two triangles on the edge go, the others take `a`.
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
        around
    }

    /// Whether each of the edges `short` may be collapsed into its first
    /// point and, where that is not so, into its second
    /// ([`Self::collapsible`]), and what is in its way ([`Self::blocked`]),
    /// found in parallel.
    fn find_collapses(
        &self,
        short: &[(f64, u32, u32)],
        around: &Around,
        field: &(dyn SizeField + Sync),
        near: &Near,
    ) -> Vec<[Found; 2]> {
        let find = |a: u32, b: u32| {
            let Some(plan) = self.collapsible(a, b, &around.rings, &around.roles, field) else {
                return Found::No;
            };
            match self.blocked(near, (a, b), &plan, around, |_| true) {
                Some(by) => Found::Blocked(plan, by),
                None => Found::Clear(plan),
            }
        };
        fieldcraft_parallel::map_grained(short.len(), TRIES, |i| {
            let (_, a, b) = short[i];
            match find(a, b) {
                clear @ Found::Clear(_) => [clear, Found::Unasked],
                other => [other, find(b, a)],
            }
        })
    }

    /// The edges `short` collapsed in their order where they may be
    /// ([`Self::collapsible`], [`Self::blocked`]). `found` says so of the
    /// surface as it is now ([`Self::find_collapses`]). Whether an edge may be
    /// is asked again only when a collapse before it changed a triangle of one
    /// of its points, as nothing else can change the answer; what is in its
    /// way, of the triangles changed since alone, and where one was, only once
    /// that one has changed (mitcad#7201). Returns the collapses.
    fn collapse_each(
        &mut self,
        short: &[(f64, u32, u32)],
        found: Vec<[Found; 2]>,
        round: &mut Around,
        field: &(dyn SizeField + Sync),
        near: &mut Near,
    ) -> usize {
        // The points a triangle of which changed since `found`, and the
        // triangles.
        let mut touched = vec![false; self.points.len()];
        let mut changed = vec![false; self.triangles.len()];
        let mut done = 0;
        for (&(_, a, b), found) in short.iter().zip(found) {
            if !self.edges.contains_key(&(a, b)) {
                continue;
            }
            let as_found = !touched[a as usize] && !touched[b as usize];
            for ((a, b), found) in [(a, b), (b, a)].into_iter().zip(found) {
                let clear_of_all =
                    |plan: &Collapse| self.blocked(near, (a, b), plan, round, |_| true).is_none();
                let found = if as_found { found } else { Found::Unasked };
                let plan = match found {
                    Found::No => None,
                    Found::Blocked(plan, by) => {
                        (changed[by as usize] && clear_of_all(&plan)).then_some(plan)
                    }
                    Found::Clear(plan) => {
                        let since = |t: u32| changed[t as usize];
                        self.blocked(near, (a, b), &plan, round, since)
                            .is_none()
                            .then_some(plan)
                    }
                    Found::Unasked => self
                        .collapsible(a, b, &round.rings, &round.roles, field)
                        .filter(clear_of_all),
                };
                if let Some(plan) = plan {
                    for &t in &round.rings[b as usize] {
                        changed[t as usize] = true;
                    }
                    for w in self.collapse((a, b), plan, round, near) {
                        touched[w as usize] = true;
                    }
                    touched[b as usize] = true;
                    done += 1;
                    break;
                }
            }
        }
        done
    }

    /// The edges `ratios`, each with its length against the size, that are
    /// shorter than [`COLLAPSE`] times the size, the shortest first.
    fn shortest_first(ratios: &[(f64, u32, u32)]) -> Vec<(f64, u32, u32)> {
        let mut short = ratios.to_vec();
        short.retain(|&(ratio, ..)| ratio < COLLAPSE);
        short.sort_unstable_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
        short
    }

    /// The edges shorter than [`COLLAPSE`] times the size collapsed where
    /// they may be ([`Self::collapse_each`]), the shortest against its size
    /// first. Returns the collapses and the edges that may now be longer than
    /// [`SPLIT`] times the size: those that were, and those of the triangles
    /// changed. Most of the short edges of a settled
    /// surface may not be, and asking each of them again one after another in
    /// every round was most of the sizing's time (mitcad#6539).
    fn collapse_short(&mut self, field: &(dyn SizeField + Sync)) -> (usize, Vec<(u32, u32)>) {
        let _piece = stages::piece("collapses");
        let mut around = self.around();
        let ratios = self.ratios(field);
        let short = Self::shortest_first(&ratios);
        let mut near = self.take_grid();
        let found = self.find_collapses(&short, &around, field, &near);
        let before = self.changed.len();
        let done = self.collapse_each(&short, found, &mut around, field, &mut near);
        self.grid = Some(near);
        let mut long: Vec<(u32, u32)> = ratios
            .iter()
            .filter(|(ratio, ..)| *ratio > SPLIT)
            .map(|&(_, a, b)| (a, b))
            .collect();
        long.extend_from_slice(&self.changed[before..]);
        let mut long = in_order(&long, self.points.len());
        long.retain(|e| self.edges.contains_key(e));
        (done, long)
    }

    /// The narrow tips of the faces ([`Tip`]).
    fn tips(&self, roles: &[Role]) -> Vec<Tip> {
        let mut out = Vec::new();
        for tri in &self.triangles {
            if tri[0] == NONE {
                continue;
            }
            for k in 0..3 {
                let [corner, a, b] = [0, 1, 2].map(|j| tri[(k + j) % 3]);
                if roles[corner as usize] != Role::Corner
                    || !self.fixed.contains(&key(corner, a))
                    || !self.fixed.contains(&key(corner, b))
                {
                    continue;
                }
                let [pc, pa, pb] = [corner, a, b].map(|v| self.point(v));
                if angle_at(pc, pa, pb) >= TIP {
                    continue;
                }
                let order = v3::distance(pc, pa).total_cmp(&v3::distance(pc, pb));
                let (near, far) = if order.then(a.cmp(&b)).is_le() {
                    (a, b)
                } else {
                    (b, a)
                };
                out.push(Tip { corner, near, far });
            }
        }
        out
    }

    /// The lowest [`shape`] of the triangles `ring` with point `v` at `at`.
    fn ring_shape(&self, v: u32, at: Vec3, ring: &[u32]) -> f64 {
        self.moved(v, at, ring)
            .iter()
            .map(|(_, [a, b, c])| shape(*a, *b, *c))
            .fold(f64::INFINITY, f64::min)
    }

    /// The two points beside a narrow tip's corner at the same distance from
    /// it (mitcad#5949): the nearer one is slid out along its edge towards the
    /// farther one's distance, as far as the worst triangle round it gets
    /// better, its edge stays within [`SPLIT`] times the size and no other
    /// triangle is crossed. `around` is the surface's ([`Self::around`]).
    /// Returns the points moved.
    ///
    /// The two edges are divided apart, each by its own length and size, and
    /// one triangle fills the tip: at 1.21 and 1.71 mm from a corner between a
    /// line and the circle it touches it had an angle of 137°, and no element
    /// on such a triangle has a radius ratio above 0.30. As far out as the
    /// farther point it allows 0.53. Outward, as the tip of 0° between two
    /// curves that touch is the wider the farther out.
    fn level(&mut self, geometry: &Tessellation, field: &dyn SizeField, around: &Around) -> usize {
        let _piece = stages::piece("narrow-tips");
        let Around { rings, roles } = around;
        let tips = self.tips(roles);
        if tips.is_empty() {
            return 0;
        }
        let mut grid = self.take_grid();
        let mut moved = 0;
        for Tip { corner, near, far } in tips {
            let Role::Curve(pair) = roles[near as usize] else {
                continue;
            };
            let (c, p) = (self.point(corner), self.point(near));
            let reach = v3::distance(c, self.point(far));
            let short = reach - v3::distance(c, p);
            let Some(out) = v3::unit(v3::sub(p, c)) else {
                continue;
            };
            if short <= STILL * reach {
                continue;
            }
            let ring = &rings[near as usize];
            let mut best = self.ring_shape(near, p, ring);
            let mut place = None;
            for part in LEVEL_PARTS {
                let Some(q) = geometry.slide_curve(pair, p, v3::scale(out, part * short)) else {
                    continue;
                };
                let size = field.size(middle(c, q));
                let fits = size.is_finite() && v3::distance(c, q) <= SPLIT * size;
                if !fits || !q.iter().all(|x| x.is_finite()) {
                    continue;
                }
                let lowest = self.ring_shape(near, q, ring);
                if lowest > best
                    && self.ring_with(near, q, ring).is_some()
                    && !self.crosses(&grid, &self.moved(near, q, ring), ring)
                {
                    best = lowest;
                    place = Some(q);
                }
            }
            let Some(q) = place else { continue };
            if let Some(x) = self.points.get_mut(near as usize) {
                *x = q;
            }
            for &t in ring {
                let tri = self.triangle(t);
                let was = tri.map(|w| if w == near { p } else { self.point(w) });
                grid.moved(t, &was, &tri.map(|w| self.point(w)));
            }
            self.touch(ring);
            moved += 1;
        }
        self.grid = Some(grid);
        moved
    }

    /// Every point inside a face moved toward the middle of its neighbours
    /// in the face's tangent plane and put back on the face (`geometry`:
    /// the face's exact surface where it has one, else the triangulation
    /// as the kernel gave it), and every point of an edge between faces
    /// toward the middle of its two neighbours along the edge, each move
    /// kept only when its triangles keep their way, their smallest angle
    /// does not fall below what it was or [`SMOOTH_GOOD`] and they cross no
    /// other triangle of the surface ([`Self::crosses`]). The nearer point
    /// beside a narrow tip's corner stays: it goes by the farther one
    /// ([`Self::level`]), and the middle of its neighbours would pull it back.
    /// `around` is the surface's ([`Self::around`]). Returns the moves.
    fn smooth(&mut self, geometry: &Tessellation, Around { rings, roles }: &Around) -> usize {
        let _piece = stages::piece("smoothing");
        let held: IdSet<u32> = self.tips(roles).iter().map(|tip| tip.near).collect();
        self.sweep(rings, &|work, v| {
            if held.contains(&v) {
                return None;
            }
            let role = roles[v as usize];
            let to = work.smoothed(v, &rings[v as usize], role, geometry)?;
            Some((to, !work.stays_in_plane(role)))
        })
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
    fn put_onto(&mut self, target: &(dyn Fn(Role, Vec3) -> Option<Vec3> + Sync)) -> usize {
        let _piece = stages::piece("snapping");
        let Around { rings, roles } = self.around();
        self.sweep(&rings, &|work, v| {
            let p = work.point(v);
            let to = target(roles[v as usize], p)?;
            let goes = to.iter().all(|x| x.is_finite())
                && v3::distance(p, to) != 0.0
                && work.ring_with(v, to, &rings[v as usize]).is_some();
            goes.then_some((to, true))
        })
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
        self.grid = None;
    }
}

/// The rounds of isotropic remeshing after the splits (mitcad#5558; M.
/// Botsch and L. Kobbelt, *A remeshing approach to multiresolution
/// modeling*, SGP 2004): edges shorter than [`COLLAPSE`] times the size
/// collapsed, edges longer than [`SPLIT`] split, the Delaunay flips, and
/// the points smoothed on their faces and edges, the two beside a narrow
/// tip's corner kept level with each other ([`Work::level`]). Splitting alone
/// leaves the kernel's points where they were and adds midpoints, so a face's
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
        let (collapsed, long) = work.collapse_short(field);
        report.collapses += collapsed;
        let mut split = 0usize;
        for (_, a, b) in Work::longest_first(work.ratios_of(&long, field)) {
            if work.points.len() >= MAX_POINTS {
                break;
            }
            if work.edges.contains_key(&(a, b)) && work.split(a, b) {
                split += 1;
            }
        }
        report.splits += split;
        report.flips += work.delaunay()?;
        let around = work.around();
        let moved = work.smooth(geometry, &around) + work.level(geometry, field, &around);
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
    let faces = boundary.tri_face().iter().max();
    let exact: Vec<Option<AnalyticSurface>> = (0..faces.map_or(0, |f| f.saturating_add(1)))
        .map(|f| geometry.and_then(|g| g.analytic(f).copied()))
        .collect();
    size_surface_with(boundary, field, tolerance, &exact, geometry, None)
}

/// [`size_surface_on`] with the faces' exact surfaces `exact`, by tag, also
/// where the remeshing is left out (no `geometry`); the points on free-form
/// faces are then put onto their finer reference triangulation with `onto`
/// ([`Work::lift`]).
fn size_surface_with(
    boundary: &BoundarySurface,
    field: &(dyn SizeField + Sync),
    tolerance: &SurfaceTolerance,
    exact: &[Option<AnalyticSurface>],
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
        plane: exact
            .iter()
            .map(|s| matches!(s, Some(AnalyticSurface::Plane { .. })))
            .collect(),
        exact: exact.to_vec(),
        planar_cos: PLANAR_TURN.cos(),
        gap: (tolerance.deviation / 2.0).max(0.0),
        turn_cos: tolerance
            .angle
            .clamp(0.0, std::f64::consts::FRAC_PI_2)
            .cos(),
        grid: None,
    };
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
    // Whether the crowded edges are split too: when nothing else changed.
    let mut every = false;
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
        let mut left = 0usize;
        for (ratio, a, b) in long {
            if work.points.len() >= MAX_POINTS {
                break;
            }
            if !every && !work.fixed.contains(&(a, b)) && work.crowded(a, b, ratio) {
                left += 1;
                continue;
            }
            if work.edges.contains_key(&(a, b)) && work.split(a, b) {
                split += 1;
                if split.is_multiple_of(4096) {
                    progress::check()?;
                }
            }
        }
        report.splits += split;
        let flips = work.delaunay()?;
        report.flips += flips;
        if work.points.len() >= MAX_POINTS {
            report.stopped = Some(format!(
                "the surface reached {MAX_POINTS} points with edges still longer than the size"
            ));
            break;
        }
        if split == 0 && left == 0 {
            report.stopped = Some("edges longer than the size could not be split".to_owned());
            break;
        }
        every = split == 0 && flips == 0;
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
            canonical,
            relaxing.then_some(&exact),
            onto,
        )?;
        seconds.add(&sized.seconds);
        let mut made = surface(&sized, &mut seconds);
        if relaxing && made.is_err() {
            // The remeshing moved a point through a thin wall or folded a
            // triangle over: this pass and the rest without it.
            relaxing = false;
            sized = size_surface_with(&boundary, &field, tolerance, canonical, None, onto)?;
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

    /// A prism 1 mm high over a tip of 14° between two planes, 3 mm long:
    /// the first points beside its corner (0 at the top, 5 at the bottom) are
    /// 1.2 mm from it along one edge (4 and 9) and 1.7 mm along the other (1
    /// and 6).
    fn tip_prism() -> (Work, Tessellation) {
        let (sin, cos) = 14f64.to_radians().sin_cos();
        let outline = [
            [0.0, 0.0],
            [1.7 * sin, 1.7 * cos],
            [3.0 * sin, 3.0 * cos],
            [0.0, 3.0],
            [0.0, 1.2],
        ];
        let points: Vec<Vec3> = [1.0, 0.0]
            .iter()
            .flat_map(|&z| outline.iter().map(move |p| [p[0], p[1], z]))
            .collect();
        let mut triangles = Vec::new();
        let mut face = Vec::new();
        for [a, b, c] in [[0, 1, 4], [4, 1, 3], [1, 2, 3]] {
            triangles.extend([[a, b, c], [a + 5, c + 5, b + 5]]);
            face.extend([0, 1]);
        }
        for (i, side) in [2, 2, 3, 4, 4].into_iter().enumerate() {
            let i = i as u32;
            let j = (i + 1) % 5;
            triangles.extend([[i, i + 5, j + 5], [i, j + 5, j]]);
            face.extend([side, side]);
        }
        let boundary = BoundarySurface::new(&points, &triangles, &face, &SurfaceOptions::default())
            .expect("a closed surface");
        let plane = |point: Vec3, normal: Vec3| Some(AnalyticSurface::Plane { normal, point });
        let geometry = Tessellation::new(
            &boundary,
            vec![
                plane([0.0, 0.0, 1.0], [0.0, 0.0, 1.0]),
                plane([0.0; 3], [0.0, 0.0, -1.0]),
                plane([0.0; 3], [cos, -sin, 0.0]),
                plane([0.0, 3.0, 0.0], [0.0, 1.0, 0.0]),
                plane([0.0; 3], [-1.0, 0.0, 0.0]),
            ],
        );
        let mut work = Work {
            points,
            triangles,
            face,
            planar_cos: PLANAR_TURN.cos(),
            gap: 0.0,
            turn_cos: (std::f64::consts::PI / 8.0).cos(),
            ..Work::default()
        };
        for t in 0..16 {
            work.link(t);
        }
        let between: Vec<(u32, u32)> = work
            .edges
            .iter()
            .filter(|(_, pair)| work.face_of(pair[0]) != work.face_of(pair[1]))
            .map(|(e, _)| *e)
            .collect();
        work.fixed.extend(between);
        (work, geometry)
    }

    /// The two points beside a narrow tip's corner end at the same distance
    /// from it: at 1.2 and 1.7 mm its triangle has an angle of 142° and a
    /// shape of 0.22, level 0.43 (mitcad#5949).
    #[test]
    fn the_points_beside_a_narrow_tip_are_level() {
        let (mut work, geometry) = tip_prism();
        let before = work.points.clone();
        let of_tip = |work: &Work| shape(work.point(0), work.point(1), work.point(4));
        assert!((of_tip(&work) - 0.223).abs() < 1e-3, "{}", of_tip(&work));
        let around = work.around();
        assert_eq!(work.level(&geometry, &|_: [f64; 3]| 2.0, &around), 2);
        assert!((of_tip(&work) - 0.428).abs() < 1e-3, "{}", of_tip(&work));
        for (v, was) in before.iter().enumerate() {
            let expected = match v {
                4 | 9 => [0.0, 1.7, was[2]],
                _ => *was,
            };
            let p = work.points[v];
            assert!(v3::distance(p, expected) < 1e-9, "{v}: {p:?}");
        }
        // Level: nothing more to do.
        assert_eq!(work.level(&geometry, &|_: [f64; 3]| 2.0, &around), 0);
    }

    /// No farther out than the longest edge the size allows, 4/3 mm at a size
    /// of 1 mm: a quarter of the way.
    #[test]
    fn a_point_beside_a_tip_keeps_its_edge_within_the_size() {
        let (mut work, geometry) = tip_prism();
        let around = work.around();
        assert_eq!(work.level(&geometry, &|_: [f64; 3]| 1.0, &around), 2);
        for v in [4, 9] {
            let p = work.points[v];
            assert!((p[1] - 1.325).abs() < 1e-9, "{p:?}");
        }
    }

    /// The smoothing leaves the nearer point beside a tip's corner where it
    /// is, not half-way to the next one along its edge.
    #[test]
    fn the_smoothing_leaves_the_nearer_point_beside_a_tip() {
        let (mut work, geometry) = tip_prism();
        let around = work.around();
        let tips = work.tips(&around.roles);
        let tip = |corner, near, far| Tip { corner, near, far };
        assert_eq!(tips, vec![tip(0, 4, 1), tip(5, 9, 6)]);
        let before = work.points.clone();
        work.smooth(&geometry, &around);
        for v in [4, 9] {
            assert_eq!(work.points[v], before[v]);
        }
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
        assert!(within.flip(0, 1, &mut None).is_some());
        assert!(within.edges.contains_key(&(2, 3)));
        assert!(!within.edges.contains_key(&(0, 1)));
        assert!(bent_pair(0.02, 0.0).flip(0, 1, &mut None).is_none());
        // A bend of 0.1 mm: 0.05 mm apart, beyond the gap.
        assert!(bent_pair(0.1, 0.02).flip(0, 1, &mut None).is_none());
        // The same pair flat flips as a plane, whatever the gap.
        assert!(bent_pair(0.0, 0.0).flip(0, 1, &mut None).is_some());
    }

    /// The flip of [`bent_pair`] within its tolerance, with a triangle of
    /// another sheet over the pair: refused where the new pair would cross it,
    /// made where it lies clear above both (mitcad#7364).
    #[test]
    fn a_flip_through_another_sheet_is_refused() {
        // The new pair rises from the ends of the edge to 0.01 mm at its
        // middle, 0.005 mm half way.
        for (height, made) in [(0.005, false), (0.03, true)] {
            let mut work = bent_pair(0.02, 0.02);
            work.points.extend([
                [-0.05, -0.55, height],
                [0.05, -0.55, height],
                [0.0, -0.45, height],
            ]);
            work.triangles.push([4, 5, 6]);
            work.face.push(1);
            work.link(2);
            assert_eq!(work.flip(0, 1, &mut None).is_some(), made, "{height}");
            assert_eq!(work.edges.contains_key(&(2, 3)), made, "{height}");
        }
    }

    /// One facet over the quarter turn of a rounding of 4.5 mm, its middle
    /// 1.15 mm under the exact surface, in place of one over half of it: it
    /// has no room with another sheet 2 mm under the surface, though it
    /// crosses nothing, and has it with the sheet 3 mm under it. A facet that
    /// was as deep already is not asked (mitcad#7364).
    #[test]
    fn a_facet_over_a_whole_rounding_needs_room_under_it() {
        let on = |degrees: f64, z: f64| {
            let a = degrees.to_radians();
            [4.5 * a.cos(), 4.5 * a.sin(), z]
        };
        for (under, no_room) in [(2.0, true), (3.0, false)] {
            // The other sheet: a triangle square to the rounding's middle.
            let half = std::f64::consts::FRAC_1_SQRT_2;
            let at = |along: f64, z: f64| {
                let r = 4.5 - under;
                [half * (r - along), half * (r + along), z]
            };
            let mut work = Work {
                points: vec![
                    on(0.0, 0.0),
                    on(45.0, 0.0),
                    on(45.0, 10.0),
                    on(90.0, 0.0),
                    on(90.0, 10.0),
                    at(-20.0, -20.0),
                    at(20.0, -20.0),
                    at(0.0, 40.0),
                ],
                triangles: vec![[0, 1, 2], [5, 7, 6], [0, 3, 4]],
                face: vec![0, 1, 0],
                exact: vec![Some(AnalyticSurface::Cylinder {
                    origin: [0.0; 3],
                    axis: [0.0, 0.0, 1.0],
                    radius: 4.5,
                })],
                ..Work::default()
            };
            let whole = work.triangle(2).map(|v| work.point(v));
            let (_, way) = work.under(&whole, 0).expect("a cylinder's facet");
            assert!((v3::norm(way) - 1.146).abs() < 1e-3, "{way:?}");
            // In place of one as deep: not asked.
            assert!(!work.no_room(&work.near(), &whole, 0, &[2]));
            work.triangles.truncate(2);
            work.face.truncate(2);
            let near = work.near();
            assert!(!work.crosses(&near, &[([0, 3, 4], whole)], &[0]));
            assert_eq!(work.no_room(&near, &whole, 0, &[0]), no_room, "{under}");
        }
    }

    /// A triangle as long as a body among those of its smallest faces is
    /// listed apart and found from anywhere, and a box as long finds every
    /// triangle (mitcad#7364).
    #[test]
    fn a_triangle_over_very_many_cells_is_listed_apart() {
        let mut work = two_sheets();
        for i in 0..2000u32 {
            let x = f64::from(i);
            work.points
                .extend([[x, 5.0, 0.0], [x + 0.5, 5.0, 0.0], [x, 5.5, 0.0]]);
            work.triangles.push([6 + 3 * i, 7 + 3 * i, 8 + 3 * i]);
            work.face.push(2);
        }
        let long = [
            [0.0, 6.0, 0.0],
            [2000.0, 900.0, 900.0],
            [2000.0, 901.0, 900.0],
        ];
        let first = work.points.len() as u32;
        work.points.extend(long);
        work.triangles.push([first, first + 1, first + 2]);
        work.face.push(3);
        let near = work.near();
        assert_eq!(near.wide, vec![2002]);
        assert_eq!(listed(&near, &[[0.2, 0.2, 0.0]; 3]), vec![0, 1, 2002]);
        let mut all = listed(&near, &long);
        all.dedup();
        assert_eq!(all.len(), work.triangles.len());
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

    /// Two sheets of 6 x 6 squares, 0.15 of a square apart, each square of
    /// four triangles round a point in it, every other corner 0.3 higher. In
    /// two squares of three the lower sheet's point hangs below its corners,
    /// nearer a high one, and the upper one's stands above them, nearer a low
    /// one: gone into those corners the two sheets' new diagonals cross. In the
    /// third both stand above their corners, the upper one's higher.
    fn two_quilts() -> Work {
        const SIDE: u32 = 7;
        const GAP: f64 = 0.15;
        let mut work = Work {
            planar_cos: PLANAR_TURN.cos(),
            turn_cos: 0.01,
            ..Work::default()
        };
        let high = |i: u32, j: u32| 0.3 * f64::from((i + j) % 2);
        for sheet in 0..2u32 {
            let first = work.points.len() as u32;
            let up = GAP * f64::from(sheet);
            for (i, j) in (0..SIDE).flat_map(|i| (0..SIDE).map(move |j| (i, j))) {
                work.points
                    .push([f64::from(i), f64::from(j), up + high(i, j)]);
            }
            for (i, j) in (0..SIDE - 1).flat_map(|i| (0..SIDE - 1).map(move |j| (i, j))) {
                let hangs = (i + 2 * j) % 3 != 0;
                // The corner it is nearer to: this one, or the next along x.
                let (to_high, z) = match (hangs, sheet) {
                    (true, 0) => (true, -0.1),
                    (true, _) => (false, up + 0.4),
                    (false, 0) => (false, 0.5),
                    (false, _) => (false, up + 0.55),
                };
                let own = to_high == ((i + j) % 2 == 1);
                let (x, y) = if own { (0.4, 0.4) } else { (0.6, 0.4) };
                let centre = work.points.len() as u32;
                work.points.push([f64::from(i) + x, f64::from(j) + y, z]);
                let ring =
                    [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(x, y)| first + (i + x) * SIDE + j + y);
                for k in 0..4 {
                    work.triangles.push([ring[k], ring[(k + 1) % 4], centre]);
                    work.face.push(sheet);
                }
            }
        }
        for t in 0..work.triangles.len() as u32 {
            work.link(t);
        }
        work
    }

    /// The collapses with their answers found beforehand are those of asking
    /// every short edge in its turn, although each collapse changes what was
    /// found for the edges round it (mitcad#6539) and may take a triangle out
    /// of another's way or put one into it, in another sheet (mitcad#7201).
    #[test]
    fn collapses_refused_beforehand_are_those_refused_in_their_turn() {
        for (make, size) in [
            ((|| uneven_cube().0) as fn() -> Work, 2.2),
            (two_quilts as fn() -> Work, 1.1),
        ] {
            let size = move |_: [f64; 3]| size;
            let (mut work, mut plain) = (make(), make());
            let short = Work::shortest_first(&plain.ratios(&size));
            let mut around = plain.around();
            let mut near = plain.near();
            let found = plain.find_collapses(&short, &around, &size, &near);
            let refused = found
                .iter()
                .filter(|[first, _]| !matches!(first, Found::Clear(_)))
                .count();
            assert!(refused > 0 && refused < short.len(), "{refused}");
            let (done, long) = work.collapse_short(&size);
            let unasked: Vec<[Found; 2]> = short
                .iter()
                .map(|_| [Found::Unasked, Found::Unasked])
                .collect();
            let one_by_one = plain.collapse_each(&short, unasked, &mut around, &size, &mut near);
            assert!(done > 1, "{done}");
            assert_eq!(done, one_by_one);
            assert_eq!(work.triangles, plain.triangles);
            assert_eq!(work.fixed, plain.fixed);
            // No edge that is too long is left out.
            assert_eq!(
                Work::longest_first(work.ratios_of(&long, &size)),
                work.too_long(&size)
            );
        }
        let quilts = two_quilts();
        let short = Work::shortest_first(&quilts.ratios(&|_: [f64; 3]| 1.1));
        let found =
            quilts.find_collapses(&short, &quilts.around(), &|_: [f64; 3]| 1.1, &quilts.near());
        let blocked = |found: &[Found; 2]| matches!(found[0], Found::Blocked(..));
        assert!(found.iter().any(blocked));
    }

    /// The flips are those of looking at every edge in its turn, and the grid
    /// kept through splits, flips, collapses and moves finds what one made
    /// anew does (mitcad#7201).
    #[test]
    fn the_flips_and_the_grid_are_those_made_anew() {
        let size = |_: [f64; 3]| 0.9;
        let (mut work, geometry) = uneven_cube();
        let (mut plain, _) = uneven_cube();
        for work in [&mut work, &mut plain] {
            work.gap = 0.05;
        }
        let mut queue: VecDeque<(u32, u32)> = plain.edges.keys().copied().collect();
        queue.make_contiguous().sort_unstable();
        let mut flips = 0;
        while let Some((a, b)) = queue.pop_front() {
            if let Some((_, round)) = plain.flip(a, b, &mut None) {
                flips += 1;
                queue.extend(round);
            }
        }
        assert!(flips > 1, "{flips}");
        assert_eq!(work.delaunay().expect("not stopped"), flips);
        assert_eq!(work.triangles, plain.triangles);
        let listed = |near: &Near, work: &Work, corners: &[Vec3; 3]| {
            let mut out = listed(near, corners);
            out.dedup();
            let area = corner_box(corners);
            out.retain(|&t| {
                let tri = work.triangle(t);
                tri[0] != NONE && boxes_meet(area, corner_box(&tri.map(|w| work.point(w))))
            });
            out
        };
        let mut report = SurfaceSizing::default();
        for round in 0..3 {
            let (_, long) = work.collapse_short(&size);
            for (_, a, b) in Work::longest_first(work.ratios_of(&long, &size)) {
                work.split(a, b);
            }
            report.flips += work.delaunay().expect("not stopped");
            let around = work.around();
            report.moves += work.smooth(&geometry, &around);
            let kept = work.grid.as_ref().expect("a grid");
            let anew = work.near();
            for tri in &work.triangles {
                if tri[0] != NONE {
                    let corners = tri.map(|w| work.point(w));
                    let found = listed(kept, &work, &corners);
                    assert_eq!(found, listed(&anew, &work, &corners), "{round}");
                }
            }
        }
        assert!(report.flips > 0 && report.moves > 0, "{report:?}");
    }

    /// Two sheets of 12 x 12 squares 0.3 of a square apart, the points of
    /// one between those of the other in their order.
    fn two_grids() -> Work {
        const SIDE: u32 = 13;
        let id = |sheet: u32, i: u32, j: u32| 2 * (i * SIDE + j) + sheet;
        let mut work = Work {
            planar_cos: PLANAR_TURN.cos(),
            turn_cos: (std::f64::consts::PI / 8.0).cos(),
            ..Work::default()
        };
        for i in 0..SIDE {
            for j in 0..SIDE {
                for z in [0.0, 0.3] {
                    work.points.push([f64::from(i), f64::from(j), z]);
                }
            }
        }
        for (i, j) in (0..SIDE - 1).flat_map(|i| (0..SIDE - 1).map(move |j| (i, j))) {
            for sheet in [0, 1] {
                let [a, b, c, d] =
                    [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(x, y)| id(sheet, i + x, j + y));
                work.triangles.extend([[a, b, c], [a, c, d]]);
                work.face.extend([sheet; 2]);
            }
        }
        for t in 0..work.triangles.len() as u32 {
            work.link(t);
        }
        work
    }

    /// Of moves that would take points of one sheet through the other, those
    /// are made that are made one after another: a point another has made way
    /// for may go, one may not that another went before, and where one goes
    /// depends on whether its neighbours went (mitcad#7201).
    #[test]
    fn moves_that_cross_are_refused_as_one_after_another() {
        let rings = two_grids().rings();
        let goes = |work: &Work, v: u32| {
            let [x, y, z] = work.point(v);
            let around = work.neighbours(v, &rings[v as usize]);
            let mean = around.iter().map(|&w| work.point(w)[2]).sum::<f64>() / around.len() as f64;
            let part = f64::from(v * 7919 % 101) / 101.0;
            Some(([x, y, z + 0.9 * part - 0.45 + 0.1 * (mean - z)], true))
        };
        let (mut work, mut plain) = (two_grids(), two_grids());
        for _ in 0..3 {
            let mut near = plain.near();
            let mut moved = 0;
            for v in 0..plain.points.len() as u32 {
                let ring = &rings[v as usize];
                let (to, _) = goes(&plain, v).expect("every point goes");
                let new = plain.moved(v, to, ring);
                if plain.crosses(&near, &new, ring) {
                    continue;
                }
                for (&t, (tri, corners)) in ring.iter().zip(&new) {
                    near.moved(t, &tri.map(|w| plain.point(w)), corners);
                }
                plain.points[v as usize] = to;
                moved += 1;
            }
            assert!(moved > 20 && moved < plain.points.len() - 20, "{moved}");
            assert_eq!(work.sweep(&rings, &goes), moved);
            assert!(work.points == plain.points);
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
