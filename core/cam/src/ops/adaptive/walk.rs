// SPDX-License-Identifier: MIT
//! Adaptive clearing by walking: the tool goes through the material in
//! short steps, each step's direction searched so that it removes the
//! material a straight cut at the step's depth would (the load held at
//! every step, whatever the shape), the material left kept on the plan's
//! simulated stock. A pass ends where no step cuts; the next starts where
//! the cleared ground meets the material, at the place the tool reaches
//! most cheaply (staying down through cleared ground, else lifted).
//!
//! The method (a cleared area grown step by step, each step's direction
//! found by measuring the area it cuts) is the one published by Kresimir
//! Tusek for FreeCAD's adaptive clearing (docs/cam.md, sources); this is
//! MitCad's own writing of it, on MitCad's grid of the material.

use super::settled::{Once, asked, carried, setting};
use super::{
    Air, Area, Floor, Grid, Link, Rounded, Run, Sim, each_set, simplify, simulate, smooth_ways,
    way_clear,
};
use crate::geom::Segment;
use crate::ops::path::{Path, dist2};
use crate::toolpath::PathBuilder;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

mod even_line;

/// Whether the walk clears pockets (always, but where a test says not).
pub(super) fn enabled() -> bool {
    FORCE.with(|f| f.get()).unwrap_or(true)
}

thread_local! {
    /// A test's choice.
    static FORCE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Walks (or not) on this thread.
#[cfg(test)]
pub(super) fn force(on: Option<bool>) {
    FORCE.with(|f| f.set(on));
}

/// What a walk cleared.
#[allow(clippy::large_enum_variant)]
pub(super) enum Walked {
    /// The whole part.
    All(Vec<Run>),
    /// All but material it could not reach; the ground it cleared.
    Part(Vec<Run>, Cleared),
}

/// The ground a walk cleared (where the tool is clear of the material).
pub(super) struct Cleared(Coarse, f64);

impl Cleared {
    /// Whether the tool's center at `p` is clear of the material.
    pub(super) fn free(&self, p: [f64; 2]) -> bool {
        self.0
            .cell(p)
            .is_some_and(|n| self.0.ok[n] && self.0.d[n] >= self.1)
    }
}

/// Where a part of a pocket may be walked.
pub(super) struct Space<'a> {
    /// Where the tool's center may go (the fronts' area).
    pub area: &'a Area,
    /// The pocket's region and how far the tool's center keeps from its
    /// outlines (for the ways between passes).
    pub edges: &'a crate::ops::path::Edges,
    pub wall: f64,
    pub round: Option<&'a Rounded>,
    /// The grid of the fronts and the part's label on it.
    pub grid: &'a Grid,
    pub part: usize,
    pub climb: bool,
    /// The depth a straight cut may take (the load each step holds).
    pub e: f64,
    /// The deepest a straight cut may take (the load and its allowance).
    pub most: f64,
    /// Stock Contours: the stock (and its offset).
    pub air: Option<Air>,
    /// The stock left on the walls (mm): the arcs fitted to the passes
    /// keep within a fifth of it ([`arc_tolerance`]).
    pub leave: f64,
    /// Spots where less is taken, and the share of the load there.
    pub ease: &'a [([f64; 2], f64)],
    /// The rooms known so far.
    pub rooms: &'a Rooms,
    /// The cells of the stock before the first cut (`MITCAD_ADAPTIVE_WEB`).
    pub whole: Option<&'a [bool]>,
}

/// How far the tool's center may go from the middles of small cells, each
/// made when first asked: `way_clear`'s answers away from the walls
/// without measuring to every outline, the same answers.
pub(super) struct Rooms {
    x0: f64,
    y0: f64,
    g: f64,
    nx: usize,
    ny: usize,
    /// The lesser of the distance inside the region and the rounded area's
    /// room and the wall's distance (negative outside; NaN: not known).
    room: Vec<std::cell::Cell<f32>>,
}

impl Rooms {
    pub(super) fn new(area: &Area, g: f64) -> Rooms {
        let (lo, hi) = area.bounds().unwrap_or(([0.0; 2], [0.0; 2]));
        let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
        // At most 4 million cells.
        let g = g.max((w * h / 4e6).sqrt()).max(1e-6);
        let (nx, ny) = ((w / g).ceil() as usize + 1, (h / g).ceil() as usize + 1);
        Rooms {
            x0: lo[0],
            y0: lo[1],
            g,
            nx,
            ny,
            room: vec![std::cell::Cell::new(f32::NAN); nx * ny],
        }
    }
}

impl Space<'_> {
    /// [`way_clear`] with `clear` from the outlines (the wall's distance or
    /// a hair more), by the cells' rooms where they tell.
    fn clear(&self, a: [f64; 2], b: [f64; 2], clear: f64, step: f64) -> bool {
        let n = ((dist2(a, b) / step).ceil() as usize).max(1);
        let between = (clear + step * step / (4.0 * clear.max(step)))
            .max((clear * clear + step * step / 4.0).sqrt());
        let more = clear - self.wall;
        let l = dist2(a, b) / n as f64;
        let mut k = 0;
        while k <= n {
            let t = k as f64 / n as f64;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let need = if k == 0 || k == n {
                clear - 1e-6
            } else {
                between
            };
            k += 1;
            // The distances change no faster than the point moves.
            if let Some((room, off)) = self.room_near(p) {
                if room - off > need.max(need - more) + 1e-3 {
                    // On over the points nearer than what room is to spare.
                    let spare = room - off - between.max(between - more) - 1e-3;
                    k = k.saturating_add((spare / l.max(1e-12)).max(0.0) as usize);
                    continue;
                }
                if room + off < need.min(need - more) - 1e-3 {
                    return false;
                }
            }
            if !(self.edges.clear(p, need)
                && self.round.is_none_or(|rd| rd.room(p) >= need - clear))
            {
                return false;
            }
        }
        super::ends_clear(self.edges, clear, self.round, a, b, l)
    }

    /// The room at the middle of the cell `p` is in, and how far `p` is
    /// from there.
    fn room_near(&self, p: [f64; 2]) -> Option<(f64, f64)> {
        let c = self.rooms;
        let (i, j) = ((p[0] - c.x0) / c.g, (p[1] - c.y0) / c.g);
        if !(i >= 0.0 && j >= 0.0 && i < c.nx as f64 && j < c.ny as f64) {
            return None;
        }
        let (i, j) = (i as usize, j as usize);
        let m = [c.x0 + (i as f64 + 0.5) * c.g, c.y0 + (j as f64 + 0.5) * c.g];
        let cell = &c.room[j * c.nx + i];
        if cell.get().is_nan() {
            let d = self.edges.distance(m);
            let d = if self.edges.inside(m) { d } else { -d };
            let d = d.min(
                self.round
                    .map_or(f64::INFINITY, |rd| rd.room(m) + self.wall),
            );
            cell.set(d as f32);
        }
        Some((f64::from(cell.get()), dist2(p, m)))
    }

    /// Whether the tool may come down at `p` from above (Stock Offset).
    fn may_come_down(&self, p: [f64; 2], radius: f64) -> bool {
        self.air.is_none_or(|a| a.may_come_down(p, radius))
    }
}

/// A coarse grid over the part: which cells hold material, which the
/// tool's center may be in, and each cell's distance to the material.
struct Coarse {
    x0: f64,
    y0: f64,
    g: f64,
    nx: usize,
    ny: usize,
    mat: Vec<bool>,
    ok: Vec<bool>,
    /// The distance (mm) from each cell's middle to the nearest middle of
    /// a cell the tool's center may not be in, made when first asked.
    off: std::cell::OnceCell<Vec<f64>>,
    /// The distance (mm) from each cell's middle to the nearest middle of
    /// a cell with material.
    d: Vec<f64>,
    /// Cells a pass started from and cut (next to) nothing.
    dead: Vec<bool>,
    /// Cells whose material the tool can reach from where its center may
    /// be (not the strip along the walls, which the wall loops clear).
    reach: Vec<bool>,
    /// The cells where the tool's center may go and a few round them
    /// (`WALLLINE`: the live field has a value on the area's edge).
    near: Vec<bool>,
    /// `MITCAD_ADAPTIVE_COMPS`: the pieces of ground the ways may cross
    /// (for a `free`, as its bits), made when first asked after the
    /// distances change.
    comps: std::cell::RefCell<Option<(u64, Vec<u32>)>>,
    /// `MITCAD_ADAPTIVE_LOCALD`: the distance transform's rows (squared,
    /// in cells) as last made, and the rows whose material changed since.
    rowf: Vec<f64>,
    dirty: Option<(usize, usize)>,
    /// The material the rows were made of.
    seen: Vec<bool>,
    /// How often the distances changed, and (for a `free`) the cells the
    /// ways may cross.
    changes: u64,
    open: std::cell::RefCell<(u64, Vec<bool>)>,
}

/// The map's distances and where the tool may go, to follow the material's
/// edge on (by several threads).
#[derive(Clone, Copy)]
struct Front<'a> {
    x0: f64,
    y0: f64,
    g: f64,
    nx: usize,
    ny: usize,
    ok: &'a [bool],
    d: &'a [f64],
}

impl Front<'_> {
    fn pos(&self, n: usize) -> [f64; 2] {
        [
            self.x0 + ((n % self.nx) as f64 + 0.5) * self.g,
            self.y0 + ((n / self.nx) as f64 + 0.5) * self.g,
        ]
    }

    fn cell(&self, p: [f64; 2]) -> Option<usize> {
        let i = ((p[0] - self.x0) / self.g).floor();
        let j = ((p[1] - self.y0) / self.g).floor();
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.nx && (j as usize) < self.ny)
            .then(|| j as usize * self.nx + i as usize)
    }

    /// The way to the material from cell `n` (unit; against the distance's
    /// slope), `None` where it is flat.
    #[allow(clippy::wrong_self_convention)]
    fn to_material(&self, n: usize) -> Option<[f64; 2]> {
        let (i, j) = ((n % self.nx) as i64, (n / self.nx) as i64);
        let at = |i: i64, j: i64| {
            if i < 0 || j < 0 || i as usize >= self.nx || j as usize >= self.ny {
                self.d[n]
            } else {
                self.d[j as usize * self.nx + i as usize]
            }
        };
        let grad = [at(i + 1, j) - at(i - 1, j), at(i, j + 1) - at(i, j - 1)];
        let gl = (grad[0] * grad[0] + grad[1] * grad[1]).sqrt();
        (gl > 1e-9).then(|| [-grad[0] / gl, -grad[1] / gl])
    }

    /// How far (up to `most`) the edge of the material runs on from cell
    /// `n` in the cutting direction (`sign`: 1 climb) inside where the
    /// tool's center may be: a pass started there runs along it.
    fn room_ahead(&self, n: usize, sign: f64, most: f64) -> f64 {
        self.room_at(n, sign, most, self.d[n])
    }

    /// As [`Self::room_ahead`], along the line `d0` from the material
    /// (the next pass's line, a depth into it).
    fn room_at(&self, n: usize, sign: f64, most: f64, d0: f64) -> f64 {
        let mut p = self.pos(n);
        let mut c = n;
        // Onto the line first (straight towards the material).
        for _ in 0..200 {
            if self.d[c] <= d0 + self.g {
                break;
            }
            let Some(m) = self.to_material(c) else { break };
            p = [p[0] + m[0] * self.g, p[1] + m[1] * self.g];
            match self.cell(p) {
                Some(q) if self.ok[q] => c = q,
                _ => return 0.0,
            }
        }
        let mut len = 0.0;
        while len < most {
            let Some(m) = self.to_material(c) else { break };
            let t = [-sign * m[1], sign * m[0]];
            // Along the edge, kept at the start's distance from it.
            let pull = 0.5 * (self.d[c] - d0);
            p = [
                p[0] + t[0] * self.g + m[0] * pull,
                p[1] + t[1] * self.g + m[1] * pull,
            ];
            match self.cell(p) {
                Some(q) if self.ok[q] && self.d[q] < d0 + 3.0 * self.g => c = q,
                _ => break,
            }
            len += self.g;
        }
        len
    }
}

impl Coarse {
    fn pos(&self, n: usize) -> [f64; 2] {
        [
            self.x0 + ((n % self.nx) as f64 + 0.5) * self.g,
            self.y0 + ((n / self.nx) as f64 + 0.5) * self.g,
        ]
    }

    fn cell(&self, p: [f64; 2]) -> Option<usize> {
        let i = ((p[0] - self.x0) / self.g).floor();
        let j = ((p[1] - self.y0) / self.g).floor();
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.nx && (j as usize) < self.ny)
            .then(|| j as usize * self.nx + i as usize)
    }

    /// The cells whose middle is less than `near` from one of `points`.
    fn cells_near(&self, points: &[[f64; 2]], near: f64) -> Vec<bool> {
        let mut cells = vec![false; self.nx * self.ny];
        let at = |v: f64, o: f64, n: usize| (((v - o) / self.g).floor().max(0.0) as usize).min(n);
        for &q in points {
            let (i0, i1) = (
                at(q[0] - near, self.x0, self.nx),
                at(q[0] + near + self.g, self.x0, self.nx),
            );
            let (j0, j1) = (
                at(q[1] - near, self.y0, self.ny),
                at(q[1] + near + self.g, self.y0, self.ny),
            );
            for j in j0..j1 {
                for i in i0..i1 {
                    let n = j * self.nx + i;
                    cells[n] = cells[n] || dist2(q, self.pos(n)) < near;
                }
            }
        }
        cells
    }

    /// The cells the ways at `free` from the material may cross.
    fn open_at(&self, free: f64) -> std::cell::RefMut<'_, Vec<bool>> {
        let mut open = self.open.borrow_mut();
        if open.0 != free.to_bits() || open.1.len() != self.d.len() {
            open.0 = free.to_bits();
            open.1 = (0..self.d.len())
                .map(|m| self.ok[m] && self.d[m] >= free)
                .collect();
        }
        std::cell::RefMut::map(open, |o| &mut o.1)
    }

    /// Whether the points on the line from `a` to `b`, `step` apart and
    /// without its ends, lie in cells the tool's center may be in, `free`
    /// from the material.
    fn line_open(&self, a: [f64; 2], b: [f64; 2], free: f64, step: f64) -> bool {
        let off = self.off.get_or_init(|| {
            let not: Vec<bool> = self.ok.iter().map(|&ok| !ok).collect();
            distance_to(&not, self.nx, self.ny, self.g)
        });
        let k = ((dist2(a, b) / step).ceil() as usize).max(1);
        let l = dist2(a, b) / k as f64;
        let hi = [
            self.x0 + self.nx as f64 * self.g,
            self.y0 + self.ny as f64 * self.g,
        ];
        let mut t = 1;
        while t < k {
            let f = t as f64 / k as f64;
            let p = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
            let Some(m) = self.cell(p).filter(|&m| self.ok[m] && self.d[m] >= free) else {
                return false;
            };
            // Neither distance changes faster than the point moves, but for
            // a cell's half diagonal here and there: the points nearer than
            // what there is to spare are open too.
            let spare = (self.d[m] - free)
                .min(off[m])
                .min(p[0] - self.x0)
                .min(p[1] - self.y0)
                .min(hi[0] - p[0])
                .min(hi[1] - p[1])
                - std::f64::consts::SQRT_2 * self.g
                - 1e-6;
            t = t.saturating_add(1 + (spare / l.max(1e-12)).max(0.0) as usize);
        }
        true
    }

    fn front(&self) -> Front<'_> {
        Front {
            x0: self.x0,
            y0: self.y0,
            g: self.g,
            nx: self.nx,
            ny: self.ny,
            ok: &self.ok,
            d: &self.d,
        }
    }

    fn to_material(&self, n: usize) -> Option<[f64; 2]> {
        self.front().to_material(n)
    }

    fn room_ahead(&self, n: usize, sign: f64, most: f64) -> f64 {
        self.front().room_ahead(n, sign, most)
    }

    fn room_at(&self, n: usize, sign: f64, most: f64, d0: f64) -> f64 {
        self.front().room_at(n, sign, most, d0)
    }

    /// The cells passed following the edge of the material from cell `n`
    /// back against the cutting direction (`sign`) for up to `most`, and
    /// whether it came round to where it began (a closed ring).
    fn edge_back(&self, n: usize, sign: f64, most: f64) -> (Vec<usize>, bool) {
        let (d0, from) = (self.d[n], self.pos(n));
        let (mut p, mut c) = (from, n);
        let mut cells = Vec::new();
        let mut len = 0.0;
        while len < most {
            let Some(m) = self.to_material(c) else { break };
            let t = [sign * m[1], -sign * m[0]];
            let pull = 0.5 * (self.d[c] - d0);
            p = [
                p[0] + t[0] * self.g + m[0] * pull,
                p[1] + t[1] * self.g + m[1] * pull,
            ];
            match self.cell(p) {
                Some(q) if self.ok[q] && self.d[q] < d0 + 3.0 * self.g => c = q,
                _ => break,
            }
            cells.push(c);
            len += self.g;
            if len > 20.0 * self.g && dist2(p, from) < 2.0 * self.g {
                return (cells, true);
            }
        }
        (cells, false)
    }

    /// Marks again which cells hold material, in the box from `lo` to
    /// `hi`, from the simulated stock.
    fn refresh(&mut self, sim: &Sim, lo: [f64; 2], hi: [f64; 2]) {
        let i0 = (((lo[0] - self.x0) / self.g).floor().max(0.0) as usize).min(self.nx);
        let j0 = (((lo[1] - self.y0) / self.g).floor().max(0.0) as usize).min(self.ny);
        let i1 = (((hi[0] - self.x0) / self.g).ceil().max(0.0) as usize + 1).min(self.nx);
        let j1 = (((hi[1] - self.y0) / self.g).ceil().max(0.0) as usize + 1).min(self.ny);
        self.dirty = Some(match self.dirty {
            Some((a, b)) => (a.min(j0), b.max(j1)),
            None => (j0, j1),
        });
        for j in j0..j1 {
            for i in i0..i1 {
                self.mat[j * self.nx + i] = false;
            }
        }
        // The fine cells in the box, each marking the coarse cell its
        // middle is in.
        let fi0 = ((self.x0 + i0 as f64 * self.g - sim.x0) / sim.hm)
            .floor()
            .max(0.0) as usize;
        let fj0 = ((self.y0 + j0 as f64 * self.g - sim.y0) / sim.hm)
            .floor()
            .max(0.0) as usize;
        let fi1 = (((self.x0 + i1 as f64 * self.g - sim.x0) / sim.hm)
            .ceil()
            .max(0.0) as usize)
            .min(sim.nx);
        let fj1 = (((self.y0 + j1 as f64 * self.g - sim.y0) / sim.hm)
            .ceil()
            .max(0.0) as usize)
            .min(sim.ny);
        for fj in fj0..fj1 {
            let row = fj * sim.nx;
            let fi0 = fi0.min(fi1);
            each_set(&sim.mat[row + fi0..row + fi1], |k| {
                if let Some(n) = self.cell(sim.center(fi0 + k, fj)) {
                    let (i, j) = (n % self.nx, n / self.nx);
                    if i >= i0 && i < i1 && j >= j0 && j < j1 && self.reach[n] {
                        self.mat[n] = true;
                    }
                }
            });
        }
    }

    /// Each cell's distance to the material (exact distance transform of
    /// the cells' middles, by rows then columns). The cells whose distance
    /// changed.
    fn distances(&mut self) -> Vec<u32> {
        *self.comps.borrow_mut() = None;
        let (nx, ny, g) = (self.nx, self.ny, self.g);
        let dirty = self.dirty.take();
        if !local_d() {
            self.changes += 1;
            self.open.borrow_mut().1.clear();
            let old = std::mem::replace(&mut self.d, distance_to(&self.mat, nx, ny, g));
            return (0..self.d.len())
                .filter(|&n| {
                    old.get(n)
                        .is_none_or(|o| o.to_bits() != self.d[n].to_bits())
                })
                .map(|n| n as u32)
                .collect();
        }
        let mut changed = Vec::new();
        let mut line = Vec::new();
        let full = self.rowf.len() != nx * ny || self.d.len() != nx * ny;
        let (j0, j1) = if full {
            (0, ny)
        } else {
            dirty.unwrap_or((0, 0))
        };
        if full {
            self.rowf = vec![BIG; nx * ny];
            self.d = vec![0.0; nx * ny];
            self.seen = Vec::new();
        }
        // The rows whose material changed, and in each column the first and
        // the last place those change.
        let mut cols = vec![if full { (0, ny) } else { (usize::MAX, 0) }; nx];
        for j in j0..j1 {
            let row = j * nx..(j + 1) * nx;
            if !full && self.seen[row.clone()] == self.mat[row.clone()] {
                continue;
            }
            line_distances(&self.mat[row.clone()], &mut line);
            for (i, (old, &new)) in self.rowf[row].iter_mut().zip(&line).enumerate() {
                if new.to_bits() != old.to_bits() {
                    *old = new;
                    cols[i] = (cols[i].0.min(j), cols[i].1.max(j + 1));
                }
            }
        }
        if full {
            self.seen = self.mat.clone();
        } else {
            self.seen[j0 * nx..j1 * nx].copy_from_slice(&self.mat[j0 * nx..j1 * nx]);
        }
        let which: Vec<usize> = (0..nx).filter(|&i| cols[i].0 < cols[i].1).collect();
        // The columns eight at a time, copied out by rows: the cells that
        // change, with their distances.
        let (rowf, d) = (&self.rowf, &self.d);
        // Where a column's distances can change, and the rows they can come
        // from: a cell nearer the material than the changed places keeps its
        // distance, and all beyond it too (the distance grows no faster than
        // the way there); one before it is no farther from the material than
        // over that cell.
        let reach = |i: usize| -> [usize; 4] {
            if full {
                return [0, ny, 0, ny];
            }
            let (a, b) = cols[i];
            let near = |j: usize| d[j * nx + i] / g;
            let (mut lo, mut from) = (a, 0);
            while lo > 0 {
                let n = near(lo - 1);
                if n < (a - (lo - 1)) as f64 - 0.01 {
                    from = (lo - 1).saturating_sub(n.ceil() as usize + 1);
                    break;
                }
                lo -= 1;
            }
            let (mut hi, mut to) = (b, ny);
            while hi < ny {
                let n = near(hi);
                if n < (hi - (b - 1)) as f64 - 0.01 {
                    to = (hi + n.ceil() as usize + 2).min(ny);
                    break;
                }
                hi += 1;
            }
            [lo, hi, from, to]
        };
        let columns = |which: &[usize]| {
            let mut new: Vec<(u32, f64)> = Vec::new();
            let mut out = Vec::new();
            let mut block = vec![0.0; 8 * ny];
            for some in which.chunks(8) {
                let [lo, hi, from, to] =
                    some.iter().map(|&i| reach(i)).fold([ny, 0, ny, 0], |a, b| {
                        [
                            a[0].min(b[0]),
                            a[1].max(b[1]),
                            a[2].min(b[2]),
                            a[3].max(b[3]),
                        ]
                    });
                for j in from..to {
                    for (b, &i) in some.iter().enumerate() {
                        block[b * ny + j] = rowf[j * nx + i];
                    }
                }
                for b in 0..some.len() {
                    lower_envelope(&block[b * ny + from..b * ny + to], &mut out);
                    block[b * ny + from..b * ny + to].copy_from_slice(&out);
                }
                for j in lo..hi {
                    for (b, &i) in some.iter().enumerate() {
                        let v = block[b * ny + j].sqrt() * g;
                        let n = j * nx + i;
                        if v.to_bits() != d[n].to_bits() {
                            new.push((n as u32, v));
                        }
                    }
                }
            }
            new
        };
        // On a large part by a few threads side by side, in the same order.
        let parts = (which.len() * ny / PART_CELLS).clamp(1, helpers());
        let new: Vec<Vec<(u32, f64)>> = if parts > 1 {
            let each = which.len().div_ceil(8 * parts) * 8;
            std::thread::scope(|sc| {
                let hs: Vec<_> = which
                    .chunks(each)
                    .map(|some| sc.spawn(carried(|| columns(some))))
                    .collect();
                hs.into_iter()
                    .map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                    .collect()
            })
        } else {
            vec![columns(&which)]
        };
        let (free, open) = &mut *self.open.borrow_mut();
        let free = f64::from_bits(*free);
        for (n, v) in new.into_iter().flatten() {
            self.d[n as usize] = v;
            if let Some(o) = open.get_mut(n as usize) {
                *o = self.ok[n as usize] && v >= free;
            }
            changed.push(n);
        }
        if !changed.is_empty() {
            self.changes += 1;
        }
        changed
    }

    /// The cell nearest `p`, no more than two cells off, where the ways may
    /// go: inside the area, `free` from the material.
    fn open_beside(&self, p: [f64; 2], free: f64) -> Option<usize> {
        let c = self.cell(p)?;
        let (ci, cj) = ((c % self.nx) as i64, (c / self.nx) as i64);
        let mut best: Option<(f64, usize)> = None;
        for dj in -2..=2i64 {
            for di in -2..=2i64 {
                let (i, j) = (ci + di, cj + dj);
                if i < 0 || j < 0 || i as usize >= self.nx || j as usize >= self.ny {
                    continue;
                }
                let m = j as usize * self.nx + i as usize;
                let far = dist2(p, self.pos(m));
                if self.ok[m] && self.d[m] >= free && best.is_none_or(|b| far < b.0) {
                    best = Some((far, m));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// Whether [`ways_from`] from `from` reaches the cell `to` (the same
    /// answer, without the search): `to` one of the cells it starts from,
    /// or a cell the ways may cross in a piece next to one of them.
    fn way_exists(&self, from: [f64; 2], to: usize, free: f64) -> bool {
        let (nx, ny) = (self.nx, self.ny);
        let passable = |m: usize| self.ok[m] && self.d[m] >= free;
        let mut cache = self.comps.borrow_mut();
        if cache.as_ref().is_none_or(|(f, _)| *f != free.to_bits()) {
            let mut comp = vec![u32::MAX; nx * ny];
            let mut next = 0u32;
            let mut stack = Vec::new();
            for s0 in 0..nx * ny {
                if comp[s0] != u32::MAX || !passable(s0) {
                    continue;
                }
                comp[s0] = next;
                stack.push(s0);
                while let Some(m) = stack.pop() {
                    let (i, j) = ((m % nx) as i64, (m / nx) as i64);
                    for (di, dj) in super::NEIGHBOURS {
                        let (a, b) = (i + di, j + dj);
                        if a < 0 || b < 0 || a as usize >= nx || b as usize >= ny {
                            continue;
                        }
                        let q = b as usize * nx + a as usize;
                        if comp[q] == u32::MAX && passable(q) {
                            comp[q] = next;
                            stack.push(q);
                        }
                    }
                }
                next += 1;
            }
            *cache = Some((free.to_bits(), comp));
        }
        let comp = &cache.as_ref().expect("made").1;
        let Some(c0) = self.cell(from) else {
            return false;
        };
        let (i0, j0) = ((c0 % nx) as i64, (c0 / nx) as i64);
        for dj in -2..=2i64 {
            for di in -2..=2i64 {
                let (i, j) = (i0 + di, j0 + dj);
                if i < 0 || j < 0 || i as usize >= nx || j as usize >= ny {
                    continue;
                }
                let m = j as usize * nx + i as usize;
                if !(self.ok[m] && (self.d[m] >= free || self.d[m] >= self.d[c0])) {
                    continue;
                }
                if m == to {
                    return true;
                }
                if !passable(to) {
                    continue;
                }
                // From the start cell into passable neighbours (and the
                // start cell's own piece where it is passable).
                if passable(m) && comp[m] == comp[to] {
                    return true;
                }
                for (ei, ej) in super::NEIGHBOURS {
                    let (a, b) = (i + ei, j + ej);
                    if a < 0 || b < 0 || a as usize >= nx || b as usize >= ny {
                        continue;
                    }
                    let q = b as usize * nx + a as usize;
                    if passable(q) && comp[q] == comp[to] {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// Each cell's distance (mm, cells `g` apart) to the nearest marked cell:
/// the exact distance transform of the cells' middles, by rows then
/// columns.
pub(super) fn distance_to(marked: &[bool], nx: usize, ny: usize, g: f64) -> Vec<f64> {
    let big = 1e20;
    let mut f: Vec<f64> = marked.iter().map(|&m| if m { 0.0 } else { big }).collect();
    let mut line = Vec::new();
    let mut out = Vec::new();
    for j in 0..ny {
        line.clear();
        line.extend_from_slice(&f[j * nx..(j + 1) * nx]);
        lower_envelope(&line, &mut out);
        f[j * nx..(j + 1) * nx].copy_from_slice(&out);
    }
    for i in 0..nx {
        line.clear();
        line.extend((0..ny).map(|j| f[j * nx + i]));
        lower_envelope(&line, &mut out);
        for j in 0..ny {
            f[j * nx + i] = out[j];
        }
    }
    f.iter().map(|&v| v.sqrt() * g).collect()
}

/// How many cells are worth a thread of their own.
const PART_CELLS: usize = 60_000;

/// How many threads a step of the walk may take: a third of the computer's,
/// four at the most.
fn helpers() -> usize {
    static N: Once<usize> = Once::new();
    *N.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| (n.get() / 3).clamp(1, 4)))
}

/// More than any squared distance: no material in the line.
const BIG: f64 = 1e20;

/// For each place of a row the squared distance (in cells) to the nearest
/// one with material, [`BIG`] where the row has none.
fn line_distances(row: &[bool], out: &mut Vec<f64>) {
    out.clear();
    out.resize(row.len(), BIG);
    if !row.contains(&true) {
        return;
    }
    let mut last = None;
    for (i, (&m, o)) in row.iter().zip(out.iter_mut()).enumerate() {
        if m {
            last = Some(i);
        }
        if let Some(l) = last {
            *o = ((i - l) * (i - l)) as f64;
        }
    }
    let mut next = None;
    for i in (0..row.len()).rev() {
        if row[i] {
            next = Some(i);
        }
        if let Some(l) = next {
            out[i] = out[i].min(((l - i) * (l - i)) as f64);
        }
    }
}

/// The squared distance transform of one line (`f` zero at material, a
/// large number elsewhere): for each place the least `f[q] + (p - q)^2`
/// (the lower envelope of parabolas).
///
/// Only the places under the large number take part: one of the others is
/// never the least while there is any (most lines have few).
fn lower_envelope(f: &[f64], out: &mut Vec<f64>) {
    let n = f.len();
    out.clear();
    let low = |q: &usize| f[*q] < 1e19;
    let Some(first) = (0..n).find(low) else {
        out.extend_from_slice(f);
        return;
    };
    out.resize(n, 0.0);
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f64; n + 1];
    let mut k = 0usize;
    v[0] = first;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    let s = |q: usize, p: usize| {
        ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2.0 * q as f64 - 2.0 * p as f64)
    };
    for q in (first + 1..n).filter(low) {
        let mut x = s(q, v[k]);
        while x <= z[k] {
            if k == 0 {
                break;
            }
            k -= 1;
            x = s(q, v[k]);
        }
        if x <= z[k] {
            // k == 0 and the new parabola is lower everywhere.
            v[0] = q;
            z[0] = f64::NEG_INFINITY;
            z[1] = f64::INFINITY;
            continue;
        }
        k += 1;
        v[k] = q;
        z[k] = x;
        z[k + 1] = f64::INFINITY;
    }
    k = 0;
    for (p, o) in out.iter_mut().enumerate() {
        while z[k + 1] < p as f64 {
            k += 1;
        }
        let q = v[k];
        let dq = p as f64 - q as f64;
        *o = f[q] + dq * dq;
    }
}

/// The material a step from `p` to `q` removes (mm²) and how much of it is
/// on the left of the step: the cells with material within the tool's
/// radius of the segment.
fn sweep(sim: &Sim, p: [f64; 2], q: [f64; 2]) -> (f64, f64) {
    let (r, hm) = (sim.radius, sim.hm);
    let band = super::Band::new(p, q, r);
    let (j0, j1) = band.rows(sim);
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let len2 = (dx * dx + dy * dy).max(1e-18);
    let r2 = r * r;
    let (mut all, mut left) = (0usize, 0usize);
    for j in j0..j1 {
        let row = j * sim.nx;
        let cells = band.cells(sim, j);
        let i0 = cells.start;
        each_set(&sim.mat[row + i0..row + cells.end], |i| {
            let c = sim.center(i0 + i, j);
            let (cx, cy) = (c[0] - p[0], c[1] - p[1]);
            let t = ((cx * dx + cy * dy) / len2).clamp(0.0, 1.0);
            let (ex, ey) = (cx - t * dx, cy - t * dy);
            if ex * ex + ey * ey <= r2 {
                all += 1;
                if dx * cy - dy * cx > 0.0 {
                    left += 1;
                }
            }
        });
    }
    let a = hm * hm;
    (all as f64 * a, left as f64 * a)
}

/// Clears the tool's way from `p` to `q` on the simulated stock: all that
/// [`sweep`] counts there (discs set along the way left a thin row at a
/// straight edge in line with the grid, cut again and again).
fn clear_way(sim: &mut Sim, p: [f64; 2], q: [f64; 2]) {
    // In pieces, so that a long slanting way's box stays small.
    let n = ((dist2(p, q) / sim.radius).ceil() as usize).max(1);
    let at = |k: usize| {
        let t = k as f64 / n as f64;
        [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]
    };
    for k in 0..n {
        clear_piece(sim, at(k), at(k + 1));
    }
}

fn clear_piece(sim: &mut Sim, p: [f64; 2], q: [f64; 2]) {
    let r = sim.radius;
    let band = super::Band::new(p, q, r);
    let (j0, j1) = band.rows(sim);
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let len2 = (dx * dx + dy * dy).max(1e-18);
    let mut found = std::mem::take(&mut sim.found);
    for j in j0..j1 {
        let cells = band.cells(sim, j);
        let i0 = cells.start;
        let first = j * sim.nx + i0;
        found.clear();
        each_set(&sim.mat[first..first + cells.len()], |i| {
            let c = sim.center(i0 + i, j);
            let (cx, cy) = (c[0] - p[0], c[1] - p[1]);
            let t = ((cx * dx + cy * dy) / len2).clamp(0.0, 1.0);
            let (ex, ey) = (cx - t * dx, cy - t * dy);
            if ex * ex + ey * ey <= r * r {
                found.push(first + i);
            }
        });
        for &n in &found {
            sim.mat[n] = false;
        }
        if let Some(u) = &mut sim.undo {
            u.extend_from_slice(&found);
        }
    }
    sim.found = found;
}

fn rotate(d: [f64; 2], a: f64) -> [f64; 2] {
    let (s, c) = a.sin_cos();
    [d[0] * c - d[1] * s, d[0] * s + d[1] * c]
}

/// The material taken over the last stretch of a radius of the path, as
/// the engagement is measured (the way between cuts at the floor counts,
/// a lift starts it afresh).
#[derive(Clone, Default)]
struct Window {
    q: VecDeque<(f64, f64)>,
    wl: f64,
    wa: f64,
}

impl Window {
    fn clear(&mut self) {
        *self = Window::default();
    }

    fn push(&mut self, len: f64, area: f64, r: f64) {
        self.q.push_back((len, area));
        self.wl += len;
        self.wa += area;
        while self.q.len() > 1 && self.q.front().is_some_and(|f| self.wl - f.0 >= r) {
            let f = self.q.pop_front().expect("a stretch");
            self.wl -= f.0;
            self.wa -= f.1;
        }
    }

    /// The most a step `s` long may take (mm²) so that the stretch of a
    /// radius ending with it takes no more than `depth` per length.
    fn cap(&self, s: f64, depth: f64, r: f64) -> f64 {
        let (mut wl, mut wa) = (self.wl + s, self.wa);
        for f in &self.q {
            if wl - f.0 >= r {
                wl -= f.0;
                wa -= f.1;
            } else {
                break;
            }
        }
        depth * wl.max(r) - wa
    }
}

/// One step of a pass: where the tool goes, its turn and the material it
/// takes.
struct Step {
    to: [f64; 2],
    dir: [f64; 2],
    turn: f64,
    /// The material it removes (mm²).
    area: f64,
}

/// The turns tried for a step: the closest under the depth and over it
/// (turn, error), the best within it (turn, error, area).
#[derive(Default)]
struct Search {
    lo: Option<(f64, f64)>,
    hi: Option<(f64, f64)>,
    best: Option<(f64, f64, f64)>,
    /// The turn under the depth that takes the most (turn, area).
    most: Option<(f64, f64)>,
    any: bool,
}

impl Search {
    fn add(&mut self, turn: f64, err: f64, area: f64, tol: f64, wrong: bool) {
        self.any |= area > 0.0;
        // Each new turn lies between the two closest (or is one of the
        // first two): it replaces the one on its side.
        if err > 0.0 {
            self.hi = Some((turn, err));
        } else {
            self.lo = Some((turn, err));
        }
        if wrong {
            return;
        }
        if err <= tol && area > 0.0 && self.best.is_none_or(|b| err > b.1) {
            self.best = Some((turn, err, area));
        }
        if err <= 0.0 && self.most.is_none_or(|m| area > m.1) {
            self.most = Some((turn, area));
        }
    }
}

/// How far back (in tool radii) a start looks for material behind it,
/// and what material there costs (radii, all of it): a pass starts at
/// the beginning of a front, not halfway along it.
const BEHIND_REACH: f64 = 4.0;
const BEHIND_WEIGHT: f64 = 10.0;

/// The radius of the arcs in and out of a pass (of the tool's radius) and
/// how far they turn at most.
const LEAD: f64 = 0.5;
const LEAD_IN: f64 = std::f64::consts::FRAC_PI_2;
const LEAD_OUT: f64 = 2.1;

/// An arc from `p` going along `d`, turning (`turn`: 1 counter-clockwise)
/// at `radius`, up to `most` radians, as long as the tool cuts nothing
/// (a few cells) and stays where its center may go; its points from `p`.
fn arc_clear(
    sim: &Sim,
    space: &Space,
    p: [f64; 2],
    d: [f64; 2],
    turn: f64,
    radius: f64,
    most: f64,
) -> Vec<[f64; 2]> {
    let step = std::f64::consts::PI / 12.0;
    // Nothing but a few cells, and a small share of a step's load (at a
    // low engagement a few cells are much of it).
    let crumb = (3.0 * sim.hm * sim.hm).min(0.05 * space.e * radius * step);
    let mut out = vec![p];
    let (mut p, mut d) = (p, d);
    for _ in 0..((most / step).round() as usize) {
        d = rotate(d, turn * step);
        let q = [p[0] + d[0] * radius * step, p[1] + d[1] * radius * step];
        if !space.area.contains(q)
            || !space.clear(p, q, space.wall, radius * step)
            || sweep(sim, p, q).0 > crumb
        {
            break;
        }
        out.push(q);
        p = q;
    }
    out
}

/// The depth a step aims at, of the plan's (0.9 of the limit's depth):
/// each step is measured, so the walk aims nearer the limit.
pub(super) const TARGET: f64 = 1.06;

/// How much more than the limit's depth the walk may take (10 percent): the final measure of the
/// path holds to it.
pub(super) const ALLOWANCE: f64 = 1.10;

/// A stretch of a radius is kept to this share of the limit's depth (the
/// path's own measure samples it differently).
const WINDOW_ROOM: f64 = 0.97;

/// [`ALLOWANCE`], or dev knob `MITCAD_ADAPTIVE_ALLOW` (1.0 to 1.3).
pub(super) fn allowance() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_ALLOW")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| (1.0..=1.3).contains(v))
            .unwrap_or(ALLOWANCE)
    })
}

/// How far over its depth a step may go: to 0.99 of the allowed depth.
fn over() -> f64 {
    (0.99 * allowance() / (0.9 * TARGET) - 1.0).max(0.0)
}

/// The largest turn of one step towards or away from the material.
const MAX_TURN: f64 = 1.3;

/// The radius (of the tool's radius) at which a Smooth pass bends away
/// from a wall ahead of it: it starts turning while there is room,
/// as a car brakes before a corner, so the turn the wall forces is at
/// least this round. Dev knob `MITCAD_ADAPTIVE_BEND` (0 turns it off); 0.5 by
/// default (measured: 47 % fewer turns over 45° for 4.8 % more machine
/// time).
fn bend_radius() -> f64 {
    static R: Once<f64> = Once::new();
    *R.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_BEND")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.5)
    })
}

