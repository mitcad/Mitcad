// SPDX-License-Identifier: MIT
//! Accessibility Analysis (mitcad#2638): which parts of a body's faces a
//! tool, a laser, a spray, a probe or a nozzle can reach from a direction
//! or from a plane, with the rest of the design in the way. Worked out in
//! Rust on triangle meshes in the design's coordinates (the meshes Print
//! Analysis and Draft Analysis use, `Kernel::triangle_mesh_faces`), through
//! a bounding volume hierarchy of the triangles. Nothing here changes a
//! body.
//!
//! Each triangle of the analysed body is sampled (its centroid, more on
//! large triangles, as Print Analysis' walls are, [`samples`]). A sample is
//! reached when:
//!
//! - **Without a tool radius** (a ray): its face turns towards the
//!   approach (the outward normal more than [`FACING`] along it) and the
//!   ray from it along the approach meets no triangle of the obstacles nor
//!   of its own body: far away for [`Approach::Direction`], as far as the
//!   plane for [`Approach::Plane`] (square to the plane, towards it).
//! - **With a tool radius `r`** (a ball): the ball of radius `r` touching
//!   the face there from outside (its centre `r` along the surface's
//!   normal, the corners' normals interpolated as Print Analysis does)
//!   moves away along the approach (to far away, or to the plane) without
//!   cutting into any triangle by more than the tolerance. The face may be
//!   square to the approach (the ball slides along it) but not turned away
//!   from it. A slot narrower than the ball, a hole of a smaller radius,
//!   the band of a pocket's floor nearer its walls than `r` are not
//!   reached. The tolerance is the meshes' accuracy (a concave face of the
//!   tool's own radius is reached), given by the caller, and what the ball
//!   leans into the plane of the facet it touches (the angle between the
//!   surface's normal there and the facet's).
//!
//! A face is accessible when all its samples are reached, not accessible
//! when none is, and partly accessible otherwise; the areas are the
//! mesh's, the reached area is each triangle's area times the share of its
//! samples reached. The functions take meshes, so they are tested without
//! a kernel (`accessibility_tests.rs`); the query is in
//! `model-api/src/accessibility.rs`, the analysis kept in the document in
//! `document/accessibility_analyses.rs`.

use mitcad_vec3::{Vec3, add, cross, dot, norm, scale, sub, unit};

use crate::exchange::TriangleMesh;
use crate::monitor::Cancelled;

/// A face is turned towards the approach when its unit normal is more
/// than this along it (about 0.06° from square): a face square to the
/// approach is not reached by a ray, which would run along it.
pub const FACING: f64 = 1e-3;
/// Rays shorter than this (mm) hit nothing: the triangle a ray starts on
/// and its neighbours in the same plane.
const MIN_HIT: f64 = 1e-6;
/// A large triangle gets a sample about this often (mm) along its longest
/// edge, at most [`MAX_SPLITS`] per edge (as Print Analysis' walls).
const SAMPLE_SPACING: f64 = 2.0;
const MAX_SPLITS: usize = 8;
/// Triangles in a leaf of the hierarchy.
const LEAF_SIZE: usize = 4;
/// Triangles whose normals are within 40° of each other belong to one
/// surface when the ball's centre is placed (as Print Analysis' walls).
const SMOOTH_COS: f64 = 0.766_044_443_118_978; // cos 40°

/// Where the tool comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Approach {
    /// From far away along this unit direction: the ray from a face goes
    /// along it.
    Direction(Vec3),
    /// From a plane (a point on it and its unit normal): the ray from a
    /// face goes square to the plane, towards it, and ends there. A sample
    /// on the plane is reached.
    Plane { origin: Vec3, normal: Vec3 },
}

/// What the samples of one triangle found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reach {
    pub samples: u32,
    pub reached: u32,
}

/// A face by its samples: accessible (every sample reached), partly, or
/// not accessible (none).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessClass {
    Accessible,
    Partial,
    Inaccessible,
}

impl AccessClass {
    /// The class in the answers' words.
    pub fn word(self) -> &'static str {
        match self {
            Self::Accessible => "accessible",
            Self::Partial => "partial",
            Self::Inaccessible => "inaccessible",
        }
    }
}

