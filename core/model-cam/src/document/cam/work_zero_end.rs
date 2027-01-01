// SPDX-License-Identifier: MIT
//! The way back to the work zero at a program's end (mitcad#8002,
//! docs/cam.md "Post-processors"): a post that ends its program above X0 Y0
//! (`PostProcessor::ends_at_work_zero`) goes there across at the safe
//! height, a move that no operation has and that Simulate does not play. So
//! `cam_post` checks it itself, with the last tool, its holder and the
//! spindle: against the setup's whole stock and its fixtures, and, where
//! the setup has its place on the machine, the machine's travel and keep-out
//! zones. A program whose way back is not clear is refused; it is never
//! written anyway, as its end would be the one move nobody asked for.
//!
//! Without the setup's place on the machine the travel cannot be checked in
//! full: a program that with X0 Y0 is longer than the travel is refused, and
//! for any other the answer says in `warnings` what was not checked.

#[allow(unused_imports)]
use crate::ops::*;

use super::super::Document;
use super::SetupFrame;
use crate::cam::engine::machine::{FindingKind, check_with_moves};
use crate::cam::engine::{
    CollisionOptions, Placement, Program, check_collisions_per_operation, work_zero_return,
};
use crate::cam::{CamMachine, CamSetup};
use crate::kernel::Kernel;

/// What the messages call the move, in an operation's place.
const NAME: &str = "The return to X0 Y0";

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamWorkZeroEndOps<K: Kernel> {
    /// Checks the way back to the work zero of a milling program as it is
    /// posted: why it is not clear, in words, or what could not be checked.
    fn cam_work_zero_return(
        &self,
        setup: &CamSetup,
        machine: &CamMachine,
        sf: &SetupFrame,
        program: &Program,
    ) -> Result<Option<String>, String>;
}

/// Whether the program's places and X0 Y0 fit into the machine's travel
/// across, wherever the work zero is on it.
fn fits_the_travel(machine: &CamMachine, program: &Program) -> bool {
    let travel = &machine.machine.travel;
    let moves = program.operations.iter().flat_map(|o| &o.toolpath.moves);
    let (mut low, mut high) = ([0.0_f64; 2], [0.0_f64; 2]);
    for to in moves.map(|m| m.to()) {
        for k in 0..2 {
            low[k] = low[k].min(to[k]);
            high[k] = high[k].max(to[k]);
        }
    }
    (0..2).all(|k| high[k] - low[k] <= travel.max[k] - travel.min[k] + 1e-6)
}

impl<K: Kernel> CamWorkZeroEndOps<K> for Document<K> {
    fn cam_work_zero_return(
        &self,
        setup: &CamSetup,
        machine: &CamMachine,
        sf: &SetupFrame,
        program: &Program,
    ) -> Result<Option<String>, String> {
        let Some(back) = work_zero_return(program, NAME) else {
            return Ok(None);
        };
        let models = self.cam_spindle_models(machine, &back);
        let report = check_collisions_per_operation(
            &back,
            &models,
            &self.cam_setup_obstacles(setup, sf)?,
            &CollisionOptions::before_cut(),
            None,
        );
        let placement = setup.placement.map(|work_origin| Placement { work_origin });
        let found = report
            .collisions
            .into_iter()
            .map(|c| c.message)
            .next()
            .or_else(|| {
                check_with_moves(&machine.machine, &back, placement.as_ref())
                    .into_iter()
                    .find(|f| matches!(f.kind, FindingKind::Travel | FindingKind::Zone))
                    .map(|f| f.finding.message)
            });
        if let Some(message) = found {
            return Err(format!(
                "{message} The program ends with that move at the Safe Height: change the Safe \
                 Height or the work zero, or clear the way."
            ));
        }
        if placement.is_some() {
            return Ok(None);
        }
        if !fits_the_travel(machine, program) {
            return Err(
                "The toolpaths and the return to X0 Y0 together are longer than the machine's \
                 travel: put the work zero nearer to the toolpaths."
                    .to_owned(),
            );
        }
        Ok(Some(
            "The return to X0 Y0 was not checked against the machine's travel and keep-out zones: \
             set the work zero's machine position in the setup to check it."
                .to_owned(),
        ))
    }
}