/// Wave fronts: the passes
/// follow the fronts of the distance, measured inside the pocket, from
/// where the cutting starts, as nested arcs from wall to wall. Dev knob
/// `MITCAD_ADAPTIVE_WAVE`: 0 or unset = off (as before, byte-identical); a
/// value over 0 = on, the least a preferred step takes (of the depth, up
/// to 1) before the walk turns back towards the load: 1, the whole depth,
/// is the best measured (closer arcs at 0.5 cost 55 % more time).
pub(super) fn wave() -> f64 {
    static W: Once<f64> = Once::new();
    *W.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_WAVE")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v > 0.0)
            .unwrap_or(if live() { 1.0 } else { 0.0 })
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVE` (passes round islands): the wave's field is the live distance to the material (the
/// walk's own, smoothed), made again after every pass, and each pass keeps
/// to its level line at the step's depth: every pass the next offset of
/// all that is cut so far. On turns the wave on (`MITCAD_ADAPTIVE_WAVE` 1 when
/// not set). Off by default.
pub(super) fn live() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_LIVE").is_ok_and(|v| v != "0" && !v.is_empty()))
}

/// `MITCAD_ADAPTIVE_EVEN` (of r; 0 = off, the default): the live line turns
/// round the material no tighter than this and lies where the edge is, not
/// where its cells are ([`even_line`]); a pass then keeps to it: it steers
/// for where it is half a step on, comes back onto it in half the way, and
/// sees its own cut in it only [`EVEN_LAG`] renewals later. A little over
/// the tightest a pass turns (`MITCAD_ADAPTIVE_MINR`, 0.5).
fn even() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_EVEN")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
    })
}

/// How many times the field is kept up with the cut (every 2 r) before a
/// pass on an even line follows it as it was the first of them: nearer the
/// tool the corner it has just come round was already the next lap's.
const EVEN_LAG: usize = 3;

/// How much less than the most a step may take (of the load and its
/// allowance) an even line's depth is: a pass that keeps to it is not turned
/// away from the material now and then for a cell more.
const EVEN_SPARE: f64 = 0.02;

/// The even line at `level` ([`even`]).
fn line_at(level: f64, r: f64) -> even_line::Line {
    even_line::Line {
        level,
        radius: even() * r,
        r,
    }
}

/// The live field of what stands on `sim`.
fn field_of(co: &Coarse, sim: &Sim, wall: &[f64], level: f64) -> Wave {
    if even() > 0.0 {
        Wave {
            gd: even_line::whole(co, sim, line_at(level, sim.radius)),
        }
    } else {
        live_field(co, wall, level)
    }
}

/// Dev knob `MITCAD_ADAPTIVE_LIVESMOOTH`: passes of a 3 x 3 average
/// over the live field; 6 by default.
fn live_smoothing() -> usize {
    static N: Once<usize> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVESMOOTH")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(6)
    })
}

/// The live field: rising towards the material (as the wave's
/// rises away from its start), its level 0 where the tool's center cuts
/// `depth` into the material's edge as cut so far, or runs along the wall
/// where the ground it has cleared meets the wall: minus the least of
/// (distance to the material - (r - depth)) and the distance to the area's
/// edge, smoothed. So a ring that meets an island goes on round it
/// and comes off it where its line comes back.
fn live_field(co: &Coarse, wall: &[f64], level: f64) -> Wave {
    // (`MITCAD_ADAPTIVE_LIVESIGNED`) the distance signed (negative
    // inside the material, both measured from the edge halfway between the
    // cells), so that the field is one slope across the edge and smoothing
    // it does not pull the line into the material.
    let signed: Option<Vec<f64>> = live_signed().then(|| {
        let air: Vec<bool> = co.mat.iter().map(|&m| !m).collect();
        let inside = distance_to(&air, co.nx, co.ny, co.g);
        (0..co.d.len())
            .map(|n| {
                if co.mat[n] {
                    -(inside[n] - 0.5 * co.g)
                } else {
                    co.d[n] - 0.5 * co.g
                }
            })
            .collect()
    });
    let dist = |n: usize| signed.as_ref().map_or(co.d[n], |s| s[n]);
    let mut gd: Vec<f64> = (0..co.d.len())
        .map(|n| {
            if wall_line() > 0.0 && co.near[n] {
                -(dist(n) - level)
            } else if co.ok[n] {
                // The wall's line two cells inside the area, so that the
                // steps along it stay in.
                if live_wall() {
                    -(dist(n) - level).min(wall[n] - live_wall_margin() * co.g)
                } else {
                    -(dist(n) - level)
                }
            } else {
                f64::INFINITY
            }
        })
        .collect();
    smooth_field(&mut gd, co.nx, co.ny, live_smoothing());
    Wave { gd }
}

/// Dev knob `MITCAD_ADAPTIVE_LOCALFIELD` (on; "0" off): the live field
/// made again only round the cells whose distance changed.
fn local_field() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_LOCALFIELD").map_or(true, |v| v != "0"))
}

/// The least and the greatest column and row of `cells` (a row `nx` long).
fn box_of(cells: &[u32], nx: usize) -> Option<(usize, usize, usize, usize)> {
    cells.iter().fold(None, |b, &n| {
        let (i, j) = (n as usize % nx, n as usize / nx);
        Some(match b {
            None => (i, j, i, j),
            Some((i0, j0, i1, j1)) => (i0.min(i), j0.min(j), i1.max(i), j1.max(j)),
        })
    })
}

/// [`live_field`] made again in place where the distances `changed` (the same field: smoothing reaches `live_smoothing` cells, so
/// the box of changes and that many cells round it are made again from
/// twice that many). False where it cannot be (the signed distance).
fn live_field_update(co: &Coarse, wall: &[f64], level: f64, changed: &[u32], w: &mut Wave) -> bool {
    if live_signed() || w.gd.len() != co.d.len() {
        return false;
    }
    let (nx, ny) = (co.nx, co.ny);
    let Some((i0, j0, i1, j1)) = box_of(changed, nx) else {
        return true;
    };
    let k = live_smoothing();
    // The window made from, and the cells kept.
    let (wi0, wj0) = (i0.saturating_sub(2 * k), j0.saturating_sub(2 * k));
    let (wi1, wj1) = ((i1 + 2 * k + 1).min(nx), (j1 + 2 * k + 1).min(ny));
    let (wx, wy) = (wi1 - wi0, wj1 - wj0);
    let mut f = vec![0.0; wx * wy];
    for b in 0..wy {
        for a in 0..wx {
            let n = (wj0 + b) * nx + wi0 + a;
            f[b * wx + a] = if wall_line() > 0.0 && co.near[n] {
                -(co.d[n] - level)
            } else if co.ok[n] {
                if live_wall() {
                    -(co.d[n] - level).min(wall[n] - live_wall_margin() * co.g)
                } else {
                    -(co.d[n] - level)
                }
            } else {
                f64::INFINITY
            };
        }
    }
    smooth_field(&mut f, wx, wy, k);
    let (ki0, kj0) = (i0.saturating_sub(k), j0.saturating_sub(k));
    let (ki1, kj1) = ((i1 + k + 1).min(nx), (j1 + k + 1).min(ny));
    for j in kj0..kj1 {
        for i in ki0..ki1 {
            w.gd[j * nx + i] = f[(j - wj0) * wx + (i - wi0)];
        }
    }
    true
}

/// Dev knob `MITCAD_ADAPTIVE_WALLLINE` (of r; 0 = off): the live field is the
/// material's offset only, and the wall is steered along by the area's
/// own edge, the two blended over this far where they meet (the field's
/// cells made a pass along a wall waver by half a cell, or keep two cells
/// off it).
fn wall_line() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_WALLLINE")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
    })
}

/// How far inside the area's edge the passes run along it (mm): the
/// checks of a step's middle need this much ([`Space::clear`]).
const WALL_IN: f64 = 0.02;

/// Dev knob `MITCAD_ADAPTIVE_WALLSTART` ("near,far,along,slot,along in it", of r; 0 = off): a
/// pass whose start is this near a wall starts on the wall's line itself,
/// where the tool just touches the material (from the grid's
/// cell it began up to two cells off the wall, each time another bit): no
/// farther off than `far`, and only where the pass runs along the wall
/// (`along`: the least of its way that goes along it, 1 = straight; less
/// where the wall across is nearer than `slot`: every front there runs from
/// wall to wall).
fn wall_start() -> [f64; 5] {
    static N: Once<[f64; 5]> = Once::new();
    *N.get_or_init(|| {
        let v = setting("MITCAD_ADAPTIVE_WALLSTART").unwrap_or_default();
        let mut n = v
            .split(',')
            .map(|v| v.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0));
        let mut next = |or: f64| n.next().flatten().unwrap_or(or);
        [next(0.0), next(1.5), next(0.8), next(3.0), next(0.5)]
    })
}

/// Where a pass that would start at `p` near a wall and go along `dir`
/// starts on the wall's line, and its direction along the wall there: the
/// place next to `p` along it where the tool just does not touch the
/// material. None where there is no wall near or no such place.
fn start_on_wall(
    sim: &Sim,
    space: &Space,
    p: [f64; 2],
    dir: [f64; 2],
    r: f64,
    slots_only: bool,
) -> Option<([f64; 2], [f64; 2])> {
    let (w, q, n) = space.area.nearest_edge(p)?;
    let [near, far, along, slot, in_slot] = wall_start();
    let narrow = (1..=8).any(|k| {
        let d = slot * r * f64::from(k) / 8.0;
        !space.area.contains([q[0] + n[0] * d, q[1] + n[1] * d])
    });
    if slots_only && !narrow {
        // (The clean-up's strokes along a wall in the open stay as found.)
        return None;
    }
    let along = if narrow { in_slot } else { along };
    // The wall's direction, the way the pass goes.
    let forth = |n: [f64; 2], d: [f64; 2]| {
        let t = [-n[1], n[0]];
        if t[0] * d[0] + t[1] * d[1] < 0.0 {
            [-t[0], -t[1]]
        } else {
            t
        }
    };
    let t0 = forth(n, dir);
    if w > near * r || t0[0] * dir[0] + t0[1] * dir[1] < along {
        return None;
    }
    let on = |q: [f64; 2], n: [f64; 2]| [q[0] + n[0] * WALL_IN, q[1] + n[1] * WALL_IN];
    let mut at = on(q, n);
    let mut t = t0;
    // From cleared ground on until the tool touches, or back out of it.
    let back = sim.material_within(at, r);
    let step = if back { -sim.hm } else { sim.hm };
    for _ in 0..(far * r / sim.hm).ceil() as usize {
        let (_, q, n) = space
            .area
            .nearest_edge([at[0] + t[0] * step, at[1] + t[1] * step])?;
        let next = on(q, n);
        if dist2(next, at) < 0.2 * sim.hm {
            // In a corner.
            return None;
        }
        let t_next = forth(n, t);
        match (back, sim.material_within(next, r)) {
            (true, false) => return space.area.contains(next).then_some((next, t_next)),
            (false, true) => return space.area.contains(at).then_some((at, t)),
            _ => {}
        }
        (at, t) = (next, t_next);
    }
    None
}

/// The way on at `p` (`WALLLINE`): along the front's level line (`front`:
/// the live field at a place and its slope), along the area's edge, or
/// blended where they meet; the edge alone where there is no front (the
/// clean-up). In the open, away from a wall, it is the way at the place
/// `ahead` of `p`: a step along the way at its middle keeps to a bend.
fn wall_heading(
    space: &Space,
    p: [f64; 2],
    ahead: [f64; 2],
    s: f64,
    front: impl Fn([f64; 2]) -> Option<(f64, [f64; 2])>,
    sign: f64,
    r: f64,
) -> Option<[f64; 2]> {
    let unit = |h: [f64; 2]| {
        let l = (h[0] * h[0] + h[1] * h[1]).sqrt();
        (l > 1e-9).then(|| [h[0] / l, h[1] / l])
    };
    let along = |m: [f64; 2]| [-sign * m[1], sign * m[0]];
    let of_front = |(here, m): (f64, [f64; 2])| {
        let t = along(m);
        let back = if even() > 0.0 { 2.0 } else { 1.0 };
        let k = (-back * here / r).clamp(-1.0, 1.0);
        [t[0] + k * m[0], t[1] + k * m[1]]
    };
    let on = [p[0] + ahead[0], p[1] + ahead[1]];
    let Some((w, q, n)) = space.area.nearest_edge(p) else {
        return front(on).and_then(|f| unit(of_front(f)));
    };
    // As far from the wall there, where the wall is no matter for the step.
    let there = w + ahead[0] * n[0] + ahead[1] * n[1];
    let (w, front) = if w.min(there) > 0.3 * r {
        (there, front(on))
    } else {
        (w, front(p))
    };
    let blend = wall_line() * r;
    let off = w - WALL_IN;
    // The front's share: the two fields (both rising towards what they keep
    // off) differ by more than the blend: the higher one alone.
    let share = front.map_or(0.0, |(here, _)| {
        (0.5 + 0.5 * (here + off) / blend).clamp(0.0, 1.0)
    });
    if share >= 1.0 {
        return front.and_then(|f| unit(of_front(f)));
    }
    // Towards the wall, and along it.
    let m = [-n[0], -n[1]];
    let t = along(m);
    let by_wall = if off.abs() < 0.1 * r {
        // On it: to the edge's line a step on (round a boss, so much more
        // inside that the step's middle keeps off it too).
        let on = [q[0] + t[0] * s, q[1] + t[1] * s];
        let (_, q2, n2) = space.area.nearest_edge(on)?;
        let bend = (n[0] * n2[1] - n[1] * n2[0]).atan2(n[0] * n2[0] + n[1] * n2[1]);
        let hollow = (q2[0] - q[0]) * n[0] + (q2[1] - q[1]) * n[1];
        let keep = WALL_IN
            + if hollow < 0.0 {
                s * bend.abs() / 8.0
            } else {
                0.0
            };
        let to = [q2[0] + n2[0] * keep, q2[1] + n2[1] * keep];
        unit([to[0] - p[0], to[1] - p[1]])?
    } else {
        // Onto it along an arc of a radius.
        let a = (1.0 - off.abs() / r).clamp(0.0, 1.0).acos() * off.signum();
        [
            t[0] * a.cos() + m[0] * a.sin(),
            t[1] * a.cos() + m[1] * a.sin(),
        ]
    };
    let Some(f) = front.filter(|_| share > 0.0).and_then(|(here, mf)| {
        // The blended line lies inside both.
        unit(of_front((here + blend * share * (1.0 - share), mf)))
    }) else {
        return Some(by_wall);
    };
    unit([
        by_wall[0] * (1.0 - share) + f[0] * share,
        by_wall[1] * (1.0 - share) + f[1] * share,
    ])
}

/// Dev knob `MITCAD_ADAPTIVE_LIVEWALL`: 0 = the live field is
/// the material's offset only, so a pass ends where its line meets the
/// wall (design L4) instead of running on along the wall; 1 (default for
/// now, v4) = the wall's line is part of the field.
fn live_wall() -> bool {
    static W: Once<bool> = Once::new();
    *W.get_or_init(|| setting("MITCAD_ADAPTIVE_LIVEWALL").map_or(true, |v| v != "0"))
}

/// Dev knob `MITCAD_ADAPTIVE_FRONTSTART` (fewer passes): in live mode
/// a pass starts where its front really begins, found up to this many mm
/// back along the material's edge from the start chosen (one that ends at
/// an island far off is cut as one long pass, not from where the last
/// started); off (0) by default.
fn front_start() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_FRONTSTART")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVEFRONT` (depth-first): in live mode
/// a start costs this many mm per mm it lies from the last long pass's
/// start (the front goes on where it is), 0 = off; 3 by
/// default.
fn live_front() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVEFRONT")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(3.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVEROOM` (of r): in live mode a start
/// with less room than this ahead along its front (a sliver at a wall) is
/// taken only when no other is left; 1 by default, 0 = off.
fn live_room() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVEROOM")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(1.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVEWALLM` (cells): how far inside the
/// area the live field's wall line runs; 2 by default.
fn live_wall_margin() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVEWALLM")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(2.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVELUMP`: in
/// live mode the fronts leave the slivers at the walls (starts with less
/// than `MITCAD_ADAPTIVE_LIVEROOM` ahead) as lumps, and when no front is left a
/// clean-up runs along the walls' line taking them all. On by default
/// with the live field; 0 = off.
fn live_lump() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_LIVELUMP").map_or(true, |v| v != "0"))
}

