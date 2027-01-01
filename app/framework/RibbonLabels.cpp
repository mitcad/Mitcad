// SPDX-License-Identifier: MIT
#include "RibbonLabels.hpp"

#include <QChar>
#include <QCoreApplication>
#include <QSettings>
#include <QtGlobal>

#include <utility>

namespace mitcad {

namespace {

// The toolbar's buttons whose names do not fit under an icon (more than
// ten letters): a word or two that tells them apart on their tab
// (mitcad#1975, proposal P6), translated in the context RibbonLabel.
const std::pair<const char*, const char*> kShortLabels[] = {
    // Solid
    {"construct.offset_plane", QT_TRANSLATE_NOOP("RibbonLabel", "Offset")},
    {"construct.plane_angle", QT_TRANSLATE_NOOP("RibbonLabel", "Angle")},
    {"insert.component", QT_TRANSLATE_NOOP("RibbonLabel", "Insert")},
    {"insert.mesh", QT_TRANSLATE_NOOP("RibbonLabel", "Mesh")},
    {"insert.dxf", QT_TRANSLATE_NOOP("RibbonLabel", "DXF")},
    {"file.render_image", QT_TRANSLATE_NOOP("RibbonLabel", "Render")},
    // Surface and Sheet Parts
    {"surface.extrude", QT_TRANSLATE_NOOP("RibbonLabel", "Extrude")},
    {"sheet.flat_pattern", QT_TRANSLATE_NOOP("RibbonLabel", "Flat")},
    {"sheet.rules", QT_TRANSLATE_NOOP("RibbonLabel", "Rules")},
    // Build
    {"build.linear", QT_TRANSLATE_NOOP("RibbonLabel", "Linear")},
    {"build.floor_roof", QT_TRANSLATE_NOOP("RibbonLabel", "Floor/Roof")},
    {"build.spacing", QT_TRANSLATE_NOOP("RibbonLabel", "Spacing")},
    {"build.frame", QT_TRANSLATE_NOOP("RibbonLabel", "Frame")},
    {"build.parts_list", QT_TRANSLATE_NOOP("RibbonLabel", "BOM")},
    // Make
    // The Annotations window's word, whole under the icon; not a word
    // beside the Annotate group's Note (mitcad#5574: it read Notes).
    {"view.annotations", QT_TRANSLATE_NOOP("RibbonLabel", "Annotations")},
    {"inspect.print_analysis", QT_TRANSLATE_NOOP("RibbonLabel", "Analysis")},
    {"sheet.export_dxf", QT_TRANSLATE_NOOP("RibbonLabel", "Flat DXF")},
    {"make.export_face_dxf", QT_TRANSLATE_NOOP("RibbonLabel", "Face DXF")},
    {"make.split_for_bed", QT_TRANSLATE_NOOP("RibbonLabel", "Split")},
    {"make.print_regions", QT_TRANSLATE_NOOP("RibbonLabel", "Regions")},
    {"make.support_regions", QT_TRANSLATE_NOOP("RibbonLabel", "Supports")},
    {"make.print_appearance", QT_TRANSLATE_NOOP("RibbonLabel", "Appearance")},
    // Manage
    {"solid.parameters", QT_TRANSLATE_NOOP("RibbonLabel", "Parameters")},
    {"solid.configurations", QT_TRANSLATE_NOOP("RibbonLabel", "Configs")},
    {"manage.recompute_all", QT_TRANSLATE_NOOP("RibbonLabel", "Recompute")},
    {"manage.plastic_rules", QT_TRANSLATE_NOOP("RibbonLabel", "Plastic")},
    {"manage.favorite_parameters", QT_TRANSLATE_NOOP("RibbonLabel", "Published")},
    // Sketch
    {"sketch.rectangle", QT_TRANSLATE_NOOP("RibbonLabel", "Rectangle")},
    {"sketch.circle", QT_TRANSLATE_NOOP("RibbonLabel", "Circle")},
    {"sketch.arc", QT_TRANSLATE_NOOP("RibbonLabel", "Arc")},
    {"sketch.dimension", QT_TRANSLATE_NOOP("RibbonLabel", "Dimension")},
    {"sketch.fillet", QT_TRANSLATE_NOOP("RibbonLabel", "Fillet")},
    {"sketch.constraint.horizontal_vertical", QT_TRANSLATE_NOOP("RibbonLabel", "Horiz/Vert")},
    {"sketch.constraint.perpendicular", QT_TRANSLATE_NOOP("RibbonLabel", "Perpendicular")},
    {"sketch.insert_dxf", QT_TRANSLATE_NOOP("RibbonLabel", "DXF")},
    {"sketch.finish", QT_TRANSLATE_NOOP("RibbonLabel", "Finish")},
    {"sketch.cancel", QT_TRANSLATE_NOOP("RibbonLabel", "Cancel")},
    // Drawing and Cut Sheet
    {"drawing.close", QT_TRANSLATE_NOOP("RibbonLabel", "Close")},
    {"drawing.flat_pattern_view", QT_TRANSLATE_NOOP("RibbonLabel", "Flat View")},
    {"drawing.projected_view", QT_TRANSLATE_NOOP("RibbonLabel", "Projected")},
    {"drawing.auxiliary_view", QT_TRANSLATE_NOOP("RibbonLabel", "Auxiliary")},
    {"drawing.section_view", QT_TRANSLATE_NOOP("RibbonLabel", "Section")},
    {"drawing.detail_view", QT_TRANSLATE_NOOP("RibbonLabel", "Detail")},
    {"drawing.center_mark", QT_TRANSLATE_NOOP("RibbonLabel", "Center")},
    {"drawing.center_pattern", QT_TRANSLATE_NOOP("RibbonLabel", "Pattern")},
    {"drawing.edge_extension", QT_TRANSLATE_NOOP("RibbonLabel", "Extension")},
    {"drawing.model_items", QT_TRANSLATE_NOOP("RibbonLabel", "Model")},
    {"drawing.datum", QT_TRANSLATE_NOOP("RibbonLabel", "Datum")},
    {"drawing.frame", QT_TRANSLATE_NOOP("RibbonLabel", "Frame")},
    {"drawing.parts_list", QT_TRANSLATE_NOOP("RibbonLabel", "BOM")},
    {"drawing.add_parts", QT_TRANSLATE_NOOP("RibbonLabel", "Add")},
    // Weld symbols (mitcad#2350).
    {"drawing.weld", QT_TRANSLATE_NOOP("RibbonLabel", "Weld")},
    {"drawing.propose_welds", QT_TRANSLATE_NOOP("RibbonLabel", "Propose")},
    // Edge break symbols (mitcad#3793).
    {"drawing.edge_break", QT_TRANSLATE_NOOP("RibbonLabel", "Edge Break")},
    // Nesting and the cutting program (mitcad#2553).
    {"make.nest_flat_patterns", QT_TRANSLATE_NOOP("RibbonLabel", "Nest")},
    {"cut_sheet.nest", QT_TRANSLATE_NOOP("RibbonLabel", "Nest")},
    {"cut_sheet.cutting_paths", QT_TRANSLATE_NOOP("RibbonLabel", "Paths")},
    {"cut_sheet.post", QT_TRANSLATE_NOOP("RibbonLabel", "Program")},
    // Sheet parts of solids and the saw plan (app/command-notes/saw-plan.md).
    {"make.convert_sheet_parts", QT_TRANSLATE_NOOP("RibbonLabel", "To Sheet Parts")},
    {"make.saw_plan", QT_TRANSLATE_NOOP("RibbonLabel", "Saw Plan")},
    {"cut_sheet.saw_edit", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Plan")},
    {"cut_sheet.saw_compute", QT_TRANSLATE_NOOP("RibbonLabel", "Compute")},
    {"cut_sheet.saw_savings", QT_TRANSLATE_NOOP("RibbonLabel", "Savings")},
    // Manage's Libraries (mitcad#2774).
    {"tools.library_parts", QT_TRANSLATE_NOOP("RibbonLabel", "Components")},
    {"tools.publish_library", QT_TRANSLATE_NOOP("RibbonLabel", "Publish")},
    // The Library Manager (mitcad#2776).
    {"tools.library_manager", QT_TRANSLATE_NOOP("RibbonLabel", "Manager")},
    // CNC › Setup's button of the CNC Libraries window (ML1, mitcad#7226),
    // opened on its Tools tab.
    {"tools.cam_tool_library", QT_TRANSLATE_NOOP("RibbonLabel", "CNC Libraries")},
    // Manage's Share (mitcad#2777): apart from Libraries' Publish.
    {"cloud.publish_design", QT_TRANSLATE_NOOP("RibbonLabel", "Cloud")},
    // The Manage and Laser tabs' long names, elided under their icons
    // (mitcad#2791).
    {"solid.materials", QT_TRANSLATE_NOOP("RibbonLabel", "Materials")},
    {"file.design_properties", QT_TRANSLATE_NOOP("RibbonLabel", "Properties")},
    {"sheet.export_bend_table", QT_TRANSLATE_NOOP("RibbonLabel", "Bend Table")},
    // Send to a manufacturing service (mitcad#2043): the company alone, for
    // a toolbar where the user makes the menu entry a button.
    {"make.send_to_jlccnc", QT_TRANSLATE_NOOP("RibbonLabel", "JLCCNC")},
    {"sheet.send_to_jlccnc", QT_TRANSLATE_NOOP("RibbonLabel", "JLCCNC")},
    // The Assembly tab's wide Assemble group and its Insert group
    // (mitcad#2859): names too long under an icon in some languages.
    {"assemble.as_built_joint", QT_TRANSLATE_NOOP("RibbonLabel", "As-Built")},
    {"assemble.joint_origin", QT_TRANSLATE_NOOP("RibbonLabel", "Origin")},
    {"assemble.rigid_group", QT_TRANSLATE_NOOP("RibbonLabel", "Rigid")},
    {"assemble.drive_joint", QT_TRANSLATE_NOOP("RibbonLabel", "Drive")},
    {"assemble.animate_joint", QT_TRANSLATE_NOOP("RibbonLabel", "Animate")},
    {"insert.library_component", QT_TRANSLATE_NOOP("RibbonLabel", "Library")},
    // The Simulate workspace's long names (mitcad#1335): cut under their icons
    // in some languages.
    {"simulate.edit_study", QT_TRANSLATE_NOOP("RibbonLabel", "Edit")},
    {"simulate.material", QT_TRANSLATE_NOOP("RibbonLabel", "Material")},
    {"simulate.mesh_settings", QT_TRANSLATE_NOOP("RibbonLabel", "Mesh")},
    // Optimize Infill (mitcad#6068).
    {"simulate.optimize_infill", QT_TRANSLATE_NOOP("RibbonLabel", "Infill")},
    // The flow studies (mitcad#6074).
    {"simulate.flow_parameters", QT_TRANSLATE_NOOP("RibbonLabel", "Parameters")},
    {"simulate.flow_range", QT_TRANSLATE_NOOP("RibbonLabel", "Range")},
    {"simulate.keep_result", QT_TRANSLATE_NOOP("RibbonLabel", "Keep")},
    {"simulate.compare_results", QT_TRANSLATE_NOOP("RibbonLabel", "Compare")},
    {"simulate.propeller_point", QT_TRANSLATE_NOOP("RibbonLabel", "Operation")},
    {"simulate.propeller_results", QT_TRANSLATE_NOOP("RibbonLabel", "Results")},
    {"simulate.wind_turbine_point", QT_TRANSLATE_NOOP("RibbonLabel", "Operation")},
    {"simulate.wind_turbine_results", QT_TRANSLATE_NOOP("RibbonLabel", "Results")},
    {"simulate.fan_point", QT_TRANSLATE_NOOP("RibbonLabel", "Operation")},
    {"simulate.fan_results", QT_TRANSLATE_NOOP("RibbonLabel", "Results")},
    {"simulate.pump_point", QT_TRANSLATE_NOOP("RibbonLabel", "Operation")},
    {"simulate.pump_results", QT_TRANSLATE_NOOP("RibbonLabel", "Results")},
    {"simulate.airflow_results", QT_TRANSLATE_NOOP("RibbonLabel", "Results")},
    // Loudspeaker studies (mitcad#7998).
    {"simulate.loudspeaker_settings", QT_TRANSLATE_NOOP("RibbonLabel", "Settings")},
    {"simulate.loudspeaker_fit", QT_TRANSLATE_NOOP("RibbonLabel", "Fit")},
    {"simulate.loudspeaker_results", QT_TRANSLATE_NOOP("RibbonLabel", "Results")},
    {"simulate.loudspeaker_save", QT_TRANSLATE_NOOP("RibbonLabel", "Save")},
    // Aerodynamics studies (mitcad#6073, mitcad#6077).
    {"simulate.aircraft_controls", QT_TRANSLATE_NOOP("RibbonLabel", "Controls")},
    {"simulate.aircraft_balance", QT_TRANSLATE_NOOP("RibbonLabel", "Balance")},
    {"simulate.aircraft_conditions", QT_TRANSLATE_NOOP("RibbonLabel", "Conditions")},
    {"simulate.aerodynamics_results", QT_TRANSLATE_NOOP("RibbonLabel", "Results")},
    {"simulate.flight_modes", QT_TRANSLATE_NOOP("RibbonLabel", "Modes")},
    // Fatigue studies (mitcad#6150).
    {"simulate.fatigue_cycles", QT_TRANSLATE_NOOP("RibbonLabel", "Cycles")},
    {"simulate.fatigue_settings", QT_TRANSLATE_NOOP("RibbonLabel", "S-N Curve")},
    {"simulate.fatigue_results", QT_TRANSLATE_NOOP("RibbonLabel", "Results")},
    // Drop studies (mitcad#7011).
    {"simulate.drop_results", QT_TRANSLATE_NOOP("RibbonLabel", "Results")},
    // Vibration studies (mitcad#6852).
    {"simulate.vibration_damping", QT_TRANSLATE_NOOP("RibbonLabel", "Damping")},
    {"simulate.vibration_results", QT_TRANSLATE_NOOP("RibbonLabel", "Results")},
    // Bolt Preload (mitcad#3278).
    {"simulate.bolt", QT_TRANSLATE_NOOP("RibbonLabel", "Bolt")},
    // The Surface tab's Curves group (mitcad#3532); Offset Curve keeps its
    // name, Offset being Offset Plane's label on the same tab.
    {"surface.curve_on_face", QT_TRANSLATE_NOOP("RibbonLabel", "On Face")},
    {"solid.blend_curve", QT_TRANSLATE_NOOP("RibbonLabel", "Blend")},
    {"solid.intersection_curve", QT_TRANSLATE_NOOP("RibbonLabel", "Intersect")},
    // Silhouette Curve there too (mitcad#7003).
    {"surface.silhouette_curve", QT_TRANSLATE_NOOP("RibbonLabel", "Silhouette")},
    // Build › Place's Mount Component (mitcad#4345, mitcad#4453): its
    // name is elided under the icon in German.
    {"build.mount", QT_TRANSLATE_NOOP("RibbonLabel", "Mount")},
    // Sheet Parts › Modify's Bead (mitcad#4800): whole in English, but its
    // name in several languages says what the bead is in words too long
    // under an icon; the label is the name's own short word.
    {"sheet.bead", QT_TRANSLATE_NOOP("RibbonLabel", "Bead")},
    // Names that fit under the icon in English but not in some languages
    // (mitcad#4842): the label is the name in English and its short form
    // (its head noun or a common abbreviation) where the name is longer
    // than the room; the panel, the timeline, the tooltip and search keep
    // the name. Solid's Fillet shares Sketch Fillet's label.
    {"solid.revolve", QT_TRANSLATE_NOOP("RibbonLabel", "Revolve")},
    {"solid.fillet", QT_TRANSLATE_NOOP("RibbonLabel", "Fillet")},
    {"solid.chamfer", QT_TRANSLATE_NOOP("RibbonLabel", "Chamfer")},
    {"assemble.joint", QT_TRANSLATE_NOOP("RibbonLabel", "Joint")},
    {"assemble.explode", QT_TRANSLATE_NOOP("RibbonLabel", "Explode")},
    {"construct.midplane", QT_TRANSLATE_NOOP("RibbonLabel", "Midplane")},
    {"surface.patch", QT_TRANSLATE_NOOP("RibbonLabel", "Patch")},
    {"build.casework", QT_TRANSLATE_NOOP("RibbonLabel", "Casework")},
    {"build.gear_drive", QT_TRANSLATE_NOOP("RibbonLabel", "Gear Drive")},
    {"build.timber", QT_TRANSLATE_NOOP("RibbonLabel", "Timber")},
    {"build.connector", QT_TRANSLATE_NOOP("RibbonLabel", "Connector")},
    {"build.end_cap", QT_TRANSLATE_NOOP("RibbonLabel", "End Cap")},
    {"build.frame_plate", QT_TRANSLATE_NOOP("RibbonLabel", "Plate")},
    {"build.flip", QT_TRANSLATE_NOOP("RibbonLabel", "Flip")},
    {"build.rotate", QT_TRANSLATE_NOOP("RibbonLabel", "Rotate 90°")},
    {"build.cut_list", QT_TRANSLATE_NOOP("RibbonLabel", "Cut List")},
    {"build.welds", QT_TRANSLATE_NOOP("RibbonLabel", "Welds")},
    {"make.plates", QT_TRANSLATE_NOOP("RibbonLabel", "Plates")},
    {"make.cam_contour", QT_TRANSLATE_NOOP("RibbonLabel", "Contour")},
    {"manage.units", QT_TRANSLATE_NOOP("RibbonLabel", "Units")},
    {"manage.export_on_save", QT_TRANSLATE_NOOP("RibbonLabel", "On Save")},
    {"sketch.constraint.coincident", QT_TRANSLATE_NOOP("RibbonLabel", "Coincident")},
    {"sketch.constraint.tangent", QT_TRANSLATE_NOOP("RibbonLabel", "Tangent")},
    {"sketch.constraint.parallel", QT_TRANSLATE_NOOP("RibbonLabel", "Parallel")},
    {"sketch.constraint.fix", QT_TRANSLATE_NOOP("RibbonLabel", "Fix/Unfix")},
    {"drawing.base_view", QT_TRANSLATE_NOOP("RibbonLabel", "Base View")},
    {"solid.appearance", QT_TRANSLATE_NOOP("RibbonLabel", "Appearance")},
    {"view.rendered", QT_TRANSLATE_NOOP("RibbonLabel", "Rendered")},
    // Every other command's label (mitcad#5039): a user can pin any command
    // to the toolbar, and a split button shows the variant last chosen; a
    // name that fits under the icon in English but not in a language has
    // its short form there, as above. Drawing's Bend Table shares the Sheet
    // Parts' label.
    {"assemble.constraint", QT_TRANSLATE_NOOP("RibbonLabel", "Constraint Set")},
    {"assemble.contact_set", QT_TRANSLATE_NOOP("RibbonLabel", "Contact Set")},
    {"assemble.edit_options", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Options")},
    {"assemble.explode_step", QT_TRANSLATE_NOOP("RibbonLabel", "Explode Step")},
    {"assemble.flex_hang", QT_TRANSLATE_NOOP("RibbonLabel", "Let It Hang")},
    {"assemble.motion_link", QT_TRANSLATE_NOOP("RibbonLabel", "Motion Link")},
    {"assemble.motion_study", QT_TRANSLATE_NOOP("RibbonLabel", "Motion Study")},
    {"assemble.pocket_insert", QT_TRANSLATE_NOOP("RibbonLabel", "Pocket Insert")},
    {"assemble.show_position", QT_TRANSLATE_NOOP("RibbonLabel", "Show Position")},
    {"assembly.policy", QT_TRANSLATE_NOOP("RibbonLabel", "Design Policy")},
    {"build.mount_setup", QT_TRANSLATE_NOOP("RibbonLabel", "Mount Setup")},
    {"build.piping", QT_TRANSLATE_NOOP("RibbonLabel", "Piping")},
    {"build.piping_component", QT_TRANSLATE_NOOP("RibbonLabel", "Component")},
    {"build.delete", QT_TRANSLATE_NOOP("RibbonLabel", "Delete")},
    {"build.piping_edit", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Piping")},
    {"build.placement", QT_TRANSLATE_NOOP("RibbonLabel", "Placement")},
    {"build.swap_fastener", QT_TRANSLATE_NOOP("RibbonLabel", "Swap Fastener")},
    {"cloud.rights", QT_TRANSLATE_NOOP("RibbonLabel", "Rights")},
    {"comment.add", QT_TRANSLATE_NOOP("RibbonLabel", "Add To-do")},
    {"comment.retarget", QT_TRANSLATE_NOOP("RibbonLabel", "Retarget To-do")},
    {"construct.point_vertex", QT_TRANSLATE_NOOP("RibbonLabel", "Point at Vertex")},
    {"construct.tangent_plane", QT_TRANSLATE_NOOP("RibbonLabel", "Tangent Plane")},
    {"drawing.add_revision", QT_TRANSLATE_NOOP("RibbonLabel", "Add Revision")},
    {"drawing.balloon", QT_TRANSLATE_NOOP("RibbonLabel", "Balloon")},
    {"drawing.baseline", QT_TRANSLATE_NOOP("RibbonLabel", "Baseline")},
    {"drawing.bend_table", QT_TRANSLATE_NOOP("RibbonLabel", "Bend Table")},
    {"drawing.break", QT_TRANSLATE_NOOP("RibbonLabel", "Break")},
    {"drawing.centerline", QT_TRANSLATE_NOOP("RibbonLabel", "Centerline")},
    {"drawing.custom_table", QT_TRANSLATE_NOOP("RibbonLabel", "Custom Table")},
    {"drawing.fiducial", QT_TRANSLATE_NOOP("RibbonLabel", "Fiducial")},
    {"drawing.hole_callout", QT_TRANSLATE_NOOP("RibbonLabel", "Hole Callout")},
    {"drawing.hole_table", QT_TRANSLATE_NOOP("RibbonLabel", "Hole Table")},
    // Inspection Balloon and Inspection Table are wider than the room: one
    // word of each name, no other label's on the Drawing tab (mitcad#7123;
    // Balloon is the Bill of Materials' balloon's).
    //: The caption of Inspection Balloon under its toolbar icon, beside Balloon: not the same word as Balloon's.
    {"drawing.inspection_balloon", QT_TRANSLATE_NOOP("RibbonLabel", "Inspection")},
    //: The caption of Inspection Table under its toolbar icon, beside Hole Table, Bend Table and Custom Table.
    {"drawing.inspection_table", QT_TRANSLATE_NOOP("RibbonLabel", "Table")},
    //: The caption of Notebook Page under its toolbar icon, on the Drawing tab: a page of the design's Notebook.
    {"drawing.notebook_page", QT_TRANSLATE_NOOP("RibbonLabel", "Page")},
    //: The caption of Parameter Table under its toolbar icon, on the Drawing tab, beside Hole Table, Bend Table and Custom Table: a table of the design's parameters.
    {"drawing.parameter_table", QT_TRANSLATE_NOOP("RibbonLabel", "Parameters")},
    {"drawing.ordinate", QT_TRANSLATE_NOOP("RibbonLabel", "Ordinate")},
    {"drawing.snap_grid", QT_TRANSLATE_NOOP("RibbonLabel", "Snap to Grid")},
    {"edit.invert_selection", QT_TRANSLATE_NOOP("RibbonLabel", "Invert Selection")},
    {"edit.redo", QT_TRANSLATE_NOOP("RibbonLabel", "Redo")},
    {"edit.repeat", QT_TRANSLATE_NOOP("RibbonLabel", "Repeat")},
    {"edit.undo", QT_TRANSLATE_NOOP("RibbonLabel", "Undo")},
    {"file.close_project", QT_TRANSLATE_NOOP("RibbonLabel", "Close Project")},
    {"file.create_drawing", QT_TRANSLATE_NOOP("RibbonLabel", "Create Drawing")},
    {"file.drawing_book", QT_TRANSLATE_NOOP("RibbonLabel", "Drawing Book")},
    {"file.export_drawing", QT_TRANSLATE_NOOP("RibbonLabel", "Export Drawing")},
    {"file.new_design", QT_TRANSLATE_NOOP("RibbonLabel", "Quick New")},
    {"file.new_project", QT_TRANSLATE_NOOP("RibbonLabel", "New Project")},
    {"file.new_with_preset", QT_TRANSLATE_NOOP("RibbonLabel", "New Design")},
    {"file.open_project", QT_TRANSLATE_NOOP("RibbonLabel", "Open Project")},
    {"file.open_remote", QT_TRANSLATE_NOOP("RibbonLabel", "Open from Git")},
    {"file.project_settings", QT_TRANSLATE_NOOP("RibbonLabel", "Project Settings")},
    {"file.save_as", QT_TRANSLATE_NOOP("RibbonLabel", "Save As")},
    {"file.save_to_project", QT_TRANSLATE_NOOP("RibbonLabel", "Save to Project")},
    {"file.sync", QT_TRANSLATE_NOOP("RibbonLabel", "Sync")},
    {"file.version_history", QT_TRANSLATE_NOOP("RibbonLabel", "Version History")},
    {"file.web_viewer", QT_TRANSLATE_NOOP("RibbonLabel", "Web Viewer")},
    {"help.leave_tutorial", QT_TRANSLATE_NOOP("RibbonLabel", "Leave Tutorial")},
    {"help.my_reports", QT_TRANSLATE_NOOP("RibbonLabel", "My Reports")},
    {"help.send_feedback", QT_TRANSLATE_NOOP("RibbonLabel", "Send Feedback")},
    {"help.tutorials", QT_TRANSLATE_NOOP("RibbonLabel", "Tutorials")},
    {"help.user_guide", QT_TRANSLATE_NOOP("RibbonLabel", "User Guide")},
    {"insert.board", QT_TRANSLATE_NOOP("RibbonLabel", "Insert Board")},
    {"insert.point_cloud", QT_TRANSLATE_NOOP("RibbonLabel", "Point Cloud")},
    {"insert.points", QT_TRANSLATE_NOOP("RibbonLabel", "Insert Points")},
    {"insert.svg", QT_TRANSLATE_NOOP("RibbonLabel", "Insert SVG")},
    // The placement panel of Insert SVG (mitcad#5709), on no toolbar but
    // pinnable: the same short form as Insert SVG.
    {"insert.svg_place", QT_TRANSLATE_NOOP("RibbonLabel", "Insert SVG")},
    {"inspect.center_of_mass", QT_TRANSLATE_NOOP("RibbonLabel", "Center of Mass")},
    {"inspect.curvature_map", QT_TRANSLATE_NOOP("RibbonLabel", "Curvature Map")},
    {"inspect.draft_analysis", QT_TRANSLATE_NOOP("RibbonLabel", "Draft Analysis")},
    {"inspect.interference", QT_TRANSLATE_NOOP("RibbonLabel", "Interference")},
    {"inspect.manufacturing_check", QT_TRANSLATE_NOOP("RibbonLabel", "Make Check")},
    {"inspect.terrain_volume", QT_TRANSLATE_NOOP("RibbonLabel", "Terrain Volume")},
    // Its name, Wing Parameter, is wider than the room, and "Wing" is the
    // Wing command's on the Solid tab (mitcad#7926); Parameters is on Manage.
    //: The caption of Wing Parameter under its toolbar icon, on the same tab as Wing: one parameter, in the singular.
    {"inspect.wing_parameter", QT_TRANSLATE_NOOP("RibbonLabel", "Parameter")},
    {"inspect.zebra", QT_TRANSLATE_NOOP("RibbonLabel", "Zebra")},
    {"make.cam_chamfer_2d", QT_TRANSLATE_NOOP("RibbonLabel", "2D Chamfer")},
    {"make.cam_deburr", QT_TRANSLATE_NOOP("RibbonLabel", "Deburr")},
    {"make.cam_facing", QT_TRANSLATE_NOOP("RibbonLabel", "Facing")},
    {"make.cam_helical_bore", QT_TRANSLATE_NOOP("RibbonLabel", "Helical Bore")},
    {"make.cam_thread_mill", QT_TRANSLATE_NOOP("RibbonLabel", "Thread Mill")},
    {"make.cam_nest_parts", QT_TRANSLATE_NOOP("RibbonLabel", "Nest Parts")},
    {"make.cam_pattern", QT_TRANSLATE_NOOP("RibbonLabel", "New Pattern")},
    {"make.cam_pocket", QT_TRANSLATE_NOOP("RibbonLabel", "Pocket")},
    {"make.cam_points_profile", QT_TRANSLATE_NOOP("RibbonLabel", "Points Profile")},
    {"make.cam_post", QT_TRANSLATE_NOOP("RibbonLabel", "Post Process")},
    {"make.cam_raster_finish", QT_TRANSLATE_NOOP("RibbonLabel", "Raster Finishing")},
    {"make.cam_rest", QT_TRANSLATE_NOOP("RibbonLabel", "Rest Machining")},
    // Its name, Round Finishing, is a pixel wider than the room: the name's
    // first word, no other label's on the CNC tab (mitcad#6279).
    //: The caption of Round Finishing under its toolbar icon: finishing in passes round a center.
    {"make.cam_round_finish", QT_TRANSLATE_NOOP("RibbonLabel", "Round")},
    {"make.cam_slope_finish", QT_TRANSLATE_NOOP("RibbonLabel", "Slope Finish")},
    {"make.cam_turn_drill", QT_TRANSLATE_NOOP("RibbonLabel", "Turn Drill")},
    {"make.cam_trace", QT_TRANSLATE_NOOP("RibbonLabel", "Trace")},
    {"make.cam_turn_face", QT_TRANSLATE_NOOP("RibbonLabel", "Turn Facing")},
    {"make.cam_turn_finish", QT_TRANSLATE_NOOP("RibbonLabel", "Turn Finishing")},
    {"make.cam_turn_groove", QT_TRANSLATE_NOOP("RibbonLabel", "Grooving")},
    {"make.cam_turn_part_off", QT_TRANSLATE_NOOP("RibbonLabel", "Parting Off")},
    {"make.cam_turn_thread", QT_TRANSLATE_NOOP("RibbonLabel", "Threading")},
    {"make.cam_v_carve", QT_TRANSLATE_NOOP("RibbonLabel", "V-Carve")},
    {"make.cam_inlay", QT_TRANSLATE_NOOP("RibbonLabel", "Inlay")},
    {"make.cam_texture", QT_TRANSLATE_NOOP("RibbonLabel", "Texture")},
    {"make.datum_label", QT_TRANSLATE_NOOP("RibbonLabel", "Datum Label")},
    {"make.hole_callout", QT_TRANSLATE_NOOP("RibbonLabel", "Hole Callout")},
    {"make.material_note", QT_TRANSLATE_NOOP("RibbonLabel", "Material Note")},
    {"make.process_note", QT_TRANSLATE_NOOP("RibbonLabel", "Process Note")},
    {"sheet.bend_order", QT_TRANSLATE_NOOP("RibbonLabel", "Bend Order")},
    {"sheet.contour_flange", QT_TRANSLATE_NOOP("RibbonLabel", "Contour Flange")},
    {"sheet.contour_roll", QT_TRANSLATE_NOOP("RibbonLabel", "Contour Roll")},
    {"sheet.swept_flange", QT_TRANSLATE_NOOP("RibbonLabel", "Swept Flange")},
    {"sheet.corner_relief", QT_TRANSLATE_NOOP("RibbonLabel", "Corner Relief")},
    {"sheet.corner_round", QT_TRANSLATE_NOOP("RibbonLabel", "Corner Round")},
    {"sheet.corner_seam", QT_TRANSLATE_NOOP("RibbonLabel", "Corner Seam")},
    {"sheet.folding", QT_TRANSLATE_NOOP("RibbonLabel", "Folding")},
    {"sheet.cut", QT_TRANSLATE_NOOP("RibbonLabel", "Sheet Cut")},
    {"sheet.edit_rules", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Sheet Rules")},
    {"sheet.export_die_line", QT_TRANSLATE_NOOP("RibbonLabel", "Export Die Line")},
    {"sheet.flat_pack", QT_TRANSLATE_NOOP("RibbonLabel", "Flat Pack")},
    {"sheet.glue_flap", QT_TRANSLATE_NOOP("RibbonLabel", "Glue Flap")},
    {"sheet.hem", QT_TRANSLATE_NOOP("RibbonLabel", "Hem")},
    {"sheet.insert_parts", QT_TRANSLATE_NOOP("RibbonLabel", "Sheet Parts")},
    {"sheet.kerf_bend", QT_TRANSLATE_NOOP("RibbonLabel", "Kerf Bend")},
    {"sheet.lofted_flange", QT_TRANSLATE_NOOP("RibbonLabel", "Lofted Flange")},
    {"sheet.punch", QT_TRANSLATE_NOOP("RibbonLabel", "Punch")},
    {"sheet.refold", QT_TRANSLATE_NOOP("RibbonLabel", "Refold")},
    {"sheet.standard_box", QT_TRANSLATE_NOOP("RibbonLabel", "Standard Box")},
    {"sheet.t_nut_slot", QT_TRANSLATE_NOOP("RibbonLabel", "T-Nut Slot")},
    {"sketch.arc_tangent", QT_TRANSLATE_NOOP("RibbonLabel", "Tangent Arc")},
    {"sketch.blend_curve", QT_TRANSLATE_NOOP("RibbonLabel", "Blend Curve")},
    {"sketch.cancel_block", QT_TRANSLATE_NOOP("RibbonLabel", "Cancel Block")},
    {"sketch.centerline", QT_TRANSLATE_NOOP("RibbonLabel", "Centerline")},
    {"sketch.chamfer", QT_TRANSLATE_NOOP("RibbonLabel", "Sketch Chamfer")},
    {"sketch.circle_2pt", QT_TRANSLATE_NOOP("RibbonLabel", "2-Point Circle")},
    {"sketch.circle_3pt", QT_TRANSLATE_NOOP("RibbonLabel", "3-Point Circle")},
    {"sketch.circle_printable", QT_TRANSLATE_NOOP("RibbonLabel", "Printable Circle")},
    {"sketch.circular_pattern", QT_TRANSLATE_NOOP("RibbonLabel", "Circular Pattern")},
    {"sketch.circular_pattern_3d", QT_TRANSLATE_NOOP("RibbonLabel", "Circular Pattern")},
    {"sketch.conic", QT_TRANSLATE_NOOP("RibbonLabel", "Conic Curve")},
    {"sketch.constraint.collinear", QT_TRANSLATE_NOOP("RibbonLabel", "Collinear")},
    {"sketch.constraint.concentric", QT_TRANSLATE_NOOP("RibbonLabel", "Concentric")},
    {"sketch.construction", QT_TRANSLATE_NOOP("RibbonLabel", "Construction")},
    {"sketch.create_block", QT_TRANSLATE_NOOP("RibbonLabel", "Create Block")},
    {"sketch.cut", QT_TRANSLATE_NOOP("RibbonLabel", "Cut")},
    {"sketch.cycle_arcs", QT_TRANSLATE_NOOP("RibbonLabel", "Cycle Arcs")},
    {"sketch.cycle_circles", QT_TRANSLATE_NOOP("RibbonLabel", "Cycle Circles")},
    {"sketch.cycle_lines", QT_TRANSLATE_NOOP("RibbonLabel", "Cycle Lines")},
    {"sketch.edit_block", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Block")},
    {"sketch.edit_code", QT_TRANSLATE_NOOP("RibbonLabel", "Edit QR Code")},
    {"sketch.edit_offset", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Offset")},
    {"sketch.edit_pattern", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Pattern")},
    {"sketch.edit_rho", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Rho")},
    {"sketch.edit_text", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Text")},
    {"sketch.equal_spacing", QT_TRANSLATE_NOOP("RibbonLabel", "Equal Spacing")},
    {"sketch.equation_curve", QT_TRANSLATE_NOOP("RibbonLabel", "Equation Curve")},
    {"sketch.explode_block", QT_TRANSLATE_NOOP("RibbonLabel", "Explode Block")},
    {"sketch.explode_text", QT_TRANSLATE_NOOP("RibbonLabel", "Explode Text")},
    {"sketch.extend_to_meet", QT_TRANSLATE_NOOP("RibbonLabel", "Extend to Meet")},
    {"sketch.fade_bodies", QT_TRANSLATE_NOOP("RibbonLabel", "Fade Bodies")},
    {"sketch.finish_block", QT_TRANSLATE_NOOP("RibbonLabel", "Finish Block")},
    {"sketch.insert_block", QT_TRANSLATE_NOOP("RibbonLabel", "Insert Block")},
    {"sketch.insert_points", QT_TRANSLATE_NOOP("RibbonLabel", "Insert Points")},
    {"sketch.insert_svg", QT_TRANSLATE_NOOP("RibbonLabel", "Insert SVG")},
    {"sketch.line_midpoint", QT_TRANSLATE_NOOP("RibbonLabel", "Midpoint Line")},
    {"sketch.mirror", QT_TRANSLATE_NOOP("RibbonLabel", "Mirror")},
    {"sketch.mirror_3d", QT_TRANSLATE_NOOP("RibbonLabel", "Mirror")},
    {"sketch.move", QT_TRANSLATE_NOOP("RibbonLabel", "Move/Copy")},
    {"sketch.parameters", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Parameters")},
    {"sketch.place_text", QT_TRANSLATE_NOOP("RibbonLabel", "Text")},
    {"sketch.polygon_edge", QT_TRANSLATE_NOOP("RibbonLabel", "Edge Polygon")},
    {"sketch.project_again", QT_TRANSLATE_NOOP("RibbonLabel", "Project Again")},
    {"sketch.projection_link", QT_TRANSLATE_NOOP("RibbonLabel", "Projection Link")},
    {"sketch.scale", QT_TRANSLATE_NOOP("RibbonLabel", "Sketch Scale")},
    {"sketch.slot_overall", QT_TRANSLATE_NOOP("RibbonLabel", "Overall Slot")},
    {"sketch.spline", QT_TRANSLATE_NOOP("RibbonLabel", "Fit Point Spline")},
    {"sketch.split", QT_TRANSLATE_NOOP("RibbonLabel", "Split at Point")},
    {"sketch.trace_image", QT_TRANSLATE_NOOP("RibbonLabel", "Trace Image")},
    {"solid.belt_drive", QT_TRANSLATE_NOOP("RibbonLabel", "Belt Drive")},
    {"solid.bend_again", QT_TRANSLATE_NOOP("RibbonLabel", "Bend Again")},
    {"solid.bend_board", QT_TRANSLATE_NOOP("RibbonLabel", "Bend Board")},
    {"solid.boundary_fill", QT_TRANSLATE_NOOP("RibbonLabel", "Boundary Fill")},
    {"solid.box", QT_TRANSLATE_NOOP("RibbonLabel", "Box")},
    {"solid.cell_grid", QT_TRANSLATE_NOOP("RibbonLabel", "Cell Grid")},
    {"solid.circular_pattern", QT_TRANSLATE_NOOP("RibbonLabel", "Circular Pattern")},
    {"solid.clone_body", QT_TRANSLATE_NOOP("RibbonLabel", "Clone Body")},
    {"solid.convert_mesh", QT_TRANSLATE_NOOP("RibbonLabel", "Convert Mesh")},
    {"solid.delete_face", QT_TRANSLATE_NOOP("RibbonLabel", "Delete Face")},
    {"solid.dogbone", QT_TRANSLATE_NOOP("RibbonLabel", "Dogbone")},
    {"solid.draft", QT_TRANSLATE_NOOP("RibbonLabel", "Draft")},
    {"solid.emboss", QT_TRANSLATE_NOOP("RibbonLabel", "Emboss")},
    {"solid.envelope", QT_TRANSLATE_NOOP("RibbonLabel", "Envelope")},
    {"solid.fill_cavity", QT_TRANSLATE_NOOP("RibbonLabel", "Fill Cavity")},
    {"solid.fillet_radius", QT_TRANSLATE_NOOP("RibbonLabel", "Fillet Radius")},
    {"solid.flatten_board", QT_TRANSLATE_NOOP("RibbonLabel", "Flatten Board")},
    {"solid.flex", QT_TRANSLATE_NOOP("RibbonLabel", "Flex")},
    {"solid.form_bridge", QT_TRANSLATE_NOOP("RibbonLabel", "Bridge")},
    {"solid.form_edit", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Form")},
    {"solid.form_fill_hole", QT_TRANSLATE_NOOP("RibbonLabel", "Fill Hole")},
    {"solid.gear", QT_TRANSLATE_NOOP("RibbonLabel", "Gear")},
    {"solid.gear_pair", QT_TRANSLATE_NOOP("RibbonLabel", "Gear Pair")},
    {"solid.helix_curve", QT_TRANSLATE_NOOP("RibbonLabel", "Helix Curve")},
    {"solid.kerf_cuts", QT_TRANSLATE_NOOP("RibbonLabel", "Kerf Cuts")},
    {"solid.living_hinge", QT_TRANSLATE_NOOP("RibbonLabel", "Living Hinge")},
    {"solid.loft", QT_TRANSLATE_NOOP("RibbonLabel", "Loft")},
    {"solid.mesh_align", QT_TRANSLATE_NOOP("RibbonLabel", "Align Mesh")},
    // Combine Meshes, a button of the Mesh tab (mitcad#5250): its name is
    // too long under the icon; the Mesh tab has no other Combine.
    {"solid.mesh_combine", QT_TRANSLATE_NOOP("RibbonLabel", "Combine")},
    {"solid.mesh_decimate", QT_TRANSLATE_NOOP("RibbonLabel", "Decimate Mesh")},
    {"solid.mesh_fit_surface", QT_TRANSLATE_NOOP("RibbonLabel", "Fit Surface")},
    {"solid.mesh_offset", QT_TRANSLATE_NOOP("RibbonLabel", "Offset Mesh")},
    {"solid.mesh_plane_cut", QT_TRANSLATE_NOOP("RibbonLabel", "Plane Cut")},
    {"solid.mesh_remove", QT_TRANSLATE_NOOP("RibbonLabel", "Remove Region")},
    {"solid.mesh_repair", QT_TRANSLATE_NOOP("RibbonLabel", "Repair Mesh")},
    {"solid.mesh_section", QT_TRANSLATE_NOOP("RibbonLabel", "Mesh Section")},
    {"solid.mesh_segment", QT_TRANSLATE_NOOP("RibbonLabel", "Segment Mesh")},
    {"solid.mesh_smooth", QT_TRANSLATE_NOOP("RibbonLabel", "Smooth Mesh")},
    {"solid.mirror", QT_TRANSLATE_NOOP("RibbonLabel", "Mirror")},
    {"solid.move", QT_TRANSLATE_NOOP("RibbonLabel", "Move/Copy")},
    {"solid.move_face", QT_TRANSLATE_NOOP("RibbonLabel", "Move Face")},
    {"solid.offset_face", QT_TRANSLATE_NOOP("RibbonLabel", "Offset Face")},
    {"solid.panelize", QT_TRANSLATE_NOOP("RibbonLabel", "Panelize")},
    {"solid.path_pattern", QT_TRANSLATE_NOOP("RibbonLabel", "Pattern on Path")},
    {"solid.plastic", QT_TRANSLATE_NOOP("RibbonLabel", "Plastic Feature")},
    {"solid.pulley", QT_TRANSLATE_NOOP("RibbonLabel", "Pulley")},
    {"solid.radial_dimension", QT_TRANSLATE_NOOP("RibbonLabel", "Radial")},
    {"solid.replace_face", QT_TRANSLATE_NOOP("RibbonLabel", "Replace Face")},
    {"solid.rib", QT_TRANSLATE_NOOP("RibbonLabel", "Rib")},
    {"solid.router_edge", QT_TRANSLATE_NOOP("RibbonLabel", "Router Edge")},
    {"solid.shaft_groove", QT_TRANSLATE_NOOP("RibbonLabel", "Shaft Groove")},
    {"solid.shaft_spline", QT_TRANSLATE_NOOP("RibbonLabel", "Shaft Spline")},
    {"solid.split_body", QT_TRANSLATE_NOOP("RibbonLabel", "Split Body")},
    {"solid.split_face", QT_TRANSLATE_NOOP("RibbonLabel", "Split Face")},
    {"solid.sweep", QT_TRANSLATE_NOOP("RibbonLabel", "Sweep")},
    {"solid.table_pattern", QT_TRANSLATE_NOOP("RibbonLabel", "Table Pattern")},
    {"solid.web", QT_TRANSLATE_NOOP("RibbonLabel", "Web")},
    {"surface.blend", QT_TRANSLATE_NOOP("RibbonLabel", "Blend Surface")},
    {"surface.fair", QT_TRANSLATE_NOOP("RibbonLabel", "Fair Surface")},
    {"surface.flatten", QT_TRANSLATE_NOOP("RibbonLabel", "Flatten")},
    {"surface.helix", QT_TRANSLATE_NOOP("RibbonLabel", "Surface Helix")},
    {"surface.loft", QT_TRANSLATE_NOOP("RibbonLabel", "Surface Loft")},
    {"surface.match", QT_TRANSLATE_NOOP("RibbonLabel", "Match Surface")},
    {"surface.midsurface", QT_TRANSLATE_NOOP("RibbonLabel", "Midsurface")},
    {"surface.offset", QT_TRANSLATE_NOOP("RibbonLabel", "Offset Surface")},
    {"surface.rebuild", QT_TRANSLATE_NOOP("RibbonLabel", "Rebuild Surface")},
    {"surface.reverse_normal", QT_TRANSLATE_NOOP("RibbonLabel", "Reverse Normal")},
    {"surface.revolve", QT_TRANSLATE_NOOP("RibbonLabel", "Surface Revolve")},
    {"surface.ruled", QT_TRANSLATE_NOOP("RibbonLabel", "Ruled Surface")},
    {"surface.stitch", QT_TRANSLATE_NOOP("RibbonLabel", "Stitch")},
    {"surface.sweep", QT_TRANSLATE_NOOP("RibbonLabel", "Surface Sweep")},
    {"surface.unstitch", QT_TRANSLATE_NOOP("RibbonLabel", "Unstitch")},
    {"surface.untrim", QT_TRANSLATE_NOOP("RibbonLabel", "Untrim")},
    {"tools.libraries", QT_TRANSLATE_NOOP("RibbonLabel", "Library Sources")},
    {"tools.macro_record", QT_TRANSLATE_NOOP("RibbonLabel", "Record Macro")},
    {"tools.macro_save", QT_TRANSLATE_NOOP("RibbonLabel", "Save Macro")},
    {"tools.macro_stop", QT_TRANSLATE_NOOP("RibbonLabel", "Stop Recording")},
    {"tools.material_library", QT_TRANSLATE_NOOP("RibbonLabel", "Material Library")},
    {"tools.printer_library", QT_TRANSLATE_NOOP("RibbonLabel", "Printer Library")},
    {"tools.process_library", QT_TRANSLATE_NOOP("RibbonLabel", "Process Library")},
    {"tools.run_script", QT_TRANSLATE_NOOP("RibbonLabel", "Run Script")},
    {"tools.sheet_rules_library", QT_TRANSLATE_NOOP("RibbonLabel", "Rules Library")},
    {"tools.thread_library", QT_TRANSLATE_NOOP("RibbonLabel", "Thread Library")},
    {"view.back", QT_TRANSLATE_NOOP("RibbonLabel", "Back View")},
    {"view.body_cycle_highlight", QT_TRANSLATE_NOOP("RibbonLabel", "Highlight Only")},
    {"view.bottom", QT_TRANSLATE_NOOP("RibbonLabel", "Bottom View")},
    {"view.comment_pins", QT_TRANSLATE_NOOP("RibbonLabel", "To-do Pins")},
    {"view.cycle_bodies", QT_TRANSLATE_NOOP("RibbonLabel", "Cycle Bodies")},
    {"view.end_body_cycle", QT_TRANSLATE_NOOP("RibbonLabel", "End Cycle")},
    {"view.find_in_design", QT_TRANSLATE_NOOP("RibbonLabel", "Find in Design")},
    {"view.fit", QT_TRANSLATE_NOOP("RibbonLabel", "Fit")},
    {"view.front", QT_TRANSLATE_NOOP("RibbonLabel", "Front View")},
    {"view.full_screen", QT_TRANSLATE_NOOP("RibbonLabel", "Full Screen")},
    {"view.grid", QT_TRANSLATE_NOOP("RibbonLabel", "Layout Grid")},
    {"view.grid_settings", QT_TRANSLATE_NOOP("RibbonLabel", "Grid Settings")},
    {"view.home", QT_TRANSLATE_NOOP("RibbonLabel", "Home")},
    {"view.invert_visibility", QT_TRANSLATE_NOOP("RibbonLabel", "Invert Visibility")},
    {"view.iso", QT_TRANSLATE_NOOP("RibbonLabel", "Isometric View")},
    {"view.left", QT_TRANSLATE_NOOP("RibbonLabel", "Left View")},
    {"view.look_at", QT_TRANSLATE_NOOP("RibbonLabel", "Look At")},
    {"view.orthographic", QT_TRANSLATE_NOOP("RibbonLabel", "Orthographic")},
    {"view.perspective", QT_TRANSLATE_NOOP("RibbonLabel", "Perspective")},
    {"view.property_sets", QT_TRANSLATE_NOOP("RibbonLabel", "Property Sets")},
    {"view.reset_home", QT_TRANSLATE_NOOP("RibbonLabel", "Reset Home")},
    {"view.right", QT_TRANSLATE_NOOP("RibbonLabel", "Right View")},
    {"view.search_timeline", QT_TRANSLATE_NOOP("RibbonLabel", "Search Timeline")},
    {"view.show_construction", QT_TRANSLATE_NOOP("RibbonLabel", "Construction")},
    {"view.show_origins", QT_TRANSLATE_NOOP("RibbonLabel", "Origins")},
    {"view.snap_grid", QT_TRANSLATE_NOOP("RibbonLabel", "Snap to Grid")},
    {"view.space_mouse_lock_rotation", QT_TRANSLATE_NOOP("RibbonLabel", "Lock Rotation")},
    {"view.style.translucent", QT_TRANSLATE_NOOP("RibbonLabel", "Translucent")},
    {"view.style.wireframe", QT_TRANSLATE_NOOP("RibbonLabel", "Wireframe")},
    {"view.timeline", QT_TRANSLATE_NOOP("RibbonLabel", "Timeline")},
    {"view.toggle_visibility", QT_TRANSLATE_NOOP("RibbonLabel", "Hide/Show")},
    {"view.toolbar_panel", QT_TRANSLATE_NOOP("RibbonLabel", "Toolbar Panel")},
    {"view.top", QT_TRANSLATE_NOOP("RibbonLabel", "Top View")},
    {"view.turn_left", QT_TRANSLATE_NOOP("RibbonLabel", "Turn View Left")},
    {"view.turn_right", QT_TRANSLATE_NOOP("RibbonLabel", "Turn View Right")},
    {"view.turn_up", QT_TRANSLATE_NOOP("RibbonLabel", "Turn View Up")},
    {"view.turntable", QT_TRANSLATE_NOOP("RibbonLabel", "Turntable")},
    {"view.unisolate", QT_TRANSLATE_NOOP("RibbonLabel", "Unisolate")},
    {"window.new", QT_TRANSLATE_NOOP("RibbonLabel", "New Window")},
    {"window.next_design", QT_TRANSLATE_NOOP("RibbonLabel", "Next Design")},
    {"window.next_tab", QT_TRANSLATE_NOOP("RibbonLabel", "Next Tab")},
    {"window.open_designs", QT_TRANSLATE_NOOP("RibbonLabel", "Open Designs")},
    {"window.previous_tab", QT_TRANSLATE_NOOP("RibbonLabel", "Previous Tab")},
    // The 3D sketch's Edit Pattern commands share the sketch's label; Wrap
    // Body and Preferences' Git page fit under the icon in English only.
    {"sketch.edit_mirror_3d", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Pattern")},
    {"sketch.edit_rectangular_pattern_3d", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Pattern")},
    {"sketch.edit_circular_pattern_3d", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Pattern")},
    {"sketch.move_3d", QT_TRANSLATE_NOOP("RibbonLabel", "Move/Copy")},
    {"solid.wrap_body", QT_TRANSLATE_NOOP("RibbonLabel", "Wrap Body")},
    {"tools.preferences.cloud", QT_TRANSLATE_NOOP("RibbonLabel", "Preferences: Git")},
    // Surface's Projected Curve (mitcad#4962), as the curves above.
    {"solid.projected_curve", QT_TRANSLATE_NOOP("RibbonLabel", "Projected Curve")},
    // View › Zoom to Scale… (mitcad#5164) pinned to the toolbar: the name,
    // a shorter "to scale" where the name does not fit under the icon.
    {"view.zoom_to_scale", QT_TRANSLATE_NOOP("RibbonLabel", "Zoom to Scale")},
    // Optimize Design… beside Properties in Manage › Design (mitcad#5143).
    {"file.optimize_design", QT_TRANSLATE_NOOP("RibbonLabel", "Optimize")},
    // Select Parent and Select Child (mitcad#5212) pinned to the toolbar:
    // the name, a shorter form ("Parent", "Child") where the name does not
    // fit under the icon.
    {"view.select_parent", QT_TRANSLATE_NOOP("RibbonLabel", "Select Parent")},
    {"view.select_child", QT_TRANSLATE_NOOP("RibbonLabel", "Select Child")},
    // The Mode's commands on the toolbar (mitcad#5279): Cycle Mode's name
    // and the names of Play and Joints (movementLevelName, which
    // tools/command-labels does not read) were too wide under an icon in
    // some languages.
    {"assemble.mode_cycle", QT_TRANSLATE_NOOP("RibbonLabel", "Cycle")},
    {"assemble.mode_play", QT_TRANSLATE_NOOP("RibbonLabel", "Play")},
    {"assemble.mode_joints", QT_TRANSLATE_NOOP("RibbonLabel", "Joints")},
    // Simplify Spline in the sketch's Modify group (mitcad#5550): the name,
    // or its verb ("Simplify") where the name does not fit under the icon.
    {"sketch.simplify_spline", QT_TRANSLATE_NOOP("RibbonLabel", "Simplify Spline")},
    // View › Show's finer kinds (mitcad#5530) pinned to the toolbar: names
    // too long under an icon in several languages get a short form of their
    // own in English too (the head noun, 2D for planar), so that a language
    // translates the short word and not the name; Model Annotations, whose
    // name tells it apart from the Annotations window in the search, is
    // the common abbreviation. Joints shares the Mode's Joints label, which
    // the languages shorten where the name is too long.
    {"view.show_joints", QT_TRANSLATE_NOOP("RibbonLabel", "Joints")},
    {"view.show_planar_sketches", QT_TRANSLATE_NOOP("RibbonLabel", "2D Sketches")},
    {"view.show_surface_bodies", QT_TRANSLATE_NOOP("RibbonLabel", "Surfaces")},
    {"view.show_mesh_bodies", QT_TRANSLATE_NOOP("RibbonLabel", "Meshes")},
    {"view.show_annotations", QT_TRANSLATE_NOOP("RibbonLabel", "Annot.")},
    // The drawing view sketch's commands (mitcad#5811, mitcad#5882), Finish
    // Sketch and Cancel Sketch in Drawing › Geometry, the others in Sketch ›
    // Modify (mitcad#6869): whole in English, but Hatch Fill, Finish Sketch
    // and Cancel Sketch were too wide under the icon in 15 languages. The
    // label is the name in English and a shorter form of it where the name
    // does not fit: a verb ("Finish"), or for the hatch one that is not the
    // drawing's own Hatch (mitcad#6451).
    {"drawing.sketch_hatch", QT_TRANSLATE_NOOP("RibbonLabel", "Hatch Fill")},
    {"drawing.sketch_finish", QT_TRANSLATE_NOOP("RibbonLabel", "Finish Sketch")},
    {"drawing.sketch_cancel", QT_TRANSLATE_NOOP("RibbonLabel", "Cancel Sketch")},
    // The drafting commands' names over or near the room (mitcad#6414).
    // Plot Style Tables… is whole in English in Segoe UI only, so its label
    // is shorter in English too. Each label takes at most nine tenths of the
    // room (ribbon_label_fit's kRoomyLabels).
    {"drawing.plot_style_tables", QT_TRANSLATE_NOOP("RibbonLabel", "Plot Styles")},
    {"drawing.sketch_line_type", QT_TRANSLATE_NOOP("RibbonLabel", "Line Type")},
    {"drawing.sketch_delete", QT_TRANSLATE_NOOP("RibbonLabel", "Delete")},
    // Sketch Mode and its tab's constraints; those the Design sketch has
    // too share its labels.
    {"drafting.sketch_mode", QT_TRANSLATE_NOOP("RibbonLabel", "Sketch Mode")},
    {"drafting.constraint_horizontal", QT_TRANSLATE_NOOP("RibbonLabel", "Horizontal")},
    {"drafting.constraint_vertical", QT_TRANSLATE_NOOP("RibbonLabel", "Vertical")},
    {"drafting.constraint_parallel", QT_TRANSLATE_NOOP("RibbonLabel", "Parallel")},
    {"drafting.constraint_perpendicular", QT_TRANSLATE_NOOP("RibbonLabel", "Perpendicular")},
    {"drafting.constraint_concentric", QT_TRANSLATE_NOOP("RibbonLabel", "Concentric")},
    {"drafting.constraint_collinear", QT_TRANSLATE_NOOP("RibbonLabel", "Collinear")},
    {"drafting.delete_constraints", QT_TRANSLATE_NOOP("RibbonLabel", "Delete")},
    // The sketch repair commands in Sketch › Modify (mitcad#5835,
    // mitcad#5942): whole in English, but Join Open Ends, Merge Regions and
    // Check Sketch were too wide under the icon in 27 languages (55 labels).
    // The label is the name in English (without the dots of Join Open
    // Ends…) and the name's verb, or the verb and a short noun, where the
    // name does not fit.
    {"sketch.join_open_ends", QT_TRANSLATE_NOOP("RibbonLabel", "Join Open Ends")},
    {"sketch.merge_regions", QT_TRANSLATE_NOOP("RibbonLabel", "Merge Regions")},
    {"sketch.check", QT_TRANSLATE_NOOP("RibbonLabel", "Check Sketch")},
    // Drawing Sketch in Drawing › Geometry (mitcad#5811, mitcad#6221): whole
    // in English, but too wide under the icon in six languages. The label is
    // the name in English and where it fits, else a shorter form of it (its
    // head noun, Sketch, in the language's word).
    {"drawing.sketch", QT_TRANSLATE_NOOP("RibbonLabel", "Drawing Sketch")},
    // The Simulate workspace's Thermal Settings and Heat Generation: whole in
    // English in Segoe UI only, so their labels are shorter in English too,
    // at most nine tenths of the room in every language (ribbon_label_fit's
    // kRoomyLabels). The rest are whole in English; their label is the name,
    // shorter in the languages where the name came within 3 px of the room.
    {"simulate.thermal_settings", QT_TRANSLATE_NOOP("RibbonLabel", "Thermal Set.")},
    {"simulate.heat_generation", QT_TRANSLATE_NOOP("RibbonLabel", "Heat Gen.")},
    {"simulate.copy_study", QT_TRANSLATE_NOOP("RibbonLabel", "Copy Study")},
    {"simulate.elastic", QT_TRANSLATE_NOOP("RibbonLabel", "Elastic Support")},
    {"simulate.point_mass", QT_TRANSLATE_NOOP("RibbonLabel", "Point Mass")},
    {"simulate.propeller_load", QT_TRANSLATE_NOOP("RibbonLabel", "Propeller Load")},
    {"simulate.aircraft_load", QT_TRANSLATE_NOOP("RibbonLabel", "Aircraft Load")},
    {"simulate.cancel_range", QT_TRANSLATE_NOOP("RibbonLabel", "Cancel Range")},
    {"make.infill_zones", QT_TRANSLATE_NOOP("RibbonLabel", "Infill Zones")},
    // The Simulate workspace's buttons whose names are over the room in
    // English too: elided in nearly every language. Among kRoomyLabels.
    {"simulate.nonlinear_settings", QT_TRANSLATE_NOOP("RibbonLabel", "Nonlinear Set.")},
    {"simulate.topology_settings", QT_TRANSLATE_NOOP("RibbonLabel", "Topology Set.")},
    {"simulate.load_displacement", QT_TRANSLATE_NOOP("RibbonLabel", "Load–Displ.")},
    {"simulate.temperature_history", QT_TRANSLATE_NOOP("RibbonLabel", "Over Time")},
    // The Symbol Library's commands (mitcad#6225) pinned to the toolbar, each
    // by words of its name (mitcad#6444; Search Symbols whole is too wide);
    // the drawing's Add Symbol has its own ("Symbol") under the Blocks
    // group's caption.
    {"sketch.add_symbol", QT_TRANSLATE_NOOP("RibbonLabel", "Add Symbol")},
    {"sketch.symbol_search", QT_TRANSLATE_NOOP("RibbonLabel", "Search")},
    {"sketch.export_symbol", QT_TRANSLATE_NOOP("RibbonLabel", "As Symbol")},
    {"sketch.update_symbol", QT_TRANSLATE_NOOP("RibbonLabel", "Update")},
    {"drafting.symbol_search", QT_TRANSLATE_NOOP("RibbonLabel", "Search")},
    {"drafting.export_symbol", QT_TRANSLATE_NOOP("RibbonLabel", "As Symbol")},
    {"drafting.update_symbol", QT_TRANSLATE_NOOP("RibbonLabel", "Update")},
    {"tools.symbol_library", QT_TRANSLATE_NOOP("RibbonLabel", "Symbol Library")},
    // Open Linked Design (mitcad#6574) pinned to the toolbar: the whole name
    // is too wide under the icon.
    {"assemble.open_linked_design", QT_TRANSLATE_NOOP("RibbonLabel", "Open Linked")},
    // Resolve Missing Links… (mitcad#7826) pinned there.
    {"assemble.resolve_missing_links", QT_TRANSLATE_NOOP("RibbonLabel", "Missing Links")},
    {"view.toggle_transparent", QT_TRANSLATE_NOOP("RibbonLabel", "Transparent")},
    // Switch to Design, … (mitcad#7828) pinned to the toolbar: the
    // workspace's name; the whole name is too wide under the icon.
    {"window.workspace_design", QT_TRANSLATE_NOOP("RibbonLabel", "Design")},
    {"window.workspace_simulate", QT_TRANSLATE_NOOP("RibbonLabel", "Simulate")},
    {"window.workspace_make", QT_TRANSLATE_NOOP("RibbonLabel", "Make")},
    {"window.workspace_render", QT_TRANSLATE_NOOP("RibbonLabel", "Render")},
    {"window.workspace_drawing", QT_TRANSLATE_NOOP("RibbonLabel", "Drawing")},
    // Build's Trim/Extend (mitcad#8196): the whole name is too wide.
    {"build.trim_extend", QT_TRANSLATE_NOOP("RibbonLabel", "Trim")},
    // Names wider than the room in English too, their commands on no button
    // by default but pinnable: a word or two of each name, no other button's
    // on its tabs (Align is Align's and Sketch is Create Sketch's on Solid,
    // Rectangle the sketch's own). Freeze Projection's is among
    // kOwnContextLabels.
    //: The caption of Pose Component under its toolbar icon: the verb, to put a component into another pose for a while.
    {"assemble.pose", QT_TRANSLATE_NOOP("RibbonLabel", "Pose")},
    //: The caption of Align Point Cloud under its toolbar icon: the cloud is a scan's point cloud, not a cloud service.
    {"insert.align_point_cloud", QT_TRANSLATE_NOOP("RibbonLabel", "Align Cloud")},
    //: The caption of Filter Point Cloud under its toolbar icon: the cloud is a scan's point cloud, not a cloud service.
    {"insert.filter_point_cloud", QT_TRANSLATE_NOOP("RibbonLabel", "Filter Cloud")},
    //: The caption of Move Point Cloud under its toolbar icon: the cloud is a scan's point cloud, not a cloud service.
    {"insert.move_point_cloud", QT_TRANSLATE_NOOP("RibbonLabel", "Move Cloud")},
    //: The caption of Composite Curve under its toolbar icon: a curve joined of several.
    {"solid.composite_curve", QT_TRANSLATE_NOOP("RibbonLabel", "Composite")},
    {"sketch.create_3d", QT_TRANSLATE_NOOP("RibbonLabel", "3D Sketch")},
    //: The caption of Select Only Faces under its toolbar icon: a click selects only faces.
    {"view.selection_filter_only_faces", QT_TRANSLATE_NOOP("RibbonLabel", "Only Faces")},
    //: The caption of 3-Point Rectangle under its toolbar icon, beside Rectangle and Center Rectangle.
    {"sketch.rectangle_3pt", QT_TRANSLATE_NOOP("RibbonLabel", "3-Point Rect.")},
    //: The caption of Thickness Analysis under its toolbar icon: the noun, apart from the command Thicken.
    {"inspect.thickness_analysis", QT_TRANSLATE_NOOP("RibbonLabel", "Thickness")},
    {"construct.coordinate_system", QT_TRANSLATE_NOOP("RibbonLabel", "Coord. System")},
};

// Names at the edge of the room in English: whole under an icon in one
// interface font, elided in a wider one (Windows' Segoe UI against Linux's
// Noto Sans). Their translations that are longer have a short label of
// their own, in the context RibbonLabel, whose English is the name (as
// the names whole in English above). Not in shortLabelIds(): the table's
// English labels are whole under the icon in every font, these are not;
// tools/command-labels lists them as the commands' own short labels, and
// ribbon_label_fit measures them, as it does a name, in the languages
// where the English one is whole.
const std::pair<const char*, const char*> kEdgeNameLabels[] = {
    {"assemble.capture_position", QT_TRANSLATE_NOOP("RibbonLabel", "Capture Position")},
    {"assembly.reorient_design", QT_TRANSLATE_NOOP("RibbonLabel", "Reorient Design")},
    {"construct.plane_along_path", QT_TRANSLATE_NOOP("RibbonLabel", "Plane Along Path")},
    {"construct.point_along_path", QT_TRANSLATE_NOOP("RibbonLabel", "Point Along Path")},
    {"file.open_read_only", QT_TRANSLATE_NOOP("RibbonLabel", "Open Read-Only")},
    {"file.recover", QT_TRANSLATE_NOOP("RibbonLabel", "Recover Designs")},
    {"file.remote_browser", QT_TRANSLATE_NOOP("RibbonLabel", "Open in Browser")},
    {"help.open_log_folder", QT_TRANSLATE_NOOP("RibbonLabel", "Open Log Folder")},
    {"insert.extract_contours", QT_TRANSLATE_NOOP("RibbonLabel", "Extract Contours")},
    {"insert.image_reference", QT_TRANSLATE_NOOP("RibbonLabel", "Image Reference")},
    {"inspect.check_geometry", QT_TRANSLATE_NOOP("RibbonLabel", "Check Geometry")},
    {"inspect.curvature_comb", QT_TRANSLATE_NOOP("RibbonLabel", "Curvature Comb")},
    {"inspect.isocurve_analysis", QT_TRANSLATE_NOOP("RibbonLabel", "Isocurve Analysis")},
    {"inspect.min_radius", QT_TRANSLATE_NOOP("RibbonLabel", "Minimum Radius")},
    {"inspect.symmetry_check", QT_TRANSLATE_NOOP("RibbonLabel", "Symmetry Check")},
    {"make.cam_nest_pdf", QT_TRANSLATE_NOOP("RibbonLabel", "Export Nest PDF")},
    {"sheet.corner_chamfer", QT_TRANSLATE_NOOP("RibbonLabel", "Corner Chamfer")},
    {"sketch.arc_center", QT_TRANSLATE_NOOP("RibbonLabel", "Center Point Arc")},
    {"sketch.circle_2tangent", QT_TRANSLATE_NOOP("RibbonLabel", "2-Tangent Circle")},
    {"sketch.circle_3tangent", QT_TRANSLATE_NOOP("RibbonLabel", "3-Tangent Circle")},
    {"sketch.close_with_line", QT_TRANSLATE_NOOP("RibbonLabel", "Close with a Line")},
    {"sketch.convert_to_curve", QT_TRANSLATE_NOOP("RibbonLabel", "Convert to Curve")},
    {"sketch.cycle_rectangles", QT_TRANSLATE_NOOP("RibbonLabel", "Cycle Rectangles")},
    {"sketch.next_tool", QT_TRANSLATE_NOOP("RibbonLabel", "Next Sketch Tool")},
    {"sketch.profile_boundary", QT_TRANSLATE_NOOP("RibbonLabel", "Profile Boundary")},
    {"sketch.rectangle_center", QT_TRANSLATE_NOOP("RibbonLabel", "Center Rectangle")},
    {"sketch.slot_center", QT_TRANSLATE_NOOP("RibbonLabel", "Center Point Slot")},
    {"solid.pattern_at_points", QT_TRANSLATE_NOOP("RibbonLabel", "Pattern at Points")},
    {"surface.reference_edges", QT_TRANSLATE_NOOP("RibbonLabel", "Reference Edges")},
    {"tools.cam_machine_library", QT_TRANSLATE_NOOP("RibbonLabel", "Machine Library")},
    {"view.export_snapshot", QT_TRANSLATE_NOOP("RibbonLabel", "Export Snapshot")},
    {"view.export_turntable", QT_TRANSLATE_NOOP("RibbonLabel", "Export Turntable")},
    {"view.message_history", QT_TRANSLATE_NOOP("RibbonLabel", "Message History")},
    {"view.turn_down", QT_TRANSLATE_NOOP("RibbonLabel", "Turn View Down")},
    {"window.previous_design", QT_TRANSLATE_NOOP("RibbonLabel", "Previous Design")},
    // The Simulate workspace's names whole in English whose translations are
    // longer in some languages (mitcad#1335): a shorter label there, the
    // name's translation elsewhere.
    {"simulate.new_study", QT_TRANSLATE_NOOP("RibbonLabel", "New Study")},
    {"simulate.study_settings", QT_TRANSLATE_NOOP("RibbonLabel", "Study Settings")},
    {"simulate.cancel", QT_TRANSLATE_NOOP("RibbonLabel", "Cancel Solve")},
    {"simulate.hide_results", QT_TRANSLATE_NOOP("RibbonLabel", "Show Results")},
    {"simulate.mesh_edges", QT_TRANSLATE_NOOP("RibbonLabel", "Mesh Edges")},
    {"simulate.supports_loads", QT_TRANSLATE_NOOP("RibbonLabel", "Supports and Loads")},
    {"simulate.export_vtk", QT_TRANSLATE_NOOP("RibbonLabel", "Export VTK")},
    {"simulate.find_bolts", QT_TRANSLATE_NOOP("RibbonLabel", "Find Bolts")},
    {"simulate.show_mesh", QT_TRANSLATE_NOOP("RibbonLabel", "Show Mesh")},
    {"simulate.generate_mesh", QT_TRANSLATE_NOOP("RibbonLabel", "Generate Mesh")},
    {"simulate.load_cases", QT_TRANSLATE_NOOP("RibbonLabel", "Load Cases")},
    {"simulate.report", QT_TRANSLATE_NOOP("RibbonLabel", "Save Report")},
    {"simulate.print_report", QT_TRANSLATE_NOOP("RibbonLabel", "Print Report")},
    {"simulate.idealise", QT_TRANSLATE_NOOP("RibbonLabel", "Beam or Shell")},
    {"simulate.topology_shape", QT_TRANSLATE_NOOP("RibbonLabel", "Show Shape")},
    {"simulate.topology_body", QT_TRANSLATE_NOOP("RibbonLabel", "Make Body")},
    {"simulate.frictionless", QT_TRANSLATE_NOOP("RibbonLabel", "Frictionless")},
    {"simulate.displacement", QT_TRANSLATE_NOOP("RibbonLabel", "Displacement")},
    {"simulate.pin", QT_TRANSLATE_NOOP("RibbonLabel", "Pin")},
    {"simulate.remote", QT_TRANSLATE_NOOP("RibbonLabel", "Remote Load")},
    {"simulate.bearing", QT_TRANSLATE_NOOP("RibbonLabel", "Bearing Load")},
    {"simulate.heat_flux", QT_TRANSLATE_NOOP("RibbonLabel", "Heat Flux")},
    {"simulate.radiation", QT_TRANSLATE_NOOP("RibbonLabel", "Radiation")},
    {"simulate.drop", QT_TRANSLATE_NOOP("RibbonLabel", "Drop Test")},
    // Airfoils in sketches (mitcad#6184).
    {"sketch.airfoil", QT_TRANSLATE_NOOP("RibbonLabel", "Airfoil")},
    {"sketch.edit_airfoil", QT_TRANSLATE_NOOP("RibbonLabel", "Edit Airfoil")},
};

// The short labels whose English word means another thing on another
// button, each in a context of its own so that a language can tell them
// apart (mitcad#4598): Drawing's Finish is a surface finish, Sketch's
// Finish ends the sketch. Linear Dimension's Linear is a dimension, Build's
// Linear a component (mitcad#7970). Freeze Projection's Freeze keeps a
// sketch's projection as it is, Drafting's freezes a layer.
struct OwnContextLabel {
  const char* command;
  const char* context;
  const char* label;
};

const OwnContextLabel kOwnContextLabels[] = {
    {"drawing.finish", "DrawingRibbonLabel", QT_TRANSLATE_NOOP("DrawingRibbonLabel", "Finish")},
    {"solid.linear_dimension", "DimensionRibbonLabel", QT_TRANSLATE_NOOP("DimensionRibbonLabel", "Linear")},
    //: The caption of Freeze Projection under its toolbar icon: the projected geometry no longer follows its source; the word of the command's name.
    {"sketch.freeze_projection", "SketchRibbonLabel", QT_TRANSLATE_NOOP("SketchRibbonLabel", "Freeze")},
};

} // namespace

QString defaultShortLabel(const QString& id) {
  const QByteArray wanted = id.toUtf8();
  for (const auto& [command, label] : kShortLabels) {
    if (wanted == command) {
      return QCoreApplication::translate("RibbonLabel", label);
    }
  }
  for (const OwnContextLabel& entry : kOwnContextLabels) {
    if (wanted == entry.command) {
      return QCoreApplication::translate(entry.context, entry.label);
    }
  }
  for (const auto& [command, label] : kEdgeNameLabels) {
    if (wanted == command) {
      return QCoreApplication::translate("RibbonLabel", label);
    }
  }
  return QString();
}

QStringList shortLabelIds() {
  QStringList ids;
  for (const auto& entry : kShortLabels) {
    ids.append(QString::fromLatin1(entry.first));
  }
  for (const OwnContextLabel& entry : kOwnContextLabels) {
    ids.append(QString::fromLatin1(entry.command));
  }
  return ids;
}

QString ribbonLabelsId(RibbonLabels labels) {
  return labels == RibbonLabels::UnderIcons ? QStringLiteral("labels") : QStringLiteral("icons");
}

std::optional<RibbonLabels> ribbonLabelsFromId(const QString& id) {
  if (id == QLatin1String("icons")) {
    return RibbonLabels::IconsOnly;
  }
  if (id == QLatin1String("labels")) {
    return RibbonLabels::UnderIcons;
  }
  return std::nullopt;
}

QString ribbonLabelsKey() { return QStringLiteral("appearance/ribbonLabels"); }

namespace {
RibbonLabels g_defaultLabels = RibbonLabels::IconsOnly;
} // namespace

RibbonLabels defaultRibbonLabels() { return g_defaultLabels; }

void setDefaultRibbonLabels(RibbonLabels labels) { g_defaultLabels = labels; }

RibbonLabels savedRibbonLabels() {
  return ribbonLabelsFromId(QSettings().value(ribbonLabelsKey()).toString()).value_or(g_defaultLabels);
}

bool saveRibbonLabels(RibbonLabels labels) {
  if (savedRibbonLabels() == labels) {
    return false;
  }
  {
    QSettings settings;
    settings.setValue(ribbonLabelsKey(), ribbonLabelsId(labels));
  }
  emit RibbonLabelsNotifier::instance().labelsChanged(labels == RibbonLabels::UnderIcons);
  return true;
}

RibbonLabelsNotifier& RibbonLabelsNotifier::instance() {
  static RibbonLabelsNotifier notifier;
  return notifier;
}

QString ribbonButtonLabel(const QString& name, const QString& shortLabel) {
  QString label = shortLabel.isEmpty() ? name : shortLabel;
  // The mnemonic's "&" goes; "&&" is a literal ampersand.
  QString plain;
  plain.reserve(label.size());
  for (int i = 0; i < label.size(); ++i) {
    if (label.at(i) == QLatin1Char('&') && i + 1 < label.size()) {
      ++i;
    }
    plain.append(label.at(i));
  }
  label = plain.simplified();
  if (label.endsWith(QChar(0x2026))) {
    label.chop(1);
  } else if (label.endsWith(QLatin1String("..."))) {
    label.chop(3);
  }
  return label.trimmed();
}

double ribbonLabelFontScale(int iconPercent, int textPercent) {
  if (iconPercent <= 0 || textPercent <= 0) {
    return 0.85;
  }
  return 0.85 * iconPercent / textPercent;
}

int ribbonLabelWidthLimit(int iconPixels) {
#ifdef Q_OS_MACOS
  return iconPixels * 31 / 10; // the system font's width
#else
  return iconPixels * 5 / 2;
#endif
}

} // namespace mitcad
