// SPDX-License-Identifier: MIT
//! The stock as cut compared with the part (simulation S6, docs/cam.md
//! "Compare the stock with the part"): for each node of the stock's height
//! map that holds material, the **shortest distance** from the top of the
//! stock there to the part's surface, so that stock left on a wall or on a
//! slope reads its true thickness (the vertical reading of [`remaining`]
//! makes a wall's stock as thick as the wall is high, and a slope's too
//! thick by one over the cosine of its slope).
//!
//! - **The part** ([`PartDistance`]): its triangles in square bins over X
//!   and Y, each bin with the lowest and highest Z of its triangles, and
//!   the part's **column** over each node of the grid: its top, its
//!   bottom, and whether it is **judged**. A column is not judged when the
//!   part has an undercut there (a face looking down above the part's
//!   lowest point: under an overhang, a hole inside the part, a recess in
//!   its underside): the stock under it cannot be seen from above, so it
//!   is neither said to be left nor to be clean.
//! - **The reading** of a node ([`PartDistance::reading`]): no material
//!   when the stock is cut to its bottom beside the part; else the
//!   distance from the stock's top to the part, below zero when the top
//!   is inside the part (a gouge). A gouge's depth is the deepest of the
//!   stock's top and the middle of the part cut away above it, so that a
//!   column cut down to the part's bottom reads as deep as it is.
//!   Distances beyond the reach asked are the reach.
//! - **The classes** ([`Class`]): left (more than the leftover stock
//!   expected plus the tolerance), within (the leftover within the
//!   tolerance), over (more removed than the leftover expected, not into
//!   the part), gouge (into the part beyond the tolerance), not judged.
//! - **Accuracy**: the part is its mesh (within the mesh's deviation) and
//!   the stock is its nodes: about half a grid step on walls.
//! - [`Comparison`] keeps every node's reading and measures again only the
//!   nodes whose stock changed; [`Following`] follows a stock from place to
//!   place, looking at the tiles that changed alone.
//! - **Cancel** ([`crate::stop`]) is asked for between the pieces of the work.
//!   What is given then is not whole: whoever has it asked throws it away
//!   when it was pressed.

use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};

use super::tiles::{ChangeRuns, Tiles};
use super::{Grid, HeightMap, Thickness};
use crate::collision::TriMesh;
use crate::playback::workers;
use crate::toolpath::P3;

/// Heights this close are one (mm): the stock is written to the micrometre.
const HAIR: f64 = 1e-6;

/// Crossings of a column this close in Z are one surface (mm).
const SAME_SURFACE: f64 = 1e-5;

/// The reach a comparison measures to when the caller has no reason for
/// another (mm): stock farther from the part reads as this.
pub const REACH: f64 = 10.0;

/// The tolerance the player compares with unless told otherwise (mm).
pub const TOLERANCE: f64 = 0.05;

/// What the part is over one place of the work plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    /// The part's highest and lowest surface there; none when the part is
    /// not over the place.
    pub top: f64,
    pub low: f64,
    pub over: bool,
    /// No undercut there (the module's documentation).
    pub judged: bool,
}

impl Column {
    const NONE: Column = Column {
        top: f64::NEG_INFINITY,
        low: f64::INFINITY,
        over: false,
        judged: true,
    };
}

/// The part, ready to be measured against (the module's documentation).
#[derive(Clone, Debug)]
pub struct PartDistance {
    triangles: Vec<[P3; 3]>,
    /// +1 when the triangles face out by their winding, -1 when in.
    facing: f64,
    /// The part's lowest point.
    bottom: f64,
    origin: [f64; 2],
    size: f64,
    nx: usize,
    ny: usize,
    /// The triangles of bin `b`: `items[start[b]..start[b + 1]]`.
    start: Vec<u32>,
    items: Vec<u32>,
    zlo: Vec<f64>,
    zhi: Vec<f64>,
    /// The grid it was made for and the part's column over each node.
    pub grid: Grid,
    pub columns: Vec<Column>,
}

