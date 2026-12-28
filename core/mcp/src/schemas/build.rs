// SPDX-License-Identifier: MIT
//! The JSON Schemas of the BUILD tab's commands (mitcad#1918): the
//! `BuildCommand` variants of `core/model-api/src/build.rs` with their
//! inputs in `core/model-build/src/place.rs` (`PlaceInput`, `EditInput`),
//! `connect.rs` (`ConnectInput`, `PanelInput`) and `swap.rs`
//! (`SwapInput`), written as [`super`] writes the others. MCP permits
//! some of them only in their model form (`classes.rs`,
//! `command_class_with`): a part from a source the design has.

use serde_json::{Value, json};

use super::{flag, id, ids, object, text, value_input};

/// The commands with a schema here, in the enum's order.
pub(super) const COMMANDS: &[&str] = &[
    "build_place",
    "build_edit",
    "build_connect",
    "build_panel",
    "build_remove",
    "build_swap_fasteners",
    "build_upgrade",
    // End caps of profiles (mitcad#2243).
    "build_end_cap",
    "build_piping",
    "build_piping_edit",
    // Panel joints (mitcad#2604).
    "build_panel_joint",
    // Mount Component (mitcad#4345): the setup and the holes brought along.
    "build_mount_setup",
    "build_mount_refresh",
    // A mount dissolved into separate features (mitcad#4578).
    "build_mount_dissolve",
    // A mount removed, its component kept (mitcad#4578).
    "build_mount_remove",
    // A shaft mounted into a hole (mitcad#4605).
    "build_mount_shaft",
    // A mount taken out of its set (mitcad#7328).
    "build_mount_take_out",
];

/// Where BUILD's reference describes the fields.
const REFERENCE: &str =
    "model_reference {\"section\": \"BUILD: profile assemblies\"} (its Commands and Placement)";

/// MCP's form of a placing command: a source the design has, no library
/// read.
const SOURCE_ONLY: &str = "MCP runs it only with part.source, a source the design has (\"S1\": the library_parts query lists them); a part read from a library (part.library, url, rev) is refused.";

/// The `set` of `build_mount_dissolve` and `build_mount_remove`
/// (mitcad#7328).
const MOUNTS_ASKED: &str = "true: every mount of its operation (build_mounts' operation); false: this mount alone; left out: this mount with those of its repeated or patterned set, one of a series alone";

/// The part a command places (`PartInput`).
fn part(description: &str) -> Value {
    json!({
        "type": "object",
        "description": format!("{description}: {{\"source\": \"S<n>\", \"config\"}} reuses a source of the design (a library part is {{\"library\", \"url\", \"rev\", \"component\", \"config\"}}, which MCP refuses)"),
        "properties": {
            "source": {"type": "string", "pattern": "^S[0-9]+$", "description": "A source of the design"},
            "config": text("Its configuration row (a size); left out: the source's default"),
            "component": text("A library's component"),
            "library": text("A library"),
            "url": text("The library's address"),
            "rev": text("The library's version"),
            "parameters": object("Values of its options by name (expressions of the design's parameters); the command's own parameters win")
        },
        "additionalProperties": false
    })
}

/// Where a part goes (`PlaceAt`).
fn at(description: &str) -> Value {
    json!({
        "type": "object",
        "description": format!("{description}; the fields are in the reference's Placement"),
        "properties": {
            "occurrence": text("A path from the BUILD host (uids or names); \"\" for its own geometry"),
            "geometry": text("What was picked: a face or a frame of a placed part, or for the first part a plane, a point or a face; left out: grounded at point"),
            "point": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}, "description": "Where it was picked, in the host's coordinates, mm"},
            "place": {"type": "string", "enum": ["auto", "side", "end", "parallel"], "default": "auto", "description": "A side or an end; auto: the pick decides; parallel: along the profile picked, a long face on its side (mitcad#2201)"},
            "offset": value_input("On a side: the offset from `from`; on a turned end: the new part's end from the target's outer side"),
            "from": {"type": "string", "enum": ["a", "b", "middle", "gap"], "default": "a", "description": "What offset is measured from on a side"},
            "direction": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}, "description": "On an end: the new part's axis; for the first part the axis it runs along (+Z)"},
            "snap": {"type": "number", "description": "The app's least snap distance, mm"},
            "across": {"type": "string", "enum": ["middle", "slot"], "default": "middle", "description": "In parallel: centered on the side picked, or on the slot picked or nearest point"}
        },
        "additionalProperties": false
    })
}

