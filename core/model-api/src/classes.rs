// SPDX-License-Identifier: MIT
//! The class of every command and query of the API (mitcad#265): what it
//! works on besides the document's data. External clients (the MCP server,
//! `docs/mcp.md`) allow the model's own commands, features and queries and
//! refuse the rest by class, not by a list of names kept elsewhere, so a
//! new model command needs one line here and no other edit; the tests below
//! fail for a command or query without a class.

use self::ApiClass::{FileIo, Internal, Model, Remote};

/// What a command or query works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiClass {
    /// The document's own data: features, sketches, parameters, bodies'
    /// attributes, components, joints, views, analyses, undo and redo.
    Model,
    /// Reads or writes files: imports, exports, other designs (components,
    /// links), images and drawings by path, the saved state.
    FileIo,
    /// Reaches other repositories through the library resolver, which can
    /// fetch them over the network.
    Remote,
    /// The application's own workflows: a command panel's checkpoints and
    /// the caches of computed results.
    Internal,
}

impl ApiClass {
    pub fn name(self) -> &'static str {
        match self {
            Model => "model",
            FileIo => "file IO",
            Remote => "remote",
            Internal => "internal",
        }
    }
}

/// Every command (its `cmd`) with its class.
const COMMANDS: &[(&str, ApiClass)] = &[
    // A command panel's checkpoints and the caches (the application's own).
    ("begin_command", Internal),
    ("restore_command", Internal),
    ("discard_command", Internal),
    ("clear_cache", Internal),
    // Files: imports, exports, other designs, images by path, the saved
    // state of the design file.
    ("import_file", FileIo),
    ("export", FileIo),
    ("export_sketch", FileIo),
    ("export_flat_pattern_dxf", FileIo),
    ("export_bend_table", FileIo),
    ("mark_saved", FileIo),
    // The release of the version history the saved state is (mitcad#3548).
    ("set_version_release", FileIo),
    // An installed library's component is the model's own
    // (`command_class_with`, mitcad#2691).
    ("insert_component", FileIo),
    ("update_links", FileIo),
    ("sketch.import_dxf", FileIo),
    // A texture or an environment image may be read from its path: these
    // are the model's own when the call names no file, see
    // `command_class_with` (mitcad#383).
    ("create_appearance", FileIo),
    ("edit_appearance", FileIo),
    ("set_render_settings", FileIo),
    // Library parts come through the library resolver.
    ("update_library_parts", Remote),
    // The document's data.
    ("add_feature", Model),
    ("edit_feature", Model),
    ("delete_feature", Model),
    ("suppress_feature", Model),
    ("reorder_feature", Model),
    ("rename_feature", Model),
    ("rename_body", Model),
    ("set_marker", Model),
    ("add_parameter", Model),
    ("set_parameter", Model),
    ("set_units", Model),
    ("rename_parameter", Model),
    ("remove_parameter_name", Model),
    ("delete_parameter", Model),
    ("undo", Model),
    ("redo", Model),
    ("recompute", Model),
    ("merge_undo", Model),
    ("set_body_visible", Model),
    ("set_body_material", Model),
    ("set_body_appearance", Model),
    ("set_face_appearance", Model),
    ("clear_face_appearances", Model),
    ("set_feature_visible", Model),
    ("set_datum_display_size", Model),
    ("set_datum_display_offset", Model),
    ("set_datum_screen_size", Model),
    ("acknowledge_warnings", Model),
    ("add_named_view", Model),
    ("delete_named_view", Model),
    ("rename_named_view", Model),
    ("set_origin_visible", Model),
    ("set_isolation", Model),
    ("group_features", Model),
    ("ungroup", Model),
    ("rename_group", Model),
    ("add_analysis", Model),
    ("edit_analysis", Model),
    ("set_analysis_visible", Model),
    ("rename_analysis", Model),
    ("delete_analysis", Model),
    ("delete_appearance", Model),
    ("reset_render_settings", Model),
    ("add_render_light", Model),
    ("edit_render_light", Model),
    ("delete_render_light", Model),
    ("set_flat_pattern", Model),
    ("remove_flat_pattern", Model),
    // Components and occurrences (`components.rs`).
    ("create_component", Model),
    ("components_from_bodies", Model),
    ("activate_component", Model),
    ("rename_component", Model),
    ("ground_occurrence", Model),
    ("set_occurrence_visible", Model),
    ("set_occurrence_transform", Model),
    ("copy_occurrence", Model),
    ("paste_new", Model),
    ("delete_occurrence", Model),
    ("remove_component", Model),
    ("reparent_occurrence", Model),
    // Joints (`joints.rs`).
    ("add_joint", Model),
    ("add_as_built_joint", Model),
    ("add_rigid_group", Model),
    ("drive_joint", Model),
    ("drag_occurrence", Model),
    ("add_constraint_set", Model),
    // Configurations (`libraries.rs`).
    ("set_configurations", Model),
    ("apply_configuration", Model),
    // Options of inserted components (`components.rs`, mitcad#801).
    ("set_component_parameters", Model),
    ("configure", Model),
    ("generate_configuration_rows", Model),
    // Move Features into a Component (`move_features.rs`).
    ("move_to_component", Model),
    ("move_history_into_component", Model),
    ("set_hybrid_assembly", Model),
    // Design policy (`policy.rs`).
    ("set_policy", Model),
    // Sketch commands (`sketch.rs`).
    ("sketch.create", Model),
    ("sketch.add_rectangle", Model),
    ("sketch.add_circle", Model),
    ("sketch.add_point", Model),
    ("sketch.add_line", Model),
    ("sketch.rectangle", Model),
    ("sketch.circle", Model),
    ("sketch.arc", Model),
    ("sketch.polygon", Model),
    ("sketch.slot", Model),
    ("sketch.ellipse", Model),
    ("sketch.spline", Model),
    ("sketch.add_text", Model),
    ("sketch.edit_text", Model),
    ("sketch.add_constraint", Model),
    ("sketch.add_dimension", Model),
    ("sketch.set_dimension", Model),
    ("sketch.set_driven", Model),
    ("sketch.set_signed", Model),
    ("sketch.set_diameter", Model),
    ("sketch.remove", Model),
    ("sketch.set_construction", Model),
    ("sketch.set_centerline", Model),
    ("sketch.set_fixed", Model),
    ("sketch.drag", Model),
    ("sketch.move", Model),
    ("sketch.trim", Model),
    ("sketch.extend", Model),
    ("sketch.fillet", Model),
    ("sketch.chamfer", Model),
    ("sketch.offset", Model),
    ("sketch.mirror", Model),
    ("sketch.circular_pattern", Model),
    ("sketch.rectangular_pattern", Model),
    ("sketch.edit_pattern", Model),
    ("sketch.edit_offset", Model),
    ("sketch.project", Model),
    ("sketch.set_dimension_text", Model),
    ("sketch.add_equal_spacing", Model),
    ("sketch.edit_equal_spacing", Model),
    ("sketch.clean_up_projections", Model),
    ("sketch.clean_up_stale_projections", Model),
    ("sketch.convert_projected", Model),
    // Project Again (mitcad#1303).
    ("sketch.project_again", Model),
    // The BUILD tab (mitcad#375): placing reads a new source from a library
    // (with `part.source` it does not: [`command_class_with`]).
    ("build_place", Remote),
    ("build_connect", Remote),
    ("build_panel", Remote),
    ("build_edit", Model),
    ("build_remove", Model),
    // A timber frame (mitcad#479): its parts and fasteners from a library.
    ("build_frame", Remote),
    // Fasteners swapped in place (mitcad#497): the new one from a library.
    ("build_swap_fasteners", Remote),
    // Connectors placed by the first rule placed again (mitcad#1115).
    ("build_upgrade", Model),
    // Motion studies and contact sets (mitcad#454).
    ("add_motion_study", Model),
    ("edit_motion_study", Model),
    ("delete_motion_study", Model),
    ("set_study_key", Model),
    ("remove_study_key", Model),
    ("play_study", Model),
    ("add_contact_set", Model),
    ("edit_contact_set", Model),
    ("delete_contact_set", Model),
    // Motion links between joints (mitcad#466).
    ("add_motion_link", Model),
    // Bodies moved into another component on the timeline (mitcad#465).
    ("transfer_bodies", Model),
    // Drawings as PDF, SVG or DXF files (mitcad#471).
    ("export_drawing", FileIo),
    // Gears: the motion link of a mesh (mitcad#472).
    ("link_gears", Model),
    // SVG drawings and QR codes in sketches (mitcad#473).
    ("sketch.import_svg", FileIo),
    ("sketch.add_code", Model),
    ("sketch.edit_code", Model),
    // Typed property sets (mitcad#496).
    ("set_property", Model),
    ("remove_property", Model),
    ("define_property_type", Model),
    ("edit_property_type", Model),
    ("remove_property_type", Model),
    // The sketch's own axes and origin as entities (mitcad#500).
    ("sketch.axis", Model),
    // Reorient Design (mitcad#502).
    ("reorient_design", Model),
    // Materials and components' default materials (mitcad#640).
    ("create_material", Model),
    ("edit_material", Model),
    ("delete_material", Model),
    ("set_component_material", Model),
    // Print profiles (mitcad#640).
    ("create_print_profile", Model),
    ("edit_print_profile", Model),
    ("delete_print_profile", Model),
    // The libraries of materials and print profiles (mitcad#640): they read
    // and write folders.
    ("copy_from_print_library", FileIo),
    ("update_from_print_library", FileIo),
    ("decline_print_library_update", FileIo),
    ("save_to_print_library", FileIo),
    ("import_print_profile", FileIo),
    // Gear pairs and belt drives (mitcad#656).
    ("add_gear_pair", Model),
    ("add_belt_drive", Model),
    // Measurement objects (mitcad#649).
    ("add_measurement", Model),
    ("rename_measurement", Model),
    ("set_measurement_color", Model),
    ("set_measurement_visible", Model),
    ("set_measurement_kind", Model),
    ("delete_measurement", Model),
    // Annotations (mitcad#702).
    ("add_annotation", Model),
    ("edit_annotation", Model),
    ("delete_annotation", Model),
    // The parameters as CSV (mitcad#666): the CSV is the command's text, the
    // application reads the file.
    ("import_parameters_csv", Model),
    // Purge volumes on filament changes (mitcad#705).
    ("set_purge_volumes", Model),
    // Drawings kept in the design (mitcad#707).
    ("add_drawing", Model),
    ("edit_drawing", Model),
    ("delete_drawing", Model),
    ("add_drawing_sheet", Model),
    ("edit_drawing_sheet", Model),
    ("delete_drawing_sheet", Model),
    ("add_drawing_view", Model),
    ("edit_drawing_view", Model),
    ("delete_drawing_view", Model),
    // Annotations on drawings' views (mitcad#707 phase 2).
    ("add_drawing_annotation", Model),
    ("edit_drawing_annotation", Model),
    ("delete_drawing_annotation", Model),
    // Revisions and templates of drawings (mitcad#707 phase 4); a template
    // is saved to a library's folder.
    ("add_drawing_revision", Model),
    ("edit_drawing_revision", Model),
    ("delete_drawing_revision", Model),
    ("save_drawing_template", FileIo),
    // Inactive sketch constraints and dimensions (mitcad#721).
    ("sketch.set_active", Model),
    // A body's print bed face (mitcad#731).
    ("set_print_bed_face", Model),
    // Paste of copied sketch geometry (mitcad#788).
    ("sketch.paste", Model),
    // Sketch blocks (mitcad#2110).
    ("sketch.insert_block", Model),
    ("sketch.explode_block", Model),
    ("add_sketch_block", Model),
    ("rename_sketch_block", Model),
    ("remove_sketch_block", Model),
    ("edit_sketch_block", Model),
    ("finish_sketch_block", Model),
    // Redefine Sketch Plane (mitcad#787).
    ("sketch.redefine_plane", Model),
    // Image references (mitcad#782): an image read from a `path` is a file's,
    // see `command_class_with`.
    ("insert_image_reference", FileIo),
    ("edit_image_reference", FileIo),
    ("calibrate_image_reference", Model),
    ("set_image_reference_visible", Model),
    ("rename_image_reference", Model),
    ("delete_image_reference", Model),
    // An installed slicer's user presets (mitcad#830): its folders.
    ("import_slicer_presets", FileIo),
    // Insert Point on a spline (mitcad#836).
    ("sketch.insert_spline_point", Model),
    // Remove Point on a spline, its pair (mitcad#2326).
    ("sketch.remove_spline_point", Model),
    // Tables of data that expressions look values up in (mitcad#667,
    // `tables.rs`).
    ("set_table", Model),
    ("rename_table", Model),
    ("rename_table_column", Model),
    ("delete_table", Model),
    // A table as CSV (mitcad#804): the CSV is the command's text, the
    // application reads the file.
    ("import_table_csv", Model),
    // Cut sheets (mitcad#853, `cut_sheets.rs`); the export writes a file.
    ("add_cut_sheet", Model),
    ("edit_cut_sheet", Model),
    ("add_cut_sheet_parts", Model),
    ("edit_cut_sheet_part", Model),
    ("delete_cut_sheet_parts", Model),
    ("export_cut_sheet", FileIo),
    // Scale of a whole sketch (mitcad#860).
    ("sketch.scale", Model),
    // The height of the annotations' texts (mitcad#894).
    ("set_annotation_text_height", Model),
    // A configuration table's rows as CSV (mitcad#1044): the CSV is the
    // command's text, the application reads the file.
    ("import_configuration_rows_csv", Model),
    // A body's outline seen along a face, written as DXF (mitcad#1049).
    ("export_face_dxf", FileIo),
    // One filament's separate materials merged (mitcad#1054); in a library
    // its files, see `command_class_with`.
    ("merge_materials", Model),
    // Save Component as Design writes a design file (mitcad#1057).
    ("save_component_as_design", FileIo),
    // Bodies and occurrences drawn see-through (mitcad#1093).
    ("set_body_transparent", Model),
    ("set_occurrence_transparent", Model),
    // The Center of Mass marker under Origin (mitcad#1094).
    ("add_center_of_mass", Model),
    ("set_center_of_mass_visible", Model),
    ("delete_center_of_mass", Model),
    // The design's summary (mitcad#1088).
    ("set_design_summary", Model),
    // Comments pinned to the model for an AI agent (mitcad#1119); the MCP
    // layer names their author and keeps resolving to the user.
    ("add_comment", Model),
    ("edit_comment", Model),
    ("reply_comment", Model),
    ("retarget_comment", Model),
    ("address_comment", Model),
    ("resolve_comment", Model),
    ("reopen_comment", Model),
    ("delete_comment", Model),
    // An image of a comment or a reply (mitcad#2011).
    ("remove_comment_attachment", Model),
    // Print plates (mitcad#1050).
    ("add_print_plate", Model),
    ("edit_print_plate", Model),
    ("delete_print_plate", Model),
    ("move_print_plate", Model),
    ("place_on_plate", Model),
    ("remove_from_plates", Model),
    // Materials from a JSON or CSV file (mitcad#1213): the file's text is
    // the command's, the application reads the file; into a library its
    // files, see `command_class_with`.
    ("import_materials", Model),
    // Auto Fix of references a warning found again (mitcad#1223).
    ("auto_fix", Model),
    // Find Repeated Parts (mitcad#1277, `components.rs`).
    ("find_repeated_parts", Model),
    // A linked component shown by its envelope reads its file again
    // (mitcad#1271).
    ("set_link_envelope", FileIo),
    // View › Show of the whole design (mitcad#1287): display state.
    ("set_view_show", Model),
    // The eyes of a component's folders (mitcad#1771): display state.
    ("set_folder_visible", Model),
    // Show Dimensions of a sketch's row (mitcad#1772): display state.
    ("set_sketch_dimensions_shown", Model),
    // Update Link reads a linked design's file again (mitcad#1416).
    ("update_link", FileIo),
    // The model's items in a drawing's views and kept as its own
    // (mitcad#1406, `drawing_annotations.rs`).
    ("drawing_model_items", Model),
    ("keep_drawing_model_items", Model),
    // Line styles in drawing views (mitcad#1546, `drawing_lines.rs`).
    ("edit_drawing_line", Model),
    // 3D sketches (mitcad#1522, `sketch3d.rs`).
    ("sketch3d.create", Model),
    ("sketch3d.add_point", Model),
    ("sketch3d.add_line", Model),
    ("sketch3d.add_arc", Model),
    ("sketch3d.add_circle", Model),
    ("sketch3d.add_spline", Model),
    ("sketch3d.add_constraint", Model),
    ("sketch3d.add_dimension", Model),
    ("sketch3d.set_dimension", Model),
    ("sketch3d.set_driven", Model),
    ("sketch3d.set_construction", Model),
    ("sketch3d.fix", Model),
    ("sketch3d.detach", Model),
    ("sketch3d.release_from_plane", Model),
    ("sketch3d.release_plane", Model),
    ("sketch3d.remove", Model),
    ("sketch3d.drag", Model),
    // Linked reference geometry of 3D sketches (mitcad#1543).
    ("sketch3d.attach", Model),
    ("sketch3d.include", Model),
    ("sketch3d.replace_reference", Model),
    // A planar sketch turned into a 3D sketch in place (mitcad#1544).
    ("sketch3d.convert", Model),
    // A 3D sketch's Fillet of corners between lines (mitcad#1548).
    ("sketch3d.fillet", Model),
    // A 3D sketch in its sketch plane turned back into a planar sketch
    // (mitcad#1550).
    ("sketch3d.convert_to_2d", Model),
    // Plane-bound drawing tools of 3D sketches (mitcad#1550).
    ("sketch3d.add_ellipse", Model),
    ("sketch3d.add_rectangle", Model),
    ("sketch3d.add_polygon", Model),
    ("sketch3d.add_text", Model),
    // Paste of copied sketch geometry into a 3D sketch (mitcad#1661).
    ("sketch3d.paste", Model),
    // Filament changes at print heights (mitcad#1596).
    ("set_filament_changes", Model),
    // A sheet's title block edited on the sheet (mitcad#1625).
    ("edit_drawing_title_block", Model),
    // A sheet-metal flange's profile sketch (mitcad#1648).
    ("sheet_flange_profile", Model),
    // Several materials made from the bundled dataset at once
    // (mitcad#1706); into a library its files, see `command_class_with`.
    ("create_dataset_materials", Model),
    // Flex items: a node added, moved, attached, deleted or twisted, the
    // item set (mitcad#1713).
    ("flex.add_node", Model),
    ("flex.move_node", Model),
    ("flex.attach_node", Model),
    ("flex.delete_node", Model),
    ("flex.set_twist", Model),
    ("flex.set_item", Model),
    // The library of Flex types: files of the user's or the project's
    // library (mitcad#1713).
    ("flex.save_type", FileIo),
    ("flex.edit_type", FileIo),
    ("flex.delete_type", FileIo),
    // A Flex item let hang: let go, stepped, pinned, locked, put back
    // (mitcad#1713).
    ("flex.hang", Model),
    ("flex.hang_step", Model),
    ("flex.hang_set", Model),
    ("flex.hang_lock", Model),
    ("flex.hang_cancel", Model),
    // The direction of gravity, which Flex items hang toward (mitcad#1713,
    // Part B).
    ("gravity.set", Model),
    ("gravity.clear", Model),
    // CAM setups, operations, machines and their tools (mitcad#1013); the
    // machine library's files are read and written by path.
    ("cam_setup_add", Model),
    ("cam_setup_edit", Model),
    ("cam_setup_delete", Model),
    ("cam_setup_move", Model),
    ("cam_operation_add", Model),
    ("cam_operation_edit", Model),
    ("cam_operation_delete", Model),
    ("cam_operation_move", Model),
    ("cam_machine_put", Model),
    ("cam_machine_delete", Model),
    ("cam_tool_put", Model),
    ("cam_tool_delete", Model),
    ("cam_generate", Model),
    ("cam_machine_from_library", FileIo),
    ("cam_machine_to_library", FileIo),
    // Forms: control cages and their edits (mitcad#1757).
    ("form.create", Model),
    ("form.move", Model),
    ("form.rotate", Model),
    ("form.scale", Model),
    ("form.set_positions", Model),
    ("form.extrude", Model),
    ("form.insert_loop", Model),
    ("form.delete_loop", Model),
    ("form.delete_faces", Model),
    // Openings filled and bridged (mitcad#1941).
    ("form.fill_hole", Model),
    ("form.bridge", Model),
    ("form.crease", Model),
    ("form.symmetry", Model),
    ("form.set_cage", Model),
    // Edit Form's Transform: a turn and a move as one edit (mitcad#5529).
    ("form.transform", Model),
    // Edit Form's Slide Edge (mitcad#7440).
    ("form.slide", Model),
    // An occurrence whose component's joints move in its parent
    // (mitcad#1793).
    ("set_occurrence_flexible", Model),
    // A body's folder in its component's Bodies folder (mitcad#1802).
    ("set_body_folder", Model),
    // Convert to Features (mitcad#1815).
    ("convert_derived_part", Model),
    // Shots of the Render workspace (mitcad#2013).
    ("add_render_shot", Model),
    ("edit_render_shot", Model),
    ("delete_render_shot", Model),
    // Sheet parts by material and process (mitcad#1939): a cut sheet's
    // parts nested, a standard box and a die line.
    ("nest_cut_sheet", Model),
    ("add_flat_pack", Model),
    ("add_standard_box", Model),
    ("export_die_line", FileIo),
    ("edit_standard_box", Model),
    ("add_glue_flap", Model),
    // Auto Constrain of a sketch (mitcad#2019).
    ("sketch.auto_constrain", Model),
    // Break and Split at Point of a sketch curve (mitcad#2108).
    ("sketch.break", Model),
    // Mesh sections into sketches (mitcad#1871).
    ("mesh_section", Model),
    // Blend Curve in a sketch (mitcad#2107).
    ("sketch.blend_curve", Model),
    // Folders of a component's occurrences and bodies in the browser
    // (mitcad#2103).
    ("set_occurrence_folder", Model),
    ("rename_occurrence_folder", Model),
    ("rename_body_folder", Model),
    // Folders of a component's Sketches and Construction folders
    // (mitcad#7754).
    ("set_sketch_folder", Model),
    ("rename_sketch_folder", Model),
    ("set_construction_folder", Model),
    ("rename_construction_folder", Model),
    // An occurrence's place among its siblings (mitcad#2104).
    ("reorder_occurrence", Model),
    // A folder's place among the folders of its list (mitcad#8211).
    ("reorder_folder", Model),
    // Linked parts of a design (mitcad#2130): reads the linked file.
    ("set_link_parts", FileIo),
    // A link's file set in place (mitcad#7826): reads that file.
    ("set_link_path", FileIo),
    // Explode Text of a sketch text (mitcad#2163).
    ("sketch.explode_text", Model),
    // Groups of user parameters (mitcad#2180).
    ("add_parameter_group", Model),
    ("rename_parameter_group", Model),
    ("delete_parameter_group", Model),
    ("set_parameter_group", Model),
    // Selection sets (mitcad#2192).
    ("add_selection_set", Model),
    ("set_selection_set_members", Model),
    ("rename_selection_set", Model),
    ("delete_selection_set", Model),
    // Extend to Meet of two sketch curves (mitcad#2178).
    ("sketch.extend_to_meet", Model),
    // Point clouds (mitcad#2240): an insert reads its file.
    ("insert_point_cloud", FileIo),
    ("move_point_cloud", Model),
    ("place_point_cloud", Model),
    ("set_point_cloud_visible", Model),
    ("rename_point_cloud", Model),
    ("delete_point_cloud", Model),
    // Insert Points (mitcad#2232): the model's own with the points' text
    // instead of a path ([`command_class_with`]).
    ("sketch.import_points", FileIo),
    // Conic curves and their Rho (mitcad#2236).
    ("sketch.conic", Model),
    ("sketch.set_rho", Model),
    // Scripts (mitcad#2245): the timeline as a script, written to a file
    // or answered (agents read the design through its queries), and a
    // script or recorded macro run as one undo step, the application's own
    // workflow (agents send its commands themselves).
    ("export_script", FileIo),
    ("run_script", Internal),
    // Equation curves of sketches (mitcad#2237).
    ("sketch.equation_curve", Model),
    ("sketch.edit_equation_curve", Model),
    // Airfoils of sketches (mitcad#6184).
    ("sketch.airfoil", Model),
    ("sketch.edit_airfoil", Model),
    // Decals (mitcad#2244): an image read from a `path` is a file's, see
    // `command_class_with`.
    ("insert_decal", FileIo),
    ("edit_decal", FileIo),
    ("set_decal_visible", Model),
    ("rename_decal", Model),
    ("delete_decal", Model),
    // End caps of profiles (mitcad#2243).
    ("build_end_cap", Model),
    // Piping (mitcad#7161): its components are those of the libraries on
    // this computer.
    ("build_piping", Model),
    ("build_piping_edit", Model),
    ("build_piping_remove", Model),
    // Exploded views of assemblies (mitcad#2113).
    ("add_explode_view", Model),
    ("edit_explode_view", Model),
    ("remove_explode_view", Model),
    ("auto_explode", Model),
    // Weld symbols proposed from BUILD's joints (mitcad#2350).
    ("propose_drawing_welds", Model),
    // The drawing book's drawings, title and cover page (mitcad#2448): it
    // names linked designs' files, it reads none.
    ("set_drawing_book", Model),
    // Construction sets (mitcad#2514).
    ("add_construction_set", Model),
    ("activate_construction_set", Model),
    ("deactivate_construction_set", Model),
    ("set_construction_set_members", Model),
    ("rename_construction_set", Model),
    ("delete_construction_set", Model),
    // Point cloud tools: align, filter, reconstruct (mitcad#2516).
    ("align_point_cloud", Model),
    ("filter_point_cloud", Model),
    ("reconstruct_point_cloud", Model),
    // A cut sheet's plasma program written to a file (mitcad#2553).
    ("post_cut_sheet", FileIo),
    // Profile Boundary: curves of a sketch's automatic face outline that
    // bound profiles (mitcad#2551).
    ("sketch.set_profile_boundary", Model),
    // What recovered work's file has that this build does not read, kept
    // with the document (mitcad#2587): it reads that file.
    ("keep_fields_not_read", FileIo),
    // Gear Drive: placed drives of gears (mitcad#2608).
    ("add_gear_drive", Model),
    ("edit_gear_drive", Model),
    // Replace Component (mitcad#2640): reads the design file or library
    // part that replaces; another component of the design reads nothing
    // (`command_class_with`).
    ("replace_component", FileIo),
    // The form properties of parameter groups (mitcad#2691).
    ("set_parameter_group_properties", Model),
    ("order_parameter_group", Model),
    // Values an occurrence of an inserted component keeps of its own
    // (mitcad#2691).
    ("set_occurrence_parameters", Model),
    // A fit point spline's tangent handle (mitcad#2627).
    ("sketch.set_spline_tangent", Model),
    // Simulation studies (mitcad#1335): a solve that names a results folder
    // or a VTK file writes files (`command_class_with`).
    ("add_simulation_study", Model),
    ("edit_simulation_study", Model),
    ("delete_simulation_study", Model),
    ("copy_simulation_study", Model),
    ("solve_simulation_study", Model),
    ("clear_simulation_cache", FileIo),
    // Circuit boards linked from their .kicad_pcb files (mitcad#2648): both
    // read the board file and its 3D models.
    ("insert_board", FileIo),
    ("set_board_options", FileIo),
    // Posts of the user's own kept with the design and the program last
    // posted (mitcad#2838); the library's post files are read and written
    // by path.
    ("cam_my_post_put", Model),
    ("cam_my_post_delete", Model),
    ("cam_post_record", Model),
    ("cam_my_post_from_library", FileIo),
    ("cam_my_post_to_library", FileIo),
    ("cam_holder_save", FileIo),
    // The user's fixture library (FX2): design files of its folder.
    ("cam_fixture_save", FileIo),
    ("cam_fixture_insert", FileIo),
    // CAM templates (idea C1): files of the user's library's folder.
    ("cam_template_save", FileIo),
    ("cam_template_insert", FileIo),
    ("cam_template_delete", FileIo),
    // Trace Image: an image reference traced into a sketch's curves
    // (mitcad#2674).
    ("trace_image_reference", Model),
    // Machines and Tools…' libraries edited in place, by their folders'
    // files; several machines of the design in one step (mitcad#2839).
    ("cam_library_put", FileIo),
    ("cam_library_delete", FileIo),
    ("cam_library_tool_put", FileIo),
    ("cam_library_tool_delete", FileIo),
    ("cam_machines_put", Model),
    // Standard tool libraries and tool cribs, by their folders' files; the
    // design's tools updated from their cribs.
    ("cam_tool_library_put", FileIo),
    ("cam_cutting_data_put", FileIo),
    ("cam_tool_library_delete", FileIo),
    ("cam_tool_library_tool_put", FileIo),
    ("cam_tool_library_tool_delete", FileIo),
    ("cam_default_tools_add", FileIo),
    ("cam_crib_add", FileIo),
    ("cam_crib_update", FileIo),
    ("cam_crib_back_to_library", FileIo),
    ("cam_tool_library_from_cribs", FileIo),
    ("cam_design_tool_update", FileIo),
    // Library items of any kind where they live (mitcad#7226).
    ("cam_item_copy", FileIo),
    ("cam_item_rename", FileIo),
    ("cam_item_delete", FileIo),
    // Panel joints: BUILD panels cut and grown (mitcad#2604).
    ("build_panel_joint", Model),
    // A planar sketch pasted as a sketch of its own (mitcad#2904).
    ("paste_sketch", Model),
    // Purchased items of a design (mitcad#2913).
    ("add_purchased_item", Model),
    ("edit_purchased_item", Model),
    ("remove_purchased_item", Model),
    // A body's print orientation: a face or a direction (mitcad#2910).
    ("set_print_orientation", Model),
    // Casework: a cabinet, a box or a drawer of panels (mitcad#2604).
    ("add_casework", Model),
    // A copy of a CAM operation right after it (mitcad#3019).
    ("cam_operation_duplicate", Model),
    // Copies of CAM operations and of a whole setup.
    ("cam_operations_paste", Model),
    ("cam_setup_paste", Model),
    // A mill setup's operations sorted by tool (PT3).
    ("cam_setup_sort_by_tool", Model),
    // A component's chosen color (`components.rs`, mitcad#3134).
    ("set_component_color", Model),
    // Section hatching per body on a drawing sheet (mitcad#3135,
    // `drawing_hatches.rs`).
    ("edit_drawing_hatch", Model),
    // Contacts of a simulation study found on the design (mitcad#3283).
    ("find_simulation_contacts", Model),
    // The order a sheet's bends are made in (mitcad#3124).
    ("set_bend_order", Model),
    // A drawing sheet moved to another place, its tab dragged (mitcad#3187).
    ("move_drawing_sheet", Model),
    // The design's decimals of masses, areas and volumes (mitcad#3189).
    ("set_physical_decimals", Model),
    // A Reference Faces' or Reference Edges' link to its sources
    // (mitcad#3200, `reference_links.rs`).
    ("detach_reference", Model),
    ("link_reference", Model),
    // A body's or a sketch's row's Selectable (mitcad#3244): display state.
    ("set_selectable", Model),
    // Extract Contours of a point cloud's ground into sketches
    // (mitcad#3363).
    ("extract_contours", Model),
    // Property forms (mitcad#3247, `property_forms.rs`).
    ("save_property_form", Model),
    ("remove_property_form", Model),
    ("apply_property_form", Model),
    ("import_property_forms", Model),
    // How the design shows lengths (mitcad#3252).
    ("set_length_display", Model),
    // Assembly projections (mitcad#3496): Freeze Projection, and the update
    // with the curves the assembly's document gave (the application reads
    // the assembly's file).
    ("sketch.freeze_projection", Model),
    ("update_assembly_projections", Model),
    // Save as Single Body writes a design file (mitcad#3421).
    ("save_as_single_body", FileIo),
    // An assembly's datums and patterns of components (mitcad#3657).
    ("release_pattern_copy", Model),
    ("freeze_datum", Model),
    // Default drawing sheet names numbered in the sheets' order (mitcad#3650).
    ("renumber_drawing_sheets", Model),
    // A drawing sheet duplicated, and sheet items pasted (mitcad#3651).
    ("duplicate_drawing_sheet", Model),
    ("paste_drawing_items", Model),
    // A view of a linked design's drawing placed on a sheet (mitcad#3661):
    // reads the linked design's file.
    ("add_linked_drawing_view", FileIo),
    // Assembly Pose (mitcad#3494, `assembly_poses.rs`): session state.
    ("set_assembly_pose", Model),
    ("pose_occurrence", Model),
    ("reset_assembly_pose", Model),
    ("pose_by_move", Model),
    ("pose_occurrences", Model),
    ("undo_pose", Model),
    ("redo_pose", Model),
    // Convert to Curve: a sketch path as one smooth spline (mitcad#3633).
    ("sketch.convert_to_curve", Model),
    // Re-attach's Use Proposed on a feature (mitcad#3643).
    ("reattach_feature", Model),
    // Parts nested on stock sheets, a setup per sheet and the job's PDF
    // (mitcad#3362, `cut_sheets/nest.rs`).
    ("nest_parts", Model),
    ("delete_nest", Model),
    ("export_nest_pdf", FileIo),
    // Positions of an assembly (mitcad#3395, `assembly_positions.rs`).
    ("capture_assembly_position", Model),
    ("recapture_assembly_position", Model),
    ("rename_assembly_position", Model),
    ("delete_assembly_position", Model),
    ("show_assembly_position", Model),
    ("set_projection_position", Model),
    // Library fasteners and modelled threads found as bolts (mitcad#3355).
    ("find_simulation_bolts", Model),
    // Shop drawings of the wooden parts: a sheet per part (mitcad#2604,
    // `casework/shop.rs`).
    ("add_shop_drawings", Model),
    // Discard History (mitcad#3720).
    ("discard_history", Model),
    // Printable Circle of a sketch (mitcad#3791).
    ("sketch.printable_circle", Model),
    // Projection Link of projected geometry turned off and on (mitcad#3836).
    ("sketch.set_projection_link", Model),
    // A drawing template read from a file and saved to a library
    // (mitcad#3855).
    ("import_drawing_template", FileIo),
    // Clone Body (mitcad#3834).
    ("clone_body", Model),
    // A texture set fetched for a library appearance, embedded in the
    // design (mitcad#4092): its images come as data, no file is read.
    ("embed_library_texture", Model),
    // Copied bodies pasted (mitcad#4094).
    ("paste_bodies", Model),
    // Components copied from another design, with their history
    // (mitcad#8101): the copy comes as data, no file is read.
    ("paste_components", Model),
    // Mount Component (mitcad#4345): the mount and its edit read the
    // screws' library.
    ("build_mount_setup", Model),
    ("build_mount", Remote),
    ("build_mount_edit", Remote),
    ("build_mount_refresh", Model),
    // A body's own grain direction (mitcad#4366).
    ("set_body_grain", Model),
    // A bent board switched between flat and bent.
    ("switch_board", Model),
    // The eye of a joint's row (mitcad#4351): display state.
    ("set_joint_shown", Model),
    // A mount dissolved into separate features (mitcad#4578).
    ("build_mount_dissolve", Model),
    // A mount removed, its component kept (mitcad#4578).
    ("build_mount_remove", Model),
    // Thread libraries of one's own (mitcad#4520): their list files read
    // and written.
    ("thread_library.new_list", FileIo),
    ("thread_library.rename_list", FileIo),
    ("thread_library.delete_list", FileIo),
    ("thread_library.new_size", FileIo),
    ("thread_library.edit_size", FileIo),
    ("thread_library.delete_size", FileIo),
    ("thread_library.duplicate_size", FileIo),
    ("thread_library.copy_size", FileIo),
    ("thread_library.save_size", FileIo),
    ("thread_library.import_list", FileIo),
    ("thread_library.export_list", FileIo),
    ("thread_library.update", FileIo),
    ("thread_library.keep", FileIo),
    // Where a sketch of a component placed several times was made
    // (mitcad#4478): display state.
    ("set_sketch_place", Model),
    // A topology study's optimised shape made a body (mitcad#3281).
    ("make_simulation_topology_body", Model),
    // A study's optimised infill used in the design (mitcad#6068).
    ("use_simulation_infill", Model),
    // A cooling study's coefficients in a thermal study (mitcad#6431).
    ("use_simulation_cooling", Model),
    // Project Sketch Again: a whole sketch's projection brought up to date
    // (mitcad#4678).
    ("sketch.project_sketch_again", Model),
    // A shaft mounted into a hole (mitcad#4605).
    ("build_mount_shaft", Model),
    // A mount taken out of its set (mitcad#7328).
    ("build_mount_take_out", Model),
    // Several things deleted at once (mitcad#7845).
    ("delete_set", Model),
    // Move to User Parameters of any model parameter (mitcad#4788).
    ("move_to_user_parameters", Model),
    // 2D drafting in a drawing's spaces (mitcad#4734).
    ("drafting_add", Model),
    ("drafting_modify", Model),
    ("drafting_erase", Model),
    // A drawing's drafting unit and formats (mitcad#4900).
    ("drafting_units", Model),
    // The drafting command line on a drawing's spaces (mitcad#4735).
    ("drafting_command_line", Model),
    ("drafting_aliases", Model),
    // The user's hatch pattern file (mitcad#4746).
    ("drafting_hatch_patterns", Model),
    // A DXF file's 2D content as a drawing: the file read by its path
    // (mitcad#4736).
    ("drafting_import_dxf", FileIo),
    // A drawing's snaps and tracking (mitcad#4738).
    ("drafting_snap_settings", Model),
    // Layers, line types, line weights, colors and the Properties palette
    // of 2D drafting (mitcad#4743).
    ("drafting_add_layer", Model),
    ("drafting_edit_layer", Model),
    ("drafting_current_layer", Model),
    ("drafting_isolate_layers", Model),
    ("drafting_unisolate_layers", Model),
    ("drafting_layer_previous", Model),
    ("drafting_match_layer", Model),
    ("drafting_load_linetype", Model),
    ("drafting_line_display", Model),
    ("drafting_viewport_layers", Model),
    ("drafting_set_properties", Model),
    ("drafting_match_properties", Model),
    // Selection in a drawing's spaces (mitcad#4739).
    ("drafting_select", Model),
    // Text styles of 2D drafting (mitcad#4744).
    ("drafting_add_text_style", Model),
    ("drafting_edit_text_style", Model),
    // Blocks of 2D drafting (mitcad#4747).
    ("drafting_define_block", Model),
    ("drafting_insert_block", Model),
    ("drafting_set_attributes", Model),
    ("drafting_explode", Model),
    ("drafting_edit_block", Model),
    ("drafting_close_block", Model),
    // The drafting clipboard (mitcad#4750).
    ("drafting_paste", Model),
    // Annotation scaling of 2D drafting (mitcad#4901).
    ("drafting_annotation_scale", Model),
    ("drafting_scale_list", Model),
    ("drafting_object_scales", Model),
    // The font folders and font map of 2D drafting's shape fonts
    // (mitcad#4903): the folders are read.
    ("drafting_font_setup", FileIo),
    // A drawing, or one of its blocks, written as a DXF file (mitcad#4748).
    ("drafting_export_dxf", FileIo),
    // ... or as a DWG file (mitcad#8119).
    ("drafting_export_dwg", FileIo),
    // Plotting of 2D drafting (mitcad#4749): a sheet's plot settings, and
    // a plot style table file read into a drawing.
    ("drafting_page_setup", Model),
    ("drafting_plot_style_table", FileIo),
    // A dimension style's own variables in 2D drafting (mitcad#5031).
    ("drafting_edit_dim_style", Model),
    // Optional constraints of 2D drafting (mitcad#4753).
    ("drafting_add_constraint", Model),
    ("drafting_edit_constraint", Model),
    ("drafting_delete_constraints", Model),
    ("drafting_convert_dimensions", Model),
    // A `.dwg` file's 2D content read as a drawing (mitcad#4752).
    ("drafting_import_dwg", FileIo),
    // Property values with their digits grouped by three (mitcad#4791).
    ("set_thousands_separator", Model),
    // A 3D sketch's Mirror, Rectangular Pattern and Circular Pattern and
    // their edit (mitcad#4707).
    ("sketch3d.mirror", Model),
    ("sketch3d.rectangular_pattern", Model),
    ("sketch3d.circular_pattern", Model),
    ("sketch3d.edit_pattern", Model),
    // A project's design policy, given by the application from the
    // project's settings (mitcad#4973): an external client cannot set it.
    ("set_project_policy", Internal),
    // Optimize Design: unused resources removed in one undo step
    // (mitcad#5143).
    ("remove_unused_resources", Model),
    // Edit Convert to Curve of a linked conversion (mitcad#4153).
    ("sketch.edit_convert_to_curve", Model),
    // Hidden and tangent edges per body in a drawing's view (mitcad#5158,
    // `drawing_body_edges.rs`).
    ("edit_drawing_body_edges", Model),
    // The window's movement level, given by the application from its Mode
    // (mitcad#5279): an external client cannot set it.
    ("set_movement_level", Internal),
    // A sketch's joint separated again (mitcad#5551).
    ("sketch.separate_point", Model),
    // Simplify Spline (mitcad#5550).
    ("sketch.simplify_spline", Model),
    // Tables' formats kept in a sheet's template (mitcad#5676,
    // `drawing_table_formats.rs`).
    ("save_drawing_table_format", Model),
    ("apply_drawing_table_format", Model),
    // Inspection balloons, fiducials and inspection tables (mitcad#6963,
    // `drawing_annotations/inspection.rs`).
    ("add_inspection_balloons", Model),
    ("renumber_inspection_balloons", Model),
    ("add_fiducial", Model),
    ("add_inspection_table", Model),
    // Sketch interop of 2D drafting (mitcad#4754).
    ("drafting_from_sketch", Model),
    ("drafting_to_sketch", Model),
    // External references of 2D drafting (mitcad#4755): attach, reload and
    // bind by insert read the reference's file.
    ("drafting_attach_xref", FileIo),
    ("drafting_reload_xref", FileIo),
    ("drafting_bind_xref", FileIo),
    ("drafting_detach_xref", Model),
    // A dynamic block reference's visibility state (mitcad#4755).
    ("drafting_set_visibility_state", Model),
    // Purge, Audit and Overkill of 2D drafting (mitcad#4757).
    ("drafting_purge", Model),
    ("drafting_audit", Model),
    ("drafting_overkill", Model),
    // A dynamic block reference's values (mitcad#5191).
    ("drafting_set_dynamic_value", Model),
    // Layer delete and merge, layer states and the all-layers tools of 2D
    // drafting (mitcad#5224): a state's import reads a drawing file
    // (command_class_with).
    ("drafting_delete_layers", Model),
    ("drafting_merge_layers", Model),
    ("drafting_layer_state", Model),
    ("drafting_all_layers", Model),
    // Regions of 2D drafting (mitcad#5218).
    ("drafting_boundary", Model),
    ("drafting_region", Model),
    ("drafting_region_boolean", Model),
    // Raster images and PDF underlays of 2D drafting (mitcad#5219): attaching
    // reads the image or PDF file.
    ("drafting_attach_image", FileIo),
    ("drafting_attach_pdf", FileIo),
    ("drafting_clip_image", Model),
    ("drafting_adjust_image", Model),
    ("drafting_underlay_layer", Model),
    ("drafting_detach_image", Model),
    ("drafting_image_settings", Model),
    // A PDF underlay converted to entities (mitcad#8119).
    ("drafting_convert_pdf", Model),
    // Edit Spline (mitcad#5220).
    ("drafting_edit_spline", Model),
    // Edit Polyline of 2D drafting (mitcad#5221).
    ("drafting_edit_polyline", Model),
    // The plot style mode and the current plot style of 2D drafting
    // (mitcad#5225).
    ("drafting_plot_style_mode", Model),
    ("drafting_current_plot_style", Model),
    // External references clipped and edited in place (mitcad#5215): the
    // model's own, but an edit opened with the design's folder and a save
    // read and write the reference's file (`command_class_with`).
    ("drafting_clip_xref", Model),
    ("drafting_set_clip_frame", Model),
    ("drafting_edit_xref", Model),
    ("drafting_close_xref_edit", Model),
    // Named views of 2D drafting (mitcad#5226).
    ("drafting_named_view", Model),
    // A drawing's variables set by name, what new entities take
    // (mitcad#5543).
    ("drafting_set_variables", Model),
    // The model space put on a sheet (mitcad#5584).
    ("drafting_add_viewport", Model),
    ("drafting_edit_viewport", Model),
    // Display States (mitcad#5530, `display_states.rs`): display state
    // saved in the design.
    ("add_display_state", Model),
    ("apply_display_state", Model),
    ("rename_display_state", Model),
    ("delete_display_state", Model),
    // Insert DXF's one sketch per layer (mitcad#5748): reads the drawing.
    ("sketch.import_dxf_layers", FileIo),
    // Appearances that follow a feature's faces (mitcad#5754,
    // `feature_appearances.rs`).
    ("set_feature_appearance", Model),
    // Sketch repair for imported outlines (mitcad#5835, `sketch_repair.rs`).
    ("sketch.join_open_ends", Model),
    ("sketch.close_with_line", Model),
    ("sketch.remove_duplicates", Model),
    ("sketch.merge_regions", Model),
    ("sketch.fit_lines_and_arcs", Model),
    ("sketch.check", Model),
    ("sketch.clean_up", Model),
    // Recognize Threads' conversion to cosmetic threads (mitcad#5749).
    ("convert_threads", Model),
    // The eye of an occurrence's Origin folder (mitcad#6001): display state.
    ("set_occurrence_origin_visible", Model),
    // Design Instructions for AI assistants (mitcad#5776): text in the
    // design; an agent's change is never approved for agents.
    ("set_design_instructions", Model),
    // The Notebook (mitcad#8137).
    ("add_page", Model),
    ("edit_page", Model),
    ("rename_page", Model),
    ("move_page", Model),
    ("delete_page", Model),
    ("pin_page", Model),
    ("add_page_folder", Model),
    ("rename_page_folder", Model),
    ("delete_page_folder", Model),
    ("set_notebook_pins_visible", Model),
    ("add_named_place", Model),
    ("edit_named_place", Model),
    ("delete_named_place", Model),
    ("add_component_todo", Model),
    ("pin_todo_to_component", Model),
    ("add_notebook_file", Model),
    ("delete_notebook_file", Model),
    ("export_notebook", FileIo),
    ("import_notebook", FileIo),
    // Insert Sheet Parts (mitcad#5795): the source sketch reads the
    // drawing; the parts are the model's.
    ("sheet.insert_source", FileIo),
    ("sheet.parts_from_sketch", Model),
    // Parametric sketches under a drawing view (mitcad#5811,
    // `drawing_sketches.rs`).
    ("add_drawing_sketch", Model),
    ("edit_drawing_sketch", Model),
    ("delete_drawing_sketch", Model),
    // The design's file name, given by the application from its file
    // (mitcad#6006): an external client cannot set it.
    ("set_file_name", Internal),
    // Leaders and offsets between a sheet's views (mitcad#5816).
    ("add_drawing_link", Model),
    ("edit_drawing_link", Model),
    ("delete_drawing_link", Model),
    // Mass property overrides (mitcad#5822, `mass_overrides.rs`).
    ("override_mass_properties", Model),
    ("restore_mass_properties", Model),
    // Edit as Sketch of a V-Carve's typed text (mitcad#5836).
    ("cam_operation_text_to_sketch", Model),
    // Lines and automatic centre marks hidden in drawing views
    // (mitcad#5933, `drawing_lines.rs`).
    ("show_drawing_lines", Model),
    ("hide_drawing_center_mark", Model),
    ("show_drawing_center_marks", Model),
    // Asking before keeping a change that moves components off assembly
    // constraints (mitcad#5818): the window's question and its Continue,
    // which an external client, never asked, does not send.
    ("set_constraint_questions", Internal),
    ("break_constraints", Internal),
    // Bodies written into a Zip for a manufacturing service's quote
    // (mitcad#2043).
    ("export_quote_package", FileIo),
    // The parts of a Wing Structure written into a folder, and its flat ones
    // nested (mitcad#7785).
    ("export_wing_production", FileIo),
    ("nest_wing_production", Model),
    // Move/Copy in a 3D sketch (mitcad#6144).
    ("sketch3d.move", Model),
    // Trim, Extend, Break and Offset in a 3D sketch (mitcad#6979).
    ("sketch3d.trim", Model),
    ("sketch3d.extend", Model),
    ("sketch3d.break", Model),
    ("sketch3d.offset", Model),
    // My Part Numbers (mitcad#6168): a file of the user's library folder.
    ("import_my_part_numbers", FileIo),
    ("remove_my_part_numbers", FileIo),
    // Flow studies' parameters, kept results and ranges (mitcad#6123).
    ("set_simulation_parameters", Model),
    ("change_simulation_parameters", Model),
    ("keep_simulation_result", Model),
    ("rename_simulation_result", Model),
    ("delete_simulation_result", Model),
    ("use_simulation_values", Model),
    ("solve_simulation_range", Model),
    // Loudspeaker studies (mitcad#7998).
    ("tune_loudspeaker", Model),
    ("fit_loudspeaker", Model),
    ("list_loudspeaker_parts", Model),
    ("save_loudspeaker_response", FileIo),
    // A study meshed without solving it (mitcad#6149).
    ("mesh_simulation_study", Model),
    // The Symbol Library (mitcad#6225): My Library is the program's own
    // folder, no file a client names; a library file is.
    ("symbol.add", Model),
    ("symbol.place", Model),
    ("symbol.update", Model),
    ("symbol.edit", Model),
    ("symbol.delete", Model),
    ("symbol.copy", Model),
    ("symbol.import", FileIo),
    ("symbol.export", FileIo),
    // The relief of a body's appearances in the 3D print (mitcad#6169).
    ("set_print_appearance", Model),
    // Keep as Placement: a Move of components folded into their own
    // placements (mitcad#6688).
    ("fold_occurrence_move", Model),
    // Sheet rules kept in libraries (mitcad#6984): their files read and
    // written; a design's rules detached from theirs read none.
    ("sheet_rules_library.new", FileIo),
    ("sheet_rules_library.edit", FileIo),
    ("sheet_rules_library.delete", FileIo),
    ("sheet_rules_library.duplicate", FileIo),
    ("sheet_rules_library.save", FileIo),
    ("sheet_rules_library.import", FileIo),
    ("sheet_rules_library.export", FileIo),
    ("sheet_rules_library.update", FileIo),
    ("sheet_rules_library.keep", FileIo),
    ("sheet_rules_library.detach", Model),
    // A drawing's projected view made a base view and the other way
    // (mitcad#6966, `drawing_convert_view.rs`).
    ("convert_drawing_view", Model),
    // A wing's sections (mitcad#7196).
    ("edit_wing_sections", Model),
    // Views moved to another sheet of their drawing (mitcad#6961).
    ("move_drawing_views", Model),
    // Flow data of components (mitcad#7193).
    ("set_flow_data", Model),
    ("edit_flow_data", Model),
    ("remove_flow_data", Model),
    // A copy of an analysis (mitcad#7237).
    ("duplicate_analysis", Model),
    // Export on Save (mitcad#7241): the setting is the design's; writing
    // the files is the caller's word.
    ("set_export_on_save", Model),
    ("write_export_on_save", FileIo),
    // Accepted overlaps (mitcad#7242): measured by the kernel, no files.
    ("accept_overlap", Model),
    ("edit_accepted_overlap", Model),
    ("remove_accepted_overlap", Model),
    // A drawing of assembly instructions made of an exploded view
    // (mitcad#7285).
    ("add_assembly_instructions", Model),
    // A propeller blade's stations (mitcad#7254).
    ("add_propeller_station", Model),
    ("edit_propeller_station", Model),
    ("remove_propeller_stations", Model),
    // The design's plates made sheet parts, and saw plans of sheet parts;
    // the export writes a file.
    ("convert_sheet_parts", Model),
    ("plan_saw_cuts", Model),
    ("search_saw_savings", Model),
    ("export_saw_plan", FileIo),
    // A command array's run of set_parameter entries, set with one rebuild
    // (mitcad#7909): the MCP servers make it themselves.
    ("set_parameters_together", Internal),
    // A linked component named after its design again (mitcad#7917): reads
    // the linked file, as Update Link.
    ("use_source_name", FileIo),
    // Steel frames' plates and all their welds at once (mitcad#7286).
    ("build_frame_plate", Model),
    ("build_weld_frame", Model),
    // Loudspeaker drivers' data of components (mitcad#7998).
    ("set_driver_data", Model),
    ("edit_driver_data", Model),
    ("set_driver_cone", Model),
    ("remove_driver_data", Model),
    // Ends of profiles trimmed to a face (mitcad#8196).
    ("build_trim", Model),
];

