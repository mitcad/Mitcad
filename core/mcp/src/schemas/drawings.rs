// SPDX-License-Identifier: MIT
//! The JSON Schemas of the drawing commands (mitcad#1918): drawings kept in
//! the design, their sheets, views, annotations, revisions, title blocks,
//! the model's items and line styles in views (`core/model-api/src/drawings.rs`,
//! `drawing_annotations.rs`, `drawing_templates.rs`, `drawing_lines.rs`),
//! and cut sheets (`cut_sheets.rs`), written from their fields as [`super`]
//! writes the others.

use serde_json::{Value, json};

use super::{choice, flag, id, ids, number, object, text};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "add_drawing",
    "edit_drawing",
    "delete_drawing",
    "add_drawing_sheet",
    "edit_drawing_sheet",
    "delete_drawing_sheet",
    "add_drawing_view",
    "edit_drawing_view",
    "delete_drawing_view",
    "add_drawing_annotation",
    "edit_drawing_annotation",
    "delete_drawing_annotation",
    "add_drawing_revision",
    "edit_drawing_revision",
    "delete_drawing_revision",
    "drawing_model_items",
    "keep_drawing_model_items",
    "edit_drawing_line",
    "edit_drawing_title_block",
    "propose_drawing_welds",
    "add_cut_sheet",
    "edit_cut_sheet",
    "add_cut_sheet_parts",
    "edit_cut_sheet_part",
    "delete_cut_sheet_parts",
    "nest_cut_sheet",
    // Section hatching per body (mitcad#3135).
    "edit_drawing_hatch",
    // A sheet's place in its drawing (mitcad#3187).
    "move_drawing_sheet",
    // Default sheet names numbered in the sheets' order (mitcad#3650).
    "renumber_drawing_sheets",
    // A sheet duplicated, and a sheet's items pasted (mitcad#3651).
    "duplicate_drawing_sheet",
    "paste_drawing_items",
    // Hidden and tangent edges per body in a view (mitcad#5158).
    "edit_drawing_body_edges",
    // Tables' formats kept in a sheet's template (mitcad#5676).
    "save_drawing_table_format",
    "apply_drawing_table_format",
    // Lines and automatic centre marks hidden in views (mitcad#5933).
    "show_drawing_lines",
    "hide_drawing_center_mark",
    "show_drawing_center_marks",
    // Inspection balloons, fiducials and inspection tables (mitcad#6963).
    "add_inspection_balloons",
    "renumber_inspection_balloons",
    "add_fiducial",
    "add_inspection_table",
    // A projected view made a base view and the other way (mitcad#6966).
    "convert_drawing_view",
    // Views moved to another sheet of their drawing (mitcad#6961).
    "move_drawing_views",
];

/// The named sheet sizes (`SheetSize`).
const SHEET_SIZES: &[&str] = &[
    "A4", "A3", "A2", "A1", "A0", "ANSI_A", "ANSI_B", "ANSI_C", "ANSI_D", "ANSI_E",
];

/// The sides of a projected view (`Side`).
const SIDES: &[&str] = &[
    "right",
    "left",
    "above",
    "below",
    "above_right",
    "above_left",
    "below_right",
    "below_left",
];

/// The annotation types a view takes (`AnnotationType`), besides the
/// dimension whose picks choose its type and the drawn text, line and arc.
const ANNOTATIONS: &[&str] = &[
    "linear",
    "angle",
    "radius",
    "diameter",
    "ordinate",
    "center_mark",
    "centerline",
    "note",
    "datum",
    "frame",
    "finish",
    "hole_table",
    "parts_list",
    "balloon",
    "center_pattern",
    "edge_extension",
    "hole_callout",
    "weld",
    // The bends of a Flat Pattern view in their order (mitcad#3124).
    "bend_table",
    // An edge break symbol, ISO 13715 (mitcad#3793).
    "edge_break",
];

const PEN_WIDTHS: &[&str] = &["thin", "thick", "extra_thick"];
const PEN_PATTERNS: &[&str] = &["continuous", "dashed", "chain", "phantom"];
const PEN_NAMES: &[&str] = &["thin", "thick", "extra_thick", "hidden", "chain"];

fn drawing() -> Value {
    id("The drawing: its id (D1) or name")
}

fn cut_sheet() -> Value {
    id("The cut sheet: its id (D1) or name")
}

fn sheet(description: &str) -> Value {
    json!({"type": "integer", "minimum": 0, "description": description})
}

fn view() -> Value {
    json!({"type": "integer", "minimum": 1, "description": "The view by its id in the drawing (the drawing query lists them)"})
}

/// Bodies and components a view alone hides (mitcad#6258).
fn hidden_placements(description: &str) -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "body": {"type": "string", "description": "The body (F2.b0)"},
                "occurrence": {"type": "string", "description": "The occurrence path that places the body (O1/O4); alone, the component there with everything it places, bodies added later too"}
            },
            "additionalProperties": false
        },
        "description": description
    })
}

/// A point or an offset on the sheet, mm.
fn p2(description: &str) -> Value {
    json!({"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"},
           "description": format!("{description}: [x, y] in sheet mm")})
}

/// A section's cutting line of more than one leg (mitcad#3954): its corners.
fn section_path() -> Value {
    json!({"type": "array", "minItems": 3, "items": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}},
           "description": "A section's cutting line of more than one leg on its parent, in place of line: its corners, sheet points [[x, y], [x, y], ...]; an offset section's are squared into legs along the line and jogs across it, an angled section's are its start, its bends (one or more, a degree at least at each) and its end"})
}

/// A new section's `depth` (mitcad#6983).
fn section_depth() -> Value {
    json!({"type": "number", "exclusiveMinimum": 0,
           "description": "A section view's depth, model mm: only what lies within it behind the cut is shown, the cut faces staying; everything behind the cut when left out. Not for a cross-section"})
}

/// A placed section's `depth`: millimetres, its line dragged, or none
/// again.
fn edited_section_depth() -> Value {
    json!({"description": "A section view's depth, only what lies within it behind the cut being shown: model mm above 0; {\"leg\": k, \"to\": [x, y]}, as far behind the plane of its cutting line's leg k (0 the first) as this sheet point on the parent lies; null shows everything behind the cut again",
           "anyOf": [
               {"type": "number", "exclusiveMinimum": 0},
               {"type": "object",
                "properties": {"leg": {"type": "integer", "minimum": 0},
                               "to": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}}},
                "required": ["leg", "to"], "additionalProperties": false},
               {"type": "null"}]})
}

/// What a section's `path` makes (mitcad#3954).
fn section_cut(description: &str) -> Value {
    choice(&["offset", "angled"], description)
}

/// A section's straight cutting line: its two ends on the sheet.
fn section_line(description: &str) -> Value {
    json!({"type": "array", "minItems": 2, "maxItems": 2,
           "items": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}},
           "description": description})
}

/// A section's arrow moved along its end leg (mitcad#3954).
fn arrow_move() -> Value {
    json!({"type": "object",
           "properties": {"end": {"type": "integer", "enum": [0, 1]}, "by": {"type": "number"}},
           "required": ["end", "by"], "additionalProperties": false,
           "description": "A section's arrow moved along its end leg by `by` (sheet mm, away from the view positive), its letter following; the cut stays. End 0 the one at the line's start, 1 at its end; an arrow comes no nearer than the cut's end. An auxiliary view's viewing arrow is end 0, moved along its line of sight (away from its edge positive)"})
}

/// A section's arrow put back to its place (mitcad#3954).
fn arrow_reset() -> Value {
    json!({"type": "integer", "enum": [0, 1],
           "description": "A section's arrow put back to its place: 0 the one at the line's start, 1 at its end"})
}

/// `edit_drawing_view`'s fields of a section's cutting line and arrows
/// (mitcad#3954), added after its schema is written: one more property in
/// its `json!` would pass the macro's recursion limit.
fn with_section_line_edits(mut schema: Value) -> Value {
    if let Some(properties) = schema["properties"].as_object_mut() {
        properties.insert("arrow_move".into(), arrow_move());
        properties.insert("arrow_reset".into(), arrow_reset());
        properties.insert(
            "line".into(),
            section_line(
                "A section's cutting line drawn again on its parent: two sheet points [[x, y], [x, y]]; the section is then straight and keeps looking the way it looked",
            ),
        );
        properties.insert("path".into(), section_path());
        properties.insert(
            "cut".into(),
            section_cut("What path makes (the section's own kind when left out, else offset)"),
        );
        properties.insert("depth".into(), edited_section_depth());
    }
    schema
}

pub(super) fn size() -> Value {
    json!({
        "description": "The sheet size: a named one, or {\"width\", \"height\"} in mm of the user's own (10 to 10 000 each way)",
        "oneOf": [
            {"type": "string", "enum": SHEET_SIZES},
            {"type": "object", "properties": {"width": {"type": "number"}, "height": {"type": "number"}}, "required": ["width", "height"]}
        ]
    })
}

fn orientation() -> Value {
    choice(&["landscape", "portrait"], "The sheet's orientation")
}

fn projection() -> Value {
    choice(
        &["third_angle", "first_angle"],
        "The projection method (ISO 5456-2)",
    )
}

/// A drawing's dimensioning standard (mitcad#2047).
fn standard(default: &str) -> Value {
    choice(
        &["iso", "asme"],
        &format!(
            "The dimensioning standard: iso (ISO 129-1, values along their dimension lines) or asme (ASME Y14.5, values horizontal in a break of the line; inch values without a leading zero or the unit){default}"
        ),
    )
}

fn title_fields() -> Value {
    json!({
        "type": "object",
        "description": "The title block's fields: left out, a field stays; \"\" clears it",
        "properties": {
            "title": {"type": "string"}, "number": {"type": "string"},
            "author": {"type": "string"}, "date": {"type": "string"},
            "properties": {"type": "object", "additionalProperties": {"type": "string"}, "description": "The sheet's values of its template's own properties (mitcad#4505), by name; \"\" clears one"}
        },
        "additionalProperties": false
    })
}

fn sheet_annotations() -> Value {
    json!({
        "type": "object",
        "description": "What the sheet works out by itself",
        "properties": {
            "dimensions": {"type": "boolean", "default": false, "description": "Overall sizes and hole diameters"},
            "hole_table": {"type": "boolean", "default": false},
            "sketch_dimensions": {"type": "boolean", "default": false, "description": "Sketch dimensions seen square on"}
        },
        "additionalProperties": false
    })
}

fn units() -> Value {
    text("The sheet's length unit by its symbol (mm, in); \"\" for the design's")
}

fn template() -> Value {
    json!({"type": ["string", "object", "null"], "description": "The sheet's template: a built-in one's id (iso, ansi, blank: no frame and no title block), a template's data as the drawing_templates query lists it, or \"\" or null for the simple title block"})
}

fn scale() -> Value {
    json!({"type": ["string", "number"], "description": "\"1:2\", \"2:1\", an architectural scale (\"3/4\\\" = 1'\", \"5/8\\\" = 1'\", \"1 1/2\\\" = 1'-0\\\"\"; its label and the title block then write it so) or a positive number; \"parent\" for its parent's; \"sheet\" for the sheet's, the first base view's, which it then follows (not for that view itself; a linked design's view takes neither it nor \"fit\"); \"fit\" for one that fits the sheet (a base view's)"})
}

