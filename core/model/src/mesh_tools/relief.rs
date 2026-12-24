// SPDX-License-Identifier: MIT
//! Relief on a mesh's faces (mitcad#6169, Print Appearance): the triangles
//! of planes and cylinders made fine enough for a height and each point
//! moved outwards by it. The mesh it starts from stays as it is.
//!
//! - **The grid.** A textured face's triangles are cut anew over a square
//!   grid with a step of at most the detail, laid along the face's longest
//!   side (round and along the axis on a cylinder, a whole number of steps
//!   round it). So a 100 × 100 mm face at 0.4 mm has 250 × 250 squares,
//!   125,000 triangles. The face's outline stays: its edges are divided
//!   into pieces of at most the detail, and the grid's points inside it are
//!   put into the triangles the kernel made, each edge between two
//!   triangles turned to the better diagonal (Lawson's flips to a
//!   constrained Delaunay triangulation).
//! - **Edges.** A point on a face without relief stays exactly where it
//!   is; that face's triangles are divided only where a point was put on an
//!   edge they share. A point on the edge of two faces with relief moves so
//!   that it stands each face's height above each of them, so convex
//!   corners stay sharp.
//! - **Inside corners.** Towards an edge where two faces meet in an inside
//!   corner the height goes down to nothing, staying on its own side of the
//!   corner's middle, so that the relief of one face does not run into the
//!   other.

use std::collections::{BTreeMap, HashMap, HashSet};

use mitcad_vec3::{add, cross, dot, norm, scale, sub, unit};

use super::{Point, TriangleMesh, edge_key, repair};

/// At most this many triangles a body gets with relief.
pub const MOST_TRIANGLES: usize = 8_000_000;

/// No neighbour: the edge is on the face's outline.
const NONE: u32 = u32::MAX;

/// A grid point nearer to the outline than this share of the step is left
/// out: the outline's own points stand there.
const CLEAR: f64 = 0.45;

/// Faces meeting at less than this angle (radians, 10°) continue each
/// other: the normals are taken together and the height is not lowered.
const SMOOTH: f64 = 10.0 * std::f64::consts::PI / 180.0;

/// The share of an inside corner's half the relief takes.
const CORNER: f64 = 0.5;

/// The surface of a face that can have relief.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReliefSurface {
    /// A plane, by its outward unit normal; `along` a direction in it the
    /// grid follows.
    Plane { normal: Point, along: Point },
    /// A cylinder, by a point of its axis and the axis' unit direction;
    /// `hollow` when the body is outside it (a bore).
    Cylinder {
        origin: Point,
        axis: Point,
        radius: f64,
        hollow: bool,
    },
}

impl ReliefSurface {
    /// The outward normal at a point.
    pub fn normal(&self, p: Point) -> Point {
        match *self {
            Self::Plane { normal, .. } => normal,
            Self::Cylinder {
                origin,
                axis,
                hollow,
                ..
            } => {
                let d = sub(p, origin);
                let out = unit(sub(d, scale(axis, dot(d, axis)))).unwrap_or([0.0; 3]);
                if hollow { scale(out, -1.0) } else { out }
            }
        }
    }
}

/// A face with relief: its surface and the height over a point of it (mm,
/// not negative).
pub struct ReliefFace<'a> {
    pub surface: ReliefSurface,
    pub height: Box<dyn Fn(Point) -> f64 + 'a>,
}

/// Why the relief is not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReliefError {
    /// It would make more than this many triangles.
    TooMany(usize),
    /// The caller's `stop` said so.
    Stopped,
}

/// Two unit vectors that span a cylinder's cross-section, the same for
/// every face of one axis direction.
pub(crate) fn round_axes(axis: Point) -> (Point, Point) {
    let k = (1..3).fold(0, |k, i| {
        if axis[i].abs() < axis[k].abs() - 1e-9 {
            i
        } else {
            k
        }
    });
    let mut e = [0.0; 3];
    e[k] = 1.0;
    let x = unit(sub(e, scale(axis, dot(e, axis)))).unwrap_or([1.0, 0.0, 0.0]);
    (x, cross(axis, x))
}

/// A face's flat coordinates: distances on the plane, or round the
/// cylinder and along it.
struct Chart {
    surface: ReliefSurface,
    origin: Point,
    x: Point,
    y: Point,
    /// Round a cylinder: the length of one turn; 0 on a plane.
    turn: f64,
    radius: f64,
    /// −1 where the turn runs the other way, so that triangles seen from
    /// outside stay counter-clockwise (a bore).
    way: f64,
}