/// Every query (its `query`) with its class. A `cache` query with `disk`
/// also reads the result store's files: an external client refuses that
/// form separately.
const QUERIES: &[(&str, ApiClass)] = &[
    // A file by its path.
    ("dxf_info", FileIo),
    ("compare_step", FileIo),
    ("document", Model),
    ("timeline", Model),
    ("evaluate", Model),
    ("formula_help", Model),
    ("printed_fit_parameters", Model),
    ("parameters", Model),
    ("bodies", Model),
    ("profiles", Model),
    ("autoselect_profiles", Model),
    ("sheet_state", Model),
    ("sheet_rules", Model),
    ("feature", Model),
    ("faces", Model),
    ("edges", Model),
    ("report", Model),
    ("datums", Model),
    ("datum", Model),
    ("properties", Model),
    ("measure", Model),
    ("interference", Model),
    ("section", Model),
    ("section_plane", Model),
    ("threads", Model),
    ("sketch", Model),
    ("components", Model),
    ("instances", Model),
    ("dependents", Model),
    ("can_reorder", Model),
    ("named_views", Model),
    ("recompute_times", Model),
    ("thread_sizes", Model),
    ("cache", Model),
    ("changes_since_saved", Model),
    ("analyses", Model),
    ("appearances", Model),
    ("appearance_image", Model),
    ("render_settings", Model),
    ("joints", Model),
    ("joint_dof", Model),
    ("joint_drag", Model),
    ("joint_frame", Model),
    ("configurations", Model),
    ("library_parts", Model),
    ("parts_list", Model),
    ("constraint_row", Model),
    ("move_to_component", Model),
    ("feature_references", Model),
    ("profile", Model),
    ("flat_pattern", Model),
    ("flat_point", Model),
    ("sheet_reference", Model),
    ("sheet_seam", Model),
    ("sheet_bodies", Model),
    ("sheet_corner_edges", Model),
    ("policy", Model),
    ("policies", Model),
    ("sketch_supports", Model),
    ("reparent_occurrence", Model),
    // Body edges and vertices in a sketch's plane (mitcad#256).
    ("plane_geometry", Model),
    ("tangent_chains", Model),
    // A thread's default end chamfer (mitcad#304).
    ("thread_chamfer", Model),
    // The BUILD tab (mitcad#375).
    ("build_preview", Model),
    ("build_parts", Model),
    ("build_junctions", Model),
    ("build_cut_list", Model),
    // The ends that meet another profile's end (mitcad#1940).
    ("build_end_meets", Model),
    ("build_host", Model),
    // The library parts the design uses (mitcad#418).
    ("library_usage", Model),
    // Motion studies and contact sets (mitcad#454).
    ("motion_studies", Model),
    ("study_values", Model),
    ("contact_sets", Model),
    ("contact_check", Model),
    // Motion links between joints (mitcad#466).
    ("motion_link_offset", Model),
    // Bodies moved into another component on the timeline (mitcad#465).
    ("transfer_bodies", Model),
    // Gears: derived values (mitcad#472).
    ("gear_values", Model),
    ("gear_link", Model),
    // An SVG drawing for Insert SVG (mitcad#473).
    ("svg_info", FileIo),
    // Typed property sets (mitcad#496).
    ("property_sets", Model),
    ("property_types", Model),
    ("property_search", Model),
    // Mount frames (mitcad#525); a preview reads its part as
    // insert_component does: from a library or a file; a library's
    // component is the model's own (`query_class_with`, mitcad#2691).
    ("mount_frames", Model),
    ("mount_preview", FileIo),
    // Pulleys: derived values and belts (mitcad#562).
    ("pulley_values", Model),
    // Printable bearings: derived values and sizes (mitcad#577).
    ("bearing_values", Model),
    ("bearing_sizes", Model),
    // Seats on shafts (mitcad#578).
    ("seat_frame", Model),
    // Print Analysis (mitcad#620).
    ("print_overhangs", Model),
    ("print_thickness", Model),
    ("print_estimate", Model),
    // Materials and the print key map (mitcad#640).
    ("materials", Model),
    ("body_material", Model),
    ("material_conflicts", Model),
    ("print_keys", Model),
    // Print profiles and settings (mitcad#640).
    ("print_profiles", Model),
    ("print_settings", Model),
    ("build_volume", Model),
    ("print_library", FileIo),
    // Placement by picked geometry, Gear Pair and Belt Drive (mitcad#656).
    ("place_frame", Model),
    ("gear_pair", Model),
    ("belt_drive", Model),
    ("belt_check", Model),
    // Choosable materials and profiles where they live (mitcad#655): they
    // read the libraries' folders.
    ("library_items", FileIo),
    // Measurement objects (mitcad#649).
    ("measurements", Model),
    // Annotations (mitcad#702).
    ("annotations", Model),
    ("geometric_characteristics", Model),
    ("next_datum_letter", Model),
    // The parameters as CSV (mitcad#666).
    ("parameters_csv", Model),
    ("parameters_csv_preview", Model),
    // Purge volumes on filament changes (mitcad#705).
    ("purge_volumes", Model),
    ("purge_defaults", Model),
    // Drawings kept in the design (mitcad#707).
    ("drawings", Model),
    ("drawing", Model),
    ("drawing_pick", Model),
    // The sheet templates of the libraries (mitcad#707 phase 4).
    ("drawing_templates", FileIo),
    // Copy of sketch geometry for a paste (mitcad#788).
    ("sketch_fragment", Model),
    ("sketch_blocks", Model),
    // Image references (mitcad#782); `image_info` reads a file by its path.
    ("image_references", Model),
    ("image_reference_image", Model),
    ("image_reference_outline", Model),
    ("image_info", FileIo),
    // An installed slicer's user presets (mitcad#830): its folders.
    ("slicer_presets", FileIo),
    // Configurations (mitcad#797, `configurations.rs`).
    ("configure", Model),
    ("check_rules", Model),
    // Tables of data that expressions look values up in (mitcad#667).
    ("tables", Model),
    // A table as CSV (mitcad#804).
    ("table_csv", Model),
    ("table_csv_preview", Model),
    // A cut sheet's parts and their outlines (mitcad#853).
    ("cut_sheet", Model),
    // The height of the annotations' texts (mitcad#894).
    ("annotation_text_height", Model),
    // Clearance holes and head recesses by screw size (mitcad#903).
    ("hole_sizes", Model),
    // A Fillet's or Chamfer's picked edges kept with its result (mitcad#957).
    ("feature_inputs", Model),
    // A configuration table's rows as CSV (mitcad#1044).
    ("configuration_rows_csv", Model),
    ("configuration_rows_csv_preview", Model),
    // The bodies whose material or print settings differ (mitcad#1049).
    ("make_differences", Model),
    // What Save Component as Design would freeze (mitcad#1057).
    ("save_component_as_design", Model),
    // The design's center of mass as placed (mitcad#1094).
    ("center_of_mass", Model),
    // The design's summary and statistics (mitcad#1088).
    ("design_properties", Model),
    // Comments pinned to the model for an AI agent (mitcad#1119).
    ("comments", Model),
    // An image of a comment or a reply with its bytes (mitcad#2011).
    ("comment_attachment", Model),
    // The top-level fields of the design file a newer MitCad wrote, and
    // whether saving to a path drops them (mitcad#1132): about the saved
    // file.
    ("unknown_fields", FileIo),
    // Where a dimension placed or dragged on a drawing snaps to
    // (mitcad#1173).
    ("drawing_snap", Model),
    // Print plates and a plate's layout (mitcad#1050).
    ("print_plates", Model),
    ("plate_layout", Model),
    // Materials' units, the bundled material dataset and materials as
    // JSON or CSV text (mitcad#1213).
    ("material_units", Model),
    ("material_dataset", Model),
    ("export_materials", Model),
    // Whether a STEP file has an assembly to keep, read by its path
    // (mitcad#1274).
    ("file_structure", FileIo),
    // The corners a drawing sheet's views show (mitcad#1338).
    ("drawing_corners", Model),
    // Whether linked designs' files changed: it reads them (mitcad#1416).
    ("links", FileIo),
    // The curves of Intersection Curves as polylines (mitcad#1405).
    ("feature_curves", Model),
    // The closed loop of a sketch curve (mitcad#1541).
    ("sketch_loop", Model),
    // A 3D sketch with its last evaluation (mitcad#1522).
    ("sketch3d", Model),
    // Read-only guidance from existing modeling results (mitcad#1513).
    ("design_review", Model),
    // Narrow gaps between bodies printed in place (mitcad#1519).
    ("print_min_gap", Model),
    // Filament changes at print heights (mitcad#1596).
    ("filament_changes", Model),
    // A key of a sketch's plane_geometry answer (mitcad#1646).
    ("plane_geometry_key", Model),
    // The print colours and rings Send to Slicer draws (mitcad#1643).
    ("filament_change_preview", Model),
    // Animate Joint's frames without a recompute (mitcad#1701).
    ("joint_poses", Model),
    // Flex items with their routes, and the end ports of pipes and Flex
    // items (mitcad#1713).
    ("flex", Model),
    ("flex_items", Model),
    ("end_ports", Model),
    // The library of Flex types, read from its folders (mitcad#1713).
    ("flex_types", FileIo),
    // The Flex item that hangs (mitcad#1713).
    ("flex_hang", Model),
    // The direction of gravity and the Flex item that hangs (mitcad#1713).
    ("gravity", Model),
    // CAM (mitcad#1013); the machine library reads its folders.
    ("cam_setups", Model),
    ("cam_operations", Model),
    ("cam_toolpaths", Model),
    ("cam_post", Model),
    ("cam_post_split", Model),
    ("cam_points_path", Model),
    ("cam_holes", Model),
    ("cam_machines", Model),
    ("cam_dialects", Model),
    ("cam_library", FileIo),
    ("cam_fixture_library", FileIo),
    ("cam_templates", FileIo),
    ("cam_template_plan", FileIo),
    ("cam_table_from_file", FileIo),
    // The stock simulation (mitcad#1013, phase 3).
    ("cam_simulate", Model),
    // The design at values of a parameter, tried on a copy (mitcad#1730).
    ("parameter_range", Model),
    // Whether a link to a file would be followed: it looks at the file
    // system (mitcad#1719).
    ("link_check", FileIo),
    // Forms: the whole cage and the limit surface's mesh (mitcad#1757).
    ("form_cage", Model),
    ("form_limit", Model),
    // The design packed into a zip for a report: it reads the design's
    // files and writes the zip (mitcad#1795).
    ("design_package", FileIo),
    // A library source's design as the design keeps it (mitcad#1812).
    ("library_source", Model),
    // A sketch's points on its face and back (mitcad#1768).
    ("sketch_surface", Model),
    // The component that holds a joint's picks (mitcad#1856).
    ("joint_holder", Model),
    // A glTF file as the import reads it, read by its path (mitcad#1826).
    ("gltf_file", FileIo),
    // How a face's walls continue, for Press Pull (mitcad#1850).
    ("face_run", Model),
    // The corners of a flange on several edges (mitcad#1877).
    ("sheet_flange_corners", Model),
    // A body slid or turned into place and where it first runs into
    // others (mitcad#1737).
    ("assembly_path", Model),
    // The Sheet Metal list (mitcad#1980).
    ("sheet_metal_list", Model),
    // A component's sheet process profile (mitcad#1939).
    ("sheet_process", Model),
    // A mesh body's counts (mitcad#1871).
    ("mesh_stats", Model),
    // What a print job sends to a slicer (mitcad#2008).
    ("print_job", Model),
    // A design's parts to link (mitcad#2130): reads the design file.
    ("link_parts", FileIo),
    // Boundary Fill's closed regions of surfaces and planes (mitcad#2149).
    ("boundary_regions", Model),
    // The user parameters' groups (mitcad#2180).
    ("parameter_groups", Model),
    // Draft Analysis (mitcad#2166).
    ("draft_analysis", Model),
    // The Silhouette Curve it starts (mitcad#8108).
    ("draft_silhouette", Model),
    // Selection sets (mitcad#2192).
    ("selection_sets", Model),
    // Which bodies a print service may take (mitcad#2214).
    ("print_service_check", Model),
    // Point clouds and Point Cloud Deviation (mitcad#2240).
    ("point_clouds", Model),
    ("point_cloud_points", Model),
    ("point_cloud_deviation", Model),
    // A point file for Insert Points (mitcad#2232).
    ("points_info", FileIo),
    // Decals (mitcad#2244).
    ("decals", Model),
    ("decal_image", Model),
    ("decal_outline", Model),
    // The design's end caps and a preview of capping ends (mitcad#2243).
    ("build_end_caps", Model),
    // Piping's choices, the design's pipe ends and a placed component
    // (mitcad#7161).
    ("build_piping_choices", Model),
    ("build_piping_ends", Model),
    ("build_piping_part", Model),
    ("build_piping_cells", Model),
    // The connectors' fasteners that touch (mitcad#6316).
    ("build_clashes", Model),
    // Exploded views (mitcad#2113).
    ("explode_views", Model),
    ("explode_view", Model),
    // The drawing book (mitcad#2448): both read the linked designs' files,
    // and the sheets are written as files.
    ("drawing_book", FileIo),
    ("drawing_book_sheets", FileIo),
    // A point cloud's alignment worked out without moving it (mitcad#2516).
    ("point_cloud_alignment", Model),
    // A lathe tool's insert and holder worked out without keeping the tool
    // (mitcad#2502).
    ("cam_tool_shape", Model),
    ("cam_lathe_code", Model),
    // The holder library (TL6a): tables, nothing read or kept.
    ("cam_holders", Model),
    ("cam_holder_from_body", Model),
    // Simulate's tool bodies (S4a): outlines, nothing computed.
    ("cam_tool_bodies", Model),
    ("cam_table", Model),
    ("cam_fixtures", Model),
    // Minimum Radius (mitcad#2518).
    ("min_radius_analysis", Model),
    // Construction sets (mitcad#2514).
    ("construction_sets", Model),
    // Minimum Distance (mitcad#2519).
    ("minimum_distance", Model),
    // Continuity Analysis (mitcad#2521).
    ("edge_continuity", Model),
    // Surface quality analyses (mitcad#2517).
    ("surface_analysis", Model),
    // Curvature combs of sketch curves and edges (mitcad#2520).
    ("curvature_comb", Model),
    // A cut sheet's cutting paths (mitcad#2553).
    ("cut_sheet_cutting", Model),
    // Gear Drive's values and the drive a component is (mitcad#2608).
    ("gear_drive_values", Model),
    ("gear_drive", Model),
    // The design's form (mitcad#2691).
    ("form", Model),
    // The component libraries on this computer, read through the library
    // resolver, which never fetches (mitcad#2691).
    ("installed_libraries", Model),
    // Accessibility Analysis (mitcad#2638).
    ("accessibility_analysis", Model),
    // Thickness Analysis (mitcad#2639).
    ("thickness_analysis", Model),
    // A Midsurface's patches with their walls' thicknesses (mitcad#2643).
    ("midsurface_patches", Model),
    // The design's welds (mitcad#2644).
    ("welds", Model),
    // The work a CAM setup would have with the setup panel's fields
    // (mitcad#2762).
    ("cam_setup_work", Model),
    ("cam_height_of", Model),
    // A CAM operation's Auto Bottom before it is kept (mitcad#2792).
    ("cam_auto_bottom", Model),
    // Simulation studies (mitcad#1335): the results of this session; the
    // results folder read by path.
    ("simulation_studies", Model),
    ("simulation_check", Model),
    ("simulation_results", Model),
    ("simulation_cache", FileIo),
    ("simulation_field", Model),
    // A topology study's optimised shape (mitcad#3281).
    ("simulation_topology_shape", Model),
    // A linked circuit board's options (mitcad#2648).
    ("board_options", Model),
    // Turn Threading's panel (mitcad#2782).
    ("cam_thread_standard", Model),
    ("cam_turn_face", Model),
    // What a CAM operation's empty fields work out to (mitcad#2813).
    ("cam_operation_auto", Model),
    // The post Save as My Post starts from (mitcad#2838).
    ("cam_my_post_template", Model),
    // A post file read by its path, and a post's text.
    ("cam_my_post_read", FileIo),
    ("cam_my_post_export", Model),
    // Trace Image's preview (mitcad#2674).
    ("image_reference_trace", Model),
    // Machines and Tools…' tool tables (mitcad#2839): a library's machine
    // and a tool file read by their paths; the operations that use a
    // machine's tools, tools placed on a machine and its files' texts.
    ("cam_library_machine", FileIo),
    ("cam_tools_read", FileIo),
    ("cam_tool_uses", Model),
    ("cam_tool_libraries", FileIo),
    ("cam_cutting_data", FileIo),
    ("cam_item_uses", FileIo),
    ("cam_cutters", FileIo),
    ("cam_crib_changes", FileIo),
    ("cam_default_tools", FileIo),
    ("cam_crib_groups", FileIo),
    ("cam_design_tool_changes", FileIo),
    ("cam_cutting_calculate", Model),
    ("cam_timeline", Model),
    ("cam_setup_sheet", Model),
    ("cam_setup_sheet_labels", Model),
    ("cam_sanity_check", Model),
    ("cam_hole_plan", Model),
    ("cam_playback", Model),
    ("cam_tools_place", Model),
    ("cam_tools_export", Model),
    // Purchased items of a design (mitcad#2913).
    ("purchased_items", Model),
    // A Contour's outlines and their arrows (mitcad#3018).
    ("cam_contour_outlines", Model),
    // The loop of an edge for a contour's Select Chain (mitcad#3013).
    ("cam_edge_chain", Model),
    ("cam_edge_path", Model),
    // A Kerf Cuts feature's layout (mitcad/Mitcad#964).
    ("kerf_cuts", Model),
    // A sketch curve's ends in space, for Blend Curve's picks (mitcad#3116).
    ("sketch_curve_ends", Model),
    // The body under a point of a drawing's view and its hatching
    // (mitcad#3135, `drawing_hatches.rs`).
    ("drawing_hatch", Model),
    // The bodies placed near one placed body (mitcad#3114).
    ("surrounding_bodies", Model),
    // Shipped bend tables and a bend table's CSV text (mitcad#3122).
    ("sheet_bend_table", Model),
    // Check Geometry (mitcad#3113).
    ("check_geometry", Model),
    // Where Used of a parameter (mitcad#3112).
    ("parameter_uses", Model),
    // Show Mesh and a simulation study's report (mitcad#3352): the
    // session's results.
    ("simulation_mesh", Model),
    ("simulation_report", Model),
    // A thread size's undercut from the public tables (mitcad#3137).
    ("thread_undercut", Model),
    // A sheet's bend table in the bends' order (mitcad#3124).
    ("bend_table", Model),
    // The design's decimals of masses, areas and volumes (mitcad#3189).
    ("physical_decimals", Model),
    // The sheet a Contour Roll's profile would join (mitcad#3216).
    ("contour_roll_join", Model),
    // A mesh body's triangles by number or nearest a point (mitcad#3366).
    ("mesh_triangles", Model),
    // Every parameter's references with their model paths (mitcad#3255).
    ("parameter_locations", Model),
    // What a Material pick on a component or bodies would change
    // (mitcad#3365).
    ("material_targets", Model),
    // Terrain Volume of a point cloud's ground (mitcad#3363).
    ("terrain_volume", Model),
    // Property forms (mitcad#3247).
    ("property_forms", Model),
    ("property_form", Model),
    // Assembly projections (mitcad#3496): a design's, with the files they
    // are followed to, and their sources in an assembly.
    ("assembly_projections", FileIo),
    ("assembly_projection_sources", Model),
    // The Timeline features that insert, move or join picks (mitcad#3536).
    ("placement_features", Model),
    // What Save as Single Body would take and leave out (mitcad#3421).
    ("save_as_single_body", Model),
    // Drawing sheet items for the clipboard (mitcad#3651).
    ("copy_drawing_items", Model),
    // The linked designs' drawings and views to place (mitcad#3661), read
    // from their files.
    ("linked_drawing_views", FileIo),
    // Re-attach's proposed face for a reference a link read again left
    // broken (mitcad#3643).
    ("reattach_proposal", Model),
    // Update Link's preview reads the linked files (mitcad#3643).
    ("link_update_preview", FileIo),
    // The links whose file is not there, and a file to give one
    // (mitcad#7826): they look at the file system.
    ("missing_links", FileIo),
    ("link_path_check", FileIo),
    // The nests with their sheets' setups (mitcad#3362).
    ("cam_nests", Model),
    // The saved Positions of an assembly (mitcad#3395).
    ("assembly_positions", Model),
    // What Discard History would do (mitcad#3720).
    ("discard_history", Model),
    // Symmetry Check (mitcad#3867).
    ("symmetry_check", Model),
    // The rows offered for chosen parts of a design (mitcad#3958): reads
    // the design file.
    ("link_part_rows", FileIo),
    // A body's own timeline (mitcad#3834).
    ("body_timeline", Model),
    // Bodies copied for a paste into any design (mitcad#4094).
    ("copy_bodies", Model),
    // Components copied with their history (mitcad#8101).
    ("copy_components", Model),
    // Mount Component (mitcad#4345).
    ("build_mount_preview", Model),
    ("build_mount_holes", Model),
    ("build_mounts", Model),
    // A simulation study's glyphs in the view (mitcad#3881).
    ("simulation_glyphs", Model),
    // One body's analysis mesh checks (mitcad#3881).
    ("simulation_mesh_body", Model),
    // Thread libraries of one's own (mitcad#4520): their list files read.
    ("thread_library", FileIo),
    ("thread_library_import", FileIo),
    // A shaft mounted into a hole: its preview (mitcad#4605).
    ("build_mount_shaft_preview", Model),
    // A project's design policy in an open design (mitcad#4973).
    ("project_policy", Model),
    // A sheet's shaded views' paint order checked (mitcad#5141).
    ("drawing_shading_check", Model),
    // Optimize Design: the resources nothing uses (mitcad#5143).
    ("unused_resources", Model),
    // The window's movement level (mitcad#5279).
    ("movement_level", Model),
    // 2D drafting in a drawing's spaces (mitcad#4734).
    ("drafting_pick", Model),
    ("drafting_query", Model),
    // The drafting command line's commands and aliases (mitcad#4735).
    ("drafting_commands", Model),
    // Where a click at the pointer lands in a drawing's space (mitcad#4738).
    ("drafting_snap", Model),
    // Layers and the Properties palette of 2D drafting (mitcad#4743).
    ("drafting_layers", Model),
    ("drafting_properties", Model),
    // The drafting view's tiles by chunk token (mitcad#4737).
    ("drafting_view", Model),
    // The selection with its grips and highlight (mitcad#4739).
    ("drafting_selection", Model),
    // Text styles of 2D drafting (mitcad#4744).
    ("drafting_text_styles", Model),
    // A drawing's blocks (mitcad#4747).
    ("drafting_blocks", Model),
    // The drafting clipboard (mitcad#4750).
    ("drafting_copy", Model),
    // A drawing's annotation scales (mitcad#4901).
    ("drafting_scales", Model),
    // Where a drawing's shape fonts come from (mitcad#4903).
    ("drafting_fonts", Model),
    // A drawing's plot settings and page setups (mitcad#4749).
    ("drafting_plot_setup", Model),
    // A drawing's dimension styles and their variables (mitcad#5031).
    ("drafting_dim_styles", Model),
    // A drawing's constraints and their groups' standing (mitcad#4753).
    ("drafting_constraints", Model),
    // A drafting clip as the sketch's Paste preview draws it (mitcad#4754).
    ("drafting_clip_outline", Model),
    // A drawing's external references, whether their files are there, and
    // its dynamic blocks (mitcad#4755).
    ("drafting_xrefs", FileIo),
    ("drafting_dynamic_blocks", Model),
    // What a purge of a drawing would remove (mitcad#4757).
    ("drafting_purgeable", Model),
    // A drawing's image files and PDF pages, whether their files are there
    // (mitcad#5219).
    ("drafting_images", FileIo),
    // What converting a PDF underlay would make (mitcad#8119).
    ("drafting_pdf_conversion", Model),
    // A multiline text in the in-place editor's form and back (mitcad#5222).
    ("drafting_mtext_format", Model),
    ("drafting_mtext_codes", Model),
    // The file Open Reference opens (mitcad#5215).
    ("drafting_xref_file", FileIo),
    // A drawing's named views and active view (mitcad#5226).
    ("drafting_named_views", Model),
    // What the running drafting command's next step would do with the
    // pointer (mitcad#5542).
    ("drafting_preview", Model),
    // The scale and place of a window fitted into a frame, and a space's
    // extents (mitcad#5584).
    ("drafting_viewport_fit", Model),
    ("drafting_extents", Model),
    // Display States (mitcad#5530).
    ("display_states", Model),
    // Dependencies of a design object both ways and the impact of a change
    // (mitcad#5752).
    ("dependencies", Model),
    // The faces of a feature an appearance follows (mitcad#5754).
    ("feature_faces", Model),
    // A sketch's curves alone, for the Browser (mitcad#5714).
    ("sketch_curves", Model),
    // Where a drag of a joint's offset snaps flush (mitcad#5789).
    ("joint_offset_snaps", Model),
    // Whether two origins are threaded ends, and their Gap (mitcad#6756).
    ("joint_gap", Model),
    // The blocks Insert can take from a DXF, DWG or MitCad file
    // (mitcad#5810).
    ("drafting_file_blocks", FileIo),
    // A new drawing view's preview while it is placed (mitcad#5931).
    ("drawing_view_preview", Model),
    // The threads modelled as grooves in a body (mitcad#5749).
    ("recognize_threads", Model),
    // Design Instructions for AI assistants (mitcad#5776): MCP answers it
    // with what the user approved only.
    ("design_instructions", Model),
    // The Notebook (mitcad#8137).
    ("notebook", Model),
    ("notebook_page", Model),
    ("link_items", Model),
    ("notebook_search", Model),
    ("notebook_file", Model),
    ("notebook_pieces", Model),
    ("linked_notebook", FileIo),
    ("agent_instructions", Model),
    // Where a sketch lies, without its geometry (mitcad#5910).
    ("sketch_plane_def", Model),
    // A drawing's layers for Insert Sheet Parts (mitcad#5795): reads it.
    ("sheet_source_info", FileIo),
    // A drawing view's parametric sketch (mitcad#5811).
    ("drawing_sketch", Model),
    // A sheet's leaders and offsets between its views, and the point of a
    // model space view's drafting a click takes (mitcad#5816).
    ("drawing_links", Model),
    ("drafting_viewport_snap", Model),
    // An offset's distance shown and typed (mitcad#6174).
    ("drawing_link_distance", Model),
    // Mass property overrides (mitcad#5822).
    ("mass_overrides", Model),
    // The automatic centre mark at a point of a drawing's view
    // (mitcad#5933, `drawing_lines.rs`).
    ("drawing_center_mark", Model),
    // The rows of assembly constraints a refused change would move off
    // (mitcad#5818).
    ("constraint_question", Model),
    // What Quick Select's dialog offers for its choices (mitcad#5453).
    ("drafting_quick_select_choices", Model),
    // Mass property values checked while they are typed (mitcad#6172).
    ("check_mass_properties", Model),
    // Surface Type Analysis (mitcad#5960).
    ("surface_type_analysis", Model),
    // The Bill of Materials as one supplier's order list (mitcad#6166).
    ("order_list", Model),
    // My Part Numbers (mitcad#6168): read from the user's library folder.
    ("my_part_numbers", FileIo),
    // The body under a point of a drawing's view (mitcad#6258).
    ("drawing_body_at", Model),
    // The sizes of retaining ring grooves and keyways (mitcad#6397).
    ("shaft_groove_sizes", Model),
    // A print strength study's print values (mitcad#5986).
    ("simulation_print", Model),
    // The blades found on a propeller study's bodies (mitcad#6074).
    ("simulation_blade", Model),
    // The fan found on a fan study's bodies (mitcad#8138).
    ("simulation_fan", Model),
    // Airflow studies (mitcad#6076).
    ("simulation_airflow_estimate", Model),
    ("simulation_flow_lines", Model),
    ("simulation_vortices", Model),
    // Its pressure around a section, and a result along a path (mitcad#8145).
    ("simulation_section_curve", Model),
    ("simulation_path_curve", Model),
    ("simulation_element", Model),
    // Cooling studies (mitcad#6431).
    ("simulation_cooling_estimate", Model),
    // The impeller read off a pump study's bodies (mitcad#6075).
    ("simulation_impeller", Model),
    // The aircraft found on an aerodynamics study's bodies (mitcad#6073).
    ("simulation_surfaces", Model),
    // A test flight and the aircraft's own motions (mitcad#6077).
    ("simulation_flight", Model),
    ("simulation_flight_modes", Model),
    // A solved aircraft at any angle, speed and deflection (mitcad#6077).
    ("simulation_air_forces", Model),
    // Loudspeaker studies (mitcad#7998).
    ("loudspeaker_box", Model),
    ("loudspeaker_crossover", Model),
    ("loudspeaker_estimate", Model),
    ("loudspeaker_picture", Model),
    // Flow studies' parameters, kept results and ranges (mitcad#6123).
    ("simulation_parameters", Model),
    ("simulation_comparison", Model),
    ("simulation_range", Model),
    ("simulation_range_estimate", Model),
    // The elements a study's sizes give (mitcad#6149).
    ("simulation_mesh_estimate", Model),
    // Fatigue studies' S-N curves and load histories (mitcad#6150).
    ("simulation_fatigue_curve", Model),
    ("simulation_load_history", FileIo),
    // The Symbol Library (mitcad#6225); its import reads a file.
    ("symbols", Model),
    ("symbol_picture", Model),
    ("symbol_selection", Model),
    ("symbol_origin", Model),
    ("symbol_import", FileIo),
    // What a print appearance does on a body's faces (mitcad#6169).
    ("print_appearance", Model),
    // A drawing's sheet once Undo or Redo has run (mitcad#6420).
    ("drawing_sheet_after", Model),
    // An airfoil's profile fields (mitcad#6184).
    ("airfoil_profile", Model),
    // A rubber's constants, fitted or estimated (mitcad#6434).
    ("rubber_fit", Model),
    // The settings that go with bodies taken off a study (mitcad#7014).
    ("simulation_bodies_off", Model),
    // The drafted line, arc or circle a click on a model space view picks
    // (mitcad#6831).
    ("drafting_viewport_curve", Model),
    // A Bend Board feature's bends and hinges.
    ("bend_board", Model),
    // The boards a Bend Board bent and the shape each has.
    ("board_states", Model),
    // A sheet part between its flat pattern and its finished shape
    // (mitcad#6759).
    ("sheet_folding", Model),
    // A command panel's name field (mitcad#6699).
    ("default_feature_name", Model),
    // Sheet rules kept in libraries (mitcad#6984): their files read.
    ("sheet_rules_library", FileIo),
    ("sheet_rules_library_import", FileIo),
    // A wing's sections edited in a definition, and its numbers and lines
    // (mitcad#7196).
    ("wing_sections", Model),
    ("wing_info", Model),
    // A Wing Structure's ribs, spars and findings (mitcad#7196).
    ("wing_structure_info", Model),
    // Its parts for the workshop (mitcad#7785).
    ("wing_production", Model),
    // Two structures side by side (mitcad#7785).
    ("wing_structure_comparison", Model),
    // Interference over a motion: a position of it (mitcad#7238).
    ("motion_pose", Model),
    // Flow data of components (mitcad#7193).
    ("flow_data", Model),
    // A custom thread's calculated profile (mitcad#7288).
    ("thread_profile", Model),
    // A tolerance stack's gap (mitcad#7237).
    ("tolerance_stack", Model),
    // Whether components can be made by their Manufacturing Methods
    // (mitcad#7292); with a project's folder its tool libraries are read
    // (`query_class_with`).
    ("manufacturing_check", Model),
    // What a save writes besides the design (mitcad#7241).
    ("export_on_save", Model),
    // What deleting a selection of features takes and what of it stays
    // (mitcad#7409).
    ("delete_plan", Model),
    // Several things deleted at once, and the Build operations (mitcad#7845).
    ("delete_set_plan", Model),
    ("build_operations", Model),
    // A 3D sketch's loops out of its sketch plane (mitcad#7383).
    ("spatial_profiles", Model),
    // A propeller's blade and stations (mitcad#7254).
    ("propeller_blade", Model),
    // A fan, and the values one begins with (mitcad#8138).
    ("fan", Model),
    ("fan_start", Model),
    // The design's plates, and saw plans.
    ("detect_sheet_parts", Model),
    ("saw_plan", Model),
    ("saw_plan_parts", Model),
    // Steel frames: the plates, the welds a frame would get, a coped end
    // unrolled (mitcad#7286).
    ("build_frame_plates", Model),
    ("build_frame_welds", Model),
    ("cope_template", Model),
    // Loudspeaker drivers' data of components (mitcad#7998).
    ("driver_data", Model),
    // A driver's file by its path.
    ("driver_file", FileIo),
    // Ends of profiles trimmed to a face (mitcad#8196).
    ("build_trims", Model),
];

