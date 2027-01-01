// SPDX-License-Identifier: MIT
//! The `cam_sanity_check` query (mitcad#8011, docs/cam.md "Sanity Check"): a
//! setup's report before its program is posted, as one HTML page with its
//! pictures in it. The flags come first, then the stock with the work zero,
//! the heights, each operation with its toolpath from above and from the
//! front, and the tool changes in order.
//!
//! - **It changes nothing and computes nothing silently**: an operation out
//!   of date, never generated or failed is a flag that did not pass. What
//!   needs the whole program (the post and its gate, the plunges, the stock
//!   left, the loose pieces, the times) is then said to be **not checked**;
//!   the coolants, the stock, the heights and the toolpaths that are up to
//!   date are still told.
//! - **One simulation**: the post gate, the plunges and the stock left read
//!   the session Simulate keeps ([`super::playback`]).
//! - **The reviewed program**: when every active operation is up to date and
//!   the program posts with nothing Simulate would hold it for, the answer
//!   has its exact text (`reviewed`) for whoever asks to keep; given back
//!   with the saved file it is compared ([`super::sanity_compare`]). The
//!   other flags (coolants, plunges, stock left, loose pieces) are for the
//!   user to judge: they keep neither the text nor a post back.
//!
//! Its words are in [`SANITY_LABELS`], translated by the `labels` given.

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::super::{Document, ModelError};
use super::playback::CheckedCut;
use super::sanity_pictures::{Drawn, View, is_plunge, path_picture, stock_picture};
use super::setup_sheet::{Words, clock, esc, work_zero_words};
use super::sheet_head::SheetHead;
use super::sheet_units::SheetUnits;
use super::{SetupFrame, sanity_compare};
use crate::cam::engine::cutting_data::WorkMaterial;
use crate::cam::engine::{Coolant, Program};
use crate::cam::sanity_check::{ReviewedOperation, ReviewedProgram, SanityCheckQuery};
use crate::cam::simulate::{PlaybackQuery, PlaybackStart, PostGate};
use crate::cam::{CamSetup, OperationKind, SetupRef, ValueKind};
use crate::kernel::Kernel;

/// The report's words beside the setup sheet's, in English; `labels` maps
/// each to its translation. `%1` and so on stand for what is filled in.
pub const SANITY_LABELS: &[&str] = &[
    "Sanity Check",
    "Did not pass",
    "Look at this",
    "Not checked",
    "Check passed",
    "What was found",
    "Which check",
    "Which operation",
    "The setup",
    "The toolpaths",
    "The program",
    "Same coolant",
    "Coolant for the material",
    "Plunges into stock",
    "Leftover stock",
    "Loose pieces",
    // The toolpaths.
    "The toolpath is up to date.",
    "Out of date: the design or the operation changed after its toolpath was made. Generate it again.",
    "Never generated: it has no toolpath yet. Generate it.",
    "The toolpath failed: %1",
    "The setup has no active operation.",
    "Suppressed operations, not in the program:",
    // The program.
    "The program cannot be made: %1",
    "The program can be made, and Simulate finds no problem that would hold it.",
    "The program can be made. What Simulate looks for is not checked for a turning setup.",
    "Not checked: every active operation needs an up-to-date toolpath first.",
    "Not checked: the setup itself has a problem.",
    "Not checked for a turning setup.",
    "Not checked: %1",
    // Coolants.
    "%1, while the other operations have %2.",
    "The operations have different coolants, none of them more often than the others: %1.",
    "Every active operation has the same coolant: %1.",
    "The coolant does not go with the material: %1 with %2. %3",
    "%1 with %2: there is no reviewed rule for this pair.",
    "%1 with %2 is a usual pair.",
    "The stock's material is not known, so its coolant cannot be judged.",
    "The stock's material %1 is in no cutting group, so its coolant cannot be judged.",
    "Water in the coolant swells wood and raises its grain. Cut it dry or with an air blast.",
    "Titanium keeps the heat at the cutting edge, and dry chips can catch fire. Cut it with flood coolant.",
    // Plunges, leftover stock, loose pieces.
    "It plunges straight down into solid stock: %1 times, up to %2 deep, first at X %3 Y %4 Z %5.",
    "No plunge into solid stock. Straight down while drilling: %1 moves. Into stock cleared before: %2 moves.",
    "Up to %1 is left above the part, the thickest at X %2 Y %3 Z %4. Expected: %5 within %6.",
    "At least %1 is left above the part, the thickest at X %2 Y %3 Z %4. Expected: %5 within %6.",
    "Up to %1 is left above the part, the thickest at X %2 Y %3 Z %4. The operations leave different amounts on purpose, up to %5, so this may be meant.",
    "Nothing is left above the part beyond the expected %1 within %2.",
    "%1 of the part lies over an undercut and cannot be judged from above.",
    "Not checked: the setup machines no bodies to compare the stock with.",
    "This takes the stock to be held from its sides only.",
    "No piece is cut free, with the stock held from its sides.",
    // The reviewed program.
    "This program is kept while the design stays open. Run Sanity Check again after Post Process to compare the saved file with it.",
    "This program is not kept to compare the saved file with, because the toolpaths or the program did not pass.",
    "The saved file against the reviewed program",
    "Not compared: no program of this setup was posted since MitCad opened the design.",
    "Not compared: the program was posted as %1 files, one for each tool.",
    "Not compared: no reviewed program is kept from before %1 was posted. Run Sanity Check before Post Process to have one.",
    "Not compared: the saved file %1 could not be read. %2",
    "%1 has the same lines as the reviewed program. This does not say that the program is safe to run.",
    "%1 is not the reviewed program: %2 lines changed, %3 of the reviewed lines are not in it, %4 lines are new.",
    "More lines differ than are shown here.",
    "Post processor",
    "Program in millimeters",
    "Program in inches",
    "Operations posted",
    "Posting choice",
    "As reviewed",
    "As posted",
    "Line number",
    "Reviewed program",
    "Saved file",
    // The stock and the heights.
    "Stock and work zero",
    "Stock from above",
    "Stock from the front",
    "Material not known",
    "The numbers at the sides are measured from the work zero.",
    "Heights to measure",
    "Height name",
    "Set to",
    "Measured from",
    "Z from the work zero",
    "Above the stock top",
    "The stock top",
    "The work zero",
    "The operation's Top",
    "Clearance Height",
    "Retract Height",
    "Feed Height",
    "%1, raised to the Clamp Height",
    "Automatic value, %1",
    "The tool travels between operations at Z %1, which is %2 above the stock top, lifts to the Retract Height between cuts, and changes from rapid to feed at the Feed Height, or at the Retract Height where no Feed Height is set.",
    "Moves across that do not cut never go below the Clamp Height.",
    // The operations and the tool changes.
    "Each operation",
    "Thin dashed lines are rapids, thick dotted lines and rings are plunges, solid lines are cuts.",
    "Toolpath from above",
    "Toolpath from the front",
    "Tool used",
    "No picture: the toolpath is not up to date.",
    "No picture for a turning setup.",
    "Tool changes in order",
    "Loaded after",
    "Tool loaded",
    "First operation",
    "Loaded again",
    "Changed by hand",
    "Changed by the machine",
    "Total time",
    "The tool changes and the total time need every toolpath up to date.",
];

