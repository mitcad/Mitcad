// SPDX-License-Identifier: MIT
//! Machine-readable JSON Schemas of commands (mitcad#1897): what
//! `model_reference {"command": "<name>"}` answers beside the command's
//! reference entry, on demand, so that the tool listing and the server's
//! instructions stay short (mitcad#1506, mitcad#1528).
//!
//! Each schema is written here from the command's fields as the model's
//! API reads them (`core/model-api`: serde with `deny_unknown_fields`):
//! the fields and which are required, their types, enums, units and
//! defaults, the alternatives, examples, and the reference of a nested
//! feature definition. A schema is given only for a command the server
//! permits (its vocabulary), with the restrictions of that server (live or
//! headless). The drift test `core/model-tests/api/src/mcp_schema_tests.rs`
//! runs each schema's examples through the model's API and checks its
//! fields against the API's own list of a command's fields.

use serde_json::{Map, Value, json};

use crate::reference::Vocabulary;

// The sketch commands' schemas (mitcad#1912).
mod sketch;

// The other families' schemas (mitcad#1918), one module per family of
// commands, each with its `COMMANDS` and `spec` as `sketch`.
mod annotations;
mod appearance;
mod assembly;
mod build;
mod cam;
mod data;
mod document;
mod drawings;
mod form;
mod joints;
mod print;
// The Notebook's pages, pins, Named Places and files (mitcad#8137).
mod notebook;

// Flex items, hanging cables and the direction of gravity (mitcad#1713).
mod flex;

// Exploded views of assemblies (mitcad#2113).
mod explode;

// The drawing book (mitcad#2448).
mod drawing_book;

// Construction sets (mitcad#2514).
mod construction_sets;

// Simulation studies (mitcad#1335, mitcad#2630).
mod simulation;
// A planar sketch pasted as a sketch of its own (mitcad#2904).
mod sketch_paste;
// Purchased items of a design (mitcad#2913).
mod purchased_items;
// A tolerance stack's definition (mitcad#7237).
mod tolerance_stack;
// Casework: a cabinet, a box or a drawer of panels (mitcad#2604).
mod casework;
// The design's decimals of masses, areas and volumes (mitcad#3189).
mod physical_decimals;
// Property forms (mitcad#3247).
mod property_forms;
// How the design shows lengths (mitcad#3252).
mod length_display;
// An assembly's datums and patterns of components (mitcad#3657).
mod assembly_policy;
// Assembly Pose (mitcad#3494).
mod assembly_poses;
// Parts nested on stock sheets for a CNC router (mitcad#3362).
mod nest;
// Saved Positions of an assembly (mitcad#3395).
mod assembly_positions;
// Discard History (mitcad#3720).
mod discard_history;
// Clone Body (mitcad#3834).
mod body_clone;
// Paste of copied bodies (mitcad#4094).
mod body_paste;
// Where a sketch of a component placed several times was made (mitcad#4478).
mod sketch_places;
// Move to User Parameters of any model parameter (mitcad#4788).
mod parameter_moves;
// Optimize Design: unused resources removed (mitcad#5143).
mod unused_resources;
// 2D drafting in a drawing's spaces (mitcad#4734).
mod drafting;
// The drafting command line (mitcad#4735).
mod drafting_line;
// A drawing's snaps and tracking (mitcad#4738).
mod drafting_snap;
// Layers, line types, line weights, colors and the Properties palette of
// 2D drafting (mitcad#4743).
mod drafting_layers;
// Selection in a drawing's spaces (mitcad#4739).
mod drafting_select;
// Text styles of 2D drafting (mitcad#4744).
mod drafting_text;
// Blocks of 2D drafting (mitcad#4747).
mod drafting_blocks;
// The drafting clipboard (mitcad#4750).
mod drafting_clip;
// Annotation scaling of 2D drafting (mitcad#4901).
mod drafting_annotation;
// A sheet's plot settings in 2D drafting (mitcad#4749).
mod drafting_plot;
// A dimension style's own variables in 2D drafting (mitcad#5031).
mod drafting_dim_styles;
// Optional constraints of 2D drafting (mitcad#4753).
mod drafting_constraints;
// Sketch interop of 2D drafting (mitcad#4754).
mod drafting_sketch;
// External references of 2D drafting (mitcad#4755).
mod drafting_xref;
// Purge, Audit and Overkill of 2D drafting (mitcad#4757).
mod drafting_purge;
// A dynamic block reference's values of 2D drafting (mitcad#5191).
mod drafting_dynamic;
// Regions of 2D drafting (mitcad#5218).
mod drafting_region;
// Raster images and PDF underlays of 2D drafting (mitcad#5219).
mod drafting_images;
// Edit Spline of 2D drafting (mitcad#5220).
mod drafting_spline;
// Edit Polyline of 2D drafting (mitcad#5221).
mod drafting_pedit;
// Named views of 2D drafting (mitcad#5226).
mod drafting_views;
// The model space put on a sheet (mitcad#5584).
mod drafting_viewports;
// Recognize Threads' conversion to cosmetic threads (mitcad#5749).
mod thread_recognition;
// Insert Sheet Parts' model command (mitcad#5795).
mod sheet_parts;
// Parametric sketches under drawing views (mitcad#5811).
mod drawing_sketches;
// Leaders and offsets between a sheet's views (mitcad#5816).
mod view_links;
// Mass property overrides (mitcad#5822).
mod mass_overrides;
// Flow studies' parameters, kept results and ranges (mitcad#6123).
mod loudspeaker;
mod simulation_kept;
// A study's mesh made before its solve (mitcad#6149).
mod simulation_mesh;
// The Symbol Library (mitcad#6225).
mod symbols;
// Detach from Library of sheet rules (mitcad#6984).
mod sheet_rules_library;
// A wing's sections (mitcad#7196).
mod wings;
// Flow data of components (mitcad#7193).
mod flow_data;
// Export on Save (mitcad#7241).
mod export_on_save;
// Assembly instructions made of an exploded view (mitcad#7285).
mod assembly_instructions;
// The stations of a propeller's blade (mitcad#7254).
mod propellers;
mod saw_plans;
// Loudspeaker drivers' data of components (mitcad#7998).
mod driver_data;