impl Chart {
    fn new(surface: ReliefSurface, first: Point) -> Self {
        match surface {
            ReliefSurface::Plane { normal, along } => {
                let flat = sub(along, scale(normal, dot(along, normal)));
                let x = unit(flat).unwrap_or_else(|| super::perpendicular(normal));
                Self {
                    surface,
                    origin: first,
                    x,
                    y: cross(normal, x),
                    turn: 0.0,
                    radius: 0.0,
                    way: 1.0,
                }
            }
            ReliefSurface::Cylinder {
                origin,
                axis,
                radius,
                hollow,
            } => {
                let (x, y) = round_axes(axis);
                Self {
                    surface,
                    origin,
                    x,
                    y,
                    turn: std::f64::consts::TAU * radius,
                    radius,
                    way: if hollow { -1.0 } else { 1.0 },
                }
            }
        }
    }

    fn flat(&self, p: Point) -> [f64; 2] {
        let d = sub(p, self.origin);
        match self.surface {
            ReliefSurface::Plane { .. } => [dot(d, self.x), dot(d, self.y)],
            ReliefSurface::Cylinder { axis, .. } => {
                let angle = dot(d, self.y).atan2(dot(d, self.x));
                [self.way * angle * self.radius, dot(d, axis)]
            }
        }
    }

    fn point(&self, at: [f64; 2]) -> Point {
        match self.surface {
            ReliefSurface::Plane { .. } => {
                add(self.origin, add(scale(self.x, at[0]), scale(self.y, at[1])))
            }
            ReliefSurface::Cylinder { axis, .. } => {
                let (sin, cos) = (self.way * at[0] / self.radius).sin_cos();
                add(
                    add(self.origin, scale(axis, at[1])),
                    add(
                        scale(self.x, self.radius * cos),
                        scale(self.y, self.radius * sin),
                    ),
                )
            }
        }
    }

    /// From `a` to `b`, the short way round.
    fn step(&self, a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
        let mut u = b[0] - a[0];
        if self.turn > 0.0 {
            u -= self.turn * (u / self.turn).round();
        }
        [u, b[1] - a[1]]
    }
}

