// SPDX-License-Identifier: MIT
//! The JSON Schema of a sheet's plot settings in 2D drafting
//! (mitcad#4749): the command `drafting_page_setup` of
//! `core/model-api/src/drafting_plot.rs`, written from its fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API. mitcad#5225: `drafting_plot_style_table` in its forms without a
//! file (a table made, edited or taken out), `drafting_plot_style_mode`
//! and `drafting_current_plot_style`.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "drafting_page_setup",
    "drafting_plot_style_table",
    "drafting_plot_style_mode",
    "drafting_current_plot_style",
];

/// What an edit sets of one plot style (mitcad#5225).
fn style_edit() -> Value {
    let flag = |description: &str| json!({"type": "boolean", "description": description});
    let choice = |values: &[&str], description: &str| json!({"type": "string", "enum": values, "description": description});
    json!({
        "type": "object",
        "properties": {
            "style": {"type": ["integer", "string"], "description": "The style: a named table's by name; a color-dependent table's by its color, 1 to 255, or its name (Color_7)"},
            "description": {"type": "string"},
            "color": {"type": "string", "description": "\"object\" (the object's own) or #rrggbb"},
            "dither": flag("Dithered"),
            "grayscale": flag("Plotted in gray"),
            "pen": {"type": "integer", "minimum": 0, "maximum": 32, "description": "The plotter's pen, 0 automatic"},
            "virtual_pen": {"type": "integer", "minimum": 0, "maximum": 255, "description": "The virtual pen, 0 automatic"},
            "screening": {"type": "integer", "minimum": 0, "maximum": 100, "description": "Percent of the color's ink"},
            "linetype": {"type": ["integer", "string"], "description": "\"object\" or a fixed line type, 0 to 30"},
            "adaptive": flag("The line type's pattern fitted to each line"),
            "lineweight": {"type": ["number", "string"], "description": "\"object\" or millimeters, more than 0 and at most 10"},
            "line_end": choice(&["butt", "square", "round", "diamond", "object"], "How open lines end"),
            "line_join": choice(&["miter", "bevel", "round", "diamond", "object"], "How segments join"),
            "fill": choice(&["solid", "checkerboard", "crosshatch", "diamonds", "horizontal_bars", "slant_left", "slant_right", "square_dots", "vertical_bars", "object"], "How filled areas are filled")
        },
        "required": ["style"]
    })
}

