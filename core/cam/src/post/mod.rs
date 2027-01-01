// SPDX-License-Identifier: MIT
//! Post-processors: a program's toolpaths as the G-code of one controller
//! (docs/cam.md, "Post-processors").
//!
//! [`post`] walks the program the same way for every controller: the
//! notice that CAM is highly experimental ([`EXPERIMENTAL_NOTICE`]), the
//! header, then per operation the tool change, the spindle, the coolant
//! and the moves, then the end. A dialect ([`PostProcessor`]) writes only
//! what differs between controllers: the header and the footer, the tool
//! change, the spindle and coolant commands, pauses and comments. The
//! moves (G0, G1, G2, G3 with I and J from the start point, in the XY
//! plane) are the same in all of them and are written by [`Output`], which
//! also leaves out words that have not changed (modal values); a rapid
//! across in X and Y together is a G1 where the controller's rapids do not
//! go straight ([`PostProcessor::straight_reposition_feed`]).

mod carvera;
mod estlcam;
mod grbl;
mod haas;
mod linuxcnc;
mod mach;
mod reprap;
// The MASSO G3 controller (mitcad#5414).
mod masso;
// RichAuto's DSP hand controllers (mitcad#6457).
mod richauto;
// The TwoTrees TTC6050 with its own firmware, and what controllers like it
// do not take (mitcad#8002).
mod limits;
mod twotrees;
// Centroid's CNC12 control (GitHub #1976, #2027).
mod centroid;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod haas_tests;

#[cfg(test)]
mod arc_radius_tests;
#[cfg(test)]
mod bore_tests;
#[cfg(test)]
mod centroid_tests;
#[cfg(test)]
mod drill_cycle_tests;
#[cfg(test)]
mod manual_tests;
#[cfg(test)]
mod masso_tests;
#[cfg(test)]
mod preload_tests;
#[cfg(test)]
mod richauto_tests;
#[cfg(test)]
mod tap_tests;
#[cfg(test)]
mod twotrees_tests;

use std::collections::VecDeque;
use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::CamError;
use crate::gcode::ToolWord;
use crate::machine::{Machine, MacroChanger, RackSlot, ToolChanger};
use crate::program::{Coolant, Program, ProgramOp, SpindleDirection};
use crate::tool::Tool;
use crate::toolpath::{CycleKind, DrillCycle, Move, P3, arc_sweep, move_points};

pub use carvera::{Carvera, CarveraAir};
pub use centroid::Centroid;
pub use estlcam::Estlcam;
pub use grbl::{Grbl, GrblHal};
pub use haas::HaasClassic;
pub use limits::work_zero_return;
pub use linuxcnc::LinuxCnc;
pub use mach::{Mach3, Mach4};
pub use masso::Masso;
pub use reprap::{MillenniumOs, RepRapFirmware};
pub use richauto::RichAutoDsp;
pub use twotrees::TwoTreesTtc6050;

/// The units of the program's numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Units {
    /// Millimetres (G21).
    #[default]
    Millimetres,
    /// Inches (G20).
    Inches,
}

fn yes() -> bool {
    true
}

fn default_tolerance() -> f64 {
    0.01
}

/// The user's choices for one post run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PostSettings {
    #[serde(default)]
    pub units: Units,
    /// Arcs as G2 and G3; off (or a dialect without arcs): short lines.
    #[serde(default = "yes")]
    pub arcs: bool,
    /// How far lines that stand for an arc may stray from it (mm).
    #[serde(default = "default_tolerance")]
    pub arc_tolerance: f64,
    /// N words on every line but `%`.
    #[serde(default)]
    pub line_numbers: bool,
    #[serde(default = "yes")]
    pub comments: bool,
    /// The tool length offset after each tool change; `None`: the
    /// dialect's default.
    #[serde(default)]
    pub tool_length_offset: Option<bool>,
    /// Drilling as canned cycles (G81, G83, G73) where the controller has
    /// them; the moves written out where it does not.
    #[serde(default)]
    pub canned_cycles: bool,
    /// Probe the work zero at the start (MillenniumOS's G6600); refused
    /// by the dialects that have no such command.
    #[serde(default)]
    pub probe_work_zero: bool,
    /// The next tool selected ahead of its change (mitcad#3014): a T word
    /// on a line of its own after a change by the controller's changer
    /// (and its tool length offset), so that the changer gets it ready
    /// while this one cuts. `None`: the dialect's default (on for
    /// LinuxCNC); on is refused by the dialects that have no such command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preload_next_tool: Option<bool>,
}

impl Default for PostSettings {
    fn default() -> Self {
        PostSettings {
            units: Units::Millimetres,
            arcs: true,
            arc_tolerance: default_tolerance(),
            line_numbers: false,
            comments: true,
            tool_length_offset: None,
            canned_cycles: false,
            probe_work_zero: false,
            preload_next_tool: None,
        }
    }
}

/// How many decimals a program's numbers get (mitcad#2838): lengths and
/// feeds per minute, in millimetres and in inches, and whether a number
/// always carries its decimal point (`10.`). Every built-in dialect writes
/// the default; a post of the user's own ([`crate::my_post`]) may choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NumberFormat {
    pub length_mm: usize,
    pub length_inch: usize,
    pub feed_mm: usize,
    pub feed_inch: usize,
    /// A decimal point in every length and feed, even a whole one.
    pub point: bool,
}

impl Default for NumberFormat {
    fn default() -> Self {
        NumberFormat {
            length_mm: 3,
            length_inch: 4,
            feed_mm: 1,
            feed_inch: 2,
            point: false,
        }
    }
}

/// How a dialect writes comments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentStyle {
    /// `(text)`; parentheses in the text become brackets.
    Parentheses,
    /// `; text`
    Semicolon,
}

/// How a controller takes canned drilling cycles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CycleStyle {
    /// It has none: the moves are written out.
    None,
    /// Modal: `G98` and the cycle with the first hole, the other holes by
    /// their X and Y, then `G80`; between holes the tool goes back to the
    /// height it started from (the clearance height), or with `G99` only to
    /// the retract height where the toolpath goes on along it (B1; `G98`
    /// again where it goes up, and after the last hole). Where the rapids do
    /// not go straight, a hole across in X and Y together is reached by a
    /// G1 that ends the cycle, and the cycle is given again there.
    Modal,
    /// One whole cycle line per hole, each followed by a rapid up to the
    /// clearance height (the cycle itself ends at the retract height);
    /// the cycle goes down to the retract height where the tool is before
    /// it goes across, so the move across to each hole after the first is
    /// written out at the clearance height before its cycle.
    PerHole,
}

/// How a controller taps (H2b, [`PostProcessor::tapping`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tapping {
    /// The modal tapping cycles, `G84` (right hand) and `G74` (left hand),
    /// with the feed the spindle speed times the pitch.
    Canned,
    /// LinuxCNC's rigid tapping: at each hole a spindle-synchronised
    /// `G33.1 Z K` from the retract height, which comes back by itself.
    Synchronised,
}

/// Whose lines a drilling or tapping cycle is written by
/// ([`PostProcessor::cycle_text`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CycleText<'a> {
    /// MitCad's own words, as every built-in dialect writes them.
    Shared,
    /// The post has no lines for the cycle: the moves are written out (a
    /// tapping is refused, as it is never written as plain moves).
    Missing,
    /// The lines of a post of the user's own: the cycle at a hole, and, if
    /// there is a second one, what a modal cycle writes at each later hole
    /// (else its X and Y).
    Lines(&'a [String]),
}

/// A drilling or tapping cycle at one of its holes, for a line of a post
/// of the user's own ([`PostProcessor::cycle_line`]).
pub struct CycleAt<'a> {
    pub cycle: &'a DrillCycle,
    pub hole: [f64; 2],
    /// The operation's spindle speed.
    pub rpm: f64,
}

/// What the dialect knows of the program being written.
pub struct Job<'a> {
    pub program: &'a Program,
    pub machine: Option<&'a Machine>,
    pub settings: &'a PostSettings,
}

/// A tool change for the dialect to write.
pub struct ToolChange<'a> {
    pub tool: &'a Tool,
    /// The tool in the spindle before, if the program put one there.
    pub previous: Option<&'a Tool>,
    /// The first tool of the program.
    pub first: bool,
    /// The operator changes the tool (no changer, or a tool the changer
    /// has no slot for).
    pub manual: bool,
}