/// Dev knob `MITCAD_ADAPTIVE_CLEANM` (cells): how far inside the area
/// the clean-up's line runs; 0.5 by default.
fn clean_margin() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_CLEANM")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.5)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVESLIDE`: the fronts' steps that
/// would leave the area turn back along the wall, as the clean-up's (with
/// `MITCAD_ADAPTIVE_LIVEWALL=1` a ring goes on round an island); off by default.
fn live_slide() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_LIVESLIDE").is_ok_and(|v| v != "0" && !v.is_empty()))
}

/// Dev knob `MITCAD_ADAPTIVE_LIVECLOSE`: a live pass that comes back
/// to its own start ends there; on by default, 0 = off.
fn live_close() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_LIVECLOSE").map_or(true, |v| v != "0"))
}

/// Dev knob `MITCAD_ADAPTIVE_SPIRAL`: a live pass that comes back round to its
/// start does not end there: the material's distances and the field are
/// made again and it walks on, outwards, as one spiral.
fn spiral_on() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_SPIRAL").is_ok_and(|v| v != "0" && !v.is_empty()))
}

/// Dev knob `MITCAD_ADAPTIVE_THINBEST`: a pass is a sliver (left for the
/// clean-up) only where its best 1.5 r is one, not on its average.
fn thin_by_stretch() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_THINBEST").is_ok_and(|v| v != "0" && !v.is_empty()))
}

/// `MITCAD_ADAPTIVE_SPIRAL=2`: once a pass has turned half round, the field is
/// kept up with the cut every 2 r, always as it was one time before: made
/// at once per lap, the line jumped a whole width out there, an S-bend that
/// every lap outside it repeated; with the tool's own last cut in it, the
/// field's line bends round the tool.
fn spiral_trailing() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_SPIRAL").is_ok_and(|v| v == "2"))
}

/// How often on its way (of r, `MITCAD_ADAPTIVE_SPIRALR`) the field is made
/// again; by default only each time round (more often the cut itself
/// pulled the line about: the rectangle 4.35 m, not 3.67).
fn spiral_renew() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_SPIRALR")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v > 0.0)
            .unwrap_or(1e9)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVEPIECE`: after a
/// closed ring, a start costs this many mm per mm of the front piece it is
/// on (room ahead + behind, up to 100 r), so the first broken ring is cut
/// from its shortest piece; 0 (off) by default: on the 2-boss part the
/// first broken ring has no short piece (d2/d3 worse).
fn live_piece() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVEPIECE")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_SPLITLONG=<radii>` (0 = off): where a front came
/// onto an island and is in two (a pass much shorter than the one before
/// it, from the same place), the longer piece goes on first where it is at
/// least so long: round the island, so that the two meet at the short
/// piece. The short one first left the long one for last, and its passes
/// waved about the point left where they met.
fn split_long() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_SPLITLONG")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v > 0.0)
            .unwrap_or(0.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_WEB=<radians>` (off when unset: how far ahead of
/// straight beside the tool the rib is looked for; less load where the
/// path breaks through behind an island): where what is left between the
/// tool and ground already cut is less than two cuts thick, half of it is
/// taken, so that both cuts are light and no thin rib stands; all of it
/// once it is under [`WEB_ALL`] of a cut.
fn web() -> Option<f64> {
    static N: Once<Option<f64>> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_WEB")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| (0.0..=1.5).contains(v))
    })
}

/// The rib's thickness (of a cut) taken whole.
const WEB_ALL: f64 = 0.6;

/// How thick the material beside the tool at `p` going along `dir` is
/// before ground already cut, under two cuts (`2 e`); none where it goes on
/// or ends at the pocket's edge (`whole`: the cells of the stock as it was).
fn rib(sim: &Sim, whole: &[bool], p: [f64; 2], dir: [f64; 2], sign: f64, e: f64) -> Option<f64> {
    let (r, h) = (sim.radius, sim.hm);
    let cell = |s: f64, d: [f64; 2]| -> Option<usize> {
        let i = ((p[0] + d[0] * s - sim.x0) / h).floor();
        let j = ((p[1] + d[1] * s - sim.y0) / h).floor();
        (i >= 0.0 && j >= 0.0 && (i as usize) < sim.nx && (j as usize) < sim.ny)
            .then(|| j as usize * sim.nx + i as usize)
    };
    let mut least: Option<f64> = None;
    let most = web().unwrap_or(0.0);
    for ahead in [0.0, 0.5 * most, most] {
        let d = rotate(dir, sign * (std::f64::consts::FRAC_PI_2 - ahead));
        let has = |s: f64| cell(s, d).is_some_and(|n| sim.mat[n]);
        let mut s0 = 0.3 * r;
        while s0 <= r + 0.1 * e && !has(s0) {
            s0 += h;
        }
        if s0 > r + 0.1 * e {
            continue;
        }
        let mut s1 = s0 + h;
        while s1 < s0 + 2.0 * e && has(s1) {
            s1 += h;
        }
        if s1 >= s0 + 2.0 * e {
            continue;
        }
        // Cut ground behind it (a few cells of it), not the edge.
        let cut =
            (0..4).all(|k| cell(s1 + k as f64 * h, d).is_some_and(|n| whole[n] && !sim.mat[n]));
        if cut {
            least = Some(least.map_or(s1 - s0, |v| v.min(s1 - s0)));
        }
    }
    least
}

/// Dev knob `MITCAD_ADAPTIVE_LIVETHIN`: a front's pass under 6 r long
/// that cuts less than this share of a full step along it is left as a
/// lump for the clean-up as well; 0.3 by default, 0 = off.
fn live_thin() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVETHIN")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.3)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVEBIAS` (cells): the live line's level
/// raised by this many coarse cells (the distances are measured from the
/// cells' middles, so a line at the level sat about half a cell deeper);
/// 0 by default (as before).
fn live_bias() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVEBIAS")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite())
            .unwrap_or(0.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVESIGNED`: the live field from a signed
/// distance (see [`live_field`]); off by default.
fn live_signed() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVESIGNED").is_ok_and(|v| v != "0" && !v.is_empty())
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVECAP`: live steps capped at the load
/// and its allowance; on by default, 0 = off.
fn live_cap() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_LIVECAP").map_or(true, |v| v != "0"))
}

/// The live line's depth: the step's, never deeper than 0.97 of
/// the load and its allowance (`MITCAD_ADAPTIVE_LIVECAP`), nor on an even
/// line than a little less than a step may take.
fn live_depth(space: &Space) -> f64 {
    if live_cap() {
        let share = if even() > 0.0 {
            live_cap_share() - EVEN_SPARE
        } else {
            0.97
        };
        space.e.min(share * space.most)
    } else {
        space.e
    }
}

/// Dev knob `MITCAD_ADAPTIVE_LIVECAPF`: the share of the load and its
/// allowance a live step may take; 0.99 by default.
fn live_cap_share() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVECAPF")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v > 0.0)
            .unwrap_or(0.99)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_RECHECK=<tries>` (0 = off): each finished pass (its
/// arcs fitted, the way to it) is measured as the whole path is in the
/// end, on a material of its own, and where it is over the limit walked
/// again up to that many times, taking less round those spots only (a
/// spot a degree over had the whole pocket planned again).
fn recheck() -> usize {
    static N: Once<usize> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_RECHECK")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    })
}

/// The finished runs' own material (`MITCAD_ADAPTIVE_RECHECK`): each fed onto
/// it as [`simulate`] will, one after the other.
struct Exact {
    sim: Sim,
    pos: Option<[f64; 3]>,
    /// The limit (degrees).
    allowed: f64,
}

impl Exact {
    /// Feeds `path` (at the floor, from where the tool is).
    fn along(&mut self, path: &Path, floor: &Floor) {
        let Some(at) = self.pos else { return };
        let mut b = PathBuilder::starting_at(at);
        path.cut(&mut b, floor.z, floor.z, floor.cuts.cutting.feed);
        self.pos = self.sim.feed_all(self.pos, &b.finish().moves);
    }

    /// Feeds `run`; the spots where it went over the limit (each half a
    /// radius from the others) and the most it cut there.
    fn run(&mut self, run: &Run, entered: bool, floor: &Floor) -> Vec<([f64; 2], f64)> {
        let from = self.sim.trace.len();
        self.pos = simulate(
            &mut self.sim,
            std::slice::from_ref(run),
            self.pos,
            entered,
            floor,
        );
        let mut spots: Vec<([f64; 2], f64)> = Vec::new();
        for &(p, v, _) in &self.sim.trace[from..] {
            if v <= self.allowed {
                continue;
            }
            match spots
                .iter_mut()
                .find(|q| dist2(q.0, p) < 0.5 * self.sim.radius)
            {
                Some(q) => q.1 = q.1.max(v),
                None => spots.push((p, v)),
            }
        }
        spots
    }
}

/// Dev knob `MITCAD_ADAPTIVE_LIVECLOSER` (of r): how near its 2 r mark
/// a ring must come back to end there; 0.6 by default.
fn live_close_r() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVECLOSER")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v > 0.0)
            .unwrap_or(0.6)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVEIDLEFAR` (of r): how far a live pass
/// that has gone 8 r may go cutting nothing (to close its ring); 0 = off by
/// default (15: more rings close but the 2-boss got longer, 8.6-9.9 m).
fn live_idle_far() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVEIDLEFAR")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVERETURN` (links): straight one-way
/// returns (see `straight_back` in [`walk_part`]); off by default.
fn live_return() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVERETURN").is_ok_and(|v| v != "0" && !v.is_empty())
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVEARC` (links): the one-way returns
/// ([`live_return`]) with smooth ends, an arc off the cut and an arc onto
/// the next (a Dubins way) where it fits; off by default.
fn live_arc() -> u32 {
    static L: Once<u32> = Once::new();
    *L.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVEARC")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_ARCTILT` (radians, 0 = off): how far off the cut's
/// own direction [`live_arc`]'s arcs may leave and meet it where they do
/// not fit otherwise.
fn arc_tilt() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_ARCTILT")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| (0.0..=0.78).contains(v))
            .unwrap_or(0.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_LIVESTEPIN` (links): with the straight
/// returns, a short way that cuts within the limit is taken straight too;
/// off by default.
fn live_step_in() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVESTEPIN").is_ok_and(|v| v != "0" && !v.is_empty())
    })
}

/// Where a walk spent its time (dev knob `MITCAD_ADAPTIVE_TIMES`):
/// printed when the walk ends.
#[derive(Default)]
struct WalkTimes {
    t: [f64; 7],
    passes: usize,
    started: Option<std::time::Instant>,
    setup: f64,
    fit: f64,
    iters: usize,
    search_all: f64,
    exit_link: usize,
    exit_after: usize,
    outside: f64,
    grid: (usize, usize),
    choose: f64,
    lifts: usize,
    choose_lift: f64,
    cands: f64,
    popped: usize,
    cells: usize,
    sub: [f64; 3],
    guessed: usize,
    check: f64,
    again: usize,
    searches_kept: usize,
}

impl Drop for WalkTimes {
    fn drop(&mut self) {
        if asked("MITCAD_ADAPTIVE_TIMES") && self.passes > 0 {
            let t = self.t;
            let (lw, lc) = LINK_T.with(|c| c.replace((0.0, 0.0)));
            if room_check() {
                eprintln!("room cache: {} stale", ROOM_MISS.with(|c| c.replace(0)));
            }
            eprintln!("link_down: way searches {lw:.1}s, load checks {lc:.1}s");
            eprintln!(
                "walk times: total {:.1}s, setup {:.1}s, start search {:.1}s (ways_from {:.1}s), lead+link {:.1}s, steps {:.1}s, after-walk {:.1}s, refresh+distances {:.1}s, live field {:.1}s, out+fit {:.1}s; {} passes tried; all {} start searches {:.1}s; left at the link {}, undone after the walk {}; way_from_outside {:.1}s; grid {:?}; link choice {:.1}s, lifted {} ({:.1}s); start costs {:.1}s; searched {:.0} % of the cells; link parts: smooth from cut {:.1}s, smooth from lead-out {:.1}s, way round {:.1}s; lumps guessed {}; rechecks {:.1}s, passes walked again {}, searches gone on with {}",
                self.started.map_or(0.0, |s| s.elapsed().as_secs_f64()),
                self.setup,
                t[1],
                t[0],
                t[2],
                t[3],
                t[4],
                t[5],
                t[6],
                self.fit,
                self.passes,
                self.iters,
                self.search_all,
                self.exit_link,
                self.exit_after,
                self.outside,
                self.grid,
                self.choose,
                self.lifts,
                self.choose_lift,
                self.cands,
                100.0 * self.popped as f64 / self.cells.max(1) as f64,
                self.sub[0],
                self.sub[1],
                self.sub[2],
                self.guessed,
                self.check,
                self.again,
                self.searches_kept
            );
        }
    }
}

/// Dev knob `MITCAD_ADAPTIVE_KEEPLEFT`: a start left at the link (no
/// way in) stays left until a pass changes the material within
/// `MITCAD_ADAPTIVE_KEEPLEFTM` radii (4) of it; off by default.
fn keep_left() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_KEEPLEFT").is_ok_and(|v| v != "0" && !v.is_empty()))
}

/// Dev knob `MITCAD_ADAPTIVE_KEEPLEFTD`: a left start comes back only
/// where its own distance to the material changed (not the pass's box,
/// which for a ring is the whole part); off by default.
fn keep_left_by_d() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_KEEPLEFTD").is_ok_and(|v| v != "0" && !v.is_empty()))
}

fn keep_left_margin() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_KEEPLEFTM")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(4.0)
    })
}

/// Marks the cell (`i`, `j`) and those round it (as [`bury`]) as left.
fn mark_left(co: &Coarse, left: &mut [bool], i: i64, j: i64) {
    // `MITCAD_ADAPTIVE_LEFTR` (of r): a wider ring of cells.
    let k = setting("MITCAD_ADAPTIVE_LEFTR")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        // (The coarse cell is r / 10.)
        .map_or(2, |f| (f * 10.0).round().max(2.0) as i64);
    for dj in -k..=k {
        for di in -k..=k {
            if k > 2 && di * di + dj * dj > k * k {
                continue;
            }
            let (a, b) = (i + di, j + dj);
            if a >= 0 && b >= 0 && (a as usize) < co.nx && (b as usize) < co.ny {
                left[b as usize * co.nx + a as usize] = true;
            }
        }
    }
}

/// A start's costs beyond its way there (see the start search in
/// [`walk_part`]), added to it in this order.
struct StartTerms {
    room: f64,
    behind: f64,
    wave: Option<f64>,
    dir: Option<f64>,
    live: Option<[f64; 3]>,
}

impl StartTerms {
    fn total(&self, way: f64) -> f64 {
        let mut c = way + self.room;
        c += self.behind;
        if let Some(w) = self.wave {
            c += w;
        }
        if let Some(d) = self.dir {
            c += d;
        }
        if let Some([a, b, p]) = self.live {
            c = c + a + b + p;
        }
        c
    }
}

/// Dev knob `MITCAD_ADAPTIVE_LOCALD` (on; "0" off): the distances made
/// again only in the rows whose material changed and the columns those
/// change (the same numbers).
fn local_d() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_LOCALD").map_or(true, |v| v != "0"))
}

fn lump_pre() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LUMPPRE")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
    })
}

thread_local! {
    /// `MITCAD_ADAPTIVE_ROOMCHECK`: cached rooms found stale.
    static ROOM_MISS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn room_check() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| asked("MITCAD_ADAPTIVE_ROOMCHECK"))
}

/// Dev knob `MITCAD_ADAPTIVE_ROOMCACHE` (on; "0" off): the starts'
/// rooms kept between searches (the same numbers).
fn room_cache_on() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_ROOMCACHE").map_or(true, |v| v != "0"))
}

/// Dev knob `MITCAD_ADAPTIVE_COMPS` (on; "0" off): a way to a cell in
/// another piece of ground is known to be none without the search.
fn comps_on() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_COMPS").map_or(true, |v| v != "0"))
}

/// The clean-up's field: rising towards the area's edge, its
/// level 0 on the walls' line (`MITCAD_ADAPTIVE_LIVEWALLM` cells in).
fn wall_field(co: &Coarse, wall: &[f64]) -> Wave {
    let mut gd: Vec<f64> = (0..co.d.len())
        .map(|n| {
            if co.ok[n] {
                -(wall[n] - clean_margin() * co.g)
            } else {
                f64::INFINITY
            }
        })
        .collect();
    smooth_field(&mut gd, co.nx, co.ny, live_smoothing());
    Wave { gd }
}

/// Dev knob `MITCAD_ADAPTIVE_LIVEIDLE` (of r): how far a live pass
/// may go cutting nothing (along a wall the last ring cleared) before it
/// ends; 4 by default (the walk's own: 1).
fn live_idle() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LIVEIDLE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(4.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_WALLEND`: how near the wall ahead (of
/// the tool's radius) a wave pass runs straight on along its front taking
/// whatever is left; 0 = off, the default (at 1.5 a
/// part cut one way got slower, with no fewer teeth).
fn wall_end() -> f64 {
    static W: Once<f64> = Once::new();
    *W.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_WALLEND")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_SMOOTHF`: passes of a 3 x 3 average over
/// the wave's field (finite cells only), rounding the 16-sided fronts the
/// grid's distance gives (faceted arcs with kinks); 0 = off, 40 by default.
fn field_smoothing() -> usize {
    static N: Once<usize> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_SMOOTHF")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(40)
    })
}

/// `n` passes of a 3 x 3 average over the finite cells of `f`.
fn smooth_field(f: &mut [f64], nx: usize, ny: usize, n: usize) {
    let mut src = vec![0.0; f.len()];
    // A cell by those of its neighbours that are there and finite.
    let one = |src: &[f64], i: usize, j: usize| -> f64 {
        let c = j * nx + i;
        if !src[c].is_finite() {
            return src[c];
        }
        let (mut s, mut w) = (0.0, 0.0);
        for b in j.saturating_sub(1)..(j + 2).min(ny) {
            for a in i.saturating_sub(1)..(i + 2).min(nx) {
                let v = src[b * nx + a];
                if v.is_finite() {
                    s += v;
                    w += 1.0;
                }
            }
        }
        s / w
    };
    for _ in 0..n {
        src.copy_from_slice(f);
        for j in 0..ny {
            let out = &mut f[j * nx..(j + 1) * nx];
            if j == 0 || j + 1 == ny || nx < 3 {
                for (i, o) in out.iter_mut().enumerate() {
                    *o = one(&src, i, j);
                }
                continue;
            }
            // Inside: all nine at once, and again one by one where one of
            // them is not finite.
            let row = |b: usize| &src[b * nx..(b + 1) * nx];
            let (up, on, down) = (row(j - 1), row(j), row(j + 1));
            let nine = up.windows(3).zip(on.windows(3)).zip(down.windows(3));
            for (o, ((u, c), d)) in out[1..nx - 1].iter_mut().zip(nine) {
                *o = (0.0 + u[0] + u[1] + u[2] + c[0] + c[1] + c[2] + d[0] + d[1] + d[2]) / 9.0;
            }
            #[allow(clippy::needless_range_loop)]
            for i in 1..nx - 1 {
                if !out[i].is_finite() {
                    out[i] = one(&src, i, j);
                }
            }
            out[0] = one(&src, 0, j);
            out[nx - 1] = one(&src, nx - 1, j);
        }
    }
}

/// Dev knob `MITCAD_ADAPTIVE_LEVELSTEP`: wave arcs step a depth on
/// from the last long arc's level; on unless 0.
fn level_step() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_LEVELSTEP").map_or(true, |v| v != "0"))
}

/// Dev knobs `MITCAD_ADAPTIVE_TRAIL` (mm per mm, 0 = off, 1 by default; Both
/// Ways `MITCAD_ADAPTIVE_TRAIL_BW`, 0.5) and `MITCAD_ADAPTIVE_TRAILW` (radii, 2 by
/// default).
fn trail_bw() -> f64 {
    static T: Once<f64> = Once::new();
    *T.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_TRAIL_BW")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.5)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_WAVE_BW`: Both Ways' least a preferred
/// step takes (of the depth), 0.25 by default (one way: the
/// `MITCAD_ADAPTIVE_WAVE` value).
fn wave_bw() -> f64 {
    static W: Once<f64> = Once::new();
    *W.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_WAVE_BW")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(0.25)
    })
}

fn trail() -> (f64, f64) {
    static T: Once<(f64, f64)> = Once::new();
    *T.get_or_init(|| {
        let get = |n: &str, d: f64| {
            setting(n)
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(d)
        };
        (
            get("MITCAD_ADAPTIVE_TRAIL", 1.0),
            get("MITCAD_ADAPTIVE_TRAILW", 2.0),
        )
    })
}

/// Dev knob `MITCAD_ADAPTIVE_MINR`: the tightest a wave pass turns
/// per step, of the tool's radius (0 = off; 0.5 by default, one way).
fn wave_min_r() -> f64 {
    static M: Once<f64> = Once::new();
    *M.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_MINR")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.5)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_PSMOOTH`: rounds of smoothing a one-way
/// wave pass's walked points get afterwards (0 = off; 3 by default: more
/// leaves slivers that take many small passes); Both Ways
/// `MITCAD_ADAPTIVE_PSMOOTH_BW` (0 by default: no fewer sharp turns there).
fn pass_smoothing() -> usize {
    static N: Once<usize> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_PSMOOTH")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(3)
    })
}

fn pass_smoothing_bw() -> usize {
    static N: Once<usize> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_PSMOOTH_BW")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_TRACE`: each pass's start, link and end on
/// stderr.
fn trace() -> bool {
    static T: Once<bool> = Once::new();
    *T.get_or_init(|| asked("MITCAD_ADAPTIVE_TRACE"))
}

/// The geodesic distance (mm) inside the cells `ok` from the cells
/// `seeds`: Dijkstra over 16 neighbours (straight, diagonal and knight's
/// moves, the cells passed over `ok` too), within ~3 % of the true
/// distance. Infinite where it cannot be reached.
fn geodesic(ok: &[bool], seeds: &[usize], nx: usize, ny: usize, g: f64) -> Vec<f64> {
    let mut dist = vec![f64::INFINITY; nx * ny];
    let mut heap = BinaryHeap::new();
    for &s in seeds {
        dist[s] = 0.0;
        heap.push(Reverse((ordered(0.0), s)));
    }
    // (di, dj, the cells passed over).
    const MOVES: [(i64, i64); 16] = [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (1, -1),
        (-1, 1),
        (-1, -1),
        (2, 1),
        (2, -1),
        (-2, 1),
        (-2, -1),
        (1, 2),
        (-1, 2),
        (1, -2),
        (-1, -2),
    ];
    let at = |i: i64, j: i64| -> Option<usize> {
        (i >= 0 && j >= 0 && (i as usize) < nx && (j as usize) < ny)
            .then(|| j as usize * nx + i as usize)
            .filter(|&m| ok[m])
    };
    while let Some(Reverse((k, n))) = heap.pop() {
        let dn = f64::from_bits(k);
        if dn > dist[n] {
            continue;
        }
        let (i, j) = ((n % nx) as i64, (n / nx) as i64);
        for &(di, dj) in &MOVES {
            let Some(m) = at(i + di, j + dj) else {
                continue;
            };
            // The cells the move passes over.
            let passed = match (di.abs(), dj.abs()) {
                (1, 1) => [at(i + di, j), at(i, j + dj)],
                (2, 1) => [at(i + di / 2, j), at(i + di / 2, j + dj)],
                (1, 2) => [at(i, j + dj / 2), at(i + di, j + dj / 2)],
                _ => [Some(m), Some(m)],
            };
            if passed.iter().any(Option::is_none) {
                continue;
            }
            let dm = dn + g * ((di * di + dj * dj) as f64).sqrt();
            if dm < dist[m] {
                dist[m] = dm;
                heap.push(Reverse((ordered(dm), m)));
            }
        }
    }
    dist
}

/// The wave's field over the walk's coarse grid.
struct Wave {
    gd: Vec<f64>,
}

impl Wave {
    /// The field at `p` (bilinear between the cells' middles that have
    /// it), `None` where none of the four has it.
    fn level(&self, co: &Coarse, p: [f64; 2]) -> Option<f64> {
        let fx = (p[0] - co.x0) / co.g - 0.5;
        let fy = (p[1] - co.y0) / co.g - 0.5;
        let (i0, j0) = (fx.floor() as i64, fy.floor() as i64);
        let (tx, ty) = (fx - i0 as f64, fy - j0 as f64);
        let mut sum = 0.0;
        let mut wsum = 0.0;
        for (di, dj, w) in [
            (0, 0, (1.0 - tx) * (1.0 - ty)),
            (1, 0, tx * (1.0 - ty)),
            (0, 1, (1.0 - tx) * ty),
            (1, 1, tx * ty),
        ] {
            let (i, j) = (i0 + di, j0 + dj);
            if i >= 0 && j >= 0 && (i as usize) < co.nx && (j as usize) < co.ny {
                let v = self.gd[j as usize * co.nx + i as usize];
                if v.is_finite() {
                    sum += w * v;
                    wsum += w;
                }
            }
        }
        (wsum > 1e-9).then(|| sum / wsum)
    }

    /// The field at `p` and its slope there (unit, towards farther from
    /// the start), from the field a cell either side (one side where the
    /// other has none).
    fn at(&self, co: &Coarse, p: [f64; 2]) -> Option<(f64, [f64; 2])> {
        let c = self.level(co, p)?;
        let g = co.g;
        let diff = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => (a - b) / (2.0 * g),
            (Some(a), None) => (a - c) / g,
            (None, Some(b)) => (c - b) / g,
            (None, None) => 0.0,
        };
        let grad = [
            diff(
                self.level(co, [p[0] + g, p[1]]),
                self.level(co, [p[0] - g, p[1]]),
            ),
            diff(
                self.level(co, [p[0], p[1] + g]),
                self.level(co, [p[0], p[1] - g]),
            ),
        ];
        let gl = (grad[0] * grad[0] + grad[1] * grad[1]).sqrt();
        (gl > 1e-9).then(|| (c, [grad[0] / gl, grad[1] / gl]))
    }

    /// The highest field along the material's edge from cell `n` in the
    /// cutting direction (`sign`: 1 climb), up to `most` mm (as
    /// [`Coarse::room_ahead`] walks it).
    fn front_level(&self, co: &Coarse, n: usize, sign: f64, most: f64) -> f64 {
        let d0 = co.d[n];
        let mut p = co.pos(n);
        let mut c = n;
        let mut len = 0.0;
        let mut top = f64::NEG_INFINITY;
        while len < most {
            let Some(m) = co.to_material(c) else { break };
            let t = [-sign * m[1], sign * m[0]];
            let pull = 0.5 * (co.d[c] - d0);
            p = [
                p[0] + t[0] * co.g + m[0] * pull,
                p[1] + t[1] * co.g + m[1] * pull,
            ];
            match co.cell(p) {
                Some(q) if co.ok[q] && co.d[q] < d0 + 3.0 * co.g => c = q,
                _ => break,
            }
            if self.gd[c].is_finite() {
                top = top.max(self.gd[c]);
            }
            len += co.g;
        }
        top
    }

    /// The way a pass at `p` on the front `level` prefers: along the front
    /// (the material, farther from the start, on the right climbing: `sign`
    /// 1), steered back onto `level` (up to 45 degrees a radius off it).
    fn heading(&self, co: &Coarse, p: [f64; 2], level: f64, sign: f64, r: f64) -> Option<[f64; 2]> {
        let (here, m) = self.at(co, p)?;
        let t = [-sign * m[1], sign * m[0]];
        let k = ((level - here) / r).clamp(-1.0, 1.0);
        let h = [t[0] + k * m[0], t[1] + k * m[1]];
        let l = (h[0] * h[0] + h[1] * h[1]).sqrt();
        Some([h[0] / l, h[1] / l])
    }
}

/// Both Ways' (`MITCAD_ADAPTIVE_MINR_BW`, 0 = off by default).
fn wave_min_r_bw() -> f64 {
    static M: Once<f64> = Once::new();
    *M.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_MINR_BW")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
    })
}

