// SPDX-License-Identifier: MIT
//! The JSON Schemas of the document's own commands (mitcad#1918): the
//! timeline, parameters, bodies and the view's display state, named views,
//! timeline groups, analyses, Flat Patterns, the Center of Mass marker, a
//! body's print bed face and folder, and a flange's profile sketch, written
//! from their fields in `core/model-api/src/lib.rs` (`Command`) and the
//! types they read (`core/model/src/document/analyses.rs`, `display.rs`,
//! `sheet/flat.rs`) as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API like the others.

use serde_json::{Value, json};

use super::{choice, feature_uid, flag, id, text};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "reorder_feature",
    "rename_body",
    "set_marker",
    "set_units",
    "rename_parameter",
    "remove_parameter_name",
    "delete_parameter",
    "recompute",
    "set_body_visible",
    "merge_undo",
    "set_feature_visible",
    "set_datum_display_size",
    "set_datum_display_offset",
    "set_datum_screen_size",
    "acknowledge_warnings",
    "add_named_view",
    "delete_named_view",
    "rename_named_view",
    "set_origin_visible",
    "set_isolation",
    "add_center_of_mass",
    "set_center_of_mass_visible",
    "delete_center_of_mass",
    "set_view_show",
    "set_folder_visible",
    "set_sketch_dimensions_shown",
    "set_body_transparent",
    "group_features",
    "ungroup",
    "rename_group",
    "add_analysis",
    "edit_analysis",
    "set_analysis_visible",
    "rename_analysis",
    "delete_analysis",
    // (mitcad#7237)
    "duplicate_analysis",
    "set_flat_pattern",
    "remove_flat_pattern",
    "set_print_bed_face",
    "sheet_flange_profile",
    "set_body_folder",
    "add_flat_pack",
    "add_standard_box",
    "edit_standard_box",
    "add_glue_flap",
    // Sketch blocks (mitcad#2110).
    "add_sketch_block",
    "rename_sketch_block",
    "remove_sketch_block",
    "edit_sketch_block",
    "finish_sketch_block",
    // Selection sets (mitcad#2192).
    "add_selection_set",
    "set_selection_set_members",
    "rename_selection_set",
    "delete_selection_set",
    // A body's print orientation (mitcad#2910).
    "set_print_orientation",
    // The order a sheet's bends are made in (mitcad#3124).
    "set_bend_order",
    // A Reference Faces' or Reference Edges' link to its sources
    // (mitcad#3200).
    "detach_reference",
    "link_reference",
    // A body's or a sketch's row's Selectable (mitcad#3244).
    "set_selectable",
    // A body's own grain direction (mitcad#4366).
    "set_body_grain",
    // The eye of a joint's row (mitcad#4351).
    "set_joint_shown",
    // Display States (mitcad#5530).
    "add_display_state",
    "apply_display_state",
    "rename_display_state",
    "delete_display_state",
    // The eye of an occurrence's Origin folder (mitcad#6001), with
    // set_folder_visible's origins.
    "set_occurrence_origin_visible",
    // Design Instructions for AI assistants (mitcad#5776).
    "set_design_instructions",
    // Overlaps accepted as meant (mitcad#7242).
    "accept_overlap",
    "edit_accepted_overlap",
    "remove_accepted_overlap",
];

/// One body of an overlap (mitcad#7242), as the interference query takes
/// and gives it.
fn overlap_body() -> Value {
    json!({"oneOf": [
        {"type": "string", "description": "A body uid (F2.b0): its component's only placement, or every placement with every"},
        {"type": "object", "description": "The body where that occurrence places it in the design",
         "properties": {"body": text("The body's uid"), "occurrence": text("The occurrence path from the root, by ids (O1/O4) or names")},
         "required": ["body"], "additionalProperties": false}
    ]})
}

fn overlap_limits() -> [Value; 2] {
    [
        json!({"type": "number", "minimum": 0, "description": "How much larger the overlap may get before the check tells it again, percent of the accepted volume (default 10)"}),
        json!({"type": "number", "minimum": 0, "description": "How much deeper it may get, mm (default 0.01)"}),
    ]
}

/// A selection set's member (mitcad#2192): a body, a feature, or an
/// occurrence alone.
fn set_member() -> Value {
    json!({
        "type": "object",
        "description": "A body (body: uid or name at the marker) or a feature (feature: uid or name; sketches, construction geometry and joints are features), with occurrence: the path from the root that places it when it is not in the root; or a component placed in the design (occurrence alone)",
        "properties": {
            "body": text("A body's uid (F2.b0) or name"),
            "feature": text("A feature's uid (F5) or name"),
            "occurrence": text("The occurrence path from the root, by uids (O1/O4) or names (Arm:1/Pin:2)")
        },
        "additionalProperties": false
    })
}

fn set_members(description: &str) -> Value {
    json!({"type": "array", "items": set_member(), "description": description})
}

/// The standard box styles (mitcad#1939).
const BOX_STYLES: &[&str] = &[
    "fefco_0201",
    "ecma_a20",
    "fefco_0203",
    "fefco_0206",
    "fefco_0421",
    "fefco_0426",
    "fefco_0427",
    "fefco_0470",
    "fefco_0471",
];

/// A length in mm, or null to take it away.
fn number_or_null(description: &str) -> Value {
    json!({"type": ["number", "null"], "description": description})
}

/// The options of add_standard_box (mitcad#1939).
fn standard_box_fields() -> Value {
    json!({
        "style": choice(BOX_STYLES, "fefco_0201 (a slotted box), ecma_a20 (a reverse tuck end carton), fefco_0203 (a full overlap slotted box), fefco_0206 (a slotted box with meeting end flaps and full overlap side flaps), or a folder with a hinged lid: fefco_0421 (double end walls, a tuck), fefco_0427 (double end walls, lid ears and a front flap with ears), fefco_0426 (a double front wall, corner flaps, lid ears and a front flap), fefco_0470 (end walls on the back wall with floor flaps, a tuck) or fefco_0471 (as 0470 with a front flap with ears)"),
        "length": {"type": "number", "description": "Inside length, mm"},
        "width": {"type": "number", "description": "Inside width, mm"},
        "height": {"type": "number", "description": "Inside height, mm"},
        "board": text("A board of the board profile (the sheet_process query's boards): its thickness, flute and crease deduction"),
        "thickness": {"type": "number", "description": "The board's thickness, mm (needed without a board)"},
        "deduction": {"type": "number", "description": "The measured deduction of a 90 degree crease, mm"},
        "radius": {"type": "number", "description": "The creases' inside radius, mm; an eighth of the thickness when left out"},
        "glue_flap": {"type": "number", "description": "The glue flap's width, mm; 30 when left out"},
        "tuck": {"type": "number", "description": "A tuck end's tuck depth, or a folder lid's tuck or front flap depth below the lid, mm"},
        "tabs": {"type": "integer", "minimum": 0, "maximum": 12, "description": "A folder's locking tabs on each turned over wall; the style's when left out (2; 3 for fefco_0426; 1 for fefco_0470 and fefco_0471)"},
        "flute": text("The board's flute"),
        "folded": flag(true, "Folded; false: the flat blank with its creases"),
        "component": flag(false, "In a new component of its own, activated: a part to save into a library")
    })
}

/// A body by its uid.
fn body(description: &str) -> Value {
    json!({"type": "string", "pattern": "^F(0|[1-9][0-9]*)\\.b(0|[1-9][0-9]*)$", "description": format!("{description} (its uid, F2.b0)")})
}

