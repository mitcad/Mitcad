// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): Commands
//! and queries in general: the document query, the browser, named views and
//! DXF insert, small UI gaps and metric defaults, failed features,
//! inserting at a timeline position, autoselected profiles, faces and edges
//! with geometry, text parameters, parameter limits, the caches of results,
//! cancelling recomputes, the result store and preview placement.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod api_tests;
mod autoselect_tests;
mod browser_tests;
mod cache_tests;
mod face_lists_tests;
mod failed_features_tests;
mod insert_feature_tests;
mod metric_defaults_tests;
mod monitor_tests;
mod parameter_limits_tests;
mod preview_placement_tests;
mod store_tests;
mod tables_tests;
mod text_parameter_tests;
mod ui_gaps_tests;
mod view_file_tests;
// Configurations: options, rows and rules (mitcad#797).
mod configurations_tests;
// Tables in configurations (mitcad#806).
mod configuration_tables_tests;
// Filling a closed table: generated rows with parameter columns, the rows
// as CSV (mitcad#1044).
mod closed_table_fill_tests;
// The Center of Mass marker and its query (mitcad#1094).
mod center_of_mass_tests;
// Features that share a name: lookups by name refuse it with the uids
// (mitcad#1107).
mod shared_feature_names_tests;
// Allowed-value formulas in independent component copies (mitcad#1129).
mod copy_allowed_values_tests;
// Table references in bindings and rule expressions (mitcad#1131).
mod table_reference_rename_tests;
// The rolled-back features evaluated beside the document, adopted by it
// (mitcad#1267).
mod rolled_back_tests;
// View › Show of the whole design (mitcad#1287).
mod view_show_tests;
// Lengths entered in a design in inches (mitcad#1452).
mod inch_entry_tests;
// The command reference as MCP's agents see it, with the names MCP permits
// (mitcad#1509).
mod mcp_reference_tests;
// A feature value that uses the field's own parameter keeps it as a user
// parameter (mitcad#1536).
mod feature_own_parameter_tests;
// 3D sketches through their sketch3d.* commands and query (mitcad#1522).
mod sketch3d_tests;
// Read-only modeling guidance and bounded print analysis (mitcad#1513).
mod design_review_tests;
// Occurrence-specific print context in design review (mitcad#1513).
mod design_review_print_context_tests;
// What a person reads names no faces, edges, ids or points (mitcad#1612).
mod user_text_guard_tests;
// What a person reads of 3D sketches' refusals and failures names no ids
// (mitcad#1644).
mod sketch3d_user_text_tests;
// 3D relations and dimensions: parallel, perpendicular, angle, symmetry,
// concentric, curvature, On Plane, spline length, tangent magnitude and
// driven dimensions used by the sketch's own (mitcad#1661).
mod sketch3d_relations_tests;
// Copy, Cut and Paste of 3D sketch geometry, and planar geometry pasted into
// a 3D sketch (mitcad#1661).
mod sketch3d_clipboard_tests;
// The `bodies` query's last feature of each body (mitcad#1704).
mod body_last_features_tests;
// The CNC spindle's design read into the CAM spindle model (mitcad#1013).
mod cam_spindle_tests;
// The `parameter_range` query: the design at a parameter's limits on a copy
// (mitcad#1730).
mod parameter_range_tests;
// How large construction planes and axes are drawn: their resize handles' size
// (mitcad#1748).
mod datum_display_size_tests;
// The eyes of each component's Bodies, Sketches and Construction folders
// (mitcad#1771).
mod folder_eye_tests;
// Show Dimensions of a sketch's row: its dimensions drawn outside sketch
// mode, kept as display state (mitcad#1772).
mod sketch_dimensions_shown_tests;
// Forms: a control cage made, queried and edited, symmetric, previewed,
// saved and read back (mitcad#1757).
mod form_tests;
// Where construction planes and axes are drawn: fitted to what they are
// made from, under the resize handles' size (mitcad#1827).
mod datum_drawn_extent_tests;
// MCP's command schemas against the fields the API reads (mitcad#1897).
mod mcp_schema_tests;
// References between the entries of a model_command array: a parametric
// outline and its extrusion in one array, refusals and failed features
// (mitcad#1897).
mod array_refs_1897_tests;
// Acknowledged warnings: kept with undo and in the file, lapsing when the
// warning changes or the feature fails (mitcad#1935).
mod acknowledged_warnings_tests;
// Recompute All: every feature evaluated again, without the cached
// results (mitcad#1982).
mod recompute_all_tests;
// Groups of user parameters: nested paths, moves, renames, deletes, undo
// and the design file (mitcad#2180).
mod parameter_groups_tests;
// Refused parameter expressions in words, without the parser's byte
// offsets, with the near miss of an unknown name (mitcad#2181).
mod parameter_refusal_words_tests;
// The outline set in the sketch and profiles queries (mitcad#2194).
mod outline_set_2194_tests;
// What uses a user parameter: the `parameters` query's `used_by`, and the
// refusals of `delete_parameter` (mitcad#2202).
mod parameter_users_2202_tests;
// The timeline as a script, add_feature with a uid, run_script as one
// undo step, and every CLI script's design replayed (mitcad#2245).
mod script_export_tests;
// Edit in Place: a linked component edited inside the assembly that holds
// it (mitcad#2321).
mod edit_in_place_tests;
// suppress_feature with dependents: a chain in one undo step, conditions
// left alone (mitcad#2314).
mod suppress_dependents_2314_tests;
// What a tutorial's page reads of its design through the bridge's query:
// the allow-list, its answers and its refusals (mitcad#2371).
mod tutorial_bridge_2371_tests;
// Preferences › Sketch › Hide a sketch when a feature uses it, off: a
// shown sketch keeps its light bulb (mitcad#2393).
mod used_sketch_shown_2393_tests;
// Typed and published parameters, their form properties and the design's
// form: types, published groups, driven defaults, the form query and
// configure (mitcad#2691).
mod parameter_forms_tests;
// A configuration rule that warns without refusing: configure, the form,
// the design file and Check Rules (mitcad#2691).
mod rule_warnings_tests;
// The parameters table's Expression and Value cells without the unit the
// Unit column says (mitcad#2672).
mod parameter_shown_units_2672_tests;
// A user parameter's unit changed to another kind keeps the number the
// table shows (mitcad#3183).
mod parameter_unit_change_3183_tests;
// Where Used of a parameter: the parameter_uses query (mitcad#3112).
mod parameter_uses_3112_tests;
// Every parameter's references with their model paths: the
// parameter_locations query (mitcad#3255).
mod parameter_locations_3255_tests;
// A body's or a sketch's row's Selectable: the view's picks left out per
// occurrence, kept as display state (mitcad#3244).
mod selectable_3244_tests;
// Fractional inches in dimensions and the design's display of lengths
// (mitcad#3252).
mod fractional_inches_3252_tests;
// The decimal places of sketch lengths by length unit, set with the
// design's unit by set_units (mitcad#3401).
mod sketch_length_decimals_3401_tests;
// Projections of the assembly linked to its file while a design is edited
// in place, their update, repair and Freeze Projection (mitcad#3496).
mod assembly_projection_3496_tests;
// A number of a query's answer kept by a script and compared with what was
// added to it (mitcad#3518).
mod script_kept_value_3518_tests;
// Assembly projections, the follow-up (mitcad#3557): a vertex linked, the
// holder's names found by geometry, circular references through other
// designs.
mod assembly_projection_3557_tests;
// An assembly's own construction geometry and patterns of components
// (mitcad#3657): linking assembly designs, a sub-assembly edited in place,
// datums frozen in place, a pattern's copy released.
mod assembly_policy_3657_tests;
// The sketch display beside the places of sketch lengths: trailing zeros,
// the places of angles, a new design's display (mitcad#3618).
mod sketch_display_3618_tests;

