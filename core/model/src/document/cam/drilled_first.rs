// SPDX-License-Identifier: MIT
//! H3: a tap, a reamer or a boring head (H2c) goes only where the hole
//! was drilled first: none of them cuts from solid. The stock as the
//! setup's earlier operations leave it (nothing assumed cut before them,
//! not even by an earlier setup) is simulated on a fine grid about each
//! hole: inside most of the tap drill's circle it must be down to the
//! tap's lowest point, or Generate refuses the tapping in words, saying
//! where and what to drill. In a pattern the pattern's own operations must
//! drill it: the others cut copy 1 alone (mitcad#6477).
//!
//! A thread mill goes only where there is room for it in the same way: the
//! circle it turns in must be cut to its lowest point at each hole.

use super::super::Document;
use super::{CamComputed, Computed, SetupFrame};
use crate::cam::engine::Program;
use crate::cam::engine::stock::{Cutter, Grid, HeightMap};
use crate::cam::engine::toolpath::Move;
use crate::cam::{CamMachine, CamOperation, CamSetup, CamTool};
use crate::kernel::Kernel;
use std::borrow::Cow;
use std::collections::BTreeMap;

type P3 = [f64; 3];

/// The share of the tap drill's radius that must be drilled to the tap's
/// lowest point: what the grid and a drill's slight runout leave at its
/// edge is not taken for uncut material.
const DRILLED_SHARE: f64 = 0.9;

/// Grid nodes across the tap drill's diameter about each hole.
const NODES_ACROSS: f64 = 24.0;

/// What a node may stand above the tap's lowest point (mm): the
/// simulation's own rounding.
const TOLERANCE: f64 = 0.01;

/// The box a move's cut can reach, the cutter's radius about it.
fn reach(from: P3, m: &Move, radius: f64) -> ([f64; 2], [f64; 2]) {
    let to = m.to();
    let (mut lo, mut hi) = (
        [from[0].min(to[0]), from[1].min(to[1])],
        [from[0].max(to[0]), from[1].max(to[1])],
    );
    if let Move::Arc { center, .. } = m {
        let r = (from[0] - center[0]).hypot(from[1] - center[1]);
        lo = [lo[0].min(center[0] - r), lo[1].min(center[1] - r)];
        hi = [hi[0].max(center[0] + r), hi[1].max(center[1] + r)];
    }
    (
        [lo[0] - radius, lo[1] - radius],
        [hi[0] + radius, hi[1] + radius],
    )
}

/// The stock about a hole: a small fine height map the program cuts.
#[derive(Clone)]
pub(super) struct Window {
    pub(super) hole: [f64; 2],
    pub(super) map: HeightMap,
    pub(super) lo: [f64; 2],
    pub(super) hi: [f64; 2],
}

/// Cuts the windows by the program's moves as [`crate::cam::engine::stock::simulate`]
/// does, each move only where it can reach.
pub(super) fn cut(program: &Program, windows: &mut [Window]) {
    let mut previous: Option<(u32, P3)> = None;
    for op in &program.operations {
        let Some(first) = op.toolpath.moves.first() else {
            continue;
        };
        let cutter = Cutter::of(&op.tool);
        let first_to = first.to();
        let mut at = match previous {
            Some((tool, end)) if tool == op.tool.number => end,
            _ => [first_to[0], first_to[1], first_to[2].max(program.safe_z)],
        };
        for m in &op.toolpath.moves {
            // A rapid is cut along the legs the posts write: its box holds
            // them (Z up or down first, both ends inside it).
            let (lo, hi) = reach(at, m, cutter.radius);
            for w in windows.iter_mut() {
                if lo[0] <= w.hi[0] && hi[0] >= w.lo[0] && lo[1] <= w.hi[1] && hi[1] >= w.lo[1] {
                    w.map.cut_move(&cutter, at, m);
                }
            }
            at = m.to();
        }
        previous = Some((op.tool.number, at));
    }
}

/// A hole the earlier operations leave material in.
struct Undrilled {
    hole: [f64; 2],
    /// The highest the stock stands there, and how far down it must be cut.
    top: f64,
    bottom: f64,
}

