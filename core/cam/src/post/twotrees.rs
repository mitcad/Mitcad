// SPDX-License-Identifier: MIT
//! The TwoTrees TTC6050 router with its own controller board (TT_CNC_KIT)
//! and firmware (GRBL_ESP32), mitcad#8002. Written from an operator's report
//! of three programs run on the machine without a cutter (docs/cam.md,
//! "Post-processors"), so only what those programs showed is written:
//!
//! - The header is `G17 G90`, the units and `G54`. The operator keeps the
//!   work's X and Y zero between programs and sets Z again for each tool, so
//!   another work offset than G54 is refused, never written as G54.
//! - `G4` ends the program on this controller. No dwell is written: not for
//!   the machine's spin-up, whatever it says, and an operation that waits
//!   is refused ([`PostProcessor::takes_dwells`]).
//! - A program stopped by `M0` cannot be resumed on the touch screen, and
//!   the machine has no tool changer: one tool per program, put in before it
//!   starts. A second tool and a machine with a tool changer are refused.
//! - `M3 S` and `M5`. `M4` was only seen in a post's template, never run:
//!   a counterclockwise spindle is refused. `M8` and `M9` were in a program
//!   that ran to its end. Mist and air blast are refused.
//! - The program ends above the work zero's X0 Y0 at the safe height, then
//!   `M30` ([`PostProcessor::ends_at_work_zero`]).
//! - The firmware is a port of grbl 1.1: `?`, `~` and `!` are kept out of
//!   comments and names, and drilling is written as moves.

use super::grbl::REALTIME;
use super::{Job, Output, PostProcessor, ToolChange};
use crate::CamError;
use crate::program::{Coolant, SpindleDirection};
use crate::tool::Tool;

pub struct TwoTreesTtc6050;

impl PostProcessor for TwoTreesTtc6050 {
    fn id(&self) -> &'static str {
        "twotrees_ttc6050"
    }
    fn label(&self) -> &'static str {
        "TwoTrees TTC6050 GRBL_ESP32"
    }
    fn stream_commands(&self) -> &'static str {
        REALTIME
    }
    fn stops_for_operator(&self) -> bool {
        false
    }
    fn takes_tool_changers(&self) -> bool {
        false
    }
    fn takes_dwells(&self) -> bool {
        false
    }
    fn ends_at_work_zero(&self) -> bool {
        true
    }
    fn header(&self, out: &mut Output, job: &Job) -> Result<(), CamError> {
        if job.program.work_offset != 1 {
            return Err(CamError::new(format!(
                "{} keeps one work zero between its programs; choose G54 as the setup's work \
                 offset.",
                self.label()
            )));
        }
        out.line("G17 G90");
        let units = out.units_code();
        out.line(units);
        out.line("G54");
        Ok(())
    }
    fn footer(&self, out: &mut Output, _job: &Job) {
        out.line("M30");
    }
    /// The program's one tool, in the spindle when it starts: a later one
    /// and a changer's are refused before.
    fn tool_change(&self, out: &mut Output, change: &ToolChange) -> Result<(), CamError> {
        out.comment(&format!(
            "Tool {}: {}",
            change.tool.number, change.tool.name
        ));
        Ok(())
    }
    /// Each tool's Z zero is set by hand before its program, so an offset
    /// would count its length twice.
    fn length_offset(&self, out: &mut Output, _tool: &Tool) -> Result<(), CamError> {
        out.comment("No tool length offset: set the Z zero with this tool before the program.");
        Ok(())
    }
    /// Never asked for (`stops_for_operator`).
    fn pause(&self, _out: &mut Output, _message: &str) {}
    fn spindle_on(
        &self,
        out: &mut Output,
        rpm: f64,
        direction: SpindleDirection,
    ) -> Result<(), CamError> {
        if direction == SpindleDirection::Ccw {
            return Err(CamError::new(format!(
                "{} has no command for a counter-clockwise spindle that was tried on the machine.",
                self.label()
            )));
        }
        out.line(format!("M3 S{}", out.rpm(rpm)));
        Ok(())
    }
    fn coolant(&self, out: &mut Output, coolant: Coolant) -> Result<(), CamError> {
        out.line(match coolant {
            Coolant::Off => "M9",
            Coolant::Flood => "M8",
            Coolant::Mist => {
                return Err(CamError::new(format!(
                    "{} has no command for mist coolant; use flood coolant.",
                    self.label()
                )));
            }
            Coolant::Air => {
                return Err(CamError::new(format!(
                    "{} has no command for air blast.",
                    self.label()
                )));
            }
        });
        Ok(())
    }
    /// Never asked for (`takes_dwells`).
    fn dwell(&self, _out: &mut Output, _seconds: f64) {}
}
