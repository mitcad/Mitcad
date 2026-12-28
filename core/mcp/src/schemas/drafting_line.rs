// SPDX-License-Identifier: MIT
//! The JSON Schemas of the drafting command line (mitcad#4735): the
//! commands of `core/model-api/src/drafting_line.rs`, written from their
//! fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "drafting_command_line",
    "drafting_aliases",
    "drafting_hatch_patterns",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "drafting_command_line" => json!({
            "description": "Gives the design's drafting command line one input, as a person types it in a drawing (mitcad#4735): input text starts a command by its id, name or alias (line, l) or answers the running command's prompt (a point 10,5 or @20<45, a distance, an option's name, U to take back the last value); point, option, enter, cancel (Esc), back and repeat give the rest. A command typed now starts in the drawing's model space, or with sheet in that sheet's paper space, or with sheet and view in the model space through that model space viewport; a running one goes on in its own. Typed coordinates are read in the place's current UCS (ucs command, mitcad#4902); * before them gives world coordinates. Each command that changes the drawing is one undo step when it ends. Result: command (the running one), prompt (ask, prompt, options, default, base), message (why an input was refused), ended (\"finished\" or \"cancelled\"), report (what a measure or List reports: rows of key, name, shown value and value), clipboard (the clip a copy that ended gave, for drafting_paste), drawing, undo (the label of the step a command that ended made), history (the lines this input added to the command history: the prompt with its answer, what the line said), undo_request (what U, Undo or Redo typed asks: {action: undo, steps} or {action: redo}; run undo that many times, or redo).",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): a command typed now starts in its paper space; left out, in the drawing's model space"},
                "view": {"type": "integer", "minimum": 0, "description": "A model space viewport of the sheet, by its view's id: a command typed now runs in the model space through it, in its UCS"},
                "input": {
                    "type": "object",
                    "description": "One input: {input: text, text} typed text; {input: point, at: [x, y]} a clicked point in the space's unit; {input: pick, handle, at} an entity picked at a point (a modify command's object); {input: selection, handles}; {input: option, id}; {input: enter}; {input: cancel}; {input: back}; {input: repeat}",
                    "properties": {
                        "input": {"type": "string", "enum": ["text", "point", "pick", "selection", "option", "enter", "cancel", "back", "repeat"]},
                        "text": {"type": "string"},
                        "cursor": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "With text: where the pointer is, the direction of a length typed alone"},
                        "at": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                        "handle": {"type": "string"},
                        "handles": {"type": "array", "items": {"type": "string"}},
                        "id": {"type": "string"}
                    },
                    "required": ["input"]
                },
                "clipboard": {"type": "object", "description": "A clip for PasteClip, given before the input: what drafting_copy or a copy in another design gave"},
                "base": {"type": "string", "description": "The design's folder, from which External References and Attach External Reference read drawing files. File IO: MCP refuses it; leave it out"},
                "unsaved": {"type": "array", "items": {"type": "string"}, "description": "Drawing files open in the app with changes not saved, which Edit Reference refuses (mitcad#5215); the app gives them"},
                "shown": {"type": "array", "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}, "minItems": 2, "maxItems": 2, "description": "What the view shows of the space, two opposite corners: the window View's Save saves (mitcad#5226)"}
            },
            "required": ["drawing", "input"],
            "examples": [
                {"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "text", "text": "line"}},
                {"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "text", "text": "@40,0"}},
                {"cmd": "drafting_command_line", "drawing": "D1", "sheet": 0, "input": {"input": "point", "at": [20, 15]}},
                {"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "selection", "handles": ["2A", "2B"]}},
                {"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "option", "id": "close"}},
                {"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "enter"}}
            ]
        }),
        "drafting_aliases" => json!({
            "description": "Reads a drafting alias file (mitcad#4735) into the design's command line: a line `alias, command` each over the classic aliases; # starts a comment. Result: problems (each line it could not read, in words) and commands (id, name, aliases).",
            "properties": {
                "text": {"type": "string", "description": "The alias file's text"}
            },
            "required": ["text"],
            "examples": [{"cmd": "drafting_aliases", "text": "ln, line\n"}]
        }),
        "drafting_hatch_patterns" => json!({
            "description": "Reads the user's hatch pattern file (mitcad#4746), a .pat definition file (*NAME, description; then angle, x, y, dx, dy[, dashes] lines in millimeters; ; starts a comment): its patterns are found before MitCad's own of the same name, replacing the file read before. Result: problems (each line it could not read, in words), user (the file's patterns) and patterns (every pattern name there is now).",
            "properties": {
                "text": {"type": "string", "description": "The pattern file's text"}
            },
            "required": ["text"],
            "examples": [{"cmd": "drafting_hatch_patterns", "text": "*BRICKS, my bricks\n0, 0,0, 0,6\n90, 0,0, 6,6, 6,-6\n"}]
        }),
        _ => return None,
    };
    Some(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_here_has_its_spec() {
        for name in COMMANDS {
            assert!(spec(name).is_some(), "{name}");
        }
    }
}
