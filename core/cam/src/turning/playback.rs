// SPDX-License-Identifier: MIT
//! A turning program's stock at any place, forwards and backwards, for
//! Simulate's player (docs/cam.md "Simulation playback"): the turned
//! section ([`TurnStock`]) on the engine of [`crate::playback`].
//!
//! The moves are cut exactly as [`super::stock::simulate_turning`] cuts
//! them (the same places along each move, the first move of each
//! operation not cut), so the stock at the end is that simulation's, to
//! the bit. For now the programs of two axes only (X and Z): a live tool
//! or the sub-spindle's hand-over is refused ([`two_axis`]); a mill-turn's
//! stock will be another [`Cuts`] on the same engine.

use super::stock::{TurnStock, move_samples};
use super::tool::TurningTool;
use super::{PXZ, TurnMove, TurnPart, TurningProgram};
use crate::machine::Finding;
use crate::playback::{Cuts, Keyframes, P3, Stopped, cut_all};

/// Why the player does not take a turning program yet: its first live
/// tool operation or the hand-over (none: it takes it).
pub fn two_axis(program: &TurningProgram) -> Result<(), String> {
    if let Some(op) = program.operations.iter().find(|o| o.live.is_some()) {
        return Err(format!(
            "{}: the player takes turning in X and Z for now; live tools come with mill-turn.",
            op.name
        ));
    }
    if program.hand_over.is_some() || program.operations.iter().any(|o| o.sub) {
        return Err(
            "The player takes turning in X and Z for now; the sub-spindle comes with mill-turn."
                .to_owned(),
        );
    }
    Ok(())
}

/// A move of the program with where it starts.
#[derive(Clone, Debug)]
struct Step {
    operation: usize,
    move_index: usize,
    tool: usize,
    from: PXZ,
    m: TurnMove,
    /// The first move of an operation, from wherever the tool was, is not
    /// cut (as the simulation takes it).
    cuts: bool,
}

/// A turning program's moves on the turned section.
#[derive(Clone, Debug)]
pub struct TurnCuts {
    steps: Vec<Step>,
    tools: Vec<TurningTool>,
    /// The simulation's step along Z (mm).
    step: f64,
}

impl TurnCuts {
    /// The program's moves on nodes `step` apart: it starts at the change
    /// position, goes back there when the tool is another, and each
    /// operation's first move goes from where the tool is.
    pub fn of(program: &TurningProgram, step: f64) -> TurnCuts {
        let mut steps = Vec::new();
        let mut tools: Vec<TurningTool> = Vec::new();
        // The program starts at the change position; each operation's
        // first move goes from where the tool is.
        let mut at = program.change_position;
        for (oi, op) in program.operations.iter().enumerate() {
            if op.path.moves.is_empty() {
                continue;
            }
            tools.push(op.tool.clone());
            let tool = tools.len() - 1;
            if tools.len() > 1 && tools[tool - 1] != op.tool {
                at = program.change_position;
            }
            for (mi, m) in op.path.moves.iter().enumerate() {
                steps.push(Step {
                    operation: oi,
                    move_index: mi,
                    tool,
                    from: at,
                    m: *m,
                    cuts: mi > 0,
                });
                at = m.to();
            }
        }
        TurnCuts {
            steps,
            tools,
            step: step.max(0.005),
        }
    }

    fn samples(&self, index: usize) -> Vec<PXZ> {
        let s = &self.steps[index];
        move_samples(s.from, &s.m, self.step)
    }

    /// The samples of the first `fraction` of the move by length, and the
    /// point that far along it.
    fn part(&self, index: usize, fraction: f64) -> (Vec<PXZ>, PXZ) {
        let s = &self.steps[index];
        let samples = self.samples(index);
        if fraction >= 1.0 {
            let end = samples.last().copied().unwrap_or(s.from);
            return (samples, end);
        }
        let mut lengths = Vec::with_capacity(samples.len());
        let mut prev = s.from;
        for p in &samples {
            lengths.push((p[0] - prev[0]).hypot(p[1] - prev[1]));
            prev = *p;
        }
        let total: f64 = lengths.iter().sum();
        let want = total * fraction.max(0.0);
        let mut run = 0.0;
        let mut prev = s.from;
        let mut out = Vec::new();
        for (p, len) in samples.iter().zip(&lengths) {
            if run + len > want {
                let t = if *len > 0.0 { (want - run) / len } else { 0.0 };
                let at = [
                    prev[0] + (p[0] - prev[0]) * t,
                    prev[1] + (p[1] - prev[1]) * t,
                ];
                if t > 0.0 {
                    out.push(at);
                }
                return (out, at);
            }
            run += len;
            out.push(*p);
            prev = *p;
        }
        (out, prev)
    }
}

/// The program cut out of `stock` (on nodes `step` apart) to its end,
/// without keyframes: the stock some operations leave.
pub fn cut_program(
    program: &TurningProgram,
    stock: &mut TurnStock,
    step: f64,
    progress: impl FnMut(usize, usize) -> bool,
) -> Result<(), Stopped> {
    cut_all(&TurnCuts::of(program, step), stock, progress)
}

