// SPDX-License-Identifier: MIT
//! The JSON Schemas of the CAM commands (mitcad#1918): setups, their
//! operations, and the machines with their tool libraries kept with the
//! design, written from their fields in `core/model-api/src/cam.rs` and the
//! inputs of `core/model/src/cam/mod.rs` as [`super`] writes the others.
//! A setup's, an operation's, a machine's and a tool's nested fields are
//! listed here in brief; the reference section "CAM: setups, operations and
//! machines" gives each one's values.

use serde_json::{Value, json};

use super::{choice, object, text};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "cam_setup_add",
    "cam_setup_edit",
    "cam_setup_delete",
    "cam_setup_move",
    "cam_operation_add",
    "cam_operation_edit",
    "cam_operation_delete",
    "cam_operation_move",
    "cam_machine_put",
    "cam_machine_delete",
    "cam_tool_put",
    "cam_tool_delete",
    "cam_generate",
    // Posts of the user's own and the program last posted (mitcad#2838).
    "cam_my_post_put",
    "cam_my_post_delete",
    "cam_post_record",
    // Several machines in one undo step (mitcad#2839).
    "cam_machines_put",
    // A copy of an operation right after it (mitcad#3019).
    "cam_operation_duplicate",
    "cam_setup_sort_by_tool",
    // Edit as Sketch of a V-Carve's typed text (mitcad#5836).
    "cam_operation_text_to_sketch",
    // Copy and Paste of operations and of a whole setup.
    "cam_operations_paste",
    "cam_setup_paste",
];

/// Where posts of the user's own are described (mitcad#2838).
const MY_POST: &str = "model_reference {\"section\": \"CAM: posts of your own\"}";

/// Where the nested fields are described in full.
const SECTION: &str = "model_reference {\"section\": \"CAM: setups, operations and machines\"}";
/// Where the tool tables and the libraries are described (mitcad#2839).
const TOOLS: &str = "model_reference {\"section\": \"CAM: machine and tool libraries\"}";
/// Where a lathe, its tools and turning are described (mitcad#1869).
const TURNING: &str = "model_reference {\"section\": \"CAM: turning on a lathe\"}";

/// A CAM value: a number in the design's units or an expression with units.
fn cam_value(description: &str) -> Value {
    json!({
        "type": ["number", "string"],
        "description": format!("{description}: a number in mm, mm/min, rpm or degrees (the design's units), or an expression with units (\"0.25 in\", \"thickness + 1\")")
    })
}

/// A setup by its id or its name.
fn setup_ref(description: &str) -> Value {
    json!({
        "type": ["integer", "string"],
        "description": format!("{description}: its id (a number) or its name")
    })
}

/// An operation by its id.
fn operation_id(description: &str) -> Value {
    json!({"type": "integer", "minimum": 0, "description": description})
}

/// The machine a paste from another design brings.
fn pasted_machine() -> Value {
    json!({"type": "object", "description": "A machine with its tools put into the design first, as cam_machine_put puts it: the one the pasted operations cut on"})
}

/// A machine by its id.
fn machine_id(description: &str) -> Value {
    json!({"type": "string", "minLength": 1, "description": description})
}

/// A position in an order, from 0.
fn index(description: &str) -> Value {
    json!({"type": "integer", "minimum": 0, "description": description})
}

/// The words of the cutting groups, which name a stock material as commands
/// from before materials had their cutting values did: values, so in quotes.
const CUTTING_GROUPS: &str = r#""steel_1040", "steel_4140", "stainless_304", "stainless_316", "aluminium_6061", "aluminium_7075", "brass_c360", "copper_c110", "plastic", "softwood", "hardwood", "mdf", "plywood", "titanium_6al4v", "cast_iron_gray""#;

/// A stock material (mitcad#7215).
fn stock_material(description: &str) -> Value {
    json!({"type": ["object", "string", "null"],
           "properties": {"from": {"type": "string", "enum": ["body"]}, "material": {"type": "string"}},
           "additionalProperties": false,
           "description": format!("{description}. A cutting group's word ({CUTTING_GROUPS}) means the built-in material of that group")})
}

/// The library a setup's stock material comes from.
fn stock_library() -> Value {
    choice(
        &["base", "user", "project"],
        "The stock_material is that library's item, copied into the design (or its copy reused) in the same undo step",
    )
}