fn class_in(table: &[(&str, ApiClass)], name: &str) -> Option<ApiClass> {
    table
        .iter()
        .find(|(entry, _)| *entry == name)
        .map(|(_, class)| *class)
}

/// The class of a command (its `cmd`), or None for a name the API lacks.
pub fn command_class(name: &str) -> Option<ApiClass> {
    class_in(COMMANDS, name)
}

/// The maps of an appearance texture besides its base colour image.
const TEXTURE_MAPS: [&str; 5] = [
    "normal",
    "roughness",
    "metalness",
    "occlusion",
    "displacement",
];

/// The first file path a texture of a command would be read from: an
/// image (the base colour's or a map's) that is neither embedded (`data`)
/// nor kept from the design (`"embedded": true`). A texture that is null
/// or left out reads nothing.
fn texture_path(texture: Option<&serde_json::Value>) -> Option<String> {
    let texture = texture?.as_object()?;
    let reads = |slot: &serde_json::Map<String, serde_json::Value>| {
        slot.get("data").is_none_or(serde_json::Value::is_null)
            && slot.get("embedded").and_then(serde_json::Value::as_bool) != Some(true)
    };
    let path_of = |slot: &serde_json::Map<String, serde_json::Value>| {
        slot.get("path")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    // A set without a base colour image (mitcad#4093) has no path of its
    // own: its maps' are read.
    if reads(texture) && !path_of(texture).is_empty() {
        return Some(path_of(texture));
    }
    TEXTURE_MAPS
        .iter()
        .filter_map(|map| texture.get(*map)?.as_object())
        .find(|slot| reads(slot))
        .map(path_of)
}

/// The font file an operation's fields choose for a V-Carve's typed text
/// (mitcad#6177): the path given as text. The record of a file whose letters
/// the design keeps (an object) reads nothing.
fn typed_text_font(fields: Option<&serde_json::Value>) -> Option<String> {
    fields?.get("inputs")?.as_array()?.iter().find_map(|input| {
        input
            .pointer("/text/font_file")?
            .as_str()
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
    })
}

/// The file a call would read, when its class depends on it (mitcad#383):
/// the texture path of `create_appearance` and `edit_appearance` (an image
/// not embedded), the `environment.image` path of `set_render_settings`,
/// and sketch font files, including those inside feature definitions, and
/// a font file chosen for a V-Carve's typed text (mitcad#6177).
/// None for every other call, and for these when they name no file.
pub fn file_path_read(request: &serde_json::Value) -> Option<String> {
    match request.get("cmd")?.as_str()? {
        "create_appearance" | "edit_appearance" => texture_path(request.get("texture")),
        "set_render_settings" => request
            .pointer("/environment/image")?
            .as_str()
            .map(str::to_owned),
        "add_feature" | "edit_feature" => feature_file_path(request.get("def")?),
        "sketch.add_text" | "sketch.edit_text" => request
            .get("font_file")?
            .as_str()
            .filter(|path| !path.is_empty())
            .map(str::to_owned),
        "cam_operation_add" => typed_text_font(request.get("operation")),
        "cam_operation_edit" => typed_text_font(request.get("changes")),
        // An image reference's image read from its path (mitcad#782).
        "insert_image_reference" | "edit_image_reference" => {
            request.get("path")?.as_str().map(str::to_owned)
        }
        // A point cloud's file read from its path (mitcad#2240).
        "insert_point_cloud" => request.get("path")?.as_str().map(str::to_owned),
        // A point file read for Insert Points (mitcad#2232); its text
        // reads nothing.
        "sketch.import_points" => request.get("path")?.as_str().map(str::to_owned),
        // A decal's image read from its path (mitcad#2244).
        "insert_decal" | "edit_decal" => request.get("path")?.as_str().map(str::to_owned),
        _ => None,
    }
}

/// The class of a command with its fields: a BUILD command that places a
/// part from a source the design has (`part.source`) reads no library and
/// is the model's own (mitcad#375); `create_appearance`, `edit_appearance`
/// and `set_render_settings` are the model's own unless the call names a
/// file to read ([`file_path_read`], mitcad#383); others as
/// [`command_class`].
pub fn command_class_with(request: &serde_json::Value) -> Option<ApiClass> {
    let name = request.get("cmd")?.as_str()?;
    // The drafting command line given the design's folder lets the
    // external reference commands read drawing files (mitcad#4755).
    if name == "drafting_command_line" && request.get("base").is_some_and(|b| !b.is_null()) {
        return Some(FileIo);
    }
    // A layer state's import reads another drawing file (mitcad#5224).
    if name == "drafting_layer_state"
        && request.get("operation").and_then(serde_json::Value::as_str) == Some("import")
    {
        return Some(FileIo);
    }
    // An external reference edited in place (mitcad#5215): opened with the
    // design's folder its file is read; Save (the default) writes it.
    if name == "drafting_edit_xref" && request.get("base").is_some_and(|b| !b.is_null()) {
        return Some(FileIo);
    }
    if name == "drafting_close_xref_edit"
        && request.get("save").and_then(serde_json::Value::as_bool) != Some(false)
    {
        return Some(FileIo);
    }
    // A block inserted from a DXF, DWG or MitCad file reads it
    // (mitcad#5810).
    if name == "drafting_insert_block" && request.get("file").is_some_and(|f| !f.is_null()) {
        return Some(FileIo);
    }
    // A thread or a tapped hole that chooses a library size reads the
    // thread libraries' list files (mitcad#4520).
    if matches!(name, "add_feature" | "edit_feature")
        && (request.pointer("/def/custom/library_size").is_some()
            || request.pointer("/def/thread/custom/library_size").is_some())
    {
        return Some(FileIo);
    }
    // Sheet rules chosen from a library, for a sheet or as rules of their
    // own, read the libraries' files (mitcad#6984).
    if names_library_rules(request) {
        return Some(FileIo);
    }
    if matches!(
        name,
        "create_appearance"
            | "edit_appearance"
            | "set_render_settings"
            | "add_feature"
            | "edit_feature"
            | "sketch.add_text"
            | "sketch.edit_text"
            | "insert_image_reference"
            | "edit_image_reference"
            | "insert_point_cloud"
            | "sketch.import_points"
            | "insert_decal"
            | "edit_decal"
            | "cam_operation_add"
            | "cam_operation_edit"
    ) {
        return Some(if file_path_read(request).is_some() {
            FileIo
        } else {
            Model
        });
    }
    // From a source of the design, or a library installed on this
    // computer, never fetched (mitcad#7465).
    if matches!(name, "build_place" | "build_connect" | "build_panel")
        && (request
            .pointer("/part/source")
            .is_some_and(serde_json::Value::is_string)
            || installed_build_part(request))
    {
        return Some(Model);
    }
    // A library's connection (mitcad#7472) is read from the libraries on
    // this computer, never fetched; taking one away reads none.
    if name == "build_connect"
        && request.get("part").is_none()
        && (request
            .get("connection")
            .is_some_and(serde_json::Value::is_object)
            || request.get("disconnect") == Some(&serde_json::Value::Bool(true)))
    {
        return Some(Model);
    }
    // A profile whose section is a sketch's region of the design reads no
    // library (mitcad#5762, mitcad#7286); a spacing set's fastener does.
    if name == "build_place"
        && request
            .pointer("/part/section")
            .is_some_and(serde_json::Value::is_object)
        && !request
            .pointer("/part/library")
            .is_some_and(serde_json::Value::is_string)
        && !request
            .pointer("/spacing/fastener")
            .is_some_and(serde_json::Value::is_object)
    {
        return Some(Model);
    }
    // Joinery cuts the design's members and reads no library (mitcad#478).
    if name == "build_connect"
        && request
            .get("joint")
            .is_some_and(serde_json::Value::is_object)
    {
        return Some(Model);
    }
    // A timber frame laid out again drives its fasteners from a library
    // (mitcad#479).
    if name == "build_edit"
        && request
            .get("frame")
            .is_some_and(serde_json::Value::is_object)
    {
        return Some(Remote);
    }
    // A connector's fasteners put in again are read from its library, as
    // the design's sources went with the last of them (mitcad#6316).
    if name == "build_edit"
        && request
            .get("fasteners")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
    {
        return Some(Remote);
    }
    // Fasteners swapped for a source of the design read no library; a set
    // laid out again with its fasteners does (mitcad#497). An installed
    // library's fastener is read from this computer (mitcad#7465).
    if name == "build_swap_fasteners"
        && (request
            .pointer("/part/source")
            .is_some_and(serde_json::Value::is_string)
            || installed_build_part(request))
    {
        return Some(Model);
    }
    if name == "build_edit"
        && request
            .pointer("/spacing/fastener")
            .is_some_and(serde_json::Value::is_object)
    {
        return Some(Remote);
    }
    // A material or print profile named in a library is read from or
    // written to its folder (mitcad#655).
    if matches!(
        name,
        "create_material"
            | "edit_material"
            | "delete_material"
            | "merge_materials"
            | "import_materials"
            | "create_dataset_materials"
            | "set_component_material"
            | "set_body_material"
            | "create_print_profile"
            | "edit_print_profile"
            | "delete_print_profile"
            | "set_property"
    ) && (request
        .get("library")
        .is_some_and(serde_json::Value::is_string)
        || request
            .get("based_on")
            .is_some_and(serde_json::Value::is_object))
    {
        return Some(FileIo);
    }
    // A Flex item's type taken from a named library is read from its
    // folder; a built-in type (no `library`) is the model's own
    // (mitcad#1713).
    if name == "flex.set_item"
        && request
            .get("library")
            .is_some_and(serde_json::Value::is_string)
    {
        return Some(FileIo);
    }
    // Replace Component with another component of the design reads no
    // file (mitcad#2640); with an installed library's component it reads
    // only this computer's libraries, as `insert_component`
    // (mitcad#7465). A design file, by its path, stays file IO.
    if name == "replace_component" {
        let given = |field: &str| request.get(field).is_some_and(|v| !v.is_null());
        return Some(if given("path") || (given("library") && given("base")) {
            FileIo
        } else {
            Model
        });
    }
    // A solve that reads and writes a results folder or writes a VTK file
    // (mitcad#1335).
    if name == "solve_simulation_study"
        && (request.get("cache").is_some() || request.get("vtk").is_some())
    {
        return Some(FileIo);
    }
    // So does a parameter's range with a results folder (mitcad#6123).
    if name == "solve_simulation_range" && request.get("cache").is_some() {
        return Some(FileIo);
    }
    // An installed library's component inserted (mitcad#2691): the
    // library resolver reads only the libraries on this computer and never
    // fetches; a design file stays file IO.
    if name == "insert_component" && installed_library_form(request) {
        return Some(Model);
    }
    // A plot style table made, edited or taken out of a drawing is the
    // model's own; loaded from a file (path) or written to one (save) it
    // is file IO (mitcad#5225).
    if name == "drafting_plot_style_table" {
        let file = |key: &str| request.get(key).is_some_and(|v| !v.is_null());
        return Some(if file("path") || file("save") {
            FileIo
        } else {
            Model
        });
    }
    command_class(name)
}

/// The fields of `insert_component` and `mount_preview` that name or read
/// a design file instead of a library's component.
const FILE_FIELDS: [&str; 4] = ["path", "base", "copy_into_project", "parts"];

/// Whether a call reads a library's component and no design file
/// (mitcad#2691): `library` is an object, and no field of
/// [`FILE_FIELDS`] is given (null and false give none).
fn installed_library_form(request: &serde_json::Value) -> bool {
    request
        .get("library")
        .is_some_and(serde_json::Value::is_object)
        && FILE_FIELDS.iter().all(|field| {
            request
                .get(*field)
                .is_none_or(|value| value.is_null() || value.as_bool() == Some(false))
        })
}

/// The commands that make a Build part of `part`, a library's component or
/// a source of the design (mitcad#7465); the query `build_preview` takes it
/// as they do.
const BUILD_PART_COMMANDS: [&str; 5] = [
    "build_place",
    "build_connect",
    "build_panel",
    "build_edit",
    "build_swap_fasteners",
];

/// Whether a Build command's `part` is a library's component by the
/// library's id (mitcad#7465): read by the library resolver from this
/// computer, no design file.
fn installed_build_part(request: &serde_json::Value) -> bool {
    request
        .get("part")
        .and_then(serde_json::Value::as_object)
        .is_some_and(|part| {
            ["library", "component"]
                .iter()
                .all(|field| part.get(*field).is_some_and(serde_json::Value::is_string))
                && ["source", "section", "path"]
                    .iter()
                    .all(|field| part.get(*field).is_none_or(serde_json::Value::is_null))
        })
}

/// Whether a definition takes sheet rules from a library (mitcad#6984), as
/// rules of their own or as a sheet's.
fn names_library_rules(request: &serde_json::Value) -> bool {
    request.pointer("/def/library_rules").is_some()
        || request.pointer("/def/rules/library_rules").is_some()
}

/// The class of a query with its fields: `mount_preview` of a library's
/// component reads no design file and is the model's own (mitcad#2691);
/// `default_feature_name` of library sheet rules reads their files
/// (mitcad#7174), `manufacturing_check` with `project` its tool libraries;
/// others as [`query_class`].
pub fn query_class_with(request: &serde_json::Value) -> Option<ApiClass> {
    let name = request.get("query")?.as_str()?;
    if name == "mount_preview" && installed_library_form(request) {
        return Some(Model);
    }
    // `thread_sizes` with the libraries' sizes reads their list files
    // (mitcad#4520).
    if name == "thread_sizes"
        && request.get("library").and_then(serde_json::Value::as_bool) == Some(true)
    {
        return Some(FileIo);
    }
    // An operation's fields that choose a font file for a typed text
    // (mitcad#6177): the letters are read from it.
    if ["changes", "operation"]
        .iter()
        .any(|field| typed_text_font(request.get(*field)).is_some())
    {
        return Some(FileIo);
    }
    // The name a copy of a library's sheet rules gets is read from the
    // library's files (mitcad#7174), as the command that adds it reads them.
    if name == "default_feature_name" && names_library_rules(request) {
        return Some(FileIo);
    }
    // `simulation_results` with a results folder reads its files
    // (mitcad#5924).
    if name == "simulation_results" && request.get("cache").is_some() {
        return Some(FileIo);
    }
    // A Manufacturing Check with a project's folder reads the tool libraries
    // there (mitcad#7292).
    if name == "manufacturing_check" && request.get("project").is_some_and(|p| !p.is_null()) {
        return Some(FileIo);
    }
    query_class(name)
}

/// The connection a `build_connect` or `build_place` reads from its library
/// (mitcad#7472), as [`library_read`] gives a part's.
fn connection_read(request: &serde_json::Value) -> Option<mitcad_model::LibraryRequest> {
    let command = request.get("cmd").and_then(serde_json::Value::as_str)?;
    if !matches!(command, "build_connect" | "build_place") {
        return None;
    }
    let connection = request.get("connection")?;
    let text = |field: &str| connection.get(field)?.as_str().map(str::to_owned);
    Some(mitcad_model::LibraryRequest {
        library: text("library")?,
        url: text("url").unwrap_or_default(),
        rev: text("rev").unwrap_or_default(),
        component: text("id")?,
    })
}

/// The library part a call's model form reads through the library
/// resolver (mitcad#2691): `insert_component`, `replace_component` and the
/// queries `mount_preview`, `configure` and `form` with `library`
/// (`{"id", "url", "rev", "component"}`), and the Build commands and
/// `build_preview` with a `part` of a library (`{"library", "url", "rev",
/// "component"}`, mitcad#7465); None for every other call and for a
/// library without its id and component, which the API refuses itself.
pub fn library_read(request: &serde_json::Value) -> Option<mitcad_model::LibraryRequest> {
    let command = request.get("cmd").and_then(serde_json::Value::as_str);
    let query = request.get("query").and_then(serde_json::Value::as_str);
    if command.is_some_and(|name| BUILD_PART_COMMANDS.contains(&name))
        || query == Some("build_preview")
    {
        if !installed_build_part(request) {
            return None;
        }
        let part = request.get("part")?;
        let text = |field: &str| {
            part.get(field)
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        };
        return Some(mitcad_model::LibraryRequest {
            library: text("library")?,
            url: text("url").unwrap_or_default(),
            rev: text("rev").unwrap_or_default(),
            component: text("component")?,
        });
    }
    let reads = matches!(command, Some("insert_component" | "replace_component"))
        || matches!(query, Some("mount_preview" | "configure" | "form"));
    if !reads {
        return connection_read(request);
    }
    let library = request.get("library")?.as_object()?;
    let text = |field: &str| {
        library
            .get(field)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    };
    Some(mitcad_model::LibraryRequest {
        library: text("id")?,
        url: text("url").unwrap_or_default(),
        rev: text("rev").unwrap_or_default(),
        component: text("component")?,
    })
}

/// The library a call's model form reads ([`library_read`]) when it is not
/// installed on this computer (mitcad#2691): its id, with the version
/// asked for. None when the call reads no library or `resolver` has it at
/// that version. The resolver reads only the libraries on this computer;
/// an external client cannot fetch or install one, so it is refused with
/// this instead of the resolver's own words.
pub fn uninstalled_library(
    resolver: Option<&dyn mitcad_model::LinkResolver>,
    request: &serde_json::Value,
) -> Option<String> {
    let wanted = library_read(request)?;
    if resolver.is_some_and(|resolver| resolver.installed(&wanted)) {
        return None;
    }
    Some(if wanted.rev.trim().is_empty() {
        wanted.library
    } else {
        format!("{} {}", wanted.library, wanted.rev.trim())
    })
}

/// What getting the library a call reads takes, for MCP's refusal of one
/// that is not installed ([`uninstalled_library`], mitcad#6093): the
/// subscription in words when it is a subscriber library, as the versions
/// on this computer were got with, else as a part of `document` under the
/// Part Library Licence says; None for any other library.
pub fn subscription_needed<K: mitcad_model::kernel::Kernel>(
    resolver: Option<&dyn mitcad_model::LinkResolver>,
    document: Option<&mitcad_model::Document<K>>,
    request: &serde_json::Value,
) -> Option<&'static str> {
    let wanted = library_read(request)?;
    match resolver
        .and_then(|resolver| resolver.library_subscription(&wanted))
        .as_deref()
    {
        Some("pro") => return Some("a MitCad Pro or Enterprise subscription"),
        Some("enterprise") => return Some("a MitCad Enterprise subscription"),
        _ => {}
    }
    // The parts inserted and the sources Build parts are made of.
    let state = document?.state();
    state
        .assembly
        .components
        .iter()
        .filter_map(|component| component.library.as_ref())
        .chain(state.library_sources.iter().map(|source| &source.library))
        .any(|library| {
            library.library == wanted.library
                && mitcad_model::library::is_part_library_license(&library.license)
        })
        .then_some("a MitCad subscription")
}