/// Whether a tool at `p` going along `d` can still turn off a wall ahead
/// at `radius`: somewhere along the quarter turn from there (turning by
/// `rot`, 1 counter-clockwise), within where its center may go, the way
/// straight on is clear for `radius` (or the whole quarter turn is clear).
fn can_bend(space: &Space, p: [f64; 2], d: [f64; 2], rot: f64, radius: f64) -> bool {
    let quarter = std::f64::consts::FRAC_PI_2;
    let da = quarter / 6.0;
    let clear = |a: [f64; 2], b: [f64; 2], step: f64| {
        space.area.contains(b) && space.clear(a, b, space.wall, step)
    };
    let (mut p, mut d) = (p, d);
    for k in 0..=6 {
        let ahead = [p[0] + d[0] * radius, p[1] + d[1] * radius];
        if clear(p, ahead, radius / 4.0) {
            return true;
        }
        if k == 6 {
            break;
        }
        let dc = rotate(d, rot * da / 2.0);
        let len = 2.0 * radius * (da / 2.0).sin();
        let q = [p[0] + dc[0] * len, p[1] + dc[1] * len];
        if !clear(p, q, len.max(1e-6)) {
            return false;
        }
        d = rotate(d, rot * da);
        p = q;
    }
    true
}

/// The step `st` from `p` (going along `dir`, `s` long), or in its
/// place one turning away from the material at `radius` where `st` would
/// leave no room to bend away from a wall ahead at that radius (the
/// quarter turn away from `st`'s end leaves the area, and so does the way
/// straight on), as long as the turn away gives that room back. Turning
/// away from the material only takes less: the step is still measured and
/// kept within the limit (else `st`). `sign`: 1 where the material is on
/// the right (climb), a turn away from it then counter-clockwise.
#[allow(clippy::too_many_arguments)]
fn bend_before_wall(
    sim: &Sim,
    space: &Space,
    p: [f64; 2],
    dir: [f64; 2],
    s: f64,
    st: Step,
    radius: f64,
    sign: f64,
    bent: bool,
) -> Step {
    let rate = s / radius;
    // Just bent: back towards the material no faster than the bend (it
    // takes less so, never more).
    if bent && st.turn > rate {
        let d = rotate(dir, -sign * rate);
        let q = [p[0] + d[0] * s, p[1] + d[1] * s];
        if space.area.contains(q) && space.clear(p, q, space.wall, s / 2.0) {
            let (all, left) = sweep(sim, p, q);
            let wrong = if space.climb { left } else { all - left };
            if !(all > 0.0 && wrong > 0.51 * all) && all <= st.area {
                return Step {
                    to: q,
                    dir: d,
                    turn: rate,
                    area: all,
                };
            }
        }
        return st;
    }
    // Already turning away as fast (the step search's own turn).
    let light = setting("MITCAD_ADAPTIVE_BENDLOAD")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(f64::INFINITY);
    if st.area > light * space.e * s {
        return st;
    }
    if st.turn <= -rate || can_bend(space, st.to, st.dir, sign, radius) {
        return st;
    }
    // Room beside it to bend into (not a slot as narrow as the bend).
    let side = rotate(st.dir, sign * std::f64::consts::FRAC_PI_2);
    let beside = [st.to[0] + side[0] * radius, st.to[1] + side[1] * radius];
    if !space.area.contains(beside)
        || !way_clear(
            space.edges,
            space.wall,
            space.round,
            st.to,
            beside,
            radius / 4.0,
        )
    {
        return st;
    }
    let d = rotate(dir, sign * rate);
    let q = [p[0] + d[0] * s, p[1] + d[1] * s];
    if !space.area.contains(q) || !space.clear(p, q, space.wall, s / 2.0) {
        return st;
    }
    let (all, left) = sweep(sim, p, q);
    let wrong = if space.climb { left } else { all - left };
    if all > 0.0 && wrong > 0.51 * all || all > st.area.max(3.0 * sim.hm * sim.hm) {
        return st;
    }
    Step {
        to: q,
        dir: d,
        turn: -rate,
        area: all,
    }
}

/// Where a new helix goes into material a walk could not reach (behind a
/// gap narrower than a pass across it), with its radius: the node of
/// `part` farthest from the ground cleared (`to_cleared`, the way through
/// the part) at which a helix of the entry's radius `want` fits, else the
/// farthest with one at least half the part's first helix (`first`) and
/// `min` across; `room_at` the room the tool's center has from the walls
/// there. None where no such helix fits farther than a pass from the
/// cleared ground.
#[allow(clippy::too_many_arguments)]
pub(super) fn way_in(
    grid: &Grid,
    part: usize,
    to_cleared: &[f64],
    room_at: impl Fn([f64; 2]) -> f64,
    r: f64,
    want: f64,
    first: f64,
    min: f64,
) -> Option<([f64; 2], f64)> {
    (0..grid.comp.len())
        .filter(|&n| grid.comp[n] == part && to_cleared[n].is_finite())
        .filter_map(|n| {
            let p = grid.pos(n);
            let hr = want.min(room_at(p) * 0.9);
            let fits = to_cleared[n] > 2.0 * r + hr && hr >= 0.5 * first && 2.0 * hr >= min - 1e-9;
            // A whole helix before a smaller one, then the farthest.
            let whole = hr >= 0.9 * first;
            fits.then_some((p, hr, (whole, to_cleared[n])))
        })
        .max_by(|a, b| a.2.0.cmp(&b.2.0).then(a.2.1.total_cmp(&b.2.1)))
        .map(|(p, hr, _)| (p, hr))
}

/// Finds the step from `p` going along `dir`: the turn (towards the
/// material positive) at which a step `s` long removes the depth `e` per
/// length (within a few percent), a step cutting mostly on the wrong side
/// for the direction counted as too little; within the area. `None` where
/// no step cuts (the pass ends) or the least a step can take is over
/// twice the depth.
#[allow(clippy::too_many_arguments)]
fn next_step(
    sim: &Sim,
    space: &Space,
    p: [f64; 2],
    dir: [f64; 2],
    s: f64,
    guess: f64,
    cap: f64,
    prefer: Option<([f64; 2], f64, f64)>,
) -> Option<Step> {
    // The most a step may take per length: within the limit, and within
    // what the stretch of a radius behind it leaves (`cap`, mm²).
    let lim = (space.e * (1.0 + over())).min(cap / s).max(0.0);
    let e = space.e.min(lim / 1.05);
    // Climb: the material on the right (a turn towards it is clockwise).
    let sign = if space.climb { -1.0 } else { 1.0 };
    let at = |turn: f64| {
        let d = rotate(dir, sign * turn);
        let q = [p[0] + d[0] * s, p[1] + d[1] * s];
        let (all, left) = sweep(sim, p, q);
        let wrong = if space.climb { left } else { all - left };
        // Mostly on the wrong side: never taken, and as if too little for
        // the search (turn more in).
        let wrong = all > 0.0 && wrong > 0.51 * all;
        let err = if wrong { -e } else { all / s - e };
        (q, d, all, err, wrong)
    };
    let tol = 0.05 * e;
    let mut sr = Search::default();
    // On the wave, no tighter than `MITCAD_ADAPTIVE_MINR` of the
    // tool's radius per step (0 = as before); where the load needs more
    // the step is not found and the pass ends.
    let cap_turn = match prefer {
        Some((_, _, min_r)) if min_r > 0.0 => (s / (min_r * sim.radius)).min(MAX_TURN),
        _ => MAX_TURN,
    };
    let mt = cap_turn;
    let guess = guess.clamp(-mt, cap_turn);
    let (_, _, a, err, w) = at(guess);
    sr.add(guess, err, a, tol, w);
    if err.abs() > tol {
        let far = if err > 0.0 { -mt } else { cap_turn };
        let (_, _, a, err2, w) = at(far);
        sr.add(far, err2, a, tol, w);
        for _ in 0..14 {
            let (Some(l), Some(h)) = (sr.lo, sr.hi) else {
                break;
            };
            if sr.best.is_some_and(|b| b.1.abs() <= tol) || (h.0 - l.0).abs() < 1e-4 {
                break;
            }
            // Between the closest under and the closest over: the secant,
            // kept off the ends.
            let w = (-l.1 / (h.1 - l.1)).clamp(0.1, 0.9);
            let turn = l.0 + (h.0 - l.0) * w;
            let (_, _, a, err, w) = at(turn);
            sr.add(turn, err, a, tol, w);
        }
    }
    let (any, best, hi) = (sr.any, sr.best, sr.hi);
    if !any {
        return None;
    }
    // The best within the depth; else the least over it, by no more than
    // the room under the limit; else (all under it) the most.
    let turn = match (best, hi, sr.most) {
        (Some(b), _, _) => b.0,
        (None, Some(h), _) if h.1 <= lim - e => h.0,
        (None, None, Some((t, _))) => t,
        _ => {
            return None;
        }
    };
    let (mut q, mut d, mut area, err0, wrong) = at(turn);
    if wrong {
        return None;
    }
    // The wave: the preferred way where it takes between `low`
    // of the depth and the limit, else the turn nearest it between there
    // and the load's (the load's own turn kept where none is).
    let mut turn = turn;
    if let Some((h, low, _)) = prefer {
        let cross = dir[0] * h[1] - dir[1] * h[0];
        let dot = dir[0] * h[0] + dir[1] * h[1];
        let want = (sign * cross.atan2(dot)).clamp(-mt, cap_turn);
        // With the wall close ahead along the front, the arc runs
        // on into it taking whatever is left (the arc ends at the
        // wall), not turned along the wall to keep the depth (the teeth).
        let reach = wall_end() * sim.radius;
        let near_wall = reach > 0.0
            && (1..=16).any(|k| {
                let t = reach * k as f64 / 16.0;
                !space.area.contains([p[0] + h[0] * t, p[1] + h[1] * t])
            });
        let floor_err = if near_wall {
            -e + 1e-9
        } else {
            (-(1.0 - low) * e).min(err0)
        };
        let good = |t: f64| {
            let (q, d, a, err, w) = at(t);
            (!w && a > 0.0 && err <= lim - e && err >= floor_err).then_some((q, d, a))
        };
        if let Some((q2, d2, a2)) = good(want) {
            (q, d, area, turn) = (q2, d2, a2, want);
        } else {
            // Between the load's turn (good) and the wanted one (not).
            let (mut ok_t, mut bad_t) = (turn, want);
            let mut found = None;
            for _ in 0..6 {
                let mid = 0.5 * (ok_t + bad_t);
                match good(mid) {
                    Some(v) => {
                        found = Some((mid, v));
                        ok_t = mid;
                    }
                    None => bad_t = mid,
                }
            }
            if let Some((t2, (q2, d2, a2))) = found {
                (q, d, area, turn) = (q2, d2, a2, t2);
            }
        }
    }
    // Out of the area: turned away from the material until back in (along
    // the area's edge), whatever it then takes within the limit.
    let mut t = turn;
    let mut k = 0;
    // The whole step keeps the tool off the walls (its ends in the area
    // are not enough where the area's edge is round, at an outside
    // corner, and the area's margin is small at a small step).
    let inside = |q: [f64; 2]| space.area.contains(q) && space.clear(p, q, space.wall, s / 2.0);
    while !inside(q) {
        // The wave: a pass ends at the wall, not along it.
        if prefer.is_some() {
            return None;
        }
        k += 1;
        if k > 32 {
            return None;
        }
        t -= 0.1;
        let (q2, d2, a2, err2, w2) = at(t);
        if err2 > lim - e || w2 {
            return None;
        }
        (q, d, area) = (q2, d2, a2);
    }
    Some(Step {
        to: q,
        dir: d,
        turn: t,
        area,
    })
}

/// A live pass's step: along the live field's level line (the
/// heading `h`, turned at most `max_turn` from `dir`), whatever it cuts up
/// to the limit, along a wall too; over the limit, turned away from the
/// material until within it; `None` where it leaves the area or cannot
/// keep within the limit.
#[allow(clippy::too_many_arguments)]
fn live_step(
    sim: &Sim,
    space: &Space,
    p: [f64; 2],
    dir: [f64; 2],
    h: [f64; 2],
    s: f64,
    cap: f64,
    max_turn: f64,
    slide: bool,
) -> Option<Step> {
    let lim = (space.e * (1.0 + over())).min(cap / s).max(0.0);
    // (`MITCAD_ADAPTIVE_LIVECAP`, on) never more than the load and its
    // allowance (the step's own limit grows with the try's depth).
    let lim = if live_cap() {
        lim.min(live_cap_share() * space.most)
    } else {
        lim
    };
    // Less where a try before went over (`MITCAD_ADAPTIVE_EASE`).
    let share = space
        .ease
        .iter()
        .filter(|q| dist2(q.0, p) < 1.5 * sim.radius)
        .map(|q| q.1)
        .fold(1.0, f64::min);
    let lim = if share < 1.0 {
        lim.min(share * live_cap_share() * space.most)
    } else {
        lim
    };
    let sign = if space.climb { -1.0 } else { 1.0 };
    let lim = match space.whole.and_then(|w| rib(sim, w, p, dir, sign, space.e)) {
        Some(t) if t > WEB_ALL * space.e => lim.min(0.5 * t),
        _ => lim,
    };
    let cross = dir[0] * h[1] - dir[1] * h[0];
    let dot = dir[0] * h[0] + dir[1] * h[1];
    let want = (sign * cross.atan2(dot)).clamp(-max_turn, max_turn);
    let inside = |q: [f64; 2]| space.area.contains(q) && space.clear(p, q, space.wall, s / 2.0);
    // From the wanted turn away from the material (towards the cleared
    // side) in small steps until within the limit.
    let mut turn = want;
    for _ in 0..24 {
        let d = rotate(dir, sign * turn);
        let q = [p[0] + d[0] * s, p[1] + d[1] * s];
        if !inside(q) {
            // The clean-up turns off the wall and goes on.
            if slide {
                turn -= 0.05;
                continue;
            }
            live_why("out", p, turn);
            return None;
        }
        let (all, left) = sweep(sim, p, q);
        let wrong = if space.climb { left } else { all - left };
        if all > 0.0 && wrong > 0.51 * all && all > 0.25 * space.e * s {
            live_why("wrong-side", p, turn);
            return None;
        }
        if trace() && asked("MITCAD_ADAPTIVE_TRACESTEP") {
            eprintln!(
                "    step p {:.2?} want {want:.3} turn {turn:.3} take {:.3} lim {lim:.3} cap/s {:.3}",
                p,
                all / s,
                cap / s
            );
        }
        if all <= lim * s {
            return Some(Step {
                to: q,
                dir: d,
                turn,
                area: all,
            });
        }
        turn -= 0.05;
    }
    live_why("over", p, turn);
    None
}

/// Trace (`MITCAD_ADAPTIVE_TRACE` + `MITCAD_ADAPTIVE_TRACEWHY`): why a live
/// step gave up.
fn live_why(why: &str, p: [f64; 2], turn: f64) {
    if trace() && asked("MITCAD_ADAPTIVE_TRACEWHY") {
        eprintln!("    live end {why} at {p:.2?} turn {turn:.3}");
    }
}

