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

// A drawing's model space and its sheets' paper spaces: the drafting
// commands and queries, viewports, sheet items of before (mitcad#4734).
mod drafting_4734_tests;

// A drawing's drafting units: drafting_units, the drafting commands in the
// drawing's unit (mitcad#4900).
mod drafting_units_4900_tests;

// The drafting command line as a JSON command: drafting_command_line,
// drafting_aliases, drafting_commands (mitcad#4735).
mod drafting_line_4735_tests;

// A DXF file's 2D content as a drawing: drafting_import_dxf (mitcad#4736).
mod drafting_dxf_4736_tests;

// Snaps and tracking: drafting_snap, drafting_snap_settings, with the
// command line's base point, overrides and TT (mitcad#4738).
mod drafting_snap_4738_tests;
// Layers, line types, line weights, colors and the Properties palette of
// 2D drafting: the layer commands, a layer frozen in one viewport, the
// selection's properties set and matched (mitcad#4743).
mod drafting_layers_4743_tests;
// The drafting view's tiles by chunk token: drafting_view (mitcad#4737).
mod drafting_view_4737_tests;
// Selection and grips: drafting_select, drafting_selection, noun-verb and
// verb-noun on the command line, a grip stretched by a typed distance
// (mitcad#4739).
mod drafting_select_4739_tests;

// The draw commands through the drafting command line (mitcad#4740).
mod drafting_draw_4740_tests;
// 2D drafting's modify commands of the transform group through the
// command line: Move, Copy, Rotate, Scale, Mirror, Stretch, Array, Erase
// and Draw Order, each one undo step (mitcad#4741).
mod drafting_modify_4741_tests;
// The modify commands of the geometry group through drafting_command_line:
// offset, trim and fillet one undo step each, a wide polyline with an arc
// (mitcad#4742).
mod drafting_modify_4742_tests;
// Texts, multileaders, tables and text styles of 2D drafting: the text
// commands of the command line, drafting_add_text_style,
// drafting_edit_text_style, drafting_text_styles (mitcad#4744).
mod drafting_text_4744_tests;

// Hatches of 2D drafting: Hatch by a picked point on the command line, an
// associative hatch after a stretch (mitcad#4746).
mod drafting_hatch_4746_tests;

// Blocks of 2D drafting: define, insert with attributes, explode, edit in
// place (mitcad#4747).
mod drafting_blocks_4747_tests;

// Measure, inquiry and the clipboard of 2D drafting: Distance, Measure,
// List, CopyBase and PasteClip on the command line, drafting_copy and
// drafting_paste (mitcad#4750).
mod drafting_measure_4750_tests;

// Annotation scaling of 2D drafting: a DXF file's annotative text in
// viewports of two scales, drafting_annotation_scale, drafting_scale_list,
// drafting_object_scales, drafting_scales (mitcad#4901).
mod drafting_annotation_4901_tests;

// User coordinate systems through the drafting command line: the command
// ucs, a viewport's own UCS, ortho along it, named ones from DXF
// (mitcad#4902).
mod drafting_ucs_4902_tests;

// Shape fonts of 2D drafting and their substitution: drafting_font_setup,
// drafting_fonts (mitcad#4903).
mod drafting_fonts_4903_tests;

// The user's hatch pattern file: drafting_hatch_patterns, Hatch with one
// of its patterns (mitcad#4746).
mod drafting_hatch_patterns_4746_tests;

// Dimensions of 2D drafting: the dimension commands on the command line,
// a dimension following its line, an override (mitcad#4745).
mod drafting_dimensions_4745_tests;

// DXF read and write of a drawing's spaces: layouts as sheets,
// drafting_export_dxf (mitcad#4748).
mod drafting_dxf_write_4748_tests;

// Plotting of 2D drafting: drafting_page_setup, drafting_plot_style_table,
// drafting_plot_setup, and Export Drawing's PDF of a sheet's viewports with
// its plot settings (mitcad#4749).
mod drafting_plot_4749_tests;

// 2D drafting for agents: a line typed on the command line read back, and
// drafting_query's filters and pages (mitcad#4751).
mod drafting_agents_4751_tests;

// A DXF layout's paper size as its sheet's, read and written
// (mitcad#5032).
mod drafting_layout_paper_5032_tests;

// A hatch's gradient plotted: Export Drawing's PDF as a mesh shading and
// SVG as a gradient, black in monochrome (mitcad#5034).
mod drafting_gradient_plot_5034_tests;

