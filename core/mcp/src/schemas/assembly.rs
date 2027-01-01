// SPDX-License-Identifier: MIT
//! The JSON Schemas of the component and occurrence commands (mitcad#1918):
//! components and occurrences (`core/model-api/src/components.rs`), Move
//! Features into a Component and Body Transfer (`move_features.rs`), the
//! design policy (`policy.rs`), Reorient Design (`reorient.rs`) and Convert
//! to Features (`convert_derived.rs`), written from their fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API like the others.

use serde_json::{Value, json};

use super::{choice, feature_uid, flag, id, ids, number, text};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "create_component",
    "components_from_bodies",
    "activate_component",
    "rename_component",
    "ground_occurrence",
    "set_occurrence_visible",
    "set_occurrence_transform",
    "copy_occurrence",
    "paste_new",
    "delete_occurrence",
    "remove_component",
    "reparent_occurrence",
    "set_component_parameters",
    "set_occurrence_transparent",
    "find_repeated_parts",
    "set_occurrence_flexible",
    "move_to_component",
    "move_history_into_component",
    "set_hybrid_assembly",
    "transfer_bodies",
    "set_policy",
    "reorient_design",
    "convert_derived_part",
    "mesh_section",
    // Folders of a component's occurrences and bodies in the browser
    // (mitcad#2103).
    "set_occurrence_folder",
    "rename_occurrence_folder",
    "rename_body_folder",
    // Folders of a component's Sketches and Construction folders
    // (mitcad#7754).
    "set_sketch_folder",
    "rename_sketch_folder",
    "set_construction_folder",
    "rename_construction_folder",
    // An occurrence's place among its siblings (mitcad#2104).
    "reorder_occurrence",
    // A folder's place among the folders of its list (mitcad#8211).
    "reorder_folder",
    // A library's component in its model form (mitcad#2691).
    "insert_component",
    // Values an occurrence of an inserted component keeps of its own
    // (mitcad#2691).
    "set_occurrence_parameters",
    // A component's chosen color of the component palette (mitcad#3134).
    "set_component_color",
    // Update Assembly Projections (mitcad#3496).
    "update_assembly_projections",
    // Re-attach's Use Proposed (mitcad#3643).
    "reattach_feature",
    // Keep as Placement (mitcad#6688).
    "fold_occurrence_move",
    // Replace Component without a design file (mitcad#7465).
    "replace_component",
];

/// MCP's form of `insert_component` (`command_class_with` in
/// `core/model-api/src/classes.rs`, mitcad#2691): a component of a library
/// installed on this computer, no design file.
const INSTALLED_LIBRARY_ONLY: &str = "MCP runs it only with library, a component of a library installed in MitCad (read from this computer, never fetched); path, base, copy_into_project and parts read a design file and are refused, and a library that is not installed is refused: install it in MitCad first.";

/// The design policy's settings (`Setting::key`).
const POLICY_SETTINGS: &str = "sketches, features, components, attach_to_others, attachments_from_others, first_sketch_attaches, first_sketch_attachments_from_others, reference_others, references_from_others";

/// A placement (`TransformInput`): rows of a rotation and a translation, or
/// a translation with an optional rotation about an axis through the
/// origin (applied first). Its `angle` is a number in radians or a text
/// with an angle unit (mitcad#4403). Also `pose_occurrence`'s `by`.
pub(super) fn transform(description: &str) -> Value {
    json!({
        "description": format!("{description}: 3 or 4 rows of 4 numbers (a rotation and a translation in mm), or {{\"translation\": [x, y, z] (mm, default 0), \"rotation\": {{\"axis\": [x, y, z], \"angle\": a number in radians or a text with an angle unit (\"90 deg\"), right-handed}}}} (the rotation about an axis through the origin, applied first)"),
        "oneOf": [
            {"type": "array", "minItems": 3, "maxItems": 4,
             "items": {"type": "array", "minItems": 4, "maxItems": 4, "items": {"type": "number"}}},
            {"type": "object",
             "properties": {
                 "translation": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}},
                 "rotation": {"type": "object",
                              "properties": {
                                  "axis": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}},
                                  "angle": {"type": ["number", "string"],
                                            "description": "Radians, or a text with an angle unit (\"90 deg\", \"1.5 rad\"), read once"}
                              },
                              "required": ["axis", "angle"],
                              "additionalProperties": false}
             },
             "additionalProperties": false}
        ]
    })
}

fn occurrence() -> Value {
    id("The occurrence: its uid (O3), name (Bracket:1) or path from the root (O1/O4)")
}

fn component() -> Value {
    id("The component: its uid (C2; C0 the root) or name")
}

/// An occurrence path from the root.
fn path(description: &str) -> Value {
    json!({"type": "string", "description": format!("{description}: occurrence ids from the root, \"O1/O4\"; \"\" the root itself")})
}

fn bodies(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "string"}, "description": format!("{description} (body uids, F2.b0)")})
}