/// Walks a part of a pocket on `sim` from `cur` (the tool at `pos`,
/// `first`: the part not entered yet), clearing what the tool's center
/// can reach inside the space; the runs, replayed on `sim` (and `pos`,
/// `cur` and `first` moved on). `None`, with `sim` as it was, where it
/// could not walk at all; with what it cleared where it left material
/// inside the part (for the fronts to clear the rest).
#[allow(clippy::too_many_arguments)]
pub(super) fn walk_part(
    sim: &mut Sim,
    pos: &mut Option<[f64; 3]>,
    cur: &mut [f64; 2],
    first: &mut bool,
    entered: bool,
    space: &Space,
    floor: &Floor,
) -> Option<Walked> {
    let t_fn = std::time::Instant::now();
    let r = sim.radius;
    let g = (r / 10.0).max(sim.hm);
    let (amin, amax) = space.area.bounds()?;
    let x0 = amin[0] - 2.0 * r;
    let y0 = amin[1] - 2.0 * r;
    let nx = ((amax[0] - amin[0] + 4.0 * r) / g).ceil() as usize + 1;
    let ny = ((amax[1] - amin[1] + 4.0 * r) / g).ceil() as usize + 1;
    if nx.saturating_mul(ny) > 4_000_000 {
        return None;
    }
    let grid = space.grid;
    let part_at = |p: [f64; 2]| {
        let i = ((p[0] - grid.x0) / grid.h).round();
        let j = ((p[1] - grid.y0) / grid.h).round();
        (i >= 0.0 && j >= 0.0 && (i as usize) < grid.nx && (j as usize) < grid.ny)
            && grid.comp[j as usize * grid.nx + i as usize] == space.part
    };
    let mut co = Coarse {
        x0,
        y0,
        g,
        nx,
        ny,
        mat: vec![false; nx * ny],
        off: std::cell::OnceCell::new(),
        ok: Vec::new(),
        d: Vec::new(),
        dead: vec![false; nx * ny],
        reach: Vec::new(),
        near: Vec::new(),
        comps: std::cell::RefCell::new(None),
        rowf: Vec::new(),
        dirty: None,
        seen: Vec::new(),
        changes: 0,
        open: Default::default(),
    };
    co.ok = (0..nx * ny)
        .map(|n| {
            let p = co.pos(n);
            space.area.contains(p) && part_at(p)
        })
        .collect();
    let to_ok = distance_to(&co.ok, nx, ny, g);
    co.reach = to_ok.iter().map(|&d| d < r - 0.5 * g).collect();
    if wall_line() > 0.0 {
        co.near = to_ok.iter().map(|&d| d < 4.0 * g).collect();
    }
    let mark = sim.checkpoint();
    let pos0 = *pos;
    co.refresh(sim, [x0, y0], [x0 + nx as f64 * g, y0 + ny as f64 * g]);
    co.distances();
    let free = r + g;
    // The wave: the distance inside the part from the ground
    // clear of the material at the start (air past an open side, a way in
    // already made), else from the tool.
    let wave_on = if floor.wave { wave() } else { 0.0 };
    // Live: each cell's distance to the area's edge.
    let live_wall: Vec<f64> = if live() && wave_on > 0.0 {
        let edge: Vec<bool> = co.ok.iter().map(|&o| !o).collect();
        distance_to(&edge, nx, ny, g)
    } else {
        Vec::new()
    };
    let mut wave_f = (wave_on > 0.0).then(|| {
        if live() {
            return field_of(
                &co,
                sim,
                &live_wall,
                r - live_depth(space) + live_bias() * co.g,
            );
        }
        let mut seeds: Vec<usize> = (0..nx * ny)
            .filter(|&n| co.ok[n] && co.d[n] >= free)
            .collect();
        if seeds.is_empty()
            && let Some(n) = co.cell(*cur).filter(|&n| co.ok[n])
        {
            seeds.push(n);
        }
        let mut gd = geodesic(&co.ok, &seeds, nx, ny, g);
        // `MITCAD_ADAPTIVE_TRAIL` k, `MITCAD_ADAPTIVE_TRAILW` w radii:
        // the field raised by k mm per mm nearer than w r to the area's
        // edge, so that the arcs' ends trail at the walls.
        let (k, w) = trail();
        let k = if floor.both_ways { trail_bw() } else { k };
        if k > 0.0 {
            let edge: Vec<bool> = co.ok.iter().map(|&o| !o).collect();
            let de = distance_to(&edge, nx, ny, g);
            // `MITCAD_ADAPTIVE_TRAILP` (1 = straight; 2: k w r (1 - d/(w r))^2, no
            // kink in the arcs at the band's edge, 2 k steep at the wall).
            let pw = setting("MITCAD_ADAPTIVE_TRAILP")
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v >= 1.0)
                .unwrap_or(1.0);
            let band = w * r;
            for (v, d) in gd.iter_mut().zip(&de) {
                if v.is_finite() && *d < band {
                    *v += k * band * (1.0 - d / band).powf(pw);
                }
            }
        }
        smooth_field(&mut gd, nx, ny, field_smoothing());
        Wave { gd }
    });
    let low = if floor.both_ways { wave_bw() } else { wave_on }.min(1.0);
    // One way turns no tighter than 0.5 r
    // (`MITCAD_ADAPTIVE_MINR`), Both Ways no limit (`MITCAD_ADAPTIVE_MINR_BW`).
    let min_r = if floor.both_ways {
        wave_min_r_bw()
    } else {
        wave_min_r()
    };
    // Both Ways with the wave: each pass the other way from the last, the
    // next starting where the last ended.
    let alternate = wave_f.is_some() && floor.both_ways;
    // Dev knob `MITCAD_ADAPTIVE_FREEDIR` (radii, 0 = strict to and fro).
    let free_dir = setting("MITCAD_ADAPTIVE_FREEDIR")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(0.0);
    let mut climb_now = space.climb;
    let mut runs: Vec<Run> = Vec::new();
    let mut at = *cur;
    let mut entered_any = !*first;
    let mut win = Window::default();
    // Transition Type Smooth: each cut comes in tangent to its
    // first step, and the links are tangent arcs where there is room.
    let smooth = floor.smooth;
    // The direction the tool goes at `at` (the end of the last run), for
    // a smooth link from there.
    let mut at_dir: Option<[f64; 2]> = None;
    // The last run's cut end, its direction there, the cut's length along
    // the run's path and the lead-out after it: a smooth link may start
    // there in place of the lead-out.
    let mut pass_end: Option<PassEnd> = None;
    // The level of the last long wave arc.
    let mut wave_level: Option<f64> = None;
    // Live: where the last long pass started (the front's
    // place, depth-first).
    let live_on = live() && wave_f.is_some();
    let mut front_at: Option<[f64; 2]> = None;
    // Live with lumps: the clean-up along the walls has begun.
    let mut cleanup = false;
    // Live: the last kept pass was a closed ring.
    let mut last_closed = false;
    // The last long pass, and it once the next one was in two there
    // (`MITCAD_ADAPTIVE_SPLITLONG`).
    let mut last_long: Vec<[f64; 2]> = Vec::new();
    let mut split: Option<Vec<[f64; 2]>> = None;
    // The cells near its points.
    let mut split_cells: Option<Vec<bool>> = None;
    // The starts left as lumps (their pass cut less than the room).
    let mut lumped = vec![false; nx * ny];
    // The clean-up's starts that cut next to nothing (never tried again).
    let mut spent = vec![false; nx * ny];
    // The stretch of a radius kept a little under the limit's depth (the
    // path's own measure samples it differently).
    let dmax = (space.e / (0.9 * TARGET) * allowance()).min(space.most) * WINDOW_ROOM;
    // The radius a pass bends at before a wall (Smooth); not with
    // the wave, whose passes end at the wall.
    let bend = if wave_f.is_some() {
        // Dev knob `MITCAD_ADAPTIVE_WAVEBEND` (of r, 0 = off; Both Ways
        // 1 by default, one way 0).
        setting("MITCAD_ADAPTIVE_WAVEBEND")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(if floor.both_ways { 1.0 } else { 0.0 })
            * r
    } else {
        bend_radius() * r
    };
    // Dev knob `MITCAD_ADAPTIVE_LEAD`: the lead arcs' radius for
    // Smooth, of the tool's radius ([`LEAD`] by default; larger only
    // added air where measured).
    let lead_r = if smooth {
        setting("MITCAD_ADAPTIVE_LEAD")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(LEAD)
            * r
    } else {
        LEAD * r
    };
    // Dev knob `MITCAD_ADAPTIVE_TIMES`: where the walk spends its
    // time, printed when it ends.
    let mut left_at = vec![false; nx * ny];
    // `MITCAD_ADAPTIVE_ROOMCACHE`: each start's room ahead (2 r) and
    // behind (BEHIND_REACH r), each way round, kept until the distances
    // change near it (NaN: not known).
    let mut room_cache: Vec<[f64; 4]> = if room_cache_on() {
        vec![[f64::NAN; 4]; nx * ny]
    } else {
        Vec::new()
    };
    // The cells next to the material where a pass may start, a bit each,
    // kept as the distances change.
    let in_band = |co: &Coarse, n: usize| co.d[n] >= free && co.d[n] < free + 1.5 * g && co.ok[n];
    let mut band = vec![0u64; (nx * ny).div_ceil(64)];
    for n in (0..nx * ny).filter(|&n| in_band(&co, n)) {
        band[n / 64] |= 1 << (n % 64);
    }
    // The lengths of the front's pieces the starts lie on, and the
    // distances ([`Coarse::changes`]) they were measured on.
    let mut pieces: std::collections::HashMap<(usize, bool), f64> = Default::default();
    let mut piece_of = u64::MAX;
    // Starts that came to nothing from the wall's line: from their own
    // place the next time.
    let mut as_found: std::collections::HashSet<usize> = Default::default();
    // Starts that cut nothing: not tried again before a pass comes near
    // (each was after every pass, in gaps the tool does not fit into).
    let mut nothing: Vec<usize> = Vec::new();
    let mut nothing_at = vec![false; nx * ny];
    // The last search for a start, gone on with where nothing changed.
    let mut kept = KeptWays::default();
    let mut tg = WalkTimes {
        started: Some(t_fn),
        setup: t_fn.elapsed().as_secs_f64(),
        grid: (co.nx, co.ny),
        ..Default::default()
    };
    // The last run with its lead-out, while a pass that took its place is
    // tried: put back when that pass is undone (`at` is the lead-out's end;
    // the next way started there, a hole of its length after the cut).
    let mut cut_back: Option<Path> = None;
    let mut exact = (recheck() > 0 && smooth && live_on).then(|| {
        let mut own = sim.clone();
        own.undo = Some(Vec::new());
        own.trace.clear();
        Exact {
            sim: own,
            pos: *pos,
            allowed: super::engagement_of_depth(space.most.min(2.0 * r), r),
        }
    });
    // The spots where a pass went over so far, the share of the load taken
    // there since, and how often the pass being made was walked again.
    let mut eased: Vec<([f64; 2], f64)> = space.ease.to_vec();
    let mut again = 0usize;
    let whole: Option<Vec<bool>> = (web().is_some() && live_on).then(|| sim.mat.clone());
    for pass_no in 0..20_000 {
        if let (Some(full), Some(last)) = (cut_back.take(), runs.last_mut()) {
            last.path = full;
        }
        if crate::stop::asked() {
            break;
        }
        let t_pass = std::time::Instant::now();
        tg.iters += 1;
        let climb_was = climb_now;
        let ease_now = eased.clone();
        let space = &Space {
            climb: climb_now,
            ease: &ease_now,
            whole: whole.as_deref(),
            ..*space
        };
        let sign = if space.climb { 1.0 } else { -1.0 };
        // The cheapest start: a cell clear of the material next to it,
        // reached through cleared ground (or else lifted).
        let t0 = std::time::Instant::now();
        let mut best: Option<(f64, usize, bool)> = None;
        let mut best_sign = sign;
        let skip_lumps = live_on && live_lump() && !cleanup;
        let is_start = |n: usize| {
            co.d[n] >= free
                && co.d[n] < free + 1.5 * g
                && co.ok[n]
                && !co.dead[n]
                && !left_at[n]
                && !nothing_at[n]
                && !(skip_lumps && lumped[n])
                && !spent[n]
        };
        // (In the cells' order.)
        let mut starts: Vec<usize> = Vec::new();
        for (k, &bits) in band.iter().enumerate() {
            let mut bits = bits;
            while bits != 0 {
                let n = 64 * k + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                if is_start(n) {
                    starts.push(n);
                }
            }
        }
        // The wave: the front nearest the start first; a millimetre it lies
        // farther on costs as a millimetre of way to it (so a wave keeps to
        // its arm of the pocket), up to 4 radii farther.
        // (`WALLLINE`: with the wall's part, as the field has it without.)
        let start_g = |w: &Wave, n: usize| {
            if wall_line() > 0.0 && !cleanup {
                w.gd[n].max(-(live_wall[n] - 2.0 * co.g))
            } else {
                w.gd[n]
            }
        };
        let wave_min = wave_f.as_ref().map(|w| {
            starts
                .iter()
                .map(|&n| start_g(w, n))
                .filter(|g| g.is_finite())
                .fold(f64::INFINITY, f64::min)
        });
        let wave_max = wave_min.map(|m| m + 4.0 * r);
        // The rooms not known yet, by a few threads where they are many.
        if !room_cache.is_empty() {
            let signs = 1 + usize::from(alternate && free_dir > 0.0);
            let missing: Vec<usize> = starts
                .iter()
                .copied()
                .filter(|&n| match (&wave_f, wave_max) {
                    (Some(w), Some(most)) if most.is_finite() => start_g(w, n) <= most,
                    _ => true,
                })
                .filter(|&n| {
                    [sign, -sign][..signs].iter().any(|&sg| {
                        let k = if sg > 0.0 { 0 } else { 1 };
                        room_cache[n][k].is_nan() || room_cache[n][2 + k].is_nan()
                    })
                })
                .collect();
            if missing.len() > 200 && helpers() > 1 {
                let front = co.front();
                let each = missing.len().div_ceil(helpers());
                let found: Vec<Vec<[f64; 4]>> = std::thread::scope(|sc| {
                    let hs: Vec<_> = missing
                        .chunks(each)
                        .map(|some| {
                            sc.spawn(carried(move || {
                                some.iter()
                                    .map(|&n| {
                                        let mut v = [f64::NAN; 4];
                                        for &sg in &[sign, -sign][..signs] {
                                            let k = if sg > 0.0 { 0 } else { 1 };
                                            v[k] = front.room_ahead(n, sg, 2.0 * r);
                                            v[2 + k] = front.room_ahead(n, -sg, BEHIND_REACH * r);
                                        }
                                        v
                                    })
                                    .collect()
                            }))
                        })
                        .collect();
                    hs.into_iter()
                        .map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                        .collect()
                });
                for (&n, v) in missing.iter().zip(found.iter().flatten()) {
                    for (old, new) in room_cache[n].iter_mut().zip(v) {
                        if !new.is_nan() {
                            *old = *new;
                        }
                    }
                }
            }
        }
        // Each start's costs beyond its way there (first, so the ways
        // are searched only as far as they can matter), added in this order.
        // How long the piece of the front is that each start lies on, where
        // that counts (after a ring closed, or the front came in two): kept
        // while the material is as it was, measured by a few threads.
        let after_ring = last_closed && live_piece() > 0.0;
        if live_on && !cleanup && (after_ring || split.is_some()) {
            if piece_of != co.changes {
                piece_of = co.changes;
                pieces.clear();
            }
            if let (false, Some(old)) = (after_ring, &split) {
                split_cells.get_or_insert_with(|| co.cells_near(old, 1.5 * space.e + 2.0 * g));
            }
            let both = alternate && free_dir > 0.0;
            let missing: Vec<(usize, f64)> = starts
                .iter()
                .filter(|&&n| match (&wave_f, wave_max) {
                    (Some(w), Some(most)) if most.is_finite() => start_g(w, n) <= most,
                    _ => true,
                })
                .filter(|&&n| after_ring || split_cells.as_ref().is_some_and(|c| c[n]))
                .flat_map(|&n| {
                    [(n, sign), (n, -sign)]
                        .into_iter()
                        .take(1 + usize::from(both))
                })
                .filter(|&(n, sg)| !pieces.contains_key(&(n, sg > 0.0)))
                .collect();
            let front = co.front();
            let (most, d0) = (100.0 * r, r - space.e);
            let measure = move |some: &[(usize, f64)]| -> Vec<f64> {
                some.iter()
                    .map(|&(n, sg)| {
                        front.room_at(n, sg, most, d0) + front.room_at(n, -sg, most, d0)
                    })
                    .collect()
            };
            let each = if missing.len() > 40 {
                missing.len().div_ceil(helpers())
            } else {
                missing.len().max(1)
            };
            let found: Vec<f64> = if missing.len() > each {
                std::thread::scope(|sc| {
                    let hs: Vec<_> = missing
                        .chunks(each)
                        .map(|some| sc.spawn(carried(move || measure(some))))
                        .collect();
                    hs.into_iter()
                        .flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                        .collect()
                })
            } else {
                measure(&missing)
            };
            pieces.extend(missing.iter().map(|&(n, sg)| (n, sg > 0.0)).zip(found));
        }
        let mut cands: Vec<(usize, f64, StartTerms)> = Vec::new();
        for &n in &starts {
            if let (Some(w), Some(most)) = (&wave_f, wave_max)
                && most.is_finite()
                && start_g(w, n).partial_cmp(&most).is_none_or(|o| o.is_gt())
            {
                continue;
            }
            let p = co.pos(n);
            // A start where the material's edge soon leaves the area (the
            // end of a front running into a wall) cuts a sliver and ends:
            // the other end of the front first.
            // (`MITCAD_ADAPTIVE_FREEDIR`, Both Ways on the wave) either
            // way round, the other way from the alternation costing
            // `free_dir` radii (a corner left at a wall is cut heading back
            // across, not into the wall).
            let signs: &[f64] = if alternate && free_dir > 0.0 {
                &[sign, -sign]
            } else {
                &[sign]
            };
            for &sg in signs {
                let k = if sg > 0.0 { 0 } else { 1 };
                let mut cached = |slot: usize, f: &dyn Fn() -> f64| -> f64 {
                    if room_cache.is_empty() {
                        return f();
                    }
                    let v = room_cache[n][slot];
                    if v.is_nan() {
                        let v = f();
                        room_cache[n][slot] = v;
                        v
                    } else {
                        if room_check() && f().to_bits() != v.to_bits() {
                            ROOM_MISS.with(|c| c.set(c.get() + 1));
                        }
                        v
                    }
                };
                let room = cached(k, &|| co.room_ahead(n, sg, 2.0 * r));
                let t_room = 20.0 * r * (1.0 - room / (2.0 * r)).max(0.0);
                // And where the front begins (at a wall), so that a pass runs
                // along all of it: a start partway along leaves the part behind
                // it for a pass of its own, with a way to it.
                let behind = cached(2 + k, &|| co.room_ahead(n, -sg, BEHIND_REACH * r));
                let t_behind = BEHIND_WEIGHT * r * behind / (BEHIND_REACH * r);
                let t_wave = match (&wave_f, wave_min) {
                    (Some(w), Some(m)) if m.is_finite() => Some(start_g(w, n) - m),
                    _ => None,
                };
                let t_dir = (sg != sign).then_some(free_dir * r);
                // Live: next to the front's last start, and not a
                // sliver at a wall while a front is left.
                let t_live = if live_on {
                    let near = front_at.map_or(0.0, |f| live_front() * dist2(f, p));
                    let thin = live_room() > 0.0 && room < (live_room() * r).min(2.0 * r);
                    if thin && live_lump() && !cleanup {
                        // Left as a lump for the clean-up.
                        continue;
                    }
                    let sliver = if thin && !cleanup { 1000.0 * r } else { 0.0 };
                    // After a closed ring, the shortest piece.
                    let piece = if last_closed && !cleanup && live_piece() > 0.0 {
                        let most = 100.0 * r;
                        let len = pieces.get(&(n, sg > 0.0)).copied().unwrap_or_else(|| {
                            let d0 = r - space.e;
                            co.room_at(n, sg, most, d0) + co.room_at(n, -sg, most, d0)
                        });
                        // A piece under 4 r is a sliver (a lump), not the channel.
                        live_piece() * if len < 4.0 * r { most } else { len }
                    } else if let Some(old) = split.as_ref().filter(|_| !cleanup) {
                        // Of the pieces of the front in two the longest.
                        let most = 100.0 * r;
                        let on = split_cells
                            .get_or_insert_with(|| co.cells_near(old, 1.5 * space.e + 2.0 * g))[n];
                        if on {
                            let len = pieces.get(&(n, sg > 0.0)).copied().unwrap_or_else(|| {
                                let d0 = r - space.e;
                                co.room_at(n, sg, most, d0) + co.room_at(n, -sg, most, d0)
                            });
                            if len < split_long() * r {
                                10.0 * most
                            } else {
                                10.0 * (most - len.min(most))
                            }
                        } else {
                            10.0 * most
                        }
                    } else {
                        0.0
                    };
                    Some([near, sliver, piece])
                } else {
                    None
                };
                cands.push((
                    n,
                    sg,
                    StartTerms {
                        room: t_room,
                        behind: t_behind,
                        wave: t_wave,
                        dir: t_dir,
                        live: t_live,
                    },
                ));
            }
        }
        tg.cands += t0.elapsed().as_secs_f64();
        let lifted_to = |n: usize| dist2(at, co.pos(n)) + 30.0 * r;
        // The ways there, stopped (`MITCAD_ADAPTIVE_EARLY`) once no start not yet
        // reached can cost less than the best so far (its way alone is
        // longer; its lifted cost is in the best already).
        let mut popped = vec![false; nx * ny];
        let costs = if early_stop() && entered_any {
            let mut upper = cands
                .iter()
                .map(|(n, _, t)| t.total(lifted_to(*n)))
                .fold(f64::INFINITY, f64::min);
            let mut extra = Ways::new(nx * ny);
            for (n, _, t) in &cands {
                let e = t.total(0.0);
                extra.set(*n, extra[*n].min(e));
            }
            // The starts by their least extra cost: the search stops when
            // the way plus the least extra of those not reached yet is over
            // the best.
            let mut order: Vec<(f64, usize)> = extra.set.iter().map(|&n| (extra[n], n)).collect();
            order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let mut k = 0;
            let (mut search, known) = kept.take(&co, at, free);
            tg.searches_kept += usize::from(known);
            search.run(&co, |m, d| {
                while k < order.len() && popped[order[k].1] {
                    k += 1;
                }
                let emin = order.get(k).map_or(f64::INFINITY, |o| o.0);
                if d + emin > upper + 1e-6 * (1.0 + upper.abs()) {
                    return true;
                }
                popped[m] = true;
                if extra[m].is_finite() {
                    upper = upper.min(d.min(lifted_to(m)) + extra[m]);
                }
                false
            });
            search
        } else {
            popped.iter_mut().for_each(|v| *v = true);
            let mut search = WaySearch::new(&co, at, free, entered_any);
            search.run(&co, |_, _| false);
            search
        };
        let costs = kept.put(costs);
        tg.t[0] += t0.elapsed().as_secs_f64();
        tg.popped += popped.iter().filter(|&&v| v).count();
        tg.cells += nx * ny;
        for (n, sg, t) in &cands {
            let (n, sg) = (*n, *sg);
            let down = if popped[n] { costs[n] } else { f64::INFINITY };
            let lifted = lifted_to(n);
            let (base, stays) = if entered_any && down <= lifted {
                (down, true)
            } else {
                (lifted, false)
            };
            let cost = t.total(base);
            if best.is_none_or(|b| cost < b.0) {
                best = Some((cost, n, stays));
                best_sign = sg;
            }
        }
        // From where the front chosen begins.
        if let Some((cost, n, _)) = best
            && live_on
            && !cleanup
            && front_start() > 0.0
        {
            let (back, closed) = co.edge_back(n, best_sign, front_start());
            if !closed
                && let Some(k) = back.iter().rposition(|&c| is_start(c))
                && k as f64 * g > BEHIND_REACH * r
            {
                let c = back[k];
                if trace() {
                    eprintln!("  front start {:.1?} -> {:.1?}", co.pos(n), co.pos(c));
                }
                best = Some((
                    cost,
                    c,
                    entered_any && popped[c] && costs[c] <= lifted_to(c),
                ));
            }
        }
        let Some((best_cost, n, stays)) = best else {
            // Live with lumps: the fronts are done; the clean-up along the
            // walls takes what they left.
            if live_on && live_lump() && !cleanup {
                cleanup = true;
                // (Its passes go otherwise: every start may be tried again
                // once the next one has cut.)
                for c in nothing.drain(..) {
                    round_cell(nx, ny, c, |c| {
                        nothing_at[c] = false;
                        co.dead[c] = true;
                    });
                }
                wave_f = Some(wall_field(&co, &live_wall));
                if trace() {
                    eprintln!("live clean-up begins");
                }
                continue;
            }
            break;
        };
        tg.search_all += t_pass.elapsed().as_secs_f64();
        // Dev knob `MITCAD_ADAPTIVE_LUMPPRE` (of r; 0 = off): live with
        // lumps, a start whose front runs on less than this far (both ways
        // together) is taken for a lump before its link and walk are made.
        if live_on && live_lump() && !cleanup && lump_pre() > 0.0 {
            let most = lump_pre() * r;
            let piece = co.room_ahead(n, best_sign, most) + co.room_ahead(n, -best_sign, most);
            if piece < most {
                let (ci, cj) = ((n % nx) as i64, (n / nx) as i64);
                for dj in -2..=2i64 {
                    for di in -2..=2i64 {
                        let (a, b) = (ci + di, cj + dj);
                        if a >= 0 && b >= 0 && (a as usize) < nx && (b as usize) < ny {
                            lumped[b as usize * nx + a as usize] = true;
                        }
                    }
                }
                if trace() {
                    eprintln!("  lump guessed at {:.2?} ({piece:.1} mm)", co.pos(n));
                }
                tg.guessed += 1;
                continue;
            }
        }
        // The way round chosen (Both Ways on the wave).
        if best_sign != sign {
            climb_now = !climb_now;
        }
        let space = &Space {
            climb: climb_now,
            ..*space
        };
        let sign = best_sign;
        if trace() {
            let gn = wave_f.as_ref().map(|w| w.gd[n]);
            eprintln!(
                "pass {pass_no} start {:.2?} cost {best_cost:.1} G {gn:.2?} min {wave_min:.2?} stays {stays} from {:.2?}",
                co.pos(n),
                at
            );
        }
        if trace() && live_on && last_closed && live_piece() > 0.0 {
            // The pieces the starts lie on (every 40th start).
            let most = 100.0 * r;
            let mut seen = Vec::new();
            for m in (0..nx * ny).filter(|&m| is_start(m)).step_by(40) {
                let a = co.room_at(m, sign, most, r - space.e);
                let b = co.room_at(m, -sign, most, r - space.e);
                seen.push(format!(
                    "{:.0},{:.0}:{:.0}+{:.0}",
                    co.pos(m)[0],
                    co.pos(m)[1],
                    a,
                    b
                ));
            }
            eprintln!("  pieces after ring: {}", seen.join(" "));
        }
        let start = co.pos(n);
        let (i, j) = ((n % nx) as i64, (n / nx) as i64);
        let Some(m) = co.to_material(n) else {
            co.dead[n] = true;
            continue;
        };
        // Along the material with it on the right (climb) or the left.
        let mut dir = [-sign * m[1], sign * m[0]];
        // Up to the material (the start is clear of it by up to a few
        // cells), straight.
        let mut p0 = start;
        for _ in 0..((4.0 * g / sim.hm).ceil() as usize) {
            let q = [p0[0] + m[0] * sim.hm, p0[1] + m[1] * sim.hm];
            if !space.area.contains(q) || sweep(sim, p0, q).0 > 0.0 {
                break;
            }
            p0 = q;
        }
        // Where the front begins at a wall: on the wall's own line.
        let mut moved = false;
        if wall_start()[0] > 0.0
            && live_on
            && wall_line() > 0.0
            && !as_found.contains(&n)
            && let Some((on, along)) = start_on_wall(sim, space, p0, dir, r, cleanup)
        {
            if trace() {
                eprintln!("  on the wall: {p0:.2?} -> {on:.2?}");
            }
            (p0, dir) = (on, along);
            moved = true;
        }
        // Smooth: the cut's first step found before the lead-in, so that
        // the lead-in comes onto it tangent (along the material's edge the
        // first step turns into it, up to 75 degrees at the lead-in's end).
        let mut aimed = false;
        // The wave: the front this pass keeps to (a depth on from where the
        // tool touches the material: the last pass's front), and the way
        // it prefers.
        // The front's own level: the farthest along the material's edge
        // ahead of the start (a start in the corner a last arc left at a
        // wall takes that corner and runs on along the next arc).
        let level = wave_f.as_ref().and_then(|w| {
            // Live: the tool's center the depth into the
            // material's edge, as cut so far.
            if live() {
                return Some(0.0);
            }
            let here = w.at(&co, p0)?.0;
            let ahead = setting("MITCAD_ADAPTIVE_FRONT")
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(2.0);
            let front = if ahead > 0.0 {
                w.front_level(&co, n, sign, ahead * r)
            } else {
                here
            };
            // `MITCAD_ADAPTIVE_LEVELSTEP`, on unless 0: each arc a
            // depth on from the last long arc's level, evenly spaced, not from the start's own level (starts at a wall
            // trail the front: arcs packed close, or bumps where a step must
            // take the whole depth).
            let stepped = if level_step() {
                wave_level.map_or(f64::NEG_INFINITY, |l| l + space.e)
            } else {
                f64::NEG_INFINITY
            };
            Some((here.max(front) + space.e).max(stepped))
        });
        let prefer = |co: &Coarse, wave_f: &Option<Wave>, p: [f64; 2]| {
            let (w, l) = (wave_f.as_ref()?, level?);
            if wall_line() > 0.0 && live() {
                let front = |p| if cleanup { None } else { w.at(co, p) };
                let h = wall_heading(space, p, [0.0; 2], r / 8.0, front, sign, r)?;
                return Some((h, low, min_r));
            }
            Some((w.heading(co, p, l, sign, r)?, low, min_r))
        };
        if smooth {
            let s = r / 8.0;
            if let Some(st) = next_step(
                sim,
                space,
                p0,
                dir,
                s,
                0.6,
                win.cap(s, dmax, r),
                prefer(&co, &wave_f, p0),
            ) {
                dir = st.dir;
                aimed = true;
            }
        }
        // In along an arc through cleared ground, tangent to the cut's
        // start: from it backwards, turning away from the material.
        // (On the wave, staying down: none, the link from the last cut's
        // end comes into the cut tangent: Both Ways one loop at the wall as
        // a teardrop, one way an arc, a chord back behind the last cut and
        // an arc into this one.)
        let teardrop = wave_f.is_some() && smooth && entered_any && stays && pass_end.is_some();
        // Live, one way (`MITCAD_ADAPTIVE_LIVERETURN`): from the last
        // cut's end straight to this one's start where that way cuts
        // nothing (Lift Height lifts it), with no lead-out and no lead-in.
        let straight_back: Option<Path> = if live_on
            && live_return()
            && smooth
            && entered_any
            && stays
            && !floor.both_ways
        {
            pass_end.as_ref().and_then(|(c, d, _, _)| {
                let mut way = Path::default();
                way.line(*c, p0);
                let crumb = 3.0 * sim.hm * sim.hm;
                let step = r / 8.0;
                let room = dist2(*c, p0) > 1e-6 && way.segs.iter().all(|sg| seg_room(space, sg, step));
                let quiet = room && way.samples(step).windows(2).all(|w| sweep(sim, w[0], w[1]).0 <= crumb);
                // (`MITCAD_ADAPTIVE_LIVESTEPIN`) a short way that cuts
                // within the limit (a ring's end into the next ring) too.
                let step_in = room
                    && !quiet
                    && live_step_in()
                    && dist2(*c, p0) < 2.0 * r
                    && link_ok(sim, space, &way);
                if !(quiet || step_in) {
                    return None;
                }
                // `MITCAD_ADAPTIVE_LIVEARC`, smooth ends: an arc off the cut's end, the straight way and an
                // arc onto this cut's start (a Dubins way), at the largest
                // link radius that keeps to the area and cuts within the
                // limit; the straight line where none does.
                // Mode 1: the arced way cuts nothing either (a tight arc
                // into the material that the link's load allows went over
                // the limit's angle on the 2-boss); 2: within the limit.
                if live_arc() > 0 {
                    let straight = dist2(*c, p0);
                    // Where the cut ends or starts aslant on a wall the arc
                    // would swing past it: off it and onto it turned a
                    // little (`MITCAD_ADAPTIVE_ARCTILT`), a slight bend in place
                    // of a sharp corner.
                    let t = arc_tilt();
                    let tilts = [
                        [0.0, 0.0],
                        [0.0, 0.5 * t],
                        [0.5 * t, 0.0],
                        [0.5 * t, 0.5 * t],
                        [0.0, t],
                        [t, 0.0],
                        [t, t],
                    ];
                    let tilts = &tilts[..if t > 0.0 { 7 } else { 1 }];
                    for (tilt, k) in tilts
                        .iter()
                        .flat_map(|tilt| link_radii().into_iter().map(move |k| (tilt, k)))
                    {
                        let radius = k * r;
                        let off = rotate(*d, sign * tilt[0]);
                        let onto = rotate(dir, -sign * tilt[1]);
                        for w in smooth_ways(*c, off, p0, onto, radius) {
                            if w.length() > straight + link_slack() * radius {
                                continue;
                            }
                            let fits = if live_arc() == 2 {
                                link_ok(sim, space, &w)
                            } else {
                                w.segs.iter().all(|sg| seg_room(space, sg, step))
                                    && w.samples(step).windows(2).all(|q| sweep(sim, q[0], q[1]).0 <= crumb)
                            };
                            if fits {
                                return Some(w);
                            }
                            if trace() {
                                let walls = w.segs.iter().filter(|sg| !seg_room(space, sg, step)).count();
                                let cut: f64 = w.samples(step).windows(2).map(|q| sweep(sim, q[0], q[1]).0).sum();
                                eprintln!("    arc no: r {radius:.2} {:.1} mm for {straight:.1}, {walls} pieces at the wall, cuts {cut:.2}; from {c:.2?} {d:.2?} to {p0:.2?} {dir:.2?}", w.length());
                            }
                        }
                    }
                }
                Some(way)
            })
        } else {
            None
        };
        let mut lead = if teardrop || straight_back.is_some() {
            vec![p0]
        } else {
            arc_clear(sim, space, p0, [-dir[0], -dir[1]], -sign, lead_r, LEAD_IN)
        };
        lead.reverse();
        // (A start moved along the wall's line may have a corner between:
        // begun there itself, where the tool touches nothing yet.)
        if lead.len() < 2
            && dist2(start, p0) > 1e-9
            && !teardrop
            && (!moved || space.clear(start, p0, space.wall, r / 8.0))
        {
            lead = vec![start, p0];
        }
        let start = lead[0];
        tg.t[1] += t_pass.elapsed().as_secs_f64();
        let t_link = std::time::Instant::now();
        let pass_mark = sim.checkpoint();
        // The way to the start, cleared on the material as the path will
        // cut it (within the limit, else lifted).
        let t_choose = std::time::Instant::now();
        let (link, via) = if !entered_any && floor.rest && !sim.material_under(start) {
            // Onto floor cut before (rest machining).
            (Link::Lift, Path::default())
        } else if !entered_any {
            (Link::Enter, Path::default())
        } else if let Some(way) = straight_back.clone() {
            if let (Some(last), Some((_, _, cut_len, _))) = (runs.last_mut(), &pass_end) {
                let short = last.path.slice(0.0, *cut_len);
                cut_back = Some(std::mem::replace(&mut last.path, short));
            }
            // Cleared on the material as the path will cut it (an arced
            // way may cut within the limit), after the pass's mark so a
            // left start takes it back.
            for w in way.samples(r / 8.0).windows(2) {
                clear_way(sim, w[0], w[1]);
            }
            if trace() {
                let arcs = way.segs.iter().filter(|s| s.arc.is_some()).count();
                eprintln!("  link straight-back {:.1} mm ({arcs} arcs)", way.length());
            }
            (Link::Feed, way)
        } else if stays && !smooth {
            match link_down(
                sim,
                &co,
                space,
                runs.last(),
                at,
                start,
                free,
                Some(&mut kept),
            ) {
                Some(via) => (Link::Feed, via),
                None => (Link::Lift, Path::default()),
            }
        } else if stays {
            // Tangent out of the last run and into this one's lead-in where
            // the way through cleared ground allows, else as before.
            let into = match lead[..] {
                [a, b, ..] if dist2(a, b) > 1e-9 => {
                    let l = dist2(a, b);
                    [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
                }
                _ => dir,
            };
            // From the cut's end, in place of the last lead-out, first.
            let mut drop_lead_out = false;
            let ta = std::time::Instant::now();
            let from_cut = pass_end
                .as_ref()
                .and_then(|(c, d, _, _)| smooth_link(sim, space, *c, *d, start, into, false));
            tg.sub[0] += ta.elapsed().as_secs_f64();
            let ta = std::time::Instant::now();
            drop_lead_out |= from_cut.is_some();
            let mut kind = if from_cut.is_some() {
                "smooth-from-cut"
            } else {
                ""
            };
            let smooth = from_cut.or_else(|| {
                at_dir.and_then(|out| smooth_link(sim, space, at, out, start, into, true))
            });
            if kind.is_empty() && smooth.is_some() {
                kind = "smooth-from-lead-out";
            }
            tg.sub[1] += ta.elapsed().as_secs_f64();
            let ta = std::time::Instant::now();
            let via = smooth.or_else(|| {
                // The way round (through the coarse grid, or back along
                // the last cut), its corners and ends rounded where they
                // can be; as it is where not.
                let before = sim.checkpoint();
                let sharp = link_down(
                    sim,
                    &co,
                    space,
                    runs.last(),
                    at,
                    start,
                    free,
                    Some(&mut kept),
                )?;
                let Some(out) = at_dir else {
                    return Some(sharp);
                };
                let mut way: Vec<[f64; 2]> = sharp.segs.iter().map(|s| s.start).collect();
                way.extend(sharp.segs.last().map(|s| s.end));
                if way.is_empty() {
                    way.push(at);
                }
                way.push(start);
                sim.rollback(&before);
                // From the cut's end through its lead-out first.
                if let Some((c, d, _, lead_out)) = &pass_end {
                    let mut from: Vec<[f64; 2]> = vec![*c];
                    from.extend(lead_out.iter().skip(1));
                    from.extend(way.iter().skip(1));
                    if let Some(round) = rounded_link(sim, space, &from, *d, into, false) {
                        drop_lead_out = true;
                        return Some(round);
                    }
                }
                rounded_link(sim, space, &way, out, into, true).or_else(|| {
                    // As it was, cleared again.
                    sim.rollback(&before);
                    link_down(
                        sim,
                        &co,
                        space,
                        runs.last(),
                        at,
                        start,
                        free,
                        Some(&mut kept),
                    )
                })
            });
            tg.sub[2] += ta.elapsed().as_secs_f64();
            if drop_lead_out
                && let (Some(last), Some((_, _, cut_len, _))) = (runs.last_mut(), &pass_end)
            {
                let short = last.path.slice(0.0, *cut_len);
                cut_back = Some(std::mem::replace(&mut last.path, short));
            }
            if trace() {
                let k = match (&via, kind) {
                    (None, _) => "lift",
                    (Some(_), "") if drop_lead_out => "rounded-from-cut",
                    (Some(_), "") => "rounded-or-down",
                    (Some(_), k) => k,
                };
                let len = via.as_ref().map_or(0.0, |v| v.length());
                eprintln!("  link {k} {len:.1} mm");
            }
            match via {
                Some(via) => (Link::Feed, via),
                None => (Link::Lift, Path::default()),
            }
        } else {
            (Link::Lift, Path::default())
        };
        tg.choose += t_choose.elapsed().as_secs_f64();
        if link == Link::Lift {
            tg.lifts += 1;
            tg.choose_lift += t_choose.elapsed().as_secs_f64();
        }
        // Coming down from above where the stock may be larger than its
        // box (Stock Offset): down at the nearest place it cannot be, and
        // along the floor from there.
        let mut down_way: Vec<[f64; 2]> = Vec::new();
        // Come in from the air past the stock (Stock Contours or an open
        // side on its edge): lifted, down outside it again and in at the
        // floor from there, never onto its edge; with no way from there the
        // start is left (to the fronts).
        if link == Link::Lift
            && let Some(a) = space.air
            && !a.outside(start, r)
        {
            let t_wo = std::time::Instant::now();
            // `MITCAD_ADAPTIVE_LANDCUT`: down
            // on the nearest floor this operation has cut (the tool and
            // the margin clear of all material on the sim, out of the
            // Stock Offset's band) and in at the floor from there; else
            // outside the stock as before.
            let wo = land_cut()
                .and_then(|m| way_from_cut_ground(sim, &co, space, start, free, m))
                .or_else(|| way_from_outside(sim, &co, space, a, start, free));
            tg.outside += t_wo.elapsed().as_secs_f64();
            match wo {
                Some(w) => down_way = w,
                None => {
                    if trace() {
                        eprintln!("  start left (no way from outside) {start:?}");
                    }
                    sim.rollback(&pass_mark);
                    bury(&mut co, i, j);
                    if keep_left() {
                        mark_left(&co, &mut left_at, i, j);
                    }
                    tg.t[2] += t_link.elapsed().as_secs_f64();
                    tg.exit_link += 1;
                    continue;
                }
            }
        } else if link != Link::Feed && !space.may_come_down(start, r) {
            match way_from_safe_ground(sim, &co, space, start, free) {
                Some(w) => down_way = w,
                None => {
                    sim.rollback(&pass_mark);
                    bury(&mut co, i, j);
                    if keep_left() {
                        mark_left(&co, &mut left_at, i, j);
                    }
                    tg.t[2] += t_link.elapsed().as_secs_f64();
                    tg.exit_link += 1;
                    continue;
                }
            }
        }
        let pass_win = win.clone();
        if link == Link::Feed && smooth {
            let to_start = dist2(via.end().unwrap_or(at), start);
            win.push(via.length() + to_start, 0.0, r);
        } else if link == Link::Feed {
            let mut way = vec![at];
            way.extend(via.segs.iter().map(|s| s.end));
            way.push(start);
            win.push(way.windows(2).map(|w| dist2(w[0], w[1])).sum(), 0.0, r);
        } else {
            win.clear();
        }
        let lead_len: f64 = lead.windows(2).map(|w| dist2(w[0], w[1])).sum();
        if lead_len > 0.0 {
            win.push(lead_len, 0.0, r);
        }
        if down_way.len() > 1 {
            win.push(down_way.windows(2).map(|w| dist2(w[0], w[1])).sum(), 0.0, r);
        }
        let mut cut_win = win.clone();
        let start = down_way.first().copied().unwrap_or(start);
        let mut pts = down_way;
        pts.extend(lead);
        let mut p = p0;
        // Aimed, the first step goes straight on.
        let mut turns: Vec<f64> = if aimed { vec![0.0] } else { Vec::new() };
        let mut lo = [start[0] - r, start[1] - r];
        let mut hi = [start[0] + r, start[1] + r];
        for q in &pts {
            lo = [lo[0].min(q[0] - r), lo[1].min(q[1] - r)];
            hi = [hi[0].max(q[0] + r), hi[1].max(q[1] + r)];
        }
        if link == Link::Feed && smooth {
            // An arc's own points, not only its ends.
            for q in std::iter::once(at).chain(via.samples(r / 4.0)) {
                lo = [lo[0].min(q[0] - r), lo[1].min(q[1] - r)];
                hi = [hi[0].max(q[0] + r), hi[1].max(q[1] + r)];
            }
        } else if link == Link::Feed {
            for q in std::iter::once(at).chain(via.segs.iter().map(|s| s.end)) {
                lo = [lo[0].min(q[0] - r), lo[1].min(q[1] - r)];
                hi = [hi[0].max(q[0] + r), hi[1].max(q[1] + r)];
            }
        }
        let mut idle = 0.0;
        let mut cut_area = 0.0;
        // The most cut in any 1.5 r of the pass (its steps in the last so
        // much, their length and area together): a real cut at its start is
        // no sliver for skimming a wall afterwards.
        let mut best_stretch = 0.0f64;
        let mut stretch: std::collections::VecDeque<(f64, f64)> = Default::default();
        let (mut stretch_l, mut stretch_a) = (0.0, 0.0);
        // Live: how far this pass has walked, to see it close.
        let mut walked = 0.0;
        // Where it was 2 r along (on its line by then): a ring ends there.
        let mut loop_mark: Option<[f64; 2]> = None;
        // Spiral: the cells whose distance changed at the laps so far.
        let mut lap_changed: Vec<u32> = Vec::new();
        // And the distances before the first of them.
        let mut before_laps: Option<Vec<_>> = None;
        let (mut lap_lo, mut lap_hi) = (lo, hi);
        let (mut total, mut renew_at, mut laps) = (
            0.0,
            if spiral_trailing() {
                0.0
            } else {
                spiral_renew() * r
            },
            0usize,
        );
        // Trailing: how far round the pass has turned, and the cells changed
        // at the last time, not in the field yet.
        let mut round = 0.0f64;
        let mut trailing: Vec<u32> = Vec::new();
        // On an even line: the field as renewed on the way, not in it yet,
        // and whether any of it is.
        let mut renewals: VecDeque<even_line::Renewed> = VecDeque::new();
        let mut renewed = false;
        let mut closed = false;
        // Less than this (a few cells of the grid) is cutting nothing.
        let crumb = 3.0 * sim.hm * sim.hm;
        let mut last_cut = pts.len();
        let mut bent: u32 = 0;
        let mut cut_mark = None;
        // Where the walked steps begin, and the material then
        // (for smoothing the pass afterwards).
        let w0 = pts.len();
        let walk_mark = sim.checkpoint();
        tg.t[2] += t_link.elapsed().as_secs_f64();
        let t_walk = std::time::Instant::now();
        for k in 0..200_000 {
            let curv = if turns.is_empty() {
                0.6 / (r / 8.0)
            } else {
                turns.iter().sum::<f64>() / turns.len() as f64
            };
            let s = if k < 4 || curv.abs() * r > 1.0 {
                r / 8.0
            } else {
                r / 4.0
            };
            let st = if live() && wave_f.is_some() {
                let max_turn = if min_r > 0.0 {
                    (s / (min_r * r)).min(MAX_TURN)
                } else {
                    MAX_TURN
                };
                if trace() && asked("MITCAD_ADAPTIVE_TRACESTEP") {
                    eprintln!(
                        "   at {:.2?} field {:.2?} d {:.2}",
                        p,
                        wave_f.as_ref().and_then(|w| w.at(&co, p)).map(|v| v.0),
                        co.cell(p).map_or(-1.0, |n| co.d[n])
                    );
                }
                let h = if wall_line() > 0.0 {
                    let front = |p| {
                        wave_f
                            .as_ref()
                            .filter(|_| !cleanup)
                            .and_then(|w| w.at(&co, p))
                    };
                    let half = if even() > 0.0 { 0.5 * s } else { 0.0 };
                    let ahead = [half * dir[0], half * dir[1]];
                    wall_heading(space, p, ahead, s, front, sign, r)
                } else {
                    wave_f
                        .as_ref()
                        .and_then(|w| w.heading(&co, p, level.unwrap_or(0.0), sign, r))
                };
                // Where the field has no value (a cell at the
                // wall), sliding passes go on as they were going.
                let h = if h.is_none() && (cleanup || live_slide()) {
                    Some(dir)
                } else {
                    h
                };
                if h.is_none() {
                    live_why("no-heading", p, 0.0);
                }
                h.and_then(|h| {
                    live_step(
                        sim,
                        space,
                        p,
                        dir,
                        h,
                        s,
                        win.cap(s, dmax, r),
                        max_turn,
                        cleanup || live_slide(),
                    )
                })
            } else {
                next_step(
                    sim,
                    space,
                    p,
                    dir,
                    s,
                    curv * s,
                    win.cap(s, dmax, r),
                    prefer(&co, &wave_f, p),
                )
            };
            let Some(st) = st else {
                break;
            };
            // Smooth: a wall ahead is met in a bend, not a hook.
            let st = if smooth && bend > 0.0 {
                let st = bend_before_wall(sim, space, p, dir, s, st, bend, sign, bent > 0);
                // Bending, or easing back after a bend (a few steps).
                if st.turn.abs() <= s / bend + 1e-12 && st.turn.abs() >= s / bend - 1e-12 {
                    bent = 3;
                } else {
                    bent = bent.saturating_sub(1);
                }
                st
            } else {
                st
            };
            // A pass ends where it has gone a radius cutting nothing;
            // those steps are left out.
            let cuts = st.area > crumb;
            if !cuts {
                idle += s;
                let most = if live() && wave_f.is_some() {
                    // A long pass may go farther over cleared
                    // ground to come back round to its start (a ring whose
                    // last stretch the ring before cleared).
                    if live_close() && loop_mark.is_some() && walked > 8.0 * r {
                        live_idle_far().max(live_idle()) * r
                    } else {
                        live_idle() * r
                    }
                } else {
                    r
                };
                if idle > most {
                    if live() && wave_f.is_some() {
                        live_why("idle", p, 0.0);
                    }
                    break;
                }
            }
            clear_way(sim, p, st.to);
            win.push(dist2(p, st.to), st.area, r);
            stretch.push_back((s, st.area));
            stretch_l += s;
            stretch_a += st.area;
            while stretch_l > 1.5 * r + 1e-9
                && let Some((l, a)) = stretch.pop_front()
            {
                stretch_l -= l;
                stretch_a -= a;
            }
            best_stretch = best_stretch.max(stretch_a);
            if cuts {
                cut_area += st.area;
                idle = 0.0;
                last_cut = pts.len() + 1;
                cut_mark = Some(sim.checkpoint());
                cut_win = win.clone();
            }
            p = st.to;
            dir = st.dir;
            turns.push(st.turn / s);
            if turns.len() > 3 {
                turns.remove(0);
            }
            lo = [lo[0].min(p[0] - r), lo[1].min(p[1] - r)];
            hi = [hi[0].max(p[0] + r), hi[1].max(p[1] + r)];
            pts.push(p);
            // Live: a ring that has come round to its own start
            // ends there (not a second lap over what it has just cut).
            walked += s;
            if loop_mark.is_none() && walked >= 2.0 * r {
                loop_mark = Some(p);
            }
            if live_on
                && live_close()
                && walked > 8.0 * r
                && loop_mark.is_some_and(|m| dist2(p, m) < live_close_r() * r)
            {
                live_why("closed", p, 0.0);
                if spiral_on() && !cleanup && !floor.both_ways {
                    if !spiral_trailing() {
                        renew_at = 0.0;
                    }
                    loop_mark = None;
                    walked = 0.0;
                    laps += 1;
                } else {
                    closed = true;
                    // Dev knob `MITCAD_ADAPTIVE_LIVEKEEPBACK`: the way back round kept
                    // (no lead-out and link in its place); off (the 2-boss got
                    // longer, 7.07 -> 8.24 m).
                    if asked("MITCAD_ADAPTIVE_LIVEKEEPBACK") {
                        last_cut = pts.len();
                    }
                    break;
                }
            }
            // Spiral: the field kept up with the cut (from 6 r on: a
            // shorter pass may still be undone).
            total += s;
            renew_at -= s;
            round += st.turn;
            if spiral_trailing()
                && live_on
                && !cleanup
                && !floor.both_ways
                && total > 4.0 * r
                && round.abs() > std::f64::consts::PI
                && renew_at <= 0.0
            {
                let level = r - live_depth(space) + live_bias() * co.g;
                renew_at = if spiral_renew() < 1e8 {
                    spiral_renew()
                } else {
                    2.0
                } * r;
                before_laps.get_or_insert_with(|| co.d.clone());
                // What the last time saw (the distances are still as then).
                if even() == 0.0 && !trailing.is_empty() {
                    let done = match wave_f.as_mut() {
                        Some(w) if local_field() => {
                            live_field_update(&co, &live_wall, level, &trailing, w)
                        }
                        _ => false,
                    };
                    if !done {
                        wave_f = Some(live_field(&co, &live_wall, level));
                    }
                    trailing.clear();
                }
                co.refresh(sim, lap_lo, lap_hi);
                trailing = co.distances();
                if even() > 0.0 {
                    renewals.push_back(even_line::renewed(
                        &co,
                        sim,
                        line_at(level, r),
                        lap_lo,
                        lap_hi,
                        &trailing,
                    ));
                    if renewals.len() > EVEN_LAG
                        && let (Some(then), Some(w)) = (renewals.pop_front(), wave_f.as_mut())
                    {
                        then.put(&mut w.gd, nx);
                        renewed = true;
                    }
                }
                lap_lo = [p[0] - r, p[1] - r];
                lap_hi = [p[0] + r, p[1] + r];
                lap_changed.extend(trailing.iter().copied());
            }
            if spiral_on()
                && !spiral_trailing()
                && live_on
                && !cleanup
                && !floor.both_ways
                && total > 6.0 * r
                && renew_at <= 0.0
            {
                renew_at = spiral_renew() * r;
                before_laps.get_or_insert_with(|| co.d.clone());
                co.refresh(sim, lap_lo, lap_hi);
                lap_lo = [p[0] - r, p[1] - r];
                lap_hi = [p[0] + r, p[1] + r];
                let now = co.distances();
                if !now.is_empty() {
                    let level = r - live_depth(space) + live_bias() * co.g;
                    let done = match wave_f.as_mut() {
                        Some(w) if local_field() && even() == 0.0 => {
                            live_field_update(&co, &live_wall, level, &now, w)
                        }
                        _ => false,
                    };
                    if !done {
                        renewed = true;
                        wave_f = Some(field_of(&co, sim, &live_wall, level));
                    }
                    lap_changed.extend(now);
                }
            }
            lap_lo = [lap_lo[0].min(p[0] - r), lap_lo[1].min(p[1] - r)];
            lap_hi = [lap_hi[0].max(p[0] + r), lap_hi[1].max(p[1] + r)];
        }
        tg.t[3] += t_walk.elapsed().as_secs_f64();
        tg.passes += 1;
        let t_after = std::time::Instant::now();
        // Spiral: a pass undone after the field was made again on its way
        // takes that back too.
        macro_rules! undo_laps {
            () => {
                if !lap_changed.is_empty() || renewed {
                    co.refresh(sim, lo, hi);
                    let mut now = co.distances();
                    now.append(&mut lap_changed);
                    now.sort_unstable();
                    now.dedup();
                    for &n in &now {
                        let n = n as usize;
                        let bit = 1 << (n % 64);
                        if in_band(&co, n) {
                            band[n / 64] |= bit;
                        } else {
                            band[n / 64] &= !bit;
                        }
                    }
                    if !room_cache.is_empty() {
                        room_cache.fill([f64::NAN; 4]);
                    }
                    let level = r - live_depth(space) + live_bias() * co.g;
                    wave_f = Some(field_of(&co, sim, &live_wall, level));
                }
            };
        }
        // The steps after the last cut are left out (and what they took).
        if pts.len() > last_cut
            && let Some(cm) = &cut_mark
        {
            sim.rollback(cm);
            win = cut_win.clone();
        }
        pts.truncate(last_cut);
        // (`MITCAD_ADAPTIVE_PSMOOTH` rounds, 0 = off) the wave pass's
        // walked points smoothed (each to a quarter of each neighbour and
        // half itself, the ends kept), kept where each piece stays in the
        // area and within the limit cut again on the material as it was
        // before the walk; else as walked.
        let rounds = if floor.both_ways {
            pass_smoothing_bw()
        } else {
            pass_smoothing()
        };
        if wave_f.is_some() && rounds > 0 && cut_mark.is_some() && pts.len() >= w0 + 6 {
            let orig: Vec<[f64; 2]> = pts[w0 - 1..].to_vec();
            let mut q = orig.clone();
            for _ in 0..rounds {
                let prev = q.clone();
                for i in 1..q.len() - 1 {
                    q[i] = [
                        0.25 * prev[i - 1][0] + 0.5 * prev[i][0] + 0.25 * prev[i + 1][0],
                        0.25 * prev[i - 1][1] + 0.5 * prev[i][1] + 0.25 * prev[i + 1][1],
                    ];
                }
            }
            let lim = space.e * (1.0 + over());
            sim.rollback(&walk_mark);
            let ok = q.windows(2).all(|w| {
                let len = dist2(w[0], w[1]);
                let fits =
                    space.area.contains(w[1]) && space.clear(w[0], w[1], space.wall, len / 2.0);
                let (all, _) = sweep(sim, w[0], w[1]);
                clear_way(sim, w[0], w[1]);
                fits && all <= lim * len + 1e-9
            });
            if ok {
                for v in &q {
                    lo = [lo[0].min(v[0] - r), lo[1].min(v[1] - r)];
                    hi = [hi[0].max(v[0] + r), hi[1].max(v[1] + r)];
                }
                pts.truncate(w0 - 1);
                pts.extend(q);
            } else {
                sim.rollback(&walk_mark);
                for w in orig.windows(2) {
                    clear_way(sim, w[0], w[1]);
                }
            }
        }
        // Live with lumps: a front's pass that cuts less than the
        // room is undone and its start left as a lump for the clean-up.
        if live_on && live_lump() && !cleanup && cut_mark.is_some() {
            let len: f64 = pts[w0.saturating_sub(1)..]
                .windows(2)
                .map(|w| dist2(w[0], w[1]))
                .sum();
            let thin = live_thin() > 0.0
                && len < 6.0 * r
                && cut_area < live_thin() * space.e * len
                && !(thin_by_stretch() && best_stretch >= live_thin() * space.e * 1.5 * r);
            if len < live_room() * r || thin {
                sim.rollback(&pass_mark);
                undo_laps!();
                win = pass_win;
                for dj in -2..=2i64 {
                    for di in -2..=2i64 {
                        let (a, b) = (i + di, j + dj);
                        if a >= 0 && b >= 0 && (a as usize) < nx && (b as usize) < ny {
                            lumped[b as usize * nx + a as usize] = true;
                        }
                    }
                }
                // `MITCAD_ADAPTIVE_LUMPPATH` (of r): the cells along the
                // whole undone pass too (the strip it ran along is the same
                // lump).
                if let Some(w) = setting("MITCAD_ADAPTIVE_LUMPPATH")
                    .ok()
                    .and_then(|v| v.parse::<f64>().ok())
                    .filter(|w| *w > 0.0)
                {
                    let k = (w * r / co.g).ceil() as i64;
                    for q in &pts[w0.saturating_sub(1)..] {
                        let Some(c) = co.cell(*q) else { continue };
                        let (ci, cj) = ((c % nx) as i64, (c / nx) as i64);
                        for dj in -k..=k {
                            for di in -k..=k {
                                let (a, b) = (ci + di, cj + dj);
                                if di * di + dj * dj <= k * k
                                    && a >= 0
                                    && b >= 0
                                    && (a as usize) < nx
                                    && (b as usize) < ny
                                {
                                    lumped[b as usize * nx + a as usize] = true;
                                }
                            }
                        }
                    }
                }
                if trace() {
                    eprintln!("  lump left ({len:.1} mm, {cut_area:.1} mm2)");
                }
                tg.t[4] += t_after.elapsed().as_secs_f64();
                tg.exit_after += 1;
                continue;
            }
        }
        // The clean-up: a pass that cuts next to nothing is undone, and its
        // start not tried again.
        if cleanup && cut_mark.is_some() && cut_area < 0.1 * r * r {
            sim.rollback(&pass_mark);
            win = pass_win;
            for dj in -2..=2i64 {
                for di in -2..=2i64 {
                    let (a, b) = (i + di, j + dj);
                    if a >= 0 && b >= 0 && (a as usize) < nx && (b as usize) < ny {
                        spent[b as usize * nx + a as usize] = true;
                    }
                }
            }
            if trace() {
                eprintln!("  clean-up crumb undone ({cut_area:.2} mm2)");
            }
            tg.t[4] += t_after.elapsed().as_secs_f64();
            tg.exit_after += 1;
            continue;
        }
        if cut_mark.is_none() && moved {
            sim.rollback(&pass_mark);
            undo_laps!();
            win = pass_win;
            as_found.insert(n);
            climb_now = climb_was;
            tg.t[4] += t_after.elapsed().as_secs_f64();
            tg.exit_after += 1;
            continue;
        }
        if cut_mark.is_none() {
            // Nothing to cut from here: this cell and those round it.
            sim.rollback(&pass_mark);
            undo_laps!();
            win = pass_win;
            bury(&mut co, i, j);
            // (Come to along the floor, what it did before counts too.)
            if keep_nothing() > 0.0 && link == Link::Lift {
                nothing.push(n);
                round_cell(nx, ny, n, |c| nothing_at[c] = true);
            }
            tg.t[4] += t_after.elapsed().as_secs_f64();
            tg.exit_after += 1;
            continue;
        }
        // Measured as it will be cut (`MITCAD_ADAPTIVE_RECHECK`).
        let mut exact_back = None;
        if let Some(ex) = exact.as_mut() {
            let t_check = std::time::Instant::now();
            let back = (ex.sim.checkpoint(), ex.pos);
            // The last run's lead-out, where this pass did not take its place.
            if cut_back.is_none()
                && let (Some(last), Some((_, _, cut_len, _))) = (runs.last(), &pass_end)
            {
                let out = last.path.slice(*cut_len, last.path.length());
                ex.along(&out, floor);
            }
            let tol = (sim.hm * 0.5).min(0.05 * space.e);
            let room = |sg: &Segment| seg_room(space, sg, r / 8.0);
            let run = Run {
                start,
                path: fit_arcs(&pts, tol, arc_tolerance(tol, space.leave), &room),
                link,
                via: via.clone(),
                back: false,
            };
            let spots = ex.run(&run, entered || !runs.is_empty(), floor);
            tg.check += t_check.elapsed().as_secs_f64();
            if trace() || asked("MITCAD_ADAPTIVE_TRACEENG") {
                for (p, v) in &spots {
                    let walked_in = pts[w0.saturating_sub(1)..]
                        .iter()
                        .map(|q| dist2(*q, *p))
                        .fold(f64::INFINITY, f64::min);
                    eprintln!(
                        "  recheck: pass {pass_no} over {v:.1} at {p:.2?}, {walked_in:.2} from its walk, try {again}"
                    );
                }
            }
            if !spots.is_empty() && again < recheck() {
                again += 1;
                tg.again += 1;
                for (p, _) in spots {
                    match eased.iter_mut().find(|q| dist2(q.0, p) < 0.5 * r) {
                        Some(q) => q.1 *= 0.95,
                        None => eased.push((p, 0.95)),
                    }
                }
                ex.sim.rollback(&back.0);
                ex.pos = back.1;
                sim.rollback(&pass_mark);
                undo_laps!();
                win = pass_win;
                climb_now = climb_was;
                tg.t[4] += t_after.elapsed().as_secs_f64();
                tg.exit_after += 1;
                continue;
            }
            again = 0;
            exact_back = Some(back);
        }
        tg.t[4] += t_after.elapsed().as_secs_f64();
        if !nothing.is_empty() {
            // (Its way to the start cuts too where it is at the floor.)
            let way: Vec<[f64; 2]> = if link == Link::Feed {
                std::iter::once(at).chain(via.samples(r / 4.0)).collect()
            } else {
                Vec::new()
            };
            let near = keep_nothing() * r;
            let (keep, back): (Vec<usize>, Vec<usize>) = nothing.iter().partition(|&&c| {
                let p = co.pos(c);
                way.iter().chain(&pts).all(|q| dist2(*q, p) > near)
            });
            if !back.is_empty() {
                for c in back {
                    round_cell(nx, ny, c, |c| nothing_at[c] = false);
                }
                for &c in &keep {
                    round_cell(nx, ny, c, |c| nothing_at[c] = true);
                }
                nothing = keep;
            }
        }
        let t_field = std::time::Instant::now();
        co.refresh(sim, lo, hi);
        if keep_left() && !keep_left_by_d() {
            // Starts left at the link come back only
            // where this pass changed the material near them.
            let m = keep_left_margin() * r;
            let i0 = (((lo[0] - m - co.x0) / co.g).floor().max(0.0) as usize).min(nx);
            let j0 = (((lo[1] - m - co.y0) / co.g).floor().max(0.0) as usize).min(ny);
            let i1 = (((hi[0] + m - co.x0) / co.g).ceil().max(0.0) as usize + 1).min(nx);
            let j1 = (((hi[1] + m - co.y0) / co.g).ceil().max(0.0) as usize + 1).min(ny);
            for jj in j0..j1 {
                for ii in i0..i1 {
                    left_at[jj * nx + ii] = false;
                }
            }
        }
        let mut changed = co.distances();
        let mut touched: Vec<u32> = Vec::new();
        if !lap_changed.is_empty() {
            changed.append(&mut lap_changed);
            changed.sort_unstable();
            changed.dedup();
            // (The even line's field may have been renewed there.)
            if even() > 0.0 {
                touched.clone_from(&changed);
            }
            // (What the steps left out at its end changed is as it was.)
            if let Some(d) = &before_laps {
                changed.retain(|&n| d[n as usize].to_bits() != co.d[n as usize].to_bits());
            }
        } else if even() > 0.0 {
            touched.clone_from(&changed);
        }
        if live_on && changed.is_empty() {
            // Nothing the starts are found by has changed: the same pass
            // would come next, for ever. Undone, its start not tried again.
            sim.rollback(&pass_mark);
            if let (Some(ex), Some(back)) = (exact.as_mut(), exact_back) {
                ex.sim.rollback(&back.0);
                ex.pos = back.1;
            }
            win = pass_win;
            co.refresh(sim, lo, hi);
            co.distances();
            if renewed {
                let level = r - live_depth(space) + live_bias() * co.g;
                wave_f = Some(field_of(&co, sim, &live_wall, level));
            }
            let left = if skip_lumps { &mut lumped } else { &mut spent };
            for dj in -2..=2i64 {
                for di in -2..=2i64 {
                    let (a, b) = (i + di, j + dj);
                    if a >= 0 && b >= 0 && (a as usize) < nx && (b as usize) < ny {
                        left[b as usize * nx + a as usize] = true;
                    }
                }
            }
            if trace() {
                eprintln!("  pass undone, no distance changed ({cut_area:.2} mm2)");
            }
            tg.t[5] += t_field.elapsed().as_secs_f64();
            tg.exit_after += 1;
            continue;
        }
        for &n in &changed {
            let n = n as usize;
            let bit = 1 << (n % 64);
            if in_band(&co, n) {
                band[n / 64] |= bit;
            } else {
                band[n / 64] &= !bit;
            }
        }
        if !room_cache.is_empty() {
            // Forget the rooms within reach of a changed distance (a room
            // walks at most about twice its length from its start).
            if let Some((i0, j0, i1, j1)) = box_of(&changed, nx) {
                let reach = ((2.0 * BEHIND_REACH.max(2.0) * r * 1.8) / co.g).ceil() as usize + 4;
                let (a0, b0) = (i0.saturating_sub(reach), j0.saturating_sub(reach));
                let (a1, b1) = ((i1 + reach + 1).min(nx), (j1 + reach + 1).min(ny));
                for jj in b0..b1 {
                    for ii in a0..a1 {
                        room_cache[jj * nx + ii] = [f64::NAN; 4];
                    }
                }
            }
        }
        if keep_left() && keep_left_by_d() {
            // (`MITCAD_ADAPTIVE_KEEPLEFTD`): only where the start's own distance
            // to the material changed.
            for &n in &changed {
                left_at[n as usize] = false;
            }
        }
        tg.t[5] += t_field.elapsed().as_secs_f64();
        let t_live = std::time::Instant::now();
        if live() && wave_f.is_some() && !cleanup {
            let level = r - live_depth(space) + live_bias() * co.g;
            let done = match wave_f.as_mut() {
                Some(w) if even() > 0.0 => {
                    even_line::renewed(&co, sim, line_at(level, r), lo, hi, &touched)
                        .put(&mut w.gd, nx);
                    true
                }
                Some(w) if local_field() => live_field_update(&co, &live_wall, level, &changed, w),
                _ => false,
            };
            if !done {
                wave_f = Some(live_field(&co, &live_wall, level));
            }
        }
        tg.t[6] += t_live.elapsed().as_secs_f64();
        let t_fit = std::time::Instant::now();
        // The material changed: starts that cut nothing may cut now.
        co.dead.iter_mut().for_each(|d| *d = false);
        // Kept to the walked line within a small share of the depth (at a
        // low engagement half a cell moved the load a fifth).
        let tol = (sim.hm * 0.5).min(0.05 * space.e);
        // Out along an arc through cleared ground, turning away from the
        // material (smooth: where the next link does not take it over, so
        // the cut and the lead-out are kept apart).
        let out = match pts[..] {
            [.., a, b] if dist2(a, b) > 1e-9 => {
                let l = dist2(a, b);
                let d = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
                let out = arc_clear(sim, space, b, d, sign, lead_r, LEAD_OUT);
                win.push(out.windows(2).map(|w| dist2(w[0], w[1])).sum(), 0.0, r);
                Some((b, d, out))
            }
            _ => None,
        };
        pass_end = None;
        let atol = arc_tolerance(tol, space.leave);
        let step = r / 8.0;
        let room = |sg: &Segment| seg_room(space, sg, step);
        let fit = |q: &[[f64; 2]]| fit_arcs(q, tol, atol, &room);
        let (path, end) = if smooth {
            let mut path = fit(&pts);
            let cut_len = path.length();
            if let Some((b, d, out)) = out {
                if out.len() > 1 {
                    path = path.joined(&fit(&out));
                }
                pass_end = Some((b, d, cut_len, simplify(&out, tol)));
            }
            let end = path.end().unwrap_or(p);
            (path, end)
        } else {
            if let Some((_, _, out)) = out {
                pts.extend(out.into_iter().skip(1));
            }
            let path = fit(&pts);
            let end = path.end().unwrap_or(*pts.last().expect("points"));
            (path, end)
        };
        // A long arc sets the level the next ones step on from.
        if pts.len() >= 32 {
            wave_level = level.or(wave_level);
        }
        if trace() {
            let ge = pts
                .last()
                .and_then(|&q| wave_f.as_ref().and_then(|w| w.at(&co, q)))
                .map(|(l, _)| l);
            let gs: Vec<String> = pts
                .iter()
                .step_by(8)
                .filter_map(|&q| wave_f.as_ref().and_then(|w| w.at(&co, q)))
                .map(|(l, _)| format!("{l:.1}"))
                .collect();
            eprintln!(
                "  cut to {:.2?} ({} points) level {level:.2?} G end {ge:.2?} along [{}]",
                pts.last(),
                pts.len(),
                gs.join(" ")
            );
            if asked("MITCAD_ADAPTIVE_TRACEPTS") {
                let ps: Vec<String> = pts
                    .iter()
                    .step_by(2)
                    .map(|q| format!("{:.2},{:.2}", q[0], q[1]))
                    .collect();
                eprintln!("  pts {}", ps.join(" "));
            }
        }
        if trace() && laps > 0 {
            eprintln!("  spiral: {laps} times round");
        }
        last_closed = closed;
        // Live: a long pass marks where the front is.
        split = None;
        split_cells = None;
        let long = pts.windows(2).map(|w| dist2(w[0], w[1])).sum::<f64>();
        if live_on && long >= 2.0 * r {
            front_at = Some(p0);
            if split_long() > 0.0 && !cleanup {
                let was: f64 = last_long.windows(2).map(|w| dist2(w[0], w[1])).sum();
                if let (Some(&a0), Some(&a1), Some(&b1)) =
                    (last_long.first(), last_long.last(), pts.last())
                    && long < 0.7 * was
                    && dist2(a0, p0) < 3.0 * r
                    && dist2(a1, b1) > 3.0 * r
                {
                    if trace() {
                        eprintln!("  front in two: {long:.1} mm after {was:.1}");
                    }
                    split = Some(std::mem::take(&mut last_long));
                }
                last_long.clone_from(&pts);
            }
        }
        tg.fit += t_fit.elapsed().as_secs_f64();
        entered_any = true;
        at = end;
        at_dir = path.end().map(|_| path.tangent_at(path.length()));
        cut_back = None;
        runs.push(Run {
            start,
            path,
            link,
            via,
            back: false,
        });
        // (A scrap a wall corner kept turns nothing: the long passes go
        // to and fro.)
        if alternate && runs.last().is_some_and(|run| run.path.length() >= 2.0 * r) {
            climb_now = !climb_now;
        }
    }
    if let (Some(full), Some(last)) = (cut_back.take(), runs.last_mut()) {
        last.path = full;
    }
    // Material left inside the part (away from its edge, which the wall
    // loops clear): the walk did not clear it.
    let left = (0..nx * ny).any(|n| {
        let (i, j) = ((n % nx) as i64, (n / nx) as i64);
        co.ok[n]
            && co.d[n] < r - g
            && (-1..=1).all(|di| {
                (-1..=1).all(|dj| {
                    let (a, b) = (i + di, j + dj);
                    a >= 0
                        && b >= 0
                        && (a as usize) < nx
                        && (b as usize) < ny
                        && co.ok[b as usize * nx + a as usize]
                })
            })
    });
    sim.rollback(&mark);
    *pos = pos0;
    if runs.is_empty() {
        return None;
    }
    *pos = simulate(sim, &runs, *pos, entered, floor);
    if let Some(p) = *pos {
        *cur = [p[0], p[1]];
    }
    *first = false;
    Some(if left {
        Walked::Part(runs, Cleared(co, free))
    } else {
        Walked::All(runs)
    })
}

