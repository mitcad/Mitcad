// SPDX-License-Identifier: MIT
//! The MASSO G3 controller (MASSO G3 and G3 Touch) for mills and routers
//! (mitcad#5414), written from MASSO's published reference of the G codes
//! and M codes it supports (docs/cam.md, "Post-processors"; read for its
//! G-code only, no code taken):
//!
//! - The controller skips every line it cannot run (an unsupported code,
//!   wrong syntax) without stopping, so the dialect writes only codes of
//!   its list: the header `G90 G94 G17`, `G21` or `G20` and the work offset
//!   (`G54` to `G59`, also changed within a program).
//! - `T M6` is its tool change, the T word before `M6` as its reference
//!   asks, for a manual change and a changer alike; the spindle is stopped
//!   with `M5` before it. The tool's length comes with the change, from the
//!   controller's tool table or measured by its tool setter (Auto Tool
//!   Zero): G43 and G49 are not in its list, so no length offset is
//!   written and none is cancelled. As the length is in force for the tool
//!   in the spindle at all times, the program goes up to the safe height in
//!   the work offset before its first change. Tools are numbered 1 to 100
//!   (tool 0 is its laser pointer for dry runs, 101 and up the heads of a
//!   multi-head machine); another number is refused.
//! - `S M3`, `S M4`, `M5`; `M7` mist, `M8` flood, `M9` both off; there is no
//!   command for air blast, which is refused.
//! - Dwells are in milliseconds: `G4 P2000` is two seconds, and a drilling
//!   cycle's `G82 P` likewise.
//! - Canned drilling cycles `G81`, `G82`, `G83` and `G73` with `G98` or
//!   `G99`, the peck depth in `Q` (`G73` backs off by its own fixed amount),
//!   ended by `G80`.
//! - Comments in parentheses, not nested; `M0` pauses until Cycle Start;
//!   `M30` ends the program. The park is `G53 G0` (machine coordinates, on
//!   the move's own line), Z first. MASSO's preferred file type is `.nc`.

use super::grbl::work_offset;
use super::{CycleStyle, Job, Output, PostProcessor, ToolChange};
use crate::CamError;
use crate::tool::Tool;

/// The tool numbers of the main spindle.
pub const TOOL_NUMBERS: std::ops::RangeInclusive<u32> = 1..=100;

pub struct Masso;

impl PostProcessor for Masso {
    /// A pattern's work offset per copy (PT1).
    fn work_offset_change(&self, n: u8) -> Option<String> {
        Some(work_offset(n))
    }
    fn id(&self) -> &'static str {
        "masso"
    }
    /// Manual G-code (PT4): its header holds only the modes and the work
    /// offset, written again after a block.
    fn manual_control(&self) -> Option<crate::turning::Control> {
        Some(crate::turning::Control::Fanuc)
    }
    fn label(&self) -> &'static str {
        "MASSO G3"
    }
    fn canned_cycles(&self) -> CycleStyle {
        CycleStyle::Modal
    }
    fn header(&self, out: &mut Output, job: &Job) -> Result<(), CamError> {
        out.line("G90 G94 G17");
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
        if !TOOL_NUMBERS.contains(&tool.number) {
            return Err(CamError::new(format!(
                "{} takes tools 1 to 100 in its spindle; give {} a number from 1 to 100.",
                self.label(),
                tool.name
            )));
        }
        // The T word before M6 (MASSO's M6 reference): the controller's
        // change, manual or by its changer, which brings the tool's length.
        out.line(format!("T{} M6", tool.number));
        Ok(())
    }
    /// The length comes with `M6` (the tool table or the tool setter);
    /// MASSO has no G43.
    fn length_offset(&self, _out: &mut Output, _tool: &Tool) -> Result<(), CamError> {
        Ok(())
    }
    /// `G4 P` in milliseconds.
    fn dwell(&self, out: &mut Output, seconds: f64) {
        out.line(format!("G4 P{}", out.milliseconds(seconds)));
    }
    /// `G82 P` in milliseconds, as its `G4`.
    fn cycle_dwell(&self, out: &Output, seconds: f64) -> String {
        out.milliseconds(seconds)
    }
}
