// SPDX-License-Identifier: MIT
//! The application interface of the Mitcad model (mitcad#777: a crate of
//! its own above `mitcad-model`): JSON commands, queries and previews (see
//! `reference/README.md` next to this file). The application and `mitcad-cli` use
//! only this and the shape handles, so a new command needs no change to the
//! C++ bridge. The document's api methods are extension traits of
//! [`Document`]; import [`DocumentApi`] (or the [`prelude`]) to call them.

// A drawing view's answer is one `json!` object of many fields.
#![recursion_limit = "256"]

// The tests: the model code the api reaches, compiled for the mock kernel
// in the support crate, is linked from there instead of compiled again
// (mitcad#3741, core/model-tests/README.md).
use mitcad_model_commands::prelude::*;
#[cfg(test)]
use mitcad_model_tests_support as _;

mod analysis;
// Components and occurrences (F6).
mod components;
mod exchange;
mod report;
mod script;
// Profile features (F1).
mod threads;
// The general sketch (S1).
mod sketch;
// Value inputs of command panels (U1).
mod evaluate;
mod formula_help;
// The caches of computed results (P7d).
mod cache;
// Joints between occurrences (mitcad#55).
mod joints;
// Configuration tables and library parts (mitcad#64).
mod libraries;
// Move Features into a Component (mitcad#171).
mod move_features;
// Design policy (mitcad#220).
mod policy;
// The class of each command and query: what external clients may run
// (mitcad#265).
pub mod classes;
// Tangent chains of edges and faces, for the hover (mitcad#290).
mod tangent_chains;
// The BUILD tab: profile assemblies (mitcad#375).
mod build;
// Ways of joining two profiles (mitcad#7472).
mod build_connections;
// Motion studies and contact sets (mitcad#454).
mod motion;
// Drawings: views with dimensions and a hole table as PDF, SVG or DXF
// (mitcad#471).
mod drawing;
// Gears (mitcad#472).
mod gears;
// Typed property sets (mitcad#496).
mod properties;
// Reorient Design (mitcad#502).
mod reorient;
// Mount frames of any part and placing a part by one (mitcad#525).
mod mounts;
// Timing belt pulleys (mitcad#562).
mod pulleys;
// Printable bearings (mitcad#577).
mod bearings;
// Seats on shafts (mitcad#578).
mod seats;
// The enums of commands and queries with their names, and the table of
// command families (mitcad#585).
mod dispatch;
// Print Analysis: overhangs, thin walls and a print estimate (mitcad#620).
mod print;
// Materials as objects, component default materials and the print key
// map (mitcad#640).
mod materials;
// Printer and process profiles, print settings and the build volume
// (mitcad#640).
mod print_profiles;
pub use print_profiles::{PrintImportApi, PrintImportReader, validate_print_import_command};
// Measure's angles and distances with axes (mitcad#647).
mod measure_axes;
// Placement by picked geometry, Gear Pair and Belt Drive (mitcad#656).
mod drives;
// Measurement objects kept in the design (mitcad#649).
mod measurements;
// Annotations grown from them (mitcad#702).
mod annotations;
// Parameter limits: min, max, step and strict (mitcad#665).
mod limits;

// The parameters as CSV (mitcad#666).
mod parameters_csv;
// Drawings kept in the design: drawings, sheets and views (mitcad#707).
mod drawings;
// A two-sided extrusion's negative distance: refused in commands without
// signed distances (mitcad#693), taken with them (mitcad#765).
mod two_sides;
// Purge volumes on filament changes (mitcad#705).
mod purge_volumes;
// Dimensions, centre marks and notes on drawings' views (mitcad#707 phase 2).
mod drawing_annotations;
// How many drawn lines the draws of sheets worked out (mitcad#6724) and
// looked at for loops (mitcad#6825).
pub use drawing_annotations::{drawn_lines_found, drawn_lines_looked_at};
// Hole tables, parts lists and balloons on drawings' views (mitcad#707
// phase 3).
mod drawing_tables;
// Faces and edges with geometry, filters and pages (mitcad#714).
mod face_lists;
// Sheet templates and revisions of drawings (mitcad#707 phase 4).
mod drawing_templates;
// Copy, Cut and Paste of sketch geometry (mitcad#788).
mod sketch_clipboard;
// Redefine Sketch Plane (mitcad#787).
mod sketch_plane;
// Image references: images on planes and faces to model from (mitcad#782).
mod image_references;
// Configurations: options, rules, the cascade, `configure` and Check Rules
// (mitcad#797).
mod configurations;
// Options of inserted components (mitcad#801).
mod component_options;
// Tables of data that expressions look values up in (mitcad#667).
mod tables;
// A table as CSV: its export, the preview and the import (mitcad#804).
mod tables_csv;
// Cut sheets: flat parts at 1:1 written as DXF and SVG (mitcad#853).
mod cut_sheets;
// Clearance holes and head recesses by screw size (mitcad#903).
mod hole_sizes;
// The sizes of retaining ring grooves and keyways (mitcad#6397).
mod shaft_grooves;
// Hole callouts on the model, their text from the hole's feature
// (mitcad#902).
mod hole_callouts;
// A Fillet's or Chamfer's picked edges kept with its result, drawn where
// they were (mitcad#957).
mod feature_inputs;
// A configuration table's rows as CSV (mitcad#1044).
mod configuration_rows_csv;
// Material and process notes on the model, their text from the body
// (mitcad#1049).
mod body_notes;
// Physical Properties' boxes along the design's axes, counts and component
// scopes (mitcad#1095).
mod physical_extent;
// The Center of Mass marker: the design's center of mass as placed
// (mitcad#1094).
mod center_of_mass;
// The design's summary and statistics (mitcad#1088).
mod design_properties;
// Comments pinned to the model for an AI agent (mitcad#1119).
mod comments;
// Dimensions snapped to the spacing of the one placed before
// (mitcad#1173).
mod drawing_spacing;
// Print plates: bodies and occurrences on plates with counts, plate
// settings (mitcad#1050).
mod print_plates;
// Auto Fix of references a warning found again (mitcad#1223).
mod auto_fix;
// The curves of Intersection Curves as polylines (mitcad#1405).
mod feature_curves;
// The closed loop of a sketch curve, which a double-click selects
// (mitcad#1541).
mod sketch_loop;
// Widths and patterns of projected edges, bodies and occurrences in
// drawing views (mitcad#1546).
mod drawing_lines;
// 3D sketches: the sketch3d.* commands and the sketch3d query (mitcad#1522).
mod sketch3d;
// Read-only modeling guidance and per-command hints (mitcad#1513).
mod design_review;
// Filament changes and pauses at print heights (mitcad#1596).
mod filament_changes;
// Flex items: the flex.* commands and the flex, flex_items and end_ports
// queries (mitcad#1713).
mod flex;
// A Flex item let hang: the flex.hang* commands' fields and the flex_hang
// query (mitcad#1713).
mod flex_hang;
// The direction of gravity: the gravity.* commands and the gravity query
// (mitcad#1713, Part B).
mod gravity;
// CAM setups, operations, machines, toolpaths and G-code (mitcad#1013).
mod cam;
// The CNC spindle as a design, read into the CAM collision check's spindle
// model (mitcad#1013).
pub mod cam_spindle;
// The design at a parameter's limits, tried on a copy (mitcad#1730).
mod parameter_range;
// Forms: the form.* commands and the form_cage and form_limit queries
// (mitcad#1757).
mod form;
// The design and the files it refers to packed into a zip for a report
// (mitcad#1795).
mod design_package;
// Convert to Features: a placed library part replaced by its source's
// features (mitcad#1815).
mod convert_derived;
// Sketches on cylindrical and conical faces: their points on the face and
// back, the pointer's rays and their curves on the face (mitcad#1768).
mod sketch_surface;
// Press Pull continued: how a face's walls continue, the face_run query
// (mitcad#1850).
mod press_pull;
// A body slid or turned into place and where it first runs into others,
// the assembly_path query (mitcad#1737).
mod assembly_path;
// Silhouettes of curved faces and extreme points picked on drawings' views
// (mitcad#1909).
mod drawing_silhouettes;
// What a print job sends to a slicer: geometry only or a print project
// (mitcad#2008).
mod print_job;
// New content in sight: a command that adds to a component only hidden
// occurrences place shows them in its own undo step (mitcad#1995).
mod hidden_parents;
// Sheet parts by material and process: a flat pack on a cut sheet,
// standard boxes and die lines (mitcad#1939).
mod sheet_process;
// Auto Constrain: a sketch's relations, then dimensions for what is left
// free (mitcad#2019).
mod sketch_auto_constrain;
// Mesh tools for reverse engineering: mesh_section and mesh_stats
// (mitcad#1871).
mod mesh_tools;
// Sketch blocks: Create, Insert, Explode and Edit Block (mitcad#2110).
mod sketch_blocks;
// Boundary Fill's closed regions of surfaces and planes (mitcad#2149).
mod boundary_regions;
// Groups of user parameters: their commands and query (mitcad#2180).
mod parameter_groups;
// Selection sets: named links to bodies, occurrences and features
// (mitcad#2192).
mod selection_sets;
// Which bodies a print service may take: library parts not for print
// services left out (mitcad#2214).
mod print_service;
// The timeline as a script, and a script run as one undo step
// (mitcad#2245).
pub mod script_export;
// Point clouds and Point Cloud Deviation (mitcad#2240).
mod point_clouds;
// Decals: images put on faces of bodies, their commands and queries
// (mitcad#2244).
mod decals;
// Exploded views of assemblies: their commands, Auto Explode and the
// explode worked out (mitcad#2113).
mod explode;
// A base view of a sheet-metal body's Flat Pattern: its developed blank,
// bend lines and bend notes (mitcad#2280).
mod drawing_flat;
// Edit in Place: a linked component edited inside the assembly that holds
// it, its start and end functions of both documents (mitcad#2321).
mod edit_in_place;
pub use edit_in_place::{begin_edit_in_place, finish_edit_in_place, in_place_target};
// Weld symbols proposed from BUILD's joints on drawing views (mitcad#2350).
mod drawing_welds;
// What a tutorial's page reads of its design through the bridge: an
// allow-list of read-only queries (mitcad#2371).
mod tutorial_bridge;
pub use tutorial_bridge::{TUTORIAL_QUERIES, tutorial_query};
// The drawing book: drawings of the design and of its linked designs
// printed as one job (mitcad#2448).
mod drawing_book;
// Construction sets: named Browser groups of a component that collect new
// sketches, construction geometry and surface bodies (mitcad#2514).
mod construction_sets;
// Minimum Distance analyses: the smallest distance between two selections
// (mitcad#2519).
mod min_distance;
// Continuity Analysis: the continuity across bodies' edges, the
// edge_continuity query (mitcad#2521).
mod continuity;
// Surface quality analyses: Zebra, Curvature Map, Isocurve Analysis and
// Environment Map (mitcad#2517).
mod surface_quality;
// Curvature combs of sketch curves and edges (mitcad#2520).
mod curvature_comb;
// Gear Drive: a planetary set, a gear train, a rack and pinion or a bevel
// pair as placed components with joints and motion links (mitcad#2608).
mod gear_drives;
// Typed and published parameters and the design's form: the form fields of
// add_parameter and set_parameter and the form query (mitcad#2691).
mod parameter_forms;
// Accessibility Analysis: the faces a tool reaches from a direction or a
// plane (mitcad#2638).
mod accessibility;
// Midsurface: a Midsurface's patches with their walls' thicknesses, the
// midsurface_patches query (mitcad#2643).
mod midsurface;
// Welds in the 3D model: the welds query of the Welds panel and the
// lists (mitcad#2644).
mod welds;
// Cosmetic weld beads drawn on drawing views (mitcad#2745).
mod drawing_weld_beads;
// Simulation studies: commands, checks, solving, results (mitcad#1335).
mod simulation;

// Circuit boards linked from their .kicad_pcb files: insert_board,
// set_board_options and the board_options query (mitcad#2648).
mod boards;
// A planar sketch pasted as a sketch of its own: paste_sketch (mitcad#2904).
mod sketch_paste;
// Purchased items of a design: add_purchased_item, edit_purchased_item,
// remove_purchased_item and the purchased_items query (mitcad#2913).
mod purchased_items;
// Casework: a cabinet, a box or a drawer of panels joined by Wood Joints,
// add_casework (mitcad#2604).
mod casework;
// The kerf_cuts query: a Kerf Cuts feature's layout (mitcad/Mitcad#964).
mod kerf_cuts;
// The sketch_curve_ends query: a sketch curve's ends in space, for Blend
// Curve's picks (mitcad#3116).
mod sketch_curve_ends;
// Section hatching per body and bodies left unsectioned on drawing
// sheets (mitcad#3135).
mod drawing_hatches;
// The bodies placed within a distance of one placed body, for the 3D
// view's Show Surrounding Bodies: the surrounding_bodies query
// (mitcad#3114).
mod surrounding;
// The sheet_bend_table query: shipped bend tables and a table's CSV text
// (mitcad#3122).
mod sheet_bend_allowances;
// Check Geometry: what is wrong with bodies' B-rep, the check_geometry
// query (mitcad#3113).
mod check_geometry;
// Where Used of a parameter: the parameter_uses query (mitcad#3112).
mod parameter_uses;
// A simulation study's report as HTML: the simulation_report query and
// solve_simulation_study's report file (mitcad#3352).
mod simulation_report;
// A bend table on a Flat Pattern view, in the bends' order (mitcad#3124).
mod drawing_bend_table;
// The design's decimals of masses, areas and volumes: set_physical_decimals
// and the physical_decimals query (mitcad#3189).
mod physical_decimals;
// A Reference Faces' or Reference Edges' link to its sources:
// detach_reference and link_reference (mitcad#3200).
mod reference_links;
// Every parameter's references with their model paths: the
// parameter_locations query (mitcad#3255).
mod parameter_locations;
// What a Material pick on a component or bodies would change: the
// material_targets query (mitcad#3365).
mod material_targets;
// Lines and arcs drawn in a view that follow their snaps, and hatches of
// a view's closed areas (mitcad#3323).
mod drawing_view_sketch;
// Property forms: save_property_form, remove_property_form,
// apply_property_form, import_property_forms and the property_forms and
// property_form queries (mitcad#3247).
mod property_forms;
// How the design shows lengths: set_length_display (mitcad#3252).
mod length_display;
// Export Drawing Pack: what a design offers a pack, its items written by
// their single exports' commands, and the files' names (mitcad#3493).
mod pack;
pub use pack::{export_pack_items, file_name_part, pack_file_names, pack_items};
// The Timeline features that insert, move or join what is picked in the
// 3D view: the placement_features query (mitcad#3536).
mod placement_features;
// Save as Single Body: the save_as_single_body command and query
// (mitcad#3421).
mod single_body;
// Base views out of date with what they stand for: the drawing query's
// out_of_date and missing, and review marks in exports (mitcad#3649).
mod drawing_review;

// An assembly's datums and patterns of components: release_pattern_copy
// and freeze_datum (mitcad#3657).
mod assembly_policy;
// Linked drawing views: a view of a linked design's drawing on a sheet,
// the add_linked_drawing_view command and the linked_drawing_views query
// (mitcad#3661).
mod drawing_linked;
// Assembly Pose: set_assembly_pose, pose_occurrence, reset_assembly_pose
// and pose_by_move (mitcad#3494); a drag's pose_occurrences, undo_pose and
// redo_pose (mitcad#7378).
mod assembly_poses;
// Convert to Curve: a sketch path replaced by one smooth spline, refused
// when a later feature uses it (mitcad#3633).
mod sketch_convert_curve;
// Positions of an assembly: capture_position and the others, and the
// assembly_positions query (mitcad#3395).
mod assembly_positions;
// Discard History: the discard_history command and query (mitcad#3720).
mod discard_history;
// A local section's depth measured to an edge, an axis or a hole's centre
// picked on a view across it (mitcad#3854).
mod drawing_local_depth;
// The faces of a shaded view cut along a local section's boundary
// (mitcad#7142).
mod drawing_local_shading;
// Clone Body: the clone_body command and the body_timeline query
// (mitcad#3834).
mod body_clone;
// The texture sets fetched for library appearances: embed_library_texture
// (mitcad#4092).
mod library_textures;
// Copy and Paste of bodies between designs: the copy_bodies query and the
// paste_bodies command (mitcad#4094).
mod body_paste;
// The Sketch tab's Blend Curve from a model edge, named or open, projected
// into the sketch first (mitcad#4138).
mod sketch_blend_edges;
// Thread libraries of one's own (mitcad#4520).
mod thread_library;

// Where a sketch of a component placed several times was made: the
// set_sketch_place command (mitcad#4478).
mod sketch_places;
// Where a Break's sides snap: its parent's band sides and the grid
// (mitcad#4712).
mod drawing_break_snap;
// Project Sketch Again: its result as sketch.project_sketch_again gives it
// (mitcad#4678).
mod sketch_again;
// Move to User Parameters of any model parameter: move_to_user_parameters
// (mitcad#4788).
mod parameter_moves;
// Holes clicked on one face with their placement sketch: add_feature's
// placement_sketch (mitcad#4777).
mod hole_sketch;
// A project's design policy in an open design: set_project_policy and the
// project_policy query (mitcad#4973).
mod project_policy;
// Optimize Design: unused_resources and remove_unused_resources
// (mitcad#5143).
mod unused_resources;
// Hidden and tangent edges per body in drawing views: the command
// edit_drawing_body_edges (mitcad#5158).
mod drawing_body_edges;
// Movement levels of components: set_movement_level and the
// movement_level query (mitcad#5279).
mod movement_levels;
// Move to origin of an import: import_file's to_origin (mitcad#5435).
mod import_to_origin;
// Simplify Spline: sketch.simplify_spline (mitcad#5550).
mod sketch_simplify_spline;
// Tables' formats kept in a sheet's template: save_drawing_table_format and
// apply_drawing_table_format (mitcad#5676).
mod drawing_table_formats;
// 2D drafting in a drawing's spaces: drafting_add, drafting_modify,
// drafting_erase, drafting_pick, drafting_query (mitcad#4734).
mod drafting;
// The drafting command line on a drawing's spaces: drafting_command_line,
// drafting_aliases, drafting_commands (mitcad#4735).
mod drafting_line;
// A DXF file's 2D content as a drawing: drafting_import_dxf (mitcad#4736).
mod drafting_dxf;
// Snaps, tracking, polar and ortho in a drawing's spaces: drafting_snap,
// drafting_snap_settings (mitcad#4738).
mod drafting_snap;
// Layers, line types, line weights, colors and the Properties palette of
// 2D drafting: the drafting_*layer* commands, drafting_set_properties,
// drafting_match_properties, drafting_layers, drafting_properties
// (mitcad#4743).
mod drafting_layers;
// The drafting view's tiles by chunk token: drafting_view (mitcad#4737).
mod drafting_view;
// Selection and grips in a drawing's spaces: drafting_select,
// drafting_selection (mitcad#4739).
mod drafting_select;
// Text styles of 2D drafting: drafting_add_text_style,
// drafting_edit_text_style, drafting_text_styles (mitcad#4744).
mod drafting_text;
// Blocks of 2D drafting: drafting_define_block, drafting_insert_block,
// drafting_set_attributes, drafting_explode, drafting_edit_block,
// drafting_close_block, drafting_blocks (mitcad#4747).
mod drafting_blocks;
// The drafting clipboard: drafting_copy, drafting_paste (mitcad#4750).
mod drafting_clip;
// Annotation scaling of 2D drafting: drafting_annotation_scale,
// drafting_scale_list, drafting_object_scales, drafting_scales
// (mitcad#4901).
mod drafting_annotation;
// Shape fonts of 2D drafting and their substitution: drafting_font_setup,
// drafting_fonts (mitcad#4903).
mod drafting_fonts;
// Plotting of 2D drafting: drafting_page_setup, drafting_plot_style_table,
// drafting_plot_setup, and the sheets' plots of Export Drawing (mitcad#4749).
mod drafting_plot;
// A dimension style's own variables in 2D drafting: drafting_edit_dim_style,
// drafting_dim_styles (mitcad#5031).
mod drafting_dim_styles;
// A `.dwg` drawing's 2D content as a drawing: drafting_import_dwg
// (mitcad#4752).
mod drafting_dwg;

// Optional constraints of 2D drafting: drafting_add_constraint,
// drafting_edit_constraint, drafting_delete_constraints,
// drafting_convert_dimensions, drafting_constraints (mitcad#4753).
mod drafting_constraints;
// Sketch interop of 2D drafting: drafting_from_sketch, drafting_to_sketch,
// drafting_clip_outline (mitcad#4754).
mod drafting_sketch;
// Dynamic blocks and external references of 2D drafting:
// drafting_attach_xref, drafting_reload_xref, drafting_bind_xref,
// drafting_detach_xref, drafting_xrefs, drafting_dynamic_blocks
// (mitcad#4755).
mod drafting_xref;
// Purge, Audit and Overkill of 2D drafting: drafting_purge, drafting_audit,
// drafting_overkill, drafting_purgeable (mitcad#4757).
mod drafting_purge;
// A dynamic block reference's values of 2D drafting:
// drafting_set_dynamic_value (mitcad#5191).
mod drafting_dynamic;
// Regions of 2D drafting: drafting_boundary, drafting_region,
// drafting_region_boolean (mitcad#5218).
mod drafting_region;

// Raster images and PDF underlays of 2D drafting: drafting_attach_image,
// drafting_attach_pdf, drafting_clip_image, drafting_adjust_image,
// drafting_underlay_layer, drafting_detach_image, drafting_image_settings,
// drafting_images (mitcad#5219).
mod drafting_images;

// Edit Spline of 2D drafting: drafting_edit_spline (mitcad#5220).
mod drafting_spline;

// Edit Polyline of 2D drafting: drafting_edit_polyline (mitcad#5221).
mod drafting_pedit;

// A multiline text as the in-place editor shows and gives it back
// (mitcad#5222).
mod drafting_mtext;

// External references clipped, opened and edited in place in 2D drafting:
// drafting_clip_xref, drafting_set_clip_frame, drafting_edit_xref,
// drafting_close_xref_edit, drafting_xref_file (mitcad#5215).
mod drafting_xref_edit;

// Named views of 2D drafting: drafting_named_view, drafting_named_views
// (mitcad#5226).
mod drafting_views;

// Live previews of the running drafting command: drafting_preview
// (mitcad#5542).
mod drafting_preview;

// The model space put on a sheet: drafting_add_viewport,
// drafting_edit_viewport, drafting_viewport_fit, drafting_extents
// (mitcad#5584).
mod drafting_viewports;
// Display States and View › Show's finer kinds: add_display_state and the
// others, the display_states query (mitcad#5530).
mod display_states;
// Insert DXF's one sketch per layer: sketch.import_dxf_layers
// (mitcad#5748).
mod sketch_dxf_layers;
// Dependencies of a design object both ways and the impact of a change:
// the dependencies query (mitcad#5752).
mod dependencies;
// Appearances that follow a feature's faces: set_feature_appearance and the
// feature_faces query (mitcad#5754).
mod feature_appearances;
// A sketch's curves alone, for the Browser: the sketch_curves query
// (mitcad#5714).
mod sketch_curves;
// Sketch repair for imported outlines: sketch.join_open_ends,
// sketch.close_with_line, sketch.remove_duplicates, sketch.merge_regions,
// sketch.fit_lines_and_arcs, sketch.check, sketch.clean_up (mitcad#5835).
mod sketch_repair;
// Which regions of a sketch the features after it use (mitcad#6467).
mod sketch_region_uses;
// Notes on a sketch's curve or point: their picks resolved where the
// sketch solves them (mitcad#5780).
mod annotation_sketch_picks;
// A sketch's curve or point measured by the measure query (mitcad#6968).
mod measure_sketch_picks;
// A new drawing view's preview while it is placed: the drawing_view_preview
// query (mitcad#5931).
mod drawing_view_preview;
// Recognize Threads: the recognize_threads query and the convert_threads
// command (mitcad#5749).
mod thread_recognition;
// The eye of an occurrence's Origin folder: the
// set_occurrence_origin_visible command (mitcad#6001).
mod occurrence_origins;
// Design Instructions for AI assistants: set_design_instructions and the
// design_instructions query (mitcad#5776).
mod design_instructions;
// Where a sketch lies, without its geometry: the sketch_plane_def query
// (mitcad#5910).
mod sketch_plane_def;
// Insert Sheet Parts: sheet.insert_source, sheet.parts_from_sketch and the
// sheet_source_info query (mitcad#5795).
mod sheet_parts;
// Parametric sketches under a drawing view: add_drawing_sketch,
// edit_drawing_sketch, delete_drawing_sketch and the drawing_sketch query
// (mitcad#5811).
mod drawing_sketches;
// Print Appearance, the relief of the appearances' height images in the 3D
// print: set_print_appearance and the print_appearance query (mitcad#6169).
mod print_appearances;
// The design's file name, the computed File name: set_file_name
// (mitcad#6006).
mod file_names;
// Leaders and offsets between a sheet's views: add_drawing_link and the
// others, the drawing_links and drafting_viewport_snap queries
// (mitcad#5816), and the drawing_link_distance query (mitcad#6174).
mod view_links;
// Mass property overrides: override_mass_properties,
// restore_mass_properties and the queries mass_overrides (mitcad#5822) and
// check_mass_properties (mitcad#6172).
mod mass_overrides;
// Asking before keeping a change that moves components off assembly
// constraints: set_constraint_questions, break_constraints and the
// constraint_question query (mitcad#5818).
mod constraint_questions;
// Quick Select's dialog: the drafting_quick_select_choices query
// (mitcad#5453).
mod drafting_qselect_choices;
// The editing overlays of an open drawing sketch: the drawing_sketch
// query's marks and free curves (mitcad#5832).
mod drawing_sketch_marks;
// The design sketch's sketch.* commands and sketch query on a drawing
// sketch (mitcad#5837).
mod drawing_sketch_editor;
// Bodies packed for a manufacturing service's online quote:
// export_quote_package (mitcad#2043).
mod quote_package;
// Surface Type Analysis: faces by the type of their surface, the
// surface_type_analysis query (mitcad#5960).
mod surface_types;
// A supplier's order list: the order_list query, and the parts_list
// query's order_parts (mitcad#6166).
mod order_list;
// The commands it takes, for their JSON Schemas (mitcad#6233).
pub use drawing_sketch_editor::TAKEN as DRAWING_SKETCH_COMMANDS;
// My Part Numbers, the user's own list of suppliers' part numbers:
// import_my_part_numbers, remove_my_part_numbers and the my_part_numbers
// query (mitcad#6168).
mod part_numbers;
// A drawing sketch in a view with breaks: its curves cut and hit as the
// sheet draws them (mitcad#6318).
mod drawing_sketch_breaks;
// Bodies and components a drawing's view alone hides: edit_drawing_view's
// hide_placements and show_placements, and the drawing_body_at query
// (mitcad#6258).
mod drawing_hidden_bodies;
// The single edges a drawing's view leaves out, listed by the drawing query
// (mitcad#6952).
mod drawing_hidden_edges;
// Print Strength studies: the simulation_print query and the printed part
// of the results' summary (mitcad#5986).
mod simulation_printed;
// Propeller studies: the simulation_blade query, their results, field,
// solve and report (mitcad#6074).
mod simulation_propeller;
// Airflow studies: their estimate, results, field, streamlines, vortices
// and report (mitcad#6076).
mod simulation_airflow;
// Cooling studies: their estimate, results, field, coefficients and report
// (mitcad#6431).
mod simulation_cooling;
// Pump studies: the simulation_impeller query, their results, solve and
// report (mitcad#6075).
mod simulation_pump;
// Aerodynamics studies: the simulation_surfaces and simulation_air_forces
// queries, their results, field, solve and report (mitcad#6073).
mod simulation_aerodynamics;
// Test flights of a study's aircraft: the simulation_flight and
// simulation_flight_modes queries (mitcad#6077).
mod simulation_flight;
// Flow studies: the design's parameters they list, kept results compared,
// Use These Values and a parameter's range (mitcad#6123).
mod simulation_kept;
// Loudspeaker studies: the loudspeaker_box, loudspeaker_crossover,
// loudspeaker_estimate and loudspeaker_picture queries, their results, solve
// and report, and the commands of their box and crossover (mitcad#7998).
mod simulation_loudspeaker;
// Thermal studies over time: a chosen time's temperatures, the time to
// reach one, the whole time's extremes and the probes' curves
// (mitcad#6152).
mod simulation_transient;
// Fatigue studies: the simulation_fatigue_curve and simulation_load_history
// queries, their results, field, solve and report (mitcad#6150).
mod simulation_fatigue;
// Simulation is experimental: said in the answers of a solve and of the
// results' queries, a study's report and its VTK files.
mod simulation_experimental;
// Vibration studies: their results, a picked point's curve, their field and
// report (mitcad#6433).
mod simulation_vibration;
// The Symbol Library: the symbol.* commands and the symbols,
// symbol_picture, symbol_selection, symbol_origin and symbol_import
// queries (mitcad#6225).
mod symbols;
// Where Undo or Redo would leave a drawing's sheet: the drawing_sheet_after
// query (mitcad#6420).
mod drawing_sheet_after;
// The drafted line, arc or circle a click on a model space view picks: the
// drafting_viewport_curve query (mitcad#6831).
mod drafting_viewport_curve;
// A drawing's projected view made a base view and the other way: the
// convert_drawing_view command (mitcad#6966).
mod drawing_convert_view;
// An airfoil's profile fields: the airfoil_profile query (mitcad#6184).
mod airfoil_profile;
// Airfoils of sketches: sketch.airfoil, sketch.edit_airfoil (mitcad#6184).
mod sketch_airfoils;

// Views moved to another sheet of their drawing: move_drawing_views
// (mitcad#6961).
mod drawing_move_views;

// The marks of a sheet's section, detail and auxiliary views on their
// parents, and the zones their labels name (mitcad#6959, mitcad#7114).
mod drawing_view_zones;

// The set_parameter command's work, which the parameter_range query does on
// a copy without a command (mitcad#6633).
mod set_parameter;
// Several parameters set with one rebuild: set_parameters_together
// (mitcad#7909).
mod parameters_together;
// The bend_board query: what a Bend Board feature's bend gives.
mod bend_board;
// A bent board's two shapes: `switch_board` and `board_states`.
mod board_switch;
// A sheet part between its flat pattern and its finished shape: the
// sheet_folding query of Folding (mitcad#6759).
mod sheet_folding;
// The name a feature takes when none is given: the default_feature_name
// query (mitcad#6699).
mod default_feature_name;
// What deleting a selection of features takes and what of it stays: the
// delete_plan query (mitcad#7409).
mod delete_plan;
// Deleting several things at once: the delete_set command and its plan, and
// the design's Build operations (mitcad#7845).
mod delete_set;
// Propellers: the propeller_blade query and the commands of its stations
// (mitcad#7254).
mod propellers;
// Section Analysis worked out without the document, off the UI thread
// (mitcad#438).
pub use analysis::{PreparedClips, PreparedQuery};
// A simulation study's solve prepared on the document's thread, run on any
// thread (mitcad#1335).
pub use simulation::{PreparedSolve, prepare_simulation_solve, take_gpu_fault};
// A test flight prepared on the document's thread, flown on any thread, and
// one flown by hand (mitcad#6077).
pub use simulation_flight::{PreparedFlight, prepare_flight, prepare_simulation_flight};
// A parameter's range prepared on the document's thread, solved on any
// thread (mitcad#6123).
pub use simulation_kept::{PreparedRange, prepare_simulation_range};
// The report's rows of a study's set-up besides its materials, supports and
// loads.
mod simulation_report_setup;
// A study's mesh made and estimated before its solve, and a load case's
// reactions beside its loads (mitcad#6149).
mod simulation_mesh;
mod simulation_reactions;
// What a study's mesh or time steps make less sure in its results, in
// words.
mod simulation_warnings;
// Threaded joints in the interference check (mitcad#6575).
mod thread_joints;
// What simulation_field gives to draw over the results: the elements'
// edges, a grid, the supports and loads (mitcad#6728).
mod simulation_overlays;
pub use simulation_mesh::{
    PreparedMeshEstimate, PreparedMeshing, prepare_simulation_mesh,
    prepare_simulation_mesh_estimate,
};
// What the results' stresses are measured against: each body's strengths,
// the lowest safety factors and the warnings beside them.
mod simulation_safety;
// Rubber: the rubber_fit query, the stretch, the force over the squeeze and
// the report's part of them (mitcad#6434).
mod simulation_rubber;
// Drop studies: their results over time, moments, estimate and report rows
// (mitcad#6432).
mod simulation_drop;
// The settings that go with a body taken off its study: the
// simulation_bodies_off query and the edit's answer (mitcad#7014).
mod simulation_bodies_off;
// Sheet rules kept in libraries (mitcad#6984).
mod sheet_rules_library;
// Whether components can be made by their Manufacturing Methods: the
// manufacturing_check query, and the print checks it shares with
// design_review (mitcad#7292).
mod manufacturing_check;
mod print_checks;
// Accepted overlaps and what a check says of them (mitcad#7242).
mod accepted_overlaps;
// Steel frames' plates, coped ends and welds (mitcad#7286).
mod frame_plates;
// The lightest shape and print (mitcad#6645).
mod simulation_lightest;
// A wing's sections edited, and its numbers and lines (mitcad#7196).
mod wings;
// A Wing Structure's ribs, spars and findings, and the wings left out for
// their structures (mitcad#7196).
mod wing_structures;
// The parts of a wing for the workshop: the list, the files and the nests
// (mitcad#7785).
mod wing_production;
// Two Wing Structures side by side (mitcad#7785).
mod wing_comparison;
// The annotations in STEP AP242 files (mitcad#7236), and as pictures.
mod annotation_pictures;
mod step_annotations;
// Interference over a motion: the interference query with a motion, and the
// motion_pose query (mitcad#7238).
mod interference_motion;
// Flow data of components: set_flow_data, edit_flow_data, remove_flow_data
// and the flow_data query (mitcad#7193).
mod flow_data;
// Piping components joined end by end (mitcad#7161).
mod piping;
// Tolerance stacks: a gap by its chain of dimensions (mitcad#7237).
mod tolerance_stack;
// A 3D sketch's flat profiles out of its sketch plane (mitcad#7383).
mod spatial_profiles;
// One step of an explode view on a drawing view, and the drawing made of
// them as assembly instructions (mitcad#7285).
mod assembly_instructions;
mod drawing_explode_step;
// A sheet's own items for the Drawings card's rows (mitcad#7451).
mod drawing_sheet_rows;
// What New Bodies and New Components made of each area, in the answers
// (mitcad#7513).
mod made_areas;
// Convert Solids to Sheet Parts: detect_sheet_parts and
// convert_sheet_parts.
mod plates;
// The unfinished features refused while the program hides them (mitcad#7998).
pub mod unfinished;
// Loudspeaker drivers' data of components (mitcad#7998).
mod driver_data;
// The public api traits (mitcad#777).
pub use analysis::AnalysisApi;
pub use drawing::DrawingApi;
pub use exchange::UrdfExportApi;
pub use report::ReportApi;
pub use script::ScriptApi;
// The plate moves a script's commands report (mitcad#1595).
pub use script::script_notes;
pub use sketch::SketchApi;

/// The document's api methods are extension traits (mitcad#777), so that
/// the api can live in a crate above the model: import the public ones
/// (`use mitcad_model_api::prelude::*`) to call `command`, `query`,
/// `preview` and the others on a [`Document`](mitcad_model::Document).
pub mod prelude {
    pub use super::DocumentApi;
    // The drawing views projected before (mitcad#777: the drawing crate's).
    pub(crate) use super::DocumentCrateOps;
    pub(crate) use super::DocumentLocal;
    pub(crate) use super::DocumentOps;
    pub use super::analysis::AnalysisApi;
    pub(crate) use super::analysis::AnalysisOps;
    pub(crate) use super::annotations::AnnotationsOps;
    pub(crate) use super::bearings::BearingsCrateOps;
    pub(crate) use super::bearings::BearingsOps;
    pub(crate) use super::build::BuildCrateOps;
    pub(crate) use super::cache::CacheOps;
    pub(crate) use super::components::ComponentsCrateOps;
    pub(crate) use super::configurations::ConfigurationsOps;
    pub(crate) use super::dispatch::DispatchOps;
    pub use super::drawing::DrawingApi;
    pub(crate) use super::drawing::DrawingOps;
    pub(crate) use super::drawing_annotations::DrawingAnnotationsOps;
    pub(crate) use super::drawing_spacing::DrawingSpacingOps;
    pub(crate) use super::drawing_tables::DrawingTablesOps;
    pub(crate) use super::drawing_templates::DrawingTemplatesOps;
    pub(crate) use super::drawings::DrawingsOps;
    pub(crate) use super::drives::DrivesOps;
    pub(crate) use super::evaluate::EvaluateOps;
    pub(crate) use super::exchange::ExchangeOps;
    pub(crate) use super::face_lists::FaceListsOps;
    pub(crate) use super::formula_help::FormulaHelpOps;
    pub(crate) use super::gears::GearsOps;
    pub(crate) use super::image_references::ImageReferencesCrateOps;
    pub(crate) use super::image_references::ImageReferencesOps;
    pub(crate) use super::joints::JointsCrateOps;
    pub(crate) use super::libraries::LibrariesCrateOps;
    pub(crate) use super::limits::LimitsOps;
    pub(crate) use super::materials::MaterialsCrateOps;
    pub(crate) use super::materials::MaterialsOps;
    pub(crate) use super::measurements::MeasurementsOps;
    pub(crate) use super::motion::MotionCrateOps;
    pub(crate) use super::mounts::MountsCrateOps;
    pub(crate) use super::move_features::MoveFeaturesCrateOps;
    pub(crate) use super::parameters_csv::ParametersCsvOps;
    pub(crate) use super::policy::PolicyCrateOps;
    pub(crate) use super::print::PrintOps;
    // Draft Analysis (mitcad#2166).
    pub(crate) use super::print::DraftOps;
    // Minimum Radius (mitcad#2518).
    pub(crate) use super::print::MinRadiusOps;
    // Thickness Analysis (mitcad#2639).
    pub(crate) use super::print::ThicknessOps;
    pub(crate) use super::print_profiles::PrintProfilesCrateOps;
    pub(crate) use super::print_profiles::PrintProfilesOps;
    pub(crate) use super::properties::PropertiesCrateOps;
    pub(crate) use super::pulleys::PulleysCrateOps;
    pub(crate) use super::pulleys::PulleysOps;
    pub(crate) use super::purge_volumes::PurgeVolumesCrateOps;
    pub(crate) use super::purge_volumes::PurgeVolumesOps;
    pub(crate) use super::reorient::ReorientCrateOps;
    pub use super::report::ReportApi;
    pub use super::script::ScriptApi;
    pub(crate) use super::seats::SeatsOps;
    pub use super::sketch::SketchApi;
    pub(crate) use super::sketch::SketchOps;
    pub(crate) use super::tangent_chains::TangentChainsOps;
    pub(crate) use super::two_sides::TwoSidesOps;
    pub(crate) use mitcad_model_drawing::DrawingCache;
    // Copy, Cut and Paste of sketch geometry (mitcad#788).
    pub(crate) use super::sketch_clipboard::SketchClipboardOps;
    // Tables of data that expressions look values up in (mitcad#667).
    pub(crate) use super::tables::TablesOps;
    // A table as CSV (mitcad#804).
    pub(crate) use super::tables_csv::TablesCsvOps;
    // Cut sheets (mitcad#853).
    pub(crate) use super::cut_sheets::CutSheetsOps;
    // Hole callouts on the model (mitcad#902).
    pub(crate) use super::hole_callouts::HoleCalloutsOps;
    // A configuration table's rows as CSV (mitcad#1044).
    pub(crate) use super::configuration_rows_csv::ConfigurationRowsCsvOps;
    // Material and process notes on the model (mitcad#1049).
    pub(crate) use super::body_notes::BodyNotesOps;
    // The Center of Mass marker (mitcad#1094).
    pub(crate) use super::center_of_mass::CenterOfMassOps;
    // The design's summary and statistics (mitcad#1088).
    pub(crate) use super::design_properties::DesignPropertiesOps;
    // Comments pinned to the model (mitcad#1119).
    pub(crate) use super::comments::CommentsOps;
    // Print plates (mitcad#1050).
    pub(crate) use super::print_plates::PrintPlatesCrateOps;
    pub(crate) use super::print_plates::PrintPlatesOps;
    // Line styles in drawing views (mitcad#1546).
    pub(crate) use super::drawing_lines::DrawingLinesOps;
    // 3D sketches (mitcad#1522).
    pub(crate) use super::sketch3d::Sketch3dOps;
    // Convert to Features (mitcad#1815).
    pub(crate) use super::convert_derived::ConvertDerivedOps;
    // Press Pull continued (mitcad#1850).
    pub(crate) use super::press_pull::PressPullOps;
    // Mesh tools for reverse engineering (mitcad#1871).
    pub(crate) use super::mesh_tools::MeshToolsOps;
    // Flat Pattern views on drawings (mitcad#2280).
    pub(crate) use super::drawing_flat::DrawingFlatOps;
    // Weld symbols proposed from BUILD's joints (mitcad#2350).
    pub(crate) use super::drawing_welds::DrawingWeldsOps;
    // Surface quality analyses (mitcad#2517).
    pub(crate) use super::surface_quality::SurfaceOps;
    // Accessibility Analysis (mitcad#2638).
    pub(crate) use super::accessibility::AccessibilityOps;
    // Section hatching per body (mitcad#3135).
    pub(crate) use super::drawing_hatches::DrawingHatchesOps;
    // A bend table on a Flat Pattern view (mitcad#3124).
    pub(crate) use super::drawing_bend_table::DrawingBendTableOps;
    // Symmetry Check (mitcad#3867).
    pub(crate) use super::print::SymmetryOps;
    // A Flat Pattern view seen from its other side (mitcad#4781).
    pub(crate) use super::drawing_annotations::FlatFlipOps;
    // A hole's placement sketch (mitcad#4777).
    pub(crate) use super::hole_sketch::HoleSketchOps;
    // Hidden and tangent edges per body in drawing views (mitcad#5158).
    pub(crate) use super::drawing_body_edges::DrawingBodyEdgesOps;
    // Tables' formats kept in a sheet's template (mitcad#5676).
    pub(crate) use super::drawing_table_formats::DrawingTableFormatsOps;
    // Parametric sketches under a drawing view (mitcad#5811).
    pub(crate) use super::drawing_sketches::DrawingSketchesOps;
    // The design sketch's commands on a drawing sketch (mitcad#5837).
    pub(crate) use super::drawing_sketch_editor::DrawingSketchEditorOps;
    // Surface Type Analysis (mitcad#5960).
    pub(crate) use super::surface_types::SurfaceTypeOps;
    // Bodies and components a drawing's view alone hides (mitcad#6258).
    pub(crate) use super::drawing_hidden_bodies::DrawingHiddenBodiesOps;
    pub(crate) use super::set_parameter::SetParameterOps;
    // The stages of a sheet part's folding (mitcad#6759).
    pub(crate) use super::sheet_folding::SheetFoldingOps;
    // Manufacturing Check (mitcad#7292).
    pub(crate) use super::manufacturing_check::ManufacturingOps;
}

use mitcad_model_cam::prelude::*;
use std::fmt;

use serde::Deserialize;
use serde_json::{Value, json};

use self::dispatch::named_enum;
use self::piping::PipingApi;
use self::prelude::*;
use self::wing_structures::WingStructuresOps;
use mitcad_model::expr::{DEFAULT_DECIMALS, Unit, value_to_expression};
use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::internal::document::remark_notices;
use mitcad_model::internal::document::{
    feature_level, feature_notices, feature_notices_placed, noted_status,
};
use mitcad_model::kernel::Kernel;
use mitcad_model::notice::{self, NoticeLevel};
use mitcad_model::profile::{ProfileRegion, SketchFrame};
use mitcad_model::{AnalysisDef, Document, FeatureStatus, ModelError, NamedView, PreviewReport};

/// A rejected command or query; the document is unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError(pub String);

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ApiError {}

impl From<ModelError> for ApiError {
    fn from(error: ModelError) -> Self {
        match error {
            // In plain words for a person, its own message (a template the
            // application translates), the id for agents (mitcad#1612).
            ModelError::NoSuchFeature(_) => Self(
                mitcad_model::notice::FeatureError::new("a feature does not exist")
                    .with_detail(error.to_string())
                    .text(),
            ),
            // An expression refused, in words without the parser's offset
            // (mitcad#2181); parameter_refusal adds the near miss.
            ModelError::Parameter(mitcad_model::ParameterError::Table(ref table)) => {
                match table.message(None) {
                    Some(words) => Self(words_with_detail(words, error.to_string())),
                    None => Self(error.to_string()),
                }
            }
            error => Self(error.to_string()),
        }
    }
}

/// A refusal of a parameter command (mitcad#2181): an expression refused
/// in words a person reads, with the near miss of an unknown name among
/// `parameters` ("Did you mean table_length?"), and the model's own text
/// (with the parser's byte offset) as the agents' detail; any other
/// refusal as [`ApiError::from`] gives it.
fn parameter_refusal(
    parameters: &mitcad_model::expr::ParameterTable,
    error: ModelError,
) -> ApiError {
    if let ModelError::Parameter(mitcad_model::ParameterError::Table(table)) = &error
        && let Some(words) = parameters.refusal_message(table)
    {
        return ApiError(words_with_detail(words, error.to_string()));
    }
    ApiError::from(error)
}

/// What a unit change of `name` that keeps its number (mitcad#3183: its
/// expression rewritten to `expression`, bare, in `unit`) would move: the
/// first other parameter whose value would change, in words ("rim would
/// change from 0.047244 in to 0.23937 in"). A bare number in a formula is
/// read in the formula's own unit, so `gap + 1 mm` in inches would grow.
/// Every feature reads its values through parameters, so the same values
/// keep every feature as it is. `None` when nothing moves, or when the
/// change is refused anyway (the command then says why).
fn kept_number_moves(
    table: &mitcad_model::expr::ParameterTable,
    name: &str,
    expression: &str,
    unit: Unit,
) -> Option<String> {
    let id = table.find(name)?;
    let mut after = table.clone();
    after.update(id, expression, unit).ok()?;
    table.iter().find_map(|(other, before)| {
        let now = after.get(other)?;
        let (a, b) = (before.value(), now.value());
        let close = (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0);
        (other != id && !close).then(|| {
            format!(
                "{} would change from {} to {}",
                before.name(),
                before.formatted_value(DEFAULT_DECIMALS),
                now.formatted_value(DEFAULT_DECIMALS)
            )
        })
    })
}

/// `message`, what a person reads, with the agents' `detail` in its
/// `[placed: …]` line (mitcad#1612). Made without the id check of
/// `FeatureError::new`: the names in it are the user's own parameter
/// names, which may look like a sketch's ids (`p1`, `c2`).
fn words_with_detail(message: String, detail: String) -> String {
    notice::FeatureError {
        message,
        places: Vec::new(),
        detail,
    }
    .text()
}

/// Whether a feature to add or edit takes a display size (mitcad#4634):
/// only a construction plane or axis, at a size the model keeps
/// (`Document::check_display_size_value`). None always does.
fn check_new_display_size<K: Kernel>(
    doc: &Document<K>,
    def: &FeatureDef<ValueInput>,
    size: Option<f64>,
) -> Result<(), ApiError> {
    let Some(size) = size else {
        return Ok(());
    };
    let what = match def {
        FeatureDef::ConstructionPlane(_) => "the plane",
        FeatureDef::ConstructionAxis(_) => "the axis",
        _ => {
            return Err(ApiError(
                "only construction planes and axes have a display size".to_owned(),
            ));
        }
    };
    doc.check_display_size_value(what, Some(size))?;
    Ok(())
}

/// A feature just added keeps its display size (mitcad#4634) in the undo
/// step that added it: the steps after `depth` merged under the add's
/// label.
fn keep_display_size<K: Kernel>(
    doc: &mut Document<K>,
    depth: usize,
    uid: FeatureUid,
    size: Option<f64>,
) -> Result<(), ApiError> {
    if size.is_none() {
        return Ok(());
    }
    keep_edited_display_size(doc, depth, uid, size)
}

/// A feature just added or edited takes its display size (mitcad#4634;
/// None clears it) in the same undo step: the add's or edit's label, or the
/// resize's alone when the definition stayed as it was.
fn keep_edited_display_size<K: Kernel>(
    doc: &mut Document<K>,
    depth: usize,
    uid: FeatureUid,
    size: Option<f64>,
) -> Result<(), ApiError> {
    let label = (doc.undo_depth() > depth)
        .then(|| doc.undo_label().map(str::to_owned))
        .flatten();
    doc.set_datum_display_size(uid, size)?;
    if let Some(label) = label
        && doc.undo_depth() > depth + 1
    {
        doc.merge_undo(depth, &label);
    }
    Ok(())
}

/// Keeps a display size given as `null` (Some(None): none, drawn fitted)
/// apart from one left out (None: as it is), for `edit_feature`'s and a
/// preview's `display_size` (mitcad#4634).
fn present_size<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<f64>>, D::Error> {
    Option::<f64>::deserialize(d).map(Some)
}

fn parse<T: for<'de> Deserialize<'de>>(value: Value, what: &str) -> Result<T, ApiError> {
    serde_json::from_value(value).map_err(|e| ApiError(format!("invalid {what}: {e}")))
}

fn read_json(json: &str) -> Result<Value, ApiError> {
    serde_json::from_str(json).map_err(|e| ApiError(format!("not valid JSON: {e}")))
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    enum Command {
        "begin_command" => BeginCheckpoint,
        "restore_command" => RestoreCheckpoint {
            token: String,
        },
        "discard_command" => DiscardCheckpoint {
            token: String,
        },
        "add_feature" => AddFeature {
            def: FeatureDef<ValueInput>,
            #[serde(default)]
            name: Option<String>,
            /// The component (uid or name); the active one when left out.
            #[serde(default)]
            component: Option<String>,
            /// Inserted just after this feature instead of at the marker
            /// (mitcad#403).
            #[serde(default)]
            after: Option<FeatureUid>,
            /// Inserted at this timeline position (the number of features
            /// before it) instead of at the marker (mitcad#403).
            #[serde(default)]
            index: Option<usize>,
            /// A thread whose faces do not fit it gets them fitted, in the
            /// same undo step (mitcad#1632: the Thread panel's *Fit the
            /// hole to the thread*).
            #[serde(default)]
            fit_faces: bool,
            /// What that fit does with a named parameter other places use
            /// too (`parameter` or `own`, as `auto_fix`'s `shared`).
            #[serde(default)]
            shared: Option<mitcad_model_commands::SharedChoice>,
            /// The feature's uid instead of the next one: an exported
            /// script's features keep theirs (mitcad#2245).
            #[serde(default)]
            uid: Option<FeatureUid>,
            /// With `uid`: what the feature remembers of the pieces of its
            /// splits (mitcad#408), as the design file keeps it, so that
            /// an exported script's pieces keep their ids (mitcad#2268).
            #[serde(default)]
            pieces: Option<Vec<mitcad_model::features::PieceGroup>>,
            /// A construction plane's or axis's display size, mm, set in
            /// the same undo step (mitcad#4634: the panel's Display Size);
            /// left out or null: drawn fitted to what it is made from.
            #[serde(default)]
            display_size: Option<f64>,
            /// A hole's places on one face of a body, each as its `at`
            /// placement takes one (mitcad#4777, `hole_sketch.rs`): the
            /// hole is added on every point of a placement sketch made of
            /// them first, in the same undo step; the reply gets `sketch`.
            #[serde(default)]
            placement_sketch: Vec<Value>,
            /// A Joint or a Motion Link without a `name` named after its
            /// type (`Revolute1`, `RackPinion1`) instead of Joint<n> or
            /// MotionLink<n> (mitcad#5485); ignored for other features.
            #[serde(default)]
            name_by_kind: bool,
        },
        "edit_feature" => EditFeature {
            uid: FeatureUid,
            def: FeatureDef<ValueInput>,
            /// A construction plane's or axis's display size, mm, set in
            /// the same undo step (mitcad#4634); null clears it, left out
            /// keeps it as it is.
            #[serde(default, deserialize_with = "present_size")]
            display_size: Option<Option<f64>>,
            /// A Joint or a Motion Link whose type the edit changes is
            /// renamed after its new type while its name is automatic, in
            /// the same undo step (mitcad#5485).
            #[serde(default)]
            follow_kind: bool,
            /// The feature's name from now on, set in the same undo step
            /// (mitcad#6699: the panel's name field); left out: it keeps
            /// its own.
            #[serde(default)]
            name: Option<String>,
        },
        "delete_feature" => DeleteFeature {
            uid: FeatureUid,
            #[serde(default)]
            dependents: bool,
        },
        "suppress_feature" => SuppressFeature {
            uid: FeatureUid,
            /// True when left out (and no `expression` is given).
            #[serde(default)]
            suppressed: Option<bool>,
            /// A condition the suppression follows instead (mitcad#800);
            /// "" removes it.
            #[serde(default)]
            expression: Option<String>,
            /// With `suppressed: true`, the active features that use it
            /// are suppressed too, in the same undo step (mitcad#2314).
            #[serde(default)]
            dependents: bool,
        },
        "reorder_feature" => ReorderFeature {
            uid: FeatureUid,
            index: usize,
            /// Of the timeline entries at its new place (mitcad#6671), how
            /// many go before it; all when left out.
            #[serde(default)]
            entries: Option<usize>,
        },
        "rename_feature" => RenameFeature {
            uid: FeatureUid,
            name: String,
        },
        "rename_body" => RenameBody {
            uid: BodyUid,
            #[serde(default)]
            name: String,
            /// A text formula whose value is the name, which follows it
            /// (mitcad#3861), instead of `name`.
            #[serde(default)]
            formula: Option<String>,
        },
        "set_marker" => SetMarker {
            position: usize,
            #[serde(default)]
            temporary: bool,
            /// Edit Sketch's roll-back (mitcad#4952): the results from
            /// before the move stay held until the marker is back.
            #[serde(default)]
            hold_results: bool,
            /// Edit Sketch's roll-back too (mitcad#6125): the occurrences
            /// are shown where they were before the move, until the edit
            /// ends.
            #[serde(default)]
            hold_placements: bool,
            /// Of the timeline entries at `position` (mitcad#6671), how
            /// many are before the marker; left out, all of them, or as many
            /// as before the command that rolled the marker back from there.
            #[serde(default)]
            entries: Option<usize>,
        },
        "add_parameter" => AddParameter {
            name: String,
            #[serde(default)]
            value: Option<ValueInput>,
            #[serde(default)]
            expression: Option<String>,
            #[serde(default)]
            unit: Option<String>,
            #[serde(default)]
            comment: String,
            // Limits (mitcad#665, `limits.rs`).
            #[serde(default, deserialize_with = "limits::present")]
            min: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            max: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            step: Option<Value>,
            #[serde(default)]
            strict: Option<bool>,
            // Allowed values (mitcad#798): a list, null or [] removes it.
            #[serde(default, deserialize_with = "limits::present")]
            values: Option<Value>,
            // Its group (mitcad#2180, `parameter_groups.rs`): a path nested
            // with `/`, made when it does not exist; empty for none.
            #[serde(default)]
            group: String,
            // Its type, published and its form properties (mitcad#2691,
            // `parameter_forms.rs`).
            #[serde(default, rename = "type", deserialize_with = "limits::present")]
            value_type: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            published: Option<Value>,
            #[serde(default)]
            favorite: Option<bool>,
            #[serde(default, deserialize_with = "limits::present")]
            label: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            help: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            widget: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            value_labels: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            value_pictures: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            visible_when: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            formula: Option<Value>,
            // Kept per occurrence of an inserted component (mitcad#2691).
            #[serde(default)]
            per_occurrence: Option<bool>,
        },
        "set_parameter" => SetParameter {
            name: String,
            // A boolean's `true` and `false` are 1 and 0 (mitcad#2691).
            #[serde(default, deserialize_with = "parameter_value")]
            value: Option<ValueInput>,
            #[serde(default)]
            expression: Option<String>,
            #[serde(default)]
            unit: Option<String>,
            #[serde(default)]
            comment: Option<String>,
            /// A favourite (P9: Change Parameters' star): another name of
            /// `published` (mitcad#2691).
            #[serde(default)]
            favorite: Option<bool>,
            // Limits (mitcad#665, `limits.rs`): null or "" removes one.
            #[serde(default, deserialize_with = "limits::present")]
            min: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            max: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            step: Option<Value>,
            #[serde(default)]
            strict: Option<bool>,
            // Allowed values (mitcad#798): a list, null or [] removes it.
            #[serde(default, deserialize_with = "limits::present")]
            values: Option<Value>,
            // Its group (mitcad#2180): a path, "" takes it out of its group.
            #[serde(default)]
            group: Option<String>,
            // Its type, published and its form properties (mitcad#2691,
            // `parameter_forms.rs`): null or "" clears one.
            #[serde(default, rename = "type", deserialize_with = "limits::present")]
            value_type: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            published: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            label: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            help: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            widget: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            value_labels: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            value_pictures: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            visible_when: Option<Value>,
            #[serde(default, deserialize_with = "limits::present")]
            formula: Option<Value>,
            // The formula back as the expression.
            #[serde(default)]
            reset: bool,
            // Kept per occurrence of an inserted component (mitcad#2691).
            #[serde(default)]
            per_occurrence: Option<bool>,
        },
        "set_units" => SetUnits {
            length: String,
            // The decimal places of sketch lengths by length unit, 0 to 12
            // each (mitcad#3401), set in the same undo step.
            #[serde(default)]
            sketch_length_decimals: Option<std::collections::BTreeMap<String, u8>>,
            // Decimal sketch lengths without trailing zeros, the places of
            // sketch angles (0 to 12) and whether angles drop their
            // trailing zeros (mitcad#3618), in the same undo step.
            #[serde(default)]
            sketch_length_trim: Option<bool>,
            #[serde(default)]
            sketch_angle_decimals: Option<u8>,
            #[serde(default)]
            sketch_angle_trim: Option<bool>,
        },
        "rename_parameter" => RenameParameter {
            name: String,
            new_name: String,
        },
        // The automatic name back (mitcad#1577).
        "remove_parameter_name" => RemoveParameterName {
            name: String,
        },
        "delete_parameter" => DeleteParameter {
            name: String,
        },
        "undo" => Undo {
            /// False: the step taken back is dropped, not kept for Redo
            /// (an action taken back as if it had not been made: the
            /// Browser's eye swipe cancelled with Esc, mitcad#5186).
            #[serde(default)]
            keep_redo: Option<bool>,
        },
        "redo" => Redo,
        "recompute" => Recompute {
            /// Every feature evaluated again from the start, without the
            /// cached or stored results (Recompute All, mitcad#1982).
            #[serde(default)]
            all: bool,
        },
        // Body attributes (F5).
        "set_body_visible" => SetBodyVisible {
            uid: BodyUid,
            #[serde(default)]
            visible: Option<bool>,
            /// A condition the visibility follows instead (mitcad#800);
            /// "" removes it.
            #[serde(default)]
            expression: Option<String>,
        },
        "set_body_material" => SetBodyMaterial {
            uid: BodyUid,
            #[serde(default)]
            material: Option<String>,
            /// `replace` or `keep` the body's appearance; left out: replace
            /// unless it was set by hand (mitcad#640).
            #[serde(default)]
            appearance: Option<String>,
            /// One of the material's appearances for the body (mitcad#1055:
            /// Material ▸ PLA ▸ Black), in the place of `appearance`; one the
            /// design's material does not offer yet joins its list.
            #[serde(default)]
            appearance_id: Option<String>,
            /// `base`, `user` or `project`: the material is that library's
            /// item, copied in (or the design's copy reused) in the same
            /// undo step (mitcad#655).
            #[serde(default)]
            library: Option<String>,
            /// The project's folder, when the design is in one.
            #[serde(default)]
            project: Option<String>,
            /// An expression the material follows instead (mitcad#800);
            /// "" removes it.
            #[serde(default)]
            expression: Option<String>,
        },
        "set_body_appearance" => SetBodyAppearance {
            uid: BodyUid,
            #[serde(default)]
            appearance: Option<String>,
            /// An expression the appearance follows instead (mitcad#800);
            /// "" removes it.
            #[serde(default)]
            expression: Option<String>,
        },
        // Appearances of single faces (mitcad#53).
        "set_face_appearance" => SetFaceAppearance {
            uid: BodyUid,
            faces: Vec<String>,
            #[serde(default)]
            appearance: Option<String>,
            /// An expression the faces' appearance follows instead
            /// (mitcad#800); "" removes it.
            #[serde(default)]
            expression: Option<String>,
            /// The faces' filament material (mitcad#5758): a material id,
            /// null for the body's again; left out, each face keeps its
            /// own.
            #[serde(default, deserialize_with = "limits::present")]
            filament_material: Option<Value>,
        },
        "clear_face_appearances" => ClearFaceAppearances {
            uid: BodyUid,
        },
        "import_file" => ImportFile(exchange::ImportFileCommand),
        "export" => Export(exchange::ExportCommand),
        "export_sketch" => ExportSketch(exchange::ExportSketchCommand),
        // Sketch mode (U2): one undo step for an interactive operation made of
        // several commands (a tool's curves and constraints, a drag).
        "merge_undo" => MergeUndo {
            depth: usize,
            label: String,
            /// False leaves the sketch work steps the merged commands
            /// recorded as they are (a whole sketch edit, mitcad#4790);
            /// true or left out makes them one step per sketch
            /// (mitcad#1750).
            #[serde(default)]
            sketch_steps: Option<bool>,
        },
        // Browser and timeline (U3): the light bulb of sketches and
        // construction features.
        "set_feature_visible" => SetFeatureVisible {
            uid: FeatureUid,
            visible: bool,
        },
        // How large a construction plane or axis is drawn (mitcad#1748):
        // mm, or null (left out) for the default size.
        "set_datum_display_size" => SetDatumDisplaySize {
            uid: FeatureUid,
            #[serde(default)]
            size: Option<f64>,
        },
        // A construction plane or axis drawn at a size on the screen
        // (Keep Screen Size, mitcad#4634), or in millimetres again.
        "set_datum_screen_size" => SetDatumScreenSize {
            uid: FeatureUid,
            on: bool,
        },
        // Acknowledged warnings (mitcad#1935): features' warnings marked
        // seen, or shown again (`acknowledged` false).
        "acknowledge_warnings" => AcknowledgeWarnings {
            uids: Vec<FeatureUid>,
            /// True when left out; false shows them again.
            #[serde(default)]
            acknowledged: Option<bool>,
        },
        // Named views (U5).
        "add_named_view" => AddNamedView {
            /// The next free `NamedView<n>` when left out.
            #[serde(default)]
            name: String,
            eye: [f64; 3],
            target: [f64; 3],
            up: [f64; 3],
            #[serde(default)]
            perspective: bool,
            /// Perspective with Orthographic Faces (mitcad#2473).
            #[serde(default)]
            orthographic_faces: bool,
            height: f64,
            /// Replace a view of the same name instead of refusing.
            #[serde(default)]
            replace: bool,
            /// The Display State the view brings with its camera
            /// (mitcad#5530), by name.
            #[serde(default)]
            display_state: Option<String>,
        },
        "delete_named_view" => DeleteNamedView {
            name: String,
        },
        "rename_named_view" => RenameNamedView {
            name: String,
            new_name: String,
        },
        // The Origin folder and Isolate saved in the document (P9).
        "set_origin_visible" => SetOriginVisible {
            visible: bool,
            /// As a new design opens (mitcad#1683): no undo step, no new
            /// revision.
            #[serde(default)]
            opening: bool,
        },
        "set_isolation" => SetIsolation {
            #[serde(default)]
            items: Vec<mitcad_model::Isolated>,
        },
        // The Center of Mass marker under Origin (mitcad#1094,
        // `document/display.rs`).
        "add_center_of_mass" => AddCenterOfMass,
        "set_center_of_mass_visible" => SetCenterOfMassVisible {
            visible: bool,
        },
        "delete_center_of_mass" => DeleteCenterOfMass,
        // View › Show of the whole design (mitcad#1287, `document/display.rs`);
        // its finer kinds and an occurrence with everything below it
        // (mitcad#5530).
        "set_view_show" => SetViewShow {
            #[serde(default)]
            origins: Option<bool>,
            #[serde(default)]
            construction: Option<bool>,
            #[serde(default)]
            sketches: Option<bool>,
            #[serde(default)]
            planes: Option<bool>,
            #[serde(default)]
            axes: Option<bool>,
            #[serde(default)]
            points: Option<bool>,
            #[serde(default)]
            curves: Option<bool>,
            #[serde(default)]
            planar_sketches: Option<bool>,
            #[serde(default)]
            sketches_3d: Option<bool>,
            #[serde(default)]
            surface_bodies: Option<bool>,
            #[serde(default)]
            mesh_bodies: Option<bool>,
            #[serde(default)]
            joints: Option<bool>,
            #[serde(default)]
            annotations: Option<bool>,
            /// An occurrence by its path from the root (`O1/O4`), name or
            /// uid: the kinds there and below it; the whole design when
            /// left out or empty.
            #[serde(default)]
            occurrence: Option<String>,
        },
        // The eye of a component's Bodies, Sketches or Construction folder
        // (mitcad#1771, `document/display.rs`), or of the root's
        // Annotations folder (mitcad#2041): the component by id or name,
        // the root's when left out.
        "set_folder_visible" => SetFolderVisible {
            #[serde(default)]
            component: Option<String>,
            folder: mitcad_model::Folder,
            visible: bool,
        },
        // Show Dimensions of a sketch's row (mitcad#1772,
        // `document/display.rs`): its dimensions drawn outside sketch mode.
        "set_sketch_dimensions_shown" => SetSketchDimensionsShown {
            sketch: FeatureUid,
            shown: bool,
        },
        // The eye of a joint's or an as-built joint's row (mitcad#4351,
        // `document/display.rs`): its frames drawn in the view.
        "set_joint_shown" => SetJointShown {
            joint: FeatureUid,
            shown: bool,
        },
        // A body's or a sketch's row's Selectable (mitcad#3244,
        // `document/selectable.rs`): picked in the view or not, in one
        // occurrence.
        "set_selectable" => SetSelectable {
            #[serde(default)]
            body: Option<BodyUid>,
            #[serde(default)]
            sketch: Option<FeatureUid>,
            #[serde(default)]
            occurrence: String,
            selectable: bool,
        },
        // A body drawn see-through (mitcad#1093).
        "set_body_transparent" => SetBodyTransparent {
            uid: BodyUid,
            transparent: bool,
        },
        // Timeline groups (P9).
        "group_features" => GroupFeatures {
            features: Vec<FeatureUid>,
            #[serde(default)]
            name: Option<String>,
        },
        "ungroup" => Ungroup {
            name: String,
        },
        "rename_group" => RenameGroup {
            name: String,
            new_name: String,
        },
        // The saved state (P8): the design file was written or read.
        "mark_saved" => MarkSaved {
            /// The design was opened, and names of its file went for those
            /// of its linked designs (`update_links`' `names_replaced`,
            /// mitcad#7823): it stays modified.
            #[serde(default)]
            names_replaced: bool,
        },
        // The release of the version history the saved state is
        // (mitcad#3548): null clears it.
        "set_version_release" => SetVersionRelease {
            #[serde(default)]
            release: Option<String>,
        },
        // The caches of computed results (P7d, `cache.rs`).
        "clear_cache" => ClearCache,
        // Analyses kept in the document (mitcad#41, `document/analyses.rs`).
        "add_analysis" => AddAnalysis {
            def: AnalysisDef,
            /// The next free `Section<n>` when left out.
            #[serde(default)]
            name: Option<String>,
        },
        "edit_analysis" => EditAnalysis {
            name: String,
            def: AnalysisDef,
            /// Shows (hiding the others) or hides it; as it was when left out.
            #[serde(default)]
            visible: Option<bool>,
        },
        "set_analysis_visible" => SetAnalysisVisible {
            name: String,
            visible: bool,
        },
        "rename_analysis" => RenameAnalysis {
            name: String,
            new_name: String,
        },
        "delete_analysis" => DeleteAnalysis {
            name: String,
        },
        // A copy of an analysis, right after it (mitcad#7237).
        "duplicate_analysis" => DuplicateAnalysis {
            name: String,
            /// `<name> (2)`, the next free number, when left out.
            #[serde(default)]
            new_name: Option<String>,
        },
        // Appearances kept in the document (mitcad#46, `document/appearances.rs`).
        "create_appearance" => CreateAppearance(mitcad_model::appearance::AppearanceChange),
        "edit_appearance" => EditAppearance(mitcad_model::appearance::AppearanceChange),
        "delete_appearance" => DeleteAppearance {
            id: String,
        },
        // Render settings of the document (mitcad#47).
        "set_render_settings" => SetRenderSettings(mitcad_model::render_settings::RenderSettingsChange),
        "reset_render_settings" => ResetRenderSettings,
        // Lights of the render settings (mitcad#54): the light's fields.
        "add_render_light" => AddRenderLight(serde_json::Map<String, Value>),
        "edit_render_light" => EditRenderLight(serde_json::Map<String, Value>),
        "delete_render_light" => DeleteRenderLight {
            id: String,
        },
        // Shots of the Render workspace (mitcad#2013): the shot's fields.
        "add_render_shot" => AddRenderShot(serde_json::Map<String, Value>),
        "edit_render_shot" => EditRenderShot(serde_json::Map<String, Value>),
        "delete_render_shot" => DeleteRenderShot {
            id: String,
        },
        // Sheet-metal Flat Patterns (mitcad#208, `document/flat_patterns.rs`).
        "set_flat_pattern" => SetFlatPattern {
            body: BodyUid,
            #[serde(default)]
            stationary: Option<mitcad_model::sheet::PanelId>,
            #[serde(default)]
            x_axis: Option<mitcad_model::sheet::flat::FlatXAxis>,
            #[serde(default)]
            reference_side: Option<mitcad_model::sheet::SheetReferenceSide>,
            /// Show the developed solid in place of the body (mitcad#210).
            #[serde(default)]
            shown: Option<bool>,
            /// The face picked as the Fixed Face of a lofted flange's or
            /// a contour roll's sheet (mitcad#5792): the blank lies in the
            /// plane touching it.
            #[serde(default)]
            face: Option<String>,
        },
        "remove_flat_pattern" => RemoveFlatPattern {
            body: BodyUid,
        },
        // The Flat Pattern as a DXF drawing (mitcad#210, `exchange.rs`).
        "export_flat_pattern_dxf" => ExportFlatPatternDxf(exchange::ExportFlatPatternCommand),
        "export_bend_table" => ExportBendTable(exchange::ExportBendTableCommand),
        // Drawings: views with dimensions and a hole table (mitcad#471, `drawing.rs`).
        "export_drawing" => ExportDrawing(drawing::ExportDrawingCommand),
        // A body's print bed face (mitcad#731, `document/print_bed.rs`).
        "set_print_bed_face" => SetPrintBedFace {
            uid: BodyUid,
            /// A face name; null or left out takes it away.
            #[serde(default)]
            face: Option<String>,
        },
        // A sheet-metal flange's profile sketch (mitcad#1648,
        // `document/flange_profile.rs`).
        "sheet_flange_profile" => SheetFlangeProfile {
            def: FeatureDef<ValueInput>,
        },
        // A body's folder in its component's Bodies folder (mitcad#1802).
        "set_body_folder" => SetBodyFolder {
            uid: BodyUid,
            /// The folder's name; null or left out: the Bodies folder itself.
            #[serde(default)]
            folder: Option<String>,
        },
        // Sheet parts by material and process (mitcad#1939,
        // `sheet_process.rs`): a flat pack on a cut sheet, a standard box,
        // a die line.
        "add_flat_pack" => AddFlatPack(Box<sheet_process::AddFlatPackCommand>),
        "add_standard_box" => AddStandardBox(Box<sheet_process::AddStandardBoxCommand>),
        "export_die_line" => ExportDieLine(Box<sheet_process::ExportDieLineCommand>),
        "edit_standard_box" => EditStandardBox(Box<sheet_process::EditStandardBoxCommand>),
        "add_glue_flap" => AddGlueFlap(Box<sheet_process::AddGlueFlapCommand>),
        // What the design file at `path` has that this build does not read,
        // kept with the document as if it had been read from that file:
        // recovered work's file (mitcad#2587).
        "keep_fields_not_read" => KeepFieldsNotRead {
            path: String,
        },
        // A body's print orientation (mitcad#2910, `document/print_bed.rs`):
        // a face that lies on the bed, or a direction down onto it.
        "set_print_orientation" => SetPrintOrientation {
            uid: BodyUid,
            /// A planar face of the body by its topological name.
            #[serde(default)]
            face: Option<String>,
            /// A direction (any length) in the body's own coordinates.
            #[serde(default)]
            down: Option<[f64; 3]>,
        },
        // A bent board switched between flat and bent (`board_switch.rs`).
        "switch_board" => SwitchBoard {
            body: BodyUid,
            to: board_switch::Shape,
        },
        // The order a sheet's bends are made in (mitcad#3124,
        // `document/flat_patterns.rs`): picked bends numbered from `first`,
        // or the automatic order again.
        "set_bend_order" => SetBendOrder {
            body: BodyUid,
            #[serde(default)]
            bends: Vec<mitcad_model::sheet::BendId>,
            #[serde(default)]
            first: Option<usize>,
            #[serde(default)]
            automatic: bool,
        },
        // A body's own grain direction (mitcad#4366,
        // `document/body_grain.rs`): a direction in the body's own
        // coordinates; without `along` it is cleared.
        "set_body_grain" => SetBodyGrain {
            uid: BodyUid,
            #[serde(default)]
            along: Option<[f64; 3]>,
        },
        // Bodies packed for a manufacturing service's online quote: STEP,
        // their drawings and Flat Patterns in one Zip (mitcad#2043,
        // `quote_package.rs`).
        "export_quote_package" => ExportQuotePackage(quote_package::ExportQuotePackageCommand),
        // The parts of a Wing Structure written into a folder, and its flat
        // ones nested (mitcad#7785, `wing_production.rs`).
        "export_wing_production" => ExportWingProduction(wing_production::ExportWingProductionCommand),
        "nest_wing_production" => NestWingProduction(Box<wing_production::NestWingProductionCommand>),
        // A propeller blade's stations (mitcad#7254, `propellers.rs`).
        "add_propeller_station" => AddPropellerStation(propellers::AddStation),
        "edit_propeller_station" => EditPropellerStation(propellers::EditStation),
        "remove_propeller_stations" => RemovePropellerStations(propellers::RemoveStations),
    }
}

/// The error for a value given together with the expression that would
/// replace it (mitcad#800).
fn both(field: &str) -> ApiError {
    ApiError(format!(
        "`{field}` and `expression` are both given: give the value, or the expression it \
         follows"
    ))
}

/// A parameter value in a command: a number (millimetres or radians) or
/// an expression text.
enum Expression {
    Number(f64),
    Text(String),
}

/// The `value` (number or expression) or `expression` of a command.
/// A parameter's `value` in a command: a number, a text, or a boolean's
/// `true` and `false`, written as 1 and 0 (mitcad#2691).
fn parameter_value<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ValueInput>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::Bool(on) => Some(ValueInput::Name(if on { "1" } else { "0" }.to_owned())),
        Value::Null => None,
        other => Some(ValueInput::deserialize(other).map_err(serde::de::Error::custom)?),
    })
}

fn expression_of(
    value: Option<ValueInput>,
    expression: Option<String>,
) -> Result<Expression, ApiError> {
    match (value, expression) {
        (Some(ValueInput::Number(number)), None) => Ok(Expression::Number(number)),
        (Some(ValueInput::Name(text)), None) | (None, Some(text)) => Ok(Expression::Text(text)),
        (Some(_), Some(_)) => Err(ApiError(
            "give either \"value\" or \"expression\", not both".to_owned(),
        )),
        (None, None) => Err(ApiError(
            "\"value\" or \"expression\" is missing".to_owned(),
        )),
    }
}

fn parse_unit(text: &str) -> Result<Unit, ApiError> {
    Unit::parse(text).map_err(|e| ApiError(format!("unit “{text}”: {e}")))
}

/// A command that a preview can evaluate.
#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
enum PreviewCommand {
    AddFeature {
        def: FeatureDef<ValueInput>,
        #[serde(default)]
        name: Option<String>,
        /// Choose the operation of a new extrusion (mitcad#289): the
        /// report gets `auto_operation`.
        #[serde(default)]
        auto_operation: bool,
        /// A thread with its faces fitted to it, as `add_feature` with
        /// `fit_faces` (mitcad#1632); the report gets `fitted`.
        #[serde(default)]
        fit_faces: bool,
        #[serde(default)]
        shared: Option<mitcad_model_commands::SharedChoice>,
        /// The component it goes into, as `add_feature`'s (mitcad#1856: a
        /// joint made in the component that holds its picks); the active
        /// one when left out.
        #[serde(default)]
        component: Option<String>,
        /// Further features added after `def` in the same preview
        /// (mitcad#3829: a fillet on each body of the picks), each as its
        /// own `add_feature`; the report gets `failed_definition`.
        #[serde(default)]
        more: Vec<FeatureDef<ValueInput>>,
        /// A construction plane's or axis's display size, as
        /// `add_feature`'s (mitcad#4634): the report's `datum` `drawn` at
        /// that size; left out or null, fitted.
        #[serde(default)]
        display_size: Option<f64>,
        /// As `add_feature`'s (mitcad#4777), so that the preview takes the
        /// command OK sends: the preview shows `def` as it is, the holes at
        /// the places its own placement gives, and makes no sketch.
        #[serde(default)]
        placement_sketch: Vec<Value>,
        /// As `add_feature`'s (mitcad#5485), so that the preview takes the
        /// command OK sends; a preview's feature keeps its default name.
        #[serde(default, rename = "name_by_kind")]
        _name_by_kind: bool,
        /// Works out what the feature removes from each body it changes
        /// (mitcad#6251): the report gets `removed_material`.
        #[serde(default)]
        removed_material: bool,
    },
    EditFeature {
        uid: FeatureUid,
        /// As `edit_feature`'s (mitcad#4634): null draws it fitted, left
        /// out at the feature's own display size.
        #[serde(default, deserialize_with = "present_size")]
        display_size: Option<Option<f64>>,
        def: FeatureDef<ValueInput>,
        /// Suggest an extrusion operation from the bodies before the edit.
        #[serde(default)]
        auto_operation: bool,
        /// The marker an editor rolled back from (mitcad#1860): the
        /// features right after the edited one that only place occurrences
        /// are computed up to it.
        #[serde(default)]
        through: Option<usize>,
        /// As `edit_feature`'s (mitcad#5485), so that the preview takes the
        /// command OK sends; a preview renames nothing.
        #[serde(default, rename = "follow_kind")]
        _follow_kind: bool,
        /// As `edit_feature`'s (mitcad#6699), likewise.
        #[serde(default, rename = "name")]
        _name: Option<String>,
        /// As `add_feature`'s (mitcad#6251).
        #[serde(default)]
        removed_material: bool,
    },
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "query", rename_all = "snake_case", deny_unknown_fields)]
    enum Query {
        "document" => Document,
        "timeline" => Timeline,
        // Value inputs of command panels (U1, `evaluate.rs`).
        "evaluate" => Evaluate(evaluate::EvaluateQuery),
        "formula_help" => FormulaHelp(formula_help::FormulaHelpQuery),
        "parameters" => Parameters,
        "printed_fit_parameters" => PrintedFitParameters,
        "bodies" => Bodies {
            #[serde(default)]
            properties: bool,
            // Only the volume of the properties (W1: the application's log of
            // what a command changed, without listing faces and edges).
            #[serde(default)]
            volumes: bool,
            // Each body's shape version (mitcad#689: MCP's command results
            // list the bodies a command changed).
            #[serde(default)]
            versions: bool,
            // Each body's bounding box alone (mitcad#714: MCP's command
            // results tell where the bodies a command changed are).
            #[serde(default)]
            bbox: bool,
            // The bodies whose boxes the caller has, by uid with their
            // versions (mitcad#2021: MCP's snapshot after a command asks
            // only for the boxes of the bodies it changed or added).
            #[serde(default)]
            bbox_known: std::collections::BTreeMap<String, String>,
            // Each body's last feature before the marker (mitcad#1704: the
            // timeline marks it while the body or a part of it is selected).
            #[serde(default)]
            last_features: bool,
        },
        "profiles" => Profiles {
            // A hash of each region's geometry and sketch frame (W1: the
            // application keeps the faces it built while it stays the same).
            #[serde(default)]
            hashes: bool,
            // Only this sketch's regions, by uid or name (mitcad#1269).
            #[serde(default)]
            sketch: Option<String>,
            // Each region's area, centre and box (mitcad#1587: MCP asks for
            // them; the application's own queries leave them out).
            #[serde(default)]
            measures: bool,
            // Only the region that holds this point, in sketch coordinates
            // (mitcad#1587: MCP picks a profile by a point inside it).
            #[serde(default)]
            point: Option<[f64; 2]>,
            // Which regions are the letters of a sketch text, and which the
            // openings in them (mitcad#7368: a profile input takes every
            // letter of a text as the text).
            #[serde(default)]
            texts: bool,
        },
        "autoselect_profiles" => AutoselectProfiles,
        "sheet_state" => SheetState {
            #[serde(default)]
            body: Option<BodyUid>,
        },
        "sheet_rules" => SheetRules {
            #[serde(default)]
            feature: Option<FeatureUid>,
        },
        "feature" => Feature {
            uid: FeatureUid,
            // A sketch's definition without what it draws (mitcad#5495,
            // `SketchDef::brief`): what a card or tooltip about it reads.
            #[serde(default)]
            brief: bool,
        },
        // With geometry, filters and pages (mitcad#714, `face_lists.rs`).
        "faces" => Faces(face_lists::FacesQuery),
        "edges" => Edges(face_lists::EdgesQuery),
        "report" => Report,
        // Construction geometry and analysis (F5, `analysis.rs`).
        "datums" => Datums(analysis::DatumsQuery),
        "datum" => Datum(analysis::DatumQuery),
        "properties" => Properties(analysis::PropertiesQuery),
        "measure" => Measure(analysis::MeasureQuery),
        "interference" => Interference(analysis::InterferenceQuery),
        "section" => Section(analysis::SectionQuery),
        "section_plane" => SectionPlane(mitcad_model::SectionAnalysis),
        "compare_step" => CompareStep(analysis::CompareStepQuery),
        "threads" => Threads {
            /// Only cosmetic threads, the ones a view draws (mitcad#878).
            #[serde(default)]
            cosmetic: bool,
            /// The cosmetic threads of linked bodies and library components
            /// instead of the design's own (mitcad#6716).
            #[serde(default)]
            linked: bool,
            /// With `linked`: of these bodies only.
            #[serde(default)]
            bodies: Option<std::collections::BTreeSet<BodyUid>>,
        },
        // The general sketch (S1, `sketch.rs`).
        "sketch" => Sketch {
            uid: FeatureUid,
        },
        // Components and occurrences (F6, `components.rs`).
        "components" => Components,
        "instances" => Instances(components::InstancesQuery),
        // Browser and timeline (U3).
        "dependents" => Dependents {
            uid: FeatureUid,
        },
        "can_reorder" => CanReorder {
            uid: FeatureUid,
            index: usize,
        },
        // Named views (U5).
        "named_views" => NamedViews,
        // Recompute speed (P10).
        "recompute_times" => RecomputeTimes,
        // Small UI gaps and metric defaults (P9, P11).
        "thread_sizes" => ThreadSizes {
            #[serde(default)]
            standard: Option<mitcad_model::features::ThreadStandard>,
            /// The sizes of My library and This project too (mitcad#4520).
            #[serde(default)]
            library: bool,
            /// The project's folder, for This project's sizes.
            #[serde(default)]
            project: Option<String>,
        },
        "dxf_info" => DxfInfo {
            path: String,
        },
        // The caches of computed results (P7d, `cache.rs`).
        "cache" => Cache {
            /// Also what the result store on disk holds (reads its files).
            #[serde(default)]
            disk: bool,
        },
        // Saving a version (P12d): what changed since the saved state.
        "changes_since_saved" => ChangesSinceSaved,
        // Analyses kept in the document (mitcad#41).
        "analyses" => Analyses,
        // Appearances: the library's and the document's (mitcad#46).
        "appearances" => Appearances {
            // Only these, by id (mitcad#4367): the application's refresh
            // asks for the ones its bodies and faces use, not the whole
            // library at every step of a drag.
            #[serde(default)]
            ids: Option<Vec<String>>,
        },
        // An appearance's embedded texture image (mitcad#53), of the base
        // colour or another map of its set (mitcad#313).
        "appearance_image" => AppearanceImage {
            id: String,
            #[serde(default)]
            map: Option<String>,
        },
        // Render settings of the document (mitcad#47).
        "render_settings" => RenderSettings,
        // Joints between occurrences (mitcad#55, `joints.rs`).
        "joints" => Joints {
            // False: without the degrees of freedom (mitcad#6427), for a
            // caller that only wants the joints and their motions.
            #[serde(default = "joints::with_dof")]
            dof: bool,
        },
        "joint_dof" => JointDof(joints::JointDofQuery),
        "joint_drag" => JointDrag(joints::JointDragQuery),
        // The frame a joint origin gives (mitcad#55 phase 3: the panels show
        // where an origin snaps).
        "joint_frame" => JointFrame(joints::JointFrameQuery),
        // Configuration tables and library parts (mitcad#64).
        "configurations" => Configurations {
            /// Rules to check in place of the table's (mitcad#1064): the
            /// answer is the table's with them; nothing changes.
            #[serde(default)]
            rules: Option<Vec<mitcad_model::ConfigurationRule>>,
        },
        "library_parts" => LibraryParts,
        "parts_list" => PartsList {
            /// Columns of property values: `Key` or `Set/Key` (mitcad#496).
            #[serde(default)]
            properties: Vec<String>,
            #[serde(default)]
            group_identical: bool,
            /// Only the rows of these kinds; every kind when empty
            /// (mitcad#1980).
            #[serde(default)]
            kind: Vec<String>,
            /// Only the rows of these BOM Structures; every one when empty
            /// (mitcad#1985).
            #[serde(default)]
            bom_structure: Vec<String>,
            /// `list` (default: every component), `structured` (as the
            /// assembly nests them) or `parts` (the parts only), the two
            /// views applying the BOM Structures (mitcad#1985).
            #[serde(default)]
            view: Option<String>,
            /// The design's welds as `welds` beside the rows, as the
            /// `welds` query lists them (mitcad#2644).
            #[serde(default)]
            welds: bool,
            /// Each row with its `order_parts`: the parts it stands for with
            /// their articles, for an order list (mitcad#6166).
            #[serde(default)]
            order: bool,
            /// Each row of a library part that the design has several equal
            /// components of with its `equal_parts`: those components with
            /// their part numbers, for numbering them as one (mitcad#7323).
            #[serde(default)]
            equal_parts: bool,
        },
        // A row of assembly constraints before it is added: its references' kinds,
        // the types they fit and what they measure (mitcad#148).
        "constraint_row" => ConstraintRow(Box<joints::ConstraintRowQuery>),
        // Move Features into a Component (mitcad#171): what a move would do,
        // and what a definition refers to.
        "move_to_component" => MoveToComponent(move_features::MoveSelection),
        "feature_references" => FeatureReferences(Box<move_features::ReferencesQuery>),
        // The region a profile reference means now (mitcad#199): the
        // application's selection inputs tell by it whether a click is on a
        // selected region, whatever key the selection keeps for it.
        "profile" => Profile {
            sketch: FeatureUid,
            region: mitcad_model::topo::RegionKey,
        },
        // Sheet-metal Flat Patterns (mitcad#208): one body's, or all of them.
        "flat_pattern" => FlatPattern {
            #[serde(default)]
            body: Option<BodyUid>,
        },
        // The two-way flat correspondence of a body point or flat position.
        "flat_point" => FlatPoint {
            body: BodyUid,
            #[serde(default)]
            flat: Option<[f64; 2]>,
            #[serde(default)]
            model: Option<[f64; 3]>,
        },
        // The command UI of sheet metal (mitcad#210, `document/flat_patterns.rs`):
        // a picked face or edge as a semantic reference, the seam two panels
        // share, and the sheet bodies with their rules and Flat Patterns.
        "sheet_reference" => SheetReference {
            body: BodyUid,
            #[serde(default)]
            face: Option<String>,
            #[serde(default)]
            edge: Option<String>,
            #[serde(default)]
            at: Option<[f64; 3]>,
            // The boundary an edit loaded for the wall (mitcad#3726): the
            // piece it names when no point is picked.
            #[serde(default)]
            boundary: Option<mitcad_model::sheet::BoundaryRef>,
            // A point of a contour roll's blank, instead of a face or an
            // edge (mitcad#6200): the face it lies on and the point there.
            #[serde(default)]
            blank_at: Option<[f64; 2]>,
        },
        "sheet_seam" => SheetSeam {
            body: BodyUid,
            stationary: mitcad_model::sheet::PanelId,
            moving: mitcad_model::sheet::PanelId,
        },
        "sheet_bodies" => SheetBodies,
        // The thickness edge each stored corner of Corner Round or Corner
        // Chamfer lies on (mitcad#1766): an edit highlights them.
        "sheet_corner_edges" => SheetCornerEdges {
            body: BodyUid,
            corners: Vec<mitcad_model::features::sheet_folded::SheetCorner>,
        },
        // Design policy (mitcad#220, `policy.rs`): one owner's settings and
        // violations, every owner's, and whose geometry sketches may attach to.
        "policy" => Policy(policy::PolicyQuery),
        "policies" => Policies,
        "sketch_supports" => SketchSupports(policy::SketchSupportsQuery),
        // Moving an occurrence to another parent (mitcad#219, `components.rs`).
        "reparent_occurrence" => ReparentOccurrence(components::ReparentQuery),
        // Body edges and vertices in a sketch's plane (mitcad#256, `sketch.rs`).
        "plane_geometry" => PlaneGeometry {
            sketch: FeatureUid,
            // Also those out of the plane, projected (mitcad#866).
            #[serde(default)]
            out_of_plane: bool,
            // Instead: where the plane cuts the bodies, by face (mitcad#2324).
            #[serde(default)]
            section: bool,
        },
        // Tangent chains of edges and faces (mitcad#290, `tangent_chains.rs`).
        "tangent_chains" => TangentChains(tangent_chains::TangentChainsQuery),
        // A thread's default end chamfer (mitcad#304, `threads.rs`).
        "thread_chamfer" => ThreadChamfer(threads::ThreadChamferQuery),
        // The BUILD tab (mitcad#375, `build.rs`): a preview of build_place's,
        // build_panel's or build_connect's fields, the parts, the junctions
        // and the cut list.
        "build_preview" => BuildPreview(serde_json::Map<String, Value>),
        "build_parts" => BuildParts,
        "build_junctions" => BuildJunctions(build::JunctionsQuery),
        "build_cut_list" => BuildCutList(build::CutListQuery),
        // The ends that meet another profile's end (mitcad#1940).
        "build_end_meets" => BuildEndMeets(build::EndMeetsQuery),
        // The component BUILD places parts in (mitcad#394, `build.rs`).
        "build_host" => BuildHost,
        // The library parts the design uses, with their counts, for the part
        // picker (mitcad#418, `libraries.rs`).
        "library_usage" => LibraryUsage,
        // Motion studies and contact sets (mitcad#454, `motion.rs`).
        "motion_studies" => MotionStudies,
        "study_values" => StudyValues(motion::StudyValuesQuery),
        "contact_sets" => ContactSets,
        "contact_check" => ContactCheck,
        // Motion links between joints (mitcad#466, `joints.rs`).
        "motion_link_offset" => MotionLinkOffset(Box<joints::MotionLinkOffsetQuery>),
        // Bodies moved into another component (mitcad#465, `move_features.rs`).
        "transfer_bodies" => TransferBodies(move_features::TransferQuery),
        // Gears: derived values (mitcad#472, `gears.rs`).
        "gear_values" => GearValues(gears::GearValuesQuery),
        "gear_link" => GearLink(gears::GearLinkQuery),
        // An SVG drawing for Insert SVG (mitcad#473, `sketch/svg.rs`).
        "svg_info" => SvgInfo {
            path: String,
        },
        // Typed property sets (mitcad#496, `properties.rs`).
        "property_sets" => PropertySets(properties::PropertySetsQuery),
        "property_types" => PropertyTypes,
        "property_search" => PropertySearch(properties::PropertySearchQuery),
        // Mount frames and placing a part by one (mitcad#525, `mounts.rs`).
        "mount_frames" => MountFrames(mounts::MountFramesQuery),
        "mount_preview" => MountPreview(Box<mounts::MountPreviewQuery>),
        // Pulleys: derived values and belts (mitcad#562, `pulleys.rs`).
        "pulley_values" => PulleyValues(pulleys::PulleyValuesQuery),
        // Printable bearings: derived values and sizes (mitcad#577, `bearings.rs`).
        "bearing_values" => BearingValues(bearings::BearingValuesQuery),
        "bearing_sizes" => BearingSizes(bearings::BearingSizesQuery),
        // Seats on shafts (mitcad#578, `seats.rs`).
        "seat_frame" => SeatFrame(seats::SeatFrameQuery),
        // Print Analysis (mitcad#620, `print.rs`).
        "print_overhangs" => PrintOverhangs(print::OverhangsQuery),
        "print_thickness" => PrintThickness(print::ThicknessQuery),
        "print_estimate" => PrintEstimate(print::EstimateQuery),
        // Materials (mitcad#640, `materials.rs`).
        "materials" => Materials,
        "body_material" => BodyMaterial(materials::BodyMaterialQuery),
        "material_conflicts" => MaterialConflicts(materials::MaterialConflictsQuery),
        "print_keys" => PrintKeys(materials::PrintKeysQuery),
        // Print profiles and settings (mitcad#640, `print_profiles.rs`).
        "print_profiles" => PrintProfiles,
        "print_settings" => PrintSettings(print_profiles::PrintSettingsQuery),
        "build_volume" => BuildVolume,
        "print_library" => PrintLibrary(print_profiles::PrintLibraryQuery),
        // Placement by picked geometry, Gear Pair and Belt Drive (mitcad#656,
        // `drives.rs`).
        "place_frame" => PlaceFrame(Box<drives::PlaceFrameQuery>),
        "gear_pair" => GearPair(Box<drives::GearPairQuery>),
        "belt_drive" => BeltDrive(Box<drives::BeltDriveQuery>),
        "belt_check" => BeltCheck(drives::BeltCheckQuery),
        // Choosable materials and profiles where they live (mitcad#655).
        "library_items" => LibraryItems(print_profiles::LibraryItemsQuery),
        // Measurement objects (mitcad#649, `measurements.rs`).
        "measurements" => Measurements {
            // Hidden annotations measured too (mitcad#716).
            #[serde(default)]
            measure_hidden: bool,
        },
        // Annotations (mitcad#702, `annotations.rs`): the same list.
        "annotations" => Annotations {
            #[serde(default)]
            measure_hidden: bool,
        },
        // The characteristics of feature control frames and their ISO 1101
        // rules (mitcad#702 phase 2), for an editor of frames.
        "geometric_characteristics" => GeometricCharacteristics,
        // The letter a new datum label takes (mitcad#702 phase 2).
        "next_datum_letter" => NextDatumLetter,
        // The parameters as CSV (mitcad#666, `parameters_csv.rs`).
        "parameters_csv" => ParametersCsv(parameters_csv::ParametersCsvExportQuery),
        "parameters_csv_preview" => ParametersCsvPreview(parameters_csv::ParametersCsvQuery),
        // Purge volumes on filament changes (mitcad#705, `purge_volumes.rs`).
        "purge_volumes" => PurgeVolumes(purge_volumes::PurgeVolumesQuery),
        "purge_defaults" => PurgeDefaults(purge_volumes::PurgeDefaultsQuery),
        // Drawings kept in the design (mitcad#707, `drawings.rs`).
        "drawings" => Drawings,
        "drawing" => Drawing(drawings::DrawingQuery),
        // What a click on a drawing's view picks (mitcad#707 phase 2).
        // Boxed: the query enum stays small (clippy large_enum_variant).
        "drawing_pick" => DrawingPick(Box<drawing_annotations::PickQuery>),
        // The sheet templates a drawing can choose (mitcad#707 phase 4).
        "drawing_templates" => DrawingTemplates(drawing_templates::TemplatesQuery),
        // Copy of sketch geometry for a paste (mitcad#788, `sketch_clipboard.rs`).
        "sketch_fragment" => SketchFragment(sketch_clipboard::FragmentQuery),
        // Image references (mitcad#782, `image_references.rs`).
        "image_references" => ImageReferences,
        "image_reference_image" => ImageReferenceImage {
            name: String,
        },
        "image_reference_outline" => ImageReferenceOutline(Box<image_references::OutlineQuery>),
        // Tables of data that expressions look values up in (mitcad#667,
        // `tables.rs`).
        "tables" => Tables(tables::TablesQuery),
        "image_info" => ImageInfo {
            path: String,
        },
        // An installed slicer's user presets (mitcad#830, `print_profiles.rs`).
        "slicer_presets" => SlicerPresets(print_profiles::SlicerPresetsQuery),
        // Configurations: the choosers' report and Check Rules (mitcad#797,
        // `configurations.rs`).
        "configure" => Configure(configurations::ConfigureQuery),
        "check_rules" => CheckRules(configurations::CheckRulesQuery),
        // A table as CSV (mitcad#804, `tables_csv.rs`).
        "table_csv" => TableCsv(tables_csv::TableCsvQuery),
        "table_csv_preview" => TableCsvPreview(tables_csv::TableCsvPreviewQuery),
        // A cut sheet's parts and their outlines (mitcad#853, `cut_sheets.rs`).
        "cut_sheet" => CutSheet(cut_sheets::CutSheetQuery),
        // The height of the annotations' texts (mitcad#894, `annotations.rs`).
        "annotation_text_height" => AnnotationTextHeight,
        // Clearance holes and head recesses by screw size (mitcad#903,
        // `hole_sizes.rs`).
        "hole_sizes" => HoleSizes(hole_sizes::HoleSizesQuery),
        // A Fillet's or Chamfer's picked edges kept with its result
        // (mitcad#957, `feature_inputs.rs`).
        "feature_inputs" => FeatureInputs(feature_inputs::FeatureInputsQuery),
        // A configuration table's rows as CSV (mitcad#1044,
        // `configuration_rows_csv.rs`).
        "configuration_rows_csv" => ConfigurationRowsCsv,
        "configuration_rows_csv_preview" =>
            ConfigurationRowsCsvPreview(configuration_rows_csv::RowsCsvPreviewQuery),
        // The bodies whose material or print settings differ from their
        // component's (mitcad#1049, `body_notes.rs`).
        "make_differences" => MakeDifferences,
        // What Save Component as Design would freeze or leave out
        // (mitcad#1057, `components.rs`).
        "save_component_as_design" => SaveComponentAsDesign(components::SaveComponentQuery),
        // The design's center of mass as placed, for the Center of Mass
        // marker (mitcad#1094, `center_of_mass.rs`).
        "center_of_mass" => CenterOfMass,
        // The design's summary and statistics (mitcad#1088,
        // `design_properties.rs`).
        "design_properties" => DesignProperties,
        // Comments pinned to the model for an AI agent, with the number of
        // open ones and a revision (mitcad#1119, `comments.rs`).
        "comments" => Comments(Box<comments::CommentsQuery>),
        // An image of a comment or a reply, with its bytes (mitcad#2011).
        "comment_attachment" => CommentAttachment(comments::AttachmentQuery),
        // The top-level fields of the design file a newer MitCad wrote
        // and this build did not read, and whether saving to `path` drops
        // them (mitcad#1132); with the CAM section that could not be read
        // (mitcad#2581).
        "unknown_fields" => UnknownFields {
            #[serde(default)]
            path: Option<String>,
        },
        // Where a dimension placed or dragged on a drawing's view snaps
        // to (mitcad#1173, `drawing_spacing.rs`).
        "drawing_snap" => DrawingSnap(drawing_spacing::SnapQuery),
        // The print plates and a plate's layout beside the design
        // (mitcad#1050, `print_plates.rs`).
        "print_plates" => PrintPlates(print_plates::PrintPlatesQuery),
        "plate_layout" => PlateLayout(print_plates::PlateLayoutQuery),
        // Materials' properties in the design's units, the bundled material
        // dataset and materials as JSON or CSV (mitcad#1213, `materials.rs`).
        "material_units" => MaterialUnits(materials::MaterialUnitsQuery),
        "material_dataset" => MaterialDataset(materials::MaterialDatasetQuery),
        "export_materials" => ExportMaterials(materials::ExportMaterialsQuery),
        // Whether a STEP file has an assembly that import_file keeps as
        // components (mitcad#1274).
        "file_structure" => FileStructure {
            path: String,
        },
        // The corners a drawing sheet's views show, drawn as dots on the
        // screen while Always show corners is on (mitcad#1338).
        "drawing_corners" => DrawingCorners(drawing_annotations::CornersQuery),
        // The linked designs and whether their files changed since they
        // were read (mitcad#1416, `components.rs`).
        "links" => Links {
            #[serde(default)]
            base: Option<String>,
        },
        // The curves of Intersection Curves as polylines, for the view to draw
        // (mitcad#1405, `feature_curves.rs`).
        "feature_curves" => FeatureCurves,
        // The closed loop of a sketch curve (mitcad#1541, `sketch_loop.rs`).
        "sketch_loop" => SketchLoop(sketch_loop::SketchLoopQuery),
        // A 3D sketch's definition with its last evaluation (mitcad#1522,
        // `sketch3d.rs`).
        "sketch3d" => Sketch3d {
            uid: FeatureUid,
            // Curves of it as a Pipe's or a Sweep's path (mitcad#1527):
            // the answer's `route` orders them or says why they are no
            // path.
            #[serde(default)]
            path: Option<sketch3d::RouteQuery>,
        },
        "design_review" => DesignReview(design_review::ReviewQuery),
        // Narrow gaps between bodies printed in place (mitcad#1519, `print.rs`).
        "print_min_gap" => PrintMinGap(print::MinGapQuery),
        // Filament changes at print heights (mitcad#1596,
        // `filament_changes.rs`).
        "filament_changes" => FilamentChanges(filament_changes::FilamentChangesQuery),
        // The print colours and rings Send to Slicer draws (mitcad#1643).
        "filament_change_preview" => FilamentChangePreview(
            filament_changes::FilamentChangePreviewQuery
        ),
        // A key of a sketch's plane_geometry answer (mitcad#1646, `sketch.rs`).
        "plane_geometry_key" => PlaneGeometryKey {
            sketch: FeatureUid,
        },
        // Animate Joint's frames without a recompute (mitcad#1701, `joints.rs`).
        "joint_poses" => JointPoses(joints::JointPosesQuery),
        // Flex items, their routes and the end ports of pipes and Flex
        // items (mitcad#1713, `flex.rs`).
        "flex" => Flex(flex::FlexQuery),
        "flex_items" => FlexItems,
        "end_ports" => EndPorts(flex::EndPortsQuery),
        "flex_types" => FlexTypes(flex::FlexTypesQuery),
        // The Flex item that hangs, its chain to draw (mitcad#1713,
        // `flex_hang.rs`).
        "flex_hang" => FlexHang,
        // The direction of gravity and the Flex item that hangs (mitcad#1713,
        // `gravity.rs`).
        "gravity" => Gravity,
        // CAM (mitcad#1013, `cam.rs`): the setups with their operations'
        // states, a setup's operations, its toolpaths computed now, its
        // G-code, the design's machines, the dialects and the machine
        // library's files.
        "cam_setups" => CamSetups,
        // The work a setup would have with the fields given (the setup
        // panel's work zero while it is open).
        "cam_setup_work" => CamSetupWork(cam::SetupWorkQuery),
        "cam_height_of" => CamHeightOf(cam::HeightOfQuery),
        "cam_operations" => CamOperations(cam::OperationsQuery),
        "cam_toolpaths" => CamToolpaths(cam::ToolpathsQuery),
        "cam_post" => CamPost(cam::PostQuery),
        // The contour a points profile's rows make, for its panel.
        "cam_points_path" => CamPointsPath(cam::PointsPathQuery),
        // The holes and bosses of a mill setup's bodies, for hole
        // selection (H1a).
        "cam_holes" => CamHoles(cam::HolesQuery),
        "cam_machines" => CamMachines,
        "cam_dialects" => CamDialects,
        "cam_library" => CamLibrary(cam::LibraryQuery),
        // The stock simulation (mitcad#1013, phase 3, `cam.rs`): a setup's
        // program cut out of its stock on a height map.
        "cam_simulate" => CamSimulate(cam::SimulateQuery),
        // A setup's moves with their times, for the playback.
        "cam_timeline" => CamTimeline(cam::TimelineQuery),
        "cam_setup_sheet" => CamSetupSheet(cam::SetupSheetQuery),
        "cam_setup_sheet_labels" => CamSetupSheetLabels,
        // Make Hole Operations' plan (HR2).
        "cam_hole_plan" => CamHolePlan(cam::HolePlanQuery),
        // The stock at any place of the program, for Simulate's player.
        "cam_playback" => CamPlayback(Box<mitcad_model_cam::cam::simulate::PlaybackQuery>),
        // The design at values of a parameter, tried on a copy (mitcad#1730,
        // `parameter_range.rs`).
        "parameter_range" => ParameterRange(parameter_range::ParameterRangeQuery),
        // Whether a link to a file would be followed, before Insert
        // Component links it (mitcad#1719, `components.rs`).
        "link_check" => LinkCheck {
            path: String,
            #[serde(default)]
            base: Option<String>,
            // The open design's file: `back`, a chain of links from `path`
            // back to it (mitcad#2428).
            #[serde(default)]
            design: Option<String>,
        },
        // Forms (mitcad#1757, `form.rs`): the whole cage for drawing and
        // picking, the limit surface's preview mesh.
        "form_cage" => FormCage(form::CageQuery),
        "form_limit" => FormLimit(form::LimitQuery),
        // The design and the files it refers to written into a zip for a
        // report (mitcad#1795, `design_package.rs`).
        "design_package" => DesignPackage(design_package::DesignPackageQuery),
        // A library source's design, for Open Source Design of a derived
        // part (mitcad#1812, `libraries.rs`).
        "library_source" => LibrarySource {
            source: String,
        },
        // A sketch's points on its face and back, the pointer's rays and
        // its curves on the face (mitcad#1768, `sketch_surface.rs`).
        "sketch_surface" => SketchSurface(sketch_surface::SurfaceQuery),
        // The lowest component that holds a joint's picks, and where the
        // active one stands to it (mitcad#1856, `joints.rs`).
        "joint_holder" => JointHolder(joints::JointHolderQuery),
        // A glTF file as the import reads it: its nodes, placements,
        // triangles and colours (mitcad#1826).
        "gltf_file" => GltfFile {
            path: String,
        },
        // How a face's walls continue, for Press Pull (mitcad#1850).
        "face_run" => FaceRun(press_pull::FaceRunQuery),
        // The corners of a flange on several edges, for the Flange panel's
        // per-corner Miter (mitcad#1877, `document/flat_patterns.rs`).
        "sheet_flange_corners" => SheetFlangeCorners {
            body: BodyUid,
            edges: Vec<mitcad_model::sheet::BoundaryRef>,
        },
        // A body slid or turned into place and where it first runs into
        // others (mitcad#1737, `assembly_path.rs`).
        "assembly_path" => AssemblyPath(Box<assembly_path::AssemblyPathQuery>),
        // The Sheet Metal list: each sheet-metal body with its developed
        // blank (mitcad#1980, `document/bom_kind.rs`).
        "sheet_metal_list" => SheetMetalList,
        // A component's sheet process profile and the commands it offers
        // (mitcad#1939, `document/flat_patterns.rs`).
        "sheet_process" => SheetProcess {
            #[serde(default)]
            component: Option<String>,
        },
        // A mesh body's counts (mitcad#1871, `mesh_tools.rs`).
        "mesh_stats" => MeshStats(mesh_tools::MeshStatsQuery),
        // What a print job sends to a slicer, before Send: geometry only or
        // a print project (mitcad#2008, `print_job.rs`).
        "print_job" => PrintJob(print_job::PrintJobQuery),
        // The design's sketch blocks (mitcad#2110, `sketch_blocks.rs`).
        "sketch_blocks" => SketchBlocks(sketch_blocks::BlocksQuery),
        // A design's occurrences and root bodies to link parts of, and the
        // parts a linked component holds (mitcad#2130, `components.rs`).
        "link_parts" => LinkParts {
            #[serde(default)]
            component: Option<String>,
            #[serde(default)]
            path: Option<String>,
            #[serde(default)]
            base: Option<String>,
            // The rows an insert offers alone (mitcad#6373).
            #[serde(default)]
            rows_only: bool,
        },
        // The closed regions tool bodies and planes bound, for Boundary
        // Fill's panel (mitcad#2149, `boundary_regions.rs`).
        "boundary_regions" => BoundaryRegions(boundary_regions::BoundaryRegionsQuery),
        // The user parameters' groups (mitcad#2180, `parameter_groups.rs`).
        "parameter_groups" => ParameterGroups(parameter_groups::GroupsQuery),
        // Draft Analysis: the bodies' faces by their draft from a pull
        // direction (mitcad#2166, `print.rs`).
        "draft_analysis" => DraftAnalysis(print::DraftQuery),
        // The design's selection sets with their members (mitcad#2192,
        // `selection_sets.rs`).
        "selection_sets" => SelectionSets,
        // Which bodies a print service may take (mitcad#2214,
        // `print_service.rs`).
        "print_service_check" => PrintServiceCheck(print_service::PrintServiceQuery),
        // Point clouds and Point Cloud Deviation (mitcad#2240,
        // `point_clouds.rs`).
        "point_clouds" => PointClouds,
        "point_cloud_points" => PointCloudPoints {
            name: String,
            // At most this many, every n-th (mitcad#3363).
            #[serde(default)]
            max_points: Option<usize>,
        },
        "point_cloud_deviation" => PointCloudDeviation(Box<point_clouds::DeviationQuery>),
        // A point file for Insert Points (mitcad#2232, `sketch.rs`).
        "points_info" => PointsInfo {
            path: String,
        },
        // Decals: each with its grid on its face, an image's file, and
        // where a new one would lie (mitcad#2244, `decals.rs`).
        "decals" => Decals,
        "decal_image" => DecalImage {
            name: String,
        },
        "decal_outline" => DecalOutline(Box<decals::OutlineQuery>),
        // The design's end caps and a preview of capping ends (mitcad#2243,
        // `build.rs`).
        "build_end_caps" => BuildEndCaps(build::EndCapsQuery),
        // Piping: the panel's choices, the design's pipe ends and a placed
        // component (mitcad#7161, `piping.rs`).
        "build_piping_choices" => BuildPipingChoices(Box<piping::ChoicesQuery>),
        "build_piping_ends" => BuildPipingEnds,
        "build_piping_cells" => BuildPipingCells,
        "build_piping_part" => BuildPipingPart {
            occurrence: String,
        },
        // The connectors' fasteners that touch, as they stand (mitcad#6316,
        // `build.rs`).
        "build_clashes" => BuildClashes(build::ClashesQuery),
        // Exploded views: every view as kept, and one worked out at a time
        // of its animation (mitcad#2113, `explode.rs`).
        "explode_views" => ExplodeViews,
        "explode_view" => ExplodeView(explode::ExplodeQuery),
        // The drawing book checked against the design and its linked
        // designs, and its sheets written for printing (mitcad#2448,
        // `drawing_book.rs`).
        "drawing_book" => DrawingBook {
            #[serde(default)]
            base: Option<String>,
        },
        "drawing_book_sheets" => DrawingBookSheets(drawing_book::SheetsQuery),
        // A point cloud's alignment worked out, the cloud left where it is
        // (mitcad#2516, `point_clouds.rs`).
        "point_cloud_alignment" => PointCloudAlignment(Box<point_clouds::AlignFields>),
        // A lathe tool as `cam_tool_put` would keep it, with its insert's
        // back angle and outline, for the tool editor (mitcad#2502,
        // `cam.rs`); nothing is kept.
        "cam_tool_shape" => CamToolShape(cam::ToolShapeQuery),
        "cam_lathe_code" => CamLatheCode(cam::LatheCodeQuery),
        // The holder library's holders (TL6a, `cam.rs`): the common ones, or
        // the one a name gives.
        "cam_holders" => CamHolders(cam::HoldersQuery),
        // The holder a body makes (TL6b, Save as Holder…, `cam.rs`).
        "cam_holder_from_body" => CamHolderFromBody(cam::HolderFromBodyQuery),
        // What Simulate's player draws for each operation's tool (S4a).
        "cam_tool_bodies" => CamToolBodies(cam::ToolBodiesQuery),
        "cam_table" => CamTable(cam::TableQuery),
        "cam_fixtures" => CamFixtures(cam::FixturesQuery),
        // The table a part file makes (FX2).
        "cam_table_from_file" => CamTableFromFile(cam::TableFromFileQuery),
        // The user's fixture library (FX2).
        "cam_fixture_library" => CamFixtureLibrary(cam::FixtureLibraryQuery),
        // The user's CAM templates (idea C1), and what inserting one would do.
        "cam_templates" => CamTemplates(cam::TemplatesQuery),
        "cam_template_plan" => CamTemplatePlan(cam::TemplatePlanQuery),
        // Minimum Radius: the smallest radius of curvature of faces and
        // those under a limit (mitcad#2518, `print.rs`).
        "min_radius_analysis" => MinRadiusAnalysis(print::MinRadiusQuery),
        // The design's construction sets with their members (mitcad#2514,
        // `construction_sets.rs`).
        "construction_sets" => ConstructionSets,
        // Minimum Distance: the smallest distance between two selections,
        // a kept analysis' or a definition's (mitcad#2519,
        // `min_distance.rs`).
        "minimum_distance" => MinimumDistance(min_distance::MinimumDistanceQuery),
        // Continuity Analysis: the gap, angle and curvature difference
        // across bodies' edges (mitcad#2521, `continuity.rs`).
        "edge_continuity" => EdgeContinuity(continuity::ContinuityQuery),
        // Surface quality analyses: a Zebra's stripes, a Curvature Map's
        // values, an Isocurve Analysis' curves or an Environment Map's mesh
        // (mitcad#2517, `surface_quality.rs`).
        "surface_analysis" => SurfaceAnalysis(Box<surface_quality::SurfaceQuery>),
        // Curvature combs of sketch curves and edges with their inflection
        // points (mitcad#2520, `curvature_comb.rs`).
        "curvature_comb" => CurvatureComb(curvature_comb::CombQuery),
        // A cut sheet's cutting paths and what keeps it from being cut
        // (mitcad#2553, `cut_sheets/cutting.rs`).
        "cut_sheet_cutting" => CutSheetCutting(cut_sheets::cutting::CuttingQuery),
        // Gear Drive: a drive's values and checks, and the drive a
        // component is (mitcad#2608, `gear_drives.rs`).
        "gear_drive_values" => GearDriveValues(Box<gear_drives::ValuesQuery>),
        "gear_drive" => GearDrive(gear_drives::DriveQuery),
        // The design's form: its sections and fields as a form shows them
        // (mitcad#2691, `parameter_forms.rs`).
        "form" => Form(parameter_forms::FormQuery),
        // The component libraries on this computer and their components
        // (mitcad#2691, `libraries.rs`).
        "installed_libraries" => InstalledLibraries(Box<libraries::InstalledLibrariesQuery>),
        // Accessibility Analysis: the faces a tool reaches from a direction
        // or a plane (mitcad#2638, `accessibility.rs`).
        "accessibility_analysis" => AccessibilityAnalysis(Box<accessibility::AccessibilityQuery>),
        // Thickness Analysis: the walls of every face on a colour scale,
        // under a minimum and over a maximum (mitcad#2639, `print.rs`).
        "thickness_analysis" => ThicknessAnalysis(print::ThicknessAnalysisQuery),
        // A Midsurface's patches with their walls' thicknesses
        // (mitcad#2643, `midsurface.rs`).
        "midsurface_patches" => MidsurfacePatches(midsurface::PatchesQuery),
        // The design's welds with their lengths and masses (mitcad#2644,
        // `welds.rs`).
        "welds" => Welds,
        // The Bottom a milling Contour or Drill resolves with Bottom empty,
        // before it is added or changed (mitcad#2792, `cam.rs`).
        "cam_auto_bottom" => CamAutoBottom(cam::AutoBottomQuery),
        // Simulation studies (mitcad#1335, `simulation.rs`).
        "simulation_studies" => SimulationStudies,
        "simulation_check" => SimulationCheck(simulation::CheckQuery),
        "simulation_results" => SimulationResults(simulation::ResultsQuery),
        "simulation_cache" => SimulationCache(simulation::CacheQuery),
        "simulation_field" => SimulationField(simulation::FieldQuery),
        // A topology study's optimised shape (mitcad#3281).
        "simulation_topology_shape" => SimulationTopologyShape(simulation::TopologyShapeQuery),

        // A linked circuit board's options (mitcad#2648, `boards.rs`).
        "board_options" => BoardOptions(boards::OptionsQuery),
        // Turn Threading's panel (mitcad#2782): a standard thread's
        // numbers (`threads.rs`) and a picked face's Z range and diameter
        // (`cam.rs`).
        "cam_thread_standard" => CamThreadStandard(threads::CamThreadStandardQuery),
        "cam_turn_face" => CamTurnFace(cam::TurnFaceQuery),
        // What a CAM operation's empty fields work out to, for its panel's
        // Auto values (mitcad#2813, `cam.rs`).
        "cam_operation_auto" => CamOperationAuto(cam::OperationAutoQuery),
        // The post Save as My Post starts from (mitcad#2838, `cam.rs`).
        "cam_my_post_template" => CamMyPostTemplate(cam::MyPostTemplateQuery),
        // Trace Image's preview: the curves a trace of an image reference
        // into a sketch would make (mitcad#2674, `image_references.rs`).
        "image_reference_trace" => ImageReferenceTrace(Box<image_references::TraceImage>),
        // Machines and Tools…' libraries and tool tables (mitcad#2839,
        // `cam.rs`): a library's machine whole, the operations that use a
        // machine's tools, a tool file read, tools placed on a machine and
        // the texts of its files.
        "cam_library_machine" => CamLibraryMachine(cam::LibraryMachineQuery),
        "cam_tool_uses" => CamToolUses(cam::ToolUsesQuery),
        // Standard tool libraries, tool cribs and the design's copies
        // against their cribs.
        "cam_tool_libraries" => CamToolLibraries(cam::ToolLibrariesQuery),
        "cam_cutting_data" => CamCuttingData(cam::CuttingDataQuery),
        "cam_crib_changes" => CamCribChanges(cam::CribChangesQuery),
        "cam_default_tools" => CamDefaultTools(cam::DefaultToolsQuery),
        "cam_crib_groups" => CamCribGroups(cam::CribGroupsQuery),
        "cam_design_tool_changes" => CamDesignToolChanges(cam::DesignToolChangesQuery),
        // The speeds and feeds calculator (`cam.rs`).
        "cam_cutting_calculate" => CamCuttingCalculate(Box<mitcad_model_cam::cam::cutting_query::CuttingCalculate>),
        "cam_tools_read" => CamToolsRead(cam::ToolsReadQuery),
        "cam_tools_place" => CamToolsPlace(cam::ToolsPlaceQuery),
        "cam_tools_export" => CamToolsExport(cam::ToolsExportQuery),
        // A design's purchased items, or those of a component inserted with
        // options, with what they give (mitcad#2913, `purchased_items.rs`).
        "purchased_items" => PurchasedItems {
            #[serde(default)]
            component: Option<String>,
        },
        // A Contour's numbered outlines with the arrows that flip one to
        // its other side (mitcad#3018, `cam.rs`).
        "cam_contour_outlines" => CamContourOutlines(cam::ContourOutlinesQuery),
        // The loop of edges round the level face beside an edge, for a
        // contour's Select Chain (mitcad#3013, `cam.rs`).
        "cam_edge_chain" => CamEdgeChain(cam::EdgeChainQuery),
        "cam_edge_path" => CamEdgePath(cam::EdgePathQuery),
        // Who uses an item of the CAM libraries, and the tools a design
        // command's cutter can be taken from (mitcad#7226, `cam.rs`).
        "cam_item_uses" => CamItemUses(cam::ItemUsesQuery),
        "cam_cutters" => CamCutters(cam::CuttersQuery),
        // A Kerf Cuts feature's layout, or the previewed one's (mitcad/Mitcad#964,
        // `kerf_cuts.rs`).
        "kerf_cuts" => KerfCuts(kerf_cuts::KerfCutsQuery),
        // A sketch curve's ends in space, for Blend Curve's picks
        // (mitcad#3116, `sketch_curve_ends.rs`).
        "sketch_curve_ends" => SketchCurveEnds(sketch_curve_ends::SketchCurveEndsQuery),
        // The body under a point of a drawing's view and its sheet's
        // hatching choices (mitcad#3135, `drawing_hatches.rs`).
        "drawing_hatch" => DrawingHatch(drawing_hatches::HatchQuery),
        // The bodies placed within a distance of one placed body, measured
        // exactly (mitcad#3114, `surrounding.rs`).
        "surrounding_bodies" => SurroundingBodies(surrounding::SurroundingQuery),
        // The shipped bend tables and a bend table's rows and CSV text
        // (mitcad#3122, `sheet_bend_allowances.rs`).
        "sheet_bend_table" => SheetBendTable(sheet_bend_allowances::BendTableQuery),
        // Check Geometry: openings, gaps, non-manifold, small and collapsed
        // geometry, crossing and turned faces of bodies (mitcad#3113,
        // `check_geometry.rs`).
        "check_geometry" => CheckGeometry(check_geometry::CheckGeometryQuery),
        // Where Used of a parameter, or the parameters a field's value
        // refers to (mitcad#3112, `parameter_uses.rs`).
        "parameter_uses" => ParameterUses(parameter_uses::ParameterUsesQuery),
        // Show Mesh: a solved study's mesh coloured by its elements'
        // quality, and its report (mitcad#3352, `simulation.rs`,
        // `simulation_report.rs`).
        "simulation_mesh" => SimulationMesh(simulation::MeshQuery),
        "simulation_report" => SimulationReport(simulation_report::ReportQuery),
        // A thread size's undercut from the public tables (mitcad#3137,
        // `threads.rs`).
        "thread_undercut" => ThreadUndercut(threads::ThreadUndercutQuery),
        // A sheet's bend table as `export_bend_table` writes it in JSON, in
        // the bends' order (mitcad#3124, `exchange.rs`).
        "bend_table" => BendTable {
            body: String,
            #[serde(default)]
            reference_side: Option<mitcad_model::sheet::SheetReferenceSide>,
        },
        // The design's decimals of masses, areas and volumes (mitcad#3189,
        // `physical_decimals.rs`).
        "physical_decimals" => PhysicalDecimals,
        // The sheet a Contour Roll with this profile would join
        // (mitcad#3216): `{"body": …}` or `{"body": null}`.
        "contour_roll_join" => ContourRollJoin {
            sketch: FeatureUid,
            curves: Vec<String>,
        },
        // A mesh body's triangles by their numbers or the one nearest a
        // point (mitcad#3366, `mesh_tools.rs`).
        "mesh_triangles" => MeshTriangles(mesh_tools::MeshTrianglesQuery),
        // Every parameter's references with their model paths, for Edit
        // Parameters' grouping (mitcad#3255, `parameter_locations.rs`).
        "parameter_locations" => ParameterLocations,
        // What a Material pick on a component or bodies would change
        // (mitcad#3365, `material_targets.rs`).
        "material_targets" => MaterialTargets(material_targets::MaterialTargetsQuery),
        // Terrain Volume of a point cloud's ground (mitcad#3363,
        // `point_clouds.rs`).
        "terrain_volume" => TerrainVolume(Box<point_clouds::TerrainVolumeQuery>),
        // Property forms: the design's and one filled in for an owner
        // (mitcad#3247, `property_forms.rs`).
        "property_forms" => PropertyForms(property_forms::PropertyFormsQuery),
        "property_form" => PropertyForm(property_forms::PropertyFormQuery),
        // Assembly projections (mitcad#3496): a design's by the assembly
        // file they are linked to, with what each needs from it, and their
        // sources as the assembly's document gives them.
        "assembly_projections" => AssemblyProjections {
            /// The design's folder; left out: the one it was read from.
            #[serde(default)]
            base: Option<String>,
            /// The design's file, which the assembly must link.
            #[serde(default)]
            design: Option<String>,
        },
        "assembly_projection_sources" => AssemblyProjectionSources {
            requests: Vec<mitcad_model_commands::AssemblyProjectionRequest>,
            /// A repair: the placements must have the names they had.
            #[serde(default)]
            check_names: bool,
        },
        // The Timeline features that insert, move or join what is picked
        // in the 3D view (mitcad#3536, `placement_features.rs`).
        "placement_features" => PlacementFeatures(placement_features::PlacementFeaturesQuery),
        // What Save as Single Body would take and leave out (mitcad#3421,
        // `single_body.rs`).
        "save_as_single_body" => SaveAsSingleBody(single_body::SingleBodyQuery),
        // The chosen views and annotations of a drawing sheet, for the
        // clipboard (mitcad#3651).
        "copy_drawing_items" => CopyDrawingItems(drawings::CopyItemsQuery),
        // The linked designs' drawings and views a sheet can show
        // (mitcad#3661, `drawing_linked.rs`).
        "linked_drawing_views" => LinkedDrawingViews {
            #[serde(default)]
            base: Option<String>,
            /// This design's own file: the designs that use it follow
            /// (mitcad#5815).
            #[serde(default)]
            file: Option<String>,
        },
        // The face proposed for a reference whose face a linked design read
        // again could not find (mitcad#3643, Re-attach).
        "reattach_proposal" => ReattachProposal {
            /// A drawing's pick, a joint's origin, a face's name: any JSON.
            pick: Value,
        },
        // What Update Link would do now, nothing changed (mitcad#3643):
        // its components, lines and the items it would leave broken.
        "link_update_preview" => LinkUpdatePreview {
            /// The linked component (uid or name); left out: every linked
            /// design.
            #[serde(default)]
            component: Option<String>,
            /// The folder of relative link paths; left out: the design
            /// file's.
            #[serde(default)]
            base: Option<String>,
        },
        // The linked components whose file is not there, and whether one can
        // take a file (mitcad#7826, `components.rs`).
        "missing_links" => MissingLinks {
            /// The folder of relative link paths; left out: the design
            /// file's.
            #[serde(default)]
            base: Option<String>,
            /// Also the linked designs that link the same files, which are
            /// read for it.
            #[serde(default)]
            used_by: bool,
        },
        "link_path_check" => LinkPathCheck {
            /// The linked component (uid or name).
            component: String,
            path: String,
            #[serde(default)]
            base: Option<String>,
            /// The open design's file.
            #[serde(default)]
            design: Option<String>,
        },
        // The nests with their sheets' setups (mitcad#3362,
        // `cut_sheets/nest.rs`).
        "cam_nests" => CamNests,
        // The saved Positions of an assembly (mitcad#3395,
        // `assembly_positions.rs`).
        "assembly_positions" => AssemblyPositions,
        // What Discard History would remove, keep and leave alone
        // (mitcad#3720, `discard_history.rs`).
        "discard_history" => DiscardHistory(discard_history::DiscardHistoryQuery),
        // Symmetry Check: solid bodies' faces by their mirror images in a
        // plane (mitcad#3867, `print.rs`).
        "symmetry_check" => SymmetryCheck(print::SymmetryQuery),
        // The rows of a design to offer for chosen parts of it
        // (mitcad#3958, `components.rs`): the default row and those that
        // change a chosen part.
        "link_part_rows" => LinkPartRows {
            path: String,
            #[serde(default)]
            base: Option<String>,
            parts: mitcad_model::LinkPartsInput,
        },
        // The steps of one body's history, for the timeline's filter
        // (mitcad#3834, `body_clone.rs`).
        "body_timeline" => BodyTimeline(body_clone::BodyTimelineQuery),
        // Bodies and occurrences copied for a paste into any design
        // (mitcad#4094, `body_paste.rs`).
        "copy_bodies" => CopyBodies(body_paste::CopyBodiesQuery),
        // Mount Component: its preview, a mount face's holes and the
        // mounted components (mitcad#4345, `build.rs`).
        "build_mount_preview" => BuildMountPreview(Box<mitcad_model_build::BuildMountInput>),
        "build_mount_holes" => BuildMountHoles(build::MountHolesQuery),
        "build_mounts" => BuildMounts,
        // A simulation study's supports, loads and contacts drawn in the
        // view (mitcad#3881, `simulation.rs`).
        "simulation_glyphs" => SimulationGlyphs(Box<simulation::GlyphsQuery>),
        // One body meshed by the analysis mesher for its checks (mitcad#3881,
        // `simulation.rs`).
        "simulation_mesh_body" => SimulationMeshBody(simulation::MeshBodyQuery),
        // Thread libraries of one's own (mitcad#4520, `thread_library.rs`).
        "thread_library" => ThreadLibrary(thread_library::ThreadLibraryQuery),
        "thread_library_import" => ThreadLibraryImport(thread_library::ThreadImportQuery),
        // A shaft mounted into a hole: its preview (mitcad#4605, `build.rs`).
        "build_mount_shaft_preview" => BuildMountShaftPreview(Box<mitcad_model_build::BuildMountShaftInput>),
        // A project's design policy in an open design (mitcad#4973,
        // `project_policy.rs`).
        "project_policy" => ProjectPolicy,
        // Whether a sheet's shaded views paint the nearest face at each
        // point (mitcad#5141, `drawings.rs`).
        "drawing_shading_check" => DrawingShadingCheck(drawings::ShadingCheckQuery),
        // Optimize Design: the resources nothing uses, with their sizes
        // (mitcad#5143, `unused_resources.rs`).
        "unused_resources" => UnusedResources,
        // The window's movement level of components (mitcad#5279,
        // `movement_levels.rs`).
        "movement_level" => MovementLevel,
        // 2D drafting in a drawing's spaces (mitcad#4734, `drafting.rs`).
        "drafting_pick" => DraftingPick(drafting::DraftingPickQuery),
        "drafting_query" => DraftingWindow(drafting::DraftingWindowQuery),
        // The drafting command line's commands and aliases (mitcad#4735,
        // `drafting_line.rs`).
        "drafting_commands" => DraftingCommands,
        // Where a click at the pointer lands in a drawing's space
        // (mitcad#4738, `drafting_snap.rs`).
        "drafting_snap" => DraftingSnap(drafting_snap::DraftingSnapQuery),
        // Layers and the Properties palette of 2D drafting (mitcad#4743,
        // `drafting_layers.rs`).
        "drafting_layers" => DraftingLayers(drafting_layers::DraftingLayersQuery),
        "drafting_properties" => DraftingProperties(drafting_layers::DraftingPropertiesQuery),
        // The drafting view's tiles by chunk token (mitcad#4737,
        // `drafting_view.rs`).
        "drafting_view" => DraftingView(drafting_view::DraftingViewQuery),
        // The selection of a drawing's space with its grips and highlight
        // (mitcad#4739, `drafting_select.rs`).
        "drafting_selection" => DraftingSelection(drafting_select::DraftingSelectionQuery),
        // Text styles of 2D drafting (mitcad#4744, `drafting_text.rs`).
        "drafting_text_styles" => DraftingTextStyles(drafting_text::DraftingTextStylesQuery),
        // A drawing's blocks (mitcad#4747, `drafting_blocks.rs`).
        "drafting_blocks" => DraftingBlocks(drafting_blocks::DraftingBlocksQuery),
        // The drafting clipboard (mitcad#4750, `drafting_clip.rs`).
        "drafting_copy" => DraftingCopy(drafting_clip::DraftingCopyQuery),
        // A drawing's annotation scales (mitcad#4901,
        // `drafting_annotation.rs`).
        "drafting_scales" => DraftingScales(drafting_annotation::DraftingScalesQuery),
        // Where a drawing's shape fonts come from and their substitutions
        // (mitcad#4903, `drafting_fonts.rs`).
        "drafting_fonts" => DraftingFonts(drafting_fonts::DraftingFontsQuery),
        // A drawing's sheets' plot settings, its file's page setups and
        // plot style tables (mitcad#4749, `drafting_plot.rs`).
        "drafting_plot_setup" => DraftingPlotSetup(drafting_plot::DraftingPlotSetupQuery),
        // A drawing's dimension styles with their variables (mitcad#5031,
        // `drafting_dim_styles.rs`).
        "drafting_dim_styles" => DraftingDimStyles(drafting_dim_styles::DraftingDimStylesQuery),
        // A drawing's constraints and how their groups stand (mitcad#4753,
        // `drafting_constraints.rs`).
        "drafting_constraints" => DraftingConstraints(drafting_constraints::DraftingConstraintsQuery),
        // A drafting clip as the sketch's Paste preview draws it
        // (mitcad#4754, `drafting_sketch.rs`).
        "drafting_clip_outline" => DraftingClipOutline(drafting_sketch::DraftingClipOutlineQuery),
        // A drawing's external references and dynamic blocks (mitcad#4755,
        // `drafting_xref.rs`).
        "drafting_xrefs" => DraftingXrefs(drafting_xref::DraftingXrefsQuery),
        "drafting_dynamic_blocks" => DraftingDynamicBlocks(drafting_xref::DraftingDynamicBlocksQuery),
        // What a purge would remove (mitcad#4757, `drafting_purge.rs`).
        "drafting_purgeable" => DraftingPurgeable(drafting_purge::DraftingPurgeableQuery),
        // A drawing's image files and PDF pages (mitcad#5219,
        // `drafting_images.rs`).
        "drafting_images" => DraftingImages(drafting_images::DraftingImagesQuery),
        // A multiline text's codes as the editor's paragraphs and back
        // (mitcad#5222, `drafting_mtext.rs`).
        "drafting_mtext_format" => DraftingMTextFormat(drafting_mtext::DraftingMTextFormatQuery),
        "drafting_mtext_codes" => DraftingMTextCodes(drafting_mtext::DraftingMTextCodesQuery),

        // The file Open Reference opens (mitcad#5215, `drafting_xref_edit.rs`).
        "drafting_xref_file" => DraftingXrefFile(drafting_xref_edit::DraftingXrefFileQuery),

        // A drawing's named views and active view (mitcad#5226,
        // `drafting_views.rs`).
        "drafting_named_views" => DraftingNamedViews(drafting_views::DraftingNamedViewsQuery),

        // What the running drafting command's next step would do with the
        // pointer (mitcad#5542, `drafting_preview.rs`).
        "drafting_preview" => DraftingPreview(drafting_preview::DraftingPreviewQuery),

        // The scale and place of a window fitted into a frame, and a
        // space's extents, for the model space put on a sheet (mitcad#5584,
        // `drafting_viewports.rs`).
        "drafting_viewport_fit" => DraftingViewportFit(drafting_viewports::DraftingViewportFitQuery),
        "drafting_extents" => DraftingExtents(drafting_viewports::DraftingExtentsQuery),
        // Display States (mitcad#5530, `display_states.rs`).
        "display_states" => DisplayStates,
        // Dependencies of a design object both ways and the impact of a
        // change (mitcad#5752, `dependencies.rs`).
        "dependencies" => Dependencies(dependencies::DependenciesQuery),
        // The faces a feature identifies at the marker, which an appearance
        // that follows it paints (mitcad#5754, `feature_appearances.rs`).
        "feature_faces" => FeatureFaces {
            uid: FeatureUid,
        },
        // What a print appearance does on a body's faces (mitcad#6169,
        // `print_appearances.rs`).
        "print_appearance" => PrintAppearance(Box<print_appearances::PrintAppearanceQuery>),
        // A sketch's curves alone, for the Browser's rows of them
        // (mitcad#5714, `sketch_curves.rs`).
        "sketch_curves" => SketchCurves {
            uid: FeatureUid,
        },
        // Where a drag of a joint's offset snaps flush (mitcad#5789,
        // `joints.rs`).
        "joint_offset_snaps" => JointOffsetSnaps(Box<joints::JointOffsetSnapsQuery>),
        // Whether two origins are threaded ends, and their Gap
        // (mitcad#6756, `joints.rs`).
        "joint_gap" => JointGap(Box<joints::JointGapQuery>),
        // The blocks Insert can take from a DXF, DWG or MitCad file
        // (mitcad#5810, `drafting_blocks.rs`).
        "drafting_file_blocks" => DraftingFileBlocks(drafting_blocks::DraftingFileBlocksQuery),
        // A new drawing view as add_drawing_view would place it, for the
        // preview while it is placed (mitcad#5931, `drawing_view_preview.rs`).
        "drawing_view_preview" => DrawingViewPreview(drawing_view_preview::ViewPreviewQuery),
        // The threads modelled as grooves in a body (mitcad#5749,
        // `thread_recognition.rs`).
        "recognize_threads" => RecognizeThreads(thread_recognition::RecognizeThreadsQuery),
        // Design Instructions for AI assistants (mitcad#5776,
        // `design_instructions.rs`).
        "design_instructions" => DesignInstructions,
        "agent_instructions" => AgentInstructions,
        // Where a sketch lies, without its geometry, for the plane line of
        // the selection card and the tooltips (mitcad#5910,
        // `sketch_plane_def.rs`).
        "sketch_plane_def" => SketchPlaneDef {
            uid: FeatureUid,
        },
        // A drawing's layers, texts and unit for Insert Sheet Parts
        // (mitcad#5795, `sheet_parts.rs`).
        "sheet_source_info" => SheetSourceInfo(sheet_parts::SheetSourceInfoQuery),
        // A drawing view's parametric sketch with its geometry on the sheet
        // (mitcad#5811, `drawing_sketches.rs`).
        "drawing_sketch" => DrawingSketch(drawing_sketches::SketchQuery),
        // A sheet's leaders and offsets between its views, and the point
        // of a model space view's drafting a click takes (mitcad#5816,
        // `view_links.rs`).
        "drawing_links" => DrawingLinks(view_links::DrawingLinksQuery),
        "drafting_viewport_snap" => DraftingViewportSnap(view_links::DraftingViewportSnapQuery),
        // An offset's distance shown and typed (mitcad#6174).
        "drawing_link_distance" => DrawingLinkDistance(Box<view_links::DrawingLinkDistanceQuery>),
        // Mass property overrides (mitcad#5822, `mass_overrides.rs`).
        "mass_overrides" => MassOverrides,
        // The automatic centre mark or centreline at a point of a drawing's
        // view (mitcad#5933, `drawing_lines.rs`).
        "drawing_center_mark" => DrawingCenterMark(drawing_lines::CenterMarkQuery),
        // The rows of assembly constraints a refused change would move off,
        // for the application's question (mitcad#5818,
        // `constraint_questions.rs`).
        "constraint_question" => ConstraintQuestion,
        // What Quick Select's dialog offers for its choices (mitcad#5453,
        // `drafting_qselect_choices.rs`).
        "drafting_quick_select_choices" => DraftingQuickSelectChoices(drafting_qselect_choices::QuickSelectChoicesQuery),
        // What override_mass_properties would refuse of values still being
        // typed (mitcad#6172, `mass_overrides.rs`).
        "check_mass_properties" => CheckMassProperties(mass_overrides::CheckMassQuery),
        // Surface Type Analysis: faces by the type of their surface
        // (mitcad#5960, `surface_types.rs`).
        "surface_type_analysis" => SurfaceTypeAnalysis(surface_types::SurfaceTypeQuery),
        // The Bill of Materials as one supplier's order list (mitcad#6166,
        // `order_list.rs`).
        "order_list" => OrderList(order_list::OrderListQuery),
        // My Part Numbers, the user's own list (mitcad#6168,
        // `part_numbers.rs`).
        "my_part_numbers" => MyPartNumbers(part_numbers::PartNumbersQuery),
        // The body of a drawing's view under a point, as Hide Body and Hide
        // Component name it (mitcad#6258, `drawing_hidden_bodies.rs`).
        "drawing_body_at" => DrawingBodyAt(drawing_hidden_bodies::BodyAtQuery),
        // The sizes of retaining ring grooves and keyways for a shaft or a
        // bore (mitcad#6397, `shaft_grooves.rs`).
        "shaft_groove_sizes" => ShaftGrooveSizes(shaft_grooves::ShaftGrooveSizesQuery),
        // A print strength study's print values with where each comes from,
        // its material and the print's estimate (mitcad#5986).
        "simulation_print" => SimulationPrint(simulation::CheckQuery),
        // The blades found on a propeller study's bodies (mitcad#6074).
        "simulation_blade" => SimulationBlade(simulation::CheckQuery),
        // Airflow studies (mitcad#6076, `simulation_airflow.rs`).
        "simulation_airflow_estimate" => SimulationAirflowEstimate(simulation_airflow::EstimateQuery),
        "simulation_flow_lines" => SimulationFlowLines(simulation_airflow::LinesQuery),
        "simulation_vortices" => SimulationVortices(simulation_airflow::VorticesQuery),
        // Cooling studies (mitcad#6431, `simulation_cooling.rs`).
        "simulation_cooling_estimate" => SimulationCoolingEstimate(simulation_cooling::EstimateQuery),
        // The impeller read off a pump study's bodies (mitcad#6075).
        "simulation_impeller" => SimulationImpeller(simulation::CheckQuery),
        // The aircraft found on an aerodynamics study's bodies (mitcad#6073).
        "simulation_surfaces" => SimulationSurfaces(simulation::CheckQuery),
        // A test flight by control inputs over time, and the steady flight
        // with the aircraft's own motions (mitcad#6077,
        // `simulation_flight.rs`).
        "simulation_flight" => SimulationFlight(simulation_flight::FlightQuery),
        "simulation_flight_modes" => SimulationFlightModes(simulation_flight::ModesQuery),
        // A solved aircraft at any angle, speed and deflection (mitcad#6077,
        // `simulation_aerodynamics.rs`).
        "simulation_air_forces" => SimulationAirForces(simulation_aerodynamics::AirForcesQuery),
        // Loudspeaker studies (mitcad#7998, `simulation_loudspeaker.rs`).
        "loudspeaker_box" => LoudspeakerBox(simulation_loudspeaker::BoxQuery),
        "loudspeaker_crossover" => LoudspeakerCrossover(simulation_loudspeaker::CrossoverQuery),
        "loudspeaker_estimate" => LoudspeakerEstimate(simulation_loudspeaker::EstimateQuery),
        "loudspeaker_picture" => LoudspeakerPicture(simulation_loudspeaker::PictureQuery),
        // Flow studies' parameters, kept results and ranges (mitcad#6123,
        // `simulation_kept.rs`).
        "simulation_parameters" => SimulationParameters(simulation::CheckQuery),
        "simulation_comparison" => SimulationComparison(simulation::CheckQuery),
        "simulation_range" => SimulationRange(simulation_kept::RangeQuery),
        "simulation_range_estimate" => SimulationRangeEstimate(simulation_kept::RangeEstimateQuery),
        // The elements a study's sizes give, before any mesh (mitcad#6149,
        // `simulation_mesh.rs`).
        "simulation_mesh_estimate" => SimulationMeshEstimate(simulation_mesh::EstimateQuery),
        // Fatigue studies' S-N curves, and a load history read from a file
        // (mitcad#6150, `simulation_fatigue.rs`).
        "simulation_fatigue_curve" => SimulationFatigueCurve(simulation_fatigue::CurveQuery),
        "simulation_load_history" => SimulationLoadHistory(simulation_fatigue::HistoryQuery),
        // The Symbol Library (mitcad#6225, `symbols.rs`).
        "symbols" => Symbols(symbols::SymbolsQuery),
        "symbol_picture" => SymbolPicture(symbols::SymbolPictureQuery),
        "symbol_selection" => SymbolSelection(symbols::SymbolSelectionQuery),
        "symbol_origin" => SymbolOrigin(symbols::SymbolOriginQuery),
        "symbol_import" => SymbolImport(symbols::SymbolImportQuery),
        // Where Undo or Redo would leave a drawing's sheet (mitcad#6420,
        // `drawing_sheet_after.rs`).
        "drawing_sheet_after" => DrawingSheetAfter(drawing_sheet_after::SheetAfterQuery),
        // The drafted line, arc or circle a click on a model space view
        // picks (mitcad#6831, `drafting_viewport_curve.rs`).
        "drafting_viewport_curve" => DraftingViewportCurve(drafting_viewport_curve::ViewportCurveQuery),
        // An airfoil's profile as its panel's fields show it, also with a
        // designation set into them (mitcad#6184, `airfoil_profile.rs`).
        "airfoil_profile" => AirfoilProfile(airfoil_profile::AirfoilProfileQuery),
        // A rubber's constants, fitted to its curve or estimated
        // (mitcad#6434, `simulation_rubber.rs`).
        "rubber_fit" => RubberFit(simulation_rubber::RubberFitQuery),
        // A Bend Board feature's bends and hinges, or the previewed one's
        // (`bend_board.rs`).
        "bend_board" => BendBoard(bend_board::BendBoardQuery),
        // The boards a Bend Board bent and the shape each has
        // (`board_switch.rs`).
        "board_states" => BoardStates(board_switch::BoardStatesQuery),
        // The settings that would go with bodies taken off a study
        // (mitcad#7014, `simulation_bodies_off.rs`).
        "simulation_bodies_off" => SimulationBodiesOff(simulation_bodies_off::BodiesOffQuery),
        // A sheet part between its flat pattern and its finished shape
        // (mitcad#6759, `sheet_folding.rs`).
        "sheet_folding" => SheetFolding(sheet_folding::FoldingQuery),
        // The name a feature takes when none is given (mitcad#6699,
        // `default_feature_name.rs`).
        "default_feature_name" => DefaultFeatureName(default_feature_name::DefaultNameQuery),
        // Sheet rules kept in libraries (mitcad#6984,
        // `sheet_rules_library.rs`).
        "sheet_rules_library" => SheetRulesLibrary(sheet_rules_library::SheetRulesLibraryQuery),
        "sheet_rules_library_import" => SheetRulesLibraryImport(sheet_rules_library::SheetRulesImportQuery),
        // A wing's sections edited in a definition, and its numbers and
        // lines (mitcad#7196, `wings.rs`).
        "wing_sections" => WingSections(Box<wings::WingSectionsQuery>),
        "wing_info" => WingInfo(wings::WingInfoQuery),
        // A Wing Structure's ribs, spars and findings (mitcad#7196,
        // `wing_structures.rs`).
        "wing_structure_info" => WingStructureInfo(wing_structures::WingStructureInfoQuery),
        // Its parts with marks, stock and mass (mitcad#7785,
        // `wing_production.rs`).
        "wing_production" => WingProduction(wing_production::WingProductionQuery),
        // Two structures side by side (mitcad#7785, `wing_comparison.rs`).
        "wing_structure_comparison" => WingStructureComparison(wing_comparison::WingComparisonQuery),
        // Where a checked motion puts the occurrences at a position
        // (mitcad#7238, `interference_motion.rs`).
        "motion_pose" => MotionPose(interference_motion::MotionPoseQuery),
        // Flow data of a component, or of all the design uses (mitcad#7193,
        // `flow_data.rs`).
        "flow_data" => FlowData(flow_data::FlowDataQuery),
        // A custom thread's calculated profile (mitcad#7288, `threads.rs`).
        "thread_profile" => ThreadProfile(threads::ThreadProfileQuery),
        // A tolerance stack's gap by each method (mitcad#7237,
        // `tolerance_stack.rs`).
        "tolerance_stack" => ToleranceStack(tolerance_stack::ToleranceStackQuery),
        // Whether components can be made by their Manufacturing Methods
        // (mitcad#7292, `manufacturing_check.rs`).
        "manufacturing_check" => ManufacturingCheck(Box<manufacturing_check::ManufacturingQuery>),
        // What a save writes besides the design (mitcad#7241,
        // `export_on_save.rs`).
        "export_on_save" => ExportOnSave,
        // What deleting a selection of features takes, and what of it stays
        // (mitcad#7409, `delete_plan.rs`).
        "delete_plan" => DeletePlan(delete_plan::DeletePlanQuery),
        // What deleting a set of components, bodies, features and Build
        // operations takes, and the Build operations (mitcad#7845,
        // `delete_set.rs`).
        "delete_set_plan" => DeleteSetPlan(delete_set::DeleteSet),
        "build_operations" => BuildOperations(delete_set::OperationsQuery),
        // A 3D sketch's closed flat loops out of its sketch plane
        // (mitcad#7383, `spatial_profiles.rs`).
        "spatial_profiles" => SpatialProfiles(spatial_profiles::SpatialProfilesQuery),
        // What a propeller and its blade are, or the previewed one's
        // (mitcad#7254, `propellers.rs`).
        "propeller_blade" => PropellerBlade(propellers::PropellerBladeQuery),
        // The design's solids that are plates (`plates.rs`).
        "detect_sheet_parts" => DetectSheetParts(plates::DetectSheetPartsQuery),
        // A saw plan, and the sheet parts a new one starts with
        // (`cut_sheets/saw.rs`).
        "saw_plan" => SawPlan(cut_sheets::saw::SawPlanQuery),
        "saw_plan_parts" => SawPlanParts,
        // Steel frames (mitcad#7286, `frame_plates.rs`): the plates and a
        // preview of putting them, the welds a frame would get, and a coped
        // end unrolled.
        "build_frame_plates" => BuildFramePlates(Box<frame_plates::FramePlatesQuery>),
        "build_frame_welds" => BuildFrameWelds(Box<frame_plates::FrameWeldsQuery>),
        "cope_template" => CopeTemplate(frame_plates::CopeTemplateQuery),
        // Loudspeaker drivers' data of a component, or of all the design
        // uses (mitcad#7998, `driver_data.rs`).
        "driver_data" => DriverData(driver_data::DriverDataQuery),
        "driver_file" => DriverFile(driver_data::DriverFileQuery),
    }
}

fn names(names: &[String]) -> Value {
    json!(names)
}

/// The `unknown_fields` query (mitcad#1132): the top-level fields of the
/// design file the document was read from that this build did not read
/// (those a newer MitCad wrote, and `cam` when it could not be read,
/// mitcad#2581), with that file; with `path`, only those saving to `path`
/// drops (none for another file). `unreadable` names the known ones among
/// them that could not be read, with why; `message` says it in words when
/// there are any.
fn unknown_fields_json<K: Kernel>(doc: &Document<K>, path: Option<&str>) -> Value {
    let unknown = doc.unknown_fields();
    let (fields, message) = match path {
        Some(path) => (
            doc.fields_dropped_by_saving(std::path::Path::new(path)),
            unknown.dropping_warning(),
        ),
        None => (unknown.not_read(), Some(unknown.warnings().join("\n"))),
    };
    let unreadable: Vec<Value> = match &unknown.unreadable_cam {
        Some(reason) if fields.iter().any(|f| f == "cam") => {
            vec![json!({"field": "cam", "reason": reason})]
        }
        _ => Vec::new(),
    };
    let file = unknown.file.map(|f| f.display().to_string());
    let any = !fields.is_empty();
    let mut value = json!({"fields": fields, "file": file});
    if any {
        value["unreadable"] = json!(unreadable);
        if let Some(message) = message {
            value["message"] = json!(message);
        }
    }
    value
}

/// The JSON api of a document: commands, previews and queries
/// (`reference/README.md`). An extension trait (mitcad#777), so that the api can
/// live in a crate above the model; import it (or the [`prelude`]) to call
/// these methods on a [`Document`].
pub trait DocumentApi<K: Kernel> {
    /// Runs a JSON command, or an array of them in order (each its own undo
    /// step, stopping at the first failure). Returns the result as JSON.
    fn command(&mut self, json: &str) -> Result<String, ApiError>;

    /// Evaluates an `add_feature` or `edit_feature` command without
    /// committing it; the shapes are then available as preview handles.
    fn preview(&mut self, json: &str) -> Result<String, ApiError>;

    /// Answers a JSON query.
    fn query(&self, json: &str) -> Result<String, ApiError>;
}

impl<K: Kernel> DocumentApi<K> for Document<K> {
    fn command(&mut self, json: &str) -> Result<String, ApiError> {
        // The 2D drafting's dimensions drawn as the sheets' (mitcad#4745).
        mitcad_model_drawing::annotate::drafting::install();
        // The rows a refused change was asked about are the last command's
        // only (mitcad#5818, `constraint_questions.rs`).
        self.clear_asked_constraint_breaks();
        let value = read_json(json)?;
        // A hanging Flex item's runtime commands (mitcad#1713,
        // `flex_hang.rs`): they change the hanging item only, never the
        // design, and a step runs many times a second, so none of a design
        // change's work (the policy, the warnings and failures before and
        // after, the comments' places).
        if flex_hang::is_runtime_command(&value) {
            let command = parse(value, "flex command")?;
            return Ok(flex::run_flex_command(self, command)?.to_string());
        }
        // While the design is edited in place (mitcad#2321) each command
        // freezes what it refers to in the assembly around it.
        let mut frozen = Vec::new();
        let mut result = match value {
            Value::Array(commands) => {
                let mut results = Vec::with_capacity(commands.len());
                for (i, command) in commands.into_iter().enumerate() {
                    results.push(
                        edit_in_place::run_command(self, command, &mut frozen)
                            .map_err(|e| ApiError(format!("commands[{i}]: {e}")))?,
                    );
                }
                Value::Array(results)
            }
            command => edit_in_place::run_command(self, command, &mut frozen)?,
        };
        edit_in_place::add_notices(&mut result, frozen);
        // The comments' targets as the change left them (mitcad#1119): an
        // orphan keeps its last known place.
        self.settle_comments_now();
        Ok(result.to_string())
    }

    fn preview(&mut self, json: &str) -> Result<String, ApiError> {
        self.with_policy_checks(|doc| doc.checked_preview(json))
    }

    fn query(&self, json: &str) -> Result<String, ApiError> {
        // The 2D drafting's dimensions drawn as the sheets' (mitcad#4745).
        mitcad_model_drawing::annotate::drafting::install();
        let value = read_json(json)?;
        unfinished::refuse_query(self, &value)?;
        let query: Query = parse(value, "query").map_err(unfinished::without_hidden_names)?;
        let mut result = match query {
            Query::Document => {
                let context = self.parameters().context();
                // The timeline the user sees: without the assembly around a
                // design edited in place (mitcad#2353).
                let leading = self.in_place_leading();
                let mut value = json!({
                    "features": self.features().count() - leading,
                    "marker": self.marker().saturating_sub(leading),
                    "bodies": self.bodies().len(),
                    "undo": self.undo_label(),
                    "redo": self.redo_label(),
                    // The revision Redo brings back (mitcad#4622).
                    "redo_revision": self.redo_revision(),
                    "units": {"length": context.default_length_unit.symbol(),
                              "angle": context.default_angle_unit.symbol(),
                              // How lengths are shown (mitcad#3252).
                              "length_display": self.length_display().name(),
                              // The decimal places of sketch lengths in the
                              // design's unit and in each unit (mitcad#3401).
                              "sketch_length_decimals":
                                  self.sketch_length_decimals(context.default_length_unit),
                              "sketch_length_decimals_by_unit": mitcad_model::expr::LengthUnit::ALL
                                  .iter()
                                  .map(|unit| (unit.symbol().to_owned(),
                                               json!(self.sketch_length_decimals(*unit))))
                                  .collect::<serde_json::Map<String, Value>>(),
                              // Trailing zeros of sketch lengths, the places
                              // of sketch angles and their trailing zeros
                              // (mitcad#3618).
                              "sketch_length_trim": self.sketch_length_trim(),
                              "sketch_angle_decimals": self.sketch_angle_decimals(),
                              "sketch_angle_trim": self.sketch_angle_trim()},
                    "warnings": self.load_warnings(),
                    "undo_depth": self.undo_depth(),
                    // The Origin folder and Isolate (P9); only isolated
                    // items that are there at the marker.
                    "display": {"origin": self.display().origin, "isolated": self.isolation()},
                    // The saved state (P8).
                    "revision": self.revision(),
                    "modified": self.is_modified(),
                });
                // Modified by its opening alone (mitcad#7823).
                if self.only_opening_changed() {
                    value["names_replaced"] = json!(true);
                }
                // The formats a save writes besides the design (mitcad#7241),
                // while it writes any: the Browser's row.
                let exported = self.export_on_save().written();
                if !exported.is_empty() {
                    value["export_on_save"] = json!(exported);
                }
                // The Center of Mass marker (mitcad#1094), while there is one.
                if let Some(marker) = self.display().center_of_mass {
                    value["display"]["center_of_mass"] = json!({"visible": marker.visible});
                }
                // The drag that Undo or Redo takes before the design's own
                // step, while there is one (mitcad#7378).
                if let Some(step) = self.pose_undo_step() {
                    value["pose_undo"] = json!(step);
                }
                if let Some(step) = self.pose_redo_step() {
                    value["pose_redo"] = json!(step);
                }
                // Edited in place in a holder (mitcad#2321), while it is.
                if self.in_place_mode().is_some() {
                    value["in_place"] = edit_in_place::mode_json(self);
                }
                // View › Show of the whole design (mitcad#1287), while it
                // hides a kind.
                // Every kind and group by its key since mitcad#5530.
                let hidden = self.display().hidden;
                if !hidden.is_default() {
                    value["display"]["show"] = display_states::show_json(&hidden);
                }
                // What it hides in occurrences and below them
                // (mitcad#5530), by path, while it does.
                let scoped = display_states::scoped_json(self, &self.display().scoped);
                if scoped.as_object().is_some_and(|s| !s.is_empty()) {
                    value["display"]["scoped"] = scoped;
                }
                // The folders the components' own eyes hide (mitcad#1771),
                // while one does: by component, each folder shown or not;
                // the root's with its Annotations folder too (mitcad#2041).
                let folders = &self.display().folders;
                // The origins of a library's component are hidden without an
                // entry (mitcad#7679).
                let without_origins = self.components_without_origins();
                if !folders.is_empty() || !without_origins.is_empty() {
                    let mut shown = serde_json::Map::new();
                    let components: std::collections::BTreeSet<_> =
                        folders.keys().chain(&without_origins).copied().collect();
                    for component in &components {
                        let hidden = folders.get(component).copied().unwrap_or_default();
                        let mut entry = json!({
                            "bodies": !hidden.bodies,
                            "sketches": !hidden.sketches,
                            "construction": !hidden.construction,
                        });
                        if *component == mitcad_model::ids::ComponentUid::ROOT {
                            entry["annotations"] = json!(!hidden.annotations);
                        }
                        // Its origin and joint origins (mitcad#3997).
                        entry["origins"] = json!(!without_origins.contains(component));
                        // Its Joints folder while its eye shows it
                        // (mitcad#4351): hidden when left out.
                        if hidden.joints_shown {
                            entry["joints"] = json!(true);
                        }
                        shown.insert(component.to_string(), entry);
                    }
                    value["display"]["folders"] = Value::Object(shown);
                }
                // The sketches whose dimensions are drawn outside sketch
                // mode (mitcad#1772), while there are any.
                let sketch_dimensions = self.sketches_with_dimensions_shown();
                if !sketch_dimensions.is_empty() {
                    value["display"]["sketch_dimensions"] = json!(sketch_dimensions);
                }
                // The joints whose own eyes draw their frames (mitcad#4351),
                // while there are any.
                let shown_joints = self.joints_shown();
                if !shown_joints.is_empty() {
                    value["display"]["joints"] = json!(shown_joints);
                }
                // The occurrences whose Origin folder's eye draws their
                // component's origin (mitcad#6001), while there are any.
                let occurrence_origins = self.occurrence_origins_shown();
                if !occurrence_origins.is_empty() {
                    value["display"]["occurrence_origins"] = json!(occurrence_origins);
                }
                // The bodies and sketches the view does not pick, each in
                // one occurrence (mitcad#3244), while there are any.
                let unselectable = self.unselectable();
                if !unselectable.is_empty() {
                    value["display"]["unselectable"] = json!(unselectable);
                }
                // A hybrid assembly allowed without asking (mitcad#171).
                if self.hybrid_assembly() {
                    value["hybrid_assembly"] = json!(true);
                }
                // The parameters a limit changed (mitcad#665).
                let limited = limits::limited_parameters(self.parameters());
                if !limited.is_empty() {
                    value["limited_parameters"] = json!(limited);
                }
                let assembly = self.assembly();
                if !assembly.is_empty() {
                    value["components"] = json!(assembly.components.len());
                    value["occurrences"] = json!(assembly.occurrences.len());
                    value["active_component"] = json!(assembly.active);
                }
                value
            }
            Query::Timeline => self.timeline_json(),
            // Value inputs of command panels (U1, `evaluate.rs`).
            Query::Evaluate(query) => self.evaluate_json(&query)?,
            Query::FormulaHelp(query) => self.formula_help_json(&query)?,
            Query::PrintedFitParameters => mitcad_model::internal::print_fits::json(),
            Query::Parameters => {
                let params = self.parameters();
                // The features' own limits of the parameters' slots (mitcad#665).
                let intrinsic = self.intrinsic_limits();
                // The linked designs' parameters the driven dimensions of
                // linked projections measure (mitcad#5756).
                let sources = self.linked_source_parameters();
                Value::Array(
                    params
                        .iter()
                        .map(|p| {
                            let dependencies: Vec<String> =
                                p.dependencies().iter().map(|id| params.name(*id)).collect();
                            let mut value = json!({"name": p.name(), "expression": p.expression(),
                                   "unit": p.unit().to_string(), "value": p.value(),
                                   "text": p.formatted_value(DEFAULT_DECIMALS),
                                   "comment": p.comment(), "kind": p.kind().as_str(),
                                   "owner": params.owner(p.id()),
                                   "dependencies": dependencies});
                            // Published (`favorite` too), its type and its
                            // form properties (mitcad#2691).
                            parameter_forms::add_parameter_fields(self, p, &mut value);
                            // Its group, when it is in one (mitcad#2180).
                            if let Some(group) = self.state().shown_parameter_group(p.id()) {
                                value["group"] = json!(group);
                            }
                            // The table columns it looks values up in
                            // (mitcad#667): `Screws.dk`.
                            value["table_dependencies"] = json!(tables::table_dependencies(p));
                            if let Some(context) = p.expression_context() {
                                value["expression_units"] = json!({
                                    "length": context.default_length_unit.symbol(),
                                    "angle": context.default_angle_unit.symbol(),
                                });
                            }
                            // The Expression and Value cells of the
                            // parameters table (mitcad#2672): no unit the
                            // Unit column says already.
                            value["shown_expression"] = json!(p.shown_expression());
                            value["number_text"] = json!(p.formatted_number(DEFAULT_DECIMALS));
                            limits::add_fields(&mut value, p, intrinsic.get(&p.id()));
                            // Configurations (mitcad#797): an option, and the
                            // rules that use it.
                            let table = self.configurations();
                            if table.is_option(p.name()) {
                                value["option"] = json!(true);
                            }
                            let rules = table.rules_using(p.name());
                            if !rules.is_empty() {
                                value["rules"] = json!(rules);
                            }
                            // What keeps a user parameter from being
                            // deleted, in words (mitcad#2202).
                            if matches!(p.kind().as_str(), "user" | "linked") {
                                let users = self.state().parameter_users(p.name());
                                if !users.is_empty() {
                                    value["used_by"] = json!(users);
                                }
                            }
                            // The linked design's parameter it measures,
                            // shown beside its name (mitcad#5756).
                            if let Some(source) = sources.get(&p.id()) {
                                value["source_parameter"] = json!(source.name);
                                value["source_component"] = json!(source.component);
                            }
                            // The linked skeleton's parameter it follows
                            // (mitcad#6566).
                            if let Some(linked) = self.state().linked_parameter(p.id()) {
                                value["source_parameter"] = json!(linked.name);
                                value["source_component"] =
                                    json!(self.assembly().name(linked.component));
                                if linked.gone {
                                    value["source_gone"] = json!(true);
                                }
                            }
                            value
                        })
                        .collect(),
                )
            }
            Query::Bodies {
                properties,
                volumes,
                versions,
                bbox,
                bbox_known,
                last_features,
            } => {
                let mut bodies = self.bodies_json(properties, volumes)?;
                if versions {
                    self.add_body_versions(&mut bodies);
                }
                if bbox && !properties {
                    self.add_body_boxes(&mut bodies, &bbox_known);
                }
                if last_features {
                    let last = self.body_last_features();
                    for body in bodies.as_array_mut().into_iter().flatten() {
                        let feature = body["uid"]
                            .as_str()
                            .and_then(|uid| uid.parse::<BodyUid>().ok())
                            .and_then(|uid| last.get(&uid));
                        if let Some(feature) = feature {
                            body["last_feature"] = json!(feature);
                        }
                    }
                }
                bodies
            }
            Query::Profiles {
                hashes,
                sketch,
                measures,
                point,
                texts,
            } => {
                // One sketch's regions (mitcad#1269): by uid or name, as
                // other fields that take a sketch read it (mitcad#1107).
                let is_sketch = |def: &FeatureDef| matches!(def, FeatureDef::Sketch(_));
                let only = match sketch.as_deref() {
                    Some(text) => match self.feature_by_text(text, Some(&is_sketch))? {
                        Some(entry) if is_sketch(&entry.def) => Some(entry.uid),
                        Some(entry) => {
                            return Err(ApiError(format!(
                                "{text} is not a sketch: {} is a {}",
                                entry.uid,
                                entry.def.type_name()
                            )));
                        }
                        None => {
                            return Err(ApiError(format!(
                                "no sketch {text}: give a sketch's uid or name"
                            )));
                        }
                    },
                    None => None,
                };
                // Each sketch's outline set (mitcad#2194), found once: its
                // regions' keys, the keys of the face's leftover it leaves
                // out (mitcad#2903), and whether its closed curves cross.
                type Keys = std::collections::BTreeSet<mitcad_model::topo::RegionKey>;
                let mut outlines: std::collections::BTreeMap<
                    FeatureUid,
                    Option<(Keys, Keys, bool)>,
                > = std::collections::BTreeMap::new();
                // Each sketch's regions that belong to its texts, found once
                // (mitcad#7368): the texts whose ink a region is, then those
                // in whose letters it is an opening. A QR code is no text of
                // letters: its regions are left out.
                type OfTexts =
                    std::collections::BTreeMap<mitcad_model::topo::RegionKey, [Vec<String>; 2]>;
                let mut text_regions: std::collections::BTreeMap<FeatureUid, OfTexts> =
                    std::collections::BTreeMap::new();
                // Its parts' times (mitcad#5649: 0.3 to 0.45 s on the
                // window's thread at each refresh of a dense design).
                let started = std::time::Instant::now();
                let mut outline_time = std::time::Duration::ZERO;
                let mut hash_time = std::time::Duration::ZERO;
                let listed = self.profiles();
                let list_time = started.elapsed();
                let answer = Value::Array(
                    listed
                        .into_iter()
                        .filter(|p| only.is_none_or(|uid| p.sketch == uid))
                        .filter(|p| {
                            point.is_none_or(|point| {
                                self.profile_region(p.sketch, &p.region)
                                    .is_some_and(|(_, region)| region.encloses(point))
                            })
                        })
                        .map(|p| {
                            let sketch_name = self.feature(p.sketch).map(|f| f.name.clone());
                            // The sketch's component, C0 for the root's
                            // (mitcad#3642: a profile command takes a
                            // region by itself only of the active one).
                            let component = self
                                .feature(p.sketch)
                                .map(|f| f.component)
                                .unwrap_or_default();
                            let mut value = json!({"sketch": p.sketch, "sketch_name": sketch_name,
                                               "component": component,
                                               "region": p.region, "consumed": p.consumed});
                            if p.face_bounded {
                                value["face_bounded"] = json!(true);
                            }
                            // In its sketch's outline set or not (a hole,
                            // which Show profiles leaves unfilled), or the
                            // sketch's closed curves cross (mitcad#2194).
                            let outline_started = std::time::Instant::now();
                            let outline = outlines.entry(p.sketch).or_insert_with(|| {
                                self.sketch_output(p.sketch).map(|o| {
                                    let set = o.outline_set();
                                    let keys = |list: &[usize]| -> Keys {
                                        list.iter()
                                            .map(|&i| o.region_info[i].profile.key.clone())
                                            .collect()
                                    };
                                    (keys(&set.regions), keys(&set.leftover), set.crossing)
                                })
                            });
                            outline_time += outline_started.elapsed();
                            // The face's leftover bounded by the outline
                            // projected when the sketch was made has no
                            // `outline`, as a face-bounded region
                            // (mitcad#2903).
                            match outline {
                                Some((_, _, true)) => value["curves_cross"] = json!(true),
                                Some((keys, leftover, false))
                                    if !p.face_bounded && !leftover.contains(&p.region) =>
                                {
                                    value["outline"] = json!(keys.contains(&p.region));
                                }
                                _ => {}
                            }
                            if texts {
                                let of = text_regions.entry(p.sketch).or_insert_with(|| {
                                    let mut found = OfTexts::new();
                                    let (Some(o), Some(FeatureDef::Sketch(def))) = (
                                        self.sketch_output(p.sketch),
                                        self.feature(p.sketch).map(|f| &f.def),
                                    ) else {
                                        return found;
                                    };
                                    for text in def.texts.iter().filter(|t| t.code.is_none()) {
                                        let parts = o.text_parts(text.id);
                                        for (role, regions) in
                                            [parts.ink, parts.openings].iter().enumerate()
                                        {
                                            for region in regions {
                                                found
                                                    .entry(region.profile.key.clone())
                                                    .or_default()[role]
                                                    .push(format!("t{}", text.id.0));
                                            }
                                        }
                                    }
                                    found
                                });
                                if let Some([ink, openings]) = of.get(&p.region) {
                                    if !ink.is_empty() {
                                        value["text_ink"] = json!(ink);
                                    }
                                    if !openings.is_empty() {
                                        value["text_openings"] = json!(openings);
                                    }
                                }
                            }
                            // Its area and centre (sketch coordinates), to
                            // tell regions apart without their keys
                            // (mitcad#1587).
                            if measures
                                && let Some((_, region)) = self.profile_region(p.sketch, &p.region)
                            {
                                let (area, center) = region.area_and_centre();
                                let round = |x: f64| (x * 1e6).round() / 1e6 + 0.0;
                                value["area"] = json!(round(area));
                                value["center"] = json!([round(center[0]), round(center[1])]);
                                // Its box, for the direction of its longer
                                // side (Living Hinge's Angle, mitcad#7214).
                                let points = region
                                    .loops
                                    .iter()
                                    .flat_map(|l| &l.segments)
                                    .flat_map(|s| s.geometry.sample());
                                let (min, max) = points.fold(
                                    ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
                                    |(min, max), p| {
                                        (
                                            [min[0].min(p[0]), min[1].min(p[1])],
                                            [max[0].max(p[0]), max[1].max(p[1])],
                                        )
                                    },
                                );
                                value["box"] = json!([min.map(round), max.map(round)]);
                            }
                            if hashes {
                                // Kept per sketch evaluation (mitcad#5714:
                                // 0.2 s for a dense design's 6 to 11
                                // profiles at every roll and refresh).
                                let hash_started = std::time::Instant::now();
                                let hash = self.kept_profile_hash(
                                    p.sketch,
                                    &p.region,
                                    mitcad_model::ProfileHashKind::Region,
                                    || {
                                        self.profile_region(p.sketch, &p.region)
                                            .map(|(frame, region)| profile_hash(&frame, region))
                                    },
                                );
                                value["hash"] = json!(hash);
                                hash_time += hash_started.elapsed();
                            }
                            value
                        })
                        .collect(),
                );
                log_profiles_query(
                    started.elapsed(),
                    answer.as_array().map_or(0, Vec::len),
                    list_time,
                    outline_time,
                    hash_time,
                );
                answer
            }
            Query::AutoselectProfiles => json!(self.autoselect_profiles()),
            Query::SheetState { body } => self.sheet_state_json(body),
            Query::SheetRules { feature } => self.sheet_rules_json(feature),
            Query::Feature { uid, brief } => {
                let entry = self
                    .feature(uid)
                    .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?;
                let params = self.parameters();
                // A sketch without its items with `brief` (mitcad#5495): a
                // dense drawing's tens of thousands are neither copied nor
                // written out for a card that reads what it lies on.
                let brief_def = match &entry.def {
                    FeatureDef::Sketch(sketch) if brief => Some(FeatureDef::Sketch(sketch.brief())),
                    _ => None,
                };
                let def = brief_def
                    .as_ref()
                    .unwrap_or(&entry.def)
                    .map_params(&mut |_, id| Ok::<_, ()>(params.name(*id)))
                    .expect("names never fail");
                let status = self.status(uid);
                let warnings = self.warnings(uid);
                let infos = self.infos(uid);
                let note = self.import_note(uid);
                // Its notices and level (mitcad#1040); `error` only for a
                // failure, `warnings` for one release beside the notices.
                // The notices in plain words, their places by name
                // (mitcad#1327).
                let mut notices = feature_notices_placed(
                    status,
                    warnings,
                    infos,
                    note,
                    uid,
                    self.warning_places(uid),
                );
                // What its panel points out while it is open (mitcad#1914):
                // information that does not count in its level.
                let remarks = remark_notices(self.remarks(uid), uid);
                notices.extend(remarks.iter().cloned());
                let mut value = json!({"uid": uid, "name": entry.name, "type": entry.def.type_name(),
                       "suppressed": entry.suppressed,
                       "status": status.map(|s| noted_status(Some(s), warnings, note)),
                       "error": status.and_then(FeatureStatus::error),
                       "level": feature_level(status, warnings, infos, note).map(NoticeLevel::as_str),
                       "def": def});
                // Its place in the timeline the user sees, as
                // reorder_feature takes it (mitcad#4374).
                if let Some(position) = self.state().position(uid) {
                    value["index"] = json!(position.saturating_sub(self.in_place_leading()));
                }
                if !notices.is_empty() {
                    value["notices"] = notice::to_json(&notices);
                }
                if !warnings.is_empty() {
                    value["warnings"] = json!(warnings);
                }
                if !infos.is_empty() {
                    value["infos"] = json!(infos);
                }
                add_remarks(&mut value, &remarks);
                // Profiles deleted from their sketch, which an edit panel
                // leaves out (mitcad#1264).
                let missing = self.missing_profiles(uid);
                if !missing.is_empty() {
                    value["missing_profiles"] = json!(missing);
                }
                // What the importer said about it (mitcad#170).
                if let Some(note) = note {
                    value["import"] = json!(note);
                }
                if !entry.component.is_root() {
                    value["component"] = json!(entry.component);
                }
                if let Some(visible) = self.feature_shown(uid) {
                    value["visible"] = json!(visible);
                    value["visible_set"] = json!(self.feature_visible(uid).is_some());
                }
                // A construction plane's or axis's display size and Keep
                // Screen Size (mitcad#4634), which its edit panel loads
                // while the timeline is rolled back.
                if let Some(size) = self.datum_display_size(uid) {
                    value["display_size"] = json!(size);
                }
                if self.datum_screen_size(uid) {
                    value["screen_size"] = json!(true);
                }
                if let Some(folder) = components::feature_folder(self, uid) {
                    value["folder"] = json!(folder);
                }
                self.add_suppressed_when(uid, &mut value);
                // A hole's number of holes (mitcad#4873): on every point of
                // its sketch, that sketch's points, which its edit panel's
                // line gives.
                if let FeatureDef::Hole(hole) = &entry.def {
                    value["holes"] = json!(hole.count_with(|sketch| {
                        match self.feature(sketch).map(|entry| &entry.def) {
                            Some(FeatureDef::Sketch(def)) => Some(def),
                            _ => None,
                        }
                    }));
                }
                value
            }
            Query::Faces(query) => self.faces_json(&query)?,
            Query::Edges(query) => self.edges_json(&query)?,
            Query::Report => {
                let mut value = json!({
                    "timeline": self.timeline_json(),
                    "bodies": self.bodies_json(true, false)?,
                });
                if !self.assembly().is_empty() {
                    value["components"] = self.components_json();
                    value["instances"] =
                        self.instances_json(&components::InstancesQuery::everything())?;
                }
                value
            }
            Query::Datums(query) => self.datums_json(&query),
            Query::Datum(query) => self.datum_json(&query)?,
            Query::Properties(query) => self.properties_json(&query)?,
            Query::Measure(query) => self.measure_json(&query)?,
            Query::Interference(query) => self.interference_json(&query)?,
            Query::Section(query) => self.section_json(&query)?,
            Query::SectionPlane(query) => {
                let plane = self.section_plane(&query).map_err(ApiError)?;
                let occurrence = self
                    .analysis_plane_occurrence(&query.plane, query.occurrence.as_ref())
                    .map_err(ApiError)?;
                let mut answer = json!({"origin": plane.origin, "normal": plane.normal,
                    "occurrence": occurrence});
                // The axis turned about (mitcad#823), in design coordinates:
                // the Axis, else the axis of a face round about one or of a
                // circular edge picked as the plane (mitcad#1769), which
                // has no occurrence of its own.
                if let Some(axis) = self.section_turn_axis(&query).map_err(ApiError)? {
                    answer["axis"] = json!({"origin": axis.origin, "direction": axis.direction});
                    if let Some(reference) = &query.axis {
                        let axis_occurrence = self
                            .analysis_axis_occurrence(reference, query.axis_occurrence.as_ref())
                            .map_err(ApiError)?;
                        answer["axis_occurrence"] = json!(axis_occurrence);
                    }
                }
                answer
            }
            Query::CompareStep(query) => self.compare_step_json(&query)?,
            Query::Threads {
                cosmetic,
                linked,
                bodies,
            } => match (linked, bodies) {
                (true, bodies) => self.linked_threads_json(bodies.as_ref()),
                (false, None) => self.threads_json_of(cosmetic),
                (false, Some(_)) => {
                    return Err(ApiError(
                        "`bodies` goes with `linked` in the threads query".to_owned(),
                    ));
                }
            },
            // Answered as before while nothing it is made from changed
            // (mitcad#679).
            Query::Sketch { uid } => return self.sketch_answer(uid),
            Query::Components => self.components_json(),
            Query::Instances(query) => self.instances_json(&query)?,
            // Browser and timeline (U3).
            Query::Dependents { uid } => {
                let dependents: Vec<Value> = self
                    .feature_dependents(uid)?
                    .into_iter()
                    .map(|d| {
                        let name = self.feature(d).map(|f| f.name.clone());
                        json!({"uid": d, "name": name})
                    })
                    .collect();
                // The setups and operations that use what would go
                // (mitcad#7223).
                let cam = dependencies::cam_users_json(self, uid)?;
                let mut answer = json!({"dependents": dependents});
                if !cam.is_empty() {
                    answer["cam"] = Value::Array(cam);
                }
                answer
            }
            Query::CanReorder { uid, index } => {
                match self.check_reorder(uid, index + self.in_place_leading()) {
                    Ok(()) => json!({"ok": true}),
                    Err(error) => json!({"ok": false, "error": error.to_string()}),
                }
            }
            // Named views (U5).
            Query::NamedViews => json!(self.named_views()),
            // Recompute speed (P10).
            Query::RecomputeTimes => self.recompute_times_json(),
            // Small UI gaps and metric defaults (P9, P11).
            Query::ThreadSizes {
                standard,
                library,
                project,
            } => {
                let mut sizes = threads::thread_sizes_json(standard);
                // Library sizes of one's own (mitcad#4520).
                if library {
                    sizes["library"] = thread_library::library_sizes_json(self, project.as_deref());
                }
                sizes
            }
            Query::DxfInfo { path } => sketch::dxf_info_json(&path)?,
            // The caches (P7d).
            Query::Cache { disk } => self.cache_json(disk),
            // Saving a version (P12d).
            Query::ChangesSinceSaved => {
                let steps = self.changes_since_saved();
                json!({"known": steps.is_some(), "steps": steps.unwrap_or_default()})
            }
            // Analyses kept in the document (mitcad#41).
            Query::Analyses => self.analyses_json(),
            // Appearances (mitcad#46).
            Query::Appearances { ids } => self.appearances_json_of(ids.as_deref()),
            Query::AppearanceImage { id, map } => {
                self.appearance_image_json(&id, map.as_deref())?
            }
            // Render settings (mitcad#47).
            Query::RenderSettings => self.render_settings_json(),
            // Joints between occurrences (mitcad#55).
            Query::Joints { dof } => self.joints_json(dof),
            Query::JointDof(query) => self.joint_dof_json(&query)?,
            Query::JointDrag(query) => self.joint_drag_json(&query)?,
            Query::JointFrame(query) => self.joint_frame_json(&query)?,
            // Configuration tables and library parts (mitcad#64).
            Query::Configurations { rules } => self.configurations_json(rules),
            Query::LibraryParts => self.library_parts_json(),
            Query::PartsList {
                properties,
                group_identical,
                kind,
                bom_structure,
                view,
                welds,
                order,
                equal_parts,
            } => welds::with_welds(
                self,
                welds,
                order_list::parts_list_answer(
                    self,
                    &properties,
                    group_identical,
                    &kind,
                    &bom_structure,
                    view.as_deref(),
                    libraries::RowExtras { order, equal_parts },
                )?,
            ),
            // Assembly constraints (mitcad#148).
            Query::ConstraintRow(query) => self.constraint_row_json(&query)?,
            // Move Features into a Component (mitcad#171).
            Query::MoveToComponent(selection) => self.move_plan_json(&selection)?,
            Query::FeatureReferences(query) => self.feature_references_json(&query),
            // A 3D sketch's profile out of its sketch plane by its own name
            // (mitcad#7383), never the nearest region in the plane.
            Query::Profile { sketch, region } if self.spatial_loop(sketch, &region).is_some() => {
                json!({"sketch": sketch, "region": region, "exact": true, "regions": [region]})
            }
            Query::Profile { sketch, region } => match self.profile_pieces(sketch, &region) {
                Some((_, found, exact)) => json!({"sketch": sketch, "region": found[0].key,
                                                  "exact": exact,
                                                  "regions": found.iter().map(|r| &r.key)
                                                      .collect::<Vec<_>>()}),
                None => Value::Null,
            },
            // Sheet-metal Flat Patterns (mitcad#208).
            Query::FlatPattern { body } => self.flat_pattern_json(body),
            Query::FlatPoint { body, flat, model } => {
                self.flat_point_json(body, flat, model).map_err(ApiError)?
            }
            Query::SheetReference {
                body,
                blank_at: Some(blank_at),
                ..
            } => self
                .sheet_blank_place_json(body, blank_at)
                .map_err(ApiError)?,
            Query::SheetReference {
                body,
                face,
                edge,
                at,
                boundary,
                blank_at: None,
            } => self
                .sheet_reference_kept_json(
                    body,
                    face.as_deref(),
                    edge.as_deref(),
                    at,
                    boundary.as_ref(),
                )
                .map_err(ApiError)?,
            Query::SheetSeam {
                body,
                stationary,
                moving,
            } => self
                .sheet_seam_json(body, stationary, moving)
                .map_err(ApiError)?,
            Query::SheetBodies => self.sheet_bodies_json(),
            Query::SheetCornerEdges { body, corners } => self
                .sheet_corner_edges_json(body, &corners)
                .map_err(ApiError)?,
            Query::Policy(query) => self.policy_query_json(&query)?,
            Query::Policies => self.policies_json()?,
            Query::SketchSupports(query) => self.sketch_supports_json(&query)?,
            // Moving an occurrence to another parent (mitcad#219).
            Query::ReparentOccurrence(query) => self.reparent_json(&query)?,
            // Body edges and vertices in a sketch's plane (mitcad#256).
            Query::PlaneGeometry {
                sketch,
                out_of_plane,
                section,
            } => self.plane_geometry_json(sketch, out_of_plane, section)?,
            // Tangent chains of edges and faces (mitcad#290).
            Query::TangentChains(query) => self.tangent_chains_json(&query)?,
            // A thread's default end chamfer (mitcad#304).
            Query::ThreadChamfer(query) => threads::thread_chamfer_json(&query)?,
            // The BUILD tab (mitcad#375).
            Query::BuildPreview(fields) => self.build_preview_json(fields)?,
            Query::BuildParts => self.build_parts_json(),
            Query::BuildJunctions(query) => self.build_junctions_json(&query)?,
            Query::BuildCutList(query) => self.build_cut_list_json(&query)?,
            Query::BuildEndMeets(query) => self.build_end_meets_json(&query)?,
            Query::BuildHost => self.host_json(),
            // The library parts the design uses (mitcad#418).
            Query::LibraryUsage => self.library_usage_json(),
            // Motion studies and contact sets (mitcad#454).
            Query::MotionStudies => self.motion_studies_json(),
            Query::StudyValues(query) => self.study_values_json(&query)?,
            Query::ContactSets => self.contact_sets_json(),
            Query::ContactCheck => self.contact_check_json()?,
            Query::MotionLinkOffset(query) => self.motion_link_offset_json(*query)?,
            // Bodies moved into another component (mitcad#465).
            Query::TransferBodies(query) => self.transfer_plan_json(&query)?,
            // Gears (mitcad#472).
            Query::GearValues(query) => self.gear_values_json(&query)?,
            Query::GearLink(query) => self.gear_link_json(&query),
            // An SVG drawing (mitcad#473).
            Query::SvgInfo { path } => sketch::svg_info_json(&path)?,
            // Typed property sets (mitcad#496).
            Query::PropertySets(query) => self.property_sets_json(&query)?,
            Query::PropertyTypes => self.property_types_json(),
            Query::PropertySearch(query) => self.property_search_query_json(&query)?,
            // Mount frames (mitcad#525).
            Query::MountFrames(query) => self.mount_frames_json(&query)?,
            Query::MountPreview(query) => self.mount_preview_json(*query)?,
            // Pulleys (mitcad#562).
            Query::PulleyValues(query) => self.pulley_values_json(&query)?,
            // Printable bearings (mitcad#577).
            Query::BearingValues(query) => self.bearing_values_json(&query)?,
            Query::BearingSizes(query) => self.bearing_sizes_json(&query)?,
            // Seats on shafts (mitcad#578).
            Query::SeatFrame(query) => self.seat_frame_json(&query)?,
            // Print Analysis (mitcad#620).
            Query::PrintOverhangs(query) => self.print_overhangs_json(&query)?,
            Query::PrintThickness(query) => self.print_thickness_json(&query)?,
            Query::PrintEstimate(query) => self.print_estimate_json(&query)?,
            // Materials (mitcad#640).
            Query::Materials => self.materials_json(),
            Query::BodyMaterial(query) => self.body_material_query(&query)?,
            Query::MaterialConflicts(query) => self.material_conflicts_json(&query)?,
            Query::PrintKeys(query) => materials::print_keys_json(&query)?,
            // Print profiles and settings (mitcad#640).
            Query::PrintProfiles => self.print_profiles_json(),
            Query::PrintSettings(query) => self.print_settings_query(&query)?,
            Query::BuildVolume => self.build_volume_json(),
            Query::PrintLibrary(query) => self.print_library_query(&query),
            // Placement by picked geometry, Gear Pair and Belt Drive (mitcad#656).
            Query::PlaceFrame(query) => self.place_frame_json(&query)?,
            Query::GearPair(query) => self.gear_pair_json(&query)?,
            Query::BeltDrive(query) => self.belt_drive_json(&query)?,
            Query::BeltCheck(query) => self.belt_check_json(&query)?,
            // Choosable materials and profiles where they live (mitcad#655).
            Query::LibraryItems(query) => self.library_items_query(&query)?,
            // Measurement objects (mitcad#649).
            Query::Measurements { measure_hidden } => self.annotations_json(measure_hidden),
            // Annotations (mitcad#702).
            Query::Annotations { measure_hidden } => self.annotations_json(measure_hidden),
            Query::GeometricCharacteristics => annotations::geometric_characteristics_json(),
            Query::NextDatumLetter => {
                json!({"letter": self.next_datum_letter().map_err(ApiError)?})
            }
            // The parameters as CSV (mitcad#666).
            Query::ParametersCsv(query) => self.parameters_csv_json(&query),
            Query::ParametersCsvPreview(query) => self.parameters_csv_preview_json(&query)?,
            // Purge volumes on filament changes (mitcad#705).
            Query::PurgeVolumes(query) => self.purge_volumes_query(&query)?,
            Query::PurgeDefaults(query) => purge_volumes::purge_defaults_query(&query)?,
            // Drawings kept in the design (mitcad#707).
            Query::Drawings => self.drawings_json(),
            Query::Drawing(query) => self.drawing_json(&query)?,
            Query::DrawingPick(query) => self.drawing_pick_json(&query)?,
            Query::DrawingTemplates(query) => self.drawing_templates_json(&query),
            // Copy of sketch geometry for a paste (mitcad#788).
            Query::SketchFragment(query) => self.sketch_fragment_json(&query)?,
            // Image references (mitcad#782).
            Query::ImageReferences => self.image_references_json(),
            Query::ImageReferenceImage { name } => self.image_reference_image_json(&name)?,
            Query::ImageReferenceOutline(query) => self.image_outline_json(&query)?,
            Query::ImageInfo { path } => image_references::image_info_json(&path)?,
            // An installed slicer's user presets (mitcad#830).
            Query::SlicerPresets(query) => self.slicer_presets_query(&query)?,
            // Configurations (mitcad#797).
            Query::Configure(query) => self.configure_json(&query)?,
            Query::CheckRules(query) => self.check_rules_json(&query),
            // Tables of data that expressions look values up in (mitcad#667).
            Query::Tables(query) => self.tables_json(&query)?,
            // A table as CSV (mitcad#804).
            Query::TableCsv(query) => self.table_csv_json(&query)?,
            Query::TableCsvPreview(query) => self.table_csv_preview_json(&query)?,
            // Cut sheets (mitcad#853).
            Query::CutSheet(query) => self.cut_sheet_json(&query)?,
            // The height of the annotations' texts (mitcad#894).
            Query::AnnotationTextHeight => self.annotation_text_height_json(),
            // Clearance holes and head recesses by screw size (mitcad#903).
            Query::HoleSizes(query) => hole_sizes::hole_sizes_json(&query)?,
            // A Fillet's or Chamfer's picked edges kept with its result
            // (mitcad#957).
            Query::FeatureInputs(query) => feature_inputs::feature_inputs_json(self, &query)?,
            // A configuration table's rows as CSV (mitcad#1044).
            Query::ConfigurationRowsCsv => self.configuration_rows_csv_json(),
            Query::ConfigurationRowsCsvPreview(query) => {
                self.configuration_rows_csv_preview_json(&query)?
            }
            // The Make tab's Browser markers (mitcad#1049).
            Query::MakeDifferences => self.make_differences_json(),
            Query::SaveComponentAsDesign(query) => self.save_component_json(&query)?,
            // The Center of Mass marker (mitcad#1094).
            Query::CenterOfMass => self.center_of_mass_json()?,
            // The design's summary and statistics (mitcad#1088).
            Query::DesignProperties => self.design_properties_json(),
            // Comments (mitcad#1119).
            Query::Comments(query) => self.comments_json(&query)?,
            Query::CommentAttachment(query) => self.comment_attachment_json(&query)?,
            // The fields of a newer MitCad's design that were not read
            // (mitcad#1132).
            Query::UnknownFields { path } => unknown_fields_json(self, path.as_deref()),
            // Dimension spacing (mitcad#1173).
            Query::DrawingSnap(query) => self.drawing_snap_json(&query)?,
            // Print plates (mitcad#1050).
            Query::PrintPlates(query) => self.print_plates_query(&query),
            Query::PlateLayout(query) => self.plate_layout_query(&query)?,
            // Material properties, the dataset and files (mitcad#1213).
            Query::MaterialUnits(query) => self.material_units_json(&query)?,
            Query::MaterialDataset(query) => materials::material_dataset_json(&query)?,
            Query::ExportMaterials(query) => self.export_materials_json(&query)?,
            Query::FileStructure { path } => {
                // And whether import_file wraps it in a component by
                // default (mitcad#1629), and whether the design has content
                // (a design file of another format comes in as a component
                // or as a new design, the app's Where to Import, mitcad#1894).
                // And whether a STEP file has annotations as data, which
                // import_file brings in (mitcad#7236).
                let contents = mitcad_model::exchange::step_contents(&path)?;
                json!({
                    "assembly": contents.assembly,
                    "annotations": contents.annotations,
                    "wrap": self.import_wraps_by_default(&path),
                    "content": self.has_content(),
                })
            }
            // A sheet's visible corners (mitcad#1338).
            Query::DrawingCorners(query) => self.drawing_corners_json(&query)?,
            // Linked designs' files that changed (mitcad#1416).
            Query::Links { base } => components::links_json(self, base.as_deref()),
            Query::FeatureCurves => feature_curves::feature_curves_json(self),
            // The closed loop of a sketch curve (mitcad#1541).
            Query::SketchLoop(query) => sketch_loop::sketch_loop_json(self, &query)?,
            // 3D sketches (mitcad#1522).
            Query::Sketch3d { uid, path } => {
                let mut value = self.sketch3d_json(uid)?;
                // A path's route (mitcad#1527).
                if let Some(path) = path {
                    value["route"] = self.sketch3d_route_json(uid, &path);
                }
                value
            }
            Query::DesignReview(query) => design_review::review(self, &query)?,
            Query::PrintMinGap(query) => self.print_min_gap_json(&query)?,
            // Filament changes at print heights (mitcad#1596).
            Query::FilamentChanges(query) => filament_changes::query(self, &query)?,
            // The print colours and rings Send to Slicer draws (mitcad#1643).
            Query::FilamentChangePreview(query) => filament_changes::preview(self, &query)?,
            // A key of a sketch's plane_geometry answer (mitcad#1646).
            Query::PlaneGeometryKey { sketch } => self.plane_geometry_key_json(sketch)?,
            // Animate Joint's frames without a recompute (mitcad#1701).
            Query::JointPoses(query) => self.joint_poses_json(&query)?,
            // Flex items and end ports (mitcad#1713).
            Query::Flex(query) => flex::flex_json(self, &query)?,
            Query::FlexItems => flex::flex_items_json(self),
            Query::EndPorts(query) => flex::end_ports_json(self, &query)?,
            Query::FlexTypes(query) => flex::flex_types_json(&query),
            // The Flex item that hangs (mitcad#1713).
            Query::FlexHang => flex_hang::query_json(self),
            // The direction of gravity and the Flex item that hangs (mitcad#1713).
            Query::Gravity => gravity::gravity_json(self),
            // CAM (mitcad#1013).
            Query::CamSetups => {
                let mut answer = self.cam_setups_json();
                // A setup of a nest that is out of date says so
                // (mitcad#7222).
                cut_sheets::nest::mark_setups(self, &mut answer);
                answer
            }
            Query::CamSetupWork(query) => cam::setup_work(self, query)?,
            Query::CamHeightOf(query) => cam::height_of(self, query)?,
            Query::CamOperations(query) => cam::operations(self, &query)?,
            Query::CamToolpaths(query) => cam::toolpaths(self, &query)?,
            Query::CamPost(query) => cam::post(self, &query)?,
            Query::CamPointsPath(query) => cam::points_path(self, &query)?,
            Query::CamHoles(query) => cam::holes(self, &query)?,
            Query::CamMachines => self.cam_machines_json(),
            Query::CamDialects => cam::dialects(self),
            Query::CamLibrary(query) => cam::library_json(self, &query),
            // The stock simulation (mitcad#1013, phase 3).
            Query::CamSimulate(query) => cam::simulate(self, query)?,
            Query::CamTimeline(query) => cam::timeline(self, &query)?,
            Query::CamSetupSheet(query) => cam::setup_sheet(self, &query)?,
            Query::CamSetupSheetLabels => self.cam_setup_sheet_labels_json(),
            Query::CamHolePlan(query) => cam::hole_plan(self, &query)?,
            Query::CamPlayback(query) => self.cam_playback_json(&query)?,
            // The design at values of a parameter, on a copy (mitcad#1730).
            Query::ParameterRange(query) => parameter_range::query(self, &query)?,
            // Whether a link to a file would be followed (mitcad#1719).
            Query::LinkCheck { path, base, design } => {
                components::link_check_json(&path, base.as_deref(), design.as_deref())?
            }
            // Forms (mitcad#1757).
            Query::FormCage(query) => form::form_cage(self, &query)?,
            Query::FormLimit(query) => form::form_limit(self, query)?,
            // The design packed into a zip for a report (mitcad#1795).
            Query::DesignPackage(query) => design_package::query(self, &query)?,
            // A library source's design (mitcad#1812).
            Query::LibrarySource { source } => libraries::library_source_json(self, &source)?,
            // A sketch on a curved face's map (mitcad#1768).
            Query::SketchSurface(query) => sketch_surface::sketch_surface_json(self, &query)?,
            // The component that holds a joint's picks (mitcad#1856).
            Query::JointHolder(query) => self.joint_holder_json(&query)?,
            // A glTF file as the import reads it (mitcad#1826).
            Query::GltfFile { path } => mitcad_model::exchange::gltf_file_json(&path)?,
            // Press Pull continued (mitcad#1850).
            Query::FaceRun(query) => self.face_run_json(&query)?,
            // The corners of a flange on several edges (mitcad#1877).
            Query::SheetFlangeCorners { body, edges } => self
                .sheet_flange_corners_json(body, &edges)
                .map_err(ApiError)?,
            // A body slid or turned into place (mitcad#1737).
            Query::AssemblyPath(query) => assembly_path::query(self, &query)?,
            // The Sheet Metal list (mitcad#1980).
            Query::SheetMetalList => self.sheet_metal_list_json(),
            Query::SheetProcess { component } => {
                let component = match component {
                    Some(c) => Some(self.component_ref(&c)?),
                    None => None,
                };
                self.sheet_process_json(component)
            }
            // A mesh body's counts (mitcad#1871).
            Query::MeshStats(query) => self.mesh_stats_json(&query)?,
            // What a print job sends (mitcad#2008).
            Query::PrintJob(query) => print_job::query(self, &query)?,
            // The design's sketch blocks (mitcad#2110).
            Query::SketchBlocks(_) => sketch_blocks::blocks_json(self),
            // Linked parts of a design (mitcad#2130).
            Query::LinkParts {
                component,
                path,
                base,
                rows_only,
            } => components::link_parts_json(
                self,
                component.as_deref(),
                path.as_deref(),
                base.as_deref(),
                rows_only,
            )?,
            // Boundary Fill's closed regions (mitcad#2149).
            Query::BoundaryRegions(query) => boundary_regions::query(self, &query)?,
            // The user parameters' groups (mitcad#2180).
            Query::ParameterGroups(_) => parameter_groups::groups_json(self),
            // Draft Analysis (mitcad#2166).
            Query::DraftAnalysis(query) => self.draft_analysis_json(&query)?,
            // Selection sets (mitcad#2192).
            Query::SelectionSets => selection_sets::sets_json(self),
            // Which bodies a print service may take (mitcad#2214).
            Query::PrintServiceCheck(query) => print_service::query(self, &query)?,
            // Point clouds and Point Cloud Deviation (mitcad#2240).
            Query::PointClouds => point_clouds::clouds_json(self),
            Query::PointCloudPoints { name, max_points } => {
                point_clouds::points_json(self, &name, max_points)?
            }
            Query::PointCloudDeviation(query) => point_clouds::deviation_json(self, *query)?,
            // A point file for Insert Points (mitcad#2232).
            Query::PointsInfo { path } => sketch::points_info_json(&path)?,
            // Decals (mitcad#2244).
            Query::Decals => self.decals_json(),
            Query::DecalImage { name } => self.decal_image_json(&name)?,
            Query::DecalOutline(query) => decals::outline_json(self, &query)?,
            // End caps (mitcad#2243).
            Query::BuildEndCaps(query) => self.build_end_caps_json(&query)?,
            // Piping (mitcad#7161).
            Query::BuildPipingChoices(query) => self.piping_choices_json(*query)?,
            Query::BuildPipingEnds => self.piping_ends_json(),
            Query::BuildPipingCells => self.piping_cells_json(),
            Query::BuildPipingPart { occurrence } => self.piping_part_json(&occurrence)?,
            // Fasteners that touch (mitcad#6316).
            Query::BuildClashes(query) => self.build_clashes_json(&query)?,
            // Exploded views (mitcad#2113).
            Query::ExplodeViews => explode::views_json(self),
            Query::ExplodeView(query) => explode::view_json(self, &query)?,
            // The drawing book (mitcad#2448).
            Query::DrawingBook { base } => drawing_book::book_json(self, base.as_deref()),
            Query::DrawingBookSheets(query) => drawing_book::sheets_json(self, &query)?,
            // A point cloud's alignment (mitcad#2516).
            Query::PointCloudAlignment(fields) => point_clouds::alignment_json(self, &fields)?,
            // A lathe tool's insert and holder (mitcad#2502).
            Query::CamLatheCode(query) => cam::lathe_code(&query),
            Query::CamToolShape(query) => cam::tool_shape(self, &query)?,
            Query::CamHolders(query) => cam::holders(self, &query)?,
            Query::CamHolderFromBody(query) => {
                self.cam_holder_from_body_json(query.body, query.deviation)?
            }
            Query::CamToolBodies(query) => self.cam_tool_bodies_json(&query.setup)?,
            Query::CamTable(query) => self.cam_table_json(&query.setup)?,
            Query::CamFixtures(query) => self.cam_fixtures_json(&query.setup)?,
            Query::CamTableFromFile(query) => {
                self.cam_table_from_file_json(&query.path, query.up)?
            }
            Query::CamFixtureLibrary(query) => cam::fixture_library(self, &query)?,
            Query::CamTemplates(query) => cam::templates(self, &query)?,
            Query::CamTemplatePlan(query) => cam::template_plan(self, &query)?,
            // Minimum Radius (mitcad#2518).
            Query::MinRadiusAnalysis(query) => self.min_radius_analysis_json(&query)?,
            // Construction sets (mitcad#2514).
            Query::ConstructionSets => construction_sets::sets_json(self),
            // Minimum Distance (mitcad#2519).
            Query::MinimumDistance(query) => min_distance::minimum_distance_json(self, &query)?,
            // Continuity Analysis (mitcad#2521).
            Query::EdgeContinuity(query) => continuity::query(self, &query)?,
            // Surface quality analyses (mitcad#2517).
            Query::SurfaceAnalysis(query) => self.surface_analysis_json(&query)?,
            // Curvature combs (mitcad#2520).
            Query::CurvatureComb(query) => curvature_comb::query(self, &query)?,
            // A cut sheet's cutting paths (mitcad#2553).
            Query::CutSheetCutting(query) => cut_sheets::cutting::cutting_query(self, &query)?,
            // Gear Drive (mitcad#2608).
            Query::GearDriveValues(query) => gear_drives::values_query(&query),
            Query::GearDrive(query) => gear_drives::drive_query(self, &query)?,
            // The design's form (mitcad#2691).
            Query::Form(query) => parameter_forms::query(self, &query)?,
            // The installed component libraries (mitcad#2691).
            Query::InstalledLibraries(query) => libraries::installed_libraries_json(self, &query)?,
            // Accessibility Analysis (mitcad#2638).
            Query::AccessibilityAnalysis(query) => self.accessibility_analysis_json(&query)?,
            // Thickness Analysis (mitcad#2639).
            Query::ThicknessAnalysis(query) => self.thickness_analysis_json(&query)?,
            // Midsurface (mitcad#2643).
            Query::MidsurfacePatches(query) => midsurface::patches_json(self, &query)?,
            // Welds (mitcad#2644).
            Query::Welds => welds::welds_json(self),
            // A CAM operation's Auto Bottom (mitcad#2792).
            Query::CamAutoBottom(query) => cam::auto_bottom(self, query)?,
            // Simulation studies (mitcad#1335).
            Query::SimulationStudies => simulation::studies_json(self),
            Query::SimulationCheck(query) => simulation::check_json(self, &query)?,
            Query::SimulationResults(query) => {
                simulation_experimental::marked(simulation::results_json(self, &query)?)
            }
            Query::SimulationCache(query) => simulation::cache_json(&query)?,
            Query::SimulationField(query) => simulation::field_json(self, &query)?,
            // A topology study's optimised shape (mitcad#3281).
            Query::SimulationTopologyShape(query) => simulation::topology_shape_json(self, &query)?,

            // A linked circuit board's options (mitcad#2648).
            Query::BoardOptions(query) => boards::options_query(self, &query)?,
            // Turn Threading's panel (mitcad#2782).
            Query::CamThreadStandard(query) => threads::cam_thread_standard_json(&query)?,
            Query::CamTurnFace(query) => cam::turn_face(self, &query)?,
            // A CAM operation panel's Auto values (mitcad#2813).
            Query::CamOperationAuto(query) => cam::operation_auto(self, query)?,
            // Save as My Post's start (mitcad#2838).
            Query::CamMyPostTemplate(query) => cam::my_post_template(self, &query)?,
            // Trace Image's preview (mitcad#2674).
            Query::ImageReferenceTrace(query) => self.image_trace_preview_json(&query)?,
            // Machines and Tools…' libraries and tool tables (mitcad#2839).
            Query::CamLibraryMachine(query) => cam::library_machine(self, &query)?,
            Query::CamToolUses(query) => cam::tool_uses(self, &query),
            Query::CamToolLibraries(query) => cam::tool_libraries(self, &query),
            Query::CamCuttingData(query) => cam::cutting_data(self, &query)?,
            Query::CamCribChanges(query) => cam::crib_changes(self, &query)?,
            Query::CamDefaultTools(query) => cam::default_tools(self, &query)?,
            Query::CamCribGroups(query) => cam::crib_groups(self, &query)?,
            Query::CamDesignToolChanges(query) => cam::design_tool_changes(self, &query)?,
            Query::CamCuttingCalculate(query) => cam::cutting_calculate(self, &query)?,
            Query::CamToolsRead(query) => cam::tools_read(self, &query)?,
            Query::CamToolsPlace(query) => cam::tools_place(self, query),
            Query::CamToolsExport(query) => cam::tools_export(self, &query)?,
            // Purchased items of a design (mitcad#2913).
            Query::PurchasedItems { component } => {
                purchased_items::items_json(self, component.as_deref())?
            }
            // A Contour's outlines and their arrows (mitcad#3018).
            Query::CamContourOutlines(query) => cam::contour_outlines(self, query)?,
            // A contour's Select Chain (mitcad#3013).
            Query::CamEdgeChain(query) => cam::edge_chain(self, &query)?,
            Query::CamEdgePath(query) => cam::edge_path(self, &query)?,
            // The CAM libraries' items and cutters (mitcad#7226).
            Query::CamItemUses(query) => cam::item_uses(self, &query)?,
            Query::CamCutters(query) => cam::cutters(self, &query),
            // A Kerf Cuts feature's layout (mitcad/Mitcad#964).
            Query::KerfCuts(query) => kerf_cuts::kerf_cuts_json(self, &query)?,
            // A sketch curve's ends in space (mitcad#3116).
            Query::SketchCurveEnds(query) => {
                sketch_curve_ends::sketch_curve_ends_json(self, &query)?
            }
            // Section hatching per body (mitcad#3135).
            Query::DrawingHatch(query) => self.drawing_hatch_json(&query)?,
            // Show Surrounding Bodies' bodies (mitcad#3114).
            Query::SurroundingBodies(query) => surrounding::surrounding_json(self, &query)?,
            // Shipped bend tables and a table's CSV text (mitcad#3122).
            Query::SheetBendTable(query) => sheet_bend_allowances::bend_table_json(self, &query)?,
            // Check Geometry (mitcad#3113).
            Query::CheckGeometry(query) => check_geometry::query(self, &query)?,
            // Where Used of a parameter (mitcad#3112).
            Query::ParameterUses(query) => parameter_uses::parameter_uses_json(self, &query)?,
            // Show Mesh and a simulation study's report (mitcad#3352).
            Query::SimulationMesh(query) => simulation::mesh_json(self, &query)?,
            Query::SimulationReport(query) => {
                simulation_experimental::marked(simulation_report::report_json(self, &query)?)
            }
            // A thread size's undercut (mitcad#3137).
            Query::ThreadUndercut(query) => threads::thread_undercut_json(&query)?,
            Query::BendTable {
                body,
                reference_side,
            } => {
                let body = self.body_by_uid_or_name(&body)?;
                let (_, table) = self.bend_table(body, reference_side)?;
                serde_json::to_value(&table)
                    .map_err(|e| ApiError(format!("cannot encode the bend table: {e}")))?
            }
            // The design's decimals of masses, areas and volumes
            // (mitcad#3189).
            Query::PhysicalDecimals => physical_decimals::physical_decimals_json(self),
            // The sheet a Contour Roll would join (mitcad#3216).
            Query::ContourRollJoin { sketch, curves } => {
                self.contour_roll_join_json(sketch, &curves)
            }
            // A mesh body's triangles (mitcad#3366).
            Query::MeshTriangles(query) => self.mesh_triangles_json(&query)?,
            // The parameters by model location (mitcad#3255).
            Query::ParameterLocations => parameter_locations::parameter_locations_json(self),
            // What a Material pick would change (mitcad#3365).
            Query::MaterialTargets(query) => material_targets::material_targets_json(self, &query)?,
            // Terrain Volume (mitcad#3363).
            Query::TerrainVolume(query) => point_clouds::terrain_volume_json(self, &query)?,
            // Property forms (mitcad#3247).
            Query::PropertyForms(query) => property_forms::property_forms_json(self, &query)?,
            Query::PropertyForm(query) => property_forms::property_form_json(self, &query)?,
            // Assembly projections (mitcad#3496).
            Query::AssemblyProjections { base, design } => {
                let lists = self.assembly_projections(
                    base.as_deref().map(std::path::Path::new),
                    design.as_deref().map(std::path::Path::new),
                );
                json!({ "assemblies": lists })
            }
            Query::AssemblyProjectionSources {
                mut requests,
                check_names,
            } => {
                for request in &mut requests {
                    request.check_names |= check_names;
                }
                json!({ "sources": self.assembly_projection_sources(&requests) })
            }
            // What inserts, moves or joins the picks (mitcad#3536).
            Query::PlacementFeatures(query) => {
                placement_features::placement_features_json(self, &query)
            }
            // What Save as Single Body would take (mitcad#3421).
            Query::SaveAsSingleBody(query) => single_body::plan(self, &query)?,
            // Drawing sheet items for the clipboard (mitcad#3651).
            Query::CopyDrawingItems(query) => drawings::copy_items_json(self, &query)?,
            // The linked drawings' views to place (mitcad#3661).
            Query::LinkedDrawingViews { base, file } => {
                drawing_linked::sources_json(self, base.as_deref(), file.as_deref())
            }
            // Re-attach's proposal (mitcad#3643).
            Query::ReattachProposal { pick } => json!({ "pick": self.reattach_proposal(&pick) }),
            // Update Link's preview (mitcad#3643).
            Query::LinkUpdatePreview { component, base } => {
                components::link_update_preview_json(self, component.as_deref(), base.as_deref())?
            }
            // Links whose file is not there (mitcad#7826).
            Query::MissingLinks { base, used_by } => {
                components::missing_links_json(self, base.as_deref(), used_by)
            }
            Query::LinkPathCheck {
                component,
                path,
                base,
                design,
            } => components::link_path_check_json(
                self,
                &component,
                &path,
                base.as_deref(),
                design.as_deref(),
            )?,
            // The nests (mitcad#3362).
            Query::CamNests => cut_sheets::nest::nests_json(self),
            // The saved Positions (mitcad#3395).
            Query::AssemblyPositions => assembly_positions::positions_json(self),
            // What Discard History would do (mitcad#3720).
            Query::DiscardHistory(query) => discard_history::plan(self, &query)?,
            // Symmetry Check (mitcad#3867).
            Query::SymmetryCheck(query) => self.symmetry_check_json(&query)?,
            // The rows offered for chosen parts (mitcad#3958).
            Query::LinkPartRows { path, base, parts } => {
                components::link_part_rows_json(self, &path, base.as_deref(), &parts)?
            }
            // A body's own timeline (mitcad#3834).
            Query::BodyTimeline(query) => body_clone::timeline(self, &query)?,
            // Bodies copied for a paste (mitcad#4094).
            Query::CopyBodies(query) => body_paste::copy(self, &query)?,
            // Mount Component (mitcad#4345).
            Query::BuildMountPreview(input) => build::mount_preview_json(self, &input)?,
            Query::BuildMountHoles(query) => build::mount_holes_json(self, &query)?,
            Query::BuildMounts => build::mounts_json(self),
            // A simulation study's glyphs (mitcad#3881).
            Query::SimulationGlyphs(query) => simulation::glyphs_json(self, &query)?,
            // One body's analysis mesh checks (mitcad#3881).
            Query::SimulationMeshBody(query) => simulation::mesh_body_json(self, &query)?,
            // Thread libraries of one's own (mitcad#4520).
            Query::ThreadLibrary(query) => thread_library::library_json(self, &query),
            Query::ThreadLibraryImport(query) => thread_library::import_json(self, &query)?,
            // A shaft mounted into a hole (mitcad#4605).
            Query::BuildMountShaftPreview(input) => build::mount_shaft_preview_json(self, &input)?,
            // A project's design policy (mitcad#4973).
            Query::ProjectPolicy => project_policy::query(self),
            // A sheet's shaded views' paint order checked (mitcad#5141).
            Query::DrawingShadingCheck(query) => drawings::shading_check_json(self, &query)?,
            // Optimize Design (mitcad#5143).
            Query::UnusedResources => unused_resources::query(self),
            // The window's movement level (mitcad#5279).
            Query::MovementLevel => movement_levels::query(self),
            // 2D drafting in a drawing's spaces (mitcad#4734).
            Query::DraftingPick(query) => drafting::pick(self, &query)?,
            Query::DraftingWindow(query) => drafting::window(self, &query)?,
            // The drafting command line (mitcad#4735).
            Query::DraftingCommands => drafting_line::commands(self),
            // Snaps and tracking (mitcad#4738).
            Query::DraftingSnap(query) => drafting_snap::snap_query(self, &query)?,
            // Layers and the Properties palette of 2D drafting (mitcad#4743).
            Query::DraftingLayers(query) => drafting_layers::layers(self, &query)?,
            Query::DraftingProperties(query) => drafting_layers::properties(self, &query)?,
            // The drafting view (mitcad#4737).
            Query::DraftingView(query) => drafting_view::view(self, &query)?,
            // Selection and grips (mitcad#4739).
            Query::DraftingSelection(query) => drafting_select::selection(self, &query)?,
            // Text styles of 2D drafting (mitcad#4744).
            Query::DraftingTextStyles(query) => drafting_text::text_styles(self, &query)?,
            // A drawing's blocks (mitcad#4747).
            Query::DraftingBlocks(query) => drafting_blocks::blocks(self, &query)?,
            // The drafting clipboard (mitcad#4750).
            Query::DraftingCopy(query) => drafting_clip::copy(self, &query)?,
            // Annotation scaling (mitcad#4901).
            Query::DraftingScales(query) => drafting_annotation::scales(self, &query)?,
            // Shape fonts and their substitutions (mitcad#4903).
            Query::DraftingFonts(query) => drafting_fonts::fonts(self, &query)?,
            // Plot settings and page setups (mitcad#4749).
            Query::DraftingPlotSetup(query) => drafting_plot::plot_setup(self, &query)?,
            // Dimension styles and their variables (mitcad#5031).
            Query::DraftingDimStyles(query) => drafting_dim_styles::dim_styles(self, &query)?,
            // Constraints and their groups' standing (mitcad#4753).
            Query::DraftingConstraints(query) => drafting_constraints::constraints(self, &query)?,
            // A drafting clip for the sketch's Paste preview (mitcad#4754).
            Query::DraftingClipOutline(query) => drafting_sketch::clip_outline(self, &query)?,
            // External references and dynamic blocks (mitcad#4755).
            Query::DraftingXrefs(query) => drafting_xref::xrefs(self, &query)?,
            Query::DraftingDynamicBlocks(query) => drafting_xref::dynamic(self, &query)?,
            // What a purge would remove (mitcad#4757).
            Query::DraftingPurgeable(query) => drafting_purge::purgeable(self, &query)?,
            // A drawing's image files and PDF pages (mitcad#5219).
            Query::DraftingImages(query) => drafting_images::images(self, &query)?,
            // A multiline text in the editor's form and back (mitcad#5222).
            Query::DraftingMTextFormat(query) => drafting_mtext::format(&query)?,
            Query::DraftingMTextCodes(query) => drafting_mtext::codes(&query)?,

            // The file Open Reference opens (mitcad#5215).
            Query::DraftingXrefFile(query) => drafting_xref_edit::xref_file(self, &query)?,

            // Named views and the active view (mitcad#5226).
            Query::DraftingNamedViews(query) => drafting_views::named_views(self, &query)?,

            // Live previews of the running drafting command (mitcad#5542).
            Query::DraftingPreview(query) => drafting_preview::preview(self, &query)?,

            // The model space put on a sheet (mitcad#5584).
            Query::DraftingViewportFit(query) => drafting_viewports::fit(self, &query)?,
            Query::DraftingExtents(query) => drafting_viewports::extents(self, &query)?,
            // Display States (mitcad#5530).
            Query::DisplayStates => display_states::query(self),
            // Dependencies of a design object (mitcad#5752).
            Query::Dependencies(query) => dependencies::dependencies_json(self, &query)?,
            // The faces of a feature (mitcad#5754).
            Query::FeatureFaces { uid } => feature_appearances::faces_json(self, uid)?,
            // A body's relief in the 3D print (mitcad#6169).
            Query::PrintAppearance(query) => print_appearances::query_json(self, *query)?,
            Query::SketchCurves { uid } => sketch_curves::sketch_curves_json(self, uid)?,
            // Where a drag of a joint's offset snaps (mitcad#5789).
            Query::JointOffsetSnaps(query) => self.joint_offset_snaps_json(*query)?,
            // A joint of two threaded ends (mitcad#6756).
            Query::JointGap(query) => self.joint_gap_json(*query)?,
            // The blocks of a file (mitcad#5810).
            Query::DraftingFileBlocks(query) => drafting_blocks::file_blocks(&query)?,
            // A new drawing view's preview (mitcad#5931).
            Query::DrawingViewPreview(query) => {
                drawing_view_preview::view_preview_json(self, &query)?
            }
            // Recognize Threads (mitcad#5749).
            Query::RecognizeThreads(query) => thread_recognition::query(self, &query)?,
            // Design Instructions for AI assistants (mitcad#5776).
            Query::DesignInstructions => design_instructions::query(self),
            Query::AgentInstructions => design_instructions::agent_query(self),
            // Where a sketch lies, without its geometry (mitcad#5910).
            Query::SketchPlaneDef { uid } => sketch_plane_def::sketch_plane_def_json(self, uid)?,
            // Insert Sheet Parts' drawing (mitcad#5795).
            Query::SheetSourceInfo(query) => sheet_parts::source_info(&query)?,
            // A drawing view's parametric sketch (mitcad#5811).
            Query::DrawingSketch(query) => self.drawing_sketch_json(&query)?,
            // Leaders and offsets between a sheet's views (mitcad#5816).
            Query::DrawingLinks(query) => view_links::links(self, &query)?,
            Query::DraftingViewportSnap(query) => view_links::viewport_snap(self, &query)?,
            Query::DrawingLinkDistance(query) => view_links::distance(self, &query)?,
            // Mass property overrides (mitcad#5822).
            Query::MassOverrides => mass_overrides::overrides_json(self),
            Query::DrawingCenterMark(query) => self.drawing_center_mark_json(&query)?,
            // The rows a refused change would move off (mitcad#5818).
            Query::ConstraintQuestion => constraint_questions::query(self),
            // Quick Select's dialog (mitcad#5453).
            Query::DraftingQuickSelectChoices(query) => {
                drafting_qselect_choices::choices(self, &query)?
            }
            // Mass property values still being typed (mitcad#6172).
            Query::CheckMassProperties(query) => mass_overrides::check_json(&query)?,
            // Surface Type Analysis (mitcad#5960).
            Query::SurfaceTypeAnalysis(query) => self.surface_type_analysis_json(&query)?,
            // A supplier's order list (mitcad#6166).
            Query::OrderList(query) => order_list::order_list_json(self, query)?,
            // My Part Numbers (mitcad#6168).
            Query::MyPartNumbers(query) => part_numbers::list_json(self, &query)?,
            // The body under a point of a drawing's view (mitcad#6258).
            Query::DrawingBodyAt(query) => self.drawing_body_at_json(&query)?,
            // The sizes of a shaft's or a bore's groove (mitcad#6397).
            Query::ShaftGrooveSizes(query) => shaft_grooves::shaft_groove_sizes_json(self, &query)?,
            // A print strength study's print values (mitcad#5986).
            Query::SimulationPrint(query) => simulation_printed::print_json(self, &query)?,
            // The blades found on a propeller study's bodies (mitcad#6074).
            Query::SimulationBlade(query) => simulation_propeller::blade_json(self, &query)?,
            // Airflow studies (mitcad#6076).
            Query::SimulationAirflowEstimate(query) => {
                simulation_airflow::estimate_json(self, &query)?
            }
            Query::SimulationFlowLines(query) => simulation_airflow::lines_json(self, &query)?,
            Query::SimulationVortices(query) => simulation_airflow::vortices_json(self, &query)?,
            Query::SimulationCoolingEstimate(query) => {
                simulation_cooling::estimate_json(self, &query)?
            }
            // The impeller read off a pump study's bodies (mitcad#6075).
            Query::SimulationImpeller(query) => simulation_pump::impeller_json(self, &query)?,
            // The aircraft found on an aerodynamics study's bodies
            // (mitcad#6073).
            Query::SimulationSurfaces(query) => {
                simulation_aerodynamics::surfaces_json(self, &query)?
            }
            // Test flights (mitcad#6077).
            Query::SimulationFlight(query) => simulation_flight::flight_json(self, query)?,
            Query::SimulationFlightModes(query) => {
                simulation_experimental::marked(simulation_flight::modes_json(self, &query)?)
            }
            Query::SimulationAirForces(query) => simulation_experimental::marked(
                simulation_aerodynamics::air_forces_json(self, &query)?,
            ),
            // Loudspeaker studies (mitcad#7998).
            Query::LoudspeakerBox(query) => {
                simulation_experimental::marked(simulation_loudspeaker::box_json(self, &query)?)
            }
            Query::LoudspeakerCrossover(query) => simulation_experimental::marked(
                simulation_loudspeaker::crossover_json(self, &query)?,
            ),
            Query::LoudspeakerEstimate(query) => {
                simulation_loudspeaker::estimate_json(self, &query)?
            }
            Query::LoudspeakerPicture(query) => {
                simulation_experimental::marked(simulation_loudspeaker::picture_json(self, &query)?)
            }
            // Flow studies' parameters, kept results and ranges
            // (mitcad#6123).
            Query::SimulationParameters(query) => simulation_kept::parameters_json(self, &query)?,
            Query::SimulationComparison(query) => {
                simulation_experimental::marked(simulation_kept::comparison_json(self, &query)?)
            }
            Query::SimulationRange(query) => simulation_kept::range_json(self, &query)?,
            Query::SimulationRangeEstimate(query) => simulation_kept::estimate_json(self, &query)?,
            // The elements a study's sizes give (mitcad#6149).
            Query::SimulationMeshEstimate(query) => simulation_mesh::estimate_json(self, query)?,
            // Fatigue studies (mitcad#6150).
            Query::SimulationFatigueCurve(query) => simulation_fatigue::curve_json(self, &query)?,
            Query::SimulationLoadHistory(query) => simulation_fatigue::history_json(&query)?,
            // The Symbol Library (mitcad#6225).
            Query::Symbols(query) => symbols::list(self, &query)?,
            Query::SymbolPicture(query) => symbols::picture(self, &query)?,
            Query::SymbolSelection(query) => symbols::selection_json(self, &query)?,
            Query::SymbolOrigin(query) => symbols::origin_json(self, &query)?,
            Query::SymbolImport(query) => symbols::import_json(self, &query)?,
            // A sheet once Undo or Redo has run (mitcad#6420).
            Query::DrawingSheetAfter(query) => drawing_sheet_after::sheet_after_json(self, &query)?,
            // The drafted curve a click picks (mitcad#6831).
            Query::DraftingViewportCurve(query) => drafting_viewport_curve::query(self, &query)?,
            Query::AirfoilProfile(query) => airfoil_profile::airfoil_profile_json(self, &query)?,
            // A rubber's constants (mitcad#6434).
            Query::RubberFit(query) => simulation_rubber::fit_json(self, &query)?,
            // A Bend Board feature's bends and hinges.
            Query::BendBoard(query) => bend_board::bend_board_json(self, &query)?,
            Query::BoardStates(_) => board_switch::board_states_json(self),
            // The settings of bodies taken off a study (mitcad#7014).
            Query::SimulationBodiesOff(query) => {
                simulation_bodies_off::bodies_off_json(self, &query)?
            }
            // A sheet part's folding (mitcad#6759).
            Query::SheetFolding(query) => self.sheet_folding_json(&query)?,
            // A panel's name field (mitcad#6699).
            Query::DefaultFeatureName(query) => default_feature_name::answer(self, &query)?,
            // Sheet rules kept in libraries (mitcad#6984).
            Query::SheetRulesLibrary(query) => sheet_rules_library::library_json(self, &query),
            Query::SheetRulesLibraryImport(query) => {
                sheet_rules_library::import_json(self, &query)?
            }
            // A wing's sections and numbers (mitcad#7196).
            Query::WingSections(query) => wings::sections_json(self, *query)?,
            Query::WingInfo(query) => wings::info_json(self, &query)?,
            // A Wing Structure's ribs and spars (mitcad#7196).
            Query::WingStructureInfo(query) => wing_structures::info_json(self, &query)?,
            // Its parts for the workshop (mitcad#7785).
            Query::WingProduction(query) => wing_production::production_json(self, &query)?,
            // Two structures side by side (mitcad#7785).
            Query::WingStructureComparison(query) => {
                wing_comparison::comparison_json(self, &query)?
            }
            // One position of a motion (mitcad#7238).
            Query::MotionPose(query) => interference_motion::motion_pose(self, &query)?,
            // Flow data of components (mitcad#7193).
            Query::FlowData(query) => flow_data::flow_data_json(self, &query)?,
            // A custom thread's calculated profile (mitcad#7288).
            Query::ThreadProfile(query) => threads::thread_profile_json(&query)?,
            // A tolerance stack (mitcad#7237).
            Query::ToleranceStack(query) => tolerance_stack::tolerance_stack_json(self, &query)?,
            // Manufacturing Check (mitcad#7292).
            Query::ManufacturingCheck(query) => self.manufacturing_check_json(&query)?,
            // Export on Save (mitcad#7241).
            Query::ExportOnSave => export_on_save::query(self),
            // A Delete of several features, before it runs (mitcad#7409).
            Query::DeletePlan(query) => delete_plan::answer(self, &query)?,
            // A Delete of several things of several kinds, before it runs,
            // and the Build operations (mitcad#7845).
            Query::DeleteSetPlan(query) => delete_set::plan(self, &query)?,
            Query::BuildOperations(query) => delete_set::operations(self, &query)?,
            // A 3D sketch's loops out of its sketch plane (mitcad#7383).
            Query::SpatialProfiles(query) => spatial_profiles::spatial_profiles_json(self, &query)?,
            // A propeller's blade (mitcad#7254).
            Query::PropellerBlade(query) => propellers::blade_json(self, &query)?,
            // The design's plates, and saw plans.
            Query::DetectSheetParts(query) => plates::detect(self, &query)?,
            Query::SawPlan(query) => cut_sheets::saw::plan_json(self, &query)?,
            Query::SawPlanParts => cut_sheets::saw::parts_json(self),
            // Steel frames' plates, welds and coped ends (mitcad#7286).
            Query::BuildFramePlates(query) => frame_plates::plates_json(self, &query)?,
            Query::BuildFrameWelds(query) => frame_plates::welds_json(self, &query)?,
            Query::CopeTemplate(query) => frame_plates::template_json(self, &query)?,
            // Loudspeaker drivers' data of components (mitcad#7998).
            Query::DriverData(query) => driver_data::driver_data_json(self, &query)?,
            Query::DriverFile(query) => driver_data::driver_file_json(&query)?,
        };
        // A result with `warnings` lists them as `notices` too (mitcad#1040).
        notice::add_notices(&mut result);
        Ok(result.to_string())
    }
}

/// The document's methods of this module used across the model, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(crate) trait DocumentCrateOps<K: Kernel> {
    /// Runs one command with its changes checked against the design
    /// policy (mitcad#220).
    fn run_command(&mut self, value: Value) -> Result<Value, ApiError>;
}

impl<K: Kernel> DocumentCrateOps<K> for Document<K> {
    fn run_command(&mut self, value: Value) -> Result<Value, ApiError> {
        unfinished::refuse_command(self, &value)?;
        self.with_policy_checks(|doc| doc.run_checked_command(value))
            .map_err(unfinished::without_hidden_names)
    }
}

/// The document's methods of this module used across the model, as an
/// extension trait (mitcad#777): the api can then live in a crate above the
/// model.
pub(crate) trait DocumentOps<K: Kernel> {
    /// The features the last recompute evaluated with how long each took
    /// (`recompute_times`).
    fn recompute_times_json(&self) -> Value;
}

impl<K: Kernel> DocumentOps<K> for Document<K> {
    fn recompute_times_json(&self) -> Value {
        let stats = self.stats();
        let features: Vec<Value> = stats
            .evaluated
            .iter()
            .zip(&stats.times)
            .map(|(uid, time)| {
                let entry = self.feature(*uid);
                json!({"uid": uid, "name": entry.map(|f| &f.name),
                       "type": entry.map(|f| f.def.type_name()),
                       "ms": time.as_secs_f64() * 1000.0})
            })
            .collect();
        let total: f64 = stats.times.iter().map(|t| t.as_secs_f64() * 1000.0).sum();
        json!({"features": features, "ms": total})
    }
}

/// The document's methods used only in the api's modules, as an extension
/// trait (mitcad#777): the api can then live in a crate above the model.
trait DocumentLocal<K: Kernel> {
    fn run_checked_command(&mut self, value: Value) -> Result<Value, ApiError>;

    fn run_checked_action(
        &mut self,
        value: Value,
        action: impl FnOnce(&mut Self, Value) -> Result<Value, ApiError>,
    ) -> Result<Value, ApiError>;

    fn run_document_command(&mut self, command: Command) -> Result<Value, ApiError>;

    fn checked_preview(&mut self, json: &str) -> Result<String, ApiError>;

    fn require_body(&self, uid: BodyUid) -> Result<&K::Shape, ApiError>;

    fn timeline_json(&self) -> Value;

    /// A feature's suppression condition (mitcad#800), the parameters it
    /// uses and why it does not hold, as the `timeline` and `feature`
    /// queries give them.
    fn add_suppressed_when(&self, uid: FeatureUid, value: &mut Value);

    fn bodies_json(&self, properties: bool, volumes: bool) -> Result<Value, ApiError>;

    /// Adds each body's shape version (`version`, hexadecimal text): it
    /// changes whenever the body's shape does (mitcad#689).
    fn add_body_versions(&self, bodies: &mut Value);

    /// Adds each body's `bbox` {`min`, `max`} as `properties` gives it,
    /// without the other properties (mitcad#714); none for an empty body
    /// or one the kernel cannot measure (MCP's snapshots must not fail on
    /// it).
    fn add_body_boxes(
        &self,
        bodies: &mut Value,
        known: &std::collections::BTreeMap<String, String>,
    );

    fn add_face_with_rules_command(
        &mut self,
        rules: Value,
        command: &Value,
    ) -> Result<Value, ApiError>;
}

impl<K: Kernel> DocumentLocal<K> for Document<K> {
    fn run_checked_command(&mut self, value: Value) -> Result<Value, ApiError> {
        // The user's Continue after the question about assembly constraints
        // (mitcad#5818): the change asked about runs as itself, with its own
        // checks and report, not inside another command's.
        if value.get("cmd").and_then(Value::as_str) == Some("break_constraints") {
            return constraint_questions::run(self, parse(value, "command")?);
        }
        // A Flex definition's nodes picked in other components
        // (mitcad#1713, `flex.rs`).
        let mut value = value;
        flex::place_definition(self, &mut value, false)?;
        // A thread's or a tapped hole's library size (mitcad#4520).
        thread_library::choose_in_definition(self, &mut value)?;
        // Sheet rules chosen from a library (mitcad#6984).
        sheet_rules_library::choose_in_definition(self, &mut value)?;
        // The family that runs the command (`dispatch.rs`); the document's
        // own commands take every other name.
        let families = Self::command_families();
        let family = value
            .get("cmd")
            .and_then(Value::as_str)
            .and_then(|cmd| families.iter().find(|family| family.runs(cmd)));
        self.run_checked_action(value, |doc, value| {
            // The drawings' offsets between views held after the command,
            // in its own undo step (mitcad#5816).
            let links = view_links::LinksBefore::of(doc, value.get("cmd").and_then(Value::as_str));
            // And the pages of the assembly instructions (mitcad#7285).
            let pages = assembly_instructions::PagesBefore::of(
                doc,
                value.get("cmd").and_then(Value::as_str),
            );
            let mut result = if let Some(rules) = inline_face_rules(&value) {
                doc.add_face_with_rules_command(rules, &value)
            } else if let Some(family) = family {
                (family.run)(doc, value)
            } else {
                doc.run_document_command(parse(value, "command")?)
            }?;
            pages.hold(doc, &mut result);
            links.hold(doc);
            Ok(result)
        })
    }

    fn run_checked_action(
        &mut self,
        value: Value,
        action: impl FnOnce(&mut Self, Value) -> Result<Value, ApiError>,
    ) -> Result<Value, ApiError> {
        let recomputes = self.recompute_count();
        // What failed before, and the feature the command names (mitcad#401).
        let before = self.timeline_before();
        let target = command_target(&value);
        // The features and their warnings before it (mitcad#1729);
        // `add_feature` and `edit_feature` give their own feature's.
        let warned = WarningsBefore::of(self);
        let cmd = value.get("cmd").and_then(Value::as_str);
        let (adds, edits) = (cmd == Some("add_feature"), cmd == Some("edit_feature"));
        // What it adds, kept in sight (mitcad#1995).
        let content =
            hidden_parents::adds_content(cmd).then(|| hidden_parents::ContentBefore::of(self));
        // What the explode views move, to say what a deletion takes out of
        // them (mitcad#2113).
        let exploded = explode::ExplodeBefore::of(self, cmd);
        // The lines of designs linked with their options read again are
        // this command's only (mitcad#4253): none left by an earlier call.
        self.take_link_messages();
        // A body a modelling command makes as the only body of a named
        // component takes the component's name (mitcad#5791); a command
        // run within another follows the outer one.
        let mut result = hidden_parents::with_content_shown(
            self,
            content,
            |doc| {
                let mut result =
                    doc.naming_bodies_after_components(adds || edits, |doc| action(doc, value))?;
                exploded.warn(doc, &mut result);
                Ok(result)
            },
            hidden_parents::show_new_content,
        )?;
        // What Edit Options or the refresh after a parameter edit lost in
        // a design linked with its components and options, in the words
        // Update Link gives for the same change (mitcad#4253), and what
        // failed in the source of a placed part (mitcad#7658).
        let link_messages = self.take_link_messages();
        add_new_warnings(
            self,
            &mut result,
            &warned,
            target.filter(|_| edits),
            adds || edits,
            &link_messages,
        );
        let stats = self.stats();
        let recomputed = self.recompute_count() != recomputes;
        result["recomputed"] = json!(if recomputed { stats.evaluated.len() } else { 0 });
        // Results read from the result store (P7d), when there were any.
        if recomputed && !stats.restored.is_empty() {
            result["restored"] = json!(stats.restored.len());
            // Of them, those whose bodies' shapes stayed packed: states a
            // later result replaced before anything read them (mitcad#858).
            let packed = self
                .last_result()
                .results
                .iter()
                .filter(|r| stats.restored.contains(&r.uid))
                .filter_map(|r| r.output.as_ref())
                .filter(|o| !o.changes.is_empty() && !o.changes.is_unpacked())
                .count();
            result["restored_packed"] = json!(packed);
        }
        // The first failure as a person reads it, with its places
        // (mitcad#1612: the status line paints them); `error` keeps the
        // names and coordinates for agents.
        if let Some(first) = &stats.error {
            result["error_notice"] = first.notice().to_json();
        }
        result["error"] = json!(stats.error.map(|e| e.to_string()));
        // Every failed feature, and whether this command made it
        // (mitcad#401), when any failed.
        let failed = self.failed_features(&before, target);
        if !failed.is_empty() {
            result["failed_features"] = json!(failed);
        }
        if !link_messages.is_empty() {
            result["link_messages"] = json!(link_messages);
        }
        // Its notices (mitcad#1040): a result's `warnings` are warnings;
        // the key stays beside them for one release (`reference/README.md`).
        notice::add_notices(&mut result);
        Ok(result)
    }

    fn run_document_command(&mut self, command: Command) -> Result<Value, ApiError> {
        Ok(match command {
            Command::BeginCheckpoint => json!({"token": self.begin_command()?}),
            Command::RestoreCheckpoint { token } => {
                self.restore_command(&token)?;
                json!({})
            }
            Command::DiscardCheckpoint { token } => {
                self.discard_command(&token)?;
                json!({})
            }
            Command::AddFeature {
                def,
                name,
                component,
                after,
                index,
                fit_faces,
                shared,
                uid,
                pieces,
                display_size,
                placement_sketch,
                name_by_kind,
            } => {
                let component = component
                    .as_deref()
                    .map(|c| self.component_ref(c))
                    .transpose()?;
                let requested = component.unwrap_or(self.active_component());
                // A Joint or a Motion Link named after its type
                // (mitcad#5485).
                let name = match name {
                    None if name_by_kind => self.kind_name(&def),
                    name => name,
                };
                // Its display size, in the same undo step (mitcad#4634):
                // checked before anything is added.
                check_new_display_size(self, &def, display_size)?;
                let start_depth = self.undo_depth();
                // A hole with its placement sketch (mitcad#4777): both at
                // the marker, the sketch first, one undo step.
                if !placement_sketch.is_empty() {
                    if uid.is_some() || after.is_some() || index.is_some() || fit_faces {
                        return Err(ApiError(
                            "a hole with its placement sketch is added at the marker: no uid, \
                             after, index or fit_faces"
                                .to_owned(),
                        ));
                    }
                    self.check_two_side_distances(&def, None)?;
                    let (added, sketch) = self.add_hole_with_sketch(
                        &def,
                        name.as_deref(),
                        component,
                        &placement_sketch,
                    )?;
                    let mut reply = json!({"uid": added.uid, "name": added.name,
                                           "parameters": names(&added.parameters),
                                           "sketch": sketch});
                    let warnings = self.warnings(added.uid);
                    if !warnings.is_empty() {
                        reply["warnings"] = json!(warnings);
                    }
                    add_remark_notices(
                        &mut reply,
                        &remark_notices(self.remarks(added.uid), added.uid),
                    );
                    return Ok(reply);
                }
                // The pieces' memory names the feature's bodies by its uid
                // (mitcad#2268).
                if pieces.is_some() && uid.is_none() {
                    return Err(ApiError(
                        "pieces name the feature's bodies by its uid: give uid too".to_owned(),
                    ));
                }
                // A uid of the caller's (mitcad#2245): one feature added at
                // the marker or a timeline position.
                if let Some(uid) = uid {
                    if fit_faces {
                        return Err(ApiError(
                            "fit_faces adds more than the feature: no uid".to_owned(),
                        ));
                    }
                    let position = match (after, index) {
                        (Some(_), Some(_)) => {
                            return Err(ApiError(
                                "add_feature takes either after or index, not both".to_owned(),
                            ));
                        }
                        (Some(after), None) => Some(
                            self.features()
                                .position(|f| f.uid == after)
                                .map(|i| i + 1)
                                .ok_or_else(|| {
                                    ApiError(format!("feature {after} does not exist"))
                                })?,
                        ),
                        (None, index) => index.map(|i| i + self.in_place_leading()),
                    };
                    self.check_two_side_distances(&def, None)?;
                    let pieces = pieces.unwrap_or_default();
                    let added = self.with_feature_uid(uid, |doc| {
                        doc.with_feature_pieces(uid, pieces, |doc| match position {
                            Some(position) => {
                                doc.add_feature_at(&def, name.as_deref(), component, position)
                            }
                            None => doc.add_feature_to(&def, name.as_deref(), component),
                        })
                    })?;
                    keep_display_size(self, start_depth, added.uid, display_size)?;
                    let mut reply = json!({"uid": added.uid, "name": added.name,
                                           "parameters": names(&added.parameters)});
                    let warnings = self.warnings(added.uid);
                    if !warnings.is_empty() {
                        reply["warnings"] = json!(warnings);
                    }
                    add_remark_notices(
                        &mut reply,
                        &remark_notices(self.remarks(added.uid), added.uid),
                    );
                    self.note_made_beside(&mut reply, requested, added.uid, &added.name, &[]);
                    made_areas::add_to(&mut reply, self, &self.made_areas(added.uid));
                    return Ok(reply);
                }
                // At a timeline position (mitcad#403).
                let position = match (after, index) {
                    (Some(_), Some(_)) => {
                        return Err(ApiError(
                            "add_feature takes either after or index, not both".to_owned(),
                        ));
                    }
                    (Some(after), None) => Some(
                        self.features()
                            .position(|f| f.uid == after)
                            .map(|i| i + 1)
                            .ok_or_else(|| ApiError(format!("feature {after} does not exist")))?,
                    ),
                    (None, index) => index.map(|i| i + self.in_place_leading()),
                };
                self.check_two_side_distances(&def, None)?;
                // A thread with its faces fitted to it (mitcad#1632).
                let mut fitted = None;
                let added = match position {
                    _ if fit_faces => {
                        if position.is_some() {
                            return Err(ApiError(
                                "fit_faces adds the thread at the marker: no after or index"
                                    .to_owned(),
                            ));
                        }
                        let (added, fits, left) =
                            self.add_feature_fitted(&def, name.as_deref(), component, shared)?;
                        fitted = Some((fits, left));
                        added
                    }
                    Some(position) => {
                        self.add_feature_at(&def, name.as_deref(), component, position)?
                    }
                    None => self.add_feature_to(&def, name.as_deref(), component)?,
                };
                keep_display_size(self, start_depth, added.uid, display_size)?;
                let mut reply = json!({"uid": added.uid, "name": added.name,
                                       "parameters": names(&added.parameters)});
                if let Some((fits, left)) = fitted {
                    reply["fitted"] =
                        json!(fits.iter().map(auto_fix::fit_json).collect::<Vec<_>>());
                    if !left.is_empty() {
                        reply["fit_left"] = fit_left_json(&left);
                    }
                }
                // What it built with caveats, such as an angle of more than
                // one turn (mitcad#714).
                let warnings = self.warnings(added.uid);
                if !warnings.is_empty() {
                    reply["warnings"] = json!(warnings);
                }
                // What its panel pointed out (mitcad#1914): information.
                add_remark_notices(
                    &mut reply,
                    &remark_notices(self.remarks(added.uid), added.uid),
                );
                // A new component placed beside a part (mitcad#292).
                self.note_made_beside(&mut reply, requested, added.uid, &added.name, &[]);
                // What New Bodies and New Components made of each area
                // (mitcad#7513).
                made_areas::add_to(&mut reply, self, &self.made_areas(added.uid));
                reply
            }
            Command::EditFeature {
                uid,
                def,
                display_size,
                follow_kind,
                name,
            } => {
                let before: Vec<mitcad_model::ComponentUid> =
                    self.assembly().all_created_by(uid).collect();
                self.check_two_side_distances(&def, Some(uid))?;
                // Its display size, in the same undo step (mitcad#4634):
                // checked before anything changes.
                if let Some(size) = display_size {
                    check_new_display_size(self, &def, size)?;
                    self.check_datum_display_size(uid, size)?;
                }
                let member =
                    self.feature(uid)
                        .filter(|entry| {
                            matches!(entry.def, FeatureDef::DerivedPart(_))
                                && matches!(def, FeatureDef::DerivedPart(_))
                                && self.assembly().component(entry.component).is_some_and(
                                    |component| {
                                        component
                                            .build
                                            .as_ref()
                                            .is_some_and(|record| record.part == Some(uid))
                                    },
                                )
                        })
                        .map(|entry| entry.component);
                let source_of = |doc: &Self| match doc.feature(uid).map(|e| &e.def) {
                    Some(FeatureDef::DerivedPart(part)) => Some(part.source),
                    _ => None,
                };
                let made_from = member.and_then(|_| source_of(self));
                let depth = self.undo_depth();
                // Renamed after a new type when asked (mitcad#5485).
                let (created, kept) =
                    self.edit_feature_naming(uid, &def, follow_kind, name.as_deref())?;
                let stale_joints = member.and_then(|component| {
                    mitcad_model_build::EditBuild::refresh_build_joints(self, component, depth)
                        .err()
                });
                if let Some(size) = display_size {
                    keep_edited_display_size(self, depth, uid, size)?;
                }
                let mut reply = json!({"parameters": names(&created)});
                // Own parameters kept as user parameters (mitcad#1536), as
                // `sketch.set_dimension` reports a dimension's.
                if !kept.is_empty() {
                    let moved: Vec<Value> = kept
                        .iter()
                        .map(|k| json!({"name": k.name, "slot": k.slot, "parameter": k.parameter}))
                        .collect();
                    reply["user_parameters"] = json!(moved);
                    let notes: Vec<&str> = kept.iter().map(|k| k.note.as_str()).collect();
                    reply["notes"] = json!(notes);
                }
                let mut warnings = self.warnings(uid).to_vec();
                // A Build part's source changed here (mitcad#7465): its
                // lists go by it, but nothing else of the part follows.
                if made_from.is_some() && made_from != source_of(self) {
                    warnings.push(
                        "the Build part is made from another library part now, but its joints and \
                         lengths, and what is placed on it, stay as they were for the old one: \
                         change a placed part with build_edit and `part`, which carries them over"
                            .to_owned(),
                    );
                }
                if let Some(error) = stale_joints {
                    warnings.push(format!("the feature was edited, but its BUILD joints could not be refreshed: {error}"));
                }
                if !warnings.is_empty() {
                    reply["warnings"] = json!(warnings);
                }
                // What its panel pointed out (mitcad#1914): information.
                add_remark_notices(&mut reply, &remark_notices(self.remarks(uid), uid));
                // A new component the edit made, placed beside a part (mitcad#292).
                if let Some(entry) = self.feature(uid) {
                    self.note_made_beside(&mut reply, entry.component, uid, &entry.name, &before);
                }
                made_areas::add_to(&mut reply, self, &self.made_areas(uid));
                reply
            }
            Command::DeleteFeature { uid, dependents } => {
                let before = self.state().clone();
                let deleted = self.delete_feature(uid, dependents)?;
                let mut reply = json!({"deleted": deleted});
                // The cut-scope exclusions it dropped (mitcad#1236).
                let dropped = self.state().dropped_exclusions(&before);
                if !dropped.is_empty() {
                    reply["notices"] = notice::to_json(&dropped);
                }
                reply
            }
            Command::SuppressFeature {
                uid,
                suppressed,
                expression,
                dependents,
            } => match (suppressed, expression) {
                (Some(_), Some(_)) => return Err(both("suppressed")),
                // Its dependents are suppressed with it only by hand
                // (mitcad#2314).
                (_, Some(_)) if dependents => {
                    return Err(ApiError(
                        "`dependents` and `expression` are both given: the features that use it \
                         are suppressed with it only by `suppressed: true`"
                            .to_owned(),
                    ));
                }
                (_, Some(expression)) => {
                    self.bind_suppressed(uid, &expression)?;
                    json!({})
                }
                (Some(false), None) if dependents => {
                    return Err(ApiError(
                        "`dependents` is given with `suppressed: false`: the features that use \
                         it are unsuppressed one by one"
                            .to_owned(),
                    ));
                }
                (_, None) if dependents => {
                    json!({"suppressed": self.suppress_with_dependents(uid)?})
                }
                (suppressed, None) => {
                    self.set_suppressed(uid, suppressed.unwrap_or(true))?;
                    json!({})
                }
            },
            Command::ReorderFeature {
                uid,
                index,
                entries,
            } => {
                // Positions are those of the timeline the user sees, which
                // leaves out the assembly around a design edited in place
                // (mitcad#2353), as the marker's and an insert's.
                self.move_feature_among_entries(uid, index + self.in_place_leading(), entries)?;
                json!({})
            }
            Command::RenameFeature { uid, name } => {
                self.rename_feature(uid, &name)?;
                json!({})
            }
            Command::RenameBody {
                uid,
                name,
                formula: Some(formula),
            } => {
                if !name.is_empty() {
                    return Err(ApiError(
                        "rename_body takes a name or a formula, not both".to_owned(),
                    ));
                }
                self.rename_body_by_formula(uid, &formula)?;
                json!({"name": self.body_name(uid)})
            }
            Command::RenameBody {
                uid,
                name,
                formula: None,
            } => {
                self.rename_body(uid, &name)?;
                json!({})
            }
            Command::SetMarker {
                position,
                temporary,
                hold_results,
                hold_placements,
                entries,
            } => {
                let position = position + self.in_place_leading();
                if let Some(entries) = entries {
                    if temporary || hold_results || hold_placements {
                        return Err(ApiError(
                            "`entries` places the marker for good: leave out `temporary`, \
                             `hold_results` and `hold_placements`"
                                .to_owned(),
                        ));
                    }
                    self.set_marker_among_entries(position, entries)?;
                } else if temporary {
                    self.set_temporary_marker(position)?;
                } else if hold_placements {
                    self.set_marker_holding_placements(position)?;
                } else if hold_results {
                    self.set_marker_holding(position)?;
                } else {
                    self.set_marker(position)?;
                }
                json!({})
            }
            Command::AddParameter {
                name,
                value,
                expression,
                unit,
                comment,
                min,
                max,
                step,
                strict,
                values,
                group,
                value_type,
                published,
                favorite,
                label,
                help,
                widget,
                value_labels,
                value_pictures,
                visible_when,
                formula,
                per_occurrence,
            } => {
                let unit = unit.as_deref().map(parse_unit).transpose()?;
                let limits = limits::LimitInput {
                    min,
                    max,
                    step,
                    strict,
                    values,
                    value_type,
                }
                .apply_to(mitcad_model::expr::ParamLimits::default())?;
                let form = parameter_forms::FormInput {
                    published,
                    favorite,
                    label,
                    help,
                    widget,
                    value_labels,
                    value_pictures,
                    visible_when,
                    formula,
                    reset: false,
                    per_occurrence,
                };
                // A formula without an expression is the expression too
                // (mitcad#2691).
                let expression = match (&value, expression) {
                    (None, None) => form.formula_text(),
                    (_, expression) => expression,
                };
                let edit = form.edit(true)?;
                let expression = expression_of(value, expression)?;
                let depth = self.undo_depth();
                // In its group (mitcad#2180) and with its form properties
                // (mitcad#2691) in the same undo step: a refused property
                // adds nothing.
                let added = self.as_one_step(|doc| {
                    match expression {
                        Expression::Number(value) => {
                            let unit = unit.unwrap_or(Unit::of_length(
                                doc.parameters().context().default_length_unit,
                            ));
                            let text = value_to_expression(value, unit);
                            doc.add_parameter_in_group(
                                &name,
                                &text,
                                Some(unit),
                                &comment,
                                limits,
                                &group,
                            )?;
                        }
                        Expression::Text(text) => {
                            doc.add_parameter_in_group(
                                &name, &text, unit, &comment, limits, &group,
                            )?;
                        }
                    }
                    doc.set_parameter_form(&name, &edit)?;
                    Ok(())
                });
                added.map_err(|e| parameter_refusal(self.parameters().table(), e))?;
                self.merge_undo(depth, &format!("Add Parameter {name}"));
                json!({})
            }
            Command::SetParameter {
                name,
                value,
                expression,
                unit,
                comment,
                favorite,
                min,
                max,
                step,
                strict,
                values,
                group,
                value_type,
                published,
                label,
                help,
                widget,
                value_labels,
                value_pictures,
                visible_when,
                formula,
                reset,
                per_occurrence,
            } => self.set_parameter_command(set_parameter::ParameterChange {
                name,
                value,
                expression,
                unit,
                comment,
                favorite,
                min,
                max,
                step,
                strict,
                values,
                group,
                value_type,
                published,
                label,
                help,
                widget,
                value_labels,
                value_pictures,
                visible_when,
                formula,
                reset,
                per_occurrence,
            })?,
            Command::SetUnits {
                length,
                sketch_length_decimals,
                sketch_length_trim,
                sketch_angle_decimals,
                sketch_angle_trim,
            } => {
                let length_unit = |text: &str| {
                    let unit = parse_unit(text)?;
                    match (unit.length(), unit.angle()) {
                        (Some((length, 1)), None) => Ok(length),
                        _ => Err(ApiError(format!("“{text}” is not a length unit"))),
                    }
                };
                let length = length_unit(&length)?;
                let decimals = sketch_length_decimals
                    .unwrap_or_default()
                    .iter()
                    .map(|(unit, places)| Ok((length_unit(unit)?, *places)))
                    .collect::<Result<Vec<_>, ApiError>>()?;
                let change = mitcad_model::SketchDisplayChange {
                    length_decimals: decimals,
                    length_trim: sketch_length_trim,
                    angle_decimals: sketch_angle_decimals,
                    angle_trim: sketch_angle_trim,
                };
                let changed = self.set_units_and_sketch_display(length, &change)?;
                json!({"changed": changed})
            }
            Command::RenameParameter { name, new_name } => {
                self.rename_parameter(&name, &new_name)?;
                json!({})
            }
            Command::RemoveParameterName { name } => {
                let (name, rewritten) = self.remove_parameter_name(&name)?;
                json!({"name": name, "rewritten": rewritten})
            }
            Command::DeleteParameter { name } => {
                self.delete_parameter(&name)?;
                json!({})
            }
            // A cancelled computation (P7) rejects these too.
            Command::Undo { keep_redo } => json!({"label": if keep_redo.unwrap_or(true) {
                self.try_undo()?
            } else {
                self.try_undo_dropping()?
            }}),
            Command::Redo => json!({"label": self.try_redo()?}),
            Command::Recompute { all } => {
                // Recompute All: one undo step when what it measured
                // changed (mitcad#1982).
                let changed = if all {
                    Some(self.try_recompute_all()?.1)
                } else {
                    self.try_recompute()?;
                    None
                };
                // The drawings of an older design file whose views now keep
                // what they show (mitcad#1293), one information each.
                let pinned: Vec<notice::Notice> = self
                    .take_drawing_notes()
                    .into_iter()
                    .map(|note| notice::Notice::new(NoticeLevel::Info, note))
                    .collect();
                let mut answer = if pinned.is_empty() {
                    json!({})
                } else {
                    json!({"notices": notice::to_json(&pinned)})
                };
                if let Some(changed) = changed {
                    answer["changed"] = json!(changed);
                }
                answer
            }
            Command::SetBodyVisible {
                uid,
                visible,
                expression,
            } => {
                match (visible, expression) {
                    (Some(_), Some(_)) => return Err(both("visible")),
                    (None, None) => {
                        return Err(ApiError(
                            "set_body_visible needs `visible` or `expression`".to_owned(),
                        ));
                    }
                    (Some(visible), None) => self.set_body_visible(uid, visible)?,
                    (None, Some(expression)) => self.bind_body_visible(uid, &expression)?,
                }
                json!({})
            }
            Command::SetBodyMaterial {
                expression: Some(expression),
                uid,
                material,
                appearance,
                appearance_id,
                library,
                project,
            } => {
                if material.is_some()
                    || appearance.is_some()
                    || appearance_id.is_some()
                    || library.is_some()
                    || project.is_some()
                {
                    return Err(ApiError(
                        "an `expression` is given without `material`, `appearance`, `library` \
                         and `project`"
                            .to_owned(),
                    ));
                }
                self.bind_body_material(uid, &expression)?;
                json!({})
            }
            Command::SetBodyMaterial {
                expression: None,
                uid,
                material,
                appearance,
                appearance_id,
                library,
                project,
            } => {
                if appearance.is_some() && appearance_id.is_some() {
                    return Err(ApiError(
                        "`appearance` (replace or keep) and `appearance_id` are given both"
                            .to_owned(),
                    ));
                }
                let choice = match appearance.as_deref() {
                    Some(text) => mitcad_model::AppearanceChoice::parse(text)?,
                    None => mitcad_model::AppearanceChoice::Auto,
                };
                let look = appearance_id.as_deref();
                match (library.as_deref(), material) {
                    (Some(library), Some(material)) => {
                        let library = mitcad_model::internal::document::library_kind(library)?;
                        let libraries =
                            self.print_libraries(project.as_deref().map(std::path::Path::new));
                        self.as_one_step(|doc| {
                            let id = doc.library_item_in_design(
                                &libraries,
                                library,
                                mitcad_model::print_library::ItemKind::Material,
                                &material,
                            )?;
                            doc.set_body_material_look(uid, Some(id.as_str()), choice, look)
                        })?;
                    }
                    (Some(_), None) => {
                        return Err(ApiError(
                            "a library is given with the material it has".to_owned(),
                        ));
                    }
                    (None, material) => {
                        self.set_body_material_look(uid, material.as_deref(), choice, look)?
                    }
                }
                json!({})
            }
            Command::SetBodyAppearance {
                uid,
                appearance,
                expression,
            } => {
                match (appearance, expression) {
                    (Some(_), Some(_)) => return Err(both("appearance")),
                    (_, Some(expression)) => self.bind_body_appearance(uid, &expression)?,
                    // The Appearance command (mitcad#1055): an appearance
                    // outside the list of the design's material the body
                    // is made of joins that list.
                    (appearance, None) => {
                        self.set_body_appearance_listed(uid, appearance.as_deref())?
                    }
                }
                json!({})
            }
            Command::SetFaceAppearance {
                uid,
                faces,
                appearance,
                expression,
                filament_material,
            } => {
                // The faces' filament material (mitcad#5758).
                let material = match &filament_material {
                    None => mitcad_model::FaceMaterial::Keep,
                    Some(Value::Null) => mitcad_model::FaceMaterial::Clear,
                    Some(Value::String(id)) => mitcad_model::FaceMaterial::Set(id.as_str()),
                    Some(_) => {
                        return Err(ApiError(
                            "`filament_material` must be a material id or null".to_owned(),
                        ));
                    }
                };
                match (appearance, expression) {
                    (Some(_), Some(_)) => return Err(both("appearance")),
                    (_, Some(_)) if filament_material.is_some() => {
                        return Err(ApiError(
                            "`filament_material` goes with `appearance`, not with `expression`"
                                .to_owned(),
                        ));
                    }
                    (_, Some(expression)) => self.bind_face_appearance(uid, &faces, &expression)?,
                    (appearance, None) => {
                        self.set_face_appearance_with(uid, &faces, appearance.as_deref(), material)?
                    }
                }
                json!({})
            }
            Command::ClearFaceAppearances { uid } => {
                self.clear_face_appearances(uid)?;
                json!({})
            }
            Command::ImportFile(command) => self.import_file_command(command)?,
            Command::Export(command) => self.export_command(command)?,
            Command::ExportSketch(command) => self.export_sketch_command(command)?,
            Command::MergeUndo {
                depth,
                label,
                sketch_steps,
            } => {
                if depth > self.undo_depth() {
                    return Err(ApiError(format!(
                        "undo depth {depth} is past the last step ({})",
                        self.undo_depth()
                    )));
                }
                self.merge_undo_with(depth, &label, sketch_steps.unwrap_or(true));
                json!({"undo_depth": self.undo_depth()})
            }
            Command::SetFeatureVisible { uid, visible } => {
                self.set_feature_visible(uid, visible)?;
                json!({})
            }
            Command::SetDatumDisplaySize { uid, size } => {
                self.set_datum_display_size(uid, size)?;
                json!({})
            }
            Command::SetDatumScreenSize { uid, on } => {
                self.set_datum_screen_size(uid, on)?;
                json!({})
            }
            Command::AcknowledgeWarnings { uids, acknowledged } => {
                self.acknowledge_warnings(&uids, acknowledged.unwrap_or(true))?;
                json!({})
            }
            // Named views (U5).
            Command::AddNamedView {
                name,
                eye,
                target,
                up,
                perspective,
                orthographic_faces,
                height,
                replace,
                display_state,
            } => {
                let view = NamedView {
                    name,
                    eye,
                    target,
                    up,
                    perspective,
                    orthographic_faces,
                    height,
                    display_state: display_state.filter(|s| !s.trim().is_empty()),
                };
                json!({"name": self.add_named_view(view, replace)?})
            }
            Command::DeleteNamedView { name } => {
                self.delete_named_view(&name)?;
                json!({})
            }
            Command::RenameNamedView { name, new_name } => {
                self.rename_named_view(&name, &new_name)?;
                json!({})
            }
            // The Origin folder and Isolate (P9).
            Command::SetOriginVisible { visible, opening } => {
                if opening {
                    self.set_origin_visible_on_open(visible);
                } else {
                    self.set_origin_visible(visible)?;
                }
                json!({})
            }
            Command::SetIsolation { items } => {
                self.set_isolation(items)?;
                json!({})
            }
            // The Center of Mass marker (mitcad#1094).
            Command::AddCenterOfMass => {
                self.add_center_of_mass()?;
                json!({})
            }
            Command::SetCenterOfMassVisible { visible } => {
                self.set_center_of_mass_visible(visible)?;
                json!({})
            }
            Command::DeleteCenterOfMass => {
                self.delete_center_of_mass()?;
                json!({})
            }
            Command::SetBodyTransparent { uid, transparent } => {
                self.set_body_transparent(uid, transparent)?;
                json!({})
            }
            // Timeline groups (P9).
            Command::GroupFeatures { features, name } => {
                json!({"name": self.group_features(&features, name.as_deref())?})
            }
            Command::Ungroup { name } => {
                self.ungroup(&name)?;
                json!({})
            }
            Command::RenameGroup { name, new_name } => {
                self.rename_group(&name, &new_name)?;
                json!({})
            }
            // The saved state (P8).
            Command::MarkSaved { names_replaced } => {
                self.mark_opened(names_replaced);
                json!({"revision": self.revision()})
            }
            // A release of the version history (mitcad#3548).
            Command::SetVersionRelease { release } => {
                let before = self.version_release().map(str::to_owned);
                let kept = self
                    .set_version_release(release.as_deref())
                    .map(str::to_owned);
                json!({"changed": kept != before, "release": kept})
            }
            // The caches (P7d).
            Command::ClearCache => {
                let (results, bytes) = self.clear_memory_cache();
                json!({"results": results, "bytes": bytes})
            }
            // Analyses kept in the document (mitcad#41).
            Command::AddAnalysis { def, name } => {
                json!({"name": self.add_analysis(def, name.as_deref())?})
            }
            Command::EditAnalysis { name, def, visible } => {
                self.edit_analysis(&name, def, visible)?;
                json!({})
            }
            Command::SetAnalysisVisible { name, visible } => {
                self.set_analysis_visible(&name, visible)?;
                json!({})
            }
            Command::RenameAnalysis { name, new_name } => {
                self.rename_analysis(&name, &new_name)?;
                json!({})
            }
            Command::DeleteAnalysis { name } => {
                self.delete_analysis(&name)?;
                json!({})
            }
            Command::DuplicateAnalysis { name, new_name } => {
                json!({"name": self.duplicate_analysis(&name, new_name.as_deref())?})
            }
            // Appearances kept in the document (mitcad#46).
            Command::CreateAppearance(change) => {
                json!({"id": self.create_appearance(&change)?})
            }
            Command::EditAppearance(change) => {
                let id = change.id.clone().ok_or_else(|| {
                    ApiError("edit_appearance needs the appearance's id".to_owned())
                })?;
                self.edit_appearance(&id, &change)?;
                json!({})
            }
            Command::DeleteAppearance { id } => {
                let deleted = self.delete_appearance(&id)?;
                let faces: Vec<Value> = deleted
                    .faces
                    .iter()
                    .map(|(body, face)| json!({"body": body, "face": face}))
                    .collect();
                let mut result = json!({"bodies": deleted.bodies, "faces": faces});
                // The features whose faces followed it (mitcad#5754).
                if !deleted.features.is_empty() {
                    result["features"] = json!(deleted.features);
                }
                result
            }
            // Render settings of the document (mitcad#47).
            Command::SetRenderSettings(change) => {
                json!({"changed": self.set_render_settings(&change)?})
            }
            Command::ResetRenderSettings => {
                json!({"changed": self.reset_render_settings()?})
            }
            Command::AddRenderLight(fields) => {
                json!({"id": self.add_render_light(&fields)?})
            }
            Command::EditRenderLight(mut fields) => {
                let Some(Value::String(id)) = fields.remove("id") else {
                    return Err(ApiError(
                        "edit_render_light needs the light's id".to_owned(),
                    ));
                };
                json!({"changed": self.edit_render_light(&id, &fields)?})
            }
            Command::DeleteRenderLight { id } => {
                self.delete_render_light(&id)?;
                json!({})
            }
            // Shots of the Render workspace (mitcad#2013).
            Command::AddRenderShot(fields) => {
                json!({"id": self.add_render_shot(&fields)?})
            }
            Command::EditRenderShot(mut fields) => {
                let Some(Value::String(id)) = fields.remove("id") else {
                    return Err(ApiError("edit_render_shot needs the shot's id".to_owned()));
                };
                json!({"changed": self.edit_render_shot(&id, &fields)?})
            }
            Command::DeleteRenderShot { id } => {
                self.delete_render_shot(&id)?;
                json!({})
            }
            // Sheet-metal Flat Patterns (mitcad#208).
            Command::SetFlatPattern {
                body,
                stationary,
                x_axis,
                reference_side,
                shown,
                face,
            } => {
                // A drawing's Flat Pattern views of the body turn to the
                // other side with its Seen From: their details and
                // annotations follow, in the same undo step (mitcad#4781).
                let turned = match reference_side {
                    Some(side) => self.seen_from_turns(body, side)?,
                    None => Vec::new(),
                };
                // Another fixed panel turns and moves the blank in them:
                // what they keep in their coordinates follows it
                // (mitcad#4827).
                let turned =
                    self.fixed_panel_moves(body, stationary, x_axis, reference_side, turned)?;
                if turned.is_empty() {
                    self.set_flat_pattern(body, stationary, face, x_axis, reference_side, shown)?;
                } else {
                    self.as_one_step(|doc| {
                        for (uid, drawing) in turned {
                            // A drawing the design cannot change (a linked
                            // component's) keeps its places.
                            let _ = doc.set_drawing(uid, "Edit Flat Pattern".to_owned(), drawing);
                        }
                        let face = face.clone();
                        doc.set_flat_pattern(body, stationary, face, x_axis, reference_side, shown)
                    })?;
                }
                json!({})
            }
            Command::RemoveFlatPattern { body } => {
                self.remove_flat_pattern(body)?;
                json!({})
            }
            Command::ExportFlatPatternDxf(command) => self.export_flat_pattern_command(command)?,
            Command::ExportBendTable(command) => self.export_bend_table_command(command)?,
            Command::ExportDrawing(command) => self.export_drawing_command(command)?,
            Command::SetPrintBedFace { uid, face } => {
                self.set_print_bed_face(uid, face.as_deref())?;
                json!({})
            }
            Command::SheetFlangeProfile { def } => {
                let made = self.sheet_flange_profile(&def)?;
                json!({"sketch": made.sketch, "plane": made.plane, "added": made.added})
            }
            Command::SetViewShow {
                origins,
                construction,
                sketches,
                planes,
                axes,
                points,
                curves,
                planar_sketches,
                sketches_3d,
                surface_bodies,
                mesh_bodies,
                joints,
                annotations,
                occurrence,
            } => {
                use mitcad_model::ShowKind as K;
                // In View › Show's order: a group before its kinds, so that
                // `construction: false, planes: true` hides all but planes.
                let changes: Vec<(K, bool)> = [
                    (K::Origins, origins),
                    (K::Construction, construction),
                    (K::Planes, planes),
                    (K::Axes, axes),
                    (K::Points, points),
                    (K::Curves, curves),
                    (K::Sketches, sketches),
                    (K::PlanarSketches, planar_sketches),
                    (K::Sketches3d, sketches_3d),
                    (K::SurfaceBodies, surface_bodies),
                    (K::MeshBodies, mesh_bodies),
                    (K::Joints, joints),
                    (K::Annotations, annotations),
                ]
                .into_iter()
                .filter_map(|(kind, shown)| shown.map(|shown| (kind, shown)))
                .collect();
                let path = occurrence
                    .as_deref()
                    .map(|text| self.view_show_path(text))
                    .transpose()?;
                self.set_view_show(&changes, path.as_deref())?;
                json!({})
            }
            Command::SetFolderVisible {
                component,
                folder,
                visible,
            } => {
                let component = component
                    .as_deref()
                    .map(|c| self.component_ref(c))
                    .transpose()?
                    .unwrap_or(mitcad_model::ids::ComponentUid::ROOT);
                self.set_folder_visible(component, folder, visible)?;
                json!({})
            }
            Command::SetSketchDimensionsShown { sketch, shown } => {
                self.set_sketch_dimensions_shown(sketch, shown)?;
                json!({})
            }
            Command::SetJointShown { joint, shown } => {
                self.set_joint_shown(joint, shown)?;
                json!({})
            }
            Command::SetSelectable {
                body,
                sketch,
                occurrence,
                selectable,
            } => {
                let item = mitcad_model::Unselectable {
                    body,
                    sketch,
                    occurrence,
                };
                self.set_selectable(item, selectable)?;
                json!({})
            }
            // A body's folder in its component's Bodies folder (mitcad#1802).
            Command::SetBodyFolder { uid, folder } => {
                self.set_body_folder(uid, folder.as_deref())?;
                json!({})
            }
            Command::AddFlatPack(c) => sheet_process::add_flat_pack(self, *c)?,
            Command::AddStandardBox(c) => sheet_process::add_standard_box(self, *c)?,
            Command::ExportDieLine(c) => sheet_process::export_die_line(self, *c)?,
            Command::EditStandardBox(c) => sheet_process::edit_standard_box(self, *c)?,
            Command::AddGlueFlap(c) => sheet_process::add_glue_flap(self, *c)?,
            // Recovered work keeps what its file has that this build does
            // not read (mitcad#2587): no undo step, nothing recomputed.
            Command::KeepFieldsNotRead { path } => {
                self.keep_fields_not_read(std::path::Path::new(&path))
                    .map_err(|e| ApiError(e.to_string()))?;
                unknown_fields_json(self, None)
            }
            // Neither a face nor a direction takes the orientation away
            // (mitcad#2910).
            Command::SetPrintOrientation { uid, face, down } => {
                use mitcad_model::PrintOrientation;
                let orientation = match (face, down) {
                    (Some(_), Some(_)) => {
                        return Err(ApiError(
                            "give the print orientation either as a face or as a direction down"
                                .to_owned(),
                        ));
                    }
                    (Some(face), None) => Some(PrintOrientation::Face(face)),
                    (None, Some(down)) => Some(PrintOrientation::Down(down)),
                    (None, None) => None,
                };
                self.set_print_orientation(uid, orientation)?;
                json!({"print_orientation": self.print_orientation_json(uid)})
            }
            // Bend Order (mitcad#3124): the order in force after it.
            Command::SetBendOrder {
                body,
                bends,
                first,
                automatic,
            } => {
                if automatic {
                    if !bends.is_empty() || first.is_some() {
                        return Err(ApiError(
                            "the automatic bend order takes no bends or first number".to_owned(),
                        ));
                    }
                    self.reset_bend_order(body)?;
                } else {
                    if bends.is_empty() {
                        return Err(ApiError(
                            "give the bends to number, or `automatic`".to_owned(),
                        ));
                    }
                    self.set_bend_order(body, &bends, first.unwrap_or(1))?;
                }
                let order = self.bend_order(body)?;
                json!({
                    "bend_order": order
                        .iter()
                        .enumerate()
                        .map(|(i, bend)| json!({"number": i + 1, "bend": bend}))
                        .collect::<Vec<_>>(),
                })
            }
            // A body's grain direction (mitcad#4366): the body's own after
            // it, null when cleared.
            Command::SetBodyGrain { uid, along } => {
                self.set_body_grain(uid, along)?;
                json!({"grain": self.body_own_grain(uid)})
            }
            Command::ExportQuotePackage(command) => quote_package::export(self, &command)?,
            // The parts of a wing for the workshop (mitcad#7785).
            Command::ExportWingProduction(command) => wing_production::export(self, &command)?,
            Command::NestWingProduction(command) => wing_production::nest_groups(self, &command)?,
            Command::SwitchBoard { body, to } => board_switch::switch_board(self, body, to)?,
            // A propeller blade's stations (mitcad#7254).
            Command::AddPropellerStation(command) => propellers::add_station(self, command)?,
            Command::EditPropellerStation(command) => propellers::edit_station(self, command)?,
            Command::RemovePropellerStations(command) => {
                propellers::remove_stations(self, &command)?
            }
        })
    }

    fn checked_preview(&mut self, json: &str) -> Result<String, ApiError> {
        let mut value = read_json(json)?;
        // Pose Component's `pose_by_move` (mitcad#3494) shows what the
        // Move it is made of shows: its preview is that Move's.
        if value.get("cmd").and_then(Value::as_str) == Some("pose_by_move")
            && let Some(object) = value.as_object_mut()
        {
            object.insert("cmd".to_owned(), json!("add_feature"));
        }
        // A Flex definition's nodes picked in other components
        // (mitcad#1713, `flex.rs`).
        flex::place_definition(self, &mut value, true)?;
        // A thread's or a tapped hole's library size (mitcad#4520).
        thread_library::choose_in_definition(self, &mut value)?;
        // Sheet rules chosen from a library (mitcad#6984).
        sheet_rules_library::choose_in_definition(self, &mut value)?;
        // Motions: a study's playback, a driven joint (mitcad#454).
        if let Some((report, outcome)) = self.motion_preview(&value)? {
            let mut value = preview_json(&report);
            if let (Value::Object(out), Value::Object(more)) = (&mut value, outcome) {
                out.extend(more);
            }
            return Ok(value.to_string());
        }
        // Extrude's automatic operation (mitcad#289).
        let mut auto = None;
        // A thread's fits (mitcad#1632).
        let mut fitted = None;
        // The feature of a batch that fails first (mitcad#3829).
        let mut batch_failed = None;
        // The display size the panel's Display Size gives the previewed
        // plane or axis (mitcad#4634): None, its own.
        let mut pending_size: Option<Option<f64>> = None;
        // Whether the caller draws what the feature removes (mitcad#6251).
        let mut removes = false;
        let report = if let Some(rules) = inline_face_rules(&value) {
            let (rules, face, name) = face_with_rules(rules, &value)?;
            self.preview_face_with_rules(&rules, &face, name.as_deref())?
        } else {
            let command = parse::<PreviewCommand>(value, "preview command")?;
            // As the command would (mitcad#693).
            match &command {
                PreviewCommand::AddFeature {
                    def,
                    more,
                    display_size,
                    placement_sketch,
                    removed_material,
                    ..
                } => {
                    removes = *removed_material;
                    // A hole's placement sketch (mitcad#4777), as the
                    // command refuses it with another feature.
                    if !placement_sketch.is_empty() && !matches!(def, FeatureDef::Hole(_)) {
                        return Err(ApiError(
                            "a placement sketch is a hole's: placement_sketch goes with a hole only"
                                .to_owned(),
                        ));
                    }
                    self.check_two_side_distances(def, None)?;
                    for def in more {
                        self.check_two_side_distances(def, None)?;
                    }
                    check_new_display_size(self, def, *display_size)?;
                    pending_size = Some(*display_size);
                }
                PreviewCommand::EditFeature {
                    uid,
                    def,
                    display_size,
                    removed_material,
                    ..
                } => {
                    removes = *removed_material;
                    self.check_two_side_distances(def, Some(*uid))?;
                    if let Some(size) = display_size {
                        check_new_display_size(self, def, *size)?;
                    }
                    pending_size = *display_size;
                }
            }
            match command {
                // Features added together (mitcad#3829): each computed
                // after the one before, the first that fails named by its
                // index.
                PreviewCommand::AddFeature {
                    def,
                    name,
                    component,
                    more,
                    fit_faces,
                    auto_operation,
                    ..
                } if !more.is_empty() => {
                    if fit_faces || auto_operation {
                        return Err(ApiError(
                            "a preview of several features takes no `fit_faces` or `auto_operation`"
                                .to_owned(),
                        ));
                    }
                    let component = match component {
                        Some(component) => Some(self.component_ref(&component)?),
                        None => None,
                    };
                    let (report, failed) =
                        self.preview_add_batch(&def, &more, name.as_deref(), component)?;
                    batch_failed = failed;
                    report
                }
                // A thread with its faces fitted (mitcad#1632).
                PreviewCommand::AddFeature {
                    def,
                    name,
                    fit_faces: true,
                    shared,
                    ..
                } => {
                    let (report, fits, left) =
                        self.preview_add_fitted(&def, name.as_deref(), shared)?;
                    fitted = Some((fits, left));
                    report
                }
                // In a component named (mitcad#1856), as add_feature adds it.
                PreviewCommand::AddFeature {
                    def,
                    name,
                    component: Some(component),
                    ..
                } => {
                    let component = self.component_ref(&component)?;
                    self.preview_add_to(&def, name.as_deref(), Some(component))?
                }
                PreviewCommand::AddFeature {
                    def,
                    name,
                    auto_operation: false,
                    ..
                } => self.preview_add(&def, name.as_deref())?,
                PreviewCommand::AddFeature { def, name, .. } => {
                    let (report, choice) = self.preview_add_auto(&def, name.as_deref())?;
                    auto = choice;
                    report
                }
                PreviewCommand::EditFeature {
                    uid,
                    def,
                    auto_operation: false,
                    through,
                    ..
                } => {
                    // A marker of the timeline the user sees (mitcad#2353).
                    let through = through.map(|t| t + self.in_place_leading());
                    self.preview_edit_through(uid, &def, through)?
                }
                PreviewCommand::EditFeature {
                    uid, def, through, ..
                } => {
                    let through = through.map(|t| t + self.in_place_leading());
                    let (report, choice) = self.preview_edit_auto_through(uid, &def, through)?;
                    auto = choice;
                    report
                }
            }
        };
        let mut value = preview_json(&report);
        // What New Bodies and New Components make of each area
        // (mitcad#7513).
        made_areas::add_to(&mut value, self, &self.previewed_areas());
        if let Some(datum) = self.preview_datum() {
            value["datum"] = analysis::datum_json(&datum);
            // Where the view draws it, as the finished one (mitcad#1827).
            if let Some((drawn, source)) = self.preview_drawn(pending_size) {
                value["datum"]["drawn"] = analysis::drawn_json(&drawn, source);
            }
            // Plane Along Path's path at Distance 0 and 1, its length and
            // whether it closes (mitcad#3529): the panel's markers there.
            // Point Along Path's too (mitcad#4639).
            if let Some(limits) = self.preview_path_limits() {
                value["path_limits"] = json!(limits);
            }
        }
        // An Intersection Curve's curve as the `feature_curves` query gives
        // the finished one (mitcad#1496): the view draws it as the preview.
        // Curves apart (an Isoparametric Curve's, mitcad#2522) also as
        // `polylines`.
        if let Some(curve) = self.preview_curve() {
            let mut drawn = json!({});
            feature_curves::add_polylines(&mut drawn, &curve);
            value["curve"] = drawn;
        }
        // A Composite Curve's length, whether it closes, its start and its
        // direction there (mitcad#3866): its panel's readout and marker.
        if let Some(run) = self.preview_composite_run() {
            value["composite_curve"] = json!(run);
        }
        // A Curve Through Points' length, start, direction and end
        // (mitcad#4130): its panel's readout and markers.
        if let Some(run) = self.preview_through_points_run() {
            value["curve_through_points"] = json!(run);
        }
        // A Curve on Face's held ends where its curve meets what holds them
        // (mitcad#4413): its panel's markers of the first and the last point.
        if let Some(held) = self.preview_curve_on_face_held() {
            value["curve_on_face"] = json!(held);
        }
        // A Split Body's pieces before it kept some, each with a point for
        // its dot and what keeps it (mitcad#2504): the panel's Pieces.
        let choices = self.preview_piece_choices();
        if !choices.is_empty() {
            value["piece_choices"] = json!(choices);
        }
        // A Kerf Cuts feature's layout, as the `kerf_cuts` query gives it, for its
        // panel's result line (mitcad/Mitcad#964).
        if let Some(output) = self.preview_kerf_cuts() {
            let mut layout = json!({});
            kerf_cuts::add_layout(&mut layout, &output);
            value["kerf_cuts"] = layout;
        }
        // A Bend Board feature's bends, as the `bend_board` query gives them,
        // for its panel's result lines.
        if let Some(output) = self.preview_bend_board() {
            let mut report = json!({});
            bend_board::add_report(&mut report, &output);
            value["bend_board"] = report;
        }
        // What a Rebuild Surface did to each face (mitcad#6976): its control
        // points before and after and its deviation, for its panel's readout.
        let rebuilt = self.preview_rebuilt_faces();
        if !rebuilt.is_empty() {
            value["rebuilt_faces"] = json!(rebuilt);
        }
        // How deep a Dogbone's or a Mortise and Tenon's cutter goes
        // (mitcad#7226): its panel tells a tool that is too short.
        if let Some(depth) = self.preview_cut_depth() {
            value["cut_depth"] = json!(depth);
        }
        // A Propeller's hub, blade and stations as the `propeller_blade`
        // query gives them (mitcad#7254): its panel's readouts and markers.
        if let Some(report) = self.preview_propeller(&[]) {
            value["propeller"] = propellers::report_json(&report);
        }
        if let Some(choice) = auto {
            value["auto_operation"] =
                json!({"operation": choice.operation, "objects": choice.objects});
        }
        // Which feature of a batch failed (mitcad#3829): 0 the `def`, 1 the
        // first of `more`; the panel names its body.
        if let Some(index) = batch_failed {
            value["failed_definition"] = json!(index);
        }
        // A thread's faces that do not fit it, for the Thread panel's note
        // (mitcad#1632), and the fits the preview made.
        let misses = self.preview_thread_fits();
        if !misses.is_empty() {
            value["thread_fits"] = thread_fits_json(self, &misses);
        }
        if let Some((fits, left)) = fitted {
            value["fitted"] = json!(fits.iter().map(auto_fix::fit_json).collect::<Vec<_>>());
            if !left.is_empty() {
                value["fit_left"] = fit_left_json(&left);
            }
        }
        // What the feature removes from each body it changes (mitcad#6251):
        // the view marks this as removed, not the whole tool.
        if removes && let Some(removed) = self.preview_removed_material()? {
            let bodies: Vec<Value> = removed
                .bodies
                .iter()
                .map(|from| {
                    let mut entry =
                        json!({"body": from.body, "shown": from.shown, "amount": from.amount});
                    if let Some(occurrence) = &from.occurrence {
                        entry["occurrence"] = json!(occurrence);
                    }
                    entry
                })
                .collect();
            value["removed_material"] = json!(bodies);
            if !removed.unknown.is_empty() {
                value["removed_material_unknown"] = json!(removed.unknown);
            }
        }
        Ok(value.to_string())
    }

    fn require_body(&self, uid: BodyUid) -> Result<&K::Shape, ApiError> {
        self.body_shape(uid)
            .ok_or_else(|| ApiError(format!("body {uid} does not exist at the timeline marker")))
    }

    fn add_suppressed_when(&self, uid: FeatureUid, value: &mut Value) {
        let Some(text) = self.suppressed_when(uid) else {
            return;
        };
        value["suppressed_when"] = json!(text);
        value["dependencies"] = json!(mitcad_model::DocState::expression_parameters([text]));
        if let Some(warning) = self.state().feature_binding_warning(uid) {
            value["binding_warning"] = json!(warning);
        }
    }

    fn timeline_json(&self) -> Value {
        let used = self.state().used_sketches();
        let sketches = self.state().sketches_used_by();
        // Without the assembly around a design edited in place, which comes
        // first (mitcad#2353): the design's own features and marker.
        let leading = self.in_place_leading();
        let features: Vec<Value> = self
            .timeline()
            .into_iter()
            .skip(leading)
            .map(|item| {
                // A feature that succeeded with warnings is `warning` (P9:
                // yellow in the timeline). Its notices and their worst
                // level (mitcad#1040): `error` carries only a failure.
                let notices = item.notices();
                let mut value = json!({
                    "uid": item.entry.uid,
                    "name": item.entry.name,
                    "type": item.entry.def.type_name(),
                    "suppressed": item.entry.suppressed,
                    "status": item.status_text(),
                    "error": item.error(),
                    "level": item.level().map(NoticeLevel::as_str),
                });
                if !notices.is_empty() {
                    value["notices"] = notice::to_json(&notices);
                }
                // A curve feature (mitcad#5358): the application lists it
                // under Construction, picks its curve in the view and lets
                // the inputs that take a curve feature's curve take it.
                if item.entry.def.curve_feature() {
                    value["curve_feature"] = json!(true);
                }
                // Its warning acknowledged (mitcad#1935): not yellow, not
                // counted in the warnings badge; still its notices.
                if self.warning_acknowledged(item.entry.uid) {
                    value["acknowledged"] = json!(true);
                }
                // Its remarks (mitcad#1914): among its notices too.
                add_remarks(&mut value, &remark_notices(item.remarks, item.entry.uid));
                if !item.entry.component.is_root() {
                    value["component"] = json!(item.entry.component);
                }
                // The component a new-component operation makes, which its
                // bodies are in (mitcad#2185): the timeline marks it in
                // that component's colour, at once after an edit.
                // Of New Components' several (mitcad#7513) none is: they are
                // all in `made_components`.
                let made: Vec<mitcad_model::ComponentUid> =
                    self.assembly().all_created_by(item.entry.uid).collect();
                if !made.is_empty() {
                    if let [one] = made.as_slice() {
                        value["made_component"] = json!(one);
                    }
                    value["made_components"] = json!(made);
                }
                // What the importer said about it (mitcad#170): also its
                // last notice, as information.
                if let Some(note) = item.import_note {
                    value["import"] = json!(note);
                }
                // A sketch's or construction feature's light bulb, and
                // whether it was set or follows the default (mitcad#7).
                if let Some(visible) = self.state().feature_shown(item.entry, &used) {
                    value["visible"] = json!(visible);
                    value["visible_set"] = json!(self.feature_visible(item.entry.uid).is_some());
                }
                // The folder of the Sketches or Construction folder it is
                // in (mitcad#7754).
                if let Some(folder) = self.state().feature_folder(item.entry) {
                    value["folder"] = json!(folder);
                }
                // A sketch's degrees of freedom (P9: the browser marks a
                // fully constrained one).
                if let Some(sketch) = self.sketch_output(item.entry.uid) {
                    value["dof"] = json!(sketch.solved.status.dof);
                    // Its linked projections Project Again repairs
                    // (mitcad#1303): the timeline offers it then.
                    let again = crate::sketch::again_candidates(&sketch.follow).len();
                    if again > 0 {
                        value["project_again"] = json!(again);
                    }
                    // The earlier sketches whose curves it projects,
                    // linked (mitcad#4678): the timeline offers Project
                    // Sketch Again then.
                    if let FeatureDef::Sketch(def) = &item.entry.def {
                        let sketches: std::collections::BTreeSet<FeatureUid> = def
                            .projections
                            .iter()
                            .filter_map(|p| p.source.sketch())
                            .filter(|e| matches!(e.entity, mitcad_model::sketch::Ref::Curve(_)))
                            .map(|e| e.sketch)
                            .collect();
                        if !sketches.is_empty() {
                            value["sketch_projections"] = json!(sketches.len());
                        }
                    }
                }
                // A 3D sketch's too, when it solved (mitcad#1524).
                if let Some(status) = self
                    .spatial_sketch(item.entry.uid)
                    .and_then(|o| o.solved.as_ref())
                    .map(|s| &s.status)
                {
                    value["dof"] = json!(status.dof);
                }
                // A reference's link to its sources (mitcad#3200): the
                // timeline offers Detach from Source or Link to Source.
                if let Some(detached) =
                    mitcad_model::features::reference_geometry::reference_detached(&item.entry.def)
                {
                    value["source_link"] = json!(if detached { "detached" } else { "linked" });
                }
                // The sketches it uses: the browser lists it under each
                // (mitcad#177).
                if let Some(uses) = sketches.get(&item.entry.uid) {
                    value["sketches"] = json!(uses);
                }
                // Its direct references to other components' geometry
                // (mitcad#3288): the browser marks both ends' rows.
                let links = self.geometry_links(item.entry.uid);
                if !links.is_empty() {
                    value["geometry_links"] = geometry_links_json(&links);
                }
                // Where a sketch of a component was made (mitcad#4478): the
                // application draws it there.
                if let Some(place) = self.sketch_place(item.entry.uid) {
                    value["place"] = json!(place);
                }
                // The body an Infill Zones feature is of and its zones'
                // densities in percent (mitcad#6068): the browser lists it
                // under the body.
                if let FeatureDef::InfillZones(def) = &item.entry.def {
                    value["infill_zones"] = json!({
                        "body": def.body.to_string(),
                        "densities": def.zones.iter().map(|z| z.density).collect::<Vec<_>>(),
                    });
                }
                self.add_suppressed_when(item.entry.uid, &mut value);
                // How many of its warnings Auto Fix can write into its
                // definition (mitcad#1223): the timeline offers it then.
                if !item.warnings.is_empty() {
                    let fixable = self.auto_fixable(item.entry.uid);
                    if fixable > 0 {
                        value["auto_fix"] = json!(fixable);
                    }
                    // A thread's fit that would change a named parameter
                    // other places use (mitcad#1632): the application asks
                    // which way before Auto Fix.
                    let choices = self.auto_fix_choices(item.entry.uid);
                    if !choices.is_empty() {
                        value["auto_fix_choices"] = json!(
                            choices
                                .iter()
                                .map(|(parameter, others)| json!({"parameter": parameter,
                                                                   "others": others}))
                                .collect::<Vec<_>>()
                        );
                    }
                }
                value
            })
            .collect();
        let mut value =
            json!({"marker": self.marker().saturating_sub(leading), "features": features});
        // Timeline groups (P9), when there are any.
        if !self.timeline_groups().is_empty() {
            value["groups"] = json!(self.timeline_groups());
        }
        // When components were made and copied, where no feature says so
        // (mitcad#6671), when there are any.
        let entries = self.timeline_entries();
        if !entries.is_empty() {
            value["entries"] = entries
                .iter()
                .map(|e| {
                    json!({"occurrence": e.occurrence, "kind": e.kind, "name": e.name,
                           "component": e.component, "parent": e.parent,
                           "position": e.position.saturating_sub(leading),
                           "before_marker": e.before_marker})
                })
                .collect();
            value["marker_entries"] = json!(self.marker_entries());
        }
        value
    }

    fn bodies_json(&self, properties: bool, volumes: bool) -> Result<Value, ApiError> {
        let mut bodies = Vec::new();
        let all = self.bodies();
        // The boxes `properties` gives, measured beside each other where the
        // kernel can, else body by body (mitcad#7461: a pattern's 62 copies
        // of a body of 178 spline faces took 5 s one after another).
        let mut boxes = None;
        if properties {
            let shapes: Vec<&K::Shape> = all.iter().map(|body| body.shape).collect();
            boxes = self
                .kernel()
                .bounding_boxes(&shapes)
                .ok()
                .filter(|boxes| boxes.len() == shapes.len())
                .map(Vec::into_iter);
        }
        for body in all {
            let measured = boxes.as_mut().map(|boxes| boxes.next().flatten());
            let mut value = json!({"uid": body.uid, "name": body.name});
            if let Some(component) = self.body_component(body.uid).filter(|c| !c.is_root()) {
                value["component"] = json!(component);
            }
            self.add_body_attributes(body.uid, &mut value);
            // What the body is made of (mitcad#4534: the Browser's icon of a
            // solid, surface or mesh body), asked once: before it only with
            // `properties`. A kernel that cannot tell gives none.
            let kind = self.kernel().body_kind(body.shape).ok();
            if let Some(kind) = kind {
                value["kind"] = json!(kind.as_str());
            }
            // The app's inputs of surface operations leave mesh bodies out
            // (mitcad#399).
            if kind == Some(mitcad_model::BodyKind::Mesh) {
                value["mesh"] = json!(true);
            }
            // An Envelope's body (mitcad#1271).
            if self
                .feature(body.uid.feature)
                .is_some_and(|f| matches!(f.def, FeatureDef::Envelope(_)))
            {
                value["envelope"] = json!(true);
            }
            // A wing that only shows where its structure is (mitcad#7196).
            self.mark_reference(body.uid, &mut value);
            if volumes && !properties {
                let mass = self
                    .kernel()
                    .mass_properties(body.shape)
                    .map_err(|e| ApiError(format!("{}: {e}", body.name)))?;
                value["volume"] = json!(mass.volume);
            }
            if properties {
                let kernel = self.kernel();
                let error =
                    |e: mitcad_model::kernel::KernelError| ApiError(format!("{}: {e}", body.name));
                let mass = kernel.mass_properties(body.shape).map_err(error)?;
                value["volume"] = json!(mass.volume);
                value["area"] = json!(mass.area);
                value["center"] = json!(mass.center);
                let bounds = match measured {
                    Some(bounds) => bounds,
                    None => kernel.bounding_box(body.shape).map_err(error)?,
                };
                if let Some(bounds) = bounds {
                    value["bbox"] = json!({"min": bounds.min, "max": bounds.max});
                }
                value["faces"] = json!(kernel.face_count(body.shape).map_err(error)?);
                value["edges"] = json!(kernel.edge_count(body.shape).map_err(error)?);
            }
            bodies.push(value);
        }
        Ok(Value::Array(bodies))
    }

    fn add_body_versions(&self, bodies: &mut Value) {
        for body in bodies.as_array_mut().into_iter().flatten() {
            let version = body["uid"]
                .as_str()
                .and_then(|uid| uid.parse::<BodyUid>().ok())
                .and_then(|uid| self.body_version(uid));
            if let Some(version) = version {
                body["version"] = json!(format!("{version:032x}"));
            }
        }
    }

    fn add_body_boxes(
        &self,
        bodies: &mut Value,
        known: &std::collections::BTreeMap<String, String>,
    ) {
        // The boxes of the bodies the caller does not have at their
        // versions, measured beside each other where the kernel can, else
        // body by body (mitcad#2021: the MCP server's snapshot before the
        // first command after opening a design of 815 bodies measured them
        // all, one after another, for 7 s; a box is kept on its shape once
        // measured).
        let shapes: Vec<Option<&K::Shape>> = bodies
            .as_array()
            .into_iter()
            .flatten()
            .map(|body| {
                let uid = body["uid"].as_str()?;
                let uid_parsed = uid.parse::<BodyUid>().ok()?;
                let version = self.body_version(uid_parsed);
                if version.is_some_and(|v| known.get(uid) == Some(&format!("{v:032x}"))) {
                    return None;
                }
                self.body_shape(uid_parsed)
            })
            .collect();
        let present: Vec<&K::Shape> = shapes.iter().flatten().copied().collect();
        let mut measured = match self.kernel().bounding_boxes(&present) {
            Ok(boxes) if boxes.len() == present.len() => boxes.into_iter(),
            _ => present
                .iter()
                .map(|shape| self.kernel().bounding_box(shape).ok().flatten())
                .collect::<Vec<_>>()
                .into_iter(),
        };
        for (body, shape) in bodies.as_array_mut().into_iter().flatten().zip(&shapes) {
            let bounds = shape.and_then(|_| measured.next().flatten());
            if let Some(bounds) = bounds {
                body["bbox"] = json!({"min": bounds.min, "max": bounds.max});
            }
        }
    }

    fn add_face_with_rules_command(
        &mut self,
        rules: Value,
        command: &Value,
    ) -> Result<Value, ApiError> {
        for key in command.as_object().into_iter().flat_map(|o| o.keys()) {
            if !matches!(key.as_str(), "cmd" | "def" | "name" | "component") {
                return Err(ApiError(format!("invalid command: unknown field `{key}`")));
            }
        }
        let (rules, face, name) = face_with_rules(rules, command)?;
        let component = command
            .get("component")
            .and_then(Value::as_str)
            .map(|c| self.component_ref(c))
            .transpose()?;
        let added = self.add_face_with_rules(&rules, &face, name.as_deref(), component)?;
        let rules = self
            .features()
            .take_while(|f| f.uid != added.uid)
            .last()
            .map(|f| f.uid);
        Ok(json!({"uid": added.uid, "name": added.name, "rules": rules,
                  "parameters": names(&added.parameters)}))
    }
}

/// The `profiles` query's parts on standard error with `MITCAD_LOG_TIMING`
/// (not `0`), as the recompute's lines, when it took 50 ms or more
/// (mitcad#5649: a dense design's took 0.3 to 0.45 s at each refresh): the
/// regions listed, the sketches' outline sets and the regions' hashes. (A
/// log: the translations' message scan passes `eprintln!` texts by.)
fn log_profiles_query(
    total: std::time::Duration,
    count: usize,
    listed: std::time::Duration,
    outlines: std::time::Duration,
    hashes: std::time::Duration,
) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let on = *ON.get_or_init(|| {
        std::env::var_os("MITCAD_LOG_TIMING").is_some_and(|v| v != "0" && !v.is_empty())
    });
    if !on || total < std::time::Duration::from_millis(50) {
        return;
    }
    let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
    eprintln!(
        "Timing profiles query in the model: {:.2} ms, {count} profiles: listed {:.2} ms, \
         outline sets {:.2} ms, hashes {:.2} ms",
        ms(total),
        ms(listed),
        ms(outlines),
        ms(hashes)
    );
}

/// A hash of a profile region's geometry and sketch frame (the `profiles`
/// query's `hash`): the same while the face built from them would be. The
/// numbers are hashed by their bits (P9: formatting them through `Debug`
/// took 90-100 ms for the 594 profiles of a large corpus design). Public
/// for the app's cache of profile faces (mitcad#2719).
pub fn profile_hash(frame: &SketchFrame, region: &ProfileRegion) -> String {
    use mitcad_model::profile::SegmentGeometry as G;
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    fn numbers(hasher: &mut DefaultHasher, values: &[f64]) {
        for value in values {
            value.to_bits().hash(hasher);
        }
    }
    let mut hasher = DefaultHasher::new();
    numbers(&mut hasher, &frame.origin);
    numbers(&mut hasher, &frame.x_axis);
    numbers(&mut hasher, &frame.y_axis);
    region.key.hash(&mut hasher);
    region.loops.len().hash(&mut hasher);
    for profile_loop in &region.loops {
        profile_loop.segments.len().hash(&mut hasher);
        for segment in &profile_loop.segments {
            segment.key.hash(&mut hasher);
            std::mem::discriminant(&segment.geometry).hash(&mut hasher);
            match &segment.geometry {
                G::Line { start, end } => {
                    numbers(&mut hasher, &[start[0], start[1], end[0], end[1]])
                }
                G::Arc {
                    center,
                    radius,
                    start_angle,
                    end_angle,
                } => numbers(
                    &mut hasher,
                    &[center[0], center[1], *radius, *start_angle, *end_angle],
                ),
                G::Circle { center, radius, .. } => {
                    numbers(&mut hasher, &[center[0], center[1], *radius]);
                }
                G::Ellipse {
                    center,
                    major_radius,
                    minor_radius,
                    rotation,
                } => numbers(
                    &mut hasher,
                    &[
                        center[0],
                        center[1],
                        *major_radius,
                        *minor_radius,
                        *rotation,
                    ],
                ),
                G::EllipseArc {
                    center,
                    major_radius,
                    minor_radius,
                    rotation,
                    start_angle,
                    end_angle,
                } => numbers(
                    &mut hasher,
                    &[
                        center[0],
                        center[1],
                        *major_radius,
                        *minor_radius,
                        *rotation,
                        *start_angle,
                        *end_angle,
                    ],
                ),
                G::BSpline {
                    degree,
                    poles,
                    weights,
                    knots,
                    multiplicities,
                    periodic,
                } => {
                    degree.hash(&mut hasher);
                    poles.len().hash(&mut hasher);
                    for pole in poles {
                        numbers(&mut hasher, pole);
                    }
                    weights.len().hash(&mut hasher);
                    numbers(&mut hasher, weights);
                    knots.len().hash(&mut hasher);
                    numbers(&mut hasher, knots);
                    multiplicities.hash(&mut hasher);
                    periodic.hash(&mut hasher);
                }
            }
        }
    }
    format!("{:016x}", hasher.finish())
}

fn preview_json(report: &PreviewReport) -> Value {
    let bodies: Vec<Value> = report
        .bodies
        .iter()
        .map(|(uid, name, changed)| {
            let mut row = json!({"uid": uid, "name": name, "changed": changed});
            // A changed body's faces that keep the look of the body they
            // came from (mitcad#5759), with its own face appearances, on
            // the preview's shape: as the `bodies` query lists them.
            if let Some(looks) = report.face_looks.get(uid) {
                row["face_appearances"] = json!(
                    looks
                        .iter()
                        .map(|look| {
                            let mut entry = match look.feature {
                                Some(feature) => json!({"feature": feature,
                                                        "appearance": look.appearance,
                                                        "faces": look.faces}),
                                None => json!({"face": look.face, "appearance": look.appearance,
                                               "faces": look.faces}),
                            };
                            if let Some(from) = look.kept_from {
                                entry["kept"] = json!(true);
                                entry["from"] = json!(from);
                            }
                            entry
                        })
                        .collect::<Vec<_>>()
                );
            }
            row
        })
        .collect();
    let mut value = json!({
        "uid": report.uid,
        "name": report.name,
        "status": report.status.as_str(),
        "error": report.status.error(),
        "warnings": report.warnings,
        "bodies": bodies,
        "removed": report.removed,
        "tool": report.tool,
    });
    // What is worth knowing of how it was built (mitcad#1106: a fillet
    // built 0.1 % smaller than asked), information beside the warnings.
    // Then the own parameters OK will keep (mitcad#1536).
    let infos: Vec<&String> = report.infos.iter().chain(&report.kept_parameters).collect();
    if !infos.is_empty() {
        value["infos"] = json!(infos);
    }
    // The warnings and the information as notices in plain words with their
    // places (mitcad#1327, mitcad#6159: the panel shows them and paints the
    // places while the pointer is over its message); `warnings` and `infos`
    // keep the model's own text, with its names, for agents and the log.
    // (A failure's error first, in plain words too.)
    // (Its message and places, mitcad#1612.)
    let failure = report
        .status
        .failure()
        .map(|error| error.notice().to_json());
    let notices: Vec<Value> = failure
        .into_iter()
        .chain(report.warnings.iter().map(|warning| {
            let notice = notice::Notice::warning(warning.as_str());
            match report.warning_places.iter().find(|(m, _)| m == warning) {
                Some((_, places)) => notice.with_places(places.iter().cloned()),
                None => notice,
            }
            .to_json()
        }))
        .chain(
            report
                .infos
                .iter()
                .map(|info| notice::Notice::info(info.as_str()).to_json()),
        )
        .chain(
            report
                .kept_parameters
                .iter()
                .map(|kept| notice::Notice::info_as_worded(kept.as_str()).to_json()),
        )
        // What the panel points out while it is open (mitcad#1914), as
        // information with its places.
        .chain(report.remarks.iter().map(|(message, places)| {
            notice::Notice::info(message.as_str())
                .with_places(places.iter().cloned())
                .to_json()
        }))
        .collect();
    if !report.remarks.is_empty() {
        let remarks: Vec<String> = report
            .remarks
            .iter()
            .map(|(message, _)| notice::Notice::info(message.as_str()).message)
            .collect();
        value["remarks"] = json!(remarks);
    }
    if !notices.is_empty() {
        value["notices"] = Value::Array(notices);
    }
    // The areas a Support Regions feature marks (mitcad#4406), an Infill
    // Zones feature's zones (mitcad#6068).
    if !report.support_outlines.is_empty() {
        value["support_outlines"] = json!(report.support_outlines);
    }
    // A fillet weld's corner in degrees (mitcad#6571), for its panel's
    // reference values.
    if let Some(corner) = report.weld_corner {
        value["weld_corner"] = json!(corner.to_degrees());
    }
    // A loft's connection lines (mitcad#4669): what its panel draws.
    if !report.preview_lines.is_empty() {
        value["preview_lines"] = json!(report.preview_lines);
    }
    // A pattern's elements (P9): rows of each element's transform.
    if let Some(anchor) = &report.anchor {
        value["anchor"] = json!(anchor);
    }
    // Where a sweep's profile lies on its path (mitcad#795).
    if let Some(place) = &report.sweep_place {
        value["sweep_path"] = json!(place);
    }
    // What a move's motion was worked out from (mitcad#838).
    if let Some(basis) = &report.move_basis {
        value["motion"] = json!(basis);
    }
    if !report.instances.is_empty() {
        value["instances"] = json!(
            report
                .instances
                .iter()
                .map(|i| {
                    let path = i
                        .path
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("/");
                    json!({"body": i.body, "occurrence": path,
                "transform": mitcad_model::assembly::matrix4(&i.transform), "visible": i.visible})
                })
                .collect::<Vec<_>>()
        );
    }
    if !report.removed_instances.is_empty() {
        value["removed_instances"] = json!(report.removed_instances.iter().map(|(path, body)| {
            json!({"body":body,"occurrence":path.iter().map(ToString::to_string).collect::<Vec<_>>().join("/")})
        }).collect::<Vec<_>>());
    }
    if let Some(targets) = &report.cut_targets {
        value["cut_targets"] = json!(targets);
    }
    value["sheet_states"] = report.sheet_states.clone();
    if !report.elements.is_empty() {
        let elements: Vec<_> = report
            .elements
            .iter()
            .map(mitcad_model::assembly::matrix_rows)
            .collect();
        value["elements"] = json!(elements);
    }
    // Where each element is, by the same numbers (mitcad#3050): the panel's
    // dots; null for one the model has no place of.
    if !report.element_points.is_empty() {
        value["element_points"] = json!(report.element_points);
    }
    // Where a path pattern's copies run along its path (mitcad#3419): the
    // panel's Start Point, its arrow, the run's ends and the first bend.
    if let Some(run) = &report.path_run {
        value["path_run"] = json!(run);
    }
    // Where a flange's sizes are drawn while its panel is open
    // (mitcad#3717): an arrow or a ring per panel input.
    if let Some(sizes) = &report.flange_sizes {
        value["flange_sizes"] = json!(sizes);
    }
    // The corners a Fillet or Chamfer sets back with their worked-out
    // setbacks (mitcad#3952): its Setback Corners start at them.
    if let Some(corners) = &report.setback_corners {
        value["setback_corners"] = json!(corners);
    }
    if let Some(frame) = &report.pocket_insert_frame {
        value["pocket_insert_frame"] = json!({
            "origin": frame.translation,
            "x_axis": frame.apply_vector([1.0, 0.0, 0.0]),
            "y_axis": frame.apply_vector([0.0, 1.0, 0.0]),
            "z_axis": frame.apply_vector([0.0, 0.0, 1.0]),
        });
    }
    // Occurrences placed elsewhere (joints, moves of occurrences; mitcad#55):
    // paths of uids from the root and their placements in the design.
    if !report.placements.is_empty() {
        let placements: Vec<Value> = report
            .placements
            .iter()
            .map(|(path, t)| {
                let path: Vec<String> = path.iter().map(ToString::to_string).collect();
                json!({"path": path.join("/"), "transform": mitcad_model::assembly::matrix4(t)})
            })
            .collect();
        value["placements"] = json!(placements);
    }
    // Where the tool is in the design: its component's occurrences
    // (mitcad#636).
    if !report.tool_instances.is_empty() {
        let instances: Vec<Value> = report
            .tool_instances
            .iter()
            .map(|(path, t, visible)| {
                let path: Vec<String> = path.iter().map(ToString::to_string).collect();
                json!({"occurrence": path.join("/"), "transform": mitcad_model::assembly::matrix4(t),
                       "visible": visible})
            })
            .collect();
        value["tool_instances"] = json!(instances);
    }
    value
}

/// Gives a feature's JSON its `level` and `notices` (mitcad#1040), as the
/// `timeline` and `feature` queries give them: its error, its warnings and
/// its import note, and the worst of their levels (null when it has none).
pub(crate) fn add_feature_notices(
    value: &mut Value,
    status: Option<&FeatureStatus>,
    warnings: &[String],
    note: Option<&str>,
    uid: FeatureUid,
) {
    value["level"] = json!(feature_level(status, warnings, &[], note).map(NoticeLevel::as_str));
    let notices = feature_notices(status, warnings, &[], note, uid);
    if !notices.is_empty() {
        value["notices"] = notice::to_json(&notices);
    }
}

/// A feature's remarks in the `timeline` and `feature` queries
/// (mitcad#1914): their messages in plain words as its `remarks`, each also
/// an information notice among its `notices`, with its places. They do not
/// count in its `level` or `status`: the application marks nothing for
/// them once the feature is accepted, and only its panel shows them.
fn add_remarks(value: &mut Value, remarks: &[notice::Notice]) {
    if !remarks.is_empty() {
        value["remarks"] = json!(
            remarks
                .iter()
                .map(|r| r.message.as_str())
                .collect::<Vec<_>>()
        );
    }
}

/// A feature's remarks in the result of `add_feature` or `edit_feature`
/// (mitcad#1914): as [`add_remarks`], the notices first in its `notices`.
fn add_remark_notices(value: &mut Value, remarks: &[notice::Notice]) {
    if remarks.is_empty() {
        return;
    }
    add_remarks(value, remarks);
    let notices = remarks.iter().map(notice::Notice::to_json);
    match value.get_mut("notices") {
        Some(Value::Array(list)) => list.extend(notices),
        _ => value["notices"] = Value::Array(notices.collect()),
    }
}

/// The features of the timeline and the warnings they have, read before a
/// command to tell the warnings the command brought (mitcad#1729).
struct WarningsBefore {
    features: std::collections::BTreeSet<FeatureUid>,
    warnings: std::collections::BTreeMap<FeatureUid, Vec<String>>,
}

impl WarningsBefore {
    fn of<K: Kernel>(doc: &Document<K>) -> Self {
        Self {
            features: doc.features().map(|f| f.uid).collect(),
            warnings: doc
                .last_result()
                .results
                .iter()
                .filter(|r| !r.warnings().is_empty())
                .map(|r| (r.uid, r.warnings().to_vec()))
                .collect(),
        }
    }
}

/// Gives a command's result the warnings it brought to the features that
/// were there before it (mitcad#1729): each warning such a feature has now
/// and did not have `before`, as `"<feature's name>: <warning>"`, in
/// timeline order. A driven dimension that splits an extruded profile so
/// says in the result of `set_parameter` that the extrude kept one region,
/// which the timeline alone showed. A feature the command added is left
/// out (`add_feature` lists its own, an import reports its items), and so
/// is `edited`, the feature `edit_feature` lists.
///
/// They go to the result's `warnings`: a new list, with `warning_messages`
/// saying the same in plain words (as a sketch command's); after the
/// feature's own in `add_feature` and `edit_feature` (`feature_command`);
/// and after a sketch command's own, in both of its lists. Any other
/// `warnings` a command gives (an export's, a count) stay as they are.
/// Each is also a warning among the `notices`, about its feature
/// (`target`) and with its places. One the answer has already as a line of
/// the feature's linked design (`link_messages`, or Update Link's
/// `messages`: a feature of its source that failed, mitcad#7658) is not
/// said again.
fn add_new_warnings<K: Kernel>(
    doc: &Document<K>,
    result: &mut Value,
    before: &WarningsBefore,
    edited: Option<FeatureUid>,
    feature_command: bool,
    link_messages: &[String],
) {
    let Some(object) = result.as_object_mut() else {
        return;
    };
    let words = |text: &str| notice::Notice::warning(text).message;
    let messages = object.get("messages").and_then(Value::as_array);
    let lines: Vec<String> = messages
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .chain(link_messages.iter().map(String::as_str))
        .map(words)
        .collect();
    let mut texts = Vec::new();
    let mut shown = Vec::new();
    let mut notices = Vec::new();
    for r in &doc.last_result().results {
        if Some(r.uid) == edited || !before.features.contains(&r.uid) {
            continue;
        }
        let old = before.warnings.get(&r.uid);
        for warning in r.warnings() {
            if old.is_some_and(|old| old.contains(warning)) {
                continue;
            }
            let said = format!(": {}", words(warning));
            if lines.iter().any(|line| line.ends_with(&said)) {
                continue;
            }
            let text = match doc.feature(r.uid) {
                Some(entry) => format!("{}: {warning}", entry.name),
                None => warning.clone(),
            };
            let notice = notice::Notice::warning(text.as_str()).with_target(r.uid);
            let notice = match r.warning_places().iter().find(|(m, _)| m == warning) {
                Some((_, places)) => notice.with_places(places.iter().cloned()),
                None => notice,
            };
            shown.push(json!(notice.message));
            notices.push(notice.to_json());
            texts.push(json!(text));
        }
    }
    if texts.is_empty() {
        return;
    }
    let plain = object.get("warning_messages").is_some_and(Value::is_array);
    match object.get_mut("warnings") {
        None => {
            object.insert("warnings".to_owned(), Value::Array(texts));
            if !plain {
                object.insert("warning_messages".to_owned(), Value::Array(shown));
            }
        }
        Some(Value::Array(list)) if plain => {
            list.extend(texts);
            if let Some(Value::Array(list)) = object.get_mut("warning_messages") {
                list.extend(shown);
            }
        }
        Some(Value::Array(list)) if feature_command => list.extend(texts),
        Some(_) => {}
    }
    match object.get_mut("notices") {
        Some(Value::Array(list)) => list.extend(notices),
        _ => {
            object.insert("notices".to_owned(), Value::Array(notices));
        }
    }
}

/// The feature a command edits by name (mitcad#401): `edit_feature`,
/// `suppress_feature` and `reorder_feature` its `uid`, a sketch command
/// its `sketch`. An edit that changes only the values of its dimensions
/// leaves the definition as it was, so it is not found by comparing them.
fn command_target(value: &Value) -> Option<FeatureUid> {
    let cmd = value.get("cmd")?.as_str()?;
    let field = match cmd {
        "edit_feature" | "suppress_feature" | "reorder_feature" => "uid",
        _ if cmd.starts_with("sketch.") => "sketch",
        _ => return None,
    };
    value.get(field)?.as_str()?.parse().ok()
}

// A Face with new rules of its own (mitcad#210): `add_feature` (and its
// preview) of a `sheet_face` whose `rules` is the rules' definition adds a
// `sheet_rules` feature just before the Face, in one undo step.

/// The rules' definition of such a command, or `None` for any other.
fn inline_face_rules(value: &Value) -> Option<Value> {
    if value.get("cmd").and_then(Value::as_str) != Some("add_feature") {
        return None;
    }
    let def = value.get("def")?;
    if !matches!(
        def.get("type").and_then(Value::as_str),
        Some(
            "sheet_face"
                | "sheet_contour"
                | "sheet_convert"
                | "sheet_lofted_flange"
                | "sheet_contour_roll"
                // A Bump Bending's profile (mitcad#5823).
                | "sheet_bump_bend"
        )
    ) {
        return None;
    }
    let mut rules = def.get("rules")?.as_object()?.clone();
    rules.entry("type").or_insert_with(|| json!("sheet_rules"));
    Some(Value::Object(rules))
}

type FaceFor = Box<dyn Fn(FeatureUid) -> Result<FeatureDef<ValueInput>, mitcad_model::ModelError>>;

/// The rules' definition, the Face's for the rules' uid, and the Face's name.
fn face_with_rules(
    rules: Value,
    command: &Value,
) -> Result<(FeatureDef<ValueInput>, FaceFor, Option<String>), ApiError> {
    let rules: FeatureDef<ValueInput> = parse(rules, "sheet rules")?;
    if !matches!(rules, FeatureDef::SheetRules(_)) {
        return Err(ApiError("a Face's own rules must be sheet_rules".into()));
    }
    let face = command["def"].clone();
    // The Face itself must be valid apart from its rules.
    let mut probe = face.clone();
    probe["rules"] = json!("F1");
    parse::<FeatureDef<ValueInput>>(probe, "feature definition")?;
    let name = command
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let make: FaceFor = Box::new(move |uid| {
        let mut def = face.clone();
        def["rules"] = json!(uid);
        serde_json::from_value(def).map_err(|e| {
            mitcad_model::ModelError::Invalid(format!("invalid feature definition: {e}"))
        })
    });
    Ok((rules, make, name))
}

/// What a thread's fit left (mitcad#1632): each face (its name, for
/// agents) with why, in words.
fn fit_left_json(left: &[(String, mitcad_model_commands::NoFit)]) -> Value {
    json!(
        left.iter()
            .map(|(face, why)| {
                let mut value = json!({"face": face});
                match why {
                    mitcad_model_commands::NoFit::Choice { parameter, others } => {
                        value["choice"] = json!({"parameter": parameter, "others": others});
                    }
                    mitcad_model_commands::NoFit::Source(reason)
                    | mitcad_model_commands::NoFit::Refused(reason) => {
                        value["reason"] = json!(reason);
                    }
                }
                value
            })
            .collect::<Vec<_>>()
    )
}

/// A thread's faces that do not fit it (mitcad#1632): each face (its
/// name, for agents), its diameter and the one the thread needs, the
/// side, whether Auto Fix can fit it and else why, and the named
/// parameter it would ask about.
fn thread_fits_json<K: Kernel>(
    doc: &Document<K>,
    misses: &[mitcad_model::features::thread::ThreadFitMiss],
) -> Value {
    let items: Vec<Value> = misses
        .iter()
        .map(|miss| {
            let mut value = json!({
                "face": miss.face.to_string(), "body": miss.body,
                "diameter": miss.diameter, "needed": miss.needed,
                "internal": miss.internal, "fixable": miss.source.is_some(),
            });
            if let Some(reason) = &miss.reason {
                value["reason"] = json!(reason);
            }
            if let Some(source) = &miss.source {
                value["source"] = json!(source.feature);
            }
            match doc.fit_question(miss) {
                Some(mitcad_model_commands::NoFit::Choice { parameter, others }) => {
                    value["choice"] = json!({"parameter": parameter, "others": others});
                }
                Some(mitcad_model_commands::NoFit::Refused(reason)) => {
                    value["fixable"] = json!(false);
                    value["reason"] = json!(reason);
                }
                _ => {}
            }
            value
        })
        .collect();
    json!(items)
}

/// A feature's direct references to other components' geometry
/// (mitcad#3288), the timeline's `geometry_links`: each `{"feature", "source",
/// "target"}` (occurrence paths from the root, "" for the root) and `"body"`
/// when the reference names the body.
fn geometry_links_json(links: &[mitcad_model_commands::GeometryLink]) -> Value {
    let path = |uids: &[mitcad_model::ids::OccurrenceUid]| {
        uids.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("/")
    };
    let items: Vec<Value> = links
        .iter()
        .map(|link| {
            let mut value = json!({
                "feature": link.feature,
                "source": path(&link.source),
                "target": path(&link.target),
            });
            if let Some(body) = link.body {
                value["body"] = json!(body);
            }
            value
        })
        .collect();
    json!(items)
}

// Export on Save (mitcad#7241): set_export_on_save, write_export_on_save, the
// export_on_save query, and the run that writes a save's files on another
// thread.
mod export_on_save;
pub use export_on_save::{ExportOnSaveRun, prepare_export_on_save};