impl PartDistance {
    /// The part's mesh, measured against the nodes of `grid`.
    pub fn new(mesh: &TriMesh, grid: Grid) -> PartDistance {
        let triangles: Vec<[P3; 3]> = mesh
            .triangles
            .iter()
            .filter(|t| t.iter().all(|&i| (i as usize) < mesh.vertices.len()))
            .map(|t| t.map(|i| mesh.vertices[i as usize]))
            .filter(|t| t.iter().flatten().all(|v| v.is_finite()))
            // A triangle without area: its edges are its neighbours'.
            .filter(|[a, b, c]| {
                let n = cross(sub(*b, *a), sub(*c, *a));
                dot(n, n) > 1e-24
            })
            .collect();
        // The signed volume tells the winding (a closed body's).
        let volume: f64 = triangles
            .iter()
            .map(|[a, b, c]| dot(*a, cross(*b, *c)))
            .sum();
        let facing = if volume < 0.0 { -1.0 } else { 1.0 };
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for t in &triangles {
            for v in t {
                for k in 0..2 {
                    lo[k] = lo[k].min(v[k]);
                    hi[k] = hi[k].max(v[k]);
                }
            }
        }
        let (origin, size, nx, ny) = if triangles.is_empty() {
            ([0.0, 0.0], 1.0, 0, 0)
        } else {
            let (w, h) = ((hi[0] - lo[0]).max(1e-6), (hi[1] - lo[1]).max(1e-6));
            // About eight triangles' worth of area per bin, no finer than
            // the stock's nodes need.
            let size = (w * h * 8.0 / triangles.len() as f64)
                .sqrt()
                .max(grid.step[0].min(grid.step[1]))
                .max(0.05);
            let nx = ((w / size).ceil() as usize).clamp(1, 4096);
            let ny = ((h / size).ceil() as usize).clamp(1, 4096);
            let size = (w / nx as f64).max(h / ny as f64);
            (lo, size, nx, ny)
        };
        let bottom = triangles
            .iter()
            .flatten()
            .map(|v| v[2])
            .fold(f64::INFINITY, f64::min);
        let mut part = PartDistance {
            triangles,
            facing,
            bottom,
            origin,
            size,
            nx,
            ny,
            start: vec![0; nx * ny + 1],
            items: Vec::new(),
            zlo: vec![f64::INFINITY; nx * ny],
            zhi: vec![f64::NEG_INFINITY; nx * ny],
            grid,
            columns: Vec::new(),
        };
        part.fill_bins();
        part.columns = on_threads(grid.nodes(), 4096, &|nodes| {
            let mut zs = Vec::new();
            nodes
                .map(|k| part.column_with(grid.x(k % grid.nx), grid.y(k / grid.nx), &mut zs))
                .collect()
        });
        part
    }

    /// The bins a triangle's box over X and Y touches.
    fn bins_of(&self, t: &[P3; 3]) -> (usize, usize, usize, usize) {
        let cell = |v: f64, o: f64, n: usize| -> usize {
            (((v - o) / self.size).floor().max(0.0) as usize).min(n - 1)
        };
        let lo = |k: usize| t[0][k].min(t[1][k]).min(t[2][k]);
        let hi = |k: usize| t[0][k].max(t[1][k]).max(t[2][k]);
        (
            cell(lo(0), self.origin[0], self.nx),
            cell(hi(0), self.origin[0], self.nx),
            cell(lo(1), self.origin[1], self.ny),
            cell(hi(1), self.origin[1], self.ny),
        )
    }