/// One face of a body as the samples of its triangles found it.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceReach {
    /// The face's index in the order `Kernel::faces` lists them.
    pub face: usize,
    /// The mesh's area of the face and the part reached (mm²).
    pub area: f64,
    pub reached_area: f64,
    pub samples: u32,
    pub reached: u32,
    /// The box around its triangles (design coordinates).
    pub min: Vec3,
    pub max: Vec3,
    /// Its triangles in the mesh.
    pub triangles: Vec<usize>,
}

impl FaceReach {
    pub fn class(&self) -> AccessClass {
        if self.reached >= self.samples {
            // A face without samples (no area) has nothing to reach.
            AccessClass::Accessible
        } else if self.reached == 0 {
            AccessClass::Inaccessible
        } else {
            AccessClass::Partial
        }
    }

    /// The share of its area reached, 0 to 1.
    pub fn reached_share(&self) -> f64 {
        if self.area > 0.0 {
            (self.reached_area / self.area).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }
}

fn corners(mesh: &TriangleMesh, triangle: usize) -> [Vec3; 3] {
    mesh.triangles[triangle].map(|i| mesh.vertices[i as usize])
}

/// Twice the triangle's area times its unit normal (outward when the
/// triangle is counter-clockwise seen from outside).
fn area_normal(p: &[Vec3; 3]) -> Vec3 {
    cross(sub(p[1], p[0]), sub(p[2], p[0]))
}

/// The triangle's area (mm²).
pub fn area(p: &[Vec3; 3]) -> f64 {
    norm(area_normal(p)) / 2.0
}

/// How many times each edge of the triangle is split for its samples.
fn subdivision(p: &[Vec3; 3]) -> usize {
    let longest = (0..3)
        .map(|i| norm(sub(p[(i + 1) % 3], p[i])))
        .fold(0.0, f64::max);
    if !longest.is_finite() {
        return 1;
    }
    ((longest / SAMPLE_SPACING).ceil() as usize).clamp(1, MAX_SPLITS)
}

/// The samples of a triangle: the centroids of the `k` × `k` pieces of its
/// subdivision, each with the barycentric weights of its corners there.
/// Every piece has the same area, so each sample stands for an equal part
/// of the triangle.
pub fn samples(p: &[Vec3; 3]) -> Vec<(Vec3, [f64; 3])> {
    let k = subdivision(p);
    let kf = k as f64;
    let mut out = Vec::with_capacity(k * k);
    let (e1, e2) = (sub(p[1], p[0]), sub(p[2], p[0]));
    let mut push = |u: f64, v: f64| {
        out.push((
            add(p[0], add(scale(e1, u), scale(e2, v))),
            [1.0 - u - v, u, v],
        ));
    };
    for i in 0..k {
        for j in 0..k - i {
            // The piece pointing up at grid point (i, j).
            push((i as f64 + 1.0 / 3.0) / kf, (j as f64 + 1.0 / 3.0) / kf);
            // The one pointing down beside it, where there is one.
            if i + j + 1 < k {
                push((i as f64 + 2.0 / 3.0) / kf, (j as f64 + 2.0 / 3.0) / kf);
            }
        }
    }
    out
}

/// The surface's unit normal at each triangle's corners: the area normals
/// (`areas`) of the triangles at the corner within [`SMOOTH_COS`] of the
/// triangle's own, summed (the triangle's own where there are none).
fn corner_normals(mesh: &TriangleMesh, areas: &[Vec3], normals: &[Option<Vec3>]) -> Vec<[Vec3; 3]> {
    let mut incident: Vec<Vec<usize>> = vec![Vec::new(); mesh.vertices.len()];
    for (t, corners) in mesh.triangles.iter().enumerate() {
        for v in corners {
            incident[*v as usize].push(t);
        }
    }
    mesh.triangles
        .iter()
        .enumerate()
        .map(|(t, corners)| {
            let Some(own) = normals[t] else {
                return [[0.0; 3]; 3];
            };
            (*corners).map(|v| {
                let mut sum = [0.0; 3];
                for &s in &incident[v as usize] {
                    if normals[s].is_some_and(|n| dot(n, own) >= SMOOTH_COS) {
                        sum = add(sum, areas[s]);
                    }
                }
                unit(sum).unwrap_or(own)
            })
        })
        .collect()
}

/// A bounding volume hierarchy of triangles: nodes in depth-first order, a
/// leaf holding a run of `order`.
struct Bvh {
    triangles: Vec<[Vec3; 3]>,
    nodes: Vec<Node>,
    order: Vec<usize>,
}

struct Node {
    min: Vec3,
    max: Vec3,
    /// A leaf: the first of its triangles in `order`; else the index of the
    /// second child (the first follows the node).
    index: usize,
    /// A leaf's number of triangles, 0 for inner nodes.
    count: usize,
}

impl Bvh {
    fn new(triangles: Vec<[Vec3; 3]>) -> Self {
        let count = triangles.len();
        let mut bvh = Self {
            triangles,
            nodes: Vec::new(),
            order: (0..count).collect(),
        };
        if count > 0 {
            bvh.build(0, count);
        }
        bvh
    }