/// A controller's G-code dialect.
pub trait PostProcessor {
    /// The id the machine and the API name it by.
    fn id(&self) -> &'static str;
    /// The name people see.
    fn label(&self) -> &'static str;
    /// The file name extension, without the dot.
    fn extension(&self) -> &'static str {
        "nc"
    }
    fn comment_style(&self) -> CommentStyle {
        CommentStyle::Parentheses
    }
    /// Characters the controller acts on wherever they are in the stream
    /// (grbl's realtime commands), kept out of comments and names.
    fn stream_commands(&self) -> &'static str {
        ""
    }
    /// Whether the controller has G2 and G3.
    fn supports_arcs(&self) -> bool {
        true
    }
    /// Whether an arc may end where it starts (a whole turn); without, a
    /// whole turn is written as two half turns.
    fn full_circles(&self) -> bool {
        true
    }
    /// Whether a tool length offset follows a tool change unless the
    /// settings say otherwise.
    fn tool_length_offset(&self) -> bool {
        false
    }
    /// The canned drilling cycles the controller has.
    fn canned_cycles(&self) -> CycleStyle {
        CycleStyle::None
    }
    /// How the controller taps, rigid or in a floating holder (H2b); none:
    /// a program that taps is refused in words (a tap is never written as
    /// plain moves).
    fn tapping(&self, _rigid: bool) -> Option<Tapping> {
        None
    }
    /// Whether a rigid tap's `G84` or `G74` names the thread's pitch in `Q`,
    /// on every hole's line (Centroid CNC12, where `Q` is not modal then).
    fn rigid_tap_pitch(&self) -> bool {
        false
    }
    /// Whether the controller has the boring cycles `G85` and `G89`
    /// (H2c); without, a reaming or boring is written as its moves. `G86`
    /// is never written.
    fn boring_cycles(&self) -> bool {
        false
    }
    /// Whose lines a cycle is written by, a tapping's by its hand and, where
    /// the operation taps rigid, `rigid`.
    fn cycle_text(&self, _kind: CycleKind, _rigid: bool) -> CycleText<'_> {
        CycleText::Shared
    }
    /// A line of [`CycleText::Lines`] with its values filled in.
    fn cycle_line(&self, line: &str, _out: &Output, _at: &CycleAt) -> String {
        line.to_owned()
    }
    /// How [`Tapping::Canned`] is written over the holes; never
    /// [`CycleStyle::None`].
    fn tapping_style(&self) -> CycleStyle {
        CycleStyle::Modal
    }
    /// The post's own lines before an operation's first move, after its tool
    /// change, spindle and coolant. They leave the tool where it is.
    fn operation_start(&self, _out: &mut Output, _op: &ProgramOp) -> Result<(), CamError> {
        Ok(())
    }
    /// The post's own lines after an operation's last move, before the next
    /// tool change. They leave the tool where it is.
    fn operation_end(&self, _out: &mut Output, _op: &ProgramOp) -> Result<(), CamError> {
        Ok(())
    }

    /// Whether the header probes the work zero when the settings ask.
    fn probes_work_zero(&self) -> bool {
        false
    }
    /// Lines before everything else (a tape mark).
    fn start(&self, _out: &mut Output) {}
    /// The modes and the work offset, after the program's comments.
    fn header(&self, out: &mut Output, job: &Job) -> Result<(), CamError>;
    /// Manual G-code (PT4): the control whose rules its lines keep
    /// ([`crate::turning::post::manual_refusal`]); none: this post writes
    /// none, and a program with some is refused in words.
    fn manual_control(&self) -> Option<crate::turning::Control> {
        None
    }
    /// The line that makes work offset `n` (1 to 6: G54 to G59) the one
    /// in use, between operations (PT1, a pattern's work offset per copy);
    /// none: this post changes no work offset within a program, and a
    /// program that needs it is refused in words.
    fn work_offset_change(&self, _n: u8) -> Option<String> {
        None
    }
    /// The modes and the work offset again after a manual block (nothing
    /// it did is assumed): the header's, which with every post that
    /// writes manual G-code holds only those.
    fn modes(&self, out: &mut Output, job: &Job) -> Result<(), CamError> {
        self.header(out, job)
    }
    /// The end of the program, after the spindle is stopped and the tool
    /// is up.
    fn footer(&self, out: &mut Output, job: &Job);
    /// The controller's own tool change.
    fn tool_change(&self, out: &mut Output, change: &ToolChange) -> Result<(), CamError>;
    /// The tool length offset of `tool`, when asked for.
    fn length_offset(&self, out: &mut Output, tool: &Tool) -> Result<(), CamError> {
        out.line(format!("G43 H{}", tool.number));
        Ok(())
    }
    /// Stops for the operator with a message, to go on when told to.
    fn pause(&self, out: &mut Output, message: &str) {
        out.comment(message);
        out.line("M0");
    }
    fn spindle_on(
        &self,
        out: &mut Output,
        rpm: f64,
        direction: SpindleDirection,
    ) -> Result<(), CamError> {
        let m = match direction {
            SpindleDirection::Cw => "M3",
            SpindleDirection::Ccw => "M4",
        };
        out.line(format!("S{} {m}", out.rpm(rpm)));
        Ok(())
    }
    /// Whether the spindle command waits for the speed itself (no dwell).
    fn spindle_waits(&self) -> bool {
        false
    }
    fn spindle_off(&self, out: &mut Output) {
        out.line("M5");
    }
    fn coolant(&self, out: &mut Output, coolant: Coolant) -> Result<(), CamError> {
        let code = match coolant {
            Coolant::Off => "M9",
            Coolant::Flood => "M8",
            Coolant::Mist => "M7",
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
    /// A pause of `seconds`.
    /// A drilling cycle's dwell word's number (G82 `P`, H2a): seconds, as
    /// the dwell writes them.
    fn cycle_dwell(&self, out: &Output, seconds: f64) -> String {
        out.seconds(seconds)
    }
    fn dwell(&self, out: &mut Output, seconds: f64) {
        out.line(format!("G4 P{}", out.seconds(seconds)));
    }
    /// Moves to a place in machine coordinates, Z first.
    fn park(&self, out: &mut Output, at: P3) {
        out.line(format!("G53 G0 Z{}", out.len(at[2])));
        out.line(format!("G53 G0 X{} Y{}", out.len(at[0]), out.len(at[1])));
        out.forget_position();
    }
    // Posts of the user's own (mitcad#2838, `crate::my_post`).
    /// The decimals of lengths and feeds.
    fn number_format(&self) -> NumberFormat {
        NumberFormat::default()
    }
    /// The first line number and the step between two (with line numbers
    /// on).
    fn line_numbering(&self) -> (u32, u32) {
        (10, 10)
    }
    // Controllers whose rapids do not go straight (mitcad#2901).
    /// The feed (mm/min) of a move across in X and Y together, for a
    /// controller whose rapid moves each axis at its own full rate, so that
    /// a G0 changing X and Y does not go in a straight line: such a move is
    /// written as a G1 at this feed, which goes straight (and so does the
    /// move between two holes of a canned cycle). `None`: G0, which goes
    /// straight on this controller.
    fn straight_reposition_feed(&self, _machine: Option<&Machine>) -> Option<f64> {
        None
    }
    /// The move up before the program's first tool change, while no tool's
    /// length offset is in force: up to the safe height, unless the
    /// controller's tool change brings the spindle up by itself.
    fn retract_before_first_tool(&self, out: &mut Output, safe_z: f64) {
        out.rapid_z(safe_z);
    }
    /// Whether the spindle goes straight up in machine coordinates (`G53
    /// G0 Z`, to the machine's tool change Z) before every tool change and
    /// at the end: then after a change the tool moves across first, at
    /// that height, and only then down to the operation's clearance (the
    /// usual order). Otherwise up to the safe height before a change and down to it after.
    fn rises_in_machine_coordinates(&self) -> bool {
        false
    }
    /// That move up, to machine Z `z` (the machine's tool change Z, 0
    /// when it gives none).
    fn rise(&self, out: &mut Output, z: f64) {
        let z = out.len(z);
        out.line(format!("G53 G0 Z{z}"));
        out.forget_position();
    }
    /// Whether the header leaves the length offset as it finds it: then a
    /// program written without offsets cancels it (G49) before its first
    /// tool change, so that none is left over from the program before.
    fn keeps_length_offset(&self) -> bool {
        false
    }
    // The next tool selected ahead of its change (mitcad#3014).
    /// Whether the controller selects the next tool ahead of its change
    /// ([`PostProcessor::preload`]) after a change by its own changer:
    /// written unless the settings say otherwise
    /// ([`PostSettings::preload_next_tool`]). A dialect without it has no
    /// such command, and a setup that asks for it is refused.
    fn preloads_next_tool(&self) -> bool {
        false
    }
    /// The next tool selected ahead of its change, on a line of its own.
    fn preload(&self, out: &mut Output, tool: &Tool) -> Result<(), CamError> {
        out.line(format!("T{}", tool.number));
        Ok(())
    }
    // The first tool's clearance (mitcad#4319).
    /// The height (mm, in the work offset) the tool length offset block
    /// takes the tool to, when the block moves Z (`G43 H1 Z50.8`): after
    /// the first tool's length offset the program then goes across to the
    /// first operation's entry at that height and down there, with no
    /// move to the safe height between. Later tool changes go up to the
    /// safe height as before. `None`: the block does not move Z.
    fn length_offset_height(&self) -> Option<f64> {
        None
    }
    // What a controller does not take (mitcad#6457).
    /// Whether the controller takes programs in inches; without, a program
    /// in inches is refused in words.
    fn takes_inches(&self) -> bool {
        true
    }
    /// Whether the program can stop for the operator to change the tool;
    /// without, a program that needs a tool put in by hand after its start
    /// (or one a rack has no slot for) is refused in words.
    fn stops_for_operator(&self) -> bool {
        true
    }
    /// Whether an arc may move Z too (a helix); without, such an arc is
    /// written as short lines within the arc tolerance, as every arc is
    /// for a controller without arcs.
    fn helical_arcs(&self) -> bool {
        true
    }
    // The program read back (mitcad#6883).
    /// What T does on a line without M6 (a changer's own lines may have
    /// one): whether it changes the tool, and so may move the machine, for
    /// the checks that read the program back ([`Posted::tool_word`]).
    fn tool_word(&self) -> ToolWord {
        ToolWord::Names
    }
    // One tool per program, back to the work zero (mitcad#8002).
    /// Whether the machine may have a tool changer; without, a machine with
    /// one is refused in words.
    fn takes_tool_changers(&self) -> bool {
        true
    }
    /// Whether the controller takes a dwell; without, none is written for
    /// the spindle's spin-up, and a program with an operation that waits is
    /// refused in words.
    fn takes_dwells(&self) -> bool {
        true
    }
    /// The shortest and the longest dwell the controller takes, in seconds;
    /// a program that waits shorter or longer is refused in words. None: not
    /// checked.
    fn dwell_limits(&self) -> Option<[f64; 2]> {
        None
    }
    /// Whether the program ends above the work zero: after the spindle and
    /// the coolant are off and the tool is at the safe height, across to X0
    /// Y0. A machine with a park position and manual G-code after the last
    /// operation are refused in words.
    fn ends_at_work_zero(&self) -> bool {
        false
    }
}

/// Every dialect, in the order people choose from.
pub fn dialects() -> Vec<Box<dyn PostProcessor>> {
    vec![
        Box::new(Grbl),
        Box::new(GrblHal),
        Box::new(RepRapFirmware),
        Box::new(MillenniumOs),
        Box::new(Mach3),
        Box::new(Mach4),
        Box::new(LinuxCnc),
        // Makera's desktop machines (mitcad#2349).
        Box::new(Carvera),
        Box::new(CarveraAir),
        // Estlcam's CNC controller (mitcad#2625).
        Box::new(Estlcam),
        // Haas mills on the classic control (mitcad#2901).
        Box::new(HaasClassic),
        // The MASSO G3 controller (mitcad#5414).
        Box::new(Masso),
        // RichAuto's DSP hand controllers (mitcad#6457).
        Box::new(RichAutoDsp),
        // The TwoTrees TTC6050 with its own firmware (mitcad#8002).
        Box::new(TwoTreesTtc6050),
        // Centroid's CNC12 control (GitHub #1976, #2027).
        Box::new(Centroid),
    ]
}

/// The words before a program's code on its line (SS1d).
pub const PROGRAM_CODE: &str = "MitCad program code";

/// The notice every program starts with, after a tape mark (the owner's
/// order of 13.11.2026, mitcad#1013): CAM is highly experimental, so the
/// code is checked before it cuts. Written even when comments are off.
/// Plain ASCII without anything a controller acts on in a comment: no
/// `?`, `~` or `!` (grbl's realtime commands), no parentheses, and no line
/// starts with a word LinuxCNC reads as a command (`MSG,`, `DEBUG,`,
/// `PRINT,`, `LOG…`, `PROBE…`).
pub const EXPERIMENTAL_NOTICE: &[&str] = &[
    "WARNING: MitCad CAM is highly experimental.",
    "Treat this machine code with caution. Check every toolpath",
    "in a simulator, then run it first without stock, at a low",
    "feed, with a hand on the emergency stop, before cutting.",
];

/// The most lines [`checks_notice`] gives the checks, the heading and the
/// count of those left out included.
pub const MAX_CHECK_LINES: usize = 24;

/// The width the lines of [`checks_notice`] are wrapped to.
const CHECK_LINE_WIDTH: usize = 60;

/// The lines a program written in spite of failed safety checks starts
/// with, after the [`EXPERIMENTAL_NOTICE`] (the post gate): a heading,
/// then each check, wrapped, at most [`MAX_CHECK_LINES`] in all. Written
/// even when comments are off. As the notice: nothing a controller acts on
/// in a comment and no line starting with a command word, so each check
/// starts with a dash and loses `;` and `%`. None without checks.
pub fn checks_notice(checks: &[String]) -> Vec<String> {
    if checks.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![
        "WARNING: written although these safety checks failed.".to_owned(),
        "Find each in Simulate before running this program.".to_owned(),
    ];
    let room = MAX_CHECK_LINES - lines.len() - 1;
    let mut wrapped: Vec<Vec<String>> = Vec::new();
    for check in checks {
        let text: String = check
            .chars()
            .map(|c| match c {
                ';' | '%' | '?' | '~' | '!' => ' ',
                '(' => '[',
                ')' => ']',
                c if c.is_ascii() && !c.is_ascii_control() => c,
                _ => ' ',
            })
            .collect();
        let mut rows = Vec::new();
        let mut row = String::from("-");
        for word in text.split_whitespace() {
            if row.len() + 1 + word.len() > CHECK_LINE_WIDTH && row.len() > 2 {
                rows.push(std::mem::replace(&mut row, String::from(" ")));
            }
            row.push(' ');
            row.push_str(word);
        }
        rows.push(row);
        wrapped.push(rows);
    }
    let mut used = 0;
    let mut shown = 0;
    for rows in &wrapped {
        let last = shown + 1 == wrapped.len();
        let left = if last { room + 1 } else { room };
        if used + rows.len() > left {
            break;
        }
        used += rows.len();
        shown += 1;
    }
    for rows in &wrapped[..shown] {
        lines.extend(rows.iter().cloned());
    }
    if shown < wrapped.len() {
        lines.push(format!("- and {} more.", wrapped.len() - shown));
    }
    lines
}

/// The dialect with the id.
pub fn dialect(id: &str) -> Option<Box<dyn PostProcessor>> {
    dialects().into_iter().find(|d| d.id() == id)
}

/// The most an arc's two radii may differ as the controller reads it, its
/// centre from the written start and I and J (mm): well below LinuxCNC's
/// and Grbl's 0.005 mm, and over one digit of an inch program (a half turn
/// across an odd number of digits differs by one whatever I and J are)
/// (AF6 post check); past it the arc is written as lines.
const ARC_RADII_GAP: f64 = 0.003;

/// The same as a share of the radius: the controllers take 0.1 % of it
/// where that is more than 0.005 mm; half of that.
const ARC_RADII_SHARE: f64 = 0.0005;

/// The lines of a program being written, with the modal state: every
/// move line names its motion (G0 to G3), which every controller reads the
/// same, and leaves out the axes and the feed that have not changed.
pub struct Output {
    lines: Vec<String>,
    inches: bool,
    numbers: bool,
    comments: bool,
    style: CommentStyle,
    stream_commands: &'static str,
    /// Whether a whole turn may be one arc ([`PostProcessor::full_circles`]).
    full_circles: bool,
    /// Whether an arc may move Z too ([`PostProcessor::helical_arcs`]).
    helical_arcs: bool,
    next_number: u32,
    /// The step between two line numbers ([`PostProcessor::line_numbering`]).
    number_step: u32,
    /// The decimals of lengths and feeds ([`PostProcessor::number_format`]).
    format: NumberFormat,
    words: [Option<String>; 3],
    feed: Option<String>,
    at: [Option<f64>; 3],
    /// The lines each call of [`Output::motion`] wrote: (first, end) as
    /// indices into `lines`.
    spans: Vec<(usize, usize)>,
    /// Lines that stand for the next moves (a canned cycle), one list per
    /// move, and where the tool is after them with the feed.
    replace: VecDeque<Vec<String>>,
    after_replace: Option<(P3, Option<f64>)>,
    /// Per operation, the lines of the tool change before it
    /// ([`Posted::changes`]).
    changes: Vec<Option<ChangeLines>>,
    /// The lines of the manual blocks ([`Posted::manual`]).
    manual: Vec<MoveLines>,
    /// The feed of a move across in X and Y together, written as a G1
    /// ([`PostProcessor::straight_reposition_feed`]); `None`: as G0.
    reposition_feed: Option<f64>,
}

impl Output {
    pub fn new(settings: &PostSettings, style: CommentStyle) -> Self {
        Output {
            lines: Vec::new(),
            inches: settings.units == Units::Inches,
            numbers: settings.line_numbers,
            comments: settings.comments,
            style,
            stream_commands: "",
            full_circles: true,
            helical_arcs: true,
            next_number: 10,
            number_step: 10,
            format: NumberFormat::default(),
            words: [None, None, None],
            feed: None,
            at: [None; 3],
            spans: Vec::new(),
            replace: VecDeque::new(),
            after_replace: None,
            changes: Vec::new(),
            manual: Vec::new(),
            reposition_feed: None,
        }
    }

    /// The feed of a move across in X and Y together, written as a G1;
    /// `None`: as G0 (see [`PostProcessor::straight_reposition_feed`]).
    pub fn set_reposition_feed(&mut self, feed: Option<f64>) {
        self.reposition_feed = feed;
    }

    /// The feed a move across in X and Y together is written with as a
    /// G1, if it is.
    pub fn reposition_feed(&self) -> Option<f64> {
        self.reposition_feed
    }

    /// A line of code (numbered when asked).
    pub fn line(&mut self, text: impl Into<String>) {
        let text = text.into();
        if self.numbers {
            self.lines.push(format!("N{} {text}", self.next_number));
            self.next_number += self.number_step;
        } else {
            self.lines.push(text);
        }
    }

    /// A line as it is (`%`).
    pub fn raw(&mut self, text: impl Into<String>) {
        self.lines.push(text.into());
    }

    /// Keeps the characters the controller acts on anywhere in the stream
    /// (see [`PostProcessor::stream_commands`]) out of comments and names.
    pub fn set_stream_commands(&mut self, chars: &'static str) {
        self.stream_commands = chars;
    }

    /// Whether a whole turn may be one arc; without, it is written as two
    /// half turns (see [`PostProcessor::full_circles`]).
    pub fn set_full_circles(&mut self, allowed: bool) {
        self.full_circles = allowed;
    }

    /// Whether an arc may move Z too; without, it is written as short lines
    /// (see [`PostProcessor::helical_arcs`]).
    pub fn set_helical_arcs(&mut self, allowed: bool) {
        self.helical_arcs = allowed;
    }

    /// Text the controller reads as it is, for a comment or a name in a
    /// line: parentheses in a parenthesis comment become brackets, what is
    /// not printable ASCII becomes `?`, and the characters the controller
    /// acts on in the stream (and `?` among them) become `_`.
    pub fn clean(&self, text: &str) -> String {
        let other = if self.stream_commands.contains('?') {
            '_'
        } else {
            '?'
        };
        text.chars()
            .map(|c| match c {
                '(' if self.style == CommentStyle::Parentheses => '[',
                ')' if self.style == CommentStyle::Parentheses => ']',
                c if self.stream_commands.contains(c) => '_',
                c if c.is_ascii() && !c.is_ascii_control() => c,
                _ => other,
            })
            .collect()
    }

    /// A comment line in the dialect's style, unless comments are off.
    pub fn comment(&mut self, text: &str) {
        if self.comments {
            self.notice(text);
        }
    }

    /// A comment line in the dialect's style even when comments are off
    /// (the [`EXPERIMENTAL_NOTICE`]).
    pub fn notice(&mut self, text: &str) {
        let clean = self.clean(text);
        let line = match self.style {
            CommentStyle::Parentheses => format!("({clean})"),
            CommentStyle::Semicolon => format!("; {clean}"),
        };
        self.lines.push(line);
    }

    /// The first line number and the step between two (see
    /// [`PostProcessor::line_numbering`]).
    pub fn set_line_numbering(&mut self, first: u32, step: u32) {
        self.next_number = first;
        self.number_step = step;
    }

    /// The decimals of lengths and feeds (see
    /// [`PostProcessor::number_format`]).
    pub fn set_number_format(&mut self, format: NumberFormat) {
        self.format = format;
    }

    /// Whether comments are written ([`Output::comment`]).
    pub fn comments_on(&self) -> bool {
        self.comments
    }

    /// The comment style of the lines.
    pub fn comment_style(&self) -> CommentStyle {
        self.style
    }

    /// A number with its decimal point when the format asks for one.
    fn pointed(&self, s: String) -> String {
        if self.format.point && !s.contains('.') {
            s + "."
        } else {
            s
        }
    }

    /// A length (mm) in the program's units.
    pub fn len(&self, mm: f64) -> String {
        let s = if self.inches {
            number(mm / 25.4, self.format.length_inch)
        } else {
            number(mm, self.format.length_mm)
        };
        self.pointed(s)
    }

    /// A thread's pitch (mm) in the program's units, finer than a length:
    /// the error of its last digit adds up with every turn.
    pub fn pitch(&self, mm: f64) -> String {
        let v = if self.inches { mm / 25.4 } else { mm };
        self.pointed(number(v, 6))
    }

    /// A feed (mm/min) in the program's units.
    pub fn feed(&self, mm_per_min: f64) -> String {
        let s = if self.inches {
            number(mm_per_min / 25.4, self.format.feed_inch)
        } else {
            number(mm_per_min, self.format.feed_mm)
        };
        self.pointed(s)
    }

    pub fn rpm(&self, rpm: f64) -> String {
        number(rpm.round(), 0)
    }

    pub fn seconds(&self, s: f64) -> String {
        number(s, 3)
    }

    /// A dwell in whole milliseconds, for a controller whose dwell takes
    /// them (MASSO, mitcad#5414).
    pub fn milliseconds(&self, s: f64) -> String {
        number((s * 1000.0).round(), 0)
    }

    /// G21 or G20.
    pub fn units_code(&self) -> &'static str {
        if self.inches { "G20" } else { "G21" }
    }

    /// After moves the program did not make through [`Output`] (a tool
    /// change, machine coordinate moves): the position and the feed are
    /// not known any more.
    pub fn forget_position(&mut self) {
        self.words = [None, None, None];
        self.at = [None; 3];
        self.feed = None;
    }

    /// After lines of the user's own that leave the tool where it is: the
    /// next moves write every axis and the feed again.
    pub fn forget_words(&mut self) {
        self.words = [None, None, None];
        self.feed = None;
    }

    /// After a block of the dialect's own that took Z to `z` (mm), such as
    /// a length offset with a Z word (mitcad#4319): Z is known there, X and
    /// Y stay as they were.
    pub fn assume_z(&mut self, z: f64) {
        self.words[2] = Some(self.len(z));
        self.at[2] = Some(z);
    }

    /// After a rise in machine coordinates, above anything in the work:
    /// the next rapid goes across first and then down ([`Output::rapid`]),
    /// its Z written as the place is not known.
    pub fn assume_high(&mut self) {
        self.forget_position();
        self.at[2] = Some(f64::INFINITY);
    }

    fn axis_words(&mut self, to: P3, mask: [bool; 3], all: bool) -> String {
        let mut s = String::new();
        for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
            if !mask[k] {
                continue;
            }
            let w = self.len(to[k]);
            if all || self.words[k].as_deref() != Some(w.as_str()) {
                s.push(' ');
                s.push_str(name);
                s.push_str(&w);
            }
            self.words[k] = Some(w);
            self.at[k] = Some(to[k]);
        }
        s
    }

    fn feed_word(&mut self, feed: f64) -> String {
        let f = self.feed(feed);
        if self.feed.as_deref() == Some(f.as_str()) {
            String::new()
        } else {
            self.feed = Some(f.clone());
            format!(" F{f}")
        }
    }

    /// A move line, unless no axis word changed (the move is shorter than
    /// the numbers' last digit).
    fn emit(&mut self, g: &str, words: String, feed: String) {
        if !words.is_empty() {
            self.line(format!("{g}{words}{feed}"));
        }
    }

    /// A rapid of Z alone.
    pub fn rapid_z(&mut self, z: f64) {
        let w = self.axis_words([0.0, 0.0, z], [false, false, true], false);
        self.emit("G0", w, String::new());
    }

    /// A rapid: up first when it rises, across first when it sinks, so
    /// that it never moves down and across at once. Across in X and Y
    /// together it is a G1 at the reposition feed where the controller's
    /// rapids do not go straight ([`Output::set_reposition_feed`]).
    pub fn rapid(&mut self, to: P3) {
        let rises = self.at[2].is_none_or(|z| to[2] > z + 1e-9);
        let order: [[bool; 3]; 2] = if rises {
            [[false, false, true], [true, true, false]]
        } else {
            [[true, true, false], [false, false, true]]
        };
        for mask in order {
            if mask[0]
                && let Some(feed) = self.reposition_feed
                && self.changes(to, 0)
                && self.changes(to, 1)
            {
                let w = self.axis_words(to, mask, false);
                let f = self.feed_word(feed);
                self.emit("G1", w, f);
                continue;
            }
            let w = self.axis_words(to, mask, false);
            self.emit("G0", w, String::new());
        }
    }

    /// Whether axis `k`'s word changes (or is not known yet) at `to`.
    fn changes(&self, to: P3, k: usize) -> bool {
        self.words[k].as_deref() != Some(self.len(to[k]).as_str())
    }

    pub fn linear(&mut self, to: P3, feed: f64) {
        let w = self.axis_words(to, [true, true, true], false);
        if w.is_empty() {
            return;
        }
        let f = self.feed_word(feed);
        self.emit("G1", w, f);
    }

    fn arc(
        &mut self,
        to: P3,
        center: [f64; 2],
        ccw: bool,
        feed: f64,
        tolerance: f64,
    ) -> Result<(), CamError> {
        let (Some(x), Some(y)) = (self.at[0], self.at[1]) else {
            return Err(CamError::new(
                "An arc starts where the tool's position is not known.",
            ));
        };
        // An arc whose end is its start to the program's digits is a whole
        // turn to the controller. Unless the arc is one (more than half a
        // turn, at most a digit short of a whole one), the line between
        // its ends stands for it, or nothing when Z stays too.
        let lands_on_start =
            (0..2).all(|k| self.words[k].as_deref() == Some(self.len(to[k]).as_str()));
        let sweep = arc_sweep([x, y], [to[0], to[1]], center, ccw);
        if lands_on_start && sweep.abs() < PI {
            self.linear(to, feed);
            return Ok(());
        }
        if lands_on_start && !self.full_circles {
            // A whole turn the controller does not take as one arc: the
            // first half to the point halfway round (halfway down a helix),
            // then the second.
            let r = (x - center[0]).hypot(y - center[1]);
            let a = (y - center[1]).atan2(x - center[0]) + sweep / 2.0;
            let z = self.at[2].map_or(to[2], |z0| (z0 + to[2]) / 2.0);
            let half = [center[0] + r * a.cos(), center[1] + r * a.sin(), z];
            self.arc_line(half, center, ccw, feed, tolerance);
            self.arc_line(to, center, ccw, feed, tolerance);
            return Ok(());
        }
        self.arc_line(to, center, ccw, feed, tolerance);
        Ok(())
    }

    /// One G2 or G3 line from where the tool is to `to`, I and J as the
    /// controller reads them (AF6 post check): from the start as written
    /// (rounded to the program's digits), and of the values within a digit
    /// of the true centre's, those whose centre is the most nearly as far
    /// from the written end as from the written start (a controller refuses
    /// an arc whose two radii differ: LinuxCNC and Grbl by 0.005 mm), the
    /// nearest to the true centre among equals. Where even those differ by
    /// more than [`ARC_RADII_GAP`] or [`ARC_RADII_SHARE`] of the radius,
    /// whichever is more (a post of the user's own with few
    /// digits, a small arc), the arc is written as lines within
    /// `tolerance` instead, which every controller takes.
    fn arc_line(&mut self, to: P3, center: [f64; 2], ccw: bool, feed: f64, tolerance: f64) {
        // `arc` checked that the start in the plane is known.
        let [x, y, z] = [0, 1, 2].map(|k| self.at[k].unwrap_or(to[k]));
        let from = [x, y];
        // In the program's units, as written.
        let unit = if self.inches { 25.4 } else { 1.0 };
        let read = |w: &str| w.parse::<f64>().ok();
        let start = [0, 1].map(|k| {
            self.words[k]
                .as_deref()
                .and_then(read)
                .unwrap_or(from[k] / unit)
        });
        let end = [0, 1].map(|k| read(&self.len(to[k])).unwrap_or(to[k] / unit));
        let true_ij = [0, 1].map(|k| center[k] / unit - start[k]);
        let digits = if self.inches {
            self.format.length_inch
        } else {
            self.format.length_mm
        };
        let step = 10f64.powi(-(digits as i32));
        let nearest = true_ij.map(|v| (v / step).round());
        let mut best = (f64::INFINITY, f64::INFINITY, nearest);
        for di in -1..=1 {
            for dj in -1..=1 {
                let n = [nearest[0] + f64::from(di), nearest[1] + f64::from(dj)];
                let ij = n.map(|v| v * step);
                let c = [start[0] + ij[0], start[1] + ij[1]];
                let gap = ((end[0] - c[0]).hypot(end[1] - c[1]) - ij[0].hypot(ij[1])).abs();
                let off = (ij[0] - true_ij[0]).hypot(ij[1] - true_ij[1]);
                // Gaps within a hundredth of a digit are the same.
                if gap < best.0 - 0.01 * step || (gap <= best.0 + 0.01 * step && off < best.1) {
                    best = (gap.min(best.0), off, n);
                }
            }
        }
        let radius = (center[0] - x).hypot(center[1] - y);
        if best.0 * unit > ARC_RADII_GAP.max(ARC_RADII_SHARE * radius) {
            let arc = Move::Arc {
                to,
                center,
                ccw,
                feed,
            };
            for p in move_points([x, y, z], &arc, tolerance) {
                self.linear(p, feed);
            }
            return;
        }
        let i = self.len(best.2[0] * step * unit);
        let j = self.len(best.2[1] * step * unit);
        let g = if ccw { "G3" } else { "G2" };
        let mut w = self.axis_words(to, [true, true, false], true);
        w.push_str(&self.axis_words(to, [false, false, true], false));
        let f = self.feed_word(feed);
        self.line(format!("{g}{w} I{i} J{j}{f}"));
    }

    /// The next moves are written as these lines instead, one list per
    /// move (each move still goes through [`Output::motion`], so that
    /// every move keeps its lines); after them the tool is at `end` with
    /// the feed `feed` in force (none: the lines gave none, the next feed
    /// move writes its own).
    pub fn replace_next(&mut self, lines: Vec<Vec<String>>, end: P3, feed: Option<f64>) {
        self.replace = lines.into();
        self.after_replace = Some((end, feed));
    }

    /// The tool is at `at` with `feed` in force, as if written here.
    pub fn assume(&mut self, at: P3, feed: Option<f64>) {
        for (k, v) in at.iter().enumerate() {
            self.words[k] = Some(self.len(*v));
            self.at[k] = Some(*v);
        }
        self.feed = feed.map(|f| self.feed(f));
    }

    /// Writes a move, arcs as lines when `arcs` is off, and remembers its
    /// lines ([`post_with_lines`]); a move a canned cycle stands for writes
    /// the cycle's lines given for it ([`Output::replace_next`]).
    pub fn motion(&mut self, m: &Move, arcs: bool, tolerance: f64) -> Result<(), CamError> {
        let first = self.lines.len();
        let written = self.write_motion(m, arcs, tolerance);
        self.spans.push((first, self.lines.len()));
        written
    }

    fn write_motion(&mut self, m: &Move, arcs: bool, tolerance: f64) -> Result<(), CamError> {
        if let Some(lines) = self.replace.pop_front() {
            for l in lines {
                self.line(l);
            }
            if self.replace.is_empty()
                && let Some((at, feed)) = self.after_replace.take()
            {
                self.assume(at, feed);
            }
            return Ok(());
        }
        match *m {
            Move::Rapid { to } => self.rapid(to),
            Move::Line { to, feed } => self.linear(to, feed),
            Move::Arc {
                to,
                center,
                ccw,
                feed,
            } => {
                if arcs && (self.helical_arcs || !self.changes(to, 2)) {
                    self.arc(to, center, ccw, feed, tolerance)?;
                } else {
                    let from = match self.at {
                        [Some(x), Some(y), Some(z)] => [x, y, z],
                        _ => {
                            return Err(CamError::new(
                                "An arc starts where the tool's position is not known.",
                            ));
                        }
                    };
                    for p in move_points(from, m, tolerance) {
                        self.linear(p, feed);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn finish(self) -> String {
        let mut s = self.lines.join("\n");
        s.push('\n');
        s
    }
}

/// `v` with at most `decimals` decimals, without trailing zeros, never
/// `-0`.
pub fn number(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    };
    if s == "-0" { "0".to_string() } else { s }
}

/// Fills a tool changer's line with the tool and its slot.
fn fill(
    line: &str,
    out: &Output,
    tool: &Tool,
    slot: &RackSlot,
    changer: &MacroChanger,
) -> Result<String, CamError> {
    let mut s = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('{') {
        s.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            return Err(CamError::new(
                "A line of the tool changer's G-code has an unclosed brace.",
            ));
        };
        let value = match &after[..close] {
            "tool" => tool.number.to_string(),
            "name" => out.clean(&tool.name),
            "x" => out.len(slot.position[0]),
            "y" => out.len(slot.position[1]),
            "z" => out.len(slot.position[2]),
            "safe_z" => out.len(changer.safe_z),
            _ => {
                return Err(CamError::new(
                    "A line of the tool changer's G-code names a value it does not know in braces.",
                ));
            }
        };
        s.push_str(&value);
        rest = &after[close + 1..];
    }
    s.push_str(rest);
    Ok(s)
}

/// The pitch of a rigid tapping cycle as a word, where the controller takes
/// it ([`PostProcessor::rigid_tap_pitch`]); else nothing.
fn pitch_word(out: &Output, c: &DrillCycle, dialect: &dyn PostProcessor) -> String {
    if c.kind.taps() && c.rigid && dialect.rigid_tap_pitch() {
        format!(" Q{}", out.pitch(c.pitch))
    } else {
        String::new()
    }
}

/// The words of a drilling cycle at a hole.
fn cycle_words(
    out: &Output,
    c: &DrillCycle,
    hole: [f64; 2],
    dialect: &dyn PostProcessor,
) -> String {
    let mut s = format!(
        "{} X{} Y{} Z{} R{}",
        c.kind.code(),
        out.len(hole[0]),
        out.len(hole[1]),
        out.len(c.bottom),
        out.len(c.retract)
    );
    match c.kind {
        CycleKind::Drill => {}
        CycleKind::Dwell => s.push_str(&format!(" P{}", dialect.cycle_dwell(out, c.dwell))),
        CycleKind::Peck | CycleKind::ChipBreak => s.push_str(&format!(" Q{}", out.len(c.peck))),
        // A floating holder's dwell at the bottom (H2b).
        CycleKind::Tap | CycleKind::TapLeft if c.dwell > 0.0 => {
            s.push_str(&format!(" P{}", dialect.cycle_dwell(out, c.dwell)))
        }
        CycleKind::Tap | CycleKind::TapLeft => {}
        // H2c: G89's dwell (G86 is never written).
        CycleKind::BoreDwell | CycleKind::BoreStop if c.dwell > 0.0 => {
            s.push_str(&format!(" P{}", dialect.cycle_dwell(out, c.dwell.max(0.0))))
        }
        CycleKind::Ream | CycleKind::BoreDwell | CycleKind::BoreStop => {}
    }
    s.push_str(&pitch_word(out, c, dialect));
    s.push_str(&format!(" F{}", out.feed(c.feed)));
    s
}

/// The cycle at a hole, whole: MitCad's words or the post's own line; none
/// where the post has no line for it.
fn whole_line(out: &Output, at: &CycleAt, dialect: &dyn PostProcessor) -> Option<String> {
    match dialect.cycle_text(at.cycle.kind, at.cycle.rigid) {
        CycleText::Shared => Some(cycle_words(out, at.cycle, at.hole, dialect)),
        CycleText::Missing => None,
        CycleText::Lines(lines) => lines.first().map(|l| dialect.cycle_line(l, out, at)),
    }
}

/// What a modal cycle writes at a hole after its first.
fn later_line(out: &Output, at: &CycleAt, dialect: &dyn PostProcessor) -> String {
    let across = format!("X{} Y{}", out.len(at.hole[0]), out.len(at.hole[1]));
    match dialect.cycle_text(at.cycle.kind, at.cycle.rigid) {
        CycleText::Lines([_, later, ..]) => dialect.cycle_line(later, out, at),
        CycleText::Lines(_) | CycleText::Missing => across,
        CycleText::Shared => format!("{across}{}", pitch_word(out, at.cycle, dialect)),
    }
}

/// The feed in force after a cycle: its own, unless the post's own lines
/// give another F word or none (the next feed move then writes its own).
fn feed_after(c: &DrillCycle, dialect: &dyn PostProcessor) -> Option<f64> {
    let CycleText::Lines(lines) = dialect.cycle_text(c.kind, c.rigid) else {
        return Some(c.feed);
    };
    let mut words = lines
        .iter()
        .flat_map(|l| l.split_whitespace())
        .filter(|w| w.starts_with(['F', 'f']))
        .peekable();
    (words.peek().is_some() && words.all(|w| w == "F{feed}")).then_some(c.feed)
}

/// The lines a drilling cycle is written as, one list per move it stands
/// for: a hole's cycle with the move that brings the tool down to the
/// retract height above it, the end with its last move. `None` when the
/// moves are not what the cycle says (they are written out then).
fn cycle_lines(
    c: &DrillCycle,
    moves: &[Move],
    style: CycleStyle,
    out: &Output,
    dialect: &dyn PostProcessor,
    rpm: f64,
) -> Option<(Vec<Vec<String>>, P3)> {
    let near = |a: P3, b: P3| (0..3).all(|k| (a[k] - b[k]).abs() <= 1e-9);
    let hole_at = |hole: [f64; 2]| CycleAt {
        cycle: c,
        hole,
        rpm,
    };
    // A post of the user's own with a line for the cycle writes it in its
    // own style; one without writes the moves.
    let own = match dialect.cycle_text(c.kind, c.rigid) {
        CycleText::Shared => false,
        CycleText::Missing => return None,
        CycleText::Lines(_) => true,
    };
    let peck_ok = match c.kind {
        CycleKind::Drill => true,
        CycleKind::Peck | CycleKind::ChipBreak => c.peck.is_finite() && c.peck > 0.0,
        // G82 (H2a) where the controller writes modal cycles; a per-hole
        // controller's own cycles are not known to dwell: the moves.
        CycleKind::Dwell => {
            c.dwell.is_finite() && c.dwell > 0.0 && (own || style == CycleStyle::Modal)
        }
        // H2b: modal tapping cycles only, but for a post's own lines.
        CycleKind::Tap | CycleKind::TapLeft => {
            c.pitch.is_finite() && c.pitch > 0.0 && (own || style == CycleStyle::Modal)
        }
        // H2c: where the controller's boring cycles are known; else the
        // moves (the same motion).
        CycleKind::Ream => own || (style == CycleStyle::Modal && dialect.boring_cycles()),
        // Never G86: Stop Boring
        // is written as its moves, the spindle turning on.
        CycleKind::BoreStop => false,
        CycleKind::BoreDwell => {
            c.dwell.is_finite()
                && c.dwell > 0.0
                && (own || (style == CycleStyle::Modal && dialect.boring_cycles()))
        }
    };
    if style == CycleStyle::None
        || c.holes.is_empty()
        || c.first == 0
        || c.count == 0
        || c.first + c.count > moves.len()
        || !(c.clearance >= c.retract && c.retract > c.bottom && c.feed > 0.0 && peck_ok)
    {
        return None;
    }
    let h0 = c.holes[0];
    if !near(moves[c.first - 1].to(), [h0[0], h0[1], c.clearance]) {
        return None;
    }
    let last = c.holes[c.holes.len() - 1];
    let end = [last[0], last[1], c.clearance];
    let span = &moves[c.first..c.first + c.count];
    if !near(span[span.len() - 1].to(), end) {
        return None;
    }
    if style == CycleStyle::PerHole {
        return per_hole_lines(c, span, out, near, dialect, rpm).map(|l| (l, end));
    }
    let mut lines: Vec<Vec<String>> = vec![Vec::new(); span.len()];
    // Each hole's cycle stands on the move down to the retract height
    // above it.
    let mut at: Vec<usize> = Vec::with_capacity(c.holes.len());
    let mut from = 0;
    for h in &c.holes {
        let above = [h[0], h[1], c.retract];
        let j = (from..span.len()).find(|&j| near(span[j].to(), above))?;
        at.push(j);
        from = j + 1;
    }
    // Whether the tool goes on to the next hole along the retract height
    // (B1): the move to above it starts where this hole ends.
    let n = c.holes.len();
    let low: Vec<bool> = (0..n)
        .map(|k| {
            k + 1 < n && at[k + 1] > at[k] + 1 && {
                let h = c.holes[k];
                near(span[at[k + 1] - 1].to(), [h[0], h[1], c.retract])
            }
        })
        .collect();
    // Controllers differ in how far G98 and G99 reach: Fanuc-like ones go
    // across at the height the last hole left the tool at, LinuxCNC at the
    // higher of that and the next hole's own return height. Both go the
    // toolpath's way when the holes are G98 until the first hop along the
    // retract height and G99 from the hole before it on, every later hop
    // along it too, and the tool goes up to the clearance height after
    // `G80` by its own line. Hops along it and then up again can't be said
    // so: the moves are written.
    let first_low = low.iter().position(|l| *l);
    if let Some(f) = first_low
        && !low[f..n - 1].iter().all(|l| *l)
    {
        return None;
    }
    let mode = |k: usize| {
        if first_low.is_some_and(|f| k >= f) {
            "G99"
        } else {
            "G98"
        }
    };
    for (k, h) in c.holes.iter().enumerate() {
        let across = format!("X{} Y{}", out.len(h[0]), out.len(h[1]));
        // Where the controller's rapids do not go straight, the way to a
        // hole across in X and Y together is a G1 at the clearance height,
        // which ends the cycle; the cycle starts again at the hole.
        let prev = c.holes[k.saturating_sub(1)];
        let diagonal = k > 0 && (0..2).all(|a| out.len(h[a]) != out.len(prev[a]));
        let whole = whole_line(out, &hole_at(*h), dialect)?;
        let later = later_line(out, &hole_at(*h), dialect);
        lines[at[k]] = match out.reposition_feed() {
            _ if k == 0 => vec![format!("{} {whole}", mode(0))],
            // From the retract height the G1 starts the cycles again
            // there; every hole after it is G99 (above), so no G98 goes
            // back only to it.
            Some(feed) if diagonal => vec![
                format!("G1 {across} F{}", out.feed(feed)),
                format!("{} {whole}", mode(k)),
            ],
            _ if mode(k) != mode(k - 1) => vec![format!("{} {later}", mode(k))],
            _ => vec![later],
        };
    }
    lines[span.len() - 1].push("G80".to_string());
    // After G99 holes the tool is at the retract height: up by its own
    // line.
    if first_low.is_some() {
        lines[span.len() - 1].push(format!("G0 Z{}", out.len(c.clearance)));
    }
    Some((lines, end))
}

/// The lines of a per-hole cycle ([`CycleStyle::PerHole`]), on the moves
/// they stand for. A controller of this kind (MillenniumOS) starts each
/// cycle with a rapid down to the retract height where the tool is and
/// only then goes across to the hole, so the move across between two
/// holes is written out at the clearance height first, on the toolpath's
/// own move across: `G0 X Y` there, the cycle on the move down to the
/// retract height above the hole (the cycle goes down at the hole), and
/// `G0 Z` up to the clearance height on the move that rises after the
/// hole. The first hole's move across is the one before the cycle,
/// written as a move. `None` when the moves are not in that order.
fn per_hole_lines(
    c: &DrillCycle,
    span: &[Move],
    out: &Output,
    near: impl Fn(P3, P3) -> bool,
    dialect: &dyn PostProcessor,
    rpm: f64,
) -> Option<Vec<Vec<String>>> {
    let mut lines: Vec<Vec<String>> = vec![Vec::new(); span.len()];
    let whole = |hole: [f64; 2]| {
        let at = CycleAt {
            cycle: c,
            hole,
            rpm,
        };
        whole_line(out, &at, dialect)
    };
    let mut k = 0;
    // Whether the move across to hole k was written, and its cycle.
    let mut across = true;
    let mut drilled = false;
    for (i, m) in span.iter().enumerate() {
        let Some(h) = c.holes.get(k) else {
            break;
        };
        let to = m.to();
        let above = [h[0], h[1], c.clearance];
        if drilled {
            if near(to, above) {
                lines[i] = vec![format!("G0 Z{}", out.len(c.clearance))];
                k += 1;
                drilled = false;
                across = c
                    .holes
                    .get(k)
                    .is_none_or(|n| (n[0] - h[0]).abs() <= 1e-9 && (n[1] - h[1]).abs() <= 1e-9);
            } else if c.kind.taps()
                && let Some(n) = c.holes.get(k + 1)
                && near(to, [n[0], n[1], c.retract])
            {
                // A tapping on to the next hole along the retract height
                // (B1), which its moves cannot say.
                lines[i] = vec![
                    format!("G0 X{} Y{}", out.len(n[0]), out.len(n[1])),
                    whole(*n)?,
                ];
                k += 1;
            }
            continue;
        }
        if !across && near(to, above) {
            lines[i] = vec![format!("G0 X{} Y{}", out.len(h[0]), out.len(h[1]))];
            across = true;
            continue;
        }
        if near(to, [h[0], h[1], c.retract]) {
            if !across {
                return None;
            }
            lines[i] = vec![whole(*h)?];
            drilled = true;
        }
    }
    (k == c.holes.len()).then_some(lines)
}

/// The lines of LinuxCNC's rigid tapping (H2b, [`Tapping::Synchronised`]),
/// one list per move the tapping cycle stands for: its rapids as they are,
/// at each hole the feed down written as `G33.1 Z<bottom> K<pitch>` and the
/// feed back up as nothing (G33.1 comes back to where it started, the
/// retract height above the hole). `None` when the moves are not that.
fn synchronised_tap_lines(
    c: &DrillCycle,
    moves: &[Move],
    out: &Output,
) -> Option<(Vec<Vec<String>>, P3)> {
    let near = |a: P3, b: P3| (0..3).all(|k| (a[k] - b[k]).abs() <= 1e-9);
    if c.first == 0
        || c.count == 0
        || c.first + c.count > moves.len()
        || c.pitch.is_nan()
        || c.pitch <= 0.0
    {
        return None;
    }
    let span = &moves[c.first..c.first + c.count];
    let mut lines = Vec::with_capacity(span.len());
    let mut from = moves[c.first - 1].to();
    let mut hole = 0;
    let mut down = false;
    for m in span {
        let to = m.to();
        match m {
            Move::Rapid { .. } if !down => lines.push(vec![format!(
                "G0 X{} Y{} Z{}",
                out.len(to[0]),
                out.len(to[1]),
                out.len(to[2])
            )]),
            Move::Line { .. } if !down => {
                // Straight down from the retract height above the hole.
                let h = c.holes.get(hole)?;
                if !(near(from, [h[0], h[1], c.retract]) && near(to, [h[0], h[1], c.bottom])) {
                    return None;
                }
                lines.push(vec![format!(
                    "G33.1 Z{} K{}",
                    out.len(c.bottom),
                    out.pitch(c.pitch)
                )]);
                down = true;
            }
            Move::Line { .. } => {
                let h = c.holes[hole];
                if !near(to, [h[0], h[1], c.retract]) {
                    return None;
                }
                lines.push(Vec::new());
                down = false;
                hole += 1;
            }
            _ => return None,
        }
        from = to;
    }
    (hole == c.holes.len() && !down).then_some((lines, from))
}

/// Refuses a program that taps where the controller can't, or with the
/// spindle turning the wrong way for the tap's hand (H2b).
fn check_tapping(program: &Program, dialect: &dyn PostProcessor) -> Result<(), CamError> {
    for op in &program.operations {
        for c in op.toolpath.cycles.iter().filter(|c| c.kind.taps()) {
            // Whether the post writes this tap, a post of the user's own
            // with lines for one hand only not the other.
            let taps = |rigid: bool| match dialect.tapping(rigid) {
                None => false,
                Some(Tapping::Synchronised) => true,
                Some(Tapping::Canned) => dialect.cycle_text(c.kind, rigid) != CycleText::Missing,
            };
            let how = match (c.rigid, c.kind, dialect.tapping(c.rigid)) {
                (true, _, None) => "rigid",
                (false, _, None) => "floating holder",
                (true, CycleKind::TapLeft, _) => "left-hand rigid",
                (true, _, _) => "right-hand rigid",
                (false, CycleKind::TapLeft, _) => "left-hand floating holder",
                (false, _, _) => "right-hand floating holder",
            };
            if !taps(c.rigid) {
                return Err(CamError::new(format!(
                    "{}: {} has no {how} tapping MitCad can write. A tap is never written as plain \
                     moves (they would break it): post for another controller{}.",
                    op.name,
                    dialect.label(),
                    if c.rigid && taps(false) {
                        ", or untick Rigid Tapping for a floating holder"
                    } else {
                        ""
                    }
                )));
            }
            // A wait at the bottom is never lost without a word.
            if c.dwell > 0.0
                && let CycleText::Lines(lines) = dialect.cycle_text(c.kind, c.rigid)
                && dialect.tapping(c.rigid) == Some(Tapping::Canned)
                && !lines.first().is_some_and(|l| l.contains("{dwell}"))
            {
                return Err(CamError::new(format!(
                    "{}: the tapping waits at the bottom, and the post's first tapping line \
                     has no {{dwell}}: add it (P{{dwell}}), or set the operation's dwell to 0.",
                    op.name
                )));
            }
            let wanted = if c.kind == CycleKind::TapLeft {
                SpindleDirection::Ccw
            } else {
                SpindleDirection::Cw
            };
            if op.spindle != wanted {
                return Err(CamError::new(format!(
                    "{}: a {} tap goes in with the spindle turning {}.",
                    op.name,
                    if wanted == SpindleDirection::Ccw {
                        "left-hand"
                    } else {
                        "right-hand"
                    },
                    if wanted == SpindleDirection::Ccw {
                        "counter-clockwise"
                    } else {
                        "clockwise"
                    }
                )));
            }
        }
    }
    Ok(())
}

fn change_message(tool: &Tool) -> String {
    format!("Change to tool {}: {}", tool.number, tool.name)
}

/// The program as the dialect's G-code.
pub fn post(
    program: &Program,
    dialect: &dyn PostProcessor,
    settings: &PostSettings,
    machine: Option<&Machine>,
) -> Result<String, CamError> {
    write(program, dialect, settings, machine).map(Output::finish)
}

/// Where a move of the program was written: its first line (1-based, as
/// an editor counts them) and how many lines it took (0: nothing, the move
/// was shorter than the numbers' last digit; a rapid takes up to two, an
/// arc written as lines many).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveLines {
    pub first: usize,
    pub count: usize,
}

/// Where the tool change before an operation was written: the lines that
/// put the tool in the spindle away (a macro changer's `unload` lines;
/// none for the other changers), then the lines that bring the
/// operation's tool (a macro changer's `load` lines, or the dialect's
/// tool change or its pause for the operator).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeLines {
    pub unload: MoveLines,
    pub load: MoveLines,
    /// Whether the program moves the spindle through the change itself
    /// (the `load` lines are a macro changer's), rather than the operator
    /// or the controller's own changer.
    pub by_program: bool,
}