    fn fill_bins(&mut self) {
        if self.nx == 0 {
            return;
        }
        let mut count = vec![0u32; self.nx * self.ny];
        for t in &self.triangles {
            let (i0, i1, j0, j1) = self.bins_of(t);
            let (zl, zh) = (
                t[0][2].min(t[1][2]).min(t[2][2]),
                t[0][2].max(t[1][2]).max(t[2][2]),
            );
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let b = j * self.nx + i;
                    count[b] += 1;
                    self.zlo[b] = self.zlo[b].min(zl);
                    self.zhi[b] = self.zhi[b].max(zh);
                }
            }
        }
        for (b, &n) in count.iter().enumerate() {
            self.start[b + 1] = self.start[b] + n;
        }
        let mut next: Vec<u32> = self.start[..count.len()].to_vec();
        self.items = vec![0; self.start[count.len()] as usize];
        for (n, t) in self.triangles.iter().enumerate() {
            let (i0, i1, j0, j1) = self.bins_of(t);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let b = j * self.nx + i;
                    self.items[next[b] as usize] = n as u32;
                    next[b] += 1;
                }
            }
        }
    }

    fn bin(&self, b: usize) -> &[u32] {
        &self.items[self.start[b] as usize..self.start[b + 1] as usize]
    }

    /// The part's column over a place of the work plane.
    pub fn column_at(&self, x: f64, y: f64) -> Column {
        self.column_with(x, y, &mut Vec::new())
    }

    fn column_with(&self, x: f64, y: f64, zs: &mut Vec<(f64, bool)>) -> Column {
        if self.nx == 0 {
            return Column::NONE;
        }
        let (fx, fy) = (
            (x - self.origin[0]) / self.size,
            (y - self.origin[1]) / self.size,
        );
        let slack = 1e-9;
        if !(fx >= -slack
            && fy >= -slack
            && fx <= self.nx as f64 + slack
            && fy <= self.ny as f64 + slack)
        {
            return Column::NONE;
        }
        // A place on a bin's edge may lie on a triangle of the bin beside.
        let near = |f: f64, n: usize| -> (usize, usize) {
            let c = (f.floor().max(0.0) as usize).min(n - 1);
            let lo = if f - (c as f64) < 1e-6 && c > 0 {
                c - 1
            } else {
                c
            };
            let hi = if (c as f64 + 1.0) - f < 1e-6 && c + 1 < n {
                c + 1
            } else {
                c
            };
            (lo, hi)
        };
        let (i0, i1) = near(fx, self.nx);
        let (j0, j1) = near(fy, self.ny);
        zs.clear();
        let eps = 1e-9;
        for j in j0..=j1 {
            for i in i0..=i1 {
                for &n in self.bin(j * self.nx + i) {
                    let [a, b, c] = self.triangles[n as usize];
                    let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
                    let normal = cross(sub(b, a), sub(c, a));
                    let len = dot(normal, normal).sqrt();
                    if len <= 0.0 || det.abs() <= 1e-9 * len {
                        // Standing up: seen edge on from above.
                        continue;
                    }
                    let wb = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / det;
                    let wc = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / det;
                    let wa = 1.0 - wb - wc;
                    if wa < -eps || wb < -eps || wc < -eps {
                        continue;
                    }
                    let z = wa * a[2] + wb * b[2] + wc * c[2];
                    zs.push((z, det * self.facing > 0.0));
                }
            }
        }
        if zs.is_empty() {
            return Column::NONE;
        }
        let top = zs.iter().map(|z| z.0).fold(f64::NEG_INFINITY, f64::max);
        let low = zs.iter().map(|z| z.0).fold(f64::INFINITY, f64::min);
        // An undercut: a face looking down above the part's bottom, with
        // no face looking up at the same height (two bodies touching).
        let judged = !zs.iter().any(|&(z, up)| {
            !up && z > self.bottom + SAME_SURFACE
                && !zs.iter().any(|&(w, u)| u && (w - z).abs() <= SAME_SURFACE)
        });
        Column {
            top,
            low,
            over: top > low + SAME_SURFACE,
            judged,
        }
    }

    /// The shortest distance from a point to the part's surface, up to
    /// `reach` (mm).
    pub fn nearest(&self, p: P3, reach: f64) -> f64 {
        if self.nx == 0 || !reach.is_finite() {
            return reach.max(0.0);
        }
        let reach = reach.max(0.0);
        let mut best2 = reach * reach;
        let cell = |v: f64, o: f64, n: usize| -> usize {
            (((v - o) / self.size).floor().max(0.0) as usize).min(n - 1)
        };
        let (ci, cj) = (
            cell(p[0], self.origin[0], self.nx) as isize,
            cell(p[1], self.origin[1], self.ny) as isize,
        );
        let rings = self.nx.max(self.ny) as isize;
        for k in 0..=rings {
            // Every bin of ring k is at least k - 1 bins from the point
            // (the point on or beyond its own bin).
            let gap = (k - 1).max(0) as f64 * self.size;
            if gap * gap >= best2 {
                break;
            }
            for j in (cj - k)..=(cj + k) {
                if j < 0 || j >= self.ny as isize {
                    continue;
                }
                let edge_row = j == cj - k || j == cj + k;
                let mut i = ci - k;
                while i <= ci + k {
                    if i >= 0 && i < self.nx as isize {
                        let b = j as usize * self.nx + i as usize;
                        if self.start[b] < self.start[b + 1] && self.bin_gap2(b, p) < best2 {
                            for &n in self.bin(b) {
                                let d2 = triangle_distance2(p, &self.triangles[n as usize]);
                                if d2 < best2 {
                                    best2 = d2;
                                }
                            }
                        }
                    }
                    // Inside rows only the ring's two ends.
                    i += if edge_row || k == 0 { 1 } else { 2 * k };
                }
            }
        }
        best2.sqrt()
    }

    /// The squared distance from a point to a bin's box.
    fn bin_gap2(&self, b: usize, p: P3) -> f64 {
        let (i, j) = (b % self.nx, b / self.nx);
        let x0 = self.origin[0] + i as f64 * self.size;
        let y0 = self.origin[1] + j as f64 * self.size;
        let gap = |v: f64, lo: f64, hi: f64| (lo - v).max(v - hi).max(0.0);
        let dx = gap(p[0], x0, x0 + self.size);
        let dy = gap(p[1], y0, y0 + self.size);
        let dz = gap(p[2], self.zlo[b], self.zhi[b]);
        dx * dx + dy * dy + dz * dz
    }

    /// The reading of the stock's top at `z` over a place whose column is
    /// `column` (the module's documentation): `None` when there is no
    /// material, else the distance (below zero into the part).
    pub fn reading(
        &self,
        x: f64,
        y: f64,
        z: f64,
        bottom: f64,
        column: &Column,
        reach: f64,
    ) -> Option<f64> {
        if !column.over {
            if z <= bottom + HAIR {
                return None;
            }
            return Some(self.nearest([x, y, z], reach));
        }
        if z >= column.top - HAIR {
            return Some(self.nearest([x, y, z], reach));
        }
        // Into the part: as deep as the stock's top or the middle of the
        // part cut away above it, whichever is deeper.
        let from = z.max(column.low);
        let at = self.nearest([x, y, from], reach);
        let middle = self.nearest([x, y, 0.5 * (from + column.top)], reach);
        Some(-at.max(middle))
    }

    /// The reading at a node of the grid.
    pub fn reading_at_node(&self, k: usize, z: f64, bottom: f64, reach: f64) -> Option<f64> {
        let g = self.grid;
        self.reading(
            g.x(k % g.nx),
            g.y(k / g.nx),
            z,
            bottom,
            &self.columns[k],
            reach,
        )
    }

    /// Stock to Model at a point of the stock's top (the player's mouse):
    /// the reading there, exactly (not the nodes'), and whether the part's
    /// column there is judged.
    pub fn stock_to_model(&self, p: P3, bottom: f64, reach: f64) -> (Option<f64>, bool) {
        let column = self.column_at(p[0], p[1]);
        (
            self.reading(p[0], p[1], p[2], bottom, &column, reach),
            column.judged,
        )
    }
}