    /// The box around all the triangles, None without any.
    fn bounds(&self) -> Option<(Vec3, Vec3)> {
        self.nodes.first().map(|n| (n.min, n.max))
    }

    /// Builds the node of `order[start..end]`; returns its index.
    fn build(&mut self, start: usize, end: usize) -> usize {
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        let mut cmin = [f64::INFINITY; 3];
        let mut cmax = [f64::NEG_INFINITY; 3];
        for &t in &self.order[start..end] {
            let p = &self.triangles[t];
            for corner in p {
                min = std::array::from_fn(|a| min[a].min(corner[a]));
                max = std::array::from_fn(|a| max[a].max(corner[a]));
            }
            let c: Vec3 = std::array::from_fn(|a| (p[0][a] + p[1][a] + p[2][a]) / 3.0);
            cmin = std::array::from_fn(|a| cmin[a].min(c[a]));
            cmax = std::array::from_fn(|a| cmax[a].max(c[a]));
        }
        let node = self.nodes.len();
        self.nodes.push(Node {
            min,
            max,
            index: start,
            count: end - start,
        });
        if end - start <= LEAF_SIZE {
            return node;
        }
        let axis = (0..3)
            .max_by(|&a, &b| (cmax[a] - cmin[a]).total_cmp(&(cmax[b] - cmin[b])))
            .unwrap_or(0);
        let middle = start + (end - start) / 2;
        let triangles = &self.triangles;
        let key = |t: &usize| {
            let p = &triangles[*t];
            p[0][axis] + p[1][axis] + p[2][axis]
        };
        self.order[start..end]
            .select_nth_unstable_by(middle - start, |a, b| key(a).total_cmp(&key(b)));
        self.nodes[node].count = 0;
        self.build(start, middle);
        let second = self.build(middle, end);
        self.nodes[node].index = second;
        node
    }

    /// Whether the ray from `origin` along `direction` (unit) meets a
    /// triangle but `skip` nearer than `limit` (and farther than
    /// [`MIN_HIT`]).
    fn ray_blocked(&self, origin: Vec3, direction: Vec3, limit: f64, skip: Option<usize>) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = vec![0usize];
        while let Some(index) = stack.pop() {
            let node = &self.nodes[index];
            if !segment_hits_box(node.min, node.max, 0.0, origin, direction, limit) {
                continue;
            }
            if node.count == 0 {
                stack.push(node.index);
                stack.push(index + 1);
                continue;
            }
            for &t in &self.order[node.index..node.index + node.count] {
                if Some(t) == skip {
                    continue;
                }
                if let Some(d) = ray_triangle(origin, direction, &self.triangles[t])
                    && d > MIN_HIT
                    && d < limit
                {
                    return true;
                }
            }
        }
        false
    }