fn cross2(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot2(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn sub2(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

/// A triangle of a face while it is cut: its corners (of the face's own
/// numbering), the triangle over each edge (edge `i` from corner `i` to the
/// next) and the grid points still to be put into it.
struct Cell {
    v: [u32; 3],
    over: [u32; 3],
    waiting: Vec<u32>,
}

/// A face's triangulation in its flat coordinates.
struct Net<'a> {
    chart: &'a Chart,
    at: Vec<[f64; 2]>,
    cells: Vec<Cell>,
    /// Edges still to be looked at: a triangle and the edge's number.
    stack: Vec<(u32, u32)>,
}

impl Net<'_> {
    /// The corners of a triangle relative to its first.
    fn corners(&self, v: [u32; 3]) -> [[f64; 2]; 3] {
        let a = self.at[v[0] as usize];
        [
            [0.0, 0.0],
            self.chart.step(a, self.at[v[1] as usize]),
            self.chart.step(a, self.at[v[2] as usize]),
        ]
    }

    /// How far inside each edge of the triangle the point is (negative:
    /// outside).
    fn inside(&self, v: [u32; 3], p: u32) -> [f64; 3] {
        let c = self.corners(v);
        let q = self.chart.step(self.at[v[0] as usize], self.at[p as usize]);
        std::array::from_fn(|i| {
            let e = sub2(c[(i + 1) % 3], c[i]);
            let length = dot2(e, e).sqrt();
            if length > 0.0 {
                cross2(e, sub2(q, c[i])) / length
            } else {
                f64::NEG_INFINITY
            }
        })
    }

    /// The triangle `t` now has `new` over its edge that had `old`.
    fn rewire(&mut self, t: u32, old: u32, new: u32) {
        if t != NONE {
            for over in &mut self.cells[t as usize].over {
                if *over == old {
                    *over = new;
                    return;
                }
            }
        }
    }

    /// Gives the waiting points to those of the triangles they lie in.
    fn share_out(&mut self, points: Vec<u32>, cells: &[u32]) {
        for p in points {
            let mut best = (f64::NEG_INFINITY, cells[0]);
            for &t in cells {
                let inside = self.inside(self.cells[t as usize].v, p);
                let least = inside[0].min(inside[1]).min(inside[2]);
                if least > best.0 {
                    best = (least, t);
                }
            }
            self.cells[best.1 as usize].waiting.push(p);
        }
    }

    /// Puts the point `m` on the edge `e` of `t`, an edge of the outline:
    /// the triangle becomes two, `t` keeping the edge's first half.
    /// Returns the other, whose edge 0 is the second half.
    fn split_outline(&mut self, t: u32, e: usize, m: u32) -> u32 {
        let cell = &self.cells[t as usize];
        let [a, b, c]: [u32; 3] = std::array::from_fn(|i| cell.v[(e + i) % 3]);
        let [_, bc, ca]: [u32; 3] = std::array::from_fn(|i| cell.over[(e + i) % 3]);
        let other = self.cells.len() as u32;
        self.cells.push(Cell {
            v: [m, b, c],
            over: [NONE, bc, t],
            waiting: Vec::new(),
        });
        let cell = &mut self.cells[t as usize];
        cell.v = [a, m, c];
        cell.over = [NONE, other, ca];
        self.rewire(bc, t, other);
        self.stack.push((t, 2));
        self.stack.push((other, 1));
        other
    }

    /// Puts a point into the triangle `t`, on one of its inner edges when
    /// it lies there; a point on the outline is left out.
    fn put(&mut self, t: u32, p: u32, near: f64) {
        let v = self.cells[t as usize].v;
        let over = self.cells[t as usize].over;
        let inside = self.inside(v, p);
        let e = (0..3).fold(0, |k, i| if inside[i] < inside[k] { i } else { k });
        let waiting = std::mem::take(&mut self.cells[t as usize].waiting);
        let n = self.cells.len() as u32;
        if inside[e] > near {
            let [a, b, c] = v;
            self.cells[t as usize].v = [a, b, p];
            self.cells[t as usize].over = [over[0], n, n + 1];
            self.cells.push(Cell {
                v: [b, c, p],
                over: [over[1], n + 1, t],
                waiting: Vec::new(),
            });
            self.cells.push(Cell {
                v: [c, a, p],
                over: [over[2], t, n],
                waiting: Vec::new(),
            });
            self.rewire(over[1], t, n);
            self.rewire(over[2], t, n + 1);
            self.stack.extend([(t, 0), (n, 0), (n + 1, 0)]);
            self.share_out(waiting, &[t, n, n + 1]);
            return;
        }
        let o = over[e];
        let Some(f) = (o != NONE)
            .then(|| self.cells[o as usize].over.iter().position(|x| *x == t))
            .flatten()
        else {
            // On the outline: the point is left out, the others stay.
            self.cells[t as usize].waiting = waiting;
            return;
        };
        // On an inner edge a b: both of its triangles become two.
        let [a, b, c]: [u32; 3] = std::array::from_fn(|i| v[(e + i) % 3]);
        let [_, bc, ca]: [u32; 3] = std::array::from_fn(|i| over[(e + i) % 3]);
        let d = self.cells[o as usize].v[(f + 2) % 3];
        let ad = self.cells[o as usize].over[(f + 1) % 3];
        let db = self.cells[o as usize].over[(f + 2) % 3];
        let mut points = waiting;
        points.append(&mut self.cells[o as usize].waiting);
        self.cells[t as usize].v = [a, p, c];
        self.cells[t as usize].over = [o, n, ca];
        self.cells[o as usize].v = [p, a, d];
        self.cells[o as usize].over = [t, ad, n + 1];
        self.cells.push(Cell {
            v: [p, b, c],
            over: [n + 1, bc, t],
            waiting: Vec::new(),
        });
        self.cells.push(Cell {
            v: [b, p, d],
            over: [n, o, db],
            waiting: Vec::new(),
        });
        self.rewire(bc, t, n);
        self.rewire(db, o, n + 1);
        self.stack.extend([(t, 2), (o, 1), (n, 1), (n + 1, 2)]);
        self.share_out(points, &[t, o, n, n + 1]);
    }

    /// Turns the edges waiting on the stack, and those the turns touch, to
    /// the better diagonal of their two triangles. The triangles changed
    /// are pushed to `changed`.
    fn settle(&mut self, changed: &mut Vec<u32>) {
        // Exact Delaunay flips end; rounding must not make them run on.
        let mut left = 64 + 16 * self.stack.len() + 4 * self.cells.len();
        while let Some((t, e)) = self.stack.pop() {
            if left == 0 {
                self.stack.clear();
                return;
            }
            left -= 1;
            let e = e as usize;
            let o = self.cells[t as usize].over[e];
            if o == NONE || o == t {
                continue;
            }
            let Some(f) = self.cells[o as usize].over.iter().position(|x| *x == t) else {
                continue;
            };
            let v = self.cells[t as usize].v;
            let [a, b, c]: [u32; 3] = std::array::from_fn(|i| v[(e + i) % 3]);
            let d = self.cells[o as usize].v[(f + 2) % 3];
            if c == d {
                continue;
            }
            let from = self.at[a as usize];
            let pb = self.chart.step(from, self.at[b as usize]);
            let pc = self.chart.step(from, self.at[c as usize]);
            let pd = self.chart.step(from, self.at[d as usize]);
            // The new edge must be the short way round too.
            let long = (pc[0] - pd[0]).abs();
            if self.chart.turn > 0.0 && long > 0.45 * self.chart.turn {
                continue;
            }
            // Delaunay: the angles across the edge together at most 180°.
            let (ca, cb) = (sub2([0.0; 2], pc), sub2(pb, pc));
            let (da, db) = (sub2([0.0; 2], pd), sub2(pb, pd));
            let size = (dot2(ca, ca) * dot2(cb, cb) * dot2(da, da) * dot2(db, db)).sqrt();
            let turned = cross2(ca, cb) * dot2(db, da) + dot2(ca, cb) * cross2(db, da);
            if size.is_nan() || size <= 0.0 || turned >= -1e-9 * size {
                continue;
            }
            // Both new triangles must have an area: a d c and d b c.
            let one = cross2(pd, pc);
            let two = cross2(sub2(pb, pd), sub2(pc, pd));
            let least = 1e-9 * (dot2(pc, pc) + dot2(pd, pd));
            if one <= least || two <= least {
                continue;
            }
            let over = self.cells[t as usize].over;
            let [_, bc, ca]: [u32; 3] = std::array::from_fn(|i| over[(e + i) % 3]);
            let ad = self.cells[o as usize].over[(f + 1) % 3];
            let db = self.cells[o as usize].over[(f + 2) % 3];
            let mut points = std::mem::take(&mut self.cells[t as usize].waiting);
            points.append(&mut self.cells[o as usize].waiting);
            self.cells[t as usize].v = [a, d, c];
            self.cells[t as usize].over = [ad, o, ca];
            self.cells[o as usize].v = [d, b, c];
            self.cells[o as usize].over = [db, bc, t];
            self.rewire(ad, o, t);
            self.rewire(bc, t, o);
            if !points.is_empty() {
                self.share_out(points, &[t, o]);
            }
            changed.extend([t, o]);
            self.stack.extend([(t, 0), (t, 2), (o, 0), (o, 1)]);
        }
    }
}

/// The distance from `p` to the segment `a` `b`.
fn segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let e = sub(b, a);
    let length = dot(e, e);
    let t = if length > 0.0 {
        (dot(sub(p, a), e) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    norm(sub(p, add(a, scale(e, t))))
}

/// The inside corners of a face: pieces of its outline, each with the
/// height per distance the relief keeps under, found by place.
struct Corners {
    cell: f64,
    pieces: Vec<(Point, Point, f64)>,
    near: HashMap<[i64; 3], Vec<u32>>,
}

impl Corners {
    /// `highest`: the greatest height the face can have.
    fn new(pieces: Vec<(Point, Point, f64)>, highest: f64, detail: f64) -> Self {
        let mut out = Self {
            cell: detail,
            pieces,
            near: HashMap::new(),
        };
        for (_, _, slope) in &out.pieces {
            out.cell = out.cell.max(highest / slope);
        }
        for (i, (a, b, slope)) in out.pieces.iter().enumerate() {
            let reach = highest / slope;
            let low = out.key(std::array::from_fn(|k| a[k].min(b[k]) - reach));
            let high = out.key(std::array::from_fn(|k| a[k].max(b[k]) + reach));
            for x in low[0]..=high[0] {
                for y in low[1]..=high[1] {
                    for z in low[2]..=high[2] {
                        out.near.entry([x, y, z]).or_default().push(i as u32);
                    }
                }
            }
        }
        out
    }

    fn key(&self, p: Point) -> [i64; 3] {
        p.map(|c| (c / self.cell).floor() as i64)
    }

    /// The greatest height at a point of the face.
    fn limit(&self, p: Point) -> f64 {
        self.near
            .get(&self.key(p))
            .into_iter()
            .flatten()
            .map(|&i| {
                let (a, b, slope) = self.pieces[i as usize];
                slope * segment_distance(p, a, b)
            })
            .fold(f64::INFINITY, f64::min)
    }
}

/// Where a point moves that stands `height` above each of the faces with
/// these normals.
fn moved(faces: &[(Point, f64)]) -> Point {
    // Faces that continue each other are one.
    let mut groups: Vec<(Point, f64, f64)> = Vec::new();
    for &(n, h) in faces {
        match groups
            .iter_mut()
            .find(|(sum, _, _)| unit(*sum).is_some_and(|s| dot(s, n) > SMOOTH.cos()))
        {
            Some((sum, height, count)) => {
                *sum = add(*sum, n);
                *height += h;
                *count += 1.0;
            }
            None => groups.push((n, h, 1.0)),
        }
    }
    let groups: Vec<(Point, f64)> = groups
        .into_iter()
        .filter_map(|(sum, height, count)| Some((unit(sum)?, height / count)))
        .collect();
    let highest = groups.iter().map(|g| g.1).fold(0.0, f64::max);
    if highest <= 0.0 {
        return [0.0; 3];
    }
    if let [(n, h)] = groups[..] {
        return scale(n, h);
    }
    // The shortest move with those heights: the least squares' equations.
    let mut a = [[0.0; 3]; 3];
    let mut b = [0.0; 3];
    for (n, h) in &groups {
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += n[i] * n[j];
            }
            b[i] += n[i] * h;
        }
    }
    for (i, row) in a.iter_mut().enumerate() {
        row[i] += 1e-9;
    }
    let columns: [Point; 3] = std::array::from_fn(|j| [a[0][j], a[1][j], a[2][j]]);
    let det = dot(columns[0], cross(columns[1], columns[2]));
    if det.abs() < 1e-30 {
        return scale(groups[0].0, groups[0].1);
    }
    let d = [
        dot(b, cross(columns[1], columns[2])) / det,
        dot(columns[0], cross(b, columns[2])) / det,
        dot(columns[0], cross(columns[1], b)) / det,
    ];
    // A very sharp edge does not grow into a spike.
    let length = norm(d);
    if length > 2.0 * highest {
        scale(d, 2.0 * highest / length)
    } else {
        d
    }
}