// A dimension style's own variables in 2D drafting: drafting_edit_dim_style
// and Dimension Style on the command line redraw its dimensions, undo puts
// the style back, drafting_dim_styles (mitcad#5031).
mod drafting_dim_style_5031_tests;

// 2D drafting: drafting_layers lists a complex line type's shapes and
// texts (mitcad#5015).
mod drafting_linetype_elements_5015_tests;

// The DXF file from `code|value|…` groups that the 2D drafting tests share,
// empty values kept as groups (mitcad#5066).
mod drafting_dxf_groups;

// 2D drafting: an erased entity's extension dictionary and context data
// are not exported; an undone erase exports them again (mitcad#5065).
mod drafting_orphans_5065_tests;

// 2D drafting: a DXF file's layouts with empty paper spaces open as sheets
// (fitted with fit_model) and are written back with their tab order, a
// sheet added after them (mitcad#5084).
mod drafting_empty_layouts_5084_tests;

// 2D drafting: a DXF file's layouts are written as the drawing's sheets
// are: a deleted sheet's layout left out (the first sheet taking
// *Paper_Space), moved sheets in their order (mitcad#5105).
mod drafting_sheet_layouts_5105_tests;

// 2D drafting: a `.dwg` drawing's 2D content opens as a drawing, its layout
// a sheet, what the 2D read leaves counted (mitcad#4752).
mod drafting_dwg_4752_tests;

// 2D drafting: optional constraints through core/solver, kept through
// the command line's edits and driven by the design's parameters
// (mitcad#4753).
mod drafting_constraints_4753_tests;

// 2D drafting: a DXF file's own constraint objects kept and written back,
// the drawing's constraints counted as not written (mitcad#5117).
mod drafting_constraints_file_5117_tests;

// 2D drafting: constraint marks kept between views, the annotational
// constraints' tile sent again only when they change (mitcad#5132).
mod drafting_constraint_marks_5132_tests;

// 2D drafting: the DXF version a drawing is written in, chosen on export,
// what the version has no form for counted in the notes (mitcad#5131).
mod drafting_dxf_version_5131_tests;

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

// A script's "none" and "some" in the array at a key path of a query's
// answer (mitcad#5614).
mod script_none_at_5614_tests;

// A script's step that asks a query (mitcad#6052).
mod script_query_6052_tests;

// 2D drafting: sketch interop both ways, a sketch's curves into a drawing
// and a drafting copy into a sketch (mitcad#4754).
mod drafting_sketch_4754_tests;
// 2D drafting: external references attached, reloaded, bound and detached,
// their paths relative to the design's folder; dynamic blocks listed
// (mitcad#4755).
mod drafting_xref_4755_tests;

// 2D drafting: Plot typed on the command line names the sheets for the
// app's system printer (mitcad#4756).
mod drafting_print_4756_tests;

// 2D drafting: Purge, Audit and Overkill as JSON and through the command
// line, one undo step each, a layer a model space view freezes kept
// (mitcad#4757).
mod drafting_purge_4757_tests;

// A dynamic block reference's values of 2D drafting as JSON and through
// the command line, written as DXF and read back (mitcad#5191).
mod drafting_dynamic_5191_tests;

// 2D drafting: the 2D test files exported in every DXF version, r2000 to
// r2018, with a manifest, for a strict reader's probe (mitcad#5193).
mod drafting_dxf_probe_5193_tests;

// 2D drafting: the command line's history, U, Undo and Redo typed, Line
// Type, Match Properties, Units and the header variables (mitcad#5228).
mod drafting_command_history_5228_tests;

// Quick Select and Select Similar: drafting_select with how filter and
// similar (mitcad#5216).
mod drafting_quick_select_5216_tests;

// 2D drafting: the Properties palette of the model space's selection, every
// entity kind's rows read and set, transparencies and plot styles
// (mitcad#5217).
mod drafting_properties_5217_tests;

// 2D drafting: layer delete and merge, layer states (saved, restored,
// imported, in DXF) and the all-layers tools as JSON, the Layer command
// and Layer Freeze in a viewport through the command line (mitcad#5224).
mod drafting_layers_5224_tests;

// 2D drafting: Boundary, Region and the region booleans as JSON and on the
// command line, a region written as R2000 and read back (mitcad#5218).
mod drafting_region_5218_tests;

// Raster images and PDF underlays of 2D drafting: attached, clipped,
// adjusted, listed, detached, exported in every DXF version and opened
// again (mitcad#5219).
mod drafting_images_5219_tests;