/// The class of a query (its `query`), or None for a name the API lacks.
pub fn query_class(name: &str) -> Option<ApiClass> {
    class_in(QUERIES, name)
}

/// The default class of a feature type. Sketch text may read a font file:
/// callers accepting definitions must also check [`feature_class_with`].
/// Base B-reps are embedded; geometric paths and occurrence links name
/// document geometry, not filesystem paths. External components are
/// refreshed only by separately classified file/remote commands.
pub fn feature_class(_type_name: &str) -> ApiClass {
    Model
}

/// A file path in a feature definition that its evaluation may read.
/// Font-file metadata is refused even with stored outlines: a later text
/// edit can invalidate those outlines and read the file again.
pub fn feature_file_path(definition: &serde_json::Value) -> Option<String> {
    if definition.get("type")?.as_str()? != "sketch" {
        return None;
    }
    definition
        .get("texts")?
        .as_array()?
        .iter()
        .find_map(|text| {
            text.get("font_file")?
                .as_object()?
                .get("path")?
                .as_str()
                .map(str::to_owned)
        })
}

/// The class of a feature with its fields, including sketch font files.
pub fn feature_class_with(definition: &serde_json::Value) -> ApiClass {
    if feature_file_path(definition).is_some() {
        FileIo
    } else {
        feature_class(
            definition
                .get("type")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default(),
        )
    }
}