/// A family's module: its commands with a schema, in the reference's
/// order, and its schemas as [`spec`] writes them.
type Family = (&'static [&'static str], fn(&str) -> Option<Value>);

/// The families' modules, after the commands of [`COMMANDS`].
const FAMILIES: &[Family] = &[
    (sketch::COMMANDS, sketch::spec),
    (document::COMMANDS, document::spec),
    (appearance::COMMANDS, appearance::spec),
    (print::COMMANDS, print::spec),
    (data::COMMANDS, data::spec),
    (notebook::COMMANDS, notebook::spec),
    (assembly::COMMANDS, assembly::spec),
    (joints::COMMANDS, joints::spec),
    (build::COMMANDS, build::spec),
    (drawings::COMMANDS, drawings::spec),
    (annotations::COMMANDS, annotations::spec),
    (cam::COMMANDS, cam::spec),
    (form::COMMANDS, form::spec),
    (flex::COMMANDS, flex::spec),
    (explode::COMMANDS, explode::spec),
    (drawing_book::COMMANDS, drawing_book::spec),
    (construction_sets::COMMANDS, construction_sets::spec),
    (simulation::COMMANDS, simulation::spec),
    (sketch_paste::COMMANDS, sketch_paste::spec),
    (purchased_items::COMMANDS, purchased_items::spec),
    (casework::COMMANDS, casework::spec),
    (physical_decimals::COMMANDS, physical_decimals::spec),
    (property_forms::COMMANDS, property_forms::spec),
    (length_display::COMMANDS, length_display::spec),
    (assembly_policy::COMMANDS, assembly_policy::spec),
    (assembly_poses::COMMANDS, assembly_poses::spec),
    (nest::COMMANDS, nest::spec),
    (assembly_positions::COMMANDS, assembly_positions::spec),
    (discard_history::COMMANDS, discard_history::spec),
    (body_clone::COMMANDS, body_clone::spec),
    (body_paste::COMMANDS, body_paste::spec),
    (sketch_places::COMMANDS, sketch_places::spec),
    (parameter_moves::COMMANDS, parameter_moves::spec),
    (unused_resources::COMMANDS, unused_resources::spec),
    (drafting::COMMANDS, drafting::spec),
    (drafting_line::COMMANDS, drafting_line::spec),
    (drafting_snap::COMMANDS, drafting_snap::spec),
    (drafting_layers::COMMANDS, drafting_layers::spec),
    (drafting_select::COMMANDS, drafting_select::spec),
    (drafting_text::COMMANDS, drafting_text::spec),
    (drafting_blocks::COMMANDS, drafting_blocks::spec),
    (drafting_clip::COMMANDS, drafting_clip::spec),
    (drafting_annotation::COMMANDS, drafting_annotation::spec),
    (drafting_plot::COMMANDS, drafting_plot::spec),
    (drafting_dim_styles::COMMANDS, drafting_dim_styles::spec),
    (drafting_constraints::COMMANDS, drafting_constraints::spec),
    (drafting_sketch::COMMANDS, drafting_sketch::spec),
    (drafting_xref::COMMANDS, drafting_xref::spec),
    (drafting_purge::COMMANDS, drafting_purge::spec),
    (drafting_dynamic::COMMANDS, drafting_dynamic::spec),
    (drafting_region::COMMANDS, drafting_region::spec),
    (drafting_images::COMMANDS, drafting_images::spec),
    (drafting_spline::COMMANDS, drafting_spline::spec),
    (drafting_pedit::COMMANDS, drafting_pedit::spec),
    (drafting_views::COMMANDS, drafting_views::spec),
    (drafting_viewports::COMMANDS, drafting_viewports::spec),
    (thread_recognition::COMMANDS, thread_recognition::spec),
    (sheet_parts::COMMANDS, sheet_parts::spec),
    (drawing_sketches::COMMANDS, drawing_sketches::spec),
    (view_links::COMMANDS, view_links::spec),
    (mass_overrides::COMMANDS, mass_overrides::spec),
    (simulation_kept::COMMANDS, simulation_kept::spec),
    (simulation_mesh::COMMANDS, simulation_mesh::spec),
    (symbols::COMMANDS, symbols::spec),
    (sheet_rules_library::COMMANDS, sheet_rules_library::spec),
    (wings::COMMANDS, wings::spec),
    (flow_data::COMMANDS, flow_data::spec),
    (export_on_save::COMMANDS, export_on_save::spec),
    (assembly_instructions::COMMANDS, assembly_instructions::spec),
    (propellers::COMMANDS, propellers::spec),
    (saw_plans::COMMANDS, saw_plans::spec),
    (driver_data::COMMANDS, driver_data::spec),
    (loudspeaker::COMMANDS, loudspeaker::spec),
];

/// The JSON Schema dialect of the schemas.
pub(crate) const DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";