/// A length: a value, or bound to what the part's ray meets.
fn length(description: &str) -> Value {
    json!({
        "description": format!("{description}: a value, or {{\"bind\": {{\"occurrence\", \"geometry\"}}, \"mode\": \"face\"/\"centre\"/\"through\", \"add\"}}, or to a picked face {{\"mode\": \"to_face\", \"face\": {{\"occurrence\", \"geometry\"}}, \"offset\"}}, or in parallel the target's {{\"match\": \"target\"}}"),
        "type": ["number", "string", "object"]
    })
}

fn parameters() -> Value {
    object("Other source parameters by name: values or expressions")
}

/// A BUILD command's schema (fields without `cmd`).
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "build_place" => json!({
            "description": format!("Places a part: a profile on a side or an end of another, a mate on a frame, or the first part on a plane, point or face. Result: component, occurrence, name, features, joint, bound, adds, warnings, place. {REFERENCE}."),
            "properties": {
                "part": part("The part"),
                "at": at("Where it goes"),
                "rotate": value_input("Its turn about its axis: 0, 90, 180 or 270 deg"),
                "flip": flag(false, "The other end first"),
                "length": length("Its length; left out: the source's default"),
                "mitre": {"type": "object", "description": "A miter at the corner: {\"angle\", \"cut\": \"new\"/\"existing\"/\"shared\"/\"none\"}", "properties": {"angle": value_input("The miter's angle"), "cut": {"type": "string", "enum": ["new", "existing", "shared", "none"], "default": "new"}}, "additionalProperties": false},
                "tilt": value_input("On a side: the lean along the host, -80 to 80 deg, positive towards its end B"),
                "parameters": parameters(),
                "name": text("Its name"),
                "to": object("A member by two points: where it ends (at.point its start); the reference's Members by two points"),
                "lie": object("How a member by two points lies about its axis"),
                "spacing": object("The member repeated as a spacing set; the reference's Spacing sets"),
                "grade": text("The part's own grade (a timber member's)"),
                "along": object("A member along a straight edge, lying on a face beside it, or along one sketch line; the reference's Members along an edge"),
                "lines": object("One member along each picked sketch line ({\"curves\": [sketch lines or sketches], \"chain\", \"align\", \"corners\": \"mitre\" (default), \"butt\" or \"none\"}), the joints' conditions kept with them; the reference's Along sketch lines"),
                "limits": {"type": "object", "description": "A part that slides on another (a carriage on its rail): its travel limits", "properties": {"min": value_input("Min: where its frame may slide to nearest the rail's end A, from end A; null or left out: flush with end A"), "max": value_input("Max: the farthest, from end A; null or left out: flush with end B, following the rail's length")}, "additionalProperties": false}
            },
            "required": ["part"],
            "examples": [
                {"cmd": "build_place", "part": {"source": "S1", "config": "48x148"}, "at": {"point": [200, 0, 100]}},
                {"cmd": "build_place", "part": {"source": "S1"}, "at": {"occurrence": "C3", "place": "side", "offset": 100, "from": "middle"}, "rotate": "90 deg"}
            ],
            "restrictions": [SOURCE_ONLY]
        }),
        "build_edit" => json!({
            "description": format!("Edits a placed part. Result: changed (offset, from, rotate, flip, slot, fasteners, detached, length, bound, tilt, ends, config, parameters, machining, limits, joint, along, part, frame, corners; a frame along sketch lines edited with set: frame with its members, and warnings for the joints its corners could not make as asked; warnings and clashes when a connector's fasteners touch after flip, slot, fasteners or a fastener's new size). {REFERENCE}."),
            "properties": {
                "component": id("The part's component (uid or name)"),
                "at": {"type": "object", "description": "Its place again: offset, from (a, b, middle, gap), point (a member by two points: its start), across (in parallel: middle, slot)", "properties": {"offset": value_input("The offset"), "from": {"type": "string", "enum": ["a", "b", "middle", "gap"]}, "point": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}}, "across": {"type": "string", "enum": ["middle", "slot"]}}, "additionalProperties": false},
                "rotate": value_input("Its turn about its axis"),
                "flip": {"type": "boolean", "description": "Which end meets; a slot connector: its legs swapped between the two profiles from where the default puts them (its side wall on the other edge)"},
                "slot": {"type": "integer", "minimum": 1, "description": "A slot connector on a side with two or more slots: the slot it goes on, counted from 1 by the slot frames' numbers"},
                "length": length("Its length: a value detaches, a bind binds"),
                "ends": {"type": "object", "description": "Its end cuts: {\"a\": {\"angle\", \"tilt\"}, \"b\": ...}; null squares an end, left out keeps it"},
                "tilt": value_input("A part on a side: its tilt again; 0 squares it"),
                "config": text("Its configuration row"),
                "parameters": parameters(),
                "machining": {"type": "array", "description": "The part's own end machining, replacing the whole list ([] takes it away): [{\"end\": \"a\"/\"b\", \"hole\": {\"diameter\", \"depth\", \"thread\"}}]", "items": {"type": "object"}},
                "spacing": object("The spacing set it is in: its fields changed"),
                "grade": {"type": ["string", "null"], "description": "Its own grade; null clears it"},
                "grain": {"type": ["string", "null"], "enum": ["width", "height", null], "description": "A panel's grain: along its width or height; null: along its longer side (mitcad#2604)"},
                "edge_banding": {"type": ["object", "null"], "description": "A panel's edge banding: its banded edges (width_1, width_2 along its width; height_1, height_2 along its height) and the band's thickness in mm (default 1, at most 10); null or no edges: none (mitcad#2604)", "properties": {"edges": {"type": "array", "items": {"type": "string", "enum": ["width_1", "width_2", "height_1", "height_2"]}}, "thickness": {"type": "number", "exclusiveMinimum": 0, "maximum": 10}}, "additionalProperties": false},
                "cuts": {"type": "string", "enum": ["refit"], "description": "refit: its joinery cut anew from where the members are"},
                "to": object("A member by two points: its end again"),
                "lie": object("A member by two points: its lie again"),
                "frame": object("The timber frame it is in, laid out again with these fields"),
                "along": object("A member along an edge: its edge, face and offsets; along a sketch line also its align"),
                "shared_mitre": {"type": "string", "enum": ["a", "b"], "description": "On its own: the shared miter at this end with the profile end it meets, as a corner placement makes; of two profiles along sketch lines kept as the joint's condition \"mitre\""},
                "limits": {"type": "object", "description": "A part that slides on another (a carriage on its rail): its travel limits again, both sent (each null for its default)", "properties": {"min": value_input("Min: where its frame may slide to nearest the rail's end A, from end A; null or left out: flush with end A"), "max": value_input("Max: the farthest, from end A; null or left out: flush with end B, following the rail's length")}, "additionalProperties": false},
                "joint": {"type": "object", "description": "On its own: the condition of the joint an end of a profile along a sketch line is in, kept with the joint (the build_end_meets query reports it); the reference's Joint conditions", "properties": {"end": {"type": "string", "enum": ["a", "b"]}, "condition": {"type": "string", "enum": ["mitre", "butt", "square", "near_side", "far_side"], "description": "An L: \"mitre\", \"butt\" or \"square\"; a T: \"near_side\", \"far_side\" or \"square\""}, "through": id("A butt: the profile that runs through (this one or the other); left out, the one that does now, else the one placed first")}, "required": ["end", "condition"], "additionalProperties": false},
                "part": part("Another part for a member along a sketch line or an edge, its row config (mitcad#5579)"),
                "set": {"type": "boolean", "description": "Every member of the frame along sketch lines the part is in, edited together: their part, config and parameters (mitcad#5579); the frame's own component as component does the same"},
                "corners": {"type": "string", "enum": ["mitre", "butt", "none"], "description": "With set (or the frame's own component): every joint of the frame along sketch lines treated anew as a placing with these corners treats it, alone or with part or config (mitcad#5893)"},
                "fasteners": {"type": "boolean", "description": "A connector's, on its own: false takes its nuts and screws off, true puts them into it anew where it stands (read from its library, which MCP refuses)"}
            },
            "required": ["component"],
            "examples": [
                {"cmd": "build_edit", "component": "C2", "at": {"offset": 100, "from": "a"}},
                {"cmd": "build_edit", "component": "C2", "length": 600, "ends": {"a": null}},
                {"cmd": "build_edit", "component": "C2", "set": true, "part": {"source": "S2"}, "config": "60x40x3"}
            ],
            "restrictions": ["MCP refuses the forms that read a library: with frame (a timber frame laid out again), with spacing.fastener, with fasteners true, or with a part read from a library (give part.source)."]
        }),
        "build_connect" => json!({
            "description": format!("Connects the members of a junction with a connector or fastener, or cuts joinery. A slot connector's fasteners go into its holes, moved along elongated ones so that their heads keep clear of each other. Result: component, occurrence, adds, warnings (and cuts with joint; members and count with slot each; clashes with the fasteners that still touch and their overlap in mm). {REFERENCE}."),
            "properties": {
                "junction": id("A junction (an id from the build_junctions query); a post base names end instead"),
                "part": part("The connector or wood fastener; left out with joint"),
                "fasteners": flag(true, "Its fasteners too"),
                "machining": flag(true, "The holes it needs"),
                "name": text("Its name"),
                "count": {"type": "integer", "minimum": 0, "description": "How many screws or nails (default 2)"},
                "side": {"type": "string", "enum": ["x+", "x-", "y+", "y-"], "description": "An angle bracket's side of member a"},
                "flip": {"type": "boolean", "description": "A slot connector: its legs swapped between the two profiles from where the default puts them (its side wall on the other edge); build_preview's leans says which way its body leans"},
                "slot": {"description": "A slot connector on a side with two or more slots: the slot (counted from 1 by the slot frames' numbers), or each (one connector on each slot, one undo step); left out, the first slot across the side", "oneOf": [{"type": "integer", "minimum": 1}, {"type": "string", "enum": ["each"]}]},
                "end": object("A post base's member end"),
                "joint": {"type": "object", "description": "Joinery instead of a part", "properties": {"kind": {"type": "string", "enum": ["housing", "notch", "half_lap"]}, "depth": value_input("The cut's depth"), "on": {"type": "string", "enum": ["a", "b"], "description": "The member a notch is cut in"}}, "required": ["kind"], "additionalProperties": false}
            },
            "required": [],
            "examples": [
                {"cmd": "build_connect", "junction": "C5:end_a|C3:face_xp", "part": {"source": "S2"}},
                {"cmd": "build_connect", "junction": "C7:end_b|C6:side", "joint": {"kind": "half_lap"}}
            ],
            "restrictions": [format!("{SOURCE_ONLY} Joinery (joint) reads no library.")]
        }),
        "build_panel" => json!({
            "description": format!("Places a panel on a face or a slot frame of the frame's profiles. Result: component, occurrence, bound, fits, adds. {REFERENCE}."),
            "properties": {
                "at": at("Where it goes: a face or a slot frame of one of the frame's profiles"),
                "part": part("The panel"),
                "thickness": value_input("Its thickness, for a part whose thickness is a parameter"),
                "parameters": parameters(),
                "name": text("Its name"),
                "faces": {"type": "array", "description": "A sheet on a face: more faces it covers, each {\"occurrence\", \"geometry\"}", "items": {"type": "object"}}
            },
            "required": ["at", "part"],
            "examples": [
                {"cmd": "build_panel", "at": {"occurrence": "C1", "point": [0, 0, 300]}, "part": {"source": "S3"}, "thickness": 6}
            ],
            "restrictions": [SOURCE_ONLY]
        }),
        "build_remove" => json!({
            "description": format!("Removes a placed part and what it adds. Result: removed (components, features, detached, freed), notices. {REFERENCE}."),
            "properties": {
                "component": id("The part's component (uid or name)"),
                "set": flag(false, "The whole spacing set it is in")
            },
            "required": ["component"],
            "examples": [{"cmd": "build_remove", "component": "C2"}]
        }),
        "build_swap_fasteners" => json!({
            "description": "Swaps fasteners in place for another fastener; a connector's keep clear of each other along elongated holes. Result: the swapped components, their sizes, warnings and designation, and clashes with the fasteners that still touch. model_reference {\"section\": \"BUILD: choosing and swapping fasteners\"}.",
            "properties": {
                "fasteners": ids("The fasteners to swap (components)"),
                "part": part("The fastener they become; its config the size (left out: a wood fastener sized from the members it joins, another its default row)")
            },
            "required": ["fasteners", "part"],
            "examples": [{"cmd": "build_swap_fasteners", "fasteners": ["C41", "C42"], "part": {"source": "S4", "config": "M6x16"}}],
            "restrictions": [SOURCE_ONLY]
        }),
        "build_upgrade" => json!({
            "description": format!("Places again by the current rule the slot connectors and fasteners the first placing rule placed, and sets right the fasteners held by a mount frame the wrong way round. Result: upgraded, count (and warnings and clashes when their fasteners touch). {REFERENCE}."),
            "properties": {},
            "required": [],
            "examples": [{"cmd": "build_upgrade"}]
        }),
        // End caps of profiles (mitcad#2243).
        "build_end_cap" => json!({
            "description": "Closes ends of profiles cut to length (tubes, bars, slot profiles) with plates of their outer sections, each cap a part of its own joined to its end; an end that has a cap has it changed. One undo step. Result: caps (component, occurrence, member, end, name, designation, new), count; refusals in words (a mitered end, a part on the end, an inset or chamfer that does not fit). The build_end_caps query previews them and lists the caps. model_reference {\"section\": \"End caps\"}.",
            "properties": {
                "ends": {
                    "type": "array",
                    "minItems": 1,
                    "description": "The ends to cap: a BUILD part (uid or name; an end cap stands for its member's end) and its end",
                    "items": {
                        "type": "object",
                        "properties": {
                            "component": id("The part's component (uid or name)"),
                            "end": {"type": "string", "enum": ["a", "b"], "description": "Its end A or B"}
                        },
                        "required": ["component", "end"],
                        "additionalProperties": false
                    }
                },
                "thickness": value_input("The plate's thickness, greater than 0"),
                "inset": value_input("How far the plate is set in from the outside of the section; left out: flush"),
                "ratio": value_input("Or the inset as a share of the thickness (0.2); not with inset"),
                "chamfer": value_input("The plate's corners chamfered, at least the section's corner round; left out or 0: none"),
                "direction": {"type": "string", "enum": ["outward", "inward"], "default": "outward", "description": "outward: the plate past the end; inward: the member cut back by the thickness and the plate in its place"}
            },
            "required": ["ends", "thickness"],
            "examples": [
                {"cmd": "build_end_cap", "ends": [{"component": "C2", "end": "a"}, {"component": "C2", "end": "b"}], "thickness": 5},
                {"cmd": "build_end_cap", "ends": [{"component": "C2", "end": "b"}], "thickness": "5 mm", "inset": 1, "chamfer": 6, "direction": "inward"}
            ]
        }),
        // Panel joints (mitcad#2604).
        "build_panel_joint" => json!({
            "description": "Joins a BUILD panel's edge that lies on another BUILD part's face: the other part loses a dado, a rabbet or a groove (kept in its cuts), and the panel's width or height grows by the depth so that the part in the joint is part of its size (a tongue: the panel also loses the shoulders beside it); the panel's other edges stay where they are. One undo step. Result: kind, panel, into, parameter, size (the new value), depth, cut (kind, size, depth), shoulders, features. Refusals in words (an edge that does not meet the other part, a fixed size, a joint through the other part, a tongue as thick as the panel). model_reference {\"section\": \"Panel joints\"}.",
            "properties": {
                "panel": id("The panel whose edge goes into the joint (uid or name)"),
                "into": id("The part it goes into (uid or name)"),
                "kind": {"type": "string", "enum": ["dado", "rabbet", "tongue_and_groove"], "description": "dado: the whole edge in a housing; rabbet: the same at the other part's edge, open there; tongue_and_groove: a tongue along the edge in a groove"},
                "depth": value_input("How far the joint goes into the other part, greater than 0"),
                "thickness": value_input("tongue_and_groove: the tongue's thickness, less than the panel's"),
                "offset_thickness": value_input("tongue_and_groove: the tongue's middle from the panel's middle, across it (default 0)"),
                "clearance": value_input("The gap on each side of what goes into the cut (default 0.1 mm)")
            },
            "required": ["panel", "into", "kind", "depth"],
            "examples": [
                {"cmd": "build_panel_joint", "panel": "C4", "into": "C3", "kind": "dado", "depth": 6},
                {"cmd": "build_panel_joint", "panel": "C5", "into": "C3", "kind": "tongue_and_groove", "depth": 8, "thickness": 6}
            ]
        }),
        // Mount Component (mitcad#4345).
        "build_mount_setup" => json!({
            "description": "Gives a component of the design its mount setup for Mount Component: the flat face it lies on and its mount holes, picked on its bodies, stored as mount:<name> joint origins of the component (a face frame, and hole frames with their diameters). One undo step. Result: component, face (feature, name), holes (feature, name, diameter). Refusals in words: no bodies or only meshes, a face that is not flat, a hole not square to the face, a hole picked twice, a face name in use. The build_mount_holes query lists the face's holes. model_reference {\"section\": \"Mount Component\"}.",
            "properties": {
                "component": id("The component (uid or name)"),
                "face": {"type": "object", "description": "The flat face it lies on: {\"body\", \"face\"} of one of its bodies"},
                "holes": {"type": "array", "minItems": 1, "description": "Its mount holes on that face: each a round edge (its rim, {\"body\", \"edge\"}) or a hole's face ({\"body\", \"face\"})", "items": {"type": "object"}},
                "name": text("The face frame's name; left out: base (the holes are hole_1, hole_2, ...)")
            },
            "required": ["component", "face", "holes"],
            "examples": [
                {"cmd": "build_mount_setup", "component": "Bracket", "face": {"body": "F2.b0", "face": "F2:bottom"}, "holes": [{"body": "F2.b0", "face": "F3:side1"}]}
            ]
        }),
        "build_mount_refresh" => json!({
            "description": "Brings a mounted component's holes along after a later timeline step moved it: its linked points and holes move to the marker, so that they are cut where it is now. One undo step. Result: component and, with set, refreshed (the components whose holes were moved). The build_mounts query says which mounts are out of date. model_reference {\"section\": \"Mount Component\"}.",
            "properties": {
                "component": id("The mounted component (uid or name)"),
                "set": flag(false, "Every mount of its operation (build_mounts' operation) that is out of date, in the same undo step")
            },
            "required": ["component"],
            "examples": [{"cmd": "build_mount_refresh", "component": "Bracket"}]
        }),
        // A mount dissolved (mitcad#4578).
        "build_mount_dissolve" => json!({
            "description": "Dissolves a mount: the mounted component's Build record is dropped and everything the mount made is kept as it is (the component's joint, the linked points, the holes, the screws, washers and nuts as fasteners of their own), so that each can be edited on its own; Mount Component no longer edits them and build_mount_edit refuses the component. With set false it alone, the others of its set staying joined; with set true every mount of its operation; left out: it and the mounts of its repeated or patterned set. One undo step. Result: component, dissolved (the components), features (those kept), hardware. Refused in words for a component that is not mounted. model_reference {\"section\": \"Mount Component\"}.",
            "properties": {
                "component": id("The mounted component (uid or name)"),
                "set": {"type": "boolean", "description": MOUNTS_ASKED}
            },
            "required": ["component"],
            "examples": [
                {"cmd": "build_mount_dissolve", "component": "Bracket"},
                {"cmd": "build_mount_dissolve", "component": "Bracket", "set": false}
            ]
        }),
        // A mount removed (mitcad#4578).
        "build_mount_remove" => json!({
            "description": "Removes a mount and keeps its component: everything the mount made goes (the joint that placed the component, the linked points, the holes cut into the profile, the screws, washers and nuts), with the features that depend on them; the component stays where it was, unmounted. With set false that mount alone, the others of its set staying joined; with set true every mount of its operation; left out: it and the mounts of its repeated or patterned set. One undo step. Result: component, unmounted (the components), removed {features, components}. Refused in words for a component that is not mounted. model_reference {\"section\": \"Mount Component\"}.",
            "properties": {
                "component": id("The mounted component (uid or name)"),
                "set": {"type": "boolean", "description": MOUNTS_ASKED}
            },
            "required": ["component"],
            "examples": [
                {"cmd": "build_mount_remove", "component": "Bracket"},
                {"cmd": "build_mount_remove", "component": "Bracket", "set": true}
            ]
        }),
        // A shaft mounted into a hole (mitcad#4605).
        "build_mount_shaft" => json!({
            "description": "Mounts a component as a shaft into a hole of any body of the design: its round face (or its shaft mount frame) goes coaxially into the hole's round wall or rim, its tip into the hole from the side the hole opens on, flush with the mouth at depth 0. One joint in the Build host (revolute by default, rigid with an angle about the axis); nothing is cut. A component mounted as a shaft already is mounted again (its edit), its shaft and hole kept when left out. With series it joins the operation of another mounted component (build_mounts' operation), which the timeline shows as one cell. One undo step. Result: component, occurrence, joint, warnings (a shaft larger than the hole, or smaller by more than the clearance; deeper than a blind hole). The build_mount_shaft_preview query previews it. model_reference {\"section\": \"Mount Component: a shaft into a hole\"}.",
            "properties": {
                "component": id("The component to mount (uid or name)"),
                "shaft": object("The shaft's round face on the component ({\"body\", \"face\"}); left out: its shaft mount frame, or in an edit the face its record keeps"),
                "hole": object("The hole: {\"occurrence\" (the path from the Build host to the hole's component, \"\" for the host's own bodies), \"geometry\" (the hole's round face, its rim or the joint origin of its mount frame) or \"frame\" (the name of its mount frame), \"point\" (the click in the Build host, which picks the end of a hole open at both ends)}; an edit keeps its record's when left out"),
                "depth": value_input("How far the tip goes into the hole past its mouth, mm; negative: out of it; 0 (flush) when left out"),
                "joint": {"type": "string", "enum": ["revolute", "rigid"], "description": "revolute (the shaft turns freely about its axis, the default) or rigid"},
                "angle": value_input("A rigid joint's turn about the axis (a number in radians or a text with its unit)"),
                "flip": flag(false, "The round face's other end into the hole"),
                "clearance": value_input("How much smaller than the hole the shaft may be without a warning, mm (0.5 when left out)"),
                "series": id("A component mounted by Mount Component (uid or name) whose operation this mount joins, on a profile or as a shaft; a shaft that is in it already stays one mount of it"),
                "point": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "The preview's only; the command refuses it"}
            },
            "required": ["component"],
            "examples": [
                {"cmd": "build_mount_shaft", "component": "Rod", "shaft": {"body": "F4.b0", "face": "F4:side0"}, "hole": {"occurrence": "Block:1", "geometry": {"body": "F2.b0", "face": "F3:wall"}}, "depth": 5},
                {"cmd": "build_mount_shaft", "component": "Pin", "hole": {"occurrence": "Block:1", "frame": "bore"}, "series": "Rod"}
            ]
        }),
        // A mount taken out of its set (mitcad#7328).
        "build_mount_take_out" => json!({
            "description": "Takes one mount out of the operation that made it with others (a Count set, a pattern's copies or one panel's series; build_mounts' operation): it becomes a mount of its own, with its place, joint, holes and screws as they are, edited by build_mount_edit alone. The others stay joined: without the first the next one leads them, a Count set without one from between (build_mounts' breaks_spacing) becomes a series of mounts at their own places, and one left alone is a single mount. Nothing is moved. One undo step. Result: component, rest (the components that stay), rest_kind (repeat, pattern or series; null for one alone). Refused in words for a component that is not mounted or is mounted on its own. model_reference {\"section\": \"Mount Component\"}.",
            "properties": {
                "component": id("The mounted component (uid or name)")
            },
            "required": ["component"],
            "examples": [{"cmd": "build_mount_take_out", "component": "Bracket"}]
        }),
        // Piping (mitcad#7161).
        "build_piping" => json!({
            "description": "Places a piping component of the libraries on this computer (pipe, elbow, tee, reducer, flange and so on), joined by one of its ends to the picked end of a placed one, a round end, a hole, a flat face or a plane; without `at` it goes to the origin. One undo step. The choices left out are the first possible, the size and the way of joining the picked end's. Result: component, occurrence, joint, bound_length (a pipe with `to`), set (the matching flange, gasket, washers, bolts and nuts), welds, next {occurrence, frame} (the free end the line goes on from), warnings (what no library has, walls that differ). Refused in words when nothing fits. The build_piping_choices query gives what can be chosen and build_piping_ends the free ends. model_reference {\"section\": \"Piping\"}.",
            "properties": {
                "choice": piping_choice(),
                "at": object("What it is joined to: {\"occurrence\" (the path from the active component), \"frame\" (a pipe end's name) or \"geometry\" (a round face, a circular edge, a flat face, a plane), \"point\" (the click)}"),
                "rotate": value_input("The turn about the line (a number in radians or a text with its unit); 0 lies along an axis of the component; between two flanges it is kept to whole bolt holes"),
                "depth": value_input("The distance of the two ends by the way of joining: a thread's gap, the insertion depth, the root gap or the gasket's thickness; left out: the components' own"),
                "length": value_input("A pipe's length; left out: its design's"),
                "to": object("Where a pipe ends instead of `length`: the end of a piping component on its axis facing it, or a flat face, as `at`; the pipe follows it"),
                "flange_set": flag(false, "A flange with its matching flange, the gasket, the bolts and nuts, and washers where a library has them"),
                "weld_seam": flag(false, "Welded ends with a weld as thick as the wall")
            },
            "required": [],
            "examples": [
                {"cmd": "build_piping", "choice": {"material": "Stainless steel", "joint": "press", "shape": "pipe", "size": "22"}, "length": 500},
                {"cmd": "build_piping", "choice": {"shape": "elbow_90"}, "at": {"occurrence": "O1", "frame": "end_b"}, "rotate": "90 deg"},
                {"cmd": "build_piping", "choice": {"shape": "pipe"}, "at": {"occurrence": "O2", "frame": "end_b"}, "to": {"occurrence": "O5", "frame": "end_a"}}
            ]
        }),
        "build_piping_edit" => json!({
            "description": "Changes a placed piping component: its choices (another size, shape or component), angle, depth and length; it stays joined to what it is on and to what is joined to it. One undo step. Fields left out go back to their defaults, so give what the build_piping_part query answers with the changes. Result: component, occurrence, misfits (the joined components whose ends no longer fit, with the reason; they stay joined), warnings. model_reference {\"section\": \"Piping\"}.",
            "properties": {
                "occurrence": id("The placed component's occurrence (its path from the active component)"),
                "choice": piping_choice(),
                "rotate": value_input("As build_piping's"),
                "depth": value_input("As build_piping's"),
                "length": value_input("A pipe's length; left out: as it is"),
                "to": object("As build_piping's")
            },
            "required": ["occurrence"],
            "examples": [
                {"cmd": "build_piping_edit", "occurrence": "O2", "choice": {"material": "Stainless steel", "joint": "press", "shape": "elbow_45", "size": "22"}}
            ]
        }),
        _ => return None,
    };
    Some(spec)
}

