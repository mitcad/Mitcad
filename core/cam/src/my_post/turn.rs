// SPDX-License-Identifier: MIT
//! A turning post of the user's own ([`TurnTemplate`], mitcad#2838): the
//! data a built-in lathe dialect is copied into, and the dialect that
//! writes it ([`TurnPost`], a [`TurningPost`] for the shared driver).
//!
//! The lines follow the milling posts' rules (`super::mill`): values in
//! braces, a line in parentheses a comment, `%` a tape mark; the start's
//! lines are never numbered, and with comments off the comments inside a
//! line are left out (`O{number} ({name})` becomes `O1000`).
//!
//! What the copy does not hold as lines is its control's
//! ([`TurnTemplate::control`]): on a Fanuc control the stock removal (G71),
//! finishing (G70) and threading (G76) cycles, threads as G32 with a modal
//! F, polar (G12.1) and cylindrical (G7.1) interpolation, the drilling
//! cycles G83 and G87 and the sub-spindle; on LinuxCNC every operation as
//! moves, threads as G33 with K. These are this module's own copy of those
//! codes as revision 1 of the posts writes them
//! ([`super::POST_REVISION`]), not the built-in dialects'.

use serde::{Deserialize, Serialize};

use super::{check_line, check_lines, comment_text, placeholders, strip_comments};
use crate::CamError;
use crate::post::{PostSettings, number};
use crate::program::{Coolant, SpindleDirection};
use crate::turning::check::Control;
use crate::turning::post::TurnDigits;
use crate::turning::{
    TurnCycle, TurnOutput, TurnSpindle, TurningPost, TurningProgram, TurningTool,
};

/// How the program goes to the tool change position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnChange {
    /// As the lathe says (its tool change position by G30 or not).
    Machine,
    /// By the controller's own G30 ([`TurnTemplate::change_g30`]).
    G30,
    /// A rapid to the setup's tool change position.
    Rapid,
}

const START: &[&str] = &["number", "name"];
const MODES: &[&str] = &["units", "arc_tolerance"];
const HEADER: &[&str] = &["work_offset"];
const TOOL: &[&str] = &["station", "offset", "station2", "offset2"];
const LIMIT: &[&str] = &["rpm"];
const CSS: &[&str] = &["speed", "limit", "m"];
const RPM: &[&str] = &["rpm", "m"];
const NONE: &[&str] = &[];

/// A turning post of the user's own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TurnTemplate {
    /// The control the program is written for and read back as: its
    /// cycles, live tools, threads and sub-spindle.
    pub control: Control,
    pub extension: String,
    /// The tape mark and the program's number and name: `{number}` (four
    /// digits), `{name}`. Never numbered.
    pub start: Vec<String>,
    /// The modes, in the header and again after manual G-code: `{units}`,
    /// `{arc_tolerance}`.
    pub modes: Vec<String>,
    /// After the modes: `{work_offset}`.
    pub header: Vec<String>,
    /// The tool change block: `{station}`, `{offset}` (the tool's offset
    /// number, its station's when it has none of its own), and the two of
    /// them in two digits, `{station2}`, `{offset2}`.
    pub tool_change: String,
    /// Added to the tool change with the tool length offset; none: never.
    pub length_offset: Option<String>,
    /// In place of `length_offset` for a tool with an offset number of its
    /// own.
    pub length_offset_own: Option<String>,
    /// The tool length offset unless the setup says.
    pub length_offset_default: bool,
    /// How the list of tools at the start names a tool.
    pub tool_words: String,
    /// In place of `tool_words` for a tool with an offset number of its own.
    pub tool_words_own: Option<String>,
    pub change_position: TurnChange,
    /// The block to the tool change position by G30.
    pub change_g30: String,
    /// The spindle's limit before a constant surface speed: `{rpm}`; none
    /// when the speed's block carries it (`{limit}`).
    pub spindle_limit: Option<String>,
    /// A constant surface speed: `{speed}`, `{limit}`, `{m}` (the spindle's
    /// start code).
    pub css: String,
    /// A constant speed: `{rpm}`, `{m}`.
    pub rpm: String,
    pub spindle_cw: String,
    pub spindle_ccw: String,
    pub spindle_off: String,
    pub coolant_off: String,
    pub flood: Option<String>,
    pub mist: Option<String>,
    pub air: Option<String>,
    pub feed_per_minute: String,
    pub feed_per_rev: String,
    pub program_end: Vec<String>,
    pub footer: Vec<String>,
    #[serde(default)]
    pub comments: Option<bool>,
    #[serde(default)]
    pub line_numbers: Option<bool>,
    pub numbers: TurnDigits,
}