/// The commands with a schema, in the reference's order, besides those of
/// the families' modules ([`FAMILIES`]). A new one needs a row here (or in
/// its family's `COMMANDS`) and its arm in [`spec`] (or its family's
/// `spec`); a test checks both.
pub(crate) const COMMANDS: &[&str] = &[
    "add_feature",
    "edit_feature",
    "delete_feature",
    "suppress_feature",
    "rename_feature",
    "add_parameter",
    "set_parameter",
    // Groups of user parameters (mitcad#2180).
    "add_parameter_group",
    "rename_parameter_group",
    "delete_parameter_group",
    "set_parameter_group",
    // The form properties of groups (mitcad#2691).
    "set_parameter_group_properties",
    "order_parameter_group",
    "undo",
    "redo",
    "address_comment",
    "add_print_plate",
    "edit_print_plate",
    "move_print_plate",
    "delete_print_plate",
    "place_on_plate",
    "remove_from_plates",
    // A bent board switched between flat and bent.
    "switch_board",
];

/// What every command of a `model_command` array may carry besides its own
/// fields: the array resolves them before the command reads its fields.
const ARRAY_NOTE: &str = "In a model_command array an entry may also name its result with \"as\": \"<name>\", and a later entry may give a value as {\"ref\": \"<name>.<path>\"}, or inside a text as {\"ref\": \"<a.part>:mount(end_b)\"} (model_reference {\"section\": \"Array\"}); the array resolves both before this schema applies.";

/// The restrictions of the live server's model_command, for every command.
const LIVE: &str = "Live: one undo step labeled (agent); refused while the document is read-only; while a sketch is open, only sketch commands on it, edit_feature of it, undo and redo run, the others wait until it is finished.";

/// The restriction of the library forms ([`crate::print_library::LIBRARY_FORMS`],
/// `command_class_with` in `core/model-api/src/classes.rs`) in the
/// headless server.
const LIBRARY_FORM: &str = "MCP refuses its library form: library given as a library's name (or based_on as an object) reads or writes that library's folder; leave them out to work on the design's own items.";

/// The restriction of the library forms in the live server (mitcad#2224):
/// refused, as in the headless server, unless the user allows it.
const LIVE_LIBRARY_FORM: &str = "MCP refuses its library form (library given as base, user or project, or based_on as a library's item {library, id}: it reads or writes that library's folder) unless the user allows agents to use the print libraries (Preferences › AI Assistants › Agents may use my print libraries); then it runs with the open design's own project (leave project out). Otherwise leave them out to work on the design's own items.";

/// The restrictions of the headless server's model_command, for every
/// command.
const HEADLESS: &str = "Headless: the document handle is required.";

/// A feature id, `F<number>`.
fn feature_uid(description: &str) -> Value {
    json!({"type": "string", "pattern": "^F(0|[1-9][0-9]*)$", "description": description})
}

/// A value: a number in mm (lengths) or radians (angles), or text read as
/// an expression with units and parameters.
fn value_input(description: &str) -> Value {
    json!({
        "type": ["number", "string"],
        "description": format!("{description}: a number in mm (a length) or radians (an angle), or text read as an expression with units and parameters (\"40 mm\", \"w / 2\", \"90 deg\")")
    })
}

/// A parameter limit as `limits.rs` reads it: a value, or null or "" to
/// remove it.
fn limit(description: &str) -> Value {
    json!({"type": ["number", "string", "null"], "description": format!("{description} (a value or an expression; null or \"\" removes it; model_reference {{\"section\": \"Parameter limits\"}})")})
}

/// A parameter's type (mitcad#2691), or null or "" for the derived one.
fn parameter_type() -> Value {
    json!({"type": ["string", "null"], "enum": ["number", "integer", "boolean", "choice", "text", "", null], "description": "Its type: number, integer (a unitless whole number), boolean (1 or 0), choice (one of its values) or text; null or \"\": the type its unit and values give. A type that does not fit the unit or values is refused"})
}

/// A text form property (mitcad#2691): a text, null or "" to clear it.
fn form_text(description: &str) -> Value {
    json!({"type": ["string", "null"], "description": description})
}

/// The control the form gives a field (mitcad#2691).
fn widget() -> Value {
    json!({"type": ["string", "null"], "enum": ["field", "slider", "checkbox", "dropdown", "pictures", "", null], "description": "The form's control: field, slider (needs min and max), checkbox (a boolean), dropdown or pictures (a choice); null or \"\": its type's default"})
}

/// Texts by allowed value (mitcad#2691): keyed by the value's expression
/// as written in `values`.
fn value_texts(description: &str) -> Value {
    json!({"type": ["object", "null"], "additionalProperties": {"type": "string"}, "description": format!("{description}, keyed by the value's expression as written in values ({{\"'flat'\": \"Flat base\"}})")})
}

/// A list of ids or names.
fn ids(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "string"}, "description": description})
}

