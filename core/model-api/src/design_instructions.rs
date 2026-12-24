// SPDX-License-Identifier: MIT
//! Design Instructions for AI assistants (mitcad#5776,
//! `mitcad_model::Document::set_design_instructions`; see
//! `reference/app-and-agents.md`, "Project and Design Instructions"): the
//! `set_design_instructions` command and the `design_instructions` query.
//!
//! The query gives the text for the application's own editor and review.
//! An agent never reads it through this query unread by the user: MCP
//! (`mitcad_mcp::agent_content`) answers it, and `agent_instructions`, only
//! with what the user approved on this computer.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DesignInstructionsCommand {
        // The design's instructions, Markdown; empty or null clears them.
        "set_design_instructions" => Set {
            #[serde(default)]
            text: Option<String>,
        },
    }
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DesignInstructionsCommand,
) -> Result<Value, ApiError> {
    match command {
        DesignInstructionsCommand::Set { text } => {
            let changed = doc
                .set_design_instructions(text.as_deref().unwrap_or(""))
                .map_err(|e| ApiError(e.to_string()))?;
            // The text is not echoed: an answer an agent reads says only
            // what changed.
            Ok(json!({
                "changed": changed,
                "empty": doc.design_instructions().is_empty(),
                "characters": doc.design_instructions().chars().count(),
            }))
        }
    }
}

/// The `agent_instructions` query as the model alone answers it: never
/// the text, only whether the design has instructions. MCP answers this
/// query itself, with the project's and the design's instructions the user
/// approved on this computer (`mitcad_mcp::agent_content`); the model knows
/// neither the project nor the approvals, so it withholds everything.
pub(crate) fn agent_query<K: Kernel>(doc: &Document<K>) -> Value {
    let design = if doc.design_instructions().is_empty() {
        json!({"status": "none"})
    } else {
        json!({"status": "pending"})
    };
    json!({
        "project": {"status": "unavailable"},
        "design": design,
    })
}

/// The `design_instructions` query: `{"text", "empty", "characters"}`.
pub(crate) fn query<K: Kernel>(doc: &Document<K>) -> Value {
    let text = doc.design_instructions();
    json!({
        "text": text,
        "empty": text.is_empty(),
        "characters": text.chars().count(),
    })
}
