// SPDX-License-Identifier: MIT
//! The JSON Schema of Edit Polyline of 2D drafting (mitcad#5221): the
//! command of `core/model-api/src/drafting_pedit.rs`, written from its
//! fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["drafting_edit_polyline"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "drafting_edit_polyline" => json!({
            "description": "Edits 2D drafting polylines as the command line's Edit Polyline does (mitcad#5221), one undo step: close, open, join (objects joined end to end, gaps up to fuzz closed by join_type), width (every segment's), fit (two tangent arcs to each frame segment), spline (a quadratic or cubic B-spline of the frame, segments points to a frame segment; the drawing keeps both as $SPLINETYPE and $SPLINESEGS), decurve (the frame back), reverse, ltype_gen; and of one polyline its vertices (from 0; a fitted polyline's frame vertices): insert_vertex (after vertex), move_vertex, remove_vertex, straighten (vertex to to_vertex), break (the segments between vertex and to_vertex taken away), tangent (angle, radians), vertex_width (the segment after vertex), add_vertex (after vertex or in segment, at), convert_segment (an arc through at, a line without at). Lines and arcs given become polylines first unless convert is false. Refused in words, nothing changed. Result: drawing, polylines, converted, erased, added.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): the polylines are in its paper space; left out, in the model space"},
                "handles": {"type": "array", "items": {"type": "string"}, "minItems": 1, "description": "The polylines (lines and arcs become polylines), by handle"},
                "operation": {"type": "string", "enum": ["close", "open", "join", "width", "fit", "spline", "decurve", "reverse", "ltype_gen", "insert_vertex", "move_vertex", "remove_vertex", "straighten", "break", "tangent", "vertex_width", "add_vertex", "convert_segment"], "description": "What is done"},
                "convert": {"type": "boolean", "description": "Whether a line or an arc given becomes a polyline (default true)"},
                "vertex": {"type": "integer", "minimum": 0, "description": "A vertex, from 0 (a fitted polyline's frame vertex)"},
                "to_vertex": {"type": "integer", "minimum": 0, "description": "straighten's and break's other vertex (default vertex)"},
                "segment": {"type": "integer", "minimum": 0, "description": "A segment, from 0: the one after its vertex"},
                "at": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "A point: the new vertex's, the moved vertex's place, the point an arc runs through"},
                "width": {"type": "number", "minimum": 0, "description": "width: every segment's"},
                "start_width": {"type": "number", "minimum": 0, "description": "vertex_width: the segment's start width"},
                "end_width": {"type": "number", "minimum": 0, "description": "vertex_width: its end width (default start_width)"},
                "angle": {"type": "number", "description": "tangent: the direction, radians counter-clockwise"},
                "on": {"type": "boolean", "description": "ltype_gen: the line type's pattern over the vertices as one"},
                "spline_type": {"type": "string", "enum": ["quadratic", "cubic"], "description": "spline: the B-spline's degree; the drawing's when left out"},
                "segments": {"type": "integer", "minimum": 1, "description": "spline: points to a frame segment; the drawing's (8) when left out"},
                "objects": {"type": "array", "items": {"type": "string"}, "description": "join: lines, arcs and open polylines joined onto the polylines"},
                "fuzz": {"type": "number", "minimum": 0, "description": "join: the widest gap closed (default 0)"},
                "join_type": {"type": "string", "enum": ["extend", "add", "both"], "description": "join: a gap's end segments extended to meet, a segment added, or extended where they meet and added otherwise (default extend)"}
            },
            "required": ["drawing", "handles", "operation"],
            "examples": [
                {"cmd": "drafting_edit_polyline", "drawing": "D1", "handles": ["2A"], "operation": "close"},
                {"cmd": "drafting_edit_polyline", "drawing": "D1", "handles": ["2A"], "operation": "insert_vertex", "vertex": 1, "at": [50, 20]},
                {"cmd": "drafting_edit_polyline", "drawing": "D1", "handles": ["2A", "2B"], "operation": "join", "fuzz": 2, "join_type": "both"},
                {"cmd": "drafting_edit_polyline", "drawing": "D1", "handles": ["2A"], "operation": "spline", "spline_type": "quadratic"}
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
