// SPDX-License-Identifier: MIT
//! A drilling's Top where the earlier operations cut the stock down: a drilling
//! whose Top and Retract Height are
//! Auto starts at the highest stock the setup's earlier operations leave
//! about its holes, not at the stock's top, so it feeds no air and its
//! flutes are measured from there. The stock is simulated as the
//! drilled-first check does (nothing assumed cut before the setup's
//! earlier operations), over the tool's whole width and a margin about
//! every hole. It is only lowered when the holder can never come below
//! the stock's top (the tool's stick-out reaches the hole's bottom from
//! above it); anything in doubt keeps the stock's top. In a pattern only
//! the pattern's own operations count: the others cut copy 1 alone, and
//! the drilling's copies would start in uncut stock (mitcad#6477).

#[allow(unused_imports)]
use crate::ops::*;

use super::super::Document;
use super::drilled_first::{Window, cut};
use super::{Computed, SetupFrame};
use crate::cam::engine::stock::{Grid, HeightMap};
use crate::cam::{CamMachine, CamOperation, CamSetup, CamTool};
use crate::kernel::Kernel;

/// What the window reaches past the tool's (or its shank's) radius (mm).
const MARGIN: f64 = 1.0;

/// A Top less than this below the stock's top is not worth it (mm).
const WORTH: f64 = 0.5;

/// Grid nodes across a window.
const NODES_ACROSS: f64 = 24.0;

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamClearedTopOps<K: Kernel> {
    /// The Top of drilling `op` with `tool` at `holes` down to `bottom`
    /// where the earlier operations of `setup` cut the stock below `top`
    /// (the stock's): `None` when they don't, or when it can't be told.
    #[allow(clippy::too_many_arguments)]
    fn cam_drill_cleared_top(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        tool: &CamTool,
        holes: &[[f64; 2]],
        top: f64,
        bottom: f64,
        done: &[Computed],
    ) -> Option<f64>;
}

impl<K: Kernel> CamClearedTopOps<K> for Document<K> {
    #[allow(clippy::too_many_arguments)]
    fn cam_drill_cleared_top(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        tool: &CamTool,
        holes: &[[f64; 2]],
        top: f64,
        bottom: f64,
        done: &[Computed],
    ) -> Option<f64> {
        if machine.machine.lathe.is_some() || holes.is_empty() {
            return None;
        }
        // The holder stays above the stock's top all the way down.
        if !(tool.length > 0.0 && bottom + tool.length >= top - 1e-9) {
            return None;
        }
        let r = tool.diameter.max(tool.shank_diameter.unwrap_or(0.0)) / 2.0 + MARGIN;
        let step = (2.0 * r / NODES_ACROSS).max(0.05);
        let coarse = self
            .cam_stock_map(setup, sf, step.max(0.25), 400_000)
            .ok()?;
        let reach_out = r + 2.0 * coarse.grid.step[0].max(coarse.grid.step[1]);
        let mut windows: Vec<Window> = Vec::new();
        for h in holes {
            let (lo, hi) = (
                [h[0] - r * 1.2, h[1] - r * 1.2],
                [h[0] + r * 1.2, h[1] + r * 1.2],
            );
            let mut highest = coarse.bottom;
            let g = coarse.grid;
            for j in 0..g.ny {
                for i in 0..g.nx {
                    let x = g.origin[0] + i as f64 * g.step[0];
                    let y = g.origin[1] + j as f64 * g.step[1];
                    if (x - h[0]).abs() <= reach_out && (y - h[1]).abs() <= reach_out {
                        highest = highest.max(coarse.at(i, j));
                    }
                }
            }
            windows.push(Window {
                hole: *h,
                map: HeightMap::flat(Grid::covering(lo, hi, step), coarse.bottom, highest),
                lo,
                hi,
            });
        }
        // An earlier operation that fails: it can't be told.
        let copied = setup.copied_with(op.id).map(|p| p.operations.as_slice());
        let program = self
            .cam_program_before(setup, sf, machine, op, copied, done)
            .ok()?;
        if program.operations.is_empty() {
            return None;
        }
        cut(&program, &mut windows);
        let mut highest = f64::NEG_INFINITY;
        for w in &windows {
            let g = w.map.grid;
            for j in 0..g.ny {
                for i in 0..g.nx {
                    let x = g.origin[0] + i as f64 * g.step[0];
                    let y = g.origin[1] + j as f64 * g.step[1];
                    if (x - w.hole[0]).hypot(y - w.hole[1]) <= r {
                        highest = highest.max(w.map.at(i, j));
                    }
                }
            }
        }
        // Rounded up to the thousandth, never above the stock's top.
        let cleared = ((highest * 1000.0).ceil() / 1000.0).min(top);
        (highest.is_finite() && cleared < top - WORTH).then_some(cleared)
    }
}
