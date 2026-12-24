// SPDX-License-Identifier: MIT
//! Asking before keeping a change that moves components off assembly
//! constraints (mitcad#5818; `reference/assemblies.md`, "Asking before
//! moving components off assembly constraints"): the application's
//! commands `set_constraint_questions` (the window asks) and
//! `break_constraints` (the user's Continue: the same change kept), and the
//! `constraint_question` query (the rows a refused change would move off).

use serde::Deserialize;
use serde_json::{Value, json};

use super::dispatch::named_enum;
use super::{ApiError, DocumentCrateOps};
use mitcad_model::ConstraintBreak;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum ConstraintQuestionCommand {
        "set_constraint_questions" => Set {
            /// Whether a change that moves components off assembly
            /// constraints that hold now is refused until it is confirmed.
            ask: bool,
        },
        "break_constraints" => Break {
            /// The command the question was asked about, sent again as it
            /// was.
            command: Value,
        },
    }
}

/// Runs the module's commands: `set_constraint_questions` answers as the
/// query does; `break_constraints` answers as its command.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: ConstraintQuestionCommand,
) -> Result<Value, ApiError> {
    match command {
        ConstraintQuestionCommand::Set { ask } => {
            doc.set_constraint_questions(ask);
            Ok(query(doc))
        }
        ConstraintQuestionCommand::Break { command } => {
            if !command.is_object() {
                return Err(ApiError(
                    "break_constraints: `command` is one command, an object with its `cmd`"
                        .to_owned(),
                ));
            }
            if command.get("cmd").and_then(Value::as_str) == Some("break_constraints") {
                return Err(ApiError(
                    "break_constraints: `command` is the change asked about, not another \
                     break_constraints"
                        .to_owned(),
                ));
            }
            doc.with_constraint_breaks_allowed(|doc| doc.run_command(command))
        }
    }
}

/// The `constraint_question` query: `ask` (whether the document asks) and
/// `breaks`, the rows the last refused change would have moved off (empty
/// otherwise), with `message`, what the question says, while there are
/// any.
pub(crate) fn query<K: Kernel>(doc: &Document<K>) -> Value {
    let breaks = doc.asked_constraint_breaks();
    let mut value = json!({
        "ask": doc.constraint_questions(),
        "breaks": breaks.iter().map(|b| break_json(doc, b)).collect::<Vec<_>>(),
    });
    if !breaks.is_empty() {
        value["message"] = json!(question_message(breaks.len()));
    }
    value
}

/// One row asked about.
fn break_json<K: Kernel>(doc: &Document<K>, row: &ConstraintBreak) -> Value {
    let paths: Vec<String> = row
        .moved
        .iter()
        .map(|path| {
            path.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("/")
        })
        .collect();
    json!({
        "set": row.set,
        "set_name": row.set_name,
        "component": row.component,
        "component_name": doc.assembly().name(row.component),
        "row": row.row,
        "type": row.kind.to_string(),
        "by": row.by,
        "by_name": row.by_name,
        "occurrences": row.moved_names,
        "paths": paths,
    })
}

/// What the question says, in words, without names: the rows are listed
/// beside it.
fn question_message(count: usize) -> String {
    if count == 1 {
        "This change moves a component off an assembly constraint that holds now.".to_owned()
    } else {
        format!(
            "This change moves components off {count} rows of assembly constraints that hold now."
        )
    }
}