fn sheet_scale() -> Value {
    json!({"type": ["string", "number"], "description": "The sheet's scale: \"1:2\", \"2:1\", an architectural scale (\"3/4\\\" = 1'\") or a positive number. An empty sheet keeps it and its first base view takes it; on a sheet with views the first base view gets it, with the views at the sheet's scale, while views at a scale of their own keep theirs. \"fit\" for none, on a sheet without views: its first base view then fits the sheet"})
}

fn style() -> Value {
    json!({
        "type": "object",
        "description": "How the view is drawn",
        "properties": {
            "hidden_lines": {"type": "boolean", "default": false},
            "tangent_edges": {"type": "boolean", "default": false},
            "shaded": {"type": "boolean", "default": false},
            "polygonal": {"type": "boolean", "default": false, "description": "Projected from a triangulation (quicker on large bodies)"}
        },
        "additionalProperties": false
    })
}

fn direction() -> Value {
    json!({
        "description": "A base view's direction: a standard view (front, back, top, bottom, left, right, iso, iso_top_left, iso_bottom_right, iso_bottom_left), {\"toward_eye\": [x, y, z], \"x_axis\": [x, y, z]} or {\"toward_eye\", \"up\"} (a camera's); the front when left out",
        "type": ["string", "object"]
    })
}

/// A base view's frame (mitcad#3661, `ViewFrame`).
fn frame() -> Value {
    choice(
        &["component", "assembly"],
        "What a base view is oriented in: component (the shown occurrence's own origin and axes, so it keeps its orientation when the occurrence moves or turns; only for an occurrence subject or a flat_pattern with its occurrence) or assembly (the drawing's component's); the default is component for those and assembly otherwise. Its direction's axes are this frame's",
    )
}

/// The 3D view's camera, for Current View (mitcad#3661).
fn camera() -> Value {
    json!({
        "type": "object",
        "description": "A base view seen as the 3D view's camera sees it: toward the eye and up in the design's coordinates, turned into the view's frame (instead of direction)",
        "properties": {
            "toward_eye": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}},
            "up": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}}
        },
        "required": ["toward_eye", "up"],
        "additionalProperties": false
    })
}

fn subject() -> Value {
    json!({
        "type": "object",
        "description": "What a base view shows: {\"type\": \"design\"} (the bodies shown now), {\"type\": \"occurrence\", \"occurrence\": \"O1/O4\"} or {\"type\": \"bodies\", \"bodies\": [{\"body\": \"F2.b0\", \"occurrence\": \"O1\"}]} or a sheet-metal body's Flat Pattern {\"type\": \"flat_pattern\", \"body\": \"F3.b0\", \"occurrence\": \"O1\", \"bend_notes\": false, \"flipped\": true} (its developed blank seen square on with its bend lines; occurrence, bend_notes and flipped optional; flipped shows the other side of the body's Seen From) or a model space viewport {\"type\": \"model_space\", \"window\": {\"min\": [0, 0], \"max\": [4000, 3000]}, \"scale\": 0.02, \"frozen_layers\": [\"1A\"]} (a window of the drawing's 2D model space, model mm, drawn at scale without the layers of those handles; give the view no scale of its own; \"hide_frame\": true hides its frame, Show Frame off) or the bodies a display state shows {\"type\": \"display_state\", \"name\": \"Review\"} (worked out each time the view is drawn, without applying the state; it follows the state's renames)",
        "properties": {"type": {"type": "string", "enum": ["design", "occurrence", "bodies", "flat_pattern", "model_space", "display_state"]}},
        "required": ["type"]
    })
}

fn picks() -> Value {
    json!({
        "type": "array",
        "description": "What it is attached to: picks of model topology seen in the view ({\"body\", \"occurrence\", \"edge\" or \"face\", \"point\": start|end|center, \"leg\": on an angled section the leg it is on, from 1 after the first bend, ...}, as the drawing_pick query answers), or sheet points [x, y] (mm) where the nearest pick of the view is found",
        "items": {"type": ["object", "array"]}
    })
}

fn along() -> Value {
    choice(
        &[
            "horizontal",
            "vertical",
            "aligned",
            "parallel_to_edge",
            "perpendicular_to_edge",
        ],
        "A linear dimension's direction; parallel_to_edge and perpendicular_to_edge measure the picks' distance projected along or square to the straight edge given as reference (an ordinate takes horizontal or vertical only)",
    )
}

/// A linear dimension's reference edge (mitcad#5429).
fn reference(change: bool) -> Value {
    json!({
        "type": ["object", "array"],
        "description": if change {
            "A new reference edge with along parallel_to_edge or perpendicular_to_edge: a straight edge of the same view, picked whole ({\"body\", \"edge\"}) or a sheet point [x, y] on it; along set to horizontal, vertical or aligned drops the one it has"
        } else {
            "With along parallel_to_edge or perpendicular_to_edge (and only then): the straight edge of the same view whose direction the dimension measures along or square to, picked whole ({\"body\", \"edge\"}) or a sheet point [x, y] on it; kept by its topological name, so the direction follows the model and the view"
        }
    })
}

/// An object whose fields a reference section gives.
fn described(description: &str, section: &str) -> Value {
    object(&format!(
        "{description} (model_reference {{\"section\": \"{section}\"}})"
    ))
}

fn nullable(description: &str, kind: &str) -> Value {
    json!({"type": [kind, "null"], "description": format!("{description}; null sets it back to its default")})
}

fn local_section_input() -> Value {
    json!({
        "type": "object",
        "description": "A local section of a base, projected or auxiliary view (an in-place cut): what lies inside the closed boundary and less than depth behind the front of what the view shows goes, the cut faces within the boundary hatched",
        "properties": {
            "boundary": {"type": "array", "minItems": 3, "items": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}}, "description": "The boundary's corners as sheet points (mm), the last not repeated, its sides not crossing; none with sketch_at"},
            "depth": {"type": "number", "exclusiveMinimum": 0, "description": "Model mm from the front of what the view shows"},
            "shape": {"type": "string", "enum": ["straight", "freehand", "spline", "sketched"], "description": "How the boundary runs between its corners: straight (the default), a thin freehand line in gentle waves, a smooth spline through them; sketched with sketch_at or sketch"},
            "sketch_at": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}, "description": "A sheet point on a line or arc drawn in the view: the boundary is the closed loop of the lines and arcs drawn there, linked to them (their later edits move it)"},
            "sketch": {"type": "array", "minItems": 1, "items": {"type": "integer", "minimum": 1}, "description": "The ids of the lines and arcs drawn in the view that the boundary runs along (a linked sketched boundary's sketch, as the drawing query lists it), in place of sketch_at: the closed loop of those"},
            "depth_from": local_depth_from()
        },
        "required": ["depth"],
        "additionalProperties": false
    })
}

/// A local section's depth picked on a view across it (mitcad#3854).
fn local_depth_from() -> Value {
    json!({
        "type": "object",
        "description": "The depth picked on another view of the sheet that comes from the same base view and looks square across this one: the cut goes through the picked edge across the view, edge point, hole center or axis, square to this view's direction, and follows model changes; depth is used when the pick is lost",
        "properties": {
            "view": {"type": "integer", "minimum": 1, "description": "The view the depth is picked on"},
            "pick": {"type": "object", "description": "A pick of model topology seen in that view ({\"body\", \"occurrence\", \"edge\" or \"face\", \"point\": start|end|center}, as the drawing_pick query answers)"},
            "at": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}, "description": "In place of pick: a sheet point on that view where the nearest pick is found"}
        },
        "required": ["view"],
        "additionalProperties": false
    })
}

/// A local section changed in place (mitcad#3854).
fn local_section_edit() -> Value {
    json!({
        "type": "object",
        "description": "A local section changed in place, by its index among the view's: its boundary drawn again (boundary with shape, sketch_at or sketch; its depth and pick kept), only its boundary's shape, its depth value, or its depth pick (null: back to the depth value)",
        "properties": {
            "index": {"type": "integer", "minimum": 0},
            "boundary": {"type": "array", "minItems": 3, "items": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}}, "description": "The new boundary's corners as sheet points (mm)"},
            "shape": {"type": "string", "enum": ["straight", "freehand", "spline", "sketched"], "description": "How the boundary runs between its corners; alone it changes only that (not to or from sketched)"},
            "sketch_at": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}, "description": "A sheet point on a line or arc drawn in the view: the new boundary the closed loop drawn there"},
            "sketch": {"type": "array", "minItems": 1, "items": {"type": "integer", "minimum": 1}, "description": "The ids of the drawn lines and arcs the new boundary runs along"},
            "depth": {"type": "number", "exclusiveMinimum": 0, "description": "The new depth value, model mm from the front"},
            "depth_from": {"oneOf": [local_depth_from(), {"type": "null"}], "description": "The depth picked on a view across it, or null to cut at the depth value again"}
        },
        "required": ["index"],
        "additionalProperties": false
    })
}

fn break_input() -> Value {
    json!({
        "type": "object",
        "description": "A break: two sheet points whose coordinates along direction bound the band taken out",
        "properties": {
            "direction": {"type": "string", "enum": ["horizontal", "vertical"]},
            "from": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}},
            "to": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}},
            "gap": {"type": "number", "description": "Paper left between the sides, mm (6)"}
        },
        "required": ["direction", "from", "to"],
        "additionalProperties": false
    })
}

/// A body a cut sheet's part is made of.
fn part_bodies(description: &str) -> Value {
    json!({
        "type": "array",
        "description": format!("{description}: each a body's uid or name, or {{\"body\", \"occurrence\", \"count\", \"grain\", \"coped\"}} with the occurrence path that places it, how many of it (the command's count when left out), its grain (length, width or free; a BUILD panel's own, else free, when left out) and, for the template of a coped tube end to wrap round the tube, the end (a or b)"),
        "items": {"type": ["string", "object"]}
    })
}

fn count() -> Value {
    json!({"type": "integer", "minimum": 1, "maximum": 1000, "description": "How many of each"})
}

/// A cut sheet's kerf (mitcad#7222).
fn kerf() -> Value {
    json!({"type": ["number", "string", "null"], "description": "The width the cut takes away, mm (0 to 10; 0: none) or an expression, for every part; null: From Rules, each part's own Sheet Rules' kerf. Outer outlines are cut half of it outside, holes half of it inside"})
}

/// The room about nested parts (mitcad#7222).
fn nest_room(name: &str) -> Value {
    match name {
        "gap" => super::length(
            "The room between two cuts and from the edges; as nested last when left out, else 5 mm",
        ),
        "edge" => super::length("The room from the sheet's edges when it is not gap"),
        _ => {
            json!({"type": "integer", "minimum": 1, "description": "The most sheets the parts may take (an offcut not counted); as many as needed when left out"})
        }
    }
}

/// Which way the material's grain runs.
fn sheet_grain() -> Value {
    choice(
        &["width", "height"],
        "Which way the material's grain runs; along the width by default",
    )
}

/// The offcut a cut sheet is cut from (mitcad#7222).
fn offcut(null: bool) -> Value {
    let kind = if null {
        json!(["object", "null"])
    } else {
        json!("object")
    };
    json!({
        "type": kind,
        "description": format!("The offcut the first sheet is cut from: a closed sketch profile without holes{}; further sheets are width by height", if null { "; null for a whole sheet" } else { "" }),
        "properties": {
            "sketch": id("The sketch (F7)"),
            "region": text("The profile's region key in the sketch")
        },
        "required": ["sketch", "region"],
        "additionalProperties": false
    })
}

/// A cut sheet's parts as their bodies' Flat Patterns (mitcad#1980).
fn flat() -> Value {
    json!({"type": "boolean", "default": false, "description": "Each body's Flat Pattern as its part (its developed blank, outline and bend lines) instead of a face's outline; a sheet-metal body only, and no face"})
}