// The sketch's component in the profiles query, for the profile commands'
// automatic pick of the active component's sketches (mitcad#3642).
mod profiles_component_3642_tests;

// Plane Along Path's path limits in its preview, for the markers at Distance 0
// and 1 (mitcad#3529).
mod plane_along_path_limits_3529_tests;
// Editing comments and replies after they were written: text, single
// images removed and new ones attached, one undo step (mitcad#3549).
mod comment_edit_3549_tests;

// A script's preview that is to fail, with the text it fails with
// (mitcad#2697).
mod script_preview_refused_2697_tests;

// Projection Link of projected geometry turned off and on, Project with
// Projection Link off that remembers its source, and the entities a
// projection reused (mitcad#3836).
mod projection_link_3836_tests;

// A preview of a feature on each of several bodies at once, the one that
// fails named by its index (mitcad#3829).
mod batch_preview_3829_tests;

// Where Plane Along Path's plane stands on its path, for its Distance
// handle (mitcad#3895).
mod plane_along_path_handle_3895_tests;

// Save targets with a shared source: A linking B linking a read-only C,
// saves of A and of B in place, C's refused save with its edits kept
// (mitcad#4278).
mod save_targets_4278_tests;

// Where a sketch of a component placed several times was made, saved with
// the design (mitcad#4478).
mod sketch_place_4478_tests;

// Each body's kind in the `bodies` query, for the Browser's icon of a
// solid, surface or mesh body (mitcad#4534).
mod body_kinds_4534_tests;

// Where Point Along Path's point stands on its path, for its Distance
// arrow and end markers; other points report none (mitcad#4639).
mod point_along_path_handle_4639_tests;

// A construction plane's or axis's display size given with its add or
// edit, its preview, and Keep Screen Size (mitcad#4634).
mod datum_size_panel_4634_tests;

// The revision of the state Redo brings back, which Cancel Sketch's Redo
// button checks (mitcad#4622).
mod redo_revision_4622_tests;

// Move to User Parameters of any model parameter, a feature's or a sketch
// dimension's (mitcad#4788).
mod move_to_user_parameters_4788_tests;

// Mirror, Rectangular Pattern and Circular Pattern of a 3D sketch: copies
// bound to their originals, on a tilted frame, saved, undone, converted
// (mitcad#4707).
mod sketch3d_pattern_4707_tests;

// Reorient Design keeps a 3D sketch and its Mirror and pattern copies with
// their originals: references to the design's axes and planes turned
// (mitcad#5038).
mod sketch3d_pattern_5038_tests;

// Leaving a sketch edited with the timeline rolled back takes the later
// features from the results before the edit (mitcad#4952).
mod held_sketch_results_4952_tests;

// `undo` with `keep_redo: false`: the step dropped, not kept for Redo (the
// Browser's eye swipe cancelled with Esc, mitcad#5186).
mod undo_keep_redo_5186_tests;

// A script's box corners with a coordinate left as null, not checked
// (mitcad#5260).
mod script_box_axes_5260_tests;