/// What a node of the stock reads as against the leftover stock expected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Class {
    /// No material: cut to the stock's bottom beside the part.
    Cut = 0,
    /// More than the leftover plus the tolerance.
    Left = 1,
    /// The leftover within the tolerance.
    Within = 2,
    /// More removed than the leftover expected, not into the part.
    Over = 3,
    /// Into the part beyond the tolerance.
    Gouge = 4,
    /// Over an undercut of the part.
    NotJudged = 5,
}

/// The class of a reading.
pub fn class_of(reading: Option<f64>, judged: bool, leftover: f64, tolerance: f64) -> Class {
    let Some(d) = reading else {
        return Class::Cut;
    };
    if !judged {
        Class::NotJudged
    } else if d < -tolerance {
        Class::Gouge
    } else if d < leftover - tolerance {
        Class::Over
    } else if d <= leftover + tolerance {
        Class::Within
    } else {
        Class::Left
    }
}

/// What a comparison found (the player's report line).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CompareReport {
    pub leftover: f64,
    pub tolerance: f64,
    /// The thickest left beyond the leftover's tolerance (its reading)
    /// and where.
    pub worst_left: Option<Thickness>,
    /// The deepest cut into the part beyond the tolerance (a depth) and
    /// where.
    pub worst_gouge: Option<Thickness>,
    /// The most removed beyond the leftover, not into the part (a reading).
    pub worst_over: Option<Thickness>,
    /// The area of each class over the work plane (mm²).
    pub area_left: f64,
    pub area_within: f64,
    pub area_over: f64,
    pub area_gouge: f64,
    pub area_not_judged: f64,
    /// The worst left is at the reach: farther than measured.
    pub left_beyond_reach: bool,
    pub reach: f64,
}