/// A drawing command's schema (fields without `cmd`).
fn drawings(name: &str) -> Option<Value> {
    let spec = match name {
        "add_drawing" => json!({
            "description": "Adds a drawing to a component's Drawings folder with one sheet, or the sheets an export lays out (layout). Result: drawing, name, warnings.",
            "properties": {
                "component": id("The component (uid or name); the root's when left out"),
                "name": text("Its name; default the next Drawing<n>"),
                "size": size(),
                "orientation": orientation(),
                "projection": projection(),
                "title_block": title_fields(),
                "units": units(),
                "annotations": sheet_annotations(),
                "layout": described("export_drawing's options and bodies: its sheets laid out as File > Export Drawing does (the root's drawings only)", "Drawings in the design"),
                "template": template(),
                "decimals": {"type": "integer", "minimum": 0, "description": "The decimals of its dimensions and annotations without their own"},
                "text_height": number("The letters' height of its annotations without their own, mm"),
                "standard": standard("; the template's when left out (ANSI's asme), else iso"),
                "dimension_color": json!({"type": ["string", "null"], "enum": ["red", "yellow", "green", "cyan", "blue", "magenta", "gray", null], "description": "New Dimension Color: the color of dimensions added without their own; the template's when left out, null for none"})
            },
            "required": [],
            "examples": [
                {"cmd": "add_drawing", "name": "Bracket", "size": "A3", "projection": "first_angle"},
                {"cmd": "add_drawing", "size": {"width": 500, "height": 300}, "template": "iso", "title_block": {"title": "Bracket", "author": "MK"}}
            ]
        }),
        "edit_drawing" => json!({
            "description": "Renames a drawing and sets the defaults of its dimensions and annotations. Result: drawing.",
            "properties": {
                "drawing": drawing(),
                "name": text("Its new name"),
                "decimals": nullable("The decimals of its dimensions and annotations without their own", "integer"),
                "text_height": nullable("The letters' height of its annotations without their own, mm", "number"),
                "standard": standard("; every dimension of the drawing follows"),
                "center_pattern": json!({"type": ["string", "null"], "enum": ["continuous", "dashed", "chain", "phantom", null], "description": "The pattern of its center marks and centerlines added by hand without their own; null: long dash dotted (a small circle's cross continuous)"}),
                "center_reach": nullable("How much further every end of its center marks and centerlines added by hand reaches, paper mm, -100 to 100, added to each one's own; null: 0", "number"),
                "letter_gap": nullable("How far its sections' letters stand behind their arrows on the cutting line, paper mm, 0 to 100; null: 1.5", "number"),
                "sections_along_line": json!({"type": "boolean", "description": "New section views cut only along their line (bounded) unless the command says otherwise"}),
                "drag_box": json!({"type": "boolean", "description": "Show Dimension Drag Box: a dimension dragged in the app shows its whole box as well as itself"}),
                "decimal_separator": json!({"type": "string", "enum": ["point", "comma"], "description": "Decimal Separator: the numbers the drawing writes (dimensions, tolerances, computed table cells, filled values) with a point (12.5) or a comma (12,5)"}),
                "grid": nullable("Its grid's step, paper mm, 0.1 to 100; null: 5", "number"),
                "snap_grid": json!({"type": "boolean", "description": "Snap to Grid: views placed or dragged snap their place to the sheet's grid, annotations on a view to their view's grid (drawing_snap tells where)"}),
                "center_dimension_text": json!({"type": "boolean", "description": "Center Dimension Text: while Snap to Grid is on, a linear dimension placed, dragged or re-attached on the grid keeps its text in the middle between its extension lines, the middle of its line on the grid"}),
                "label_height": nullable("View Label Height: the letters' height of every view's label (SECTION A-A, DETAIL B) and of its section lines' and detail circles' letters, paper mm, 1.8 to 20; null: 5", "number"),
                "extension_gap": nullable("Extension Line Gap: how far every extension line of its dimensions, edge extensions and datum labels stands off what it starts from (past the tip of a center mark's arm it runs along), paper mm, 0 to 10; null: 1", "number"),
                "paper_units": nullable("Paper Units: the length unit (mm, cm, m, in, ft, um, mil) the application shows and takes its Drawing settings' paper lengths in on every sheet; they stay stored in paper mm and nothing drawn, printed or exported changes; null: the shown sheet's Units", "string"),
                "line_widths": json!({"type": "string", "enum": ["iso_128", "asme_y14_2", "custom"], "description": "Line Widths: the widths of every narrow, wide and extra wide line of the drawing (views, annotations, sheet, print and every export): iso_128 0.18/0.35/0.7 mm (the default), asme_y14_2 0.3/0.6/1.2 mm (ASME Y14.2 gives the thin 0.3 and thick 0.6 mm; it has no extra-thick width, so 1.2 mm is MitCad's own, twice the thick line), custom its thin_width, thick_width and extra_thick_width; hatching and the frame keep theirs; Standard does not change it"}),
                "thin_width": nullable("Custom Line Widths' Thin Line Width, paper mm, 0.05 to 2; null: 0.18", "number"),
                "thick_width": nullable("Custom Line Widths' Thick Line Width, paper mm, 0.05 to 2; null: 0.35", "number"),
                "extra_thick_width": nullable("Custom Line Widths' Extra Thick Line Width, paper mm, 0.05 to 2; null: 0.7", "number"),
                "length_display": json!({"type": "string", "enum": ["decimal", "fractional_inches", "feet_inches"], "description": "Length Display: the lengths its dimensions, hole callouts and tables write on its inch and foot sheets, as decimals (the default), fractional inches (122 1/2\") or feet and fractional inches (10' 2 1/2\"); metric sheets stay decimal"}),
                "fraction_precision": json!({"type": ["integer", "null"], "enum": [2, 4, 8, 16, 32, 64, null], "description": "Fraction Precision: the denominator its fractions are rounded to (1/2 to 1/64 inch); null: 64"}),
                "alternate_units": json!({"type": ["string", "null"], "enum": ["fractional_inches", "feet_inches", "mm", "cm", "m", "in", "ft", null], "description": "Alternate Units: the length every linear, aligned, ordinate, radius and diameter dimension of the drawing without its own format.alternate_units writes again after its own (25.4 mm / 1 in); null: off"}),
                "dimension_color": json!({"type": ["string", "null"], "enum": ["red", "yellow", "green", "cyan", "blue", "magenta", "gray", null], "description": "New Dimension Color: the color a dimension (linear, angle, radius, diameter, ordinate) added from now on without its own takes; dimensions there keep theirs, other annotations stay Auto; null: none, new dimensions are Auto"})
            },
            "required": ["drawing"],
            "examples": [{"cmd": "edit_drawing", "drawing": "D1", "name": "Bracket", "decimals": 1}, {"cmd": "edit_drawing", "drawing": "D1", "standard": "asme"}]
        }),
        "delete_drawing" => json!({
            "description": "Deletes a drawing (or a cut sheet). Result: drawing.",
            "properties": {"drawing": drawing()},
            "required": ["drawing"],
            "examples": [{"cmd": "delete_drawing", "drawing": "D1"}]
        }),
        "add_drawing_sheet" => json!({
            "description": "Adds a sheet with the last sheet's setup, without its views and notes. Result: drawing, sheet (its index).",
            "properties": {
                "drawing": drawing(),
                "sheet": sheet("Where it goes, from 0; the end when left out"),
                "name": text("Its name; default the next Sheet<n>"),
                "size": size(),
                "orientation": orientation(),
                "scale": sheet_scale(),
                "projection": projection(),
                "title_block": title_fields(),
                "units": units(),
                "annotations": sheet_annotations(),
                "template": template()
            },
            "required": ["drawing"],
            "examples": [{"cmd": "add_drawing_sheet", "drawing": "D1", "size": "A2", "scale": "1:2"}]
        }),
        "edit_drawing_sheet" => json!({
            "description": "Changes a sheet's setup; what is given changes. Result: drawing, sheet.",
            "properties": {
                "drawing": drawing(),
                "sheet": sheet("The sheet, from 0; the first when left out"),
                "name": text("Its new name"),
                "size": size(),
                "orientation": orientation(),
                "scale": sheet_scale(),
                "projection": projection(),
                "title_block": title_fields(),
                "units": units(),
                "annotations": sheet_annotations(),
                "template": template()
            },
            "required": ["drawing"],
            "examples": [{"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 0, "orientation": "portrait", "title_block": {"number": "100-01"}}]
        }),
        "delete_drawing_sheet" => json!({
            "description": "Deletes a sheet with its views; a drawing keeps one sheet at least. Result: drawing.",
            "properties": {
                "drawing": drawing(),
                "sheet": sheet("The sheet, from 0")
            },
            "required": ["drawing", "sheet"],
            "examples": [{"cmd": "delete_drawing_sheet", "drawing": "D1", "sheet": 1}]
        }),
        "add_drawing_view" => json!({
            "description": "Adds a view to a sheet: a base view of the model, or a projected, section, detail or auxiliary view of another view; points in sheet mm. Not on a cut sheet. Result: the view's id and place.",
            "properties": {
                "drawing": drawing(),
                "sheet": sheet("The sheet, from 0 (default 0)"),
                "type": choice(&["base", "projected", "section", "detail", "auxiliary"], "The view's type (auxiliary: looking along the parent's plane square to a straight edge picked on it, so that a face seen edge on along that edge shows its true shape)"),
                "direction": direction(),
                "subject": subject(),
                "parent": json!({"type": "integer", "description": "The view it comes from (projected, section, detail and auxiliary views)"}),
                "edge": json!({"description": "An auxiliary view's straight edge on its parent: a model edge as drawing_pick answers it ({\"body\", \"edge\", ...}), or a sheet point [x, y] where the parent's straight edge nearest it is found; an edge seen as a point or a curved one is refused"}),
                "side": choice(SIDES, "A projected view's side of its parent; from at when left out"),
                "at": p2("Where the view's middle goes (a detail's center); beside its parent or in the sheet's middle when left out"),
                "line": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}}, "description": "A section's line on its parent: two sheet points [[x, y], [x, y]]"},
                "path": section_path(),
                "cut": section_cut("What path makes (offset when left out)"),
                "flip": flag(false, "A section seen the other way; an auxiliary view looking from the other side of its edge than at says"),
                "bounded": json!({"type": "boolean", "description": "A section limited to its line: only that stretch is cut and hatched, and its mark runs along it (a half section: from an outside edge to the symmetry axis); the whole plane, marked across the whole parent, when false; the drawing's sections_along_line when left out"}),
                "depth": section_depth(),
                "section_type": json!({"type": "string", "enum": ["view", "cross_section"], "description": "A section view (what lies in the plane and behind it; when left out) or a cross-section (only what lies in the plane: the cut faces, hatched, and their outlines)"}),
                "placement": json!({"type": "string", "enum": ["removed", "revolved"], "description": "A cross-section drawn as a view of its own (removed; when left out) or turned a quarter onto its line on the parent and drawn there at the parent's scale, without label or section line (revolved; makes it a cross-section when section_type is left out)"}),
                "letter": text("A section's, a detail's or an auxiliary view's letter; the next free one when left out"),
                "hatch": json!({"type": "boolean", "description": "A section's cut faces hatched (on when left out)"}),
                "center": p2("A detail's circle on its parent: its center"),
                "radius": number("A detail's circle on its parent: its radius on the sheet, mm"),
                "scale": scale(),
                "style": style(),
                "label": text("Its label; when left out the default, with its scale where that is not the sheet's (SCALE 1:2, SECTION A-A (1:2))"),
                "center_marks": json!({"type": "boolean", "description": "Center marks and center lines worked out from the model (on when left out)"}),
                "retrieved_dimensions": json!({"type": "boolean", "description": "The sketch dimensions it sees square on (off when left out)"}),
                "model_annotations": json!({"type": "boolean", "description": "The model's annotations it sees square on (off when left out)"}),
                "explode": text("A base view's explode view by name: its subject at the explode's places with thin phantom trail lines; assembled when left out"),
                "explode_step": {"type": "integer", "minimum": 0, "description": "One step of it alone, by its number in assembly instructions (1 is the first thing put in place: the explode view's last step): what is in place before it light, what it adds in its color with trail lines ending in an arrowhead, what comes later left out; every step done when left out"},
                "frame": frame(),
                "camera": camera(),
                "on_grid": json!({"type": "boolean", "description": "Its place snapped to the drawing's grid while the drawing's Snap to Grid is on (an aligned view's along its parent only); as worked out when left out"}),
                "inherit_breaks": json!({"type": "boolean", "description": "Inherit Break: a projected view beside, above or below its parent takes the parent's breaks across the axis both share (on when left out for such a view; true for another view is refused)"}),
                "thread_symbols": json!({"type": "boolean", "description": "Thread Symbols: its threads drawn by the drawing convention, or as their edges show them; off for an isometric or shaded view, on for others when left out"})
            },
            "required": ["drawing", "type"],
            "examples": [
                {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front", "at": [120, 150], "scale": "1:2"},
                {"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1, "side": "right"},
                {"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1, "line": [[100, 150], [140, 150]]},
                {"cmd": "add_drawing_view", "drawing": "D1", "type": "auxiliary", "parent": 1, "edge": [112, 158], "at": [160, 200]},
                {"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1, "path": [[90, 140], [110, 140], [110, 155], [130, 155]], "cut": "offset"},
                {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "subject": {"type": "occurrence", "occurrence": "O2"}, "frame": "component", "direction": "right"}
            ]
        }),
        "edit_drawing_view" => with_section_line_edits(json!({
            "description": "Changes a view; what is given changes. On a cut sheet a part is moved and turned only (place, move, rotation); a view of a linked design's drawing is moved, scaled and hidden only (place, move, scale, hidden).",
            "properties": {
                "drawing": drawing(),
                "view": view(),
                "place": p2("Its anchor's new place"),
                "move": p2("Moved by this (a drag)"),
                "scale": scale(),
                "style": style(),
                "label": text("Its label; \"\" for the default"),
                "label_offset": p2("Where its label goes from under the middle of its box, sheet mm; [0, 0] puts it back"),
                "label_move": p2("Its label moved by this on the sheet (a drag)"),
                "letter_move": json!({"type": "object", "properties": {"end": {"type": "integer", "enum": [0, 1]}, "by": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}}}, "required": ["end", "by"], "description": "A section's letter on its parent's cutting line moved on the sheet by `by` (mm): end 0 the one at the line's start, 1 at its end; the other letter stays; a detail's one letter beside its circle and an auxiliary view's behind its viewing arrow are end 0"}),
                "letter_reset": json!({"type": "integer", "enum": [0, 1], "description": "A section's letter put back behind its arrow: 0 the one at the line's start, 1 at its end; a detail's letter 0, back beside its circle"}),
                "direction": direction(),
                "subject": subject(),
                "side": choice(SIDES, "A projected view's side of its parent"),
                "letter": text("A section's, a detail's or an auxiliary view's letter"),
                "hatch": json!({"type": "boolean", "description": "A section's cut faces hatched"}),
                "flip": flag(false, "A section seen the other way; an auxiliary view looking from the other side of its edge"),
                "bounded": json!({"type": "boolean", "description": "A section limited to its line, or of the whole plane (one with its line on a parent)"}),
                "section_type": json!({"type": "string", "enum": ["view", "cross_section"], "description": "A section view or a cross-section (only what lies in the plane); a section view is removed"}),
                "placement": json!({"type": "string", "enum": ["removed", "revolved"], "description": "A cross-section removed (a view of its own beside its parent) or revolved onto its line on the parent (one with its line on a parent; makes it a cross-section when section_type is left out)"}),
                "center": p2("A detail's circle: its center"),
                "radius": number("A detail's circle: its radius on the sheet, mm"),
                "breaks": {"type": "array", "items": break_input(), "description": "The breaks, all of them (an empty list removes them)"},
                "add_break": break_input(),
                "local_sections": {"type": "array", "items": local_section_input(), "description": "A base, projected or auxiliary view's local sections, all of them (an empty list removes them)"},
                "add_local_section": local_section_input(),
                "local_section_depth": json!({"type": "object", "properties": {"index": {"type": "integer", "minimum": 0}, "depth": {"type": "number", "exclusiveMinimum": 0}}, "required": ["index", "depth"], "additionalProperties": false, "description": "A local section's new depth (model mm), by its index among the view's; a depth pick it had is dropped"}),
                "remove_local_section": json!({"type": "integer", "minimum": 0, "description": "A local section taken out, by its index among the view's"}),
                "edit_local_section": local_section_edit(),
                "aligned": json!({"type": "boolean", "description": "Kept in line with its parent"}),
                "center_marks": json!({"type": "boolean", "description": "Center marks and center lines worked out from the model"}),
                "retrieved_dimensions": json!({"type": "boolean", "description": "The sketch dimensions it sees square on"}),
                "model_annotations": json!({"type": "boolean", "description": "The model's annotations it sees square on"}),
                "rotation": number("How far it is turned on the sheet, degrees counter-clockwise; a model space view by quarter turns only, its 2D drafting and frame with it"),
                "explode": text("A base view's explode view by name; \"\" shows the design assembled; another one shows every step done"),
                "explode_step": {"type": "integer", "minimum": 0, "description": "One step of its explode view alone, by its number in assembly instructions (1 is the first thing put in place: the explode view's last step); 0 shows every step done"},
                "bend_notes": json!({"type": "boolean", "description": "A Flat Pattern view's bend notes (direction, angle and inside radius beside each bend line) on or off"}),
                "flipped": json!({"type": "boolean", "description": "A Flat Pattern view's Flip: its blank seen from the other side of the body's Seen From (bend directions, notes and bend tables follow), or false to follow the body's Seen From again"}),
                "hidden": json!({"type": "boolean", "description": "Hidden on the sheet (kept with its annotations and links, not drawn, exported or printed), or shown again"}),
                "warn_out_of_date": json!({"type": "boolean", "description": "Warn When View Is Out of Date, of a base view placed with the whole component (others are refused): false keeps it off the sheet's marks and warnings; the drawing query still reports it"}),
                "frame": frame(),
                "camera": camera(),
                "inherit_breaks": json!({"type": "boolean", "description": "Inherit Break of a projected view in line with its parent: on, its own breaks across the shared axis give way to the parent's; off, the parent's bands it took stay as its own"}),
                "edit_break": json!({"type": "object", "properties": {"index": {"type": "integer", "minimum": 0}, "from": {"type": "number"}, "to": {"type": "number"}, "gap": {"type": "number", "minimum": 0}}, "required": ["index"], "additionalProperties": false, "description": "One of its own breaks (by its index in breaks) edited in place: from and to in view mm along its direction (model mm from the component's origin), gap in paper mm; what is left out stays; an overlapping band is refused"}),
                "thread_symbols": json!({"type": "boolean", "description": "Thread Symbols: its threads drawn by the drawing convention (on) or as their edges show them (off); the view's own, kept through style and orientation changes"}),
                "show_zone": json!({"type": "boolean", "description": "Show Zone in Label, of a section or a detail view (others are refused): its label also names the sheet and the zone of its line's middle or its circle's center on its parent view, DETAIL A (4:1) (SHEET 1 A2), while the frame of its parent's sheet has zones"}),
                "hidden_placements": hidden_placements("The bodies and components this view alone hides, all of them (an empty list shows them all again); each must be in the view"),
                "hide_placements": hidden_placements("Bodies and components hidden in the view, or in the views in_views says; they stay in its Bill of Materials"),
                "show_placements": hidden_placements("Hidden bodies and components shown again, a component with what is hidden within it"),
                "in_views": json!({"type": "string", "enum": ["this", "all", "others"], "default": "this", "description": "The views hide_placements and show_placements change: this view alone, every view of the drawing that draws what is named (on all its sheets), or all of them but this one; one undo step"})
            },
            "required": ["drawing", "view"],
            "examples": [
                {"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "hide_placements": [{"occurrence": "O2"}], "in_views": "others"},
                {"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "scale": "1:1", "style": {"hidden_lines": true}},
                {"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [10, 0]},
                {"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "frame": "assembly"}
            ]
        })),
        "delete_drawing_view" => json!({
            "description": "Deletes a view with the views that come from it (on a cut sheet: a part; a view of a linked design's drawing alone, its design untouched). Result: drawing, deleted (the views' ids).",
            "properties": {
                "drawing": drawing(),
                "view": view()
            },
            "required": ["drawing", "view"],
            "examples": [{"cmd": "delete_drawing_view", "drawing": "D1", "view": 3}]
        }),
        "add_drawing_annotation" => json!({
            "description": "Adds an annotation on a view (a dimension, center mark, datum, frame, finish, table, balloon, ...), a text note on a sheet (type text without view), a surface finish symbol of the sheet (type finish without view, with sheet and at), or a line, arc or text drawn on the sheet or in a view. Result: the annotation's id (ids for a series).",
            "properties": {
                "drawing": drawing(),
                "view": json!({"type": "integer", "description": "The view it is on (every type but a sheet's text note, line and arc)"}),
                "sheet": sheet("A text note's, a sheet finish symbol's, a line's or an arc's sheet, from 0 (default 0)"),
                "type": json!({"type": "string", "description": format!("Its type: {}, dimension (its picks choose the type), text, line, arc, hatch (a closed area of a view), custom_table (a table filled by hand on a sheet), parameter_table (a table of the design's parameters on a sheet) or notebook_page (a page of the Notebook on a sheet)", ANNOTATIONS.join(", "))}),
                "picks": picks(),
                "along": along(),
                "at": p2("Where its dimension line or text goes; a text note's place"),
                "format": described("Its value's format: prefix, decimals, own text, fit", "Annotations on drawing views"),
                "tolerance": described("Its tolerance", "Annotations on drawing views"),
                "text": text("A note's or a text's words"),
                "letter": text("A datum label's letter"),
                "frame": described("A feature control frame", "Annotations on drawing views"),
                "finish": described("A surface finish symbol", "Annotations on drawing views"),
                "weld": described("A weld symbol's welds, sizes and tail; a fillet on the arrow side when left out", "Weld symbols on drawing views"),
                "height": number("Its letters' height, mm"),
                "series": choice(&["baseline", "chain"], "Linear dimensions made at once: from the first pick to each other one (baseline) or from each to the next (chain)"),
                "table": described("A hole table's, a parts list's, a bend table's or a parameter table's settings (at: its place); split_rows, repeat_header, split_side and split_gap split a long table into blocks side by side", "Tables on drawing views"),
                "balloons": flag(false, "A parts list's balloons, one on each row's bodies the view shows"),
                "points": {"type": "array", "items": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}}, "description": "A line's two ends, an arc's center, start and end, sheet mm"},
                "pen": choice(PEN_NAMES, "A line's or an arc's pen by its older name"),
                "width": choice(PEN_WIDTHS, "A line's or an arc's width (over pen)"),
                "pattern": choice(PEN_PATTERNS, "A line's or an arc's pattern (over pen)"),
                "terminator": choice(&["triangle", "dot"], "A datum label's terminator; by its pick when left out"),
                "refs": {"type": "array", "items": {"type": ["object", "null"]}, "description": "A line's or an arc's points in a view: one per point, the pick its click snapped to (drawing_pick with want snap: an edge's end, a straight edge's middle, a circle's center) or null; the point follows it"},
                "angle": {"type": "integer", "enum": [45, 135], "description": "A hatch's angle, degrees (45 when left out)"},
                "spacing": number("A hatch's spacing, paper mm, 0.5 to 20 (2.5 when left out)"),
                "edge_break": described("An edge break symbol's type of edge (passing, undercut, either) and signed limits in the drawing's length unit (ISO 13715); an undercut's sign alone when left out", "Edge break symbols on drawing views"),
                "picked_at": p2("Where on the sheet the first pick was clicked, when picks are given as the model's picks: on a round face seen from the side, a leader's arrow goes to the outline clicked (else the first outline)"),
                "on_grid": json!({"type": "boolean", "description": "While the drawing's Snap to Grid is on, a linear dimension's line through its view's grid point nearest at and its text, left in the middle, on the grid's line across the dimension line nearest the middle between its extension lines; with Center Dimension Text on too, its text in the middle and the middle of its line on the grid; as placed when left out"}),
                "reverse_a": json!({"type": "boolean", "description": "An angle's sector: its first line's ray from the corner away from the pick's far end (along the line's extension). Left out with reverse_b too: the sector at is in (none: towards both far ends)"}),
                "reverse_b": json!({"type": "boolean", "description": "An angle's sector: its second line's ray from the corner away from the pick's far end"}),
                "style": described("A text's or a note's Bold, Italic and Underline (bold, italic, underline: true; Normal when left out)", "Text styles and custom tables on drawings"),
                "custom_table": described("With type custom_table (on a sheet, at its upper left corner): its columns (width mm, align), rows (height mm) and cells (text, align, style); 2 x 2 empty cells, 40 mm by 8 mm, when left out", "Text styles and custom tables on drawings"),
                "parameter_table": described("With type parameter_table (on a sheet, at its upper left corner): rows (user, the default; published; all: the model's too; chosen) and parameters (the chosen ones' names; given without rows they are the rows). The table follows the parameters", "Parameter tables on drawings"),
                "notebook_page": described("With type notebook_page (on a sheet, at its frame's upper left corner): page (N1), section (a heading; the whole page when left out) and size (the frame's [width, height], mm; 90 by 60 when left out). The sheet follows the page", "Pages of the Notebook on drawings"),
                "reference": reference(false),
                "hide_end": json!({"type": "string", "enum": ["first", "second"], "description": "One end hidden, its arrow and extension line: a linear's, a diameter's or a radius's seen from the side, by the picks' order (a radius: the center's end first; a diameter seen end on: the end away from its value first); the line runs from the other arrow to the value and 2 mm past it. Both shown when left out"}),
                "pitch_circle": flag(false, "A hole callout's extra line with the diameter of the circle its holes lie on (@ Ø190 PCD; Ø190 B.C. under ASME), worked out on every draw"),
                "angular_spacing": flag(false, "On that line, how the holes are spaced: EQSP all the way round, else the angle between neighbors"),
                "inspection_outline": flag(false, "A rounded outline around a dimension's value, its tolerance and its own texts, whatever the inspection balloons"),
                "color": json!({"type": ["string", "null"], "enum": ["red", "yellow", "green", "cyan", "blue", "magenta", "gray", null], "description": "Its own color; null: Auto, the sheet's ink. Left out: a dimension takes the drawing's dimension_color, anything else is Auto. A line, an arc, a hatch or a text drawn in a view takes none"})
            },
            "required": ["drawing", "type"],
            "examples": [
                {"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text", "text": "Break sharp edges", "at": [20, 30]},
                {"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text", "text": "NOTES", "at": [20, 60], "style": {"bold": true, "underline": true}},
                {"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "custom_table", "at": [30, 120]},
                {"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "parameter_table", "at": [30, 250], "parameter_table": {"parameters": ["Length", "Width"]}},
                {"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "notebook_page", "at": [20, 250], "notebook_page": {"page": "N1", "size": [120, 80]}},
                {"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear", "picks": [[100, 150], [140, 150]], "along": "horizontal", "at": [120, 170]},
                {"cmd": "add_drawing_annotation", "drawing": "D1", "type": "line", "points": [[10, 10], [60, 10]], "width": "thick"}
            ]
        }),
        "edit_drawing_annotation" => json!({
            "description": "Changes an annotation; what is given changes, null sets a field back to its default.",
            "properties": {
                "drawing": drawing(),
                "annotation": json!({"type": "integer", "description": "The annotation by its id"}),
                "move": p2("Its line or text moved by this (a drag)"),
                "slide": p2("A datum label's triangle, a frame's arrow, a finish symbol's tip, a weld symbol's arrow, or a note's or a balloon's arrowhead dragged by this: its tip slides along its pick (on a straight edge past its ends too, but a note's and a balloon's)"),
                "at": p2("Its dimension line or text through this point; a text note's new place"),
                "picks": picks(),
                "along": along(),
                "format": described("What of its value's format changes", "Annotations on drawing views"),
                "tolerance": json!({"type": ["object", "null"], "description": "Its tolerance; null removes it (model_reference {\"section\": \"Annotations on drawing views\"})"}),
                "text": text("Its words"),
                "letter": text("A datum label's letter"),
                "frame": described("A feature control frame", "Annotations on drawing views"),
                "finish": json!({"type": ["object", "null"], "description": "A surface finish symbol; null removes it"}),
                "weld": described("A weld symbol's welds, sizes and tail as a whole", "Weld symbols on drawing views"),
                "line_offset": nullable("Its dimension line's offset, mm", "number"),
                "text_offset": json!({"type": ["array", "null"], "items": {"type": "number"}, "description": "Its text's offset [x, y], mm; null sets it back"}),
                "height": nullable("Its letters' height, mm (null: the drawing's)", "number"),
                "table": described("A hole table's, a parts list's, a bend table's or a parameter table's settings; split_rows, repeat_header, split_side and split_gap split a long table into blocks side by side", "Tables on drawing views"),
                "points": {"type": "array", "items": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}}, "description": "A line's or an arc's points, as when it was added"},
                "pen": choice(PEN_NAMES, "A line's or an arc's pen by its older name"),
                "width": choice(PEN_WIDTHS, "A line's or an arc's width"),
                "pattern": json!({"type": ["string", "null"], "enum": ["continuous", "dashed", "chain", "phantom", null], "description": "A line's or an arc's pattern; a center mark's or a centerline's own (null: Auto, the drawing's)"}),
                "reach": json!({"type": ["object", "null"], "properties": {"start": {"type": "number"}, "end": {"type": "number"}, "left": {"type": "number"}, "right": {"type": "number"}, "top": {"type": "number"}, "bottom": {"type": "number"}, "linked": {"type": "boolean"}}, "description": "A center mark's or a centerline's ends, paper mm, signed (positive runs on, negative stops short, 0 where it always ended): a line's or an arc's start and end, a cross's left, right, top and bottom arms; each given changes; with linked (Link Ends) an end given moves its opposite by as much; null: all 0, not linked"}),
                "terminator": json!({"type": ["string", "null"], "enum": ["triangle", "dot", null], "description": "A datum label's terminator; null: by its pick"}),
                "hidden": json!({"type": "boolean", "description": "An annotation on a view hidden on the sheet (kept, not drawn, exported or printed), or shown again"}),
                "color": json!({"type": ["string", "null"], "enum": ["red", "yellow", "green", "cyan", "blue", "magenta", "gray", null], "description": "An annotation's, a text's, a surface finish symbol's or a table's own color on the sheet and in the exported files (its lines, arrows and grid; its texts too while text_color is left out); null: Auto, the sheet's ink. A line, an arc, a hatch or a text drawn in a view takes none"}),
                "text_color": json!({"type": ["string", "null"], "enum": ["auto", "red", "yellow", "green", "cyan", "blue", "magenta", "gray", null], "description": "Its texts' color apart from its lines (a table's cells' texts): auto for the sheet's ink or a color; null: Same as Color. Not on a center mark, a centerline or an edge extension, which write no text"}),
                "refs": {"type": "array", "items": {"type": ["object", "null"]}, "description": "With points: what a line's or an arc's points refer to, one per point (a pick or null); without it a point left where it was keeps its reference and one moved drops it"},
                "angle": {"type": "integer", "enum": [45, 135], "description": "A hatch's angle, degrees"},
                "spacing": number("A hatch's spacing, paper mm, 0.5 to 20"),
                "add_missing_balloons": flag(false, "Given alone on a parts list: a balloon on each of its rows that no balloon of its view shows (hidden ones count), placed as its balloons are and clear of every balloon's circle, in one undo step; the result lists their ids (balloons) and the rows left without one (unfilled: item and reason, no_edge, other_list or no_room)"),
                "edge_break": described("An edge break symbol's type of edge and signed limits as a whole", "Edge break symbols on drawing views"),
                "arrows": json!({"type": ["string", "null"], "enum": ["inside", "outside", null], "description": "A linear, a diameter's or an angle's arrows inside pointing out or outside pointing in; null: Auto, outside where the line or the circle is too small for two arrows"}),
                "reverse_a": json!({"type": "boolean", "description": "An angle's sector: its first line's ray from the corner away from the pick's far end (along the line's extension)"}),
                "reverse_b": json!({"type": "boolean", "description": "An angle's sector: its second line's ray from the corner away from the pick's far end"}),
                "supplementary": flag(false, "An angle measures its supplementary angle (Flip to Supplementary Angle): one of its rays reversed, the one whose sector lies nearer its value; not with reverse_a or reverse_b"),
                "type": choice(&["dimension", "linear", "angle", "radius", "diameter"], "With picks, re-attached: a linear, angle, radius or diameter dimension's new type; dimension lets its picks choose it as a new one's (one circle its diameter, one arc its radius, one straight edge its length, two edges not parallel an angle, any other two a linear one); the settings the new type has stay"),
                "view": json!({"type": "integer", "description": "With picks, re-attached: the view of its sheet the picks are on; another than its own moves the annotation to it in the same step (its id and settings kept)"}),
                "rectangle": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}}, "description": "Given on any side of a rectangle drawn with type rectangle: its first and third corner on the sheet, mm; all four sides drawn anew along the sheet's axes in one step, each keeping its id and pen; with refs alone (four, one per corner, in a view)"},
                "text_width": nullable("A note's Width, paper mm, 5 to 1500: its lines are broken between words to fit it; null: as wide as its text", "number"),
                "text_align": json!({"type": ["string", "null"], "enum": ["left", "center", "right", null], "description": "A note's Alignment: where its lines stand in its text's box; null: Auto, at its leader's end"}),
                "style": json!({"type": ["object", "null"], "description": "A text's or a note's Bold, Italic and Underline as a whole (bold, italic, underline: true); null: Normal (model_reference {\"section\": \"Text styles and custom tables on drawings\"})"}),
                "custom_table_edit": described("A custom table's change in one undo step: insert_row, insert_column, remove_row or remove_column (one, by index), then columns [{index, width, align}], rows [{index, height}] and cells [{row, column, text, align (null: the column's), style (null: Normal)}]", "Text styles and custom tables on drawings"),
                "parameter_table": described("Which parameters a parameter table lists: rows (user, published, all or chosen) and parameters (the chosen ones' names, all of them)", "Parameter tables on drawings"),
                "notebook_page": described("What changes of a page of the Notebook on a sheet: page, section (null: the whole page) and size (the frame's [width, height], mm); its words are changed with edit_page", "Pages of the Notebook on drawings"),
                "inspection": described("An inspection balloon's cells typed in the tables by the columns' keys ({name: Shaft bore}; null clears one: name, dimension and tolerance where the annotation writes none, own:<column>); or an inspection table's own_columns (all their names) and sign_off (the final sign-off row)", "Inspection balloons and tables"),
                "reference": reference(true),
                "hide_end": json!({"type": ["string", "null"], "enum": ["first", "second", null], "description": "One end hidden, its arrow and extension line: a linear's, a diameter's or a radius's seen from the side, by the picks' order (the drawing query's end_names names them as the sheet shows them); null: both shown again"}),
                "on_grid": flag(false, "With move, at or picks: while the drawing's Snap to Grid and Center Dimension Text are on, a linear dimension keeps its text in the middle between its extension lines, the middle of its line on its view's grid; a move clearly beyond an extension line keeps the text there"),
                "center_text": flag(false, "Center Text: a linear dimension's text back in the middle between its extension lines, and the middle of its line on the grid while Snap to Grid and Center Dimension Text are on"),
                "inspection_outline": json!({"type": "boolean", "description": "A rounded outline around a dimension's value, its tolerance and its own texts, whatever the inspection balloons"}),
                "pitch_circle": json!({"type": "boolean", "description": "A hole callout's extra line with the diameter of the circle its holes lie on (@ Ø190 PCD; Ø190 B.C. under ASME)"}),
                "angular_spacing": json!({"type": "boolean", "description": "On that line, how the holes are spaced: EQSP all the way round, else the angle between neighbors"})
            },
            "required": ["drawing", "annotation"],
            "examples": [
                {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 3, "move": [5, 0]},
                {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 4, "height": null, "text": "2x"},
                {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 6, "add_missing_balloons": true}
            ]
        }),
        "delete_drawing_annotation" => json!({
            "description": "Deletes annotations (one, or several at once).",
            "properties": {
                "drawing": drawing(),
                "annotation": json!({"type": "integer", "description": "One annotation by its id"}),
                "annotations": {"type": "array", "items": {"type": "integer"}, "description": "Instead of annotation: several by their ids"}
            },
            "required": ["drawing"],
            "examples": [{"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": 3}, {"cmd": "delete_drawing_annotation", "drawing": "D1", "annotations": [3, 4]}]
        }),
        "add_drawing_revision" => json!({
            "description": "Adds a revision to a drawing's revision table.",
            "properties": {
                "drawing": drawing(),
                "revision": text("Not given for a new revision (refused)"),
                "letter": text("Its letter; the next one when left out"),
                "description": text("What changed"),
                "date": text("YYYY-MM-DD; today when left out"),
                "author": text("Who made it")
            },
            "required": ["drawing"],
            "examples": [{"cmd": "add_drawing_revision", "drawing": "D1", "description": "Hole moved", "author": "MK"}]
        }),
        "edit_drawing_revision" => json!({
            "description": "Changes a revision; what is given changes.",
            "properties": {
                "drawing": drawing(),
                "revision": text("The revision edited, by its letter"),
                "letter": text("Its new letter"),
                "description": text("What changed"),
                "date": text("YYYY-MM-DD; today when cleared"),
                "author": text("Who made it")
            },
            "required": ["drawing"],
            "examples": [{"cmd": "edit_drawing_revision", "drawing": "D1", "revision": "A", "description": "Hole moved 5 mm"}]
        }),
        "delete_drawing_revision" => json!({
            "description": "Deletes a revision.",
            "properties": {
                "drawing": drawing(),
                "revision": text("The revision by its letter")
            },
            "required": ["drawing", "revision"],
            "examples": [{"cmd": "delete_drawing_revision", "drawing": "D1", "revision": "A"}]
        }),
        "drawing_model_items" => json!({
            "description": "The given views of a sheet (all its views when none are) retrieve the sketch dimensions and the model's annotations they see square on; true switches each on, false leaves it. One undo step.",
            "properties": {
                "drawing": drawing(),
                "sheet": sheet("The sheet, from 0 (default 0)"),
                "views": {"type": "array", "items": {"type": "integer"}, "description": "The views by their ids; all the sheet's when left out"},
                "sketch_dimensions": json!({"type": "boolean", "default": true, "description": "Sketch dimensions"}),
                "model_annotations": json!({"type": "boolean", "default": true, "description": "The model's annotations"})
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drawing_model_items", "drawing": "D1", "views": [1, 2], "model_annotations": false}]
        }),
        "keep_drawing_model_items" => json!({
            "description": "Keeps the model's annotations a view draws as the drawing's own annotations of that view, to be moved and edited without changing the model (the design's drawings only). One undo step.",
            "properties": {
                "drawing": drawing(),
                "view": view(),
                "names": ids("The model's annotations by the names the drawing query lists; all of the view's when left out")
            },
            "required": ["drawing", "view"],
            "examples": [{"cmd": "keep_drawing_model_items", "drawing": "D1", "view": 1}]
        }),
        "edit_drawing_line" => json!({
            "description": "A width, a pattern, a color and whether they are drawn for the lines of an edge, a body or an occurrence in one view, or (reset) the view's own lines again; several edges at once with edges, one undo step (mitcad#5933). A new choice starts as its lines are drawn. An edge given only shown is hidden or drawn again and nothing else (Hide Edge, Show Edge…); the drawing query's view lists such edges in hidden_edges. Not on a cut sheet.",
            "properties": {
                "drawing": drawing(),
                "view": view(),
                "at": p2("A point on the view: the edge a click there picks"),
                "of": choice(&["edge", "body", "component"], "What of the edge picked at at: its lines (the default), its body's or its occurrence's"),
                "body": id("Instead of at: the body (F2.b0)"),
                "occurrence": id("With body: the occurrence path that places it (O1/O4)"),
                "edge": id("With body: the edge's topological name"),
                "edges": json!({"type": "array", "items": {"type": "object", "properties": {"body": {"type": "string"}, "occurrence": {"type": "string"}, "edge": {"type": "string"}}, "required": ["body", "edge"]}, "description": "Instead of at, body, occurrence and edge: several edges of the view, each by its body, occurrence and topological name, given the same choice (result: lines)"}),
                "width": choice(PEN_WIDTHS, "The lines' width"),
                "pattern": choice(PEN_PATTERNS, "The lines' pattern"),
                "shown": flag(true, "Whether the lines are drawn: false leaves them out of the view (its hidden lines too), on the sheet, in print and in the exported files"),
                "color": choice(&["auto", "red", "yellow", "green", "cyan", "blue", "magenta", "gray"], "The visible lines' color; auto: the sheet's ink"),
                "reset": flag(false, "The view's own lines again: the choice removed (of a body or an occurrence: the lines of its edges left out drawn again too)")
            },
            "required": ["drawing", "view"],
            "examples": [{"cmd": "edit_drawing_line", "drawing": "D1", "view": 1, "at": [110, 140], "of": "body", "width": "thick"}]
        }),
        "edit_drawing_hatch" => json!({
            "description": "A section's hatching of a body or an occurrence on the sheet of a view (mitcad#3135): its angle, its spacing, or not sectioned (drawn whole, unhatched); the same in every view of the sheet. A field given as null goes back to the sheet's own; reset removes the choice. Not on a cut sheet.",
            "properties": {
                "drawing": drawing(),
                "view": view(),
                "at": p2("A point on the view: the body whose cut face (else edge) a click there picks"),
                "of": choice(&["body", "component"], "What of the body picked at at: the body (the default) or its occurrence"),
                "body": id("Instead of at: the body (F2.b0)"),
                "occurrence": id("The occurrence path that places the body (O1/O4); alone, every body it places"),
                "angle": {"type": ["integer", "null"], "enum": [45, 135, null], "description": "The hatch lines' direction, degrees; null: the sheet's own"},
                "spacing": nullable("Between the hatch lines, paper mm, 0.5 to 20", "number"),
                "sectioned": nullable("False: not sectioned, drawn whole; true: cut, also where its library says not", "boolean"),
                "reset": flag(false, "The sheet's own hatching again: the choice removed")
            },
            "required": ["drawing", "view"],
            "examples": [
                {"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "body": "F6.b0", "sectioned": false},
                {"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2, "at": [251.5, 118.0], "angle": 135, "spacing": 4}
            ]
        }),
        "move_drawing_sheet" => json!({
            "description": "Moves a sheet with its views and annotations to another place in its drawing (mitcad#3187); the other sheets keep their order around it. One undo step; the same place changes nothing. Result: drawing, sheet (its new place).",
            "properties": {
                "drawing": drawing(),
                "sheet": sheet("The sheet moved, from 0"),
                "to": sheet("Its new place, from 0: the place it has after the move")
            },
            "required": ["drawing", "sheet", "to"],
            "examples": [{"cmd": "move_drawing_sheet", "drawing": "D1", "sheet": 2, "to": 0}]
        }),
        "edit_drawing_title_block" => json!({
            "description": "Sets a sheet's title block as the title block editor leaves it: its size, lines, fields and images, kept in the sheet's copy of its template, whether the template draws its frame and its title block, and its revision table.",
            "properties": {
                "drawing": drawing(),
                "sheet": sheet("The sheet, from 0 (default 0)"),
                "title_block": {
                    "type": "object",
                    "description": "The title block in the frame's lower right corner, mm from its lower left corner (model_reference {\"section\": \"The title block edited on the sheet\"})",
                    "properties": {
                        "width": {"type": "number"},
                        "height": {"type": "number"},
                        "lines": {"type": "array", "items": {"type": "array", "minItems": 4, "maxItems": 4, "items": {"type": "number"}}, "description": "Thin lines [x0, y0, x1, y1]"},
                        "fields": {"type": "array", "items": {"type": "object"}, "description": "Its fields: a label and the value shown, each with its own style and label_style (bold, italic, underline; Normal when left out)"},
                        "projection_symbol": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}, "description": "Where the projection symbol starts"},
                        "images": {"type": "array", "items": {"type": "object"}, "description": "Images such as a logo"}
                    },
                    "required": ["width", "height"],
                    "additionalProperties": false
                },
                "show_frame": {"type": "boolean", "description": "Whether the sheet's template draws its frame (mitcad#2325); as it is when left out"},
                "show_title_block": {"type": "boolean", "description": "Whether the sheet's template draws its title block, its fields and the revision table (mitcad#2325); as it is when left out. A sheet without a title block is refused unless this is true"},
                "zones": {"type": "boolean", "description": "Whether the sheet's template marks its frame with zones, letters and numbers along the edges that name the fields of the sheet (ISO 5457 on A sizes and custom sizes, ASME Y14.1 on ANSI sizes); none without the frame; as it is when left out"},
                "revision_table": {
                    "type": ["object", "null"],
                    "description": "The template's revision table (mitcad#5159), drawn once the drawing has a revision; null removes it, as it is when left out. Its rows and its header (5 mm each) must fit in the frame above the block, or in the frame's upper right corner without overlapping what the block draws",
                    "properties": {
                        "place": {"type": "string", "enum": ["above_block", "frame_top_right"], "description": "Above the title block, the latest revision on top (default), or in the frame's upper right corner, its header on top and the latest revision at the bottom (mitcad#6259)"},
                        "rows": {"type": "integer", "minimum": 1, "maximum": 50, "description": "How many of the latest revisions it shows (default 4)"},
                        "columns": {
                            "type": "array",
                            "minItems": 4,
                            "maxItems": 4,
                            "description": "The columns of the revision's letter, description, date and author, in that order; left out: REV 12 mm, DESCRIPTION the rest, DATE 24 mm, BY 28 mm",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "heading": {"type": "string", "description": "Written in the header row"},
                                    "width": {"type": "number", "exclusiveMinimum": 0, "maximum": 2000, "description": "mm; left out, the default (the description's then takes the rest of the block's width; given, the table is as wide as its columns, its right edge on the block's)"}
                                },
                                "additionalProperties": false
                            }
                        }
                    },
                    "additionalProperties": false
                },
                "properties": {
                    "type": "array",
                    "description": "The template's own properties (mitcad#4505), replacing its list; as they are when left out. Each is filled in per sheet (title_block.properties of add_drawing_sheet and edit_drawing_sheet) and shown by a field's {Name}; a name is not one a field fills in by itself (title, author, …), has no brace and is not taken twice",
                    "items": {
                        "type": "object",
                        "properties": {
                            "name": {"type": "string"},
                            "default": {"type": "string", "description": "Shown while a sheet has no value of its own"}
                        },
                        "required": ["name"],
                        "additionalProperties": false
                    }
                },
                "table_formats": {
                    "type": "object",
                    "description": "The template's tables' formats by kind (mitcad#5676), replacing them ({} for none); as they are when left out. Each is a table's settings as the drawing query lists them, without place, with height (its letters', mm). A new table of that kind on the sheet starts with it",
                    "properties": {
                        "parts_list": {"type": "object"},
                        "hole_table": {"type": "object"},
                        "bend_table": {"type": "object"},
                        "inspection_table": {"type": "object"},
                        "parameter_table": {"type": "object"}
                    },
                    "additionalProperties": false
                }
            },
            "required": ["drawing", "title_block"],
            "examples": [{"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": {"width": 180, "height": 40, "lines": [[0, 20, 180, 20], [90, 0, 90, 20]]}}]
        }),
        "propose_drawing_welds" => json!({
            "description": "Proposes a weld symbol for each BUILD joint of the given members (all the view shows when left out) whose parts the view shows: a fillet round the meeting part's section, all around where the joint closes, on an edge of the joint. Proposing again keeps edited proposals, adds new joints' and removes those of joints no longer there. One undo step.",
            "properties": {
                "drawing": drawing(),
                "view": view(),
                "members": ids("The members (BUILD parts) by their components; every joint the view shows when left out"),
                "picks": {"type": "array", "items": {"type": "object"}, "description": "Instead of members or with them: picks on the view (as an annotation's), each the member its body is of"},
                "weld": described("The weld each new proposal gets (sizes, tail); a fillet on the arrow side when left out", "Weld symbols on drawing views"),
                "from_model": {"type": "boolean", "description": "The symbols of the model's Weld features instead of BUILD's joints (mitcad#2644): each built weld whose first part the view shows, as its definition gives it; picks limit them to the welds of the parts picked; members and weld are refused"}
            },
            "required": ["drawing", "view"],
            "examples": [{"cmd": "propose_drawing_welds", "drawing": "D1", "view": 1},
                         {"cmd": "propose_drawing_welds", "drawing": "D1", "view": 1, "members": ["C2", "C3"],
                          "weld": {"arrow_side": {"symbol": "fillet", "size": 4}, "tail": "135"}},
                         {"cmd": "propose_drawing_welds", "drawing": "D1", "view": 1, "from_model": true}]
        }),
        "renumber_drawing_sheets" => json!({
            "description": "Renames each sheet named Sheet and digits to Sheet and its place in the drawing, from 1; other names stay and their places count. One undo step; none when every default name already matches. Result: drawing, renamed (how many names changed).",
            "properties": {"drawing": drawing()},
            "required": ["drawing"],
            "examples": [{"cmd": "renumber_drawing_sheets", "drawing": "D1"}]
        }),
        "duplicate_drawing_sheet" => json!({
            "description": "Adds a copy of a sheet right after it: its setup and copies of its views, annotations, text notes and lines at the same places, each with a fresh id; a copied section's, detail's or datum label's letter is the next free one. Named the next free Sheet<n>, or <name> Copy for a sheet with a name of its own. Not on a cut sheet. One undo step. Result: drawing, sheet (the copy's place), name.",
            "properties": {
                "drawing": drawing(),
                "sheet": sheet("The sheet duplicated, from 0")
            },
            "required": ["drawing", "sheet"],
            "examples": [{"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 0}]
        }),
        "paste_drawing_items" => json!({
            "description": "Pastes the items a copy_drawing_items query gave onto a sheet of a drawing, each with a fresh id: moved by offset, or with their anchor at at; in place when neither is given. A view needs its parent view and an annotation its view, copied with it or (in the drawing copied from) on that sheet. From another design only text notes and lines not attached to the model. Not on a cut sheet. One undo step. Result: drawing, sheet, views and annotations (the new ids).",
            "properties": {
                "drawing": drawing(),
                "sheet": sheet("The sheet pasted onto, from 0"),
                "items": object("The items as copy_drawing_items gave them: views, linked, view_items, notes, sketch and anchor"),
                "at": p2("Where the group's anchor goes"),
                "offset": p2("Instead of at: how far the group moves from where it was"),
                "from": text("The drawing copied from, as the copy's drawing; default this drawing"),
                "other_design": flag(false, "The items were copied from another design")
            },
            "required": ["drawing", "sheet", "items"],
            "examples": [{"cmd": "paste_drawing_items", "drawing": "D1", "sheet": 1,
                          "items": {"notes": [{"id": 7, "text": "NOTE", "at": [60, 60]}], "anchor": [60, 60]},
                          "at": [200, 150]}]
        }),
        "edit_drawing_body_edges" => json!({
            "description": "Hidden and tangent edges per body in a view (mitcad#5158): whether the hidden lines and the tangent lines of a body, or of every body an occurrence places, are drawn, whatever the view's Hidden Edges and Tangent Edges say. A body's choice wins over its occurrence's; an occurrence's replaces the same choices within it. A field given as null follows the view again; reset removes the choice (an occurrence's with those within it). Every body the view shows still hides the others' lines. A base view, or a view with a style of its own; projected, section and detail views that take their parent's style take its choices. A section draws no hidden lines. One undo step. Result: drawing, view, body_edges (the view's choices).",
            "properties": {
                "drawing": drawing(),
                "view": view(),
                "body": id("The body (F2.b0)"),
                "occurrence": id("The occurrence path that places the body (O1/O4); alone, every body it places"),
                "hidden": nullable("True: its hidden lines drawn; false: not; null: as the view's Hidden Edges", "boolean"),
                "tangent": nullable("True: its tangent lines drawn; false: not; null: as the view's Tangent Edges", "boolean"),
                "reset": flag(false, "The view's own Hidden Edges and Tangent Edges again: the choice removed")
            },
            "required": ["drawing", "view"],
            "examples": [
                {"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1, "body": "F6.b0", "occurrence": "O2", "hidden": true},
                {"cmd": "edit_drawing_body_edges", "drawing": "D1", "view": 1, "occurrence": "O3", "tangent": false}
            ]
        }),
        "save_drawing_table_format" => json!({
            "description": "Save Format to Template (mitcad#5676): a Bill of Materials', a Hole Table's or a Bend Table's format (every setting but its place, its dock when docked, its letters' height) kept for its kind in its sheet's copy of its template (a sheet with the simple title block takes a copy of the ISO template first). A new table of that kind on the sheet then starts with it; save_drawing_template keeps it in the library. One undo step. Result: drawing, sheet, type, format.",
            "properties": {
                "drawing": drawing(),
                "annotation": {"type": "integer", "minimum": 1, "description": "The table, by its annotation id"}
            },
            "required": ["drawing", "annotation"],
            "examples": [{"cmd": "save_drawing_table_format", "drawing": "D1", "annotation": 3}]
        }),
        "apply_drawing_table_format" => json!({
            "description": "Apply Template Format (mitcad#5676): a table placed before takes its sheet template's format for its kind, every setting and its letters' height, its rows from its own view; it stays where it is unless the format is docked. Refused when the template keeps no format for its kind. One undo step. Result: drawing, annotation.",
            "properties": {
                "drawing": drawing(),
                "annotation": {"type": "integer", "minimum": 1, "description": "The table, by its annotation id"}
            },
            "required": ["drawing", "annotation"],
            "examples": [{"cmd": "apply_drawing_table_format", "drawing": "D1", "annotation": 3}]
        }),
        "show_drawing_lines" => json!({
            "description": "Show All Lines (mitcad#5933): every line a view's choices leave out (edit_drawing_line's shown false) drawn again, one undo step; nothing to show changes nothing. Result: drawing, view, shown (how many choices).",
            "properties": {
                "drawing": drawing(),
                "view": view()
            },
            "required": ["drawing", "view"],
            "examples": [{"cmd": "show_drawing_lines", "drawing": "D1", "view": 1}]
        }),
        "hide_drawing_center_mark" => json!({
            "description": "Hides one automatic center mark or centerline of a view (mitcad#5933), kept by the model's name of its circle's edge or its round face so it stays hidden when the model changes and while Center Marks is off. One undo step. Refused where the view's Center Marks is off or none lies at at. Result: drawing, view, mark.",
            "properties": {
                "drawing": drawing(),
                "view": view(),
                "at": p2("A point on the mark's or the centerline's line on the sheet"),
                "within": number("With at: how far from it the line may lie, sheet mm (default 1.5)"),
                "body": id("Instead of at: the body (F2.b0)"),
                "occurrence": id("With body: the occurrence path that places it (O1/O4)"),
                "edge": id("With body: an edge of the circle a center mark marks"),
                "face": id("With body: a round face a centerline runs along")
            },
            "required": ["drawing", "view"],
            "examples": [{"cmd": "hide_drawing_center_mark", "drawing": "D1", "view": 1, "at": [110, 140]}]
        }),
        "show_drawing_center_marks" => json!({
            "description": "Show All Center Marks (mitcad#5933): the automatic center marks and centerlines of a view hidden one by one drawn again, one undo step; none hidden changes nothing. Result: drawing, view, shown (how many).",
            "properties": {
                "drawing": drawing(),
                "view": view()
            },
            "required": ["drawing", "view"],
            "examples": [{"cmd": "show_drawing_center_marks", "drawing": "D1", "view": 1}]
        }),
        "add_inspection_balloons" => json!({
            "description": "Inspection Balloon (mitcad#6963): numbers dimensions and other annotations on any of the drawing's sheets for an inspection report, each with its item number in a hexagon on a short leader; the numbers run on over the whole drawing in the order given. An annotation that has one keeps it. One undo step. Result: drawing, balloons (annotation, item, of, sheet).",
            "properties": {
                "drawing": drawing(),
                "annotations": {"type": "array", "minItems": 1, "items": {"type": "integer", "minimum": 1}, "description": "The dimensions and annotations by their annotation ids, in the order to number them"}
            },
            "required": ["drawing", "annotations"],
            "examples": [{"cmd": "add_inspection_balloons", "drawing": "D1", "annotations": [3, 4, 7]}]
        }),
        "renumber_inspection_balloons" => json!({
            "description": "Renumber Inspection Balloons (mitcad#6963): the drawing's inspection items numbered from 1 without gaps in the order of their numbers; a balloon whose dimension or annotation was deleted is taken away first, with its row and its fiducials. One undo step, none when nothing changes. Result: drawing, renumbered (how many), removed (their ids).",
            "properties": {"drawing": drawing()},
            "required": ["drawing"],
            "examples": [{"cmd": "renumber_inspection_balloons", "drawing": "D1"}]
        }),
        "add_fiducial" => json!({
            "description": "Fiducial (mitcad#6963): an inspection item's number in a triangle, placed freely on a sheet or on a view it then moves with; the inspection table's Fiducial column gives its sheet and zone, the one the sheet's frame marks there (ISO 5457 on A sizes and custom sizes, ASME Y14.1 on ANSI sizes; without zones by the same rule). One undo step. Result: drawing, annotation.",
            "properties": {
                "drawing": drawing(),
                "sheet": json!({"type": "integer", "minimum": 0, "default": 0, "description": "The sheet by its index"}),
                "item": json!({"type": "integer", "minimum": 1, "description": "The inspection item by its number"}),
                "at": p2("Its middle"),
                "view": view()
            },
            "required": ["drawing", "item", "at"],
            "examples": [{"cmd": "add_fiducial", "drawing": "D1", "sheet": 1, "item": 2, "at": [120, 180]}]
        }),
        "add_inspection_table" => json!({
            "description": "Inspection Table (mitcad#6963): one row per inspection balloon of the drawing, on whatever sheet: its item, name, dimension, tolerance, fiducials, and blank cells to fill in by hand (fields of the exported PDF's form), with a final sign-off row. Starts with the format its sheet's template keeps. One undo step. Result: drawing, annotation.",
            "properties": {
                "drawing": drawing(),
                "sheet": json!({"type": "integer", "minimum": 0, "default": 0, "description": "The sheet by its index"}),
                "at": p2("Its upper left corner"),
                "table": described("Its settings: columns (item, name, dimension, tolerance, fiducial, inspected_value, inspection_date, inspector, own:<name>), sort, descending, title, column_formats, row_height, header_row, header_style, split_rows, dock", "Inspection balloons and tables"),
                "own_columns": {"type": "array", "items": {"type": "string"}, "description": "The names of its own columns"},
                "sign_off": flag(true, "The final sign-off row: Serial Number, Purchase Order, Company Name, Signatory, Date-Time, Signature")
            },
            "required": ["drawing", "at"],
            "examples": [{"cmd": "add_inspection_table", "drawing": "D1", "sheet": 1, "at": [20, 280], "own_columns": ["Gauge"]}]
        }),
        "convert_drawing_view" => json!({
            "description": "Converts a view with everything on it kept (dimensions, notes, breaks, the views from it), one undo step (mitcad#6966). to base: a projected view becomes a base view that looks, draws and stands as before, so that deleting its old parent leaves it. to projected: a base view becomes a projected view of parent and moves onto its line (drawn as before, its own breaks kept); refused unless a view projected from parent to one side would look the same way and show the same, and when parent comes from the view itself. Result: drawing, view, type; to projected also parent, side.",
            "properties": {
                "drawing": drawing(),
                "view": view(),
                "to": choice(&["base", "projected"], "What it becomes: base (of a projected view) or projected (of a base view)"),
                "parent": json!({"type": "integer", "minimum": 1, "description": "to projected: the view on the same sheet it is to come from"})
            },
            "required": ["drawing", "view", "to"],
            "examples": [
                {"cmd": "convert_drawing_view", "drawing": "D1", "view": 2, "to": "base"},
                {"cmd": "convert_drawing_view", "drawing": "D1", "view": 3, "to": "projected", "parent": 1}
            ]
        }),
        "move_drawing_views" => json!({
            "description": "Moves views to another sheet of their drawing (mitcad#6961): the same views (ids, letters) with their annotations, sketches, drawn lines, breaks, local sections, labels and choices. Each keeps its place where it fits the sheet, else they go together clear of the other views. The views made from one stay and keep it as their parent: its cutting line, circle and letters stay on the parent's sheet, naming the other sheet. Leaders and offsets to a view left behind are removed. A revolved cross-section goes with its parent only; not on a cut sheet. One undo step; views on the sheet already change nothing. Result: drawing, sheet, views (those moved), links_removed (how many leaders and offsets).",
            "properties": {
                "drawing": drawing(),
                "views": {
                    "type": "array",
                    "items": {"type": "integer", "minimum": 1},
                    "minItems": 1,
                    "description": "The views moved, by their ids in the drawing, on whichever sheets they are (the drawing query lists them)"
                },
                "sheet": sheet("The sheet they go on, from 0")
            },
            "required": ["drawing", "views", "sheet"],
            "examples": [{"cmd": "move_drawing_views", "drawing": "D1", "views": [3, 4], "sheet": 1}]
        }),
        _ => return None,
    };
    Some(spec)
}

/// A cut sheet command's schema (fields without `cmd`).
fn cut_sheets(name: &str) -> Option<Value> {
    let spec = match name {
        "add_cut_sheet" => json!({
            "description": "Adds a cut sheet to a component's Drawings folder (the root's when left out): its material's size and the parts it starts with, laid out. Result: drawing, name, component, parts (their ids), sheets (each cut sheet made with its drawing, name, how many parts it has and how much of it they cover), warnings.",
            "properties": {
                "component": id("The component (uid or name)"),
                "name": text("Its name; default the next free one"),
                "width": super::length("The material's width (default 600)"),
                "height": super::length("The material's height (default 300)"),
                "bodies": part_bodies("The bodies it starts with as parts"),
                "count": count(),
                "flat": flat(),
                "kerf": kerf(),
                "nest": flag(false, "The parts nested by their outlines; those that do not fit go on to further cut sheets of the same size"),
                "gap": nest_room("gap"),
                "edge": nest_room("edge"),
                "sheets": nest_room("sheets"),
                "grain": sheet_grain(),
                "offcut": offcut(false),
                "cutting": cutting()
            },
            "required": [],
            "examples": [
                {"cmd": "add_cut_sheet", "name": "Plywood 12", "width": 2440, "height": 1220},
                {"cmd": "add_cut_sheet", "bodies": ["Side", {"body": "Shelf", "occurrence": "O2"}], "count": 2}
            ]
        }),
        "edit_cut_sheet" => json!({
            "description": "Renames a cut sheet and changes its material, its kerf and its cutting settings. The parts stay where they are: a sheet nested before says that it is out of date until it is nested again.",
            "properties": {
                "drawing": cut_sheet(),
                "name": text("Its new name"),
                "width": super::length("The material's width"),
                "height": super::length("The material's height"),
                "kerf": kerf(),
                "grain": sheet_grain(),
                "offcut": offcut(true),
                "cutting": cutting()
            },
            "required": ["drawing"],
            "examples": [{"cmd": "edit_cut_sheet", "drawing": "D1", "width": 1220}]
        }),
        "add_cut_sheet_parts" => json!({
            "description": "Adds bodies as parts of a cut sheet, each count times. Result: parts (their ids), warnings.",
            "properties": {
                "drawing": cut_sheet(),
                "bodies": part_bodies("The bodies"),
                "face": id("The planar face they are seen along, by its topological name (one body only); the largest when left out"),
                "count": count(),
                "at": p2("Where the first one's middle goes; a free place when left out"),
                "flat": flat(),
                "marks": marks()
            },
            "required": ["drawing", "bodies"],
            "examples": [{"cmd": "add_cut_sheet_parts", "drawing": "D1", "bodies": ["Side"], "count": 2}]
        }),
        "edit_cut_sheet_part" => json!({
            "description": "Moves, turns or reorients a part; what is given changes.",
            "properties": {
                "drawing": cut_sheet(),
                "part": json!({"type": "integer", "description": "The part by its id"}),
                "place": p2("Its new place"),
                "move": p2("Moved by this"),
                "rotation": number("Its angle, degrees counter-clockwise"),
                "turn": number("Turned by this many degrees more (90: a quarter turn left)"),
                "face": json!({"type": ["string", "null"], "description": "A planar face of its body it is seen along, by its topological name; null for the largest"}),
                "grain": json!({"type": ["string", "null"], "enum": ["length", "width", "free", null], "description": "Its grain when nested: along its longer or its shorter side, or free to turn; null: a BUILD panel's own, else free"}),
                "marks": marks()
            },
            "required": ["drawing", "part"],
            "examples": [{"cmd": "edit_cut_sheet_part", "drawing": "D1", "part": 2, "turn": 90}]
        }),
        "delete_cut_sheet_parts" => json!({
            "description": "Deletes parts of a cut sheet.",
            "properties": {
                "drawing": cut_sheet(),
                "parts": {"type": "array", "minItems": 1, "items": {"type": "integer"}, "description": "The parts by their ids"}
            },
            "required": ["drawing", "parts"],
            "examples": [{"cmd": "delete_cut_sheet_parts", "drawing": "D1", "parts": [2, 3]}]
        }),
        "nest_cut_sheet" => json!({
            "description": "Nests the parts of a cut sheet by their outlines, the largest first: parts lie in the holes of others where they fit, one with a grain turns only along the sheet's, and the spacing is what is left between two cuts. Parts that do not fit go on to further cut sheets of the same size, one undo step; a part larger than the sheet refuses it (mitcad#7222). Result: drawing, sheets (each with its drawing, name, how many parts it has and how much of it they cover), warnings.",
            "properties": {
                "drawing": cut_sheet(),
                "gap": nest_room("gap"),
                "edge": nest_room("edge"),
                "sheets": nest_room("sheets")
            },
            "required": ["drawing"],
            "examples": [{"cmd": "nest_cut_sheet", "drawing": "D1", "gap": 5}]
        }),
        _ => return None,
    };
    Some(spec)
}

/// A part's marks (mitcad#1939): sketches engraved or scored on it.
fn marks() -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "sketch": {"type": "string", "description": "A sketch by its uid (F9)"},
                "kind": {"type": "string", "enum": ["engrave", "score"], "description": "Engraved or scored"}
            },
            "required": ["sketch", "kind"],
            "additionalProperties": false
        },
        "description": "Sketches whose curves and texts are engraved or scored on the part, laid along the face it is seen along"
    })
}

/// A cut sheet's plasma torch settings (mitcad#2553).
fn cutting() -> Value {
    json!({
        "type": "object",
        "properties": {
            "feed": number("The cut feed, mm/min (2000)"),
            "pierce_height": number("The torch's height while it pierces, mm (3.8)"),
            "pierce_delay": number("How long it waits after it fires, s (0.5)"),
            "cut_height": number("The torch's height while it cuts, mm (1.5)"),
            "travel_height": number("The height it moves across at, mm (10)"),
            "lead_in": number("The longest lead-in, mm (4)"),
            "units": choice(&["millimetres", "inches"], "The program's units"),
            "line_numbers": flag(false, "N words on every line")
        },
        "additionalProperties": false,
        "description": "The plasma torch's settings of the cut sheet's grbl program; add_cut_sheet: each left out takes its default, edit_cut_sheet: each left out stays as it is"
    })
}

/// A drawing or cut sheet command's schema as [`super`] writes its own.
pub(super) fn spec(name: &str) -> Option<Value> {
    drawings(name).or_else(|| cut_sheets(name))
}
