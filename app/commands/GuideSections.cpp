// SPDX-License-Identifier: MIT
// The User Guide's sections of the commands (mitcad#4943): which heading of
// the guide a command panel's Help button opens the guide at, in the
// chapter file of docs/user-guide/ that has it (mitcad#5699). One
// row per command: its id and the heading as the guide writes it (the
// anchor is made from it, guideAnchor in framework/UserGuide.hpp). A
// command that the guide describes inside a wider section (the patterns in
// "Patterns", the sheet-metal features in "Sheet metal") names that
// section. A command not listed opens the guide's start. The ctest
// repo.guide-sections (tools/panel-help/check-guide-sections.py) reads this
// table: every heading must be one the guide has, once, and every id once.
#include "GuideSections.hpp"

#include <cstring>

#include <QByteArray>
#include <QStringList>

namespace mitcad {
namespace {

struct GuideSection {
  const char* command;
  const char* heading;
};

// clang-format off
const GuideSection kGuideSections[] = {
    // Create.
    {"solid.extrude", "Extrude"},
    {"solid.sweep", "Sweep"},
    {"solid.pipe", "Sweep"},
    {"solid.wing", "Wing"},
    {"solid.wing_structure", "Wing Structure"},
    {"solid.wing_parts", "Wing Structure"},
    {"solid.propeller", "Propeller"},
    {"solid.fan", "Fan"},
    {"solid.helix", "Helix"},
    {"solid.coil", "Helix"},
    {"solid.emboss", "Emboss and Wrap Onto"},
    {"solid.intersection_curve", "Intersection Curve"},
    {"solid.helix_curve", "Helix Curve"},
    {"solid.equation_curve", "3D Equation Curve"},
    {"solid.isoparametric_curve", "Isoparametric Curve"},
    {"solid.blend_curve", "Blend Curve between sketch curves"},
    {"solid.composite_curve", "Composite Curve"},
    {"solid.curve_through_points", "Curve Through Points"},
    {"surface.curve_on_face", "Curve on Face"},
    {"surface.offset_curve", "Offset Curve"},
    {"surface.silhouette_curve", "Silhouette Curve"},
    {"solid.flex", "Flex"},
    {"assemble.flex_hang", "Flex"},
    {"solid.loft", "Loft"},
    {"solid.rib", "Rib"},
    {"solid.web", "Web"},
    {"solid.hole", "Hole"},
    {"solid.cell_grid", "Cell Grid"},
    {"solid.thread", "Thread"},
    {"solid.rectangular_pattern", "Patterns"},
    {"solid.circular_pattern", "Patterns"},
    {"solid.path_pattern", "Patterns"},
    {"solid.pattern_at_points", "Patterns"},
    {"solid.table_pattern", "Patterns"},
    // Modify.
    {"solid.combine", "The Solid tab"},
    {"solid.replace_face", "The Solid tab"},
    {"solid.split_face", "The Solid tab"},
    {"solid.split_body", "The Solid tab"},
    {"solid.press_pull", "Press Pull"},
    {"solid.move", "Move/Copy and Align"},
    {"solid.align", "Move/Copy and Align"},
    {"solid.clone_body", "Clone Body"},
    {"solid.move_face", "Move Face"},
    {"solid.linear_dimension", "Synchronous Modeling"},
    {"solid.radial_dimension", "Synchronous Modeling"},
    {"solid.fillet_radius", "Synchronous Modeling"},
    {"solid.fillet", "Fillet"},
    {"solid.chamfer", "Chamfer"},
    {"solid.router_edge", "Router Edge"},
    {"solid.shell", "Shell"},
    {"solid.knurl", "Knurl"},
    {"solid.kerf_cuts", "Kerf Cuts"},
    {"solid.bend_board", "Bend Board"},
    {"solid.flatten_board", "Flatten Board and Bend Again"},
    {"solid.bend_again", "Flatten Board and Bend Again"},
    {"solid.living_hinge", "Living Hinge"},
    {"solid.dogbone", "Dogbone"},
    {"solid.fill_cavity", "Fill Cavity"},
    {"solid.delete_face", "Delete Face"},
    {"solid.panelize", "Panelize"},
    {"solid.draft", "Draft: Parting Line"},
    // Inspect.
    {"inspect.measure", "Inspect: Measure, Annotations and Section Analysis"},
    {"inspect.section", "Inspect: Measure, Annotations and Section Analysis"},
    {"inspect.draft_analysis", "Draft Analysis"},
    {"inspect.symmetry_check", "Symmetry Check"},
    {"inspect.point_cloud_deviation", "Point clouds and Point Cloud Deviation"},
    {"insert.align_point_cloud", "Aligning, filtering and meshing a point cloud"},
    {"insert.filter_point_cloud", "Aligning, filtering and meshing a point cloud"},
    {"insert.reconstruct_point_cloud", "Aligning, filtering and meshing a point cloud"},
    {"insert.extract_contours", "Contours and volumes of a survey"},
    {"inspect.terrain_volume", "Contours and volumes of a survey"},
    {"inspect.min_radius", "Minimum Radius"},
    {"inspect.minimum_distance", "Minimum Distance"},
    {"inspect.accessibility_analysis", "Accessibility Analysis"},
    {"inspect.interference", "Interference"},
    {"inspect.tolerance_stack", "Tolerance Stack"},
    {"inspect.manufacturing_check", "Manufacturing Check"},
    {"inspect.wing_parameter", "Wing Structure"},
    {"inspect.thickness_analysis", "Thickness Analysis"},
    {"inspect.continuity_analysis", "Continuity Analysis"},
    {"inspect.zebra", "Zebra, Curvature Map, Isocurve Analysis and Environment Map"},
    {"inspect.curvature_map", "Zebra, Curvature Map, Isocurve Analysis and Environment Map"},
    {"inspect.isocurve_analysis", "Zebra, Curvature Map, Isocurve Analysis and Environment Map"},
    {"inspect.environment_map", "Zebra, Curvature Map, Isocurve Analysis and Environment Map"},
    {"inspect.surface_type_analysis", "Surface Type Analysis"},
    {"inspect.curvature_comb", "Curvature Comb"},
    {"inspect.check_geometry", "Check Geometry"},
    {"inspect.properties", "Physical Properties and Center of Mass"},
    {"inspect.center_of_mass", "Physical Properties and Center of Mass"},
    {"inspect.print_analysis", "Print Analysis"},
    // Sketches.
    {"sketch.equal_spacing", "Equal Spacing"},
    {"sketch.auto_constrain", "Auto Constrain"},
    {"sketch.redefine_plane", "Redefine Sketch Plane"},
    // Appearances and materials.
    {"solid.appearance", "Appearances"},
    {"solid.material", "Materials"},
    // Components and assemblies.
    {"assemble.pocket_insert", "Pocket Insert"},
    {"assemble.joint", "Joints and constraints"},
    {"assemble.as_built_joint", "Joints and constraints"},
    {"assemble.joint_origin", "Joints and constraints"},
    {"assemble.constraint", "Joints and constraints"},
    {"assemble.constraint_one", "Joints and constraints"},
    {"assemble.rigid_group", "Joints and constraints"},
    {"assemble.pose", "Assembly Pose"},
    {"assemble.drive_joint", "Motion studies and contact sets"},
    {"assemble.contact_set", "Motion studies and contact sets"},
    {"assemble.motion_study", "Motion studies and contact sets"},
    {"assemble.motion_link", "Motion links"},
    {"assemble.capture_position", "Positions"},
    {"assemble.explode_step", "Exploded views"},
    // The Build tab.
    {"build.profile", "Profile"},
    {"build.panel", "Panel and Linear Component"},
    {"build.linear", "Panel and Linear Component"},
    {"build.gear_drive", "Gear Drive"},
    {"build.mount", "Mount Component"},
    {"build.joint", "Wood joints"},
    {"build.casework", "Casework"},
    {"build.weld", "Welds"},
    {"build.welds", "Welds"},
    {"build.timber", "Timber"},
    {"build.frame", "Timber frames"},
    {"build.line_frame", "Profile"},
    {"build.delete", "Delete components and Build operations"},
    // More features.
    {"surface.loft", "Surface modeling"},
    {"surface.extrude", "Surface modeling"},
    {"surface.revolve", "Surface modeling"},
    {"surface.sweep", "Surface modeling"},
    {"surface.blend", "Surface modeling"},
    {"surface.boundary", "Surface modeling"},
    {"surface.extend", "Surface modeling"},
    {"surface.fill", "Surface modeling"},
    {"surface.match", "Surface modeling"},
    {"surface.offset", "Surface modeling"},
    {"surface.ruled", "Surface modeling"},
    {"surface.trim", "Surface modeling"},
    {"surface.untrim", "Surface modeling"},
    {"surface.fair", "Surface modeling"},
    {"surface.rebuild", "Surface modeling"},
    {"surface.unstitch", "Surface modeling"},
    {"surface.patch", "Patch, Stitch and Thicken"},
    {"surface.stitch", "Patch, Stitch and Thicken"},
    {"surface.thicken", "Patch, Stitch and Thicken"},
    {"surface.flatten", "Patch, Stitch and Thicken"},
    {"surface.midsurface", "Midsurface"},
    {"surface.reference_edges", "Reference Geometry and Reference Edges"},
    {"surface.reference_faces", "Reference Geometry and Reference Edges"},
    {"solid.plastic", "Plastic part features"},
    {"solid.gear", "Gears"},
    {"solid.pulley", "Pulleys"},
    {"solid.gear_pair", "Gear Pair and Belt Drive"},
    {"solid.belt_drive", "Gear Pair and Belt Drive"},
    {"solid.bearing", "Printable bearings"},
    {"solid.shaft_spline", "Shaft splines"},
    {"solid.shaft_groove", "Shaft grooves"},
    {"solid.boundary_fill", "Boundary Fill"},
    {"solid.envelope", "Envelope"},
    {"solid.form", "Form"},
    {"solid.convert_mesh", "Convert Mesh"},
    {"solid.mesh_decimate", "Mesh tools for reverse engineering"},
    {"solid.mesh_fit_surface", "Mesh tools for reverse engineering"},
    {"solid.mesh_remove", "Mesh tools for reverse engineering"},
    {"solid.mesh_repair", "Mesh tools for reverse engineering"},
    {"solid.mesh_section", "Mesh tools for reverse engineering"},
    {"solid.mesh_segment", "Mesh tools for reverse engineering"},
    {"solid.mesh_smooth", "Mesh tools: Smooth, Combine, Offset, Align and Plane Cut"},
    {"solid.mesh_combine", "Mesh tools: Smooth, Combine, Offset, Align and Plane Cut"},
    {"solid.mesh_offset", "Mesh tools: Smooth, Combine, Offset, Align and Plane Cut"},
    {"solid.mesh_align", "Mesh tools: Smooth, Combine, Offset, Align and Plane Cut"},
    {"solid.mesh_plane_cut", "Mesh tools: Smooth, Combine, Offset, Align and Plane Cut"},
    {"sheet.convert", "Sheet metal"},
    {"sheet.face", "Sheet metal"},
    {"sheet.flange", "Sheet metal"},
    {"sheet.contour_flange", "Sheet metal"},
    {"sheet.lofted_flange", "Sheet metal"},
    {"sheet.hem", "Sheet metal"},
    {"sheet.bend", "Sheet metal"},
    {"sheet.rip", "Sheet metal"},
    {"sheet.corner_relief", "Sheet metal"},
    {"sheet.corner_seam", "Sheet metal"},
    {"sheet.unfold", "Sheet metal"},
    {"sheet.refold", "Sheet metal"},
    {"sheet.flat_pattern", "Sheet metal"},
    {"solid.mortise_tenon", "Mortise and Tenon"},
    // Import and outputs.
    {"insert.calibrate_image_reference", "Image references"},
    {"insert.decal", "Decals"},
    {"make.split_for_bed", "Split for Print Bed"},
    {"make.print_regions", "Print Regions: colors and pieces"},
    {"make.infill_zones", "Infill Zones: different infill in one body"},
    {"simulate.optimize_infill", "Optimize Infill: more infill where the loads need it"},
    {"simulate.wind", "External Flow: the drag and the flow around a part"},
    {"simulate.airflow_results", "External Flow: the drag and the flow around a part"},
    {"simulate.driver_data", "Loudspeaker: how a box with drivers sounds"},
    {"simulate.loudspeaker_drivers", "Loudspeaker: how a box with drivers sounds"},
    {"simulate.loudspeaker_box", "Loudspeaker: how a box with drivers sounds"},
    {"simulate.loudspeaker_settings", "Loudspeaker: how a box with drivers sounds"},
    {"simulate.loudspeaker_crossover", "Loudspeaker: how a box with drivers sounds"},
    {"simulate.loudspeaker_fit", "Loudspeaker: how a box with drivers sounds"},
    {"simulate.loudspeaker_results", "Loudspeaker: how a box with drivers sounds"},
    {"simulate.loudspeaker_save", "Loudspeaker: how a box with drivers sounds"},
    {"make.cam_setup", "CNC machining"},
    {"make.cam_router_edge", "CNC machining"},
    {"make.cam_points_profile", "CNC machining"},
    // Insert Sheet Parts' panel (mitcad#5795).
    {"sheet.insert_parts_panel", "Insert Sheet Parts"},
    // Aircraft studies and Test Flight (mitcad#6073, mitcad#6077).
    {"simulate.aircraft_surfaces", "Aircraft: how a model aircraft flies"},
    {"simulate.aircraft_controls", "Aircraft: how a model aircraft flies"},
    {"simulate.aircraft_balance", "Aircraft: how a model aircraft flies"},
    {"simulate.aircraft_conditions", "Aircraft: how a model aircraft flies"},
    {"simulate.aerodynamics_results", "Aircraft: how a model aircraft flies"},
    {"simulate.flight_modes", "Aircraft: how a model aircraft flies"},
    {"simulate.test_flight", "Test Flight: fly the design with the keyboard or a gamepad"},
    {"simulate.drop", "Drop Test: what a fall or a knock does"},
    {"simulate.drop_results", "Drop Test: what a fall or a knock does"},
    // Print Appearance (mitcad#6169).
    {"make.print_appearance", "Print Appearance: textures as relief in the print"},
};
// clang-format on

// The chapter file of each heading of the guide (mitcad#5699): written by
// the build from docs/user-guide/*.md (guide-chapters.cmake), never by
// hand; the empty row ends it.
struct GuideChapter {
  const char* heading;
  const char* chapter;
};

// clang-format off
const GuideChapter kGuideChapters[] = {
#include "GuideChapters.inc"
    {"", ""},
};
// clang-format on

} // namespace

QString guideSection(const QString& commandId) {
  const QByteArray id = commandId.toUtf8();
  for (const GuideSection& section : kGuideSections) {
    if (std::strcmp(section.command, id.constData()) == 0) {
      return QString::fromUtf8(section.heading);
    }
  }
  return QString();
}

QString guideChapter(const QString& heading) {
  const QByteArray wanted = heading.toUtf8();
  if (wanted.isEmpty()) {
    return QString();
  }
  for (const GuideChapter& row : kGuideChapters) {
    if (std::strcmp(row.heading, wanted.constData()) == 0) {
      return QString::fromUtf8(row.chapter);
    }
  }
  return QString();
}

QStringList guideSectionHeadings() {
  QStringList headings;
  for (const GuideSection& section : kGuideSections) {
    const QString heading = QString::fromUtf8(section.heading);
    if (!headings.contains(heading)) {
      headings.append(heading);
    }
  }
  return headings;
}

} // namespace mitcad
