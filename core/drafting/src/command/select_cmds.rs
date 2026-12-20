// SPDX-License-Identifier: MIT
//! Quick Select and Select Similar on the command line (mitcad#5216): the
//! established commands' choices as steps and options.
//!
//! - **Quick Select** (`qselect`): `Apply to` (Entire Drawing, the space
//!   the command runs in; or Current Selection, when there is one), `Object
//!   type` (Multiple, or one of the types the space holds), `Property` (the
//!   common ones, the type's name or style, its own values), `Operator`
//!   (an option, or its sign typed: `=`, `<>`, `>`, `<`, `*`), `Value`
//!   (typed as the command line reads it; none for Select All) and `How to
//!   apply` (Include, Exclude, Append).
//! - **Select Similar** (`selectsimilar`): its selection (noun-verb: the
//!   selection at once), and *Settings*, the properties compared, each
//!   option turning one on or off, Enter going back.
//! - **Select** (`select`, mitcad#5543: the drawing panel's Select
//!   Objects): *Select entities* by clicks, windows and the selection
//!   prompt's options; Enter makes them the selection. It runs with no
//!   command running (noun-verb, the selection there is at once).
//! - Quick Select and Select Similar select as `drafting_select` does: what they find is the
//!   selection and the previous selection. They run with no command
//!   running and at another command's selection prompt (transparently,
//!   typed there by name or with `'` before it), where what they find is
//!   that command's selection; at any other step they are refused
//!   ([`runs_at_selection_only`]).

use super::select::selected;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::handle::Handle;
use crate::quick_select::similar::{Compare, select_similar};
use crate::quick_select::{
    self, Apply, Filter, Operator, Scope, operators, properties, type_name, types_present,
};
use crate::space::{Drafting, SpaceId};

/// The commands that run only where a selection is asked for, or with no
/// command running: their result is a selection.
const SELECTION_COMMANDS: [&str; 2] = ["qselect", "selectsimilar"];

/// Whether a command runs during another only at a selection prompt.
pub(super) fn runs_at_selection_only(id: &str) -> bool {
    SELECTION_COMMANDS.contains(&id)
}

/// How many entities a selection command found, as the command line says
/// it.
fn found_note(command: &str, found: usize) -> String {
    match found {
        0 => format!("{command} found no entity."),
        1 => format!("{command} found 1 entity."),
        n => format!("{command} found {n} entities."),
    }
}

// --- Quick Select ------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Scope,
    Type,
    Property,
    Operator,
    Value,
    Apply,
}

/// The command `qselect`.
#[derive(Default)]
pub struct QuickSelectCommand {
    stage: Stage,
    filter: Filter,
    /// The selection when it started.
    current: Vec<Handle>,
    /// What it found, once it has.
    found: Option<Vec<Handle>>,
}

pub fn make_quick_select() -> Box<dyn Command> {
    Box::<QuickSelectCommand>::default()
}

impl QuickSelectCommand {
    /// The selection it applies to: the one it started with, or none.
    fn within(&self) -> Option<&[Handle]> {
        (self.filter.scope == Scope::Selection).then_some(self.current.as_slice())
    }

    /// The operators its property is compared by.
    fn operators(&self, drafting: &Drafting, space: &SpaceId) -> Vec<Operator> {
        let property = self.filter.property.as_deref().unwrap_or_default();
        operators(drafting, space, self.filter.wanted_type(), property)
    }
}

