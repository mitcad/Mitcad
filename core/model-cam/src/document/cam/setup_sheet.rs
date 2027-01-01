// SPDX-License-Identifier: MIT
//! The `cam_setup_sheet` query (idea A9, docs/cam.md "Setup sheet"): a
//! setup's sheet for the operator as one HTML page to print: the machine,
//! the work zero and offset, the stock, the heights, the fixtures, the
//! program's code and whether it was posted, the tools in the order they
//! are loaded (stick-out, holder, how deep they go, the operations they cut
//! and their time), the operations with their speeds, feeds, coolant,
//! depths, times and notes, the manual G-code blocks where they stop the
//! program, the copies of the toolpath patterns, and the totals. Built
//! from the setup's program and timeline (`cam_timeline`), so it says what
//! the posted program does.
//!
//! Its words are English; the application gives them translated in
//! `labels` (setup sheets SS0): every one is in [`SHEET_LABELS`].
//!
//! Each setup's page is in its Program Units ([`super::sheet_units`]) and
//! names the parts it machines ([`super::sheet_parts`]) and the design's
//! version ([`super::sheet_head`], mitcad#7224).

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Map, Value, json};

use super::super::{Document, ModelError, invalid};
use super::my_post;
use super::sheet_head::SheetHead;
use super::sheet_parts::parts_html;
use super::sheet_units::{SheetUnits, degrees};
use crate::cam::ValueKind;
use crate::cam::engine::Coolant;
use crate::cam::sheet_version::SheetVersion;
use crate::cam::{
    CamOperation, CamSetup, OperationKind, SetupRef, StockPoint, ToolKind, WcsOrigin,
};
use crate::kernel::Kernel;

/// Every word the sheet writes that the application translates (SS0), in
/// English; `labels` maps each to its translation. The application asks for
/// the list (`cam_setup_sheet_labels`) and translates each as a message.
pub const SHEET_LABELS: &[&str] = &[
    "Setup notes",
    "Setup sheet",
    "This program",
    "Job summary",
    "Setup name",
    "Total cycle time",
    "Tools in the job",
    "Used in setups",
    "Seen from the front right",
    "Seen from above",
    "Machine name",
    "Work offset",
    "Work zero",
    "Stock size",
    "Round bar along X",
    "Round bar along Y",
    "Round bar along Z",
    "Stock top",
    "Stock material",
    "Safe Height",
    "Clamp Height",
    "Work probing",
    "The program probes the work zero first",
    "Fixtures used",
    "Cycle time",
    "Tool changes",
    "Program code",
    "Program file",
    "Last posted",
    "Not posted yet",
    "Post status",
    "The toolpaths changed after that post: post again before running it",
    "Up to date",
    "Tools loaded",
    "Tool assemblies",
    "Gauge length",
    "Holder not known",
    "Dashed line: the stock top when the tool is at its deepest cut.",
    "The pictures are not to one scale.",
    "Tool number",
    "Tool description",
    "Tool diameter",
    "Flute count",
    "Tool stick-out",
    "Flutes long",
    "Deepest point",
    "Tool holder",
    "Vendor and part",
    "Used by",
    "Run time",
    "Cuts deeper than its flutes are long",
    "Operation name",
    "Spindle speed",
    "Cutting feed",
    "Plunge feed",
    "Coolant type",
    "Operations in order",
    "Lowest point",
    "XY range",
    "Range in X",
    "Range in Y",
    "Range in Z",
    "Stock to leave",
    "Step down",
    "Operation notes",
    "Coolant off",
    "Flood coolant",
    "Mist coolant",
    "Air blast",
    "On walls",
    "On floors",
    "Manual G-code block",
    "The program stops here (M0)",
    "Optional stop (M1)",
    "Pattern copies",
    "Pattern name",
    "Copy number",
    "Shift in X",
    "Shift in Y",
    "Turn angle",
    "Made by MitCad from the setup's program as it posts now.",
    // The unit, the parts and the version (mitcad#7224).
    "All lengths in millimeters, feeds in mm/min",
    "All lengths in inches, feeds in in/min",
    "Program units",
    "Design version",
    "Design saved on",
    "Design not saved",
    "Part name",
    "Part number",
    "Part revision",
    "Part description",
    "Part material",
    "Material cut",
    "Part quantity",
    "Count in the setup",
    "Project name",
    "Part author",
    "The setup cuts another material than the part's own:",
    "The part's own material, by the design:",
];

/// One setup's part of a sheet, and what the job summary lists of it.
pub(crate) struct SheetSection {
    index: usize,
    id: u32,
    name: String,
    title: String,
    html: String,
    code: Option<String>,
    machine: String,
    /// The unit its page is in.
    units: SheetUnits,
    work_offset: String,
    /// Its cycle time (s).
    total: f64,
    /// Its post state in words, and whether it warns.
    post_status: (String, bool),
    /// Its tools in the order they are loaded: number, description.
    tools: Vec<(u32, String)>,
}

/// The job summary (SS5) heading a sheet of several setups: the setups
/// with their machine, program units, work offset, program code, cycle
/// time and post state, the total cycle time, and every tool with the
/// setups it cuts in.
fn job_summary(title: &str, head: &SheetHead, sections: &[SheetSection], w: &Words<'_>) -> String {
    let mut html = format!(
        "<h1>{}</h1>\n<h2>{}</h2>\n{}<table>\n<tr>",
        esc(title),
        esc(&w.t("Job summary")),
        head.version_line()
    );
    for h in [
        "Setup name",
        "Machine name",
        "Program units",
        "Work offset",
        "Program code",
        "Cycle time",
        "Post status",
    ] {
        html.push_str(&format!("<th>{}</th>", esc(&w.t(h))));
    }
    html.push_str("</tr>\n");
    for s in sections {
        html.push_str(&format!(
            "<tr><td class=\"text\">{}</td><td class=\"text\">{}</td><td>{}</td><td>{}</td><td class=\"code-cell\">{}</td><td>{}</td><td class=\"text{}\">{}</td></tr>\n",
            esc(&s.name),
            esc(&s.machine),
            s.units.name(),
            esc(&s.work_offset),
            esc(s.code.as_deref().unwrap_or("")),
            clock(s.total),
            if s.post_status.1 { " warn" } else { "" },
            esc(&s.post_status.0),
        ));
    }
    let total: f64 = sections.iter().map(|s| s.total).sum();
    html.push_str(&format!(
        "</table>\n<table class=\"facts\"><tr><th>{}</th><td>{}</td></tr></table>\n",
        esc(&w.t("Total cycle time")),
        clock(total)
    ));
    // Every tool once, by its number and description, with its setups.
    let mut tools: Vec<(u32, String, Vec<String>)> = Vec::new();
    for s in sections {
        for (number, name) in &s.tools {
            match tools.iter_mut().find(|t| t.0 == *number && t.1 == *name) {
                Some(t) => {
                    if !t.2.contains(&s.name) {
                        t.2.push(s.name.clone());
                    }
                }
                None => tools.push((*number, name.clone(), vec![s.name.clone()])),
            }
        }
    }
    tools.sort_by_key(|t| t.0);
    html.push_str(&format!(
        "<h2>{}</h2>\n<table>\n<tr><th>{}</th><th>{}</th><th>{}</th></tr>\n",
        esc(&w.t("Tools in the job")),
        esc(&w.t("Tool number")),
        esc(&w.t("Tool description")),
        esc(&w.t("Used in setups")),
    ));
    for (number, name, setups) in tools {
        html.push_str(&format!(
            "<tr><td>T{number}</td><td class=\"text\">{}</td><td class=\"text\">{}</td></tr>\n",
            esc(&name),
            esc(&setups.join(", "))
        ));
    }
    html.push_str("</table>\n");
    html
}

