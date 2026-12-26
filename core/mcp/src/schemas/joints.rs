// SPDX-License-Identifier: MIT
//! The JSON Schemas of joints, motion links, gear and belt drives and
//! motion studies (mitcad#1918): the commands of
//! `core/model-api/src/joints.rs`, `link_gears` (`gears.rs`), `drives.rs`
//! and `motion.rs`, written from their fields as [`super`] writes the
//! others. The drift test `core/model-tests/api/src/mcp_schema_tests.rs`
//! checks them against the API.

use serde_json::{Value, json};

use super::{choice, feature_uid, flag, id, ids, object, text, value_input};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "add_joint",
    "add_as_built_joint",
    "add_rigid_group",
    "drive_joint",
    "drag_occurrence",
    "add_constraint_set",
    "add_motion_link",
    "link_gears",
    "add_gear_pair",
    "add_belt_drive",
    "add_motion_study",
    "edit_motion_study",
    "delete_motion_study",
    "set_study_key",
    "remove_study_key",
    "play_study",
    "add_contact_set",
    "edit_contact_set",
    "delete_contact_set",
    // Gear Drive (mitcad#2608).
    "add_gear_drive",
    "edit_gear_drive",
];

/// A Gear Drive's definition (`gear_drives.rs`).
fn gear_drive() -> Value {
    json!({"type": "object", "description": "The drive: type (planetary, gear_train, rack_pinion, bevel_pair), module (mm), face_width (mm), optional pressure_angle and helix_angle (radians) and backlash (mm), contact_set; a planetary set's sun_teeth, planet_teeth, planets, fixed (ring, sun or carrier), sun_bore, planet_bore, rim, carrier_thickness; a gear train's teeth (in order) with compound, stage_gap and bore; a rack and pinion's pinion_teeth, rack_teeth, rack_height and bore; a bevel pair's teeth (two) and shaft_angle. model_reference {\"section\": \"Gear Drive\"}"})
}

/// A joint's kinds (`JointKind`).
const KINDS: &[&str] = &[
    "rigid",
    "revolute",
    "slider",
    "cylindrical",
    "pin_slot",
    "planar",
    "ball",
];

/// The free motions of a joint (`Motion`).
const MOTIONS: &[&str] = &["tx", "ty", "tz", "rx", "ry", "rz"];

/// What a motion's value is.
const MOTION_VALUES: &str = "keyed by motion (tx, ty, tz: mm; rx, ry, rz: radians), each a number or an expression (\"30 deg\")";

fn kind() -> Value {
    choice(KINDS, "The joint's kind: its free motions")
}

fn slide_axis() -> Value {
    json!({"type": "string", "enum": ["x", "y", "z"], "default": "z", "description": "A slider's axis in the joint's frame"})
}

fn motion(description: &str) -> Value {
    choice(MOTIONS, description)
}

/// A place in the component's coordinates, mm.
fn vec3(description: &str) -> Value {
    json!({"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"},
           "description": format!("{description}: [x, y, z] in mm")})
}

/// A joint's origin: [`line_origin`] with the optional direction of an
/// origin on a point (`OriginInput::direction`, mitcad#3185 and
/// mitcad#5360). The slide's line refuses one (`check_slide_direction`),
/// so only a joint's own origins take it.
fn origin(description: &str) -> Value {
    let mut origin = line_origin(description);
    origin["properties"]["direction"] = json!({
        "type": "object",
        "description": "Only for an origin on a point (a vertex, a sketch point, the origin point or a construction or fixed point) or on an edge (a straight edge's middle, a circular edge's center): its z axis points along this geometry of the same component, a reference, so the frame turns when that geometry turns. The x axis is then the default for that z; frame_override applies after it",
        "properties": {
            "geometry": {"type": ["string", "object"], "description": "Geometry with an axis or a plane, named as an origin's geometry is: a straight edge (from its start to its end), a circular edge, a sketch line, an origin, construction or fixed axis, a cylindrical, conical or toroidal face, or a planar face (its outward normal), an origin, construction or fixed plane or a joint origin (its normal); a point or a body is refused"},
            "reverse": flag(false, "The z axis points the other way")
        },
        "required": ["geometry"],
        "additionalProperties": false
    });
    origin
}