/// About how many triangles a face of this area (mm²) gets.
pub fn triangles_for(area: f64, detail: f64) -> f64 {
    2.0 * area / (detail * detail)
}

/// The mesh with relief on the faces `faces` gives (by the numbers of
/// `of`, each triangle's face): the mesh and each of its triangles' faces.
/// `detail` is the grid's step (mm), `highest` the greatest height a face's
/// function gives. Triangles counter-clockwise from outside, as they were.
pub fn relief(
    mesh: &TriangleMesh,
    of: &[u32],
    faces: &BTreeMap<u32, ReliefFace<'_>>,
    detail: f64,
    highest: f64,
    stop: &dyn Fn() -> bool,
) -> Result<(TriangleMesh, Vec<u32>), ReliefError> {
    if faces.is_empty() || detail.is_nan() || detail <= 0.0 {
        return Ok((mesh.clone(), of.to_vec()));
    }
    // The corners shared, and no triangle without an area by that.
    let tolerance = (1e-9 * super::size(&mesh.vertices)).max(1e-9);
    let (mut points, map) = repair::weld(&mesh.vertices, tolerance);
    let mut triangles: Vec<[u32; 3]> = Vec::with_capacity(mesh.triangles.len());
    let mut face_of: Vec<u32> = Vec::with_capacity(mesh.triangles.len());
    for (t, f) in mesh.triangles.iter().zip(of) {
        let t = t.map(|v| map[v as usize]);
        if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
            triangles.push(t);
            face_of.push(*f);
        }
    }
    let mut area = 0.0;
    for (t, f) in triangles.iter().zip(&face_of) {
        if faces.contains_key(f) {
            area += super::area(&t.map(|v| points[v as usize]));
        }
    }
    if triangles_for(area, detail) > MOST_TRIANGLES as f64 {
        return Err(ReliefError::TooMany(MOST_TRIANGLES));
    }
    let edges = super::edge_triangles(&triangles);
    // An inner edge: of two triangles of one textured face, each running
    // it the other way.
    let runs = |t: usize, a: u32, b: u32| {
        (0..3).any(|i| triangles[t][i] == a && triangles[t][(i + 1) % 3] == b)
    };
    let inner = |a: u32, b: u32| -> bool {
        match edges.get(&edge_key(a, b)).map(Vec::as_slice) {
            Some(&[s, t]) => face_of[s] == face_of[t] && runs(s, a, b) != runs(t, a, b),
            _ => false,
        }
    };
    // The outlines' edges divided, once for all their triangles, in the
    // order of the triangles.
    let mut divided: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for (t, f) in triangles.iter().zip(&face_of) {
        if !faces.contains_key(f) {
            continue;
        }
        for i in 0..3 {
            let key = edge_key(t[i], t[(i + 1) % 3]);
            if inner(key.0, key.1) || divided.contains_key(&key) {
                continue;
            }
            let (p, q) = (points[key.0 as usize], points[key.1 as usize]);
            let pieces = (norm(sub(q, p)) / detail - 1e-6).ceil().max(1.0) as u32;
            let mut between = Vec::with_capacity(pieces as usize - 1);
            for k in 1..pieces {
                let s = f64::from(k) / f64::from(pieces);
                between.push(points.len() as u32);
                points.push(std::array::from_fn(|c| p[c] + (q[c] - p[c]) * s));
            }
            if points.len() > MOST_TRIANGLES {
                return Err(ReliefError::TooMany(MOST_TRIANGLES));
            }
            divided.insert(key, between);
        }
    }
    let on_edge = |a: u32, b: u32| -> Vec<u32> {
        let mut between = divided.get(&edge_key(a, b)).cloned().unwrap_or_default();
        if a > b {
            between.reverse();
        }
        between
    };
    let normal_of = |points: &[Point], t: usize, p: Point| -> Point {
        match faces.get(&face_of[t]) {
            Some(face) => face.surface.normal(p),
            None => super::unit_normal(&triangles[t].map(|v| points[v as usize])),
        }
    };

    // The faces without relief, their triangles divided where an edge got
    // points; each edge's points joined to the corner across it.
    let mut out: Vec<[u32; 3]> = Vec::with_capacity(triangles.len());
    let mut out_faces: Vec<u32> = Vec::with_capacity(triangles.len());
    let mut still: HashSet<u32> = HashSet::new();
    for (t, f) in triangles.iter().zip(&face_of) {
        if faces.contains_key(f) {
            continue;
        }
        let before = out.len();
        out.push(*t);
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            let between = on_edge(a, b);
            still.extend([a, b]);
            still.extend(&between);
            if between.is_empty() {
                continue;
            }
            // The piece that has the whole edge a b now.
            let Some(k) = (before..out.len())
                .find(|&k| (0..3).any(|j| out[k][j] == a && out[k][(j + 1) % 3] == b))
            else {
                continue;
            };
            let j = (0..3).find(|&j| out[k][j] == a).unwrap_or(0);
            let c = out[k][(j + 2) % 3];
            let mut from = a;
            for (n, &m) in between.iter().chain(std::iter::once(&b)).enumerate() {
                if n == 0 {
                    out[k] = [from, m, c];
                } else {
                    out.push([from, m, c]);
                }
                from = m;
            }
        }
        out_faces.resize(out.len(), *f);
    }
    // An edge that is not on exactly two triangles stays too.
    for ((a, b), on) in &edges {
        if on.len() != 2 {
            still.extend([*a, *b]);
            still.extend(on_edge(*a, *b));
        }
    }

    // Each textured face cut over its grid; where its points stand and what
    // moves them.
    let mut heights: HashMap<u32, Vec<(Point, f64)>> = HashMap::new();
    let mut of_face: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (t, f) in face_of.iter().enumerate() {
        if faces.contains_key(f) {
            of_face.entry(*f).or_default().push(t);
        }
    }
    for (f, own) in &of_face {
        if stop() {
            return Err(ReliefError::Stopped);
        }
        let face = &faces[f];
        // Its inside corners.
        let mut corners = Vec::new();
        for &t in own {
            for i in 0..3 {
                let (a, b) = (triangles[t][i], triangles[t][(i + 1) % 3]);
                if inner(a, b) {
                    continue;
                }
                let Some(other) = edges
                    .get(&edge_key(a, b))
                    .filter(|on| on.len() == 2)
                    .and_then(|on| on.iter().copied().find(|o| *o != t))
                else {
                    continue;
                };
                let (p, q) = (points[a as usize], points[b as usize]);
                let middle = scale(add(p, q), 0.5);
                let n = normal_of(&points, t, middle);
                let m = normal_of(&points, other, middle);
                // Into the other face from the edge, which it runs from q
                // to p.
                let Some(into) = unit(cross(m, sub(p, q))) else {
                    continue;
                };
                let angle = dot(into, n).atan2(dot(n, m));
                if angle < SMOOTH {
                    continue;
                }
                // The open angle between the faces, and the share of it
                // this face's relief may take.
                let open = std::f64::consts::PI - angle;
                let slope = if faces.contains_key(&face_of[other]) {
                    CORNER * (open / 2.0).tan()
                } else if open < std::f64::consts::FRAC_PI_2 - 1e-6 {
                    CORNER * open.tan()
                } else {
                    continue;
                };
                let slope = slope.max(0.02);
                let mut from = p;
                for m in on_edge(a, b) {
                    corners.push((from, points[m as usize], slope));
                    from = points[m as usize];
                }
                corners.push((from, q, slope));
            }
        }
        let corners = Corners::new(corners, highest, detail);
        let grid = points.len() as u32;
        let made = cut_face(
            face.surface,
            own,
            &triangles,
            &mut points,
            &inner,
            &on_edge,
            detail,
        );
        let height = |p: Point| (face.height)(p).clamp(0.0, highest).min(corners.limit(p));
        // The grid's points are this face's alone.
        for p in &mut points[grid as usize..] {
            let h = height(*p);
            if h > 0.0 {
                *p = add(*p, scale(face.surface.normal(*p), h));
            }
        }
        // Those of its outline may be another face's too.
        let mut seen: HashSet<u32> = HashSet::new();
        for &v in made.iter().flatten() {
            if v < grid && !still.contains(&v) && seen.insert(v) {
                let p = points[v as usize];
                heights
                    .entry(v)
                    .or_default()
                    .push((face.surface.normal(p), height(p)));
            }
        }
        out.extend(made);
        out_faces.resize(out.len(), *f);
        if out.len() > MOST_TRIANGLES {
            return Err(ReliefError::TooMany(MOST_TRIANGLES));
        }
    }
    for (v, faces) in &heights {
        let p = &mut points[*v as usize];
        *p = add(*p, moved(faces));
    }
    // Without the points no triangle has.
    let made = TriangleMesh {
        vertices: points,
        triangles: out,
    };
    Ok((super::submesh(&made, |_| true), out_faces))
}

