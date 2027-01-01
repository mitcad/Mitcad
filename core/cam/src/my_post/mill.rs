// SPDX-License-Identifier: MIT
//! A milling post of the user's own ([`MillTemplate`], mitcad#2838): the
//! data a built-in milling dialect is copied into, and the dialect that
//! writes it ([`MillPost`], a [`PostProcessor`] for the shared driver).
//!
//! Lines are G-code as written, values in braces filled in. A line in
//! parentheses (`(Tool {tool}: {name})`) or after a semicolon is a comment:
//! written in the post's comment style and left out with comments off. A
//! line of `%` alone is a tape mark, never numbered. Comments inside a code
//! line are left out with comments off.

use serde::{Deserialize, Serialize};

use super::{check_line, check_lines, comment_text, placeholders, quote_escaped, strip_comments};
use crate::CamError;
use crate::gcode::{ToolWord, change_by_t_alone};
use crate::machine::Machine;
use crate::post::{
    CommentStyle, CycleAt, CycleStyle, CycleText, Job, NumberFormat, Output, PostProcessor,
    PostSettings, Posted, Tapping, ToolChange, dialect,
};
use crate::program::{Coolant, Program, ProgramOp, SpindleDirection};
use crate::tool::Tool;
use crate::toolpath::{CycleKind, P3};

/// How the post writes comments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentMark {
    /// `(text)`.
    Parentheses,
    /// `; text`.
    Semicolon,
}

/// The canned drilling cycles the post writes ([`CycleStyle`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CycleMark {
    None,
    Modal,
    PerHole,
}

/// Where the spindle goes before a tool change (not before the first tool
/// of a manual change, which is in the spindle when the program starts).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MillChange {
    /// Nowhere: the tool change block itself.
    None,
    /// `G28`: the controller's first reference position.
    G28,
    /// `G30`: the controller's second reference position.
    G30,
    /// A rapid to a machine position (`G53 G0`), Z first.
    Machine { at: [f64; 3] },
}

/// The values the parts of a milling post may name in braces.
const JOB: &[&str] = &["units", "work_offset", "arc_tolerance", "program"];
const END: &[&str] = &["units", "work_offset", "program"];
const TOOL: &[&str] = &["tool", "name", "name_q", "length", "diameter"];
const TABLE: &[&str] = &["tool", "name", "name_q", "length", "diameter", "radius"];
const PROBE: &[&str] = &["work_offset", "work_offset_number"];
const LENGTH: &[&str] = &["tool", "length"];
/// The length offset's values with the post's clearance (mitcad#4319).
const LENGTH_CLEARANCE: &[&str] = &["tool", "length", "clearance"];
const MESSAGE: &[&str] = &["message", "message_q"];
const RPM: &[&str] = &["rpm"];
/// The dwell's length in seconds, or in milliseconds (MASSO, mitcad#5414).
const SECONDS: &[&str] = &["seconds", "milliseconds"];
const AT: &[&str] = &["x", "y", "z"];
const NONE: &[&str] = &[];
/// The first move up's value: the machine's Tool Change Height.
const RISE: &[&str] = &["change_z"];

/// The values of an operation's own lines: a tool change's, the
/// operation's name and its spindle speed.
const OPERATION: &[&str] = &[
    "operation",
    "operation_q",
    "tool",
    "name",
    "name_q",
    "length",
    "diameter",
    "rpm",
];
const DRILL: &[&str] = &["x", "y", "z", "retract", "feed"];
const DRILL_DWELL: &[&str] = &["x", "y", "z", "retract", "dwell", "feed"];
const DRILL_PECK: &[&str] = &["x", "y", "z", "retract", "peck", "feed"];
const TAP: &[&str] = &[
    "x", "y", "depth", "retract", "pitch", "dwell", "feed", "rpm",
];

