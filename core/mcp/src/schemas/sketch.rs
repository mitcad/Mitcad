// SPDX-License-Identifier: MIT
//! The JSON Schemas of the sketch commands (mitcad#1912): every permitted
//! `sketch.*` command (planar sketches) and `sketch3d.*` command (3D
//! sketches), written from their fields in `core/model-api/src/sketch.rs`,
//! `sketch_plane.rs` and `sketch3d.rs` as [`super`] writes the others. The
//! drift test `core/model-tests/api/src/mcp_schema_tests.rs` checks them
//! against the API like the others.

use mitcad_model_api::DRAWING_SKETCH_COMMANDS;
use serde_json::{Value, json};

use super::{choice, feature_uid, flag, id, ids, number, object, text, value_input};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "sketch.create",
    "sketch.add_rectangle",
    "sketch.add_circle",
    "sketch.add_point",
    "sketch.add_line",
    "sketch.rectangle",
    "sketch.circle",
    "sketch.arc",
    "sketch.polygon",
    "sketch.slot",
    "sketch.ellipse",
    "sketch.spline",
    "sketch.add_text",
    "sketch.edit_text",
    "sketch.add_constraint",
    "sketch.add_dimension",
    "sketch.set_dimension",
    "sketch.set_driven",
    "sketch.set_signed",
    "sketch.set_diameter",
    "sketch.set_dimension_text",
    "sketch.set_active",
    "sketch.redefine_plane",
    "sketch.remove",
    "sketch.set_construction",
    "sketch.set_centerline",
    "sketch.set_fixed",
    "sketch.drag",
    "sketch.move",
    "sketch.trim",
    "sketch.extend",
    "sketch.insert_spline_point",
    "sketch.remove_spline_point",
    "sketch.fillet",
    "sketch.chamfer",
    "sketch.offset",
    "sketch.edit_offset",
    "sketch.mirror",
    "sketch.circular_pattern",
    "sketch.rectangular_pattern",
    "sketch.edit_pattern",
    "sketch.project",
    "sketch.add_code",
    "sketch.edit_code",
    "sketch.clean_up_projections",
    "sketch.clean_up_stale_projections",
    "sketch.project_again",
    "sketch.convert_projected",
    "sketch.add_equal_spacing",
    "sketch.edit_equal_spacing",
    "sketch.axis",
    "sketch.paste",
    "sketch.scale",
    "sketch.auto_constrain",
    "sketch.break",
    "sketch.blend_curve",
    "sketch.insert_block",
    "sketch.explode_block",
    "sketch.explode_text",
    "sketch.extend_to_meet",
    "sketch.import_points",
    "sketch.conic",
    "sketch.set_rho",
    "sketch.equation_curve",
    "sketch.edit_equation_curve",
    "sketch.set_profile_boundary",
    "sketch.set_spline_tangent",
    "sketch.freeze_projection",
    "sketch.convert_to_curve",
    "sketch.edit_convert_to_curve",
    "sketch.printable_circle",
    "sketch.set_projection_link",
    "sketch.project_sketch_again",
    "sketch.separate_point",
    "sketch.simplify_spline",
    "sketch.join_open_ends",
    "sketch.close_with_line",
    "sketch.remove_duplicates",
    "sketch.merge_regions",
    "sketch.fit_lines_and_arcs",
    "sketch.check",
    "sketch.clean_up",
    "sketch.airfoil",
    "sketch.edit_airfoil",
    "sketch3d.create",
    "sketch3d.add_point",
    "sketch3d.add_line",
    "sketch3d.add_arc",
    "sketch3d.add_circle",
    "sketch3d.add_spline",
    "sketch3d.add_constraint",
    "sketch3d.add_dimension",
    "sketch3d.set_dimension",
    "sketch3d.set_driven",
    "sketch3d.set_construction",
    "sketch3d.fix",
    "sketch3d.detach",
    "sketch3d.attach",
    "sketch3d.include",
    "sketch3d.replace_reference",
    "sketch3d.release_from_plane",
    "sketch3d.release_plane",
    "sketch3d.remove",
    "sketch3d.drag",
    "sketch3d.convert",
    "sketch3d.convert_to_2d",
    "sketch3d.fillet",
    "sketch3d.add_ellipse",
    "sketch3d.add_rectangle",
    "sketch3d.add_polygon",
    "sketch3d.add_text",
    "sketch3d.paste",
    // Mirror and patterns of a 3D sketch (mitcad#4707).
    "sketch3d.mirror",
    "sketch3d.rectangular_pattern",
    "sketch3d.circular_pattern",
    "sketch3d.edit_pattern",
    // Move/Copy in a 3D sketch (mitcad#6144).
    "sketch3d.move",
    // Trim, Extend, Break and Offset in a 3D sketch (mitcad#6979).
    "sketch3d.trim",
    "sketch3d.extend",
    "sketch3d.break",
    "sketch3d.offset",
];

/// A 3D sketch's Mirror plane, pattern direction or axis (mitcad#4707).
fn pattern_ref(description: &str) -> Value {
    json!({
        "type": "object",
        "description": format!("{description}: {{\"frame\": \"x\"|\"y\"|\"z\"}} (the sketch's own axis, or for a mirror the plane square to it) or {{\"reference\": …}} (a plane or axis of the component as features take it: \"yz\", \"z\", \"F5\", {{\"body\", \"edge\"}}, {{\"body\", \"face\"}}, another sketch's {{\"sketch\", \"curve\"}})")
    })
}

fn pattern_directions() -> Value {
    json!({
        "type": "array", "minItems": 1, "maxItems": 3,
        "description": "One to three directions",
        "items": {"type": "object", "properties": {
            "along": pattern_ref("The direction; the sketch's X, Y, Z axis for the first, second, third when left out"),
            "count": number("Instances along it, the originals' included"),
            "distance": value_input("The spacing, or with extent the first to last distance; negative against the direction (left out in an edit: kept)"),
            "extent": flag(false, "The distance is from the first instance to the last"),
            "symmetric": flag(false, "The originals in the middle of an odd count")
        }, "required": ["count"], "additionalProperties": false}
    })
}

fn pattern_axes() -> Value {
    json!({
        "type": "array", "minItems": 1, "maxItems": 2,
        "description": "One or two axes",
        "items": {"type": "object", "properties": {
            "axis": pattern_ref("The axis; the sketch's Z axis for the first when left out"),
            "count": number("Instances about it, the originals' included"),
            "angle": value_input("The total angle (\"360 deg\": a full turn when left out on a new axis; in an edit: kept)"),
            "symmetric": flag(false, "The originals in the middle of an odd count")
        }, "required": ["count"], "additionalProperties": false}
    })
}

/// What a coordinate of a drawing tool's new point may be (mitcad#1897,
/// mitcad#1912).
const EXPRESSIONS: &str = "a coordinate is a number (mm) or a text, an expression of parameters (\"w\", \"w/2\", \"h + 3\"), kept as a dimension from the sketch's origin so that the point follows the parameters (model_reference {\"section\": \"Point coordinates as expressions\"})";

/// The planar sketch's constraint types (`ConstraintKind`).
const CONSTRAINTS: &[&str] = &[
    "coincident",
    "horizontal",
    "vertical",
    "horizontal_points",
    "vertical_points",
    "parallel",
    "perpendicular",
    "collinear",
    "tangent",
    "smooth",
    "equal",
    "concentric",
    "midpoint",
    "symmetric",
    "equal_spacing",
    // On fit point spline handles (mitcad#3619).
    "handle_horizontal",
    "handle_vertical",
    "handle_parallel",
    "handle_perpendicular",
    "handle_equal",
    // On control polygon segments of control point splines (mitcad#4706).
    "segment_horizontal",
    "segment_vertical",
    "segment_parallel",
    "segment_perpendicular",
    "segment_equal",
    "segment_coincident",
    "segment_midpoint",
    "segment_collinear",
    // On fit point spline handles, with other geometry (mitcad#6707).
    "handle_collinear",
    "handle_tangent",
];

/// The planar sketch's dimension types (`DimensionKind`).
const DIMENSIONS: &[&str] = &[
    "distance",
    "horizontal_distance",
    "vertical_distance",
    "point_line_distance",
    "line_distance",
    "length",
    "tangent_distance",
    "concentric_distance",
    "angle",
    "radius",
    "diameter",
    "arc_length",
    "major_radius",
    "minor_radius",
    "linear_diameter",
    "spacing",
    "tangent_circle_distance",
    "tangent_point_distance",
    "arc_angle",
    // On fit point spline handles (mitcad#3619).
    "handle_length",
    "handle_angle",
    // On control polygon segments (mitcad#4706).
    "segment_length",
    "segment_angle",
];

/// The 3D sketch's dimension types (`SpatialDimensionKind`; `in_plane` is a
/// converted sketch's and refused here).
const SPATIAL_DIMENSIONS: &[&str] = &[
    "length",
    "offset",
    "radius",
    "diameter",
    "arc_length",
    "spline_length",
    "major_radius",
    "minor_radius",
    "angle",
    "tangent_magnitude",
    "offset_along",
    // On control polygon segments (mitcad#4706).
    "segment_length",
    "segment_angle",
    // How far a line runs on past a point on it (mitcad#8106).
    "extension",
];

fn sketch() -> Value {
    feature_uid("The sketch (a planar sketch's uid)")
}

fn sketch3d() -> Value {
    feature_uid("The 3D sketch (its uid)")
}

/// A planar point input whose new point's coordinates may be expressions.
fn point(description: &str) -> Value {
    json!({
        "description": format!("{description}: an existing point \"p<n>\", or [x, y] for a new point; {EXPRESSIONS}"),
        "oneOf": [
            {"type": "string", "pattern": "^p[0-9]+$"},
            {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": ["number", "string"]}}
        ]
    })
}

/// A planar point input read once: an existing point or numbers.
fn point_once(description: &str) -> Value {
    json!({
        "description": format!("{description}: an existing point \"p<n>\", or [x, y] in mm (numbers: it is read once and cannot follow parameters)"),
        "oneOf": [
            {"type": "string", "pattern": "^p[0-9]+$"},
            {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}}
        ]
    })
}

/// A planar position of numbers.
fn position(description: &str) -> Value {
    json!({"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"},
           "description": format!("{description}: [x, y] in mm, sketch coordinates (numbers only)")})
}

/// A sketch text's anchor (mitcad#4328): each coordinate a number or a
/// parameter or expression the text follows.
fn text_position(description: &str) -> Value {
    json!({"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": ["number", "string"]},
           "description": format!("{description}: [x, y], sketch coordinates; each a number in mm, or a parameter or expression (\"w / 2\") the text follows")})
}

/// A sketch text's path (mitcad#5231): the curve it runs along, which
/// height of the text is on the curve, and whether it fills the curve.
fn text_path() -> Value {
    json!({
        "type": "object",
        "properties": {
            "curve": {"type": "string", "description": "The curve the text runs along (c<n>)"},
            "valign": choice(&["baseline", "top", "middle", "bottom"],
                             "Which height of the text is on the curve: its baseline, its top, its middle (centered on the curve) or its bottom; left out, above decides"),
            "above": flag(true, "Without valign: the baseline on the curve (true) or hanging from the top (false)"),
            "fit": flag(false, "Spread over the whole length of the curve")
        },
        "required": ["curve"],
        "additionalProperties": false,
        "description": "Along a curve"
    })
}

/// A 3D sketch's point input whose new point's coordinates may be
/// expressions.
fn point3(description: &str) -> Value {
    json!({
        "description": format!("{description}: an existing point \"p<n>\", or [x, y, z] in the sketch's frame for a new point; {EXPRESSIONS}"),
        "oneOf": [
            {"type": "string", "pattern": "^p[0-9]+$"},
            {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": ["number", "string"]}}
        ]
    })
}

/// A 3D position or vector of numbers.
fn position3(description: &str) -> Value {
    json!({"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"},
           "description": format!("{description}: [x, y, z] in the sketch's frame (numbers only)")})
}

/// A point a 3D sketch's move reads once (mitcad#6144).
fn point_once3(description: &str) -> Value {
    json!({
        "description": format!("{description}: an existing point \"p<n>\", or [x, y, z] in the sketch's frame (numbers: it is read once and cannot follow parameters)"),
        "oneOf": [
            {"type": "string", "pattern": "^p[0-9]+$"},
            {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}}
        ]
    })
}

/// A definition's item by its `type`, its fields in the reference.
fn typed(types: &[&str], description: &str) -> Value {
    json!({
        "type": "object",
        "description": format!("{description}; model_reference {{\"feature\": \"sketch\"}} gives each type's fields"),
        "properties": {"type": {"type": "string", "enum": types}},
        "required": ["type"]
    })
}

fn constraint() -> Value {
    typed(
        CONSTRAINTS,
        "A constraint as in the sketch definition, without id",
    )
}

fn dimension() -> Value {
    typed(
        DIMENSIONS,
        "What the dimension measures, as in the sketch definition, without id, value and driven",
    )
}

/// A frame axis of a 3D sketch.
fn axis3(description: &str) -> Value {
    choice(&["x", "y", "z"], description)
}

fn sense(description: &str) -> Value {
    json!({"type": "string", "enum": ["positive", "negative"], "default": "positive", "description": description})
}

/// A plane-bound shape's plane in a 3D sketch.
fn plane3() -> Value {
    json!({
        "description": "The plane the shape lies on, through its first point given: a frame plane (xy, yz or zx), or a rotated plane {\"x\": [x, y, z], \"normal\": [x, y, z]}",
        "oneOf": [
            {"type": "string", "enum": ["xy", "yz", "zx"]},
            {"type": "object", "properties": {"x": {"type": "array"}, "normal": {"type": "array"}}, "required": ["x", "normal"]}
        ]
    })
}

/// A source of a 3D sketch's linked reference.
fn source(description: &str) -> Value {
    json!({
        "description": format!("{description}: \"origin\", or an object that names its kind by its keys ({{\"body\", \"vertex\"}}, {{\"body\", \"edge\", \"at\"}}, {{\"body\", \"face\"}}, {{\"sketch\", \"point\"}}, {{\"sketch\", \"curve\", \"at\"}}, {{\"feature\"}}), with \"occurrence\" (and \"context\") for another component's geometry"),
        "type": ["string", "object"]
    })
}

