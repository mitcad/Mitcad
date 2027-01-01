// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): Drawings:
//! the sheet, stored drawings, templates and revisions, tables, the .dwg
//! export and cut sheets (mitcad#853).
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod drawing_tests;
mod dwg_tests;
mod stored_tests;
mod table_tests;
mod template_tests;
// Cut sheets (mitcad#853).
mod cut_sheet_tests;
// Export Face as DXF (mitcad#1049).
mod face_dxf_tests;
// The DXF exports' length unit (mitcad#1408).
mod dxf_units_tests;
// Custom sheet sizes, title block images and the title block editor
// (mitcad#1625).
mod title_block_tests;
// model_render's line art, projected as drawings' views are (mitcad#1736).
mod render_lines_tests;
// The BOM Structure acting on the Bill of Materials' views and a drawing's
// parts list (mitcad#1985).
mod bom_structure_tests;
// A laid-out drawing of an assembly: every shown placement drawn and
// counted (mitcad#2147).
mod placements_tests;
// A drawing's own hole callout in the exported files (mitcad#2054).
mod hole_callout_export_tests;
// A drawing view of an explode view (mitcad#2113).
mod explode_view_tests;
// Sheets without a frame or a title block: the Blank template (mitcad#2325).
mod blank_template_tests;
// The drawing book: drawings of the design and of its linked designs
// printed as one job (mitcad#2448).
mod drawing_book_tests;
// Parameters in a drawing's texts and title block, `{param:Name}`
// (mitcad#2483).
mod parameter_reference_tests;
// A shaded view's faces in their bodies' colours (mitcad#2660).
mod shaded_color_tests;
// Section hatching per body and bodies not sectioned (mitcad#3135).
mod section_hatch_tests;
// A drawing sheet moved to another place in its drawing (mitcad#3187).
mod move_sheet_tests;
// Drawing annotations in colors of their own, on the sheet and in the
// exported files (mitcad#3188).
mod annotation_color_tests;
// The design's decimals of masses, areas and volumes in Physical
// Properties and title blocks (mitcad#3189).
mod physical_decimals_tests;
// A component's drawing names what its shown bodies are made of after a
// Material pick on the component (mitcad#3365).
mod component_material_3365_tests;
// Lines and arcs in a view that follow their snaps, and hatches of a
// view's closed areas (mitcad#3323).
mod view_sketch_follow_tests;
// A center mark's and a centerline's ends and pattern set by hand, and the
// drawing's settings for them (mitcad#3466).
mod center_reach_tests;
// A title block's {release} field: the release of the version history the
// saved design is (mitcad#3548).
mod release_field_3548_tests;
// A drawing dimension's own texts on lines of their own, on the sheet and
// in the exported files (mitcad#3664).
mod dimension_lines_3664_tests;

// A parts list's missing balloons, added once (mitcad#3646).
mod missing_balloons_3646_tests;

// Base views out of date with what they stand for: new placements, gone
// ones, Update from Model, the sheets' summaries and review marks in
// exports (mitcad#3649).
mod stale_view_3649_tests;

// Default sheet names numbered again in the sheets' order (mitcad#3650).
mod renumber_sheets_tests;
// Drawing sheets duplicated, and groups of a sheet's items copied and
// pasted (mitcad#3651).
mod duplicate_sheet_tests;

// A view of a linked design's own drawing placed on an assembly sheet
// (mitcad#3661).
mod linked_view_tests;

// Edge break symbols (ISO 13715) in the exported files (mitcad#3793).
mod edge_break_export_tests;

// Copied drawing items pasted into another drawing and another design
// (mitcad#3893).
mod paste_elsewhere_3893_tests;

// Import Template…: a title block drawn in a DXF drawing or held in a
// template file made into a library's template (mitcad#3855).
mod template_import_3855_tests;

// A dimension's arrows inside or outside, by their room or by choice
// (mitcad#4120).
mod arrow_side_4120_tests;

// A drawing's Decimal Separator, point or comma, on the sheet and in its
// files (mitcad#4118).
mod decimal_separator_4118_tests;

// Hidden Edges in isometric views, off by default; read off in older
// design files (mitcad#4116).
mod isometric_hidden_4116_tests;

// The Decimal Separator in edge break and weld symbols, on the sheet and in
// the PDF, SVG, DXF and DWG (mitcad#4149).
mod decimal_separator_4149_tests;

// Export Face as DXF of cylindrical and conical faces laid flat
// (mitcad#4131).
mod face_dxf_curved_4131_tests;

// Each sheet text's width as the layout measures it, which the application
// paints it as (mitcad#4412).
mod text_width_4412_tests;

// Property values that refer to parameters and other properties, filled
// in wherever they are read (mitcad#4504).
mod property_references_4504_tests;

// A drawing's Paper Units, the unit its Drawing settings' paper lengths
// are shown in (mitcad#4580).
mod paper_units_4580_tests;