/// Every node's reading of a stock, measured again only where the stock
/// changed (the module's documentation).
#[derive(Clone, Debug)]
pub struct Comparison {
    pub reach: f64,
    /// The stock's top each reading was measured at (NaN: not yet).
    z: Vec<f64>,
    /// The readings (NaN: no material).
    readings: Vec<f64>,
}

impl Comparison {
    pub fn new(part: &PartDistance, reach: f64) -> Comparison {
        let n = part.grid.nodes();
        Comparison {
            reach,
            z: vec![f64::NAN; n],
            readings: vec![f64::NAN; n],
        }
    }

    /// Measures the nodes of `stock` that changed since the last update
    /// (all of them at first, or with another reach); how many.
    pub fn update(&mut self, part: &PartDistance, stock: &HeightMap, reach: f64) -> usize {
        self.update_within(
            part,
            stock,
            reach,
            std::slice::from_ref(&(0..stock.z.len())),
        )
    }

    /// [`Comparison::update`] looking at the nodes of `within` alone (in
    /// order): no other changed.
    fn update_within(
        &mut self,
        part: &PartDistance,
        stock: &HeightMap,
        reach: f64,
        within: &[Range<usize>],
    ) -> usize {
        if reach != self.reach || self.z.len() != stock.z.len() {
            *self = Comparison::new(part, reach);
        }
        let mut changed: Vec<u32> = Vec::new();
        for r in within {
            for k in r.clone() {
                if self.z[k] != stock.z[k] {
                    self.z[k] = stock.z[k];
                    changed.push(k as u32);
                }
            }
        }
        let readings = on_threads(changed.len(), 256, &|some| {
            changed[some]
                .iter()
                .map(|&k| {
                    let k = k as usize;
                    part.reading_at_node(k, stock.z[k], stock.bottom, reach)
                        .unwrap_or(f64::NAN)
                })
                .collect()
        });
        for (&k, d) in changed.iter().zip(readings) {
            self.readings[k as usize] = d;
        }
        changed.len()
    }

    /// A node's reading.
    pub fn reading(&self, k: usize) -> Option<f64> {
        let d = self.readings[k];
        (!d.is_nan()).then_some(d)
    }

    /// Every node's class.
    pub fn classes(&self, part: &PartDistance, leftover: f64, tolerance: f64) -> Vec<u8> {
        (0..self.readings.len())
            .map(|k| class_of(self.reading(k), part.columns[k].judged, leftover, tolerance) as u8)
            .collect()
    }