// Edit Spline of 2D drafting as JSON and through the command line,
// written as DXF and read back (mitcad#5220).
mod drafting_spline_5220_tests;

// Edit Polyline of 2D drafting as JSON and through the command line, one
// undo step each (mitcad#5221).
mod drafting_pedit_5221_tests;

// 2D drafting: Multiline Text's options, the editor's paragraphs of a rich
// multiline text and back (mitcad#5222).
mod drafting_mtext_5222_tests;

// 2D drafting: Write Block, a block, objects or the model space alone as
// a drawing of its own with what it uses, as JSON and through the command
// line (mitcad#5223).
mod drafting_wblock_5223_tests;

// Plot style tables made, edited, written and loaded, named plot styles,
// the plot style mode and a sheet shown with its plot styles in 2D
// drafting (mitcad#5225).
mod drafting_plot_styles_5225_tests;

// 2D drafting: Recover of a damaged DXF or DWG file through the JSON
// commands and the command line, refused by MCP as file IO, and the
// autosave keeping a drawing of 100 000 entities (mitcad#5229).
mod drafting_recover_5229_tests;

// A dynamic block reference's own grips of 2D drafting in the selection
// query and dragged, chosen and clicked through Grip Edit (mitcad#5230).
mod drafting_dynamic_5230_tests;

// 2D drafting: external references clipped, opened and edited in place,
// saved back into their files, as JSON; the MCP classes (mitcad#5215).
mod drafting_xref_edit_5215_tests;

// 2D drafting: named views saved, renamed, described and deleted as JSON
// and through View on the command line, restored as a view change, and
// written as DXF with the active view (mitcad#5226).
mod drafting_named_views_5226_tests;

// 2D drafting: the Properties rows of a spline's fit tolerance, a leader,
// a multileader, a table, an image, a wipeout (its place, turn, scale and
// clip, written as DXF and read back) and a viewport, each set one undo
// step (mitcad#5316).
mod drafting_properties_5316_tests;

// 2D drafting: a DXF file's regions whose body MitCad cannot read counted in
// the import's notes, their handles in the answer (mitcad#5317).
mod drafting_unread_regions_5317_tests;

// 2D drafting: drafting_match_properties copies the special properties
// as the command line's Match Properties does (mitcad#5324).
mod drafting_match_properties_5324_tests;

// 2D drafting: a dimension found on its own lines and text, not in the box
// over the side it measures; drafting_pick's types and Angular on sides
// that have dimensions (mitcad#5351).
mod drafting_pick_types_5351_tests;

// 2D drafting: live previews of the running command, drafting_preview
// (mitcad#5542).
mod drafting_preview_5542_tests;

// 2D drafting: the drawing panel's defaults without a selection, what new
// entities take, read and set as the drawing's variables (mitcad#5543).
mod drafting_panel_defaults_5543_tests;

// 2D drafting: a Linear or Aligned dimension by clicking the line itself,
// drafting_snap's object and drafting_preview's picked (mitcad#5562).
mod drafting_dim_click_5562_tests;

// 2D drafting: the model space put on a sheet, drafting_add_viewport,
// drafting_edit_viewport, drafting_viewport_fit and drafting_extents
// (mitcad#5584).
mod drafting_viewport_5584_tests;

// 2D drafting: the first command in a new drawing, with no drafting yet,
// previews (mitcad#5592).
mod drafting_preview_first_5592_tests;

// export_drawing's plot_warnings: the sheets' plot settings' own
// warnings apart (mitcad#5618).
mod drafting_plot_warnings_5618_tests;

// Profile hashes kept per sketch evaluation (mitcad#5714).
mod profile_hashes_5714_tests;

// View › Show's finer kinds and its subassembly scope, and Display States
// (mitcad#5530).
mod display_states_5530_tests;
mod view_show_5530_tests;

// A Display State chosen for a render, a drawing view or an export without
// applying it (mitcad#5538).
mod display_state_uses_5538_tests;
// Insert DXF's one sketch per layer: sketch.import_dxf_layers
// (mitcad#5748).
mod dxf_layer_sketches_5748_tests;

// What a design edited in place is made from in the assembly around it:
// the dependencies query (mitcad#5752).
mod dependencies_in_place_5752_tests;

// The sketch query's open ends, which Show Open Ends marks (mitcad#5753).
mod open_ends_5753_tests;

// A sketch's curves alone, for the Browser: the sketch_curves query
// (mitcad#5714).
mod sketch_curves_5714_tests;

