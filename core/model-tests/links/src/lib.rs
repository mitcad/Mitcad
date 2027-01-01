// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): Geometry of
//! other components in sketches and component libraries.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod library_tests;
mod link_tests;
// Options of inserted components (mitcad#801).
mod component_options_tests;
// The materials of inserted components (mitcad#1921).
mod inserted_materials_tests;
// Linked parts of a design (mitcad#2130).
mod link_parts_tests;
// A component's standing Part number and Description rows, and the parts
// list's part number of a library part with its own (mitcad#2138).
mod part_number_rows_tests;
// Components not for print services and the print_service_check query
// (mitcad#2214).
mod print_service_tests;
// A whole design linked with its components, joints and grounding
// (mitcad#2209).
mod link_tree_tests;
// A design of one component inserted as that component (mitcad#2429).
mod single_component_tests;
// Replace Component: a component swapped, its joints kept (mitcad#2640).
mod replace_component_tests;
// A configurable library component through MCP's model form
// (mitcad#2691).
mod mcp_library_form_tests;
// A design linked with its components in a row and values of its own,
// its motion links and its rest pose (mitcad#2695).
mod link_tree_options_tests;
// Inserted configurable components shared by their values, one
// occurrence in other values, values kept per occurrence, the parts list,
// mount frames and the component's form (mitcad#2691).
mod component_reuse_tests;
// A copy of another design brings its derived parts' library sources
// (mitcad#2676).
mod copied_sources_tests;
// Circuit boards linked from their .kicad_pcb files (mitcad#2648).
mod board_link_tests;
// Purchased items of a design by expressions of its parameters, listed by
// the bill of materials, also of a design inserted with options
// (mitcad#2913).
mod purchased_items_tests;
// The print orientations an inserted design brings, linked and as a copy
// (mitcad#2910).
mod inserted_print_orientation_tests;
// A linked mechanism whose rest values do not hold together, and
// relationships read again in the design's order (mitcad#2902).
mod rest_pose_tests;
// Library designs of several parts, a component per part (mitcad#2909).
mod design_parts_tests;
// Joints inside a library design that survive the insert, linked or as a
// copy (mitcad#2911).
mod library_joints_tests;
// Purchased items of designs inserted without options, nested in an
// inserted design, and on a drawing's parts list (mitcad#2941).
mod purchased_inserted_tests;
// A new Rigid Group in a parent with one and with seven linked
// subassemblies holds its members for the joints before it (mitcad#2946).
mod rigid_group_links_2946_tests;
// Purchased items of the designs inside a design inserted with options, of
// a component saved as a design, converted to features or shown by its
// envelope, and of links saved before their components kept them
// (mitcad#2950).
mod purchased_cases_tests;
// Joints of library parts inserted with options, and between parts of one
// library design inserted together (mitcad#2948).
mod library_joint_options_tests;
// Library components not sectioned in drawings (mitcad#3135).
mod not_sectioned_tests;
// A chosen component color through Update Link and Update All Links
// (mitcad#3170).
mod link_color_tests;
// Reference Faces and Reference Edges: faces and an edge chain of other
// components reused, detached and linked again (mitcad#3200).
mod reference_geometry_tests;
// A linked board's stand-ins and its parts left out of the bill of
// materials (mitcad#3193).
mod board_stand_ins_3193_tests;
// Reference Geometry: whole solids, faces and curves of bodies in several
// components as one named body, exported with its curves (mitcad#3360).
mod reference_collection_3360_tests;
// What a Material pick on a component changes: its own bodies, a linked
// design's source materials and overrides (mitcad#3365).
mod material_targets_3365_tests;
// Reference Geometry: its curves picked as a path and a Project source,
// and a faces-only body alone in a component a STEP part of its own
// (mitcad#3441).
mod reference_curves_3441_tests;
// Joint origins' directions through Replace Component, Update Link and a
// link that comes back whole (mitcad#3388).
mod origin_direction_3388_tests;
// Reference Geometry: its curves' names kept through Detach from Source
// (mitcad#3475).
mod reference_curves_detached_3475_tests;
// Sketch profiles of another component taken through the occurrence
// they were picked at: Extrude, a loft section, Sheet Face (mitcad#3553).
mod foreign_profiles_3553_tests;
// A one-component link with a mount frame that comes back whole: its
// joints' directions (mitcad#3480).
mod origin_direction_3480_tests;
// A component's own Supplier over its library's in the Bill of Materials
// (mitcad#3538).
mod bom_supplier_3538_tests;
// Designs without bodies linked for their sketches and construction
// geometry: skeleton designs driving part and assembly designs
// (mitcad#3537).
mod skeleton_links_3537_tests;
// The timeline's direct references to other components' geometry, for the
// Browser's markers on both ends (mitcad#3288).
mod geometry_links_3288_tests;
// Sketch profiles of another component kept through copies, moves into
// other components, Move Features into a Component, Save Component as
// Design and Replace Component (mitcad#3585).
mod profile_links_3585_tests;
// A new linked subassembly starts Flexible when its mechanism can move
// (mitcad#3608).
mod linked_flexible_default_3608_tests;