impl TurnTemplate {
    /// What is wrong with it, in words.
    pub fn validate(&self) -> Result<(), String> {
        let ext = &self.extension;
        if ext.is_empty() || ext.len() > 8 || !ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(
                "The post's file extension is 1 to 8 letters or digits, without the dot."
                    .to_owned(),
            );
        }
        check_lines(&self.start, START, "start")?;
        check_lines(&self.modes, MODES, "modes")?;
        check_lines(&self.header, HEADER, "header")?;
        for line in std::iter::once(&self.tool_change)
            .chain(&self.length_offset)
            .chain(&self.length_offset_own)
            .chain(std::iter::once(&self.tool_words))
            .chain(&self.tool_words_own)
        {
            check_line(line, TOOL, "tool change")?;
        }
        if self.tool_change.trim().is_empty() {
            return Err("The post's tool change block is empty.".to_owned());
        }
        check_line(&self.change_g30, NONE, "move to the tool change position")?;
        if let Some(line) = &self.spindle_limit {
            check_line(line, LIMIT, "spindle limit")?;
        }
        check_line(&self.css, CSS, "constant surface speed")?;
        check_line(&self.rpm, RPM, "constant speed")?;
        for line in [
            &self.spindle_cw,
            &self.spindle_ccw,
            &self.spindle_off,
            &self.coolant_off,
            &self.feed_per_minute,
            &self.feed_per_rev,
        ]
        .into_iter()
        .chain(&self.flood)
        .chain(&self.mist)
        .chain(&self.air)
        {
            check_line(line, NONE, "spindle, coolant and feed codes")?;
        }
        check_lines(&self.program_end, NONE, "program end")?;
        check_lines(&self.footer, NONE, "footer")?;
        let n = &self.numbers;
        if [n.length_mm, n.length_inch, n.per_rev_mm, n.per_rev_inch]
            .iter()
            .any(|d| *d > 6)
        {
            return Err("The post's numbers have at most 6 decimals.".to_owned());
        }
        Ok(())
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

/// A turning program as a turning post of the user's own writes it.
pub fn post_turning(
    program: &TurningProgram,
    post: &TurnTemplate,
    settings: &PostSettings,
) -> Result<String, CamError> {
    post.validate().map_err(CamError::new)?;
    let settings = post.settings(settings);
    let mut program = program.clone();
    match post.change_position {
        TurnChange::Machine => {}
        TurnChange::G30 => program.change_g30 = true,
        TurnChange::Rapid => program.change_g30 = false,
    }
    crate::turning::turning_post(&program, &TurnPost(post), &settings)
}

/// What a line may name in braces, as far as it is known where it is
/// written.
#[derive(Clone, Copy, Default)]
struct Values<'a> {
    program: Option<&'a TurningProgram>,
    tool: Option<&'a TurningTool>,
    rpm: Option<f64>,
    speed: Option<f64>,
    limit: Option<f64>,
    m: Option<&'a str>,
}

fn missing() -> CamError {
    CamError::new("A line of this post names a value in braces that its part does not have.")
}

fn two_digits(n: u32) -> Result<String, CamError> {
    if (1..=99).contains(&n) {
        Ok(format!("{n:02}"))
    } else {
        Err(CamError::new(
            "The tool's turret station and offset number must each be from 1 to 99 to fit \
             this post's tool change.",
        ))
    }
}

