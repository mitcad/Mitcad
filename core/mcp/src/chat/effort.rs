// SPDX-License-Identifier: MIT
//! The reasoning effort chosen beside the model in the chat panel
//! (mitcad#3311): which level names an agent may be given, Claude Code's
//! fixed levels, and whether an agent's error is a refusal of the level.
//!
//! Each agent takes the level its own way: Claude Code as `--effort` on its
//! command line ([`super::claude::arguments`]), Codex with each turn's
//! parameters ([`super::codex`]), a custom ACP agent through its
//! `thought_level` configuration option ([`super::acp`]). The names are
//! passed on unchanged, so that a level a later agent adds needs no change
//! here; only their characters are checked, as a model's name is.

use serde_json::{Value, json};

/// Claude Code's levels for `--effort` (2.1.x); another one can be typed.
const CLAUDE_LEVELS: [(&str, &str); 5] = [
    ("low", "Low"),
    ("medium", "Medium"),
    ("high", "High"),
    ("xhigh", "Extra high"),
    ("max", "Max"),
];

/// A level's name as an agent's option or parameter: letters, digits and
/// `. - _`, at most 64 characters, not starting with a dash (so that it is
/// never read as an option of a command line).
pub(crate) fn valid_effort(effort: &str) -> bool {
    !effort.is_empty()
        && effort.len() <= 64
        && !effort.starts_with('-')
        && effort
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// The panel's choices for Claude Code: its fixed levels, and that a typed
/// one is taken (its version may know more).
pub fn claude_levels() -> Value {
    let levels: Vec<Value> = CLAUDE_LEVELS
        .iter()
        .map(|(id, name)| json!({"id": id, "name": name}))
        .collect();
    json!({"efforts": levels, "typed": true})
}

/// Whether an agent's error after a request with an explicit level is about
/// that level: its text names the effort or the reasoning (Claude Code's
/// `--effort` check, a service's `reasoning.effort` refusal). Only asked
/// for a message that carried a level, so another error is never taken for
/// one.
pub(crate) fn refusal(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("effort") || lower.contains("reasoning") || lower.contains("thought_level")
}

/// The op `effort_refused`: `text` (the agent's error or what it wrote to
/// its error output) → `refused`.
pub fn refused(request: &Value) -> Value {
    let text = super::text_field(request, "text");
    json!({"refused": !text.trim().is_empty() && refusal(text)})
}
