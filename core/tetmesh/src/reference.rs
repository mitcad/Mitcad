// SPDX-License-Identifier: MIT
//! The nearest point of a face or of the edge between two faces on a
//! triangulation of the body ([`crate::surface::SurfaceMesh::reference`],
//! finer than the one the mesh started from), through a grid of its
//! triangles' and segments' boxes.

use std::collections::HashMap;

use mitcad_vec3::{self as v3, Vec3};

use crate::surface::Triangulation;

/// The closest point on triangle `abc` (Ericson, "Real-Time Collision
/// Detection", section 5.1.5).
pub fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let (ab, ac, ap) = (v3::sub(b, a), v3::sub(c, a), v3::sub(p, a));
    let (d1, d2) = (v3::dot(ab, ap), v3::dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = v3::sub(p, b);
    let (d3, d4) = (v3::dot(ab, bp), v3::dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return v3::add_scaled(a, ab, d1 / (d1 - d3));
    }
    let cp = v3::sub(p, c);
    let (d5, d6) = (v3::dot(ab, cp), v3::dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return v3::add_scaled(a, ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return v3::add_scaled(b, v3::sub(c, b), w);
    }
    let den = 1.0 / (va + vb + vc);
    let q = v3::add(a, v3::add(v3::scale(ab, vb * den), v3::scale(ac, vc * den)));
    if q.iter().all(|x| x.is_finite()) {
        q
    } else {
        a
    }
}

/// The closest point on segment `ab`.
pub fn closest_on_segment(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let ab = v3::sub(b, a);
    let l2 = v3::dot(ab, ab);
    if l2 <= 0.0 {
        return a;
    }
    let t = (v3::dot(v3::sub(p, a), ab) / l2).clamp(0.0, 1.0);
    v3::add_scaled(a, ab, t)
}

/// A piece of the reference: a triangle of a face or a segment of an edge.
#[derive(Clone, Copy, Debug)]
enum Piece {
    Triangle([Vec3; 3]),
    Segment([Vec3; 2]),
}

impl Piece {
    fn closest(&self, p: Vec3) -> Vec3 {
        match *self {
            Self::Triangle([a, b, c]) => closest_on_triangle(p, a, b, c),
            Self::Segment([a, b]) => closest_on_segment(p, a, b),
        }
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        let points: &[Vec3] = match self {
            Self::Triangle(t) => t,
            Self::Segment(s) => s,
        };
        let mut lo = points[0];
        let mut hi = points[0];
        for p in points {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }
}

/// The most cells a piece is listed in; a larger one is looked at on every
/// query.
const MAX_CELLS: i64 = 512;

/// Pieces in a uniform grid of cells.
#[derive(Clone, Debug, Default)]
struct Grid {
    pieces: Vec<Piece>,
    cell: f64,
    cells: HashMap<[i64; 3], Vec<u32>>,
    /// Pieces spanning more than [`MAX_CELLS`] cells.
    large: Vec<u32>,
}

impl Grid {
    fn new(pieces: Vec<Piece>, cell: f64) -> Self {
        let mut grid = Self {
            pieces,
            cell,
            cells: HashMap::new(),
            large: Vec::new(),
        };
        for (i, piece) in grid.pieces.iter().enumerate() {
            let (lo, hi) = piece.bounds();
            let (a, b) = (grid.key(lo), grid.key(hi));
            let spanned: i64 = (0..3).map(|k| b[k] - a[k] + 1).product();
            if spanned > MAX_CELLS {
                grid.large.push(i as u32);
                continue;
            }
            for x in a[0]..=b[0] {
                for y in a[1]..=b[1] {
                    for z in a[2]..=b[2] {
                        grid.cells.entry([x, y, z]).or_default().push(i as u32);
                    }
                }
            }
        }
        grid
    }

    fn key(&self, p: Vec3) -> [i64; 3] {
        p.map(|c| (c / self.cell).floor() as i64)
    }

    /// The nearest point of the pieces to `p` within `reach` cells; the
    /// whole set when none is that near.
    fn nearest(&self, p: Vec3, reach: i64) -> Option<Vec3> {
        fn consider(best: &mut Option<(f64, Vec3)>, piece: &Piece, p: Vec3) {
            let q = piece.closest(p);
            let d = v3::distance(p, q);
            if best.is_none_or(|(bd, _)| d < bd) {
                *best = Some((d, q));
            }
        }
        let centre = self.key(p);
        let mut best: Option<(f64, Vec3)> = None;
        for &i in &self.large {
            consider(&mut best, &self.pieces[i as usize], p);
        }
        for ring in 0..=reach {
            for x in centre[0] - ring..=centre[0] + ring {
                for y in centre[1] - ring..=centre[1] + ring {
                    for z in centre[2] - ring..=centre[2] + ring {
                        let on_shell = [x - centre[0], y - centre[1], z - centre[2]]
                            .iter()
                            .any(|d| d.abs() == ring);
                        if !on_shell {
                            continue;
                        }
                        for &i in self.cells.get(&[x, y, z]).into_iter().flatten() {
                            consider(&mut best, &self.pieces[i as usize], p);
                        }
                    }
                }
            }
            // A piece in no cell looked at yet is at least this far.
            if best.is_some_and(|(d, _)| d <= ring as f64 * self.cell) {
                return best.map(|(_, q)| q);
            }
        }
        // Nothing near enough to be sure: every piece.
        for piece in &self.pieces {
            consider(&mut best, piece, p);
        }
        best.map(|(_, q)| q)
    }
}

/// The reference triangulation by face and by pair of faces.
#[derive(Clone, Debug, Default)]
pub struct Reference {
    faces: HashMap<u32, Grid>,
    edges: HashMap<(u32, u32), Grid>,
}

impl Reference {
    /// The triangles of the faces `wanted` takes and the segments between
    /// one of them and another face, of `triangulation`.
    pub fn new(triangulation: &Triangulation, wanted: impl Fn(u32) -> bool) -> Self {
        let t = triangulation;
        let kept: Vec<usize> = (0..t.triangles.len())
            .filter(|&i| wanted(t.faces[i]))
            .collect();
        // A cell about twice an average triangle's size.
        let mut area = 0.0;
        for &i in &kept {
            let [a, b, c] = t.corners(i);
            area += v3::norm(v3::cross(v3::sub(b, a), v3::sub(c, a))) / 2.0;
        }
        let count = kept.len().max(1);
        let cell = (2.0 * (2.0 * area / count as f64).sqrt())
            .max(t.diagonal() * 1e-4)
            .max(1e-9);
        let mut by_face: HashMap<u32, Vec<Piece>> = HashMap::new();
        let mut sides: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
        for i in 0..t.triangles.len() {
            if wanted(t.faces[i]) {
                by_face
                    .entry(t.faces[i])
                    .or_default()
                    .push(Piece::Triangle(t.corners(i)));
            }
            let tri = t.triangles[i];
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                sides
                    .entry((a.min(b), a.max(b)))
                    .or_default()
                    .push(t.faces[i]);
            }
        }
        let mut by_pair: HashMap<(u32, u32), Vec<Piece>> = HashMap::new();
        for ((a, b), faces) in sides {
            if let [f, g] = faces[..]
                && f != g
                && (wanted(f) || wanted(g))
            {
                by_pair
                    .entry((f.min(g), f.max(g)))
                    .or_default()
                    .push(Piece::Segment([t.points[a as usize], t.points[b as usize]]));
            }
        }
        Self {
            faces: by_face
                .into_iter()
                .map(|(f, pieces)| (f, Grid::new(pieces, cell)))
                .collect(),
            edges: by_pair
                .into_iter()
                .map(|(pair, pieces)| (pair, Grid::new(pieces, cell)))
                .collect(),
        }
    }

    /// The nearest point of face `face` to `p`.
    pub fn on_face(&self, face: u32, p: Vec3) -> Option<Vec3> {
        self.faces.get(&face)?.nearest(p, 2)
    }

    /// The nearest point of the edges between faces `a` and `b` to `p`.
    pub fn on_edge(&self, a: u32, b: u32, p: Vec3) -> Option<Vec3> {
        self.edges.get(&(a.min(b), a.max(b)))?.nearest(p, 2)
    }
}
