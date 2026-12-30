// SPDX-License-Identifier: MIT
use serde_json::{Value, json};

use crate::reference::echoed;

// The longest strings the tools take (mitcad#935), in characters: a
// handle or a command id, an owner, occurrence or other name, an entity's
// topological name (it nests the features it came through), a path.
const ID_CHARS: u64 = 256;
const NAME_CHARS: u64 = 1024;
const ENTITY_CHARS: u64 = 4096;
const PATH_CHARS: u64 = 4096;
// ui_screenshot's max_bytes (mitcad#1188), the encoded image's bytes: the
// smallest a caller may ask for, and the default and largest for an image
// returned inline (well within the 8 MiB frame once in base64). The
// application's mcp/ScreenshotBudget.hpp has the same numbers.
pub(crate) const SCREENSHOT_MIN_BYTES: u64 = 4096;
pub(crate) const SCREENSHOT_INLINE_BYTES: u64 = 5 * 1024 * 1024;
// ui_pick's points in one call (mitcad#3224); the application's
// MainWindowMcpNavigation.cpp has the same number.
const PICK_POINTS: u64 = 64;
/// The longest tool description, in characters (mitcad#1506): the rules
/// of one tool are in its description, which clients keep whole.
#[cfg(test)]
pub(crate) const DESCRIPTION_CHARS: usize = 2048;

/// How a sketch's ids are given out (mitcad#1269), in `model_command`'s
/// description since the server instructions became too long to arrive
/// whole (mitcad#1506); the reference's "Sketch commands" says it too. An
/// array's entries refer to earlier results by name, never by predicted
/// ids, and coordinates may be expressions (mitcad#1897).
pub(crate) const SKETCH_IDS: &str = "In a sketch, points, curves and texts share one numbering (p3, c4, t5) and constraints and dimensions another (k6): take ids from results or the sketch query, never predict them. In an array, name an entry (\"as\": \"l1\") and a later entry takes its result with {\"ref\": \"l1.end\"} (the point at its end as written; l1.made.0: its curve). A point input [x, y] is always a new point, also where a curve ends; a text coordinate (\"w/2\") stays a dimension. To join a new curve to an end, give its id or ref, or hold the two ends together afterwards with a coincident constraint.";

/// `model_command`'s description in labelled lines (mitcad#1897): what
/// both servers share, then the server's own line (`server`). Array
/// composition and point identity stay together; the batch references'
/// syntax is the reference's Array section.
fn command_description(server: &str) -> String {
    let ids = format!("Sketch IDs and points: {SKETCH_IDS}");
    [
        "Apply a JSON model command, or an array of them, to a document. Look up its fields and JSON Schema (add_feature: its feature type) with model_reference first.",
        "Array: runs in order as one undo step. A refused entry stops it and undoes the entries before it (entry names it); an entry whose added or edited feature fails stops it, applied (stopped_at; earlier entries stay). Reuse an earlier result without predicting ids: \"as\": \"<name>\" names it, {\"ref\": \"<name>.<path>\"} reads it (see the Array section of model_reference). Query only for topology no result gives.",
        ids.as_str(),
        "Result: the document's state and what changed (changes); timeline: full gives the whole timeline and bodies instead, none neither; hints: up to 3 modeling tips (false omits them).",
        "Errors: isError is true only when a command is refused or a feature it added or edited fails; failed_features lists every failed feature (edited, new). A failed feature stays in the timeline: edit it, or undo or delete_feature. Unexpected result: model_reference {\"guide\": \"bug-reporting\"}.",
        server,
    ]
    .join("\n")
}

/// The headless server's own line of `model_command`'s description.
const COMMAND_HEADLESS: &str = "Headless: import_print_profile and import_slicer_presets read only workspace sources into the design (into omitted or design; no project); inherited JSON needs a confined slicer folder. A mesh or CAD file comes in with model_import; other file imports and external links are refused.";

/// The live server's own line of `model_command`'s description.
/// Print imports read from the folders for designs (mitcad#4404).
const COMMAND_LIVE: &str = "Live: one undo step labeled (agent) in the undo text; the user undoes with Ctrl+Z. With a sketch open, sketch.* commands on it, edit_feature of it, undo and redo go through the sketch session; others wait until the sketch or command panel is finished. Editing is refused when the document is read-only; file (but print imports from folders for designs), remote and internal ones are refused; undo and redo run alone.";

/// How the application's command ids are found (mitcad#1269), in
/// `ui_command`'s description (mitcad#1506).
pub(crate) const UI_COMMAND_IDS: &str = "ui_command with search (\"\" for all, or words such as \"fillet\") lists the command registry's ids with whether an agent may run each; an unknown id is refused with the nearest ones.";