/// Where Move Features into a Component puts what it moves
/// (`MoveDestination`).
fn destination() -> Value {
    json!({
        "description": "An explicit destination: an existing component seen at an occurrence path, or a new component under a parent seen at its occurrence path",
        "oneOf": [
            {"type": "object",
             "properties": {
                 "kind": {"const": "existing"},
                 "component": {"type": "string", "pattern": "^C[0-9]+$"},
                 "occurrence": {"type": "string"}
             },
             "required": ["kind", "component", "occurrence"],
             "additionalProperties": false},
            {"type": "object",
             "properties": {
                 "kind": {"const": "new"},
                 "parent": {"type": "string", "pattern": "^C[0-9]+$"},
                 "parent_occurrence": {"type": "string"},
                 "name": {"type": "string"}
             },
             "required": ["kind", "parent", "parent_occurrence"],
             "additionalProperties": false}
        ]
    })
}

/// A component and occurrence command's schema (fields without `cmd`).
fn components(name: &str) -> Option<Value> {
    let spec = match name {
        "create_component" => json!({
            "description": "Makes a new empty component with one occurrence in the active component. Result: component, occurrence, name; placed_in, instead_of and placement_warning when it went beside an active component that takes no components.",
            "properties": {
                "name": text("Its name; default the next Component<n>"),
                "transform": transform("Where its occurrence is placed; default where it is"),
                "activate": flag(true, "Activate the new component"),
                "policy": {"type": ["string", "object"], "description": format!("Its design policy: a preset (hybrid, part or assembly) or an object of settings (true or false) over the general defaults: {POLICY_SETTINGS}, and movement (free, joints or play); the general defaults when left out")}
            },
            "required": [],
            "examples": [{"cmd": "create_component", "name": "Bracket"},
                         {"cmd": "create_component", "name": "Arm", "transform": {"translation": [50, 0, 0]}, "activate": false, "policy": "part"}]
        }),
        "components_from_bodies" => json!({
            "description": "Makes a component of each body, the body moved into it. Result: components (feature, component, name each).",
            "properties": {
                "bodies": bodies("The bodies")
            },
            "required": ["bodies"],
            "examples": [{"cmd": "components_from_bodies", "bodies": ["F2.b0", "F5.b0"]}]
        }),
        "activate_component" => json!({
            "description": "Makes a component the active one, which new features go into. Result: component; with opening also previous.",
            "properties": {
                "component": component(),
                "opening": flag(false, "As the document opens: no undo step, no new revision, nothing recomputed")
            },
            "required": ["component"],
            "examples": [{"cmd": "activate_component", "component": "C2"}]
        }),
        "rename_component" => json!({
            "description": "Renames a component, by a name or by a text formula (one of the two). With a name, its only body, default-named (Body<n>) or named as the component is now, is renamed with it and the component's formula is taken off; a formula's value becomes the name and follows its parameters. Result: renamed_body (uid, name) or null, and with a formula name.",
            "properties": {
                "component": component(),
                "name": {"type": "string", "minLength": 1, "description": "Its new name (unique); leave out with formula"},
                "formula": text("A text formula giving the name, e.g. 'Panel ' & Width: refused when it cannot be evaluated, gives an empty name or one another component has; leave out with name")
            },
            "required": ["component"],
            "examples": [
                {"cmd": "rename_component", "component": "C2", "name": "Bracket"},
                {"cmd": "rename_component", "component": "C2", "formula": "'Panel ' & Width"}
            ]
        }),
        "ground_occurrence" => json!({
            "description": "Grounds an occurrence where it is (joints and drags do not move it), or frees it.",
            "properties": {
                "occurrence": occurrence(),
                "grounded": flag(true, "true grounds it, false frees it")
            },
            "required": ["occurrence"],
            "examples": [{"cmd": "ground_occurrence", "occurrence": "O1"}, {"cmd": "ground_occurrence", "occurrence": "Bracket:1", "grounded": false}]
        }),
        "set_occurrence_visible" => json!({
            "description": "Shows or hides an occurrence, or makes its visibility follow a condition.",
            "properties": {
                "occurrence": occurrence(),
                "visible": {"type": "boolean", "description": "Shown or hidden"},
                "expression": text("Instead of visible: a condition it is shown while it holds (Holes == 'Yes'); \"\" removes it")
            },
            "required": ["occurrence"],
            "examples": [{"cmd": "set_occurrence_visible", "occurrence": "O1", "visible": false},
                         {"cmd": "set_occurrence_visible", "occurrence": "O1", "expression": "w > 40 mm"}],
            "restrictions": ["One of visible and expression, not both."]
        }),
        "set_occurrence_transform" => json!({
            "description": "Places an occurrence. Result: feature (the position captured on the timeline, or null).",
            "properties": {
                "occurrence": occurrence(),
                "transform": transform("Its placement"),
                "capture": flag(false, "Capture the position as a feature on the timeline")
            },
            "required": ["occurrence", "transform"],
            "examples": [{"cmd": "set_occurrence_transform", "occurrence": "O1", "transform": {"translation": [0, 0, 20], "rotation": {"axis": [0, 0, 1], "angle": 1.5}}}]
        }),
        "copy_occurrence" => json!({
            "description": "Another occurrence of the same component (a linked copy). Result: occurrence, name.",
            "properties": {
                "occurrence": occurrence(),
                "transform": transform("Where the copy is placed; default where the original is")
            },
            "required": ["occurrence"],
            "examples": [{"cmd": "copy_occurrence", "occurrence": "O1", "transform": {"translation": [40, 0, 0]}}]
        }),
        "paste_new" => json!({
            "description": "An independent copy of an occurrence's component (Paste New) as a new component with one occurrence. Result: component, occurrence, name.",
            "properties": {
                "occurrence": occurrence(),
                "transform": transform("Where the copy is placed; default where the original is")
            },
            "required": ["occurrence"],
            "examples": [{"cmd": "paste_new", "occurrence": "Bracket:1"}]
        }),
        "delete_occurrence" => json!({
            "description": "Deletes an occurrence (with its component when it was the last). Result: deleted (features); notices for the cut-scope exclusions it dropped.",
            "properties": {
                "occurrence": occurrence()
            },
            "required": ["occurrence"],
            "examples": [{"cmd": "delete_occurrence", "occurrence": "O2"}]
        }),
        "remove_component" => json!({
            "description": "Ends one placement of a component (with all placed below it) at the timeline marker, by a remove_component feature in the root: from there on it is in no tree, view, count or pick, while the component, its features and its other placements stay, so what was made from it before (a body transfer, a joint) still recomputes. delete_occurrence deletes instead. Result: uid and name (the feature's), occurrence (its path).",
            "properties": {
                "occurrence": path("The placement")
            },
            "required": ["occurrence"],
            "examples": [{"cmd": "remove_component", "occurrence": "O1"},
                         {"cmd": "remove_component", "occurrence": "O1/O4"}]
        }),
        "reparent_occurrence" => json!({
            "description": "Moves an occurrence (and others of the same parent) under another parent, staying where it is in space. Result: as model_reference {\"section\": \"Moving an occurrence to another parent\"} says.",
            "properties": {
                "occurrence": path("The occurrence"),
                "parent": {"type": "string", "default": "", "description": "The new parent's occurrence path from the root (\"O1/O4\"); \"\" or left out: the root"},
                "with": {"type": "array", "items": {"type": "string"}, "default": [], "description": "More occurrences of the same parent that go along, by their paths from the root"}
            },
            "required": ["occurrence"],
            "examples": [{"cmd": "reparent_occurrence", "occurrence": "O3", "parent": "O1"},
                         {"cmd": "reparent_occurrence", "occurrence": "O1/O4", "with": ["O1/O5"]}]
        }),
        "set_component_parameters" => json!({
            "description": "Sets an inserted (library or linked) component's options, in all its occurrences (and its variants, which differ only in values kept per occurrence), or with occurrence in that one only: it moves to the component of those values, one the design has or a new one, and a component left without occurrences goes. Result: component, name, part, moves, refused and its options as the library_parts query gives them; with occurrence also occurrence, reused and removed.",
            "properties": {
                "component": component(),
                "parameters": {"type": "object", "default": {}, "additionalProperties": {"type": ["number", "string", "boolean", "null"]}, "description": "{option: an expression of this design's parameters or a number; true or false for a boolean option}; null removes the component's own value, so the configuration row's holds"},
                "config": text("Another configuration row to start from (not for a BUILD part: build_edit sets its row)"),
                "occurrence": text("One occurrence of the component only (uid, name or path); component may then be left out"),
                "modeled_threads": {"type": "boolean", "description": "A library component's threads modeled (true) or thread data only (false); left out: as they are. For a component whose configure answer has modeled_threads other than null"}
            },
            "examples": [{"cmd": "set_component_parameters", "component": "Shelf board", "parameters": {"length": "600 mm", "holes": null}}, {"cmd": "set_component_parameters", "occurrence": "Shelf board:2", "parameters": {"length": "800 mm"}}, {"cmd": "set_component_parameters", "component": "ISO 4762 M6x20", "modeled_threads": true}]
        }),
        "set_occurrence_parameters" => json!({
            "description": "Sets the values an occurrence of an inserted component keeps of its own: its source's user parameters marked per_occurrence (a label's text). The occurrence moves to the variant of its component in those values (one the design has, else a new one named after them); a component left without occurrences goes. Result: as set_component_parameters' with occurrence.",
            "properties": {
                "occurrence": occurrence(),
                "parameters": {"type": "object", "additionalProperties": {"type": ["number", "string", "boolean", "null"]}, "description": "{per-occurrence option: an expression of this design's parameters or a number (a text as 'Shelf A'); true or false for a boolean}; null gives it the component's row's value"}
            },
            "required": ["occurrence", "parameters"],
            "examples": [{"cmd": "set_occurrence_parameters", "occurrence": "Cable box:2", "parameters": {"Label": "'Shelf A'"}}]
        }),
        "set_occurrence_transparent" => json!({
            "description": "Draws an occurrence, with what it contains, see-through or opaque.",
            "properties": {
                "occurrence": occurrence(),
                "transparent": {"type": "boolean", "description": "true see-through, false opaque"}
            },
            "required": ["occurrence", "transparent"],
            "examples": [{"cmd": "set_occurrence_transparent", "occurrence": "Bracket:1", "transparent": true}]
        }),
        "find_repeated_parts" => json!({
            "description": "Find Repeated Parts: a base feature's copies of one body become occurrences of one component. Result: components (component, name, feature, body, occurrences, copies each), kept.",
            "properties": {
                "feature": feature_uid("The base feature"),
                "tolerance": number("How far copies may differ, mm; default the design's join tolerance, else 0.01 mm")
            },
            "required": ["feature"],
            "examples": [{"cmd": "find_repeated_parts", "feature": "F1"}, {"cmd": "find_repeated_parts", "feature": "F1", "tolerance": 0.05}]
        }),
        "set_occurrence_flexible" => json!({
            "description": "Makes an occurrence flexible (its component's joints move in its parent for it alone) or rigid. Result: flexible.",
            "properties": {
                "occurrence": occurrence(),
                "flexible": flag(true, "true flexible, false rigid")
            },
            "required": ["occurrence"],
            "examples": [{"cmd": "set_occurrence_flexible", "occurrence": "Hinge:1"}]
        }),
        // Folders in the browser (mitcad#2103): organization only, nothing
        // recomputed.
        "set_occurrence_folder" => json!({
            "description": "Lists an occurrence in a folder of its parent component's occurrences in the browser (organization only; a folder is a name the occurrences in it share, gone when none has it), or in no folder. Refused inside a linked component. Result: folder.",
            "properties": {
                "occurrence": occurrence(),
                "folder": {"type": ["string", "null"], "description": "The folder's name; null or left out: in no folder"}
            },
            "required": ["occurrence"],
            "examples": [{"cmd": "set_occurrence_folder", "occurrence": "Rail:1", "folder": "Frame"},
                         {"cmd": "set_occurrence_folder", "occurrence": "Rail:1"}]
        }),
        "rename_occurrence_folder" => json!({
            "description": "Renames a folder of a component's occurrences in the browser: every occurrence in it takes the new name. Refused when another of the component's folders has the name. Result: folder.",
            "properties": {
                "component": component(),
                "folder": text("The folder's name"),
                "name": text("Its new name")
            },
            "required": ["component", "folder", "name"],
            "examples": [{"cmd": "rename_occurrence_folder", "component": "C0", "folder": "Frame", "name": "Profiles"}]
        }),
        "rename_body_folder" => json!({
            "description": "Renames a folder of a component's Bodies folder in the browser: every body of the component in it takes the new name. Refused when another of its folders has the name. Result: folder.",
            "properties": {
                "component": component(),
                "folder": text("The folder's name"),
                "name": text("Its new name")
            },
            "required": ["component", "folder", "name"],
            "examples": [{"cmd": "rename_body_folder", "component": "C0", "folder": "Glass", "name": "Panes"}]
        }),
        // Folders of a component's Sketches and Construction folders
        // (mitcad#7754): organization only, nothing recomputed.
        "set_sketch_folder" => json!({
            "description": "Lists a sketch or 3D sketch in a folder of its component's Sketches folder in the browser (organization only; a folder is a name the sketches in it share, gone when none has it), or in the Sketches folder itself. Result: folder.",
            "properties": {
                "uid": feature_uid("The sketch or 3D sketch"),
                "folder": {"type": ["string", "null"], "description": "The folder's name; null or left out: the Sketches folder itself"}
            },
            "required": ["uid"],
            "examples": [{"cmd": "set_sketch_folder", "uid": "F1", "folder": "Wing"}]
        }),
        "rename_sketch_folder" => json!({
            "description": "Renames a folder of a component's Sketches folder in the browser: every sketch in it takes the new name. Refused when another of its folders has the name. Result: folder.",
            "properties": {
                "component": component(),
                "folder": text("The folder's name"),
                "name": text("Its new name")
            },
            "required": ["component", "folder", "name"],
            "examples": [{"cmd": "rename_sketch_folder", "component": "C0", "folder": "Wing", "name": "Left Wing"}]
        }),
        "set_construction_folder" => json!({
            "description": "Lists construction geometry (a plane, axis, point, coordinate system or curve feature) in a folder of its component's Construction folder in the browser (organization only), or in the Construction folder itself. Result: folder.",
            "properties": {
                "uid": feature_uid("The construction feature"),
                "folder": {"type": ["string", "null"], "description": "The folder's name; null or left out: the Construction folder itself"}
            },
            "required": ["uid"],
            "examples": [{"cmd": "set_construction_folder", "uid": "F1", "folder": "Ribs"}]
        }),
        "rename_construction_folder" => json!({
            "description": "Renames a folder of a component's Construction folder in the browser: everything in it takes the new name. Refused when another of its folders has the name. Result: folder.",
            "properties": {
                "component": component(),
                "folder": text("The folder's name"),
                "name": text("Its new name")
            },
            "required": ["component", "folder", "name"],
            "examples": [{"cmd": "rename_construction_folder", "component": "C0", "folder": "Ribs", "name": "Rib Planes"}]
        }),
        // An occurrence's place among its siblings (mitcad#2104).
        "reorder_occurrence" => json!({
            "description": "Moves an occurrence (with `with`, several of the same parent, in that order) to a place among the occurrences of its parent: the order the browser and the queries list them in, kept in the design. Nothing is recomputed; placements, joints and the timeline stay. Refused: an index past the end, a parent linked from another file. Result: index.",
            "properties": {
                "occurrence": occurrence(),
                "index": {"type": "integer", "minimum": 0, "description": "Its new place among its parent's occurrences, counted without those moved (0: first)"},
                "with": {"type": "array", "items": {"type": "string"}, "default": [], "description": "Other occurrences of the same parent that go after it, in this order"}
            },
            "required": ["occurrence", "index"],
            "examples": [{"cmd": "reorder_occurrence", "occurrence": "Arm:2", "index": 0},
                         {"cmd": "reorder_occurrence", "occurrence": "O3", "with": ["O4"], "index": 1}]
        }),
        // A folder's place among the folders of its list (mitcad#8211).
        "reorder_folder" => json!({
            "description": "Moves a folder of a component in the browser (with `with`, several of the same list, in that order) to a place among the folders of its list; the design keeps the order. The folders stay before the rows in no folder, and nothing in a folder changes its place. One undo step that recomputes nothing. Refused: a folder the list does not have, an index past the end, the folders of components in a component linked from another file. Result: index, folders (the list's folders in their order).",
            "properties": {
                "component": component(),
                "kind": choice(&["components", "bodies", "sketches", "construction"], "The list: the components placed in it, or its Bodies, Sketches or Construction folder"),
                "folder": text("The folder's name"),
                "index": {"type": "integer", "minimum": 0, "description": "Its new place among the list's folders, counted without those moved (0: first)"},
                "with": {"type": "array", "items": {"type": "string"}, "default": [], "description": "Other folders of the list that go after it, in this order"}
            },
            "required": ["component", "kind", "folder", "index"],
            "examples": [{"cmd": "reorder_folder", "component": "C0", "kind": "bodies", "folder": "Glass", "index": 0}]
        }),
        "insert_component" => json!({
            "description": "Inserts a library's component into the active component, linked (read only, default) or as an editable copy, with its options set by parameters and placed by transform or on a mount frame. One undo step, Insert <name>. The installed_libraries query lists the libraries and components it can name. Result: component, occurrence, name, bodies, frames, joint and joint_name (a mount placement's), mount; with parameters also moves and refused. The configure query with library reads its options before; after it, set_component_parameters changes them and configure with component reads them.",
            "properties": {
                "library": {
                    "type": "object",
                    "description": "The library's component: the library's id, its version and the component's id (as the library lists them), and a configuration row",
                    "properties": {
                        "id": text("The library's id"),
                        "url": text("The library's address; left out: any installed library of that id"),
                        "rev": text("A version: a tag or a commit; left out: the newest installed"),
                        "component": text("The component's id in the library"),
                        "config": text("The configuration row to start from; left out: the design's default row"),
                        "standard": text("The standard the part is named by when its row names several")
                    },
                    "required": ["id", "component"],
                    "additionalProperties": false
                },
                "parameters": {"type": "object", "additionalProperties": {"type": ["number", "string", "boolean"]}, "description": "Its options by name: a number (mm or rad), true or false for a boolean, a text option's text, or an expression of this design's parameters, so that the component follows them; {} still makes a component whose options can be set later"},
                "link": flag(true, "Linked (read only, its bodies read again from the version recorded); false: a copy of its design with its history"),
                "transform": transform("Where it is placed; default at the origin"),
                "name": text("The component's name; default its designation"),
                "mount": {"type": "object", "description": "Placed by one of its mount frames instead of transform: {\"frame\" (one of its mount frames by its name; left out: its first), \"frame_choice\": \"fit\" (instead of frame, and the way to ask when you do not know which end goes there: the end whose thread goes with the one at the place, else the one that fits by its diameter, else the first of a kind that goes there, also when the outside of a collar with a hole is picked; the answer's mount.frame says which it took and mount.frame_choice why: by is thread, diameter, kind or first), \"at\": {\"occurrence\", \"geometry\" or \"frame\" (the name of a mount frame there, a hole's for a pin), \"point\", \"toward\"}, \"rotate\", \"offset\", \"flip\", \"size\": \"by_hole\" (the size of a pin, a pipe's end or a screw follows the hole: its thread, else its diameter; no size that fits leaves the size and says why in size_problem) or \"by_diameter\" (the same, refused when no size fits); left out: the size the options give, \"size_kept\" (with frame_choice and size: the names of its frames whose size stays as the options give it). The answer's mount.size says by what it was chosen (by: thread or diameter) and which hole gave it (from)}; model_reference {\"section\": \"Mount frames\"} and {\"section\": \"Placing on a hole frame\"} and {\"section\": \"The frame that fits\"}. The mount_preview query with the same fields shows the placement first"},
                "path": text("A design file instead of library (refused through MCP)"),
                "base": text("The folder of a relative path (refused through MCP)"),
                "copy_into_project": flag(false, "A design file copied into the project first (refused through MCP)"),
                "parts": {"type": "object", "description": "Chosen parts of a linked design file (refused through MCP)"},
                "config": text("The configuration row of a linked design file (path) to start from (refused through MCP); a library's row is library.config"),
                "show_origins": {"type": "boolean", "description": "The new component's origin and joint origins shown; left out: hidden for a library's component, shown for a design file's"},
                "ground_first": flag(false, "As the application's own inserts: a free placement (no mount) into an active component with no occurrences yet is grounded as the base, in the insert's undo step; the answer's grounded names it"),
                "modeled_threads": flag(false, "A library component's threads modeled in its bodies instead of thread data only (Modeled Threads); refused for a component without a cosmetic thread, which configure's modeled_threads: null says. A thread that cannot be modeled stays cosmetic: the answer's cosmetic_threads counts them, cosmetic_threads_message says it")
            },
            "required": [],
            "examples": [
                {"cmd": "insert_component", "library": {"id": "example-boxes", "rev": "v1.0.0", "component": "cable-box"}, "parameters": {"Width": "120 mm", "Lid": true}},
                {"cmd": "insert_component", "library": {"id": "example-boxes", "component": "cable-box", "config": "Small"}, "link": false, "name": "Spare box", "transform": {"translation": [0, 0, 100]}}
            ],
            "restrictions": [INSTALLED_LIBRARY_ONLY]
        }),
        "set_component_color" => json!({
            "description": "Gives a component (not the root) one of the application's eight component palette colors, which its Browser rows, timeline band, Component Colors and section caps take, or the automatic color again. Result: component, color.",
            "properties": {
                "component": component(),
                "color": {"type": ["integer", "null"], "minimum": 0, "maximum": 7, "description": "The palette's color, 0 to 7; null or left out: the automatic one"}
            },
            "required": ["component"],
            "examples": [{"cmd": "set_component_color", "component": "C2", "color": 3},
                         {"cmd": "set_component_color", "component": "C2", "color": null}]
        }),
        // Update Assembly Projections (mitcad#3496).
        "update_assembly_projections" => json!({
            "description": "Moves the entities of the design's assembly projections linked to an assembly to the curves its document gave (the assembly_projection_sources query of that assembly, its requests from this design's assembly_projections query), one undo step; with repair, another file takes the place of a moved or missing assembly, refused unless every source is there under the same names. Result: updated, messages, label, kept.",
            "properties": {
                "assembly": {"type": "string", "description": "The assembly's path as the projections record it"},
                "file": {"type": "string", "description": "The file the assembly's document was read from; with repair, the file that takes its place"},
                "repair": {"type": "boolean", "default": false, "description": "file takes the place of a moved or missing assembly"},
                "sources": {"type": "array", "items": {"type": "object"}, "description": "The sources array of assembly_projection_sources"},
                "base": {"type": "string", "description": "The design's folder; left out: the design file's"}
            },
            "required": ["assembly", "file", "sources"],
            "examples": [{"cmd": "update_assembly_projections", "assembly": "holder.mitcad", "file": "/designs/holder.mitcad", "sources": []}]
        }),
        // Re-attach's Use Proposed (mitcad#3643).
        "reattach_feature" => json!({
            "description": "Re-attach: a feature (a joint, a constraint, any feature) whose faces a linked design read again could not find takes the faces proposed for them (the reattach_proposal query), everything else of it kept, one undo step; refused when none of its faces has a proposal. Result: uid.",
            "properties": {
                "uid": feature_uid("The feature to re-attach")
            },
            "required": ["uid"],
            "examples": [{"cmd": "reattach_feature", "uid": "F12"}]
        }),
        // Keep as Placement (mitcad#6688).
        "fold_occurrence_move" => json!({
            "description": "Keep as Placement: deletes a Move of components (move_occurrence) and keeps the place it gives each of them as the component's own placement, all in one undo step; nothing moves. Result: deleted (the Move), occurrences (occurrence, name, transform).",
            "properties": {
                "feature": feature_uid("The Move (move_occurrence)")
            },
            "required": ["feature"],
            "examples": [{"cmd": "fold_occurrence_move", "feature": "F7"}],
            "restrictions": ["Refused, naming it, while another feature places a component too or a feature before the Move uses where one is (a joint, a constraint, a rigid group, a cut or geometry linked across components), and for a grounded component."]
        }),
        _ => return None,
    };
    Some(spec)
}