/// A posted program with the lines of its moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Posted {
    pub text: String,
    /// Per operation, per move of its toolpath; empty when the moves were
    /// not all written one by one (they cannot be told apart then).
    pub moves: Vec<Vec<MoveLines>>,
    /// Per operation, the tool change written before it, if any (for the
    /// check of the changer's moves, [`crate::collision::check_tool_changes`]).
    pub changes: Vec<Option<ChangeLines>>,
    /// The lines of each manual block (PT4): the user's own, written as
    /// they are, which no check reads.
    pub manual: Vec<MoveLines>,
    /// What a T word alone does on the program's controller
    /// ([`PostProcessor::tool_word`]).
    pub tool_word: ToolWord,
}

/// The program as the dialect's G-code, with the lines of its moves (for
/// the findings of the checks).
pub fn post_with_lines(
    program: &Program,
    dialect: &dyn PostProcessor,
    settings: &PostSettings,
    machine: Option<&Machine>,
) -> Result<Posted, CamError> {
    let mut out = write(program, dialect, settings, machine)?;
    let spans = std::mem::take(&mut out.spans);
    let changes = std::mem::take(&mut out.changes);
    let manual = std::mem::take(&mut out.manual);
    let total: usize = program
        .operations
        .iter()
        .map(|op| op.toolpath.moves.len())
        .sum();
    let mut moves = Vec::new();
    if spans.len() == total {
        let mut rest = spans.as_slice();
        for op in &program.operations {
            let (mine, after) = rest.split_at(op.toolpath.moves.len());
            moves.push(
                mine.iter()
                    .map(|&(first, end)| MoveLines {
                        first: first + 1,
                        count: end - first,
                    })
                    .collect(),
            );
            rest = after;
        }
    }
    Ok(Posted {
        text: out.finish(),
        moves,
        changes,
        manual,
        tool_word: dialect.tool_word(),
    })
}

