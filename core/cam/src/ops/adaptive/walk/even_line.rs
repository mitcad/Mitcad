// SPDX-License-Identifier: MIT
//! The line a live pass follows (`MITCAD_ADAPTIVE_EVEN`), one it can: as deep
//! in the material's edge as the load allows, and round the material's
//! corners no tighter than a pass turns.
//!
//! The plain offset of the material turns about a corner at the radius that
//! is left of the tool's beside the cut, a sixth of it at a load of 40 % of
//! the diameter, and a cut half the tool wide has no such line at all. A pass
//! turns no tighter than half the tool's radius: it ran past each corner and
//! came back along the side after it, and every lap repeated the bulge of the
//! one before, a little larger. So the line is the material opened by a disk
//! of the pass's own radius: the offset, by that radius, of what lies deeper
//! in the material than the radius reaches past the line. Along a straight
//! side that is the plain offset, and round a corner an arc that touches the
//! offsets of both its sides.
//!
//! The edge is measured on the simulated stock's fine cells, where the coarse
//! grid's lines cross it: a coarse cell is as wide as a tenth of the tool's
//! radius, and the line jumped by as much wherever an edge a little aslant
//! came into the next row.

use super::{BIG, Coarse, Sim, lower_envelope, smooth_field, wall_line};

/// How far from the material (of the tool's radius) the line is measured
/// finely; farther off the coarse grid's distance does.
const NEAR: f64 = 1.3;

/// How much deeper than the plain offset the line may cut a corner, of what
/// its radius is more than the offset's: a right angle's arc by 0.41 of it.
/// A strip too thin for the disk is followed that much deeper all along.
const CORNER: f64 = 0.45;

/// Passes of a 3 x 3 average over the field.
const SMOOTHING: usize = 2;

/// Cells of the coarse grid: the first column and row, and those after the
/// last.
#[derive(Clone, Copy)]
struct Cells {
    i0: usize,
    j0: usize,
    i1: usize,
    j1: usize,
}

impl Cells {
    fn all(co: &Coarse) -> Cells {
        Cells {
            i0: 0,
            j0: 0,
            i1: co.nx,
            j1: co.ny,
        }
    }

    /// Those from `lo` to `hi` (mm).
    fn of(co: &Coarse, lo: [f64; 2], hi: [f64; 2]) -> Cells {
        let at = |v: f64, o: f64, n: usize| (((v - o) / co.g).floor().max(0.0) as usize).min(n);
        Cells {
            i0: at(lo[0], co.x0, co.nx),
            j0: at(lo[1], co.y0, co.ny),
            i1: at(hi[0] + co.g, co.x0, co.nx),
            j1: at(hi[1] + co.g, co.y0, co.ny),
        }
    }

    /// `by` more on each side.
    fn grown(self, co: &Coarse, by: usize) -> Cells {
        Cells {
            i0: self.i0.saturating_sub(by),
            j0: self.j0.saturating_sub(by),
            i1: (self.i1 + by).min(co.nx),
            j1: (self.j1 + by).min(co.ny),
        }
    }

    fn wide(&self) -> usize {
        self.i1.saturating_sub(self.i0)
    }

    fn high(&self) -> usize {
        self.j1.saturating_sub(self.j0)
    }
}

/// The line asked for.
#[derive(Clone, Copy)]
pub(super) struct Line {
    /// Its distance from the material's edge (mm; negative: inside).
    pub level: f64,
    /// The tightest it turns round the material (mm).
    pub radius: f64,
    /// The tool's radius (mm).
    pub r: f64,
}

impl Line {
    /// How deep in the material the disk's middles begin.
    fn inner(&self) -> f64 {
        self.radius - self.level
    }

    /// How far (mm) from a cell the material still counts there.
    fn reach(&self) -> f64 {
        NEAR * self.r + (2.0 + CORNER) * self.inner().max(0.0)
    }
}

/// The field made again in a part of the grid, put into it later: a pass
/// follows the line as it was a while before, without its own last cut.
pub(super) struct Renewed {
    cells: Cells,
    values: Vec<f64>,
    /// Cells beyond those, far from the material.
    far: Vec<(u32, f64)>,
}

impl Renewed {
    pub(super) fn put(self, field: &mut [f64], nx: usize) {
        for (row, j) in self
            .values
            .chunks(self.cells.wide().max(1))
            .zip(self.cells.j0..)
        {
            field[j * nx + self.cells.i0..][..row.len()].copy_from_slice(row);
        }
        for (n, v) in self.far {
            field[n as usize] = v;
        }
    }
}