/// `text` with `%1`, `%2` and so on replaced by `values`, in one pass: what
/// is filled in is left as it is.
pub(super) fn fill(text: &str, values: &[&str]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let digit = rest[at + 1..].chars().next().and_then(|c| c.to_digit(10));
        match digit.and_then(|d| values.get((d as usize).wrapping_sub(1))) {
            Some(value) => {
                out.push_str(value);
                rest = &rest[at + 2..];
            }
            None => {
                out.push('%');
                rest = &rest[at + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Round a sentence of the model within the report's own words while the
/// report is made: on the page it is `<span class="said">`, whose text the
/// application translates as it does the model's messages; the flags have it
/// plain.
const SAID: char = '\u{e000}';
const SAID_END: char = '\u{e001}';

/// What a check came to, the gravest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Fail,
    Look,
    Unchecked,
    Pass,
}

impl Level {
    fn code(self) -> &'static str {
        match self {
            Level::Fail => "fail",
            Level::Look => "look",
            Level::Unchecked => "unchecked",
            Level::Pass => "pass",
        }
    }

    /// Its sign and its words: never told by a colour.
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Level::Fail => ("\u{2717}", "Did not pass"),
            Level::Look => ("!", "Look at this"),
            Level::Unchecked => ("?", "Not checked"),
            Level::Pass => ("\u{2713}", "Check passed"),
        }
    }
}

/// The checks: their code in the answer and their words.
const SETUP: (&str, &str) = ("setup", "The setup");
const TOOLPATH: (&str, &str) = ("toolpath", "The toolpaths");
const PROGRAM: (&str, &str) = ("program", "The program");
const COOLANT: (&str, &str) = ("coolant", "Same coolant");
const MATERIAL: (&str, &str) = ("material", "Coolant for the material");
const PLUNGE: (&str, &str) = ("plunge", "Plunges into stock");
const LEFTOVER: (&str, &str) = ("leftover", "Leftover stock");
const LOOSE: (&str, &str) = ("loose", "Loose pieces");

struct Flag {
    level: Level,
    check: (&'static str, &'static str),
    /// The setup's operation it is about.
    operation: Option<(u32, String)>,
    text: String,
}

/// The report's flags as they are found.
#[derive(Default)]
struct Flags(Vec<Flag>);

impl Flags {
    fn add(&mut self, level: Level, check: (&'static str, &'static str), text: String) {
        self.0.push(Flag {
            level,
            check,
            operation: None,
            text,
        });
    }

    fn of(
        &mut self,
        level: Level,
        check: (&'static str, &'static str),
        operation: (u32, &str),
        text: String,
    ) {
        self.0.push(Flag {
            level,
            check,
            operation: Some((operation.0, operation.1.to_owned())),
            text,
        });
    }

    fn json(&self) -> Vec<Value> {
        self.0
            .iter()
            .map(|f| {
                let mut value = json!({
                    "level": f.level.code(), "check": f.check.0,
                    "message": f.text.replace([SAID, SAID_END], ""),
                });
                if let Some((id, name)) = &f.operation {
                    value["operation"] = json!(id);
                    value["name"] = json!(name);
                }
                value
            })
            .collect()
    }

    fn html(&self, w: &Words<'_>) -> String {
        let heads = ["Which check", "Which operation", "What was found"];
        let mut html = format!("{TABLE}<tr><th>{}</th>", esc(&w.t("Sanity Check")));
        for head in heads {
            html.push_str(&format!("<th>{}</th>", esc(&w.t(head))));
        }
        html.push_str("</tr>\n");
        for f in &self.0 {
            let (sign, words) = f.level.words();
            let words = format!("{sign} {}", esc(&w.t(words)));
            let words = match f.level {
                Level::Pass => words,
                _ => format!("<b>{words}</b>"),
            };
            html.push_str(&format!(
                "<tr><td>{words}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                esc(&w.t(f.check.1)),
                esc(f.operation.as_ref().map_or("", |(_, name)| name)),
                esc(&f.text)
            ));
        }
        html.push_str("</table>\n");
        html
    }
}

/// Tables that a browser and the application's window both draw with lines.
const TABLE: &str = "<table border=\"1\" cellspacing=\"0\" cellpadding=\"4\" width=\"100%\">\n";

/// No colours: the window shows the page in the application's own.
const STYLE: &str = "body{font-family:sans-serif;margin:1.2cm}\n\
table{border-collapse:collapse;margin:0 0 12px}th,td{text-align:left;vertical-align:top}\n\
img{max-width:100%;height:auto}\n\
@media print{body{margin:0}img,tr{page-break-inside:avoid}}\n";

/// A coolant in the sheet's words.
fn coolant_word(coolant: Coolant) -> &'static str {
    match coolant {
        Coolant::Off => "Coolant off",
        Coolant::Flood => "Flood coolant",
        Coolant::Mist => "Mist coolant",
        Coolant::Air => "Air blast",
    }
}

/// What the material rules say of a coolant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Suits {
    Yes,
    /// The reason it does not.
    No(&'static str),
    /// No rule for the pair.
    NoRule,
}