impl Command for QuickSelectCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        match self.stage {
            Stage::Scope => {
                let mut r =
                    Request::new(Ask::Choice, "Apply to").option("drawing", "Entire Drawing");
                if self.current.is_empty() {
                    r = r.default(Value::Option("drawing".to_string()));
                } else {
                    r = r
                        .option("selection", "Current Selection")
                        .default(Value::Option("selection".to_string()));
                }
                r
            }
            Stage::Type => {
                let mut r = Request::new(Ask::Choice, "Object type").option("multiple", "Multiple");
                for t in types_present(drafting, space, self.within()) {
                    r = r.option(&t.to_lowercase(), &type_name(&t));
                }
                r.default(Value::Option("multiple".to_string()))
            }
            Stage::Property => {
                let mut r = Request::new(Ask::Choice, "Property");
                for (id, label) in properties(drafting, space, self.filter.wanted_type()) {
                    r = r.option(&id, &label);
                }
                r
            }
            Stage::Operator => {
                let mut r = Request::new(Ask::Text, "Operator");
                for op in self.operators(drafting, space) {
                    r = r.option(op.id(), op.label());
                }
                r.default(Value::Option(Operator::Equals.id().to_string()))
            }
            Stage::Value => Request::new(Ask::Text, "Value"),
            Stage::Apply => Request::new(Ask::Choice, "How to apply")
                .option("include", "Include")
                .option("exclude", "Exclude")
                .option("append", "Append")
                .default(Value::Option("include".to_string())),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage, value) {
            (Stage::Scope, Value::Option(id)) => {
                self.filter.scope = if id == "selection" {
                    Scope::Selection
                } else {
                    Scope::Space
                };
                self.stage = Stage::Type;
            }
            (Stage::Type, Value::Option(id)) => {
                self.filter.kind = (id != "multiple").then(|| id.to_uppercase());
                self.stage = Stage::Property;
            }
            (Stage::Property, Value::Option(id)) => {
                self.filter.property = Some(id);
                self.stage = Stage::Operator;
            }
            (Stage::Operator, value) => {
                let allowed = self.operators(cx.drafting, cx.space);
                let op = match &value {
                    Value::Option(id) => Operator::of_id(id),
                    Value::Text(t) => Operator::typed(t, &allowed),
                    _ => None,
                };
                let Some(op) = op.filter(|o| allowed.contains(o)) else {
                    let names: Vec<&str> = allowed.iter().map(|o| o.label()).collect();
                    return Err(format!("Choose one of {}.", names.join(", ")));
                };
                self.filter.operator = op;
                self.stage = if op == Operator::SelectAll {
                    Stage::Apply
                } else {
                    Stage::Value
                };
            }
            (Stage::Value, Value::Text(t)) => {
                self.filter.value = t;
                quick_select::check(cx.drafting, cx.space, &self.filter)?;
                self.stage = Stage::Apply;
            }
            (Stage::Value, _) => return Err("Type the value to compare with.".to_string()),
            (Stage::Apply, Value::Option(id)) => {
                self.filter.apply = match id.as_str() {
                    "exclude" => Apply::Exclude,
                    "append" => Apply::Append,
                    _ => Apply::Include,
                };
                let found =
                    quick_select::quick_select(cx.drafting, cx.space, &self.filter, &self.current)?;
                self.found = Some(found);
                return Ok(Step::Done);
            }
            (_, _) => return Err("Choose one of the options.".to_string()),
        }
        Ok(Step::Next)
    }

    fn given_selection(&mut self, handles: &[Handle]) {
        self.current = handles.to_vec();
    }

    fn note(&self) -> Option<String> {
        self.found
            .as_ref()
            .map(|found| found_note("Quick Select", found.len()))
    }

    fn selects(&self) -> Option<(Vec<Handle>, bool)> {
        self.found
            .clone()
            .map(|found| (found, self.filter.apply == Apply::Append))
    }
}

// --- Select Similar ----------------------------------------------------------------

/// The command `selectsimilar`.
pub struct SelectSimilarCommand {
    /// Its settings are asked (else its selection).
    settings: bool,
    compare: Vec<Compare>,
    found: Option<Vec<Handle>>,
}

impl Default for SelectSimilarCommand {
    fn default() -> Self {
        SelectSimilarCommand {
            settings: false,
            compare: Compare::DEFAULT.to_vec(),
            found: None,
        }
    }
}

pub fn make_select_similar() -> Box<dyn Command> {
    Box::<SelectSimilarCommand>::default()
}

impl Command for SelectSimilarCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if !self.settings {
            return Request::new(Ask::Selection, "Select entities").option("settings", "Settings");
        }
        let compared: Vec<&str> = Compare::ALL
            .into_iter()
            .filter(|c| self.compare.contains(c))
            .map(Compare::label)
            .collect();
        let prompt = if compared.is_empty() {
            "Compared: the type only. Choose a property to compare".to_string()
        } else {
            format!(
                "Compared: the type, {}. Choose a property to compare or not",
                compared.join(", ")
            )
        };
        let mut r = Request::new(Ask::Choice, &prompt);
        for c in Compare::ALL {
            r = r.option(c.id(), c.label());
        }
        r
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.settings {
            match value {
                Value::Option(id) => {
                    let c = Compare::of_id(&id).ok_or("Choose one of the options.")?;
                    if let Some(at) = self.compare.iter().position(|x| *x == c) {
                        self.compare.remove(at);
                    } else {
                        self.compare.push(c);
                    }
                }
                // Enter: back to the selection.
                _ => self.settings = false,
            }
            return Ok(Step::Next);
        }
        if value == Value::Option("settings".to_string()) {
            self.settings = true;
            return Ok(Step::Next);
        }
        let sources = selected(value, cx.drafting, cx.space, |_| None)?;
        let found = select_similar(cx.drafting, cx.space, &sources, &self.compare)?;
        self.found = Some(found);
        Ok(Step::Done)
    }

    fn note(&self) -> Option<String> {
        self.found
            .as_ref()
            .map(|found| found_note("Select Similar", found.len()))
    }

    fn selects(&self) -> Option<(Vec<Handle>, bool)> {
        self.found.clone().map(|found| (found, false))
    }
}

// --- Select ---------------------------------------------------------------------

/// The command `select` (mitcad#5543).
#[derive(Default)]
pub struct SelectCommand {
    found: Option<Vec<Handle>>,
}

pub fn make_select() -> Box<dyn Command> {
    Box::<SelectCommand>::default()
}

impl Command for SelectCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Selection, "Select entities")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let found = selected(value, cx.drafting, cx.space, |_| None)?;
        self.found = Some(found);
        Ok(Step::Done)
    }

    fn note(&self) -> Option<String> {
        self.found.as_ref().map(|found| match found.len() {
            1 => "1 entity selected.".to_string(),
            n => format!("{n} entities selected."),
        })
    }

    fn selects(&self) -> Option<(Vec<Handle>, bool)> {
        self.found.clone().map(|found| (found, false))
    }
}