/// A planar sketch command's schema (fields without `cmd`).
fn planar(name: &str) -> Option<Value> {
    let spec = match name {
        "sketch.create" => json!({
            "description": "Adds a planar sketch at the timeline marker. Result: uid, name.",
            "properties": {
                "plane": {"description": "Its plane: xy (the default), xz, yz, a construction plane \"F5\", a planar face {\"face\", \"body\"}, or a curved face {\"face\", \"body\", \"developed\": {\"angle\"}}", "type": ["string", "object"]},
                "frame": object("Its own frame on the plane"),
                "name": text("Its name; default the next Sketch<n>"),
                "occurrence": text("Where the plane was picked: the occurrence path of another component's plane"),
                "context": text("Where the active component is seen (its first occurrence path when left out)"),
                "upright": flag(false, "Without frame: the frame that shows the design upright"),
                "project_face": flag(false, "On a planar face: its outline projected into the sketch, linked (result: projected)"),
                "project_face_construction": flag(false, "With project_face: the outline's curves are construction geometry, bounding no profile"),
                "origin": {"description": "Its origin on the plane (mitcad#3204): \"face_center\" of a planar face, {\"vertex\", \"body\"}, {\"edge\", \"body\"} (a circle's center, a line's middle) or {\"point\": \"F7\"}; default the plane's own", "type": ["string", "object"]}
            },
            "required": [],
            "examples": [{"cmd": "sketch.create"}, {"cmd": "sketch.create", "plane": "xz", "name": "Profile"}]
        }),
        "sketch.add_rectangle" => json!({
            "description": "A dimensioned rectangle: a fixed first corner, horizontal and vertical sides, width and height dimensions.",
            "properties": {
                "sketch": sketch(),
                "corner": position("The first corner, a new fixed point"),
                "width": value_input("The width"),
                "height": value_input("The height")
            },
            "required": ["sketch", "corner", "width", "height"],
            "examples": [{"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": "w", "height": 20}]
        }),
        "sketch.add_circle" => json!({
            "description": "A circle with a fixed center and a diameter dimension.",
            "properties": {
                "sketch": sketch(),
                "center": position("The center, a new fixed point"),
                "diameter": value_input("The diameter")
            },
            "required": ["sketch", "center", "diameter"],
            "examples": [{"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 10}]
        }),
        "sketch.add_point" => json!({
            "description": "A new point.",
            "properties": {
                "sketch": sketch(),
                "at": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": ["number", "string"]}, "description": format!("Where: [x, y]; {EXPRESSIONS}")},
                "fixed": flag(false, "Fixed where it is")
            },
            "required": ["sketch", "at"],
            "examples": [{"cmd": "sketch.add_point", "sketch": "F1", "at": ["w/2", 5]}]
        }),
        "sketch.add_line" => json!({
            "description": "A line. Result: made (the line), inputs (the point at each point input).",
            "properties": {
                "sketch": sketch(),
                "mode": choice(&["two_point", "midpoint"], "two_point (the default: start, end) or midpoint (center, end: through center to end and as far on the other side)"),
                "start": point("Its start (two_point)"),
                "center": point("Its middle (midpoint)"),
                "end": point("Its end"),
                "construction": flag(false, "A construction line"),
                "centerline": flag(false, "A center line")
            },
            "required": ["sketch", "end"],
            "examples": [{"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": ["w", 0]},
                         {"cmd": "sketch.add_line", "sketch": "F1", "start": "p3", "end": [10, 20], "construction": true},
                         {"cmd": "sketch.add_line", "drawing_sketch": {"drawing": "Drawing1", "view": 1, "sketch": 1}, "start": [5, 5], "end": [15, 6]}]
        }),
        "sketch.rectangle" => json!({
            "description": "Four joined lines, counter-clockwise; with radius four arcs too. Result: made (the lines, then the arcs).",
            "properties": {
                "sketch": sketch(),
                "mode": choice(&["two_point", "three_point", "center"], "two_point (a, b: opposite corners), three_point (side a-b, c on the opposite side) or center (center, corner)"),
                "a": point("A corner"),
                "b": point("A corner"),
                "c": position("three_point: a place on the opposite side"),
                "center": point("center: the center"),
                "corner": point("center: a corner"),
                "construction": flag(false, "Construction lines"),
                "radius": value_input("Rounded corners of this radius")
            },
            "required": ["sketch", "mode"],
            "examples": [{"cmd": "sketch.rectangle", "sketch": "F1", "mode": "two_point", "a": [0, 0], "b": ["w", "h"]},
                         {"cmd": "sketch.rectangle", "sketch": "F1", "mode": "center", "center": "p1", "corner": [20, 10], "radius": 2}]
        }),
        "sketch.circle" => json!({
            "description": "A circle.",
            "properties": {
                "sketch": sketch(),
                "mode": choice(&["center", "two_point", "three_point", "two_tangent", "three_tangent"], "center (center, radius), two_point (a, b: a diameter), three_point (a, b, c), two_tangent (lines [2], radius, near), three_tangent (lines [3])"),
                "center": point("center: the center"),
                "radius": number("The radius, mm (a number: dimension it afterwards)"),
                "a": point("A point it passes; an existing point is held on it"),
                "b": point("A point it passes"),
                "c": point("A point it passes"),
                "lines": ids("The lines it touches (c<n>)"),
                "near": position("two_tangent: which of the solutions"),
                "construction": flag(false, "A construction circle")
            },
            "required": ["sketch", "mode"],
            "examples": [{"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": ["w/2", 0], "radius": 5}]
        }),
        "sketch.arc" => json!({
            "description": "An arc, counter-clockwise unless clockwise. Result: made (the arc), inputs (the point at each point input as written; center mode: end is the arc's end point).",
            "properties": {
                "sketch": sketch(),
                "mode": choice(&["three_point", "center", "tangent", "normal"], "three_point (start, through, end), center (center, start, end, clockwise), tangent (from, end, curve) or normal (from, end, toward, curve)"),
                "start": point("Its start"),
                "through": point("three_point: a point it passes; a position makes no point (numbers only), an existing point is held on it"),
                "end": point("Its end; center mode: the direction of the end, a position [x, y] of numbers"),
                "center": point("center: its center"),
                "clockwise": flag(false, "center: clockwise"),
                "from": point_once("tangent, normal: the end point of a curve it continues; tangent with curve: also a point or a position partway along that line, arc, circle or ellipse, held on it (normal: a point id only)"),
                "toward": position("normal: the side the arc leaves to"),
                "construction": flag(false, "A construction arc"),
                "curve": id("tangent, normal: the curve it continues at from (c<n>); default: of the curves ending there, the one leaving nearest the way to end")
            },
            "required": ["sketch", "mode"],
            "examples": [{"cmd": "sketch.arc", "sketch": "F1", "mode": "three_point", "start": [0, 0], "through": [5, 5], "end": [10, 0]}]
        }),
        "sketch.polygon" => json!({
            "description": "A regular polygon of joined lines on a construction circle.",
            "properties": {
                "sketch": sketch(),
                "center": point("Its center"),
                "vertex": point("Its first corner (inscribed), or a side's middle (circumscribed: a position of numbers)"),
                "sides": {"type": "integer", "minimum": 3, "maximum": 256, "description": "Its number of sides"},
                "inscribed": flag(true, "Inscribed (vertex is a corner) or circumscribed"),
                "construction": flag(false, "Construction lines")
            },
            "required": ["sketch", "center", "vertex", "sides"],
            "examples": [{"cmd": "sketch.polygon", "sketch": "F1", "center": [0, 0], "vertex": [10, 0], "sides": 6}]
        }),
        "sketch.slot" => json!({
            "description": "A slot: two end arcs, two tangent sides and a construction center line or arc.",
            "properties": {
                "sketch": sketch(),
                "mode": choice(&["center_to_center", "center_point", "arc"], "center_to_center (a, b), center_point (center, end) or arc (center, start, end)"),
                "width": number("Its width, mm"),
                "a": point("An end's center"),
                "b": point("An end's center"),
                "center": point("The middle, or the arc slot's center"),
                "start": point("arc: the first end's center"),
                "end": point("center_point: an end's center; arc: the direction of the far end, a position of numbers"),
                "construction": flag(false, "The outline as construction geometry too")
            },
            "required": ["sketch", "mode", "width"],
            "examples": [{"cmd": "sketch.slot", "sketch": "F1", "mode": "center_to_center", "width": 6, "a": [0, 0], "b": [30, 0]}]
        }),
        "sketch.ellipse" => json!({
            "description": "An ellipse, or with start and end an elliptical arc.",
            "properties": {
                "sketch": sketch(),
                "center": point("Its center"),
                "major": point("The end of its major axis"),
                "minor_radius": number("Its minor radius, mm"),
                "start": point("An arc's start"),
                "end": point("An arc's end"),
                "construction": flag(false, "A construction ellipse")
            },
            "required": ["sketch", "center", "major", "minor_radius"],
            "examples": [{"cmd": "sketch.ellipse", "sketch": "F1", "center": [0, 0], "major": [20, 0], "minor_radius": 10}]
        }),
        "sketch.spline" => json!({
            "description": "A spline through its points, or with degree by its control points.",
            "properties": {
                "sketch": sketch(),
                "points": {"type": "array", "minItems": 2, "items": point("A point"), "description": "Its points in order"},
                "degree": {"type": "integer", "minimum": 1, "description": "A B-spline by these control points; left out: a cubic through them"},
                "closed": flag(false, "Fit points only: closed and smooth through the first point"),
                "construction": flag(false, "A construction spline"),
                "tangents": {"type": "array", "items": {"anyOf": [{"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}}, {"type": "null"}]}, "description": "Fit points only: each point's own tangent [dx, dy] (dC/ds in the chord length, 1 about the speed of an automatic one), or null for an automatic one"}
            },
            "required": ["sketch", "points"],
            "examples": [{"cmd": "sketch.spline", "sketch": "F1", "points": [[0, 0], [10, 5], ["w", 0]]}]
        }),
        "sketch.add_text" => json!({
            "description": "A text whose glyphs bound profiles.",
            "properties": {
                "sketch": sketch(),
                "text": text("The text; may be left out with value"),
                "at": text_position("Where it starts (a text has no point there)"),
                "height": value_input("Its height; a parameter or expression is followed"),
                "angle": value_input("Its angle; a parameter or expression is followed"),
                "font": text("An installed font's family"),
                "bold": flag(false, "Bold"),
                "italic": flag(false, "Italic"),
                "align": choice(&["left", "center", "right"], "Horizontal alignment"),
                "valign": choice(&["baseline", "bottom", "middle", "top"], "Vertical alignment"),
                "spacing": value_input("Extra letter spacing, percent (a plain number); a parameter or expression is followed"),
                "frame": {"type": ["array", "object"], "description": "Instead of at: three point ids, or {\"corner\": [x, y], \"diagonal\": [x, y]}"},
                "path": text_path(),
                "flip_x": flag(false, "Mirrored across"),
                "flip_y": flag(false, "Mirrored up and down"),
                "cap_height": flag(false, "height is the capitals' height"),
                "wrap": flag(false, "Wrapped in its frame"),
                "line_spacing": value_input("From one baseline to the next, mm; 0 for the font's; a parameter or expression is followed"),
                "pen_align": flag(false, "Aligned by the pen"),
                "ink_top": flag(false, "Top at the ink"),
                "no_kerning": flag(false, "Without kerning"),
                "glyphs": object("Stored outlines (as the sketch definition's texts)"),
                "font_file": text("A font file's path instead of font"),
                "value": value_input("A text parameter's name or a text expression the text follows"),
                "width_scale": value_input("The characters' width, percent of the font's (default 100); a parameter or expression is followed"),
                "frame_margin": value_input("A text in a frame: the space kept free inside each side of the frame, mm; a parameter or expression is followed"),
                "fit_frame": flag(false, "A text in a frame that would not fit it is laid out smaller until it does, never larger than its height")
            },
            "required": ["sketch", "height"],
            "examples": [{"cmd": "sketch.add_text", "sketch": "F1", "text": "MitCad", "at": [0, 0], "height": 5}]
        }),
        "sketch.edit_text" => json!({
            "description": "Changes a text; the fields left out stay.",
            "properties": {
                "sketch": sketch(),
                "id": id("The text (t<n>)"),
                "text": text("Its new text"),
                "at": text_position("Where it starts"),
                "height": value_input("Its height; a parameter or expression is followed, a number replaces one"),
                "angle": value_input("Its angle; a parameter or expression is followed, a number replaces one. A text in a frame: turns the frame about its corner (the value of a driving angle dimension on the frame's side changes)"),
                "font": text("An installed font's family"),
                "bold": {"type": "boolean"},
                "italic": {"type": "boolean"},
                "align": choice(&["left", "center", "right"], "Horizontal alignment"),
                "valign": choice(&["baseline", "bottom", "middle", "top"], "Vertical alignment"),
                "spacing": value_input("Extra letter spacing, percent (a plain number); a parameter or expression is followed, a number replaces one"),
                "path": text_path(),
                "flip_x": {"type": "boolean"},
                "flip_y": {"type": "boolean"},
                "cap_height": {"type": "boolean"},
                "wrap": {"type": "boolean"},
                "line_spacing": value_input("From one baseline to the next, mm; 0 for the font's; a parameter or expression is followed, a number replaces one"),
                "pen_align": {"type": "boolean"},
                "ink_top": {"type": "boolean"},
                "no_kerning": {"type": "boolean"},
                "font_file": text("A font file's path; \"\" leaves the file for font"),
                "value": value_input("A text parameter or expression to follow; \"\" stops it following one"),
                "width_scale": value_input("The characters' width, percent of the font's; a parameter or expression is followed, a number replaces one"),
                "frame_margin": value_input("A text in a frame: the space kept free inside each side of the frame, mm; a parameter or expression is followed, a number replaces one"),
                "fit_frame": {"type": "boolean", "description": "Laid out smaller where it would not fit its frame"}
            },
            "required": ["sketch", "id"],
            "examples": [{"cmd": "sketch.edit_text", "sketch": "F1", "id": "t5", "text": "v2", "bold": true}]
        }),
        "sketch.add_constraint" => json!({
            "description": "Adds a constraint; a coincident between two curves' end points merges them into one point. A point of coincident, horizontal_points, vertical_points and symmetric may be a line's or an arc's midpoint \"c<n>:mid\" (no point is made; it follows the curve), or the tip of a Fit Point Spline's tangent handle \"c<n>:p<m>:after\" or \"c<n>:p<m>:before\" (spline, fit point, side), as may a distance's.",
            "properties": {
                "sketch": sketch(),
                "constraint": constraint(),
                "auto": flag(false, "Only when safe: refused when the others imply it, it conflicts or the solve moves anything"),
                "check": flag(false, "Nothing changes: answers {\"check\": true} when the constraint would be added, else refused as it would be"),
                "near": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"},
                         "description": "Where the curves were picked, a sketch point (mm): a perpendicular of a line and a spline holds its right angle at the crossing nearest the spline's point there; other constraints ignore it"}
            },
            "required": ["sketch", "constraint"],
            "examples": [{"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": {"type": "horizontal", "line": "c3"}},
                         {"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": {"type": "coincident", "point": "p2", "entity": "p5"}},
                         {"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": {"type": "coincident", "point": "c3:mid", "entity": "c7"}}]
        }),
        "sketch.add_dimension" => json!({
            "description": "Adds a dimension, driving (with a parameter) or driven.",
            "properties": {
                "sketch": sketch(),
                "dimension": dimension(),
                "value": value_input("Its value; left out: what it measures now"),
                "driven": flag(false, "Only measures"),
                "text": position("Where its value is shown"),
                "scale_sketch": flag(false, "The first driving dimension scales the sketch to itself"),
                "tolerance": super::annotations::tolerance()
            },
            "required": ["sketch", "dimension"],
            "examples": [{"cmd": "sketch.add_dimension", "sketch": "F1", "dimension": {"type": "distance", "a": "p1", "b": "p2"}, "value": "w"}]
        }),
        "sketch.set_dimension" => json!({
            "description": "Changes a dimension's value (a driven one becomes driving), its tolerance, or both; give at least one.",
            "properties": {
                "sketch": sketch(),
                "dimension": id("The dimension (k<n>)"),
                "value": value_input("Its value: a number, a parameter's name, an expression, or name = expression"),
                "tolerance": {"description": "Its tolerance; null: none; left out: kept", "anyOf": [super::annotations::tolerance(), {"type": "null"}]}
            },
            "required": ["sketch", "dimension"],
            "examples": [{"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": "k3", "value": "w / 2"},
                         {"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": "k3", "tolerance": {"type": "fit", "code": "h6"}}]
        }),
        "sketch.set_driven" => json!({
            "description": "Makes a dimension driven or driving.",
            "properties": {"sketch": sketch(), "dimension": id("The dimension (k<n>)"), "driven": flag(true, "Driven (true) or driving")},
            "required": ["sketch", "dimension"],
            "examples": [{"cmd": "sketch.set_driven", "sketch": "F1", "dimension": "k3"}]
        }),
        "sketch.set_signed" => json!({
            "description": "Kept for older scripts: every horizontal and vertical distance keeps its direction, so this leaves the dimension and its point as they are; another dimension type is refused.",
            "properties": {"sketch": sketch(), "dimension": id("The dimension (k<n>)"), "signed": flag(true, "Signed")},
            "required": ["sketch", "dimension"],
            "examples": [{"cmd": "sketch.set_signed", "sketch": "F1", "dimension": "k3"}]
        }),
        "sketch.set_diameter" => json!({
            "description": "Makes a radius dimension a diameter or a diameter a radius, in place; what uses its parameter keeps its value.",
            "properties": {"sketch": sketch(), "dimension": id("The dimension (k<n>)"), "diameter": flag(true, "Diameter (true) or radius")},
            "required": ["sketch", "dimension"],
            "examples": [{"cmd": "sketch.set_diameter", "sketch": "F1", "dimension": "k3", "diameter": false}]
        }),
        "sketch.set_dimension_text" => json!({
            "description": "Where a dimension's value is shown.",
            "properties": {"sketch": sketch(), "dimension": id("The dimension (k<n>)"), "text": position("Where")},
            "required": ["sketch", "dimension", "text"],
            "examples": [{"cmd": "sketch.set_dimension_text", "sketch": "F1", "dimension": "k3", "text": [10, 12]}]
        }),
        "sketch.set_active" => json!({
            "description": "Makes constraints and dimensions inactive (kept, left out of the solve) or active again.",
            "properties": {
                "sketch": sketch(),
                "items": ids("The constraints and dimensions (k<n>)"),
                "active": flag(true, "Active"),
                "reason": text("Why inactive (with active false)")
            },
            "required": ["sketch", "items"],
            "examples": [{"cmd": "sketch.set_active", "sketch": "F1", "items": ["k4"], "active": false}]
        }),
        "sketch.redefine_plane" => json!({
            "description": "Moves the sketch to another plane or face and places it there.",
            "properties": {
                "sketch": sketch(),
                "plane": {"description": "The new plane, as sketch.create takes it; the sketch's own when left out", "type": ["string", "object"]},
                "occurrence": text("As in sketch.create"),
                "context": text("As in sketch.create"),
                "offset": value_input("The offset from the plane; left out: kept, a plain zero: none"),
                "x": value_input("The place along x; left out: kept"),
                "y": value_input("The place along y; left out: kept"),
                "angle": value_input("The turn on the plane; left out: kept"),
                "flip": {"type": "boolean", "description": "Flipped"},
                "upright": flag(false, "On a new plane: the frame that shows the design upright"),
                "origin": {"description": "Its origin on the plane, as sketch.create takes it, or \"plane\" for the plane's own; left out: kept on the same plane, dropped on another", "type": ["string", "object"]}
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.redefine_plane", "sketch": "F1", "plane": "xz", "offset": 5}]
        }),
        "sketch.remove" => json!({
            "description": "Removes points, curves, texts, constraints, dimensions, patterns and offsets, with what depends on them.",
            "properties": {"sketch": sketch(), "items": ids("p<n>, c<n>, t<n>, k<n>")},
            "required": ["sketch", "items"],
            "examples": [{"cmd": "sketch.remove", "sketch": "F1", "items": ["c4", "k6"]}]
        }),
        "sketch.set_construction" => json!({
            "description": "Makes curves construction curves or ordinary ones.",
            "properties": {"sketch": sketch(), "curves": ids("The curves (c<n>)"), "construction": flag(true, "Construction")},
            "required": ["sketch", "curves"],
            "examples": [{"cmd": "sketch.set_construction", "sketch": "F1", "curves": ["c3"]}]
        }),
        "sketch.set_centerline" => json!({
            "description": "Makes lines center lines or not.",
            "properties": {"sketch": sketch(), "lines": ids("The lines (c<n>)"), "centerline": flag(true, "Center lines")},
            "required": ["sketch", "lines"],
            "examples": [{"cmd": "sketch.set_centerline", "sketch": "F1", "lines": ["c3"]}]
        }),
        "sketch.set_fixed" => json!({
            "description": "Fixes points and curves where they are, or frees them.",
            "properties": {"sketch": sketch(), "entities": ids("The points and curves (p<n>, c<n>)"), "fixed": flag(true, "Fixed")},
            "required": ["sketch", "entities"],
            "examples": [{"cmd": "sketch.set_fixed", "sketch": "F1", "entities": ["p1"]}]
        }),
        "sketch.drag" => json!({
            "description": "Pulls geometry as far as the constraints allow.",
            "properties": {
                "sketch": sketch(),
                "entity": id("A point (with to) or a curve (with by, radius, or from and to)"),
                "entities": ids("Instead of entity: a selection dragged together by by"),
                "to": position("A point's target, or where a curve's grabbed point (from) goes"),
                "by": position("An offset [dx, dy]"),
                "radius": number("A circle's or arc's target radius, mm"),
                "from": position("The grabbed point of a curve, with to: an ellipse's rim changes the radii its held points leave free")
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.drag", "sketch": "F1", "entity": "p3", "to": [12, 4]}]
        }),
        "sketch.move" => json!({
            "description": "Moves, rotates or copies geometry once; the constraints are kept. Result: made (the copies).",
            "properties": {
                "sketch": sketch(),
                "entities": ids("The points and curves (p<n>, c<n>); entities, texts or both"),
                "texts": ids("The texts and QR codes (t<n>) moved or copied with them; one in a frame moves its frame, one on a path is refused"),
                "by": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}, "description": "An offset [dx, dy] in mm (numbers: a move is read once and cannot follow parameters)"},
                "from": point_once("Point to Point: from"),
                "to": point_once("Point to Point: to"),
                "rotate": {"type": "object", "description": "A rotation {\"center\": a point input of numbers or an existing point (left out: the entities' middle), \"angle\": radians}", "properties": {"center": point_once("The pivot"), "angle": number("Radians")}, "required": ["angle"]},
                "copy": flag(false, "Copies instead of moving"),
                "hold": {"type": "array", "items": constraint(), "description": "Constraints added after the move where it was dropped; a moved entity stands for its copy"}
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.move", "sketch": "F1", "entities": ["c3", "c4"], "by": [10, 0]},
                         {"cmd": "sketch.move", "sketch": "F1", "entities": ["c3"], "rotate": {"angle": 0.5}, "copy": true}]
        }),
        "sketch.trim" => json!({
            "description": "Removes the piece of a curve around a place between its cuts: the curves that cross it and the sketch points lying on it (not its own points).",
            "properties": {"sketch": sketch(), "curve": id("The curve (c<n>)"), "at": position("The piece's place")},
            "required": ["sketch", "curve", "at"],
            "examples": [{"cmd": "sketch.trim", "sketch": "F1", "curve": "c3", "at": [5, 0]}]
        }),
        "sketch.extend" => json!({
            "description": "Extends the end of a line or arc nearest a place to the next curve. Result: joined (the point reached).",
            "properties": {"sketch": sketch(), "curve": id("The curve (c<n>)"), "at": position("Near the end to extend")},
            "required": ["sketch", "curve", "at"],
            "examples": [{"cmd": "sketch.extend", "sketch": "F1", "curve": "c3", "at": [9, 0]}]
        }),
        "sketch.insert_spline_point" => json!({
            "description": "A point on a spline where it is nearest a place. Result: made (the point).",
            "properties": {"sketch": sketch(), "curve": id("The spline (c<n>)"), "at": position("Near where")},
            "required": ["sketch", "curve", "at"],
            "examples": [{"cmd": "sketch.insert_spline_point", "sketch": "F1", "curve": "c3", "at": [5, 2]}]
        }),
        "sketch.remove_spline_point" => json!({
            "description": "Removes a point of a spline; the spline stays, fitted again through the rest or with one control point and one knot fewer. Constraints and dimensions on the point, and on a tangent handle a new end loses, go too (removed). sketch.remove of the point deletes the spline instead.",
            "properties": {"sketch": sketch(), "curve": id("The spline (c<n>)"), "point": id("Its fit or control point (p<n>)")},
            "required": ["sketch", "curve", "point"],
            "examples": [{"cmd": "sketch.remove_spline_point", "sketch": "F1", "curve": "c3", "point": "p5"}]
        }),
        "sketch.fillet" => json!({
            "description": "A tangent arc with a radius dimension at a corner, or at several corners.",
            "properties": {
                "sketch": sketch(),
                "a": id("A curve of the corner (c<n>)"),
                "b": id("The other curve"),
                "curves": ids("Several corners: where two of these lines end together"),
                "points": ids("Several corners: these corner points (p<n>)"),
                "radius": value_input("The radius")
            },
            "required": ["sketch", "radius"],
            "examples": [{"cmd": "sketch.fillet", "sketch": "F1", "a": "c1", "b": "c2", "radius": 3}]
        }),
        "sketch.chamfer" => json!({
            "description": "A line across a corner with its distance (and distance or angle) dimensions, or across several corners: the first corner dimensioned, the others by expressions of its parameters. Give a and b, or curves and/or points.",
            "properties": {
                "sketch": sketch(),
                "a": id("A line of the corner (c<n>)"),
                "b": id("The other line"),
                "curves": ids("Several corners: where two of these lines end together (two lines alone: their corner, the first taking distance)"),
                "points": ids("Several corners: these corner points (p<n>)"),
                "flip": {
                    "type": "array",
                    "description": "With curves or points: corners, each by its two lines in either order, whose lines swap (which takes distance)",
                    "items": {"type": "array", "items": {"type": "string"}, "minItems": 2, "maxItems": 2}
                },
                "distance": value_input("The distance along a (at several corners: along the line from which a counter-clockwise turn of less than 180 degrees reaches the other)"),
                "distance2": value_input("The distance along b"),
                "angle": value_input("Instead of distance2: the angle")
            },
            "required": ["sketch", "distance"],
            "examples": [{"cmd": "sketch.chamfer", "sketch": "F1", "a": "c1", "b": "c2", "distance": 2},
                         {"cmd": "sketch.chamfer", "sketch": "F1", "curves": ["c1", "c2", "c3", "c4"], "distance": 2, "distance2": 5, "flip": [["c1", "c4"]]}]
        }),
        "sketch.offset" => json!({
            "description": "Offsets a chain of joined curves, or a closed curve, to its right (a closed curve: positive is out).",
            "properties": {
                "sketch": sketch(),
                "curves": ids("The chain (c<n>)"),
                "distance": value_input("The distance"),
                "corners": json!({"type": "string", "enum": ["sharp", "round"], "default": "sharp", "description": "The outer corners"}),
                "direction": json!({"type": "string", "enum": ["one_side", "two_sides", "symmetric"], "default": "one_side", "description": "two_sides: a second offset on the other side by distance2; symmetric: by the same distance (mitcad#3215)"}),
                "distance2": value_input("two_sides: the other side's distance, above zero"),
                "keep_construction": json!({"type": "boolean", "default": false, "description": "Maintain Source Construction Mode (mitcad#3835): each copy takes its source curve's construction flag; off: every copy is an ordinary curve"}),
                "constrained": flag(true, "Constrain to Source: the curves stay an offset of the source; false: the same curves as plain, freely editable sketch geometry, without the offset's record, dimensions, helpers or tangents (mitcad#3860); with drawing_sketch give false, the only value taken there"),
                "construction": flag(false, "Geometry Type: the curves made are construction geometry, which bounds no profile (mitcad#3860)")
            },
            "required": ["sketch", "curves", "distance"],
            "examples": [
                {"cmd": "sketch.offset", "sketch": "F1", "curves": ["c1", "c2", "c3", "c4"], "distance": 2},
                {"cmd": "sketch.offset", "sketch": "F1", "curves": ["c1"], "distance": 3, "direction": "two_sides", "distance2": 5},
                {"cmd": "sketch.offset", "sketch": "F1", "curves": ["c1", "c2"], "distance": 2, "constrained": false, "construction": true}
            ]
        }),
        "sketch.edit_offset" => json!({
            "description": "Changes an offset's distance, side or corners; of an offset to both sides, both sides; its direction turns an offset to one side into a pair and back.",
            "properties": {
                "sketch": sketch(),
                "offset": id("The offset (k<n>)"),
                "distance": value_input("Its distance"),
                "flip": flag(false, "To the other side"),
                "corners": choice(&["sharp", "round"], "Its corners; left out: as they are"),
                "distance2": value_input("The other side's distance (two_sides); required to make an offset to one side two_sides"),
                "direction": choice(&["one_side", "two_sides", "symmetric"], "one_side: keeps this side and removes the other; two_sides or symmetric: of an offset to one side, makes its other side (mitcad#3374); left out: as it is")
            },
            "required": ["sketch", "offset"],
            "examples": [
                {"cmd": "sketch.edit_offset", "sketch": "F1", "offset": "k8", "distance": 3},
                {"cmd": "sketch.edit_offset", "sketch": "F1", "offset": "k8", "direction": "two_sides", "distance2": 5}
            ]
        }),
        "sketch.mirror" => json!({
            "description": "Mirrored copies with symmetric constraints.",
            "properties": {
                "sketch": sketch(),
                "entities": ids("The points and curves (p<n>, c<n>)"),
                "axis": id("A line (c<n>), or the sketch's own axis \"x\" or \"y\"")
            },
            "required": ["sketch", "entities", "axis"],
            "examples": [{"cmd": "sketch.mirror", "sketch": "F1", "entities": ["c1", "c2"], "axis": "y"}]
        }),
        "sketch.circular_pattern" => json!({
            "description": "Copies turned about a center. Result: constraints (the pattern's id).",
            "properties": {
                "sketch": sketch(),
                "entities": ids("The originals (p<n>, c<n>)"),
                "center": point("The center: an existing point, or a new point (fixed when its coordinates are numbers, held by dimensions when one is an expression)"),
                "count": {"type": "integer", "minimum": 1, "maximum": 1000, "description": "Instances turned about the center, the originals included; at least 2 without radial rows"},
                "angle": value_input("The angle; default a full turn; negative: clockwise"),
                "symmetric": {"type": "boolean", "default": false, "description": "The originals in the middle of an odd count, the others turned to both sides over the angle in all"},
                "radial_count": {"type": "integer", "minimum": 1, "default": 1, "description": "Rows outward along each turned direction, the first row included"},
                "radial_spacing": value_input("The distance between radial rows (positive), along the line from the center through the middle of the originals; needed for more than one row")
            },
            "required": ["sketch", "entities", "center", "count"],
            "examples": [{"cmd": "sketch.circular_pattern", "sketch": "F1", "entities": ["c5"], "center": ["w/2", 0], "count": 6}]
        }),
        "sketch.rectangular_pattern" => json!({
            "description": "Copies in rows and columns. Result: constraints (the pattern's id).",
            "properties": {
                "sketch": sketch(),
                "entities": ids("The originals (p<n>, c<n>)"),
                "direction": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}, "default": [1, 0], "description": "The first direction"},
                "direction2": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}, "description": "The second direction, not parallel to the first; default a quarter turn from the first"},
                "count": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "integer", "minimum": 1}, "description": "[n1, n2]"},
                "spacing": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": ["number", "string"]}, "description": "[s1, s2]: values, signed, not zero"},
                "symmetric": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "boolean"}, "description": "Per direction: the originals in the middle (an odd count)"},
                "guide": {"type": "object", "properties": {"curve": id("The guide: a line, circle or arc not patterned (c<n>)"), "point": id("The guided point, a point of the originals (p<n>)")}, "required": ["curve", "point"], "description": "One row only: each copy's guided point slides along the second direction onto the guide, with the points of the curves centered on it"},
                "size_increment": {"type": "object", "properties": {"dimension": id("A driving diameter or radius dimension of a patterned circle (k<n>)"), "step": value_input("The change per copy, signed, in the dimension's measure")}, "required": ["dimension", "step"], "description": "The copies of the circle measure the dimension plus the step times their place in the copy order"},
                "distance_type": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"enum": ["spacing", "extent", "fit"]}, "default": ["spacing", "spacing"], "description": "Per direction, what its spacing value is: spacing (instance to instance), extent (first to last instance position), or fit (Fit to Extent: the count is as many complete sets of the originals as the extent holds, each the originals' width plus the gap apart; the given count is not read). Not with guide or size_increment when fit"},
                "gap": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": ["number", "string"]}, "description": "Per direction, Fit to Extent's Minimum Gap between the sets, zero or more; default 0"}
            },
            "required": ["sketch", "entities", "count", "spacing"],
            "examples": [{"cmd": "sketch.rectangular_pattern", "sketch": "F1", "entities": ["c5"], "count": [3, 2], "spacing": [10, "pitch"]}]
        }),
        "sketch.edit_pattern" => json!({
            "description": "Changes a pattern; the copies follow.",
            "properties": {
                "sketch": sketch(),
                "pattern": id("The pattern (k<n>)"),
                "count": {"type": ["integer", "array"], "description": "n, or [n1, n2]"},
                "angle": value_input("A circular pattern's angle"),
                "spacing": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": ["number", "string"]}, "description": "A rectangular pattern's spacing"},
                "direction": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}, "description": "A rectangular pattern's first direction"},
                "direction2": {"type": ["array", "null"], "minItems": 2, "maxItems": 2, "items": {"type": "number"}, "description": "A rectangular pattern's second direction; null: a quarter turn from the first"},
                "center": point("A circular pattern's center"),
                "entities": ids("The originals"),
                "symmetric": {"type": ["boolean", "array"], "description": "The originals in the middle (an odd count): a circular pattern's true or false, a rectangular pattern's [bool, bool]"},
                "radial_count": {"type": "integer", "minimum": 1, "description": "A circular pattern's rows outward"},
                "radial_spacing": value_input("A circular pattern's distance between radial rows"),
                "guide": {"type": ["object", "null"], "description": "A rectangular pattern's guide, as sketch.rectangular_pattern's; null takes it away"},
                "size_increment": {"type": ["object", "null"], "description": "A rectangular pattern's size increment, as sketch.rectangular_pattern's; null takes it away"},
                "distance_type": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"enum": ["spacing", "extent", "fit"]}, "description": "A rectangular pattern's Distance Types, as sketch.rectangular_pattern's"},
                "gap": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": ["number", "string"]}, "description": "A rectangular pattern's Minimum Gaps, as sketch.rectangular_pattern's"}
            },
            "required": ["sketch", "pattern"],
            "examples": [{"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": "k5", "count": 8}]
        }),
        "sketch.project" => json!({
            "description": "Projects edges, faces, vertices, a whole body's outline (body without source) or another sketch's geometry into the sketch as fixed reference entities.",
            "properties": {
                "sketch": sketch(),
                "source": {"type": ["string", "object"], "description": "An edge, face or vertex name of a body before the sketch, {\"sketch\": \"F1\", \"curve\": \"c4\"}, {\"sketch\": \"F1\", \"point\": \"p3\"}, {\"sketch\": \"F1\"} or {\"feature\": \"F5\"}, or an open edge of a surface body {\"body\": \"F2.b0\", \"free_edges\": {\"opening\": {\"faces\": [...]}, \"at\": [[x, y, z]]}} (not as a section); left out for a whole body: its outline along the sketch's normal or, with section, its section"},
                "body": text("The body of a topological source (F2.b0), or the body to project whole"),
                "linked": flag(false, "Follows its source when the model changes"),
                "occurrence": text("Another component's geometry: the occurrence path that shows it"),
                "context": text("Where the active component is seen"),
                "section": flag(false, "Where the sketch's plane cuts the source instead"),
                "construction": flag(false, "The new curves are construction geometry"),
                "assembly_link": flag(false, "While the design is edited in place: an edge, face or vertex of the assembly around it stays linked to the assembly's file (implies linked)"),
                "position": text("A saved assembly Position (its name or id): another component's edge, face or vertex, picked with occurrence, is seen and stays where that Position puts it (implies linked)"),
                "keep_source": flag(false, "Without linked: the source is remembered, so that sketch.set_projection_link can link the projection later; not for a section"),
                "unlink_if_moved": flag(false, "With linked, while the sketch is edited: geometry that a later feature (a joint) moves relative to the sketch's component is projected where it is shown, without the link, instead of refused; notes say so")
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.project", "sketch": "F3", "source": {"sketch": "F1", "curve": "c4"}, "linked": true}]
        }),
        "sketch.add_code" => json!({
            "description": "A QR code of a text.",
            "properties": {
                "sketch": sketch(),
                "text": text("The content"),
                "at": text_position("Its lower left corner; default [0, 0]"),
                "module": value_input("A module's size, default 1 mm; a parameter or expression is followed"),
                "angle": number("Its angle, radians"),
                "kind": choice(&["qr"], "The code"),
                "ecc": json!({"type": "string", "enum": ["L", "M", "Q", "H"], "default": "M", "description": "The error correction level"})
            },
            "required": ["sketch", "text"],
            "examples": [{"cmd": "sketch.add_code", "sketch": "F1", "text": "https://example.org", "module": 0.8}]
        }),
        "sketch.edit_code" => json!({
            "description": "Changes a QR code.",
            "properties": {
                "sketch": sketch(),
                "id": id("The code (t<n>)"),
                "text": text("The content"),
                "at": text_position("Its lower left corner"),
                "module": value_input("A module's size; a parameter or expression is followed, a number replaces one"),
                "angle": number("Its angle, radians"),
                "ecc": choice(&["L", "M", "Q", "H"], "The error correction level")
            },
            "required": ["sketch", "id"],
            "examples": [{"cmd": "sketch.edit_code", "sketch": "F1", "id": "t5", "ecc": "H"}]
        }),
        "sketch.clean_up_projections" => json!({
            "description": "Removes duplicate and overlapping projected curves.",
            "properties": {"sketch": sketch(), "merge": flag(true, "Also lines on or overlapping a collinear one")},
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.clean_up_projections", "sketch": "F1"}]
        }),
        "sketch.clean_up_stale_projections" => json!({
            "description": "Removes or trims projected curves that no longer match their source.",
            "properties": {"sketch": sketch()},
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.clean_up_stale_projections", "sketch": "F1"}]
        }),
        "sketch.project_again" => json!({
            "description": "Projects anew a linked projection that stopped following its source.",
            "properties": {
                "sketch": sketch(),
                "projection": {"type": ["integer", "string"], "description": "Its index, an entity of it (c4) or its source's name; all that do not follow when left out"},
                "successor": text("For one whose source edge is gone: one of its candidates")
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.project_again", "sketch": "F2"}]
        }),
        "sketch.convert_projected" => json!({
            "description": "Makes projected curves and points ordinary free sketch geometry, and an airfoil one of whose curves is given (whole, without its values); of profiles, the projected curves of their boundaries and the face's edges that bound them.",
            "properties": {"sketch": sketch(), "entities": ids("The curves and points (c<n>, p<n>)"),
                           "profiles": ids("Region keys of the sketch's profiles (r{...})")},
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.convert_projected", "sketch": "F2", "entities": ["c4"]},
                         {"cmd": "sketch.convert_projected", "sketch": "F2", "profiles": ["r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"]}]
        }),
        "sketch.add_equal_spacing" => json!({
            "description": "Holds anchors equally spaced, with a common spacing dimension when asked.",
            "properties": {
                "sketch": sketch(),
                "anchors": ids("The points and curves (p<n>, c<n>)"),
                "mode": choice(&["horizontal", "vertical", "along", "point_to_point"], "What the intervals measure"),
                "direction": id("along: the line (c<n>)"),
                "keep_order": flag(false, "Keep the anchors' order"),
                "dimension": flag(false, "A common spacing dimension"),
                "spacing": value_input("Its value (driving)"),
                "driven": flag(false, "The dimension only measures"),
                "text": position("Where its value is shown")
            },
            "required": ["sketch", "anchors", "mode"],
            "examples": [{"cmd": "sketch.add_equal_spacing", "sketch": "F1", "anchors": ["p1", "p2", "p3"], "mode": "horizontal", "spacing": 10}]
        }),
        "sketch.edit_equal_spacing" => json!({
            "description": "Changes an equal spacing.",
            "properties": {
                "sketch": sketch(),
                "constraint": id("The equal spacing (k<n>)"),
                "anchors": ids("Its anchors"),
                "mode": choice(&["horizontal", "vertical", "along", "point_to_point"], "What the intervals measure"),
                "direction": id("along: the line (c<n>)"),
                "keep_order": flag(false, "Keep the anchors' order")
            },
            "required": ["sketch", "constraint"],
            "examples": [{"cmd": "sketch.edit_equal_spacing", "sketch": "F1", "constraint": "k7", "mode": "vertical"}]
        }),
        "sketch.axis" => json!({
            "description": "The sketch's own axis or origin as an entity: the one there is, or a new one.",
            "properties": {"sketch": sketch(), "axis": choice(&["x", "y", "origin"], "Which")},
            "required": ["sketch", "axis"],
            "examples": [{"cmd": "sketch.axis", "sketch": "F1", "axis": "x"}]
        }),
        "sketch.paste" => json!({
            "description": "Pastes copied sketch geometry (a sketch_fragment answer's fragment).",
            "properties": {
                "sketch": sketch(),
                "fragment": object("The fragment"),
                "at": position("Where its base point goes; where it was when left out")
            },
            "required": ["sketch", "fragment"],
            "examples": [{"cmd": "sketch.paste", "sketch": "F1", "fragment": {"version": 1, "base": [0, 0], "entities": []}, "at": [20, 0]}]
        }),
        "sketch.scale" => json!({
            "description": "Scales the whole sketch, or selected points, curves and texts (Sketch Scale), once by a factor about a point. With entities: the constraints among them stay, what ties them to the rest stays while it holds and is removed otherwise (counted in notes); nothing else moves. Result: made (the copies, with copy).",
            "properties": {
                "sketch": sketch(),
                "factor": number("The factor"),
                "center": point_once("The center; the sketch origin when left out"),
                "entities": ids("The points, curves and texts to scale (p<n>, c<n>, t<n>); the whole sketch when left out"),
                "dimensions": json!({"type": "string", "enum": ["scale", "keep"], "default": "scale", "description": "The driving lengths among them (dimensions, offset distances, pattern spacings): multiplied by the factor, or kept and the scaled geometry solved with them"}),
                "copy": flag(false, "Scales copies; the selection stays"),
                "angle": number("Radians, counter-clockwise: also turns the scaled geometry about the center in the same edit, its horizontal and vertical constraints turned as a rotation turns them (0 when left out)")
            },
            "required": ["sketch", "factor"],
            "examples": [{"cmd": "sketch.scale", "sketch": "F1", "factor": 2, "center": "p1"},
                         {"cmd": "sketch.scale", "sketch": "F1", "entities": ["c3", "c4", "t5"], "factor": 1.5, "center": "p2", "dimensions": "keep"},
                         {"cmd": "sketch.scale", "sketch": "F1", "entities": ["c3", "c4"], "factor": 0.75, "angle": 0.5235987755982988}]
        }),
        "sketch.auto_constrain" => json!({
            "description": "Auto Constrain: adds the relations the geometry has within the tolerances (joined ends, points on curves, tangents, horizontal and vertical, parallel, perpendicular, equal, concentric, symmetric, the origin and axes), then driving dimensions with the current values for what is left free. Result: the editing commands' fields, added (by type), relations, joined, dof, summary.",
            "properties": {
                "sketch": sketch(),
                "entities": ids("The curves and points to constrain (c3, p4); the whole sketch when left out"),
                "relations": flag(true, "Phase 1: the relations the geometry has"),
                "dimensions": flag(true, "Phase 2: dimensions for the degrees of freedom left"),
                "length_tolerance": number("How far apart two places may be and still count as one, and how far a point may move (mm; 0.01 when left out)"),
                "angle_tolerance": number("How far from level, square or parallel a direction may be (degrees, less than 45; 0.5 when left out)")
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.auto_constrain", "sketch": "F1"},
                         {"cmd": "sketch.auto_constrain", "sketch": "F1", "entities": ["c3", "c4"], "dimensions": false, "length_tolerance": 0.05}]
        }),
        "sketch.break" => json!({
            "description": "Break (crossings) or Split at Point (point): splits a curve into pieces that all stay, sharing their ends; a line's pieces collinear, an arc's equal; constraints and dimensions go to the piece they belong to. Result: made (the pieces, the curve first), notes.",
            "properties": {
                "sketch": sketch(),
                "curve": id("The curve (c<n>)"),
                "at": {"type": ["array", "string"], "description": "The pick [x, y]; with mode point also an existing point id (p<n>) that becomes the shared end"},
                "mode": {"type": "string", "enum": ["crossings", "point"], "description": "crossings (default): at the crossings around the pick; point: at the curve point nearest the pick"}
            },
            "required": ["sketch", "curve", "at"],
            "examples": [{"cmd": "sketch.break", "sketch": "F1", "curve": "c3", "at": [5, 0]},
                         {"cmd": "sketch.break", "sketch": "F1", "curve": "c3", "at": [2, 0], "mode": "point"}]
        }),
        "sketch.blend_curve" => json!({
            "description": "Blend Curve: a spline from the end of curve1 nearest at1 to the end of curve2 nearest at2 (both on one open curve allowed), its ends the curves' end points, with a tangent (degree 3) or smooth, curvature-continuous (degree 5) constraint at each end that keeps it attached. Lines, arcs, elliptical arcs and open splines; refused for closed curves, one end picked twice and ends that already meet. An end may be a model edge instead, named {\"body\", \"edge\"} or an open edge of a surface {\"body\", \"free_edges\": {\"opening\", \"at\"}}: projected into the sketch first as sketch.project makes it, its at [x, y, z] where it was picked; projection and blend are one undo step. Result: made (the spline), constraints.",
            "properties": {
                "sketch": sketch(),
                "curve1": {"type": ["string", "object"], "description": "The first curve (c<n>), or a model edge {\"body\", \"edge\"} or {\"body\", \"free_edges\"}"},
                "at1": {"type": "array", "minItems": 2, "maxItems": 3, "items": {"type": "number"}, "description": "Near the end of curve1 to join: [x, y] in sketch coordinates, or of a model edge [x, y, z] where it was picked, in its component's coordinates"},
                "curve2": {"type": ["string", "object"], "description": "The second curve (c<n>), or curve1 again, or a model edge"},
                "at2": {"type": "array", "minItems": 2, "maxItems": 3, "items": {"type": "number"}, "description": "Near the end of curve2 to join, as at1"},
                "continuity": choice(&["tangent", "curvature"], "tangent (G1, the default) or curvature (G2)"),
                "occurrence1": text("Another component's edge for curve1: the occurrence path that shows it"),
                "occurrence2": text("Another component's edge for curve2: the occurrence path that shows it"),
                "linked": flag(true, "A model edge's projection follows the edge; false: a fixed copy whose source is remembered")
            },
            "required": ["sketch", "curve1", "at1", "curve2", "at2"],
            "examples": [{"cmd": "sketch.blend_curve", "sketch": "F1", "curve1": "c3", "at1": [9, 0], "curve2": "c4", "at2": [20, 11], "continuity": "curvature"}]
        }),
        // Sketch blocks (mitcad#2110).
        "sketch.insert_block" => json!({
            "description": "Insert Block: an instance of one of the design's sketch blocks, a rigid copy that follows every edit of the block, placed and turned by constraints and dimensions on its points and curves (its base point, its direction line). Result: the editing commands' fields, block, name, instance (k<n>).",
            "properties": {
                "sketch": sketch(),
                "block": id("The block, by its name or its number"),
                "at": point_once("Where its base point goes; the origin when left out"),
                "angle": number("Its turn from the sketch's x axis, radians (0 when left out)")
            },
            "required": ["sketch", "block"],
            "examples": [{"cmd": "sketch.insert_block", "sketch": "F1", "block": "Slot", "at": [60, 0], "angle": 0.5}]
        }),
        "sketch.explode_block" => json!({
            "description": "Explode Block: an instance of a sketch block becomes plain sketch geometry with its block's constraints and dimensions; it no longer follows the block.",
            "properties": {
                "sketch": sketch(),
                "instance": {"type": "string", "pattern": "^k[0-9]+$", "description": "The instance (k<n>, the sketch query's blocks)"}
            },
            "required": ["sketch", "instance"],
            "examples": [{"cmd": "sketch.explode_block", "sketch": "F1", "instance": "k7"}]
        }),
        // Explode Text (mitcad#2163).
        "sketch.explode_text" => json!({
            "description": "Explode Text: a text or QR code becomes plain, unconstrained sketch curves where it is laid out now, one line per straight piece of its outlines and one spline (degree 2 or 3, by its control points) per Bezier piece, the pieces of a contour sharing their end points; its frame or path curve stays. Later features' names of its pieces (regions, side faces, edges) are rewritten to the new curves; a name that cannot be mapped is a warning. Result: the editing commands' fields, made (the new curves in order), rewritten ({uid, name} of each feature), warnings.",
            "properties": {
                "sketch": sketch(),
                "text": {"type": "string", "pattern": "^t[0-9]+$", "description": "The text (t<n>, the sketch query's texts)"}
            },
            "required": ["sketch", "text"],
            "examples": [{"cmd": "sketch.explode_text", "sketch": "F1", "text": "t2"}]
        }),
        // Extend to Meet (mitcad#2178).
        "sketch.extend_to_meet" => json!({
            "description": "Extend to Meet: two curves (line + line, line + arc, arc + arc) extended or shortened to a point where their whole lines and circles meet, the two ends becoming one shared point. Each curve keeps the part around its pick; of the meeting points the one nearest the picks is taken (result 0), and result counts round through the others (an arc can reach a point in its gap either way round). Constraints and dimensions on the curves stay: a length or an arc length takes the new value. Refused in words for parallel or collinear lines, circles that do not meet or share a center, and projected curves. Result: joined (the shared point), results (how many there are), result (the one taken).",
            "properties": {
                "sketch": sketch(),
                "a": id("The first curve (c<n>), a line or an arc"),
                "b": id("The second curve (c<n>)"),
                "at_a": position("The pick on the first curve: the part that stays"),
                "at_b": position("The pick on the second curve: the part that stays"),
                "result": {"type": "integer", "minimum": 0, "description": "Which result, nearest the picks first (0, the default), counted round"}
            },
            "required": ["sketch", "a", "b", "at_a", "at_b"],
            "examples": [{"cmd": "sketch.extend_to_meet", "sketch": "F1", "a": "c3", "at_a": [2, 0], "b": "c4", "at_b": [20, 8]}]
        }),
        "sketch.import_points" => json!({
            "description": "Insert Points (mitcad#2232): x y coordinates, one point per line (two numbers separated by spaces, tabs, commas or semicolons; other lines skipped), into the sketch as one smooth spline or as points. Up to 30 points: a fit point spline through each; more: a cubic spline fitted by least squares within tolerance (at most 60 control points, a warning when that stops it). An airfoil (x in about 0 to 1, the Selig or Lednicer layout) is detected: one open spline from the trailing edge round the leading edge, chord along +X from the leading edge at at, a line across a blunt trailing edge, a point at the leading edge. One undo step. Result: curves, points, spline, closing_line, leading_edge, fit (through, least_squares or null), control_points, fit_points, closed, airfoil, airfoil_name, tolerance, deviation (mm), warnings.",
            "properties": {
                "sketch": sketch(),
                "path": text("The .csv, .txt or .dat file to read (refused through MCP: give text)"),
                "text": text("The points' text instead of path, as a file would hold it"),
                "as": choice(&["spline", "points"], "One spline (the default) or one sketch point per point"),
                "scale": number("The numbers in the design's length unit times this (default 1; not for an airfoil)"),
                "at": position("Where the numbers' origin goes (an airfoil's leading edge, or its pivot)"),
                "closed": {"type": "boolean", "description": "The spline runs on from the last point to the first; default: when the first and last points coincide; never for an airfoil"},
                "tolerance": number("The largest distance of a point from a fitted spline, mm; default the larger of 0.01 mm and half the last decimal place times the scale (chord)"),
                "airfoil": {"type": "boolean", "description": "Read as an airfoil; default: when the points are one; false reads an airfoil as plain points"},
                "chord": number("An airfoil's chord length, mm (default 100)"),
                "angle": number("An airfoil's angle of attack, radians; positive raises the leading edge"),
                "pivot": number("The share of the chord at places and angle turns about: 0 the leading edge (default), 0.25 the quarter chord"),
                "flip": flag(false, "An airfoil mirrored across its chord"),
                "close_trailing_edge": flag(true, "A line between a blunt trailing edge's two ends")
            },
            "required": ["sketch"],
            "restrictions": ["MCP refuses path (a file read): give the points as text."],
            "examples": [{"cmd": "sketch.import_points", "sketch": "F1", "text": "0 0\n10 5\n20 0\n30 5\n"}]
        }),
        // Conic Curve and its Rho (mitcad#2236).
        "sketch.conic" => json!({
            "description": "A conic curve from start to end whose end tangents meet at the shoulder apex (an ordinary point that constraints and dimensions hold), shaped by rho between 0 and 1: 0.5 a parabola, less an elliptical arc, more a hyperbolic one. Exactly the rational quadratic Bezier of start, apex and end with middle weight rho / (1 - rho). Refused in words for rho outside (0, 1), two of the points at one place and the apex on the line through the ends. Result: made (the conic, c<n>).",
            "properties": {
                "sketch": sketch(),
                "start": point("Where it starts"),
                "end": point("Where it ends"),
                "apex": point("The shoulder: where its end tangents meet"),
                "rho": value_input("Its Rho, 0.5 by default: a number, a parameter's name or an expression (then the conic follows it)"),
                "construction": flag(false, "A construction conic")
            },
            "required": ["sketch", "start", "end", "apex"],
            "examples": [{"cmd": "sketch.conic", "sketch": "F1", "start": [0, 0], "end": [20, 0], "apex": [10, 10], "rho": 0.7}]
        }),
        "sketch.set_rho" => json!({
            "description": "Changes a conic's Rho: a number between 0 and 1, a parameter's name or an expression of parameters (the conic follows it); an empty text stops it following a parameter.",
            "properties": {
                "sketch": sketch(),
                "curve": id("The conic (c<n>)"),
                "rho": value_input("Its Rho")
            },
            "required": ["sketch", "curve", "rho"],
            "examples": [{"cmd": "sketch.set_rho", "sketch": "F1", "curve": "c4", "rho": "shoulder_rho"}]
        }),
        // Equation curves (mitcad#2237).
        "sketch.equation_curve" => json!({
            "description": "Equation Curve: a curve given by formulas in the design's expression language with its parameters, drawn as a fit point spline through fixed points the formulas place, as many as keep it within the tolerance (at most 200; a warning names the deviation reached). Inside a formula the variable (x of an explicit curve, t otherwise) is a plain number unless variable_unit makes it a length or an angle: x in the design's length unit, a polar curve's t in radians, and sin, cos and tan take plain numbers in radians; a formula gives a length or a plain number in the length unit. The points follow the parameters the formulas name before every solve; other curves may share its end points. A curve that returns to its start is closed and smooth there. Refused in words: a formula that does not read or names an unknown parameter, a value that is not finite inside the range, an empty or reversed range, a profile curve that crosses itself (a construction one gets a warning). Result: the editing commands' fields, made (the curve), curve, points, point_count, closed, deviation (mm), capped.",
            "properties": {
                "sketch": sketch(),
                "mode": choice(&["explicit", "parametric", "polar"], "explicit (the default): y of x; parametric: x and y of t; polar: r of the angle t"),
                "x": text("A parametric curve's x(t)"),
                "y": text("An explicit curve's y(x), a parametric curve's y(t)"),
                "r": text("A polar curve's r(t)"),
                "start": value_input("The start of the range: an explicit curve's x (a length), a polar curve's angle, a parametric curve's t (a plain number, or what variable_unit makes it)"),
                "end": value_input("The end of the range, greater than the start"),
                "tolerance": number("How far the spline may be from the formulas, mm (0.01 when left out)"),
                "construction": flag(false, "Construction geometry (left out of profiles)"),
                "variable_unit": choice(&["none", "length", "angle"], "What the variable is inside the formulas and the range: none (the default) a plain number; length (an explicit x or a parametric t) a length, so t^2 / (10 mm) is a length and the range reads as lengths (numbers mm); angle (a parametric or polar t) an angle, the range as angles (numbers radians)")
            },
            "required": ["sketch", "start", "end"],
            "examples": [{"cmd": "sketch.equation_curve", "sketch": "F1", "mode": "parametric", "x": "r*(cos(t)+t*sin(t))", "y": "r*(sin(t)-t*cos(t))", "start": 0, "end": 2},
                         {"cmd": "sketch.equation_curve", "sketch": "F1", "y": "x^2/20", "start": -10, "end": 10}]
        }),
        "sketch.edit_equation_curve" => json!({
            "description": "Edit Equation Curve: changes an equation curve's mode, formulas, range, tolerance or construction; each field left out stays as it is. Its points are placed again, as many as the tolerance needs; the start point, and the end point of an open curve, keep their ids, so geometry joined there stays joined. Refused as sketch.equation_curve refuses. Result: as sketch.equation_curve's.",
            "properties": {
                "sketch": sketch(),
                "curve": id("The equation curve (c<n>, the sketch query's equations)"),
                "mode": choice(&["explicit", "parametric", "polar"], "explicit: y of x; parametric: x and y of t; polar: r of the angle t"),
                "x": text("A parametric curve's x(t)"),
                "y": text("An explicit curve's y(x), a parametric curve's y(t)"),
                "r": text("A polar curve's r(t)"),
                "start": value_input("The start of the range"),
                "end": value_input("The end of the range"),
                "tolerance": number("How far the spline may be from the formulas, mm"),
                "construction": flag(false, "Construction geometry (left out of profiles)"),
                "variable_unit": choice(&["none", "length", "angle"], "What the variable is: none a plain number, length or angle (as sketch.equation_curve's)")
            },
            "required": ["sketch", "curve"],
            "examples": [{"cmd": "sketch.edit_equation_curve", "sketch": "F1", "curve": "c9", "y": "x^2/10"}]
        }),
        // Profile Boundary (mitcad#2551).
        "sketch.set_profile_boundary" => json!({
            "description": "Profile Boundary: curves of the face outline a sketch got when it was made (a projection marked automatic) bound profiles as the user's own curves do, or no longer. A chosen circle of the outline inside an area the user's curves close (an inset of the outline) makes a hole in it; the curves stay linked to the face's edges. The choice is saved in the projection's boundaries. Refused in words for a curve that is not of the automatic outline.",
            "properties": {"sketch": sketch(), "curves": ids("The outline's curves (c<n>)"), "boundary": flag(true, "They bound profiles")},
            "required": ["sketch", "curves"],
            "examples": [{"cmd": "sketch.set_profile_boundary", "sketch": "F3", "curves": ["c12", "c14"]}]
        }),
        // A fit point spline's tangent handle (mitcad#2627).
        "sketch.set_spline_tangent" => json!({
            "description": "The tangent of a fit point of a spline through fit points: its own tangent (direction and length, dC/ds in the chord length: 1 is about the speed of an automatic tangent), the tip of its handle dragged to a place (the tip is a third of the neighboring stretch's chord along the tangent), or automatic again. The point stays; an inner point's two sides stay aligned. At an end a tangency holds, only the length changes; an end a smooth join holds is refused. The sketch query lists each fit point spline's handles.",
            "properties": {
                "sketch": sketch(),
                "curve": id("The fit point spline (c<n>)"),
                "point": id("Its fit point (p<n>)"),
                "tangent": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}, "description": "Its own tangent [dx, dy]: dC/ds in the chord length"},
                "to": position("Where the handle's tip is dragged to"),
                "side": {"type": "string", "enum": ["before", "after"], "default": "after", "description": "With to: the tip before the point or after it"},
                "automatic": flag(false, "The tangent automatic again")
            },
            "required": ["sketch", "curve", "point"],
            "examples": [{"cmd": "sketch.set_spline_tangent", "sketch": "F1", "curve": "c3", "point": "p2", "to": [12, 8]}]
        }),
        // Freeze Projection (mitcad#3496).
        "sketch.freeze_projection" => json!({
            "description": "Freeze Projection: the linked projections and assembly projections that list any of the entities no longer follow their sources; all their entities stay where they are, reference geometry with the Fix constraint. Result: frozen, linked, assembly.",
            "properties": {"sketch": sketch(), "entities": ids("Curves and points of the projections (c<n>, p<n>)")},
            "required": ["sketch", "entities"],
            "examples": [{"cmd": "sketch.freeze_projection", "sketch": "F2", "entities": ["c4"]}]
        }),
        // Convert to Curve (mitcad#3633).
        "sketch.convert_to_curve" => json!({
            "description": "Convert to Curve: one path of two or more joined pieces (lines, arcs, elliptical arcs, open splines and conics in any mix, in any pick order; an open path or a simple closed loop) replaced by one smooth cubic spline that stays within the tolerance of every piece and joint. An open path keeps its two end points (what attaches to them keeps holding the spline); a closed loop becomes a closed spline, smooth at its join, that still bounds the profile. Constraints and driven dimensions among the pieces go with them. keep_originals keeps the pieces as construction geometry with their constraints and dimensions (a one-time fit). max_control_points (4 to 60) replaces the automatic budget. keep_corners (open paths) splits the path where it turns by more than corner_angle (degrees, default 30): each stretch of two or more pieces becomes its own spline, a single piece stays. endpoint_conditions sets position or tangent at the path's end points; tangent is the default where the end piece is Tangent or Smooth to an outside curve, and such a Tangent moves to the spline. Refused in words, the sketch unchanged, for a fork, pieces that do not join, a circle or closed spline, a fit that misses the tolerance, a projected, fixed, offset, patterned or block piece, and a later feature that uses its curves, points or a profile it bounds; without keep_originals also another curve on a joint, a constraint tying the path to other geometry and a driving dimension on it. One undo step. Result: made (the splines), replaced (the pieces converted, in path order), removed_points, dropped (constraint and dimension ids), moved (Tangent relations now on a spline), closed, kept_originals, tolerance, deviation (mm, both ways, the largest), control_points (the most), end_conditions, stretches (per stretch: pieces, spline, deviation, control_points, or unchanged).",
            "properties": {
                "sketch": sketch(),
                "curves": ids("The pieces (c<n>), in any order"),
                "tolerance": number("How far the spline may be from the path, mm; default 5 % of the median piece length"),
                "keep_originals": flag(false, "Keep the pieces as construction geometry"),
                "linked": flag(false, "With keep_originals: the splines follow the kept pieces, fitted again after each change of them, as a record (k<n>, the result's fit) that sketch.edit_convert_to_curve changes (mitcad#4153)"),
                "max_control_points": number("The most control points a spline may have, a whole number from 4 to 60; default the pieces' need plus three"),
                "keep_corners": flag(false, "Keep joins that turn by more than corner_angle sharp (open paths)"),
                "corner_angle": number("Keep Sharp Corners' angle in degrees, 0 to 180; default 30"),
                "endpoint_conditions": {"type": "array", "description": "End conditions at the path's end points", "items": {"type": "object", "properties": {"point": {"type": "string", "description": "An end point of the path (p<n>)"}, "condition": {"type": "string", "enum": ["position", "tangent"]}}, "required": ["point", "condition"]}}
            },
            "required": ["sketch", "curves"],
            "examples": [{"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": ["c1", "c2", "c3"]},
                         {"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": ["c1", "c2"], "keep_originals": true, "max_control_points": 12},
                         {"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": ["c1", "c2", "c3"], "keep_originals": true, "linked": true}]
        }),
        // Edit Convert to Curve (mitcad#4153).
        "sketch.edit_convert_to_curve" => json!({
            "description": "Edit Convert to Curve: changes the settings of a linked conversion (the record k<n> of sketch.convert_to_curve with linked) and fits its splines again from their pieces, keeping their ids; each setting left out stays as stored. Also brings an out-of-date record back to current when the new fit succeeds. Refused in words, the sketch unchanged, when the fit misses the tolerance with the control points allowed or a setting is out of range. One undo step. Result: fit, made (the splines), splines, tolerance, deviation (mm, the largest), control_points (the most), settings (as stored).",
            "properties": {
                "sketch": sketch(),
                "fit": id("The record (k<n>)"),
                "tolerance": {"type": ["number", "string"], "description": "How far the splines may be from their pieces, mm, or \"auto\" (5 % of the median piece length)"},
                "max_control_points": {"type": ["number", "string"], "description": "The most control points a spline may have, a whole number from 4 to 60, or \"auto\" (the pieces' need plus three)"},
                "keep_corners": {"type": "boolean", "description": "Keep joins that turn by more than corner_angle sharp (open paths)"},
                "corner_angle": {"type": ["number", "null"], "description": "Keep Sharp Corners' angle in degrees, 0 to 180; null: the default 30"},
                "start": choice(&["position", "tangent"], "The end condition at the path's start"),
                "end": choice(&["position", "tangent"], "The end condition at the path's end")
            },
            "required": ["sketch", "fit"],
            "examples": [{"cmd": "sketch.edit_convert_to_curve", "sketch": "F1", "fit": "k8", "tolerance": 0.5},
                         {"cmd": "sketch.edit_convert_to_curve", "sketch": "F1", "fit": "k8", "tolerance": "auto", "max_control_points": 20}]
        }),
        // Printable Circle (mitcad#3791).
        "sketch.printable_circle" => json!({
            "description": "Printable Circle: the profile of a hole printed lying down, a circle with a pointed cap. One major circular arc around center and two straight flanks, each Tangent to the arc where they meet, joined at the cap's tip; a construction axis from the center to the tip is Vertical, so the tip points along the sketch's +Y (orient the sketch so +Y is up from the print bed). With rotation the whole shape is turned about the center, counter-clockwise from +Y; the axis is then Vertical (0 or 180 degrees), Horizontal (90 or 270 degrees) or held by a driving angle dimension from the sketch's y axis to it (any other direction, the rotation's size within a half turn). The arc's Diameter and the Cap Angle (the angle between the flanks at the tip) are driving dimensions. Refused in words, nothing added, for a diameter of 0 or less and a cap angle of 0 or less, or of 180 degrees or more. Result: made (the arc, then the flank on the right and the one on the left, as seen from the center looking at the tip), dimensions (the diameter's, then the cap angle's, then the rotation's when it has one).",
            "properties": {
                "sketch": sketch(),
                "center": point("Its center"),
                "diameter": value_input("The circle's diameter, mm: a number, a parameter's name or an expression"),
                "cap_angle": value_input("The angle between the flanks at the tip: a number in radians or a text with a unit (\"120 deg\"), a parameter's name or an expression; 90 degrees by default"),
                "construction": flag(false, "The outline as construction geometry (the axis is construction either way)"),
                "rotation": value_input("The tip's direction, counter-clockwise from the sketch's +Y: a number in radians or a text with a unit (\"-90 deg\" points it along +X), a parameter's name or an expression; 0 (the tip along +Y) by default")
            },
            "required": ["sketch", "center", "diameter"],
            "examples": [{"cmd": "sketch.printable_circle", "sketch": "F1", "center": [0, 0], "diameter": 12, "cap_angle": "120 deg"},
                         {"cmd": "sketch.printable_circle", "sketch": "F1", "center": [0, 0], "diameter": 12, "cap_angle": "120 deg", "rotation": "-30 deg"}]
        }),
        // Projection Link (mitcad#3836).
        "sketch.set_projection_link" => json!({
            "description": "Projection Link: the Project results that list any of the entities follow their sources again (linked true) or keep their geometry where it is, fixed reference geometry, with their sources remembered (linked false); entity ids stay, so constraints and profiles that use them stay. Turning on needs a remembered source (a projection made linked, or with keep_source); one that is gone or no longer matches its curves is refused in words and nothing changes. Section curves, a sketch's face outline, projections seen in a saved Position and projections linked to an assembly's file are not switched. One undo step. Result: changed (the entities), projections (how many), linked.",
            "properties": {
                "sketch": sketch(),
                "entities": ids("Curves and points of the projections (c<n>, p<n>)"),
                "linked": flag(true, "Follow the source again; false keeps the geometry where it is")
            },
            "required": ["sketch", "entities", "linked"],
            "examples": [{"cmd": "sketch.set_projection_link", "sketch": "F2", "entities": ["c4"], "linked": false}]
        }),
        // Project Sketch Again (mitcad#4678).
        "sketch.project_sketch_again" => json!({
            "description": "Project Sketch Again: the linked projection of a whole earlier sketch (one projection per curve, also of another component's sketch through its occurrence) brought up to date with it: curves added to it are projected, curves whose projection stopped following are projected anew (ids, constraints and dimensions kept where they map), projections of curves it no longer has are taken out (entities something still uses stay as construction references). With replacement, another earlier sketch of the same component takes its place: its curves are mapped onto the projections by geometry; a projection that does not map for sure is taken out (unsure) and the curves nothing maps to are added. The occurrence link is kept; a sketch that projects the source through several occurrences needs occurrence. A later sketch, the sketch itself and a sketch that uses it are refused in words. One undo step. Result: sketch_again {source, added, updated, unchanged, missing, unsure}, notes (counts) and warnings (constraints left on old geometry, curves kept as references, unsure curves, renamed regions later features use).",
            "properties": {
                "sketch": sketch(),
                "source": text("The projected sketch (F<n>)"),
                "replacement": text("Another earlier sketch of the same component to follow in its place (F<n>)"),
                "occurrence": text("The occurrence path the source is projected through, when the sketch projects it through several")
            },
            "required": ["sketch", "source"],
            "examples": [{"cmd": "sketch.project_sketch_again", "sketch": "F4", "source": "F1"}]
        }),
        // A joint separated again (mitcad#5551).
        "sketch.separate_point" => json!({
            "description": "Separates a joint: the curves whose ends share the point get ends of their own at the same place (all but the first in the sketch's order, or only the curves named; the others keep the point), and the point-to-point Coincident constraints that hold other curves' ends at it are removed. Constraints and dimensions on the point go with the end of the first curve of the joint they name; the rest stay on the point. A point nothing is joined at is refused, as is a shared point of projected geometry, of an offset that follows its source, of a pattern or of a block. The sketch query lists the joints it separates (joints). One undo step. Result: made (the new points), separated {point, freed [{curve, point}], released, moved, stayed}, notes.",
            "properties": {
                "sketch": sketch(),
                "point": id("The shared point, or a curve end held at others by a Coincident (p<n>)"),
                "curves": ids("Only these curves (c<n>) get ends of their own; all but the first when left out")
            },
            "required": ["sketch", "point"],
            "examples": [{"cmd": "sketch.separate_point", "sketch": "F1", "point": "p5"},
                         {"cmd": "sketch.separate_point", "sketch": "F1", "point": "p5", "curves": ["c9"]}]
        }),
        // Simplify Spline (mitcad#5550).
        "sketch.simplify_spline" => json!({
            "description": "Simplify Spline: one open or closed spline (fit points, or control points, rational too) loses the points its shape does not need, changed in place (same id, kind, degree and rationality, no new point). Greedy: each step tries removing every point that may go with Remove Point's operation (sketch.remove_spline_point), takes the one nearest the original spline (deviation measured both ways by sampling) and keeps it while within tolerance. Kept: open ends and a closed control spline's closing point, points other curves use, a control spline's corner points with their knots and directions; with keep_constrained points with constraints or dimensions, fixed points and fit points with their own tangent (else they may go, their constraints and dimensions with them); with keep_end_directions an open spline's end directions (a fit point spline's ends get their own tangents). Solved once more at the end: further off than the tolerance or not solving is refused and nothing changes. Refused in words: no spline, a projected spline, a derived offset's, an equation curve, a fixed spline, a tolerance not above 0. A pattern's spline is freed from its pattern. One undo step; none when no point goes. Result: simplify {status (simplified or unchanged), unchanged (fewest_points, all_kept or none_within_tolerance), reason, points_before, points_after, removed_points, removed_conditions, deviation, tolerance (mm), original {type, geometry}}.",
            "properties": {
                "sketch": sketch(),
                "curve": id("The spline (c<n>)"),
                "tolerance": number("How far the simplified spline may be from the original, mm; default 0.01"),
                "keep_constrained": flag(true, "Keep points with constraints or dimensions, fixed points and fit points with their own tangent"),
                "keep_end_directions": flag(true, "Keep an open spline's end directions")
            },
            "required": ["sketch", "curve"],
            "examples": [{"cmd": "sketch.simplify_spline", "sketch": "F1", "curve": "c12"},
                         {"cmd": "sketch.simplify_spline", "sketch": "F1", "curve": "c12", "tolerance": 0.05, "keep_constrained": false}]
        }),
        // Sketch repair for imported outlines (mitcad#5835): each worked
        // out on a copy first, one undo step when it changes something.
        "sketch.join_open_ends" => json!({
            "description": "Join Open Ends: loose ends of the sketch's own profile curves (not construction, projected, offset, pattern or block geometry) at most tolerance apart become one point, nearest pairs first; a line's or spline's end moves onto an arc's, two of one kind meet halfway. A fitted spline's own two ends, one with its own tangent, stay two points held by a coincident (gone null, held its id). Wider gaps up to bridge are closed with lines only when bridge is given. No change: changed false, no undo step. Result: changed, repair {before, after ({open, closed, loose_ends}), joined [{point, gone, held, gap, at, place}], bridged (lines), wider (gaps still open up to the larger of 1 mm and 20 tolerances, [{width, at, place, ends}]), tolerance, bridge}.",
            "properties": {
                "sketch": sketch(),
                "curves": ids("Only these curves (c<n>); all the sketch's own profile curves when left out"),
                "tolerance": number("Ends at most this far apart are joined, mm; default 0.05"),
                "bridge": number("Wider gaps up to this are closed with lines, mm; none when left out")
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.join_open_ends", "sketch": "F1"},
                         {"cmd": "sketch.join_open_ends", "sketch": "F1", "tolerance": 0.1, "bridge": 1.0}]
        }),
        "sketch.close_with_line" => json!({
            "description": "Close with a Line: the two loose ends of the open outline a curve is in joined by a new line (ends that meet are only joined). Refused in words: a closed outline, one with more than two loose ends, a single line. Result: repair {line, gap, before, after}.",
            "properties": {
                "sketch": sketch(),
                "curve": id("A curve of the open outline (c<n>)")
            },
            "required": ["sketch", "curve"],
            "examples": [{"cmd": "sketch.close_with_line", "sketch": "F1", "curve": "c4"}]
        }),
        "sketch.remove_duplicates" => json!({
            "description": "Remove Duplicates: pieces of no length (their ends joined), curves of any kind the same as another, lines lying on or overlapping a collinear one (joined into one); what referred to a removed curve refers to the kept one. Result: changed, repair {removed [{curve, kept, how (zero_length, same, on, joined), at, place}]}.",
            "properties": {
                "sketch": sketch(),
                "curves": ids("Only these curves (c<n>); all the sketch's own profile curves when left out")
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.remove_duplicates", "sketch": "F1"}]
        }),
        "sketch.merge_regions" => json!({
            "description": "Merge Regions: closed outlines that cross each other are split where they cross and welded into the outline of the area they cover together; the pieces inside go. Outlines that cross nothing (counters) stay, so counters are kept; outlines that branch or are open are left. Result: changed, repair {groups, outlines, removed, pieces, branched}.",
            "properties": {
                "sketch": sketch(),
                "curves": ids("Only these curves (c<n>); all the sketch's own profile curves when left out")
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.merge_regions", "sketch": "F1"}]
        }),
        "sketch.fit_lines_and_arcs" => json!({
            "description": "Fit to Lines and Arcs: stretches of curves joined smoothly (turning by at most max_angle where two meet) that have a spline, a conic, an ellipse or an elliptical arc, or three lines or more, become lines, arcs and circles within tolerance; the new curves end at the stretch's old end points. With keep_originals the fitted curves stay as construction geometry. Result: changed, repair {replaced, made, lines, arcs, circles, deviation, tolerance, max_angle, keep_originals}.",
            "properties": {
                "sketch": sketch(),
                "curves": ids("Only these curves (c<n>); all the sketch's own profile curves when left out"),
                "tolerance": number("The largest distance of the new curves from the old, mm; default 0.01"),
                "max_angle": number("A join turning by more is a corner kept, degrees; default 30"),
                "keep_originals": flag(false, "Keep the fitted curves as construction geometry")
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.fit_lines_and_arcs", "sketch": "F1", "tolerance": 0.02, "keep_originals": true}]
        }),
        "sketch.check" => json!({
            "description": "Check Sketch: the places that keep the sketch's own profile curves from being closed regions: loose_end, crossing (two outlines), self_intersection, duplicate, zero_length, each with a message in words, at (sketch coordinates) and place (a notice place in the design). With v_carve, crossings of closed outlines that do not cross themselves are tolerated (V-Carve takes them). Nothing changes unless repair, which removes exact duplicates and pieces of no length only (one undo step). Result: changed, repair {problems [{kind, message, at, place, curves, point, tolerated}], kinds (count of each), unresolved, tolerated, counts {open, closed, loose_ends}, repaired, v_carve}.",
            "properties": {
                "sketch": sketch(),
                "curves": ids("Only these curves (c<n>); all the sketch's own profile curves when left out"),
                "v_carve": flag(false, "Tolerate crossings of closed outlines, as V-Carve takes them"),
                "repair": flag(false, "Remove exact duplicates and pieces of no length first")
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.check", "sketch": "F1"},
                         {"cmd": "sketch.check", "sketch": "F1", "v_carve": true, "repair": true}]
        }),
        "sketch.clean_up" => json!({
            "description": "Clean Up: Remove Duplicates, Join Open Ends (tolerance, bridge only when given), Merge Regions (merge_regions) and Fit to Lines and Arcs (fit, with fit_tolerance, max_angle, keep_originals), then Check Sketch (v_carve), as one undo step. Result: changed, repair {before, after, duplicates, joined, merged, fitted, problems, kinds, unresolved, tolerated, tolerance, bridge}.",
            "properties": {
                "sketch": sketch(),
                "curves": ids("Only these curves (c<n>); all the sketch's own profile curves when left out"),
                "tolerance": number("Join Open Ends' tolerance, mm; default 0.05"),
                "bridge": number("Wider gaps up to this are closed with lines, mm; none when left out"),
                "merge_regions": flag(false, "Weld overlapping closed outlines"),
                "fit": flag(false, "Fit splines and polylines to lines and arcs"),
                "fit_tolerance": number("Fit to Lines and Arcs' tolerance, mm; default 0.01"),
                "max_angle": number("Fit to Lines and Arcs' corner angle, degrees; default 30"),
                "keep_originals": flag(false, "Keep the fitted curves as construction geometry"),
                "v_carve": flag(false, "Check as V-Carve takes the outlines")
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch.clean_up", "sketch": "F1"},
                         {"cmd": "sketch.clean_up", "sketch": "F1", "merge_regions": true, "fit": true}]
        }),
        // Airfoils drawn from their values (mitcad#6184).
        "sketch.airfoil" => {
            let mut properties = airfoil_fields();
            properties["sketch"] = sketch();
            json!({
                "description": "Airfoil: a NACA airfoil section (four-digit, five-digit, modified four-digit, 6-series or 6A-series), or the section of an airfoil file given by its text (profile {type: file, text}), drawn from its values and kept as one object of the sketch. Give designation (NACA 2412, 23012, 0012-64, 63-212, 63A210) or profile, or both (profile's values win). Every value becomes a parameter of the sketch, a number too: it can be renamed, take an expression and be used by one elsewhere. The curves follow the values before every solve and keep their ids: upper and lower surface (splines from the leading edge), the trailing edge's line (none when sharp), the chord (construction), the pivot and the quarter chord (points). They close one region. Refused in words, nothing made: a code or value out of range, an unknown parameter, a wrong unit, a cycle, a section that crosses itself. Result: the editing commands' fields, made (the curves), airfoil {id (k<n>), upper, lower, trailing_edge, chord, leading_edge, upper_end, lower_end, chord_end, pivot, quarter_chord, deviation (mm)}, and for a file's text file {name, points, deviation (a share of the chord), layout, warnings}. Insert Points (sketch.import_points) draws an airfoil file once, as ordinary geometry.",
                "properties": properties,
                "required": ["sketch"],
                "examples": [{"cmd": "sketch.airfoil", "sketch": "F1", "designation": "NACA 2412", "chord": 300},
                             {"cmd": "sketch.airfoil", "sketch": "F1", "designation": "0012", "chord": "Chord = 300 mm", "profile": {"thickness_ratio": "Thickness = 12 %"}, "incidence_angle": "3 deg", "pivot_ratio": "25 %", "trailing_edge": {"type": "sharp"}},
                             {"cmd": "sketch.airfoil", "sketch": "F1", "designation": "NACA 63A210", "chord": 300, "profile": {"design_lift_coefficient": "Lift = 0.25"}},
                             {"cmd": "sketch.airfoil", "sketch": "F1", "chord": "Chord = 300 mm", "profile": {"type": "file", "text": "ROOT SECTION\n1.0000 0.0010\n0.7500 0.0540\n0.5000 0.0890\n0.2500 0.1000\n0.1000 0.0780\n0.0250 0.0410\n0.0000 0.0000\n0.0250 -0.0300\n0.1000 -0.0440\n0.2500 -0.0490\n0.5000 -0.0400\n0.7500 -0.0220\n1.0000 -0.0010\n"}}]
            })
        }
        "sketch.edit_airfoil" => {
            let mut properties = airfoil_fields();
            properties["sketch"] = sketch();
            properties["airfoil"] = id("The airfoil (k<n>, the sketch query's airfoils)");
            properties["replace_formulas"] = flag(
                false,
                "The designation's numbers, or with another profile type alone the numbers the formulas give now, in place of formulas; without it they stay and the result's kept names those of another value",
            );
            json!({
                "description": "Edit Airfoil: changes the values given, the others stay. Each value keeps its parameter with its name and what uses it, and every curve and point its id, so constraints, dimensions, profiles and features that use them stay. Only a trailing edge that becomes sharp loses its line and the lower surface's own end, with the constraints and dimensions on them. An airfoil file's text in profile replaces the section alone: the trailing edge and the placement keep their parameters. A designation or a profile type of another family changes the family: values both have keep their parameters and formulas, and the others take the family's first ones. Refused as sketch.airfoil refuses, the airfoil unchanged. Result: the editing commands' fields, airfoil and file (as sketch.airfoil's), kept (formulas a designation left: field, formula, value, text, preset, preset_text), dropped (formulas of values that the new family or a file does not have, also with replace_formulas: field, formula).",
                "properties": properties,
                "required": ["sketch", "airfoil"],
                "examples": [{"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": "k7", "designation": "NACA 0015"},
                             {"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": "k7", "chord": 400, "trailing_edge": {"type": "custom", "thickness": 1}},
                             {"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": "k7", "profile": {"type": "naca_six_series", "series": "64"}}]
            })
        }
        _ => return None,
    };
    Some(spec)
}

/// A share of an airfoil's chord (mitcad#6184).
fn ratio(description: &str) -> Value {
    json!({
        "type": ["number", "string"],
        "description": format!("{description}: a share of the chord (0.12, \"12 %\"), a parameter's name or an expression")
    })
}

/// A plain number of an airfoil's profile (mitcad#6187).
fn number_input(description: &str) -> Value {
    json!({
        "type": ["number", "string"],
        "description": format!("{description}: a number, a parameter's name or an expression")
    })
}

/// The fields `sketch.airfoil` and `sketch.edit_airfoil` share
/// (mitcad#6184).
fn airfoil_fields() -> Value {
    json!({
        "designation": text("A NACA code with its leading zeros, letter and hyphen: 2412, 0012, 23012, 23112 (reflexed), 0012-64, 63-212, 65-415 a=0.5, 63A210; sets the profile's family and values"),
        "profile": {"type": "object", "description": "The profile's values, shares of the chord: 0.12, \"12 %\", a parameter's name or an expression. An edit takes only those that change", "properties": {
            "type": choice(&["naca_four_digit", "naca_five_digit", "naca_four_digit_modified", "naca_six_series", "naca_six_a_series", "file"], "The family of profiles, each with values of its own, or file: the section of an airfoil file, kept in the design"),
            "camber_ratio": ratio("Four-digit and modified: the greatest camber, 0 to 0.5; 0 is symmetric"),
            "camber_position_ratio": ratio("Four-digit, modified and five-digit: where the greatest camber is from the leading edge, 0.01 to 0.99, five-digit 0.05 to 0.25, reflexed 0.1 to 0.25; of no meaning without camber"),
            "thickness_ratio": ratio("Every family: the greatest thickness, 0.001 to 1, 6-series and 6A-series 0.01 to 0.3"),
            // The other NACA families (mitcad#6187).
            "design_lift_coefficient": number_input("Five-digit, 6-series and 6A-series: the lift coefficient the mean line is designed for, 0 to 2; 0 is symmetric"),
            "reflexed": flag(false, "Five-digit: the mean line turned up at the rear, for no pitching moment"),
            "leading_edge_index": number_input("Modified: the leading edge's roundness, 0.1 to 10; 6 is the four-digit profile's, less is sharper"),
            "thickness_position_ratio": ratio("Modified: where the profile is thickest, 0.2 to 0.6"),
            "series": choice(&["63", "64", "65", "66", "63A", "64A", "65A"], "6-series (63 to 66) and 6A-series (63A to 65A): the family of thickness forms"),
            "uniform_load_ratio": ratio("6-series: how far back the mean line's load is even (a), 0 to 0.99, or 1"),
            // An airfoil file's section (mitcad#6186).
            "text": text("file: the text of the airfoil file (.dat, .txt, .csv), x and y on a line, x from 0 to 1, in the Selig or the Lednicer layout; no file is read later"),
            "name": text("file: what to call it instead of the file's first line")
        }},
        "trailing_edge": {"type": "object", "description": "standard (the default): as the profile's definition gives it, closed by a line; sharp: the surfaces meet in a point; custom: thickness, whatever the chord is", "properties": {
            "type": choice(&["standard", "sharp", "custom"], "How the section ends"),
            "thickness": value_input("custom: the trailing edge's thickness, a length")
        }, "required": ["type"]},
        "chord": value_input("The chord length (100 mm for a new airfoil)"),
        "incidence_angle": value_input("The incidence about the pivot (0); a positive one raises the leading edge"),
        "pivot_ratio": ratio("The point of the chord that lies at x and y and that the incidence turns about: 0 (the default) the leading edge, 0.25 the quarter chord, 1 the trailing edge"),
        "x": value_input("The pivot's x in the sketch (0)"),
        "y": value_input("The pivot's y in the sketch (0)")
    })
}

/// A 3D sketch command's schema (fields without `cmd`).
fn spatial(name: &str) -> Option<Value> {
    let spec = match name {
        "sketch3d.create" => json!({
            "description": "Adds a 3D sketch at the timeline marker. Result: uid, name.",
            "properties": {
                "support": {"type": ["string", "object"], "description": "What its frame follows: xy (the default), xz, yz, a construction plane \"F5\" or a planar face {\"face\", \"body\"}"},
                "name": text("Its name; default the next 3DSketch<n>")
            },
            "required": [],
            "examples": [{"cmd": "sketch3d.create"}, {"cmd": "sketch3d.create", "support": "xz", "name": "Route"}]
        }),
        "sketch3d.add_point" => json!({
            "description": "A new point. Result: made.",
            "properties": {
                "sketch": sketch3d(),
                "at": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": ["number", "string"]}, "description": format!("Where: [x, y, z]; {EXPRESSIONS}")},
                "source": source("Attached to a source point, or put on a source curve or face"),
                "fixed": flag(false, "Fixed where it is"),
                "unlink_if_moved": flag(false, "While the sketch is edited: a source that a later feature (a joint) moves relative to the sketch's component is left out and the point stays where it is given, instead of refused; notes say so")
            },
            "required": ["sketch", "at"],
            "examples": [{"cmd": "sketch3d.add_point", "sketch": "F1", "at": ["w", 0, "h"]}]
        }),
        "sketch3d.add_line" => json!({
            "description": "A line. Result: made, start, end; with an extension through, the points at start and end.",
            "properties": {
                "sketch": sketch3d(),
                "start": point3("Its start"),
                "end": point3("Its end"),
                "construction": flag(false, "A construction line"),
                "axis": axis3("Kept along this frame axis"),
                "sense": sense("Along the axis from start to end"),
                "length": value_input("A driving true length"),
                "offsets": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": ["number", "string", "null"]}, "description": "Driving signed offsets from start to end along X, Y and Z; null leaves one free"},
                "start_source": source("Attaches the start"),
                "end_source": source("Attaches the end"),
                "frame": object("A rotated placement plane {\"x\", \"normal\"}: axis and offsets along its axes"),
                "start_extension": value_input("How far the line runs on past start, which then lies on it; zero or more"),
                "end_extension": value_input("How far the line runs on past end"),
                "unlink_if_moved": flag(false, "While the sketch is edited: a source that a later feature (a joint) moves relative to the sketch's component is left out and the point stays where it is given, instead of refused; notes say so")
            },
            "required": ["sketch", "start", "end"],
            "examples": [{"cmd": "sketch3d.add_line", "sketch": "F1", "start": [0, 0, 0], "end": [40, 0, 0], "axis": "x", "length": "w", "start_source": "origin"}]
        }),
        "sketch3d.add_arc" => json!({
            "description": "An arc, counter-clockwise about its normal. Result: made, center, start, end.",
            "properties": {
                "sketch": sketch3d(),
                "mode": choice(&["three_point", "center", "tangent"], "three_point (through), center (center, normal or normal_axis) or tangent (from)"),
                "start": point3("Its start"),
                "end": point3("Its end"),
                "through": position3("three_point: a place it passes (no point is made there)"),
                "center": point3("center: its center"),
                "normal": position3("center: its normal"),
                "from": id("tangent: the curve whose end start is (c<n>)"),
                "construction": flag(false, "A construction arc"),
                "normal_axis": axis3("Keep Plane: the normal along this frame axis"),
                "normal_sense": sense("The normal's sense"),
                "radius": value_input("A driving radius"),
                "arc_length": value_input("A driving arc length"),
                "start_source": source("Attaches the start"),
                "end_source": source("Attaches the end"),
                "unlink_if_moved": flag(false, "While the sketch is edited: a source that a later feature (a joint) moves relative to the sketch's component is left out and the point stays where it is given, instead of refused; notes say so")
            },
            "required": ["sketch", "mode", "start", "end"],
            "examples": [{"cmd": "sketch3d.add_arc", "sketch": "F1", "mode": "three_point", "start": [0, 0, 0], "through": [5, 5, 0], "end": [10, 0, 0]}]
        }),
        "sketch3d.add_circle" => json!({
            "description": "A circle with a driving radius dimension.",
            "properties": {
                "sketch": sketch3d(),
                "center": point3("Its center"),
                "radius": value_input("Its radius (with diameter: its diameter)"),
                "normal": position3("Its normal"),
                "normal_axis": axis3("Its normal kept along this frame axis"),
                "normal_sense": sense("The normal's sense"),
                "plane": plane3(),
                "through": ids("Existing points held on it (p<n>)"),
                "dimension": flag(true, "A driving radius dimension; false: radius is a number that only starts the solve"),
                "diameter": flag(false, "The dimension and radius a diameter"),
                "construction": flag(false, "A construction circle")
            },
            "required": ["sketch", "center", "radius"],
            "examples": [{"cmd": "sketch3d.add_circle", "sketch": "F1", "center": [0, 0, "h"], "radius": 5, "normal_axis": "z"}]
        }),
        "sketch3d.add_spline" => json!({
            "description": "A spline through its points, or with degree by its control points. Result: made, spline_points.",
            "properties": {
                "sketch": sketch3d(),
                "points": {"type": "array", "minItems": 2, "items": point3("A point"), "description": "Its points in order"},
                "degree": {"type": "integer", "minimum": 1, "description": "A B-spline by these control points; left out: a cubic through them"},
                "closed": flag(false, "Fit points only: periodic through the first point"),
                "ends": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "string", "enum": ["natural", "free"]}, "description": "An open fit-point spline's end conditions [start, end]"},
                "construction": flag(false, "A construction spline")
            },
            "required": ["sketch", "points"],
            "examples": [{"cmd": "sketch3d.add_spline", "sketch": "F1", "points": [[0, 0, 0], [10, 5, 2], [20, 0, "h"]]}]
        }),
        "sketch3d.add_constraint" => json!({
            "description": "Adds a relation. Result: made.",
            "properties": {
                "sketch": sketch3d(),
                "constraint": {"type": "object", "properties": {"type": {"type": "string"}}, "required": ["type"], "description": "A relation as in the definition, without id: coincident, fix, attach, align, point_on, midpoint, tangent, equal, normal_align, on_sketch_plane, parallel, perpendicular, symmetric, concentric, curvature, on_plane; model_reference {\"command\": \"sketch3d.add_constraint\"} gives their fields"}
            },
            "required": ["sketch", "constraint"],
            "examples": [{"cmd": "sketch3d.add_constraint", "sketch": "F1", "constraint": {"type": "coincident", "a": "p1", "b": "p4"}}]
        }),
        "sketch3d.add_dimension" => json!({
            "description": "Adds a dimension, driving or driven. Result: made.",
            "properties": {
                "sketch": sketch3d(),
                "dimension": {"type": "object", "properties": {"type": {"type": "string", "enum": SPATIAL_DIMENSIONS}}, "required": ["type"], "description": "What it measures, as in the definition without id and value"},
                "value": value_input("Its value; left out: what it measures now"),
                "driven": flag(false, "Only measures (takes no value)")
            },
            "required": ["sketch", "dimension"],
            "examples": [{"cmd": "sketch3d.add_dimension", "sketch": "F1", "dimension": {"type": "length", "line": "c3"}, "value": 40}]
        }),
        "sketch3d.set_dimension" => json!({
            "description": "Changes a dimension's value; a driven one becomes driving.",
            "properties": {"sketch": sketch3d(), "dimension": id("The dimension (k<n>)"), "value": value_input("Its value")},
            "required": ["sketch", "dimension", "value"],
            "examples": [{"cmd": "sketch3d.set_dimension", "sketch": "F1", "dimension": "k3", "value": "w"}]
        }),
        "sketch3d.set_driven" => json!({
            "description": "Makes a dimension driven or driving.",
            "properties": {"sketch": sketch3d(), "dimension": id("The dimension (k<n>)"), "driven": flag(true, "Driven (true) or driving")},
            "required": ["sketch", "dimension"],
            "examples": [{"cmd": "sketch3d.set_driven", "sketch": "F1", "dimension": "k3"}]
        }),
        "sketch3d.set_construction" => json!({
            "description": "Makes curves construction curves or ordinary ones.",
            "properties": {"sketch": sketch3d(), "curves": ids("The curves (c<n>)"), "construction": flag(true, "Construction")},
            "required": ["sketch", "curves"],
            "examples": [{"cmd": "sketch3d.set_construction", "sketch": "F1", "curves": ["c3"]}]
        }),
        "sketch3d.fix" => json!({
            "description": "Fixes points where they are, or removes their Fix.",
            "properties": {"sketch": sketch3d(), "points": ids("The points (p<n>)"), "fixed": flag(true, "Fixed")},
            "required": ["sketch", "points"],
            "examples": [{"cmd": "sketch3d.fix", "sketch": "F1", "points": ["p1"]}]
        }),
        "sketch3d.detach" => json!({
            "description": "Removes points' attachments and their relations with reference curves.",
            "properties": {"sketch": sketch3d(), "points": ids("The points (p<n>)")},
            "required": ["sketch", "points"],
            "examples": [{"cmd": "sketch3d.detach", "sketch": "F1", "points": ["p1"]}]
        }),
        "sketch3d.attach" => json!({
            "description": "Attaches a point to a source point, or puts it on a source curve or face.",
            "properties": {
                "sketch": sketch3d(),
                "point": id("The point (p<n>)"),
                "source": source("The source"),
                "projected": flag(false, "The source projected onto the sketch's plane instead of in true 3D"),
                "unlink_if_moved": flag(false, "While the sketch is edited: a source that a later feature (a joint) moves relative to the sketch's component is left out and the point stays where it is given, instead of refused; notes say so")
            },
            "required": ["sketch", "point", "source"],
            "examples": [{"cmd": "sketch3d.attach", "sketch": "F1", "point": "p1", "source": "origin"}]
        }),
        "sketch3d.include" => json!({
            "description": "Makes (or reuses) a source curve's reference curve.",
            "properties": {"sketch": sketch3d(), "source": source("The source curve"), "projected": flag(false, "Projected onto the sketch's plane")},
            "required": ["sketch", "source"],
            "examples": [{"cmd": "sketch3d.include", "sketch": "F2", "source": {"sketch": "F1", "curve": "c3"}}]
        }),
        "sketch3d.replace_reference" => json!({
            "description": "Points an attachment or a reference curve at another source of its kind.",
            "properties": {"sketch": sketch3d(), "item": id("An attachment (k<n>) or a reference curve (c<n>)"), "source": source("The new source")},
            "required": ["sketch", "item", "source"],
            "examples": [{"cmd": "sketch3d.replace_reference", "sketch": "F2", "item": "k3", "source": "origin"}]
        }),
        "sketch3d.release_from_plane" => json!({
            "description": "Takes points out of the On Sketch Plane relation.",
            "properties": {"sketch": sketch3d(), "points": ids("The points (p<n>)")},
            "required": ["sketch", "points"],
            "examples": [{"cmd": "sketch3d.release_from_plane", "sketch": "F1", "points": ["p2"]}]
        }),
        "sketch3d.release_plane" => json!({
            "description": "Frees plane-bound arcs' and circles' normals.",
            "properties": {"sketch": sketch3d(), "curves": ids("The curves (c<n>)")},
            "required": ["sketch", "curves"],
            "examples": [{"cmd": "sketch3d.release_plane", "sketch": "F1", "curves": ["c4"]}]
        }),
        "sketch3d.remove" => json!({
            "description": "Removes relations, dimensions, curves and points.",
            "properties": {"sketch": sketch3d(), "items": ids("p<n>, c<n>, k<n>"), "dependents": flag(false, "Also what uses a listed point")},
            "required": ["sketch", "items"],
            "examples": [{"cmd": "sketch3d.remove", "sketch": "F1", "items": ["c3"]}]
        }),
        "sketch3d.drag" => json!({
            "description": "Pulls points and spline end tangents toward targets as far as the relations allow.",
            "properties": {
                "sketch": sketch3d(),
                "points": {"type": "array", "items": {"type": "object", "properties": {"point": id("p<n>"), "to": position3("Its target")}, "required": ["point", "to"], "additionalProperties": false}, "description": "Points and their targets"},
                "tangents": {"type": "array", "items": {"type": "object", "properties": {"curve": id("An open fit-point spline (c<n>)"), "end": choice(&["start", "end"], "Which end"), "to": position3("The wanted end tangent")}, "required": ["curve", "end", "to"], "additionalProperties": false}, "description": "End tangents and their targets"},
                "preview": flag(false, "Only say where they would go")
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch3d.drag", "sketch": "F1", "points": [{"point": "p2", "to": [12, 0, 3]}]}]
        }),
        "sketch3d.convert" => json!({
            "description": "Turns a planar sketch into a 3D sketch in place.",
            "properties": {"sketch": feature_uid("The planar sketch")},
            "required": ["sketch"],
            "examples": [{"cmd": "sketch3d.convert", "sketch": "F1"}]
        }),
        "sketch3d.convert_to_2d" => json!({
            "description": "Turns a 3D sketch whose geometry lies in its plane back into a planar sketch.",
            "properties": {"sketch": sketch3d()},
            "required": ["sketch"],
            "examples": [{"cmd": "sketch3d.convert_to_2d", "sketch": "F1"}]
        }),
        "sketch3d.fillet" => json!({
            "description": "Rounds corners between lines.",
            "properties": {
                "sketch": sketch3d(),
                "a": id("A line of the corner (c<n>)"),
                "b": id("The other line"),
                "points": ids("Corners: points where two ordinary lines end"),
                "radius": value_input("The radius")
            },
            "required": ["sketch", "radius"],
            "examples": [{"cmd": "sketch3d.fillet", "sketch": "F1", "points": ["p2"], "radius": 5}]
        }),
        "sketch3d.add_ellipse" => json!({
            "description": "A plane-bound ellipse.",
            "properties": {
                "sketch": sketch3d(),
                "center": point3("Its center"),
                "major": point3("The end of its major axis"),
                "minor_radius": number("Where the solve starts the minor radius, mm"),
                "plane": plane3(),
                "major_value": value_input("A driving major radius"),
                "minor_value": value_input("A driving minor radius"),
                "construction": flag(false, "A construction ellipse")
            },
            "required": ["sketch", "center", "major", "minor_radius", "plane"],
            "examples": [{"cmd": "sketch3d.add_ellipse", "sketch": "F1", "center": [0, 0, 0], "major": [20, 0, 0], "minor_radius": 10, "plane": "xy"}]
        }),
        "sketch3d.add_rectangle" => json!({
            "description": "A plane-bound rectangle. Result: made, corners, center, construction, relations.",
            "properties": {
                "sketch": sketch3d(),
                "mode": choice(&["two_point", "center", "three_point"], "two_point (a, b), center (center, corner) or three_point (a, b, c)"),
                "a": point3("A corner"),
                "b": point3("A corner"),
                "c": position3("three_point: a place on the opposite side"),
                "center": point3("center: the center"),
                "corner": point3("center: a corner"),
                "plane": plane3(),
                "width": value_input("A driving length of the first side"),
                "height": value_input("A driving length of the second side"),
                "construction": flag(false, "Construction lines")
            },
            "required": ["sketch", "mode", "plane"],
            "examples": [{"cmd": "sketch3d.add_rectangle", "sketch": "F1", "mode": "two_point", "a": [0, 0, "h"], "b": [20, 10, "h"], "plane": "xy"}]
        }),
        "sketch3d.add_polygon" => json!({
            "description": "A plane-bound regular polygon.",
            "properties": {
                "sketch": sketch3d(),
                "center": point3("Its center"),
                "vertex": point3("Its first corner (inscribed), or a side's middle (circumscribed: a place of numbers)"),
                "sides": {"type": "integer", "minimum": 3, "description": "Its number of sides"},
                "inscribed": flag(true, "Inscribed or circumscribed"),
                "plane": plane3(),
                "radius": value_input("A driving radius of its construction circle"),
                "construction": flag(false, "Construction lines")
            },
            "required": ["sketch", "center", "vertex", "sides", "plane"],
            "examples": [{"cmd": "sketch3d.add_polygon", "sketch": "F1", "center": [0, 0, 0], "vertex": [10, 0, 0], "sides": 6, "plane": "xy"}]
        }),
        "sketch3d.add_text" => json!({
            "description": "A plane-bound text.",
            "properties": {
                "sketch": sketch3d(),
                "text": text("The text"),
                "at": position3("Its anchor (a text has no point there)"),
                "plane": plane3(),
                "height": number("Its height, mm"),
                "frame": position3("The frame's opposite corner: a text in a frame"),
                "angle": number("Its angle, radians"),
                "font": text("An installed font's family"),
                "bold": flag(false, "Bold"),
                "italic": flag(false, "Italic"),
                "align": choice(&["left", "center", "right"], "Horizontal alignment"),
                "valign": choice(&["baseline", "bottom", "middle", "top"], "Vertical alignment")
            },
            "required": ["sketch", "text", "at", "plane", "height"],
            "examples": [{"cmd": "sketch3d.add_text", "sketch": "F1", "text": "A", "at": [0, 0, 0], "plane": "xy", "height": 5}]
        }),
        "sketch3d.paste" => json!({
            "description": "Pastes copied sketch geometry (a sketch_fragment answer's fragment, of a 3D or a planar sketch).",
            "properties": {
                "sketch": sketch3d(),
                "fragment": object("The fragment"),
                "at": position3("Where the copy's base point goes"),
                "plane": choice(&["xy", "yz", "zx"], "The frame plane a planar copy lies on, through at")
            },
            "required": ["sketch", "fragment"],
            "examples": [{"cmd": "sketch3d.paste", "sketch": "F1", "fragment": {"version": 1, "base": [0, 0], "entities": []}, "at": [0, 0, 10]}]
        }),
        // Mirror and patterns (mitcad#4707).
        "sketch3d.mirror" => json!({
            "description": "Mirrored copies of points and curves across a plane, bound to their originals.",
            "properties": {
                "sketch": sketch3d(),
                "entities": ids("p<n>, c<n>: points and lines, arcs, circles and splines"),
                "plane": pattern_ref("The mirror plane; the sketch's YZ plane when left out")
            },
            "required": ["sketch", "entities"],
            "examples": [{"cmd": "sketch3d.mirror", "sketch": "F1", "entities": ["c1"], "plane": {"frame": "x"}}]
        }),
        "sketch3d.rectangular_pattern" => json!({
            "description": "Copies of points and curves along one to three directions, bound to their originals.",
            "properties": {
                "sketch": sketch3d(),
                "entities": ids("p<n>, c<n>: points and lines, arcs, circles and splines"),
                "directions": pattern_directions()
            },
            "required": ["sketch", "entities", "directions"],
            "examples": [{"cmd": "sketch3d.rectangular_pattern", "sketch": "F1", "entities": ["c1"], "directions": [{"along": {"reference": "z"}, "count": 3, "distance": "10 mm"}]}]
        }),
        "sketch3d.circular_pattern" => json!({
            "description": "Copies of points and curves about an axis and a second one, bound to their originals.",
            "properties": {
                "sketch": sketch3d(),
                "entities": ids("p<n>, c<n>: points and lines, arcs, circles and splines"),
                "axes": pattern_axes()
            },
            "required": ["sketch", "entities", "axes"],
            "examples": [{"cmd": "sketch3d.circular_pattern", "sketch": "F1", "entities": ["c1"], "axes": [{"axis": {"frame": "z"}, "count": 4, "angle": "360 deg"}]}]
        }),
        "sketch3d.edit_pattern" => json!({
            "description": "Changes a Mirror's plane, or a pattern's directions or axes, counts and values; what is left out stays.",
            "properties": {
                "sketch": sketch3d(),
                "pattern": id("The Mirror or pattern (k<n>)"),
                "plane": pattern_ref("A Mirror's new plane"),
                "directions": pattern_directions(),
                "axes": pattern_axes()
            },
            "required": ["sketch", "pattern"],
            "examples": [{"cmd": "sketch3d.edit_pattern", "sketch": "F1", "pattern": "k3", "directions": [{"count": 4}]}]
        }),
        // Move/Copy (mitcad#6144).
        "sketch3d.move" => json!({
            "description": "Moves, turns or copies points and curves once, rigidly; the relations are kept. Give by, from and to, or rotate. Result: made (the copies), held (what stopped the move short).",
            "properties": {
                "sketch": sketch3d(),
                "entities": ids("p<n>, c<n>: points and lines, arcs, circles and splines; a curve's points go with it"),
                "by": position3("The offset in mm; a move is read once and cannot follow parameters"),
                "from": point_once3("Point to Point: from"),
                "to": point_once3("Point to Point: to"),
                "rotate": {"type": "object", "description": "A right-handed turn about an axis, read before the move", "properties": {
                    "axis": pattern_ref("The axis, also a straight line of this sketch that is not among the entities; the sketch's Z axis when left out"),
                    "angle": number("Radians")
                }, "required": ["angle"], "additionalProperties": false},
                "copy": flag(false, "Copies instead of moving, with the relations among the copied entities")
            },
            "required": ["sketch", "entities"],
            "examples": [{"cmd": "sketch3d.move", "sketch": "F1", "entities": ["c1", "c2"], "by": [0, 0, 10]},
                         {"cmd": "sketch3d.move", "sketch": "F1", "entities": ["c1"], "rotate": {"axis": {"reference": {"sketch": "F1", "curve": "c2"}}, "angle": 1.5}, "copy": true}]
        }),
        // Trim, Extend, Break and Offset (mitcad#6979).
        "sketch3d.trim" => json!({
            "description": "Removes a piece of a curve up to where the sketch's other curves cross it in space or points lie on it on either side; a curve nothing cuts is deleted. The first piece left keeps the curve's id, so features that use it keep working. Give curve and at, or pieces. Result: trimmed [{pieces, ends}] per pick.",
            "properties": {
                "sketch": sketch3d(),
                "curve": text("c<n>: a line, arc, circle, ellipse or spline of the sketch"),
                "at": position3("A place on or near the piece to remove"),
                "pieces": {"type": "array", "description": "Several pieces in one undo step, one after another", "items": {"type": "object", "properties": {
                    "curve": text("c<n>"),
                    "at": position3("A place on or near the piece to remove")
                }, "required": ["curve", "at"], "additionalProperties": false}},
                "preview": flag(false, "Only the pieces that would go, as paths of points; nothing changes")
            },
            "required": ["sketch"],
            "examples": [{"cmd": "sketch3d.trim", "sketch": "F1", "curve": "c3", "at": [10, 0, 5]}]
        }),
        "sketch3d.extend" => json!({
            "description": "Extends an open curve at its end nearest to at: a line along its line, an arc along its circle, a spline straight along its end's tangent; to the next curve of the sketch, or to a plane or face, which then holds the new end. Result: extended, end, reached.",
            "properties": {
                "sketch": sketch3d(),
                "curve": text("c<n>: a line, an arc or an open spline of the sketch"),
                "at": position3("A place nearest to the end to extend"),
                "to": {"type": "object", "description": "{\"construction\": \"F3\"} (a construction plane), {\"face\": {\"body\": \"F2.b0\", \"face\": \"F2:top\"}} (with occurrence for another component's), {\"sketch\": \"F4\"} (another sketch's plane) or {\"frame\": \"x\"|\"y\"|\"z\"} (the sketch's plane square to the axis); the next curve of the sketch when left out"},
                "preview": flag(false, "Only what would be added, as a path of points; nothing changes")
            },
            "required": ["sketch", "curve", "at"],
            "examples": [{"cmd": "sketch3d.extend", "sketch": "F1", "curve": "c1", "at": [0, 0, 20], "to": {"construction": "F2"}}]
        }),
        "sketch3d.break" => json!({
            "description": "Splits a curve into pieces that all stay: at the crossings and points on either side of at, or at one place. The first piece keeps the curve's id; paths and curve lists of later features that name it take the others. Result: pieces, ends.",
            "properties": {
                "sketch": sketch3d(),
                "curve": text("c<n>: a line, arc, circle, ellipse or spline of the sketch"),
                "at": {"description": "A place [x, y, z] in mm on the curve, or a point that lies on it (p<n>), where it is then split"},
                "mode": {"type": "string", "enum": ["crossings", "point"], "default": "crossings", "description": "With a place: at the crossings on either side of it, or at the curve's point there"},
                "preview": flag(false, "Only the places it would be split at; nothing changes")
            },
            "required": ["sketch", "curve", "at"],
            "examples": [{"cmd": "sketch3d.break", "sketch": "F1", "curve": "c1", "at": [5, 0, 0], "mode": "point"}]
        }),
        "sketch3d.offset" => json!({
            "description": "Copies a chain that lies in one plane aside in that plane, as plain curves; a chain in no one plane is refused. Result: made, normal (the plane's).",
            "properties": {
                "sketch": sketch3d(),
                "curves": ids("c<n>: curves joined end to end, or one closed curve"),
                "distance": value_input("Above zero to the right of the chain seen against the plane's normal, out of a circle or an ellipse, or to the side of toward; read once"),
                "toward": position3("A place on the side the copy goes to with a distance above zero, whichever way the chain runs"),
                "corners": {"type": "string", "enum": ["sharp", "round"], "default": "sharp", "description": "The outer corners"},
                "preview": flag(false, "Only the curves it would make, as paths of points; nothing changes")
            },
            "required": ["sketch", "curves", "distance"],
            "examples": [{"cmd": "sketch3d.offset", "sketch": "F1", "curves": ["c1", "c2"], "distance": 5}]
        }),
        _ => return None,
    };
    Some(spec)
}