/// A move, policy, reorientation or conversion command's schema.
fn others(name: &str) -> Option<Value> {
    let spec = match name {
        "move_to_component" => json!({
            "description": "Move Features into a Component: bodies (with the features that make them) or features go into one new component, or each group into its own. Result: components (component, occurrence, name, bodies, features each; created with an explicit destination). The move_to_component query previews it.",
            "properties": {
                "component": component(),
                "bodies": bodies("The bodies to move"),
                "features": ids("Instead of bodies: the features to move (F3)"),
                "groups": {"type": "array", "items": {"type": "array", "items": {"type": "string"}}, "description": "Instead: groups of bodies, a component of each"},
                "name": text("The new component's name (one component)"),
                "names": ids("The components' names, one per group"),
                "together": flag(false, "Bodies a feature ties go into one component"),
                "source_occurrence": path("Where the bodies are seen; default the first path to their component"),
                "destination": destination()
            },
            "required": [],
            "examples": [{"cmd": "move_to_component", "bodies": ["F2.b0"], "name": "Bracket"},
                         {"cmd": "move_to_component", "groups": [["F2.b0"], ["F4.b0"]], "names": ["Base", "Lid"]},
                         {"cmd": "move_to_component", "bodies": ["F2.b0"], "destination": {"kind": "new", "parent": "C1", "parent_occurrence": "O1", "name": "Pin"}}]
        }),
        "move_history_into_component" => json!({
            "description": "Moves a base feature's history into the component its bodies are in. Result: component, name, features.",
            "properties": {
                "feature": feature_uid("The feature")
            },
            "required": ["feature"],
            "examples": [{"cmd": "move_history_into_component", "feature": "F3"}]
        }),
        "set_hybrid_assembly" => json!({
            "description": "Allows components beside modeled bodies in the root (a hybrid assembly) without asking again, or asks again.",
            "properties": {
                "allowed": flag(true, "Allowed")
            },
            "required": [],
            "examples": [{"cmd": "set_hybrid_assembly"}, {"cmd": "set_hybrid_assembly", "allowed": false}]
        }),
        "transfer_bodies" => json!({
            "description": "Body Transfer: moves bodies into an existing component on the timeline. Result: uid, name (the transfer feature), component, component_name, bodies. The transfer_bodies query lists the components they can go into.",
            "properties": {
                "bodies": bodies("The bodies"),
                "source_occurrence": path("Where they are seen; default the first path to their component"),
                "destination": {"type": "object",
                                "properties": {
                                    "component": {"type": "string", "description": "The component (C2) or its name"},
                                    "occurrence": {"type": "string", "description": "Where it is seen: an occurrence path from the root; default its first path"}
                                },
                                "required": ["component"],
                                "additionalProperties": false,
                                "description": "The component they go into"},
                "name": text("The transfer feature's name")
            },
            "required": ["bodies", "destination"],
            "examples": [{"cmd": "transfer_bodies", "bodies": ["F2.b0"], "destination": {"component": "C2", "occurrence": "O1"}}]
        }),
        "set_policy" => json!({
            "description": "Sets a component's design policy: a preset first, then settings changed (the others stay). Result: component, policy.",
            "properties": {
                "component": component(),
                "preset": choice(&["hybrid", "defaults", "part", "assembly"], "A preset applied first (defaults is hybrid)"),
                "policy": {"type": "object", "additionalProperties": {"type": ["boolean", "string"]}, "description": format!("Settings to change, each true or false: {POLICY_SETTINGS}; and movement, how its components may be moved and kept moved: free (default), joints (only along their joints, assembly constraints and rigid groups) or play (no kept moves, poses only)")}
            },
            "required": [],
            "examples": [{"cmd": "set_policy", "preset": "part"},
                         {"cmd": "set_policy", "component": "C0", "policy": {"components": true, "reference_others": false}}]
        }),
        "reorient_design" => json!({
            "description": "Reorient Design: turns the whole design about an origin axis, or so that an origin plane's frame becomes XY's. Result: turn, matrix, features, moves, occurrences, views, analyses, lights.",
            "properties": {
                "axis": choice(&["x", "y", "z"], "The axis, with degrees"),
                "degrees": {"type": "integer", "enum": [90, 180, 270, -90], "description": "Counter-clockwise looking against the axis (-90 is 270)"},
                "plane": choice(&["xz", "yz", "xy"], "Instead of an axis: the origin plane whose frame becomes XY's")
            },
            "required": [],
            "examples": [{"cmd": "reorient_design", "axis": "x", "degrees": 90}, {"cmd": "reorient_design", "plane": "xz"}],
            "restrictions": ["axis with degrees, or plane alone."]
        }),
        "replace_component" => json!({
            "description": "Replaces a component with a library's component or with another component of the design, in all its occurrences or the one picked: the occurrences keep their ids, places and joints, and what named the old component's geometry goes to the replacement's. A placed Build profile replaced with a library's profile cut to length is changed as build_edit with part changes it, and stays a Build part; with anything else it is no Build part and leaves the cut list (the answer's build_part and warnings). One undo step. Result: component, name, replaced, removed, occurrences, references (what was re-pointed, and to what), unmatched, warnings. model_reference {\"section\": \"Replace Component\"}.",
            "properties": {
                "occurrence": occurrence(),
                "component": id("Instead of occurrence: the component to replace (uid or name), its first occurrence"),
                "library": {
                    "type": "object",
                    "description": "The replacement from a library: the library's id, its version and the component's id (as installed_libraries lists them), and a configuration row",
                    "properties": {
                        "id": text("The library's id"),
                        "url": text("The library's address; left out: any installed library of that id"),
                        "rev": text("A version: a tag or a commit; left out: the newest installed"),
                        "component": text("The component's id in the library"),
                        "config": text("The configuration row to start from; left out: the design's default row"),
                        "standard": text("The standard the part is named by when its row names several")
                    },
                    "required": ["id", "component"],
                    "additionalProperties": false
                },
                "with": id("The replacement: another component of the design (uid or name)"),
                "parameters": {"type": "object", "additionalProperties": {"type": ["number", "string", "boolean"]}, "description": "With library: its options by name, as insert_component's"},
                "link": flag(true, "With library: linked (read only), or false: a copy of its design with its history"),
                "all": flag(true, "Every occurrence of the component; false: the one picked"),
                "name": text("The inserted replacement's name; left out: its own"),
                "modeled_threads": flag(false, "With library: its threads modeled in its bodies, as insert_component's"),
                "mount_setup": {"type": ["string", "object"], "description": "A mounted component's replacement without a mount setup: \"later\" leaves the mount to be set up, or the setup's picks {\"face\", \"holes\", \"name\"} as build_mount_setup's"},
                "path": text("A design file instead of library (refused through MCP)"),
                "base": text("The folder of a relative path (refused through MCP)"),
                "structure": {"type": "string", "enum": ["components", "base"], "description": "How a STEP file's assembly comes in (refused through MCP, as path)"}
            },
            "required": [],
            "examples": [
                {"cmd": "replace_component", "component": "C2", "library": {"id": "example-profiles", "component": "p20x20"}},
                {"cmd": "replace_component", "occurrence": "O3", "with": "C5", "all": false}
            ],
            "restrictions": [
                "occurrence or component, one of them; library or with, one of them.",
                "MCP runs it only with library, a component of a library installed in MitCad (read from this computer, never fetched), or with another component of the design; path and base read a design file and are refused, and a library that is not installed is refused: install it in MitCad first."
            ]
        }),
        "convert_derived_part" => json!({
            "description": "Convert to Features: a derived part becomes features of its own. Result: check, component, features (uid, name), history, bodies, rewritten.",
            "properties": {
                "feature": feature_uid("The derived_part feature"),
                "component": {"type": "string", "pattern": "^C[0-9]+$", "description": "Instead of feature: the part's component (C2), its derived part"},
                "check": flag(false, "Only check: nothing changes, the answer says what it would make (or the refusal why not)")
            },
            "required": [],
            "examples": [{"cmd": "convert_derived_part", "feature": "F1"}, {"cmd": "convert_derived_part", "component": "C1", "check": true}]
        }),
        "mesh_section" => json!({
            "description": "A mesh body's section by a sketch's plane as the sketch's lines, arcs and circles; with count, a series of parallel sections, a new sketch each (mitcad#1871). Result: sketches, names, curves, lines, arcs, circles, missed.",
            "properties": {
                "body": id("The mesh body (F2.b0)"),
                "sketch": feature_uid("Into this sketch; or plane"),
                "plane": {"description": "Instead of sketch: a new sketch on this plane: xy, xz, yz, a construction plane \"F4\" or a planar face {\"face\", \"body\"}", "type": ["string", "object"]},
                "tolerance": number("How far a curve may lie from the section's points, mm (more than 0, at most 10; default 0.05)"),
                "count": {"type": "integer", "minimum": 1, "maximum": 200, "description": "Sections in all (default 1; 10 with extent mesh)"},
                "spacing": number("mm between neighboring sections along the first sketch's normal (not 0 with count above 1; not with extent mesh)"),
                "extent": {"type": "string", "enum": ["plane", "mesh"], "description": "plane (default): the first section on the plane, the rest spacing apart; mesh: count sections spread over the mesh's extent along the plane's normal, the plane need not cut the mesh"}
            },
            "required": ["body"],
            "examples": [{"cmd": "mesh_section", "body": "F2.b0", "plane": "F4", "count": 3, "spacing": 2}, {"cmd": "mesh_section", "body": "F2.b0", "sketch": "F5"}, {"cmd": "mesh_section", "body": "F2.b0", "plane": "xy", "extent": "mesh", "count": 10}],
            "restrictions": ["sketch or plane, one of the two.", "extent mesh: plane only, no spacing."]
        }),
        _ => return None,
    };
    Some(spec)
}

/// A component family command's schema as [`super`] writes its own.
pub(super) fn spec(name: &str) -> Option<Value> {
    components(name).or_else(|| others(name))
}