/// The rules for a coolant in a material. Only pairs that machining
/// practice agrees on are here; any other is said to be unchecked, never
/// that it suits.
fn suits(material: WorkMaterial, coolant: Coolant) -> Suits {
    use WorkMaterial as M;
    match (material, coolant) {
        (M::Softwood | M::Hardwood | M::Mdf | M::Plywood, Coolant::Flood | Coolant::Mist) => {
            Suits::No(
                "Water in the coolant swells wood and raises its grain. Cut it dry or with an air blast.",
            )
        }
        (M::Softwood | M::Hardwood | M::Mdf | M::Plywood, Coolant::Off | Coolant::Air) => {
            Suits::Yes
        }
        (M::Titanium6Al4V, Coolant::Off) => Suits::No(
            "Titanium keeps the heat at the cutting edge, and dry chips can catch fire. Cut it with flood coolant.",
        ),
        (
            M::Titanium6Al4V
            | M::Steel1040
            | M::Steel4140
            | M::Stainless304
            | M::Stainless316
            | M::Aluminium6061
            | M::Aluminium7075
            | M::BrassC360
            | M::CopperC110,
            Coolant::Flood,
        ) => Suits::Yes,
        (M::CastIronGray, Coolant::Off | Coolant::Air) => Suits::Yes,
        _ => Suits::NoRule,
    }
}

/// An operation as the design has it now.
struct OpState {
    id: u32,
    name: String,
    state: String,
    error: String,
    coolant: Coolant,
}

impl OpState {
    fn active(&self) -> bool {
        self.state != "suppressed"
    }

    fn up_to_date(&self) -> bool {
        self.state == "up_to_date"
    }

    fn named(&self) -> (u32, &str) {
        (self.id, &self.name)
    }
}

/// The report's words and unit, and the names its sentences keep as they
/// are written.
struct Say<'a> {
    w: &'a Words<'a>,
    units: SheetUnits,
    names: Vec<String>,
}

impl Say<'_> {
    fn t(&self, english: &str) -> String {
        self.w.t(english)
    }

    fn fill(&self, english: &str, values: &[&str]) -> String {
        fill(&self.w.t(english), values)
    }

    /// A sentence of the model in the page's unit, marked as one.
    fn sentence(&self, text: &str) -> String {
        format!("{SAID}{}{SAID_END}", self.units.sentence(text, &self.names))
    }

    fn length(&self, mm: f64) -> String {
        self.units.length(mm)
    }

    fn number(&self, mm: f64) -> String {
        self.units.number(mm)
    }
}

/// Commands and queries of this file, on a document.
pub trait CamSanityCheckCommands<K: Kernel> {
    /// The `cam_sanity_check` query (the module's documentation): `{setup,
    /// title, html, passed, flags: [{level, check, operation, name,
    /// message}], compare, reviewed}`. `passed`: every active operation is
    /// up to date and the program posts with nothing held; only then it has
    /// `reviewed`. `compare`: the saved file's ([`sanity_compare`]).
    fn cam_sanity_check_json(&self, query: &SanityCheckQuery) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamSanityCheckCommands<K> for Document<K> {
    fn cam_sanity_check_json(&self, query: &SanityCheckQuery) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(&query.setup)?;
        let setup = &self.state().cam.setups[index];
        let w = Words(query.labels.as_ref());
        let head = SheetHead::new(self, query.design.as_deref(), query.version.as_ref(), &w);
        let lathe = self.cam_on_lathe(setup);
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m));
        let mut names: Vec<String> = setup.operations.iter().map(|o| o.name.clone()).collect();
        names.push(setup.name.clone());
        names.extend(
            machine
                .iter()
                .flat_map(|m| m.tools.tools.iter().map(|t| t.name.clone())),
        );
        let say = Say {
            w: &w,
            units: SheetUnits::from(Self::cam_post_settings(setup).units),
            names,
        };

        // The states as the design has them: nothing is generated here.
        let told = self.cam_setup_json(index);
        let states: Vec<OpState> = setup
            .operations
            .iter()
            .zip(told["operations"].as_array().into_iter().flatten())
            .map(|(op, row)| OpState {
                id: op.id,
                name: op.name.clone(),
                state: row["state"].as_str().unwrap_or("not_generated").to_owned(),
                error: row["error"].as_str().unwrap_or_default().to_owned(),
                coolant: op.coolant,
            })
            .collect();
        let active: Vec<&OpState> = states.iter().filter(|s| s.active()).collect();
        let broken = told["error"].as_str();
        let ready = broken.is_none() && !active.is_empty() && active.iter().all(|s| s.up_to_date());

        let mut flags = Flags::default();
        if let Some(error) = broken {
            flags.add(Level::Fail, SETUP, say.sentence(error));
        }
        toolpath_flags(&active, &say, &mut flags);

        // The program as Post Process posts it, through the same gate.
        let unchecked = if broken.is_some() {
            "Not checked: the setup itself has a problem."
        } else {
            "Not checked: every active operation needs an up-to-date toolpath first."
        };
        let mut reviewed: Option<ReviewedProgram> = None;
        let mut cut: Option<CheckedCut> = None;
        let mut not_cut = say.t(unchecked);
        if ready {
            reviewed = self.sanity_program(setup, query, lathe, &say, &mut flags)?;
            not_cut = say.t("Not checked for a turning setup.");
            if !lathe {
                match self.cam_checked_cut(
                    &playback_of(query, setup),
                    query.leftover,
                    query.tolerance,
                ) {
                    Ok(found) => cut = found,
                    Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                    Err(e) => {
                        let why = say.sentence(&e.to_string());
                        not_cut = say.fill("Not checked: %1", &[&why]);
                    }
                }
            }
        } else {
            flags.add(Level::Unchecked, PROGRAM, say.t(unchecked));
        }

        // The toolpaths up to date, to draw; the failed ones asked too, as an
        // operation after one is made knowing that it failed.
        let drawn: Vec<u32> = active
            .iter()
            .filter(|s| s.up_to_date() || s.state == "failed")
            .map(|s| s.id)
            .collect();
        let run = match lathe || broken.is_some() || drawn.is_empty() {
            true => None,
            false => Some(self.compute_cam_setup(index, (!ready).then_some(&drawn[..]))?),
        };
        let built = run
            .as_ref()
            .and_then(|run| self.cam_checks_program(setup, run).0);

        self.coolant_flags(setup, &active, &say, &mut flags);
        match (&cut, &built) {
            (Some(cut), Some((program, places))) => {
                let ids: Vec<u32> = places.iter().map(|p| p.id).collect();
                plunge_flags(setup, cut, program, &ids, &say, &mut flags);
                self.leftover_flags(setup, &active, cut, &say, &mut flags);
                loose_flags(cut, &states, &say, &mut flags);
            }
            _ => {
                for check in [PLUNGE, LEFTOVER, LOOSE] {
                    flags.add(Level::Unchecked, check, not_cut.clone());
                }
            }
        }
        // The gravest first, each kind in the order it was found.
        flags.0.sort_by_key(|f| f.level);

        let title = head.title(&setup.name);
        let mut html = format!(
            "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{t}</title>\n<style>\n{STYLE}</style></head><body>\n\
             <h1>{t}</h1>\n<p><b>{}</b></p>\n{}",
            esc(&w.t(say.units.line())),
            head.version_line(),
            t = esc(&format!("{title} - {}", w.t("Sanity Check"))),
        );
        let (compare, compared) =
            sanity_compare::section(query.reviewed.as_ref(), query.posted.as_ref(), &w);
        // The saved file first, once there is one: that is what is asked then.
        if query.posted.is_some() {
            html.push_str(&compared);
        }
        html.push_str(&flags.html(&w));
        let suppressed: Vec<&str> = states
            .iter()
            .filter(|s| !s.active())
            .map(|s| s.name.as_str())
            .collect();
        if !suppressed.is_empty() {
            html.push_str(&format!(
                "<p>{} {}</p>\n",
                esc(&w.t("Suppressed operations, not in the program:")),
                esc(&suppressed.join(", "))
            ));
        }
        html.push_str(&format!(
            "<p>{}</p>\n",
            esc(&w.t(if reviewed.is_some() {
                "This program is kept while the design stays open. Run Sanity Check again after Post Process to compare the saved file with it."
            } else {
                "This program is not kept to compare the saved file with, because the toolpaths or the program did not pass."
            }))
        ));
        if query.posted.is_none() {
            html.push_str(&compared);
        }
        let frame = match lathe {
            true => None,
            false => self.cam_setup_frame(setup).ok(),
        };
        self.stock_section(setup, frame.as_ref(), &told, lathe, &say, &mut html);
        if let Some(sf) = &frame {
            self.heights_section(setup, &active, sf, &say, &mut html);
        }
        let timeline = match ready {
            true => match self.cam_timeline_json(&SetupRef::Id(setup.id), None) {
                Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
                other => other.ok(),
            },
            false => None,
        };
        html.push_str(&format!("<h2>{}</h2>\n", esc(&w.t("Each operation"))));
        if !lathe {
            html.push_str(&format!(
                "<p>{}</p>\n",
                esc(&w.t("Thin dashed lines are rapids, thick dotted lines and rings are plunges, solid lines are cuts."))
            ));
        }
        for op in &active {
            self.operation_section(
                setup,
                op,
                (
                    frame.as_ref(),
                    built.as_ref().map(|(p, at)| (p, at.as_slice())),
                ),
                timeline.as_ref(),
                lathe,
                &say,
                &mut html,
            );
        }
        changes_section(timeline.as_ref(), &say, &mut html);
        html.push_str("</body></html>\n");
        let html = html
            .replace(SAID, "<span class=\"said\">")
            .replace(SAID_END, "</span>");

        let mut answer = json!({
            "setup": setup.id,
            "title": title,
            "html": html,
            "passed": reviewed.is_some(),
            "flags": flags.json(),
            "compare": compare,
        });
        if let Some(reviewed) = &reviewed {
            answer["reviewed"] = json!(reviewed);
        }
        Ok(answer)
    }
}