pub(crate) fn tools() -> Vec<Value> {
    let document = json!({"type": "string", "minLength": 1, "maxLength": ID_CHARS, "description": "Explicit document handle returned by document_create or document_open"});
    let path = json!({"type": "string", "minLength": 1, "maxLength": PATH_CHARS, "description": "Path within the configured workspace"});
    vec![
        tool(
            "document_create",
            "Create an empty metric CAD document and return its handle. Documents remain open until closed or the server exits.",
            json!({}),
            &[],
            false,
            false,
        ),
        tool(
            "document_open",
            "Open a MitCad project within the configured workspace and return its document handle. The source file is not changed. A SolidCraft design (.sc, .solidcraft) is imported with its history into a new, unsaved document (save it with document_save and a path); a .sc file whose format key is not SolidCraft's is refused.",
            json!({"path": path}),
            &["path"],
            false,
            false,
        ),
        tool(
            "document_list",
            "List open document handles and their saved paths and modification state.",
            json!({}),
            &[],
            true,
            false,
        ),
        tool(
            "document_close",
            "Close a document. Unsaved changes prevent closing unless discard is explicitly true.",
            json!({
                "document": document,
                "discard": {"type": "boolean", "default": false, "description": "Explicitly discard unsaved changes"}
            }),
            &["document"],
            false,
            true,
        ),
        tool(
            "model_query",
            "Read a document using one existing JSON model query. model_reference lists the query names and gives each one's arguments and result (identities and units too). print_thickness answers its summary only (thinnest wall, where, regions, thin_triangles) unless the query sets triangles (true, with max_triangles to cap them). What numbers miss (a slab past a gable, a cut under a step) shows in a picture: model_render.",
            json!({"document": document, "query": query_schema()}),
            &["document", "query"],
            true,
            false,
        ),
        tool(
            "model_command",
            &command_description(COMMAND_HEADLESS),
            json!({
                "document": document,
                "command": command_schema(),
                "timeline": timeline_schema(),
                "hints": {"type": "boolean", "default": true,
                          "description": "Short modeling guidance for features added or edited by this call; false omits it"}
            }),
            &["document", "command"],
            false,
            true,
        ),
        tool(
            "document_save",
            "Save a document as a MitCad project inside the workspace. An existing file requires overwrite:true.",
            json!({
                "document": document,
                "path": path,
                "overwrite": {"type": "boolean", "default": false, "description": "Explicitly allow replacement of an existing file"},
                "export_on_save": {"type": "boolean", "default": false, "description": "Also write the design's Export on Save files (set_export_on_save); existing ones need overwrite. The result lists them in exported"}
            }),
            &["document", "path"],
            false,
            true,
        ),
        tool(
            "model_export",
            &format!(
                "Export geometry to a new file inside the workspace. Defaults are metric.\n\
                 {EXPORT_FILES}\n\
                 Bodies and mesh: {EXPORT_BODIES}; {EXPORT_MESH}\n\
                 {EXPORT_DXF}\n\
                 Drawings: {EXPORT_DRAWING} (sheet, orientation, scale, projection, views, section, hidden_lines, ...; model_reference {{\"section\": \"Exporting drawings\"}}).\n\
                 {EXPORT_3MF}\n\
                 USDZ: animation writes a mechanism's motion as time-sampled placements (poses per occurrence or body, a motion study or an explode view; model_reference {{\"section\": \"Animated USDZ\"}}).\n\
                 URDF: a ROS 2 package folder beside path (links, joints, an STL per body; package, effort, velocity; model_reference {{\"section\": \"URDF\"}}).\n\
                 {EXPORT_RESULT}"
            ),
            json!({
                "document": document,
                "path": path,
                "format": {"type": "string", "enum": ["step", "iges", "brep", "stl", "obj", "3mf", "usdz", "urdf", "dxf", "pdf", "svg"]},
                "bodies": {"type": "array", "items": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS}, "description": "Optional body identities, for example F7.b0; a hidden body listed is written, [] lists every body, hidden ones too. Left out: an STL or 3MF (with dialect or on_bed too) writes the bodies the design shows, as File > Export's Visible bodies (hidden bodies, those of hidden occurrences and, while something is isolated, what the isolation hides left out; each body at its shown placements), and is refused, writing nothing, when nothing is shown; plates, plate, occurrence, occurrences and whole choose for themselves; the other formats write every body"},
                // The visible bodies by a Display State (mitcad#6142).
                "display_state": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "A Display State's name (the display_states query lists them): the visible bodies as that state shows them, without applying it, so the design's display and undo history stay as they are; for STEP, IGES, BRep, STL, OBJ, 3MF and USDZ; not with bodies, plates or plate"},
                "sketch": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "Sketch feature identity for DXF, or for IGES (its curves as wire geometry, in sketch coordinates), for example F2"},
                "construction": {"type": "boolean", "default": false, "description": "With sketch: also write its construction curves and center lines, on the layer construction (left out by default)"},
                "points": {"type": "boolean", "default": true, "description": "With sketch: also write its free-standing points (not curve ends or centers) as POINT entities on the layer POINTS, for example hole marks; false leaves them out"},
                "flat_pattern": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "Sheet-metal body identity for a Flat Pattern DXF, for example F3.b0"},
                "drawing": {"type": "object", "description": "Drawing options (export_drawing without cmd, path and bodies), for example {\"sheet\": \"A3\", \"views\": [\"front\", \"top\", \"right\", \"iso\"], \"hidden_lines\": true}"},
                "cut_sheet": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "A cut sheet kept in the design (its id like D2, or its name) written as DXF or SVG: its parts' outlines at 1:1 on the layers CUT_OUTER and CUT_INNER"},
                "labels": {"type": "boolean", "default": false, "description": "With cut_sheet: each part's name as text on the layer LABEL"},
                // A drawing's 2D drafting as DXF (mitcad#5131).
                "drafting": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "DXF: a drawing's 2D drafting (its id like D1, or its name) written as drafting_export_dxf writes it: its model space, each sheet as a layout"},
                "block": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "With drafting: one of the drawing's blocks alone, by name"},
                // Write Block's objects and the model space alone (mitcad#5223).
                "handles": {"type": "array", "items": {"type": "string", "minLength": 1, "maxLength": 16}, "minItems": 1, "description": "With drafting: these entities of a space alone (their hex handles), with only what they use"},
                "sheet": {"type": "integer", "minimum": 0, "description": "With drafting and handles: the sheet (from 0) whose paper space holds them; the model space when left out"},
                "base": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "With drafting and handles: the point that becomes the file's origin ([0, 0] by default)"},
                "space": {"type": "string", "enum": ["model"], "description": "With drafting: model writes the model space alone, with only what it uses"},
                "version": {"type": "string", "enum": ["r2000", "r2004", "r2007", "r2010", "r2013", "r2018"], "description": "With drafting: the DXF version written (the drawing's own by default); what the version has no form for is written in one it has or left out, the result's notes say which"},
                "plates": {"type": "string", "enum": ["one_file", "file_per_plate"], "description": "3MF: the design's print plates instead of bodies, on the print bed: one_file every plate in path (Bambu Studio, OrcaSlicer, QIDI Studio, PrusaSlicer 2.9+), file_per_plate a file per plate beside path, '<name> - <plate name>.3mf' (Cura, older PrusaSlicer); no bodies, occurrence, occurrences, whole or bed_face with it (model_reference {\"section\": \"Print plates\"})"},
                "plate": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "3MF: one print plate (its id like plate2, or its name) alone, in path, on the print bed"},
                "dialect": {"type": "string", "enum": ["bambu_studio", "orcaslicer", "qidi_studio", "prusaslicer", "cura"], "description": "3MF: the slicer whose print settings go with the bodies (model_reference {\"section\": \"Export to a slicer\"})"},
                "on_bed": {"type": "boolean", "default": false, "description": "3MF, STL, OBJ: the bodies on the print bed by their print bed faces, centered on the plate (implied by plates and plate)"},
                "center": {"type": "boolean", "default": true, "description": "On the print bed: each piece's middle over the plate's center; a 3MF with a dialect without on_bed: the whole build's middle over it (false keeps the design's X and Y)"},
                "drop": {"type": "boolean", "default": true, "description": "On the print bed: each piece's lowest point on the bed"},
                "auto_orient": {"type": "boolean", "default": true, "description": "On the print bed: a piece without a usable print bed face turned onto the face the automatic orientation finds"},
                "spacing": {"type": "number", "minimum": 0, "maximum": 1000, "default": 5, "description": "On the print bed: mm between neighboring pieces beyond their brims (model_reference {\"section\": \"Spacing beyond the brims\"})"},
                "bed_face": {"type": ["object", "array"], "description": "On the print bed: the print bed face that turns the piece it is in, {\"body\": \"F2.b0\", \"occurrence\": \"Arm:1\"} (occurrence \"\" or left out for the design itself), or a list of them, one per piece"},
                "occurrence": {"type": "string", "maxLength": NAME_CHARS, "description": "Only the placements by this occurrence (\"O1/O4\" or \"Arm:1/Pin:2\")"},
                "occurrences": {"type": "object", "description": "3MF: per body (uid or name), the occurrences whose placements are written, e.g. {\"F2.b0\": [\"Nuts:1\"]} (\"\" the design itself; [] all of them)"},
                "whole": {"type": "array", "items": {"type": "string", "maxLength": NAME_CHARS}, "description": "3MF on the print bed: occurrences sent whole, each one object as assembled"},
                // Print colours by height (mitcad#1596).
                "print_colors": {"type": "boolean", "default": false, "description": "USDZ: each placement in the colors of the filaments it prints with by height (the filament changes, set_filament_changes), as model_render's print_colors draws it, in place of the appearances; a 3MF for a slicer gets the changes themselves with dialect"},
                // The print appearances' relief (mitcad#6169).
                "print_textures": {"type": "boolean", "default": false, "description": "3MF, STL: the bodies' print appearances (set_print_appearance) as relief on their faces, as Send to Slicer's Print Textures writes them (model_reference {\"section\": \"Print appearances\"})"},
                // The mesh's tolerances and replacing a file (mitcad#1569).
                "refinement": refinement_schema(),
                // A USDZ's time-sampled placements (mitcad#1597).
                "animation": animation_schema(),
                // A URDF package (mitcad#2100).
                "package": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "URDF: the ROS package's name (lower-case letters, digits and single underscores, starting with a letter); the file's name made one by default"},
                "effort": {"type": "number", "exclusiveMinimum": 0, "default": 100, "description": "URDF: the effort limit of revolute (N m) and prismatic (N) joints"},
                "velocity": {"type": "number", "exclusiveMinimum": 0, "default": 1, "description": "URDF: the velocity limit of revolute (rad/s) and prismatic (m/s) joints"},
                "schema": {"type": "string", "enum": ["ap214", "ap242"], "default": "ap214", "description": "STEP: the file's schema; AP242 has the design's annotations too"},
                "annotations": {"type": "boolean", "default": true, "description": "STEP AP242: the annotations the design shows (dimensions with tolerances and fits, datums, feature control frames, notes) as data on the faces and edges, and as pictures; false: none. The result's annotations says what was written and why others were not"},
                "hidden_annotations": {"type": "boolean", "default": false, "description": "STEP AP242: the annotations the design hides too"},
                "overwrite": {"type": "boolean", "default": false, "description": "Explicitly allow replacement of existing files: path, and the other files the export writes (an OBJ's .mtl, a drawing's further sheets, file_per_plate's plate files)"}
            }),
            &["document", "path", "format"],
            false,
            false,
        ),
        // A circuit board linked from its .kicad_pcb file (mitcad#2648).
        tool(
            "model_insert_board",
            INSERT_BOARD,
            json!({
                "document": document,
                "path": {"type": "string", "minLength": 1, "maxLength": PATH_CHARS, "description": "The board's .kicad_pcb file within the configured workspace"},
                "holes": {"type": "string", "enum": ["all", "mounting", "none"], "default": "all", "description": "Which holes are drilled: all (pads and vias), mounting (holes without copper and those of mounting hole footprints) or none"},
                "copper": {"type": "boolean", "default": false, "description": "The outer copper (pads, tracks, vias, zone fills, texts) as thin bodies on the board's faces"},
                "silkscreen": {"type": "boolean", "default": false, "description": "The silkscreen's drawn items and texts as thin bodies"},
                "stand_ins": {"type": "boolean", "default": true, "description": "A 1 mm high stand-in for each footprint without a 3D model that can be read, of its courtyard, fabrication outline, silkscreen outline or pads; false leaves such footprints out"},
                "bom_excluded": {"type": "boolean", "default": false, "description": "Also the footprints left out of the bill of materials that have a 3D model that can be read, not counted in its quantities"},
                "name": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "The board component's name; the file's name by default"}
            }),
            &["document", "path"],
            false,
            false,
        ),
        // A mesh or CAD file read into the design (mitcad#4405).
        tool(
            "model_import",
            IMPORT,
            import_properties(&document),
            &["document"],
            false,
            false,
        ),
        {
            // The headless server draws pictures (mitcad#1486).
            let mut reference = reference_tool();
            reference["description"] = json!(format!(
                "{}\nPictures: to see what a document looks like, model_render draws it (PNG).",
                reference["description"].as_str().unwrap_or_default()
            ));
            reference
        },
        with_raytrace(with_overlay(render_tool())),
    ]
}

// model_insert_board's description (mitcad#2648), both servers'.
const INSERT_BOARD: &str = "Insert a printed circuit board from its .kicad_pcb file into the document, linked: the board's outline extruded by its thickness with the holes chosen, and each footprint of its parts list a read-only component where the file places it (on the bottom turned over), made of its 3D model's STEP file when that is in an allowed folder, else a 1 mm stand-in of its courtyard, fabrication or silkscreen outline or pads unless stand_ins is false (the answer's messages say which and why); with bom_excluded the footprints left out of the parts list come in too when their models can be read, not counted. Its reference, value and part number are the component's properties (sets Board and Identity). One undo step. update_link reads the file again keeping the placement and the options; set_board_options (model_command) changes the options. model_reference {\"section\": \"Circuit boards\"}. Answer: document, path and result (component, occurrence, name, bodies, components with name, component and occurrence, boxes, holes, options, messages).";

// model_import's description (mitcad#4405), both servers'; each adds where
// a path may be.
const IMPORT: &str = "Import a mesh or CAD file into the document, as File > Import does (the model's import_file): for example a user's STL of an existing part, to design a mating part around it. One base feature with a body per STEP part or solid, IGES solid or OBJ object, one mesh body for an STL file; glTF and 3MF files as their meshes; a STEP assembly as components; a .par or .psm file's exact bodies and an .asm assembly's components, its linked files taken from its own folder (import_par). Give the file by path, or its bytes in data (base64, at most 4 MiB of file; a larger file by path) with filename, whose extension says the format (.step, .stp, .iges, .igs, .brep, .brp, .stl, .obj, .glb, .gltf, .3mf, .serp, .par, .psm, .asm). name, unit_mm, wrap and annotations as import_file takes them, not with .par, .psm and .asm. One undo step; undo takes the import out. Result: import_file's (uid, name, bodies with uid, name and kind; component when wrapped), or import_par's report. Designs with their history (.f3d, .ipt and the like) are not read here.";

/// model_import's input (mitcad#4405): the file by path, or its bytes
/// inline with its name, and import_file's own fields.
fn import_properties(document: &Value) -> Value {
    // The base64 of IMPORT_DATA_BYTES with room for line breaks.
    let data_chars = 6 * 1024 * 1024;
    json!({
        "document": document,
        "path": {"type": "string", "minLength": 1, "maxLength": PATH_CHARS, "description": "The file within the configured workspace; instead of data. '..' is refused"},
        "data": {"type": "string", "minLength": 1, "maxLength": data_chars, "description": "Instead of path: the file's bytes in base64, at most 4 MiB of file (a larger file by path); needs filename"},
        "filename": {"type": "string", "minLength": 1, "maxLength": 255, "description": "With data: the file's name with its extension, which says its format, for example part.stl; the base feature's source and the undo step name it"},
        "name": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "The base feature's name; the file's name by default"},
        "unit_mm": {"type": "number", "exclusiveMinimum": 0, "default": 1, "description": "STL and OBJ: millimeters per file unit (25.4 for a file in inches)"},
        "wrap": {"type": "boolean", "description": "true: into a new component named after the file, placed in the active component; false: straight into the active component. Left out: true for STEP, IGES and BRep into a design with content, else false"},
        "annotations": {"type": "boolean", "default": true, "description": "STEP AP242: the file's annotations (dimensions with tolerances, datums, feature control frames, notes) come in on the bodies' faces and edges; false: the bodies only. The result's annotations says how many came in and what came in otherwise or not"}
    })
}

// model_export's description in labelled lines (mitcad#1897), the lines
// both servers share.
const EXPORT_FILES: &str = "Files: existing files are replaced only with overwrite: true (each checked before any is written).";
// The bodies written when none are listed (mitcad#5702, GitHub #1788), as
// File › Export's Visible bodies.
const EXPORT_BODIES: &str =
    "STL and 3MF write the visible bodies unless bodies lists some ([] all)";