/// A code line's words, each an address (`X`, `DW=`) and its value, written
/// apart (`X10 Y0`) or together (`X10Y0`); put together they are the line.
/// What stands in brackets or braces belongs to the value it is in.
fn code_words(line: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let (mut start, mut depth) = (0, 0_u32);
    // Whether the word is only its address so far, and a space came last.
    let (mut address, mut spaced) = (true, false);
    for (i, c) in line.char_indices() {
        if depth == 0 && c != ' ' {
            let letter = c.is_ascii_alphabetic();
            let goes_on = if letter {
                address && !spaced
            } else {
                address || !spaced
            };
            if !goes_on {
                words.push(&line[start..i]);
                start = i;
                address = true;
            }
            address &= letter;
        }
        spaced = c == ' ';
        match c {
            '{' | '[' | '<' => depth += 1,
            '}' | ']' | '>' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    words.push(&line[start..]);
    words
}

/// Whether a word is `G80`, `G98` or `G99`, however it is written (`g098`).
fn is_cycle_frame(word: &str) -> bool {
    let word = word.replace(' ', "").to_ascii_uppercase();
    word.strip_prefix('G')
        .and_then(|n| n.parse::<f64>().ok())
        .is_some_and(|n| [80.0, 98.0, 99.0].contains(&n))
}

/// Whether a word with `{dwell}` is the dwell's alone (`P{dwell}`,
/// `P[{dwell} * 1000]`), so that a cycle that does not wait can leave it out.
fn is_dwell_alone(word: &str) -> bool {
    let word = word.trim();
    let value = word.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    if value.len() == word.len() {
        return false;
    }
    let value = value.trim_start();
    let value = value.strip_prefix('=').unwrap_or(value).trim_start();
    value == "{dwell}"
        || (value.starts_with('[') && value.ends_with(']') && value.matches('{').count() == 1)
}

/// What is wrong with a cycle's lines: at most two, each code alone, the
/// first naming a value of each of `needs` (a hole's bottom, its feed),
/// without which it would be cut wrong.
fn check_cycle(
    lines: &[String],
    values: &[&str],
    needs: &[&[&str]],
    part: &str,
) -> Result<(), String> {
    check_lines(lines, values, part)?;
    if lines.len() > 2 {
        return Err(format!(
            "The post's {part} has more than two lines: the cycle, and what each later hole of a \
             modal cycle writes."
        ));
    }
    if lines
        .iter()
        .any(|l| l.trim().is_empty() || l.contains(['(', ')', ';', '%']))
    {
        return Err(format!(
            "The post's {part} has an empty line, a comment or a tape mark: write only its code."
        ));
    }
    if lines.iter().flat_map(|l| code_words(l)).any(is_cycle_frame) {
        return Err(format!(
            "The post's {part} has G80, G98 or G99, which MitCad writes itself around a modal \
             cycle: take it out."
        ));
    }
    if let Some(first) = lines.first() {
        let named = placeholders(first)?;
        for need in needs {
            if !need.iter().any(|n| named.contains(n)) {
                let need: Vec<String> = need.iter().map(|n| format!("{{{n}}}")).collect();
                return Err(format!(
                    "The post's {part} does not name {}: without it the hole would be cut wrong.",
                    need.join(" or ")
                ));
            }
        }
    }
    Ok(())
}

/// Whether a code line moves the tool in X, Y or Z: a word of one of these
/// axes outside comments, quotes and names in angle brackets, or a move to a
/// reference position or in machine coordinates.
fn moves_the_tool(line: &str) -> bool {
    let line = line.trim();
    if comment_text(line).is_some() {
        return false;
    }
    let code: Vec<char> = with_numbers(line).to_ascii_uppercase().chars().collect();
    let (mut quoted, mut named) = (false, false);
    for (i, c) in code.iter().enumerate() {
        match c {
            '"' => quoted = !quoted,
            '<' if !quoted => named = true,
            '>' => named = false,
            'X' | 'Y' | 'Z' | 'G' if !quoted && !named => {
                if i > 0 && code[i - 1].is_ascii_alphabetic() {
                    continue;
                }
                let rest: String = code[i + 1..].iter().filter(|c| **c != ' ').collect();
                let number: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                if *c == 'G' {
                    if number
                        .parse::<f64>()
                        .is_ok_and(|n| [28.0, 30.0, 53.0].contains(&n))
                    {
                        return true;
                    }
                } else if rest.starts_with(|c: char| c.is_ascii_digit() || "+-.#[".contains(c)) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Whether a line is a move in machine coordinates.
fn is_machine_move(line: &str) -> bool {
    line.trim_start().to_ascii_uppercase().starts_with("G53")
}

/// The drilling cycles' lines, one list per cycle. The first line is the
/// cycle at a hole; the second, if there is one, is what a modal cycle
/// writes at each later hole (else its X and Y). Empty: the post does not
/// have the cycle, and the moves are written out. `{x}`, `{y}`, `{z}` (the
/// bottom), `{retract}`, `{feed}`, and `{peck}` or `{dwell}` where the
/// cycle has one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DrillLines {
    /// In one go (`G81`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drill: Vec<String>,
    /// With a dwell at the bottom (`G82`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dwell: Vec<String>,
    /// Pecks, all the way out after each (`G83`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub peck: Vec<String>,
    /// Pecks that break the chip (`G73`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chip_break: Vec<String>,
    /// Reaming, out at the feed (`G85`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ream: Vec<String>,
    /// Boring with a dwell, out at the feed (`G89`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bore: Vec<String>,
}

impl DrillLines {
    /// The words MitCad writes for every dialect with drilling cycles.
    fn shared() -> Self {
        DrillLines {
            drill: lines(&["G81 X{x} Y{y} Z{z} R{retract} F{feed}"]),
            dwell: lines(&["G82 X{x} Y{y} Z{z} R{retract} P{dwell} F{feed}"]),
            peck: lines(&["G83 X{x} Y{y} Z{z} R{retract} Q{peck} F{feed}"]),
            chip_break: lines(&["G73 X{x} Y{y} Z{z} R{retract} Q{peck} F{feed}"]),
            ream: Vec::new(),
            bore: Vec::new(),
        }
    }

    fn all(&self) -> impl Iterator<Item = &String> {
        self.drill
            .iter()
            .chain(&self.dwell)
            .chain(&self.peck)
            .chain(&self.chip_break)
            .chain(&self.ream)
            .chain(&self.bore)
    }
}

/// The tapping cycles' lines by the tap's hand and holder, as
/// [`DrillLines`]' (empty: such a tap is refused): `{x}`, `{y}`, `{depth}`
/// (the Z of the bottom), `{retract}`, `{pitch}`, `{dwell}`, `{feed}` (the
/// speed times the pitch) and `{rpm}`. The word with `{dwell}`, which holds
/// nothing else, is left out where the tapping does not wait at the bottom.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TapLines {
    /// Right hand in a floating holder (`G84`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub right: Vec<String>,
    /// Left hand in a floating holder (`G74`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<String>,
    /// Right hand with the operation's Rigid Tapping.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rigid_right: Vec<String>,
    /// Left hand with the operation's Rigid Tapping.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rigid_left: Vec<String>,
    /// Rigid tapping by LinuxCNC's `G33.1` at each hole, in place of rigid
    /// lines.
    #[serde(default, skip_serializing_if = "is_false")]
    pub synchronised: bool,
}

impl TapLines {
    /// `G84` and `G74` in a floating holder, as MitCad writes them.
    fn floating() -> Self {
        TapLines {
            right: lines(&["G84 X{x} Y{y} Z{depth} R{retract} P{dwell} F{feed}"]),
            left: lines(&["G74 X{x} Y{y} Z{depth} R{retract} P{dwell} F{feed}"]),
            ..TapLines::default()
        }
    }

    /// The same, and rigid with the pitch in `Q` at every hole.
    fn with_rigid_pitch() -> Self {
        TapLines {
            rigid_right: lines(&[
                "G84 X{x} Y{y} Z{depth} R{retract} P{dwell} Q{pitch} F{feed}",
                "X{x} Y{y} Q{pitch}",
            ]),
            rigid_left: lines(&[
                "G74 X{x} Y{y} Z{depth} R{retract} P{dwell} Q{pitch} F{feed}",
                "X{x} Y{y} Q{pitch}",
            ]),
            ..TapLines::floating()
        }
    }

    fn is_none(&self) -> bool {
        *self == TapLines::default()
    }

    fn of(&self, kind: CycleKind, rigid: bool) -> &[String] {
        match (kind == CycleKind::TapLeft, rigid) {
            (false, false) => &self.right,
            (true, false) => &self.left,
            (false, true) => &self.rigid_right,
            (true, true) => &self.rigid_left,
        }
    }

    fn all(&self) -> impl Iterator<Item = &String> {
        self.right
            .iter()
            .chain(&self.left)
            .chain(&self.rigid_right)
            .chain(&self.rigid_left)
    }
}

/// A milling post of the user's own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MillTemplate {
    /// The program file's extension, without the dot.
    pub extension: String,
    pub comment_style: CommentMark,
    /// Keeps grbl's realtime commands (`?`, `~`, `!`) out of comments and
    /// names.
    pub realtime_commands: bool,
    /// G2 and G3; off: arcs as short lines.
    pub arcs: bool,
    /// A whole turn as one arc; off: two half turns.
    pub full_circles: bool,
    /// The canned drilling cycles, when the setup asks for them.
    pub canned_cycles: CycleMark,
    /// A tool length offset after each tool change unless the setup says.
    pub tool_length_offset: bool,
    /// The tool numbers the tool change takes, from and to; any when left
    /// out.
    #[serde(default)]
    pub tool_numbers: Option<[u32; 2]>,
    /// Before everything else (a tape mark).
    pub start: Vec<String>,
    /// After the program's comments: `{units}`, `{work_offset}`,
    /// `{arc_tolerance}`, `{program}`.
    pub header: Vec<String>,
    /// The controller's tool change: `{tool}`, `{name}`, `{name_q}`,
    /// `{length}`, `{diameter}`.
    pub tool_change: Vec<String>,
    /// A manual change's first tool (in the spindle when the program
    /// starts).
    pub manual_first: Vec<String>,
    /// A manual change of every later tool.
    pub manual_change: Vec<String>,
    /// Where the spindle goes before a tool change.
    pub change_position: MillChange,
    /// The tool length offset: `{tool}`, `{length}`.
    pub length_offset: Vec<String>,
    /// A stop for the operator (a tool without a slot in the rack):
    /// `{message}`, `{message_q}`.
    pub pause: Vec<String>,
    /// The spindle on: `{rpm}`; none when the controller has no command.
    pub spindle_cw: Option<String>,
    pub spindle_ccw: Option<String>,
    pub spindle_off: Vec<String>,
    /// Whether the spindle command waits for the speed (no dwell).
    pub spindle_waits: bool,
    pub coolant_off: String,
    pub flood: Option<String>,
    pub mist: Option<String>,
    pub air: Option<String>,
    /// A pause of `{seconds}` (the spindle's spin-up), or of
    /// `{milliseconds}` for a controller whose dwell takes them (then a
    /// drilling cycle's dwell word is in milliseconds too); none: no dwell.
    pub dwell: Option<String>,
    /// To the machine's park position: `{x}`, `{y}`, `{z}`; empty: not
    /// written.
    pub park: Vec<String>,
    /// The program's end: `{units}`, `{work_offset}`, `{program}`.
    pub program_end: Vec<String>,
    /// After the end (a tape mark).
    pub footer: Vec<String>,
    /// Comments on or off whatever the setup says; the setup's when left
    /// out.
    #[serde(default)]
    pub comments: Option<bool>,
    /// Line numbers on or off whatever the setup says; the setup's when
    /// left out.
    #[serde(default)]
    pub line_numbers: Option<bool>,
    pub line_number_start: u32,
    pub line_number_step: u32,
    pub numbers: NumberFormat,
    // A tool table, probing, one work zero and notices by the units
    // (mitcad#2880, MillenniumOS and Estlcam). Left out of the file when
    // not used, so that the copies of the other dialects stay as they were
    // written.
    /// Written once per tool of the program where a header line is
    /// `{tool_table}`: `{tool}`, `{name}`, `{name_q}`, `{length}`,
    /// `{diameter}`, `{radius}`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_table: Vec<String>,
    /// Probing the work zero, written where a header line is `{probe}`
    /// when the setup asks for it: `{work_offset}`, `{work_offset_number}`
    /// (1 for G54). Empty: the post has no command for it, and a setup
    /// that asks for it is refused.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub probe: Vec<String>,
    /// The controller has one work zero, set in it: a setup with another
    /// work offset than G54 is refused.
    #[serde(default, skip_serializing_if = "is_false")]
    pub one_work_zero: bool,
    /// Notices before the header in a program in millimeters, written
    /// even with comments off (the units the controller must be set to):
    /// each the text of a comment line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notices_mm: Vec<String>,
    /// The same in a program in inches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notices_inch: Vec<String>,
    /// The next tool selected ahead of its change (mitcad#3014), after a
    /// change by the controller's changer and its tool length offset, unless
    /// the setup says otherwise: `{tool}`, `{name}`, `{name_q}`, `{length}`,
    /// `{diameter}` of the next tool. Empty (a copy saved before it, and the
    /// copies of the dialects that have none): the post has no command for
    /// it, and a setup that asks for it is refused.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub preload: Vec<String>,
    /// The move up before the first tool change, in machine coordinates
    /// (`G53 G0 Z0`; `{change_z}` is the machine's Tool Change Height, which
    /// only a line that starts with G53 may name). Empty (a copy saved before it, and the copies of the dialects
    /// that have none): up to the safe height in the work offset. A G53 move
    /// is also written before every later tool change and at the end, and
    /// after such a change the tool moves across first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub first_retract: Vec<String>,
    // No first move up, and the first tool's clearance (mitcad#4319).
    /// The first move up disabled: no move at all before the first tool
    /// change, not even to the safe height (the controller's change or the
    /// length offset brings the tool up). Kept apart from empty
    /// `first_retract` lines, which go up to the safe height; a post with
    /// both is refused. Left out of the file when off.
    #[serde(default, skip_serializing_if = "is_false")]
    pub first_retract_disabled: bool,
    /// The height (mm, in the work offset) the tool length offset takes
    /// the tool to, written in its lines as `{clearance}` (`G43 H{tool}
    /// Z{clearance}`). After the first tool's length offset the program
    /// then goes across to the first operation's entry at this height and
    /// down there, with no move to the safe height between; later tool
    /// changes go up to the safe height as before. None (left out of the
    /// file): no such value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_clearance: Option<f64>,
    // What the controller does not take (mitcad#6457, RichAuto DSP). Left
    // out of the file when off.
    /// Programs in millimeters only: a program in inches is refused.
    #[serde(default, skip_serializing_if = "is_false")]
    pub millimeters_only: bool,
    /// No stop for a tool change by hand: a program that needs one after
    /// its start is refused.
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_manual_change: bool,
    /// Arcs that move Z too (a helix) as short lines within the arc
    /// tolerance; the others stay arcs.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flat_arcs: bool,
    // One tool per program, back to the work zero (mitcad#8002, the copy of
    // the TwoTrees TTC6050's). Left out of the file when off.
    /// No tool changer: a machine with one is refused.
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_tool_changer: bool,
    /// No dwell: none for the spindle's spin-up, whatever `dwell` says, and
    /// a program with an operation that waits is refused.
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_dwell: bool,
    /// The program ends above the work zero's X0 Y0 at the safe height,
    /// before its `program_end` lines; a machine with a park position is
    /// refused.
    #[serde(default, skip_serializing_if = "is_false")]
    pub work_zero_end: bool,
    // Tapping, and what Centroid CNC12 takes of dwells and length offsets.
    // Left out of the file when not used.
    /// The tapping cycles in MitCad's words where `tapping` has no lines:
    /// `G84` and, left-hand, `G74`, a rigid tap with the thread's pitch in
    /// `Q` on every hole's line. Read and not written by a new copy, which
    /// has the lines.
    #[serde(default, skip_serializing_if = "is_false")]
    pub tapping_cycles: bool,
    /// The shortest and the longest dwell in seconds: a program that waits
    /// shorter or longer is refused. None: not checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dwell_limits: Option<[f64; 2]>,
    /// The tool length offset takes `tool_numbers` only, also after a change
    /// that the program's own rack lines made.
    #[serde(default, skip_serializing_if = "is_false")]
    pub offset_in_tool_numbers: bool,
    /// A pattern's copy in a work offset of its own: its `G54` to `G59` is
    /// written between the operations. Off (a copy saved before it): such a
    /// program is refused.
    #[serde(default, skip_serializing_if = "is_false")]
    pub work_offset_per_copy: bool,
    // The cycles' and the operations' own lines (GitHub #1977). Left out of
    // the file when not used.
    /// The drilling cycles' lines. None (a post saved before them): MitCad's
    /// words for the cycles `canned_cycles` writes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drilling: Option<DrillLines>,
    /// The tapping cycles' lines, before `tapping_cycles`. Modal posts write
    /// them as their drilling cycles, the others a whole line per hole.
    #[serde(default, skip_serializing_if = "TapLines::is_none")]
    pub tapping: TapLines,
    /// Before an operation's first move, after its tool change, spindle and
    /// coolant: `{operation}` (its name), `{operation_q}`, `{rpm}` and a tool
    /// change's values. They may not move the tool in X, Y or Z.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub operation_start: Vec<String>,
    /// After an operation's last move, with the same values.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub operation_end: Vec<String>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Whether a header line stands for the tool table or the probing.
fn is_block_line(line: &str) -> bool {
    matches!(line.trim(), TOOL_TABLE_LINE | PROBE_LINE)
}

/// A header line that stands for a block of lines: the tool table or the
/// probing of the work zero.
const TOOL_TABLE_LINE: &str = "{tool_table}";
const PROBE_LINE: &str = "{probe}";

impl MillTemplate {
    /// What is wrong with it, in words.
    pub fn validate(&self) -> Result<(), String> {
        let ext = &self.extension;
        if ext.is_empty() || ext.len() > 8 || !ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(
                "The post's file extension is 1 to 8 letters or digits, without the dot."
                    .to_owned(),
            );
        }
        if let Some([from, to]) = self.tool_numbers
            && from > to
        {
            return Err(
                "The post's tool numbers must run from the lowest to the highest.".to_owned(),
            );
        }
        check_lines(&self.start, NONE, "start")?;
        check_lines(&self.first_retract, RISE, "first move up")?;
        // A machine height, which only a move in machine coordinates goes to.
        if self.first_retract.iter().any(|l| {
            !is_machine_move(l) && placeholders(l).is_ok_and(|names| names.contains(&"change_z"))
        }) {
            return Err(
                "The post's first move up names {change_z}, a height in machine coordinates: \
                 start that line with G53."
                    .to_owned(),
            );
        }
        if let Some([least, most]) = self.dwell_limits
            && !(least.is_finite() && most.is_finite() && least >= 0.0 && least <= most)
        {
            return Err(
                "The post's dwell limits must run from the shortest to the longest, in seconds."
                    .to_owned(),
            );
        }
        // The tool table's and the probing's places stand alone on their
        // lines; elsewhere they are values the header does not have.
        let header: Vec<String> = self
            .header
            .iter()
            .filter(|l| !is_block_line(l))
            .cloned()
            .collect();
        check_lines(&header, JOB, "header")?;
        if self.header.len() > super::MAX_LINES {
            return Err(format!(
                "The post's header has more than {} lines.",
                super::MAX_LINES
            ));
        }
        check_lines(&self.tool_table, TABLE, "tool table")?;
        check_lines(&self.probe, PROBE, "probing of the work zero")?;
        let has = |marker: &str| self.header.iter().any(|l| l.trim() == marker);
        if !self.tool_table.is_empty() && !has(TOOL_TABLE_LINE) {
            return Err(
                "The post's tool table is written where a line of its header is {tool_table}: \
                 add that line to the header."
                    .to_owned(),
            );
        }
        if !self.probe.is_empty() && !has(PROBE_LINE) {
            return Err(
                "The post's probing of the work zero is written where a line of its header is \
                 {probe}: add that line to the header."
                    .to_owned(),
            );
        }
        for line in self.notices_mm.iter().chain(&self.notices_inch) {
            check_line(line, NONE, "notices")?;
        }
        if self.notices_mm.len().max(self.notices_inch.len()) > super::MAX_LINES {
            return Err(format!(
                "The post's notices have more than {} lines.",
                super::MAX_LINES
            ));
        }
        check_lines(&self.tool_change, TOOL, "tool change")?;
        check_lines(&self.manual_first, TOOL, "first manual tool")?;
        check_lines(&self.manual_change, TOOL, "manual tool change")?;
        // The first move up disabled, and the clearance named where the
        // length offset goes to it (mitcad#4319).
        if self.first_retract_disabled && !self.first_retract.is_empty() {
            return Err(
                "The post's first move up is disabled but has lines: clear its lines or turn \
                 Disabled off."
                    .to_owned(),
            );
        }
        let length_values = if self.offset_clearance.is_some() {
            LENGTH_CLEARANCE
        } else {
            LENGTH
        };
        check_lines(&self.length_offset, length_values, "tool length offset")?;
        if let Some(z) = self.offset_clearance {
            if !z.is_finite() {
                return Err("The post's length offset height must be a number.".to_owned());
            }
            let goes_there = self.length_offset.iter().any(|l| {
                comment_text(l.trim()).is_none()
                    && placeholders(l).is_ok_and(|names| names.contains(&"clearance"))
            });
            if !goes_there {
                return Err(
                    "The post's length offset height is where its tool length offset takes the \
                     tool: name {clearance} in a code line of the tool length offset."
                        .to_owned(),
                );
            }
        }
        // The cycles' and the operations' own lines.
        let bottom: &[&str] = &["z"];
        let feed: &[&str] = &["feed"];
        if let Some(d) = &self.drilling {
            let dwell: &[&[&str]] = &[bottom, feed, &["dwell"]];
            let peck: &[&[&str]] = &[bottom, feed, &["peck"]];
            check_cycle(&d.drill, DRILL, &[bottom, feed], "drilling cycle")?;
            check_cycle(&d.dwell, DRILL_DWELL, dwell, "drilling cycle with a dwell")?;
            check_cycle(&d.peck, DRILL_PECK, peck, "peck drilling cycle")?;
            check_cycle(&d.chip_break, DRILL_PECK, peck, "chip breaking cycle")?;
            check_cycle(&d.ream, DRILL, &[bottom, feed], "reaming cycle")?;
            check_cycle(&d.bore, DRILL_DWELL, dwell, "boring cycle")?;
        }
        let tap: &[&[&str]] = &[&["depth"], &["feed", "pitch"]];
        for (lines, part) in [
            (&self.tapping.right, "right-hand tapping"),
            (&self.tapping.left, "left-hand tapping"),
            (&self.tapping.rigid_right, "rigid right-hand tapping"),
            (&self.tapping.rigid_left, "rigid left-hand tapping"),
        ] {
            check_cycle(lines, TAP, tap, part)?;
            if lines
                .iter()
                .flat_map(|l| code_words(l))
                .any(|w| w.contains("{dwell}") && !is_dwell_alone(w))
            {
                return Err(format!(
                    "A line of the post's {part} joins {{dwell}} to another value or code: write \
                     it as a word of its own (P{{dwell}}), which is left out where the tapping \
                     does not wait."
                ));
            }
        }
        if self.tapping.synchronised
            && !(self.tapping.rigid_right.is_empty() && self.tapping.rigid_left.is_empty())
        {
            return Err(
                "The post taps rigid with G33.1 but has lines for rigid tapping: clear its lines \
                 or turn G33.1 off."
                    .to_owned(),
            );
        }
        for (lines, part) in [
            (&self.operation_start, "operation start"),
            (&self.operation_end, "operation end"),
        ] {
            check_lines(lines, OPERATION, part)?;
            if lines.iter().any(|l| moves_the_tool(l)) {
                return Err(format!(
                    "A line of the post's {part} moves the tool (X, Y, Z, G28, G30 or G53). MitCad \
                     does not know where it would leave the tool: these lines may not move it."
                ));
            }
        }
        check_lines(&self.preload, TOOL, "next tool")?;
        check_lines(&self.pause, MESSAGE, "pause")?;
        for line in self.spindle_cw.iter().chain(&self.spindle_ccw) {
            check_line(line, RPM, "spindle start")?;
        }
        check_lines(&self.spindle_off, NONE, "spindle stop")?;
        for line in std::iter::once(&self.coolant_off)
            .chain(&self.flood)
            .chain(&self.mist)
            .chain(&self.air)
        {
            check_line(line, NONE, "coolant")?;
        }
        if let Some(line) = &self.dwell {
            check_line(line, SECONDS, "dwell")?;
        }
        check_lines(&self.park, AT, "park")?;
        check_lines(&self.program_end, END, "program end")?;
        check_lines(&self.footer, NONE, "footer")?;
        if let MillChange::Machine { at } = self.change_position
            && at.iter().any(|v| !v.is_finite())
        {
            return Err("The post's tool change position must be numbers.".to_owned());
        }
        if !(1..=1000).contains(&self.line_number_step) || self.line_number_start > 99_990 {
            return Err(
                "The post's line numbers start at most at 99990 and go up by 1 to 1000.".to_owned(),
            );
        }
        let n = &self.numbers;
        if [n.length_mm, n.length_inch, n.feed_mm, n.feed_inch]
            .iter()
            .any(|d| *d > 6)
        {
            return Err("The post's numbers have at most 6 decimals.".to_owned());
        }
        if self.comment_style == CommentMark::Semicolon
            && self
                .all_lines()
                .any(|l| comment_text(l.trim()).is_none() && l.contains(';'))
        {
            return Err(
                "A code line of the post has a semicolon, which starts a comment in its style."
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// The post with what the editor shows of it filled in: one saved before
    /// the cycles had lines of their own gets the words it writes them with.
    /// It writes what it wrote, but for the taps of `tapping_cycles` on a
    /// post without modal drilling cycles: a whole line per hole in place of
    /// one modal cycle, the same motion.
    pub(super) fn completed(mut self) -> Self {
        if self.drilling.is_none() {
            let mut shared = DrillLines::shared();
            if self.canned_cycles == CycleMark::PerHole {
                // Written out as moves on such a controller.
                shared.dwell.clear();
            }
            self.drilling = Some(shared);
        }
        if std::mem::take(&mut self.tapping_cycles) {
            let shared = TapLines::with_rigid_pitch();
            let own = &mut self.tapping;
            let rigid = !own.synchronised;
            for (mine, theirs, wanted) in [
                (&mut own.right, shared.right, true),
                (&mut own.left, shared.left, true),
                (&mut own.rigid_right, shared.rigid_right, rigid),
                (&mut own.rigid_left, shared.rigid_left, rigid),
            ] {
                if wanted && mine.is_empty() {
                    *mine = theirs;
                }
            }
        }
        self
    }

    fn all_lines(&self) -> impl Iterator<Item = &String> {
        self.start
            .iter()
            .chain(&self.header)
            .chain(&self.tool_change)
            .chain(&self.manual_first)
            .chain(&self.manual_change)
            .chain(&self.length_offset)
            .chain(&self.preload)
            .chain(&self.pause)
            .chain(&self.spindle_cw)
            .chain(&self.spindle_ccw)
            .chain(&self.spindle_off)
            .chain(std::iter::once(&self.coolant_off))
            .chain(&self.flood)
            .chain(&self.mist)
            .chain(&self.air)
            .chain(&self.dwell)
            .chain(&self.park)
            .chain(&self.program_end)
            .chain(&self.footer)
            .chain(&self.tool_table)
            .chain(&self.probe)
            .chain(self.drilling.iter().flat_map(DrillLines::all))
            .chain(self.tapping.all())
            .chain(&self.operation_start)
            .chain(&self.operation_end)
    }

    /// The setup's post settings as this post writes them: its own
    /// comments and line numbers where it has them.
    pub fn settings(&self, settings: &PostSettings) -> PostSettings {
        let mut s = settings.clone();
        if let Some(on) = self.comments {
            s.comments = on;
        }
        if let Some(on) = self.line_numbers {
            s.line_numbers = on;
        }
        s
    }
}

/// A program as a milling post of the user's own writes it.
pub fn post_milling(
    program: &Program,
    post: &MillTemplate,
    settings: &PostSettings,
    machine: Option<&Machine>,
) -> Result<String, CamError> {
    post.validate().map_err(CamError::new)?;
    let settings = post.settings(settings);
    crate::post::post(program, &MillPost(post), &settings, machine)
}

/// [`post_milling`] with the lines of its moves and tool changes, as
/// [`crate::post::post_with_lines`] gives them (for the checks that read
/// the program back). `base` is the dialect the post was copied from
/// ([`super::MyPost::base`]): what T alone does on its controller holds for
/// the copy, whatever its lines say; for any other base, the post's own
/// tool change says it.
pub fn post_milling_with_lines(
    program: &Program,
    post: &MillTemplate,
    base: &str,
    settings: &PostSettings,
    machine: Option<&Machine>,
) -> Result<Posted, CamError> {
    post.validate().map_err(CamError::new)?;
    let settings = post.settings(settings);
    let mut posted = crate::post::post_with_lines(program, &MillPost(post), &settings, machine)?;
    if let Some(word) = dialect(base).map(|d| d.tool_word())
        && word != ToolWord::Names
    {
        posted.tool_word = word;
    }
    Ok(posted)
}

/// A line of a post without its comments, a number in the place of each
/// value in braces.
fn with_numbers(line: &str) -> String {
    let line = strip_comments(line);
    let mut s = String::new();
    let mut rest = line.as_str();
    while let Some((before, (_, after))) = rest
        .split_once('{')
        .and_then(|(before, r)| Some((before, r.split_once('}')?)))
    {
        s.push_str(before);
        s.push('1');
        rest = after;
    }
    s.push_str(rest);
    s
}

/// What a line may name in braces, as far as it is known where it is
/// written.
#[derive(Clone, Copy, Default)]
struct Values<'a> {
    program: Option<&'a Program>,
    tolerance: Option<f64>,
    tool: Option<&'a Tool>,
    message: Option<&'a str>,
    rpm: Option<f64>,
    seconds: Option<f64>,
    at: Option<P3>,
    /// The length offset's height (mitcad#4319).
    clearance: Option<f64>,
    /// The machine's Tool Change Height (machine Z).
    change_z: Option<f64>,
    /// The operation's name.
    operation: Option<&'a str>,
}

fn missing() -> CamError {
    CamError::new("A line of this post names a value in braces that its part does not have.")
}

/// A line's values filled in; in code (`code`), names cleaned as the
/// controller reads them.
fn fill(line: &str, v: &Values, out: &Output, code: bool) -> Result<String, CamError> {
    // The braces are checked when the post is.
    placeholders(line).map_err(CamError::new)?;
    let text_of = |s: &str| if code { out.clean(s) } else { s.to_owned() };
    let mut s = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('{') {
        s.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let close = after.find('}').ok_or_else(missing)?;
        let tool = v.tool.ok_or_else(missing);
        let value = match &after[..close] {
            "units" => out.units_code().to_owned(),
            "work_offset" => {
                let program = v.program.ok_or_else(missing)?;
                format!("G{}", 53 + u32::from(program.work_offset))
            }
            "arc_tolerance" => out.len(v.tolerance.ok_or_else(missing)?),
            "program" => text_of(&v.program.ok_or_else(missing)?.name),
            "tool" => tool?.number.to_string(),
            "name" => text_of(&tool?.name),
            "name_q" => quote_escaped(&tool?.name),
            "length" => out.len(tool?.length),
            "diameter" => out.len(tool?.diameter),
            "radius" => out.len(tool?.radius()),
            "work_offset_number" => v.program.ok_or_else(missing)?.work_offset.to_string(),
            "operation" => text_of(v.operation.ok_or_else(missing)?),
            "operation_q" => quote_escaped(v.operation.ok_or_else(missing)?),
            "message" => text_of(v.message.ok_or_else(missing)?),
            "message_q" => quote_escaped(v.message.ok_or_else(missing)?),
            "rpm" => out.rpm(v.rpm.ok_or_else(missing)?),
            "seconds" => out.seconds(v.seconds.ok_or_else(missing)?),
            "milliseconds" => out.milliseconds(v.seconds.ok_or_else(missing)?),
            "x" => out.len(v.at.ok_or_else(missing)?[0]),
            "y" => out.len(v.at.ok_or_else(missing)?[1]),
            "z" => out.len(v.at.ok_or_else(missing)?[2]),
            "clearance" => out.len(v.clearance.ok_or_else(missing)?),
            "change_z" => out.len(v.change_z.ok_or_else(missing)?),
            _ => {
                return Err(CamError::new(
                    "A line of this post names a value it does not know in braces.",
                ));
            }
        };
        s.push_str(&value);
        rest = &after[close + 1..];
    }
    s.push_str(rest);
    Ok(s)
}

/// Writes a line of the post.
fn emit(out: &mut Output, line: &str, v: &Values) -> Result<(), CamError> {
    let line = line.trim();
    if line.is_empty() {
        return Ok(());
    }
    if line == "%" {
        out.raw("%");
        return Ok(());
    }
    if let Some(inner) = comment_text(line) {
        let text = fill(inner, v, out, false)?;
        out.comment(&text);
        return Ok(());
    }
    let mut text = fill(line, v, out, true)?;
    if !out.comments_on() {
        text = strip_comments(&text);
    }
    if !text.is_empty() {
        out.line(text);
    }
    Ok(())
}

fn emit_all(out: &mut Output, lines: &[String], v: &Values) -> Result<(), CamError> {
    for line in lines {
        emit(out, line, v)?;
    }
    Ok(())
}

/// Lines as the text of their cycle: without any the post has no such cycle.
fn own(lines: &[String]) -> CycleText<'_> {
    if lines.is_empty() {
        CycleText::Missing
    } else {
        CycleText::Lines(lines)
    }
}

/// An operation's own lines: they do not move the tool (checked with the
/// post), but after code of the user's own the next move writes all its
/// words again.
fn operation_lines(out: &mut Output, lines: &[String], op: &ProgramOp) -> Result<(), CamError> {
    let v = Values {
        tool: Some(&op.tool),
        operation: Some(&op.name),
        rpm: Some(op.spindle_rpm),
        ..Values::default()
    };
    emit_all(out, lines, &v)?;
    if lines
        .iter()
        .any(|l| !l.trim().is_empty() && comment_text(l.trim()).is_none())
    {
        out.forget_words();
    }
    Ok(())
}

/// The dialect a [`MillTemplate`] writes as.
pub(crate) struct MillPost<'a>(pub &'a MillTemplate);

impl MillPost<'_> {
    fn check_number(&self, tool: &Tool) -> Result<(), CamError> {
        if let Some([from, to]) = self.0.tool_numbers
            && !(from..=to).contains(&tool.number)
        {
            return Err(CamError::new(format!(
                "This post takes tool numbers from {from} to {to}: give the tool another number."
            )));
        }
        Ok(())
    }
    fn change_position(&self, out: &mut Output) {
        match self.0.change_position {
            MillChange::None => {}
            MillChange::G28 => out.line("G28"),
            MillChange::G30 => out.line("G30"),
            MillChange::Machine { at } => {
                out.line(format!("G53 G0 Z{}", out.len(at[2])));
                out.line(format!("G53 G0 X{} Y{}", out.len(at[0]), out.len(at[1])));
            }
        }
        if self.0.change_position != MillChange::None {
            out.forget_position();
        }
    }
}

impl PostProcessor for MillPost<'_> {
    fn id(&self) -> &'static str {
        "my_post"
    }
    fn label(&self) -> &'static str {
        "This post"
    }
    fn comment_style(&self) -> CommentStyle {
        match self.0.comment_style {
            CommentMark::Parentheses => CommentStyle::Parentheses,
            CommentMark::Semicolon => CommentStyle::Semicolon,
        }
    }
    fn stream_commands(&self) -> &'static str {
        if self.0.realtime_commands { "?~!" } else { "" }
    }
    fn supports_arcs(&self) -> bool {
        self.0.arcs
    }
    fn full_circles(&self) -> bool {
        self.0.full_circles
    }
    fn tool_length_offset(&self) -> bool {
        self.0.tool_length_offset
    }
    fn canned_cycles(&self) -> CycleStyle {
        match self.0.canned_cycles {
            CycleMark::None => CycleStyle::None,
            CycleMark::Modal => CycleStyle::Modal,
            CycleMark::PerHole => CycleStyle::PerHole,
        }
    }
    fn start(&self, out: &mut Output) {
        // The start names no values (checked with the post).
        let _ = emit_all(out, &self.0.start, &Values::default());
    }
    fn probes_work_zero(&self) -> bool {
        !self.0.probe.is_empty()
    }
    fn header(&self, out: &mut Output, job: &Job) -> Result<(), CamError> {
        if self.0.one_work_zero && job.program.work_offset != 1 {
            return Err(CamError::new(
                "This post has one work zero, set in its controller; choose G54 as the setup's \
                 work offset.",
            ));
        }
        // The units the controller must be set to, comments or not.
        let notices = if out.units_code() == "G20" {
            &self.0.notices_inch
        } else {
            &self.0.notices_mm
        };
        for line in notices {
            let line = line.trim();
            if !line.is_empty() {
                out.notice(comment_text(line).unwrap_or(line));
            }
        }
        let v = Values {
            program: Some(job.program),
            tolerance: Some(job.settings.arc_tolerance),
            ..Values::default()
        };
        for line in &self.0.header {
            match line.trim() {
                TOOL_TABLE_LINE => {
                    for tool in job.program.tools() {
                        let v = Values {
                            program: Some(job.program),
                            tool: Some(tool),
                            ..Values::default()
                        };
                        emit_all(out, &self.0.tool_table, &v)?;
                    }
                }
                PROBE_LINE => {
                    if job.settings.probe_work_zero {
                        emit_all(out, &self.0.probe, &v)?;
                    }
                }
                _ => emit(out, line, &v)?,
            }
        }
        Ok(())
    }
    fn footer(&self, out: &mut Output, job: &Job) {
        let v = Values {
            program: Some(job.program),
            ..Values::default()
        };
        let _ = emit_all(out, &self.0.program_end, &v);
        let _ = emit_all(out, &self.0.footer, &v);
    }
    fn tool_change(&self, out: &mut Output, change: &ToolChange) -> Result<(), CamError> {
        let tool = change.tool;
        self.check_number(tool)?;
        let lines = match (change.manual, change.first) {
            (false, _) => &self.0.tool_change,
            (true, true) => &self.0.manual_first,
            (true, false) => &self.0.manual_change,
        };
        if !(change.manual && change.first) {
            self.change_position(out);
        }
        let v = Values {
            tool: Some(tool),
            ..Values::default()
        };
        emit_all(out, lines, &v)
    }
    fn length_offset(&self, out: &mut Output, tool: &Tool) -> Result<(), CamError> {
        if self.0.offset_in_tool_numbers {
            self.check_number(tool)?;
        }
        let v = Values {
            tool: Some(tool),
            clearance: self.0.offset_clearance,
            ..Values::default()
        };
        emit_all(out, &self.0.length_offset, &v)
    }
    fn length_offset_height(&self) -> Option<f64> {
        self.0.offset_clearance
    }
    fn takes_inches(&self) -> bool {
        !self.0.millimeters_only
    }

    /// None too where the controller has one work zero.
    fn work_offset_change(&self, n: u8) -> Option<String> {
        (self.0.work_offset_per_copy && !self.0.one_work_zero)
            .then(|| format!("G{}", 53 + u32::from(n)))
    }
    fn stops_for_operator(&self) -> bool {
        !self.0.no_manual_change
    }
    fn helical_arcs(&self) -> bool {
        !self.0.flat_arcs
    }
    fn takes_tool_changers(&self) -> bool {
        !self.0.no_tool_changer
    }
    fn takes_dwells(&self) -> bool {
        !self.0.no_dwell
    }
    fn dwell_limits(&self) -> Option<[f64; 2]> {
        self.0.dwell_limits
    }
    fn tapping(&self, rigid: bool) -> Option<Tapping> {
        let t = &self.0.tapping;
        if rigid && t.synchronised {
            return Some(Tapping::Synchronised);
        }
        let has = [CycleKind::Tap, CycleKind::TapLeft]
            .iter()
            .any(|k| !t.of(*k, rigid).is_empty());
        (has || self.0.tapping_cycles).then_some(Tapping::Canned)
    }
    fn cycle_text(&self, kind: CycleKind, rigid: bool) -> CycleText<'_> {
        if kind.taps() {
            return match own(self.0.tapping.of(kind, rigid)) {
                CycleText::Missing if self.0.tapping_cycles => CycleText::Shared,
                text => text,
            };
        }
        let Some(d) = &self.0.drilling else {
            return CycleText::Shared;
        };
        match kind {
            CycleKind::Drill => own(&d.drill),
            CycleKind::Dwell => own(&d.dwell),
            CycleKind::Peck => own(&d.peck),
            CycleKind::ChipBreak => own(&d.chip_break),
            CycleKind::Ream => own(&d.ream),
            CycleKind::BoreDwell => own(&d.bore),
            _ => CycleText::Shared,
        }
    }
    fn cycle_line(&self, line: &str, out: &Output, at: &CycleAt) -> String {
        let c = at.cycle;
        // Only a tapping's dwell may be none: its own word goes, and what is
        // written together with it stays.
        let line: String = code_words(line)
            .into_iter()
            .map(|w| match w.contains("{dwell}") && c.dwell <= 0.0 {
                true if w.ends_with(' ') => " ",
                true => "",
                false => w,
            })
            .collect();
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        [
            ("{x}", out.len(at.hole[0])),
            ("{y}", out.len(at.hole[1])),
            ("{z}", out.len(c.bottom)),
            ("{depth}", out.len(c.bottom)),
            ("{retract}", out.len(c.retract)),
            ("{peck}", out.len(c.peck)),
            ("{pitch}", out.pitch(c.pitch)),
            ("{dwell}", self.cycle_dwell(out, c.dwell)),
            ("{feed}", out.feed(c.feed)),
            ("{rpm}", out.rpm(at.rpm)),
        ]
        .iter()
        .fold(line, |line, (name, value)| line.replace(name, value))
    }
    /// As the post's drilling cycles; a post without any writes a whole line
    /// per hole, which every controller with a tapping cycle takes. A post
    /// with `tapping_cycles` writes them modal, as it did before its lines.
    fn tapping_style(&self) -> CycleStyle {
        match self.0.canned_cycles {
            CycleMark::Modal => CycleStyle::Modal,
            _ if self.0.tapping_cycles => CycleStyle::Modal,
            _ => CycleStyle::PerHole,
        }
    }
    fn operation_start(&self, out: &mut Output, op: &ProgramOp) -> Result<(), CamError> {
        operation_lines(out, &self.0.operation_start, op)
    }
    fn operation_end(&self, out: &mut Output, op: &ProgramOp) -> Result<(), CamError> {
        operation_lines(out, &self.0.operation_end, op)
    }
    fn rigid_tap_pitch(&self) -> bool {
        self.0.tapping_cycles
    }
    fn ends_at_work_zero(&self) -> bool {
        self.0.work_zero_end
    }
    /// A post whose tool change is a T word without M6 is for a controller
    /// that changes the tool on it.
    fn tool_word(&self) -> ToolWord {
        let lines: Vec<String> = self.0.tool_change.iter().map(|l| with_numbers(l)).collect();
        if change_by_t_alone(&lines) {
            ToolWord::Changes
        } else {
            ToolWord::Names
        }
    }
    fn retract_before_first_tool(&self, out: &mut Output, safe_z: f64) {
        if self.0.first_retract_disabled {
            // Disabled (mitcad#4319): no move before the first change.
            return;
        }
        if self.0.first_retract.is_empty() {
            out.rapid_z(safe_z);
        } else {
            // It names no values (checked with the post).
            let _ = emit_all(out, &self.0.first_retract, &Values::default());
            out.forget_position();
        }
    }
    /// A first move up in machine coordinates (G53, as the copies of
    /// LinuxCNC and Mach): written before every tool change and at the
    /// end too, as the built-in posts do; its own lines, which go to the
    /// machine's tool change Z where they name `{change_z}` (the copy of
    /// Centroid CNC12) and else to the height they give.
    fn rises_in_machine_coordinates(&self) -> bool {
        self.0.first_retract.iter().any(|l| is_machine_move(l))
    }
    fn rise(&self, out: &mut Output, z: f64) {
        let v = Values {
            change_z: Some(z),
            ..Values::default()
        };
        let _ = emit_all(out, &self.0.first_retract, &v);
        out.forget_position();
    }
    fn keeps_length_offset(&self) -> bool {
        !self.0.first_retract.is_empty() && !self.0.header.iter().any(|l| l.contains("G49"))
    }
    fn preloads_next_tool(&self) -> bool {
        !self.0.preload.is_empty()
    }
    fn preload(&self, out: &mut Output, tool: &Tool) -> Result<(), CamError> {
        let v = Values {
            tool: Some(tool),
            ..Values::default()
        };
        emit_all(out, &self.0.preload, &v)
    }
    fn pause(&self, out: &mut Output, message: &str) {
        let v = Values {
            message: Some(message),
            ..Values::default()
        };
        let _ = emit_all(out, &self.0.pause, &v);
    }
    fn spindle_on(
        &self,
        out: &mut Output,
        rpm: f64,
        direction: SpindleDirection,
    ) -> Result<(), CamError> {
        // A whole refusal per case (mitcad#4798).
        let (line, refusal) = match direction {
            SpindleDirection::Cw => (
                &self.0.spindle_cw,
                "This post has no command for a clockwise spindle.",
            ),
            SpindleDirection::Ccw => (
                &self.0.spindle_ccw,
                "This post has no command for a counter-clockwise spindle.",
            ),
        };
        let line = line.as_ref().ok_or_else(|| CamError::new(refusal))?;
        let v = Values {
            rpm: Some(rpm),
            ..Values::default()
        };
        emit(out, line, &v)
    }
    fn spindle_waits(&self) -> bool {
        self.0.spindle_waits
    }
    fn spindle_off(&self, out: &mut Output) {
        let _ = emit_all(out, &self.0.spindle_off, &Values::default());
    }
    fn coolant(&self, out: &mut Output, coolant: Coolant) -> Result<(), CamError> {
        // A whole refusal per case (mitcad#4798); off always has a line.
        let (line, refusal) = match coolant {
            Coolant::Off => (Some(&self.0.coolant_off), ""),
            Coolant::Flood => (
                self.0.flood.as_ref(),
                "This post has no command for flood coolant.",
            ),
            Coolant::Mist => (
                self.0.mist.as_ref(),
                "This post has no command for mist coolant.",
            ),
            Coolant::Air => (
                self.0.air.as_ref(),
                "This post has no command for air blast.",
            ),
        };
        let line = line.ok_or_else(|| CamError::new(refusal))?;
        emit(out, line, &Values::default())
    }
    fn dwell(&self, out: &mut Output, seconds: f64) {
        if let Some(line) = &self.0.dwell {
            let v = Values {
                seconds: Some(seconds),
                ..Values::default()
            };
            let _ = emit(out, line, &v);
        }
    }
    /// A drilling cycle's dwell (`G82 P`) in the unit of the post's dwell:
    /// milliseconds where its line names `{milliseconds}` (MASSO,
    /// mitcad#5414), else seconds.
    fn cycle_dwell(&self, out: &Output, seconds: f64) -> String {
        let in_milliseconds =
            self.0.dwell.as_deref().is_some_and(|l| {
                placeholders(l).is_ok_and(|names| names.contains(&"milliseconds"))
            });
        if in_milliseconds {
            out.milliseconds(seconds)
        } else {
            out.seconds(seconds)
        }
    }
    fn park(&self, out: &mut Output, at: P3) {
        if self.0.park.is_empty() {
            return;
        }
        let v = Values {
            at: Some(at),
            ..Values::default()
        };
        let _ = emit_all(out, &self.0.park, &v);
        out.forget_position();
    }
    fn number_format(&self) -> NumberFormat {
        self.0.numbers
    }
    fn line_numbering(&self) -> (u32, u32) {
        (self.0.line_number_start, self.0.line_number_step)
    }
}