/// The grid and the program the post gate asks for, so that the check, the
/// gate and Simulate share one session.
fn playback_of(query: &SanityCheckQuery, setup: &CamSetup) -> PlaybackQuery {
    PlaybackQuery {
        setup: SetupRef::Id(setup.id),
        resolution: query.resolution,
        max_nodes: query.max_nodes,
        per_mm: None,
        tolerance: None,
        session: None,
        at: None,
        operations: None,
        after: None,
        start: PlaybackStart::Earlier,
        compare: None,
    }
}

/// Each active operation's own flag: up to date or not, and why.
fn toolpath_flags(active: &[&OpState], say: &Say<'_>, flags: &mut Flags) {
    if active.is_empty() {
        let text = say.t("The setup has no active operation.");
        flags.add(Level::Fail, TOOLPATH, text);
    }
    for op in active {
        let (level, text) = match op.state.as_str() {
            "up_to_date" => (Level::Pass, say.t("The toolpath is up to date.")),
            "failed" => {
                let why = say.sentence(&op.error);
                (Level::Fail, say.fill("The toolpath failed: %1", &[&why]))
            }
            "not_generated" => (
                Level::Fail,
                say.t("Never generated: it has no toolpath yet. Generate it."),
            ),
            _ => (
                Level::Fail,
                say.t("Out of date: the design or the operation changed after its toolpath was made. Generate it again."),
            ),
        };
        flags.of(level, TOOLPATH, op.named(), text);
    }
}

/// The plunges into solid stock, an operation (each copy of it) at a time;
/// drilling and plunges into stock cleared before are counted apart, and a
/// rapid into the stock is one of the problems of the program.
fn plunge_flags(
    setup: &CamSetup,
    cut: &CheckedCut,
    program: &Program,
    ids: &[u32],
    say: &Say<'_>,
    flags: &mut Flags,
) {
    let drills = |k: usize| {
        ids.get(k).is_some_and(|id| {
            setup
                .operations
                .iter()
                .any(|o| o.id == *id && matches!(o.kind, OperationKind::Drill { .. }))
        })
    };
    let (mut drilled, mut milled) = (0usize, 0usize);
    for (k, op) in program.operations.iter().enumerate() {
        let moves = &op.toolpath.moves;
        let down = moves
            .iter()
            .zip(moves.iter().skip(1))
            .filter(|(before, m)| is_plunge(before.to(), m))
            .count();
        *if drills(k) { &mut drilled } else { &mut milled } += down;
    }
    let mut solid: BTreeMap<usize, Vec<_>> = BTreeMap::new();
    for plunge in cut.plunges.iter().filter(|p| !drills(p.operation)) {
        solid.entry(plunge.operation).or_default().push(plunge);
    }
    for (k, plunges) in &solid {
        let Some(first) = plunges.first() else {
            continue;
        };
        let deepest = plunges.iter().map(|p| p.depth).fold(0.0, f64::max);
        let text = say.fill(
            "It plunges straight down into solid stock: %1 times, up to %2 deep, first at X %3 Y %4 Z %5.",
            &[
                &plunges.len().to_string(),
                &say.length(deepest),
                &say.number(first.at[0]),
                &say.number(first.at[1]),
                &say.number(first.at[2]),
            ],
        );
        let name = program.operations.get(*k).map_or("", |o| o.name.as_str());
        let id = ids.get(*k).copied().unwrap_or_default();
        flags.of(Level::Fail, PLUNGE, (id, name), text);
    }
    if solid.is_empty() {
        let text = say.fill(
            "No plunge into solid stock. Straight down while drilling: %1 moves. Into stock cleared before: %2 moves.",
            &[&drilled.to_string(), &milled.to_string()],
        );
        flags.add(Level::Pass, PLUNGE, text);
    }
}