/// The whole field: rising towards the material, 0 on the line.
pub(super) fn whole(co: &Coarse, sim: &Sim, line: Line) -> Vec<f64> {
    values(co, sim, line, Cells::all(co))
}

/// The field where a cut between `lo` and `hi` (mm, the tool's width in it)
/// changed it; `changed`: the cells whose coarse distance did.
pub(super) fn renewed(
    co: &Coarse,
    sim: &Sim,
    line: Line,
    lo: [f64; 2],
    hi: [f64; 2],
    changed: &[u32],
) -> Renewed {
    let by = (line.reach() / co.g).ceil() as usize + SMOOTHING + 2;
    let cells = Cells::of(co, lo, hi).grown(co, by);
    let far = changed
        .iter()
        .filter(|&&n| {
            let (i, j) = (n as usize % co.nx, n as usize / co.nx);
            !((cells.i0..cells.i1).contains(&i) && (cells.j0..cells.j1).contains(&j))
        })
        .map(|&n| (n, rough(co, line, n as usize)))
        .collect();
    Renewed {
        values: values(co, sim, line, cells),
        cells,
        far,
    }
}

/// Whether the field has a value in cell `n`.
fn has(co: &Coarse, n: usize) -> bool {
    if wall_line() > 0.0 {
        co.near[n]
    } else {
        co.ok[n]
    }
}

/// The field by the coarse grid's own distance.
fn rough(co: &Coarse, line: Line, n: usize) -> f64 {
    if has(co, n) {
        line.level - co.d[n]
    } else {
        f64::INFINITY
    }
}

/// The field in `cells`, made from what lies as far round them as counts
/// there: the same whichever cells are asked for with it.
fn values(co: &Coarse, sim: &Sim, line: Line, cells: Cells) -> Vec<f64> {
    let by = (line.reach() / co.g).ceil() as usize + SMOOTHING + 2;
    let from = cells.grown(co, by);
    let (w, h) = (from.wide(), from.high());
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let edge = Edge::new(co, sim, from);
    let near = NEAR * line.r;
    let inner = line.inner();
    let to_middles = (inner > 0.0).then(|| edge.to_deeper_than(co.g, inner));
    let mut field: Vec<f64> = (0..w * h)
        .map(|k| {
            let n = (from.j0 + k / w) * co.nx + from.i0 + k % w;
            if !has(co, n) || co.d[n] > near {
                return rough(co, line, n);
            }
            // A crumb between the grid's lines is known to the coarse cells.
            let out = edge.out[k].min(co.d[n] + 0.75 * co.g);
            let plain = if out > 0.0 {
                line.level - out
            } else {
                line.level + edge.within[k].min(near)
            };
            match &to_middles {
                Some(d) => (line.radius - d[k]).max(plain - CORNER * inner).min(plain),
                None => plain,
            }
        })
        .collect();
    smooth_field(&mut field, w, h, SMOOTHING);
    let mut out = Vec::with_capacity(cells.wide() * cells.high());
    for j in cells.j0..cells.j1 {
        for i in cells.i0..cells.i1 {
            let n = j * co.nx + i;
            out.push(if co.d[n] > near {
                rough(co, line, n)
            } else {
                field[(j - from.j0) * w + i - from.i0]
            });
        }
    }
    out
}

/// What a fine cell is.
#[derive(Clone, Copy)]
enum What {
    Material,
    Cut,
    /// What the tool cannot reach: the part, for the most.
    Part,
}

/// The material's edge round some cells: how far each cell's middle is from
/// the material, and how far inside it from the ground cut (the part taken
/// for material: the last strip along a wall has no corners of its own).
struct Edge {
    w: usize,
    h: usize,
    out: Vec<f64>,
    within: Vec<f64>,
}