/// The form on a drawing sketch (mitcad#6233) added to the schema of a
/// command that takes it: `drawing_sketch` in place of `sketch`, one of the
/// two given.
fn with_drawing_sketch(mut spec: Value) -> Value {
    spec["properties"]["sketch"] = feature_uid(
        "The sketch (a planar sketch's uid); give either sketch or drawing_sketch, not both",
    );
    spec["properties"]["drawing_sketch"] = json!({
        "type": "object",
        "description": "In place of sketch: a sketch under a drawing view, which the command edits as it edits a design sketch, in the sketch's own coordinates (true size, mm), changing nothing of the design; give either sketch or drawing_sketch, not both",
        "properties": {
            "drawing": text("The drawing by uid or name"),
            "view": {"type": "integer", "minimum": 1, "description": "The view's number on the drawing"},
            "sketch": {"type": "integer", "minimum": 1, "description": "The sketch's number in the view (the add_drawing_sketch result's sketch)"}
        },
        "required": ["drawing", "view", "sketch"],
        "additionalProperties": false
    });
    if let Some(required) = spec["required"].as_array_mut() {
        required.retain(|field| field != "sketch");
    }
    spec["oneOf"] = json!([{"required": ["sketch"]}, {"required": ["drawing_sketch"]}]);
    spec
}

/// A sketch command's schema as [`super`] writes its own.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = planar(name).or_else(|| spatial(name))?;
    Some(if DRAWING_SKETCH_COMMANDS.contains(&name) {
        with_drawing_sketch(spec)
    } else {
        spec
    })
}
