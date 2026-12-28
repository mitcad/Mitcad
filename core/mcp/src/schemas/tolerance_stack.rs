// SPDX-License-Identifier: MIT
//! The JSON Schema of a tolerance stack's definition (mitcad#7237), one of
//! the kinds `add_analysis` and `edit_analysis` take, written from the
//! fields in `core/model/src/document/tolerance_stack.rs`.

use serde_json::{Value, json};

use super::text;

/// A length as the stack reads it.
fn length(description: &str) -> Value {
    json!({"type": "string", "minLength": 1, "description": format!("{description}: an expression with the design's parameters (0.15, 0.15 mm, depth / 100); a bare number is in the design's length unit")})
}

/// A face, edge, vertex or datum, as `measure` takes a selection.
fn pick() -> Value {
    json!({
        "type": "object",
        "description": "A face, an edge or a vertex of a body, or a datum (an origin or construction plane, axis or point)",
        "properties": {
            "body": text("The body's uid (F2.b0)"),
            "face": text("A face of the body (F2:end)"),
            "edge": text("An edge of the body"),
            "vertex": text("A vertex of the body"),
            "datum": text("A datum instead of a body (xy, x, F5)"),
            "occurrence": text("The occurrence that places it, a path from the root (O1/O4)")
        },
        "additionalProperties": false
    })
}

fn kind(name: &str, required: &[&str], fields: Value, description: &str) -> Value {
    let mut properties = json!({"type": {"const": name}});
    if let (Some(all), Some(fields)) = (properties.as_object_mut(), fields.as_object()) {
        all.extend(fields.clone());
    }
    let required: Vec<&str> = std::iter::once("type")
        .chain(required.iter().copied())
        .collect();
    json!({
        "type": "object",
        "description": description,
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}

/// Where a row's nominal value is from.
fn source() -> Value {
    let gone = json!({"type": "boolean", "default": false, "description": "Set by MitCad when what it names was deleted: the row is broken until it is picked again"});
    json!({"description": "Where the row's nominal value is from", "oneOf": [
        kind("annotation", &["annotation"], json!({
            "annotation": text("The annotation's name (Distance1); a length"), "gone": gone
        }), "An annotation, with its tolerance unless the row has its own"),
        kind("dimension", &["parameter"], json!({
            "parameter": text("The parameter of a sketch's dimension or of a feature's value (d5, depth)"), "gone": gone
        }), "A sketch's dimension or a feature's value"),
        kind("measured", &["a", "b"], json!({"a": pick(), "b": pick()}),
            "The distance of two picks along the stack's direction"),
        kind("value", &["value"], json!({"value": length("The nominal value")}), "A typed length: a bought part"),
        kind("coating", &["thickness"], json!({
            "thickness": length("The coating's thickness"),
            "times": {"type": "integer", "minimum": 1, "maximum": 2, "default": 1, "description": "On one side, or on both: the same thickness counted twice"}
        }), "A coating by its thickness"),
    ]})
}

fn row() -> Value {
    let tolerance = json!({"description": "The row's own tolerance; left out: the annotation's, else the stack's general tolerance", "oneOf": [
        kind("symmetric", &["value"], json!({"value": length("Up and down")}), "± value"),
        kind("deviations", &["upper", "lower"], json!({
            "upper": length("The signed upper deviation"), "lower": length("The signed lower deviation")
        }), "Signed deviations from the nominal"),
        kind("fit", &["code"], json!({"code": text("H7, g6")}), "An ISO 286 code at the row's nominal value"),
    ]});
    json!({
        "type": "object",
        "properties": {
            "name": text("What the row is called; left out: what it is picked from"),
            "sign": {"enum": ["opens", "closes"], "description": "opens: the gap grows with it; closes: the gap shrinks with it"},
            "from": source(),
            "tolerance": tolerance,
            "distribution": {"enum": ["normal", "even"], "default": "normal", "description": "How the simulation spreads it over its tolerance"}
        },
        "required": ["sign", "from"],
        "additionalProperties": false
    })
}

/// A tolerance stack's definition.
pub(super) fn definition() -> Value {
    json!({
        "type": "object",
        "description": "A tolerance stack: a chain of dimensions in one direction that open or close a gap, each with its tolerance; the gap by the worst case, by statistics and by a simulation comes from the tolerance_stack query with its name. Never shown in the view",
        "properties": {
            "type": {"const": "tolerance_stack"},
            "direction": {"type": ["string", "object"], "description": "The stack's direction: a plane's or planar face's normal, or an axis', straight edge's or sketch line's direction (model_reference {\"section\": \"References to geometry\"}); left out: between the gap's picks, else between the rows' first and last pick"},
            "occurrence": text("The direction's occurrence, a path from the root (O1/O4)"),
            "gap": {"type": "object", "properties": {"a": pick(), "b": pick()}, "required": ["a", "b"], "additionalProperties": false, "description": "The gap's two sides in the model: the rows' nominal values must add up to their distance, or the stack passes by no method"},
            "rows": {"type": "array", "minItems": 1, "maxItems": 200, "items": row(), "description": "The chain"},
            "general": {"description": "The tolerance of the rows that have none; left out: such a row leaves the stack uncalculated", "oneOf": [
                kind("iso2768", &["class"], json!({"class": {"enum": ["f", "m", "c", "v"], "description": "Fine, medium, coarse or very coarse"}}), "ISO 2768-1 by the row's size"),
                kind("value", &["value"], json!({"value": length("Up and down")}), "± value for every such row"),
            ]},
            "least": length("The least gap allowed"),
            "largest": length("The largest gap allowed"),
            "cpk": {"type": "number", "exclusiveMinimum": 0, "maximum": 10, "default": 1, "description": "The process capability of the statistical and the simulated gap: at 1 a tolerance is three standard deviations either way"},
            "tries": {"type": "integer", "minimum": 1000, "maximum": 1_000_000, "default": 100_000, "description": "How many random assemblies the simulation makes"}
        },
        "required": ["type", "rows"],
        "additionalProperties": false
    })
}