    /// The point of the triangles nearest to `p`, nearer than `within`, and
    /// its distance (Manufacturing Check, mitcad#7292).
    fn nearest(&self, p: Vec3, within: f64) -> Option<(f64, Vec3)> {
        if self.nodes.is_empty() {
            return None;
        }
        let to_box = |node: &Node| -> f64 {
            (0..3)
                .map(|a| {
                    (node.min[a] - p[a])
                        .max(p[a] - node.max[a])
                        .max(0.0)
                        .powi(2)
                })
                .sum()
        };
        let mut best = within * within;
        let mut found = None;
        let mut stack = vec![(to_box(&self.nodes[0]), 0usize)];
        while let Some((least, index)) = stack.pop() {
            if least >= best {
                continue;
            }
            let node = &self.nodes[index];
            if node.count == 0 {
                let (first, second) = (index + 1, node.index);
                let (a, b) = (to_box(&self.nodes[first]), to_box(&self.nodes[second]));
                // The nearer one is looked at first.
                if a < b {
                    stack.push((b, second));
                    stack.push((a, first));
                } else {
                    stack.push((a, first));
                    stack.push((b, second));
                }
                continue;
            }
            for &t in &self.order[node.index..node.index + node.count] {
                let q = closest_on_triangle(p, &self.triangles[t]);
                let apart = sub(q, p);
                let squared = dot(apart, apart);
                if squared < best {
                    best = squared;
                    found = Some((squared.sqrt(), q));
                }
            }
        }
        found
    }

    /// Whether the ball of `radius` swept from `from` along `direction`
    /// (unit) for `length` comes nearer than `radius − tolerance` to a
    /// triangle but `skip`. `below`: a unit normal and a height along it;
    /// what lies no higher the caller knows to be out of the ball's way.
    #[allow(clippy::too_many_arguments)]
    fn ball_blocked(
        &self,
        from: Vec3,
        direction: Vec3,
        length: f64,
        radius: f64,
        tolerance: f64,
        skip: Option<usize>,
        below: Option<(Vec3, f64)>,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let to = add(from, scale(direction, length));
        let reach = radius - tolerance;
        let is_below = |node: &Node| {
            below.is_some_and(|(normal, height)| {
                let highest: f64 = (0..3)
                    .map(|a| (normal[a] * node.min[a]).max(normal[a] * node.max[a]))
                    .sum();
                highest <= height
            })
        };
        let along = |node: &Node| dot(add(node.min, node.max), direction);
        let mut stack = vec![0usize];
        while let Some(index) = stack.pop() {
            let node = &self.nodes[index];
            if is_below(node)
                || !segment_hits_box(node.min, node.max, radius, from, direction, length)
            {
                continue;
            }
            if node.count == 0 {
                // The nearer one first: what blocks the ball is mostly near.
                let (first, second) = (index + 1, node.index);
                if along(&self.nodes[first]) <= along(&self.nodes[second]) {
                    stack.push(second);
                    stack.push(first);
                } else {
                    stack.push(first);
                    stack.push(second);
                }
                continue;
            }
            for &t in &self.order[node.index..node.index + node.count] {
                if Some(t) == skip {
                    continue;
                }
                if segment_triangle_distance(from, to, &self.triangles[t]) < reach {
                    return true;
                }
            }
        }
        false
    }
}

/// The triangles the tool must not meet: the bodies of the design in its
/// way, in the design's coordinates. The analysed body's own triangles are
/// given to [`reach`] apart.
pub struct Obstacles {
    bvh: Bvh,
}

impl Obstacles {
    /// The obstacles of these meshes (design coordinates).
    pub fn new(meshes: &[TriangleMesh]) -> Self {
        let triangles = meshes
            .iter()
            .flat_map(|mesh| (0..mesh.triangles.len()).map(move |t| corners(mesh, t)))
            .collect();
        Self {
            bvh: Bvh::new(triangles),
        }
    }

    /// How many triangles are in the way.
    pub fn triangles(&self) -> usize {
        self.bvh.triangles.len()
    }

    /// The place on the triangles nearest to `p` and how far it is; none
    /// nearer than `within` (mm).
    pub fn nearest(&self, p: Vec3, within: f64) -> Option<(f64, Vec3)> {
        self.bvh.nearest(p, within)
    }
}

/// Whether the segment from `origin` along `direction` (unit) for
/// `length` comes within `margin` of the box (`margin` added to each side:
/// a little more than the ball's reach at the box' corners, never less).
fn segment_hits_box(
    min: Vec3,
    max: Vec3,
    margin: f64,
    origin: Vec3,
    direction: Vec3,
    length: f64,
) -> bool {
    let mut near = 0.0_f64;
    let mut far = length;
    let slabs = min.iter().zip(&max).zip(origin).zip(direction);
    for (((low, high), origin), direction) in slabs {
        let low = low - margin;
        let high = high + margin;
        if direction.abs() < 1e-15 {
            if origin < low - 1e-9 || origin > high + 1e-9 {
                return false;
            }
            continue;
        }
        let inverse = 1.0 / direction;
        let t1 = (low - origin) * inverse;
        let t2 = (high - origin) * inverse;
        let (lo, hi) = if t1 <= t2 { (t1, t2) } else { (t2, t1) };
        near = near.max(lo);
        far = far.min(hi);
        if near > far + 1e-9 {
            return false;
        }
    }
    true
}