/// A setup's fields (`cam_setup_add`'s `setup`, `cam_setup_edit`'s
/// `changes`): each optional.
fn setup_fields(description: &str) -> Value {
    json!({
        "type": "object",
        "description": format!("{description}; each field optional, those given are set ({SECTION})"),
        "properties": {
            "name": text("Its name; default Setup <n>"),
            "bodies": {"type": "array", "description": "The bodies it machines: a body id (\"F2.b0\") or {\"body\", \"occurrence\"}; empty: every body but the stock body and the fixtures"},
            "fixtures": {"type": "array", "description": "The bodies that hold the stock (a vise, clamps, a plate), each as in bodies; never machined, and cam_generate and cam_playback tell where the cutter, shank, holder or spindle runs into one; [] clears them; not on a lathe"},
            "stock": object("{\"kind\": \"around_bodies\", \"side\", \"top\", \"bottom\"} (margins), on a mill {\"kind\": \"fixed\", \"x\", \"y\", \"z\", \"top\"} (a box) or {\"kind\": \"round\", \"diameter\", \"length\", \"axis\": \"x\", \"y\" or \"z\" (upright), \"top\"} (a round bar), or {\"kind\": \"body\", \"body\", \"occurrence\"}"),
            "wcs": object("The work coordinates: origin ({\"kind\": \"stock\", \"corner\"} or {\"kind\": \"point\", \"at\"}), z (a face, plane or axis reference), x (an axis reference), z_occurrence, x_occurrence; on a mill orientation (z_and_x, the default; z_and_y; x_and_y: the two axes given, the third follows), y (an axis reference), y_occurrence, flip_x, flip_y, flip_z (a given axis turned the other way, the axis that follows with it)"),
            "work_offset": {"type": "integer", "minimum": 1, "maximum": 6, "description": "The work offset, 1-6 (G54-G59); default 1"},
            "safe_height": cam_value("The safe height above the stock; default 15 mm"),
            "clamp_height": {"type": ["number", "string", "null"], "description": "Mill only: the Clamp Height, a work Z every move across that is not a cut goes at or above (clamps and screws that are not modeled); a number or an expression; null clears it; none by default"},
            "machine": {"type": ["string", "null"], "description": "One of the design's machines by its id; null clears it; default the design's only machine"},
            "dialect": {"type": ["string", "null"], "description": "The post-processor's dialect instead of the machine's; null clears it"},
            "post": object("The post settings (units: \"millimetres\" or \"inches\", canned_cycles, comments, preload_next_tool, ...)"),
            "probe_work_zero": {"type": "boolean", "description": "Probe the work zero before cutting"},
            "placement": {"type": ["array", "null"], "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Where the work zero is in machine coordinates [x, y, z] (mm), for the machine check; null clears it"},
            "visible": {"type": "boolean", "description": "Its toolpaths shown (the Browser's eye); default true"},
            "manual_code": {"type": "array", "maxItems": 64, "items": {"type": "object", "properties": {"name": {"type": "string"}, "after": {"type": "integer", "description": "The operation's id it follows; left out: the program's start"}, "text": {"type": "string", "description": "Its lines (at most 500)"}}, "required": ["text"], "additionalProperties": false}, "description": "A mill setup's manual G-code blocks, all of them (a lathe setup's are lathe.manual_code); [] clears them"},
            "patterns": {"type": "array", "maxItems": 100, "description": "Toolpath patterns (PT1, mill setups): runs of the setup's operations (standing together in its list) cut again at more places; all of them, [] clears them", "items": {"type": "object", "properties": {"name": {"type": "string"}, "operations": {"type": "array", "items": {"type": "integer"}, "description": "The operations' ids"}, "kind": {"type": "object", "description": "{\"type\": \"linear\", \"direction\": [x, y] (work XY, default [1, 0]), \"count\" (default 2), \"spacing\" (left out: the stock along the direction + 10 mm)}, {\"type\": \"grid\", the same and \"direction2\" (default [0, 1]), \"count2\", \"spacing2\"} or copies round an axis along the work Z {\"type\": \"circular\", \"axis\", \"count\", \"angle\" (default 360, spread over it as a circular pattern), \"rotate_copies\" (default true: each copy turned about the axis; false: only moved)}. A direction may be picked in the design instead: {\"at\": reference to a straight edge, sketch line, axis, plane or flat face (its normal), \"occurrence\", \"flip\"}; an axis is {\"at\": reference to a round edge, cylinder's face, axis or point, \"occurrence\"} or [x, y] in the work. Counts, spacings and the angle are numbers or expressions"}, "order": {"type": "string", "enum": ["by_operation", "preserve_order", "by_tool"], "description": "by_operation (default): each operation on every copy before the next; preserve_order: every operation on one copy before the next copy; by_tool: as by_operation, the operations sorted by tool first (as cam_setup_sort_by_tool, never one ahead of what it depends on)"}, "skipped": {"type": "array", "items": {"type": "integer"}, "description": "Copy numbers left out (1: the operations as they are); one past the last copy has no effect"}, "suppressed": {"type": "boolean"}, "work_offsets": {"type": "boolean", "description": "A work offset per copy (G55 for copy 2 of a setup in G54 ...) instead of shifted moves; not with copies that are turned"}}, "required": ["operations"]}},
            "stock_material": stock_material("What the stock is made of: {\"from\": \"body\"} (the Stock Body's material, else the setup's bodies' when they all have the same one; it follows them; a new setup's default) or {\"material\": \"<id>\"} (a material of the design or a built-in one, or with library that library's item). The operations' empty speeds take their tool's row for what it cuts like; null: not given")
        },
        "additionalProperties": false
    })
}