const EXPORT_MESH: &str = "refinement sets the mesh of STL, OBJ, 3MF, USDZ and URDF (low, medium by default, high, or {\"deviation\": mm, \"angle\": radians}; model_reference {\"section\": \"Mesh refinement\"}).";
const EXPORT_DXF: &str = "DXF: a sketch handle, or a sheet-metal body whose Flat Pattern is written, instead of bodies, unless drawing, cut_sheet or drafting is given; cut_sheet writes a saved cut sheet (DXF or SVG at 1:1; model_reference {\"section\": \"Cut sheets\"}).";
const EXPORT_DRAWING: &str = "PDF and SVG (and DXF with drawing) draw the bodies: views with hidden lines removed, overall dimensions, hole diameters, a hole table and a title block; drawing holds the export_drawing options";
const EXPORT_3MF: &str = "3MF for a slicer: plates writes the design's print plates (one_file: every plate in one file, for Bambu Studio, OrcaSlicer, QIDI Studio and PrusaSlicer 2.9+; file_per_plate: a file per plate beside path, for Cura and older PrusaSlicer; model_reference {\"section\": \"Print plates\"}), plate one of them, dialect the slicer whose settings go with the bodies (bambu_studio, orcaslicer, qidi_studio, prusaslicer, cura); on_bed, center, drop, auto_orient, bed_face and spacing lay the pieces on the print bed (also STL and OBJ; model_reference {\"section\": \"Print bed faces\"}), occurrences and whole pick placements.";
const EXPORT_RESULT: &str = "Result: the export command's (plates with each plate's path, origin, bed and warnings, and files).";

/// model_render's overlay in its description (mitcad#1488).
/// Each type's settings are in the overlay field's schema, a thickness
/// analysis' in reference/construction-measure.md "Thickness analysis" (mitcad#2639): the
/// description stays within `DESCRIPTION_CHARS`.
const RENDER_OVERLAY: &str = "overlay draws what Print Analysis' functions find over the bodies, summarized per body in the result's overlay: overhang, thickness (thin walls), draft, failed (what failed features read) or thickness_analysis (walls on a color scale); a name or {type, ...}; fast quality only.";

/// model_render's overlay (mitcad#1488): what Print Analysis' functions
/// find, drawn over the bodies, with its summary in the result.
fn with_overlay(mut tool: Value) -> Value {
    tool["description"] = json!(format!(
        "{}\nOverlay: {RENDER_OVERLAY}",
        tool["description"].as_str().unwrap_or_default()
    ));
    let direction = |description: &str| json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": description});
    if let Some(properties) = tool["inputSchema"]["properties"].as_object_mut() {
        properties.insert(
            "overlay".to_owned(),
            json!({
                "type": ["string", "object"],
                "minLength": 1,
                "maxLength": 18,
                "description": "overhang, thickness, draft, failed or thickness_analysis, or {\"type\": one of them, with its settings and color \"#rrggbb\"}",
                "properties": {
                    "type": {"type": "string", "enum": ["overhang", "thickness", "draft", "failed", "thickness_analysis"]},
                    "angle": {"type": "number", "minimum": 0, "maximum": 90, "description": "overhang: degrees from the vertical (default 45); draft: the least draft in degrees (default 1)"},
                    "up": direction("overhang: printed with this direction up (default: the body's print bed face, else +Z)"),
                    "minimum": {"type": "number", "minimum": 0, "description": "thickness, thickness_analysis: the thinnest wall in mm (default 0.8; thickness_analysis: the Plastic Rules' min_thickness first)"},
                    "maximum": {"type": "number", "minimum": 0, "description": "thickness_analysis: the thickest wall in mm (default: the Plastic Rules' max_thickness, else none)"},
                    "pull": direction("draft: the mold's pull direction (default +Z)"),
                    "color": {"type": "string", "minLength": 7, "maxLength": 7, "description": "#rrggbb"}
                },
                "required": ["type"],
                "additionalProperties": false
            }),
        );
    }
    tool
}

/// model_render's ray-traced picture (mitcad#1489): its quality and the
/// render worker's samples, time limit and denoising.
fn with_raytrace(mut tool: Value) -> Value {
    tool["description"] = json!(format!(
        "{}\nQuality: quality raytrace ray traces the picture with the Cycles render worker as mitcad-cli render does (the design's render settings; samples, time_limit_s, denoise), with the fast mode's camera; slower, refused with error_code render_worker_missing or render_worker_failed (suggesting quality fast) when the worker is not installed or fails.",
        tool["description"].as_str().unwrap_or_default()
    ));
    if let (Some(properties), Value::Object(quality)) = (
        tool["inputSchema"]["properties"].as_object_mut(),
        json!({
            "quality": {"type": "string", "enum": ["fast", "raytrace"], "default": "fast", "description": "fast: shaded and edged as the 3D view shows it; raytrace: the Cycles render worker as mitcad-cli render runs it, with the same camera"},
            "samples": {"type": "integer", "minimum": 1, "maximum": 4096, "default": 64, "description": "raytrace: samples per pixel"},
            "time_limit_s": {"type": "number", "minimum": 1, "maximum": 600, "default": 30, "description": "raytrace: the most seconds the render may take; it stops with the samples it has"},
            "denoise": {"type": "boolean", "default": true, "description": "raytrace: denoise the picture"}
        }),
    ) {
        properties.extend(quality);
    }
    tool
}

/// model_render's description (mitcad#1486), both servers': what it
/// draws, its camera and its budget.
const RENDER_ABOUT: &str = "A picture of the document's bodies, image references and decals as the 3D view shows them, as an MCP image (PNG) after the text: drawn without a GPU or a display, the same arguments giving the same bytes.\nView: view: home (default), iso, front, back, left, right, top, bottom, a named view, {azimuth, elevation} in degrees, or a camera {eye, target, up}; the result's camera passed back as view gives the same picture, to turn or zoom from. fit frames all bodies drawn, some by id (F2.b0, C1, O1/O4, a body's name) or a box {min, max}; bodies and hidden choose what is drawn. max_bytes counts the PNG (default 5 MiB): a larger picture is drawn smaller, downscaled_for_bytes says so.";
/// Its inspection options and views (mitcad#1487).
const RENDER_OPTIONS: &str = "Inspection: colors {id: \"#rrggbb\"} recolors bodies; highlight draws ids, faces (F2:side(...), Body1/F2:end(...)) and edges (E{...}) in the selection blue; section {origin, normal} cuts away the normal's side, solids capped; explode spreads components apart by a factor; views (up to 8) answers an image per view, each with its camera in structuredContent.views, sharing max_bytes. Unknown references are warnings.";

/// Line art (mitcad#1736): format svg, both servers'.
const RENDER_LINES: &str = "Lines: format svg answers line art instead (edges and silhouettes as paths, orthographic, hidden lines removed; hidden_edges: dashed); colors, highlight and explode apply.";

/// The live server's model_render (mitcad#1487).
const RENDER_LIVE: &str = "Live: the live server draws the design at the timeline marker as the headless server does for the same file and arguments, whatever the window's view shows (ui_screenshot shows that). path also writes it at full size to a new .png (.svg) file in a folder the user allows agents to use.";

/// A preview image of a document (mitcad#1486), headless.
fn render_tool() -> Value {
    let document = json!({"type": "string", "minLength": 1, "maxLength": ID_CHARS, "description": "Explicit document handle returned by document_create or document_open"});
    let ids = json!({"type": "array", "minItems": 1, "maxItems": 10000, "items": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS}});
    tool(
        "model_render",
        &format!(
            "{RENDER_ABOUT}\n{RENDER_OPTIONS}\n{RENDER_LINES}\nFiles: path also writes it at full size to a new .png (.svg) file in the workspace. Read-only: allowed with --read-only (without path)."
        ),
        json!({
            "document": document,
            "view": {"type": ["string", "object"], "description": "A view name (home, iso, front, back, left, right, top, bottom, or a named view of the design), {\"azimuth\": deg, \"elevation\": deg} (azimuth about Z from the front, 90 from the right), or a camera {\"eye\": [x,y,z], \"target\": [x,y,z], \"up\": [x,y,z]} in mm with optional height, fov and projection, as the result's camera gives it. Default home"},
            "projection": {"type": "string", "enum": ["perspective", "orthographic"], "description": "Default: the view's own, else perspective"},
            "fit": {"type": ["string", "array", "object"], "description": "\"all\": the bodies drawn, without any placed so far away that the rest would be too small to see (the default for a view name or angles; a camera stays as given unless fit is given); a list of body, feature, component or occurrence ids or body names; or a box {\"min\": [x,y,z], \"max\": [x,y,z]} in mm", "items": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS}, "minItems": 1, "maxItems": 10000},
            "bodies": {"type": ["string", "array"], "description": "\"visible\" (default: what the design shows), \"all\" (hidden bodies too), or a list of ids as for fit: only these", "items": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS}, "minItems": 1, "maxItems": 10000},
            "hidden": ids,
            "size": {"type": "array", "items": {"type": "integer", "minimum": 16, "maximum": 4096}, "minItems": 2, "maxItems": 2, "default": [1024, 768], "description": "[width, height] in pixels"},
            "edges": {"type": "boolean", "default": true, "description": "Face boundaries and silhouettes"},
            "background": {"type": "string", "minLength": 1, "maxLength": 16, "default": "theme", "description": "theme (the view's light gradient), transparent (a PNG with alpha), white, black or #rrggbb"},
            "path": {"type": "string", "minLength": 1, "maxLength": PATH_CHARS, "description": "Also write the PNG at full size to this .png file (format svg: the SVG to an .svg file) in the workspace (refused when the server is read-only)"},
            "overwrite": {"type": "boolean", "default": false, "description": "Explicitly allow replacement of an existing file at path"},
            "max_bytes": {"type": "integer", "minimum": SCREENSHOT_MIN_BYTES, "maximum": SCREENSHOT_INLINE_BYTES, "description": "The returned PNG's largest size in bytes (not its base64): the picture is drawn smaller until it fits. Default 5 MiB. format svg: the SVG text's, default and at most 3 MiB"},
            // The inspection options and views (mitcad#1487).
            "colors": {"type": "object", "description": "Per-body colors: {\"F2.b0\": \"#a52a2a\", \"C1\": \"#3060c0\"}, ids as for bodies; a body several name takes the most specific's. An id naming no body drawn is a warning"},
            "highlight": {"type": "array", "minItems": 1, "maxItems": 1000, "items": {"type": ["string", "object"]}, "description": "References drawn in the selection blue: body, feature, component or occurrence ids or body names (the whole body), face names (F2:side(c1[c4,c2])), edge names (E{...|...}, a line over everything), body/face text (Body1/F2:end(...)), {\"body\", \"face\" or \"edge\", \"occurrence\"} or an entity as ui_state lists it {\"kind\", \"owner\", \"name\"}. One naming nothing drawn is a warning"},
            "section": {"type": "object", "description": "A clip plane {\"origin\": [x,y,z], \"normal\": [x,y,z]} in mm: the side the normal points to is cut away, solid bodies capped (their color, hatched), to look inside fits and cavities"},
            "explode": {"type": "number", "minimum": 0, "maximum": 10, "default": 0, "description": "Moves top-level components (in a design of one, its bodies) apart from the drawn bodies' center: each by this factor times its center's distance from it; 0 draws them where they are"},
            // Print colours by height (mitcad#1596).
            "print_colors": {"type": "boolean", "default": false, "description": "Each body in the colors of the filaments it prints with by height, as the filament changes of the plate it prints on say (set_filament_changes; model_reference {\"section\": \"Filament changes at print heights\"}), in place of its appearances: its triangles cut at the layer boundaries, measured up from its lowest point away from its print bed face; the design is not changed"},
            "views": {"type": "array", "minItems": 1, "maxItems": 8, "items": {"type": ["string", "object"]}, "description": "Several pictures in one call: each a view (as view takes it) or {\"view\", \"projection\", \"fit\", \"size\", \"section\"} over this call's arguments; structuredContent.views holds each one's camera and size in order, and an image block follows the text for each. Each picture gets max_bytes / count bytes. Not with path"},
            // Line art (mitcad#1736).
            "format": {"type": "string", "enum": ["png", "svg"], "default": "png", "description": "png: the shaded picture as an image block; svg: line art, the SVG text in structuredContent.svg (each view's in its entry of views) and paths counting its visible, hidden and highlight paths: black lines in <g id=\"visible\">, dashed ones in <g id=\"hidden\">, the selection blue's in <g id=\"highlight\">, in the picture's pixels (size). Always orthographic (projection perspective is refused); section, overlay, print_colors and edges false are the PNG's. max_bytes counts the SVG's text (default and at most 3 MiB); a larger SVG is refused unless path writes it"},
            "hidden_edges": {"type": "boolean", "default": false, "description": "format svg: also the hidden edges, dashed"}
        }),
        &["document"],
        true,
        false,
    )
}