/// The named paper sizes (`SheetSize`).
const PAPER_SIZES: &[&str] = &[
    "A4", "A3", "A2", "A1", "A0", "ANSI_A", "ANSI_B", "ANSI_C", "ANSI_D", "ANSI_E",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let flag = |description: &str| json!({"type": "boolean", "description": description});
    let spec = match name {
        "drafting_page_setup" => json!({
            "description": "Sets how a sheet of a drawing plots in Export Drawing's PDF and SVG and in printing (mitcad#4749), in one undo step: the defaults back first (reset), then a page setup of the drawing's file (from), then the fields given. Result: drawing, sheet, settings (style_table, plot_styles, lineweights, scale_lineweights, paper, fit, quarter_turns, page_setup), warnings.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "sheet": {"type": "integer", "minimum": 0, "description": "The sheet (from 0)"},
                "reset": flag("The defaults back first: no plot style table, line weights plotted, a paper of the sheet's size at 1:1"),
                "from": {"type": "string", "description": "A page setup of the drawing's file, by name (the drafting_plot_setup query lists them)"},
                "style_table": {"type": "string", "description": "A plot style table by file name (monochrome.ctb, grayscale.ctb or one loaded into the drawing); empty for none"},
                "plot_styles": flag("Plot with the plot style table's colors and line weights"),
                "lineweights": flag("Plot the objects' line weights; off: every line the thinnest"),
                "scale_lineweights": flag("Scale line weights with a plot fitted to its paper"),
                "paper": {
                    "description": "The paper: a named size, or {\"width\", \"height\"} in mm",
                    "oneOf": [
                        {"type": "string", "enum": PAPER_SIZES},
                        {"type": "object", "properties": {"width": {"type": "number"}, "height": {"type": "number"}}, "required": ["width", "height"]}
                    ]
                },
                "orientation": {"type": "string", "enum": ["landscape", "portrait"], "description": "A named paper's orientation (landscape by default)"},
                "fit": flag("Scaled to fit the paper; off: at 1:1, centered"),
                "quarter_turns": {"type": "integer", "minimum": 0, "maximum": 3, "description": "Quarter turns counterclockwise on the paper"},
                "display_plot_styles": flag("The sheet shown on the screen as it plots, with its plot style table (mitcad#5225)")
            },
            "required": ["drawing", "sheet"],
            "examples": [
                {"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0, "style_table": "monochrome.ctb"},
                {"cmd": "drafting_page_setup", "drawing": "D1", "sheet": 0, "paper": "A4", "orientation": "portrait", "fit": true, "quarter_turns": 1}
            ]
        }),
        "drafting_plot_style_table" => json!({
            "description": "Makes, edits or takes out a plot style table of a drawing (mitcad#5225), in one undo step: remove, then create, then edit of table (the one made when left out; MitCad's own monochrome.ctb or grayscale.ctb edited as the drawing's copy). A color-dependent table has a style for each of the 255 colors, none added, renamed or deleted; a named one has Normal first. What is wrong is refused in words and nothing changes. Result: drawing, loaded, removed, created, edited (the table with every style's properties), tables.",
            "restrictions": ["MCP refuses path (a table file read) and save (a table file written): files are the user's."],
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "path": {"type": "string", "description": "A .ctb or .stb file to load (refused by MCP)"},
                "remove": {"type": "string", "description": "A table of the drawing's own taken out, by file name"},
                "create": {
                    "type": "object",
                    "description": "A new table: a color-dependent one's colors or a named one's Normal, each keeping the object's own",
                    "properties": {
                        "name": {"type": "string", "description": "Its file name; .ctb or .stb added"},
                        "kind": {"type": "string", "enum": ["color", "named"]},
                        "description": {"type": "string"}
                    },
                    "required": ["name", "kind"]
                },
                "table": {"type": "string", "description": "The table edited, by file name"},
                "edit": {
                    "type": "object",
                    "description": "What changes, in this order: its description, named styles deleted, renamed and added, then each style's properties",
                    "properties": {
                        "description": {"type": "string"},
                        "delete": {"type": "array", "items": {"type": "string"}},
                        "rename": {"type": "array", "items": {"type": "object", "properties": {"from": {"type": "string"}, "to": {"type": "string"}}, "required": ["from", "to"]}},
                        "add": {"type": "array", "items": {"type": "string"}},
                        "styles": {"type": "array", "items": style_edit()}
                    }
                },
                "save": {"type": "string", "description": "A .ctb or .stb file the table is written to (refused by MCP)"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0) that plots with the table made (or loaded), in the same undo step; the result then has sheet, settings and warnings as drafting_page_setup's"}
            },
            "required": ["drawing"],
            "examples": [
                {"cmd": "drafting_plot_style_table", "drawing": "D1", "create": {"name": "Office", "kind": "named"}, "edit": {"add": ["Thick"], "styles": [{"style": "Thick", "color": "#000000", "lineweight": 0.7}]}},
                {"cmd": "drafting_plot_style_table", "drawing": "D1", "table": "monochrome.ctb", "edit": {"styles": [{"style": 1, "lineweight": 0.5, "screening": 50}]}}
            ]
        }),
        "drafting_plot_style_mode" => json!({
            "description": "Converts a drawing's plot styles (mitcad#5225), in one undo step. To named: through a color-dependent table, whose colors become named styles (Color_1 to Color_255) in a named table of its name's stem (.stb) that the drawing gets; each layer and each object of a color of its own takes the style of its color, and the sheets plotting with a color-dependent table take the named one. To color: every named style dropped (by layer again), the sheets plotting with a named table take table (none when left out). Result: drawing, color_dependent, table, layers, entities, sheets, tables.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "mode": {"type": "string", "enum": ["named", "color"], "description": "named or color (color-dependent)"},
                "table": {"type": "string", "description": "A color-dependent table (.ctb) by file name: to named, the one whose colors become the styles; to color, the one the sheets take"}
            },
            "required": ["drawing", "mode"],
            "examples": [
                {"cmd": "drafting_plot_style_mode", "drawing": "D1", "mode": "named", "table": "monochrome.ctb"},
                {"cmd": "drafting_plot_style_mode", "drawing": "D1", "mode": "color"}
            ]
        }),
        "drafting_current_plot_style" => json!({
            "description": "Sets the plot style new objects of a drawing of named plot styles take (mitcad#5225, CPLOTSTYLE), in one undo step: ByLayer, ByBlock or a named style (added to the drawing's names when it lacks it). Refused in a color-dependent drawing. Result: drawing, style.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "style": {"type": "string", "description": "ByLayer, ByBlock or a style of the sheet's named table"}
            },
            "required": ["drawing", "style"],
            "examples": [{"cmd": "drafting_current_plot_style", "drawing": "D1", "style": "Thick"}]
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