/// A model-space point or vector.
fn point3(description: &str) -> Value {
    json!({"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}, "description": description})
}

/// A geometric reference as features take them.
fn reference(description: &str) -> Value {
    json!({
        "type": ["string", "object"],
        "description": format!("{description}: an origin datum (\"xy\", \"xz\", \"yz\", \"x\", \"y\", \"z\"), a construction feature \"F5\", or an object such as {{\"body\", \"face\"}}, {{\"body\", \"edge\"}} or {{\"sketch\", \"curve\"}} (model_reference {{\"section\": \"References to geometry\"}})")
    })
}

/// A check of a print analysis: on or off and its setting.
fn check(setting: &str, setting_schema: Value, description: &str) -> Value {
    let mut properties = json!({"enabled": flag(true, "The check is made")});
    properties[setting] = setting_schema;
    json!({"type": "object", "properties": properties, "additionalProperties": false, "description": description})
}

/// An analysis' definition (`AnalysisDef`), by its `type`.
fn analysis_def() -> Value {
    let positive = |description: &str| json!({"type": "number", "exclusiveMinimum": 0, "description": description});
    let section = json!({
        "type": "object",
        "description": "The bodies cut at a plane: the side the section's normal points to is cut away",
        "properties": {
            "type": {"const": "section"},
            "plane": reference("The plane: an origin plane, a construction plane, a planar face or a fixed plane"),
            "occurrence": text("The plane's occurrence, a path from the root (O1/O4)"),
            "offset": json!({"type": "number", "default": 0, "description": "How far the section is from the plane along its normal, mm"}),
            "flip": flag(false, "The other side is cut away"),
            "angle": json!({"type": "number", "default": 0, "description": "How far the plane is turned about axis before the offset, radians, right-handed"}),
            "axis": reference("The line the plane turns about (a straight edge, a sketch line, a construction or origin axis); needed for an angle unless the plane is a face or an edge with an axis of its own"),
            "axis_occurrence": text("The axis' occurrence, a path from the root")
        },
        "required": ["type", "plane"],
        "additionalProperties": false
    });
    let print = json!({
        "type": "object",
        "description": "Where bodies will print badly and what they will take, printed with the bed face down (or along -Z without one)",
        "properties": {
            "type": {"const": "print"},
            "bodies": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The bodies (uids, F2.b0)"},
            "bed_face": json!({"type": "object", "description": "A planar face of one of the bodies on the bed, {\"body\", \"face\"}; it only sets the direction"}),
            "overhang": check("angle", json!({"type": "number", "minimum": 0, "maximum": 90, "default": 45, "description": "Faces steeper than this from the vertical, degrees"}), "Overhangs"),
            "thin_wall": check("minimum", positive("Walls thinner than this, mm (default 0.8)"), "Thin walls"),
            "min_gap": check("gap", json!({"type": ["number", "null"], "description": "Pairs of the bodies closer than this, mm, which fuse when printed in place; null: the parameter print_in_place_gap, else 0.3"}), "Narrow gaps between the bodies"),
            "estimate": json!({
                "type": "object",
                "description": "The print estimate",
                "properties": {
                    "enabled": flag(true, "The estimate is made"),
                    "material": {"type": ["string", "null"], "description": "A material by its id (pla) or name; null: each body's own, else PLA"},
                    "line_width": positive("mm (default 0.4)"),
                    "walls": {"type": "integer", "minimum": 0, "default": 2},
                    "layer_height": positive("mm (default 0.2)"),
                    "top_bottom_layers": {"type": "integer", "minimum": 0, "default": 4},
                    "infill": {"type": "number", "minimum": 0, "maximum": 1, "default": 0.15, "description": "A fraction"},
                    "filament_diameter": positive("mm (default 1.75)"),
                    "price_per_kg": {"type": ["number", "null"], "description": "Null: no cost"}
                },
                "additionalProperties": false
            })
        },
        "required": ["type", "bodies"],
        "additionalProperties": false
    });
    // Draft Analysis (mitcad#2166).
    let draft = json!({
        "type": "object",
        "description": "The bodies' faces by their draft from a pull direction: enough draft towards the pull, too little either way, enough the other way (the other mold half)",
        "properties": {
            "type": {"const": "draft"},
            "bodies": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The bodies (uids, F2.b0)"},
            "pull": json!({"type": ["string", "object", "null"], "description": "The pull direction: a plane's normal (an origin or construction plane, a planar face) or a line's direction (an origin or construction axis, a straight edge, a sketch line); null: the design's +Z (model_reference {\"section\": \"References to geometry\"})"}),
            "occurrence": text("The pull reference's occurrence, a path from the root (O1/O4)"),
            "flip": flag(false, "The pull direction reversed"),
            "angle": json!({"type": "number", "minimum": 0, "exclusiveMaximum": 90, "default": 1, "description": "The least draft a face needs, degrees"}),
            "refinement": json!({
                "description": "How finely curved faces are divided into the triangles that are classed (mitcad#6673): a preset as an export's, or a surface deviation (mm) and a normal deviation (radians), the one left out medium's",
                "default": "medium",
                "anyOf": [
                    {"enum": ["low", "medium", "high"]},
                    {
                        "type": "object",
                        "properties": {
                            "deviation": {"type": "number", "minimum": 0.0001, "maximum": 100, "description": "The largest distance between the triangles and the surface, mm"},
                            "angle": {"type": "number", "exclusiveMinimum": 0, "maximum": std::f64::consts::FRAC_PI_2, "description": "The largest angle between neighboring triangles, radians, from 0.5 to 90 degrees"}
                        },
                        "minProperties": 1,
                        "additionalProperties": false
                    }
                ]
            })
        },
        "required": ["type", "bodies"],
        "additionalProperties": false
    });
    // Point Cloud Deviation (mitcad#2240).
    let deviation = json!({
        "type": "object",
        "description": "A point cloud's points by their distance from a body's faces, signed for a closed solid (negative inside the material); the statistics come from the point_cloud_deviation query",
        "properties": {
            "type": {"const": "point_cloud_deviation"},
            "cloud": text("The point cloud, by its name (point_clouds query)"),
            "body": text("The body (uid, F2.b0)"),
            "faces": {"type": "array", "items": {"type": "string"}, "description": "Measured from these faces only (F2:top); every face when left out"},
            "tolerance": positive("A point at most this far from the faces is within tolerance, mm (default 0.1)"),
            "max_samples": {"type": "integer", "minimum": 1, "maximum": 2000000, "default": 100000, "description": "At most this many points are measured: every n-th of a larger cloud"},
            "signed": {"type": ["boolean", "null"], "description": "true asks for the sign (refused for an open body), false measures without it; left out: signed for a closed solid"},
            "limit": positive("The color scale runs from minus this to this, mm; left out: the largest distance")
        },
        "required": ["type", "cloud", "body"],
        "additionalProperties": false
    });
    // Minimum Radius (mitcad#2518).
    let min_radius = json!({
        "type": "object",
        "description": "The smallest radius of curvature of the faces (one over the largest principal curvature) and where it is, and with a limit the faces under it; the numbers come from the min_radius_analysis query",
        "properties": {
            "type": {"const": "min_radius"},
            "bodies": {"type": "array", "items": {"type": "string"}, "description": "Bodies whose every face is analyzed (uids, F2.b0)"},
            "faces": {"type": "array", "items": {"type": "object"}, "description": "Faces analyzed besides the bodies' ({\"body\": \"F2.b0\", \"face\": \"F2:side0\"}); a body or a face is needed"},
            "limit": positive("Faces whose smallest radius is under this are marked, mm; left out: none")
        },
        "required": ["type"],
        "additionalProperties": false
    });
    // Minimum Distance (mitcad#2519).
    let pick = json!({
        "type": "object",
        "description": "A body ({\"body\"}), a face, edge or vertex of it ({\"body\", \"face\"}), or a component as placed ({\"occurrence\"} alone: every body in it); a body's occurrence when its component is placed more than once",
        "properties": {
            "body": text("The body (uid, F2.b0)"),
            "face": text("A face of the body (F2:top)"),
            "edge": text("An edge of the body"),
            "vertex": text("A vertex of the body"),
            "occurrence": text("The occurrence, a path from the root (O1/O4): the body's, or alone a component's")
        },
        "additionalProperties": false
    });
    let distance = json!({
        "type": "object",
        "description": "The smallest distance between two selections, measured again whenever the model changes; with a clearance, whether they come closer than it (the minimum_distance query gives the distance and the closest points)",
        "properties": {
            "type": {"const": "minimum_distance"},
            "first": {"type": "array", "minItems": 1, "items": pick.clone(), "description": "The first selection's picks"},
            "second": {"type": "array", "minItems": 1, "items": pick, "description": "The second selection's picks"},
            "clearance": positive("Closer than this, mm, the pair is marked; left out: no clearance checked")
        },
        "required": ["type", "first", "second"],
        "additionalProperties": false
    });
    // Surface quality analyses (mitcad#2517): on bodies (all their faces)
    // or on faces of bodies; the values come from the surface_analysis
    // query.
    let bodies = || json!({"type": "array", "items": {"type": "string"}, "description": "Bodies analyzed whole (uids, F2.b0)"});
    let faces = || json!({"type": "array", "items": {"type": "object"}, "description": "Faces of other bodies, each {\"body\": \"F2.b0\", \"face\": \"F2:top\"}; a body or a face is needed"});
    let zebra = json!({
        "type": "object",
        "description": "Zebra: stripes of equal light from a direction over the faces; they jump where faces meet at an angle, kink where faces are only tangent and run on smoothly where faces are curvature continuous",
        "properties": {
            "type": {"const": "zebra"},
            "bodies": bodies(),
            "faces": faces(),
            "direction": json!({"type": ["string", "object", "null"], "description": "Where the stripes come from: a plane's normal or a line's direction, as a draft analysis' pull; null: the design's +Z"}),
            "occurrence": text("The direction reference's occurrence, a path from the root (O1/O4)"),
            "stripes": {"type": "integer", "minimum": 2, "maximum": 200, "default": 12, "description": "Stripes over the half turn from the direction to its reverse (their density)"},
            "width": {"type": "number", "exclusiveMinimum": 0, "exclusiveMaximum": 1, "default": 0.5, "description": "The dark share of each stripe"}
        },
        "required": ["type"],
        "additionalProperties": false
    });
    let curvature = json!({
        "type": "object",
        "description": "Curvature Map: the faces colored by their curvature, positive where a face bulges outwards, negative where it is hollow",
        "properties": {
            "type": {"const": "curvature"},
            "bodies": bodies(),
            "faces": faces(),
            "kind": {"enum": ["gaussian", "mean", "maximum", "minimum"], "default": "gaussian", "description": "Gaussian (1/mm^2), mean, largest or smallest principal curvature (1/mm)"},
            "limit": positive("The colors' full strength at this value either way, in the kind's unit; left out: the largest magnitude found")
        },
        "required": ["type"],
        "additionalProperties": false
    });
    let isocurve = json!({
        "type": "object",
        "description": "Isocurve Analysis: the faces' u and v iso curves, optionally colored by the surface's curvature along them",
        "properties": {
            "type": {"const": "isocurve"},
            "bodies": bodies(),
            "faces": faces(),
            "count": {"type": "integer", "minimum": 1, "maximum": 100, "default": 10, "description": "Curves of each parameter per face (their density)"},
            "curvature": flag(false, "Each curve colored by the normal curvature along it"),
            "limit": positive("With curvature: the colors' full strength at this curvature either way, 1/mm; left out: the largest magnitude found")
        },
        "required": ["type"],
        "additionalProperties": false
    });
    let environment = json!({
        "type": "object",
        "description": "Environment Map: a picture of surroundings reflected in the faces as the view turns, to judge their smoothness",
        "properties": {
            "type": {"const": "environment"},
            "bodies": bodies(),
            "faces": faces(),
            "image": text("The picture's file; left out: the application's own studio picture")
        },
        "required": ["type"],
        "additionalProperties": false
    });
    // Accessibility Analysis (mitcad#2638).
    let obstacle = json!({
        "type": "object",
        "description": "A body ({\"body\"}: its every placement; with \"occurrence\": the one it places) or a component ({\"occurrence\"} alone: every body it places)",
        "properties": {
            "body": text("The body (uid, F2.b0)"),
            "occurrence": text("The occurrence, a path from the root (O1/O4): the body's, or alone a component's")
        },
        "additionalProperties": false
    });
    let accessibility = json!({
        "type": "object",
        "description": "The bodies' faces by whether a tool reaches them from a direction or a plane with the rest of the design in the way: accessible, partly accessible or not accessible (the accessibility_analysis query gives the areas and the faces)",
        "properties": {
            "type": {"const": "accessibility"},
            "bodies": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The bodies whose faces are analyzed (uids, F2.b0)"},
            "method": {"enum": ["direction", "plane"], "default": "direction", "description": "direction: from far away along a direction; plane: square to a plane, from either side, as far as the plane"},
            "direction": json!({"type": ["string", "object", "null"], "description": "The direction method's direction towards the tool: a plane's normal or a line's direction, as a draft analysis' pull; null: the design's +Z"}),
            "plane": reference("The plane method's plane: an origin plane, a construction plane, a planar face or a fixed plane"),
            "occurrence": text("The direction's or the plane's occurrence, a path from the root (O1/O4)"),
            "flip": flag(false, "The direction reversed (the direction method only)"),
            "tool_radius": json!({"type": "number", "minimum": 0, "default": 0, "description": "The tool's radius, mm: a ball of it must reach the face; 0: a ray"}),
            "obstacles": {"type": "array", "items": obstacle, "description": "The bodies and components in the way besides the analyzed bodies; left out: every shown body"}
        },
        "required": ["type", "bodies"],
        "additionalProperties": false
    });
    // Thickness Analysis (mitcad#2639).
    let thickness = json!({
        "type": "object",
        "description": "Thickness Analysis: every face of the bodies colored by the wall thickness behind it (a ray along the inward normal to where it leaves the material), walls under the minimum and over the maximum marked; the numbers come from the thickness_analysis query",
        "properties": {
            "type": {"const": "thickness"},
            "bodies": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "Bodies whose every face is analyzed (uids, F2.b0)"},
            "minimum": positive("Walls thinner than this are marked, mm; left out: the Plastic Rules' min_thickness (with rules), else 0.8"),
            "maximum": positive("Walls thicker than this are marked, mm; left out: the Plastic Rules' max_thickness (with rules), else none"),
            "rules": flag(true, "Limits left out are the design's Plastic Rules'"),
            "scale": {"enum": ["found", "limits"], "default": "found", "description": "The color scale from the thinnest wall found to the thickest, or from the minimum to the maximum"}
        },
        "required": ["type", "bodies"],
        "additionalProperties": false
    });
    // Interference checks (mitcad#2664): kept, not drawn; the pairs come
    // from the interference query with the check's name.
    let interference = json!({
        "type": "object",
        "description": "An interference check: the pairs of bodies that overlap and the volume of each overlap, run again on the same bodies whenever it is opened (the interference query with its name gives them); never shown in the view",
        "properties": {
            "type": {"const": "interference"},
            "bodies": {"type": "array", "items": {"oneOf": [
                {"type": "string", "description": "A body uid (F2.b0), in its component's coordinates"},
                {"type": "object", "description": "An occurrence's body where that occurrence places it in the design",
                 "properties": {"body": {"type": "string", "description": "The body's uid"}, "occurrence": {"type": "string", "description": "The occurrence path from the root by ids (O1/O4)"}},
                 "required": ["body", "occurrence"], "additionalProperties": false}
            ]}, "description": "The bodies checked against each other, each once in each place; left out or empty: every body at the timeline marker when it runs, also those added later, each where the design places it (once per shown occurrence)"},
            "threads": {"type": "boolean", "default": true, "description": "Recognize mating threads, at least one of the two cosmetic: the ring in which matching threads overlap by design is no interference, and threads that differ (pitch, diameter, hand, starts, profile) are a thread mismatch; false: overlaps only"},
            "motion": {"oneOf": [
                {"type": "object", "description": "One free motion of a joint over a range",
                 "properties": {
                    "joint": {"type": "string", "description": "The joint's uid"},
                    "motion": {"enum": ["tx", "ty", "tz", "rx", "ry", "rz"], "description": "Which of its free motions"},
                    "occurrence": {"type": "string", "description": "The flexible occurrence it moves in, for it alone"},
                    "from": {"type": "number", "description": "mm or radians; left out: the joint's limit, or a whole turn without limits"},
                    "to": {"type": "number", "description": "mm or radians"}},
                 "required": ["joint", "motion"], "additionalProperties": false},
                {"type": "object", "description": "A motion study over all its steps",
                 "properties": {"study": {"type": "string", "description": "The study's name"}},
                 "required": ["study"], "additionalProperties": false}
            ], "description": "Checks the bodies over this motion, not where the design shows them"},
            "clearance": {"type": "number", "minimum": 0, "default": 0, "description": "With a motion: pairs that come closer than this (mm) are listed too"},
            "checked": {"type": "string", "description": "With a motion: what the design was when it was checked, from the interference answer's check; the analyses query then says changed when the design has changed since"}
        },
        "required": ["type"],
        "additionalProperties": false
    });
    // Curvature Comb (mitcad#3636): its combs, tightest bends and the
    // portions under its limit come from the curvature_comb query.
    let curvature_comb = json!({
        "type": "object",
        "description": "Curvature Comb: the curvature combs of sketch curves (of 2D and 3D sketches) and edges, each curve's tightest bend marked and with a limit the portions whose radius is under it; the numbers come from the curvature_comb query with the same curves, teeth, size and limit",
        "properties": {
            "type": {"const": "curvature_comb"},
            "curves": {"type": "array", "minItems": 1, "items": {"type": "object",
                "description": "A sketch curve {\"sketch\": \"F1\", \"curve\": \"c3\"} or an edge {\"body\": \"F2.b0\", \"edge\": \"E{...}\"}, with \"occurrence\" (O1/O4) when its component is placed more than once"},
                "description": "The combed curves"},
            "teeth": {"type": "integer", "minimum": 2, "maximum": 1000, "default": 50, "description": "Teeth per curve (Density)"},
            "size": {"type": "number", "exclusiveMinimum": 0, "default": 1, "description": "The longest tooth (Scale): 1 is a quarter of the curves' size"},
            "limit": {"type": "number", "exclusiveMinimum": 0, "description": "The portions whose radius is under this are marked, mm; left out: none"}
        },
        "required": ["type", "curves"],
        "additionalProperties": false
    });
    // Symmetry Check (mitcad#3867): its classes and areas come from the
    // symmetry_check query.
    let symmetry = json!({
        "type": "object",
        "description": "Symmetry Check: each face of solid bodies symmetric, asymmetric or unique by how its mirror image in a plane lies within the tolerance of the same body's faces; the classes and areas come from the symmetry_check query with the same fields",
        "properties": {
            "type": {"const": "symmetry"},
            "bodies": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The solid bodies checked, each against its own faces (uids, F2.b0)"},
            "mode": {"enum": ["reference", "faces", "points"], "default": "reference", "description": "reference: one origin or construction plane or planar face; faces: the plane between two parallel planar faces; points: the plane square to the line between two points, through its middle"},
            "references": {"type": "array", "minItems": 1, "maxItems": 2, "items": {"type": ["string", "object"]}, "description": "One plane reference (reference), two face references {\"body\", \"face\"} (faces) or two point references: vertices {\"body\", \"vertex\"}, construction points \"F5\" or sketch points {\"sketch\", \"point\"} (points)"},
            "occurrences": {"type": "array", "items": {"type": ["string", "null"]}, "description": "Each reference's occurrence, a path from the root (O1/O4), or null"},
            "tolerance": {"type": "number", "minimum": 0.0001, "default": 0.01, "description": "The largest distance from a face point's mirror image to the body's faces that still matches, mm"}
        },
        "required": ["type", "bodies", "references"],
        "additionalProperties": false
    });
    // Surface Type Analysis (mitcad#5960): its classes and areas come from
    // the surface_type_analysis query.
    let surface_type = json!({
        "type": "object",
        "description": "Surface Type Analysis: each face colored by the type of its surface (planar, cylindrical, conical, spherical, toroidal, spline or other; a spline face lying on one of the first five in its class); the counts and areas come from the surface_type_analysis query with the same bodies and faces",
        "properties": {
            "type": {"const": "surface_type"},
            "bodies": {"type": "array", "items": {"type": "string"}, "description": "Bodies analyzed with all their faces (uids, F2.b0)"},
            "faces": {"type": "array", "items": {"type": "object"}, "description": "Faces {\"body\", \"face\"} of other bodies, analyzed on their own"}
        },
        "required": ["type"],
        "additionalProperties": false
    });
    // Manufacturing Check (mitcad#7292): what it finds comes from the
    // manufacturing_check query.
    let manufacturing = json!({
        "type": "object",
        "description": "Manufacturing Check: whether components can be made by their Manufacturing Method; what it finds comes from the manufacturing_check query with the same fields, or with the check's name; not drawn, never shown",
        "properties": {
            "type": {"const": "manufacturing"},
            "bodies": {"type": "array", "items": {"type": "string"}, "description": "The bodies whose components are checked (uids, F2.b0); empty or left out: every visible solid body"},
            "limits": {"type": "object", "additionalProperties": {"type": "number"}, "description": "The user's own limits by their keys (the query's limits list them), lengths in mm, angles in degrees; the others come from the design or are the defaults"},
            "pull": reference("The pull direction of molded parts, in place of the component's axis with the fewest undercuts: an axis, an edge, or a plane or planar face pulled along its normal"),
            "occurrence": text("The pull reference's occurrence, a path from the root (O1/O4)"),
            "flip": flag(false, "The mold is pulled the other way")
        },
        "required": ["type"],
        "additionalProperties": false
    });
    json!({
        "type": "object",
        "description": "What the analysis is, by its type: section, print, draft, point_cloud_deviation, min_radius, minimum_distance, zebra, curvature, isocurve, environment, accessibility, interference, thickness, curvature_comb, symmetry, surface_type, tolerance_stack or manufacturing",
        "oneOf": [section, print, draft, deviation, min_radius, distance, zebra, curvature, isocurve, environment, accessibility, interference, thickness, curvature_comb, symmetry, surface_type, super::tolerance_stack::definition(), manufacturing]
    })
}

/// A document command's schema (fields without `cmd`).
pub(super) fn spec(name: &str) -> Option<Value> {
    let parameter =
        || json!({"type": "string", "minLength": 1, "description": "The parameter by its name"});
    let view =
        || json!({"type": "string", "minLength": 1, "description": "The named view by its name"});
    let group = || json!({"type": "string", "minLength": 1, "description": "The timeline group by its name"});
    let analysis =
        || json!({"type": "string", "minLength": 1, "description": "The analysis by its name"});
    let display_state = || json!({"type": "string", "minLength": 1, "description": "The Display State by its name"});
    let spec = match name {
        "reorder_feature" => json!({
            "description": "Moves a feature to another timeline position; refused when it would come before what it depends on.",
            "properties": {
                "uid": feature_uid("The feature"),
                "index": {"type": "integer", "minimum": 0, "description": "Its new position (the number of features before it)"},
                "entries": {"type": "integer", "minimum": 0, "description": "Of the timeline's entries (made and copied components) at its new position, how many go before it; all when left out"}
            },
            "required": ["uid", "index"],
            "examples": [{"cmd": "reorder_feature", "uid": "F4", "index": 1}]
        }),
        "rename_body" => json!({
            "description": "Renames a body, by a name or by a text formula (one of the two). A name takes off the body's formula; a formula's value becomes the name and follows its parameters. Result: name.",
            "properties": {
                "uid": body("The body"),
                "name": {"type": "string", "minLength": 1, "description": "Its new name (unique in its component); leave out with formula"},
                "formula": text("A text formula giving the name, e.g. concat(Wood; ' top'): refused when it cannot be evaluated, gives an empty name or one another body of the component has; leave out with name")
            },
            "required": ["uid"],
            "examples": [
                {"cmd": "rename_body", "uid": "F2.b0", "name": "Lid"},
                {"cmd": "rename_body", "uid": "F2.b0", "formula": "'Lid ' & Width"}
            ]
        }),
        "set_marker" => json!({
            "description": "Moves the timeline marker: the features from position on are rolled back.",
            "properties": {
                "position": {"type": "integer", "minimum": 0, "description": "The number of features before the marker"},
                "temporary": flag(false, "For a command's preview only: no undo step, no new revision; the marker must be put back before anything is committed or saved"),
                "hold_results": flag(false, "For a sketch edit: the results of the features rolled back stay in memory until the marker is back where it was, so moving it back evaluates none of them again"),
                "hold_placements": flag(false, "For a sketch edit, with what hold_results does: the occurrences are shown where they were before the move until the marker leaves the sketch, also those only a rolled-back joint places"),
                "entries": {"type": "integer", "minimum": 0, "description": "Of the timeline's entries (made and copied components) at that position, how many are before the marker, so that what is added next goes between two of them; all when left out. Not with temporary, hold_results or hold_placements"}
            },
            "required": ["position"],
            "examples": [{"cmd": "set_marker", "position": 2}, {"cmd": "set_marker", "position": 2, "entries": 1}]
        }),
        "set_units" => json!({
            "description": "Sets the design's length unit and, optionally, the decimal places sketch lengths are shown with in each length unit (4 for a unit without a choice of its own), whether decimal lengths drop trailing zeros, and the places and trailing zeros of sketch angles (only the displayed texts change, never values). One undo step. Result: changed (the parameters whose values changed).",
            "properties": {
                "length": {"type": "string", "minLength": 1, "description": "A length unit: mm, cm, m, in, ft"},
                "sketch_length_decimals": {"type": "object", "additionalProperties": {"type": "integer", "minimum": 0, "maximum": 12}, "description": "Decimal places by length unit, e.g. {\"mm\": 4, \"in\": 5}"},
                "sketch_length_trim": {"type": "boolean", "description": "Decimal sketch lengths without trailing zeros (12.5 instead of 12.5000, 25 for a whole value), one choice for every length unit"},
                "sketch_angle_decimals": {"type": "integer", "minimum": 0, "maximum": 12, "description": "Decimal places of sketch angles in degrees (4 by default)"},
                "sketch_angle_trim": {"type": "boolean", "description": "Sketch angles without trailing zeros"}
            },
            "required": ["length"],
            "examples": [{"cmd": "set_units", "length": "mm"}, {"cmd": "set_units", "length": "in", "sketch_length_decimals": {"in": 5}}]
        }),
        "rename_parameter" => json!({
            "description": "Renames a parameter; the expressions that use it follow.",
            "properties": {
                "name": parameter(),
                "new_name": {"type": "string", "minLength": 1, "description": "Its new name: not a unit, function or constant"}
            },
            "required": ["name", "new_name"],
            "examples": [{"cmd": "rename_parameter", "name": "w", "new_name": "width"}]
        }),
        "remove_parameter_name" => json!({
            "description": "Gives a named parameter its automatic name back, writing its value into the expressions that used the name. Result: name (the automatic name), rewritten.",
            "properties": {"name": parameter()},
            "required": ["name"],
            "examples": [{"cmd": "remove_parameter_name", "name": "width"}]
        }),
        "delete_parameter" => json!({
            "description": "Deletes a user parameter; refused while something uses it (a feature, an expression, a drawing sketch's dimension, a drawing's dimensional constraint), naming each.",
            "properties": {"name": parameter()},
            "required": ["name"],
            "examples": [{"cmd": "delete_parameter", "name": "w"}]
        }),
        "recompute" => json!({
            "description": "Recomputes the design. Result: notices (when an older design's drawings were pinned to what they show); with all, changed (whether it made the undo step Recompute All).",
            "properties": {
                "all": {"type": "boolean", "description": "Every feature evaluated again from the start, without cached or stored results"}
            },
            "required": [],
            "examples": [{"cmd": "recompute"}, {"cmd": "recompute", "all": true}]
        }),
        "set_body_visible" => json!({
            "description": "Shows or hides a body, or makes its visibility follow a condition; one of visible and expression.",
            "properties": {
                "uid": body("The body"),
                "visible": {"type": "boolean", "description": "Shown or hidden"},
                "expression": text("Instead of visible: a condition the visibility follows (Lid == 'Yes'); \"\" removes it")
            },
            "required": ["uid"],
            "examples": [{"cmd": "set_body_visible", "uid": "F2.b0", "visible": false},
                         {"cmd": "set_body_visible", "uid": "F2.b0", "expression": "Lid == 'Yes'"}]
        }),
        "merge_undo" => json!({
            "description": "Merges the undo steps made since an undo depth into one step with this label. Result: undo_depth.",
            "properties": {
                "depth": {"type": "integer", "minimum": 0, "description": "The undo depth before the steps (at most the current depth)"},
                "label": {"type": "string", "description": "The merged step's label"},
                "sketch_steps": {"type": "boolean", "default": true, "description": "True makes the sketch work steps the merged commands recorded one step per sketch (one tool's commands); false leaves them as recorded (a whole sketch edit of several tools)"}
            },
            "required": ["depth", "label"],
            "examples": [{"cmd": "merge_undo", "depth": 2, "label": "Draw the outline"}],
            "restrictions": ["The live server makes each model_command call one undo step already."]
        }),
        "set_feature_visible" => json!({
            "description": "The light bulb of a sketch or a construction feature.",
            "properties": {
                "uid": feature_uid("The sketch or construction feature"),
                "visible": {"type": "boolean", "description": "Shown or hidden"}
            },
            "required": ["uid", "visible"],
            "examples": [{"cmd": "set_feature_visible", "uid": "F1", "visible": false}]
        }),
        "set_datum_display_size" => json!({
            "description": "How large a construction plane (its square's side, or its width and height) or axis (its line) is drawn; only the drawing changes.",
            "properties": {
                "uid": feature_uid("The construction plane or axis"),
                "size": {"type": ["number", "array", "null"], "exclusiveMinimum": 0, "items": {"type": "number", "exclusiveMinimum": 0}, "minItems": 2, "maxItems": 2, "description": "mm; a plane's also [width, height]; null or left out: the default size"},
                "offset": {"type": ["array", "null"], "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "A plane's drawing moved in the same undo step, as set_datum_display_offset; null: back to where it is fitted; left out: as it is"}
            },
            "required": ["uid"],
            "examples": [{"cmd": "set_datum_display_size", "uid": "F3", "size": 80}, {"cmd": "set_datum_display_size", "uid": "F3", "size": [220, 30]}]
        }),
        "set_datum_display_offset" => json!({
            "description": "Moves a construction plane's drawing within its plane; only the drawing changes. It keeps the shift when what the plane is made from moves.",
            "properties": {
                "uid": feature_uid("The construction plane"),
                "offset": {"type": ["array", "null"], "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "mm along the plane's x and y axes from where it is fitted; null or left out: back there"}
            },
            "required": ["uid"],
            "examples": [{"cmd": "set_datum_display_offset", "uid": "F3", "offset": [40, -10]}]
        }),
        "set_datum_screen_size" => json!({
            "description": "Draws a construction plane or axis at a size on the screen whatever the zoom (on), or in millimeters again (off); only the drawing changes, its display size is kept.",
            "properties": {
                "uid": feature_uid("The construction plane or axis"),
                "on": {"type": "boolean", "description": "true: a size on the screen; false: its size in millimeters"}
            },
            "required": ["uid", "on"],
            "examples": [{"cmd": "set_datum_screen_size", "uid": "F3", "on": true}]
        }),
        "acknowledge_warnings" => json!({
            "description": "Marks features' warnings as seen (the timeline's acknowledged), or shows them again; lapses when a warning changes. Failed features are refused.",
            "properties": {
                "uids": {"type": "array", "items": {"type": "string", "pattern": "^F(0|[1-9][0-9]*)$"}, "description": "The features with warnings (uids)"},
                "acknowledged": flag(true, "Acknowledged; false shows them again")
            },
            "required": ["uids"],
            "examples": [{"cmd": "acknowledge_warnings", "uids": ["F4"]},
                         {"cmd": "acknowledge_warnings", "uids": ["F4"], "acknowledged": false}]
        }),
        "add_named_view" => json!({
            "description": "Saves a camera as a named view. Result: name.",
            "properties": {
                "name": text("Its name; the next free NamedView<n> when left out"),
                "eye": point3("Where the camera is, mm"),
                "target": point3("What it looks at, mm"),
                "up": point3("Its up direction"),
                "perspective": flag(false, "A perspective view (else orthographic)"),
                "orthographic_faces": flag(false, "Perspective with Orthographic Faces: orthographic while the view looks along a face direction"),
                "height": {"type": "number", "exclusiveMinimum": 0, "description": "The height the view shows, mm"},
                "replace": flag(false, "Replace a view of the same name instead of refusing"),
                "display_state": text("A Display State by its name that the view brings with its camera; left out: the camera alone")
            },
            "required": ["eye", "target", "up", "height"],
            "examples": [{"cmd": "add_named_view", "name": "Front", "eye": [0, -200, 0], "target": [0, 0, 0], "up": [0, 0, 1], "height": 120}]
        }),
        "delete_named_view" => json!({
            "description": "Deletes a named view.",
            "properties": {"name": view()},
            "required": ["name"],
            "examples": [{"cmd": "delete_named_view", "name": "Front"}]
        }),
        "rename_named_view" => json!({
            "description": "Renames a named view.",
            "properties": {
                "name": view(),
                "new_name": {"type": "string", "minLength": 1, "description": "Its new name"}
            },
            "required": ["name", "new_name"],
            "examples": [{"cmd": "rename_named_view", "name": "Front", "new_name": "Front view"}]
        }),
        "set_origin_visible" => json!({
            "description": "Shows or hides the root's origin planes, axes and point.",
            "properties": {
                "visible": {"type": "boolean", "description": "Shown or hidden"},
                "opening": flag(false, "As a new design opens: no undo step, no new revision")
            },
            "required": ["visible"],
            "examples": [{"cmd": "set_origin_visible", "visible": true}]
        }),
        "set_isolation" => json!({
            "description": "Isolates the view to bodies and occurrences; none (an empty list) shows everything again.",
            "properties": {
                "items": {"type": "array", "default": [], "items": {
                    "type": "object",
                    "properties": {
                        "body": body("A body"),
                        "occurrence": text("The occurrence that places the body (\"\" for the root's), or without body an occurrence by its path from the root (O1/O4)")
                    },
                    "additionalProperties": false
                }, "description": "What stays shown"}
            },
            "required": [],
            "examples": [{"cmd": "set_isolation", "items": [{"body": "F2.b0"}, {"occurrence": "O1"}]}, {"cmd": "set_isolation", "items": []}]
        }),
        "add_center_of_mass" => json!({
            "description": "Adds the Center of Mass marker under Origin.",
            "properties": {},
            "required": [],
            "examples": [{"cmd": "add_center_of_mass"}]
        }),
        "set_center_of_mass_visible" => json!({
            "description": "Shows or hides the Center of Mass marker.",
            "properties": {"visible": {"type": "boolean", "description": "Shown or hidden"}},
            "required": ["visible"],
            "examples": [{"cmd": "set_center_of_mass_visible", "visible": false}]
        }),
        "delete_center_of_mass" => json!({
            "description": "Deletes the Center of Mass marker.",
            "properties": {},
            "required": [],
            "examples": [{"cmd": "delete_center_of_mass"}]
        }),
        "set_view_show" => json!({
            "description": "View > Show: shows or hides kinds of items whatever their own light bulbs say, in the whole design or, with occurrence, in that occurrence and everything below it (linked components too); a kind left out stays as it is. What an occurrence's kinds hide adds to what the whole design's hide. No light bulb changes; one undo step unless nothing changes.",
            "properties": {
                "origins": {"type": "boolean", "description": "The design's origin and the joint origins"},
                "construction": {"type": "boolean", "description": "Planes, axes, points and curves together"},
                "sketches": {"type": "boolean", "description": "Planar and 3D sketches together"},
                "planes": {"type": "boolean", "description": "Construction planes"},
                "axes": {"type": "boolean", "description": "Construction axes and coordinate systems"},
                "points": {"type": "boolean", "description": "Construction points"},
                "curves": {"type": "boolean", "description": "Intersection Curves and the other curve features"},
                "planar_sketches": {"type": "boolean", "description": "Planar sketches"},
                "sketches_3d": {"type": "boolean", "description": "3D sketches"},
                "surface_bodies": {"type": "boolean", "description": "Surface bodies (also left out of Export's Visible bodies)"},
                "mesh_bodies": {"type": "boolean", "description": "Mesh bodies (also left out of Export's Visible bodies)"},
                "joints": {"type": "boolean", "description": "The frames of joints and as-built joints"},
                "annotations": {"type": "boolean", "description": "The design's annotations; the whole design only"},
                "occurrence": text("An occurrence by its path from the root (O1/O4), name or uid: the kinds in it and below it; the whole design when left out or empty")
            },
            "required": [],
            "examples": [{"cmd": "set_view_show", "sketches": false},
                         {"cmd": "set_view_show", "planes": false, "surface_bodies": false, "occurrence": "O1"}]
        }),
        "set_folder_visible" => json!({
            "description": "The eye of a component's Bodies, Sketches or Construction folder, of its origin and joint origins (origins), or of the root's Annotations folder: a hidden folder hides all it holds. The Joints folder (joints) is hidden until shown: shown, it draws the frames of every joint of the component.",
            "properties": {
                "component": id("The component by uid or name; the root's when left out (the only one with annotations)"),
                "folder": choice(&["bodies", "sketches", "construction", "annotations", "origins", "joints"], "The folder"),
                "visible": {"type": "boolean", "description": "Shown or hidden"}
            },
            "required": ["folder", "visible"],
            "examples": [{"cmd": "set_folder_visible", "folder": "sketches", "visible": false}]
        }),
        "set_sketch_dimensions_shown" => json!({
            "description": "Show Dimensions of a sketch: its dimensions drawn while it is shown and not edited.",
            "properties": {
                "sketch": feature_uid("The sketch"),
                "shown": {"type": "boolean", "description": "Drawn or not"}
            },
            "required": ["sketch", "shown"],
            "examples": [{"cmd": "set_sketch_dimensions_shown", "sketch": "F1", "shown": true}]
        }),
        "set_body_transparent" => json!({
            "description": "Draws a body see-through or opaque.",
            "properties": {
                "uid": body("The body"),
                "transparent": {"type": "boolean", "description": "See-through or opaque"}
            },
            "required": ["uid", "transparent"],
            "examples": [{"cmd": "set_body_transparent", "uid": "F2.b0", "transparent": true}]
        }),
        "group_features" => json!({
            "description": "Groups a run of features on the timeline. Result: name.",
            "properties": {
                "features": {"type": "array", "minItems": 1, "items": {"type": "string", "pattern": "^F(0|[1-9][0-9]*)$"}, "description": "The features (uids, in any order), next to each other on the timeline"},
                "name": text("The group's name; the next free Group<n> when left out")
            },
            "required": ["features"],
            "examples": [{"cmd": "group_features", "features": ["F2", "F3"], "name": "Base"}]
        }),
        "ungroup" => json!({
            "description": "Takes a timeline group away; its features stay.",
            "properties": {"name": group()},
            "required": ["name"],
            "examples": [{"cmd": "ungroup", "name": "Base"}]
        }),
        "rename_group" => json!({
            "description": "Renames a timeline group.",
            "properties": {
                "name": group(),
                "new_name": {"type": "string", "minLength": 1, "description": "Its new name"}
            },
            "required": ["name", "new_name"],
            "examples": [{"cmd": "rename_group", "name": "Base", "new_name": "Housing"}]
        }),
        "add_analysis" => json!({
            "description": "Adds a section, print, draft, point cloud deviation, minimum radius, minimum distance, zebra, curvature, isocurve, environment, accessibility, thickness or surface type analysis, a curvature comb or a symmetry check, shown (the others hidden), or an interference check, a tolerance stack or a manufacturing check, which are never shown (the others left as they are); no geometry changes. Result: name.",
            "properties": {
                "def": analysis_def(),
                "name": text("Its name; the next free Section<n>, Print<n>, Draft<n>, Deviation<n>, MinRadius<n>, MinDistance<n>, Zebra<n>, Curvature<n>, Isocurves<n>, Environment<n>, Accessibility<n>, Interference<n>, Thickness<n>, CurvatureComb<n>, Symmetry<n>, SurfaceType<n>, ToleranceStack<n> or Manufacturing<n> when left out")
            },
            "required": ["def"],
            "examples": [
                {"cmd": "add_analysis", "def": {"type": "section", "plane": "xz", "offset": 10}},
                {"cmd": "add_analysis", "name": "Print1", "def": {"type": "print", "bodies": ["F2.b0"], "overhang": {"angle": 50}}},
                {"cmd": "add_analysis", "def": {"type": "draft", "bodies": ["F2.b0"], "pull": "xy", "angle": 2}},
                {"cmd": "add_analysis", "def": {"type": "min_radius", "bodies": ["F2.b0"], "limit": 3}},
                {"cmd": "add_analysis", "def": {"type": "minimum_distance", "first": [{"body": "F2.b0"}], "second": [{"occurrence": "O1"}], "clearance": 2}},
                {"cmd": "add_analysis", "def": {"type": "curvature", "bodies": ["F2.b0"], "kind": "mean"}},
                {"cmd": "add_analysis", "def": {"type": "accessibility", "bodies": ["F2.b0"], "direction": "xy", "tool_radius": 3}},
                {"cmd": "add_analysis", "def": {"type": "interference", "bodies": ["F2.b0", "F4.b0"]}},
                {"cmd": "add_analysis", "def": {"type": "thickness", "bodies": ["F2.b0"], "minimum": 1.5, "maximum": 4, "scale": "limits"}},
                {"cmd": "add_analysis", "def": {"type": "symmetry", "bodies": ["F2.b0"], "mode": "reference", "references": ["yz"], "tolerance": 0.01}},
                {"cmd": "add_analysis", "def": {"type": "surface_type", "bodies": ["F2.b0"]}},
                {"cmd": "add_analysis", "name": "End play", "def": {"type": "tolerance_stack", "least": "0.05", "largest": "0.6", "general": {"type": "iso2768", "class": "m"}, "rows": [
                    {"name": "Housing", "sign": "opens", "from": {"type": "value", "value": "52.3"}, "tolerance": {"type": "symmetric", "value": "0.15"}},
                    {"name": "Parts", "sign": "closes", "from": {"type": "value", "value": "52"}}]}},
                {"cmd": "add_analysis", "def": {"type": "manufacturing", "bodies": ["F2.b0"], "limits": {"setups": 2}}}
            ]
        }),
        "edit_analysis" => json!({
            "description": "Replaces an analysis' definition (any type add_analysis takes).",
            "properties": {
                "name": analysis(),
                "def": analysis_def(),
                "visible": {"type": "boolean", "description": "Shows it (hiding the others) or hides it; as it was when left out; an interference check, a tolerance stack or a manufacturing check cannot be shown"}
            },
            "required": ["name", "def"],
            "examples": [{"cmd": "edit_analysis", "name": "Section1", "def": {"type": "section", "plane": "xz", "offset": 20, "flip": true}}]
        }),
        "set_analysis_visible" => json!({
            "description": "Shows an analysis (hiding the others) or hides it; an interference check, a tolerance stack or a manufacturing check is never shown.",
            "properties": {
                "name": analysis(),
                "visible": {"type": "boolean", "description": "Shown or hidden"}
            },
            "required": ["name", "visible"],
            "examples": [{"cmd": "set_analysis_visible", "name": "Section1", "visible": false}]
        }),
        "rename_analysis" => json!({
            "description": "Renames an analysis.",
            "properties": {
                "name": analysis(),
                "new_name": {"type": "string", "minLength": 1, "description": "Its new name"}
            },
            "required": ["name", "new_name"],
            "examples": [{"cmd": "rename_analysis", "name": "Section1", "new_name": "Mid section"}]
        }),
        "delete_analysis" => json!({
            "description": "Deletes an analysis.",
            "properties": {"name": analysis()},
            "required": ["name"],
            "examples": [{"cmd": "delete_analysis", "name": "Section1"}]
        }),
        "duplicate_analysis" => json!({
            "description": "Copies an analysis, right after it and not shown. Result: name.",
            "properties": {
                "name": analysis(),
                "new_name": text("The copy's name; <name> (2), the next free number, when left out")
            },
            "required": ["name"],
            "examples": [{"cmd": "duplicate_analysis", "name": "ToleranceStack1", "new_name": "Coarse"}]
        }),
        "set_flat_pattern" => json!({
            "description": "Creates or changes a sheet-metal body's Flat Pattern; a field left out keeps its setting (a new one needs stationary).",
            "properties": {
                "body": body("The sheet-metal body"),
                "stationary": {"type": "object", "properties": {
                    "feature": {"type": "string", "description": "The sheet feature (F3)"},
                    "slot": {"type": "integer", "minimum": 0, "description": "The panel's number in it"}
                }, "required": ["feature", "slot"], "description": "The panel that stays fixed and gives the 2D frame (as the sheet query names panels)"},
                "x_axis": {"type": "object", "properties": {"type": {"const": "panel_x"}}, "required": ["type"], "additionalProperties": false, "description": "The 2D x axis: the fixed panel's own material x axis"},
                "reference_side": {"type": "string", "enum": ["front", "back"], "default": "front", "description": "The material side the drawing looks at, from outside the sheet; the other side mirrors it"},
                "shown": {"type": "boolean", "description": "The view shows the developed solid in place of the body"},
                "face": {"type": ["string", "null"], "description": "A lofted flange's or contour roll's own sheet: the face picked as the Fixed Face (a face name of either body), which the blank is laid in the plane of; null clears it"}
            },
            "required": ["body"],
            "examples": [{"cmd": "set_flat_pattern", "body": "F3.b0", "stationary": {"feature": "F3", "slot": 0}, "reference_side": "front"}]
        }),
        "remove_flat_pattern" => json!({
            "description": "Removes a body's Flat Pattern.",
            "properties": {"body": body("The sheet-metal body")},
            "required": ["body"],
            "examples": [{"cmd": "remove_flat_pattern", "body": "F3.b0"}]
        }),
        "set_print_bed_face" => json!({
            "description": "Sets the planar face of a body that lies on the print bed, or takes it away.",
            "properties": {
                "uid": body("The body"),
                "face": {"type": ["string", "null"], "description": "A planar face of the body at the marker by its topological name; null or left out takes it away"}
            },
            "required": ["uid"],
            "examples": [{"cmd": "set_print_bed_face", "uid": "F2.b0", "face": "F1:top"}]
        }),
        "sheet_flange_profile" => json!({
            "description": "Makes a flange's profile sketch on the wall where the flange puts it (a flange_wall construction plane and a sketch on it, at the marker, one undo step), or moves the plane of the profile the definition names onto the wall. Result: sketch, plane, added.",
            "properties": {"def": {}},
            "required": ["def"],
            "examples": [{"cmd": "sheet_flange_profile",
                "def": {"type": "sheet_flange", "body": "F3.b0",
                        "boundary": {"panel": {"feature": "F3", "slot": 0},
                                     "curve": {"type": "sketch", "sketch": "F2", "segment": "c2[c1,c3]"}},
                        "angle": 1.5, "length": {"mode": "tangent", "value": 15},
                        "position": "inside"}}],
            "restrictions": ["def is a sheet_flange definition (model_reference {\"feature\": \"sheet_flange\"})."]
        }),
        "add_flat_pack" => json!({
            "description": "Turns a box body into the six finger-jointed plates of a laser-cut box (a flat_pack feature) and lays them out on a new cut sheet, nested, in one undo step (mitcad#1939). Result: uid, bodies, drawing, warnings.",
            "properties": {
                "body": body("The box: a rectangular block along the component's axes"),
                "thickness": {"type": ["number", "string"], "description": "The sheet's thickness, mm (or an expression)"},
                "inside": flag(false, "The box is the room inside the plates"),
                "finger_width": {"type": ["number", "string"], "description": "The fingers' width, mm; 2.5 times the thickness when left out"},
                "clearance": {"type": ["number", "string"], "description": "Each finger's clearance in its slot on each side, mm; 0.1 when left out"},
                "width": super::length("The cut sheet's width"),
                "height": super::length("The cut sheet's height"),
                "kerf": super::length("The cut sheet's own kerf, 0 to 10; From Rules when left out, which the plates have none of")
            },
            "required": ["body", "thickness"],
            "examples": [{"cmd": "add_flat_pack", "body": "F1.b0", "thickness": 6, "finger_width": 15, "width": 1000, "height": 600}]
        }),
        "add_standard_box" => json!({
            "description": "Makes a board box of a standard style from its options: board rules, its blank and creases as sketches, a Face and a Fold at every crease, and its Flat Pattern, in one undo step (mitcad#1939). Result: rules, outline, creases, face, body, folds, component.",
            "properties": standard_box_fields(),
            "required": ["style", "length", "width", "height"],
            "examples": [{"cmd": "add_standard_box", "style": "fefco_0201", "length": 300, "width": 200, "height": 150, "board": "c_flute"}]
        }),
        "edit_standard_box" => json!({
            "description": "Changes a standard box's options: its rules, blank and creases are made again and its Face and Folds follow, in one undo step; null takes an option away (mitcad#1939). Result: rules, outline, creases, face, folds.",
            "properties": {
                "rules": feature_uid("The box's sheet rules"),
                "style": choice(BOX_STYLES, "Its style; another style is refused"),
                "length": number_or_null("Inside length, mm"),
                "width": number_or_null("Inside width, mm"),
                "height": number_or_null("Inside height, mm"),
                "board": {"type": ["string", "null"], "description": "A board of the board profile (the sheet_process query's boards)"},
                "thickness": number_or_null("The board's thickness, mm"),
                "deduction": number_or_null("The measured deduction of a 90 degree crease, mm"),
                "radius": number_or_null("The creases' inside radius, mm"),
                "glue_flap": number_or_null("The glue flap's width, mm"),
                "tuck": number_or_null("A tuck end's tuck depth, or a folder lid's tuck or front flap depth, mm"),
                "tabs": {"type": ["integer", "null"], "minimum": 0, "maximum": 12, "description": "A folder's locking tabs on each turned over wall: the blank and creases are made again with them and the Face and Folds follow (mitcad#2285)"},
                "flute": {"type": ["string", "null"], "description": "The board's flute"}
            },
            "required": ["rules"],
            "examples": [{"cmd": "edit_standard_box", "rules": "F1", "height": 200}]
        }),
        "add_glue_flap" => json!({
            "description": "Adds a glue flap: a flange whose wall is a trapezoid, its ends slanting in by the taper, made from the flange's profile sketch, in one undo step (mitcad#1939). Result: uid, profile.",
            "properties": {
                "def": {},
                "taper": {"type": "number", "minimum": 0, "maximum": 60, "description": "How far each end slants in, degrees; 15 when left out"},
                "inset": {"type": "number", "minimum": 0, "description": "How far the flap keeps in from each end of the edge, mm; 0 when left out"}
            },
            "required": ["def"],
            "examples": [{"cmd": "add_glue_flap", "taper": 15,
                "def": {"type": "sheet_flange", "body": "F3.b0",
                        "boundary": {"panel": {"feature": "F3", "slot": 0},
                                     "curve": {"type": "sketch", "sketch": "F2", "segment": "c6[c5,c7]"}},
                        "angle": 1.5, "length": {"mode": "tangent", "value": 30},
                        "position": "inside"}}],
            "restrictions": ["def is a sheet_flange definition (model_reference {\"feature\": \"sheet_flange\"})."]
        }),
        "set_body_folder" => json!({
            "description": "Puts a body in a folder of its component's Bodies folder, or back in the Bodies folder itself.",
            "properties": {
                "uid": body("The body"),
                "folder": {"type": ["string", "null"], "description": "The folder's name; null or left out: the Bodies folder itself"}
            },
            "required": ["uid"],
            "examples": [{"cmd": "set_body_folder", "uid": "F2.b0", "folder": "Fasteners"}]
        }),
        // Sketch blocks (mitcad#2110).
        "add_sketch_block" => json!({
            "description": "Create Block: a sketch's points and curves become a named block of the design and an instance of it in place (keeping their ids); the block's own constraints and dimensions leave the sketch. Projected geometry and texts are refused. Result: the sketch edit's fields, block, name, sketch, instance.",
            "properties": {
                "sketch": feature_uid("The sketch (a planar sketch's uid)"),
                "items": {"type": "array", "items": {"type": "string", "pattern": "^[pc][0-9]+$"}, "description": "Its points and curves (p3, c4)"},
                "name": text("Its name; Block<n> when left out"),
                "base": {"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "number"}, "description": "Its base point, [x, y] in the sketch; the first item's first point when left out"},
                "angle": {"type": "number", "default": 0, "description": "Its base direction from the sketch's x axis, radians"}
            },
            "required": ["sketch", "items"],
            "examples": [{"cmd": "add_sketch_block", "sketch": "F1", "items": ["c1", "c2", "c3", "c4"], "name": "Slot", "base": [10, 0]}]
        }),
        "rename_sketch_block" => json!({
            "description": "Renames a sketch block; a name another block has is refused.",
            "properties": {"block": id("The block, by its name or its number"), "name": text("Its new name")},
            "required": ["block", "name"],
            "examples": [{"cmd": "rename_sketch_block", "block": "Slot", "name": "Long slot"}]
        }),
        "remove_sketch_block" => json!({
            "description": "Deletes a sketch block; refused while it has instances in sketches or in other blocks.",
            "properties": {"block": id("The block, by its name or its number")},
            "required": ["block"],
            "examples": [{"cmd": "remove_sketch_block", "block": "Slot"}]
        }),
        "edit_sketch_block" => json!({
            "description": "Edit Block: opens a block for an edit, in place at an instance (sketch and instance: its geometry free with the block's constraints and dimensions) or, without them, in a sketch made for the edit (its base point at the origin). What the sketch editing commands make there joins the block; finish_sketch_block ends the edit. One block is open at a time. Result: sketch, instance.",
            "properties": {
                "block": id("The block, by its name or its number"),
                "sketch": feature_uid("The sketch of the instance to edit it at"),
                "instance": {"type": "string", "pattern": "^k[0-9]+$", "description": "The instance (k<n>)"}
            },
            "required": ["block"],
            "examples": [{"cmd": "edit_sketch_block", "block": "Slot", "sketch": "F1", "instance": "k6"},
                         {"cmd": "edit_sketch_block", "block": "Slot"}]
        }),
        "finish_sketch_block" => json!({
            "description": "Finish Block: the open block's geometry becomes the block and every instance follows (constraints on removed geometry are reported in warnings), or with cancel the block stays as it was. A sketch made for the edit goes.",
            "properties": {"cancel": flag(false, "Leave the block as it was")},
            "required": [],
            "examples": [{"cmd": "finish_sketch_block"}]
        }),
        // Selection sets (mitcad#2192): links to items, nothing recomputed.
        "add_selection_set" => json!({
            "description": "Adds a named selection set: links to bodies, components and features (sketches, construction geometry, joints) that leave them where they are. Changes no geometry, timeline or bill of materials. A name another set has is refused. Result: name, members (the count).",
            "properties": {
                "name": text("Its name; the next free SelectionSet<n> when left out"),
                "members": set_members("Its members, each once")
            },
            "required": [],
            "examples": [{"cmd": "add_selection_set", "name": "Favorites", "members": [{"body": "F2.b0"}, {"feature": "F1"}]}]
        }),
        "set_selection_set_members" => json!({
            "description": "Changes a selection set's members: members replaces them all, then add adds those not in it yet and remove takes those out. Result: name, members (the count).",
            "properties": {
                "name": text("The set"),
                "members": set_members("All its members; left out: those it has"),
                "add": set_members("Members to add"),
                "remove": set_members("Members to take out")
            },
            "required": ["name"],
            "examples": [{"cmd": "set_selection_set_members", "name": "Favorites", "add": [{"occurrence": "O1"}]},
                         {"cmd": "set_selection_set_members", "name": "Favorites", "remove": [{"body": "F2.b0"}]}]
        }),
        "rename_selection_set" => json!({
            "description": "Renames a selection set; a name another set has is refused. Result: name.",
            "properties": {"name": text("The set"), "new_name": text("Its new name")},
            "required": ["name", "new_name"],
            "examples": [{"cmd": "rename_selection_set", "name": "SelectionSet1", "new_name": "Favorites"}]
        }),
        "delete_selection_set" => json!({
            "description": "Deletes a selection set; its items stay.",
            "properties": {"name": text("The set")},
            "required": ["name"],
            "examples": [{"cmd": "delete_selection_set", "name": "Favorites"}]
        }),
        "set_print_orientation" => json!({
            "description": "Sets how a body lies on the print bed: a planar face of it that goes down, or a direction in the body's own coordinates that points down onto the bed (it needs no face, so it stays where an option of the design changes the body's faces; a move or an align that turns the body turns it too). It replaces the body's print bed face or direction; neither takes it away. The 3MF, STL and OBJ exports on the bed, the print plates and Print Analysis lay the body so. Result: print_orientation (face and faces, or down; error when it cannot be used), null when taken away.",
            "properties": {
                "uid": body("The body (a solid or mesh body)"),
                "face": {"type": "string", "description": "A planar face of the body at the marker by its topological name"},
                "down": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "A direction (any length) in the body's own coordinates pointing down onto the bed, e.g. [0, 0, 1] to print the body upside down"}
            },
            "required": ["uid"],
            "examples": [{"cmd": "set_print_orientation", "uid": "F2.b0", "down": [0, 0, 1]},
                         {"cmd": "set_print_orientation", "uid": "F2.b0", "face": "F2:end(r{c1})"},
                         {"cmd": "set_print_orientation", "uid": "F2.b0"}]
        }),
        "set_bend_order" => json!({
            "description": "Sets the order a sheet-metal body's bends are made in, kept with its Flat Pattern (made with a new one's settings when the body has none): the bends given take the numbers from first on in the order given, the other bends keep their order around them; automatic gives the bends their automatic order again (from the outside of the blank in, then the shorter bend line first). Only bends with a line on the Flat Pattern are numbered; bends removed later are passed over and bends added later follow with the next numbers. The bend table, the flat_pattern query and the Flat Pattern views of drawings list and label the bends with these numbers. Result: bend_order (number and bend, first first).",
            "properties": {
                "body": body("The sheet-metal body"),
                "bends": {"type": "array", "items": {"type": "object", "properties": {
                    "feature": {"type": "string", "description": "The sheet feature that made the bend (F5)"},
                    "slot": {"type": "integer", "minimum": 0, "description": "The bend's number in it"}
                }, "required": ["feature", "slot"]}, "description": "The bends to number, in their new order (as the flat_pattern query names bends)"},
                "first": {"type": "integer", "minimum": 1, "default": 1, "description": "The number the first bend given takes"},
                "automatic": {"type": "boolean", "description": "The automatic order again; no bends or first with it"}
            },
            "required": ["body"],
            "examples": [{"cmd": "set_bend_order", "body": "F3.b0", "bends": [{"feature": "F6", "slot": 0}, {"feature": "F4", "slot": 0}]},
                         {"cmd": "set_bend_order", "body": "F3.b0", "bends": [{"feature": "F7", "slot": 0}], "first": 2},
                         {"cmd": "set_bend_order", "body": "F3.b0", "automatic": true}]
        }),
        "detach_reference" => json!({
            "description": "Detach a Reference Geometry (reference_faces) or Reference Edges from its sources (mitcad#3200, mitcad#3360): it keeps the body or curve it has now and no longer follows them; one undo step. Result: feature, linked (false), status.",
            "properties": {
                "feature": feature_uid("The reference_faces or reference_edges feature, linked and built at the marker")
            },
            "required": ["feature"],
            "examples": [{"cmd": "detach_reference", "feature": "F5"}]
        }),
        "link_reference" => json!({
            "description": "Link a detached Reference Geometry (reference_faces) or Reference Edges to its sources again (mitcad#3200); refused with what to select again when a source cannot be read, the reference then stays detached; one undo step. Result: feature, linked (true), status.",
            "properties": {
                "feature": feature_uid("The detached reference_faces or reference_edges feature")
            },
            "required": ["feature"],
            "examples": [{"cmd": "link_reference", "feature": "F5"}]
        }),
        "set_selectable" => json!({
            "description": "Selectable of a body's or a sketch's row (mitcad#3244): whether the view picks the item's geometry in one occurrence; it stays shown as its light bulb says. With neither body nor sketch, a whole occurrence (a component row's Selectable, mitcad#3292): everything it places, the occurrences inside it too, in that occurrence alone. One undo step unless nothing changes.",
            "properties": {
                "body": body("The body; or give sketch, or neither for a whole occurrence"),
                "sketch": feature_uid("The sketch; or give body, or neither for a whole occurrence"),
                "occurrence": text("The occurrence that places it, by its path from the root (O1/O4); \"\" or left out for the root's; the occurrence itself when neither body nor sketch is given"),
                "selectable": {"type": "boolean", "description": "Picked in the view or not"}
            },
            "required": ["selectable"],
            "examples": [{"cmd": "set_selectable", "body": "F2.b0", "selectable": false},
                         {"cmd": "set_selectable", "sketch": "F1", "occurrence": "O1", "selectable": true},
                         {"cmd": "set_selectable", "occurrence": "O1", "selectable": false}]
        }),
        "set_body_grain" => json!({
            "description": "Sets the way a body's wood grain runs: a direction in the body's own coordinates (the coordinates of the component its shape is modeled in), kept as a unit vector; without along it is cleared and the grain runs along each face's longest side again (or along a Build panel's own Grain). Textures laid along the grain (the woods, plywoods and panels) follow it in the views, the renders and the exports: faces within 60 degrees of it take it, the faces across it show end grain. A move or an align that turns the body turns it too. Nothing is recomputed; one undo step unless nothing changes. Result: grain (the body's own direction), null when cleared.",
            "properties": {
                "uid": body("The body"),
                "along": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "A direction (any length) in the body's own coordinates the grain runs along, e.g. [0, 1, 0]"}
            },
            "required": ["uid"],
            "examples": [{"cmd": "set_body_grain", "uid": "F2.b0", "along": [0, 1, 0]},
                         {"cmd": "set_body_grain", "uid": "F2.b0"}]
        }),
        "set_joint_shown" => json!({
            "description": "The eye of a joint's or an as-built joint's row (mitcad#4351): its frames drawn in the view, display state the design keeps. Its component's Joints folder shown (set_folder_visible, folder joints) draws every joint of it whatever their own eyes say. One undo step unless nothing changes.",
            "properties": {
                "joint": feature_uid("The joint or as-built joint"),
                "shown": {"type": "boolean", "description": "Drawn or not"}
            },
            "required": ["joint", "shown"],
            "examples": [{"cmd": "set_joint_shown", "joint": "F7", "shown": true}]
        }),
        "add_display_state" => json!({
            "description": "Saves the display as it is now as a Display State in the design: View > Show's kinds (the whole design's and each occurrence's), the folders' eyes, Isolate, the Origin folder and the light bulbs of features, bodies and occurrences. One undo step unless nothing changes. Result: name.",
            "properties": {
                "name": text("Its name; the next free DisplayState<n> when left out"),
                "replace": flag(false, "Replace a state of the same name instead of refusing")
            },
            "required": [],
            "examples": [{"cmd": "add_display_state", "name": "Review"}]
        }),
        "apply_display_state" => json!({
            "description": "Brings a Display State back in one undo step: the display as saved and the saved light bulbs of the items still there; items added after it keep theirs.",
            "properties": {"name": display_state()},
            "required": ["name"],
            "examples": [{"cmd": "apply_display_state", "name": "Review"}]
        }),
        "rename_display_state" => json!({
            "description": "Renames a Display State; the named views that bring it follow.",
            "properties": {
                "name": display_state(),
                "new_name": {"type": "string", "minLength": 1, "description": "Its new name"}
            },
            "required": ["name", "new_name"],
            "examples": [{"cmd": "rename_display_state", "name": "Review", "new_name": "Customer"}]
        }),
        "delete_display_state" => json!({
            "description": "Deletes a Display State; the named views that brought it keep their cameras alone.",
            "properties": {"name": display_state()},
            "required": ["name"],
            "examples": [{"cmd": "delete_display_state", "name": "Review"}]
        }),
        "set_occurrence_origin_visible" => json!({
            "description": "The eye of an occurrence's Origin folder (mitcad#6001): the application draws that component's origin pale where the occurrence places it, whatever component is active, while View > Show > Origins, the root's Origin folder, the component's origins (set_folder_visible, folder origins), the occurrence's light bulb and Isolate show it; not picked in the view. Off by default; display state the design keeps, one undo step that recomputes nothing unless nothing changes. The document query lists the eyes that are on in display.occurrence_origins.",
            "properties": {
                "occurrence": text("The occurrence: its path from the root by uids or names (O1/O4, Arm:1/Pin:2), or its uid or name while it is placed in one place only; not the root"),
                "visible": {"type": "boolean", "description": "The component's origin drawn there or not"}
            },
            "required": ["occurrence", "visible"],
            "examples": [{"cmd": "set_occurrence_origin_visible", "occurrence": "O1", "visible": true},
                         {"cmd": "set_occurrence_origin_visible", "occurrence": "Arm:1/Pin:2", "visible": false}]
        }),
        "set_design_instructions" => json!({
            "description": "Sets the design's instructions for AI assistants (Markdown kept in the design file), or clears them with empty text. One undo step unless nothing changes. Text an agent writes is never shared with agents until the user reviews and approves it on this computer. Result: changed, empty, characters.",
            "properties": {
                "text": {"type": ["string", "null"], "description": "The instructions as Markdown; empty or null clears them"}
            },
            "required": [],
            "examples": [{"cmd": "set_design_instructions", "text": "- Keep a draft of at least 2 degrees."}]
        }),
        "accept_overlap" => {
            let [volume, depth] = overlap_limits();
            json!({
                "description": "Accepts overlaps that are meant (a press fit, a squeezed seal): the interference query then lists them under accepted, not under pairs, until they get larger or deeper than the limits or move to another place on the bodies. Each overlap is measured when the command runs. Accept only what the design intends, never to make a check pass. One undo step, saved with the design. Result: accepted (id, note, volume, depth, limits, every, names).",
                "properties": {
                    "pairs": {"type": "array", "minItems": 1, "items": {
                        "type": "object",
                        "properties": {"a": overlap_body(), "b": overlap_body()},
                        "required": ["a", "b"],
                        "additionalProperties": false
                    }, "description": "The pairs of bodies, as the interference query gives them (a and b with their occurrences)"},
                    "note": {"type": "string", "minLength": 1, "description": "Why the overlap is meant (H7/p6 press fit); an agent must give one"},
                    "every": flag(false, "Every placement of both bodies, also those added later, each with the same limits; else the two placements given"),
                    "volume_limit": volume,
                    "depth_limit": depth,
                    "threads": flag(true, "Take off what matching threads share by design first, as the interference query does")
                },
                "required": ["pairs", "note"],
                "examples": [
                    {"cmd": "accept_overlap", "pairs": [{"a": "F2.b0", "b": "F4.b0"}], "note": "H7/p6 press fit"},
                    {"cmd": "accept_overlap", "pairs": [{"a": {"body": "F2.b0", "occurrence": "O1"}, "b": {"body": "F4.b0", "occurrence": "O2"}}], "every": true, "note": "Dowel pins", "depth_limit": 0.02}
                ]
            })
        }
        "edit_accepted_overlap" => {
            let [volume, depth] = overlap_limits();
            json!({
                "description": "Changes the note or the limits of an accepted overlap; what was accepted stays as measured. One undo step unless nothing changes. Result: accepted.",
                "properties": {
                    "id": {"type": "integer", "minimum": 1, "description": "Its id in the interference query's accepted"},
                    "note": text("Why the overlap is meant"),
                    "volume_limit": volume,
                    "depth_limit": depth
                },
                "required": ["id"],
                "examples": [{"cmd": "edit_accepted_overlap", "id": 1, "depth_limit": 0.05}]
            })
        }
        "remove_accepted_overlap" => json!({
            "description": "Accepts overlaps no more: the interference query lists them under pairs again. Those accepted in a linked design are changed there. One undo step.",
            "properties": {
                "ids": {"type": "array", "minItems": 1, "items": {"type": "integer", "minimum": 1}, "description": "Their ids in the interference query's accepted"}
            },
            "required": ["ids"],
            "examples": [{"cmd": "remove_accepted_overlap", "ids": [1]}]
        }),
        _ => return None,
    };
    Some(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_analysis_lists_its_types_forms() {
        let add = spec("add_analysis").unwrap();
        assert_eq!(
            add["properties"]["def"]["oneOf"][0]["properties"]["type"]["const"],
            "section"
        );
    }
}
