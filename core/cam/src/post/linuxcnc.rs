// SPDX-License-Identifier: MIT
//! LinuxCNC. The program is between `%` lines; the header sets path
//! blending to the arc tolerance's order (G64 P), the spindle goes up to
//! machine zero (G53 G0 Z0, which no offset changes), and `T M6` runs the
//! configured tool change (the manual change dialog, or a DIY changer
//! remapped to M6 in the machine's configuration), followed by the tool
//! length offset from the tool table (G43 H). The end is M2. Drilling may
//! be written as canned cycles (G81, G83, G73 with G98, G80). With the
//! controller's own changer the next tool is selected ahead of its change
//! (a T word alone after the change, mitcad#3014).

use super::grbl::work_offset;
use super::{CycleStyle, Job, Output, PostProcessor, Tapping, ToolChange};
use crate::CamError;

pub struct LinuxCnc;

impl PostProcessor for LinuxCnc {
    /// A pattern's work offset per copy (PT1).
    fn work_offset_change(&self, n: u8) -> Option<String> {
        Some(work_offset(n))
    }
    fn id(&self) -> &'static str {
        "linuxcnc"
    }
    /// Manual G-code (PT4): its header holds only the modes and the work
    /// offset, written again after a block.
    fn manual_control(&self) -> Option<crate::turning::Control> {
        Some(crate::turning::Control::LinuxCnc)
    }
    fn label(&self) -> &'static str {
        "LinuxCNC"
    }
    fn canned_cycles(&self) -> CycleStyle {
        CycleStyle::Modal
    }
    /// Rigid: `G33.1` at each hole (a spindle encoder needed); a floating
    /// holder: `G84` / `G74` with the dwell (LinuxCNC 2.10 on).
    fn tapping(&self, rigid: bool) -> Option<Tapping> {
        Some(if rigid {
            Tapping::Synchronised
        } else {
            Tapping::Canned
        })
    }
    /// `G85` and `G89` (H2c; `G86` is never written).
    fn boring_cycles(&self) -> bool {
        true
    }
    fn extension(&self) -> &'static str {
        "ngc"
    }
    fn tool_length_offset(&self) -> bool {
        true
    }
    fn start(&self, out: &mut Output) {
        out.raw("%");
    }
    fn header(&self, out: &mut Output, job: &Job) -> Result<(), CamError> {
        out.line("G17 G90 G94 G40 G80");
        let units = out.units_code();
        out.line(units);
        // Blend corners no farther than this from the path.
        out.line(format!("G64 P{}", out.len(job.settings.arc_tolerance)));
        out.line(work_offset(job.program.work_offset));
        Ok(())
    }
    /// Up to machine zero: in machine coordinates no offset counts, so it
    /// goes up whatever tool is in the spindle. A `G0 Z` of the work offset
    /// without a length offset would take a long tool's tip into the part.
    /// `G53 G0 Z` (the machine's tool change Z) before every change and
    /// at the end, across first after a change.
    fn rises_in_machine_coordinates(&self) -> bool {
        true
    }
    fn retract_before_first_tool(&self, out: &mut Output, _safe_z: f64) {
        out.line("G53 G0 Z0");
        out.forget_position();
    }
    /// No G49 in the header: each tool change's G43 replaces the offset.
    fn keeps_length_offset(&self) -> bool {
        true
    }
    fn footer(&self, out: &mut Output, _job: &Job) {
        out.line("M2");
        out.raw("%");
    }
    fn tool_change(&self, out: &mut Output, change: &ToolChange) -> Result<(), CamError> {
        out.line(format!("T{} M6", change.tool.number));
        Ok(())
    }
    /// After a change by the controller's changer and its G43, the next
    /// tool's T word alone (`T2 M6`, `G43 H2`, `T3`): the changer gets it
    /// ready while this one cuts (mitcad#3014).
    fn preloads_next_tool(&self) -> bool {
        true
    }
}