/// The command reference in parts (mitcad#714), in both servers; the
/// protocol answers it without the backend.
fn reference_tool() -> Value {
    tool(
        "model_reference",
        "Look up the model API reference: commands, queries, feature definitions, values and units, identities. Give at most one of these:\n\
No arguments: the contents (the topics, each with its sections' headings) and the names of every query, command and feature type this server permits.\n\
topic: a topic's title from the contents (\"Sheet metal\"): its sections' headings with their subsections' headings.\n\
section: a heading or a name it lists (\"Values\", \"split_body\", \"Sketch commands\"). feature: a feature type's section with an example definition. Both come in brief: the fields and tables without nested details.\n\
query, command: its entry, its table rows or the section that describes it in prose (section, path); a command also its JSON Schema (schema) where one exists, with this server's restrictions.\n\
search: the sections and excerpts that contain a text.\n\
guide (how to model well in MitCad rather than what exists): \"index\" lists the topics with when to read each, as the contents' guides do; read the topic that fits the task; \"bug-reporting\" after an unexpected result.\n\
Size: extended: true gives the whole text (for a query or a command also what other sections say of it). brief: true says an answer was shortened on purpose; truncated: true that it was cut for size (at most 64 kB): pass its next_offset as offset for the rest.\n\
Resources: mitcad://reference/commands is the whole reference (about 1 MB), and mitcad://guide/<id> each guide.",
        json!({
            "topic": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "A topic's title as the contents list it, e.g. \"Sheet metal\": the headings of its sections and their subsections"},
            "section": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "A section's or a subsection's heading, a name its heading lists, or its path as search gives it, whole or its last parts, also after its topic's title, e.g. \"Values\", \"split_body\", \"BUILD: profile assemblies > Commands\" or \"Solid features > Commands\""},
            "query": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "A query's name, e.g. \"bodies\" or \"faces\""},
            "command": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "A command's name (its cmd), e.g. \"add_feature\" or \"sketch.add_line\": its entry, and its JSON Schema where one exists"},
            "feature": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "A feature type (a definition's type), e.g. \"extrude\" or \"construction_plane\""},
            "search": {"type": "string", "minLength": 2, "maxLength": NAME_CHARS, "description": "A text to find in any case, e.g. \"bbox\""},
            "guide": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "A guide on how to model well here: \"index\" (the topics, with when to read each) or a topic's id, e.g. \"principles\", or \"bug-reporting\" for a report of an unexpected result"},
            "extended": {"type": "boolean", "default": false, "description": "With section or feature: the whole text instead of the brief one (nested details, every example, the subsections' texts); with query or command: its entry and what other sections of the reference say of it"},
            "offset": {"type": "integer", "minimum": 0, "description": "Where a truncated answer continues: its next_offset"}
        }),
        &[],
        true,
        false,
    )
}

/// `model_command`'s command: an object, or an array of them run in order
/// (mitcad#689).
fn command_schema() -> Value {
    json!({
        "type": ["object", "array"],
        "items": {"type": "object"},
        "minItems": 1,
        "maxItems": 1000,
        "description": "One JSON command object {\"cmd\": \"<name>\", ...its fields}, for example {\"cmd\": \"add_feature\", \"def\": {...}}, or an array of them run in order. JSON numbers are millimeters and radians; write \"90 deg\" for degrees. They are millimeters in a design in any length unit (the document query's units.length): convert a length the user gives in the design's unit, or write it as text, which is read in that unit (\"0.875\", \"0.875 in\"). model_reference gives each command's fields."
    })
}

/// `model_export`'s `refinement` (mitcad#1569): the `export` command's,
/// which checks its values (reference/import-export.md, "Mesh refinement").
fn refinement_schema() -> Value {
    json!({
        "type": ["string", "object"],
        "minLength": 1,
        "maxLength": 16,
        "description": "STL, OBJ, 3MF, USDZ: the mesh's tolerances, a preset (low, medium the default, high) or {\"deviation\": mm, \"angle\": radians} with optional face_triangles (a face's most triangles, 0 none) and max_edge (mm, a triangle's longest edge, 0 none); deviation or angle left out is medium's (0.03 mm, 15 degrees), e.g. {\"deviation\": 0.03, \"angle\": 0.052} for a small printed part",
        "properties": {
            "deviation": {"type": "number", "description": "The surface's largest distance from the mesh in mm"},
            "angle": {"type": "number", "description": "The largest angle between neighboring facets' normals in radians"},
            "face_triangles": {"type": "integer", "minimum": 0, "description": "A face's most triangles (about); 0, the default: no bound"},
            "max_edge": {"type": "number", "description": "STL, OBJ, 3MF: a triangle's longest edge in mm; 0, the default: none"}
        },
        "additionalProperties": false
    })
}

/// `model_export`'s `animation` (mitcad#1597): the `export` command's,
/// which checks its values (reference/import-export.md, "Animated USDZ").
fn animation_schema() -> Value {
    let pose = json!({
        "type": "array",
        "minItems": 3,
        "maxItems": 16,
        "items": {"type": ["array", "number"]},
        "description": "Rows of the rotation with the translation last, [[r00, r01, r02, tx], [r10, r11, r12, ty], [r20, r21, r22, tz]] (a fourth row [0, 0, 0, 1] optional; p' = M p), or the same 12 or 16 numbers row by row; a rotation and a translation only"
    });
    json!({
        "type": "object",
        "description": "USDZ: a mechanism's motion as time-sampled placements of the occurrences and bodies; the meshes and materials are written once and the design does not change. One of tracks (poses given, one per frame), study (a saved motion study's placements) or explode (an explode view's steps played); space is for tracks. model_reference {\"section\": \"Animated USDZ\"}",
        "properties": {
            "fps": {"type": "number", "minimum": 0, "description": "Frames per second (> 0): the file's timeCodesPerSecond"},
            "start": {"type": "number", "description": "The first frame's time code (default 0); the others follow one apart"},
            "times": {"type": "array", "minItems": 1, "maxItems": 100000, "items": {"type": "number"}, "description": "Each frame's time code, increasing (instead of start)"},
            "space": {"type": "string", "enum": ["parent", "design"], "default": "parent", "description": "tracks: parent (an occurrence's placement in its parent occurrence, a body's motion in its component) or design (where it is in the design)"},
            "tracks": {
                "type": "array",
                "minItems": 1,
                "maxItems": 10000,
                "items": {
                    "type": "object",
                    "properties": {
                        "occurrence": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "An occurrence path (\"O1/O4\" or \"Arm:1/Pin:2\"): each placement of a repeated or nested component moves on its own"},
                        "body": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "A body (uid or name) written by one placement; one written by several is refused: name the occurrence"},
                        "transforms": {"type": "array", "minItems": 1, "maxItems": 100000, "items": pose, "description": "One pose per frame; every track has as many"}
                    },
                    "required": ["transforms"],
                    "additionalProperties": false
                },
                "description": "Poses given: each an occurrence or a body and its transforms"
            },
            "study": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "A saved motion study's name: its keyed joints solved at each frame's step, as play_study solves them"},
            // An explode view played (mitcad#2113, mitcad#2328; MCP: mitcad#4338).
            "explode": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "An explode view's name, of the design or of any assembly component: its steps played as the export command plays them, each placement of the view's component moving (model_reference {\"section\": \"Exploded views\"})"},
            "from": {"type": "number", "description": "study: the first frame's step (default 0); explode: the first frame's time in seconds (default 0, assembled)"},
            "to": {"type": "number", "description": "study: the last frame's step (default the study's steps); explode: the last frame's time in seconds (default the view's end, exploded)"},
            "frames": {"type": "integer", "minimum": 1, "maximum": 100000, "description": "study or explode: the number of frames from from to to, both ends included (default: study one per step, explode fps per second)"}
        },
        "required": ["fps"],
        "additionalProperties": false
    })
}

/// `model_query`'s query (mitcad#714).
fn query_schema() -> Value {
    json!({
        "type": "object",
        "description": "One JSON query object {\"query\": \"<name>\", ...its fields}, for example {\"query\": \"bodies\", \"properties\": true}; model_reference lists the queries and gives each one's fields"
    })
}

/// How much of the document `model_command` answers with (mitcad#689).
fn timeline_schema() -> Value {
    json!({
        "type": "string",
        "enum": ["changed", "full", "none"],
        "default": "changed",
        "description": "changed: what the command changed (default); full: the whole timeline and bodies; none: only the document's state"
    })
}

