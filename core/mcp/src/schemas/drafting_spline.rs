// SPDX-License-Identifier: MIT
//! The JSON Schema of Edit Spline of 2D drafting (mitcad#5220): the
//! command of `core/model-api/src/drafting_spline.rs`, written from its
//! fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["drafting_edit_spline"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let point = |what: &str| json!({"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": what});
    let spec = match name {
        "drafting_edit_spline" => json!({
            "description": "Makes one change of a 2D drafting spline (Edit Spline, mitcad#5220), one undo step. A spline through fit points has its control points worked out again from its fit points, end tangents, fit tolerance and kinks after each fit data change; a control point change drops its fit data. edit: close, open, join (objects meeting its ends joined into it and erased), add_fit (at, after index or before it), delete_fit (index), kink (a corner at the spline's point nearest at), move_fit (index to at), purge_fit (fit data dropped, the shape kept), tangents (start_tangent, end_tangent; left out: free of bend), tolerance (value), to_fit (fit points at its knots, the shape kept), add_control (at the spline's point nearest at, the shape kept), delete_control (index), elevate_order (value: the new order, the shape kept), move_control (index to at), weight (index, value), reverse, to_polyline (value: segments per knot span, 0 to 99; the spline's handle becomes the polyline's). Read the spline back with drafting_properties or drafting_query (fit, control, knots, weights, start_tangent, end_tangent, fit_tolerance, kinks). Result: drawing, handle, type (SPLINE or LWPOLYLINE), joined, edit.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "spline": {"type": "string", "description": "The spline, by its handle"},
                "edit": {
                    "type": "string",
                    "enum": ["close", "open", "join", "add_fit", "delete_fit", "kink", "move_fit", "purge_fit", "tangents", "tolerance", "to_fit", "add_control", "delete_control", "elevate_order", "move_control", "weight", "reverse", "to_polyline"],
                    "description": "The change"
                },
                "index": {"type": "integer", "minimum": 0, "description": "A fit point (add_fit, delete_fit, move_fit) or control point (delete_control, move_control, weight), from 0"},
                "at": point("A point in the space's coordinates: the new fit point, a point near the spline (kink, add_control) or where the point moves to"),
                "before": {"type": "boolean", "description": "add_fit: before index (default: after it)"},
                "start_tangent": point("tangents: the direction at the start (left out: free of bend)"),
                "end_tangent": point("tangents: the direction at the end (left out: free of bend)"),
                "value": {"type": "number", "description": "tolerance: the fit tolerance (0: through the fit points); weight: above 0; elevate_order: the new order; to_polyline: the precision, 0 to 99"},
                "objects": {"type": "array", "items": {"type": "string"}, "description": "join: the lines, arcs, open polylines and open splines, by their handles"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): the spline is in its paper space; left out, in the model space"}
            },
            "required": ["drawing", "spline", "edit"],
            "examples": [
                {"cmd": "drafting_edit_spline", "drawing": "D1", "spline": "2A", "edit": "move_fit", "index": 1, "at": [10, 12]},
                {"cmd": "drafting_edit_spline", "drawing": "D1", "spline": "2A", "edit": "close"},
                {"cmd": "drafting_edit_spline", "drawing": "D1", "spline": "2A", "edit": "to_polyline", "value": 8}
            ]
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