impl Edge {
    fn new(co: &Coarse, sim: &Sim, from: Cells) -> Edge {
        let (w, h, g) = (from.wide(), from.high(), co.g);
        let mut to_material = Lines::new(w, h);
        let mut to_cut = Lines::new(w, h);
        let mut spans: [Vec<[f64; 2]>; 2] = Default::default();
        // The fine cell a place lies in, along one way of the grid.
        let fine = |v: f64, o: f64, n: usize| {
            let k = ((v - o) / sim.hm).floor();
            (k >= 0.0 && (k as usize) < n).then_some(k as usize)
        };
        for row in [true, false] {
            let (lines, long) = if row { (h, w) } else { (w, h) };
            let (first, o, so, sn) = if row {
                (from.i0, co.x0, sim.x0, sim.nx)
            } else {
                (from.j0, co.y0, sim.y0, sim.ny)
            };
            // In coarse cells from the first one's middle.
            let place = |v: f64| (v - o) / g - 0.5 - first as f64;
            for line in 0..lines {
                spans.iter_mut().for_each(Vec::clear);
                let across = if row {
                    fine(co.y0 + ((from.j0 + line) as f64 + 0.5) * g, sim.y0, sim.ny)
                } else {
                    fine(co.x0 + ((from.i0 + line) as f64 + 0.5) * g, sim.x0, sim.nx)
                };
                let mut add = |what: What, a: f64, b: f64| {
                    let spans = match what {
                        What::Material => &mut spans[0],
                        What::Cut => &mut spans[1],
                        What::Part => return,
                    };
                    match spans.last_mut() {
                        Some(l) if a - l[1] < 1e-6 => l[1] = b,
                        _ => spans.push([a, b]),
                    }
                };
                for k in 0..long {
                    let n = if row {
                        (from.j0 + line) * co.nx + from.i0 + k
                    } else {
                        (from.j0 + k) * co.nx + from.i0 + line
                    };
                    let (a, b) = (k as f64 - 0.5, k as f64 + 0.5);
                    if !co.reach[n] {
                        add(What::Part, a, b);
                        continue;
                    }
                    // The fine cells with some of this one, each its own bit.
                    let lo = o + (first + k) as f64 * g;
                    let f0 = ((lo - so) / sim.hm).floor();
                    let f1 = ((lo + g - so) / sim.hm - 1e-9).floor();
                    let (Some(across), true) = (across, f1 >= 0.0 && f0 < sn as f64) else {
                        add(What::Cut, a, b);
                        continue;
                    };
                    let mut f = f0;
                    while f <= f1 {
                        let there = f >= 0.0 && f < sn as f64 && {
                            let f = f as usize;
                            sim.mat[if row {
                                across * sim.nx + f
                            } else {
                                f * sim.nx + across
                            }]
                        };
                        let what = if there { What::Material } else { What::Cut };
                        let from = place(so + f * sim.hm).max(a);
                        let to = place(so + (f + 1.0) * sim.hm).min(b);
                        add(what, from, to);
                        f += 1.0;
                    }
                }
                to_material.put(row, line, &spans[0]);
                to_cut.put(row, line, &spans[1]);
            }
        }
        Edge {
            w,
            h,
            out: to_material.distances(g),
            within: to_cut.distances(g),
        }
    }

    /// Each cell's distance to what lies deeper than `inner` in the material.
    fn to_deeper_than(&self, g: f64, inner: f64) -> Vec<f64> {
        let (w, h) = (self.w, self.h);
        let deep = |k: usize| {
            if self.within[k] > 0.0 {
                self.within[k]
            } else {
                -self.out[k]
            }
        };
        let mut to = Lines::new(w, h);
        let mut spans: Vec<[f64; 2]> = Vec::new();
        for row in [true, false] {
            let (lines, long) = if row { (h, w) } else { (w, h) };
            for line in 0..lines {
                let at = |k: usize| deep(if row { line * w + k } else { k * w + line });
                spans.clear();
                let mut before = f64::NEG_INFINITY;
                for k in 0..long {
                    let v = at(k);
                    if v >= inner {
                        if before < inner {
                            // Where it comes in between the two middles.
                            let back = if before.is_finite() {
                                (v - inner) / (v - before)
                            } else {
                                0.0
                            };
                            spans.push([k as f64 - back, k as f64]);
                        }
                        if let Some(l) = spans.last_mut() {
                            l[1] = k as f64;
                        }
                    } else if before >= inner
                        && let Some(l) = spans.last_mut()
                    {
                        l[1] += (before - inner) / (before - v);
                    }
                    before = v;
                }
                to.put(row, line, &spans);
            }
        }
        to.distances(g)
    }
}

/// The distance to a set known along the grid's lines, its rows and its
/// columns: along each line exactly, and across them from the nearest place
/// where one meets the set.
struct Lines {
    w: usize,
    h: usize,
    /// Squared, in cells: along the rows, and along the columns.
    rows: Vec<f64>,
    columns: Vec<f64>,
}

impl Lines {
    fn new(w: usize, h: usize) -> Lines {
        Lines {
            w,
            h,
            rows: vec![BIG; w * h],
            columns: vec![BIG; w * h],
        }
    }

    /// The set on a line: `spans` in order, in cells from its first middle.
    fn put(&mut self, row: bool, line: usize, spans: &[[f64; 2]]) {
        let (w, long) = (self.w, if row { self.w } else { self.h });
        let mut next = 0;
        for k in 0..long {
            let p = k as f64;
            // The last that begins before it, and the one after.
            while next < spans.len() && spans[next][0] <= p {
                next += 1;
            }
            let mut d = f64::INFINITY;
            if next > 0 {
                d = (p - spans[next - 1][1]).max(0.0);
            }
            if let Some(s) = spans.get(next) {
                d = d.min(s[0] - p);
            }
            if d.is_finite() {
                if row {
                    self.rows[line * w + k] = d * d;
                } else {
                    self.columns[k * w + line] = d * d;
                }
            }
        }
    }

