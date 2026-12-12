// SPDX-License-Identifier: MIT
//! Which tool calls of the chat's own bridge connection ask the user first
//! (mitcad#947). The live server asks this for every call of that
//! connection before it runs the tool; the panel shows a card for `ask`.
//!
//! The approval modes (Preferences › AI Assistants › Chat):
//!
//! | mode | reads | model edits | file operations, undo past the message's start, other tools |
//! |---|---|---|---|
//! | `ask` (Ask every time) | run | ask | ask |
//! | `model` (Model edits allowed, the default) | run | run | ask |
//! | `all` (Allow everything) | run | run | run |
//!
//! A kind the user allowed always (Always allow, per agent) runs in every
//! mode. The kinds: `read`, `edit`, `document_save`, `document_open`,
//! `model_export`, `insert_board` (`model_insert_board`, mitcad#2648),
//! `import_file` (`model_import`, mitcad#4405: its path, or the name of
//! the file sent inline), `screenshot_file`, `render_file` (`model_render` with a
//! path, mitcad#1487), `file_command` (a `file.*` command of
//! `ui_command`), `undo_past_start` and `other` (a tool this policy does not
//! know, which asks); and `document_new` (mitcad#1266), a new design beside
//! the open ones, which is classed as a model edit; and `form_edit`
//! (`cloud_publish_suggest`, mitcad#2609), a suggestion filled into MitCad
//! Cloud's open publish form, which runs in every mode as a read does: the
//! user checks the form before Publish; `feedback_refine` (mitcad#2626), a
//! refined wish filled into Send Feedback's open form, is one too: the user
//! checks it before sending.

use serde_json::{Value, json};

use super::text_field;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Read,
    Edit,
    // File operations, an undo past the start and unknown tools.
    Guarded,
}

pub fn decide(request: &Value) -> Value {
    let tool = text_field(request, "tool");
    let arguments = request.get("arguments").unwrap_or(&Value::Null);
    let mode = match text_field(request, "mode") {
        "ask" => "ask",
        "all" => "all",
        _ => "model",
    };
    let always: Vec<&str> = request
        .get("always")
        .and_then(Value::as_array)
        .map(|kinds| kinds.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let past_start = match (
        request.get("turn_depth").and_then(Value::as_i64),
        request.get("undo_depth").and_then(Value::as_i64),
    ) {
        (Some(start), Some(now)) => now <= start,
        // No message's start to keep: every undo is past it.
        _ => true,
    };
    let (class, kind, path) = classify(tool, arguments, past_start);
    let allowed = always.contains(&kind);
    let ask = match class {
        Class::Read => false,
        Class::Edit => mode == "ask" && !allowed,
        Class::Guarded => mode != "all" && !allowed,
    };
    json!({
        "verdict": if ask { "ask" } else { "run" },
        "kind": kind,
        "path": path,
    })
}

fn classify(
    tool: &str,
    arguments: &Value,
    past_start: bool,
) -> (Class, &'static str, Option<String>) {
    let path = || {
        arguments
            .get("path")
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty())
            .map(|path| super::cut(path, 1000))
    };
    match tool {
        "document_list" | "model_query" | "ui_state" | "ui_log" | "ui_camera" | "ui_select" => {
            (Class::Read, "read", None)
        }
        // Scene-aware navigation's picks and bounds only read (mitcad#3224).
        "ui_pick" | "ui_bounds" => (Class::Read, "read", None),
        // ui_navigate moves the view only, as ui_camera does (mitcad#3226).
        "ui_navigate" => (Class::Read, "read", None),
        "ui_screenshot" => match path() {
            Some(file) => (Class::Guarded, "screenshot_file", Some(file)),
            None => (Class::Read, "read", None),
        },
        // A picture of the design (mitcad#1487): a read, unless it writes
        // a file.
        "model_render" => match path() {
            Some(file) => (Class::Guarded, "render_file", Some(file)),
            None => (Class::Read, "read", None),
        },
        "model_command" => {
            // One command, or an array of them (mitcad#689). The app runs an
            // undo only alone, but any undo entry of an array counts
            // (mitcad#1322).
            let is_undo = |entry: &Value| entry.get("cmd").and_then(Value::as_str) == Some("undo");
            let undo = match arguments.get("command") {
                Some(Value::Array(entries)) => entries.iter().any(is_undo),
                Some(command) => is_undo(command),
                None => false,
            };
            if undo && past_start {
                (Class::Guarded, "undo_past_start", None)
            } else {
                (Class::Edit, "edit", None)
            }
        }
        // Its listing of the commands only reads (mitcad#1269).
        "ui_command"
            if arguments.get("search").is_some() && text_field(arguments, "id").is_empty() =>
        {
            (Class::Read, "read", None)
        }
        "ui_command" => {
            let id = text_field(arguments, "id");
            if id == "edit.undo" && past_start {
                (Class::Guarded, "undo_past_start", None)
            } else if id.starts_with("file.") {
                (Class::Guarded, "file_command", None)
            } else {
                (Class::Edit, "edit", None)
            }
        }
        // Reading the guide step only reads; showing or ending one holds
        // back the user's input as an edit would (mitcad#2012).
        "ui_guide" if matches!(text_field(arguments, "action"), "" | "state") => {
            (Class::Read, "read", None)
        }
        "ui_guide" => (Class::Edit, "edit", None),
        // A form edit (mitcad#2609): the suggestion fills MitCad Cloud's open
        // publish form, which the user checks before pressing Publish; no
        // design, file or account changes, so no card in any mode.
        "cloud_publish_suggest" => (Class::Read, "form_edit", None),
        // Refine with AI in Send Feedback (mitcad#2626): the refined wish
        // fills the open feedback form, which the user checks and sends.
        "feedback_refine" => (Class::Read, "form_edit", None),
        // The message band's close button (mitcad#4286): the message stays
        // in the history and its stub; nothing of the design changes.
        "ui_close_message" => (Class::Read, "read", None),
        "document_save" => (Class::Guarded, "document_save", path()),
        "document_open" => (Class::Guarded, "document_open", path()),
        "model_export" => (Class::Guarded, "model_export", path()),
        // A circuit board read from a file into the design (mitcad#2648).
        "model_insert_board" => (Class::Guarded, "insert_board", path()),
        // A mesh or CAD file read into the design (mitcad#4405): the card
        // names its path, or the name of the file sent inline.
        "model_import" => {
            let file = path().or_else(|| {
                arguments
                    .get("filename")
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty())
                    .map(|name| super::cut(name, 1000))
            });
            (Class::Guarded, "import_file", file)
        }
        // A new, empty design beside the open ones (mitcad#1266): it
        // replaces and writes over nothing, so it runs as a model edit does.
        "document_new" => {
            let place = [
                text_field(arguments, "folder"),
                text_field(arguments, "name"),
            ]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("/");
            let place = (!place.is_empty()).then(|| super::cut(&place, 1000));
            (Class::Edit, "document_new", place)
        }
        _ => (Class::Guarded, "other", None),
    }
}