pub(crate) fn live_tools() -> Vec<Value> {
    let mut tools: Vec<Value> = tools()
        .into_iter()
        .filter(|tool| {
            matches!(
                tool["name"].as_str(),
                Some(
                    "document_list"
                        | "model_query"
                        | "model_command"
                        | "model_export"
                        | "model_insert_board"
                        | "model_import"
                        | "model_reference"
                        | "model_render"
                )
            )
        })
        .collect();
    for tool in &mut tools {
        match tool["name"].as_str() {
            Some("document_list") => {
                tool["description"] = json!(
                    "List every open document (its handle, path, name, active flag and state) and the folders the user allows agents to save to and open from (folders; empty: none allowed). Handles become invalid when their document is closed or replaced. Files are imported with model_import (a mesh or CAD file, from these folders or inline) and model_insert_board (a circuit board); a slicer's print settings with import_print_profile and import_slicer_presets (from these folders, into the design); other file imports and closing are not available through this connection. Disconnecting leaves the application's document open, including unsaved changes."
                );
            }
            Some("model_reference") => {
                tool["description"] = reference_tool()["description"].clone();
            }
            Some("model_query") => {
                tool["description"] = json!(
                    "Read the open document with one JSON model query, also while a sketch or command is open. Refused only while the model computes: the result then says busy and retry_after_ms. model_reference lists the query names and gives each one's arguments and result (identities and units too). measure's selections a and b also take an entity exactly as ui_state lists it (kind, owner, name, occurrence), origin datums by name (\"xy\", \"x\", \"origin\") and occurrence paths by ids or names (\"O1/O4\" or \"Arm:1/Pin:2\")."
                );
            }
            Some("model_command") => {
                tool["description"] = json!(command_description(COMMAND_LIVE));
            }
            // Into the folders for designs (mitcad#689), as
            // document_save's path.
            Some("model_export") => {
                tool["description"] = json!(format!(
                    "Export the open document's geometry to a new file in a folder the user allows agents to use (document_list lists them); the document does not change. Defaults are metric.\n\
                     {EXPORT_FILES}\n\
                     Bodies and mesh: {EXPORT_BODIES}; {EXPORT_MESH}\n\
                     {EXPORT_DXF}\n\
                     Drawings: {EXPORT_DRAWING} (model_reference {{\"section\": \"Exporting drawings\"}}).\n\
                     {EXPORT_3MF}\n\
                     {EXPORT_RESULT}\n\
                     Live: refused while a command panel is open, while a sketch in the middle of the timeline is edited (its later features are rolled back until it is finished), or when the document has failed features."
                ));
                tool["inputSchema"]["properties"]["path"]["description"] = json!(
                    "A new file (an existing one only with overwrite: true) in a folder the user allows agents to use (Preferences > AI Assistants, or the application's --mcp-folder), with the format's extension; a relative path is relative to the first allowed folder; '..' is refused"
                );
            }
            // From a folder the user allows agents to use (mitcad#2648), as
            // document_open's path.
            Some("model_insert_board") => {
                tool["description"] = json!(format!(
                    "{INSERT_BOARD}\nLive: refused while a command panel is open or a sketch is edited."
                ));
                tool["inputSchema"]["properties"]["path"]["description"] = json!(
                    "The board's .kicad_pcb file in a folder the user allows agents to use (document_list lists them); a relative path is relative to the first allowed folder; '..' is refused"
                );
            }
            // From a folder the user allows agents to use, or inline
            // (mitcad#4405), as model_insert_board's path.
            Some("model_import") => {
                tool["description"] = json!(format!(
                    "{IMPORT}\nLive: one undo step labeled (agent); refused while a command panel is open, a sketch is edited or the design is busy."
                ));
                tool["inputSchema"]["properties"]["path"]["description"] = json!(
                    "The file in a folder the user allows agents to use (document_list lists them); instead of data. A relative path is relative to the first allowed folder; '..' is refused"
                );
            }
            // The headless server's fast picture (mitcad#1487).
            Some("model_render") => {
                tool["description"] = json!(format!(
                    "{RENDER_ABOUT}\n{RENDER_OPTIONS}\n{RENDER_LINES}\nOverlay: {RENDER_OVERLAY}\n{RENDER_LIVE}"
                ));
                if let Some(properties) = tool["inputSchema"]["properties"].as_object_mut() {
                    for raytrace in ["quality", "samples", "time_limit_s", "denoise"] {
                        properties.remove(raytrace);
                    }
                }
                tool["inputSchema"]["properties"]["path"]["description"] = json!(
                    "Also write the PNG at full size to this new .png file (format svg: the SVG to an .svg file) in a folder the user allows agents to use (document_list lists them); a relative path is relative to the first allowed folder"
                );
            }
            _ => {}
        }
        if let Some(document) = tool["inputSchema"]["properties"].get_mut("document") {
            document["description"] = json!(LIVE_DOCUMENT);
        }
    }
    tools.extend(ui_tools());
    for tool in &mut tools {
        if matches!(
            tool["name"].as_str(),
            Some("document_list" | "model_reference")
        ) {
            continue;
        }
        tool["inputSchema"]["properties"]["document"] = json!({
            "type": "string", "minLength": 1, "maxLength": ID_CHARS,
            "description": LIVE_DOCUMENT
        });
        if let Some(required) = tool["inputSchema"]["required"].as_array_mut() {
            required.retain(|field| field != "document");
        }
    }
    tools
}

const LIVE_DOCUMENT: &str = "Optional live document handle from document_list; omitted uses the active document (chat agents remain bound to their own document, or to the last one they made with document_new)";

/// ui_guide's description (mitcad#2012). The step's fields and the forms
/// of its target and done are in `guide_step_schema` (mitcad#3406), so the
/// description stays within `DESCRIPTION_CHARS` as new targets and ways of
/// being done are added: a new form goes into the step's schema, not here.
const UI_GUIDE: &str = "Show the user a guide step in the application, as a MitCad tutorial does: the step's target is outlined with the step's text beside it, the commands the step does not allow are refused and the window's other input is held back until the user does what it asks (the step's done), leaves it with Escape (no command open) or Leave Tutorial, or the step is ended. A step names its target as the UI names it, never by pixels: a command's button, an input of the open panel, a Browser row, the view with a pick filter, the toolbar's workspace selector, a workspace or a tab, the timeline, the plane to sketch on, a drawing tool's value box or an exact entity of the design; the step's fields in the input schema give each form. action start shows step (replacing a shown one), end ends it, state (the default) reads it. With hold: true the input stays held after the step is done (no command but Leave Tutorial and the camera's, no picks in the view) until the next start or end. The result and the resource mitcad://ui-guide (subscribe instead of polling) carry active, holding, tool (the interactive tool on by its command id, selection when none is), the step, sequence and last_event (step_done with what was done, step_left with the reason, refused with the command, mismatch with the input held back or another entity picked, target_missing and target_found when a step's entity leaves the design and comes back).";

/// ui_guide's step (mitcad#3406): its fields with the forms of its target
/// and done, as `GuideStep::parse` (app/tutorials/GuideStep.cpp) reads them
/// and docs/tutorials.md "Guide steps" describes them. The application
/// checks the forms and says what is wrong; the schema gives the types.
fn guide_step_schema() -> Value {
    json!({
        "type": "object",
        "description": "The step for action start (docs/tutorials.md, Guide steps): {id, text, target, done, allow, navigation, hold, holdCommit}; each field's description gives its forms",
        "properties": {
            "id": {"type": "string", "description": "The step's name, echoed in its events (default step)"},
            "text": {"type": "string", "description": "Required: the callout's text shown beside the target, at most 400 characters"},
            "target": {"type": "object", "description": "What the step outlines, one key: command: id (its button) | input: key (an input of the open panel, as ui_state lists it) | browser: name (a Browser row) | view: true or kinds (the view, picks of those kinds) | workspace_selector: true (the toolbar's workspace selector) | workspace: name | tab: name | timeline: true | plane: XY, XZ, YZ, face, a construction plane's name or a face reference (the view where the plane to sketch on is picked; only that plane takes a sketch) | field: key (a drawing tool's value box, e.g. width, while the tool shows it) | entity: {sketch: uid or name, curve | point: id | region: key} or {body: uid or name[, face | edge | vertex: name]}, with occurrence: \"O1/O4\" for a component's place (an exact entity, outlined where the view shows it) | panel_button: ok (the open panel's OK, where the layout has it)"},
            "done": {"type": "object", "description": "What completes the step, one key: command: id (finished with OK, or an action run) | started: id (its panel opened) | input: key, value: text (typed into the open panel's input) | pick: true or kinds (a new pick; with an entity target a fresh pick of that entity), or an entity reference as target's (a fresh pick of it; another entity picked is a mismatch) | mode: idle, pick_plane, sketch or command | navigate: orbit, pan or zoom (the view navigated so by the active navigation scheme: a mouse drag, the wheel, a trackpad scroll or an arrow key) | opened: workspace_selector (its list opened) | chosen: workspace (shown with the list closed; at once when it is shown already) | activated: tab (shown) | plane: plane (a sketch made on it; a sketch on another is held back) | point: a snap place or a list of them (origin, x_axis, y_axis, point, center, midpoint, quadrant, intersection, curve, extension, body_vertex, body_midpoint, body_edge, body_center, body_section, grid, free) or [x, y] (the next point of a 2D sketch's drawing tool placed there; a click elsewhere is held back) | field: key, value: text (typed into the drawing tool's value box; a click or Enter with another value is held back) | tool_entered: command id or selection (that interactive tool on: a panel, a sketch's or a drawing's tool, Create Sketch waiting for its plane; selection: none on) | tool_left: command id, outcome: commit, cancel or ended, in: mode (that tool off, ended so and the window then in that mode; outcome and in optional, another one is a mismatch). Without done the step stays until it is ended"},
            "allow": {"type": "array", "items": {"type": "string"}, "description": "More command ids the step allows"},
            "navigation": {"type": "boolean", "default": true, "description": "View navigation stays free: the wheel, the buttons and keys the navigation scheme binds, the orientation cube and the camera commands; a navigate step needs it"},
            "hold": {"type": "boolean", "default": false, "description": "true: once the step is done the input stays held (no command but Leave Tutorial and the camera's, no picks in the view) until the next start or end"},
            "holdCommit": {"type": "boolean", "default": false, "description": "true: while the step is shown the open panel's OK and Enter are held back (each attempt a commit_held event; inputs and Cancel stay free) until action release"}
        }
    })
}

