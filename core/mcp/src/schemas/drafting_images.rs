// SPDX-License-Identifier: MIT
//! The JSON Schemas of the raster images and PDF underlays of 2D drafting
//! (mitcad#5219): the commands of `core/model-api/src/drafting_images.rs`
//! an external client may run, written from their fields as [`super`]
//! writes the others. Attaching an image or a PDF page reads its file and
//! has none: MCP refuses it in words, as it refuses attaching an external
//! reference. The drift test `core/model-tests/api/src/mcp_schema_tests.rs`
//! checks them against the API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "drafting_clip_image",
    "drafting_adjust_image",
    "drafting_underlay_layer",
    "drafting_detach_image",
    "drafting_image_settings",
    "drafting_convert_pdf",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "drafting_clip_image" => json!({
            "description": "Clips an image or a PDF underlay of a drawing's 2D drafting (mitcad#5219), one undo step: op new gives a new boundary (points: two opposite corners of a rectangle, or a polygon of three points or more, in the space; inverted keeps what is outside it), on and off apply the boundary it has or not, delete takes the boundary away, invert switches what it keeps. Result: drawing, handle.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "handle": {"type": "string", "description": "The image or PDF underlay, by its handle"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): the entity is in its paper space; left out, in the model space"},
                "op": {"type": "string", "enum": ["new", "on", "off", "delete", "invert"], "description": "What is done to the clip"},
                "points": {"type": "array", "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}, "description": "The new boundary's points (op new)"},
                "inverted": {"type": "boolean", "description": "The new boundary keeps what is outside it"}
            },
            "required": ["drawing", "handle", "op"],
            "examples": [{"cmd": "drafting_clip_image", "drawing": "D1", "handle": "2A0", "op": "new", "points": [[10, 10], [60, 40]]}]
        }),
        "drafting_adjust_image" => json!({
            "description": "Adjusts images and PDF underlays of a drawing's 2D drafting (mitcad#5219), one undo step; what is left out is kept. An image's brightness, contrast and fade are 0 to 100 (50, 50 and 0 as attached) and transparent leaves its background pixels out; an underlay's contrast is 20 to 100, its fade 0 to 80, monochrome draws it in its pen's color. Other entities among the handles are left as they are. Result: drawing, adjusted (how many).",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "handles": {"type": "array", "items": {"type": "string"}, "description": "The images and PDF underlays, by their handles"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): the entities are in its paper space; left out, in the model space"},
                "brightness": {"type": "integer", "minimum": 0, "maximum": 100, "description": "An image's brightness"},
                "contrast": {"type": "integer", "minimum": 0, "maximum": 100, "description": "An image's contrast, 0 to 100; an underlay's, 20 to 100"},
                "fade": {"type": "integer", "minimum": 0, "maximum": 100, "description": "An image's fade, 0 to 100; an underlay's, 0 to 80"},
                "monochrome": {"type": "boolean", "description": "An underlay drawn in one color"},
                "transparent": {"type": "boolean", "description": "An image's background pixels left out"}
            },
            "required": ["drawing", "handles"],
            "examples": [{"cmd": "drafting_adjust_image", "drawing": "D1", "handles": ["2A0"], "fade": 40}]
        }),
        "drafting_underlay_layer" => json!({
            "description": "Turns a layer of a PDF underlay's page on or off (mitcad#5219), one undo step; the page's layers: drafting_images. Result: drawing, handle, layer, on.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "handle": {"type": "string", "description": "The PDF underlay, by its handle"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): the underlay is in its paper space; left out, in the model space"},
                "layer": {"type": "string", "description": "A layer of its page, by its name (any case)"},
                "on": {"type": "boolean", "description": "Shown or not"}
            },
            "required": ["drawing", "handle", "layer", "on"],
            "examples": [{"cmd": "drafting_underlay_layer", "drawing": "D1", "handle": "2A0", "layer": "Text", "on": false}]
        }),
        "drafting_detach_image" => json!({
            "description": "Detaches an image file or a PDF page from a drawing's 2D drafting (mitcad#5219), one undo step: its definition and every image or underlay of it in the spaces and blocks go. Result: drawing, definition, removed (how many images or underlays).",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "image": {"type": "string", "description": "The image file's or PDF page's name as drafting_images gives it, or its definition's handle"}
            },
            "required": ["drawing", "image"],
            "examples": [{"cmd": "drafting_detach_image", "drawing": "D1", "image": "site"}]
        }),
        "drafting_image_settings" => json!({
            "description": "Sets a drawing's image settings (mitcad#5219), one undo step: image_frame (IMAGEFRAME) 0 draws no frames, 1 frames shown and plotted, 2 shown and not plotted; underlay_snaps (PDFOSNAP) lets the object snaps find the PDF underlays' geometry. Result: drawing, image_frame, underlay_snaps.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "image_frame": {"type": "integer", "minimum": 0, "maximum": 2, "description": "The images' frames"},
                "underlay_snaps": {"type": "boolean", "description": "The object snaps find the PDF underlays' geometry"}
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_image_settings", "drawing": "D1", "image_frame": 2}]
        }),
        "drafting_convert_pdf" => json!({
            "description": "Converts a PDF underlay of a drawing's 2D drafting to entities in its place (mitcad#8119), one undo step: what it shows of its page as lines, polylines (closed ones stay closed), solid hatches and texts, at its scale and rotation. Other underlays of the page and the PDF file stay. Images are left out; a page with nothing to convert is refused and nothing changes. Result: drawing, handles, lines, polylines, closed, fills, texts, texts_as_outlines, left_out, truncated, notes (what is left out, in words); the query drafting_pdf_conversion gives the same beforehand, without handles.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "handle": {"type": "string", "description": "The PDF underlay, by its handle"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): the underlay is in its paper space; left out, in the model space"}
            },
            "required": ["drawing", "handle"],
            "examples": [{"cmd": "drafting_convert_pdf", "drawing": "D1", "handle": "2A0"}]
        }),
        _ => return None,
    };
    Some(spec)
}