/// The same audit on an already parsed feature, without evaluating it.
pub fn feature_class_of<P>(definition: &mitcad_model::features::FeatureDef<P>) -> ApiClass {
    if let mitcad_model::features::FeatureDef::Sketch(sketch) = definition
        && sketch.texts.iter().any(|text| text.font_file.is_some())
    {
        FileIo
    } else {
        feature_class(definition.type_name())
    }
}

/// Includes implicit font-file reads from a text already in a live
/// document. Changing its string or style can invalidate stored outlines,
/// even when the command does not repeat the font path.
pub fn command_class_in<K: mitcad_model::kernel::Kernel>(
    document: &mitcad_model::Document<K>,
    request: &serde_json::Value,
) -> Option<ApiClass> {
    let class = command_class_with(request)?;
    if class != Model {
        return Some(class);
    }
    let unstored_font = |definition: &mitcad_model::features::FeatureDef| {
        if let mitcad_model::features::FeatureDef::Sketch(sketch) = definition {
            sketch.texts.iter().any(|text| {
                text.font_file.is_some() && !text.glyphs.as_ref().is_some_and(|g| g.fit(text))
            })
        } else {
            false
        }
    };
    if matches!(request["cmd"].as_str(), Some("undo" | "redo"))
        && document
            .history_state(request["cmd"] == "undo")
            .is_some_and(|state| {
                state
                    .features
                    .iter()
                    .any(|feature| unstored_font(&feature.def))
            })
    {
        return Some(FileIo);
    }
    for feature in document.features() {
        let mitcad_model::features::FeatureDef::Sketch(sketch) = &feature.def else {
            continue;
        };
        for text in &sketch.texts {
            if text.font_file.is_none() {
                continue;
            }
            if !text.glyphs.as_ref().is_some_and(|g| g.fit(text)) {
                return Some(FileIo);
            }
            let target = request["sketch"].as_str();
            if request["cmd"] != "sketch.edit_text"
                || (target != Some(feature.uid.to_string().as_str())
                    && target != Some(feature.name.as_str()))
                || request["id"].as_str() != Some(format!("t{}", text.id.0).as_str())
            {
                continue;
            }
            // The ordinary edit leaves the file for an explicitly chosen
            // different family, or for font_file: "".
            if request["font_file"] == ""
                || request["font"]
                    .as_str()
                    .is_some_and(|font| font != text.font)
            {
                continue;
            }
            let mut edited = text.clone();
            if let Some(value) = request["text"].as_str() {
                edited.text = value.to_owned();
            }
            if let Some(value) = request["bold"].as_bool() {
                edited.bold = value;
            }
            if let Some(value) = request["italic"].as_bool() {
                edited.italic = value;
            }
            if !edited.glyphs.as_ref().is_some_and(|g| g.fit(&edited)) {
                return Some(FileIo);
            }
        }
    }
    Some(Model)
}