// A shaded view drawn without its edges, its faces alone (mitcad#4621).
mod shaded_edges_4621_tests;

// A drawing table's own column widths, alignment, order and headers and
// its rows' height (mitcad#4704).
mod table_format_4704_tests;

// A linked design's shaded view without its edges keeps its line work in
// the DXF and the DWG (mitcad#4720).
mod linked_shaded_edges_4720_tests;

// The document's drawings held shared: undo steps and clones copy
// pointers, set_drawing checks what changed (mitcad#4731).
mod shared_drawings_4731_tests;

// A drawing's sheets held shared: a command on one sheet copies only it,
// model-wide passes copy only what they change (mitcad#4828).
mod shared_sheets_4828_tests;

// Own decimals of number and quantity properties and the design's
// Thousands separator (mitcad#4791).
mod property_formats_4791_tests;

// Drawing notes and texts fill in the properties a title block field
// takes, of the component they are about (mitcad#5049).
mod note_properties_5049_tests;

// A revision table added to a template without one in Edit Title Block,
// its columns' headings and widths, and Import Template… keeping a
// drawing's own (mitcad#5159).
mod revision_table_5159_tests;

// Fractional inches, alternate units and architectural scales on drawings
// (mitcad#5022).
mod fractional_inches_5022_tests;

// A shaded view paints the nearest face at each point: a counterbore
// beside a fillet, a block under a slab (mitcad#5141).
mod shaded_order_5141_tests;

// Drawing notes and texts fill in the sheet's and the drawing's values a
// title block field takes, and empty properties as it shows them
// (mitcad#5145).
mod note_sheet_values_5145_tests;
// Export Face as DXF's Outline: the body along a flat face or the face
// alone (mitcad#5281).
mod face_dxf_outline_5281_tests;

// Hidden Edges and Tangent Edges per body in a view (mitcad#5158).
mod body_edges_5158_tests;

// A drawn rectangle edited as one by its corners, a drawn circle by its
// grips (mitcad#5357).
mod drawn_rectangle_5357_tests;

// A shaded isometric view of a hub on a plate with a bush inside it and
// two ribs, bodies that touch, shows no specks (mitcad#5377).
mod shaded_assembly_5377_tests;

// Parameters in the design's number formats: grouped by the Thousands
// separator, an area's decimals in notes, a Length property written as
// one parameter reference (mitcad#5434).
mod parameter_formats_5434_tests;

// A drawing table's header row at the bottom, growing upward, and its
// headers' Bold, Italic and Underline (mitcad#5247).
mod table_header_5247_tests;

// A drawing table whose title is cleared draws none and keeps its grid
// where it was; `null` brings its own title back (mitcad#5427).
mod table_title_5427_tests;

// model_render as a model job: the same picture with the job's monitor, a
// cancelled job stopping before any body (mitcad#5519).
mod render_job_5519_tests;
// Bold, Italic and Underline on texts and title block fields, and the
// reporter's table built with Custom Table (mitcad#5430).
mod text_style_5430_tests;

// A dimension's end hidden, and a radius seen from the side on the half
// it is placed on (mitcad#5481).
mod hide_end_5481_tests;

// A dimension's inspection outline: set, undone, saved and opened, on a
// view and on what is drawn on the sheet (mitcad#7749).
mod inspection_outline_7749_tests;

// A long drawing table split into blocks side by side: Split After Rows,
// Repeat Header, Split Direction and Split Gap (mitcad#5522).
mod table_split_5522_tests;

// Drawing tables docked to the frame and the title block (mitcad#5473).
mod table_dock_5473_tests;

// What is drawn on a sheet snapped to, picked and dimensioned, the
// dimensions following it (mitcad#5553).
mod sheet_drawn_5553_tests;

// Tables' formats kept in the sheet template: Save Format to Template,
// Apply Template Format and new tables starting with the format, carried
// to another design's drawing (mitcad#5676).
mod template_table_formats_5676_tests;
// A sheet's rectangle and styled texts kept in its paper space, and a
// design saved before the paper space opened with its rectangle tied
// (mitcad#5618).
mod sheet_paper_space_5618_tests;

// Form fields of every property type, Automatic decimals that follow the
// design's Decimals, a Text property's decimals (mitcad#5675).
mod property_decimals_5675_tests;