/// The application's own state and actions on the open document
/// (mitcad#265); the application executes them.
fn ui_tools() -> Vec<Value> {
    let document = json!({"type": "string", "minLength": 1, "maxLength": ID_CHARS, "description": LIVE_DOCUMENT});
    let kinds = json!([
        "face",
        "edge",
        "vertex",
        "body",
        "profile",
        "sketch_curve",
        "sketch_point",
        "sketch_constraint",
        "sketch_dimension",
        "plane",
        "axis",
        "point",
        "component",
        "sketch",
        "feature"
    ]);
    let item = json!({
        "type": "object",
        "description": "An entity as ui_state lists the selection: kind, owner (a body such as F2.b0, a sketch such as F4, a datum, a component), name (a face, edge or vertex name, a region key, a curve, point, constraint or dimension id; empty for bodies, datums and sketches), occurrence (\"O1/O4\"; empty in the root)",
        "properties": {
            "kind": {"type": "string", "enum": kinds},
            "owner": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS},
            "name": {"type": "string", "maxLength": ENTITY_CHARS},
            "occurrence": {"type": "string", "maxLength": NAME_CHARS}
        },
        "required": ["kind", "owner"],
        "additionalProperties": false
    });
    let folder_path = json!({"type": "string", "minLength": 1, "maxLength": PATH_CHARS, "description": "A .mitcad file in a folder the user allows agents to use (Preferences > AI Assistants, or the application's --mcp-folder); a relative path is relative to the first allowed folder; '..' is refused"});
    let point = json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "x, y, z in millimeters"});
    // A comment of the design by its id (mitcad#1119).
    let comment = json!({"type": "string", "minLength": 1, "maxLength": ID_CHARS, "description": "A comment's id as the comments resource lists it, e.g. C3: its target and place"});
    vec![
        tool(
            "document_save",
            "Save the open document. Without path: to its own path as File > Save does, with the project's version and commit message when it is in a project. With path: as Save As, to that file in a folder the user allows agents to use (document_list lists them); the document then is that file. An existing file requires overwrite: true. Refused for a read-only document, while a command panel is open and while a dialog would have to ask the user.",
            json!({
                "document": document,
                "path": folder_path,
                "overwrite": {"type": "boolean", "default": false, "description": "Explicitly allow replacement of an existing file"},
                "export_on_save": {"type": "boolean", "default": false, "description": "Also write the design's Export on Save files (set_export_on_save) into a folder agents may use; existing ones need overwrite. The result lists them in exported. Without it an agent's save writes the design alone"}
            }),
            &["document"],
            false,
            true,
        ),
        tool(
            "document_open",
            "Open a MitCad design (.mitcad) in the selected application window in place of its document, from a folder the user allows agents to use (document_list lists them). The previous document handle becomes invalid; the result carries the new one. Refused while the open document has unsaved changes unless discard is true, while a sketch or command panel is open, and while a dialog would have to ask the user.",
            json!({
                "path": folder_path,
                "discard": {"type": "boolean", "default": false, "description": "Explicitly discard the open document's unsaved changes (they and their recovery data are lost)"}
            }),
            &["path"],
            false,
            true,
        ),
        tool(
            "ui_state",
            "The application's state: mode (idle, sketch, command, pick_plane), the active component, the sketch being edited with its Sketch Palette status and warnings (each with the entities it is about), the running command with its inputs and panel messages (an input not for AI assistants, such as Add Comment's text, has withheld in place of its value), the selection, the hint or error line (hint, hint_level: the status line, which a later message replaces), what the message band shows (message_band: null, or shown full or stub, text, level, time and an error's subject; an error stays there after another command's success until the same command succeeds on the same target or it is closed, ui_close_message), read-only state, unsaved changes, undo and redo labels, connected agents, the number of open comments (comments.open: notes the user pinned for an agent; read them first, from the resource mitcad://comments or model_query {\"query\": \"comments\", \"status\": \"open\"}), the application's version and build, and the dialog open in the application (dialog.title; null without one), which only the user can answer: edits wait until it is answered (blocked_reason says why). In a 2D sketch, sketch.plane gives its origin, normal, x_axis and y_axis in the design's coordinates (mm) and sketch.rotation_locked whether Lock Rotation holds; view_locked is \"rotation\" while it holds (reported only: ui_camera does not keep to it), else null. An agent that starts MitCad itself passes --no-recovery, so that the question about an earlier session's unsaved work does not wait at start-up.",
            json!({}),
            &[],
            true,
            false,
        ),
        tool(
            "ui_log",
            "The application's latest log lines (its own messages, command refusals), each with a sequence number. Pass since to get only lines after that number.",
            json!({
                "since": {"type": "integer", "minimum": 0, "description": "Only lines with a larger sequence number"},
                "limit": {"type": "integer", "minimum": 1, "maximum": 2000, "default": 200, "description": "At most this many of the newest lines"}
            }),
            &[],
            true,
            false,
        ),
        tool(
            "ui_screenshot",
            "An image of the 3D view as the user sees it, including the sketch overlay, or of the whole window, scaled to fit max_size pixels and then down until its encoded image takes at most max_bytes bytes, returned as an MCP image (PNG, or JPEG with format; the format asked for is kept, and downscaled_for_bytes tells when the budget made it smaller). max_bytes counts the PNG or JPEG bytes (the result's bytes); the image block's base64 is 4/3 of that, and the rest of the response adds under 2 KiB. Its default, 5 MiB, keeps the response within Mitcad's own 8 MiB transport limit; a client with a lower limit of its own passes a smaller max_bytes (e.g. 500000). An image that cannot fit is refused with error_code screenshot_too_large. With path it is written to that file in a folder the user allows agents to use, and only the path, the size and the bytes are returned, at full size unless max_bytes is given. width and height, or aspect, render the 3D view offscreen at that size, without the widgets over it, so the picture does not take the window's shape; frame it first with ui_camera's aspect. The view of a design whose tab is in the background is drawn offscreen at its own size, without the orientation cube, and the result has background_tab: true (view_hidden: true when its window is minimized or hidden); window: true is refused for it. No tab is brought to the front.",
            json!({
                "window": {"type": "boolean", "default": false, "description": "The whole window instead of the 3D view, with the application's open popups, lists, tooltips and dialogs over it at their places; the result's windows says where each lies in the picture"},
                "max_size": {"type": "integer", "minimum": 64, "maximum": 4096, "default": 1280, "description": "The longer side's largest size in pixels"},
                "max_bytes": {"type": "integer", "minimum": SCREENSHOT_MIN_BYTES, "maximum": SCREENSHOT_INLINE_BYTES, "description": "The encoded PNG or JPEG image's largest size in bytes (not its base64): the picture is scaled down until it fits. Default 5 MiB for an image returned inline; a file written to path has no limit unless this is given"},
                "format": {"type": "string", "enum": ["png", "jpeg"], "description": "png (the default, or by the path's extension) or jpeg"},
                "quality": {"type": "integer", "minimum": 1, "maximum": 100, "default": 90, "description": "A JPEG's quality"},
                "width": {"type": "integer", "minimum": 16, "maximum": 4096, "description": "Pixels across an offscreen render of the 3D view (with height, or with aspect)"},
                "height": {"type": "integer", "minimum": 16, "maximum": 4096, "description": "Pixels down an offscreen render of the 3D view (with width, or with aspect)"},
                "aspect": {"type": "number", "minimum": 0.1, "maximum": 10, "description": "Width / height of an offscreen render of the 3D view; max_size on its longer side unless width or height is given"},
                "path": {"type": "string", "minLength": 1, "maxLength": PATH_CHARS, "description": "A .png or .jpg file in a folder the user allows agents to use (Preferences > AI Assistants, or the application's --mcp-folder) to write the image to instead of returning it; a relative path is relative to the first allowed folder; '..' is refused"},
                "overwrite": {"type": "boolean", "default": false, "description": "Explicitly allow replacement of an existing file at path"}
            }),
            &[],
            false,
            false,
        ),
        tool(
            "ui_select",
            "Set the application's selection to the given entities, as clicks would, to show the user something; the user can then press Delete or run a command on them. Optionally pan or zoom the view to them. With comment instead of items: select that comment's target (a free point, a parameter, the whole design or an orphaned comment's target selects nothing) and bring its place into the view.",
            json!({
                "document": document,
                "items": {"type": "array", "items": item, "description": "The entities; empty clears the selection"},
                "comment": comment,
                "reveal": {"type": "string", "enum": ["none", "pan", "fit"], "default": "pan", "description": "pan: move the view to them when none is in sight, keeping the zoom unless they do not fit; fit: zoom to them"}
            }),
            &["document"],
            false,
            false,
        ),
        tool(
            "ui_command",
            &format!(
                "Run a command of the application's command registry by its id (as app/COMMANDS.md lists them: sketch.clean_up_stale_projections, sketch.project, sketch.finish, ...) with input values, then OK or Cancel; or with edit, open a feature for editing (a sketch in sketch mode) as a double-click in the timeline does; or with only finish, end the open command panel, or with cancel a sketch being edited (its changes taken back). The result carries the panel's validation, preview and warnings. Commands that open a file dialog or another modal dialog are refused, and so is file.new_design (it waits for the user to name the design): document_new makes a new design. {UI_COMMAND_IDS}"
            ),
            json!({
                "document": document,
                "id": {"type": "string", "minLength": 1, "maxLength": ID_CHARS, "description": "A command id of the registry; search lists them (an unknown id is refused with the nearest ids)"},
                "edit": {"type": "string", "minLength": 1, "maxLength": ID_CHARS, "description": "A feature uid to edit instead of running a command"},
                "inputs": {"type": "object", "description": "Input values by the panel's input keys: text for values and texts, a choice's value, true or false for checks, an array of entities (as ui_select's items) for selections"},
                "finish": {"type": "string", "enum": ["ok", "cancel", "keep_open"], "default": "ok", "description": "What ends a command panel"},
                // The commands an agent may run (mitcad#1269).
                "search": {"type": "string", "maxLength": NAME_CHARS, "description": "List the registry's commands instead of running one: each id, name, kind, whether an agent may run it (agents, with why not) and whether it is available now; the words given (all of them, any case) filter by id, name and keywords, \"\" lists all. Without id, edit or search and with nothing open to finish, the call lists them too"}
            }),
            &["document"],
            false,
            true,
        ),
        tool(
            "ui_camera",
            "Read or set the 3D view's camera, for inspection screenshots; the view changes at once (no animation) and the result is the camera as it then is. Without arguments it only reads. Given values replace the current camera's: eye and target (points), up, height (mm of the model the view shows at the target, top to bottom), fov (the perspective's vertical field of view in degrees), projection. Then box frames that box, or frame frames the shown bodies (only the isolated ones when the design isolates some) or the selection, seen along the resulting view direction with a small margin, in the part of the view no panel covers; or comment selects that comment's target and frames it (a free point or an orphaned comment's place is centered at the current zoom; one on a parameter or the whole design has no place and is refused). Every reply carries viewport: aspect, view_size, cursor (the pointer in the view's normalized coordinates: middle [0, 0], lower left [-1, -1], upper right [1, 1]; null outside the view) and focused. A read leaves an animation running. motion streams poses (eye, target, up, height only): move queues the pose for the next drawn frame, which applies only the latest (a pose replaced before it is never drawn) and answers at once with pose, applied_pose, coalesced, revision and the camera as now drawn; end applies a final pose at once and settles the projection and the grid. The stream also ends when the connection closes or calls in another design.",
            json!({
                "motion": {"type": "string", "enum": ["move", "end"], "description": "A stream of poses: move queues this pose for the next drawn frame (the latest wins); end applies the last pose and settles the view"},
                "eye": point,
                "target": point,
                "up": point,
                "height": {"type": "number", "minimum": 0.000001, "description": "Millimeters of the model the view shows at the target, top to bottom"},
                "fov": {"type": "number", "minimum": 1, "maximum": 170, "description": "Vertical field of view of the perspective camera, degrees"},
                "projection": {"type": "string", "enum": ["orthographic", "perspective", "perspective_orthographic_faces"], "description": "perspective_orthographic_faces: perspective, orthographic while the view looks along one of the six face directions"},
                "box": {
                    "type": "object",
                    "description": "A box in model coordinates to frame",
                    "properties": {"min": point, "max": point},
                    "required": ["min", "max"],
                    "additionalProperties": false
                },
                "frame": {"type": "string", "enum": ["none", "shown", "selection"], "default": "none", "description": "shown: the shown bodies (the isolated ones when some are isolated); selection: the selected entities"},
                "comment": comment,
                "aspect": {"type": "number", "minimum": 0.1, "maximum": 10, "description": "Frame box or frame for a picture of this width / height (ui_screenshot's aspect, or its width and height) instead of the view's own shape"}
            }),
            &[],
            false,
            false,
        ),
        // Scene-aware navigation (mitcad#3224): what lies under a point of
        // the view and the box of what is shown, read-only.
        tool(
            "ui_pick",
            &format!(
                "What lies under points of the 3D view, read-only: the line of sight through each point cast exactly against the shown bodies as placed (only the isolated ones while some are isolated; not previews, ghosts, datums or sketches). Works in a sketch or a command too; the selection, the hover and the model stay as they are. Each point is \"cursor\" (the pointer; null when it is outside the view), \"center\" or [x, y] in the view's normalized coordinates (middle [0, 0], lower left [-1, -1], upper right [1, 1]); at most {PICK_POINTS}. picks has one entry per point: null for a miss, else point, normal (the face's, out of the material), uid (the body), occurrence (empty in the root), bbox (the body's box as placed: min, max, size, center) and distance (from the eye along the view direction), in the design's coordinates and mm; with first false the hits ordered near to far. selection: true takes only the selected bodies (or those whose faces, edges or vertices are selected): the others neither hit nor hide."
            ),
            json!({
                "document": document,
                "at": {"type": "array", "minItems": 1, "maxItems": PICK_POINTS, "items": {"type": ["string", "array"], "description": "\"cursor\", \"center\" or [x, y], each from -1 to 1"}, "description": "The points; default [\"cursor\"]"},
                "first": {"type": "boolean", "default": true, "description": "Only the nearest hit of each point; false: every hit, near to far"},
                "selection": {"type": "boolean", "default": false, "description": "Only the selected bodies hit; the others do not hide them"}
            }),
            &[],
            true,
            false,
        ),
        tool(
            "ui_bounds",
            "The box of what the 3D view shows, read-only, in the design's coordinates and mm: of shown (the default) the shown bodies as placed (only the isolated ones while some are isolated), of selection the selected entities. bounds holds min, max, size and center, or is null when there is nothing; count says how many bodies or entities it took. Works in a sketch or a command too; nothing changes.",
            json!({
                "document": document,
                "of": {"type": "string", "enum": ["shown", "selection"], "default": "shown", "description": "shown: the shown bodies; selection: the selected entities"}
            }),
            &[],
            true,
            false,
        ),
        // Six axes for the 3D mouse's navigation (mitcad#3226).
        tool(
            "ui_navigate",
            "Move the 3D view as a 3D mouse's cap would: axes are six numbers from -1 to 1 (a full deflection), translation x, y, z and rotation x, y, z in the view's frame (x right, y up, z toward the user), given to the 3D mouse's navigation with its settings in Preferences: speed, Navigation mode, Lock horizon, the axes switched off or reversed, the cross-talk filter or Dominant axis only, the dead zone, and Lock rotation (in a 2D sketch the rotation is locked until Lock Rotation frees it). In Object mode the model follows: x moves it right, y up, z zooms in, rotation x tilts its top toward the user. The view moves smoothly, a step per drawn frame, while calls come: send the axes again at least every 100 ms (e.g. at 30 to 60 calls a second) to keep it moving; all axes zero stops it at once, and no call for 100 ms stops it, as the cap let go. It moves while Preferences has the 3D mouse off. The result: navigating, moving (false when the settings hold every axis given), rotation_locked, timeout_ms, revision and the camera as now drawn. Nothing but the view changes; the camera resource names the motion's frames as this connection's.",
            json!({
                "document": document,
                "axes": {"type": "array", "items": {"type": "number", "minimum": -1, "maximum": 1}, "minItems": 6, "maxItems": 6, "description": "Translation x, y, z and rotation x, y, z, each from -1 to 1; all zero stops the motion"}
            }),
            &["axes"],
            false,
            false,
        ),
        // A guide step shown to the user (mitcad#2012), as a tutorial
        // page's bridge shows one; its completion is the resource
        // mitcad://ui-guide.
        tool(
            "ui_guide",
            UI_GUIDE,
            json!({
                "document": document,
                "action": {"type": "string", "enum": ["start", "end", "release", "state"], "default": "state", "description": "start shows step; end ends the shown step or releases its hold; release lets the open panel's next OK through during a step with holdCommit, or releases the hold after a step with hold; state reads it"},
                "step": guide_step_schema()
            }),
            &[],
            false,
            false,
        ),
        // A new design beside the open ones (mitcad#1266), as File > New
        // Design makes it.
        tool(
            "document_new",
            "Make an empty design and open it in a window (a tab) of its own beside the open designs, as File > New Design does; it never replaces a design, and every open design keeps its handle. Returns the new design's handle; your calls without a document handle go to it from now on (a chat agent too), and the design you came from stays readable by its handle (previous in the result). Where: in folder (a folder the user allows agents to use, document_list lists them); without folder in the current project's top folder when agents may use it, else with a name in the first allowed folder, else an untitled design (save it later with document_save and a path). name is the file's name (.mitcad added), by default the first free DesignN. In a project with versions the design is recorded as New Design records it. A name that exists is refused. Wait for editable in document_list (or retry a busy result) before the first command.",
            json!({
                "document": document,
                "name": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "The design's file name, e.g. \"nipple\" (.mitcad is added); default the first free DesignN"},
                "folder": {"type": "string", "minLength": 1, "maxLength": PATH_CHARS, "description": "A folder the user allows agents to use (Preferences > AI Assistants, or the application's --mcp-folder), or one below it; a relative path is relative to the first allowed folder; '..' is refused. Default: the current project's top folder"}
            }),
            &[],
            false,
            false,
        ),
        // Suggest with AI in MitCad Cloud's publish forms (mitcad#2609): the
        // agent fills the open form; the user checks it and publishes.
        tool(
            "cloud_publish_suggest",
            &format!(
                "Fill MitCad Cloud's open publish form on the Start page (Publish Design to MitCad Cloud's form, else a project's Publish… form) with a suggestion, after the user pressed Suggest with AI there. Steps: look at the part (ui_screenshot, model_render, sizes with model_query; change nothing); ask the user in one short message what it is and what it is used for, unless the name and the look already say it; after the answer call this once. It fills only the fields given: title (in Publish Design's form also the new project's name: no slash), description (a few sentences), tags (up to {MAX_TAGS}, kept as typed ones are: lower case, spaces as hyphens), category (one of the gallery's categories the message lists, by its id; another is refused with the list) and extra_categories (up to {MAX_EXTRA_CATEGORIES} that would fit better but are not in the list), written as the description's last line \"Extra categories: A, B\" (replacing an earlier one). It never publishes, saves or changes the design: the user checks the form and presses Publish. Refused, with nothing changed, when no publish form is open. The result names the fields filled and their values."
            ),
            json!({
                "document": document,
                "title": {"type": "string", "maxLength": 200, "description": "The publication's title"},
                "description": {"type": "string", "maxLength": 4000, "description": "What it is and what it is for, a few sentences"},
                "tags": {"type": "array", "items": {"type": "string", "maxLength": 64}, "maxItems": MAX_TAGS, "description": "Words others find it by"},
                "category": {"type": "string", "maxLength": NAME_CHARS, "description": "The best of the gallery's categories, by its id"},
                "extra_categories": {"type": "array", "items": {"type": "string", "maxLength": 64}, "maxItems": MAX_EXTRA_CATEGORIES, "description": "Categories that would fit better but are not in the gallery's list"}
            }),
            &[],
            false,
            false,
        ),
        // Refine with AI in Send Feedback (mitcad#2626): the agent fills the
        // open form with a refined wish; the user checks it and sends it.
        tool(
            "feedback_refine",
            &format!(
                "Fill Help › Send Feedback's open form with a refined wish (a feature request), after the user pressed Refine with AI there. First read model_reference {{\"guide\": \"feature-request\"}} and follow it: a wish says what is wanted, why and how it would be used; ask only what is missing, one or two short questions at a time; look for what MitCad already has (ui_command search, model_reference) and ask whether the user tried it and whether it is enough. Then call this with summary (a short title), what, why, how and existing (each related feature: name, where it is in the UI, tried, enough, missing). The form's description becomes \"What: …\", \"Why: …\", \"How it would be used: …\" and \"Existing features: <name> (<where>) — tried: yes/no; enough: no, because …\" (or \"none found\"); the user's own earlier text stays below it unless replaces_user_text is true (your fields hold all of it, with the user's answers). It fills the form only and never sends: the user checks it and sends it, or cancels. Refused, with nothing changed, when no feedback form is open, its kind is not Tweak or Feature, or a text is empty or longer than the form takes (summary {FEEDBACK_SUMMARY_CHARS} characters, the description {FEEDBACK_DESCRIPTION_CHARS})."
            ),
            json!({
                "document": document,
                "summary": {"type": "string", "minLength": 1, "maxLength": FEEDBACK_SUMMARY_CHARS, "description": "The wish's short title, in the user's terms"},
                "what": {"type": "string", "minLength": 1, "maxLength": FEEDBACK_FIELD_CHARS, "description": "What is wanted: the feature, in the user's terms"},
                "why": {"type": "string", "minLength": 1, "maxLength": FEEDBACK_FIELD_CHARS, "description": "Why: the problem it solves, the work it is for"},
                "how": {"type": "string", "minLength": 1, "maxLength": FEEDBACK_FIELD_CHARS, "description": "How and where in the work it would be used, with an example"},
                "existing": {
                    "type": "array",
                    "maxItems": FEEDBACK_EXISTING,
                    "description": "Related features MitCad already has; none or empty: \"none found\"",
                    "items": {
                        "type": "object",
                        "properties": {
                            "name": {"type": "string", "minLength": 1, "maxLength": 100, "description": "The feature's name as the UI shows it"},
                            "where": {"type": "string", "minLength": 1, "maxLength": 200, "description": "Where it is in the UI, e.g. a menu path or a toolbar group"},
                            "tried": {"type": "boolean", "description": "Whether the user has tried it"},
                            "enough": {"type": "boolean", "description": "Whether it is enough for the wish; leave out when not known"},
                            "missing": {"type": "string", "maxLength": FEEDBACK_FIELD_CHARS, "description": "What is missing from it, when it is not enough"}
                        },
                        "required": ["name", "where", "tried"],
                        "additionalProperties": false
                    }
                },
                "replaces_user_text": {"type": "boolean", "default": false, "description": "True when what, why and how hold everything the user's own text said, with their answers: it is not kept below them"}
            }),
            &["summary", "what", "why", "how"],
            false,
            false,
        ),
        // The message band's close button, for an agent (mitcad#4286).
        tool(
            "ui_close_message",
            "Close the message the band above the timeline shows in full, as the user's close button does: the band then shows the dimmed one-line stub of the latest message, or nothing when that is a routine notice; View › Message History keeps it. An error stays in the band until the same command succeeds on the same target, the user closes it or the next command starts, while a later message replaces the status line (ui_state's hint): ui_state's message_band says what the band shows. Close an error only once the user has seen it or it no longer applies. The result: closed (false when no message was shown in full) and message_band after it.",
            json!({"document": document}),
            &[],
            false,
            false,
        ),
    ]
}