/// The pieces Simulate finds cut free (mitcad#7308), in its words.
fn loose_flags(cut: &CheckedCut, states: &[OpState], say: &Say<'_>, flags: &mut Flags) {
    for piece in &cut.loose {
        let text = format!(
            "{} {}",
            say.sentence(piece["message"].as_str().unwrap_or_default()),
            say.t("This takes the stock to be held from its sides only.")
        );
        let op = piece["operation"]
            .as_u64()
            .and_then(|id| states.iter().find(|s| u64::from(s.id) == id));
        match op {
            Some(op) => flags.of(Level::Fail, LOOSE, op.named(), text),
            None => flags.add(Level::Fail, LOOSE, text),
        }
    }
    if cut.loose.is_empty() {
        let text = say.t("No piece is cut free, with the stock held from its sides.");
        flags.add(Level::Pass, LOOSE, text);
    }
}

/// The tool changes in the program's order, a tool loaded again each time,
/// and the total time: the timeline's.
fn changes_section(timeline: Option<&Value>, say: &Say<'_>, html: &mut String) {
    html.push_str(&format!(
        "<h2>{}</h2>\n",
        esc(&say.t("Tool changes in order"))
    ));
    let Some(timeline) = timeline else {
        html.push_str(&format!(
            "<p>{}</p>\n",
            esc(&say.t("The tool changes and the total time need every toolpath up to date."))
        ));
        return;
    };
    html.push_str(TABLE);
    html.push_str("<tr><th>#</th>");
    for head in [
        "Tool loaded",
        "First operation",
        "Loaded after",
        "Tool changes",
    ] {
        html.push_str(&format!("<th>{}</th>", esc(&say.t(head))));
    }
    html.push_str("</tr>\n");
    let operations = timeline["operations"].as_array();
    let mut loaded: Vec<u64> = Vec::new();
    for event in timeline["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["kind"] == "tool_change")
    {
        let start = event["start"].as_f64().unwrap_or(0.0);
        let tool = event["tool"].as_u64().unwrap_or(0);
        let next = operations
            .into_iter()
            .flatten()
            .find(|o| o["start"].as_f64().is_some_and(|s| s >= start - 1e-6));
        let mut how = vec![say.t(match event["change"].as_str() {
            Some("manual") => "Changed by hand",
            _ => "Changed by the machine",
        })];
        if loaded.contains(&tool) {
            how.push(say.t("Loaded again"));
        }
        loaded.push(tool);
        html.push_str(&format!(
            "<tr><td>{}</td><td>T{tool} {}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
            loaded.len(),
            esc(event["name"].as_str().unwrap_or_default()),
            esc(next.and_then(|o| o["name"].as_str()).unwrap_or_default()),
            clock(start),
            esc(&how.join(", ")),
        ));
    }
    html.push_str(&format!(
        "</table>\n<p><b>{}: {}</b></p>\n",
        esc(&say.t("Total time")),
        clock(timeline["total"].as_f64().unwrap_or(0.0))
    ));
}

/// What this file alone calls, on a document.
trait CamSanityCheckOps<K: Kernel> {
    /// The program as Post Process posts the whole setup, through its gate:
    /// its flags, and the program to keep when nothing holds it.
    fn sanity_program(
        &self,
        setup: &CamSetup,
        query: &SanityCheckQuery,
        lathe: bool,
        say: &Say<'_>,
        flags: &mut Flags,
    ) -> Result<Option<ReviewedProgram>, ModelError>;

    /// The coolants that differ from the rest, and those the stock's
    /// material does not go with.
    fn coolant_flags(
        &self,
        setup: &CamSetup,
        active: &[&OpState],
        say: &Say<'_>,
        flags: &mut Flags,
    );

    /// What is left above the part, against Simulate's Leftover Stock.
    fn leftover_flags(
        &self,
        setup: &CamSetup,
        active: &[&OpState],
        cut: &CheckedCut,
        say: &Say<'_>,
        flags: &mut Flags,
    );

    /// The stock's size and material, with the pictures that dimension it
    /// from the work zero.
    fn stock_section(
        &self,
        setup: &CamSetup,
        frame: Option<&SetupFrame>,
        told: &Value,
        lathe: bool,
        say: &Say<'_>,
        html: &mut String,
    );

    /// The heights the tool travels at, each with what it is measured from,
    /// its work Z and how far above the stock that is.
    fn heights_section(
        &self,
        setup: &CamSetup,
        active: &[&OpState],
        sf: &SetupFrame,
        say: &Say<'_>,
        html: &mut String,
    );

    /// An operation: its values, its time and its toolpath, all its copies
    /// in one picture. `drawn`: the setup's frame and the program of the
    /// operations that are up to date.
    #[allow(clippy::too_many_arguments)]
    fn operation_section(
        &self,
        setup: &CamSetup,
        op: &OpState,
        drawn: (
            Option<&SetupFrame>,
            Option<(&Program, &[super::patterns::ProgramPlace])>,
        ),
        timeline: Option<&Value>,
        lathe: bool,
        say: &Say<'_>,
        html: &mut String,
    );
}

impl<K: Kernel> CamSanityCheckOps<K> for Document<K> {
    fn sanity_program(
        &self,
        setup: &CamSetup,
        query: &SanityCheckQuery,
        lathe: bool,
        say: &Say<'_>,
        flags: &mut Flags,
    ) -> Result<Option<ReviewedProgram>, ModelError> {
        let gate = PostGate {
            check: true,
            resolution: query.resolution,
            max_nodes: query.max_nodes,
            ..PostGate::default()
        };
        let id = SetupRef::Id(setup.id);
        let post = match self.cam_post_json(&id, None, None, None, None, &gate) {
            Ok(post) => post,
            Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
            Err(e) => {
                let why = say.sentence(&e.to_string());
                let text = say.fill("The program cannot be made: %1", &[&why]);
                flags.add(Level::Fail, PROGRAM, text);
                return Ok(None);
            }
        };
        // What the gate could not look at is never passed.
        for line in post["tool_changes_not_checked"]
            .as_str()
            .unwrap_or_default()
            .lines()
        {
            flags.add(Level::Unchecked, PROGRAM, say.sentence(line));
        }
        if post["blocked"] == true {
            for problem in post["checks"].as_array().into_iter().flatten() {
                let text = say.sentence(problem["message"].as_str().unwrap_or_default());
                let op = problem["operation"].as_u64().and_then(|id| {
                    let found = setup.operations.iter().find(|o| u64::from(o.id) == id)?;
                    Some((found.id, found.name.as_str()))
                });
                match op {
                    Some(op) => flags.of(Level::Fail, PROGRAM, op, text),
                    None => flags.add(Level::Fail, PROGRAM, text),
                }
            }
            return Ok(None);
        }
        for warning in post["warnings"].as_array().into_iter().flatten() {
            let text = say.sentence(warning.as_str().unwrap_or_default());
            flags.add(Level::Look, PROGRAM, text);
        }
        let (level, words) = if lathe {
            (
                Level::Unchecked,
                "The program can be made. What Simulate looks for is not checked for a turning setup.",
            )
        } else {
            (
                Level::Pass,
                "The program can be made, and Simulate finds no problem that would hold it.",
            )
        };
        flags.add(level, PROGRAM, say.t(words));
        let text = post["text"].as_str().unwrap_or_default().to_owned();
        let units = serde_json::from_value(post["units"].clone())
            .unwrap_or_else(|_| Self::cam_post_settings(setup).units);
        // The program's operations one by one, a pattern's copies too.
        let timeline = match self.cam_timeline_json(&id, None) {
            Err(ModelError::Cancelled) => return Err(ModelError::Cancelled),
            other => other.unwrap_or_default(),
        };
        let operations = timeline["operations"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|o| {
                Some(ReviewedOperation {
                    id: o["id"].as_u64()? as u32,
                    name: o["name"].as_str()?.to_owned(),
                    copy: o["copy"].as_u64().map(|c| c as u32),
                })
            })
            .collect();
        Ok(Some(ReviewedProgram {
            text,
            setup: setup.id,
            name: setup.name.clone(),
            operations,
            dialect: post["dialect"].as_str().unwrap_or_default().to_owned(),
            label: post["label"].as_str().unwrap_or_default().to_owned(),
            units,
        }))
    }

    fn coolant_flags(
        &self,
        setup: &CamSetup,
        active: &[&OpState],
        say: &Say<'_>,
        flags: &mut Flags,
    ) {
        // The operations by their coolant, in the order they first come.
        let mut groups: Vec<(Coolant, Vec<&OpState>)> = Vec::new();
        for &op in active {
            match groups.iter_mut().find(|(c, _)| *c == op.coolant) {
                Some((_, ops)) => ops.push(op),
                None => groups.push((op.coolant, vec![op])),
            }
        }
        let most = groups.iter().map(|(_, ops)| ops.len()).max().unwrap_or(0);
        let largest: Vec<Coolant> = groups
            .iter()
            .filter(|(_, ops)| ops.len() == most)
            .map(|(c, _)| *c)
            .collect();
        match (groups.len(), &largest[..]) {
            (0, _) => {}
            (1, [one, ..]) => {
                let word = say.t(coolant_word(*one));
                let text = say.fill("Every active operation has the same coolant: %1.", &[&word]);
                flags.add(Level::Pass, COOLANT, text);
            }
            (_, [usual]) => {
                let rest = say.t(coolant_word(*usual));
                for (coolant, ops) in groups.iter().filter(|(c, _)| c != usual) {
                    for op in ops {
                        let word = say.t(coolant_word(*coolant));
                        let text =
                            say.fill("%1, while the other operations have %2.", &[&word, &rest]);
                        flags.of(Level::Look, COOLANT, op.named(), text);
                    }
                }
            }
            _ => {
                let all: Vec<String> = groups
                    .iter()
                    .map(|(coolant, ops)| {
                        let names: Vec<&str> = ops.iter().map(|o| o.name.as_str()).collect();
                        format!("{} ({})", say.t(coolant_word(*coolant)), names.join(", "))
                    })
                    .collect();
                let text = say.fill(
                    "The operations have different coolants, none of them more often than the others: %1.",
                    &[&all.join("; ")],
                );
                flags.add(Level::Look, COOLANT, text);
            }
        }

        let found = self.stock_found(setup);
        let Some(material) = found.material() else {
            let text = say.t("The stock's material is not known, so its coolant cannot be judged.");
            flags.add(Level::Unchecked, MATERIAL, text);
            return;
        };
        let Some(group) = found.cut().group else {
            let text = say.fill(
                "The stock's material %1 is in no cutting group, so its coolant cannot be judged.",
                &[&material.name],
            );
            flags.add(Level::Unchecked, MATERIAL, text);
            return;
        };
        for op in active {
            let word = say.t(coolant_word(op.coolant));
            let (level, text) = match suits(group, op.coolant) {
                Suits::Yes => (
                    Level::Pass,
                    say.fill("%1 with %2 is a usual pair.", &[&word, &material.name]),
                ),
                Suits::No(why) => {
                    let why = say.t(why);
                    let values = [word.as_str(), &material.name, &why];
                    (
                        Level::Fail,
                        say.fill(
                            "The coolant does not go with the material: %1 with %2. %3",
                            &values,
                        ),
                    )
                }
                Suits::NoRule => (
                    Level::Unchecked,
                    say.fill(
                        "%1 with %2: there is no reviewed rule for this pair.",
                        &[&word, &material.name],
                    ),
                ),
            };
            flags.of(level, MATERIAL, op.named(), text);
        }
    }

    fn leftover_flags(
        &self,
        setup: &CamSetup,
        active: &[&OpState],
        cut: &CheckedCut,
        say: &Say<'_>,
        flags: &mut Flags,
    ) {
        let Some(left) = &cut.left else {
            let text =
                say.t("Not checked: the setup machines no bodies to compare the stock with.");
            flags.add(Level::Unchecked, LEFTOVER, text);
            return;
        };
        let (expected, within) = (say.length(cut.leftover), say.length(cut.tolerance));
        // The most any operation leaves on purpose, when they do not agree.
        let meant = setup
            .operations
            .iter()
            .filter(|o| active.iter().any(|s| s.id == o.id))
            .flat_map(|o| [&o.stock_to_leave, &o.axial_stock_to_leave])
            .filter_map(|v| self.cam_value(v, ValueKind::Length).ok().flatten())
            .fold(0.0, f64::max);
        match &left.worst {
            None => {
                let text = say.fill(
                    "Nothing is left above the part beyond the expected %1 within %2.",
                    &[&expected, &within],
                );
                flags.add(Level::Pass, LEFTOVER, text);
            }
            Some(worst) => {
                let thick = say.length(worst.thickness);
                let at = worst.at.map(|v| say.number(v));
                let maybe_meant = !cut.agreed && worst.thickness <= meant + cut.tolerance;
                let (level, english, last) = if maybe_meant {
                    (
                        Level::Look,
                        "Up to %1 is left above the part, the thickest at X %2 Y %3 Z %4. The operations leave different amounts on purpose, up to %5, so this may be meant.",
                        say.length(meant),
                    )
                } else if left.beyond_reach {
                    (
                        Level::Fail,
                        "At least %1 is left above the part, the thickest at X %2 Y %3 Z %4. Expected: %5 within %6.",
                        expected,
                    )
                } else {
                    (
                        Level::Fail,
                        "Up to %1 is left above the part, the thickest at X %2 Y %3 Z %4. Expected: %5 within %6.",
                        expected,
                    )
                };
                let values = [thick.as_str(), &at[0], &at[1], &at[2], &last, &within];
                flags.add(level, LEFTOVER, say.fill(english, &values));
            }
        }
        if left.area_not_judged > 0.0 {
            let area = if say.units.name() == "in" {
                format!("{} in\u{b2}", rounded(left.area_not_judged / (25.4 * 25.4)))
            } else {
                format!("{} mm\u{b2}", rounded(left.area_not_judged))
            };
            let text = say.fill(
                "%1 of the part lies over an undercut and cannot be judged from above.",
                &[&area],
            );
            flags.add(Level::Unchecked, LEFTOVER, text);
        }
    }

    fn stock_section(
        &self,
        setup: &CamSetup,
        frame: Option<&SetupFrame>,
        told: &Value,
        lathe: bool,
        say: &Say<'_>,
        html: &mut String,
    ) {
        html.push_str(&format!(
            "<h2>{}</h2>\n{TABLE}",
            esc(&say.t("Stock and work zero"))
        ));
        let mut row = |label: &str, value: &str| {
            html.push_str(&format!(
                "<tr><th>{}</th><td>{}</td></tr>\n",
                esc(&say.t(label)),
                esc(value)
            ));
        };
        if let Some(sf) = frame {
            let size = [0, 1, 2].map(|k| say.number(sf.stock_max[k] - sf.stock_min[k]));
            let unit = say.units.name();
            let size = match sf.round_bar() {
                Some(bar) => format!(
                    "{}: \u{d8}{} x {} {unit}",
                    say.t([
                        "Round bar along X",
                        "Round bar along Y",
                        "Round bar along Z"
                    ][bar.axis]),
                    say.number(2.0 * bar.radius()),
                    say.number(bar.length()),
                ),
                None => format!("X {} x Y {} x Z {} {unit}", size[0], size[1], size[2]),
            };
            row("Stock size", &size);
        }
        let material = self
            .stock_found(setup)
            .material()
            .map_or_else(|| say.t("Material not known"), |m| m.name.clone());
        row("Stock material", &material);
        if !lathe {
            row("Work zero", &work_zero_words(&setup.wcs.origin));
        }
        row(
            "Work offset",
            &format!("G{}", 53 + u32::from(setup.work_offset.clamp(1, 6))),
        );
        if let Some(error) = told["work"]["error"].as_str() {
            row("The setup", &say.sentence(error));
        }
        html.push_str("</table>\n");
        if let Some(sf) = frame {
            html.push_str(&format!(
                "<p>{}</p>\n<p>{}</p>\n<p>{}</p>\n",
                esc(&say.t("The numbers at the sides are measured from the work zero.")),
                stock_picture(sf, View::Top, say.units, say.w),
                stock_picture(sf, View::Front, say.units, say.w)
            ));
        }
    }

    fn heights_section(
        &self,
        setup: &CamSetup,
        active: &[&OpState],
        sf: &SetupFrame,
        say: &Say<'_>,
        html: &mut String,
    ) {
        let top = sf.stock_max[2];
        html.push_str(&format!(
            "<h2>{}</h2>\n{TABLE}<tr>",
            esc(&say.t("Heights to measure"))
        ));
        for head in [
            "Height name",
            "Which operation",
            "Set to",
            "Measured from",
            "Z from the work zero",
            "Above the stock top",
        ] {
            html.push_str(&format!("<th>{}</th>", esc(&say.t(head))));
        }
        html.push_str("</tr>\n");
        let mut row = |name: &str, operations: &str, set: &str, from: &str, z: f64| {
            html.push_str(&format!(
                "<tr><th>{}</th><td>{}</td><td>{}</td><td>{}</td><td>Z {}</td><td>{}</td></tr>\n",
                esc(&say.t(name)),
                esc(operations),
                esc(set),
                esc(&say.t(from)),
                say.length(z),
                say.length(z - top)
            ));
        };
        let length =
            |v: &Option<crate::cam::CamValue>| self.cam_value(v, ValueKind::Length).ok().flatten();
        row("The stock top", "", "", "The work zero", top);
        if let Some(safe) = length(&Some(setup.safe_height.clone())) {
            let set = say.length(safe);
            let raised = sf.clamp_z.is_some_and(|c| c > top + safe + 1e-9);
            let set = match raised {
                true => say.fill("%1, raised to the Clamp Height", &[&set]),
                false => set,
            };
            row("Safe Height", "", &set, "The stock top", sf.safe_z);
        }
        if let Some(clamp) = sf.clamp_z {
            let set = say.length(clamp);
            row("Clamp Height", "", &set, "The work zero", clamp);
        }
        // The operations with the same heights together.
        type Heights = [Option<(f64, String, &'static str)>; 3];
        let mut same: Vec<(Heights, Vec<&str>)> = Vec::new();
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m));
        for op in setup
            .operations
            .iter()
            .filter(|o| active.iter().any(|s| s.id == o.id))
        {
            let tool = machine.and_then(|m| m.tools.get(op.tool));
            let Ok(levels) = self.cam_op_levels_with(op, sf, tool) else {
                continue;
            };
            // Typed it is a work Z; else what it follows from.
            let of = |typed: &Option<crate::cam::CamValue>, z: f64, from: &'static str| {
                let typed = length(typed);
                match typed {
                    Some(v) if v < z - 1e-9 => {
                        let set = say.length(v);
                        let set = say.fill("%1, raised to the Clamp Height", &[&set]);
                        (z, set, "The work zero")
                    }
                    Some(v) => (z, say.length(v), "The work zero"),
                    None => {
                        let above = if from == "The stock top" {
                            z - top
                        } else {
                            z - levels.top
                        };
                        (
                            z,
                            say.fill("Automatic value, %1", &[&say.length(above)]),
                            from,
                        )
                    }
                }
            };
            let drill = matches!(op.kind, OperationKind::Drill { .. });
            let heights: Heights = [
                Some(of(&op.heights.clearance, levels.clearance, "The stock top")),
                Some(of(
                    &op.heights.retract,
                    levels.retract,
                    "The operation's Top",
                )),
                levels
                    .feed
                    .filter(|_| !drill)
                    .map(|z| of(&op.heights.feed, z, "The work zero")),
            ];
            match same.iter_mut().find(|(h, _)| *h == heights) {
                Some((_, names)) => names.push(&op.name),
                None => same.push((heights, vec![op.name.as_str()])),
            }
        }
        for (heights, names) in &same {
            let names = names.join(", ");
            for (name, height) in ["Clearance Height", "Retract Height", "Feed Height"]
                .iter()
                .zip(heights)
            {
                if let Some((z, set, from)) = height {
                    row(name, &names, set, from, *z);
                }
            }
        }
        html.push_str(&format!(
            "</table>\n<p>{}</p>\n",
            esc(&say.fill(
                "The tool travels between operations at Z %1, which is %2 above the stock top, lifts to the Retract Height between cuts, and changes from rapid to feed at the Feed Height, or at the Retract Height where no Feed Height is set.",
                &[&say.length(sf.safe_z), &say.length(sf.safe_z - top)],
            ))
        ));
        if sf.clamp_z.is_some() {
            html.push_str(&format!(
                "<p>{}</p>\n",
                esc(&say.t("Moves across that do not cut never go below the Clamp Height."))
            ));
        }
    }

    fn operation_section(
        &self,
        setup: &CamSetup,
        op: &OpState,
        (frame, built): (
            Option<&SetupFrame>,
            Option<(&Program, &[super::patterns::ProgramPlace])>,
        ),
        timeline: Option<&Value>,
        lathe: bool,
        say: &Say<'_>,
        html: &mut String,
    ) {
        html.push_str(&format!("<h3>{}</h3>\n{TABLE}", esc(&op.name)));
        let mut row = |label: &str, value: &str| {
            if !value.is_empty() {
                html.push_str(&format!(
                    "<tr><th>{}</th><td>{}</td></tr>\n",
                    esc(&say.t(label)),
                    esc(value)
                ));
            }
        };
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m));
        let own = setup.operations.iter().find(|o| o.id == op.id);
        if let (Some(machine), Some(own)) = (machine, own) {
            let tool = machine.tools.get(own.tool);
            let name = tool.map_or("", |t| t.name.as_str());
            row("Tool used", &format!("T{} {name}", own.tool));
            if !lathe && let Some((feed, plunge)) = self.sheet_feeds(setup, machine, own) {
                let feed = feed.map(|f| say.units.feed(f)).unwrap_or_default();
                row("Cutting feed", &feed);
                row("Plunge feed", &say.units.feed(plunge));
            }
        }
        // Its copies one by one in the timeline: their times together.
        let times: Vec<&Value> = timeline
            .and_then(|t| t["operations"].as_array())
            .into_iter()
            .flatten()
            .filter(|o| o["id"].as_u64() == Some(u64::from(op.id)))
            .collect();
        // The toolpath that is drawn has its speed too, when not every
        // operation is up to date.
        let mut from: Option<(u32, [f64; 3])> = None;
        let mut paths: Vec<Drawn<'_>> = Vec::new();
        let mut speed = times
            .first()
            .and_then(|o| o["spindle_rpm"].as_f64())
            .unwrap_or(0.0);
        if let Some((program, places)) = built.filter(|_| op.up_to_date()) {
            for (o, place) in program.operations.iter().zip(places) {
                let Some(first) = o.toolpath.moves.first() else {
                    continue;
                };
                // As the stock simulation takes it: from where the tool was,
                // or above the first point after a tool change.
                let to = first.to();
                let start = match from {
                    Some((tool, at)) if tool == o.tool.number => at,
                    _ => [to[0], to[1], to[2].max(program.safe_z)],
                };
                from = o
                    .toolpath
                    .moves
                    .last()
                    .map(|last| (o.tool.number, last.to()));
                if place.id == op.id {
                    speed = o.spindle_rpm;
                    paths.push(Drawn {
                        from: start,
                        path: &o.toolpath,
                    });
                }
            }
        }
        if speed > 0.0 {
            row("Spindle speed", &format!("{} rpm", speed.round()));
        }
        row("Coolant type", &say.t(coolant_word(op.coolant)));
        if paths.len() > 1 {
            row("Pattern copies", &paths.len().to_string());
        }
        if !times.is_empty() {
            let time: f64 = times.iter().filter_map(|o| o["duration"].as_f64()).sum();
            row("Run time", &clock(time));
        }
        html.push_str("</table>\n");
        let places = frame.and_then(|sf| self.cam_stock_places(setup, sf).ok());
        match (frame, places, paths.is_empty()) {
            (Some(sf), Some(places), false) => {
                for view in [View::Top, View::Front] {
                    html.push_str(&format!(
                        "<p>{}</p>\n",
                        path_picture(sf, &places, &paths, view, say.units, say.w)
                    ));
                }
            }
            _ => html.push_str(&format!(
                "<p>{}</p>\n",
                esc(&say.t(match lathe {
                    true => "No picture for a turning setup.",
                    false => "No picture: the toolpath is not up to date.",
                }))
            )),
        }
    }
}

/// An area to three figures or so: it is counted in nodes of a grid.
fn rounded(area: f64) -> String {
    if area >= 10.0 {
        format!("{}", area.round())
    } else {
        format!("{area:.2}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is filled in keeps its own `%`, and a coolant without a rule is
    /// never said to suit.
    #[test]
    fn words_are_filled_once_and_a_pair_without_a_rule_is_unchecked() {
        assert_eq!(fill("%1 of %2, 5 %", &["50 %2", "a"]), "50 %2 of a, 5 %");
        assert_eq!(fill("%3 é%", &["a"]), "%3 é%");
        for coolant in [Coolant::Flood, Coolant::Mist] {
            assert!(matches!(suits(WorkMaterial::Mdf, coolant), Suits::No(_)));
        }
        assert_eq!(suits(WorkMaterial::Plastic, Coolant::Flood), Suits::NoRule);
        assert_eq!(suits(WorkMaterial::Steel1040, Coolant::Off), Suits::NoRule);
    }
}