/// A pass's cut end, its direction there, the cut's length along the
/// run's path and the lead-out after it.
type PassEnd = ([f64; 2], [f64; 2], f64, Vec<[f64; 2]>);

/// A corner's tangent arc: from, to, center, counter-clockwise.
type Fillet = ([f64; 2], [f64; 2], [f64; 2], bool);

/// The radii a smooth link tries (of the tool's radius), largest first:
/// the bench found larger ones longer for no time
/// saved (at 600 mm/s² a millimetre takes the feed round).
const LINK_RADII: [f64; 4] = [0.25, 0.175, 0.125, 0.075];

/// The radii a smooth link tries, largest first: dev knob
/// `MITCAD_ADAPTIVE_LINKR` (smooth motion over cycle time) puts larger ones (up to that share of the tool's
/// radius) before [`LINK_RADII`].
fn link_radii() -> Vec<f64> {
    static R: Once<Vec<f64>> = Once::new();
    R.get_or_init(|| {
        let most = setting("MITCAD_ADAPTIVE_LINKR")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(1.0);
        let mut v: Vec<f64> = [1.0, 0.75, 0.5, 0.35]
            .iter()
            .map(|k| k * most)
            .filter(|&k| k > LINK_RADII[0] + 1e-9)
            .collect();
        v.extend(LINK_RADII);
        v
    })
    .clone()
}