/// Whether an external client may run a command: one of the model's own
/// (`add_feature` and `edit_feature` of any feature, `feature_class`).
pub fn external_command_allowed(name: &str) -> bool {
    command_class(name) == Some(Model)
}

/// Whether an external client may run a query (not `cache` with `disk`,
/// which the caller checks).
pub fn external_query_allowed(name: &str) -> bool {
    query_class(name) == Some(Model)
}

/// The commands of another class that are the model's own in some form
/// ([`command_class_with`]: without a file or a library to read).
const MODEL_FORMS: &[&str] = &[
    "create_appearance",
    "edit_appearance",
    "set_render_settings",
    "build_place",
    "build_connect",
    "build_panel",
    "build_swap_fasteners",
    // With the points' text, not a path (mitcad#2232).
    "sketch.import_points",
    // An installed library's component, not a design file (mitcad#2691).
    "insert_component",
    // A plot style table made, edited or taken out (mitcad#5225).
    "drafting_plot_style_table",
    // With another component of the design or an installed library's, not a
    // design file (mitcad#7465).
    "replace_component",
];

/// The queries of another class that are the model's own in some form
/// ([`query_class_with`]: without a design file to read, mitcad#2691).
const QUERY_MODEL_FORMS: &[&str] = &["mount_preview"];