// A model space view's Show Frame: its frame hidden on the sheet, in
// prints and files, on Defpoints in a DXF file (mitcad#5813).
mod drafting_view_frame_5813_tests;

// Insert's block from a list or a DXF, DWG or MitCad file: drafting_file_blocks
// and drafting_insert_block's file (mitcad#5810).
mod drafting_blocks_5810_tests;

// A model space viewport's Display Locked in drafting_view's answer
// (mitcad#5826).
mod drafting_view_locked_5826_tests;

// The eye of an occurrence's Origin folder: display state per occurrence
// path, undo, the design file (mitcad#6001).
mod occurrence_origin_eye_6001_tests;
// Design Instructions for AI assistants (mitcad#5776).
mod design_instructions_5776_tests;
// Where a sketch lies, without its geometry: the sketch_plane_def query
// (mitcad#5910).
mod sketch_plane_def_5910_tests;
// Insert Sheet Parts: sheet.insert_source and sheet.parts_from_sketch
// (mitcad#5795).
mod sheet_parts_5795_tests;

// 2D drafting: regions in DXF files of every version, R2013 on in the data
// storage section, kept for a strict reader's probe (mitcad#5251).
mod drafting_region_storage_5251_tests;

// Sketch Mode on the Model tab: Sketch Dimension, its annotational
// constraint shown and printed by the model space views (mitcad#5926).
mod drafting_sketch_mode_5926_tests;

// The Quick Select and Image Adjust dialogs' model side:
// drafting_quick_select_choices, the filter's append, a dash before a
// command's name (mitcad#5453).
mod drafting_dialogs_5453_tests;

// A sheet's own lines, arcs and texts faded beside an edit in place and on
// a locked layer (mitcad#6137).
mod drawing_sheet_faded_6137_tests;

// A sheet's viewports faded while a block is edited in place on the sheet
// (mitcad#6121).
mod drafting_view_edit_6121_tests;

// Move/Copy in a 3D sketch: sketch3d.move (mitcad#6144).
mod sketch3d_move_6144_tests;

// The Symbol Library: the symbol.* commands and queries, both sizes, the
// three libraries and Update from Library (mitcad#6225).
mod symbols_6225_tests;

// Designs with pulleys, gear drives, mating splines and moved curves opened
// with the result store (mitcad#6462).
mod store_frames_6462_tests;

// Explode steps and CAM values that read a table: renamed with it and its
// columns, and its delete refused (mitcad#6682).
mod table_steps_and_cam_6682_tests;

// 2D drafting: dimensional constraints whose expressions read a table of the
// design follow a changed cell (mitcad#6715).
mod drafting_table_constraints_6715_tests;

// A drafting drawing's dimensional constraint that reads a table of the
// design: renames, edited cells, refused deletes (mitcad#6720).
mod drafting_constraint_tables_6720_tests;

// Edit in Place of a linked sheet metal design: its body stays, one that
// cannot be built is named with the reason (mitcad#6946).
mod edit_in_place_sheet_6946_tests;

// A body of a chosen part, or of a design linked with options, that cannot
// be built is named with the reason when the link is read (mitcad#7200).
mod linked_failed_bodies_7200_tests;

// A script's `body` beside `occurrence` where bodies of several components
// share the name: the one of the occurrence's component (mitcad#6935).
mod script_shared_body_name_6935_tests;

// Trim, Extend, Break and Offset of a 3D sketch's curves, and the features
// that use them (mitcad#6979).
mod sketch3d_cut_6979_tests;

// The name field of a command's panel: default_feature_name, edit_feature's
// name (mitcad#6699).
mod panel_names_6699_tests;

// The name field of Sheet Rules started from library rules (mitcad#7174).
mod library_rules_names_7174_tests;

// 2D drafting: a detail view of a model space view, cut to its circle on the
// sheet and in files, and the other views refused (mitcad#6960).
mod drafting_detail_6960_tests;

// Edit in Place of a component that a linked design links in turn from
// another file (mitcad#7205).
mod nested_link_edit_7205_tests;

// A command array's set_parameter entries with plain values, set with one
// rebuild (mitcad#7909).
mod parameters_together_7909_tests;

// A 3D sketch's Line that runs on past the points it is drawn through
// (mitcad#8106).
mod sketch3d_line_extension_8106_tests;

// A PDF underlay converted to lines, polylines, hatches and texts, edited
// and written as DXF and DWG (mitcad#8119).
mod drafting_convert_pdf_8119_tests;