/// One face's triangles cut over its grid; the grid's points are added to
/// `points`.
fn cut_face(
    surface: ReliefSurface,
    own: &[usize],
    triangles: &[[u32; 3]],
    points: &mut Vec<Point>,
    inner: &dyn Fn(u32, u32) -> bool,
    on_edge: &dyn Fn(u32, u32) -> Vec<u32>,
    detail: f64,
) -> Vec<[u32; 3]> {
    let Some(&first) = own.first() else {
        return Vec::new();
    };
    let chart = Chart::new(surface, points[triangles[first][0] as usize]);
    // The face's own numbering of its points.
    let mut names: Vec<u32> = Vec::new();
    let mut local: HashMap<u32, u32> = HashMap::new();
    let mut net = Net {
        chart: &chart,
        at: Vec::new(),
        cells: Vec::with_capacity(own.len()),
        stack: Vec::new(),
    };
    let mut over: HashMap<(u32, u32), u32> = HashMap::new();
    for (k, &t) in own.iter().enumerate() {
        let v = triangles[t].map(|v| {
            *local.entry(v).or_insert_with(|| {
                names.push(v);
                net.at.push(chart.flat(points[v as usize]));
                names.len() as u32 - 1
            })
        });
        for i in 0..3 {
            if inner(triangles[t][i], triangles[t][(i + 1) % 3]) {
                over.insert((v[i], v[(i + 1) % 3]), k as u32);
            }
        }
        net.cells.push(Cell {
            v,
            over: [NONE; 3],
            waiting: Vec::new(),
        });
    }
    for cell in &mut net.cells {
        for i in 0..3 {
            if let Some(&o) = over.get(&(cell.v[(i + 1) % 3], cell.v[i])) {
                cell.over[i] = o;
            }
        }
    }
    drop(over);
    // The outline's points; between the ends in the flat coordinates, so
    // that they lie on the edge there too.
    let mut outline: Vec<([f64; 2], [f64; 2])> = Vec::new();
    for k in 0..own.len() {
        let v = net.cells[k].v;
        let edges: Vec<(u32, u32)> = (0..3)
            .filter(|&i| net.cells[k].over[i] == NONE)
            .map(|i| (v[i], v[(i + 1) % 3]))
            .collect();
        // The triangles this one was cut into.
        let mut parts = vec![k as u32];
        for (a, b) in edges {
            let between = on_edge(names[a as usize], names[b as usize]);
            let from = net.at[a as usize];
            let e = chart.step(from, net.at[b as usize]);
            let count = between.len() as f64 + 1.0;
            let mut last = from;
            let Some(mut t) = parts.iter().copied().find(|&t| {
                let v = net.cells[t as usize].v;
                (0..3).any(|i| v[i] == a && v[(i + 1) % 3] == b)
            }) else {
                continue;
            };
            for (n, m) in between.into_iter().enumerate() {
                let s = (n as f64 + 1.0) / count;
                let at = [from[0] + e[0] * s, from[1] + e[1] * s];
                outline.push((last, at));
                last = at;
                let index = names.len() as u32;
                names.push(m);
                net.at.push(at);
                let Some(edge) = (0..3).find(|&i| net.cells[t as usize].v[(i + 1) % 3] == b) else {
                    break;
                };
                t = net.split_outline(t, edge, index);
                parts.push(t);
            }
            outline.push((last, [from[0] + e[0], from[1] + e[1]]));
        }
    }
    let mut changed = Vec::new();
    for (t, cell) in net.cells.iter().enumerate() {
        for i in 0..3 {
            if cell.over[i] != NONE {
                net.stack.push((t as u32, i as u32));
            }
        }
    }
    net.settle(&mut changed);

    // The grid.
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    let mut chord = 0.0f64;
    for cell in &net.cells {
        let from = net.at[cell.v[0] as usize];
        for c in net.corners(cell.v) {
            for i in 0..2 {
                low[i] = low[i].min(from[i] + c[i]);
                high[i] = high[i].max(from[i] + c[i]);
            }
        }
    }
    for (a, b) in &outline {
        chord = chord.max((b[0] - a[0]).abs());
    }
    let round = chart.turn > 0.0;
    let steps = |length: f64, step: f64| (length / step - 1e-6).ceil().max(1.0);
    let (across, count) = if round {
        // Never coarser round the cylinder than its own outline.
        let step = if chord > 0.0 {
            detail.min(chord)
        } else {
            detail
        };
        let count = steps(chart.turn, step).max(8.0);
        low[0] = 0.0;
        (chart.turn / count, count as i64)
    } else {
        let length = high[0] - low[0];
        (length / steps(length, detail), 0)
    };
    let length = high[1] - low[1];
    let along = length / steps(length, detail);
    if !(across > 0.0 && along > 0.0) {
        return cells_out(&net, &names);
    }
    let node = |i: i64, j: i64| [low[0] + i as f64 * across, low[1] + j as f64 * along];
    let turned = |i: i64| if count > 0 { i.rem_euclid(count) } else { i };
    // The nodes a box covers.
    let covered = |a: f64, b: f64, axis: usize| {
        let step = [across, along][axis];
        (
            ((a - low[axis]) / step - 1e-9).ceil() as i64,
            ((b - low[axis]) / step + 1e-9).floor() as i64,
        )
    };
    // Those at the outline are left out.
    let clear = CLEAR * across.min(along);
    let mut taken: HashSet<(i64, i64)> = HashSet::new();
    for (a, b) in &outline {
        let is = covered(a[0].min(b[0]) - clear, a[0].max(b[0]) + clear, 0);
        let js = covered(a[1].min(b[1]) - clear, a[1].max(b[1]) + clear, 1);
        for i in is.0..=is.1 {
            for j in js.0..=js.1 {
                let p = node(i, j);
                let flat = |q: [f64; 2]| [q[0], q[1], 0.0];
                if segment_distance(flat(p), flat(*a), flat(*b)) < clear {
                    taken.insert((turned(i), j));
                }
            }
        }
    }
    let mut work: Vec<u32> = Vec::new();
    for t in 0..net.cells.len() {
        let v = net.cells[t].v;
        let from = net.at[v[0] as usize];
        let c = net.corners(v);
        let bound = |axis: usize| {
            let values = c.map(|p| from[axis] + p[axis]);
            covered(
                values[0].min(values[1]).min(values[2]),
                values[0].max(values[1]).max(values[2]),
                axis,
            )
        };
        let (is, js) = (bound(0), bound(1));
        for j in js.0..=js.1 {
            // The row's part inside the triangle.
            let y = node(0, j)[1] - from[1];
            let (mut left, mut right) = (f64::NEG_INFINITY, f64::INFINITY);
            for k in 0..3 {
                let (a, b) = (c[k], c[(k + 1) % 3]);
                let e = sub2(b, a);
                if e[1].abs() < 1e-12 {
                    continue;
                }
                let x = a[0] + e[0] * (y - a[1]) / e[1];
                // Inside is left of each edge.
                if e[1] > 0.0 {
                    right = right.min(x);
                } else {
                    left = left.max(x);
                }
            }
            if left > right + 1e-9 {
                continue;
            }
            let row = covered(from[0] + left - 1e-9, from[0] + right + 1e-9, 0);
            for i in row.0.max(is.0)..=row.1.min(is.1) {
                if taken.insert((turned(i), j)) {
                    let at = node(turned(i), j);
                    let index = names.len() as u32;
                    names.push(points.len() as u32);
                    points.push(chart.point(at));
                    net.at.push(at);
                    net.cells[t].waiting.push(index);
                }
            }
        }
        if !net.cells[t].waiting.is_empty() {
            work.push(t as u32);
        }
    }
    drop(taken);
    let near = 1e-7 * across.min(along);
    while let Some(t) = work.pop() {
        let waiting = &mut net.cells[t as usize].waiting;
        if waiting.is_empty() {
            continue;
        }
        // The middle one: the triangles stay even while they are filled.
        let p = waiting.swap_remove(waiting.len() / 2);
        let before = net.cells.len() as u32;
        let neighbours = net.cells[t as usize].over;
        net.put(t, p, near);
        changed.clear();
        net.settle(&mut changed);
        work.push(t);
        work.extend(neighbours.into_iter().filter(|n| *n != NONE));
        work.extend(before..net.cells.len() as u32);
        work.append(&mut changed);
    }
    cells_out(&net, &names)
}

/// The net's triangles by the mesh's points.
fn cells_out(net: &Net<'_>, names: &[u32]) -> Vec<[u32; 3]> {
    net.cells
        .iter()
        .map(|cell| cell.v.map(|v| names[v as usize]))
        .collect()
}

#[cfg(test)]
#[path = "relief_tests.rs"]
mod relief_tests;