/// An operation's fields (`cam_operation_add`'s `operation`,
/// `cam_operation_edit`'s `changes`).
fn operation_fields(description: &str) -> Value {
    json!({
        "type": "object",
        "description": format!("{description}; the optional values null to clear ({SECTION})"),
        "properties": {
            "name": text("Its name; default the kind's next (Pocket 2)"),
            "kind": {"type": "object", "description": "{\"type\": \"facing\"}, {\"type\": \"contour\", \"side\": \"outside\" | \"inside\" | \"on\", \"width_of_cut\", \"height_of_cut\"} (for cam_cutting_calculate only, each {\"percent\": n} of the tool diameter or {\"length\": value}: width left out a full slot, height left out the step down), {\"type\": \"pocket\"}, {\"type\": \"drill\", \"peck\", \"chip_break\", \"canned_cycle\", \"cycle\": \"auto\" | \"drill\" | \"spot\" | \"dwell\" | \"peck\" | \"chip_break\" | \"tapping\" (with a tap tool; auto taps with a tap) | \"reaming\" (G85) | \"boring\" (G89 with the dwell) | \"stop_boring\" (out at the rapid, the spindle turning on; auto reams with a reamer, bores with a boring head), \"rigid_tapping\" (false: a floating holder; default true), \"already_drilled\" (true: no check that the setup's earlier operations drilled the holes for a tap, a reamer or a boring head), \"dwell\" (seconds), \"peck_reduction\", \"min_peck\", \"tip_through\", \"break_through\", \"holes\": {\"mode\": \"same_diameter\" | \"diameter_range\", \"min\", \"max\", \"same_depth\", \"same_top\", \"partial\"} (Hole Selection: more holes of the setup's bodies drilled after the picked ones)}, {\"type\": \"adaptive\", \"max_engagement\", \"rest\"} (degrees, more than 0 and less than 180; 45 when left out; rest {\"kind\": \"previous_operations\"} or {\"kind\": \"operation\", \"operation\"}: only what earlier operations left) or {\"type\": \"rest\", \"from_tool\", \"source\"} (source {\"kind\": \"bigger_tool\"} by default, {\"kind\": \"previous_operations\"} or {\"kind\": \"operation\", \"operation\"}: the stock as earlier operations of the setup cut it), or {\"type\": \"helical_bore\", \"pitch\", \"angle\" (degrees), \"finish\": {\"stock\", \"feed\"}, \"holes\" (as a drill's)} (round holes milled to size down a helix; its inputs holes' walls, circular edges or sketch circles), or {\"type\": \"trace\", \"sideways\": \"off\" | \"left\" | \"right\", \"axial_offset\", \"line_width\" (a V-bit's), \"one_way\", \"repeat\", \"preserve_order\", \"fade_in\", \"fade_out\" (how long an open line slopes down from Top at its start and up again at its end), \"fade_shape\": \"linear\" | \"smooth\"} (the tool along lines, open or closed: curves, edges, whole sketches and texts, each cut from its own height), or {\"type\": \"thread_mill\", \"thread\": {\"standard\", \"designation\"} or \"diameter\" and \"pitch\" with \"starts\" (left out: the picked holes' own thread), \"side\": \"inside\" | \"outside\", \"left_hand\", \"depth\", \"tip_radius\", \"passes\", \"constant_area\", \"spring_passes\", \"break_through\", \"holes\" (as a drill's), \"already_drilled\"} (a thread in drilled holes or on round bosses with a thread mill; its inputs holes' or bosses' walls, circular edges or sketch circles), or {\"type\": \"deburr\", \"edges\": \"picked\" (default) | \"all_but\" (all but its picked edges), \"width\", \"tip_offset\", \"min_angle\" (degrees), \"passes\", \"exclude_holes\": {\"min\", \"max\"} (diameters), \"only\": \"outside\" | \"holes\" (round ones), \"clearance\" (from the fixtures)} (a chamfer mill or a ball end mill breaks every sharp edge of the bodies it reaches from above, level or sloping; a lollipop or dovetail_mill, which needs a neck, those underneath from below, down through holes that earlier operations opened or beside the part; its inputs edges and bodies, none: all), or {\"type\": \"texture\", \"min_depth\", \"max_depth\", \"min_length\", \"max_length\", \"max_overlap\", \"variation\" (percent), \"angle\" (degrees), \"boundary_offset\", \"seed\", \"picked_curves\" (one stroke along each picked curve), \"follow_surface\", \"skip_air\"} (many short strokes of a ball end mill or a V-bit, the same for the same seed; its inputs areas, none: the stock's outline)", "properties": {"type": {"type": "string", "enum": ["facing", "contour", "pocket", "drill", "adaptive", "rest", "helical_bore", "trace", "thread_mill", "deburr", "texture"]}}, "required": ["type"]},
            "tool": {"type": "integer", "minimum": 1, "description": "The tool's number in the setup's machine's library"},
            "inputs": {"type": "array", "description": "What it cuts: {\"kind\": \"stock\"}, {\"kind\": \"face\", \"body\", \"face\"}, {\"kind\": \"region\", \"sketch\", \"region\"}, {\"kind\": \"edges\", \"body\", \"edges\"}, {\"kind\": \"curves\", \"sketch\", \"curves\"} or {\"kind\": \"point\", \"at\"}, each but the stock with its occurrence"},
            "depths": object("{top, bottom, step_down}, values"),
            "auto_bottom_from_selection": {"type": "boolean", "description": "On a mill, resolve an empty Bottom for Contour and Drill from the selected geometry. Default true when adding these operations; edits preserve the saved choice unless given, and older operations preserve stock-bottom behavior until opted in."},
            "heights": object("{clearance, retract}, values"),
            "cutting": object("{spindle_rpm, feed, plunge_feed, ramp_feed}, values; the tool's where left out; ramp_feed (ramps and helixes going down) empty: 70 % of the feed"),
            "stepover": cam_value("The stepover of facing, pocket offset loops, a helical bore's helices and the 3-axis operations; adaptive clearing and rest machining have none (null clears it)"),
            "stock_to_leave": cam_value("The stock to leave (null clears it)"),
            "direction": choice(&["climb", "conventional"], "The cutting direction"),
            "spindle": choice(&["cw", "ccw"], "The spindle's direction"),
            "coolant": choice(&["off", "flood", "mist", "air"], "The coolant"),
            "entry": {"type": ["object", "null"], "description": "{\"kind\": \"plunge\"}, {\"kind\": \"ramp\", \"angle\"} or {\"kind\": \"helix\", \"radius\", \"angle\"}; null clears it"},
            "tabs": {"type": ["object", "null"], "description": "Holding tabs of a contour, {count, width, height} (count tabs on each outline, 1 to 64), {spacing, width, height} (a tab about every spacing mm along each outline, at least one; a value more than 0) or {positions, width, height} (one tab for each {\"kind\": \"point\", \"at\"} on the outline it is nearest, centered at its nearest place; an outline without one has no tabs); shape \"flat\" (the default) or \"triangular\" (ramped up along the outline to height at the tab's middle and down again); null clears them"},
            "lead": {"type": ["object", "null"], "description": "Arcs into and out of a wall, {radius}; null clears it"},
            "suppressed": {"type": "boolean", "description": "Suppressed"}
        },
        "additionalProperties": false
    })
}