/// A joint's `offset_from` (mitcad#5789): per offset a pair of references,
/// one on each side.
fn offset_from() -> Value {
    let pair = |field: &str| {
        let side = |which: &str| {
            let mut r = line_origin(&format!(
                "On origin {which}'s occurrence: a planar face, an origin, construction or fixed plane, a joint origin, a point, a circular edge (its center) or an axis square to {field}'s direction"
            ));
            if let Some(p) = r["properties"].as_object_mut() {
                p.remove("frame_override");
            }
            r
        };
        json!({
            "type": "object",
            "description": format!("{field} measured from b to a along the joint's axis, where the joint places its frame (its free motions at 0): 0 keeps two faces flush whatever the parts' sizes"),
            "properties": {"a": side("A"), "b": side("B")},
            "required": ["a", "b"],
            "additionalProperties": false
        })
    };
    json!({
        "type": "object",
        "description": "What x_offset, y_offset and offset are measured from, each optional; without one an offset is the plain value along the joint's axis",
        "properties": {
            "x_offset": pair("x_offset"),
            "y_offset": pair("y_offset"),
            "offset": pair("offset")
        },
        "additionalProperties": false
    })
}

/// A joint origin: geometry of an occurrence, with an optional frame
/// override.
fn line_origin(description: &str) -> Value {
    json!({
        "type": "object",
        "description": description,
        "properties": {
            "occurrence": {"type": "string", "default": "", "description": "The occurrence by a path from the joint's component, uids or names (\"O1/O4\", \"Arm:1\"); \"\" or left out: the component's own geometry"},
            "geometry": {"type": ["string", "object"], "description": "The geometry the frame is on: an origin plane, axis or point (\"xy\", \"z\", \"origin\"), a construction feature (\"F5\"), or an object naming a face, edge or vertex of a body ({\"body\", \"face\"}), a sketch's curve or point ({\"sketch\", \"curve\"}, {\"sketch\", \"point\"}); model_reference {\"section\": \"Joints\"}"},
            "frame_override": {"type": "object", "description": "The frame moved or turned: origin, z_axis, x_axis, shift ([x, y, z] each, all optional); relative: {origin, z_axis, x_axis, nearest} in the resolved frame's own axes instead (BUILD's parts on a plane or a face); thread_end: the threaded end of the other side stands in this hole or on this round end (its Gap)",
                "properties": {"origin": {"type": "array"}, "z_axis": {"type": "array"}, "x_axis": {"type": "array"}, "shift": {"type": "array"},
                    "relative": {"type": "object", "properties": {"origin": {"type": "array"}, "z_axis": {"type": "array"}, "x_axis": {"type": "array"}, "nearest": {"type": "boolean"}}, "additionalProperties": false},
                    "thread_end": {"type": "boolean"}},
                "additionalProperties": false}
        },
        "required": ["geometry"],
        "additionalProperties": false
    })
}

/// The limits of the free motions.
fn limits() -> Value {
    json!({"type": "object", "description": format!("The free motions' limits, {MOTION_VALUES}: {{\"min\", \"max\", \"rest\"}} each, all optional"),
           "propertyNames": {"enum": MOTIONS}})
}

/// The values free motions are driven to.
fn position() -> Value {
    json!({"type": "object", "description": format!("The values the free motions are driven to, {MOTION_VALUES}"),
           "propertyNames": {"enum": MOTIONS}})
}

fn component() -> Value {
    text("The component (uid or name) it goes into; the active component when left out")
}

fn joint() -> Value {
    text("A joint by its uid or name")
}

fn study() -> Value {
    text("The motion study by its name")
}

/// A side of a motion link.
fn link_side(description: &str) -> Value {
    json!({
        "type": "object",
        "description": description,
        "properties": {
            "joint": joint(),
            "motion": motion("The joint's motion"),
            "occurrence": text("A joint of a flexible occurrence's component: that occurrence (uid or name), placed in the link's component")
        },
        "required": ["joint", "motion"],
        "additionalProperties": false
    })
}

/// A study key's flexible occurrence (mitcad#4955).
fn key_occurrence() -> Value {
    text(
        "A joint of a flexible occurrence's component: that occurrence (uid or name), which the key moves alone; left out: the design's own joint",
    )
}