    /// The report of the stock last measured.
    pub fn report(&self, part: &PartDistance, leftover: f64, tolerance: f64) -> CompareReport {
        let mut sum = Sum::default();
        for (k, class) in self.classes(part, leftover, tolerance).iter().enumerate() {
            sum.add(k, *class, self.readings[k]);
        }
        self.report_of(part, leftover, tolerance, sum)
    }

    fn report_of(
        &self,
        part: &PartDistance,
        leftover: f64,
        tolerance: f64,
        sum: Sum,
    ) -> CompareReport {
        let g = part.grid;
        let area = |class: Class| f64::from(sum.nodes[class as usize]) * g.cell_area();
        let place = |worst: Option<(f64, usize)>| {
            worst.map(|(thickness, k)| Thickness {
                at: [g.x(k % g.nx), g.y(k / g.nx), self.z[k]],
                thickness,
            })
        };
        CompareReport {
            leftover,
            tolerance,
            reach: self.reach,
            worst_left: place(sum.left),
            worst_gouge: place(sum.gouge),
            // Kept as the most removed: the smallest reading.
            worst_over: place(sum.over.map(|(d, k)| (-d, k))),
            area_left: area(Class::Left),
            area_within: area(Class::Within),
            area_over: area(Class::Over),
            area_gouge: area(Class::Gouge),
            area_not_judged: area(Class::NotJudged),
            left_beyond_reach: sum.left.is_some_and(|(d, _)| d >= self.reach - 1e-9),
        }
    }
}

/// What a report adds up over some nodes: how many are of each class, and
/// the worst with its node (of alike ones the first).
#[derive(Clone, Copy, Debug, Default)]
struct Sum {
    nodes: [u32; 6],
    left: Option<(f64, usize)>,
    gouge: Option<(f64, usize)>,
    /// (The reading's opposite: the most removed is the largest.)
    over: Option<(f64, usize)>,
}

impl Sum {
    fn worse(slot: &mut Option<(f64, usize)>, d: f64, k: usize) {
        if slot.is_none_or(|(w, at)| d > w || (d == w && k < at)) {
            *slot = Some((d, k));
        }
    }

    fn add(&mut self, k: usize, class: u8, reading: f64) {
        self.nodes[class as usize] += 1;
        if class == Class::Left as u8 {
            Sum::worse(&mut self.left, reading, k);
        } else if class == Class::Gouge as u8 {
            Sum::worse(&mut self.gouge, -reading, k);
        } else if class == Class::Over as u8 {
            Sum::worse(&mut self.over, -reading, k);
        }
    }

    fn join(&mut self, other: &Sum) {
        for (n, m) in self.nodes.iter_mut().zip(other.nodes) {
            *n += m;
        }
        for (slot, worst) in [
            (&mut self.left, other.left),
            (&mut self.gouge, other.gouge),
            (&mut self.over, other.over),
        ] {
            if let Some((d, k)) = worst {
                Sum::worse(slot, d, k);
            }
        }
    }
}

/// A stock compared with the part from place to place (Simulate's frames):
/// the classes and the report kept tile by tile, so that a frame looks at
/// the tiles that changed and not at the whole stock.
#[derive(Clone, Debug)]
pub struct Following {
    comparison: Comparison,
    /// The leftover and the tolerance the classes are against.
    against: Option<(f64, f64)>,
    classes: Vec<u8>,
    sums: Vec<Sum>,
}

impl Following {
    pub fn new(part: &PartDistance, reach: f64) -> Following {
        Following {
            comparison: Comparison::new(part, reach),
            against: None,
            classes: Vec::new(),
            sums: Vec::new(),
        }
    }