/// The section in the work's X-Z plane as the 3D work coordinates:
/// `[x, 0, z]`.
fn work(p: PXZ) -> P3 {
    [p[0], 0.0, p[1]]
}

impl Cuts for TurnCuts {
    type Stock = TurnStock;
    type Frame = TurnStock;

    fn moves(&self) -> usize {
        self.steps.len()
    }

    fn cut(&self, stock: &mut TurnStock, index: usize) {
        let s = &self.steps[index];
        if !s.cuts {
            return;
        }
        let tool = &self.tools[s.tool];
        for p in self.samples(index) {
            stock.cut(tool, p);
        }
    }

    fn cut_part(&self, stock: &mut TurnStock, index: usize, fraction: f64) {
        let s = &self.steps[index];
        if !s.cuts {
            return;
        }
        let tool = &self.tools[s.tool];
        for p in self.part(index, fraction).0 {
            stock.cut(tool, p);
        }
    }

    fn tip(&self, index: usize, fraction: f64) -> P3 {
        let s = &self.steps[index];
        if fraction <= 0.0 {
            return work(s.from);
        }
        work(self.part(index, fraction.min(1.0)).1)
    }

    fn freeze(&self, stock: &TurnStock) -> TurnStock {
        stock.clone()
    }

    fn thaw(&self, frame: &TurnStock, stock: &mut TurnStock) {
        stock.clone_from(frame);
    }

    fn frames_bytes(&self, frames: &[(usize, TurnStock)]) -> usize {
        frames
            .iter()
            .map(|(_, f)| (f.z.len() + f.inner.len() + f.outer.len()) * std::mem::size_of::<f64>())
            .sum()
    }
}

/// A turning program's stock at any place.
#[derive(Clone, Debug)]
pub struct TurnPlayback {
    keys: Keyframes<TurnCuts>,
    /// The rapids that took a tool into the stock, one per operation.
    pub rapid_cuts: Vec<Finding>,
}

impl TurnPlayback {
    /// The program (of two axes, [`two_axis`]) cut out of the part's stock
    /// from `z_min` to its face on nodes `step` apart, as the simulation
    /// cuts it; keyframes within `budget` bytes; `progress(done, total)`
    /// after each move says whether to go on.
    pub fn build(
        part: &TurnPart,
        program: &TurningProgram,
        z_min: f64,
        step: f64,
        budget: usize,
        progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<TurnPlayback, Stopped> {
        let step = step.max(0.005);
        Self::build_from(
            TurnStock::new(part, z_min, step),
            program,
            step,
            budget,
            progress,
        )
    }

    /// The program cut out of `stock` (on nodes `step` apart, as
    /// [`TurnStock::new`] made it): the stock some operations left
    /// (Simulate's selection from `earlier`, [`cut_program`]).
    pub fn build_from(
        stock: TurnStock,
        program: &TurningProgram,
        step: f64,
        budget: usize,
        progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<TurnPlayback, Stopped> {
        let cuts = TurnCuts::of(program, step);
        let mut rapid_cuts: Vec<Finding> = Vec::new();
        let keys = Keyframes::build(
            cuts,
            stock,
            budget,
            |cuts, stock, index| {
                let s = &cuts.steps[index];
                if !s.cuts {
                    return;
                }
                let tool = &cuts.tools[s.tool];
                let rapid = matches!(s.m, TurnMove::Rapid { .. });
                for p in cuts.samples(index) {
                    let depth = stock.cut(tool, p);
                    if rapid
                        && depth > 0.001
                        && !rapid_cuts.iter().any(|c| c.operation == s.operation)
                    {
                        rapid_cuts.push(Finding {
                            message: format!(
                                "{}: a rapid move takes the tool into the stock.",
                                program.operations[s.operation].name
                            ),
                            operation: s.operation,
                            at: Some([p[0], 0.0, p[1]]),
                        });
                    }
                }
            },
            progress,
        )?;
        Ok(TurnPlayback { keys, rapid_cuts })
    }

    pub fn moves(&self) -> usize {
        self.keys.moves()
    }

    pub fn keyframes(&self) -> (usize, usize) {
        self.keys.keyframes()
    }

    pub fn keyframe_bytes(&self) -> usize {
        self.keys.keyframe_bytes()
    }

    pub fn initial(&self) -> &TurnStock {
        self.keys.initial()
    }

    /// The stock at the end.
    pub fn end(&self) -> &TurnStock {
        &self.keys.end
    }

    /// The operation and move index of the move `index` of the program.
    pub fn place(&self, index: usize) -> Option<(usize, usize)> {
        self.keys
            .cuts
            .steps
            .get(index)
            .map(|s| (s.operation, s.move_index))
    }

    pub fn seek(&mut self, done: usize) -> &TurnStock {
        self.keys.seek(done)
    }

    /// The stock with `done` moves cut and the next one over `fraction`,
    /// and where the controlled point is then (`[x, 0, z]`, x a radius).
    pub fn seek_partial(&mut self, done: usize, fraction: f64) -> (TurnStock, P3) {
        self.keys.seek_partial(done, fraction)
    }
}

#[cfg(test)]
#[path = "playback_tests.rs"]
mod tests;
