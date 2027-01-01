// SPDX-License-Identifier: MIT
//! The JSON Schemas of the Notebook's commands (mitcad#8137,
//! `core/model-api/src/notebook.rs`): pages, folders, pins, Named Places,
//! to-dos on a component and files.

use serde_json::{Value, json};

use super::data::{attachments, author, comment_target};
use super::{choice, flag, text};

pub(super) const COMMANDS: &[&str] = &[
    "add_page",
    "edit_page",
    "rename_page",
    "move_page",
    "delete_page",
    "pin_page",
    "add_page_folder",
    "rename_page_folder",
    "delete_page_folder",
    "set_notebook_pins_visible",
    "add_named_place",
    "edit_named_place",
    "delete_named_place",
    "add_component_todo",
    "pin_todo_to_component",
    "add_notebook_file",
    "delete_notebook_file",
    // export_notebook and import_notebook read and write the user's folders,
    // so MCP does not permit them.
];

/// What a page's Markdown holds of its own.
const MARKDOWN: &str = "Markdown. - [ ], - [?] and - [x] are to-dos: open, to check, done. A to-do's line ends in ^C<n>, which names it: keep it with the line. [[Rib 3]] links to an item of the design by its name, [[Bracket/Hole 1]] to one of another component, ![[Width]] shows a value or a picture in place";

fn page() -> Value {
    json!({"type": "string", "minLength": 1, "description": "The page (N3), as the notebook query lists it"})
}

fn place() -> Value {
    json!({"type": "string", "minLength": 1, "description": "The Named Place (P2), as the notebook query lists it"})
}

fn component() -> Value {
    json!({"type": "string", "description": "The component whose Notebook it is (C2); left out: the root's"})
}

fn may_resolve() -> Value {
    json!({"type": "boolean", "description": "Set by MCP from the user's preference; a value given is replaced"})
}

/// `LinkTarget`.
fn link_target() -> Value {
    json!({
        "oneOf": [
            {"type": "object", "properties": {"item": comment_target()}, "required": ["item"], "additionalProperties": false},
            {"type": "object", "properties": {"component": {"type": "string", "description": "A component (C2)"}}, "required": ["component"], "additionalProperties": false},
            {"type": "object", "properties": {"annotation": {"type": "integer", "minimum": 1, "description": "An annotation's number"}}, "required": ["annotation"], "additionalProperties": false},
            {"type": "object", "properties": {"place": {"type": "integer", "minimum": 1, "description": "A Named Place's number: 2 for P2"}}, "required": ["place"], "additionalProperties": false},
            {"type": "object", "properties": {"todo": {"type": "integer", "minimum": 1, "description": "A to-do's number: 3 for C3"}}, "required": ["todo"], "additionalProperties": false},
            {"type": "object", "properties": {"page": {"type": "integer", "minimum": 1, "description": "A page's number: 1 for N1"}}, "required": ["page"], "additionalProperties": false},
            {"type": "object", "properties": {"file": {"type": "integer", "minimum": 1, "description": "A file's number: 1 for F1"}}, "required": ["file"], "additionalProperties": false},
            {"type": "object", "properties": {"drawing": {"description": "A drawing's id"}}, "required": ["drawing"], "additionalProperties": false}
        ],
        "description": "What it is about, as the link_items query gives an item's target"
    })
}

fn links() -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "name": text("The link's name in the text, between the brackets"),
                "target": link_target(),
                "line": {"type": "integer", "minimum": 0, "description": "Which link of the name: its line in the page's new text, from 0, as the notebook_page query's links have it. Left out: the only link of the name, or those without a target; with as many entries as links of the name, each in its order"},
                "column": {"type": "integer", "minimum": 0, "description": "Its place in that line, as the notebook_page query's links have it, where the line has several links of the name"}
            },
            "required": ["name", "target"],
            "additionalProperties": false
        },
        "description": "What links of the text are about, needed only where a name fits several items: such a link stays unresolved, it is never guessed. A target given for a link that has one already takes its place"
    })
}

fn files() -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "name": text("The file's name, which the text's ![[name]] or [[name]] has; not one of another file of the design"),
                "data": {"type": "string", "description": "The file's bytes in base64: a PNG or JPEG of at most 4 MB, another file of at most 32 MB"}
            },
            "required": ["name", "data"],
            "additionalProperties": false
        },
        "description": "Pictures and files the text shows or links to, kept with it in one undo step"
    })
}

