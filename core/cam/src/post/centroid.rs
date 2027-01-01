// SPDX-License-Identifier: MIT
//! Centroid's CNC12 control for mills and routers (the Acorn, AcornSix,
//! AllIn1DC, Oak and Hickory boards), after the post contributed in GitHub
//! mitcad/Mitcad#2027 and the report GitHub mitcad/Mitcad#1976, held against
//! Centroid's description of its G codes and M codes (docs/cam.md,
//! "Post-processors"; read for its G-code only, no code taken):
//!
//! - The header `G90 G94 G17 G40 G49 G80`, `G21` or `G20` and the work
//!   offset (`G54` to `G59`, also changed within a program).
//! - Arcs: I and J are the distances from the arc's start to its center
//!   while bit 0 of the control's parameter 2 is clear, as it is by
//!   default. `G91.1` is not one of its codes and is not written.
//! - `T M6` is the tool change, by hand and by a changer alike: `M6` takes Z
//!   home, stops the spindle and the coolant, then asks the operator for the
//!   tool or runs the changer. The length follows from the control's
//!   library with `G43 H`. Tools are numbered 1 to 200, as the library is;
//!   another number is refused.
//! - Before every change and at the end the spindle rises in machine
//!   coordinates, `G53 G0 Z` to the machine's tool change Z. `G53` holds for
//!   its own line and needs `G90`; the machine must be homed.
//! - `S M3`, `S M4`, `M5`; `M7` mist, `M8` flood, `M9` off; there is no
//!   command for air blast, which is refused.
//! - `G4 P` and the cycles' `P` are seconds, 0.01 to 327.67; a longer or a
//!   shorter wait is refused.
//! - Drilling cycles `G81`, `G82`, `G83` and `G73` with `G98` or `G99`, the
//!   peck depth in `Q`, ended by `G80`. `G83` and `G73` are written without
//!   a dwell: a drilling with pecks has none.
//! - Tapping cycles `G84` and, left-hand, `G74`. For rigid tapping `Q` is
//!   the thread's pitch, and it is not modal: it stands on every hole's
//!   line. In a floating holder there is no `Q`, and `P` is the dwell.
//! - Comments after a semicolon, the form Centroid describes for a comment
//!   on any line; it does not describe parentheses. `M0` stops for the
//!   operator; `M30` ends the program. `.nc` files.

use super::grbl::work_offset;
use super::{CommentStyle, CycleStyle, Job, Output, PostProcessor, Tapping, ToolChange};
use crate::CamError;
use crate::tool::Tool;

/// The tool numbers of the control's tool library.
pub const TOOL_NUMBERS: std::ops::RangeInclusive<u32> = 1..=200;

/// The shortest and the longest dwell, in seconds.
pub const DWELL_SECONDS: [f64; 2] = [0.01, 327.67];

pub struct Centroid;

impl Centroid {
    fn check_number(&self, tool: &Tool) -> Result<(), CamError> {
        if TOOL_NUMBERS.contains(&tool.number) {
            return Ok(());
        }
        Err(CamError::new(format!(
            "{} takes tools 1 to 200 (its tool library); give {} a number from 1 to 200.",
            self.label(),
            tool.name
        )))
    }
}

impl PostProcessor for Centroid {
    fn id(&self) -> &'static str {
        "centroid"
    }
    fn label(&self) -> &'static str {
        "Centroid CNC12 (Acorn)"
    }
    fn comment_style(&self) -> CommentStyle {
        CommentStyle::Semicolon
    }
    /// A pattern's work offset per copy (PT1).
    fn work_offset_change(&self, n: u8) -> Option<String> {
        Some(work_offset(n))
    }
    /// Manual G-code (PT4): its header holds only the modes and the work
    /// offset, written again after a block.
    fn manual_control(&self) -> Option<crate::turning::Control> {
        Some(crate::turning::Control::Fanuc)
    }
    fn canned_cycles(&self) -> CycleStyle {
        CycleStyle::Modal
    }
    fn tapping(&self, _rigid: bool) -> Option<Tapping> {
        Some(Tapping::Canned)
    }
    fn rigid_tap_pitch(&self) -> bool {
        true
    }
    fn dwell_limits(&self) -> Option<[f64; 2]> {
        Some(DWELL_SECONDS)
    }
    fn tool_length_offset(&self) -> bool {
        true
    }
    fn header(&self, out: &mut Output, job: &Job) -> Result<(), CamError> {
        out.line("G90 G94 G17 G40 G49 G80");
        let units = out.units_code();
        out.line(units);
        out.line(work_offset(job.program.work_offset));
        Ok(())
    }
    /// `G53 G0 Z` (the machine's tool change Z) before every change and at
    /// the end, across first after a change.
    fn rises_in_machine_coordinates(&self) -> bool {
        true
    }
    fn footer(&self, out: &mut Output, _job: &Job) {
        out.line("M30");
    }
    fn tool_change(&self, out: &mut Output, change: &ToolChange) -> Result<(), CamError> {
        self.check_number(change.tool)?;
        out.line(format!("T{} M6", change.tool.number));
        Ok(())
    }
    /// Also after a change that the program's own rack lines made: `H` is a
    /// place in the control's library.
    fn length_offset(&self, out: &mut Output, tool: &Tool) -> Result<(), CamError> {
        self.check_number(tool)?;
        out.line(format!("G43 H{}", tool.number));
        Ok(())
    }
}