/// The commands an external client may run, in some form (mitcad#714:
/// what MCP lists and names in its errors), in the order of the table;
/// without those of the unfinished features the program hides.
pub fn external_commands() -> Vec<&'static str> {
    COMMANDS
        .iter()
        .filter(|(name, _)| !mitcad_model::unfinished::api_command_hidden(name))
        .filter(|(name, class)| *class == Model || MODEL_FORMS.contains(name))
        .map(|(name, _)| *name)
        .collect()
}

/// The queries an external client may run, in some form (mitcad#714), in
/// the order of the table; without those of the unfinished features the
/// program hides.
pub fn external_queries() -> Vec<&'static str> {
    QUERIES
        .iter()
        .filter(|(name, _)| !mitcad_model::unfinished::api_query_hidden(name))
        .filter(|(name, class)| *class == Model || QUERY_MODEL_FORMS.contains(name))
        .map(|(name, _)| *name)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::json;

    use super::ApiClass::{FileIo, Internal, Model, Remote};
    use super::*;
    use crate::prelude::{DispatchOps, DocumentApi};
    use mitcad_model::Document;
    use mitcad_model::testing::MockKernel;

    /// Every command the API runs, by name: the document's own and those
    /// of every family the dispatch sends commands to (mitcad#585).
    fn commands() -> BTreeSet<String> {
        let mut names: BTreeSet<String> = crate::Command::NAMES
            .iter()
            .map(|name| (*name).to_owned())
            .collect();
        for family in Document::<MockKernel>::command_families() {
            names.extend(family.names.iter().map(|name| (*name).to_owned()));
        }
        names
    }

    fn queries() -> BTreeSet<String> {
        crate::Query::NAMES
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    }

    #[test]
    fn every_command_has_a_class() {
        let commands = commands();
        let missing: Vec<&String> = commands
            .iter()
            .filter(|name| command_class(name).is_none())
            .collect();
        assert!(
            missing.is_empty(),
            "commands without a class in api/classes.rs: {missing:?}"
        );
        assert!(commands.contains("sketch.clean_up_stale_projections"));
    }

    #[test]
    fn every_query_has_a_class() {
        let queries = queries();
        let missing: Vec<&String> = queries
            .iter()
            .filter(|name| query_class(name).is_none())
            .collect();
        assert!(
            missing.is_empty(),
            "queries without a class in api/classes.rs: {missing:?}"
        );
        assert!(queries.contains("sketch"));
    }

    #[test]
    fn every_class_is_of_a_command_or_query_the_api_has() {
        // A renamed or removed command leaves no stale entry behind.
        let commands = commands();
        let queries = queries();
        for (name, _) in COMMANDS {
            assert!(
                commands.contains(*name),
                "{name} is classified but no command"
            );
        }
        for (name, _) in QUERIES {
            assert!(queries.contains(*name), "{name} is classified but no query");
        }
        let unique: BTreeSet<&str> = COMMANDS.iter().map(|(name, _)| *name).collect();
        assert_eq!(unique.len(), COMMANDS.len(), "a command classified twice");
        let unique: BTreeSet<&str> = QUERIES.iter().map(|(name, _)| *name).collect();
        assert_eq!(unique.len(), QUERIES.len(), "a query classified twice");
        assert_eq!(command_class("no_such_command"), None);
        assert_eq!(query_class("no_such_query"), None);
    }

    fn class_of(request: serde_json::Value) -> Option<ApiClass> {
        command_class_with(&request)
    }

    #[test]
    fn appearance_calls_that_read_a_file_stay_file_io() {
        // A texture by path, also with a null `data`.
        for request in [
            json!({"cmd": "create_appearance", "texture": {"path": "/etc/x.png"}}),
            json!({"cmd": "edit_appearance", "id": "a",
                "texture": {"path": "/etc/x.png", "data": null}}),
            json!({"cmd": "edit_appearance", "id": "a",
                "texture": {"path": "/etc/x.png", "embedded": false}}),
        ] {
            assert_eq!(class_of(request.clone()), Some(FileIo), "{request}");
            assert_eq!(file_path_read(&request).as_deref(), Some("/etc/x.png"));
        }
        // A map by path beside an embedded base colour.
        let request = json!({"cmd": "create_appearance", "texture": {
            "path": "oak.png", "data": "iVBORw0K",
            "normal": {"path": "/etc/n.png"}}});
        assert_eq!(class_of(request.clone()), Some(FileIo));
        assert_eq!(file_path_read(&request).as_deref(), Some("/etc/n.png"));
        // Without a file they are the model's own, which agents may run
        // (mitcad#383): parameters alone, and embedded images.
        for request in [
            json!({"cmd": "create_appearance", "id": "led_red", "emission": 5}),
            json!({"cmd": "edit_appearance", "id": "a", "texture": {
                "path": "oak.png", "data": "iVBORw0K",
                "normal": {"path": "n.png", "embedded": true}}}),
        ] {
            assert_eq!(class_of(request.clone()), Some(Model), "{request}");
        }
    }

    #[test]
    fn render_settings_are_the_models_own_unless_they_name_an_image() {
        for request in [
            json!({"cmd": "set_render_settings", "environment": {"preset": "outdoor"}}),
            json!({"cmd": "set_render_settings", "output": {"width": 800}}),
            // null: the field's default, no file.
            json!({"cmd": "set_render_settings", "environment": {"image": null}}),
        ] {
            assert_eq!(class_of(request.clone()), Some(Model), "{request}");
        }
        let request = json!({"cmd": "set_render_settings",
            "environment": {"preset": "image", "image": "/env/sky.hdr"}});
        assert_eq!(class_of(request.clone()), Some(FileIo));
        assert_eq!(file_path_read(&request).as_deref(), Some("/env/sky.hdr"));
    }

    #[test]
    fn materials_and_profiles_in_a_library_are_file_io() {
        for request in [
            json!({"cmd": "edit_material", "id": "acme/petg", "library": "user", "density": 1.3}),
            json!({"cmd": "set_body_material", "uid": "F2.b0", "material": "petg",
                   "library": "base"}),
            json!({"cmd": "create_print_profile",
                   "based_on": {"library": "base", "id": "draft"}}),
            json!({"cmd": "set_property", "owner": "C0", "set": "Print Process",
                   "key": "profile", "value": "draft", "library": "user"}),
        ] {
            assert_eq!(class_of(request.clone()), Some(FileIo), "{request}");
        }
        for request in [
            json!({"cmd": "edit_material", "id": "custom1", "density": 1.3}),
            json!({"cmd": "create_print_profile", "based_on": "draft"}),
        ] {
            assert_eq!(class_of(request.clone()), Some(Model), "{request}");
        }
    }

    /// Insert Points (mitcad#2232): a file read is file IO, the points'
    /// text the model's own; the info query reads a file.
    #[test]
    fn a_point_file_read_is_file_io_and_its_text_is_not() {
        let file =
            json!({"cmd": "sketch.import_points", "sketch": "F1", "path": "/data/naca2412.dat"});
        assert_eq!(class_of(file.clone()), Some(FileIo));
        assert_eq!(file_path_read(&file).as_deref(), Some("/data/naca2412.dat"));
        let text = json!({"cmd": "sketch.import_points", "sketch": "F1", "text": "0 0\n1 1"});
        assert_eq!(class_of(text), Some(Model));
        assert_eq!(query_class("points_info"), Some(FileIo));
        assert!(external_commands().contains(&"sketch.import_points"));
    }

    #[test]
    fn a_flex_type_of_a_named_library_is_file_io() {
        let built_in = json!({"cmd": "flex.set_item", "flex": "F2", "type": "hose-10"});
        assert_eq!(class_of(built_in), Some(Model));
        let own = json!({"cmd": "flex.set_item", "flex": "F2", "type": "shop-hose",
                         "library": "user"});
        assert_eq!(class_of(own), Some(FileIo));
        assert_eq!(command_class("flex.save_type"), Some(FileIo));
        assert_eq!(query_class("flex_types"), Some(FileIo));
    }

    #[test]
    fn sketch_definitions_with_font_files_are_file_io() {
        let mut definition = json!({"type": "sketch", "texts": [{
            "id": "t1", "text": "A", "at": [0, 0], "height": 10,
            "font_file": {"path": "outside/font.ttf", "index": 0, "licence": ""}
        }]});
        for stored in [false, true] {
            if stored {
                definition["texts"][0]["glyphs"] = json!({
                    "text": "A", "font": "", "glyphs": [{}]});
            }
            assert_eq!(feature_class_with(&definition), FileIo);
            for command in ["add_feature", "edit_feature"] {
                let request = json!({"cmd": command, "def": definition});
                assert_eq!(command_class_with(&request), Some(FileIo));
                assert_eq!(
                    file_path_read(&request).as_deref(),
                    Some("outside/font.ttf")
                );
            }
        }
        definition["texts"][0]
            .as_object_mut()
            .unwrap()
            .remove("font_file");
        assert_eq!(feature_class_with(&definition), Model);
    }

    #[test]
    fn a_font_file_chosen_for_a_typed_text_is_file_io() {
        let fields = |file: serde_json::Value| {
            json!({"inputs": [{"kind": "stock"}, {"kind": "text", "at": {"point": [0, 0, 0]},
                   "text": {"words": "A", "height": 10, "font_file": file}}]})
        };
        let add = |file| json!({"cmd": "cam_operation_add", "setup": 1, "operation": fields(file)});
        let edit =
            |file| json!({"cmd": "cam_operation_edit", "operation": 1, "changes": fields(file)});
        let auto = |file| {
            json!({"query": "cam_operation_auto", "setup": 1, "operation": 1,
                   "changes": fields(file)})
        };
        let bottom =
            |file| json!({"query": "cam_auto_bottom", "setup": 1, "operation": fields(file)});
        let path = json!("outside/font.ttf");
        for request in [add(path.clone()), edit(path.clone())] {
            assert_eq!(command_class_with(&request), Some(FileIo), "{request}");
            assert_eq!(
                file_path_read(&request).as_deref(),
                Some("outside/font.ttf")
            );
        }
        for request in [auto(path.clone()), bottom(path)] {
            assert_eq!(query_class_with(&request), Some(FileIo), "{request}");
        }
        // The record of a file whose letters the design keeps, or none.
        for file in [json!({"path": "outside/font.ttf"}), json!(""), json!(null)] {
            assert_eq!(command_class_with(&add(file.clone())), Some(Model));
            assert_eq!(command_class_with(&edit(file.clone())), Some(Model));
            assert_eq!(query_class_with(&auto(file.clone())), Some(Model));
            assert_eq!(query_class_with(&bottom(file)), Some(Model));
        }
    }

    #[test]
    fn editing_a_stored_file_font_cannot_implicitly_read_it_through_mcp() {
        let text = json!({"id": "t1", "text": "A", "at": [0, 0], "height": 10,
            "font": "Synthetic", "font_file": {"path": "missing.ttf", "index": 0, "licence": ""},
            "glyphs": {"text": "A", "font": "Synthetic", "glyphs": [{}]}});
        let fixture = json!({"format": "mitcad", "version": 2,
            "parameters": [],
            "features": [{"uid": "F1", "name": "Sketch1", "type": "sketch", "plane": "xy", "texts": [text]}]});
        let document = Document::from_json(&fixture.to_string(), MockKernel::default()).unwrap();
        let feature = document.features().next().unwrap();
        assert_eq!(feature_class_of(&feature.def), FileIo);
        let base =
            json!({"cmd": "sketch.edit_text", "sketch": feature.uid.to_string(), "id": "t1"});
        for (key, value) in [
            ("text", json!("B")),
            ("bold", json!(true)),
            ("italic", json!(true)),
        ] {
            let mut request = base.clone();
            request[key] = value;
            assert_eq!(command_class_with(&request), Some(Model));
            assert_eq!(command_class_in(&document, &request), Some(FileIo));
        }
        for (key, value) in [
            ("height", json!(20)),
            ("text", json!("A")),
            ("font", json!("Installed")),
            ("font_file", json!("")),
        ] {
            let mut request = base.clone();
            request[key] = value;
            assert_eq!(command_class_in(&document, &request), Some(Model));
        }
        assert_eq!(
            command_class_in(&document, &json!({"cmd": "recompute"})),
            Some(Model)
        );
        let mut by_name = base.clone();
        by_name["sketch"] = json!(feature.name);
        by_name["italic"] = json!(true);
        assert_eq!(command_class_in(&document, &by_name), Some(FileIo));

        let mut stale = fixture.clone();
        stale["features"][0]["texts"][0]["text"] = json!("B");
        let mut document = Document::from_json(&stale.to_string(), MockKernel::default()).unwrap();
        assert_eq!(
            command_class_in(&document, &json!({"cmd": "recompute"})),
            Some(FileIo)
        );
        assert_eq!(
            command_class_in(&document, &json!({"cmd": "set_marker", "index": 0})),
            Some(FileIo)
        );
        let uid = document.features().next().unwrap().uid.to_string();
        document
            .command(&json!({"cmd": "delete_feature", "uid": uid}).to_string())
            .unwrap();
        assert!(document.features().next().is_none());
        assert_eq!(
            command_class_in(&document, &json!({"cmd": "undo"})),
            Some(FileIo)
        );
    }

    #[test]
    fn file_remote_and_internal_commands_are_refused_to_external_clients() {
        for name in [
            "import_file",
            "export",
            "export_sketch",
            "export_flat_pattern_dxf",
            "export_bend_table",
            "insert_component",
            "update_links",
            "sketch.import_dxf",
            "mark_saved",
            "create_appearance",
        ] {
            assert_eq!(command_class(name), Some(FileIo), "{name}");
            assert!(!external_command_allowed(name), "{name}");
        }
        assert_eq!(command_class("update_library_parts"), Some(Remote));
        assert!(!external_command_allowed("update_library_parts"));
        for name in [
            "begin_command",
            "restore_command",
            "discard_command",
            "clear_cache",
        ] {
            assert_eq!(command_class(name), Some(Internal), "{name}");
            assert!(!external_command_allowed(name), "{name}");
        }
        for name in ["dxf_info", "compare_step"] {
            assert_eq!(query_class(name), Some(FileIo), "{name}");
            assert!(!external_query_allowed(name), "{name}");
        }
        // Commands added after the MCP server's first list of names work
        // with no edit of it (mitcad#232, mitcad#252).
        for name in [
            "sketch.clean_up_projections",
            "sketch.clean_up_stale_projections",
            "add_feature",
            "undo",
        ] {
            assert!(external_command_allowed(name), "{name}");
        }
        assert!(external_query_allowed("sketch"));
        assert_eq!(feature_class("extrude"), Model);
        assert_eq!(FileIo.name(), "file IO");
    }

    #[test]
    fn a_connectors_fasteners_put_in_again_read_a_library() {
        for (on, class) in [(true, Remote), (false, Model)] {
            let request = json!({"cmd": "build_edit", "component": "C1", "fasteners": on});
            assert_eq!(command_class_with(&request), Some(class), "{on}");
        }
    }

    #[test]
    fn a_section_drawn_in_the_design_reads_no_library() {
        let section = json!({"sketch": "F1", "region": "r{c2}"});
        let fastener = json!({"fastener": {"library": "x", "component": "y"}});
        for (request, class) in [
            (
                json!({"cmd": "build_place", "part": {"section": section}}),
                Model,
            ),
            (
                json!({"cmd": "build_place", "part": {"section": section, "library": "x"}}),
                Remote,
            ),
            (
                json!({"cmd": "build_place", "part": {"section": section}, "spacing": fastener}),
                Remote,
            ),
            (
                json!({"cmd": "build_place", "part": {"section": null}}),
                Remote,
            ),
            (
                json!({"cmd": "build_panel", "part": {"section": section}}),
                Remote,
            ),
        ] {
            assert_eq!(command_class_with(&request), Some(class), "{request}");
        }
    }

    /// What MCP lists (mitcad#714): the model's own commands, and those
    /// that are the model's own in a form without a file or a library.
    #[test]
    fn external_names_are_the_models_own_in_some_form() {
        let commands = external_commands();
        for name in &commands {
            assert!(command_class(name).is_some(), "{name}");
        }
        for request in [
            json!({"cmd": "create_appearance"}),
            json!({"cmd": "edit_appearance", "id": "a"}),
            json!({"cmd": "set_render_settings"}),
            json!({"cmd": "build_place", "part": {"source": "S1"}}),
            json!({"cmd": "build_connect", "part": {"source": "S1"}}),
            json!({"cmd": "build_panel", "part": {"source": "S1"}}),
            json!({"cmd": "build_swap_fasteners", "part": {"source": "S1"}}),
            json!({"cmd": "sketch.import_points", "sketch": "F1", "text": "0 0\n1 1"}),
            json!({"cmd": "insert_component", "library": {"id": "test-boxes", "component": "box"}}),
            json!({"cmd": "drafting_plot_style_table", "drawing": "D1", "remove": "a.ctb"}),
            json!({"cmd": "replace_component", "component": "C1", "with": "C2"}),
        ] {
            let name = request["cmd"].as_str().unwrap();
            assert!(MODEL_FORMS.contains(&name), "{name}");
            assert!(commands.contains(&name), "{name}");
            assert_eq!(command_class_with(&request), Some(Model), "{name}");
        }
        assert_eq!(MODEL_FORMS.len(), 11);
        assert!(commands.contains(&"add_feature"));
        assert!(commands.contains(&"sketch.add_line"));
        for name in [
            "export",
            "import_file",
            "begin_command",
            "update_library_parts",
        ] {
            assert!(!commands.contains(&name), "{name}");
        }
        let queries = external_queries();
        assert!(queries.contains(&"bodies") && queries.contains(&"faces"));
        assert!(!queries.contains(&"dxf_info") && !queries.contains(&"compare_step"));
        assert!(
            queries
                .iter()
                .all(|name| external_query_allowed(name) || QUERY_MODEL_FORMS.contains(name))
        );
        assert!(queries.contains(&"mount_preview") && !external_query_allowed("mount_preview"));
        let features = <mitcad_model::features::FeatureDef>::TYPE_NAMES;
        assert_eq!(features[0], "sketch");
        assert!(features.contains(&"construction_plane") && features.contains(&"split_body"));
        let unique: BTreeSet<&str> = features.iter().copied().collect();
        assert_eq!(unique.len(), features.len());
    }

    /// A resolver of one installed library, `test-boxes` at v1.0.0 (its
    /// newest version when none is asked for).
    struct Installed;

    impl mitcad_model::LinkResolver for Installed {
        fn library_source(
            &self,
            _: &mitcad_model::LibraryRequest,
        ) -> Result<mitcad_model::LibrarySource, String> {
            Err("not read here".to_owned())
        }

        fn installed(&self, request: &mitcad_model::LibraryRequest) -> bool {
            request.library == "test-boxes" && matches!(request.rev.as_str(), "" | "v1.0.0")
        }
    }

    /// An installed library's configurable component through MCP
    /// (mitcad#2691): inserted, previewed and configured in its library
    /// form; a design file and a library not on this computer are refused.
    #[test]
    fn an_installed_library_component_is_the_models_own_and_a_file_is_not() {
        let library = json!({"id": "test-boxes", "rev": "v1.0.0", "component": "box"});
        let insert = json!({"cmd": "insert_component", "library": library,
                            "parameters": {"Width": 120, "Lid": true}, "link": true,
                            "name": "Cable box", "transform": {"translation": [0, 0, 10]}});
        assert_eq!(command_class_with(&insert), Some(Model));
        // A field that reads no file, given as null or false, keeps it so.
        let mut unset = insert.clone();
        unset["path"] = json!(null);
        unset["copy_into_project"] = json!(false);
        assert_eq!(command_class_with(&unset), Some(Model));
        // A design file, by path or with a library beside it.
        for file in [
            json!({"cmd": "insert_component", "path": "box.mitcad"}),
            json!({"cmd": "insert_component", "path": "box.mitcad", "library": library}),
            json!({"cmd": "insert_component", "library": library, "base": "/designs"}),
            json!({"cmd": "insert_component", "library": library, "copy_into_project": true}),
            json!({"cmd": "insert_component", "library": library, "parts": {"bodies": ["F1.b0"]}}),
            json!({"cmd": "insert_component", "library": "test-boxes"}),
            json!({"cmd": "insert_component"}),
        ] {
            assert_eq!(command_class_with(&file), Some(FileIo), "{file}");
        }
        // The queries that read the part before it is inserted.
        let preview = json!({"query": "mount_preview", "library": library});
        assert_eq!(query_class_with(&preview), Some(Model));
        assert_eq!(
            query_class_with(&json!({"query": "mount_preview", "path": "box.mitcad"})),
            Some(FileIo)
        );
        let configure = json!({"query": "configure", "library": library, "values": {"Width": 90}});
        assert_eq!(query_class_with(&configure), Some(Model));
        assert_eq!(query_class_with(&json!({"query": "bodies"})), Some(Model));
        // A study's results read from a results folder (mitcad#5924).
        assert_eq!(
            query_class_with(&json!({"query": "simulation_results", "study": "Bracket"})),
            Some(Model)
        );
        assert_eq!(
            query_class_with(
                &json!({"query": "simulation_results", "study": "Bracket", "cache": "results"})
            ),
            Some(FileIo)
        );
        // Installed: nothing refused. Not installed, or another version:
        // the library, as the refusal names it.
        let resolver: &dyn mitcad_model::LinkResolver = &Installed;
        for call in [&insert, &preview, &configure] {
            assert_eq!(uninstalled_library(Some(resolver), call), None, "{call}");
        }
        let newest = json!({"cmd": "insert_component",
                            "library": {"id": "test-boxes", "component": "box"}});
        assert_eq!(uninstalled_library(Some(resolver), &newest), None);
        let other = json!({"cmd": "insert_component",
                           "library": {"id": "test-shelves", "component": "board"}});
        assert_eq!(
            uninstalled_library(Some(resolver), &other).as_deref(),
            Some("test-shelves")
        );
        let version = json!({"query": "mount_preview", "library": {"id": "test-boxes",
                             "rev": "v2.0.0", "component": "box"}});
        assert_eq!(
            uninstalled_library(Some(resolver), &version).as_deref(),
            Some("test-boxes v2.0.0")
        );
        // Without libraries (the headless server) every library is refused.
        assert_eq!(
            uninstalled_library(None, &insert).as_deref(),
            Some("test-boxes v1.0.0")
        );
        // A call that reads no library is not looked at.
        for call in [
            json!({"cmd": "set_component_parameters", "component": "Cable box",
                   "parameters": {"Width": 150}}),
            json!({"query": "configure", "component": "Cable box"}),
            json!({"cmd": "add_feature", "library": library}),
        ] {
            assert_eq!(library_read(&call), None, "{call}");
            assert_eq!(uninstalled_library(None, &call), None, "{call}");
        }
        // Changing an inserted component's options reads only the source the
        // design keeps.
        assert_eq!(command_class("set_component_parameters"), Some(Model));
        assert_eq!(query_class("configure"), Some(Model));
        assert_eq!(query_class("form"), Some(Model));
        // What is installed is listed without a library to read.
        assert!(external_query_allowed("installed_libraries"));
        // The name-based checks stay those of the class.
        assert!(!external_command_allowed("insert_component"));
        assert!(external_commands().contains(&"insert_component"));
    }

    /// Insert's block from a file (mitcad#5810).
    #[test]
    fn a_block_inserted_from_a_file_is_file_io() {
        assert_eq!(
            command_class_with(&json!({"cmd": "drafting_insert_block", "drawing": "D1",
                                       "block": "B", "at": [0, 0], "file": "parts.dxf"})),
            Some(FileIo)
        );
        assert_eq!(
            command_class_with(&json!({"cmd": "drafting_insert_block", "drawing": "D1",
                                       "block": "B", "at": [0, 0]})),
            Some(Model)
        );
    }

    /// Sheet rules chosen from a library (mitcad#6984).
    #[test]
    fn sheet_rules_chosen_from_a_library_are_file_io() {
        let chosen = json!({"library_rules": {"library": "user", "id": "t1"}});
        let face = |rules: serde_json::Value| {
            command_class_with(&json!({"cmd": "add_feature",
                                       "def": {"type": "sheet_face", "rules": rules}}))
        };
        assert_eq!(face(chosen), Some(FileIo));
        assert_eq!(face(json!("F2")), Some(Model));
        assert_eq!(
            command_class_with(&json!({"cmd": "add_feature", "def": {"type": "sheet_rules",
                                       "library_rules": {"library": "user", "id": "t1"}}})),
            Some(FileIo)
        );
        // The name such a copy gets (mitcad#7174).
        let name = |def: serde_json::Value| {
            query_class_with(&json!({"query": "default_feature_name", "def": def}))
        };
        assert_eq!(
            name(json!({"type": "sheet_rules",
                        "library_rules": {"library": "user", "id": "t1"}})),
            Some(FileIo)
        );
        assert_eq!(name(json!({"type": "sheet_rules"})), Some(Model));
    }

    /// Images and PDF underlays of a drawing (mitcad#5219).
    #[test]
    fn attaching_reads_a_file_while_clip_and_adjust_are_the_model_s_own() {
        for name in ["drafting_attach_image", "drafting_attach_pdf"] {
            assert_eq!(command_class(name), Some(FileIo), "{name}");
            assert!(!external_commands().contains(&name), "{name}");
        }
        for name in [
            "drafting_clip_image",
            "drafting_adjust_image",
            "drafting_underlay_layer",
            "drafting_detach_image",
            "drafting_image_settings",
        ] {
            assert_eq!(command_class(name), Some(Model), "{name}");
            assert!(external_commands().contains(&name), "{name}");
        }
    }
}