fn lines(list: &[&str]) -> Vec<String> {
    list.iter().map(|l| (*l).to_owned()).collect()
}

/// The id of the post that is no controller's own, to start from
/// ([`super::MyPost::from_builtin`]).
pub const GENERIC: &str = "generic";
/// Its name.
pub const GENERIC_LABEL: &str = "Generic G-code";

/// What every built-in milling dialect writes unless it writes its own
/// (the [`PostProcessor`] trait's defaults).
fn defaults() -> MillTemplate {
    MillTemplate {
        extension: "nc".to_owned(),
        comment_style: CommentMark::Parentheses,
        realtime_commands: false,
        arcs: true,
        full_circles: true,
        canned_cycles: CycleMark::None,
        tool_length_offset: false,
        tool_numbers: None,
        start: Vec::new(),
        header: lines(&["G90 G94 G17", "{units}", "{work_offset}"]),
        tool_change: lines(&["T{tool} M6"]),
        manual_first: lines(&["T{tool} M6"]),
        manual_change: lines(&["T{tool} M6"]),
        change_position: MillChange::None,
        length_offset: lines(&["G43 H{tool}"]),
        pause: lines(&["({message})", "M0"]),
        spindle_cw: Some("S{rpm} M3".to_owned()),
        spindle_ccw: Some("S{rpm} M4".to_owned()),
        spindle_off: lines(&["M5"]),
        spindle_waits: false,
        coolant_off: "M9".to_owned(),
        flood: Some("M8".to_owned()),
        mist: Some("M7".to_owned()),
        air: None,
        dwell: Some("G4 P{seconds}".to_owned()),
        park: lines(&["G53 G0 Z{z}", "G53 G0 X{x} Y{y}"]),
        program_end: lines(&["M30"]),
        footer: Vec::new(),
        comments: None,
        line_numbers: None,
        line_number_start: 10,
        line_number_step: 10,
        numbers: NumberFormat::default(),
        tool_table: Vec::new(),
        probe: Vec::new(),
        one_work_zero: false,
        notices_mm: Vec::new(),
        notices_inch: Vec::new(),
        preload: Vec::new(),
        first_retract: Vec::new(),
        first_retract_disabled: false,
        offset_clearance: None,
        millimeters_only: false,
        no_manual_change: false,
        flat_arcs: false,
        no_tool_changer: false,
        no_dwell: false,
        work_zero_end: false,
        tapping_cycles: false,
        dwell_limits: None,
        offset_in_tool_numbers: false,
        work_offset_per_copy: false,
        drilling: Some(DrillLines::shared()),
        tapping: TapLines::default(),
        operation_start: Vec::new(),
        operation_end: Vec::new(),
    }
}