/// The limits of `feedback_refine` (mitcad#2626; app/report/FeedbackRefine.hpp
/// keeps the same): the form's summary and description, each of what, why
/// and how, and the related features.
pub(crate) const FEEDBACK_SUMMARY_CHARS: u64 = 200;
pub(crate) const FEEDBACK_DESCRIPTION_CHARS: u64 = 8000;
pub(crate) const FEEDBACK_FIELD_CHARS: u64 = 2000;
pub(crate) const FEEDBACK_EXISTING: u64 = 5;

/// The live tools that exist only for MitCad Cloud (mitcad#3221): while
/// the application has MitCad Cloud hidden (mitcad#2988) the live session
/// neither lists nor accepts them, as for an unknown tool.
pub(crate) const CLOUD_TOOLS: &[&str] = &["cloud_publish_suggest"];

/// The most tags and extra categories `cloud_publish_suggest` fills
/// (mitcad#2609; app/cloud/PublishSuggest.hpp keeps the same limits).
pub(crate) const MAX_TAGS: u64 = 8;
pub(crate) const MAX_EXTRA_CATEGORIES: u64 = 3;

/// Clicks, keys and dialogs for viewing (mitcad#1735): the live catalogue
/// lists them only when the application allows them (a run started with
/// --mcp-folder, never the chat's own connection); the headless server
/// never has them. The application posts the events to its window.
pub(crate) fn input_tools() -> Vec<Value> {
    let document = json!({"type": "string", "minLength": 1, "maxLength": ID_CHARS, "description": LIVE_DOCUMENT});
    vec![
        tool(
            "ui_click",
            "Click in the application window as the user does with the mouse, for screenshots of the real UI: the move, the press and the release (and a second press with double) are posted to the window as Qt events and run right after the result; read their effect with ui_state or ui_screenshot. Where: input, a command panel's input by its key as ui_state's command lists the inputs (key=value for a choice's button), at the place ui_command's log gives it (\"Panel Extrude input distance at 1471,595\"); or at, [x, y] in the window's logical pixels from its top-left corner, as those log lines and a whole-window ui_screenshot at full size show them. A field clicked takes the keyboard for ui_type. A click outside an open list closes the list. Refused while a dialog or a window opened for viewing (ui_dialog) is open. Only in an application started with --mcp-folder.",
            json!({
                "document": document,
                "input": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "A command panel's input key (key=value for a choice's button)"},
                "at": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "x, y in the window's logical pixels from its top-left corner"},
                "button": {"type": "string", "enum": ["left", "right", "middle"], "default": "left"},
                "double": {"type": "boolean", "default": false, "description": "A double-click"}
            }),
            &[],
            false,
            true,
        ),
        tool(
            "ui_type",
            "Type into what has the keyboard in the application window (a field clicked with ui_click, an open list), posted as Qt key events that run right after the result: text first, any Unicode (ä, ö, Ø, °, a parameter's name) one character after another, then keys, key names separated by spaces (Enter, Tab, Shift+Tab, Escape, Backspace, Delete, Left, Right, Up, Down, Home, End, F2, Ctrl+A). The keys go to the field; the application's menu shortcuts do not run from them (ui_command runs those commands). Read the effect with ui_state (a panel's input text) or ui_screenshot. Refused while a dialog or a window opened for viewing (ui_dialog) is open. Only in an application started with --mcp-folder.",
            json!({
                "document": document,
                "text": {"type": "string", "maxLength": 4096, "description": "Unicode text, typed one character after another"},
                "keys": {"type": "string", "maxLength": 1000, "description": "Key names separated by spaces, after the text: Enter, Tab, Escape, Backspace, Ctrl+A, ..."}
            }),
            &[],
            false,
            true,
        ),
        tool(
            "ui_dialog",
            "View a window that ui_command refuses because it opens a dialog or another window (Edit Parameters, Preferences, Grid Settings, Send to Slicer's panel), for screenshots of the real UI. open (a command id) opens it: a dialog right after the result, a command panel at once; then read lists the open window: title, place ([x, y, width, height] in the window's coordinates), fields (kind, label, value, enabled; tables with their columns and rows; one not for AI assistants, such as a comment's text, has withheld in place of its value) and buttons (text, enabled, closes); and press closes it with a button whose closes is true (Close, Cancel), or with Close or Cancel the window as its title bar's close button does. Nothing is changed or written through it: other buttons are refused, and so are ui_click and ui_type while it is open. Commands that read or write files (file.*, insert.*, imports, exports) or open another application (help.*) are refused, and a file dialog that opens is closed. ui_screenshot with window: true takes the picture. Only in an application started with --mcp-folder.",
            json!({
                "document": document,
                "open": {"type": "string", "minLength": 1, "maxLength": ID_CHARS, "description": "A command id whose window ui_command refuses (ui_command's search lists them with agents false)"},
                "read": {"type": "boolean", "description": "List the open window's fields and buttons"},
                "press": {"type": "string", "minLength": 1, "maxLength": NAME_CHARS, "description": "A closing button's text (Close, Cancel)"}
            }),
            &[],
            false,
            false,
        ),
    ]
}

