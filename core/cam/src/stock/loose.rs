// SPDX-License-Identifier: MIT
//! Pieces cut free (mitcad#7308; docs/cam.md, "Stock simulation"): what a
//! program leaves of its stock with nothing holding it, found on the height
//! map after its last operation.
//!
//! - A node is **material** when it is more than [`SKIN`] above the stock's
//!   bottom; material nodes next to each other along X or Y are one piece.
//! - A piece is **held** when it reaches the outline of the stock before the
//!   cut: a node of the stock on the grid's edge or next to a node without
//!   any. An outline node cut away still counts for the material a step
//!   inside it: a tool along a part as wide as its stock cuts the nodes on
//!   the wall, and cuts nothing free.
//! - The **operation** that frees a piece is the first after which it was no
//!   longer held ([`CutAway`]).

use serde::{Deserialize, Serialize};

use super::{Grid, HeightMap};
use crate::program::Program;

/// Material up to this thick over the stock's bottom (mm) holds nothing.
pub const SKIN: f64 = 0.02;

/// The smallest piece told of (mm²).
pub const MIN_LOOSE_AREA: f64 = 25.0;

/// A piece of the stock cut free with nothing holding it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoosePiece {
    /// In words: "Contour 1 cuts free a piece of 50 × 60 mm at X65 Y90 with
    /// nothing holding it. Add tabs, or leave a thin skin."
    pub message: String,
    /// Its size along X and Y, within a step of the grid (mm).
    pub size: [f64; 2],
    /// Its middle (work coordinates).
    pub at: [f64; 2],
    /// Its area seen from above (mm²).
    pub area: f64,
    /// The operation that frees it, when known ([`CutAway::name`]).
    pub operation: Option<usize>,
    /// The first of its nodes (`Grid::index`).
    pub node: usize,
}

/// A place or a size as a message says it: to the millimetre, the grid
/// tells no more; a sliver's width to a tenth.
fn spoken(v: f64) -> String {
    if v.abs() < 0.95 && v > 0.0 {
        format!("{:.1}", v.max(0.1))
    } else {
        format!("{}", v.round() as i64)
    }
}

/// The message of a piece cut free, by `operation` when it is known.
pub fn loose_piece_message(operation: Option<&str>, size: [f64; 2], at: [f64; 2]) -> String {
    let (w, h) = (spoken(size[0]), spoken(size[1]));
    let (x, y) = (at[0].round() as i64, at[1].round() as i64);
    match operation {
        Some(operation) => format!(
            "{operation} cuts free a piece of {w} × {h} mm at X{x} Y{y} with nothing holding it. \
             Add tabs, or leave a thin skin."
        ),
        None => format!(
            "A piece of {w} × {h} mm at X{x} Y{y} is cut free with nothing holding it. Add tabs, \
             or leave a thin skin."
        ),
    }
}

/// The nodes next to `k` along X and Y, none beyond the grid's edge.
fn beside(g: &Grid, k: usize) -> [Option<usize>; 4] {
    let (i, j) = (k % g.nx, k / g.nx);
    [
        (i > 0).then(|| k - 1),
        (i + 1 < g.nx).then(|| k + 1),
        (j > 0).then(|| k - g.nx),
        (j + 1 < g.ny).then(|| k + g.nx),
    ]
}

fn material(map: &HeightMap, k: usize) -> bool {
    map.z[k] > map.bottom + SKIN
}

/// Whether `k` is on the outline of the stock before the cut.
fn on_outline(initial: &HeightMap, k: usize) -> bool {
    material(initial, k)
        && beside(&initial.grid, k)
            .iter()
            .any(|n| n.is_none_or(|n| !material(initial, n)))
}

/// Whether material at `k` reaches that outline (the module's
/// documentation).
fn reaches_outline(initial: &HeightMap, k: usize) -> bool {
    on_outline(initial, k)
        || beside(&initial.grid, k)
            .into_iter()
            .flatten()
            .any(|n| on_outline(initial, n))
}

