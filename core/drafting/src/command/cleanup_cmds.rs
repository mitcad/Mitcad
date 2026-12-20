// SPDX-License-Identifier: MIT
//! Purge, Audit and Overkill (mitcad#4757): the drawing's cleanup
//! commands. Each reports what it did through [`Command::report`] and
//! says it in words on the command line ([`Command::note`]).
//!
//! - Purge: what to purge (All, a kind of table entry, zero-length
//!   geometry or empty texts), then the names to purge (`*` for all,
//!   wildcards, separated by commas) for table entries;
//!   [`crate::purge`].
//! - Audit: whether to fix the defects found (No by default: the check
//!   alone changes nothing); [`crate::audit`].
//! - Overkill: the entities to compare, then Enter to remove their
//!   duplicates and overlaps or a setting to change first (Tolerance,
//!   Ignore, Overlaps, End to End); [`crate::overkill`].

use std::collections::BTreeSet;

use super::select::Selecting;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::audit;
use crate::inquiry::Report;
use crate::overkill::{self, Ignore, OverkillOptions};
use crate::purge::{self, PurgeKind, PurgeOptions};
use crate::space::{Drafting, SpaceId};

pub(super) fn make_purge() -> Box<dyn Command> {
    Box::new(Purge::default())
}

pub(super) fn make_audit() -> Box<dyn Command> {
    Box::new(Audit::default())
}

pub(super) fn make_overkill() -> Box<dyn Command> {
    Box::new(Overkill::default())
}

fn yes_no(prompt: &str, yes: bool) -> Request {
    let default = if yes { "yes" } else { "no" };
    Request::new(Ask::Choice, prompt)
        .option("yes", "Yes")
        .option("no", "No")
        .default(Value::Option(default.to_string()))
}

// --- Purge --------------------------------------------------------------------

/// Purge: the kinds to purge once chosen, then the names.
#[derive(Default)]
struct Purge {
    kinds: Option<BTreeSet<PurgeKind>>,
    report: Option<Report>,
    note: Option<String>,
}

impl Purge {
    fn run(&mut self, cx: &mut Context<'_>, options: PurgeOptions) -> Result<Step, String> {
        // Not while an external reference is edited in place (mitcad#5215).
        if cx.drafting.block_edit().is_some_and(|e| e.xref.is_some()) {
            return Err(crate::xref::edit::CLOSE_FIRST.to_string());
        }
        let purged = purge::purge(cx.drafting, &options, cx.used_outside);
        self.report = Some(purged.report(&options.kinds));
        self.note = Some(purged.note());
        Ok(Step::Done)
    }
}