/// Writes a manual block (PT4): before it the spindle and the coolant off
/// and the tool at the safe Z; its lines as they are between the
/// `MANUAL CODE BEGIN` and `END` comments (written even when comments are
/// off); after it the modes and the work offset again, and nothing it did
/// is assumed: the next operation starts with its tool change, its spindle,
/// its coolant and a first move with every axis.
fn write_manual(
    out: &mut Output,
    dialect: &dyn PostProcessor,
    job: &Job,
    block: &crate::turning::ManualBlock,
    lift: bool,
) -> Result<(), CamError> {
    let control = dialect.manual_control().ok_or_else(|| {
        CamError::new(format!(
            "{} does not write manual G-code here.",
            dialect.label()
        ))
    })?;
    let lines: Vec<&str> = block
        .lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    for (k, line) in lines.iter().enumerate() {
        if let Some(why) = crate::turning::post::manual_refusal(line, control) {
            return Err(CamError::new(format!(
                "The manual G-code {} cannot be written for {}: its line {} has {why}.",
                block.name,
                dialect.label(),
                k + 1
            )));
        }
    }
    dialect.spindle_off(out);
    dialect.coolant(out, Coolant::Off)?;
    // Only with a tool's length offset on: before the first tool and after
    // another manual block it would take the gauge line there, the tip
    // lower by the tool's length.
    if lift {
        out.rapid_z(job.program.safe_z);
    }
    out.notice(&format!(
        "{}: {}, not simulated or read back",
        crate::turning::MANUAL_BEGIN,
        block.name
    ));
    let first = out.lines.len();
    for line in lines {
        out.line(line);
    }
    out.manual.push(MoveLines {
        first: first + 1,
        count: out.lines.len() - first,
    });
    out.notice(crate::turning::MANUAL_END);
    out.forget_position();
    dialect.modes(out, job)?;
    Ok(())
}