/// The pieces of `cut` (the stock after the program) that nothing holds, of
/// at least `min_area` (mm²), row by row; `initial` is the stock before any
/// cut, on the same grid. Each node is visited once.
pub fn loose_pieces(initial: &HeightMap, cut: &HeightMap, min_area: f64) -> Vec<LoosePiece> {
    let g = cut.grid;
    let mut out = Vec::new();
    if initial.z.len() != cut.z.len() {
        return out;
    }
    let mut seen = vec![false; cut.z.len()];
    let mut open: Vec<usize> = Vec::new();
    for node in 0..cut.z.len() {
        if seen[node] || !material(cut, node) {
            continue;
        }
        seen[node] = true;
        open.push(node);
        let mut held = false;
        let mut nodes = 0usize;
        let (mut lo, mut hi) = ([usize::MAX; 2], [0usize; 2]);
        while let Some(k) = open.pop() {
            nodes += 1;
            for (axis, place) in [k % g.nx, k / g.nx].into_iter().enumerate() {
                lo[axis] = lo[axis].min(place);
                hi[axis] = hi[axis].max(place);
            }
            held = held || reaches_outline(initial, k);
            for n in beside(&g, k).into_iter().flatten() {
                if !seen[n] && material(cut, n) {
                    seen[n] = true;
                    open.push(n);
                }
            }
        }
        let area = nodes as f64 * g.cell_area();
        if held || area < min_area {
            continue;
        }
        // Each node stands for a cell round it: the wall is somewhere
        // between the last node of the piece and the next one, cut away.
        let size = std::array::from_fn(|a| (hi[a] - lo[a] + 1) as f64 * g.step[a]);
        let at = std::array::from_fn(|a| g.origin[a] + (lo[a] + hi[a]) as f64 / 2.0 * g.step[a]);
        out.push(LoosePiece {
            message: loose_piece_message(None, size, at),
            size,
            at,
            area,
            operation: None,
            node,
        });
    }
    out
}

/// Never cut away.
const STANDS: u32 = u32::MAX;
/// No material before the cut.
const EMPTY: u32 = u32::MAX - 1;

/// When each node of a stock was cut away, noted after each operation, to
/// tell which one freed a piece.
#[derive(Clone, Debug)]
pub struct CutAway {
    /// [`STANDS`], [`EMPTY`], or the step after which the node was gone: 0
    /// before the program, an operation's index + 1.
    step: Vec<u32>,
    steps: u32,
}

impl CutAway {
    /// Nothing cut yet of `initial`.
    pub fn new(initial: &HeightMap) -> CutAway {
        let of = |k| {
            if material(initial, k) { STANDS } else { EMPTY }
        };
        CutAway {
            step: (0..initial.z.len()).map(of).collect(),
            steps: 0,
        }
    }

    fn note(&mut self, step: u32, map: &HeightMap) {
        self.steps = self.steps.max(step);
        let gone = map.bottom + SKIN;
        for (at, z) in self.step.iter_mut().zip(&map.z) {
            if *at == STANDS && *z <= gone {
                *at = step;
            }
        }
    }

    /// Notes the stock the program starts from, when earlier operations
    /// cut it first.
    pub fn before(&mut self, map: &HeightMap) {
        self.note(0, map);
    }

    /// Notes the stock after the program's operation `operation`; the
    /// operations in their order.
    pub fn after(&mut self, operation: usize, map: &HeightMap) {
        self.note(operation as u32 + 1, map);
    }

    /// Gives each of `pieces` ([`loose_pieces`] of the stock last noted) the
    /// operation that frees it, the first after which nothing held it, and
    /// its message with that operation's name; the pieces then in the order
    /// they come free. One free before the program keeps none.
    pub fn name(&self, initial: &HeightMap, program: &Program, pieces: &mut [LoosePiece]) {
        if pieces.is_empty() {
            return;
        }
        // The step that ends each node's hold: the outline's material is held
        // until it is cut away, any other for as long as a way of material
        // leads to the outline. Found from the last step down, each node
        // reached first along the way that stands the longest.
        let last = self.steps as usize + 1;
        let gone = |k: usize| match self.step[k] {
            STANDS => last,
            step => step as usize,
        };
        let mut open: Vec<Vec<usize>> = vec![Vec::new(); last + 1];
        let mut seen: Vec<bool> = self.step.iter().map(|s| *s == EMPTY).collect();
        for (k, seen) in seen.iter_mut().enumerate() {
            if !*seen && reaches_outline(initial, k) {
                *seen = true;
                open[gone(k)].push(k);
            }
        }
        let mut held = vec![0u32; self.step.len()];
        for step in (0..=last).rev() {
            while let Some(k) = open[step].pop() {
                held[k] = step as u32;
                for n in beside(&initial.grid, k).into_iter().flatten() {
                    if !seen[n] {
                        seen[n] = true;
                        open[gone(n).min(step)].push(n);
                    }
                }
            }
        }
        for piece in pieces.iter_mut() {
            let step = held[piece.node] as usize;
            piece.operation = if step < last {
                step.checked_sub(1)
            } else {
                None
            };
            let name = piece
                .operation
                .and_then(|k| program.operations.get(k))
                .map(|op| op.name.as_str());
            piece.message = loose_piece_message(name, piece.size, piece.at);
        }
        pieces.sort_by_key(|p| p.operation);
    }
}

#[cfg(test)]
#[path = "loose_tests.rs"]
mod tests;