/// The first hole not cut down to its bottom (of `holes`, one for each
/// window) `within` of its middle.
fn undrilled(windows: &[Window], within: f64, holes: &[([f64; 2], f64)]) -> Option<Undrilled> {
    windows.iter().zip(holes).find_map(|(w, (_, bottom))| {
        let bottom = *bottom;
        let g = w.map.grid;
        let mut worst: Option<f64> = None;
        for j in 0..g.ny {
            for i in 0..g.nx {
                let x = g.origin[0] + i as f64 * g.step[0];
                let y = g.origin[1] + j as f64 * g.step[1];
                if (x - w.hole[0]).hypot(y - w.hole[1]) > within {
                    continue;
                }
                let z = w.map.at(i, j);
                if z > bottom + TOLERANCE {
                    worst = Some(worst.map_or(z, |v: f64| v.max(z)));
                }
            }
        }
        worst.map(|top| Undrilled {
            hole: w.hole,
            top,
            bottom,
        })
    })
}

impl<K: Kernel> Document<K> {
    /// The toolpaths of the operations of `setup` before `op` (of those in
    /// `only` alone, when given), in order:
    /// from `done`, else kept from before ([`CamComputed`]), else computed
    /// with the holes their Hole Selection finds, each once and with those
    /// before it at hand. Refused with the name of the first that fails.
    pub(super) fn cam_program_before(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        only: Option<&[u32]>,
        done: &[Computed],
    ) -> Result<Program, String> {
        let frame = Ok(*sf);
        let kept = self.side_cache::<CamComputed>();
        let mut known = BTreeMap::new();
        let mut program = Program::new(&setup.name, sf.safe_z);
        // `done` with the operations computed here after it.
        let mut before = Cow::Borrowed(done);
        for earlier in setup
            .operations
            .iter()
            .take_while(|o| o.id != op.id)
            .filter(|o| !o.suppressed && only.is_none_or(|ids| ids.contains(&o.id)))
        {
            let computed = before
                .iter()
                .find(|c| c.id == earlier.id)
                .and_then(|c| c.result.clone());
            let result = match computed {
                Some(result) => result,
                None => {
                    let fingerprint = self.cam_fingerprint_known(
                        setup,
                        &frame,
                        Some(machine),
                        earlier,
                        &|body| self.body_version(body),
                        &mut known,
                    );
                    let key = (setup.id, earlier.id, fingerprint);
                    let result = match kept.get(key) {
                        Some(milled) => Ok(milled),
                        None => self
                            .cam_op_with_holes(setup, sf, earlier)
                            .and_then(|o| {
                                self.cam_compute_operation(setup, sf, machine, &o, &before)
                            })
                            .inspect(|milled| kept.keep(key, milled)),
                    };
                    before.to_mut().push(Computed {
                        id: earlier.id,
                        name: earlier.name.clone(),
                        fingerprint,
                        result: Some(result.clone()),
                    });
                    result
                }
            };
            let milled = result.map_err(|_| earlier.name.clone())?;
            program.operations.push(milled.program);
        }
        Ok(program)
    }