/// The distance along `direction` to the triangle, edges included (the
/// classic ray and triangle test by barycentric coordinates), in units of
/// `direction`'s length.
fn ray_triangle(origin: Vec3, direction: Vec3, p: &[Vec3; 3]) -> Option<f64> {
    const EPS: f64 = 1e-12;
    const EDGE: f64 = 1e-9;
    let e1 = sub(p[1], p[0]);
    let e2 = sub(p[2], p[0]);
    let h = cross(direction, e2);
    let det = dot(e1, h);
    if det.abs() < EPS {
        return None;
    }
    let f = 1.0 / det;
    let s = sub(origin, p[0]);
    let u = f * dot(s, h);
    if !(-EDGE..=1.0 + EDGE).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = f * dot(direction, q);
    if v < -EDGE || u + v > 1.0 + EDGE {
        return None;
    }
    Some(f * dot(e2, q))
}

/// The point of the triangle `a b c` nearest to `p` (Ericson, Real-Time
/// Collision Detection, 5.1.5).
pub fn closest_on_triangle(p: Vec3, [a, b, c]: &[Vec3; 3]) -> Vec3 {
    let ab = sub(*b, *a);
    let ac = sub(*c, *a);
    let ap = sub(p, *a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return *a;
    }
    let bp = sub(p, *b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return *b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return add(*a, scale(ab, v));
    }
    let cp = sub(p, *c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return *c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return add(*a, scale(ac, w));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return add(*b, scale(sub(*c, *b), w));
    }
    let sum = va + vb + vc;
    if sum.abs() < 1e-300 {
        return *a; // a degenerate triangle
    }
    let v = vb / sum;
    let w = vc / sum;
    add(*a, add(scale(ab, v), scale(ac, w)))
}