/// A command's schema (fields without `cmd`).
pub(super) fn spec(name: &str) -> Option<Value> {
    let folder = || text("The folder's path (Tests/Loads)");
    let spec = match name {
        "add_page" => json!({
            "description": "Makes a page in a component's Notebook, one undo step. Every checkbox becomes a to-do with a number. A name the folder has gets a number. What an agent writes waits for the user's review before agents read it again. Result: id, name.",
            "properties": {
                "name": text("The page's name"),
                "component": component(),
                "folder": {"type": "string", "description": "The folder's path (Tests/Loads), made when it is not there; left out: the top"},
                "text": {"type": "string", "description": MARKDOWN},
                "links": links(),
                "files": files(),
                "author": author(),
                "may_resolve": may_resolve()
            },
            "required": ["name"],
            "examples": [{"cmd": "add_page", "name": "Test results", "text": "# Load test\n[[Rib 3]] bent at 40 N.\n- [ ] Make [[Rib 3]] 4 mm"}]
        }),
        "edit_page" => json!({
            "description": "Changes a page's text, one undo step: give text (the whole page), find with replace, or append. Prefer find and append: they leave the rest, also what you may not read (withheld in the notebook_page answer), as it is. A new checkbox becomes a to-do; one an agent leaves out moves to the To-dos page; an agent's [x] is to check unless the user allows it. To say what was done on a to-do use address_comment. Result: changed.",
            "properties": {
                "id": page(),
                "text": {"type": "string", "description": MARKDOWN},
                "find": text("Words that are on the page exactly once; goes with replace"),
                "replace": {"type": "string", "description": "What takes their place"},
                "append": text("Lines written at the page's end"),
                "links": links(),
                "files": files(),
                "author": author(),
                "may_resolve": may_resolve(),
                "unmarked": flag(false, "The application's: text is without the to-dos' ^C<n> markers, and each to-do keeps the record it had by its words. Leave it out and keep the markers"),
                "continues": flag(false, "The application's: more of the stretch of writing that the last undo step is, taken into that step. Leave it out")
            },
            "required": ["id"],
            "examples": [{"cmd": "edit_page", "id": "N1", "append": "\n## Plan\n- [ ] Thicken [[Rib 3]]"},
                         {"cmd": "edit_page", "id": "N1", "find": "3 mm", "replace": "4 mm"}]
        }),
        "rename_page" => json!({
            "description": "Renames a page; every link to it follows in the same undo step. Result: changed.",
            "properties": {"id": page(), "name": text("Its new name, not one of another page in its folder")},
            "required": ["id", "name"],
            "examples": [{"cmd": "rename_page", "id": "N1", "name": "Load test"}]
        }),
        "move_page" => json!({
            "description": "Moves a page to a folder and a place in the list. Result: changed.",
            "properties": {
                "id": page(),
                "folder": {"type": "string", "description": "The folder's path, \"\" the top; left out: it stays"},
                "before": {"type": "string", "description": "The page it goes before (N2); left out: the last"}
            },
            "required": ["id"],
            "examples": [{"cmd": "move_page", "id": "N3", "folder": "Tests", "before": "N1"}]
        }),
        "delete_page" => json!({
            "description": "Deletes a page. An agent's deletion moves its to-dos to the To-dos page.",
            "properties": {"id": page(), "author": author()},
            "required": ["id"],
            "examples": [{"cmd": "delete_page", "id": "N3"}]
        }),
        "pin_page" => json!({
            "description": "Pins a page to the model, or takes its pin away with a null target. Result: changed.",
            "properties": {
                "id": page(),
                "target": {"anyOf": [link_target(), {"type": "null"}], "description": "A component or an item of the model with a place; null: no pin"},
                "shows": choice(&["first_lines", "title", "pin"], "What the pin shows; default first_lines")
            },
            "required": ["id", "target"],
            "examples": [{"cmd": "pin_page", "id": "N1", "target": {"item": {"feature": "F3"}}, "shows": "title"},
                         {"cmd": "pin_page", "id": "N1", "target": null}]
        }),
        "add_page_folder" => json!({
            "description": "Makes a folder for pages. Result: changed.",
            "properties": {"path": folder(), "component": component()},
            "required": ["path"],
            "examples": [{"cmd": "add_page_folder", "path": "Tests/Loads"}]
        }),
        "rename_page_folder" => json!({
            "description": "Renames or moves a folder with its pages. Result: changed.",
            "properties": {"path": folder(), "to": text("Its new path"), "component": component()},
            "required": ["path", "to"],
            "examples": [{"cmd": "rename_page_folder", "path": "Tests", "to": "Load tests"}]
        }),
        "delete_page_folder" => json!({
            "description": "Deletes a folder with its pages. An agent's deletion moves their to-dos to the To-dos page.",
            "properties": {"path": folder(), "component": component(), "author": author()},
            "required": ["path"],
            "examples": [{"cmd": "delete_page_folder", "path": "Tests"}]
        }),
        "set_notebook_pins_visible" => json!({
            "description": "The eye of a component's Notebook: shows or hides its pins. Result: changed.",
            "properties": {"visible": {"type": "boolean"}, "component": component()},
            "required": ["visible"],
            "examples": [{"cmd": "set_notebook_pins_visible", "visible": false}]
        }),
        "add_named_place" => json!({
            "description": "Names a face, an edge, a vertex, a sketch's point or a free point, so that pages and people can speak of it. The name is unique in its component. Result: id.",
            "properties": {"name": text("The name (Bearing seat)"), "target": comment_target()},
            "required": ["name", "target"],
            "examples": [{"cmd": "add_named_place", "name": "Bearing seat", "target": {"body": "F2.b0", "face": "F2:end(r{c1})"}}]
        }),
        "edit_named_place" => json!({
            "description": "Renames a Named Place, names another place with it, or shows or hides its label. Links follow a rename in the same undo step. Result: changed.",
            "properties": {
                "id": place(),
                "name": text("Its new name"),
                "target": comment_target(),
                "visible": {"type": "boolean", "description": "Whether its label is shown in the view"}
            },
            "required": ["id"],
            "examples": [{"cmd": "edit_named_place", "id": "P1", "name": "Upper seat"}]
        }),
        "delete_named_place" => json!({
            "description": "Deletes a Named Place; links to it are broken.",
            "properties": {"id": place()},
            "required": ["id"],
            "examples": [{"cmd": "delete_named_place", "id": "P1"}]
        }),
        "add_component_todo" => json!({
            "description": "Adds a to-do about a whole component, on its To-dos page; add_comment adds one about anything else. Result: id.",
            "properties": {
                "component": {"type": "string", "description": "The component (C2)"},
                "text": text("What has to change"),
                "author": author(),
                "attachments": attachments()
            },
            "required": ["component", "text"],
            "examples": [{"cmd": "add_component_todo", "component": "C2", "text": "Make it in one piece"}]
        }),
        "pin_todo_to_component" => json!({
            "description": "Makes a to-do about a whole component; retarget_comment makes it about anything else.",
            "properties": {
                "id": {"type": "string", "minLength": 1, "description": "The to-do (C3)"},
                "component": {"type": "string", "description": "The component (C2)"}
            },
            "required": ["id", "component"],
            "examples": [{"cmd": "pin_todo_to_component", "id": "C3", "component": "C2"}]
        }),
        "add_notebook_file" => json!({
            "description": "Keeps a picture or another file with the pages, which show or link it by its name; edit_page's files does both in one step. Result: name.",
            "properties": {
                "name": text("The file's name (datasheet.pdf)"),
                "data": {"type": "string", "description": "The file's bytes in base64: a PNG or JPEG of at most 4 MB, another file of at most 32 MB"}
            },
            "required": ["name", "data"],
            "examples": [{"cmd": "add_notebook_file", "name": "note.txt", "data": "SGVsbG8="}]
        }),
        "delete_notebook_file" => json!({
            "description": "Takes a picture or a file out of the design; links to it are broken.",
            "properties": {"name": text("The file's name")},
            "required": ["name"],
            "examples": [{"cmd": "delete_notebook_file", "name": "note.txt"}]
        }),
        _ => return None,
    };
    Some(spec)
}