impl Command for Purge {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.kinds {
            None => {
                let mut r =
                    Request::new(Ask::Choice, "Unused entries to purge").option("all", "All");
                for kind in PurgeKind::ALL {
                    r = r.option(kind.id(), kind.name());
                }
                r.default(Value::Option("all".to_string()))
            }
            Some(_) => Request::new(Ask::Text, "Names to purge (* for all)")
                .default(Value::Text("*".to_string())),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.kinds.clone(), value) {
            (None, Value::Option(id)) => {
                let kinds: BTreeSet<PurgeKind> = if id == "all" {
                    PurgeKind::NAMED.into_iter().collect()
                } else {
                    let kind = PurgeKind::from_id(&id)
                        .ok_or_else(|| "Choose what to purge.".to_string())?;
                    BTreeSet::from([kind])
                };
                if kinds.iter().all(|k| k.erases_entities()) {
                    // Entities have no names to ask for.
                    return self.run(
                        cx,
                        PurgeOptions {
                            kinds,
                            names: Vec::new(),
                        },
                    );
                }
                self.kinds = Some(kinds);
                Ok(Step::Next)
            }
            (None, _) => Err("Choose what to purge.".to_string()),
            (Some(kinds), Value::Text(typed)) => self.run(
                cx,
                PurgeOptions {
                    kinds,
                    names: PurgeOptions::names_of(&typed),
                },
            ),
            (Some(kinds), Value::Enter) => self.run(
                cx,
                PurgeOptions {
                    kinds,
                    names: Vec::new(),
                },
            ),
            (Some(_), _) => Err("Type the names to purge, or * for all.".to_string()),
        }
    }

    fn report(&self) -> Option<Report> {
        self.report.clone()
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

// --- Audit --------------------------------------------------------------------

/// Audit: whether to fix, then what it found.
#[derive(Default)]
struct Audit {
    report: Option<Report>,
    note: Option<String>,
}

impl Command for Audit {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        yes_no("Fix the defects found?", false)
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let fix = match value {
            Value::Option(id) if id == "yes" => true,
            Value::Option(id) if id == "no" => false,
            _ => return Err("Choose Yes or No.".to_string()),
        };
        let audited = audit::audit(cx.drafting, fix);
        self.report = Some(audited.report());
        self.note = Some(audited.note());
        Ok(Step::Done)
    }

    fn report(&self) -> Option<Report> {
        self.report.clone()
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

// --- Overkill -----------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Select,
    Settings,
    Tolerance,
    Ignore,
    Overlaps,
    EndToEnd,
}

/// Overkill: the entities, then its settings until Enter.
#[derive(Default)]
struct Overkill {
    stage: Stage,
    sel: Selecting,
    options: OverkillOptions,
    report: Option<Report>,
    note: Option<String>,
}

impl Command for Overkill {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.stage {
            Stage::Select => self
                .sel
                .request("Select entities to remove duplicates from"),
            Stage::Settings => Request::new(
                Ask::Choice,
                "Press Enter to remove the duplicates, or change a setting",
            )
            .option("done", "Done")
            .option("tolerance", "Tolerance")
            .option("ignore", "Ignore")
            .option("overlaps", "Overlaps")
            .option("end_to_end", "End to End")
            .default(Value::Option("done".to_string())),
            Stage::Tolerance => Request::new(Ask::Distance, "Tolerance")
                .default(Value::Distance(self.options.tolerance)),
            Stage::Ignore => {
                let ignored: Vec<&str> = Ignore::ALL
                    .into_iter()
                    .filter(|i| self.options.ignore.contains(i))
                    .map(Ignore::name)
                    .collect();
                let ignored = if ignored.is_empty() {
                    "none".to_string()
                } else {
                    ignored.join(", ")
                };
                let mut r = Request::new(
                    Ask::Choice,
                    &format!("Properties ignored: {ignored}. Pick one to switch, or press Enter"),
                )
                .option("done", "Done");
                for i in Ignore::ALL {
                    r = r.option(i.id(), i.name());
                }
                r.default(Value::Option("done".to_string()))
            }
            Stage::Overlaps => yes_no(
                "Combine partly overlapping entities?",
                self.options.overlaps,
            ),
            Stage::EndToEnd => yes_no(
                "Combine entities that meet end to end?",
                self.options.end_to_end,
            ),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage, value) {
            (Stage::Select, value) => {
                self.sel.take(value, cx.drafting, cx.space, |_| None)?;
                self.stage = Stage::Settings;
                Ok(Step::Next)
            }
            (Stage::Settings, Value::Option(id)) => {
                self.stage = match id.as_str() {
                    "done" => {
                        let done = overkill::overkill(
                            cx.drafting,
                            cx.space,
                            &self.sel.handles,
                            &self.options,
                        )?;
                        self.report = Some(done.report());
                        self.note = Some(done.note());
                        return Ok(Step::Done);
                    }
                    "tolerance" => Stage::Tolerance,
                    "ignore" => Stage::Ignore,
                    "overlaps" => Stage::Overlaps,
                    "end_to_end" => Stage::EndToEnd,
                    _ => return Err("Choose a setting, or press Enter.".to_string()),
                };
                Ok(Step::Next)
            }
            (Stage::Settings, _) => Err("Choose a setting, or press Enter.".to_string()),
            (Stage::Tolerance, Value::Distance(t) | Value::Number(t)) => {
                if !t.is_finite() || t < 0.0 {
                    return Err("The tolerance is a length of 0 or more.".to_string());
                }
                self.options.tolerance = t;
                self.stage = Stage::Settings;
                Ok(Step::Next)
            }
            (Stage::Tolerance, _) => Err("Type the tolerance, a length.".to_string()),
            (Stage::Ignore, Value::Option(id)) => {
                if id == "done" {
                    self.stage = Stage::Settings;
                    return Ok(Step::Next);
                }
                let i = Ignore::from_id(&id).ok_or_else(|| "Choose a property.".to_string())?;
                if !self.options.ignore.remove(&i) {
                    self.options.ignore.insert(i);
                }
                Ok(Step::Next)
            }
            (Stage::Ignore, _) => Err("Choose a property, or press Enter.".to_string()),
            (Stage::Overlaps | Stage::EndToEnd, Value::Option(id)) => {
                let yes = match id.as_str() {
                    "yes" => true,
                    "no" => false,
                    _ => return Err("Choose Yes or No.".to_string()),
                };
                if self.stage == Stage::Overlaps {
                    self.options.overlaps = yes;
                } else {
                    self.options.end_to_end = yes;
                }
                self.stage = Stage::Settings;
                Ok(Step::Next)
            }
            (Stage::Overlaps | Stage::EndToEnd, _) => Err("Choose Yes or No.".to_string()),
        }
    }

    fn report(&self) -> Option<Report> {
        self.report.clone()
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

#[cfg(test)]
#[path = "cleanup_cmds/tests.rs"]
mod tests;