/// An id or a name.
fn id(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

/// A switch with its default.
fn flag(default: bool, description: &str) -> Value {
    json!({"type": "boolean", "default": default, "description": description})
}

fn number(description: &str) -> Value {
    json!({"type": "number", "description": description})
}

fn text(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

/// A length, mm, or an expression in the design's parameters.
fn length(description: &str) -> Value {
    json!({"type": ["number", "string"], "description": format!("{description}; mm or an expression")})
}

fn object(description: &str) -> Value {
    json!({"type": "object", "description": description})
}

/// One of a closed set of words.
fn choice(values: &[&str], description: &str) -> Value {
    json!({"type": "string", "enum": values, "description": description})
}

/// A body or an occurrence on a print plate.
fn plate_item(with_count: bool) -> Value {
    let mut properties = json!({
        "body": {"type": "string", "minLength": 1, "description": "A printed body by its uid (F2.b0) or name"},
        "occurrence": {"type": "string", "minLength": 1, "description": "An occurrence by its path of uids or names (\"O1/O4\", \"Arm:1/Pin:2\"): its printed bodies as assembled"}
    });
    if with_count {
        properties["count"] = json!({"type": "integer", "minimum": 1, "maximum": 999, "description": "Copies printed; left out: the count the item has (here or on the plate it leaves), else 1"});
    } else {
        properties["count"] = json!({"type": "integer", "description": "Not read"});
    }
    json!({
        "type": "object",
        "properties": properties,
        "oneOf": [{"required": ["body"]}, {"required": ["occurrence"]}],
        "additionalProperties": false
    })
}

/// A command's schema as written here: `description`, `properties` (its
/// fields without `cmd`), `required`, `examples` and, where it has its
/// own, `restrictions` and `oneOf` (fields of which one is given, each as
/// `{"required": [field]}`). The generated API reference reads it too
/// (mitcad#2606).
pub(crate) fn spec(name: &str) -> Option<Value> {
    let plate = || json!({"type": "string", "minLength": 1, "description": "A print plate by its id (plate2) or name"});
    let spec = match name {
        "add_feature" => json!({
            "description": "Adds a feature at the timeline marker (or after/index) and recomputes. Result: uid, name, parameters created.",
            "properties": {
                "def": {},
                "name": {"type": "string", "description": "The feature's name; default the type's next name (Extrude1)"},
                "component": {"type": "string", "description": "The component (uid or name) it goes into; the active component when left out"},
                "after": feature_uid("Inserted just after this feature instead of at the marker"),
                "index": {"type": "integer", "minimum": 0, "description": "Inserted at this timeline position (the number of features before it) instead of at the marker"},
                "fit_faces": {"type": "boolean", "default": false, "description": "A thread whose faces do not fit it gets them fitted in the same undo step"},
                "shared": {"type": "string", "enum": ["parameter", "own"], "description": "With fit_faces: change a named parameter used elsewhere too (parameter) or give the dimension its own value (own)"},
                "uid": feature_uid("The feature's uid instead of the next one (an exported script keeps its features' uids); refused when a feature has it, not with fit_faces"),
                "pieces": {"type": "array", "items": {"type": "object"}, "description": "With uid: what the feature remembers of the pieces of its splits, as the design file keeps it (an exported script's split pieces keep their ids)"},
                "display_size": {"type": ["number", "array", "null"], "exclusiveMinimum": 0, "maximum": 1000000, "items": {"type": "number", "exclusiveMinimum": 0, "maximum": 1000000}, "minItems": 2, "maxItems": 2, "description": "A construction plane's square side (or [width, height]) or axis's length as drawn, mm, set in the same undo step; null or left out: drawn fitted to what it is made from"},
                "display_offset": {"type": ["array", "null"], "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "A construction plane's drawing moved from where it is fitted, mm along the plane's x and y axes, in the same undo step"},
                "screen_size": {"type": "boolean", "default": false, "description": "A construction plane or axis drawn at a size on the screen whatever the zoom (Keep Screen Size), set in the same undo step"},
                "placement_sketch": {"type": "array", "minItems": 1, "items": {"type": "object"}, "description": "A hole only: the places of its holes on one face of a body (each like a hole's at placement: {\"face\": {\"body\", \"face\"}, \"edge1\", \"offset1\", \"edge2\", \"offset2\"}); a sketch on that face is added with a point at each place and its two distances as dimensions to the edges projected into it, and the hole on every point of that sketch, in one undo step (the reply names the sketch). Not with uid, after, index or fit_faces"},
                "name_by_kind": {"type": "boolean", "default": false, "description": "A joint or motion link without a name is named after its type (Revolute1, RackPinion1) instead of Joint1 or MotionLink1; ignored for other features"}
            },
            "required": ["def"],
            "examples": [
                {"cmd": "add_feature", "name": "Base", "def": {"type": "extrude",
                  "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
                  "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}
            ]
        }),
        "edit_feature" => json!({
            "description": "Replaces a feature's definition (the same type) and recomputes. Result: parameters created.",
            "properties": {
                "uid": feature_uid("The feature (F<number>; a name is refused)"),
                "def": {},
                "display_size": {"type": ["number", "array", "null"], "exclusiveMinimum": 0, "maximum": 1000000, "items": {"type": "number", "exclusiveMinimum": 0, "maximum": 1000000}, "minItems": 2, "maxItems": 2, "description": "A construction plane's square side (or [width, height]) or axis's length as drawn, mm, set in the same undo step; null clears it (drawn fitted), left out keeps it"},
                "display_offset": {"type": ["array", "null"], "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "A construction plane's drawing moved from where it is fitted, mm along the plane's x and y axes, in the same undo step; null puts it back, left out keeps it"},
                "screen_size": {"type": "boolean", "description": "Keep Screen Size of a construction plane or axis (drawn at a size on the screen whatever the zoom), set in the same undo step; left out keeps it"},
                "follow_kind": {"type": "boolean", "default": false, "description": "A joint or motion link whose type the edit changes is renamed after its new type (Revolute1 becomes Rigid1) while its name is automatic, in the same undo step; a name the user gave stays"},
                "name": {"type": "string", "minLength": 1, "description": "The feature's name from now on, set in the same undo step; left out keeps it"}
            },
            "required": ["uid", "def"],
            "examples": [
                {"cmd": "edit_feature", "uid": "F2", "def": {"type": "extrude",
                  "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
                  "extent": {"type": "distance", "distance": "h"}, "operation": "new_body"}}
            ]
        }),
        "delete_feature" => json!({
            "description": "Deletes a feature. Result: deleted (uids in timeline order).",
            "properties": {
                "uid": feature_uid("The feature"),
                "dependents": {"type": "boolean", "default": false, "description": "Also delete the features that depend on it"}
            },
            "required": ["uid"],
            "examples": [{"cmd": "delete_feature", "uid": "F3"}, {"cmd": "delete_feature", "uid": "F1", "dependents": true}]
        }),
        "suppress_feature" => json!({
            "description": "Suppresses a feature, takes the suppression away, or makes it follow a condition. With dependents, the result lists in suppressed the features whose suppression changed (uids in timeline order).",
            "properties": {
                "uid": feature_uid("The feature"),
                "suppressed": {"type": "boolean", "default": true, "description": "true suppresses, false takes the suppression away"},
                "expression": {"type": "string", "description": "Instead of suppressed: a condition the suppression follows (Holes == 'No'); \"\" removes it"},
                "dependents": {"type": "boolean", "default": false, "description": "When suppressing: also suppress the active features that depend on it, in the same undo step; one whose suppression follows a condition is left to it. Not with suppressed false or expression"}
            },
            "required": ["uid"],
            "examples": [{"cmd": "suppress_feature", "uid": "F3"}, {"cmd": "suppress_feature", "uid": "F3", "expression": "Holes == 'No'"}, {"cmd": "suppress_feature", "uid": "F2", "dependents": true}, {"cmd": "suppress_feature", "uid": "F3", "suppressed": false}]
        }),
        "rename_feature" => json!({
            "description": "Renames a feature.",
            "properties": {
                "uid": feature_uid("The feature"),
                "name": {"type": "string", "minLength": 1, "description": "Its new name"}
            },
            "required": ["uid", "name"],
            "examples": [{"cmd": "rename_feature", "uid": "F2", "name": "Base"}]
        }),
        "add_parameter" => json!({
            "description": "Adds a named user parameter.",
            "properties": {
                "name": {"type": "string", "minLength": 1, "description": "Its name: not a unit, function or constant (round, mm, pi)"},
                "value": value_input("Its value"),
                "expression": {"type": "string", "description": "Instead of value: an expression"},
                "unit": {"type": "string", "description": "Its unit (mm, in, deg, ...); left out: from the value"},
                "comment": {"type": "string", "default": "", "description": "A comment"},
                "min": limit("The least value"),
                "max": limit("The greatest value"),
                "step": limit("The step between allowed values"),
                "strict": {"type": "boolean", "description": "Refuse values outside the limits instead of warning"},
                "values": {"type": ["array", "null"], "description": "The allowed values (expression texts or numbers); null or [] removes them"},
                "group": {"type": "string", "default": "", "description": "Its group: a path nested with / (Cabinet/Doors), made when it does not exist; empty for none"},
                "type": parameter_type(),
                "published": {"type": ["boolean", "null"], "description": "On the design's form (true or false); null or left out: as its group"},
                "favorite": {"type": "boolean", "description": "Another name of published"},
                "label": form_text("The name the form shows; empty: the name with _ as spaces"),
                "help": form_text("A sentence or two the form shows as the field's help"),
                "widget": widget(),
                "value_labels": value_texts("A label per allowed value"),
                "value_pictures": value_texts("A picture per allowed value: an image file beside the design (a relative path) or an icon name of the app"),
                "visible_when": form_text("A condition (Holes, Width > 100 mm): the field is shown only while it holds"),
                "formula": form_text("The default expression of a driven default; without value or expression it is the expression too"),
                "per_occurrence": {"type": "boolean", "description": "Kept per occurrence of an inserted component of this design (a label's text): set with set_occurrence_parameters"}
            },
            "required": ["name"],
            "examples": [{"cmd": "add_parameter", "name": "w", "value": "40 mm", "comment": "Width"}, {"cmd": "add_parameter", "name": "half", "expression": "w / 2"}, {"cmd": "add_parameter", "name": "Holes", "expression": "1", "type": "boolean", "published": true, "label": "Mounting holes"}]
        }),
        "set_parameter" => json!({
            "description": "Changes a parameter, all its fields in one undo step. Result: changed (the parameters whose values changed).",
            "properties": {
                "name": {"type": "string", "minLength": 1, "description": "The parameter"},
                "value": {"type": ["number", "string", "boolean"], "description": "Its new value, written in the parameter's unit: a number in mm (a length) or radians (an angle), or text read as an expression with units and parameters (\"40 mm\", \"w / 2\"); a boolean's true or false is written 1 or 0"},
                "expression": {"type": "string", "description": "Instead of value: an expression"},
                "unit": {"type": "string", "description": "Its unit"},
                "comment": {"type": "string", "description": "Its comment"},
                "favorite": {"type": "boolean", "description": "Another name of published"},
                "min": limit("The least value"),
                "max": limit("The greatest value"),
                "step": limit("The step between allowed values"),
                "strict": {"type": "boolean", "description": "Refuse values outside the limits instead of warning"},
                "values": {"type": ["array", "null"], "description": "The allowed values; null or [] removes them"},
                "group": {"type": "string", "description": "A user parameter's group: a path nested with / (Cabinet/Doors), made when it does not exist; \"\" takes it out of its group"},
                "type": parameter_type(),
                "published": {"type": ["boolean", "null"], "description": "A user parameter on the design's form (true or false), or null to follow its group"},
                "label": form_text("The name the form shows; null or \"\": the name with _ as spaces"),
                "help": form_text("A sentence or two the form shows as the field's help; null or \"\" clears it"),
                "widget": widget(),
                "value_labels": value_texts("A label per allowed value; null clears them"),
                "value_pictures": value_texts("A picture per allowed value (an image file beside the design, or an icon name of the app); null clears them"),
                "visible_when": form_text("A condition (Holes, Width > 100 mm): the field is shown only while it holds; null or \"\" removes it"),
                "formula": form_text("The default expression of a driven default; without value or expression it becomes the expression; null or \"\" removes it"),
                "reset": {"type": "boolean", "default": false, "description": "Puts the formula back as the expression"},
                "per_occurrence": {"type": "boolean", "description": "A user parameter kept per occurrence of an inserted component of this design (a label's text): each occurrence may have its own value, set with set_occurrence_parameters"}
            },
            "required": ["name"],
            "examples": [{"cmd": "set_parameter", "name": "w", "value": 50}, {"cmd": "set_parameter", "name": "w", "expression": "2 * h"}, {"cmd": "set_parameter", "name": "w", "group": "Cabinet"}, {"cmd": "set_parameter", "name": "w", "published": true, "label": "Width", "help": "The bracket's width"}]
        }),
        // Groups of user parameters (mitcad#2180): organization only,
        // nothing recomputed.
        "add_parameter_group" => json!({
            "description": "Makes a group of user parameters, with the parent groups it lacks; a group may hold no parameter. Result: group (its path).",
            "properties": {
                "group": {"type": "string", "minLength": 1, "description": "Its path, nested with / (Cabinet/Doors)"}
            },
            "required": ["group"],
            "examples": [{"cmd": "add_parameter_group", "group": "Cabinet/Doors"}]
        }),
        "rename_parameter_group" => json!({
            "description": "Renames a group of user parameters: its subgroups and the parameters in them follow. Refused when another group has the new path. Result: group (the new path).",
            "properties": {
                "group": {"type": "string", "minLength": 1, "description": "The group's path"},
                "new_group": {"type": "string", "minLength": 1, "description": "Its whole new path (Cabinet/Fronts)"}
            },
            "required": ["group", "new_group"],
            "examples": [{"cmd": "rename_parameter_group", "group": "Cabinet/Doors", "new_group": "Cabinet/Fronts"}]
        }),
        "delete_parameter_group" => json!({
            "description": "Deletes a group of user parameters: its parameters move to its parent group (out of any group at the top) and its subgroups up a level; no parameter is deleted. Result: moved (the parameters that were in it).",
            "properties": {
                "group": {"type": "string", "minLength": 1, "description": "The group's path"}
            },
            "required": ["group"],
            "examples": [{"cmd": "delete_parameter_group", "group": "Cabinet"}]
        }),
        "set_parameter_group" => json!({
            "description": "Moves user parameters into a group in one undo step (the group made when it does not exist), or out of their groups with \"\". Result: group.",
            "properties": {
                "names": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The user parameters"},
                "group": {"type": "string", "default": "", "description": "The group's path; empty for none"}
            },
            "required": ["names"],
            "examples": [{"cmd": "set_parameter_group", "names": ["width", "depth"], "group": "Cabinet"}]
        }),
        // The form properties of groups (mitcad#2691): nothing recomputed.
        "set_parameter_group_properties" => json!({
            "description": "Changes a parameter group's properties as a section of the design's form, in one undo step that recomputes nothing. Result: group.",
            "properties": {
                "group": {"type": "string", "minLength": 1, "description": "The group's path"},
                "label": form_text("The section's title; null or \"\": the group's own name"),
                "help": form_text("A sentence shown under the title; null or \"\" clears it"),
                "icon": form_text("An icon name of the app's icon set; null or \"\" clears it"),
                "collapsed": {"type": "boolean", "description": "The section starts collapsed"},
                "visible_when": form_text("A condition: the section and everything in it is shown only while it holds; null or \"\" removes it"),
                "published": {"type": ["boolean", "null"], "description": "Its parameters are on the form (true) or not (false); null: as its parent group. A parameter's own flag goes first"},
                "order": {"type": "array", "items": {"type": "string"}, "description": "The group's own parameters in form order; those not listed follow in the order they were made"}
            },
            "required": ["group"],
            "examples": [{"cmd": "set_parameter_group_properties", "group": "Size", "label": "Overall size", "published": true}]
        }),
        "order_parameter_group" => json!({
            "description": "Puts a group's own parameters and/or its subgroups in a new form order, in one undo step that recomputes nothing; those not listed follow in their order. Result: group.",
            "properties": {
                "group": {"type": "string", "default": "", "description": "The group's path; \"\" for the top level (the parameters of no group and the groups at the top)"},
                "parameters": {"type": "array", "items": {"type": "string"}, "description": "The group's own parameters in the new order"},
                "subgroups": {"type": "array", "items": {"type": "string"}, "description": "Its subgroups' own names in the new order"}
            },
            "required": [],
            "examples": [{"cmd": "order_parameter_group", "group": "", "subgroups": ["Size", "Holes"]}]
        }),
        "undo" => json!({
            "description": "Undoes the last undo step. Result: label (null when there was none).",
            "properties": {
                "keep_redo": flag(true, "False drops the step undone instead of keeping it for redo (an action taken back as if it had not been made); the redo steps already there stay")
            },
            "required": [],
            "examples": [{"cmd": "undo"}, {"cmd": "undo", "keep_redo": false}],
            "restrictions": ["Runs alone, not in a model_command array."]
        }),
        "redo" => json!({
            "description": "Redoes the last undone step. Result: label (null when there was none).",
            "properties": {},
            "required": [],
            "examples": [{"cmd": "redo"}],
            "restrictions": ["Runs alone, not in a model_command array."]
        }),
        "address_comment" => json!({
            "description": "Marks an open comment addressed, saying what was done; put it in the same model_command array as the change. Resolving is left to the user.",
            "properties": {
                "id": {"type": "string", "minLength": 1, "description": "The comment (C3)"},
                "resolution": {"type": "string", "minLength": 1, "description": "What was done, briefly"},
                "author": {"type": "string", "description": "Set by MCP to the client's name; a value given is replaced"}
            },
            "required": ["id", "resolution"],
            "examples": [{"cmd": "address_comment", "id": "C3", "resolution": "Made the hole an M6 thread"}]
        }),
        "add_print_plate" => json!({
            "description": "Adds a print plate. Result: id, name.",
            "properties": {
                "name": {"type": "string", "minLength": 1, "description": "Its name, unique ignoring case; default Plate <n>"}
            },
            "required": [],
            "examples": [{"cmd": "add_print_plate", "name": "Vase"}]
        }),
        "edit_print_plate" => json!({
            "description": "Renames a print plate, sets or takes away its own print process values, and assigns its filaments to nozzles by hand.",
            "properties": {
                "plate": {"type": "string", "minLength": 1, "description": "A print plate by id (plate1) or name; left out only with nozzles alone, for the build of a design that has no print plates"},
                "name": {"type": "string", "minLength": 1, "description": "Its new name"},
                "values": {"type": "object", "additionalProperties": true, "description": "Print Process values by their keys in the key map's JSON form (spiral_vase, layer_height, perimeter_generator; model_reference {\"query\": \"print_keys\"}); a key's null takes its value away"},
                "nozzles": {"type": ["array", "null"], "description": "The whole list of the plate's nozzle assignments, for a printer of several nozzles and a Bambu Studio project; null or [] takes them away, and the project's own mode decides again", "items": {
                    "type": "object",
                    "properties": {
                        "material": {"type": "string", "minLength": 1, "description": "The filament: a material by id or name"},
                        "appearance": {"type": "string", "description": "Only the material in this appearance (an id); left out: in every one without an assignment of its own"},
                        "nozzle": {"type": "integer", "minimum": 1, "maximum": 16, "description": "The nozzle, from 1"},
                        "volume": {"type": "integer", "minimum": 0, "maximum": 15, "description": "The nozzle's volume type: 0 standard (default), 1 high flow, 2 hybrid, 3 TPU high flow"}
                    },
                    "required": ["material", "nozzle"]
                }}
            },
            "required": [],
            "examples": [
                {"cmd": "edit_print_plate", "plate": "Vase", "name": "Vases", "values": {"spiral_vase": true, "layer_height": null}},
                {"cmd": "edit_print_plate", "plate": "Vase", "nozzles": [{"material": "pla", "nozzle": 1}]}
            ]
        }),
        "move_print_plate" => json!({
            "description": "Moves a print plate in the order.",
            "properties": {
                "plate": plate(),
                "index": {"type": "integer", "minimum": 0, "description": "Its place in the order, from 0"}
            },
            "required": ["plate", "index"],
            "examples": [{"cmd": "move_print_plate", "plate": "Vase", "index": 0}]
        }),
        "delete_print_plate" => json!({
            "description": "Deletes a print plate; what was on it goes on no plate (the first one's).",
            "properties": {"plate": plate()},
            "required": ["plate"],
            "examples": [{"cmd": "delete_print_plate", "plate": "Vase"}]
        }),
        "place_on_plate" => json!({
            "description": "Puts bodies and occurrences on a print plate; an item on another plate moves. Result: moved (each item that left another plate, with from and to) and warnings.",
            "properties": {
                "plate": plate(),
                "items": {"type": "array", "minItems": 1, "items": plate_item(true)}
            },
            "required": ["plate", "items"],
            "examples": [{"cmd": "place_on_plate", "plate": "Vase", "items": [{"body": "Body1", "count": 4}, {"occurrence": "Arm:1"}]}]
        }),
        "remove_from_plates" => json!({
            "description": "Takes plate items (bodies and occurrences) off their print plates, back to the first plate; a target that is no item is refused (hide a body to keep it off the plates).",
            "properties": {
                "items": {"type": "array", "minItems": 1, "items": plate_item(false)}
            },
            "required": ["items"],
            "examples": [{"cmd": "remove_from_plates", "items": [{"occurrence": "O1"}]}]
        }),
        "switch_board" => json!({
            "description": "Switches a board that a Bend Board bent to flat or bent at the timeline marker, in one undo step: it adds a Flatten Board or a Bend Again, or takes the last one back when nothing has used the board since. Result: added (the feature's uid), status and its warnings, or removed (the uid of the switch taken back). A switch that would fail is refused and changes nothing.",
            "properties": {
                "body": {"type": "string", "minLength": 1, "description": "The board's body uid (F1.b0; a name is refused), as board_states lists it"},
                "to": {"type": "string", "enum": ["flat", "bent"], "description": "The shape to give it"}
            },
            "required": ["body", "to"],
            "examples": [{"cmd": "switch_board", "body": "F1.b0", "to": "flat"}, {"cmd": "switch_board", "body": "F1.b0", "to": "bent"}]
        }),
        _ => return FAMILIES.iter().find_map(|(_, spec)| spec(name)),
    };
    Some(spec)
}

/// Every command with a schema, in the reference's order.
fn all_commands() -> impl Iterator<Item = &'static str> {
    COMMANDS
        .iter()
        .chain(FAMILIES.iter().flat_map(|(commands, _)| commands.iter()))
        .copied()
}

/// A feature definition's schema: its type, from the feature types the
/// server permits, and where each type's fields are.
fn feature_def(vocabulary: &Vocabulary) -> Value {
    let mut kind = json!({"type": "string", "description": "The feature type"});
    if !vocabulary.features.is_empty() {
        kind["enum"] = json!(vocabulary.features);
    }
    json!({
        "type": "object",
        "description": "A feature definition: its type and that type's fields. model_reference {\"feature\": \"<type>\"} gives a type's fields and an example definition.",
        "properties": {"type": kind},
        "required": ["type"],
        "x-mitcad-reference": "model_reference {\"feature\": \"<type>\"}"
    })
}

/// The commands with a schema that the server permits (all of them when
/// its vocabulary does not say).
pub fn schema_commands(vocabulary: &Vocabulary) -> Vec<&'static str> {
    all_commands()
        .filter(|name| permits(vocabulary, name))
        .collect()
}

fn permits(vocabulary: &Vocabulary, name: &str) -> bool {
    vocabulary.commands.is_empty() || vocabulary.commands.iter().any(|known| known == name)
}

/// A command's JSON Schema for a server (`live` or headless) with this
/// vocabulary; None for a command without one, or one the server does not
/// permit.
pub fn command_schema(name: &str, vocabulary: &Vocabulary, live: bool) -> Option<Value> {
    if !permits(vocabulary, name) {
        return None;
    }
    let spec = spec(name)?;
    let mut properties = Map::new();
    properties.insert("cmd".to_owned(), json!({"const": name}));
    if let Some(own) = spec["properties"].as_object() {
        for (field, schema) in own {
            // A feature definition is written `"def": {}` in a spec; another
            // command's `def` (an analysis) has its own schema.
            let feature = schema.as_object().is_some_and(Map::is_empty);
            let schema = if field == "def" && feature {
                feature_def(vocabulary)
            } else {
                schema.clone()
            };
            properties.insert(field.clone(), schema);
        }
    }
    let mut required = vec![json!("cmd")];
    required.extend(spec["required"].as_array().cloned().unwrap_or_default());
    let mut restrictions: Vec<Value> = spec["restrictions"].as_array().cloned().unwrap_or_default();
    if crate::print_library::LIBRARY_FORMS.contains(&name) {
        restrictions.push(json!(if live {
            LIVE_LIBRARY_FORM
        } else {
            LIBRARY_FORM
        }));
    }
    restrictions.push(json!(if live { LIVE } else { HEADLESS }));
    restrictions.push(json!(ARRAY_NOTE));
    let mut schema = json!({
        "$schema": DIALECT,
        "title": name,
        "description": format!(
            "{} Its reference: model_reference {{\"command\": \"{name}\"}}.",
            spec["description"].as_str().unwrap_or_default()
        ),
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
        "examples": spec["examples"],
        "x-mitcad-server": if live { "live" } else { "headless" },
        "x-mitcad-restrictions": restrictions
    });
    if let Some(alternatives) = spec.get("oneOf") {
        schema["oneOf"] = alternatives.clone();
    }
    Some(schema)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_command_has_a_schema_and_its_examples_name_it() {
        let all = Vocabulary::default();
        for name in all_commands() {
            let schema =
                command_schema(name, &all, false).unwrap_or_else(|| panic!("{name}: no schema"));
            assert_eq!(schema["$schema"], DIALECT);
            assert_eq!(schema["properties"]["cmd"]["const"], name);
            assert_eq!(schema["additionalProperties"], false);
            let properties = schema["properties"].as_object().unwrap();
            for required in schema["required"].as_array().unwrap() {
                assert!(
                    properties.contains_key(required.as_str().unwrap()),
                    "{name}: {required} is required but not a property"
                );
            }
            let examples = schema["examples"].as_array().unwrap();
            assert!(!examples.is_empty(), "{name}: no example");
            for example in examples {
                assert_eq!(example["cmd"], name, "{name}: {example}");
                for field in example.as_object().unwrap().keys() {
                    assert!(properties.contains_key(field), "{name}: {field}");
                }
                for required in schema["required"].as_array().unwrap() {
                    assert!(
                        example.get(required.as_str().unwrap()).is_some(),
                        "{name}: an example without {required}"
                    );
                }
                // One of the alternatives, where there are some.
                if let Some(alternatives) = schema["oneOf"].as_array() {
                    let given = alternatives
                        .iter()
                        .filter(|form| {
                            form["required"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .all(|field| example.get(field.as_str().unwrap()).is_some())
                        })
                        .count();
                    assert_eq!(given, 1, "{name}: {example}");
                }
            }
            assert!(
                schema["description"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("{{\"command\": \"{name}\"}}"))
            );
        }
        assert!(spec("no_such_command").is_none());
        assert!(command_schema("no_such_command", &all, false).is_none());
    }

    #[test]
    fn a_schema_follows_the_server_and_its_vocabulary() {
        let vocabulary = Vocabulary {
            queries: vec![],
            commands: vec!["add_feature".to_owned(), "undo".to_owned()],
            features: vec!["extrude".to_owned(), "fillet".to_owned()],
        };
        // A command the server does not permit has no schema.
        assert!(command_schema("place_on_plate", &vocabulary, false).is_none());
        assert_eq!(schema_commands(&vocabulary), ["add_feature", "undo"]);
        let headless = command_schema("add_feature", &vocabulary, false).unwrap();
        let live = command_schema("add_feature", &vocabulary, true).unwrap();
        assert_eq!(headless["x-mitcad-server"], "headless");
        assert_eq!(live["x-mitcad-server"], "live");
        // The feature types are the server's, with where their fields are.
        let def = &live["properties"]["def"];
        assert_eq!(
            def["properties"]["type"]["enum"],
            json!(["extrude", "fillet"])
        );
        assert!(
            def["x-mitcad-reference"]
                .as_str()
                .unwrap()
                .contains("\"feature\"")
        );
        let restrictions = live["x-mitcad-restrictions"].to_string();
        assert!(restrictions.contains("read-only"));
        assert!(restrictions.contains("\\\"as\\\""));
        let undo = command_schema("undo", &vocabulary, true).unwrap();
        assert!(
            undo["x-mitcad-restrictions"]
                .to_string()
                .contains("Runs alone")
        );
    }
}