fn fill(line: &str, v: &Values, out: &TurnOutput) -> Result<String, CamError> {
    placeholders(line).map_err(CamError::new)?;
    let mut s = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('{') {
        s.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let close = after.find('}').ok_or_else(missing)?;
        let tool = v.tool.ok_or_else(missing);
        let value = match &after[..close] {
            "number" => format!("{:04}", v.program.ok_or_else(missing)?.number),
            "name" => TurnOutput::clean(&v.program.ok_or_else(missing)?.name),
            "units" => out.units_code().to_owned(),
            "arc_tolerance" => out.len(out.arc_tolerance),
            "work_offset" => format!(
                "G{}",
                53 + u32::from(v.program.ok_or_else(missing)?.work_offset)
            ),
            "station" => tool?.number.to_string(),
            "offset" => tool?.offset_number().to_string(),
            "station2" => two_digits(tool?.number)?,
            "offset2" => two_digits(tool?.offset_number())?,
            "rpm" => number(v.rpm.ok_or_else(missing)?.round(), 0),
            "speed" => out.surface_speed(v.speed.ok_or_else(missing)?),
            "limit" => number(v.limit.ok_or_else(missing)?.round(), 0),
            "m" => v.m.ok_or_else(missing)?.to_owned(),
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

/// A code line of the post filled in, without its comments when they are
/// off; none when nothing is left.
fn code(line: &str, v: &Values, out: &TurnOutput) -> Result<Option<String>, CamError> {
    let mut text = fill(line.trim(), v, out)?;
    if !out.comments_on() {
        text = strip_comments(&text);
    }
    Ok((!text.is_empty()).then_some(text))
}

/// Writes a line of the post; `raw`: never numbered (the start).
fn emit(out: &mut TurnOutput, line: &str, v: &Values, raw: bool) -> Result<(), CamError> {
    let line = line.trim();
    if line.is_empty() {
        return Ok(());
    }
    if line == "%" {
        out.raw("%");
        return Ok(());
    }
    if let Some(inner) = comment_text(line) {
        let text = fill(inner, v, out)?;
        out.comment(&text);
        return Ok(());
    }
    if let Some(text) = code(line, v, out)? {
        if raw {
            out.raw(text);
        } else {
            out.line(text);
        }
    }
    Ok(())
}

fn emit_all(out: &mut TurnOutput, lines: &[String], v: &Values) {
    // The lines' values are checked with the post; what a line cannot
    // fill is refused before posting (`TurnPost::tool_refusal`).
    for line in lines {
        let _ = emit(out, line, v, false);
    }
}

/// The dialect a [`TurnTemplate`] writes as.
pub(crate) struct TurnPost<'a>(pub &'a TurnTemplate);

impl TurnPost<'_> {
    fn fanuc(&self) -> bool {
        self.0.control == Control::Fanuc
    }

    /// The tool change block of a tool, with its length offset when on.
    fn change_line(&self, out: &TurnOutput, tool: &TurningTool) -> Result<String, CamError> {
        let t = self.0;
        let v = Values {
            tool: Some(tool),
            ..Values::default()
        };
        let mut line = fill(t.tool_change.trim(), &v, out)?;
        if out.tool_length_offset.unwrap_or(t.length_offset_default) {
            let own = tool.offset_number() != tool.number;
            let offset = if own {
                t.length_offset_own.as_ref().or(t.length_offset.as_ref())
            } else {
                t.length_offset.as_ref()
            };
            if let Some(offset) = offset {
                let words = fill(offset.trim(), &v, out)?;
                if !words.is_empty() {
                    line.push(' ');
                    line.push_str(&words);
                }
            }
        }
        Ok(line)
    }

    fn tool_words_of(&self, tool: &TurningTool) -> &str {
        match &self.0.tool_words_own {
            Some(own) if tool.offset_number() != tool.number => own,
            _ => &self.0.tool_words,
        }
    }
}

impl TurningPost for TurnPost<'_> {
    fn id(&self) -> &'static str {
        "my_post"
    }

    fn label(&self) -> &'static str {
        "This post"
    }

    fn start(&self, out: &mut TurnOutput, program: &TurningProgram) {
        let v = Values {
            program: Some(program),
            ..Values::default()
        };
        for line in &self.0.start {
            let _ = emit(out, line, &v, true);
        }
    }

    fn header(&self, out: &mut TurnOutput, program: &TurningProgram) {
        self.modes(out);
        let v = Values {
            program: Some(program),
            ..Values::default()
        };
        emit_all(out, &self.0.header, &v);
    }

    fn modes(&self, out: &mut TurnOutput) {
        emit_all(out, &self.0.modes, &Values::default());
    }

    fn footer(&self, out: &mut TurnOutput, _program: &TurningProgram) {
        emit_all(out, &self.0.program_end, &Values::default());
        emit_all(out, &self.0.footer, &Values::default());
    }

    fn tool_change(&self, out: &mut TurnOutput, tool: &TurningTool) {
        // Refused before posting when it does not fill
        // (`Self::tool_refusal`).
        if let Ok(line) = self.change_line(out, tool) {
            out.line(line);
        }
    }

    fn change_block(&self) -> String {
        self.0.change_g30.trim().to_owned()
    }

    fn spindle_limit(&self, out: &mut TurnOutput, rpm: f64) {
        if let Some(line) = &self.0.spindle_limit {
            let v = Values {
                rpm: Some(rpm),
                ..Values::default()
            };
            let _ = emit(out, line, &v, false);
        }
    }

    fn spindle_on(&self, out: &mut TurnOutput, spindle: &TurnSpindle, direction: SpindleDirection) {
        let m = match direction {
            SpindleDirection::Cw => self.0.spindle_cw.trim().to_owned(),
            SpindleDirection::Ccw => self.0.spindle_ccw.trim().to_owned(),
        };
        self.spindle_on_with(out, spindle, &m);
    }

    fn spindle_off(&self, out: &mut TurnOutput) {
        let _ = emit(out, &self.0.spindle_off, &Values::default(), false);
    }

    fn spindle_on_with(&self, out: &mut TurnOutput, spindle: &TurnSpindle, code: &str) {
        let (line, v) = match *spindle {
            TurnSpindle::Css {
                surface_speed,
                max_rpm,
            } => (
                &self.0.css,
                Values {
                    speed: Some(surface_speed),
                    limit: Some(max_rpm),
                    m: Some(code),
                    ..Values::default()
                },
            ),
            TurnSpindle::Rpm { rpm } => (
                &self.0.rpm,
                Values {
                    rpm: Some(rpm),
                    m: Some(code),
                    ..Values::default()
                },
            ),
        };
        let _ = emit(out, line, &v, false);
    }

    fn coolant(&self, out: &mut TurnOutput, coolant: Coolant) -> Result<(), CamError> {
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
        emit(out, line, &Values::default(), false)
    }

    fn has_cycles(&self) -> bool {
        self.fanuc()
    }

    // Revision 1's Fanuc cycles.
    fn rough_cycle(&self, out: &mut TurnOutput, cycle: &TurnCycle, (ns, nf): (u32, u32)) {
        if !self.fanuc() {
            return;
        }
        let TurnCycle::Rough {
            depth,
            retract,
            allowance_x,
            allowance_z,
            feed,
            profile,
            start,
            ..
        } = cycle
        else {
            return;
        };
        let inside = profile.first().is_some_and(|m| m.to()[0] > start[0] + 1e-9);
        let u = if inside { -allowance_x } else { *allowance_x };
        out.line(format!("G71 U{} R{}", out.len(*depth), out.len(*retract)));
        out.line(format!(
            "G71 P{ns} Q{nf} U{} W{} F{}",
            out.dia(u),
            out.len(*allowance_z),
            out.per_rev(*feed)
        ));
    }

    fn finish_cycle(&self, out: &mut TurnOutput, (ns, nf): (u32, u32)) {
        if self.fanuc() {
            out.line(format!("G70 P{ns} Q{nf}"));
        }
    }

    fn thread_cycle(&self, out: &mut TurnOutput, cycle: &TurnCycle) -> bool {
        if !self.fanuc() {
            return false;
        }
        let TurnCycle::Thread {
            root_x,
            end_z,
            height,
            first_depth,
            min_depth,
            finish_allowance,
            spring_passes,
            angle,
            chamfer,
            lead,
            ..
        } = cycle
        else {
            return false;
        };
        let angle = angle.round();
        if ![0.0, 29.0, 30.0, 55.0, 60.0, 80.0].contains(&angle)
            || !(1..=99).contains(spring_passes)
            || !(0.0..=9.9).contains(chamfer)
        {
            return false;
        }
        out.line(format!(
            "G76 P{:02}{:02}{:02} Q{} R{}",
            spring_passes,
            (chamfer * 10.0).round() as u32,
            angle as u32,
            out.increments(*min_depth),
            out.len(*finish_allowance)
        ));
        out.line(format!(
            "G76 X{} Z{} P{} Q{} F{}",
            out.dia(*root_x),
            out.len(*end_z),
            out.increments(*height),
            out.increments(*first_depth),
            out.per_rev(*lead)
        ));
        true
    }

    fn mills(&self) -> bool {
        self.fanuc()
    }

    fn feed_per_minute(&self, out: &mut TurnOutput) {
        let _ = emit(out, &self.0.feed_per_minute, &Values::default(), false);
    }

    fn feed_per_rev(&self, out: &mut TurnOutput) {
        let _ = emit(out, &self.0.feed_per_rev, &Values::default(), false);
    }

    fn polar(&self, out: &mut TurnOutput, on: bool) {
        if !self.fanuc() {
            return;
        }
        if on {
            out.line("G17");
            out.line("G12.1");
        } else {
            out.line("G13.1");
            out.line("G18");
        }
    }

    fn cylindrical(&self, out: &mut TurnOutput, radius: Option<f64>) {
        if !self.fanuc() {
            return;
        }
        match radius {
            Some(r) => {
                out.line("G19");
                out.line(format!("G7.1 C{}", out.len(r)));
            }
            None => {
                out.line("G7.1 C0.");
                out.line("G18");
            }
        }
    }

    fn drill_cycle_code(&self, diameter: bool) -> Option<&'static str> {
        self.fanuc().then_some(if diameter { "G87" } else { "G83" })
    }

    fn thread_words(&self) -> (&'static str, char) {
        if self.fanuc() {
            ("G32", 'F')
        } else {
            ("G33", 'K')
        }
    }

    fn control(&self) -> Control {
        self.0.control
    }

    fn hands_over(&self) -> bool {
        self.fanuc()
    }

    fn tool_words(&self, tool: &TurningTool) -> String {
        let v = Values {
            tool: Some(tool),
            ..Values::default()
        };
        // An empty list's entry when it does not fill (refused before
        // posting, `Self::tool_refusal`).
        let out = TurnOutput::new(&PostSettings::default());
        fill(self.tool_words_of(tool).trim(), &v, &out).unwrap_or_default()
    }

    fn tool_refusal(&self, tool: &TurningTool) -> Option<String> {
        let out = TurnOutput::new(&PostSettings::default());
        let v = Values {
            tool: Some(tool),
            ..Values::default()
        };
        let lines = std::iter::once(&self.0.tool_change)
            .chain(&self.0.length_offset)
            .chain(&self.0.length_offset_own)
            .chain(std::iter::once(&self.0.tool_words))
            .chain(&self.0.tool_words_own);
        for line in lines {
            if let Err(e) = fill(line.trim(), &v, &out) {
                let text = e.message;
                // As the driver writes it after the operation's name.
                let mut chars = text.chars();
                return Some(match chars.next() {
                    Some(first) => first.to_lowercase().collect::<String>() + chars.as_str(),
                    None => text,
                });
            }
        }
        None
    }

    fn digits(&self) -> TurnDigits {
        self.0.numbers
    }
}