/// The distance between the segments `p1 q1` and `p2 q2` (Ericson, 5.1.9).
fn segment_distance(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> f64 {
    const EPS: f64 = 1e-18;
    let d1 = sub(q1, p1);
    let d2 = sub(q2, p2);
    let r = sub(p1, p2);
    let a = dot(d1, d1);
    let e = dot(d2, d2);
    let f = dot(d2, r);
    let (s, t) = if a <= EPS && e <= EPS {
        (0.0, 0.0)
    } else if a <= EPS {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = dot(d1, r);
        if e <= EPS {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = dot(d1, d2);
            let denom = a * e - b * b;
            let mut s = if denom > EPS {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    norm(sub(add(p1, scale(d1, s)), add(p2, scale(d2, t))))
}

/// The distance between the segment `p q` and the triangle: 0 where the
/// segment crosses it, else the least of its ends' distances to the
/// triangle and its distances to the triangle's edges.
pub fn segment_triangle_distance(p: Vec3, q: Vec3, tri: &[Vec3; 3]) -> f64 {
    if let Some(t) = ray_triangle(p, sub(q, p), tri)
        && (0.0..=1.0).contains(&t)
    {
        return 0.0;
    }
    let mut best =
        norm(sub(p, closest_on_triangle(p, tri))).min(norm(sub(q, closest_on_triangle(q, tri))));
    for i in 0..3 {
        best = best.min(segment_distance(p, q, tri[i], tri[(i + 1) % 3]));
    }
    best
}

/// One analysed body: its triangles (design coordinates) in a hierarchy of
/// their own, so that a sample's own triangle is left out, with their unit
/// normals and the surface's normals at their corners.
struct Body {
    bvh: Bvh,
    normals: Vec<Option<Vec3>>,
    smooth: Vec<[Vec3; 3]>,
}

/// Whether the sample at `at` (barycentric weights `w`) of triangle `t` is
/// reached.
#[allow(clippy::too_many_arguments)]
fn reached(
    body: &Body,
    obstacles: &Obstacles,
    t: usize,
    at: Vec3,
    w: [f64; 3],
    approach: Approach,
    radius: f64,
    tolerance: f64,
    extent: f64,
    no_width: bool,
) -> bool {
    let Some(own) = body.normals[t] else {
        return false;
    };
    // The direction to the tool and how far it goes (infinite: as far as
    // the obstacles reach).
    let (direction, length) = match approach {
        Approach::Direction(d) => (d, f64::INFINITY),
        Approach::Plane { origin, normal } => {
            let height = dot(sub(origin, at), normal);
            if height.abs() <= MIN_HIT {
                return true; // on the plane
            }
            (
                if height > 0.0 {
                    normal
                } else {
                    scale(normal, -1.0)
                },
                height.abs(),
            )
        }
    };
    let facing = dot(own, direction);
    // A ray: the face must turn towards the tool.
    let ray_reaches = || {
        facing > FACING
            && !body.bvh.ray_blocked(at, direction, length, Some(t))
            && !obstacles.bvh.ray_blocked(at, direction, length, None)
    };
    if radius <= tolerance {
        return ray_reaches();
    }
    if no_width && ray_reaches() {
        return true;
    }
    // A ball: the face may be square to the approach, not turned away.
    if facing < -FACING {
        return false;
    }
    let corners = &body.smooth[t];
    let blended = add(
        add(scale(corners[0], w[0]), scale(corners[1], w[1])),
        scale(corners[2], w[2]),
    );
    let outward = unit(blended)
        .filter(|s| dot(*s, own) >= SMOOTH_COS)
        .unwrap_or(own);
    let centre = add(at, scale(outward, radius));
    let given = tolerance;
    // A ball placed along the surface's normal leans into the plane of the
    // facet it touches by r (1 − cos) of the angle between that normal and
    // the facet's: the facet's other triangles are no obstacle by that.
    let tolerance = tolerance + radius * (1.0 - dot(outward, own).min(1.0));
    let travel = match approach {
        // Far enough to leave every triangle behind.
        Approach::Direction(_) => extent,
        // To the plane from the centre (the direction is square to it);
        // none when the centre is past it.
        Approach::Plane { origin, .. } => dot(sub(origin, centre), direction).max(0.0),
    };
    // The ball stays over the facet's plane by its radius less what it leans
    // in, but for how far the way sinks: nothing at the plane or under it,
    // nor over it by less than the tolerance left then, is cut by more than
    // the tolerance. (Half of that, for the rounding.) A ball along a large
    // flat face so meets none of the face's own triangles.
    let clear = given + (facing * travel).min(0.0);
    let below = (clear > 0.0).then(|| (own, dot(own, at) + clear / 2.0));
    !body
        .bvh
        .ball_blocked(centre, direction, travel, radius, tolerance, Some(t), below)
        && !obstacles
            .bvh
            .ball_blocked(centre, direction, travel, radius, tolerance, None, below)
}

/// The samples of each triangle of `mesh` (the analysed body, in design
/// coordinates, counter-clockwise seen from outside) and how many of them
/// are reached from `approach` with the obstacles in the way; a ball of
/// `radius` (mm) where it is greater than `tolerance` (mm: what it may cut
/// into a triangle, the meshes' accuracy), else a ray. Stops with
/// [`Cancelled`] once `cancelled` says so; the triangles run on all cores.
pub fn reach(
    mesh: &TriangleMesh,
    obstacles: &Obstacles,
    approach: Approach,
    radius: f64,
    tolerance: f64,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<Reach>, Cancelled> {
    reach_by(
        mesh, obstacles, approach, radius, tolerance, false, cancelled,
    )
}

/// What a straight tool of no width reaches of `mesh` along `direction`,
/// nothing else in the way (the Manufacturing Check, mitcad#7292): a sample
/// that turns towards the tool by a ray, so that a floor is reached up to
/// its walls; one along the tool, which a ray would run along, by a ball of
/// `radius` far smaller than the part, as [`reach`] has it.
pub fn reach_of_no_width(
    mesh: &TriangleMesh,
    direction: Vec3,
    radius: f64,
    tolerance: f64,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<Reach>, Cancelled> {
    let alone = Obstacles::new(&[]);
    let approach = Approach::Direction(direction);
    reach_by(mesh, &alone, approach, radius, tolerance, true, cancelled)
}

fn reach_by(
    mesh: &TriangleMesh,
    obstacles: &Obstacles,
    approach: Approach,
    radius: f64,
    tolerance: f64,
    no_width: bool,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<Reach>, Cancelled> {
    let count = mesh.triangles.len();
    let triangles: Vec<[Vec3; 3]> = (0..count).map(|t| corners(mesh, t)).collect();
    let areas: Vec<Vec3> = triangles.iter().map(area_normal).collect();
    let normals: Vec<Option<Vec3>> = areas.iter().map(|n| unit(*n)).collect();
    let smooth = corner_normals(mesh, &areas, &normals);
    let body = Body {
        bvh: Bvh::new(triangles.clone()),
        normals,
        smooth,
    };
    // How far a ball moves along a direction: past every triangle.
    let extent = {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for (min, max) in [body.bvh.bounds(), obstacles.bvh.bounds()]
            .into_iter()
            .flatten()
        {
            low = std::array::from_fn(|a| low[a].min(min[a]));
            high = std::array::from_fn(|a| high[a].max(max[a]));
        }
        let diagonal = norm(sub(high, low));
        if diagonal.is_finite() {
            diagonal + 2.0 * radius + 1.0
        } else {
            2.0 * radius + 1.0
        }
    };
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(count / 256 + 1)
        .max(1);
    let chunk = count.div_ceil(threads).max(1);
    let mut found = vec![Reach::default(); count];
    let stopped = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        for (part, slots) in found.chunks_mut(chunk).enumerate() {
            let (body, triangles, stopped) = (&body, &triangles, &stopped);
            scope.spawn(move || {
                let first = part * chunk;
                for (i, slot) in slots.iter_mut().enumerate() {
                    // Asked before each triangle: one with many samples
                    // takes long, the question next to nothing.
                    if stopped.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    if cancelled() {
                        stopped.store(true, std::sync::atomic::Ordering::Relaxed);
                        return;
                    }
                    let t = first + i;
                    let p = &triangles[t];
                    if area(p) <= 0.0 {
                        continue; // nothing to reach
                    }
                    let points = samples(p);
                    let mut reach = Reach {
                        samples: points.len() as u32,
                        reached: 0,
                    };
                    for (at, w) in points {
                        if reached(
                            body, obstacles, t, at, w, approach, radius, tolerance, extent,
                            no_width,
                        ) {
                            reach.reached += 1;
                        }
                    }
                    *slot = reach;
                }
            });
        }
    });
    if stopped.into_inner() {
        return Err(Cancelled);
    }
    Ok(found)
}

/// The faces of `mesh` (each triangle's face index in `faces`) with what
/// the samples found (`reach`, one per triangle), in the faces' order;
/// faces without triangles are left out.
pub fn faces(mesh: &TriangleMesh, faces: &[u32], reach: &[Reach]) -> Vec<FaceReach> {
    let mut out: Vec<FaceReach> = Vec::new();
    let mut index: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
    for (t, &face) in faces.iter().enumerate().take(mesh.triangles.len()) {
        let face = face as usize;
        let p = corners(mesh, t);
        let a = area(&p);
        let found = reach.get(t).copied().unwrap_or_default();
        let slot = *index.entry(face).or_insert_with(|| {
            out.push(FaceReach {
                face,
                area: 0.0,
                reached_area: 0.0,
                samples: 0,
                reached: 0,
                min: [f64::INFINITY; 3],
                max: [f64::NEG_INFINITY; 3],
                triangles: Vec::new(),
            });
            out.len() - 1
        });
        let entry = &mut out[slot];
        entry.area += a;
        if found.samples > 0 {
            entry.reached_area += a * f64::from(found.reached) / f64::from(found.samples);
        }
        entry.samples += found.samples;
        entry.reached += found.reached;
        for corner in &p {
            entry.min = std::array::from_fn(|i| entry.min[i].min(corner[i]));
            entry.max = std::array::from_fn(|i| entry.max[i].max(corner[i]));
        }
        entry.triangles.push(t);
    }
    out.sort_by_key(|f| f.face);
    out
}
