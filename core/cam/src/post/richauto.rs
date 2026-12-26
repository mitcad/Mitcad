// SPDX-License-Identifier: MIT
//! RichAuto's DSP hand controllers (AutoNow A1X, B1X and B5X) on mills and
//! routers (mitcad#6457), written from the G code reference list, the
//! settings and the example programs of the manufacturer's user's manuals
//! (docs/cam.md, "Post-processors"; read for the G-code only, no code
//! taken):
//!
//! - The controller stops at a code it does not know or passes over it, so
//!   the dialect writes only codes of the manuals' list. `G53`, `G94`,
//!   `G91.1`, `M0`, `M2` and `M7` are not in it.
//! - What it reads of a program is a setting (*Auto Pro Setup*, *G Code
//!   Setup*): as delivered it ignores `F`, `S`, `T` and `G54` and takes an
//!   arc's I and J from the arc's start (*AbsCntr* Off). A notice, written
//!   even when comments are off, says how to set it for the program.
//! - The header is `G90 G17`, `G21` and the work offset (`G54` to `G59`).
//!   The list has `G20`, but a vendor of these controllers says that
//!   programs must be metric; a controller that passes over `G20` would cut
//!   an inch program at the wrong size and height, so inches are refused.
//!   For the same reason (*G54* may be ignored) the work offset is not
//!   changed within a program.
//! - The T word alone changes the tool: it calls the tool changer or
//!   switches to the spindle of that number, with the length and the offsets
//!   the controller keeps for it, so no `M06` and no `G43` are written. No
//!   code that waits for the operator is in the list: a second tool changed
//!   by hand is refused, and a manual change's first tool is only named.
//! - `M03 S`, `M04 S`, `M05`; `M08` flood, `M09` off; mist and air blast are
//!   refused. `G04` is in milliseconds.
//! - `G2` and `G3` with I and J from the start point, in the XY plane. The
//!   manuals show neither a whole turn nor an arc that moves Z: a whole turn
//!   is two half turns, a helix is written as short lines.
//! - Drilling is written as moves: the list names `G73` and `G81` to `G83`
//!   without their words.
//! - No machine coordinates: a machine's park position is not written,
//!   which a comment says. `M30` ends the program; the manuals name program
//!   files `.cnc`.

use super::grbl::work_offset;
use super::{Job, Output, PostProcessor, ToolChange};
use crate::CamError;
use crate::gcode::ToolWord;
use crate::program::{Coolant, SpindleDirection};
use crate::tool::Tool;
use crate::toolpath::P3;

pub struct RichAutoDsp;

/// How the controller must be set to read the program, a comment line each.
const SETTINGS: [&str; 2] = [
    "Set the controller's G Code Setup to read F, S, T and",
    "G54, with AbsCntr Off, before running this program.",
];

impl PostProcessor for RichAutoDsp {
    fn id(&self) -> &'static str {
        "richauto_dsp"
    }
    fn label(&self) -> &'static str {
        "RichAuto DSP"
    }
    fn extension(&self) -> &'static str {
        "cnc"
    }
    fn full_circles(&self) -> bool {
        false
    }
    fn helical_arcs(&self) -> bool {
        false
    }
    fn takes_inches(&self) -> bool {
        false
    }
    fn stops_for_operator(&self) -> bool {
        false
    }
    fn header(&self, out: &mut Output, job: &Job) -> Result<(), CamError> {
        for line in SETTINGS {
            out.notice(line);
        }
        out.line("G90 G17");
        let units = out.units_code();
        out.line(units);
        out.line(work_offset(job.program.work_offset));
        Ok(())
    }
    fn footer(&self, out: &mut Output, _job: &Job) {
        out.line("M30");
    }
    fn tool_change(&self, out: &mut Output, change: &ToolChange) -> Result<(), CamError> {
        let tool = change.tool;
        if tool.number == 0 {
            return Err(CamError::new(format!(
                "{} numbers its tools from 1; give {} another number.",
                self.label(),
                tool.name
            )));
        }
        if change.manual {
            // The first tool, in the spindle when the program starts; a
            // later one is refused (`stops_for_operator`).
            out.comment(&format!("Tool {}: {}", tool.number, tool.name));
        } else {
            out.line(format!("T{}", tool.number));
        }
        Ok(())
    }
    /// The controller changes the tool while it reads T.
    fn tool_word(&self) -> ToolWord {
        ToolWord::Changes
    }
    /// The controller keeps each tool's length and applies it at `T`.
    fn length_offset(&self, _out: &mut Output, _tool: &Tool) -> Result<(), CamError> {
        Ok(())
    }
    /// Never asked for (`stops_for_operator`): there is no `M0`.
    fn pause(&self, _out: &mut Output, _message: &str) {}
    fn spindle_on(
        &self,
        out: &mut Output,
        rpm: f64,
        direction: SpindleDirection,
    ) -> Result<(), CamError> {
        let m = match direction {
            SpindleDirection::Cw => "M03",
            SpindleDirection::Ccw => "M04",
        };
        out.line(format!("{m} S{}", out.rpm(rpm)));
        Ok(())
    }
    fn spindle_off(&self, out: &mut Output) {
        out.line("M05");
    }
    fn coolant(&self, out: &mut Output, coolant: Coolant) -> Result<(), CamError> {
        out.line(match coolant {
            Coolant::Off => "M09",
            Coolant::Flood => "M08",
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
    /// `G04 P` in milliseconds.
    fn dwell(&self, out: &mut Output, seconds: f64) {
        out.line(format!("G04 P{}", out.milliseconds(seconds)));
    }
    /// There is no move in machine coordinates (`G53`): the program ends at
    /// the safe height and says so.
    fn park(&self, out: &mut Output, _at: P3) {
        out.comment(
            "The machine's park position is not written: RichAuto DSP has no move in machine \
             coordinates.",
        );
    }
}