    /// Follows the stock, which changed in the tiles `changed` alone since
    /// it was last followed: the classes changed, as runs
    /// ([`class_runs_since`]); `None` when all are new (at first, or
    /// against another leftover, tolerance or reach).
    pub fn follow(
        &mut self,
        part: &PartDistance,
        stock: &HeightMap,
        reach: f64,
        (leftover, tolerance): (f64, f64),
        changed: &Tiles,
    ) -> Option<Vec<i64>> {
        let grid = part.grid;
        let nodes = grid.nodes();
        let measured_all = reach != self.comparison.reach || self.against.is_none();
        let whole = Tiles::all(&grid);
        self.comparison.update_within(
            part,
            stock,
            reach,
            &if measured_all { &whole } else { changed }.stretches(),
        );
        let anew = measured_all || self.against != Some((leftover, tolerance));
        let tiles = if anew { &whole } else { changed };
        self.against = Some((leftover, tolerance));
        if anew {
            self.classes = vec![0; nodes];
            self.sums = vec![Sum::default(); tiles.count().1];
        }
        let class = |k: usize| {
            class_of(
                self.comparison.reading(k),
                part.columns[k].judged,
                leftover,
                tolerance,
            ) as u8
        };
        let mut runs = ChangeRuns::default();
        for r in tiles.stretches() {
            if anew {
                for k in r {
                    self.classes[k] = class(k);
                }
                continue;
            }
            runs.same_to(r.start);
            for k in r {
                let now = class(k);
                if now == self.classes[k] {
                    runs.same(1);
                } else {
                    runs.value(i64::from(now));
                    self.classes[k] = now;
                }
            }
        }
        for tile in tiles.marked() {
            let mut sum = Sum::default();
            for k in tiles.rows(tile).flatten() {
                sum.add(k, self.classes[k], self.comparison.readings[k]);
            }
            self.sums[tile] = sum;
        }
        (!anew).then(|| runs.finish(nodes))
    }

    /// Every node's class.
    pub fn classes(&self) -> &[u8] {
        &self.classes
    }

    /// The report of the stock last followed.
    pub fn report(&self, part: &PartDistance) -> CompareReport {
        let (leftover, tolerance) = self.against.unwrap_or((0.0, TOLERANCE));
        let mut sum = Sum::default();
        for s in &self.sums {
            sum.join(s);
        }
        self.comparison.report_of(part, leftover, tolerance, sum)
    }
}

/// `work` on `0..count` in pieces of `piece`, on the processor's cores when
/// there are enough of them, its results in order.
fn on_threads<T: Send>(
    count: usize,
    piece: usize,
    work: &(dyn Fn(Range<usize>) -> Vec<T> + Sync),
) -> Vec<T> {
    let pieces = count.div_ceil(piece.max(1));
    let threads = workers().min(pieces);
    let asking = crate::stop::asking();
    let stopped = || asking.as_ref().is_some_and(|asked| asked());
    let piece_of = |k: usize| k * piece..((k + 1) * piece).min(count);
    if threads < 2 {
        let going_on = (0..pieces).take_while(|_| !stopped());
        return going_on.flat_map(|k| work(piece_of(k))).collect();
    }
    let next = AtomicUsize::new(0);
    let mut parts: Vec<(usize, Vec<T>)> = std::thread::scope(|scope| {
        let hands: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        if k >= pieces || stopped() {
                            return done;
                        }
                        done.push((k, work(piece_of(k))));
                    }
                })
            })
            .collect();
        hands
            .into_iter()
            .flat_map(|h| h.join().expect("a comparison's thread"))
            .collect()
    });
    parts.sort_by_key(|(k, _)| *k);
    parts.into_iter().flat_map(|(_, p)| p).collect()
}

/// Classes as runs over the nodes in their order: pairs of `class` and
/// `count` (as [`super::HeightMap::runs`] gives heights).
pub fn class_runs(classes: &[u8]) -> Vec<i64> {
    let mut out: Vec<i64> = Vec::new();
    for &c in classes {
        let n = out.len();
        if n >= 2 && out[n - 2] == c as i64 && out[n - 1] > 0 {
            out[n - 1] += 1;
        } else {
            out.push(c as i64);
            out.push(1);
        }
    }
    out
}