/// A built-in milling dialect (its id) as data, as it writes today; none
/// for a dialect that writes more than a post of the user's own holds and
/// for the lathe dialects. Every milling dialect is copied (MillenniumOS'
/// tool table and probing, Estlcam's single work zero and its notices by
/// the units since mitcad#2880). [`GENERIC`] is what they share.
///
/// The test `every_copy_writes_as_its_dialect` posts programs with both
/// and keeps this table in step with the dialects: a dialect that changes
/// changes here too, and the copies saved before keep what they were.
pub(super) fn template_of(id: &str) -> Option<MillTemplate> {
    let d = defaults();
    if id == GENERIC {
        return Some(d);
    }
    let mach = |extension: &str| MillTemplate {
        extension: extension.to_owned(),
        canned_cycles: CycleMark::Modal,
        tool_length_offset: true,
        header: lines(&["G90 G94 G91.1 G40 G49 G17", "{units}", "{work_offset}"]),
        first_retract: lines(&["G53 G0 Z0"]),
        ..defaults()
    };
    let carvera = |announce: bool| {
        let change = if announce {
            lines(&["(Change to tool {tool}: {name})", "M6 T{tool}"])
        } else {
            lines(&["M6 T{tool}"])
        };
        MillTemplate {
            extension: "cnc".to_owned(),
            tool_numbers: Some([1, if announce { u32::MAX } else { 6 }]),
            header: lines(&["G90 G94", "G17", "{units}", "{work_offset}"]),
            tool_change: change.clone(),
            manual_first: change.clone(),
            manual_change: change,
            length_offset: Vec::new(),
            pause: lines(&["({message})", "M600"]),
            spindle_cw: Some("M3 S{rpm}".to_owned()),
            spindle_ccw: None,
            flood: None,
            mist: None,
            air: Some("M7".to_owned()),
            park: Vec::new(),
            program_end: lines(&["G28", "M30"]),
            ..defaults()
        }
    };
    Some(match id {
        "grbl" => MillTemplate {
            realtime_commands: true,
            manual_first: lines(&["(Tool {tool}: {name})"]),
            manual_change: lines(&["(Change to tool {tool}: {name}, then set its Z zero)", "M0"]),
            length_offset: lines(&["G43.1 Z{length}"]),
            mist: None,
            ..d
        },
        "grblhal" => MillTemplate {
            realtime_commands: true,
            canned_cycles: CycleMark::Modal,
            length_offset: lines(&["G43.1 Z{length}"]),
            ..d
        },
        "mach3" => mach("tap"),
        "mach4" => MillTemplate {
            tapping: TapLines::floating(),
            ..mach("tap")
        },
        "linuxcnc" => MillTemplate {
            extension: "ngc".to_owned(),
            canned_cycles: CycleMark::Modal,
            tool_length_offset: true,
            start: lines(&["%"]),
            header: lines(&[
                "G17 G90 G94 G40 G80",
                "{units}",
                "G64 P{arc_tolerance}",
                "{work_offset}",
            ]),
            program_end: lines(&["M2"]),
            footer: lines(&["%"]),
            // The next tool selected ahead of its change (mitcad#3014).
            preload: lines(&["T{tool}"]),
            drilling: Some(DrillLines {
                ream: lines(&["G85 X{x} Y{y} Z{z} R{retract} F{feed}"]),
                bore: lines(&["G89 X{x} Y{y} Z{z} R{retract} P{dwell} F{feed}"]),
                ..DrillLines::shared()
            }),
            // Rigid by the dialect's own G33.1.
            tapping: TapLines {
                synchronised: true,
                ..TapLines::floating()
            },
            first_retract: lines(&["G53 G0 Z0"]),
            ..d
        },
        "reprapfirmware" => MillTemplate {
            extension: "gcode".to_owned(),
            comment_style: CommentMark::Semicolon,
            header: lines(&["G90", "{units}", "G17", "{work_offset}"]),
            tool_change: lines(&["T{tool}"]),
            manual_first: lines(&["T{tool}"]),
            manual_change: lines(&[
                "M291 P\"Change to tool {tool}: {name_q}\" R\"Tool change\" S2",
                "T{tool}",
            ]),
            length_offset: Vec::new(),
            pause: lines(&["M291 P\"{message_q}\" R\"Tool change\" S2"]),
            spindle_cw: Some("M3 S{rpm}".to_owned()),
            spindle_ccw: Some("M4 S{rpm}".to_owned()),
            dwell: Some("G4 S{seconds}".to_owned()),
            program_end: lines(&["M0"]),
            ..d
        },
        "carvera" => carvera(false),
        "carvera_air" => carvera(true),
        "millenniumos" => MillTemplate {
            extension: "gcode".to_owned(),
            comment_style: CommentMark::Semicolon,
            canned_cycles: CycleMark::PerHole,
            drilling: Some(DrillLines {
                dwell: Vec::new(),
                ..DrillLines::shared()
            }),
            header: lines(&[
                "G90 {units} G94",
                TOOL_TABLE_LINE,
                "G28",
                PROBE_LINE,
                "{work_offset}",
            ]),
            tool_table: lines(&["M4000 P{tool} R{radius} S\"{name_q}\""]),
            probe: lines(&["(Probe the work zero)", "G6600 W{work_offset_number}"]),
            tool_change: lines(&["T{tool}"]),
            manual_first: lines(&["T{tool}"]),
            manual_change: lines(&["T{tool}"]),
            length_offset: Vec::new(),
            pause: lines(&["M291 P\"{message_q}\" R\"Tool change\" S2"]),
            spindle_cw: Some("M3.9 S{rpm}".to_owned()),
            spindle_ccw: None,
            spindle_off: lines(&["M5.9"]),
            spindle_waits: true,
            air: Some("M7.1".to_owned()),
            dwell: Some("G4 S{seconds}".to_owned()),
            park: Vec::new(),
            program_end: lines(&["G27", "M0"]),
            ..d
        },
        "estlcam" => {
            let set = "Set Estlcam to these units before running it.";
            MillTemplate {
                full_circles: false,
                one_work_zero: true,
                notices_mm: lines(&["Units: millimeters, feeds in mm per minute.", set]),
                notices_inch: lines(&["Units: inches, feeds in inches per minute.", set]),
                header: lines(&["{units}"]),
                tool_change: lines(&["(Change to tool {tool}: {name})", "M06"]),
                manual_first: lines(&["(Tool {tool}: {name})"]),
                manual_change: lines(&["(Change to tool {tool}: {name})", "M06"]),
                length_offset: Vec::new(),
                pause: lines(&["({message})", "M00"]),
                spindle_cw: Some("M03 S{rpm}".to_owned()),
                spindle_ccw: None,
                spindle_off: lines(&["M05"]),
                spindle_waits: true,
                coolant_off: "M09".to_owned(),
                flood: Some("M08".to_owned()),
                mist: None,
                air: None,
                dwell: None,
                park: lines(&[
                    "(The machine's park position is not written: Estlcam has no machine \
                     coordinates.)",
                ]),
                program_end: Vec::new(),
                ..d
            }
        }
        // The MASSO G3 controller (mitcad#5414): tools 1 to 100, the length
        // with M6 (no G43), dwells in milliseconds.
        "masso" => MillTemplate {
            canned_cycles: CycleMark::Modal,
            tool_numbers: Some([1, 100]),
            length_offset: Vec::new(),
            dwell: Some("G4 P{milliseconds}".to_owned()),
            ..d
        },
        // RichAuto's DSP hand controllers (mitcad#6457): millimeters only,
        // the change by the T word alone, no stop for the operator.
        "richauto_dsp" => {
            let settings = lines(&[
                "Set the controller's G Code Setup to read F, S, T and",
                "G54, with AbsCntr Off, before running this program.",
            ]);
            MillTemplate {
                extension: "cnc".to_owned(),
                full_circles: false,
                flat_arcs: true,
                millimeters_only: true,
                no_manual_change: true,
                tool_numbers: Some([1, u32::MAX]),
                notices_mm: settings,
                header: lines(&["G90 G17", "{units}", "{work_offset}"]),
                tool_change: lines(&["T{tool}"]),
                manual_first: lines(&["(Tool {tool}: {name})"]),
                manual_change: Vec::new(),
                length_offset: Vec::new(),
                pause: Vec::new(),
                spindle_cw: Some("M03 S{rpm}".to_owned()),
                spindle_ccw: Some("M04 S{rpm}".to_owned()),
                spindle_off: lines(&["M05"]),
                coolant_off: "M09".to_owned(),
                flood: Some("M08".to_owned()),
                mist: None,
                air: None,
                dwell: Some("G04 P{milliseconds}".to_owned()),
                park: lines(&[
                    "(The machine's park position is not written: RichAuto DSP has no move in \
                     machine coordinates.)",
                ]),
                ..d
            }
        }
        // The TwoTrees TTC6050 (mitcad#8002): one tool per program, no
        // dwell, G54 only, back above the work zero at the end.
        "twotrees_ttc6050" => MillTemplate {
            realtime_commands: true,
            one_work_zero: true,
            no_manual_change: true,
            no_tool_changer: true,
            no_dwell: true,
            work_zero_end: true,
            header: lines(&["G17 G90", "{units}", "G54"]),
            tool_change: Vec::new(),
            manual_first: lines(&["(Tool {tool}: {name})"]),
            manual_change: Vec::new(),
            length_offset: lines(&[
                "(No tool length offset: set the Z zero with this tool before the program.)",
            ]),
            pause: Vec::new(),
            spindle_cw: Some("M3 S{rpm}".to_owned()),
            spindle_ccw: None,
            mist: None,
            dwell: None,
            park: Vec::new(),
            ..d
        },
        // Centroid's CNC12 control (GitHub #1976, #2027): up to the
        // machine's own Tool Change Height, and its tapping.
        "centroid" => MillTemplate {
            comment_style: CommentMark::Semicolon,
            canned_cycles: CycleMark::Modal,
            tool_length_offset: true,
            tool_numbers: Some([1, 200]),
            offset_in_tool_numbers: true,
            work_offset_per_copy: true,
            header: lines(&["G90 G94 G17 G40 G49 G80", "{units}", "{work_offset}"]),
            first_retract: lines(&["G53 G0 Z{change_z}"]),
            tapping: TapLines::with_rigid_pitch(),
            dwell_limits: Some([0.01, 327.67]),
            ..d
        },
        _ => return None,
    })
}