/// Writes the program into an [`Output`].
fn write(
    program: &Program,
    dialect: &dyn PostProcessor,
    settings: &PostSettings,
    machine: Option<&Machine>,
) -> Result<Output, CamError> {
    program.validate()?;
    if !(settings.arc_tolerance.is_finite() && settings.arc_tolerance > 0.0) {
        return Err(CamError::new("The arc tolerance must be more than zero."));
    }
    if settings.probe_work_zero && !dialect.probes_work_zero() {
        return Err(CamError::new(format!(
            "{} has no command for probing the work zero.",
            dialect.label()
        )));
    }
    if settings.preload_next_tool == Some(true) && !dialect.preloads_next_tool() {
        return Err(CamError::new(format!(
            "{} has no command for selecting the next tool ahead of its change.",
            dialect.label()
        )));
    }
    if settings.units == Units::Inches && !dialect.takes_inches() {
        return Err(CamError::new(format!(
            "{} takes programs in millimeters only: choose Millimeters as the program's units.",
            dialect.label()
        )));
    }
    limits::check(program, dialect, machine)?;
    let preload = settings.preload_next_tool != Some(false) && dialect.preloads_next_tool();
    let style = if settings.canned_cycles {
        dialect.canned_cycles()
    } else {
        CycleStyle::None
    };
    let job = Job {
        program,
        machine,
        settings,
    };
    let arcs = settings.arcs && dialect.supports_arcs();
    let tlo = settings
        .tool_length_offset
        .unwrap_or(dialect.tool_length_offset());
    let changer = machine.map(|m| &m.tool_changer);
    let spin_up = machine.map(|m| m.spindle.spin_up_seconds).unwrap_or(0.0);
    let mut out = Output::new(settings, dialect.comment_style());
    out.set_stream_commands(dialect.stream_commands());
    out.set_full_circles(dialect.full_circles());
    out.set_helical_arcs(dialect.helical_arcs());
    out.set_number_format(dialect.number_format());
    let (first_number, number_step) = dialect.line_numbering();
    out.set_line_numbering(first_number, number_step);
    out.set_reposition_feed(dialect.straight_reposition_feed(machine));
    dialect.start(&mut out);
    for line in EXPERIMENTAL_NOTICE {
        out.notice(line);
    }
    for line in checks_notice(&program.failed_checks) {
        out.notice(&line);
    }
    // The program's code (SS1d), even with comments off: the setup sheet
    // prints it, so that the operator matches the paper with the program.
    if let Some(code) = &program.code {
        out.notice(&format!("{PROGRAM_CODE} {code}"));
    }
    out.comment(&program.name);
    // The setup's notes (SS2), a comment line each.
    for line in program
        .notes
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        out.comment(line);
    }
    for t in program.tools() {
        out.comment(&format!(
            "T{} {}, D{} mm",
            t.number,
            t.name,
            crate::tool::fmt_mm(program.printed_diameter(t))
        ));
    }
    dialect.header(&mut out, &job)?;
    // Straight up in machine coordinates, before every change and at the
    // end, where the post does so.
    let rises = dialect.rises_in_machine_coordinates();
    let change_z = machine.and_then(|m| m.tool_change_z).unwrap_or(0.0);
    let machine_up = |out: &mut Output| dialect.rise(out, change_z);
    if rises {
        machine_up(&mut out);
    } else {
        dialect.retract_before_first_tool(&mut out, program.safe_z);
    }
    // A pattern's work offset per copy (PT1): refused up front where the
    // post changes none.
    if let Some(copy) = program.operations.iter().find_map(|o| o.copy)
        && dialect.work_offset_change(copy.work_offset).is_none()
    {
        return Err(CamError::new(format!(
            "{} does not change the work offset within a program: write the pattern with shifted \
             coordinates (no work offset per copy).",
            dialect.label()
        )));
    }
    check_tapping(program, dialect)?;
    if !program.manual.is_empty() && dialect.manual_control().is_none() {
        return Err(CamError::new(format!(
            "{} does not write manual G-code here: take the manual blocks out, or post for another controller.",
            dialect.label()
        )));
    }
    let mut tool: Option<&Tool> = None;
    let mut spindle: Option<(f64, SpindleDirection)> = None;
    let mut coolant = Coolant::Off;
    // A tool was put in the spindle: the next change is no first one,
    // also after a manual block (which forgets the tool).
    let mut changed = false;
    // Right after a manual block: the modes written again cancel the
    // length offset (G49), so no Z move until the next tool's offset is
    // on: the tool was at the safe Z before the block, and where the block
    // left it is the block's own.
    let mut after_manual = false;
    // The work offset in use (PT1: a pattern's copy may have its own).
    let mut offset = program.work_offset;
    for (index, op) in program.operations.iter().enumerate() {
        for block in program.manual.iter().filter(|b| b.at == index) {
            write_manual(&mut out, dialect, &job, block, tool.is_some())?;
            tool = None;
            spindle = None;
            coolant = Coolant::Off;
            after_manual = true;
            // Its modes put the program's work offset back.
            offset = program.work_offset;
        }
        out.comment(&op.name);
        // The user's notes, a comment line each (B4).
        for line in op.notes.lines().map(str::trim).filter(|l| !l.is_empty()) {
            out.comment(line);
        }
        let mut change_lines = None;
        if tool.is_none_or(|t| t.number != op.tool.number) {
            if spindle.take().is_some() {
                dialect.spindle_off(&mut out);
            }
            if coolant != Coolant::Off {
                dialect.coolant(&mut out, Coolant::Off)?;
                coolant = Coolant::Off;
            }
            if rises && changed {
                // Also after a manual block: no offset counts in machine
                // coordinates.
                machine_up(&mut out);
            } else if tool.is_some() {
                out.rapid_z(program.safe_z);
            } else if !tlo && dialect.keeps_length_offset() {
                // Before the change, which may put its tool's offset on.
                out.line("G49");
            }
            after_manual = false;
            // The program's first change, not one after a manual block
            // (mitcad#4319: only the first keeps its length offset's height).
            let first = !changed;
            let change = ToolChange {
                tool: &op.tool,
                previous: tool,
                first,
                manual: false,
            };
            changed = true;
            // The operator would have to put this tool in while the program
            // runs (mitcad#6457).
            let by_hand = match changer {
                Some(ToolChanger::Macro(mc)) => mc.slot(op.tool.number).is_none(),
                Some(ToolChanger::Controller) => false,
                Some(ToolChanger::Manual) | None => !first,
            };
            if by_hand && !dialect.stops_for_operator() {
                return Err(CamError::new(format!(
                    "{} cannot stop a program for a tool change by hand: post the operations of \
                     each tool as a program of their own.",
                    dialect.label()
                )));
            }
            let unload_from = out.lines.len();
            let mut load_from = unload_from;
            let mut by_program = false;
            // A change by the controller's own changer, which may select
            // the next tool ahead (mitcad#3014).
            let mut by_controller = false;
            match changer {
                Some(ToolChanger::Macro(mc)) => {
                    if let Some(prev) = tool
                        && let Some(slot) = mc.slot(prev.number)
                    {
                        for l in &mc.unload {
                            let text = fill(l, &out, prev, slot, mc)?;
                            out.line(text);
                        }
                    }
                    load_from = out.lines.len();
                    match mc.slot(op.tool.number) {
                        Some(slot) => {
                            for l in &mc.load {
                                let text = fill(l, &out, &op.tool, slot, mc)?;
                                out.line(text);
                            }
                            by_program = true;
                        }
                        None => dialect.pause(&mut out, &change_message(&op.tool)),
                    }
                    out.forget_position();
                }
                Some(ToolChanger::Controller) => {
                    dialect.tool_change(&mut out, &change)?;
                    out.forget_position();
                    by_controller = true;
                }
                Some(ToolChanger::Manual) | None => {
                    dialect.tool_change(
                        &mut out,
                        &ToolChange {
                            manual: true,
                            ..change
                        },
                    )?;
                    out.forget_position();
                }
            }
            change_lines = Some(ChangeLines {
                unload: MoveLines {
                    first: unload_from + 1,
                    count: load_from - unload_from,
                },
                load: MoveLines {
                    first: load_from + 1,
                    count: out.lines.len() - load_from,
                },
                by_program,
            });
            if tlo {
                dialect.length_offset(&mut out, &op.tool)?;
            }
            // The next different tool of the program selected ahead, after
            // a change by the controller's changer only: neither where the
            // program's own macro loads the tools nor at a manual change;
            // none after the last tool's change (mitcad#3014).
            if preload
                && by_controller
                && let Some(next) = program.operations[index + 1..]
                    .iter()
                    .map(|o| &o.tool)
                    .find(|t| t.number != op.tool.number)
            {
                dialect.preload(&mut out, next)?;
            }
            // The first tool stays at the height its length offset took it
            // to, across to its entry (mitcad#4319); a later one goes to the
            // safe height after such a block. Otherwise, after a rise in
            // machine coordinates, the tool is still up where the change
            // left it: across first, then down (the operation's first rapid,
            // Output::rapid). Else down to the safe height.
            match dialect.length_offset_height() {
                Some(z) if tlo && first => out.assume_z(z),
                Some(_) if tlo => out.rapid_z(program.safe_z),
                _ if rises && !by_program => out.assume_high(),
                _ => out.rapid_z(program.safe_z),
            }
            tool = Some(&op.tool);
        }
        out.changes.push(change_lines);
        let wanted = if op.spindle_rpm > 0.0 {
            Some((op.spindle_rpm, op.spindle))
        } else {
            None
        };
        if wanted != spindle {
            match wanted {
                Some((rpm, dir)) => {
                    dialect.spindle_on(&mut out, rpm, dir)?;
                    if spin_up > 0.0 && !dialect.spindle_waits() && dialect.takes_dwells() {
                        dialect.dwell(&mut out, spin_up);
                    }
                }
                None => dialect.spindle_off(&mut out),
            }
            spindle = wanted;
        }
        if op.coolant != coolant {
            dialect.coolant(&mut out, op.coolant)?;
            coolant = op.coolant;
        }
        // A copy in a work offset of its own (PT1): up to the safe height
        // in the one in use, then the change; its moves written back where
        // copy 1's are, which its work offset puts where they cut.
        let wanted = op.copy.map_or(program.work_offset, |c| c.work_offset);
        if wanted != offset {
            // (Not down to it while still up after a change.)
            if out.at[2] != Some(f64::INFINITY) {
                out.rapid_z(program.safe_z);
            }
            let line = dialect.work_offset_change(wanted).ok_or_else(|| {
                CamError::new(format!(
                    "{} does not change the work offset within a program.",
                    dialect.label()
                ))
            })?;
            out.line(line);
            out.forget_position();
            offset = wanted;
        }
        let unshifted;
        let toolpath = match &op.copy {
            Some(c) => {
                unshifted = crate::pattern::shifted(&op.toolpath, [-c.shift[0], -c.shift[1]]);
                &unshifted
            }
            None => &op.toolpath,
        };
        dialect.operation_start(&mut out, op)?;
        let moves = &toolpath.moves;
        // Moves a canned cycle stands for (to this index): their dwells
        // are the cycle's own word (H2a).
        let mut in_cycle = 0;
        for (i, m) in moves.iter().enumerate() {
            // A tapping cycle (H2b) is always the controller's own, also
            // with the setup's Canned Cycles off: never the moves.
            if let Some(c) = toolpath
                .cycles
                .iter()
                .find(|c| c.first == i && c.kind.taps())
            {
                let how = dialect.tapping(c.rigid);
                // G33.1 has no F of its own.
                let feed = if how == Some(Tapping::Synchronised) {
                    None
                } else {
                    feed_after(c, dialect)
                };
                let lines = match how {
                    Some(Tapping::Canned) => cycle_lines(
                        c,
                        moves,
                        dialect.tapping_style(),
                        &out,
                        dialect,
                        op.spindle_rpm,
                    ),
                    Some(Tapping::Synchronised) => synchronised_tap_lines(c, moves, &out),
                    None => None,
                };
                let (lines, end) = lines.ok_or_else(|| {
                    CamError::new(format!(
                        "{}: its tapping can't be written as {}'s tapping cycle, and a tap is \
                         never written as plain moves.",
                        op.name,
                        dialect.label()
                    ))
                })?;
                out.replace_next(lines, end, feed);
                in_cycle = c.first + c.count;
            } else if style != CycleStyle::None
                && let Some(c) = toolpath.cycles.iter().find(|c| c.first == i)
                && let Some((lines, end)) =
                    cycle_lines(c, moves, style, &out, dialect, op.spindle_rpm)
            {
                out.replace_next(lines, end, feed_after(c, dialect));
                in_cycle = c.first + c.count;
            }
            out.motion(m, arcs, settings.arc_tolerance)?;
            if i >= in_cycle {
                for d in toolpath.dwells.iter().filter(|d| d.after == i) {
                    dialect.dwell(&mut out, d.seconds);
                }
            }
        }
        dialect.operation_end(&mut out, op)?;
    }
    // Back in the program's work offset for the end (PT1).
    if offset != program.work_offset
        && let Some(line) = dialect.work_offset_change(program.work_offset)
    {
        out.rapid_z(program.safe_z);
        out.line(line);
        out.forget_position();
    }
    let end = program.operations.len();
    for block in program.manual.iter().filter(|b| b.at == end) {
        let lift = tool.is_some() && !after_manual;
        write_manual(&mut out, dialect, &job, block, lift)?;
        spindle = None;
        coolant = Coolant::Off;
        after_manual = true;
    }
    if spindle.is_some() {
        dialect.spindle_off(&mut out);
    }
    if coolant != Coolant::Off {
        dialect.coolant(&mut out, Coolant::Off)?;
    }
    // Not after a manual block: without the length offset a G0 Z to the
    // safe height could take the tip down by the tool's length.
    let park = machine.and_then(|m| m.park);
    if rises && park.is_none() {
        // The park goes up in machine coordinates by itself.
        machine_up(&mut out);
    } else if !after_manual {
        out.rapid_z(program.safe_z);
    }
    if let Some(at) = park {
        dialect.park(&mut out, at);
    }
    // Back above the work zero (mitcad#8002), written also when the tool is
    // there already. (No park and no manual block before: `limits`.)
    if dialect.ends_at_work_zero() {
        out.forget_position();
        out.assume_z(program.safe_z);
        out.rapid([0.0, 0.0, program.safe_z]);
    }
    dialect.footer(&mut out, &job);
    Ok(out)
}