/// The classes changed since `before` (as many) as runs: pairs of `class`
/// and `count`, or `0` and `-count` for classes unchanged.
pub fn class_runs_since(classes: &[u8], before: &[u8]) -> Vec<i64> {
    let mut out: Vec<i64> = Vec::new();
    for (k, &c) in classes.iter().enumerate() {
        let n = out.len();
        if before.get(k) == Some(&c) {
            if n >= 2 && out[n - 1] < 0 {
                out[n - 1] -= 1;
            } else {
                out.push(0);
                out.push(-1);
            }
        } else if n >= 2 && out[n - 2] == c as i64 && out[n - 1] > 0 {
            out[n - 1] += 1;
        } else {
            out.push(c as i64);
            out.push(1);
        }
    }
    out
}

/// The comparison's accuracy at a grid (mm): half its coarser step.
pub fn accuracy(grid: &Grid) -> f64 {
    0.5 * grid.step[0].max(grid.step[1])
}

/// What the stock leaves over the part itself ([`left_over_part`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartLeft {
    /// The thickest beyond the leftover's tolerance (its reading) and where.
    pub worst: Option<Thickness>,
    /// The area of the part with more than that left (mm²).
    pub area_left: f64,
    /// The area of the part over an undercut, which cannot be judged from
    /// above (mm²).
    pub area_not_judged: f64,
    /// The worst is at the reach: at least that thick.
    pub beyond_reach: bool,
}

/// The material left over the part, read as [`PartDistance::reading`] does,
/// so that stock left on a wall or a slope has its true thickness; the waste
/// beside the part, and the tabs in it, are not asked about.
pub fn left_over_part(
    part: &PartDistance,
    stock: &HeightMap,
    leftover: f64,
    tolerance: f64,
) -> PartLeft {
    let reach = REACH.max(2.0 * leftover + tolerance + 1.0);
    let nodes = stock.z.len().min(part.columns.len());
    let readings = on_threads(nodes, 4096, &|some| {
        some.map(|k| {
            let column = &part.columns[k];
            let over = column.over && column.judged && stock.z[k] > column.top + tolerance;
            over.then(|| part.reading_at_node(k, stock.z[k], stock.bottom, reach))
                .flatten()
                .filter(|d| *d > leftover + tolerance)
        })
        .collect()
    });
    let g = part.grid;
    let mut out = PartLeft::default();
    let hidden = part.columns.iter().filter(|c| c.over && !c.judged).count();
    out.area_not_judged = hidden as f64 * g.cell_area();
    for (k, d) in readings.into_iter().enumerate() {
        let Some(d) = d else { continue };
        out.area_left += g.cell_area();
        if out.worst.as_ref().is_none_or(|w| d > w.thickness) {
            out.worst = Some(Thickness {
                at: [g.x(k % g.nx), g.y(k / g.nx), stock.z[k]],
                thickness: d,
            });
            out.beyond_reach = d >= reach - 1e-9;
        }
    }
    out
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The squared distance from a point to a triangle (the closest point by
/// the triangle's regions: its corners, its edges, its face).
pub fn triangle_distance2(p: P3, t: &[P3; 3]) -> f64 {
    let [a, b, c] = *t;
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    let to = |q: P3| {
        let d = sub(p, q);
        dot(d, d)
    };
    if d1 <= 0.0 && d2 <= 0.0 {
        return to(a);
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return to(b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return to([a[0] + v * ab[0], a[1] + v * ab[1], a[2] + v * ab[2]]);
    }
    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return to(c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return to([a[0] + w * ac[0], a[1] + w * ac[1], a[2] + w * ac[2]]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        let bc = sub(c, b);
        return to([b[0] + w * bc[0], b[1] + w * bc[1], b[2] + w * bc[2]]);
    }
    let denom = va + vb + vc;
    if denom.abs() <= f64::MIN_POSITIVE {
        // A degenerate triangle: its corners' nearest.
        return to(a).min(to(b)).min(to(c));
    }
    let v = vb / denom;
    let w = vc / denom;
    to([
        a[0] + ab[0] * v + ac[0] * w,
        a[1] + ab[1] * v + ac[1] * w,
        a[2] + ab[2] * v + ac[2] * w,
    ])
}

#[cfg(test)]
mod tests;