    /// Refuses drilling `op` with `tool` (a tap, a reamer or a boring head)
    /// at `holes` down to `bottom` unless every hole is drilled first by
    /// the earlier operations of `setup` (H3).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn cam_check_drilled_first(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        tool: &CamTool,
        holes: &[[f64; 2]],
        bottom: f64,
        done: &[Computed],
    ) -> Result<(), String> {
        let Some(drill) = tool.pre_hole_diameter().filter(|d| *d > 0.0) else {
            return Ok(());
        };
        let holes: Vec<([f64; 2], f64)> = holes.iter().map(|h| (*h, bottom)).collect();
        match self.cam_undrilled(setup, sf, machine, op, (drill, 0.0), &holes, done)? {
            None => Ok(()),
            Some(found) => Err(format!(
                "Tool {} would cut into undrilled material at X{} Y{}: the stock \
                 there is at Z{}, it goes to Z{}. Drill Ø{} below Z{} first, in an \
                 earlier operation of this setup.",
                tool.number,
                round(found.hole[0]),
                round(found.hole[1]),
                round(found.top),
                round(bottom),
                round(drill),
                round(bottom),
            )),
        }
    }

    /// Refuses `op` with tool `number` unless the setup's operations before
    /// it cut a round room `drill` across at each of `holes` (its middle
    /// and how far down), never narrower than `cutter`, what goes down in
    /// it; `fix` says what to do, given that depth.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn cam_check_room(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        number: u32,
        (drill, cutter): (f64, f64),
        holes: &[([f64; 2], f64)],
        done: &[Computed],
        fix: &dyn Fn(&str) -> String,
    ) -> Result<(), String> {
        match self.cam_undrilled(setup, sf, machine, op, (drill, cutter), holes, done)? {
            None => Ok(()),
            Some(found) => Err(format!(
                "Tool {} would cut into undrilled material at X{} Y{}: the stock \
                 there is at Z{}, it goes to Z{}. {}",
                number,
                round(found.hole[0]),
                round(found.hole[1]),
                round(found.top),
                round(found.bottom),
                fix(&round(found.bottom)),
            )),
        }
    }

    /// The first of `holes` (its middle and how far down) that the
    /// operations of `setup` before `op` do not cut `drill` across, but for
    /// a little at its edge, and all of `cutter` across; none on a lathe.
    /// Refused when one of them fails, and where a pattern copies
    /// `op` without what drills its holes.
    #[allow(clippy::too_many_arguments)]
    fn cam_undrilled(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        (drill, cutter): (f64, f64),
        holes: &[([f64; 2], f64)],
        done: &[Computed],
    ) -> Result<Option<Undrilled>, String> {
        if machine.machine.lathe.is_some() {
            return Ok(None);
        }
        let within = (DRILLED_SHARE * drill / 2.0).max(cutter / 2.0);
        // Each window reaches a little past what is looked at.
        let r = (drill / 2.0).max(cutter / 2.0);
        let step = drill / NODES_ACROSS;
        // The stock before anything is cut, coarse: its highest node about
        // a hole is where its window starts (never lower than it is).
        let coarse = self.cam_stock_map(setup, sf, step.max(0.25), 400_000)?;
        let reach_out = r + 2.0 * coarse.grid.step[0].max(coarse.grid.step[1]);
        let mut windows: Vec<Window> = Vec::new();
        for (h, _) in holes {
            let (lo, hi) = (
                [h[0] - r * 1.2, h[1] - r * 1.2],
                [h[0] + r * 1.2, h[1] + r * 1.2],
            );
            let mut top = coarse.bottom;
            let g = coarse.grid;
            for j in 0..g.ny {
                for i in 0..g.nx {
                    let x = g.origin[0] + i as f64 * g.step[0];
                    let y = g.origin[1] + j as f64 * g.step[1];
                    if (x - h[0]).abs() <= reach_out && (y - h[1]).abs() <= reach_out {
                        top = top.max(coarse.at(i, j));
                    }
                }
            }
            let grid = Grid::covering(lo, hi, step);
            windows.push(Window {
                hole: *h,
                map: HeightMap::flat(grid, coarse.bottom, top),
                lo,
                hi,
            });
        }
        let before = |only: Option<&[u32]>| {
            self.cam_program_before(setup, sf, machine, op, only, done)
                .map_err(|name| {
                    format!(
                        "The earlier operation {name} fails, so it can't be told whether the \
                         holes are drilled. Fix it first."
                    )
                })
        };
        let mut copy = windows.clone();
        cut(&before(None)?, &mut windows);
        if let Some(found) = undrilled(&windows, within, holes) {
            return Ok(Some(found));
        }
        // The other copies of a pattern: only its own operations cut there.
        if let Some(pattern) = setup.copied_with(op.id) {
            cut(&before(Some(&pattern.operations))?, &mut copy);
            if undrilled(&copy, within, holes).is_some() {
                return Err(format!(
                    "Its holes are drilled outside the pattern {}: the pattern's other \
                     copies would cut into undrilled material. Add the drilling to the \
                     pattern, or turn on Already Drilled when those holes are drilled \
                     elsewhere.",
                    pattern.name
                ));
            }
        }
        Ok(None)
    }
}

fn round(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}