/// How much longer than the straight way a smooth link may be, in its
/// radius: half a turn round.
const LINK_SLACK: f64 = std::f64::consts::PI;

/// Dev knob `MITCAD_ADAPTIVE_LINKSLACK`: [`LINK_SLACK`] in half
/// turns (1 by default, 3 with the wave knob on): more lets a link loop
/// round at a larger radius,
/// a teardrop at the walls.
fn link_slack() -> f64 {
    static K: Once<f64> = Once::new();
    LINK_SLACK
        * *K.get_or_init(|| {
            setting("MITCAD_ADAPTIVE_LINKSLACK")
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(if wave() > 0.0 { 3.0 } else { 1.0 })
        })
}

/// A smooth way at the floor from `at`, the tool going along `out`
/// (the last run's end), to `start` going along `into` (the next lead-in's
/// start): an arc, a straight line and an arc, each tangent (a Dubins path,
/// [`smooth_ways`]), at the largest radius of [`LINK_RADII`] that
/// [`link_ok`] passes, no longer than the straight way and [`LINK_SLACK`]
/// of its radius. With `free_head`, where none passes, one straight off
/// `at` (a pass ends against the wall: no room to turn) and smooth into
/// the lead-in. Cleared on `sim` as the path will cut it. None where there
/// is none: the caller links as before.
fn smooth_link(
    sim: &mut Sim,
    space: &Space,
    at: [f64; 2],
    out: [f64; 2],
    start: [f64; 2],
    into: [f64; 2],
    free_head: bool,
) -> Option<Path> {
    let r = sim.radius;
    let straight = dist2(at, start);
    let off = [(start[0] - at[0]) / straight, (start[1] - at[1]) / straight];
    let heads: &[[f64; 2]] = if free_head && straight > 1e-6 {
        &[out, off]
    } else {
        &[out]
    };
    for &head in heads {
        for k in link_radii() {
            let radius = k * r;
            for way in smooth_ways(at, head, start, into, radius) {
                if way.length() > straight + link_slack() * radius || !link_ok(sim, space, &way) {
                    continue;
                }
                for w in way.samples(r / 8.0).windows(2) {
                    clear_way(sim, w[0], w[1]);
                }
                return Some(way);
            }
        }
    }
    None
}

/// How far an arc of a link may bulge past the chords its clearance is
/// checked along (mm); the chords keep that much more room.
const LINK_SAG: f64 = 1e-4;

/// Whether `way` keeps the tool where its center may go and cuts no more
/// per length than a link may (within the limit, as [`link_down`]). Its
/// lines are checked as the walk's ways are ([`way_clear`]); its arcs by
/// chords short enough that the arc bulges past them by [`LINK_SAG`] at
/// most, each with that much more room (sampled at the walk's step alone,
/// a small arc between two samples went past the wall).
fn link_ok(sim: &Sim, space: &Space, way: &Path) -> bool {
    let r = sim.radius;
    let step = r / 8.0;
    way.segs.iter().all(|sg| seg_room(space, sg, step))
        && way.samples(step).windows(2).all(|w| {
            let (a, b) = (w[0], w[1]);
            sweep(sim, a, b).0 <= (1.0 + over()) * space.e * dist2(a, b).max(r / 16.0)
        })
}

/// Whether the segment keeps the tool's center where it may go: a line
/// as the walk's ways are ([`way_clear`], checked every `step`), an arc
/// along chords it bulges past by [`LINK_SAG`] at most, each with that
/// much more room.
fn seg_room(space: &Space, sg: &Segment, step: f64) -> bool {
    let clear = |a: [f64; 2], b: [f64; 2], wall: f64| {
        space.area.contains(b) && space.clear(a, b, wall, step)
    };
    match sg.arc {
        None => clear(sg.start, sg.end, space.wall),
        Some((c, ccw)) => {
            let rho = dist2(sg.start, c);
            let sweep = crate::toolpath::arc_sweep(sg.start, sg.end, c, ccw);
            let da = 2.0 * (1.0 - LINK_SAG / rho).max(-1.0).acos();
            let n = ((sweep.abs() / da).ceil() as usize).max(1);
            let a0 = (sg.start[1] - c[1]).atan2(sg.start[0] - c[0]);
            let pt = |k: usize| {
                if k == n {
                    sg.end
                } else {
                    let a = a0 + sweep * k as f64 / n as f64;
                    [c[0] + rho * a.cos(), c[1] + rho * a.sin()]
                }
            };
            (0..n).all(|k| clear(pt(k), pt(k + 1), space.wall + LINK_SAG))
        }
    }
}

/// The turn (rad) a join of the arcs fitted to a pass may make where the
/// pass's points turned less (a chord and the arc through its ends part
/// by half the arc's angle): about 11 degrees, taken at the feed.
const FIT_JOIN: f64 = 0.2;

/// How far an arc fitted to a pass may be from its points: the
/// lines' own tolerance (`tol`), at most 0.02 mm, and no more than a fifth
/// of the stock left on the walls (0.01 mm with none).
fn arc_tolerance(tol: f64, leave: f64) -> f64 {
    let stock = if leave > 0.0 { leave / 5.0 } else { 0.01 };
    tol.min(0.02).min(stock)
}

/// Arcs and lines for the points of a pass, from each point the
/// piece that reaches farthest. An arc goes through every point it stands
/// for within `atol`, turns one way by at most half a turn, bulges past
/// none of its chords by more than `tol` (the lines' own tolerance: a
/// line leaves out points that far off it), turns at either join no more
/// than the points did there or [`FIT_JOIN`], and keeps the tool's center where it may go (`room`,
/// [`seg_room`]). A line keeps the points it leaves out within `tol`.
/// The walk's replay of the runs measures the arcs as they are cut.
fn fit_arcs(pts: &[[f64; 2]], tol: f64, atol: f64, room: &dyn Fn(&Segment) -> bool) -> Path {
    // Without repeated points.
    let mut p: Vec<[f64; 2]> = Vec::new();
    for &q in pts {
        if p.last().is_none_or(|&l| dist2(l, q) > 1e-9) {
            p.push(q);
        }
    }
    let n = p.len();
    if n < 3 {
        return Path::polyline(&p);
    }
    let unit = |a: [f64; 2], b: [f64; 2]| {
        let l = dist2(a, b);
        [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
    };
    let angle =
        |u: [f64; 2], v: [f64; 2]| (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
    // The turn of the polyline at each inner point.
    let turn: Vec<f64> = (0..n)
        .map(|k| {
            if k == 0 || k == n - 1 {
                0.0
            } else {
                angle(unit(p[k - 1], p[k]), unit(p[k], p[k + 1])).abs()
            }
        })
        .collect();
    // The most a join may turn at point `k`: as much as the points did
    // there, or a small turn a controller takes at the feed.
    let join = |k: usize| turn[k].max(FIT_JOIN);
    // The arc from point `i` (the tool going along `into`) to `j` through
    // those between, if it fits.
    let arc = |i: usize, j: usize, into: [f64; 2]| -> Option<Segment> {
        let m = (i + j) / 2;
        let (a, b, c) = (p[i], p[m], p[j]);
        let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
        if d.abs() < 1e-12 {
            return None;
        }
        let sq = |q: [f64; 2]| q[0] * q[0] + q[1] * q[1];
        let center = [
            (sq(a) * (b[1] - c[1]) + sq(b) * (c[1] - a[1]) + sq(c) * (a[1] - b[1])) / d,
            (sq(a) * (c[0] - b[0]) + sq(b) * (a[0] - c[0]) + sq(c) * (b[0] - a[0])) / d,
        ];
        let rho = dist2(a, center);
        let chord = dist2(a, c);
        if !rho.is_finite() || rho < 4.0 * atol || rho > 1e4 * chord {
            return None;
        }
        // Counter-clockwise when the points turn left.
        let ccw = d > 0.0;
        let sweep = crate::toolpath::arc_sweep(a, c, center, ccw);
        if sweep.abs() > std::f64::consts::PI {
            return None;
        }
        // Every point on it within the tolerance, in order along it.
        let mut last = 0.0;
        for q in &p[i..=j] {
            if (dist2(*q, center) - rho).abs() > atol {
                return None;
            }
            // (From the start to itself `arc_sweep` is a full turn.)
            let s = if dist2(a, *q) < 1e-9 {
                0.0
            } else {
                crate::toolpath::arc_sweep(a, *q, center, ccw).abs()
            };
            if s + 1e-9 < last || s > sweep.abs() + 1e-9 {
                return None;
            }
            last = s;
        }
        // Each chord's bulge.
        for w in p[i..=j].windows(2) {
            let h = dist2(w[0], w[1]) / 2.0;
            if rho - (rho * rho - h * h).max(0.0).sqrt() > 0.5 * tol {
                return None;
            }
        }
        // The tangents at its ends within the polyline's turn there.
        let tangent = |q: [f64; 2]| {
            let r = [q[0] - center[0], q[1] - center[1]];
            let l = r[0].hypot(r[1]);
            if ccw {
                [-r[1] / l, r[0] / l]
            } else {
                [r[1] / l, -r[0] / l]
            }
        };
        let off = if j + 1 < n {
            unit(p[j], p[j + 1])
        } else {
            unit(p[j - 1], p[j])
        };
        if angle(into, tangent(a)).abs() > join(i) + 1e-9
            || angle(tangent(c), off).abs() > join(j) + 1e-9
        {
            return None;
        }
        let sg = Segment {
            start: a,
            end: c,
            arc: Some((center, ccw)),
        };
        room(&sg).then_some(sg)
    };
    // The farthest a line from `i` reaches with the points between within
    // `tol` of it.
    let line_to = |i: usize| -> usize {
        let mut j = i + 1;
        while j + 1 < n {
            let chord = Segment {
                start: p[i],
                end: p[j + 1],
                arc: None,
            };
            if p[i + 1..=j]
                .iter()
                .any(|q| crate::ops::path::seg_distance(&chord, *q) > tol)
            {
                break;
            }
            j += 1;
        }
        j
    };
    let mut path = Path::default();
    let mut i = 0;
    while i + 1 < n {
        let into = if path.is_empty() {
            unit(p[0], p[1])
        } else {
            path.tangent_at(path.length())
        };
        let jl = line_to(i);
        let mut best: Option<(usize, Segment)> = None;
        let mut j = i + 2;
        while j < n {
            match arc(i, j, into) {
                Some(sg) => best = Some((j, sg)),
                None if best.is_some() => break,
                None => {}
            }
            if j > i + 8 && best.is_none() {
                break;
            }
            j += 1;
        }
        match best {
            Some((j, sg)) if j > jl => {
                let len = crate::ops::path::seg_length(&sg);
                path.push(sg, len);
                i = j;
            }
            _ => {
                path.line(p[i], p[jl]);
                i = jl;
            }
        }
    }
    path
}

/// The polyline link `way` (from where the tool is to the next start, at
/// the floor) rounded: from the tool's direction `out` onto its
/// first stretch, and from its last onto the lead-in's `into`, by tangent
/// arcs and a line ([`smooth_ways`]), and each corner between by a tangent
/// arc, at the largest radius of [`LINK_RADII`] (a corner's smaller where
/// its stretches are short) that [`link_ok`] passes; first pulled
/// straight where the straight way passes. With `free_head`, straight
/// off `out` where there is no room to turn. Cleared on `sim` as it will
/// be cut. None where none passes.
fn rounded_link(
    sim: &mut Sim,
    space: &Space,
    way: &[[f64; 2]],
    out: [f64; 2],
    into: [f64; 2],
    free_head: bool,
) -> Option<Path> {
    let r = sim.radius;
    // Without repeated points.
    let mut p: Vec<[f64; 2]> = Vec::new();
    for &q in way {
        if p.last().is_none_or(|&l| dist2(l, q) > 1e-6) {
            p.push(q);
        }
    }
    if p.len() < 2 {
        return None;
    }
    // Pulled straight: from each point on to the farthest the straight
    // way reaches (the coarse grid's stairs and short stretches gone).
    let mut pulled = vec![p[0]];
    let mut i = 0;
    while i + 1 < p.len() {
        let j = (i + 1..p.len())
            .rev()
            .find(|&j| j == i + 1 || link_ok(sim, space, &Path::polyline(&[p[i], p[j]])))
            .expect("the next point");
        pulled.push(p[j]);
        i = j;
    }
    let p = pulled;
    let n = p.len();
    let dirs: Vec<[f64; 2]> = p
        .windows(2)
        .map(|w| {
            let l = dist2(w[0], w[1]);
            [(w[1][0] - w[0][0]) / l, (w[1][1] - w[0][1]) / l]
        })
        .collect();
    let lens: Vec<f64> = p.windows(2).map(|w| dist2(w[0], w[1])).collect();
    let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
    let dot = |a: [f64; 2], b: [f64; 2]| a[0] * b[0] + a[1] * b[1];
    for k in link_radii() {
        let rho = k * r;
        // How far along each stretch its ends are taken by the turns.
        let m = lens.len();
        let mut take_in = vec![0.0; m];
        let mut take_out = vec![0.0; m];
        // The corners: a tangent arc each, its tangent length within
        // half of each stretch beside it.
        let mut fillet: Vec<Option<Fillet>> = vec![None; n];
        for i in 1..n - 1 {
            let (a, b) = (dirs[i - 1], dirs[i]);
            let turn = cross(a, b).atan2(dot(a, b));
            if turn.abs() < 1e-3 {
                continue;
            }
            let half = (turn.abs() / 2.0).tan();
            let t = (rho * half).min(0.45 * lens[i - 1]).min(0.45 * lens[i]);
            let radius = t / half;
            let x = [p[i][0] - a[0] * t, p[i][1] - a[1] * t];
            let e = [p[i][0] + b[0] * t, p[i][1] + b[1] * t];
            let ccw = turn > 0.0;
            let sgn = if ccw { 1.0 } else { -1.0 };
            let c = [x[0] - sgn * a[1] * radius, x[1] + sgn * a[0] * radius];
            take_out[i - 1] = t;
            take_in[i] = t;
            fillet[i] = Some((x, e, c, ccw));
        }
        // The ends: onto the first stretch and off the last by a smooth
        // way, each within what the corners leave of its stretch.
        let room0 = lens[0] - take_out[0];
        let a0 = if m == 1 { 0.45 * lens[0] } else { 0.9 * room0 }.min(4.0 * rho);
        let room1 = lens[m - 1] - take_in[m - 1];
        let b1 = if m == 1 { 0.45 * lens[0] } else { 0.9 * room1 }.min(4.0 * rho);
        let first = [p[0][0] + dirs[0][0] * a0, p[0][1] + dirs[0][1] * a0];
        let last = [
            p[n - 1][0] - dirs[m - 1][0] * b1,
            p[n - 1][1] - dirs[m - 1][1] * b1,
        ];
        let piece = |a: [f64; 2], ta: [f64; 2], b: [f64; 2], tb: [f64; 2]| {
            smooth_ways(a, ta, b, tb, rho)
                .into_iter()
                .find(|w| link_ok(sim, space, w))
        };
        // Off the tool's direction where there is room; straight where
        // not (a pass ends against the wall), the rest still rounded.
        let head = match piece(p[0], out, first, dirs[0]) {
            Some(h) => h,
            None if free_head => {
                let mut h = Path::default();
                h.line(p[0], first);
                h
            }
            None => continue,
        };
        let Some(tail) = piece(last, dirs[m - 1], p[n - 1], into) else {
            continue;
        };
        let mut path = head;
        let mut at = first;
        for &(x, e, c, ccw) in fillet.iter().flatten() {
            if dist2(at, x) > 1e-9 {
                path.line(at, x);
            }
            path.arc(x, e, c, ccw);
            at = e;
        }
        if dist2(at, last) > 1e-9 {
            path.line(at, last);
        }
        path = path.joined(&tail);
        if !link_ok(sim, space, &path) {
            continue;
        }
        for w in path.samples(r / 8.0).windows(2) {
            clear_way(sim, w[0], w[1]);
        }
        return Some(path);
    }
    None
}

/// Dev knob `MITCAD_ADAPTIVE_KEEPNONE` (of r, 5; 0 = off): a start that cut
/// nothing is tried again only after a pass has come this near.
fn keep_nothing() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_KEEPNONE")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(5.0)
    })
}

/// `with` each cell of the grid [`bury`] marks round the cell `n`.
fn round_cell(nx: usize, ny: usize, n: usize, mut with: impl FnMut(usize)) {
    let (i, j) = (n % nx, n / nx);
    for b in j.saturating_sub(2)..(j + 3).min(ny) {
        for a in i.saturating_sub(2)..(i + 3).min(nx) {
            with(b * nx + a);
        }
    }
}

/// Marks the cell (`i`, `j`) and those round it as starts that cut
/// nothing.
fn bury(co: &mut Coarse, i: i64, j: i64) {
    for dj in -2..=2i64 {
        for di in -2..=2i64 {
            let (a, b) = (i + di, j + dj);
            if a >= 0 && b >= 0 && (a as usize) < co.nx && (b as usize) < co.ny {
                co.dead[b as usize * co.nx + a as usize] = true;
            }
        }
    }
}

/// The way at the floor to `start` from the nearest place (through ground
/// clear of the material) the tool may come down at, from there (Stock
/// Offset); cleared on the material. None where there is none, or the way
/// would cut.
fn way_from_safe_ground(
    sim: &mut Sim,
    co: &Coarse,
    space: &Space,
    start: [f64; 2],
    free: f64,
) -> Option<Vec<[f64; 2]>> {
    let r = sim.radius;
    let (_, n) = nearest_way(co, start, free, |n| {
        space.area.contains(co.pos(n)) && space.may_come_down(co.pos(n), r)
    });
    let n = n?;
    let q = co.pos(n);
    let via = link_down(sim, co, space, None, q, start, free, None)?;
    let mut way = vec![q];
    way.extend(via.segs.iter().map(|s| s.end));
    Some(way)
}

/// The way at the floor to `start` from the nearest place (through ground
/// clear of the material) where the tool, grown by `margin`, is clear of
/// all material left on `sim` (floor this operation has cut, or outside
/// the stock) and may come down (Stock Offset); cleared on the material.
/// None where there is none, or the way would cut.
fn way_from_cut_ground(
    sim: &mut Sim,
    co: &Coarse,
    space: &Space,
    start: [f64; 2],
    free: f64,
    margin: f64,
) -> Option<Vec<[f64; 2]>> {
    let r = sim.radius;
    let (_, n) = {
        let sim: &Sim = sim;
        nearest_way(co, start, free, |n| {
            let q = co.pos(n);
            // (Every cell a way goes through is inside the area; a coarse
            // cell with material holds some within its half diagonal.)
            co.d[n] + 0.71 * co.g >= r + margin
                && space.may_come_down(q, r)
                && !sim.material_within(q, r + margin)
        })
    };
    let q = co.pos(n?);
    let via = link_down(sim, co, space, None, q, start, free, None)?;
    let mut way = vec![q];
    way.extend(via.segs.iter().map(|s| s.end));
    Some(way)
}

/// Dev knob `MITCAD_ADAPTIVE_LANDCUT`: with Stock Contours, a lifted
/// link comes down on floor this operation has cut, the tool clear of the
/// material by this margin (mm); off (down outside the stock) unless set.
fn land_cut() -> Option<f64> {
    static L: Once<Option<f64>> = Once::new();
    *L.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_LANDCUT")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
    })
}

/// The way at the floor to `start` from the nearest place outside the
/// stock (`air`: the tool clear of it by its radius), cleared on the
/// material; None where there is none or the way would cut.
fn way_from_outside(
    sim: &mut Sim,
    co: &Coarse,
    space: &Space,
    air: Air,
    start: [f64; 2],
    free: f64,
) -> Option<Vec<[f64; 2]>> {
    let r = sim.radius;
    // (Every cell a way goes through is inside the area.) Towards the
    // stock's nearest side, the nearest cell outside it; of two as near the
    // lower one.
    let [lo, hi] = air.clear;
    let least = |m: usize| {
        let p = co.pos(m);
        (p[0] - (lo[0] - r))
            .min(hi[0] + r - p[0])
            .min(p[1] - (lo[1] - r))
            .min(hi[1] + r - p[1])
            .max(0.0)
    };
    let mut best: Option<(f64, usize)> = None;
    ways_towards(co, start, free, least, |m, d, all| {
        if best.is_some_and(|b| all > b.0 + 1e-6) {
            return true;
        }
        if air.outside(co.pos(m), r) && best.is_none_or(|b| d < b.0 || (d == b.0 && m < b.1)) {
            best = Some((d, m));
        }
        false
    });
    let (_, n) = best?;
    let q = co.pos(n);
    let via = link_down(sim, co, space, None, q, start, free, None)?;
    let mut way = vec![q];
    way.extend(via.segs.iter().map(|s| s.end));
    Some(way)
}

/// The length of the ways to the cells, infinite where not reached: a
/// table used again by the next search on the thread, only the cells
/// reached put back.
struct Ways {
    dist: Vec<f64>,
    set: Vec<usize>,
}

thread_local! {
    static WAYS: std::cell::RefCell<Vec<Ways>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl Ways {
    fn new(n: usize) -> Ways {
        WAYS.with(|w| w.borrow_mut().pop())
            .filter(|w| w.dist.len() == n)
            .unwrap_or_else(|| Ways {
                dist: vec![f64::INFINITY; n],
                set: Vec::new(),
            })
    }

    fn set(&mut self, n: usize, d: f64) {
        if self.dist[n] == f64::INFINITY {
            self.set.push(n);
        }
        self.dist[n] = d;
    }
}

impl std::ops::Deref for Ways {
    type Target = [f64];
    fn deref(&self) -> &[f64] {
        &self.dist
    }
}

impl Drop for Ways {
    fn drop(&mut self) {
        if self.dist.is_empty() {
            return;
        }
        let mut w = Ways {
            dist: std::mem::take(&mut self.dist),
            set: std::mem::take(&mut self.set),
        };
        for n in w.set.drain(..) {
            w.dist[n] = f64::INFINITY;
        }
        // (Not there any more while the thread ends.)
        let mut w = Some(w);
        let _ = WAYS.try_with(|p| {
            if let Ok(mut p) = p.try_borrow_mut()
                && p.len() < 4
            {
                p.extend(w.take());
            }
        });
        if let Some(w) = &mut w {
            // (Nothing left for its own drop to put back.)
            w.dist = Vec::new();
        }
    }
}

/// The length of the way at the floor from `from` to every cell, through
/// cells the tool's center may be in clear of the material (`free` from
/// it); infinite where there is none (or not `down`: the tool not down).
fn ways_from(co: &Coarse, from: [f64; 2], free: f64, down: bool) -> Ways {
    ways_until(co, from, free, down, |_, _| false)
}

/// Dev knob `MITCAD_ADAPTIVE_EARLY`: the ways to one cell (or the
/// nearest of a kind) stop when it is reached (the same way back); on.
fn early_stop() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_EARLY").map_or(true, |v| v != "0"))
}

