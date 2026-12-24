// SPDX-License-Identifier: MIT
//! Haas mills on the classic control, the one before the Next Generation
//! Control ("pre-NGC"; mitcad#2901, GitHub mitcad/Mitcad#814), written
//! from the classic control's mill operator's manual (96-8000):
//!
//! - The program is between `%` lines, with a program number (`O1000`)
//!   after the first: the control takes a program sent to it only so.
//! - Every length, feed and dwell has its decimal point: without it the
//!   control reads a feed in its least increments (Setting 77 off) and a
//!   dwell in milliseconds (`G4 P2` is 2 ms, `G4 P2.` is 2 s).
//! - Feed per minute throughout: the control is in it after a reset, the
//!   canned cycles take their F per minute, and no feed mode code (G93,
//!   G94, G95) is written, at the start or after drilling. On the classic
//!   control G94 is an option that can stop the program with an alarm.
//! - A rapid moves each axis at its full rate, so a G0 that changes X and
//!   Y together does not go in a straight line (the manual's "rapid motion
//!   will not be in a straight line"). Such a move is written as a G1 at
//!   the machine's fastest feed ([`PostProcessor::straight_reposition_feed`]),
//!   which the control moves straight with all axes arriving together;
//!   between the holes of a canned cycle the cycle is ended by that G1 and
//!   started again at the next hole. A rapid of one axis stays G0.
//! - `T M6` changes the tool with the carousel; the control brings Z up to
//!   machine zero for it by itself and stops the spindle and the coolant.
//!   So nothing moves Z before the first tool's length offset (G43 H) is
//!   in force. One M code a line.
//! - Flood coolant M8 and M9; the shower coolant (M7) and the air gun
//!   (M83) are options of their own and are not written.
//! - The park moves one axis at a time in machine coordinates (G53), Z
//!   first.

use super::grbl::work_offset;
use super::{CycleStyle, Job, NumberFormat, Output, PostProcessor, Tapping, ToolChange};
use crate::CamError;
use crate::machine::Machine;
use crate::program::Coolant;
use crate::toolpath::P3;

/// The feed (mm/min) of a move across in X and Y together when no machine
/// is known: below the fastest cutting feed of every mill of the classic
/// control.
pub const DEFAULT_REPOSITION_FEED: f64 = 5000.0;

/// The program number the program is stored under (`O1000`): four digits,
/// which every classic control takes, outside the numbers the control
/// keeps for its own programs (O02020, O09xxx).
pub const PROGRAM_NUMBER: &str = "O1000";

pub struct HaasClassic;

/// A number with its decimal point (`2` as `2.`).
fn pointed(s: String) -> String {
    if s.contains('.') { s } else { s + "." }
}

impl PostProcessor for HaasClassic {
    /// A pattern's work offset per copy (PT1).
    fn work_offset_change(&self, n: u8) -> Option<String> {
        Some(work_offset(n))
    }
    fn id(&self) -> &'static str {
        "haas_pre_ngc"
    }
    /// Manual G-code (PT4): its header holds only the modes and the work
    /// offset, written again after a block.
    fn manual_control(&self) -> Option<crate::turning::Control> {
        Some(crate::turning::Control::Fanuc)
    }
    fn label(&self) -> &'static str {
        "Haas pre-NGC"
    }
    fn canned_cycles(&self) -> CycleStyle {
        CycleStyle::Modal
    }
    /// `G84` / `G74`, rigid (the machine's own setting) or in a floating
    /// holder (H2b).
    fn tapping(&self, _rigid: bool) -> Option<Tapping> {
        Some(Tapping::Canned)
    }
    /// `G85` and `G89` (H2c; `G86` is never written).
    fn boring_cycles(&self) -> bool {
        true
    }
    fn tool_length_offset(&self) -> bool {
        true
    }
    fn straight_reposition_feed(&self, machine: Option<&Machine>) -> Option<f64> {
        let fastest = machine
            .map(|m| m.max_feed.min(m.rapid_feed))
            .filter(|f| f.is_finite() && *f > 0.0);
        Some(fastest.unwrap_or(DEFAULT_REPOSITION_FEED))
    }
    fn start(&self, out: &mut Output) {
        out.raw("%");
        out.raw(PROGRAM_NUMBER);
    }
    fn header(&self, out: &mut Output, job: &Job) -> Result<(), CamError> {
        // The manual's safe start: rapid, the XY plane, no cutter
        // compensation, no length offset, no canned cycle, absolute.
        out.line("G0 G17 G40 G49 G80 G90");
        let units = out.units_code();
        out.line(units);
        out.line(work_offset(job.program.work_offset));
        Ok(())
    }
    fn retract_before_first_tool(&self, _out: &mut Output, _safe_z: f64) {
        // M6 brings Z up to machine zero itself; a G0 Z here would be
        // without a length offset.
    }
    fn footer(&self, out: &mut Output, _job: &Job) {
        out.line("M30");
        out.raw("%");
    }
    fn tool_change(&self, out: &mut Output, change: &ToolChange) -> Result<(), CamError> {
        out.line(format!("T{} M6", change.tool.number));
        Ok(())
    }
    fn coolant(&self, out: &mut Output, coolant: Coolant) -> Result<(), CamError> {
        let code = match coolant {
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
        };
        out.line(code);
        Ok(())
    }
    fn dwell(&self, out: &mut Output, seconds: f64) {
        out.line(format!("G4 P{}", pointed(out.seconds(seconds))));
    }
    /// With a point, as its G4: seconds (without one the control reads
    /// milliseconds).
    fn cycle_dwell(&self, out: &Output, seconds: f64) -> String {
        pointed(out.seconds(seconds))
    }
    fn park(&self, out: &mut Output, at: P3) {
        out.line(format!("G53 G0 Z{}", out.len(at[2])));
        out.line(format!("G53 G0 X{}", out.len(at[0])));
        out.line(format!("G53 G0 Y{}", out.len(at[1])));
        out.forget_position();
    }
    fn number_format(&self) -> NumberFormat {
        NumberFormat {
            point: true,
            ..NumberFormat::default()
        }
    }
}