/// The choices of the Piping commands (mitcad#7161).
fn piping_choice() -> Value {
    json!({
        "type": "object",
        "description": "The choices, each narrowing those after it; one that is not possible goes to the nearest possible one, and one left out to the picked end's or the first",
        "properties": {
            "material": {"type": "string", "description": "The material as the libraries name it (Stainless steel)"},
            "joint": {"type": "string", "enum": ["threaded", "press", "welded", "flanged", "soldered", "compression", "push_fit", "glued", "grooved"], "description": "The way of joining at the connected end"},
            "shape": {"type": "string", "enum": ["pipe", "elbow_90", "elbow_45", "tee", "cross", "reducer", "coupling", "nipple", "union", "cap", "flange"]},
            "other_end": {"type": "string", "enum": ["inside", "outside"], "description": "Whether the other end takes a pipe or goes into a fitting"},
            "size": {"type": "string", "description": "The size at the connected end as the library writes it (DN 25, 22, 1/2)"},
            "component": {"type": "object", "properties": {"library": {"type": "string"}, "component": {"type": "string"}}, "required": ["library", "component"], "additionalProperties": false, "description": "One of several components that fit"},
            "supplier": {"type": "string"},
            "standard": {"type": "string"},
            "options": {"type": "object", "additionalProperties": {"type": "string"}, "description": "The component's other options by name (a wall, a reducer's second size)"},
            "connected_end": {"type": "string", "description": "The end that is joined, by its name"},
            "by_hand": {"type": "array", "items": {"type": "string", "enum": ["material", "joint", "shape", "other_end", "size", "component", "connected_end", "options"]}, "description": "The choices that stay when the picked end asks for others: its material, joint, size or wall"}
        },
        "additionalProperties": false
    })
}