/// The nearest cell (by the ways from `from`, the lowest index on a tie)
/// that `want` takes, and the ways as far as found.
fn nearest_way(
    co: &Coarse,
    from: [f64; 2],
    free: f64,
    want: impl Fn(usize) -> bool,
) -> (Ways, Option<usize>) {
    if !early_stop() {
        let dist = ways_from(co, from, free, true);
        let n = (0..dist.len())
            .filter(|&n| dist[n].is_finite() && want(n))
            .min_by(|&a, &b| dist[a].total_cmp(&dist[b]));
        return (dist, n);
    }
    let mut best: Option<(f64, usize)> = None;
    let dist = ways_until(co, from, free, true, |m, d| {
        if let Some((bd, _)) = best
            && d > bd
        {
            return true;
        }
        if want(m) && best.is_none_or(|(bd, bm)| d < bd || (d == bd && m < bm)) {
            best = Some((d, m));
        }
        false
    });
    (dist, best.map(|(_, m)| m))
}

/// The cells a search still has to look at, the nearest first (of two as
/// near the higher index, as a heap of them gives): kept in rings a grid
/// step wide and each put in order when its turn comes. Every step of a
/// way is at least a grid step long, so nothing comes into the ring being
/// taken.
struct Rings {
    width: f64,
    /// The rings to come, round and round, the one at `at` next.
    rings: [Vec<(u64, u32)>; 8],
    at: usize,
    /// The ring being taken, the nearest last.
    open: Vec<(u64, u32)>,
    left: usize,
}

impl Rings {
    fn new(g: f64) -> Rings {
        Rings {
            width: 0.98 * g,
            rings: Default::default(),
            at: 0,
            open: Vec::new(),
            left: 0,
        }
    }

    fn push(&mut self, d: f64, n: usize) {
        let ring = (d.max(0.0) / self.width) as usize;
        debug_assert!(ring >= self.at && ring < self.at + 8);
        self.rings[ring % 8].push((ordered(d), n as u32));
        self.left += 1;
    }

    fn pop(&mut self) -> Option<(f64, usize)> {
        while self.open.is_empty() {
            if self.left == 0 {
                return None;
            }
            std::mem::swap(&mut self.open, &mut self.rings[self.at % 8]);
            self.at += 1;
            self.open
                .sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        }
        self.left -= 1;
        self.open
            .pop()
            .map(|(d, n)| (f64::from_bits(d), n as usize))
    }
}

/// [`ways_from`], stopped when `stop` (given each cell as its way is
/// final, nearest first) says so: cells not reached by then are left
/// longer than their way (or infinite).
fn ways_until(
    co: &Coarse,
    from: [f64; 2],
    free: f64,
    down: bool,
    stop: impl FnMut(usize, f64) -> bool,
) -> Ways {
    let mut search = WaySearch::new(co, from, free, down);
    search.run(co, stop);
    search.dist
}

/// A search for the ways from a place that can go on where it stopped: a
/// pass undone leaves the tool and the material as they were, and the next
/// one is looked for from the same place.
struct WaySearch {
    from: [f64; 2],
    free: f64,
    down: bool,
    /// The distances it was made on ([`Coarse::changes`]).
    changes: u64,
    dist: Ways,
    heap: Rings,
    /// The cells in the order their ways were final; the last one's
    /// neighbours still to be looked at (`stopped`).
    order: Vec<(f64, u32)>,
    stopped: bool,
}

impl WaySearch {
    fn new(co: &Coarse, from: [f64; 2], free: f64, down: bool) -> WaySearch {
        let mut dist = Ways::new(co.nx * co.ny);
        let mut heap = Rings::new(co.g);
        // From the cells round the tool no nearer the material (it may
        // stand against it at the end of a pass).
        if down && let Some(c0) = co.cell(from) {
            let (i0, j0) = ((c0 % co.nx) as i64, (c0 / co.nx) as i64);
            for dj in -2..=2i64 {
                for di in -2..=2i64 {
                    let (i, j) = (i0 + di, j0 + dj);
                    if i < 0 || j < 0 || i as usize >= co.nx || j as usize >= co.ny {
                        continue;
                    }
                    let m = j as usize * co.nx + i as usize;
                    // Not towards the material (the tool may stand against
                    // it).
                    if co.ok[m] && (co.d[m] >= free || co.d[m] >= co.d[c0]) {
                        let d = dist2(from, co.pos(m));
                        if d < dist[m] {
                            dist.set(m, d);
                            heap.push(d, m);
                        }
                    }
                }
            }
        }
        WaySearch {
            from,
            free,
            down,
            changes: co.changes,
            dist,
            heap,
            order: Vec::new(),
            stopped: false,
        }
    }

    /// Whether it is the search from there on the map as it is now.
    fn fits(&self, co: &Coarse, from: [f64; 2], free: f64, down: bool) -> bool {
        self.from.map(f64::to_bits) == from.map(f64::to_bits)
            && self.free.to_bits() == free.to_bits()
            && self.down == down
            && self.changes == co.changes
    }

    /// The cells one after the other, nearest first, to `stop` until it
    /// says so: those found before again, then on from there.
    fn run(&mut self, co: &Coarse, mut stop: impl FnMut(usize, f64) -> bool) {
        for &(d, m) in &self.order {
            if stop(m as usize, d) {
                return;
            }
        }
        let open = &*co.open_at(self.free);
        // Each neighbour with the length of the step there.
        let steps =
            super::NEIGHBOURS.map(|(di, dj)| (di, dj, co.g * ((di * di + dj * dj) as f64).sqrt()));
        if std::mem::take(&mut self.stopped)
            && let Some(&(d, m)) = self.order.last()
        {
            self.look_round(co, open, &steps, d, m as usize);
        }
        while let Some((d, m)) = self.heap.pop() {
            if d > self.dist[m] {
                continue;
            }
            self.order.push((d, m as u32));
            if stop(m, d) {
                self.stopped = true;
                return;
            }
            self.look_round(co, open, &steps, d, m);
        }
    }

    /// Gone on with until the way to `target` is final.
    fn on_to(&mut self, co: &Coarse, target: usize) {
        let known = self
            .order
            .last()
            .is_some_and(|&(d, _)| self.dist[target] <= d);
        if !known {
            self.run(co, |m, _| m == target);
        }
    }

    #[inline]
    fn look_round(
        &mut self,
        co: &Coarse,
        open: &[bool],
        steps: &[(i64, i64, f64)],
        d: f64,
        m: usize,
    ) {
        let (i, j) = ((m % co.nx) as i64, (m / co.nx) as i64);
        for &(di, dj, l) in steps {
            let (a, b) = (i + di, j + dj);
            if a < 0 || b < 0 || a as usize >= co.nx || b as usize >= co.ny {
                continue;
            }
            let q = b as usize * co.nx + a as usize;
            if !open[q] {
                continue;
            }
            let nd = d + l;
            if nd < self.dist[q] {
                self.dist.set(q, nd);
                self.heap.push(nd, q);
            }
        }
    }
}

/// Dev knob `MITCAD_ADAPTIVE_ASTAR` (on, "0" off): the way to one cell searched
/// towards it (A*, the straight distance left as the guess): a way as
/// short, found over far fewer cells; where ways tie, maybe another one.
fn astar() -> bool {
    static L: Once<bool> = Once::new();
    // (The 2-boss and the 40-job bench came out the same as without.)
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_ASTAR").map_or(true, |v| v != "0"))
}

/// The searches for the ways from the tool's place, and from the places
/// back along its last cut: kept while the tool and the material stay as
/// they are (a pass undone), so that a way to the next start is looked up,
/// not looked for again.
#[derive(Default)]
struct KeptWays(Vec<WaySearch>);

impl KeptWays {
    /// The search from there, as far as it is, and whether it was kept.
    fn take(&mut self, co: &Coarse, from: [f64; 2], free: f64) -> (WaySearch, bool) {
        self.0.retain(|s| s.changes == co.changes);
        match self.0.iter().position(|s| s.fits(co, from, free, true)) {
            Some(k) => (self.0.remove(k), true),
            None => (WaySearch::new(co, from, free, true), false),
        }
    }

    fn put(&mut self, search: WaySearch) -> &Ways {
        // (The tool's place and three back from it, see [`link_down`].)
        if self.0.len() >= 4 {
            self.0.remove(0);
        }
        self.0.push(search);
        &self.0[self.0.len() - 1].dist
    }

    /// The ways from there, final at least as far as `target`.
    fn to(&mut self, co: &Coarse, from: [f64; 2], free: f64, target: usize) -> &Ways {
        let (mut search, _) = self.take(co, from, free);
        search.on_to(co, target);
        self.put(search)
    }
}

/// [`ways_from`] towards the cell `target` only (A*): the ways are exact
/// on the cells it settles, longer or infinite elsewhere; the way back
/// from the target down the distances is a shortest one.
fn ways_astar(co: &Coarse, from: [f64; 2], free: f64, target: usize) -> Ways {
    let goal = co.pos(target);
    ways_towards(
        co,
        from,
        free,
        |m| dist2(co.pos(m), goal),
        |m, _, _| m == target,
    )
}

/// The ways from `from` towards where `least` (never more than the way
/// left, and changing no faster than the way) falls to nothing, until
/// `stop` (given each cell, its way and the two together, the least sum
/// first) says so.
fn ways_towards(
    co: &Coarse,
    from: [f64; 2],
    free: f64,
    least: impl Fn(usize) -> f64,
    mut stop: impl FnMut(usize, f64, f64) -> bool,
) -> Ways {
    let mut dist = Ways::new(co.nx * co.ny);
    let open = &*co.open_at(free);
    let steps =
        super::NEIGHBOURS.map(|(di, dj)| (di, dj, co.g * ((di * di + dj * dj) as f64).sqrt()));
    let mut heap = BinaryHeap::new();
    let Some(c0) = co.cell(from) else { return dist };
    let (i0, j0) = ((c0 % co.nx) as i64, (c0 / co.nx) as i64);
    for dj in -2..=2i64 {
        for di in -2..=2i64 {
            let (i, j) = (i0 + di, j0 + dj);
            if i < 0 || j < 0 || i as usize >= co.nx || j as usize >= co.ny {
                continue;
            }
            let m = j as usize * co.nx + i as usize;
            if co.ok[m] && (co.d[m] >= free || co.d[m] >= co.d[c0]) {
                let d = dist2(from, co.pos(m));
                if d < dist[m] {
                    dist.set(m, d);
                    heap.push((Reverse(ordered(d + least(m))), m, ordered(d)));
                }
            }
        }
    }
    while let Some((Reverse(all), m, d)) = heap.pop() {
        let d = f64::from_bits(d);
        if d > dist[m] {
            continue;
        }
        if stop(m, d, f64::from_bits(all)) {
            break;
        }
        let (i, j) = ((m % co.nx) as i64, (m / co.nx) as i64);
        for (di, dj, l) in steps {
            let (a, b) = (i + di, j + dj);
            if a < 0 || b < 0 || a as usize >= co.nx || b as usize >= co.ny {
                continue;
            }
            let q = b as usize * co.nx + a as usize;
            if !open[q] {
                continue;
            }
            let nd = d + l;
            if nd < dist[q] {
                dist.set(q, nd);
                heap.push((Reverse(ordered(nd + least(q))), q, ordered(nd)));
            }
        }
    }
    dist
}

/// A non-negative distance as a key the heap orders.
fn ordered(d: f64) -> u64 {
    d.max(0.0).to_bits()
}

/// Dev knob `MITCAD_ADAPTIVE_NEARWAY`: a way to a start nearer to the
/// material than the ways may go ends beside it, and goes straight in from
/// there ([`Coarse::open_beside`]). Without, there was no way to such a
/// start: the pass along all of a front was left, and the next one begun a
/// tool's width further on, again and again, until short cuts across the
/// front took the place of the long ones along it. Off unless set.
fn near_way() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_NEARWAY").is_ok_and(|v| v != "0"))
}

/// The way at the floor from `from` to `to` through cleared ground inside
/// the walls: the cells' shortest way, straightened where the straight
/// line keeps clear. `None` where there is none.
fn way_down(
    co: &Coarse,
    space: &Space,
    from: [f64; 2],
    to: [f64; 2],
    free: f64,
    kept: Option<&mut KeptWays>,
) -> Option<Path> {
    let mut target = co.cell(to)?;
    // A start where the tool just touches the material is nearer to it than
    // the ways may go: to the open cell beside it, and straight in from there.
    let mut beside = false;
    if near_way() && co.d[target] < free && !(comps_on() && co.way_exists(from, target, free)) {
        target = co.open_beside(to, free)?;
        beside = true;
    }
    if comps_on() && !co.way_exists(from, target, free) {
        return None;
    }
    let found;
    let dist = if let Some(kept) = kept {
        kept.to(co, from, free, target)
    } else if astar() {
        found = ways_astar(co, from, free, target);
        &found
    } else if early_stop() {
        found = ways_until(co, from, free, true, |m, _| m == target);
        &found
    } else {
        found = ways_from(co, from, free, true);
        &found
    };
    let mut n = target;
    if !dist[n].is_finite() {
        return None;
    }
    // Back from the end down the distances.
    let mut cells = vec![to];
    if beside {
        cells.push(co.pos(n));
    }
    for _ in 0..co.nx * co.ny {
        let (i, j) = ((n % co.nx) as i64, (n / co.nx) as i64);
        let mut next = None;
        for (di, dj) in super::NEIGHBOURS {
            let (a, b) = (i + di, j + dj);
            if a < 0 || b < 0 || a as usize >= co.nx || b as usize >= co.ny {
                continue;
            }
            let q = b as usize * co.nx + a as usize;
            if dist[q] < dist[n] - 1e-12 && next.is_none_or(|m: usize| dist[q] < dist[m]) {
                next = Some(q);
            }
        }
        let Some(q) = next else { break };
        n = q;
        cells.push(co.pos(n));
    }
    cells.push(from);
    cells.reverse();
    // Straightened: from each point to the farthest one in a straight
    // line through cleared cells inside the walls.
    let step = co.g / 2.0;
    let clear = |a: [f64; 2], b: [f64; 2]| {
        co.line_open(a, b, free, step) && space.clear(a, b, space.wall, step)
    };
    let mut way = vec![cells[0]];
    let mut i = 0;
    while i + 1 < cells.len() {
        let mut j = i + 1;
        if !space.clear(cells[i], cells[j], space.wall, step) {
            return None;
        }
        while j + 1 < cells.len() && clear(cells[i], cells[j + 1]) {
            j += 1;
        }
        way.push(cells[j]);
        i = j;
    }
    // The way ends before the start: the run's link goes on to it.
    way.pop();
    if way.len() < 2 {
        return Some(Path::default());
    }
    Some(Path::polyline(&way))
}

thread_local! {
    /// Timing: `link_down`'s way searches and load checks (s).
    static LINK_T: std::cell::Cell<(f64, f64)> = const { std::cell::Cell::new((0.0, 0.0)) };
}

/// The way at the floor from the end of the last run (`at`) to `start`:
/// backed off first along the last cut (its way is clear) by nothing, half
/// a radius, a radius or a diameter, then through cleared ground; the
/// first that keeps within the limit everywhere (checked in pieces of an
/// eighth of the radius), cleared on `sim`. A way that cuts within the
/// limit stays down (at the feed: `quiet_links` sees it cut). `None`:
/// lifted.
#[allow(clippy::too_many_arguments)]
fn link_down(
    sim: &mut Sim,
    co: &Coarse,
    space: &Space,
    last: Option<&Run>,
    at: [f64; 2],
    start: [f64; 2],
    free: f64,
    mut kept: Option<&mut KeptWays>,
) -> Option<Path> {
    let r = sim.radius;
    let len = last.map_or(0.0, |l| l.path.length());
    let mut tried = -1.0;
    for back in [0.0, 0.5 * r, r, 2.0 * r] {
        // No farther back than the last cut's start.
        let back = back.min(len);
        if back <= tried {
            break;
        }
        tried = back;
        let mut way = vec![at];
        if back > 0.0
            && let Some(l) = last
        {
            // Along the cut itself, its arcs too, not their chords.
            let b = l.path.slice(len - back, len).reversed();
            way.extend(b.samples(r / 16.0).into_iter().skip(1));
        }
        let from = *way.last().expect("a point");
        let tw = std::time::Instant::now();
        let rest = way_down(co, space, from, start, free, kept.as_deref_mut());
        LINK_T.with(|c| c.set((c.get().0 + tw.elapsed().as_secs_f64(), c.get().1)));
        let Some(rest) = rest else {
            continue;
        };
        let tw = std::time::Instant::now();
        // (`rest` starts at `from`; empty: straight on to the start.)
        way.extend(rest.segs.iter().map(|s| s.end));
        let mut full = way.clone();
        full.push(start);
        let over = full.windows(2).any(|w| {
            let n = ((dist2(w[0], w[1]) / (r / 8.0)).ceil() as usize).max(1);
            (0..n).any(|k| {
                let pt = |t: f64| {
                    [
                        w[0][0] + (w[1][0] - w[0][0]) * t,
                        w[0][1] + (w[1][1] - w[0][1]) * t,
                    ]
                };
                let (a, b) = (pt(k as f64 / n as f64), pt((k + 1) as f64 / n as f64));
                sweep(sim, a, b).0 > (1.0 + over()) * space.e * dist2(a, b).max(r / 16.0)
            })
        });
        LINK_T.with(|c| c.set((c.get().0, c.get().1 + tw.elapsed().as_secs_f64())));
        if over {
            continue;
        }
        for w in full.windows(2) {
            clear_way(sim, w[0], w[1]);
        }
        return Some(Path::polyline(&way));
    }
    None
}

#[cfg(test)]
mod way_tests {
    use super::*;
    use crate::geom::{Contour, Region, Vertex};
    use crate::ops::path::Edges;

    /// Numbers from 0 to 1, the same each time.
    fn numbers() -> impl FnMut() -> f64 {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    fn outline(points: &[[f64; 2]]) -> Contour {
        Contour {
            vertices: points
                .iter()
                .map(|p| Vertex {
                    x: p[0],
                    y: p[1],
                    bulge: 0.0,
                })
                .collect(),
            closed: true,
        }
    }

    /// A map of 90 x 60 cells, half a millimetre each: a border and a few
    /// boxes the tool may not be in, and spots of material.
    fn map(next: &mut impl FnMut() -> f64) -> Coarse {
        let (nx, ny, g) = (90, 60, 0.5);
        let mut box_of = |most: f64| {
            let (i, j) = ((next() * nx as f64) as usize, (next() * ny as f64) as usize);
            let (w, h) = (1 + (next() * most) as usize, 1 + (next() * most) as usize);
            move |n: usize| (i..i + w).contains(&(n % nx)) && (j..j + h).contains(&(n / nx))
        };
        let (walls, spots): (Vec<_>, Vec<_>) = (
            (0..4).map(|_| box_of(9.0)).collect(),
            (0..5).map(|_| box_of(4.0)).collect(),
        );
        let ok: Vec<bool> = (0..nx * ny)
            .map(|n| {
                let (i, j) = (n % nx, n / nx);
                i > 1 && j > 1 && i + 2 < nx && j + 2 < ny && walls.iter().all(|w| !w(n))
            })
            .collect();
        let mat: Vec<bool> = (0..nx * ny).map(|n| spots.iter().any(|s| s(n))).collect();
        Coarse {
            x0: -3.0,
            y0: 7.0,
            g,
            nx,
            ny,
            d: distance_to(&mat, nx, ny, g),
            mat,
            ok,
            off: std::cell::OnceCell::new(),
            dead: vec![false; nx * ny],
            reach: Vec::new(),
            near: Vec::new(),
            comps: std::cell::RefCell::new(None),
            rowf: Vec::new(),
            dirty: None,
            seen: Vec::new(),
            changes: 0,
            open: Default::default(),
        }
    }

    /// A pass that starts with the tool just touching the material, nearer
    /// to it than the ways may go, has a way to its start: without one the
    /// long pass was left, and short ones across took its place.
    #[test]
    fn a_start_against_the_material_has_a_way() {
        let (nx, ny, g) = (90, 60, 0.5);
        let mat: Vec<bool> = (0..nx * ny).map(|n| n % nx >= 60).collect();
        let mut co = map(&mut numbers());
        // (A wall in between, so that the way there is not a straight one.)
        co.ok = (0..nx * ny)
            .map(|n| !(20..24).contains(&(n % nx)) || n / nx > 40)
            .collect();
        co.d = distance_to(&mat, nx, ny, g);
        co.mat = mat;
        let region = Region::new(Contour::rectangle([-20.0, -20.0], [80.0, 80.0]), Vec::new());
        let (area, edges) = (Area::of_region(&region), Edges::of(&region));
        let grid = Grid::new(&area, 0.5).expect("a grid");
        let rooms = Rooms::new(&area, 0.6);
        let space = Space {
            area: &area,
            edges: &edges,
            wall: 0.02,
            round: None,
            grid: &grid,
            part: 0,
            climb: true,
            e: 1.0,
            most: 1.1,
            air: None,
            leave: 0.0,
            ease: &[],
            rooms: &rooms,
            whole: None,
        };
        // The material's edge is at x 27; the tool's radius 5, the ways' 5.5.
        let (from, to) = ([3.0, 12.0], [22.0, 30.0]);
        let way = |on| {
            let _settled = super::super::settled::On::set(on);
            way_down(&co, &space, from, to, 5.5, None)
        };
        assert!(way(false).is_none(), "the case is not what it was");
        let way = way(true).expect("a way to the start");
        // Round the wall's end, and from there straight in.
        let end = way.end().unwrap();
        assert!(end[1] > 27.0, "{end:?}");
        assert!(co.line_open(end, to, 4.5, 0.25), "{end:?}");
    }

    /// A line looked at in as few points as the distances allow gets the
    /// answer it gets point by point.
    #[test]
    fn a_line_is_open_as_it_is_point_by_point() {
        let mut next = numbers();
        let (mut open, mut lines) = (0, 0);
        for _ in 0..30 {
            let co = map(&mut next);
            for _ in 0..400 {
                // (Some of them leave the map, some have no length.)
                let mut p = || [-5.0 + 49.0 * next(), 5.0 + 34.0 * next()];
                let (a, mut b) = (p(), p());
                if lines % 50 == 0 {
                    b = a;
                }
                let (free, step) = (2.5 * next(), 0.25);
                let k = ((dist2(a, b) / step).ceil() as usize).max(1);
                let each = (1..k).all(|t| {
                    let t = t as f64 / k as f64;
                    let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                    co.cell(p).is_some_and(|m| co.ok[m] && co.d[m] >= free)
                });
                assert_eq!(co.line_open(a, b, free, step), each, "{a:?} {b:?} {free}");
                open += usize::from(each);
                lines += 1;
            }
        }
        assert!(open > lines / 20 && open < lines / 2, "{open} of {lines}");
    }

    /// The way inside the walls by the cells' rooms: [`way_clear`]'s answer.
    #[test]
    fn a_way_keeps_off_the_walls_as_measured_at_every_point() {
        let region = Region {
            outer: outline(&[
                [0.0, 0.0],
                [60.0, 0.0],
                [60.0, 25.0],
                [35.0, 25.0],
                [35.0, 40.0],
                [0.0, 40.0],
            ]),
            islands: vec![outline(&[[20.0, 10.0], [28.0, 12.0], [22.0, 19.0]])],
        };
        let (area, edges) = (Area::of_region(&region), Edges::of(&region));
        let grid = Grid::new(&area, 0.5).expect("a grid");
        let rooms = Rooms::new(&area, 0.6);
        let mut next = numbers();
        let (mut clear, mut lines) = (0, 0);
        for wall in [0.02, 1.0, 4.0] {
            let space = Space {
                area: &area,
                edges: &edges,
                wall,
                round: None,
                grid: &grid,
                part: 0,
                climb: true,
                e: 1.0,
                most: 1.1,
                air: None,
                leave: 0.0,
                ease: &[],
                rooms: &rooms,
                whole: None,
            };
            for _ in 0..3000 {
                let mut p = || [-2.0 + 64.0 * next(), -2.0 + 44.0 * next()];
                let (a, b) = (p(), p());
                let measured = super::super::way_clear(&edges, wall, None, a, b, 0.25);
                assert_eq!(
                    space.clear(a, b, wall, 0.25),
                    measured,
                    "{a:?} {b:?} {wall}"
                );
                clear += usize::from(measured);
                lines += 1;
            }
        }
        assert!(
            clear > lines / 20 && clear < lines / 2,
            "{clear} of {lines}"
        );
    }

    /// Kept searches, gone on with from one place to the next, know the ways
    /// a new one finds; none is kept once the material has changed.
    #[test]
    fn kept_ways_are_those_of_a_new_search() {
        let mut next = numbers();
        let mut found = 0;
        for _ in 0..20 {
            let mut co = map(&mut next);
            let places: Vec<[f64; 2]> = (0..6)
                .map(|_| co.pos((next() * (co.nx * co.ny) as f64) as usize))
                .collect();
            let mut kept = KeptWays::default();
            for round in 0..60 {
                if round == 40 {
                    co.changes += 1;
                }
                let from = places[(next() * places.len() as f64) as usize];
                let target = (next() * (co.nx * co.ny) as f64) as usize;
                let new = ways_from(&co, from, 0.6, true);
                let ways = kept.to(&co, from, 0.6, target);
                assert_eq!(ways[target].to_bits(), new[target].to_bits());
                found += usize::from(new[target].is_finite());
                // And all those nearer, by which the way back is found.
                for n in 0..co.nx * co.ny {
                    assert!(new[n] >= new[target] || ways[n].to_bits() == new[n].to_bits());
                }
                assert!(kept.0.len() <= 4);
                assert!(kept.0.iter().all(|s| s.changes == co.changes));
            }
        }
        assert!(found > 200, "{found}");
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;

    /// The distance from `q` to the nearest piece of `path`.
    fn off(path: &Path, q: [f64; 2]) -> f64 {
        path.segs
            .iter()
            .map(|s| crate::ops::path::seg_distance(s, q))
            .fold(f64::INFINITY, f64::min)
    }

    /// A pass's points on a circle, a line and a circle again (as the walk
    /// makes them, half a millimetre apart): arcs and a line come out,
    /// every point within the tolerance of them and every piece within the
    /// lines' tolerance of the points, no join turning more than the
    /// points did, and far fewer pieces. Where the room says no, lines.
    #[test]
    fn a_pass_s_points_become_arcs_within_the_tolerance() {
        let mut pts = Vec::new();
        for k in 0..=20 {
            let a = -std::f64::consts::FRAC_PI_2 + k as f64 * 0.1;
            pts.push([5.0 * a.cos(), 5.0 + 5.0 * a.sin()]);
        }
        let end = *pts.last().unwrap();
        let t = [-(end[1] - 5.0) / 5.0, end[0] / 5.0];
        for k in 1..=10 {
            pts.push([
                end[0] + t[0] * 0.5 * k as f64,
                end[1] + t[1] * 0.5 * k as f64,
            ]);
        }
        let (tol, atol) = (0.05, 0.01);
        let path = fit_arcs(&pts, tol, atol, &|_| true);
        let arcs = path.segs.iter().filter(|s| s.arc.is_some()).count();
        assert!(
            arcs >= 1 && path.segs.len() <= 4,
            "{} pieces, {arcs} arcs",
            path.segs.len()
        );
        for q in &pts {
            assert!(off(&path, *q) <= tol + 1e-9, "{q:?} {}", off(&path, *q));
        }
        for q in path.samples(0.05) {
            let near = pts
                .windows(2)
                .map(|w| {
                    let s = Segment {
                        start: w[0],
                        end: w[1],
                        arc: None,
                    };
                    crate::ops::path::seg_distance(&s, q)
                })
                .fold(f64::INFINITY, f64::min);
            assert!(near <= tol + 1e-9, "{q:?} {near}");
        }
        assert_eq!(path.start(), Some(pts[0]));
        assert_eq!(path.end(), Some(*pts.last().unwrap()));
        // No join turns more than FIT_JOIN (the points turn 0.1 rad each).
        let mut at = 0.0;
        for sg in &path.segs[..path.segs.len() - 1] {
            at += crate::ops::path::seg_length(sg);
            let (u, v) = (path.tangent_at(at - 1e-6), path.tangent_at(at + 1e-6));
            let turn = (u[0] * v[1] - u[1] * v[0])
                .atan2(u[0] * v[0] + u[1] * v[1])
                .abs();
            assert!(turn <= FIT_JOIN + 1e-6, "turn {turn} at {at}");
        }
        let lines = fit_arcs(&pts, tol, atol, &|s| s.arc.is_none());
        assert!(lines.segs.iter().all(|s| s.arc.is_none()));
        assert!(lines.segs.len() > path.segs.len());
    }
}
