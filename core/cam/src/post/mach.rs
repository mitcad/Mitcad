// SPDX-License-Identifier: MIT
//! Mach3 and Mach4. Their milling G-code is the same for what the
//! operations write today: `T M6` runs the controller's tool change (its
//! M6 macro stops for a manual change or drives a changer; a DIY changer
//! is written there), followed by the tool length offset from the tool
//! table (G43 H). Arcs use I and J relative to the start (G91.1 in the
//! header). They stay two dialects because their macros differ (Mach3's
//! VB macro files, Mach4's Lua scripts) and so will their changer calls.
//! A dwell is in seconds (the owner's decision of 12.11.2026, mitcad#1013):
//! Mach3's "G4 in milliseconds" setting must be off. Both have the canned
//! drilling cycles (G81, G83, G73 with G98, G80).

use super::grbl::work_offset;
use super::{CycleStyle, Job, Output, PostProcessor, Tapping, ToolChange};
use crate::CamError;

pub struct Mach3;
pub struct Mach4;

fn header(out: &mut Output, job: &Job) {
    out.line("G90 G94 G91.1 G40 G49 G17");
    let units = out.units_code();
    out.line(units);
    out.line(work_offset(job.program.work_offset));
}

/// Up to machine zero: in machine coordinates no offset counts. A `G0 Z`
/// of the work offset after the header's G49 would take a long tool's tip
/// into the part.
fn up(out: &mut Output) {
    out.line("G53 G0 Z0");
    out.forget_position();
}

fn change(out: &mut Output, change: &ToolChange) {
    out.line(format!("T{} M6", change.tool.number));
}

impl PostProcessor for Mach3 {
    /// A pattern's work offset per copy (PT1).
    fn work_offset_change(&self, n: u8) -> Option<String> {
        Some(work_offset(n))
    }
    fn id(&self) -> &'static str {
        "mach3"
    }
    /// Manual G-code (PT4): its header holds only the modes and the work
    /// offset, written again after a block.
    fn manual_control(&self) -> Option<crate::turning::Control> {
        Some(crate::turning::Control::Fanuc)
    }
    fn label(&self) -> &'static str {
        "Mach3"
    }
    fn canned_cycles(&self) -> CycleStyle {
        CycleStyle::Modal
    }
    fn extension(&self) -> &'static str {
        "tap"
    }
    fn tool_length_offset(&self) -> bool {
        true
    }
    fn header(&self, out: &mut Output, job: &Job) -> Result<(), CamError> {
        header(out, job);
        Ok(())
    }
    /// `G53 G0 Z` (the machine's tool change Z) before every change and
    /// at the end, across first after a change.
    fn rises_in_machine_coordinates(&self) -> bool {
        true
    }
    fn retract_before_first_tool(&self, out: &mut Output, _safe_z: f64) {
        up(out);
    }
    fn footer(&self, out: &mut Output, _job: &Job) {
        out.line("M30");
    }
    fn tool_change(&self, out: &mut Output, c: &ToolChange) -> Result<(), CamError> {
        change(out, c);
        Ok(())
    }
}

impl PostProcessor for Mach4 {
    /// A pattern's work offset per copy (PT1).
    fn work_offset_change(&self, n: u8) -> Option<String> {
        Some(work_offset(n))
    }
    fn id(&self) -> &'static str {
        "mach4"
    }
    /// Manual G-code (PT4): its header holds only the modes and the work
    /// offset, written again after a block.
    fn manual_control(&self) -> Option<crate::turning::Control> {
        Some(crate::turning::Control::Fanuc)
    }
    fn label(&self) -> &'static str {
        "Mach4"
    }
    fn canned_cycles(&self) -> CycleStyle {
        CycleStyle::Modal
    }
    /// Its standard tapping, `G84` / `G74`, in a floating holder (H2b).
    /// Rigid tapping (G84.2 / G84.3) is not written: not tested on a
    /// Mach4 machine.
    fn tapping(&self, rigid: bool) -> Option<Tapping> {
        (!rigid).then_some(Tapping::Canned)
    }
    fn extension(&self) -> &'static str {
        "tap"
    }
    fn tool_length_offset(&self) -> bool {
        true
    }
    fn header(&self, out: &mut Output, job: &Job) -> Result<(), CamError> {
        header(out, job);
        Ok(())
    }
    /// `G53 G0 Z` (the machine's tool change Z) before every change and
    /// at the end, across first after a change.
    fn rises_in_machine_coordinates(&self) -> bool {
        true
    }
    fn retract_before_first_tool(&self, out: &mut Output, _safe_z: f64) {
        up(out);
    }
    fn footer(&self, out: &mut Output, _job: &Job) {
        out.line("M30");
    }
    fn tool_change(&self, out: &mut Output, c: &ToolChange) -> Result<(), CamError> {
        change(out, c);
        Ok(())
    }
}