// A linked design's copies keep the look of the body they were made from,
// and its bodies their names (mitcad#3623).
mod linked_names_looks_3623_tests;
// The faces of a linked design followed by their names there, Re-attach's
// proposal and Update Link's hold (mitcad#3643).
mod linked_face_names_3643_tests;
// Skeleton designs with bodies linked whole: their bodies' names and ids,
// and their sketches and construction geometry (mitcad#3800).
mod skeleton_mixed_3800_tests;
// A plain link of a skeleton with bodies that starts to show sketches or
// construction geometry takes them on Update Link and on open; the line
// for such a link whose file cannot be read (mitcad#3874).
mod skeleton_switch_3874_tests;
// Old plain links of a skeleton showing sketches, chosen parts linked whole
// again, and the not-a-design line in words (mitcad#3920).
mod skeleton_switch_3920_tests;
// Chosen parts of a design linked in one of its presets: the rows offered,
// ids through Edit Options, Choose Linked Parts, Update Link and reopening
// (mitcad#3958).
mod link_part_rows_3958_tests;
// Replace Component with a STEP, IGES or .kicad_pcb file: a STEP copy
// moved in its file, a board whose file moved (mitcad#4113).
mod replace_component_files_4113_tests;
// Replace Component: the components inside a replaced board or linked
// design keep their names and what joins to them (mitcad#4154).
mod replace_component_inner_4154_tests;
// Insert Component's row in every linked route: a design without
// components in a row, the copy into the project in a row, Update Link
// from the copy (mitcad#4254).
mod insert_rows_4254_tests;
// Presets and save targets with a shared source: holder operations on a
// slide shared by two assemblies, machining one placement after the
// Assembly preset allows it, Edit in Place on configured links refused,
// Save Component as Design with a link bound to a parameter (mitcad#2781).
mod save_targets_2781_tests;
// A design without components linked in a row keeps its sketches: Insert
// Component, Update Link, Edit Options and a bound value (mitcad#4271).
mod insert_row_sketches_4271_tests;
// A linked design's properties on the component that links it, followed
// through Update Link (mitcad#4504).
mod linked_properties_4504_tests;
// An assembly's computed Volume, Area and Mass as the totals of its
// components, linked and copied, each placement counted (mitcad#4789).
mod assembly_totals_4789_tests;
// A linked design's mount frames on its own parts and motion-study keys
// of a flexible occurrence's joints (mitcad#4955).
mod tree_frames_ride_4955_tests;
// A library design with components cut to length offers its length on
// insert and in its options at every library version (mitcad#5168).
mod cut_length_trees_5168_tests;
// A skeleton's 3D sketches and Curve Through Points curves linked with it
// (mitcad#5436).
mod skeleton_curves_5436_tests;
// What a design object is made from and what is made from it, both ways,
// and what a deletion or an edit of it may affect (mitcad#5752).
mod dependencies_5752_tests;
// Drawing Only designs (mitcad#5815): no model geometry, linked into an
// assembly, their purchased items counted per placement and no part row.
mod drawing_only_5815_tests;
// The computed File name (mitcad#6006): the design's file name, a linked
// component's file name, filled in properties, BOMs and title blocks.
mod file_name_6006_tests;
// The File name exactly as on disk (mitcad#6155): spaces at its ends, dots
// and symbols kept, the design's own and a linked component's.
mod file_name_exact_6155_tests;
// The names of the bodies of a component linked with options or in a row
// of its design's table, a file's and a library's (mitcad#6286).
mod option_body_names_6286_tests;
// A supplier's order list from the Bill of Materials (mitcad#6166): a line
// per article, own suppliers, choices kept with the design, packs.
mod order_list_6166_tests;
// Convert to Features keeps a body's mass overrides, its places in
// selection sets and its name's formula (mitcad#6308).
mod convert_keeps_6308_tests;
// The looks of the bodies of a component linked with options when a value
// alone takes a body away (mitcad#6301).
mod option_body_looks_6301_tests;
// What names a body of a component linked with options by its number (a
// name, a mass override, a feature, a selection set) when a value takes
// another body away (mitcad#6305).
mod option_body_numbers_6305_tests;
// Convert to Features keeps the part's bodies in Display States and
// construction sets, the appearance given to its feature and the feature's
// place in selection sets (mitcad#6311).
mod convert_keeps_6311_tests;
// A library component's option given in `parameters` takes its table row's
// other values and standard as the row's name does; values no row has
// together are refused (mitcad#6281).
mod insert_row_options_6281_tests;
// The suppliers' articles of a library component with options are its row's,
// as when the row is chosen by its name (mitcad#6298).
mod insert_row_articles_6298_tests;
// The print appearance of inserted, linked and library components
// (mitcad#6169).
mod inserted_print_appearance_6169_tests;
// A linked component follows its design's policy when the design is read
// again (mitcad#6600).
mod linked_policy_6600_tests;
// Replace Component re-points the axes, path and plane a Circular Pattern,
// a Pattern on Path and a Mirror of components have on the replaced
// occurrence (mitcad#6580).
mod replace_component_patterns_6580_tests;
// Replace Component re-points the hole pattern a pattern of components
// follows on the replaced occurrence, or marks it (mitcad#6583).
mod replace_component_followed_6583_tests;
// Paste New of a linked component keeps the purchased items of its design
// (mitcad#6740).
mod pasted_purchased_items_6740_tests;
// Equation Curves and linked designs' options follow a renamed table, and a
// table that only a formula beside the parameters reads is not deleted
// (mitcad#6687).
mod table_readers_6687_tests;
// Equation Curves and linked designs' options that read a table themselves
// follow a changed cell (mitcad#6696).
mod table_edits_6696_tests;
// What a component shows while it is placed and once it is placed: two
// libraries that give one appearance id two colours (mitcad#6717).
mod placed_looks_6717_tests;
// The user parameters of a linked skeleton in the design that links it:
// read only, followed, renamed, dropped, clashing and handed over
// (mitcad#6566).
mod skeleton_parameters_6566_tests;
// Modeled Threads of a library component (mitcad#6716).
mod library_threads_6716_tests;
// A derived part's own mount frame in another component, moved by its link
// (mitcad#6939).
mod own_frame_links_6939_tests;
// An Equation Curve linked, or frozen with a saved component's profile,
// after a change of its parameter alone (mitcad#6210).
mod equation_curve_link_6210_tests;
// A parameter that only a name's formula, an Equation Curve or a linked
// design's option uses is not deleted, and stays when its feature goes
// (mitcad#6697).
mod parameter_readers_6697_tests;
// Its parameters renamed there while their old names are given to others:
// followed by their numbers (mitcad#6874).
mod skeleton_parameter_renames_6874_tests;
// A parameter undone there after a save: its number is given to no other
// (mitcad#6876).
mod skeleton_parameter_undo_6876_tests;
// An older version of it restored, or saved over it: the same
// (mitcad#6878).
mod skeleton_parameter_restore_6878_tests;
// Replace Component pairs mount frames by their own names, whatever order
// they were made in (mitcad#6931).
mod replace_component_frames_6931_tests;
// Replace Component finds a mount frame by its name in the whole of the
// replacement, on itself and on the components in it (mitcad#6933).
mod replace_component_frames_6933_tests;
// Replace Component re-points a feature's pick of a derived part's own
// mount frame as it does a joint's (mitcad#6937).
mod replace_component_frames_6937_tests;
// Convert to Features gives a part's link to the joint origins that stand for
// its mount frames (mitcad#6940).
mod convert_frame_links_6940_tests;
// The line and the point of a part's mount frame after Convert to Features:
// the joint origin's (mitcad#6942).
mod convert_frame_line_point_6942_tests;
// A sketch, or an occurrence with a construction plane, undone there after
// a save: its number is given to no other (mitcad#6877).
mod skeleton_feature_undo_6877_tests;
// A component undone in a linked assembly after a save: its number is given
// to no other (mitcad#6879).
mod linked_component_undo_6879_tests;
// An older version of a linked assembly or skeleton restored, or saved over
// it: the same for its components, occurrences and sketches (mitcad#6880).
mod linked_component_restore_6880_tests;
// Convert to Features keeps the length and width of a flange that runs to a
// mount frame of the part (mitcad#6945).
mod convert_flange_frame_6945_tests;
// Curves, areas and profiles of another component's sketch swept where its
// link shows them (mitcad#7076).
mod swept_curves_7076_tests;
// Replace Component re-points the plane of a planar sketch turned into a 3D
// sketch as a planar sketch's (mitcad#7076).
mod replace_component_7076_tests;
// A region of a linked sketch without a link of its own lies where the
// path along that sketch does (mitcad#7083).
mod linked_profile_regions_7083_tests;
// Replace Component re-points a frame read as an axis or a point, and marks a
// pick that nothing stands for in the form its field takes (mitcad#7062).
mod replace_component_frames_7062_tests;
// Save Component as Design: the curves and sections of a sweep's or loft's
// linked sketch from a copy of it, with the path (mitcad#7081).
mod save_swept_curves_7081_tests;
// Replace Component carries a construction plane's link to an origin plane
// or axis of a component inside the replaced one (mitcad#7081).
mod replace_component_origins_7081_tests;
// Curves of a linked sketch as a sweep's profile and a loft's sections lie
// where the design shows them, as the path along the same sketch does
// (mitcad#7079).
mod linked_profile_curves_7079_tests;
// Replace Component carries the paths and links through which patterns,
// mirrors and moves of components and sketches read an origin plane or axis
// of a component inside the replaced one (mitcad#7089).
mod replace_component_origin_paths_7089_tests;
// The faces, edges and points a dependency's child names on its parent
// (mitcad#7005).
mod dependency_geometry_7005_tests;
// Replace Component marks a 3D sketch's attached point and a surface sweep's
// curves that nothing of the replacement stands for (mitcad#7068).
mod replace_component_7068_tests;
// Replace Component marks profiles of regions and of curves that nothing of
// the replacement stands for, and what is picked in a linked region's sketch
// follows the region (mitcad#7075).
mod replace_component_7075_tests;
// Convert to Features keeps a joint on a fixed point aimed along the part's
// mount frame (mitcad#7218).
mod convert_frame_direction_7218_tests;
// The bodies of a chosen occurrence keep their numbers when others of it go
// or come back (mitcad#7203).
mod chosen_body_numbers_7203_tests;
// Equal library parts that keep their components are one row of the bill of
// materials (mitcad#7319).
mod library_rows_7319_tests;
// Flow data of components: the format's values, renames, and the way they go
// with an insert, a copy, a size, a version and a save (mitcad#7193).
mod flow_data_7193_tests;
// Replace Component keeps a pattern whose boundary, and a loft, a sweep and a
// cell grid two of whose picks, nothing of the replacement stands for, and a
// Flex item whose port lands on a face that is no end (mitcad#7250).
mod replace_component_7250_tests;
// What a joint says whose geometry on a linked design was not found when the
// design was read again (mitcad#7366).
mod linked_owner_7366_tests;
// Linked designs whose faces' names are read alone, without measuring the
// faces (mitcad#7297).
mod linked_face_reads_7297_tests;
// Equal library parts are told from the others whatever their part numbers,
// so that a project's numbering gives them one (mitcad#7323).
mod library_numbers_7323_tests;
// A linked design's feature suppressed by a condition of this design
// (mitcad#7370).
mod linked_suppress_when_7370_tests;
// A linked design's Manufacturing Method (mitcad#7292).
mod linked_method_7292_tests;
// The names of a linked design's joints and other relationships follow the
// design (mitcad#7367).
mod linked_feature_names_7367_tests;
// What deleting a selection takes and what of it stays, with features of
// linked designs in it (mitcad#7409).
mod delete_plan_7409_tests;
// A linked library part's name and record follow its size, from the first
// change of its options on and with a parameter of the design (mitcad#7601).
mod library_names_7601_tests;
// The features of a placed part's or linked design's source that fail while
// other geometry remains: warnings of the placed component (mitcad#7658).
mod source_failures_7658_tests;
// The wood grain direction of a linked design's bodies, every way a design is
// linked (mitcad#7659).
mod linked_grain_7659_tests;
// A linked design's file renamed outside MitCad: the links that miss it and
// their paths set in place (mitcad#7826).
mod moved_link_files_7826_tests;
// A component linked from a design file is named after its design's component
// name and follows it, unless named here (mitcad#7917).
mod linked_component_names_7917_tests;
// Loudspeaker drivers' data of components: kept, linked, copied, and the
// faces of their cones (mitcad#7998).
mod driver_data_7998_tests;
// The unfinished features in a program without `--experimental`: refused in
// words, and a design that uses one keeps it (mitcad#7998).
mod unfinished_7998_tests;
// Library parts with other values than their row sets: another part in every
// parts list, linked and copied (mitcad#8163).
mod modified_library_parts_8163_tests;
// Update All Links takes a changed skeleton through parts and subassemblies
// whose files were not saved with it (mitcad#8165).
mod update_all_links_8165_tests;
// The manual masses of linked designs, at every depth and placement
// (mitcad#8185).
mod linked_masses_8185_tests;