fn lines(list: &[&str]) -> Vec<String> {
    list.iter().map(|l| (*l).to_owned()).collect()
}

/// A built-in lathe dialect (its id) as data, as it writes today; none for
/// the milling dialects.
///
/// The test `every_turning_copy_writes_as_its_dialect` posts programs with
/// both and keeps this table in step with the dialects: a dialect that
/// changes changes here too, and the copies saved before keep what they
/// were.
pub(super) fn template_of(id: &str) -> Option<TurnTemplate> {
    let linuxcnc = TurnTemplate {
        control: Control::LinuxCnc,
        extension: "ngc".to_owned(),
        start: lines(&["%"]),
        modes: lines(&[
            "{units} G18 G7 G90 G91.1 G40 G80 G95",
            "G64 P{arc_tolerance}",
        ]),
        header: lines(&["{work_offset}"]),
        tool_change: "T{station} M6".to_owned(),
        length_offset: Some("G43".to_owned()),
        length_offset_own: Some("G43 H{offset}".to_owned()),
        length_offset_default: true,
        tool_words: "T{station}".to_owned(),
        tool_words_own: Some("T{station} H{offset}".to_owned()),
        change_position: TurnChange::Machine,
        change_g30: "G30".to_owned(),
        spindle_limit: None,
        css: "G96 D{limit} S{speed} {m}".to_owned(),
        rpm: "G97 S{rpm} {m}".to_owned(),
        spindle_cw: "M3".to_owned(),
        spindle_ccw: "M4".to_owned(),
        spindle_off: "M5".to_owned(),
        coolant_off: "M9".to_owned(),
        flood: Some("M8".to_owned()),
        mist: Some("M7".to_owned()),
        air: None,
        feed_per_minute: "G94".to_owned(),
        feed_per_rev: "G95".to_owned(),
        program_end: lines(&["G97", "M2"]),
        footer: lines(&["%"]),
        comments: None,
        line_numbers: None,
        numbers: TurnDigits::default(),
    };
    // LinuxCNC with its T word remapped (mitcad#2804): the T word alone is
    // the tool change, no M6 after it (GitHub mitcad/Mitcad#949).
    fn remapped(linuxcnc: &TurnTemplate, t_word: &str) -> TurnTemplate {
        TurnTemplate {
            tool_change: t_word.to_owned(),
            length_offset: None,
            length_offset_own: None,
            tool_words: t_word.to_owned(),
            tool_words_own: None,
            ..linuxcnc.clone()
        }
    }
    Some(match id {
        "fanuc_turning" => TurnTemplate {
            control: Control::Fanuc,
            extension: "nc".to_owned(),
            start: lines(&["%", "O{number} ({name})"]),
            modes: lines(&["{units} G18 G40 G99"]),
            header: lines(&["{work_offset}"]),
            tool_change: "T{station2}{offset2}".to_owned(),
            length_offset: None,
            length_offset_own: None,
            length_offset_default: false,
            tool_words: "T{station2}{offset2}".to_owned(),
            tool_words_own: None,
            change_position: TurnChange::Machine,
            change_g30: "G30 U0. W0.".to_owned(),
            spindle_limit: Some("G50 S{rpm}".to_owned()),
            css: "G96 S{speed} {m}".to_owned(),
            rpm: "G97 S{rpm} {m}".to_owned(),
            spindle_cw: "M3".to_owned(),
            spindle_ccw: "M4".to_owned(),
            spindle_off: "M5".to_owned(),
            coolant_off: "M9".to_owned(),
            flood: Some("M8".to_owned()),
            mist: None,
            air: None,
            feed_per_minute: "G98".to_owned(),
            feed_per_rev: "G99".to_owned(),
            program_end: lines(&["M30"]),
            footer: lines(&["%"]),
            comments: None,
            line_numbers: None,
            numbers: TurnDigits::default(),
        },
        "linuxcnc_turning_t_station_offset" => remapped(&linuxcnc, "T{station2}{offset2}"),
        "linuxcnc_turning_t_offset_station" => remapped(&linuxcnc, "T{offset2}{station2}"),
        "linuxcnc_turning" => linuxcnc,
        _ => return None,
    })
}