/// A key of a motion study.
fn key() -> Value {
    json!({
        "type": "object",
        "properties": {
            "joint": joint(),
            "motion": motion("The joint's motion"),
            "occurrence": key_occurrence(),
            "points": {"type": "array", "items": {"type": "array", "minItems": 2, "maxItems": 2, "prefixItems": [{"type": "number"}, {"type": ["number", "string"]}]},
                       "description": "[step, value] points: the value (mm or radians, or an expression) at that step"}
        },
        "required": ["joint", "motion", "points"],
        "additionalProperties": false
    })
}

/// A part of a pair: a feature definition without its type.
fn pair_part(kind: &str) -> Value {
    json!({"type": "object", "description": format!("A {kind} definition as add_feature's def takes it, without type (model_reference {{\"feature\": \"{kind}\"}}), usually with its at placement")})
}

fn names() -> Value {
    json!({"type": "array", "minItems": 2, "maxItems": 2, "items": {"type": "string"}, "description": "The two features' names [first, second]"})
}

/// A joints, drives or motion command's schema (fields without `cmd`).
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "add_joint" => json!({
            "description": "Adds a joint: origin a on geometry of one occurrence joined to origin b on another's. Result: uid, name, parameters, state, solved.",
            "properties": {
                "kind": kind(),
                "slide_axis": slide_axis(),
                "a": origin("The first origin (the occurrence that moves)"),
                "b": origin("The second origin"),
                "x_offset": value_input("An offset along the joint's x axis as angle turns it"),
                "y_offset": value_input("An offset along the joint's y axis as angle turns it"),
                "offset": value_input("An offset along the joint's z axis"),
                "angle": value_input("An angle about the joint's z axis"),
                "flip": flag(false, "Flips the joint's z axis"),
                "limits": limits(),
                "position": position(),
                "start": {"type": "object", "description": format!("The motions' values where the joint starts, {MOTION_VALUES} (numbers only)"),
                          "propertyNames": {"enum": MOTIONS}},
                "name": text("Its name; default the next Joint<n>"),
                "component": component(),
                "name_by_kind": flag(false, "Without a name: named after its kind (Revolute1) instead of Joint<n>"),
                "offset_from": offset_from(),
                "gap": value_input("Between two threaded ends (connection points with a thread): how far the outside thread's shoulder stays off the inside thread's rim, 0 or more; left out, the ends' default gap")
            },
            "required": ["kind", "a", "b"],
            "examples": [
                {"cmd": "add_joint", "kind": "revolute", "a": {"occurrence": "Arm:1", "geometry": "z"}, "b": {"geometry": "z"}},
                {"cmd": "add_joint", "kind": "slider", "slide_axis": "x", "a": {"occurrence": "Carriage:1", "geometry": "xy"}, "b": {"geometry": "xy"},
                 "limits": {"tx": {"min": 0, "max": "stroke"}}, "position": {"tx": 10}, "name": "Slide"}
            ]
        }),
        "add_as_built_joint" => json!({
            "description": "Joins two occurrences where they are; an origin sets the frame of the free motions. Result: uid, name, parameters, state, solved.",
            "properties": {
                "kind": kind(),
                "slide_axis": slide_axis(),
                "a": text("The first occurrence: a path from the joint's component, uids or names"),
                "b": text("The second occurrence"),
                "origin": origin("The frame of the free motions"),
                "limits": limits(),
                "position": position(),
                "name": text("Its name"),
                "component": component(),
                "slide_direction": line_origin("A slider's line: a straight edge, a sketch line or an axis whose direction the slide_axis is turned along"),
                "slide_reverse": flag(false, "Slides the other way along slide_direction")
            },
            "required": ["kind", "a", "b"],
            "examples": [{"cmd": "add_as_built_joint", "kind": "revolute", "a": "Arm:1", "b": "Base:1", "origin": {"occurrence": "Arm:1", "geometry": "z"}}]
        }),
        "add_rigid_group" => json!({
            "description": "Adds a rigid group: occurrences that move as one. Result: uid, name.",
            "properties": {
                "occurrences": ids("Two or more occurrences (uids or names, or paths from the group's component), each listed once: those placed in it, parts of its Flexible placements (a path through them), or both: members at different levels make a group across levels, joined per level and the levels held to each other"),
                "name": text("Its name"),
                "component": component()
            },
            "required": ["occurrences"],
            "examples": [{"cmd": "add_rigid_group", "occurrences": ["Bolt:1", "Nut:1"], "name": "Fastener"}]
        }),
        "drive_joint" => json!({
            "description": "Drives a joint's free motions. Result: uid, parameters, state, values; contact and warnings when a contact set stopped it.",
            "properties": {
                "joint": joint(),
                "values": {"type": "object", "description": format!("The values, {MOTION_VALUES}; null takes a motion's value away"),
                           "propertyNames": {"enum": MOTIONS}},
                "occurrence": text("A flexible occurrence: the joint of its component driven for it alone")
            },
            "required": ["joint", "values"],
            "examples": [{"cmd": "drive_joint", "joint": "Revolute1", "values": {"rz": "30 deg"}}]
        }),
        "drag_occurrence" => json!({
            "description": "Drags an occurrence as far as its joints let it. Result: what moved and the joints' values.",
            "properties": {
                "occurrence": text("The occurrence: a path from the root (\"O1/O3\", \"Hinge:1/Arm:1\") or a uid or name"),
                "point": vec3("The point dragged, on the occurrence; its origin when left out"),
                "from": vec3("Where the contact sets are checked from: the last joint_drag answer's reached of the same drag; the point when left out"),
                "target": vec3("Where the point is dragged to; give target or ray, not both"),
                "ray": {"type": "object", "description": "The pointer's ray instead of target, in the occurrence's parent's coordinates: the point goes where the joints let it lie nearest the ray",
                        "properties": {"origin": vec3("A point of the ray"), "direction": vec3("Its direction")},
                        "required": ["origin", "direction"], "additionalProperties": false}
            },
            "required": ["occurrence"],
            "examples": [{"cmd": "drag_occurrence", "occurrence": "Arm:1", "point": [50, 0, 0], "target": [40, 30, 0]}]
        }),
        "add_constraint_set" => json!({
            "description": "Adds a constraint set: rows that hold occurrences against each other. Result: uid, name, parameters, state, solved.",
            "properties": {
                "rows": {"type": "array", "minItems": 1, "items": {"type": "object",
                    "description": "A row: type (align, angle, center, tangent, insert, insert_axis), a and b (origins {occurrence, geometry, frame_override}, occurrences also by names), optional a2, b2, offset, angle, flip, limits {min, max, rest}, lock_rotation; model_reference {\"section\": \"Assembly constraints\"}",
                    "properties": {"type": {"type": "string", "enum": ["align", "angle", "center", "tangent", "insert", "insert_axis"]}},
                    "required": ["type", "a", "b"]}},
                "name": text("Its name"),
                "component": component()
            },
            "required": ["rows"],
            "examples": [{"cmd": "add_constraint_set", "rows": [{"type": "align", "a": {"occurrence": "Bracket:1", "geometry": "xy"}, "b": {"geometry": "xy"}, "offset": 5}]}]
        }),
        "add_motion_link" => json!({
            "description": "Adds a motion link: one joint's motion follows another's. Result: uid, name, parameters, state, solved.",
            "properties": {
                "a": link_side("The leading motion"),
                "b": link_side("The following motion"),
                "coupling": {"type": "object", "description": "How b follows a, by its type: ratio {ratio}, gear {ra, rb, internal}, rack_pinion {radius}, screw {lead} (a size is a value or round geometry {occurrence, geometry}), cam {profile, follower, tip}; model_reference {\"section\": \"Motion links\"}",
                             "properties": {"type": {"type": "string", "enum": ["ratio", "gear", "rack_pinion", "screw", "cam"]}},
                             "required": ["type"]},
                "reverse": flag(false, "Reverses the following motion"),
                "offset": value_input("b's value where a's is zero"),
                "as_built": {"type": "boolean", "description": "Without an offset: keep the joints where they are (the default for every coupling but a cam)"},
                "name": text("Its name"),
                "component": component(),
                "name_by_kind": flag(false, "Without a name: named after its type (Gears1, RackPinion1, Screw1, Ratio1, Cam1) instead of MotionLink<n>")
            },
            "required": ["a", "b", "coupling"],
            "examples": [{"cmd": "add_motion_link", "a": {"joint": "Revolute1", "motion": "rz"}, "b": {"joint": "Slider1", "motion": "tz"}, "coupling": {"type": "ratio", "ratio": 2}}]
        }),
        "link_gears" => json!({
            "description": "Links a gear with the gear it meshes with: the motion link of their joints worked out from the gears. Result: as add_motion_link.",
            "properties": {
                "gear": feature_uid("The gear feature that meshes with another"),
                "name": text("The link's name")
            },
            "required": ["gear"],
            "examples": [{"cmd": "link_gears", "gear": "F3"}]
        }),
        "add_gear_pair" => json!({
            "description": "Adds two gears in one undo step, the second meshing with the first; when either is refused, neither. Result: uids, names.",
            "properties": {
                "first": pair_part("gear"),
                "second": pair_part("gear"),
                "component": component(),
                "names": names(),
                "mesh_angle": value_input("A crown gear pair's (the first a crown gear): the direction of its pinion along the crown's radius, the gear_pair candidate's mesh_angle")
            },
            "required": ["first", "second"],
            "examples": [{"cmd": "add_gear_pair",
                          "first": {"kind": "spur", "module": 1, "teeth": 20, "face_width": 8, "operation": "new_body"},
                          "second": {"kind": "spur", "module": 1, "teeth": 40, "face_width": 8, "operation": "new_body"},
                          "names": ["Pinion", "Wheel"]}],
            "restrictions": ["The second gear must not have a mesh_with of its own: it gets the first's.",
                             "mesh_angle only when the first is a crown gear; its pinion then has no at of its own."]
        }),
        "add_belt_drive" => json!({
            "description": "Adds two pulleys in one undo step; when either is refused, neither. Result: uids, names.",
            "properties": {
                "first": pair_part("pulley"),
                "second": pair_part("pulley"),
                "component": component(),
                "names": names(),
                "mesh_angle": value_input("Not for pulleys (refused): a crown gear pair's field, shared with add_gear_pair")
            },
            "required": ["first", "second"],
            "examples": [{"cmd": "add_belt_drive",
                          "first": {"kind": "toothed", "profile": "gt2_2mm", "teeth": 20, "belt_width": 6, "operation": "new_body"},
                          "second": {"kind": "toothed", "profile": "gt2_2mm", "teeth": 40, "belt_width": 6, "center": [60, 0], "operation": "new_body"}}],
            "restrictions": ["mesh_angle is refused: a belt drive's pulleys take no mesh angle."]
        }),
        "add_motion_study" => json!({
            "description": "Adds a motion study: joints' motions keyed at steps. Result: name.",
            "properties": {
                "name": text("Its name, unique; default Study<n>"),
                "steps": {"type": "integer", "minimum": 1, "description": "Its number of steps; default the standard count"},
                "keys": {"type": "array", "default": [], "items": key(), "description": "Its keys"}
            },
            "required": [],
            "examples": [{"cmd": "add_motion_study", "name": "Swing", "steps": 100,
                          "keys": [{"joint": "Revolute1", "motion": "rz", "points": [[0, 0], [100, "90 deg"]]}]}]
        }),
        "edit_motion_study" => json!({
            "description": "Renames a motion study, changes its steps or replaces its keys. Result: name.",
            "properties": {
                "name": study(),
                "new_name": text("Its new name"),
                "steps": {"type": "integer", "minimum": 1, "description": "Its number of steps"},
                "keys": {"type": "array", "items": key(), "description": "Its keys, replacing all"}
            },
            "required": ["name"],
            "examples": [{"cmd": "edit_motion_study", "name": "Swing", "new_name": "Open", "steps": 50}]
        }),
        "delete_motion_study" => json!({
            "description": "Deletes a motion study.",
            "properties": {"name": study()},
            "required": ["name"],
            "examples": [{"cmd": "delete_motion_study", "name": "Swing"}]
        }),
        "set_study_key" => json!({
            "description": "Keys a joint's motion at a step of a study (Add Key). Result: joint, motion, step, value; occurrence for a flexible occurrence's key.",
            "properties": {
                "study": study(),
                "joint": joint(),
                "motion": motion("The joint's motion"),
                "occurrence": key_occurrence(),
                "step": {"type": "number", "description": "The step"},
                "value": value_input("The value; where the joint is when left out")
            },
            "required": ["study", "joint", "motion", "step"],
            "examples": [{"cmd": "set_study_key", "study": "Swing", "joint": "Revolute1", "motion": "rz", "step": 50, "value": "45 deg"}]
        }),
        "remove_study_key" => json!({
            "description": "Removes a joint motion's key at a step, or every key of the motion.",
            "properties": {
                "study": study(),
                "joint": joint(),
                "motion": motion("The joint's motion"),
                "occurrence": key_occurrence(),
                "step": {"type": "number", "description": "The step; every key of the motion when left out"}
            },
            "required": ["study", "joint", "motion"],
            "examples": [{"cmd": "remove_study_key", "study": "Swing", "joint": "Revolute1", "motion": "rz", "step": 50}]
        }),
        "play_study" => json!({
            "description": "Moves the joints to a study's values at a step. Result: the joints' values, study, step; contact when a contact set stopped it.",
            "properties": {
                "study": study(),
                "step": {"type": "number", "description": "The step"}
            },
            "required": ["study", "step"],
            "examples": [{"cmd": "play_study", "study": "Swing", "step": 25}]
        }),
        "add_contact_set" => json!({
            "description": "Adds a contact set: occurrences whose bodies stop each other's motion. Result: name.",
            "properties": {
                "name": text("Its name, unique; default the next Contact<n> (Contact1, Contact2, ...)"),
                "occurrences": ids("Its occurrences (paths of uids or names)"),
                "suppressed": flag(false, "Suppressed")
            },
            "required": ["occurrences"],
            "examples": [{"cmd": "add_contact_set", "name": "Stops", "occurrences": ["Arm:1", "Base:1"]}]
        }),
        "edit_contact_set" => json!({
            "description": "Renames a contact set, replaces its occurrences or suppresses it.",
            "properties": {
                "name": id("The contact set by its name"),
                "new_name": text("Its new name"),
                "occurrences": ids("Its occurrences, replacing all"),
                "suppressed": {"type": "boolean", "description": "Suppressed"}
            },
            "required": ["name"],
            "examples": [{"cmd": "edit_contact_set", "name": "Stops", "suppressed": true}]
        }),
        "delete_contact_set" => json!({
            "description": "Deletes a contact set.",
            "properties": {"name": id("The contact set by its name")},
            "required": ["name"],
            "examples": [{"cmd": "delete_contact_set", "name": "Stops"}]
        }),
        // Gear Drive (mitcad#2608).
        "add_gear_drive" => json!({
            "description": "Adds a gear drive in one undo step: a component of its own holding each moving member (gears, a planetary set's carrier) as a component on a revolute joint (a rack on a slider, the fixed member on a rigid joint), with motion links that keep the teeth in mesh. Result: component, occurrence, name, members, joints, links, input (the joint to drive), contact_set, made, values.",
            "properties": {
                "drive": gear_drive(),
                "name": text("The drive's component; default after its type"),
                "transform": object("Where the drive goes in the active component, as create_component takes it")
            },
            "required": ["drive"],
            "examples": [{"cmd": "add_gear_drive",
                          "drive": {"type": "planetary", "module": 1, "face_width": 8, "sun_teeth": 18,
                                    "planet_teeth": 30, "planets": 3}}]
        }),
        "edit_gear_drive" => json!({
            "description": "Makes a gear drive again from a changed definition, in one undo step; its component and occurrence stay. Refused while other features use its members. Result: as add_gear_drive.",
            "properties": {
                "component": id("The drive's component, or one of its members, by uid or name"),
                "drive": gear_drive()
            },
            "required": ["component", "drive"],
            "examples": [{"cmd": "edit_gear_drive", "component": "Planetary Drive",
                          "drive": {"type": "planetary", "module": 1, "face_width": 8, "sun_teeth": 24,
                                    "planet_teeth": 30, "planets": 3}}]
        }),
        _ => return None,
    };
    Some(spec)
}