fn tool(
    name: &str,
    description: &str,
    properties: Value,
    required: &[&str],
    read_only: bool,
    destructive: bool,
) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false
        },
        "annotations": {
            "readOnlyHint": read_only,
            "destructiveHint": destructive,
            "openWorldHint": false
        }
    })
}

/// What a tool's schema cannot say (mitcad#1119): `ui_select` takes
/// `items` or `comment`, `ui_camera`'s `comment` frames instead of `box` or
/// `frame`.
pub(crate) fn check(name: &str, arguments: &Value) -> Result<(), String> {
    let has = |key: &str| arguments.get(key).is_some();
    match name {
        "ui_select" if has("items") == has("comment") => {
            Err("ui_select takes either items or comment".to_owned())
        }
        "ui_camera"
            if has("comment")
                && (has("box") || arguments.get("frame").is_some_and(|f| f != "none")) =>
        {
            Err("ui_camera's comment frames that comment: give no box or frame with it".to_owned())
        }
        // A stream's pose is only where the camera is (mitcad#3224).
        "ui_camera"
            if has("motion")
                && ["fov", "projection", "box", "frame", "comment", "aspect"]
                    .iter()
                    .any(|key| has(key)) =>
        {
            Err("ui_camera's motion takes only eye, target, up and height: give fov, projection, box, frame, comment or aspect in a call without motion".to_owned())
        }
        "ui_camera"
            if arguments.get("motion").and_then(Value::as_str) == Some("move")
                && !["eye", "target", "up", "height"].iter().any(|key| has(key)) =>
        {
            Err("ui_camera's move takes eye, target, up or height".to_owned())
        }
        "ui_pick" if arguments.get("at").and_then(Value::as_array).is_some_and(|at| !at.iter().all(pick_point)) => Err(
            "ui_pick's at lists \"cursor\", \"center\" or [x, y] with x and y from -1 to 1".to_owned(),
        ),
        // A listing runs nothing (mitcad#1269).
        "ui_command" if has("search") && (has("id") || has("edit") || has("inputs")) => Err(
            "ui_command's search lists the commands: give no id, edit or inputs with it".to_owned(),
        ),
        // A step to start, and only to start (mitcad#2012).
        "ui_guide"
            if (arguments.get("action").and_then(Value::as_str) == Some("start"))
                != has("step") =>
        {
            Err("ui_guide's step goes with action start, which needs it".to_owned())
        }
        // One place for a click, one thing to type, one step of a dialog
        // (mitcad#1735).
        "ui_click" if has("input") == has("at") => {
            Err("ui_click takes either input or at".to_owned())
        }
        "ui_type" if !has("text") && !has("keys") => {
            Err("ui_type takes text, keys or both".to_owned())
        }
        "ui_dialog"
            if [
                has("open"),
                arguments.get("read").and_then(Value::as_bool) == Some(true),
                has("press"),
            ]
            .iter()
            .filter(|given| **given)
            .count()
                != 1 =>
        {
            Err("ui_dialog takes one of open, read: true and press".to_owned())
        }
        _ => Ok(()),
    }
}

/// A point of ui_pick's `at` (mitcad#3224): the pointer, the middle, or a
/// point of the view in its normalized coordinates.
fn pick_point(point: &Value) -> bool {
    match point {
        Value::String(name) => name == "cursor" || name == "center",
        Value::Array(pair) => {
            pair.len() == 2
                && pair.iter().all(|value| {
                    value
                        .as_f64()
                        .is_some_and(|number| number.is_finite() && (-1.0..=1.0).contains(&number))
                })
        }
        _ => false,
    }
}

/// Validate the small, fixed schema vocabulary used by our tool catalog.
/// CAD command and query contents remain the document backend's responsibility.
pub(crate) fn validate(value: &Value, schema: &Value, path: &str) -> Result<(), String> {
    let of_type = |name: &str| match name {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        _ => true,
    };
    // One type, or a list of them (mitcad#689: a command or an array).
    let valid_type = match schema.get("type") {
        Some(Value::String(name)) => of_type(name.as_str()),
        Some(Value::Array(names)) => names.iter().filter_map(Value::as_str).any(of_type),
        _ => true,
    };
    if !valid_type {
        return Err(format!("{path} must be {}", schema["type"]));
    }
    if let Some(number) = value.as_f64() {
        if let Some(minimum) = schema.get("minimum").and_then(Value::as_f64)
            && number < minimum
        {
            return Err(format!("{path} must be at least {minimum}"));
        }
        if let Some(maximum) = schema.get("maximum").and_then(Value::as_f64)
            && number > maximum
        {
            return Err(format!("{path} must be at most {maximum}"));
        }
    }
    if let Some(options) = schema.get("enum").and_then(Value::as_array)
        && !options.contains(value)
    {
        return Err(format!("{path} must be one of {}", schema["enum"]));
    }
    if let Some(string) = value.as_str()
        && let Some(minimum) = schema.get("minLength").and_then(Value::as_u64)
        && (string.chars().count() as u64) < minimum
    {
        return Err(format!("{path} must not be empty"));
    }
    // A string's length in characters (mitcad#935): counted only up to the
    // limit, a megabyte string is refused without being walked.
    if let Some(string) = value.as_str()
        && let Some(maximum) = schema.get("maxLength").and_then(Value::as_u64)
        && string
            .chars()
            .nth(usize::try_from(maximum).unwrap_or(usize::MAX))
            .is_some()
    {
        return Err(format!("{path} must have at most {maximum} characters"));
    }
    if let Some(object) = value.as_object() {
        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for key in required.iter().filter_map(Value::as_str) {
                if !object.contains_key(key) {
                    return Err(format!("{path}.{key} is required"));
                }
            }
        }
        let properties = schema.get("properties").and_then(Value::as_object);
        for (key, value) in object {
            if let Some(property) = properties.and_then(|properties| properties.get(key)) {
                validate(value, property, &format!("{path}.{key}"))?;
            } else if schema.get("additionalProperties") == Some(&Value::Bool(false)) {
                return Err(format!("Unknown argument {path}.{}", echoed(key)));
            }
        }
    }
    if let Some(array) = value.as_array() {
        if let Some(minimum) = schema.get("minItems").and_then(Value::as_u64)
            && (array.len() as u64) < minimum
        {
            return Err(format!("{path} must have at least {minimum} items"));
        }
        if let Some(maximum) = schema.get("maxItems").and_then(Value::as_u64)
            && (array.len() as u64) > maximum
        {
            return Err(format!("{path} must have at most {maximum} items"));
        }
    }
    if let Some(array) = value.as_array()
        && let Some(items) = schema.get("items")
    {
        for (index, value) in array.iter().enumerate() {
            validate(value, items, &format!("{path}[{index}]"))?;
        }
    }
    Ok(())
}