/// The sheet's words, translated where `labels` gives them.
pub(crate) struct Words<'a>(pub(super) Option<&'a Map<String, Value>>);

impl Words<'_> {
    pub(super) fn t(&self, english: &str) -> String {
        debug_assert!(
            SHEET_LABELS.contains(&english)
                || super::sanity_check::SANITY_LABELS.contains(&english),
            "{english}"
        );
        self.0
            .and_then(|m| m.get(english))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(english)
            .to_owned()
    }
}

/// Commands and queries of this file, on a document.
pub trait CamSetupSheetCommands<K: Kernel> {
    /// The `cam_setup_sheet_labels` query: the sheet's words in English
    /// ([`SHEET_LABELS`]) and the Sanity Check's, for the application to
    /// translate (SS0).
    fn cam_setup_sheet_labels_json(&self) -> Value;

    /// Every setup of the design in its order, for a sheet of the whole
    /// job (SS5).
    fn cam_setup_refs(&self) -> Vec<SetupRef>;

    /// The `cam_setup_sheet` query (the module's documentation): one page
    /// of the `setups` given, in their order (SS5: all of them for the
    /// whole job): `{setups, title, html, codes}`; with one setup also
    /// `{setup, code}` as before. `title` heads the page: the design's name
    /// and the setup's with one setup, the design's (else "Setup sheet")
    /// with more, a job summary first then each setup on a page of its
    /// own. `codes`: each milling program's code by its setup's id (SS1d;
    /// none on a lathe). `labels`: the sheet's words translated
    /// ([`SHEET_LABELS`]); `pictures`: places for the setups' pictures
    /// (SS4); `current`: the setup whose program was just posted, marked
    /// "This program" and in the units it was posted in; `version`: the
    /// design's version, named on every page (without it the day the
    /// design was saved, or that it is not).
    fn cam_setup_sheet_json(
        &self,
        setups: &[SetupRef],
        design: Option<&str>,
        version: Option<&SheetVersion>,
        labels: Option<&Map<String, Value>>,
        pictures: bool,
        current: Option<&SetupRef>,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamSetupSheetCommands<K> for Document<K> {
    fn cam_setup_sheet_labels_json(&self) -> Value {
        let sanity = super::sanity_check::SANITY_LABELS;
        let labels = [SHEET_LABELS, sanity].concat();
        json!({"labels": labels})
    }

    fn cam_setup_refs(&self) -> Vec<SetupRef> {
        self.state()
            .cam
            .setups
            .iter()
            .map(|s| SetupRef::Id(s.id))
            .collect()
    }

    fn cam_setup_sheet_json(
        &self,
        setups: &[SetupRef],
        design: Option<&str>,
        version: Option<&SheetVersion>,
        labels: Option<&Map<String, Value>>,
        pictures: bool,
        current: Option<&SetupRef>,
    ) -> Result<Value, ModelError> {
        let w = Words(labels);
        let head = SheetHead::new(self, design, version, &w);
        if setups.is_empty() {
            return Err(invalid("No setup to make a sheet of."));
        }
        let current = current.map(|c| self.cam_setup_index(c)).transpose()?;
        let mut sections = Vec::new();
        for setup in setups {
            let index = self.cam_setup_index(setup)?;
            if sections.iter().any(|s: &SheetSection| s.index == index) {
                continue;
            }
            let made = self.sheet_section(
                index,
                &head,
                &w,
                pictures,
                current == Some(index),
                setups.len() > 1,
            );
            sections.push(match made {
                // In a sheet of several setups, one that cannot go on
                // paper (no operations, no machine) is a page saying why,
                // never the whole job's sheet refused (SS5: a Post writes
                // it).
                Err(ModelError::Invalid(why)) if setups.len() > 1 => {
                    self.sheet_section_refused(index, &head, &why, current == Some(index))
                }
                made => made?,
            });
        }
        let title = match (sections.as_slice(), &head.design) {
            ([one], _) => one.title.clone(),
            (_, Some(d)) => d.clone(),
            (_, None) => w.t("Setup sheet"),
        };
        let one_code = match sections.as_slice() {
            [one] => one.code.as_deref(),
            _ => None,
        };
        let mut html = format!(
            "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{t}</title>\n<style>\n{STYLE}{foot}</style></head><body>\n",
            t = esc(&title),
            foot = head.paper_foot(&title, one_code)
        );
        if sections.len() > 1 {
            html.push_str(&job_summary(&title, &head, &sections, &w));
        }
        for section in &sections {
            html.push_str(&section.html);
        }
        html.push_str(&format!(
            "<p class=\"foot\">{}</p>\n</body></html>\n",
            esc(&w.t("Made by MitCad from the setup's program as it posts now."))
        ));
        let codes: Map<String, Value> = sections
            .iter()
            .filter_map(|s| Some((s.id.to_string(), json!(s.code.clone()?))))
            .collect();
        let ids: Vec<u32> = sections.iter().map(|s| s.id).collect();
        let mut answer = json!({"setups": ids, "title": title, "html": html, "codes": codes});
        if let [one] = sections.as_slice() {
            answer["setup"] = json!(one.id);
            if let Some(code) = &one.code {
                answer["code"] = json!(code);
            }
        }
        Ok(answer)
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamSetupSheetOps<K: Kernel> {
    /// A setup's page in a sheet of several when its part cannot be made:
    /// its name and the reason, its post status the reason.
    fn sheet_section_refused(
        &self,
        index: usize,
        head: &SheetHead,
        why: &str,
        current: bool,
    ) -> SheetSection;

    /// The unit of a setup's page: its Program Units; for the program just
    /// posted (`current`) those it was posted in.
    fn sheet_units(&self, setup: &CamSetup, current: bool) -> crate::cam::engine::Units;

    /// One setup's part of the sheet (the module's documentation): its
    /// heading, facts, pictures' places, copies, tools and operations, in a
    /// `<section>` (on a page of its own when `paged`), and what the job
    /// summary lists of it.
    fn sheet_section(
        &self,
        index: usize,
        head: &SheetHead,
        w: &Words<'_>,
        pictures: bool,
        current: bool,
        paged: bool,
    ) -> Result<SheetSection, ModelError>;

    /// The tools' pictures (SS3, [`super::sheet_tools`]) in a row under
    /// the tools' table: one scale for all unless the shortest would be
    /// too small, then each its own (said under them).
    fn sheet_tool_pictures(
        &self,
        tools: &[(u32, &crate::cam::CamTool, Option<f64>)],
        units: SheetUnits,
        w: &Words<'_>,
        html: &mut String,
    );

    /// An operation's cutting feed and plunge feed as the program cuts
    /// them: its own, else its tool's for the setup's material. A drilling
    /// drills at its plunge feed: no cutting feed.
    fn sheet_feeds(
        &self,
        setup: &CamSetup,
        machine: &crate::cam::CamMachine,
        op: &CamOperation,
    ) -> Option<(Option<f64>, f64)>;

    /// An operation's stock to leave (wall, floor) and step down, as it
    /// set them (empty where it left them to the defaults).
    fn sheet_leave_and_step(
        &self,
        op: &CamOperation,
        units: SheetUnits,
        w: &Words<'_>,
    ) -> (String, String);

    /// The copies of the setup's toolpath patterns (PT1) as a table: each
    /// copy's work offset and where it is from copy 1.
    fn sheet_copies(
        &self,
        setup: &CamSetup,
        run: Option<&super::SetupRun<'_>>,
        timeline: &Value,
        units: SheetUnits,
        w: &Words<'_>,
        html: &mut String,
    );
}

impl<K: Kernel> CamSetupSheetOps<K> for Document<K> {
    fn sheet_units(&self, setup: &CamSetup, current: bool) -> crate::cam::engine::Units {
        let mut posted = self.state().cam.posted.iter();
        posted
            .find(|p| current && p.setup == setup.id)
            .map_or_else(|| Self::cam_post_settings(setup).units, |p| p.units)
    }

    fn sheet_section_refused(
        &self,
        index: usize,
        head: &SheetHead,
        why: &str,
        current: bool,
    ) -> SheetSection {
        let setup = &self.state().cam.setups[index];
        let title = head.title(&setup.name);
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m));
        // The names in the reason stay as written, its lengths are the
        // sheet's.
        let units = SheetUnits::from(self.sheet_units(setup, current));
        let mut names: Vec<String> = setup.operations.iter().map(|op| op.name.clone()).collect();
        names.push(setup.name.clone());
        if let Some(machine) = machine {
            names.push(machine.machine.name.clone());
            names.extend(machine.tools.tools.iter().map(|t| t.name.clone()));
        }
        let why = units.sentence(why, &names);
        let machine = machine.map(|m| m.machine.name.clone()).unwrap_or_default();
        SheetSection {
            index,
            id: setup.id,
            name: setup.name.clone(),
            html: format!(
                "<section class=\"setup paged\">\n<h1>{}</h1>\n<p class=\"warn\">{}</p>\n{}</section>\n",
                esc(&title),
                esc(&why),
                head.version_line()
            ),
            title,
            code: None,
            machine,
            units,
            work_offset: String::new(),
            total: 0.0,
            post_status: (why, true),
            tools: Vec::new(),
        }
    }

    fn sheet_section(
        &self,
        index: usize,
        head: &SheetHead,
        w: &Words<'_>,
        pictures: bool,
        current: bool,
        paged: bool,
    ) -> Result<SheetSection, ModelError> {
        let setup_ref = SetupRef::Id(self.state().cam.setups[index].id);
        let setup = &setup_ref;
        let timeline = self.cam_timeline_json(setup, None)?;
        let setup = &self.state().cam.setups[index];
        let lathe = self.cam_on_lathe(setup);
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m))
            .ok_or_else(|| invalid(super::NO_MACHINE))?;
        let title = head.title(&setup.name);
        let program_units = self.sheet_units(setup, current);
        let units = SheetUnits::from(program_units);
        // The milling program as it posts now: its operations line up with
        // the timeline's, and its code is the one the post writes.
        let run = match lathe {
            true => None,
            false => Some(self.compute_cam_setup(index, None)?),
        };
        let program = run
            .as_ref()
            .and_then(|run| self.cam_program(setup, run).ok());
        let dialect = setup
            .dialect
            .clone()
            .unwrap_or_else(|| machine.machine.controller.clone());
        // A post of the user's own by the dialect it was copied from (as
        // `cam_post`).
        let code_dialect = match self.cam_my_post(&dialect, false) {
            Ok(Some((post, _))) => post.base,
            _ => dialect.clone(),
        };
        let code = program.as_ref().map(|p| {
            my_post::program_code(
                &Self::cam_program_fingerprint_for_code(p),
                &code_dialect,
                program_units,
            )
        });
        // Where each program operation's toolpath goes (work coordinates,
        // arcs counted), and the whole program's: a quick check.
        let bounds: Vec<Option<([f64; 3], [f64; 3])>> = program
            .as_ref()
            .map(|p| p.operations.iter().map(|o| o.toolpath.bounds()).collect())
            .unwrap_or_default();
        let whole = bounds
            .iter()
            .flatten()
            .fold(None, |acc: Option<([f64; 3], [f64; 3])>, b| {
                Some(match acc {
                    None => *b,
                    Some((lo, hi)) => (
                        [0, 1, 2].map(|k| lo[k].min(b.0[k])),
                        [0, 1, 2].map(|k| hi[k].max(b.1[k])),
                    ),
                })
            });
        let stock_top = run
            .as_ref()
            .and_then(|r| r.frame.as_ref().ok())
            .map(|sf| sf.stock_max[2]);

        let mut html = String::new();
        html.push_str(&format!(
            "<section class=\"setup{}\">\n<h1>{}",
            if paged { " paged" } else { "" },
            esc(&title)
        ));
        if current {
            html.push_str(&format!(
                " <span class=\"this\">{}</span>",
                esc(&w.t("This program"))
            ));
        }
        if let Some(code) = &code {
            html.push_str(&format!(" <span class=\"code\">{}</span>", esc(code)));
        }
        html.push_str(&head.version_in_heading());
        html.push_str(&format!(
            "</h1>\n<p class=\"unit\">{}</p>\n",
            esc(&w.t(units.line()))
        ));
        // The setup's notes for the operator (SS2), as written.
        if !setup.notes.trim().is_empty() {
            html.push_str(&format!(
                "<div class=\"setup-notes\"><b>{}</b>\n{}</div>\n",
                esc(&w.t("Setup notes")),
                esc(setup.notes.trim())
            ));
        }

        // The parts it machines, by the design's properties.
        html.push_str(&parts_html(self, setup, head.design.as_deref(), w));

        // The setup at a glance.
        let mut rows: Vec<(String, String, bool)> = vec![
            (w.t("Machine name"), machine.machine.name.clone(), false),
            (
                w.t("Work offset"),
                timeline["work_offset"].as_str().unwrap_or("").to_owned(),
                false,
            ),
            (
                w.t("Work zero"),
                // On a lathe a stock or model point is the part's front.
                match &setup.wcs.origin {
                    WcsOrigin::Stock { .. } | WcsOrigin::Model { .. } if lathe => {
                        work_zero_words(&WcsOrigin::PartFront)
                    }
                    origin => work_zero_words(origin),
                },
                false,
            ),
        ];
        if let Some(sf) = run.as_ref().and_then(|r| r.frame.as_ref().ok()) {
            let size: Vec<String> = (0..3)
                .map(|k| units.number(sf.stock_max[k] - sf.stock_min[k]))
                .collect();
            rows.push((
                w.t("Stock size"),
                match sf.round_bar() {
                    // A round bar as it is bought (GitHub #2061).
                    Some(bar) => format!(
                        "{}: Ø{} x {} {}",
                        w.t([
                            "Round bar along X",
                            "Round bar along Y",
                            "Round bar along Z"
                        ][bar.axis]),
                        units.number(2.0 * bar.radius()),
                        units.number(bar.length()),
                        units.name()
                    ),
                    None => format!(
                        "X {} x Y {} x Z {} {}",
                        size[0],
                        size[1],
                        size[2],
                        units.name()
                    ),
                },
                false,
            ));
            rows.push((
                w.t("Stock top"),
                format!("Z {}", units.length(sf.stock_max[2])),
                false,
            ));
        }
        // The design's material by its name (mitcad#7215), never its cutting
        // group's.
        if let Some(material) = self.stock_found(setup).material() {
            rows.push((w.t("Stock material"), material.name.clone(), false));
        }
        if !lathe {
            if let Ok(Some(safe)) =
                self.cam_value(&Some(setup.safe_height.clone()), ValueKind::Length)
            {
                rows.push((
                    w.t("Safe Height"),
                    format!("Z {}", units.length(safe)),
                    false,
                ));
            }
            if let Ok(Some(clamp)) = self.cam_value(&setup.clamp_height, ValueKind::Length) {
                rows.push((
                    w.t("Clamp Height"),
                    format!("Z {}", units.length(clamp)),
                    false,
                ));
            }
            if setup.probe_work_zero {
                rows.push((
                    w.t("Work probing"),
                    w.t("The program probes the work zero first"),
                    false,
                ));
            }
            if !setup.fixtures.is_empty() {
                rows.push((
                    w.t("Fixtures used"),
                    self.cam_fixture_names(setup).join(", "),
                    false,
                ));
            }
        }
        if let Some((lo, hi)) = whole {
            rows.push((
                w.t("Lowest point"),
                format!("Z {}", units.length(lo[2])),
                false,
            ));
            for (k, label) in ["Range in X", "Range in Y", "Range in Z"]
                .iter()
                .enumerate()
            {
                rows.push((w.t(label), units.range(lo[k], hi[k]), false));
            }
        }
        rows.push((
            w.t("Cycle time"),
            clock(timeline["total"].as_f64().unwrap_or(0.0)),
            false,
        ));
        rows.push((
            w.t("Tool changes"),
            timeline["tool_changes"].as_u64().unwrap_or(0).to_string(),
            false,
        ));
        if let Some(code) = &code {
            rows.push((w.t("Program code"), code.clone(), false));
        }
        // The program last posted for the setup, and whether this one is
        // still it.
        let mut post_status = (w.t("Not posted yet"), false);
        match self.state().cam.posted.iter().find(|p| p.setup == setup.id) {
            None => rows.push((w.t("Last posted"), w.t("Not posted yet"), false)),
            Some(last) => {
                if let Some(file) = last.file.as_deref().filter(|f| !f.is_empty()) {
                    rows.push((w.t("Program file"), file.to_owned(), false));
                }
                rows.push((
                    w.t("Last posted"),
                    [last.date.as_str(), last.mitcad.as_str()]
                        .iter()
                        .filter(|s| !s.is_empty())
                        .copied()
                        .collect::<Vec<_>>()
                        .join(", "),
                    false,
                ));
                // By the code when the record has one; a record from before
                // by the program's fingerprint (a program written anyway
                // past the post gate then reads as changed).
                let changed = match (&last.code, &code, &program) {
                    (Some(was), Some(now), _) => was != now || last.dialect != dialect,
                    (None, _, Some(p)) => {
                        last.program != my_post::fingerprint("mitcad-cam-posted-program", p)
                    }
                    _ => false,
                };
                post_status = if changed {
                    (
                        w.t("The toolpaths changed after that post: post again before running it"),
                        true,
                    )
                } else {
                    (w.t("Up to date"), false)
                };
                rows.push((w.t("Post status"), post_status.0.clone(), post_status.1));
            }
        }
        // Beside the facts, the places of the setup's pictures (SS4) the
        // application renders and puts in (a milling setup's, when asked).
        html.push_str("<div class=\"head\">\n<table class=\"facts\">\n");
        for (k, v, warn) in &rows {
            html.push_str(&format!(
                "<tr><th>{}</th><td{}>{}</td></tr>\n",
                esc(k),
                if *warn { " class=\"warn\"" } else { "" },
                esc(v)
            ));
        }
        html.push_str("</table>\n");
        if pictures && !lathe {
            html.push_str(&format!(
                "<!--mitcad pictures {}--><div class=\"pictures\">",
                setup.id
            ));
            for (key, label) in [
                ("iso", "Seen from the front right"),
                ("top", "Seen from above"),
            ] {
                let label = esc(&w.t(label));
                html.push_str(&format!(
                    "<figure><img data-mitcad-picture=\"{key}-{id}\" alt=\"{label}\"><figcaption>{label}</figcaption></figure>",
                    id = setup.id
                ));
            }
            html.push_str(&format!("</div><!--/mitcad pictures {}-->\n", setup.id));
        }
        html.push_str("</div>\n");

        // The toolpath patterns' copies: where each is and its work offset.
        if !lathe {
            self.sheet_copies(setup, run.as_ref(), &timeline, units, w, &mut html);
        }

        let ops = timeline["operations"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let program_ops = program.as_ref().map(|p| p.operations.as_slice());
        // The lowest Z of each program operation.
        let lowest: Vec<Option<f64>> = bounds.iter().map(|b| b.map(|b| b.0[2])).collect();

        // The tools in the order they are loaded.
        html.push_str(&format!(
            "<h2>{}</h2>\n<table>\n<tr>",
            esc(&w.t("Tools loaded"))
        ));
        let tool_heads: &[&str] = if lathe {
            &["Tool number", "Tool description", "Used by", "Run time"]
        } else {
            &[
                "Tool number",
                "Tool description",
                "Tool diameter",
                "Flute count",
                "Tool stick-out",
                "Flutes long",
                "Deepest point",
                "Tool holder",
                "Vendor and part",
                "Used by",
                "Run time",
            ]
        };
        for h in tool_heads {
            html.push_str(&format!("<th>{}</th>", esc(&w.t(h))));
        }
        html.push_str("</tr>\n");
        // The milling tools for their pictures (SS3): the tool, its
        // number and how deep below the stock's top it cuts.
        let mut pictured: Vec<(u32, &crate::cam::CamTool, Option<f64>)> = Vec::new();
        for t in timeline["tools"].as_array().cloned().unwrap_or_default() {
            let number = t["number"].as_u64().unwrap_or(0) as u32;
            let mut names: Vec<String> = Vec::new();
            let mut deepest: Option<f64> = None;
            for (k, o) in ops.iter().enumerate() {
                if o["tool"]["number"].as_u64() != Some(u64::from(number)) {
                    continue;
                }
                // An operation once, by its own name (not each copy's).
                let name = o["id"]
                    .as_u64()
                    .and_then(|id| setup.operations.iter().find(|op| u64::from(op.id) == id))
                    .map(|op| op.name.clone())
                    .unwrap_or_else(|| o["name"].as_str().unwrap_or("").to_owned());
                if !names.contains(&name) {
                    names.push(name);
                }
                if let Some(z) = lowest.get(k).copied().flatten() {
                    deepest = Some(deepest.map_or(z, |d: f64| d.min(z)));
                }
            }
            let description = esc(t["name"].as_str().unwrap_or(""));
            let time = clock(t["duration"].as_f64().unwrap_or(0.0));
            let operations = esc(&names.join(", "));
            let tool = machine.tools.get(number);
            let Some(tool) = tool.filter(|_| !lathe) else {
                html.push_str(&format!(
                    "<tr><td>T{number}</td><td class=\"text\">{description}</td><td class=\"text\">{operations}</td><td>{time}</td></tr>\n"
                ));
                continue;
            };
            pictured.push((number, tool, deepest.zip(stock_top).map(|(z, top)| top - z)));
            let mut diameter = units.length(tool.diameter);
            if let ToolKind::Bull { corner_radius } = tool.shape {
                diameter.push_str(&format!(", R{}", units.number(corner_radius)));
            }
            // How deep below the stock's top it cuts, against its flutes.
            let (deep, deep_class) = match deepest {
                Some(z) => {
                    let too_deep = stock_top.is_some_and(|top| top - z > tool.flute_length + 1e-6);
                    let mut cell = format!("Z {}", units.length(z));
                    if too_deep {
                        cell.push_str(&format!(
                            "<br>{}",
                            esc(&w.t("Cuts deeper than its flutes are long"))
                        ));
                    }
                    (cell, if too_deep { " class=\"warn\"" } else { "" })
                }
                None => (String::new(), ""),
            };
            let vendor = tool
                .catalog
                .as_ref()
                .map(|c| {
                    [c.vendor.trim(), c.part_number.trim()]
                        .iter()
                        .filter(|s| !s.is_empty())
                        .copied()
                        .collect::<Vec<_>>()
                        .join(" / ")
                })
                .unwrap_or_default();
            html.push_str(&format!(
                "<tr><td>T{number}</td><td class=\"text\">{description}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td{deep_class}>{deep}</td><td>{}</td><td>{}</td><td class=\"text\">{operations}</td><td>{time}</td></tr>\n",
                esc(&diameter),
                if tool.flutes > 0 { tool.flutes.to_string() } else { String::new() },
                units.length(tool.length),
                units.length(tool.flute_length),
                esc(tool.holder.as_deref().unwrap_or("")),
                esc(&vendor),
            ));
        }
        html.push_str("</table>\n");

        self.sheet_tool_pictures(&pictured, units, w, &mut html);

        // The operations in the program's order, the manual G-code blocks
        // among them where they are written.
        html.push_str(&format!(
            "<h2>{}</h2>\n<table>\n<tr>",
            esc(&w.t("Operations in order"))
        ));
        let op_heads: &[&str] = if lathe {
            &[
                "Operation name",
                "Tool number",
                "Spindle speed",
                "Run time",
                "Operation notes",
            ]
        } else {
            &[
                "Operation name",
                "Tool number",
                "Spindle speed",
                "Cutting feed",
                "Plunge feed",
                "Coolant type",
                "Lowest point",
                "XY range",
                "Stock to leave",
                "Step down",
                "Run time",
                "Operation notes",
            ]
        };
        html.push_str("<th>#</th>");
        for h in op_heads {
            html.push_str(&format!("<th>{}</th>", esc(&w.t(h))));
        }
        html.push_str("</tr>\n");
        let columns = op_heads.len() + 1;
        let blocks = manual_places(setup, &ops);
        for block in blocks.get(&None).into_iter().flatten() {
            html.push_str(&manual_row(block, columns, w));
        }
        for (k, o) in ops.iter().enumerate() {
            let op = o["id"]
                .as_u64()
                .and_then(|id| setup.operations.iter().find(|op| u64::from(op.id) == id));
            let notes = op.map(|op| op.notes.clone()).unwrap_or_default();
            let rpm = o["spindle_rpm"].as_f64().unwrap_or(0.0);
            let speed = if rpm > 0.0 {
                format!("{} rpm", rpm.round())
            } else {
                String::new()
            };
            // Under its name the threads it cuts.
            let mut name = esc(o["name"].as_str().unwrap_or(""));
            if let Some(op) = op {
                let taps = machine
                    .tools
                    .get(o["tool"]["number"].as_u64().unwrap_or(0) as u32)
                    .is_some_and(|tool| matches!(tool.shape, ToolKind::Tap { .. }));
                let threads = self.cam_operation_threads(setup, op, taps);
                if !threads.is_empty() {
                    name.push_str(&format!("<br>{}", esc(&threads.join(", "))));
                }
            }
            let mut cells = vec![
                (k + 1).to_string(),
                name,
                format!("T{}", o["tool"]["number"].as_u64().unwrap_or(0)),
                speed,
            ];
            if !lathe {
                let (feed, plunge) = op
                    .and_then(|op| self.sheet_feeds(setup, machine, op))
                    .map(|(f, p)| (f.map(|f| units.feed(f)).unwrap_or_default(), units.feed(p)))
                    .unwrap_or_default();
                let coolant = program_ops
                    .and_then(|list| list.get(k))
                    .map(|p| {
                        w.t(match p.coolant {
                            Coolant::Off => "Coolant off",
                            Coolant::Flood => "Flood coolant",
                            Coolant::Mist => "Mist coolant",
                            Coolant::Air => "Air blast",
                        })
                    })
                    .unwrap_or_default();
                let low = lowest
                    .get(k)
                    .copied()
                    .flatten()
                    .map(|z| format!("Z {}", units.length(z)))
                    .unwrap_or_default();
                let xy = bounds
                    .get(k)
                    .copied()
                    .flatten()
                    .map(|(lo, hi)| {
                        format!(
                            "X {}<br>Y {}",
                            units.range(lo[0], hi[0]),
                            units.range(lo[1], hi[1])
                        )
                    })
                    .unwrap_or_default();
                let (leave, step) = op
                    .map(|op| self.sheet_leave_and_step(op, units, w))
                    .unwrap_or_default();
                cells.extend([feed, plunge, esc(&coolant), low, xy, esc(&leave), step]);
            }
            cells.push(clock(o["duration"].as_f64().unwrap_or(0.0)));
            html.push_str("<tr>");
            for (n, c) in cells.iter().enumerate() {
                // The operation's name wraps; numbers stay on one line.
                let class = if n == 1 { " class=\"text\"" } else { "" };
                html.push_str(&format!("<td{class}>{c}</td>"));
            }
            html.push_str(&format!("<td class=\"notes\">{}</td></tr>\n", esc(&notes)));
            // The blocks after this operation, after its last copy.
            let id = o["id"].as_u64().map(|id| id as u32);
            let last_of_it = ops
                .get(k + 1)
                .is_none_or(|next| next["id"].as_u64().map(|i| i as u32) != id);
            if last_of_it {
                for block in blocks.get(&id).into_iter().flatten() {
                    html.push_str(&manual_row(block, columns, w));
                }
            }
        }
        html.push_str("</table>\n</section>\n");
        let tools = timeline["tools"]
            .as_array()
            .map(|list| {
                list.iter()
                    .map(|t| {
                        (
                            t["number"].as_u64().unwrap_or(0) as u32,
                            t["name"].as_str().unwrap_or("").to_owned(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(SheetSection {
            index,
            id: setup.id,
            name: setup.name.clone(),
            title,
            html,
            code,
            machine: machine.machine.name.clone(),
            units,
            work_offset: timeline["work_offset"].as_str().unwrap_or("").to_owned(),
            total: timeline["total"].as_f64().unwrap_or(0.0),
            post_status,
            tools,
        })
    }

    fn sheet_tool_pictures(
        &self,
        tools: &[(u32, &crate::cam::CamTool, Option<f64>)],
        units: SheetUnits,
        w: &Words<'_>,
        html: &mut String,
    ) {
        use super::sheet_tools::{SHORTEST, TALL, assembly_length, holder_outline, tool_svg};
        let drawn: Vec<_> = tools
            .iter()
            .filter(|(_, tool, _)| tool.profile().is_some())
            .map(|(number, tool, depth)| {
                let holder = holder_outline(&self.cam_tool_holder(tool, false, None).0);
                (*number, *tool, *depth, holder)
            })
            .collect();
        if drawn.is_empty() {
            return;
        }
        let lengths: Vec<f64> = drawn
            .iter()
            .map(|(_, tool, _, holder)| assembly_length(tool, holder.as_ref()).max(1e-3))
            .collect();
        let longest = lengths.iter().copied().fold(0.0_f64, f64::max);
        let shortest = lengths.iter().copied().fold(f64::INFINITY, f64::min);
        let one_scale = shortest * TALL / longest >= SHORTEST;
        html.push_str(&format!(
            "<h2>{}</h2>\n<div class=\"tools\">\n",
            esc(&w.t("Tool assemblies"))
        ));
        for ((number, tool, depth, holder), length) in drawn.iter().zip(&lengths) {
            let scale = if one_scale {
                TALL / longest
            } else {
                TALL / length
            };
            let Some(svg) = tool_svg(tool, holder.as_ref(), *depth, scale, units) else {
                continue;
            };
            let mut caption = vec![format!("<b>T{number}</b>")];
            caption.push(format!(
                "{} {}",
                esc(&w.t("Tool stick-out")),
                units.length(tool.length)
            ));
            if let Some((_, gauge)) = holder {
                caption.push(format!(
                    "{} {}",
                    esc(&w.t("Gauge length")),
                    units.length(tool.length + gauge)
                ));
            } else {
                caption.push(esc(&w.t("Holder not known")));
            }
            html.push_str(&format!(
                "<figure>{svg}<figcaption>{}</figcaption></figure>\n",
                caption.join("<br>")
            ));
        }
        html.push_str("</div>\n");
        let mut notes =
            vec![w.t("Dashed line: the stock top when the tool is at its deepest cut.")];
        if !one_scale {
            notes.push(w.t("The pictures are not to one scale."));
        }
        html.push_str(&format!(
            "<p class=\"foot\">{}</p>\n",
            esc(&notes.join(" "))
        ));
    }

    fn sheet_feeds(
        &self,
        setup: &CamSetup,
        machine: &crate::cam::CamMachine,
        op: &CamOperation,
    ) -> Option<(Option<f64>, f64)> {
        let tool = machine.tools.get(op.tool)?;
        let defaults = self.cam_auto_cutting(setup, machine, op, tool).speeds;
        let plunge = match self
            .cam_value(&op.cutting.plunge_feed, ValueKind::Length)
            .ok()?
        {
            Some(v) => v,
            None => defaults?.plunge_feed,
        };
        if matches!(op.kind, OperationKind::Drill { .. }) {
            return Some((None, plunge));
        }
        let feed = match self.cam_value(&op.cutting.feed, ValueKind::Length).ok()? {
            Some(v) => v,
            None => defaults?.feed,
        };
        Some((Some(feed), plunge))
    }

    fn sheet_leave_and_step(
        &self,
        op: &CamOperation,
        units: SheetUnits,
        w: &Words<'_>,
    ) -> (String, String) {
        let length =
            |v: &Option<crate::cam::CamValue>| self.cam_value(v, ValueKind::Length).ok().flatten();
        let mut leave = Vec::new();
        if let Some(v) = length(&op.stock_to_leave).filter(|v| *v != 0.0) {
            leave.push(format!("{} {}", w.t("On walls"), units.length(v)));
        }
        if let Some(v) = length(&op.axial_stock_to_leave).filter(|v| *v != 0.0) {
            leave.push(format!("{} {}", w.t("On floors"), units.length(v)));
        }
        let step = length(&op.depths.step_down)
            .map(|v| units.length(v))
            .unwrap_or_default();
        (leave.join(", "), step)
    }

    fn sheet_copies(
        &self,
        setup: &CamSetup,
        run: Option<&super::SetupRun<'_>>,
        timeline: &Value,
        units: SheetUnits,
        w: &Words<'_>,
        html: &mut String,
    ) {
        let Some(sf) = run.and_then(|r| r.frame.as_ref().ok()) else {
            return;
        };
        let base = timeline["work_offset"].as_str().unwrap_or("G54");
        let base_number = base.trim_start_matches('G').parse::<u32>().unwrap_or(54);
        let mut rows = Vec::new();
        let cut: Vec<_> = setup
            .patterns
            .iter()
            .filter(|p| !p.suppressed)
            .filter_map(|p| {
                let made = self.cam_engine_pattern(setup, p, Some(sf)).ok()?;
                Some((p, made.copies().ok()?))
            })
            .collect();
        // A copy turned about an axis: its turn about the work zero, before
        // it is shifted. No such column without one.
        let turned = cut
            .iter()
            .any(|(_, copies)| copies.iter().any(|c| c.turn != 0.0));
        for (pattern, copies) in cut {
            for copy in copies {
                let turn = if turned {
                    format!("<td>{}</td>", degrees(copy.turn))
                } else {
                    String::new()
                };
                let offset = if pattern.work_offsets {
                    format!("G{}", base_number + copy.number - 1)
                } else {
                    base.to_owned()
                };
                rows.push(format!(
                    "<tr><td>{}</td><td>{}</td><td>{offset}</td>{turn}<td>{}</td><td>{}</td></tr>\n",
                    esc(&pattern.name),
                    copy.number,
                    units.length(copy.shift[0]),
                    units.length(copy.shift[1]),
                ));
            }
        }
        if rows.is_empty() {
            return;
        }
        html.push_str(&format!(
            "<h2>{}</h2>\n<table>\n<tr><th>{}</th><th>{}</th><th>{}</th>{}<th>{}</th><th>{}</th></tr>\n",
            esc(&w.t("Pattern copies")),
            esc(&w.t("Pattern name")),
            esc(&w.t("Copy number")),
            esc(&w.t("Work offset")),
            if turned {
                format!("<th>{}</th>", esc(&w.t("Turn angle")))
            } else {
                String::new()
            },
            esc(&w.t("Shift in X")),
            esc(&w.t("Shift in Y")),
        ));
        for row in rows {
            html.push_str(&row);
        }
        html.push_str("</table>\n");
    }
}

/// The manual G-code blocks by where they are written: `None` before the
/// first operation; else after the operation of that id (the last of the
/// timeline's operations at or before the block's operation in the setup,
/// so that a block after a suppressed operation shows where it is
/// written).
fn manual_places<'a>(
    setup: &'a CamSetup,
    ops: &[Value],
) -> std::collections::BTreeMap<Option<u32>, Vec<&'a crate::cam::ManualCode>> {
    let order = |id: u32| setup.operations.iter().position(|o| o.id == id);
    let in_program: Vec<u32> = ops
        .iter()
        .filter_map(|o| o["id"].as_u64().map(|i| i as u32))
        .collect();
    let mut out: std::collections::BTreeMap<Option<u32>, Vec<_>> = Default::default();
    for block in &setup.manual_code {
        let place = block.after.and_then(|after| {
            let at = order(after)?;
            in_program
                .iter()
                .copied()
                .filter(|id| order(*id).is_some_and(|k| k <= at))
                .max_by_key(|id| order(*id))
        });
        out.entry(place).or_default().push(block);
    }
    out
}

/// A manual G-code block's row: its name, whether it stops the program,
/// and its comment lines (its G-code left out).
fn manual_row(block: &crate::cam::ManualCode, columns: usize, w: &Words<'_>) -> String {
    let mut lines = vec![format!(
        "<b>{}: {}</b>",
        esc(&w.t("Manual G-code block")),
        esc(&block.name)
    )];
    let (stop, optional) = stops(&block.text);
    if stop {
        lines.push(format!(
            "<b>{}</b>",
            esc(&w.t("The program stops here (M0)"))
        ));
    } else if optional {
        lines.push(format!("<b>{}</b>", esc(&w.t("Optional stop (M1)"))));
    }
    for line in block.text.lines() {
        if let Some(comment) = comment_of(line) {
            lines.push(esc(&comment));
        }
    }
    format!(
        "<tr class=\"manual\"><td class=\"text\" colspan=\"{columns}\">{}</td></tr>\n",
        lines.join("<br>")
    )
}

/// Whether G-code stops the program (M0, M00) or may (M1, M01), its
/// comments left out.
fn stops(text: &str) -> (bool, bool) {
    let mut stop = false;
    let mut optional = false;
    for line in text.lines() {
        let mut code = String::new();
        let mut depth = 0;
        for c in line.chars() {
            match c {
                '(' => depth += 1,
                ')' if depth > 0 => depth -= 1,
                ';' if depth == 0 => break,
                c if depth == 0 => code.push(c.to_ascii_uppercase()),
                _ => {}
            }
        }
        // Words: a letter and its number, spaces or not between them.
        let squeezed: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        let mut chars = squeezed.char_indices().peekable();
        while let Some((_, c)) = chars.next() {
            if c != 'M' {
                continue;
            }
            let mut number = String::new();
            while let Some((_, d)) = chars.peek() {
                if d.is_ascii_digit() || *d == '.' {
                    number.push(*d);
                    chars.next();
                } else {
                    break;
                }
            }
            let n = number.parse::<f64>().ok();
            stop |= n == Some(0.0);
            optional |= n == Some(1.0);
        }
    }
    (stop, optional)
}

/// A line's comment text: inside `( )` or after `;`.
fn comment_of(line: &str) -> Option<String> {
    let line = line.trim();
    let mut parts = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find('(') {
        let after = &rest[start + 1..];
        let end = after.find(')').unwrap_or(after.len());
        parts.push(after[..end].trim().to_owned());
        rest = after.get(end + 1..).unwrap_or("");
    }
    if let Some(k) = line.find(';') {
        parts.push(line[k + 1..].trim().to_owned());
    }
    let text = parts
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!text.is_empty()).then_some(text)
}

/// The sheet's look: plain, black on white, fits a printed page.
const STYLE: &str = "body{font-family:sans-serif;font-size:10pt;margin:1.5cm;color:#000}\n\
h1{font-size:16pt;margin:0 0 .4cm}h2{font-size:13pt;margin:.6cm 0 .2cm}\n\
h1 .code{float:right;font-family:monospace;font-size:20pt;border:2px solid #000;padding:0 .2cm}\n\
h1 .version{float:right;font-size:9pt;font-weight:normal;padding:.15cm .3cm 0 0}p.version{margin:0 0 .3cm}\n\
p.unit{clear:both;font-weight:bold;margin:0 0 .3cm}table.parts{margin:0 0 .4cm}p.own-material{margin:0 0 .4cm}\n\
table{border-collapse:collapse;width:100%}th,td{border:1px solid #888;padding:3px 6px;text-align:left;vertical-align:top}\n\
th{background:#eee}table.facts{width:auto}table.facts th{width:9em}\n\
td{white-space:nowrap}td.text{white-space:normal}td.notes{white-space:pre-wrap}td.warn{font-weight:bold;border:2px solid #000}\n\
tr.manual td{background:#f6f6f6}\n\
div.tools{display:flex;flex-wrap:wrap;gap:.4cm;align-items:flex-end}\n\
figure{margin:0;text-align:center;font-size:9pt;page-break-inside:avoid}\n\
div.head{display:flex;gap:.5cm;align-items:flex-start}div.pictures{flex:1;display:flex;gap:.3cm}\n\
div.pictures figure{flex:1}div.pictures img{width:100%;border:1px solid #888}\n\
section.paged{break-before:page;margin-top:1.2cm;border-top:2px solid #000;padding-top:.3cm}@media print{section.paged{margin-top:0;border-top:none;padding-top:0}}h1 .this{font-size:11pt;border:1px solid #000;padding:1px 6px;margin-left:.3cm}\n\
td.code-cell{font-family:monospace;font-size:11pt}td.text.warn{font-weight:bold}p.warn{font-weight:bold;border:2px solid #000;padding:4px 8px}\n\
div.setup-notes{white-space:pre-wrap;border:2px solid #000;padding:6px 8px;margin:0 0 .4cm;font-size:11pt}p.foot{font-size:8pt;color:#555;margin-top:.6cm}\n\
@media print{body{margin:0}}\n";

/// Seconds as m:ss (h:mm:ss from an hour).
pub(super) fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Text for HTML.
pub(super) fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The work zero in words for the operator.
pub(super) fn work_zero_words(origin: &WcsOrigin) -> String {
    let corner = |p: &StockPoint| {
        let x = ["left (X min)", "center (X)", "right (X max)"][(p.x + 1).clamp(0, 2) as usize];
        let y = ["front (Y min)", "center (Y)", "back (Y max)"][(p.y + 1).clamp(0, 2) as usize];
        let z = ["bottom", "middle (Z)", "top"][(p.z + 1).clamp(0, 2) as usize];
        format!("{z}, {x}, {y}")
    };
    match origin {
        WcsOrigin::Stock { corner: p } => format!("Stock box: {}", corner(p)),
        WcsOrigin::Model { corner: p } => format!("Part (model box): {}", corner(p)),
        WcsOrigin::Point { .. } => "A point picked on the model".to_owned(),
        WcsOrigin::PartFront => "The part's front (away from the chuck)".to_owned(),
        WcsOrigin::StockFront => "The stock's front".to_owned(),
        WcsOrigin::PartBack => "The part's back (towards the chuck)".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_text_for_the_sheet() {
        assert_eq!(clock(65.4), "1:05");
        assert_eq!(clock(3725.0), "1:02:05");
        assert_eq!(esc("<a & \"b\">"), "&lt;a &amp; &quot;b&quot;&gt;");
        assert_eq!(
            work_zero_words(&WcsOrigin::Stock {
                corner: StockPoint::TOP_FRONT_LEFT
            }),
            "Stock box: top, left (X min), front (Y min)"
        );
        assert_eq!(
            work_zero_words(&WcsOrigin::Model {
                corner: StockPoint { x: 0, y: 0, z: 1 }
            }),
            "Part (model box): top, center (X), center (Y)"
        );
    }

    #[test]
    fn manual_blocks_stop_and_comment() {
        assert_eq!(stops("M0 (turn the part)"), (true, false));
        assert_eq!(stops("m00"), (true, false));
        assert_eq!(stops("M01"), (false, true));
        assert_eq!(stops("M3 S1000\nM30"), (false, false));
        assert_eq!(stops("(M0 in a comment)\nG0 X0 ; M0 too"), (false, false));
        assert_eq!(stops("M 0"), (true, false));
        assert_eq!(
            comment_of("M0 (Turn the part over) ; then clamp"),
            Some("Turn the part over then clamp".to_owned())
        );
        assert_eq!(comment_of("G0 X10"), None);
    }

    #[test]
    fn every_label_once() {
        let all = [
            SHEET_LABELS,
            crate::document::cam::sanity_check::SANITY_LABELS,
        ]
        .concat();
        let mut seen = std::collections::BTreeSet::new();
        for l in &all {
            assert!(seen.insert(l), "twice: {l}");
        }
        // Each is a message the translation tool lists: two words side by
        // side (`mitcad-translations messages`).
        for l in &all {
            let b = l.as_bytes();
            let two_words = (2..b.len().saturating_sub(2)).any(|p| {
                b[p] == b' '
                    && b[p - 2..p].iter().all(u8::is_ascii_alphabetic)
                    && b[p + 1..p + 3].iter().all(u8::is_ascii_alphabetic)
            });
            assert!(two_words, "not two words: {l}");
        }
        let w = Words(None);
        assert_eq!(w.t("Coolant type"), "Coolant type");
        let map: Map<String, Value> =
            serde_json::from_value(json!({"Coolant type": "Kühlmittel", "Tools loaded": " "}))
                .unwrap();
        let w = Words(Some(&map));
        assert_eq!(w.t("Coolant type"), "Kühlmittel");
        assert_eq!(w.t("Tools loaded"), "Tools loaded");
    }
}