// A drawing view of a Display State, drawn without applying it
// (mitcad#5538).
mod display_state_view_5538_tests;
// Notes and balloons on what is drawn on a sheet, and the drags' snaps of
// annotations of what is drawn (mitcad#5682).
mod sheet_drawn_5682_tests;
// Views of the assembly a Drawing Only design is for, read from its file
// without a link back to it (mitcad#5815).
mod containing_views_5815_tests;
// A model space view named Model Space View in the Drawings card as in its
// panel, its own label kept (mitcad#5591).
mod model_space_view_name_5591_tests;
// Parametric sketches under a drawing view: true size, styles, hidden
// hatch boundaries (mitcad#5811).
mod drawing_sketch_5811_tests;
// Drafted symbols and plans placed by a point, linked leaders and offsets
// between a sheet's views (mitcad#5816).
mod view_links_5816_tests;
// The editing overlays of an open drawing sketch: its marks, free curves,
// dragged points and values set in place (mitcad#5832).
mod drawing_sketch_5832_tests;
// The design sketch's sketch.* commands and sketch query on a drawing
// sketch (mitcad#5837).
mod drawing_sketch_5837_tests;
// Mass overrides in a drawing's title block (mitcad#6172).
mod mass_override_6172_tests;
// A drawing sketch in a view with a break, and the sketch commands with a
// panel on it (mitcad#6318).
mod drawing_sketch_6318_tests;
// A revision table in the frame's upper right corner, and what a refused
// one says would fit (mitcad#6259).
mod revision_place_6259_tests;
// Bodies and components a drawing's view alone hides: this view, all views
// or all others, shown again, exports, the Bill of Materials (mitcad#6258).
mod hidden_placements_6258_tests;
// Section hatching, local section depths and cut sheet parts follow the model:
// moved, copied, renamed and replaced (mitcad#6460).
mod model_refs_6460_tests;
// Where Undo or Redo would leave a drawing's sheet, asked before the step
// runs (mitcad#6420).
mod sheet_after_step_6420_tests;
// The hatch choices and the links between views of a copied component's
// drawing are on the copy (mitcad#6507).
mod copied_hatches_links_6507_tests;
// Hatch choices and links between views follow the moves and Save Component
// as Design with Replace (mitcad#6508).
mod moved_hatches_links_6508_tests;
// New Dimension Color: the color of a drawing's new dimensions, kept in
// sheet templates (mitcad#6704).
mod dimension_color_6704_tests;
// A chain of lines drawn in a view on each other's ends: each found once per
// draw of the sheet (mitcad#6724).
mod drawn_line_chain_6724_tests;
// Which lines of such a chain lead back to themselves: each looked at once
// per draw of the sheet (mitcad#6825).
mod drawn_line_loops_6825_tests;
// The parameters and tables that the dimensional constraints of a copied
// component's drawing read are the copy's (mitcad#6726).
mod copied_constraints_6726_tests;
// Drawing sketches on a model space view: the drafted lines, arcs, circles
// and polyline segments projected, held to and followed (mitcad#6831).
mod drawing_sketch_6831_tests;
// The parameters and tables that the texts and the drawing sketches of a
// copied component's drawing read are the copy's, and the sketches'
// dimensions follow renames (mitcad#6731).
mod drawing_names_6731_tests;
// A parameter, a table and a column that only a drawing sketch's dimension
// reads are not deleted, and the refusal names the drawing (mitcad#6734).
mod drawing_sketch_users_6734_tests;
// A parameter that a drawing's dimensional constraint or sketch dimension
// reads: its delete, its feature's delete, a radius made a diameter
// (mitcad#6738).
mod drawing_parameter_users_6738_tests;
// The zones of a sheet's frame, and the zone in a section's and a detail's
// label (mitcad#6959).
mod zones_6959_tests;
// Fit the Sheet's scale beside a body without bounds, under many hole
// callouts, on a sheet full of title block and of an explode view
// (mitcad#6948).
mod fit_scale_6948_tests;
// Inspection balloons, fiducials, inspection tables and the fields of the
// exported PDF (mitcad#6963).
mod inspection_6963_tests;
// A model space view turned on the sheet: its 2D drafting, frame,
// annotations, drawing sketches and links together, its DXF file and a
// design saved before (mitcad#6837).
mod turned_model_space_view_6837_tests;
// Views moved to another sheet, and views whose parent is on another sheet
// (mitcad#6961).
mod move_views_6961_tests;
// Views at the sheet's scale and the scale written under a view at another
// (mitcad#6965).
mod sheet_scale_6965_tests;
// The zone an inspection table's Fiducial column names is the one the
// sheet's frame marks (mitcad#7074).
mod fiducial_zones_7074_tests;
// Show Zone in Label of a view on another sheet than its parent
// (mitcad#7114).
mod zone_apart_7114_tests;
// The table and balloons of equal library parts that keep their components
// (mitcad#7319).
mod library_balloons_7319_tests;
// Assembly instructions made of an exploded view: the pages of a cabinet
// with screws, following the design with what the user did on them
// (mitcad#7285).
mod assembly_instructions_7285_tests;
// A drawing's shared text height and alternate units on every sheet, and a
// leader note's width and alignment (mitcad#8119).
mod drawing_standards_8119_tests;
// The component a sheet's views show in its title block: {part_name} and
// {sheet_part_number} (mitcad#8131).
mod sheet_part_names_8131_tests;
// A page of the Notebook, or a section of it, on a sheet (mitcad#8137).
mod notebook_page_tests;
// A table of the design's parameters on a sheet: its rows, values, names,
// files, copies and template format (mitcad#8220).
mod parameter_table_8220_tests;