    /// Each cell's distance (mm); infinite where the set is nowhere.
    fn distances(mut self, g: f64) -> Vec<f64> {
        let (w, h) = (self.w, self.h);
        let (mut line, mut out) = (Vec::new(), Vec::new());
        for j in 0..h {
            lower_envelope(&self.columns[j * w..(j + 1) * w], &mut out);
            self.columns[j * w..(j + 1) * w].copy_from_slice(&out);
        }
        for i in 0..w {
            line.clear();
            line.extend((0..h).map(|j| self.rows[j * w + i]));
            lower_envelope(&line, &mut out);
            for (j, &v) in out.iter().enumerate() {
                self.rows[j * w + i] = v;
            }
        }
        self.rows
            .iter()
            .zip(&self.columns)
            .map(|(&a, &b)| match a.min(b) {
                v if v < 1e19 => v.sqrt() * g,
                _ => f64::INFINITY,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The set `inside` holds, along the lines of a grid of `w` by `h` cells.
    fn lines_of(w: usize, h: usize, inside: impl Fn(f64, f64) -> bool) -> Lines {
        let mut lines = Lines::new(w, h);
        for row in [true, false] {
            let (count, long) = if row { (h, w) } else { (w, h) };
            for line in 0..count {
                let mut spans: Vec<[f64; 2]> = Vec::new();
                for k in 0..long * 100 {
                    let (a, b) = (k as f64 / 100.0 - 0.5, (k + 1) as f64 / 100.0 - 0.5);
                    let (m, l) = ((a + b) / 2.0, line as f64);
                    let here = if row { inside(m, l) } else { inside(l, m) };
                    if here {
                        match spans.last_mut() {
                            Some(s) if a - s[1] < 1e-6 => s[1] = b,
                            _ => spans.push([a, b]),
                        }
                    }
                }
                lines.put(row, line, &spans);
            }
        }
        lines
    }

    /// The distance to an edge aslant to the grid is that to the edge itself,
    /// not to the cells it crosses.
    #[test]
    fn an_edge_aslant_is_measured_finer_than_a_cell() {
        for slope in [0.0, 0.03, 0.3, 1.0] {
            let l = f64::hypot(1.0, slope);
            let off = |x: f64, y: f64| (y - 11.3 - slope * (x - 20.0)) / l;
            let d = lines_of(41, 41, |x, y| off(x, y) < 0.0).distances(1.0);
            for j in 0..41 {
                for i in 10..31 {
                    let is = off(i as f64, j as f64);
                    let got = d[j * 41 + i];
                    if is <= 0.0 {
                        assert!(got < 0.02, "slope {slope}: {got} inside");
                    } else if (2.0..8.0).contains(&is) {
                        assert!((got - is).abs() < 0.1, "slope {slope}: {got}, not {is}");
                    }
                }
            }
        }
    }

    /// What lies deeper than a depth in a corner of the material is a corner
    /// too, and its offset by the line's radius an arc that touches the plain
    /// offsets of both sides (to half a cell: the corner itself lies between
    /// the grid's lines).
    #[test]
    fn the_line_round_a_corner_is_an_arc() {
        let (w, h) = (60, 60);
        let corner = |x: f64, y: f64| x > 20.4 && y > 20.4;
        let edge = Edge {
            w,
            h,
            out: lines_of(w, h, corner).distances(1.0),
            within: lines_of(w, h, |x, y| !corner(x, y)).distances(1.0),
        };
        let (level, radius) = (1.5, 5.5);
        let d = edge.to_deeper_than(1.0, radius - level);
        let middle = 20.4 + radius - level;
        for j in 5..50usize {
            for i in 5..50usize {
                let (x, y) = (i as f64, j as f64);
                let is = f64::hypot((middle - x).max(0.0), (middle - y).max(0.0));
                if is > 2.0 {
                    let got = d[j * w + i];
                    assert!((got - is).abs() < 0.5, "at {x}, {y}: {got}, not {is}");
                }
            }
        }
    }

    /// Nothing on any line: no distance.
    #[test]
    fn an_empty_set_is_nowhere() {
        let d = Lines::new(5, 4).distances(0.5);
        assert!(d.len() == 20 && d.iter().all(|v| v.is_infinite()));
    }
}