/// A CAM command's schema (fields without `cmd`).
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "cam_setup_add" => json!({
            "description": "Adds a CAM setup: one clamping of the stock. Result: setup (its id).",
            "properties": {
                "setup": setup_fields("The setup's fields; left out: every default"),
                "library": stock_library(),
                "project": text("The project library's folder")
            },
            "required": [],
            "examples": [{"cmd": "cam_setup_add", "setup": {"name": "Top", "safe_height": 10}}, {"cmd": "cam_setup_add"}]
        }),
        "cam_setup_edit" => json!({
            "description": "Changes a CAM setup's fields; {\"visible\"} alone shows or hides its toolpaths.",
            "properties": {
                "setup": setup_ref("The setup"),
                "changes": setup_fields("The fields to set"),
                "library": stock_library(),
                "project": text("The project library's folder")
            },
            "required": ["setup", "changes"],
            "examples": [{"cmd": "cam_setup_edit", "setup": 1, "changes": {"work_offset": 2, "dialect": null}}, {"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": {"from": "body"}}}, {"cmd": "cam_setup_edit", "setup": "Top", "changes": {"visible": false}}]
        }),
        "cam_setup_delete" => json!({
            "description": "Deletes a CAM setup with its operations.",
            "properties": {"setup": setup_ref("The setup")},
            "required": ["setup"],
            "examples": [{"cmd": "cam_setup_delete", "setup": 1}]
        }),
        "cam_setup_move" => json!({
            "description": "Moves a CAM setup in the order.",
            "properties": {
                "setup": setup_ref("The setup"),
                "index": index("Its place in the order, from 0")
            },
            "required": ["setup", "index"],
            "examples": [{"cmd": "cam_setup_move", "setup": 2, "index": 0}]
        }),
        "cam_operation_add" => json!({
            "description": "Adds an operation to a CAM setup. Result: operation (its id).",
            "properties": {
                "setup": setup_ref("The setup"),
                "operation": operation_fields("The operation's fields: kind and tool needed"),
                "index": index("Its place in the setup's order; last when left out")
            },
            "required": ["setup", "operation"],
            "examples": [{"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "pocket"}, "tool": 1, "inputs": [{"kind": "region", "sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}], "stepover": 2.5}}]
        }),
        "cam_operation_edit" => json!({
            "description": "Changes a CAM operation's fields, and with setup moves it into another setup in the same undo step: checked there as it will be, so the changes may name that setup's tool and points profile. A points profile it followed stays behind; without another one in the changes it follows the model. Router Edge milling moved without a tool takes the bit like its Router Edge's from that setup's machine.",
            "properties": {
                "operation": operation_id("The operation's id"),
                "setup": setup_ref("Another setup to move it into, last there; its own when left out"),
                "changes": operation_fields("The fields to set")
            },
            "required": ["operation", "changes"],
            "examples": [{"cmd": "cam_operation_edit", "operation": 4, "changes": {"tool": 2, "tabs": null}},
                         {"cmd": "cam_operation_edit", "operation": 4, "setup": 2, "changes": {"tool": 5, "turning": {"profile": 1}}},
                         {"cmd": "cam_operation_edit", "operation": 4, "changes": {"tabs": {"spacing": "100 mm", "width": "6 mm", "height": "2 mm"}}},
                         {"cmd": "cam_operation_edit", "operation": 4, "changes": {"tabs": {"positions": [{"kind": "point", "at": {"point": [20, 0, 10]}}], "width": "6 mm", "height": "2 mm", "shape": "triangular"}}}]
        }),
        "cam_operation_delete" => json!({
            "description": "Deletes a CAM operation.",
            "properties": {"operation": operation_id("The operation's id")},
            "required": ["operation"],
            "examples": [{"cmd": "cam_operation_delete", "operation": 4}]
        }),
        "cam_operation_move" => json!({
            "description": "Moves a CAM operation in its setup's order, or into another setup. Into another setup a turning operation that follows a points profile leaves it behind and follows none. Result: needs_picks (its name then, to choose its geometry; else empty).",
            "properties": {
                "operation": operation_id("The operation's id"),
                "setup": setup_ref("Another setup to move it into; its own when left out"),
                "index": index("Its place in the setup's order, from 0")
            },
            "required": ["operation", "index"],
            "examples": [{"cmd": "cam_operation_move", "operation": 4, "index": 0}, {"cmd": "cam_operation_move", "operation": 4, "setup": 2, "index": 1}]
        }),
        "cam_machine_put" => json!({
            "description": "Puts a machine with its tool library into the design, replacing the machine of its id. Result: machine (its id).",
            "properties": {
                "machine": {
                    "type": "object",
                    "description": format!("The machine: id (letters, digits, _ and -), machine {{name, controller (grbl, grblhal, reprapfirmware, millenniumos, mach3, mach4, linuxcnc, carvera, carvera_air, estlcam, haas_pre_ngc, masso, richauto_dsp, twotrees_ttc6050, centroid), travel {{min, max}} (mm, machine coordinates), spindle {{min_rpm, max_rpm, spin_up_seconds, nose_diameter, nose_length, power_kw}}, max_feed, rapid_feed (mm/min), max_feed_z (mm/min) and acceleration_z (mm/s², times only) for a slower Z axis (left out: as max_feed and acceleration; not on a lathe), rigidity (router, small, medium, heavy: the speeds and feeds calculator's cut sizes), zones, tool_changer, park, table (optional, drawn in the simulation only: {{kind t_slot with slots, pitch, width; or grid_plate with pitch, first [x, y], hole_diameter, counterbore [diameter, depth]; or bed; size [x, y, thickness], position [x, y, z] of its top front left corner in machine coordinates}}), lathe}}, tools {{tools}} ({SECTION}). A lathe has lathe {{turret_stations (1 to 99), chuck_diameter, chuck_length (mm), axes}} and a turning controller (fanuc_turning, linuxcnc_turning, linuxcnc_turning_t_station_offset, linuxcnc_turning_t_offset_station; cam_dialects lists them with lathe true); its travel and zones are in the lathe's axes: X the distance from the spindle axis (a radius, Y unused), Z along the spindle ({TURNING})"),
                    "properties": {
                        "id": {"type": "string", "pattern": "^[A-Za-z0-9_-]{1,64}$"},
                        "machine": {"type": "object"},
                        "tools": {"type": "object"},
                        "origin": {"type": "object"}
                    },
                    "required": ["id", "machine"]
                }
            },
            "required": ["machine"],
            "examples": [{"cmd": "cam_machine_put", "machine": {"id": "router", "machine": {
                "name": "Router", "controller": "grbl",
                "travel": {"min": [0, 0, -80], "max": [800, 600, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "nose_diameter": 52, "nose_length": 60},
                "max_feed": 5000, "rapid_feed": 8000}}},
                {"cmd": "cam_machine_put", "machine": {"id": "lathe", "machine": {
                "name": "Lathe", "controller": "fanuc_turning",
                "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
                "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                "max_feed": 5000, "rapid_feed": 20000,
                "lathe": {"turret_stations": 12, "chuck_diameter": 160, "chuck_length": 50}}}}]
        }),
        "cam_machine_delete" => json!({
            "description": "Deletes one of the design's machines; refused while a setup uses it.",
            "properties": {"machine": machine_id("The machine's id")},
            "required": ["machine"],
            "examples": [{"cmd": "cam_machine_delete", "machine": "router"}]
        }),
        "cam_tool_put" => json!({
            "description": "Puts a tool into a machine's tool library, replacing the tool of its number. Result: tool (as kept, in mm and degrees).",
            "properties": {
                "machine": machine_id("The machine's id"),
                "tool": {
                    "type": "object",
                    "description": format!("The tool; lengths and angles as values with units ({SECTION}). Milling tools on a mill, lathe tools on a lathe: the number is then the turret station (1 to 99), diameter the holder's size (a boring bar's diameter), flute_length the deepest the insert cuts (4 mm, a grooving insert's 5, a parting blade's 25 when left out), length the overhang ({TURNING})"),
                    "properties": {
                        "number": {"type": "integer", "minimum": 1, "maximum": 999, "description": "Its number"},
                        "name": text("Its name"),
                        "shape": {"type": "object", "description": "{\"kind\": \"flat\"}, {\"kind\": \"ball\"}, {\"kind\": \"bull\", \"corner_radius\"}, {\"kind\": \"drill\", \"point_angle\"}, {\"kind\": \"chamfer\", \"angle\", \"tip_diameter\"}, {\"kind\": \"engraver\", \"angle\", \"tip_diameter\"} or a router bit {\"kind\": \"router\", \"profile\" (straight, dovetail, chamfer, roundover, cove, ogee, bead or custom), \"radius\", \"angle\", \"quirk\", \"tip_diameter\" (cutting tip), \"bearing\" (guide diameter), \"points\" ([r, h] in mm of a custom profile)} on a mill; {\"kind\": \"turning\", \"nose_radius\"}, {\"kind\": \"boring\", \"nose_radius\"}, {\"kind\": \"grooving\", \"width\", \"nose_radius\", \"inside\"}, {\"kind\": \"parting\", \"width\"} or {\"kind\": \"threading\", \"angle\" (60), \"inside\"} on a lathe", "properties": {"kind": {"type": "string", "enum": ["flat", "ball", "bull", "drill", "chamfer", "engraver", "router", "turning", "boring", "grooving", "parting", "threading"]}}, "required": ["kind"]},
                        "diameter": cam_value("Its cutting diameter"),
                        "shank_diameter": cam_value("Its shank's diameter"),
                        "flute_length": cam_value("Its flute length; three diameters when left out"),
                        "length": cam_value("Its stick-out; the flute length and 5 mm when left out"),
                        "flutes": {"type": "integer", "minimum": 1, "description": "Its number of flutes"},
                        "holder": text("Its holder"),
                        "cutting": object("Its default {spindle_rpm, feed, plunge_feed}, values (a feed is a length per minute)"),
                        "cutting_data": {"type": "array", "description": "Its speeds per work material, [{material, spindle_rpm, feed, plunge_feed}] in rpm and mm/min (cam_cutting_calculate's row), each by a cutting group's word, for every material cut like it; left out, the tool it replaces keeps its own", "items": {"type": "object"}},
                        "design_cutting_data": {"type": "array", "description": "Its speeds for the design's materials with cutting values of their own, each by the material's id; never written into a tool library; left out, the tool it replaces keeps its own", "items": {"type": "object"}},
                        "insert": object("A turning tool's or boring bar's insert and holder: {insert (an ISO insert code, \"CNMG 120408\"), holder (an ISO holder code, \"PCLNR 2525 M12\", or a boring bar's, \"S25S-PCLNR 12\"), tip_angle, approach_angle (degrees), hand (right, left, neutral)}, each optional; a typed value wins over the code's, and the insert code's corner radius is the nose radius when none is given (model_reference {\"section\": \"CAM: a turning tool's insert and holder\"})"),
                        "min_bore": cam_value("The smallest bore (diameter) a boring bar or an inside grooving or threading tool goes into: cam_generate and cam_post say when an operation takes it into a narrower one"),
                        "offset": {"type": "integer", "minimum": 1, "maximum": 99, "description": "A lathe tool's offset number on the controller (its geometry and wear offsets: station 3 with offset 13 posts T0313); its station's number when left out (model_reference {\"section\": \"CAM: a lathe tool's own offset number\"})"}
                    },
                    "required": ["number", "shape", "diameter"],
                    "additionalProperties": false
                }
            },
            "required": ["machine", "tool"],
            "examples": [{"cmd": "cam_tool_put", "machine": "router", "tool": {"number": 1, "name": "6 mm flat", "shape": {"kind": "flat"}, "diameter": 6, "flutes": 2, "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}}},
                {"cmd": "cam_tool_put", "machine": "lathe", "tool": {"number": 2, "shape": {"kind": "parting", "width": "3 mm"}, "diameter": "20 mm"}}]
        }),
        "cam_tool_delete" => json!({
            "description": "Deletes a tool from a machine's tool library.",
            "properties": {
                "machine": machine_id("The machine's id"),
                "number": {"type": "integer", "minimum": 0, "description": "The tool's number"}
            },
            "required": ["machine", "number"],
            "examples": [{"cmd": "cam_tool_delete", "machine": "router", "number": 1}]
        }),
        "cam_generate" => json!({
            "description": "Computes the toolpaths of a setup (every setup when left out) and records each operation's fingerprint. Result: setups (each with its operations' state, cut_length, duration, moves and error, resolved_bottom and bottom_source for milling contours and drilling, optional warnings, and the machine check's findings).",
            "properties": {
                "setup": setup_ref("The setup; every setup when left out, the one the operations are in when they are given"),
                "operations": {"type": "array", "items": {"type": "integer", "minimum": 0}, "minItems": 1, "description": "Only these operations of one milling setup (their ids), each with every earlier operation of it; the later ones are not computed. Refused on a lathe setup or with an unknown operation"}
            },
            "required": [],
            "examples": [{"cmd": "cam_generate"}, {"cmd": "cam_generate", "setup": 1}, {"cmd": "cam_generate", "operations": [4]}],
            "restrictions": ["Toolpaths are not saved; the cam_toolpaths and cam_post queries compute them again."]
        }),
        "cam_my_post_put" => json!({
            "description": format!("Puts a post of your own into the design as id, replacing the post of that id (its version one up when it changed); a machine's controller my:<id> then writes with it. Result: controller (my:<id>) and version ({MY_POST})."),
            "properties": {
                "id": {"type": "string", "pattern": "^[A-Za-z0-9_-]{1,64}$", "description": "The post's id in the design"},
                "post": {
                    "type": "object",
                    "description": "The post as cam_my_post_template gives it: format mitcad-cam-post, revision, name, base and milling or turning with its lines",
                    "properties": {
                        "format": {"type": "string", "const": "mitcad-cam-post"},
                        "revision": {"type": "integer", "minimum": 1},
                        "version": {"type": "integer", "minimum": 0},
                        "name": text("Its name"),
                        "base": text("The built-in dialect it was copied from"),
                        "milling": {"type": "object"},
                        "turning": {"type": "object"}
                    },
                    "required": ["format", "revision", "name"]
                }
            },
            "required": ["id", "post"],
            "examples": [{"cmd": "cam_my_post_put", "id": "shop-grbl", "post": {"format": "mitcad-cam-post", "revision": 1, "name": "Shop grbl", "base": "grbl", "milling": {"extension": "nc"}}}]
        }),
        "cam_my_post_delete" => json!({
            "description": "Deletes one of the design's posts of your own; refused while a machine or a setup writes with it.",
            "properties": {"id": {"type": "string", "minLength": 1, "description": "The post's id"}},
            "required": ["id"],
            "examples": [{"cmd": "cam_my_post_delete", "id": "shop-grbl"}]
        }),
        "cam_post_record" => json!({
            "description": format!("Records the program a setup was posted to a file as: the next cam_post compares with it before writing ({MY_POST})."),
            "properties": {
                "setup": setup_ref("The setup"),
                "record": {
                    "type": "object",
                    "description": "cam_post's record (dialect, units, program, choices, mitcad) with the text written and the date (2026-12-01)",
                    "properties": {
                        "dialect": text("The dialect or post it was written in"),
                        "units": choice(&["millimetres", "inches"], "Its units"),
                        "program": text("cam_post's program fingerprint"),
                        "choices": text("cam_post's choices fingerprint"),
                        "mitcad": text("The MitCad that wrote it"),
                        "text": text("The program written"),
                        "date": text("The day it was written")
                    },
                    "required": ["dialect", "units", "program", "choices", "text"],
                    "additionalProperties": false
                }
            },
            "required": ["setup", "record"],
            "examples": [{"cmd": "cam_post_record", "setup": 1, "record": {"dialect": "grbl", "units": "millimetres", "program": "5d1c", "choices": "77a0", "text": "G21\nM30\n", "date": "2026-12-01"}}],
            "restrictions": ["It replaces the setup's earlier record; it does not write the file."]
        }),
        "cam_machines_put" => json!({
            "description": format!("Puts several machines with their tool libraries into the design as one undo step, each replacing the machine of its id, or none when one is refused; the operations on a machine that cut with a renumbered tool follow it to its new number. Result: machines (their ids). A renumber is refused when an operation that does not follow uses its new number, unless that number is in take_waiting ({TOOLS})"),
            "properties": {
                "machines": {
                    "type": "array",
                    "minItems": 1,
                    "description": "The machines, each as cam_machine_put takes it: id, machine, tools",
                    "items": {
                        "type": "object",
                        "properties": {
                            "id": {"type": "string", "pattern": "^[A-Za-z0-9_-]{1,64}$"},
                            "machine": {"type": "object"},
                            "tools": {"type": "object"},
                            "origin": {"type": "object"}
                        },
                        "required": ["id", "machine"]
                    }
                },
                "renumbered": {
                    "type": "array",
                    "description": "Tools given another number: {machine (its id), from, to}; the operations that cut with the tool follow it",
                    "items": {
                        "type": "object",
                        "properties": {
                            "machine": {"type": "string", "minLength": 1},
                            "from": {"type": "integer", "minimum": 0},
                            "to": {"type": "integer", "minimum": 1}
                        },
                        "required": ["machine", "from", "to"],
                        "additionalProperties": false
                    }
                },
                "take_waiting": {
                    "type": "array",
                    "items": {"type": "integer", "minimum": 1},
                    "description": "Numbers whose operations wait for a tool (none has the number) and take the tool renumbered to it"
                }
            },
            "required": ["machines"],
            "examples": [{"cmd": "cam_machines_put", "machines": [{"id": "router", "machine": {
                "name": "Router", "controller": "grbl",
                "travel": {"min": [0, 0, -80], "max": [800, 600, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "nose_diameter": 52, "nose_length": 60},
                "max_feed": 5000, "rapid_feed": 8000},
                "tools": {"tools": [{"number": 5, "name": "6 mm flat", "shape": {"kind": "flat"}, "diameter": 6,
                    "flute_length": 18, "length": 25}]}}],
                "renumbered": [{"machine": "router", "from": 1, "to": 5}]}]
        }),
        "cam_operation_duplicate" => json!({
            "description": "Copies a CAM operation with its values and references right after it in its setup (or into another setup at index, checked as a move into it is: its tool on that machine, the flips), named with the next free number (\" (2)\", \" (3)\"…) and not generated yet. A rest machining after a chosen operation and a V-Carve Clearance follow the same operation as the original; in another setup they follow none (cam_operations_paste copies several that follow each other), nor does a turning operation its points profile. Result: operation (the copy's id).",
            "properties": {
                "operation": operation_id("The operation's id"),
                "setup": setup_ref("Another setup to put the copy in; right after the operation when left out"),
                "index": index("The copy's place in that setup's order, from 0; last when past the end")
            },
            "required": ["operation"],
            "examples": [{"cmd": "cam_operation_duplicate", "operation": 4}, {"cmd": "cam_operation_duplicate", "operation": 4, "setup": 2, "index": 0}]
        }),
        "cam_setup_sort_by_tool" => json!({
            "description": "Sorts a mill setup's operations by tool, as one undo step, so the program changes tools fewer times: never one ahead of an operation it depends on (an earlier one cutting where it cuts with another tool, the one a rest machining follows, an earlier one of its tool). Nothing moves past an operation with manual G-code after it, a suppressed one or a rest machining of the previous operations; a pattern's operations move together. Needs the setup's toolpaths (refused when one fails). Result: changed, tool_changes, tool_changes_before, kept (each operation left apart from the others of its tool: operation, after (the operation it stays after) and why: cuts_there, rest, manual_code, suppressed or rest_previous).",
            "properties": {"setup": setup_ref("The setup")},
            "required": ["setup"],
            "examples": [{"cmd": "cam_setup_sort_by_tool", "setup": 1}]
        }),
        "cam_operation_text_to_sketch" => json!({
            "description": "Edit as Sketch of a V-Carve's typed text: makes the operation's typed text a sketch of its own in the design's root, on the work plane at the text's height (a text along an edge or curve along a fixed construction copy of it), and replaces the typed text by that sketch's whole text, so the V-Carve carves the same and follows edits of the sketch. One undo step. Result: sketch, text.",
            "properties": {"operation": operation_id("The V-Carve operation's id; it must have a typed text")},
            "required": ["operation"],
            "examples": [{"cmd": "cam_operation_text_to_sketch", "operation": 4}]
        }),
        "cam_operations_paste" => json!({
            "description": format!("Puts copies of CAM operations into a setup, as one undo step: this design's (operations) with their picks (a points profile only within its setup), or another design's (copied) without what names something of that design (picks but the stock, holding tabs at picked positions, a points profile; an operation that cuts a Router Edge is left out). Copies made together follow each other (a rest machining its chosen operation, a V-Carve Clearance its V-Carve); beside its original a copy keeps following the same operation, else it follows none. Give operations or copied. Result: setup, operations (the copies' ids), and by name follows_none (choose the operation to follow), needs_picks, needs_tabs, left_out, patterns_left_out (a pasted setup's) ({SECTION})"),
            "properties": {
                "setup": setup_ref("The setup the copies go into"),
                "operations": {"type": "array", "items": {"type": "integer", "minimum": 0}, "description": "Operations of this design by their ids; pasted in their setups' order"},
                "copied": {"type": "array", "items": {"type": "object"}, "description": "Operations of another design, each whole as that design's cam_operations gives it (its id is only for what follows it); its tool is a number on this setup's machine"},
                "index": index("The first copy's place in the setup's order, from 0; last when left out"),
                "machine": pasted_machine()
            },
            "required": ["setup"],
            "examples": [{"cmd": "cam_operations_paste", "setup": 2, "operations": [3, 4]}, {"cmd": "cam_operations_paste", "setup": 1, "index": 0, "copied": [{"id": 3, "name": "Pocket 1", "kind": {"type": "pocket"}, "tool": 1}]}]
        }),
        "cam_setup_paste" => json!({
            "description": format!("Makes a copy of a CAM setup with its operations, toolpath patterns and manual G-code, last among the setups, as one undo step: a setup of this design (setup) whole, or another design's (copied) without its bodies, fixtures, work zero and the operations' picks (a toolpath pattern's picked direction or axis comes in numbers; a pattern whose axis was not found is left out: patterns_left_out). What names an operation (a rest machining, a V-Carve Clearance, a pattern, manual G-code) names its copy. Give setup or copied. Result: setup (the copy's id), operations, follows_none, needs_picks, needs_tabs and left_out as cam_operations_paste gives them ({SECTION})"),
            "properties": {
                "setup": setup_ref("The setup of this design to copy"),
                "copied": {"type": "object", "description": "A setup of another design, whole as that design's cam_setups gives it; its machine must be in this design or come as machine"},
                "name": text("The copy's name; the next free one when left out"),
                "machine": pasted_machine()
            },
            "required": [],
            "examples": [{"cmd": "cam_setup_paste", "setup": 1}, {"cmd": "cam_setup_paste", "copied": {"id": 1, "name": "Top", "operations": []}, "name": "Top (copy)"}]
        }),
        _ => return None,
    };
    Some(spec)
}
