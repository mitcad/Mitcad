// SPDX-License-Identifier: MIT
#include "WhereUsedDialog.hpp"

#include <algorithm>
#include <cstddef>
#include <cstring>
#include <exception>
#include <iterator>
#include <utility>

#include <QByteArray>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QLabel>
#include <QPointer>
#include <QPushButton>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "../mcp/LogNames.hpp"
#include "Dialogs.hpp"
#include "ModelBusy.hpp"
#include "ModelMessages.hpp"
#include "PanelTree.hpp"

namespace mitcad {

namespace {

// The first letter upper case: the model's words start a cell.
QString capitalized(const QString& text) {
  if (text.isEmpty()) {
    return text;
  }
  return text.left(1).toUpper() + text.mid(1);
}

QString text(const QJsonObject& object, const char* key) {
  return object.value(QLatin1String(key)).toString();
}

QJsonObject runQuery(const ParameterSource& source, const QJsonObject& query) {
  QJsonObject request = query;
  request.insert(QStringLiteral("query"), QStringLiteral("parameter_uses"));
  return source.query(request);
}

// A field's label by the name in its slot (mitcad#3308): the model words a
// use's field in English for agents (`taper angle`), the window says it in
// the interface language from these entries of the catalogues (context
// WhereUsedField; a sketch dimension's kind in WhereUsedDimension).
struct FieldLabel {
  const char* name;
  const char* label;
};

// The value fields of the features (the names of their slots' last part,
// `extent.taper_angle` -> taper_angle), Title Case as a panel's labels.
constexpr FieldLabel kFieldLabels[] = {
    {"across_flats", QT_TRANSLATE_NOOP("WhereUsedField", "Across Flats")},
    {"add", QT_TRANSLATE_NOOP("WhereUsedField", "Added Length")},
    {"after", QT_TRANSLATE_NOOP("WhereUsedField", "After")},
    {"allowance", QT_TRANSLATE_NOOP("WhereUsedField", "Bend Allowance")},
    {"along_axis", QT_TRANSLATE_NOOP("WhereUsedField", "Along Axis")},
    {"amount", QT_TRANSLATE_NOOP("WhereUsedField", "Amount")},
    {"angle", QT_TRANSLATE_NOOP("WhereUsedField", "Angle")},
    {"angle1", QT_TRANSLATE_NOOP("WhereUsedField", "Angle 1")},
    {"angle2", QT_TRANSLATE_NOOP("WhereUsedField", "Angle 2")},
    {"around_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Around Angle")},
    {"at_distance", QT_TRANSLATE_NOOP("WhereUsedField", "Place on Panel")},
    {"at_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Place on Panel")},
    {"bed_x", QT_TRANSLATE_NOOP("WhereUsedField", "Bed X")},
    {"bed_y", QT_TRANSLATE_NOOP("WhereUsedField", "Bed Y")},
    {"bed_z", QT_TRANSLATE_NOOP("WhereUsedField", "Bed Z")},
    {"before", QT_TRANSLATE_NOOP("WhereUsedField", "Before")},
    {"belt_width", QT_TRANSLATE_NOOP("WhereUsedField", "Belt Width")},
    {"bend_radius", QT_TRANSLATE_NOOP("WhereUsedField", "Bend Radius")},
    {"bend_radius_edge", QT_TRANSLATE_NOOP("WhereUsedField", "Bend Radius on Edge")},
    {"bevel1", QT_TRANSLATE_NOOP("WhereUsedField", "Bevel Angle Beta1")},
    {"bevel2", QT_TRANSLATE_NOOP("WhereUsedField", "Bevel Angle Beta2")},
    {"bevel_height", QT_TRANSLATE_NOOP("WhereUsedField", "Bevel Height c")},
    {"body_depth", QT_TRANSLATE_NOOP("WhereUsedField", "Body Depth")},
    {"cap_overlap", QT_TRANSLATE_NOOP("WhereUsedField", "Cap Overlap c")},
    {"catch_depth", QT_TRANSLATE_NOOP("WhereUsedField", "Catch Depth")},
    {"catch_length", QT_TRANSLATE_NOOP("WhereUsedField", "Catch Length")},
    {"center_distance", QT_TRANSLATE_NOOP("WhereUsedField", "Center Distance")},
    {"chamfer", QT_TRANSLATE_NOOP("WhereUsedField", "Chamfer")},
    {"chamfer_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Chamfer Angle")},
    {"chamfer_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Chamfer Diameter")},
    {"chord_distance", QT_TRANSLATE_NOOP("WhereUsedField", "Place on Chord")},
    {"chord_end_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Chord End")},
    {"chord_length", QT_TRANSLATE_NOOP("WhereUsedField", "Chord Length")},
    {"chord_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Place on Chord")},
    {"chord_start_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Chord Start")},
    {"chord_tolerance", QT_TRANSLATE_NOOP("WhereUsedField", "Chord Tolerance")},
    {"clearance", QT_TRANSLATE_NOOP("WhereUsedField", "Clearance")},
    {"contour_height", QT_TRANSLATE_NOOP("WhereUsedField", "Contour Height h")},
    {"copies", QT_TRANSLATE_NOOP("WhereUsedField", "Copies")},
    {"corner_gap", QT_TRANSLATE_NOOP("WhereUsedField", "Corner Gap")},
    {"count", QT_TRANSLATE_NOOP("WhereUsedField", "Count")},
    {"deduction", QT_TRANSLATE_NOOP("WhereUsedField", "Bend Deduction")},
    {"depth", QT_TRANSLATE_NOOP("WhereUsedField", "Depth")},
    {"detail", QT_TRANSLATE_NOOP("WhereUsedField", "Detail")},
    {"developed_length", QT_TRANSLATE_NOOP("WhereUsedField", "Developed Length")},
    {"diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Diameter")},
    {"dihedral_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Dihedral Angle")},
    {"distance", QT_TRANSLATE_NOOP("WhereUsedField", "Distance")},
    {"distance1", QT_TRANSLATE_NOOP("WhereUsedField", "Distance 1")},
    {"distance2", QT_TRANSLATE_NOOP("WhereUsedField", "Distance 2")},
    {"double_gap", QT_TRANSLATE_NOOP("WhereUsedField", "Gap in Pair")},
    {"draft", QT_TRANSLATE_NOOP("WhereUsedField", "Draft")},
    {"draft_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Draft Angle")},
    {"end", QT_TRANSLATE_NOOP("WhereUsedField", "End")},
    {"end_angle", QT_TRANSLATE_NOOP("WhereUsedField", "End Angle")},
    {"end_margin", QT_TRANSLATE_NOOP("WhereUsedField", "End Margin")},
    {"end_offset", QT_TRANSLATE_NOOP("WhereUsedField", "End Offset")},
    {"end_radius", QT_TRANSLATE_NOOP("WhereUsedField", "End Radius")},
    {"end_scale", QT_TRANSLATE_NOOP("WhereUsedField", "End Scale")},
    {"extra", QT_TRANSLATE_NOOP("WhereUsedField", "Extra")},
    {"face_width", QT_TRANSLATE_NOOP("WhereUsedField", "Face Width")},
    {"facets", QT_TRANSLATE_NOOP("WhereUsedField", "Facets")},
    {"factor", QT_TRANSLATE_NOOP("WhereUsedField", "Factor")},
    {"fillet", QT_TRANSLATE_NOOP("WhereUsedField", "Fillet")},
    {"finger_width", QT_TRANSLATE_NOOP("WhereUsedField", "Finger Width")},
    {"first", QT_TRANSLATE_NOOP("WhereUsedField", "First")},
    {"fixed_length", QT_TRANSLATE_NOOP("WhereUsedField", "Fixed Length")},
    {"flank_clearance", QT_TRANSLATE_NOOP("WhereUsedField", "Flank Clearance")},
    {"flat_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Flat Angle")},
    {"flute_length", QT_TRANSLATE_NOOP("WhereUsedField", "Flute Length")},
    {"fraction", QT_TRANSLATE_NOOP("WhereUsedField", "Fraction")},
    {"fraction2", QT_TRANSLATE_NOOP("WhereUsedField", "Fraction 2")},
    {"gap", QT_TRANSLATE_NOOP("WhereUsedField", "Gap")},
    {"gap_depth", QT_TRANSLATE_NOOP("WhereUsedField", "Gap Depth t")},
    {"gap_height", QT_TRANSLATE_NOOP("WhereUsedField", "Gap g")},
    {"glue_gap", QT_TRANSLATE_NOOP("WhereUsedField", "Glue Gap")},
    {"groups", QT_TRANSLATE_NOOP("WhereUsedField", "Groups")},
    {"growth", QT_TRANSLATE_NOOP("WhereUsedField", "Growth")},
    {"height", QT_TRANSLATE_NOOP("WhereUsedField", "Height")},
    {"hole_depth", QT_TRANSLATE_NOOP("WhereUsedField", "Hole Depth")},
    {"hole_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Hole Diameter")},
    {"hole_draft_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Hole Draft Angle")},
    {"incidence_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Incidence Angle")},
    {"included_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Included Angle")},
    {"inner_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Inner Diameter")},
    {"inset", QT_TRANSLATE_NOOP("WhereUsedField", "Inset")},
    {"inside", QT_TRANSLATE_NOOP("WhereUsedField", "Inside")},
    {"interference", QT_TRANSLATE_NOOP("WhereUsedField", "Interference")},
    {"k", QT_TRANSLATE_NOOP("WhereUsedField", "K-Factor")},
    {"keep", QT_TRANSLATE_NOOP("WhereUsedField", "Keep (%)")},
    {"kerf", QT_TRANSLATE_NOOP("WhereUsedField", "Kerf")},
    {"kerf_width", QT_TRANSLATE_NOOP("WhereUsedField", "Kerf Width")},
    {"knife_edge", QT_TRANSLATE_NOOP("WhereUsedField", "Knife Edge")},
    {"leading_edge_setback", QT_TRANSLATE_NOOP("WhereUsedField", "Leading Edge Setback")},
    {"leg2", QT_TRANSLATE_NOOP("WhereUsedField", "Leg z2")},
    {"length", QT_TRANSLATE_NOOP("WhereUsedField", "Length")},
    {"lift", QT_TRANSLATE_NOOP("WhereUsedField", "Lift")},
    {"lower_allowance", QT_TRANSLATE_NOOP("WhereUsedField", "Lower Allowance")},
    {"lower_margin", QT_TRANSLATE_NOOP("WhereUsedField", "Lower Margin")},
    {"major", QT_TRANSLATE_NOOP("WhereUsedField", "Major Diameter")},
    {"margin", QT_TRANSLATE_NOOP("WhereUsedField", "Margin")},
    {"max", QT_TRANSLATE_NOOP("WhereUsedField", "Maximum")},
    {"max_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Maximum Angle")},
    {"max_hole", QT_TRANSLATE_NOOP("WhereUsedField", "Maximum Hole")},
    {"max_thickness", QT_TRANSLATE_NOOP("WhereUsedField", "Maximum Thickness")},
    {"min", QT_TRANSLATE_NOOP("WhereUsedField", "Minimum")},
    {"min_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Minimum Angle")},
    {"min_draft_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Minimum Draft Angle")},
    {"min_thickness", QT_TRANSLATE_NOOP("WhereUsedField", "Minimum Thickness")},
    {"minimum_material", QT_TRANSLATE_NOOP("WhereUsedField", "Minimum Material")},
    {"minor", QT_TRANSLATE_NOOP("WhereUsedField", "Minor Diameter")},
    {"module", QT_TRANSLATE_NOOP("WhereUsedField", "Module")},
    {"neutral_radius", QT_TRANSLATE_NOOP("WhereUsedField", "Neutral Radius")},
    {"nominal_radius", QT_TRANSLATE_NOOP("WhereUsedField", "Nominal Radius")},
    {"nut_distance", QT_TRANSLATE_NOOP("WhereUsedField", "Nut Distance")},
    {"nut_thickness", QT_TRANSLATE_NOOP("WhereUsedField", "Nut Thickness")},
    {"nut_width", QT_TRANSLATE_NOOP("WhereUsedField", "Nut Width")},
    {"offset", QT_TRANSLATE_NOOP("WhereUsedField", "Offset")},
    {"offset1", QT_TRANSLATE_NOOP("WhereUsedField", "Offset 1")},
    {"offset2", QT_TRANSLATE_NOOP("WhereUsedField", "Offset 2")},
    {"offset_thickness", QT_TRANSLATE_NOOP("WhereUsedField", "Offset Thickness")},
    {"offset_width", QT_TRANSLATE_NOOP("WhereUsedField", "Offset Width")},
    {"outside", QT_TRANSLATE_NOOP("WhereUsedField", "Outside")},
    {"own_inside", QT_TRANSLATE_NOOP("WhereUsedField", "Face Inside")},
    {"own_outside", QT_TRANSLATE_NOOP("WhereUsedField", "Face Outside")},
    {"passes", QT_TRANSLATE_NOOP("WhereUsedField", "Passes")},
    {"penetration", QT_TRANSLATE_NOOP("WhereUsedField", "Penetration s")},
    {"pilot_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Pilot Diameter")},
    {"pitch", QT_TRANSLATE_NOOP("WhereUsedField", "Pitch")},
    {"position", QT_TRANSLATE_NOOP("WhereUsedField", "Position")},
    {"pressure_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Pressure Angle")},
    {"quantity", QT_TRANSLATE_NOOP("WhereUsedField", "Quantity")},
    {"radial_clearance", QT_TRANSLATE_NOOP("WhereUsedField", "Radial Clearance")},
    {"radii", QT_TRANSLATE_NOOP("WhereUsedField", "Radius")},
    {"radius", QT_TRANSLATE_NOOP("WhereUsedField", "Radius")},
    {"ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Ratio")},
    {"reference_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Reference Diameter")},
    {"relief", QT_TRANSLATE_NOOP("WhereUsedField", "Relief")},
    {"rest", QT_TRANSLATE_NOOP("WhereUsedField", "Rest Position")},
    {"rest_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Rest Angle")},
    {"reveal_height", QT_TRANSLATE_NOOP("WhereUsedField", "Reveal Height")},
    {"revolutions", QT_TRANSLATE_NOOP("WhereUsedField", "Revolutions")},
    {"rib_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Rib Angle")},
    {"rib_draft_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Rib Draft Angle")},
    {"rib_height", QT_TRANSLATE_NOOP("WhereUsedField", "Rib Height")},
    {"rib_length", QT_TRANSLATE_NOOP("WhereUsedField", "Rib Length")},
    {"rib_offset", QT_TRANSLATE_NOOP("WhereUsedField", "Rib Offset")},
    {"rib_thickness", QT_TRANSLATE_NOOP("WhereUsedField", "Rib Thickness")},
    {"ribs", QT_TRANSLATE_NOOP("WhereUsedField", "Ribs")},
    {"roof_sag", QT_TRANSLATE_NOOP("WhereUsedField", "Roof Sag")},
    {"root", QT_TRANSLATE_NOOP("WhereUsedField", "Root")},
    {"root_chord", QT_TRANSLATE_NOOP("WhereUsedField", "Root Chord")},
    {"root_gap", QT_TRANSLATE_NOOP("WhereUsedField", "Root Gap")},
    {"root_gap1", QT_TRANSLATE_NOOP("WhereUsedField", "Root Gap g1")},
    {"root_gap2", QT_TRANSLATE_NOOP("WhereUsedField", "Root Gap g2")},
    {"rotation_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Rotation Angle")},
    {"run_out", QT_TRANSLATE_NOOP("WhereUsedField", "Runout")},
    {"scale", QT_TRANSLATE_NOOP("WhereUsedField", "Scale")},
    {"scale_copies", QT_TRANSLATE_NOOP("WhereUsedField", "Scale Copies")},
    {"scale_groups", QT_TRANSLATE_NOOP("WhereUsedField", "Scale Groups")},
    {"screw_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Screw Diameter")},
    {"seam", QT_TRANSLATE_NOOP("WhereUsedField", "Seam")},
    {"second", QT_TRANSLATE_NOOP("WhereUsedField", "Second")},
    {"section_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Section Diameter")},
    {"section_size", QT_TRANSLATE_NOOP("WhereUsedField", "Section Size")},
    {"setback", QT_TRANSLATE_NOOP("WhereUsedField", "Setback")},
    {"sharp_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Sharp Angle")},
    {"short", QT_TRANSLATE_NOOP("WhereUsedField", "Short Side")},
    {"sides", QT_TRANSLATE_NOOP("WhereUsedField", "Sides")},
    {"size", QT_TRANSLATE_NOOP("WhereUsedField", "Size")},
    {"slit_length", QT_TRANSLATE_NOOP("WhereUsedField", "Slit Length")},
    {"slit_width", QT_TRANSLATE_NOOP("WhereUsedField", "Slit Width")},
    {"slot", QT_TRANSLATE_NOOP("WhereUsedField", "Slot")},
    {"slot_length", QT_TRANSLATE_NOOP("WhereUsedField", "Slot Length")},
    {"spacing", QT_TRANSLATE_NOOP("WhereUsedField", "Spacing")},
    {"span", QT_TRANSLATE_NOOP("WhereUsedField", "Span")},
    {"start", QT_TRANSLATE_NOOP("WhereUsedField", "Start")},
    {"start_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Start Angle")},
    {"start_offset", QT_TRANSLATE_NOOP("WhereUsedField", "Start Offset")},
    {"start_radius", QT_TRANSLATE_NOOP("WhereUsedField", "Start Radius")},
    {"starts", QT_TRANSLATE_NOOP("WhereUsedField", "Starts")},
    {"sweep_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Sweep Angle")},
    {"tab_width", QT_TRANSLATE_NOOP("WhereUsedField", "Tab Width")},
    {"tabs", QT_TRANSLATE_NOOP("WhereUsedField", "Tabs")},
    {"tangency_weight", QT_TRANSLATE_NOOP("WhereUsedField", "Tangency Weight")},
    {"taper", QT_TRANSLATE_NOOP("WhereUsedField", "Taper Angle")},
    {"taper_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Taper Angle")},
    {"teeth", QT_TRANSLATE_NOOP("WhereUsedField", "Teeth")},
    {"thickness", QT_TRANSLATE_NOOP("WhereUsedField", "Thickness")},
    {"thickness2", QT_TRANSLATE_NOOP("WhereUsedField", "Thickness 2")},
    {"thickness_variation", QT_TRANSLATE_NOOP("WhereUsedField", "Thickness Variation")},
    {"tip", QT_TRANSLATE_NOOP("WhereUsedField", "Tip")},
    {"tip_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Tip Angle")},
    {"tip_chord", QT_TRANSLATE_NOOP("WhereUsedField", "Tip Chord")},
    {"tip_gap", QT_TRANSLATE_NOOP("WhereUsedField", "Tip Gap")},
    {"tolerance", QT_TRANSLATE_NOOP("WhereUsedField", "Tolerance")},
    {"tool_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Tool Diameter")},
    {"top_radius", QT_TRANSLATE_NOOP("WhereUsedField", "Top Radius")},
    {"trailing_edge_setback", QT_TRANSLATE_NOOP("WhereUsedField", "Trailing Edge Setback")},
    {"transition_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Transition Angle")},
    {"triangles", QT_TRANSLATE_NOOP("WhereUsedField", "Triangles")},
    {"twist_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Twist Angle")},
    {"twist_axis_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Twist Axis")},
    {"upper_allowance", QT_TRANSLATE_NOOP("WhereUsedField", "Upper Allowance")},
    {"upper_margin", QT_TRANSLATE_NOOP("WhereUsedField", "Upper Margin")},
    {"value", QT_TRANSLATE_NOOP("WhereUsedField", "Value")},
    {"wall", QT_TRANSLATE_NOOP("WhereUsedField", "Wall")},
    {"web", QT_TRANSLATE_NOOP("WhereUsedField", "Web")},
    {"weight", QT_TRANSLATE_NOOP("WhereUsedField", "Weight")},
    {"width", QT_TRANSLATE_NOOP("WhereUsedField", "Width")},
    {"x", QT_TRANSLATE_NOOP("WhereUsedField", "X")},
    {"x_offset", QT_TRANSLATE_NOOP("WhereUsedField", "X Offset")},
    {"y", QT_TRANSLATE_NOOP("WhereUsedField", "Y")},
    {"y_offset", QT_TRANSLATE_NOOP("WhereUsedField", "Y Offset")},
    {"z", QT_TRANSLATE_NOOP("WhereUsedField", "Z")},
};

// A sketch's values other than its dimensions, by their kind and name
// (`patterns[k4].spacing` -> patterns.spacing).
constexpr FieldLabel kSketchValueLabels[] = {
    {"conics.rho", QT_TRANSLATE_NOOP("WhereUsedField", "Conic Rho")},
    {"offsets.distance", QT_TRANSLATE_NOOP("WhereUsedField", "Offset Distance")},
    {"patterns.angle", QT_TRANSLATE_NOOP("WhereUsedField", "Pattern Angle")},
    {"patterns.radial_spacing", QT_TRANSLATE_NOOP("WhereUsedField", "Pattern Radial Spacing")},
    {"patterns.spacing", QT_TRANSLATE_NOOP("WhereUsedField", "Pattern Spacing")},
    {"patterns.spacing1", QT_TRANSLATE_NOOP("WhereUsedField", "Pattern Spacing 1")},
    {"patterns.spacing2", QT_TRANSLATE_NOOP("WhereUsedField", "Pattern Spacing 2")},
    {"texts.text", QT_TRANSLATE_NOOP("WhereUsedField", "Text")},
    // A wing's root and tip airfoil (mitcad#6185).
    {"root_profile.camber_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Root Camber")},
    {"root_profile.camber_position_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Root Camber Position")},
    {"root_profile.thickness_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Root Thickness")},
    {"tip_profile.camber_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Tip Camber")},
    {"tip_profile.camber_position_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Tip Camber Position")},
    {"tip_profile.thickness_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Tip Thickness")},
    {"trailing_edge.thickness", QT_TRANSLATE_NOOP("WhereUsedField", "Edge Thickness")},
    // A wing's section with an elliptical chord and its tip (mitcad#7196).
    {"chord_distribution.start_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Arc at Inner End")},
    {"chord_distribution.end_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Arc at Outer End")},
    {"alignment.chord_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Tip Alignment")},
    {"wingtip.chord_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "End Chord")},
    // A winglet's (mitcad#7785).
    {"wingtip.cant_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Cant Angle")},
    {"wingtip.toe_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Toe Angle")},
    {"wingtip.chord", QT_TRANSLATE_NOOP("WhereUsedField", "Winglet Tip Chord")},
    {"wingtip.junction_radius", QT_TRANSLATE_NOOP("WhereUsedField", "Junction Radius")},
    // A sketch airfoil's (mitcad#6184), as its panel names them; the last
    // two parts of `airfoils[k1].profile.camber_ratio`.
    {"placement.chord", QT_TRANSLATE_NOOP("WhereUsedField", "Chord Length")},
    {"placement.incidence_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Incidence Angle")},
    {"placement.pivot_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Pivot")},
    {"placement.x", QT_TRANSLATE_NOOP("WhereUsedField", "Position X")},
    {"placement.y", QT_TRANSLATE_NOOP("WhereUsedField", "Position Y")},
    {"profile.camber_position_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Camber Position")},
    {"profile.camber_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Camber")},
    {"profile.thickness_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Thickness")},
    // The other NACA families at a wing's ends, and a sketch's airfoil
    // (mitcad#6187).
    {"root_profile.design_lift_coefficient", QT_TRANSLATE_NOOP("WhereUsedField", "Root Design Lift Coefficient")},
    {"root_profile.leading_edge_index", QT_TRANSLATE_NOOP("WhereUsedField", "Root Leading Edge Index")},
    {"root_profile.thickness_position_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Root Thickness Position")},
    {"root_profile.uniform_load_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Root Uniform Load")},
    {"tip_profile.design_lift_coefficient", QT_TRANSLATE_NOOP("WhereUsedField", "Tip Design Lift Coefficient")},
    {"tip_profile.leading_edge_index", QT_TRANSLATE_NOOP("WhereUsedField", "Tip Leading Edge Index")},
    {"tip_profile.thickness_position_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Tip Thickness Position")},
    {"tip_profile.uniform_load_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Tip Uniform Load")},
    {"profile.design_lift_coefficient", QT_TRANSLATE_NOOP("WhereUsedField", "Design Lift Coefficient")},
    {"profile.leading_edge_index", QT_TRANSLATE_NOOP("WhereUsedField", "Leading Edge Index")},
    {"profile.thickness_position_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Thickness Position")},
    {"profile.uniform_load_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Uniform Load")},
    // A propeller's stations, tip and hub transition (mitcad#7254); a
    // station's own profile by the lines above.
    {"stations.blade_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Station Blade Angle")},
    {"stations.camber_position_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Station Camber Position")},
    {"stations.camber_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Station Camber")},
    {"stations.chord", QT_TRANSLATE_NOOP("WhereUsedField", "Station Chord")},
    {"stations.diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Station Diameter")},
    {"stations.lean", QT_TRANSLATE_NOOP("WhereUsedField", "Station Lean")},
    {"stations.radius", QT_TRANSLATE_NOOP("WhereUsedField", "Station Distance")},
    {"stations.radius_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Station Distance")},
    {"stations.sweep", QT_TRANSLATE_NOOP("WhereUsedField", "Station Sweep")},
    {"stations.thickness", QT_TRANSLATE_NOOP("WhereUsedField", "Station Thickness")},
    {"tip.chord_reference_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Tip Chord Reference")},
    {"tip.end_chord_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Tip End Chord")},
    {"tip.length", QT_TRANSLATE_NOOP("WhereUsedField", "Tip Length")},
    {"tip.rake_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Rake Angle")},
    {"transition.growth_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Size at Hub")},
    {"transition.length", QT_TRANSLATE_NOOP("WhereUsedField", "Transition Length")},
    // A fan's parts, as its panel names them (mitcad#8138).
    {"bore.across_flat", QT_TRANSLATE_NOOP("WhereUsedField", "Across Flat")},
    {"bore.diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Bore Diameter")},
    {"duct.front", QT_TRANSLATE_NOOP("WhereUsedField", "Duct in Front")},
    {"duct.length", QT_TRANSLATE_NOOP("WhereUsedField", "Duct Length")},
    {"duct.lip_radius", QT_TRANSLATE_NOOP("WhereUsedField", "Lip Radius")},
    {"duct.wall", QT_TRANSLATE_NOOP("WhereUsedField", "Duct Wall")},
    {"ears.count", QT_TRANSLATE_NOOP("WhereUsedField", "Ears")},
    {"ears.hole_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Ear Hole Diameter")},
    {"frame.corner_radius", QT_TRANSLATE_NOOP("WhereUsedField", "Corner Radius")},
    {"frame.depth", QT_TRANSLATE_NOOP("WhereUsedField", "Frame Depth")},
    {"frame.hole_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Hole Diameter")},
    {"frame.hole_spacing", QT_TRANSLATE_NOOP("WhereUsedField", "Hole Spacing")},
    {"frame.inlet_radius", QT_TRANSLATE_NOOP("WhereUsedField", "Inlet Radius")},
    {"frame.inset", QT_TRANSLATE_NOOP("WhereUsedField", "Rotor Inset")},
    {"frame.size", QT_TRANSLATE_NOOP("WhereUsedField", "Size")},
    {"hub.depth", QT_TRANSLATE_NOOP("WhereUsedField", "Cup Depth")},
    {"hub.diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Hub Diameter")},
    {"hub.inner_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Cup Inside Diameter")},
    {"hub.length", QT_TRANSLATE_NOOP("WhereUsedField", "Hub Length")},
    {"hub.nose_length", QT_TRANSLATE_NOOP("WhereUsedField", "Spinner Length")},
    {"hub.wall", QT_TRANSLATE_NOOP("WhereUsedField", "Cup Wall")},
    {"mount.bore_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Mount Bore Diameter")},
    {"mount.diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Mount Diameter")},
    {"mount.strut_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Strut Lean")},
    {"mount.strut_width", QT_TRANSLATE_NOOP("WhereUsedField", "Strut Width")},
    {"mount.struts", QT_TRANSLATE_NOOP("WhereUsedField", "Struts")},
    {"mount.thickness", QT_TRANSLATE_NOOP("WhereUsedField", "Mount Thickness")},
    {"nozzle.area_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Outlet Area")},
    {"nozzle.length", QT_TRANSLATE_NOOP("WhereUsedField", "Nozzle Length")},
    {"ring.thickness", QT_TRANSLATE_NOOP("WhereUsedField", "Ring Thickness")},
    {"ring.width", QT_TRANSLATE_NOOP("WhereUsedField", "Ring Width")},
    {"screws.circle_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Screw Circle")},
    {"screws.count", QT_TRANSLATE_NOOP("WhereUsedField", "Screws")},
    {"screws.diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Screw Hole Diameter")},
    {"scroll.floor_gap", QT_TRANSLATE_NOOP("WhereUsedField", "Gap behind Wheel")},
    {"scroll.growth", QT_TRANSLATE_NOOP("WhereUsedField", "Spiral Growth")},
    {"scroll.inlet_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Inlet Opening")},
    {"scroll.motor_hole_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Motor Hole Diameter")},
    {"scroll.outlet_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Outlet Direction")},
    {"scroll.outlet_height", QT_TRANSLATE_NOOP("WhereUsedField", "Outlet Height")},
    {"scroll.outlet_length", QT_TRANSLATE_NOOP("WhereUsedField", "Outlet Length")},
    {"scroll.outlet_width", QT_TRANSLATE_NOOP("WhereUsedField", "Housing Width")},
    {"scroll.tongue_gap", QT_TRANSLATE_NOOP("WhereUsedField", "Tongue Gap")},
    {"scroll.wall", QT_TRANSLATE_NOOP("WhereUsedField", "Housing Wall")},
    {"stator.camber_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Stator Camber")},
    {"stator.chord", QT_TRANSLATE_NOOP("WhereUsedField", "Stator Chord")},
    {"stator.count", QT_TRANSLATE_NOOP("WhereUsedField", "Stator Blades")},
    {"stator.gap", QT_TRANSLATE_NOOP("WhereUsedField", "Gap to Rotor")},
    {"stator.housing_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Motor Housing Diameter")},
    {"stator.housing_length", QT_TRANSLATE_NOOP("WhereUsedField", "Motor Housing Length")},
    {"stator.hub_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Stator Angle Inside")},
    {"stator.motor_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Motor Diameter")},
    {"stator.motor_length", QT_TRANSLATE_NOOP("WhereUsedField", "Motor Length")},
    {"stator.tail_length", QT_TRANSLATE_NOOP("WhereUsedField", "Tail Cone Length")},
    {"stator.thickness", QT_TRANSLATE_NOOP("WhereUsedField", "Stator Thickness")},
    {"stator.tip_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Stator Angle Outside")},
    {"wheel.back_plate", QT_TRANSLATE_NOOP("WhereUsedField", "Back Plate")},
    {"wheel.blade_thickness", QT_TRANSLATE_NOOP("WhereUsedField", "Blade Thickness")},
    {"wheel.inlet_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Inlet Angle")},
    {"wheel.inlet_diameter", QT_TRANSLATE_NOOP("WhereUsedField", "Inlet Diameter")},
    {"wheel.inlet_width", QT_TRANSLATE_NOOP("WhereUsedField", "Inlet Width")},
    {"wheel.outlet_angle", QT_TRANSLATE_NOOP("WhereUsedField", "Outlet Angle")},
    {"wheel.outlet_width", QT_TRANSLATE_NOOP("WhereUsedField", "Outlet Width")},
    {"wheel.shroud", QT_TRANSLATE_NOOP("WhereUsedField", "Shroud Thickness")},
    {"wheel.splitter_ratio", QT_TRANSLATE_NOOP("WhereUsedField", "Splitters Begin")},
    {"wires.length", QT_TRANSLATE_NOOP("WhereUsedField", "Wire Gap Length")},
    {"wires.width", QT_TRANSLATE_NOOP("WhereUsedField", "Wire Gap Width")},
};

// A sketch dimension's kind (core/sketch: DimensionKind and a 3D sketch's
// SpatialDimensionKind), sentence case before "dimension".
constexpr FieldLabel kDimensionLabels[] = {
    {"angle", QT_TRANSLATE_NOOP("WhereUsedDimension", "Angle")},
    {"arc_angle", QT_TRANSLATE_NOOP("WhereUsedDimension", "Arc angle")},
    {"arc_length", QT_TRANSLATE_NOOP("WhereUsedDimension", "Arc length")},
    {"concentric_distance", QT_TRANSLATE_NOOP("WhereUsedDimension", "Concentric distance")},
    {"diameter", QT_TRANSLATE_NOOP("WhereUsedDimension", "Diameter")},
    {"distance", QT_TRANSLATE_NOOP("WhereUsedDimension", "Distance")},
    // A spline's tangent handle (mitcad#3619).
    {"handle_angle", QT_TRANSLATE_NOOP("WhereUsedDimension", "Handle angle")},
    {"handle_length", QT_TRANSLATE_NOOP("WhereUsedDimension", "Handle length")},
    {"horizontal_distance", QT_TRANSLATE_NOOP("WhereUsedDimension", "Horizontal distance")},
    {"length", QT_TRANSLATE_NOOP("WhereUsedDimension", "Length")},
    {"line_distance", QT_TRANSLATE_NOOP("WhereUsedDimension", "Line distance")},
    {"linear_diameter", QT_TRANSLATE_NOOP("WhereUsedDimension", "Linear diameter")},
    {"major_radius", QT_TRANSLATE_NOOP("WhereUsedDimension", "Major radius")},
    {"minor_radius", QT_TRANSLATE_NOOP("WhereUsedDimension", "Minor radius")},
    {"offset", QT_TRANSLATE_NOOP("WhereUsedDimension", "Offset")},
    {"offset_along", QT_TRANSLATE_NOOP("WhereUsedDimension", "Offset along")},
    {"point_line_distance", QT_TRANSLATE_NOOP("WhereUsedDimension", "Point to line distance")},
    {"radius", QT_TRANSLATE_NOOP("WhereUsedDimension", "Radius")},
    // A control polygon segment (mitcad#4706).
    {"segment_angle", QT_TRANSLATE_NOOP("WhereUsedDimension", "Segment angle")},
    {"segment_length", QT_TRANSLATE_NOOP("WhereUsedDimension", "Segment length")},
    {"extension", QT_TRANSLATE_NOOP("WhereUsedDimension", "Extension")},
    {"spacing", QT_TRANSLATE_NOOP("WhereUsedDimension", "Spacing")},
    {"spline_length", QT_TRANSLATE_NOOP("WhereUsedDimension", "Spline length")},
    {"tangent_circle_distance", QT_TRANSLATE_NOOP("WhereUsedDimension", "Tangent circle distance")},
    {"tangent_distance", QT_TRANSLATE_NOOP("WhereUsedDimension", "Tangent distance")},
    {"tangent_magnitude", QT_TRANSLATE_NOOP("WhereUsedDimension", "Tangent magnitude")},
    {"tangent_point_distance", QT_TRANSLATE_NOOP("WhereUsedDimension", "Tangent point distance")},
    {"vertical_distance", QT_TRANSLATE_NOOP("WhereUsedDimension", "Vertical distance")},
};

// The English source of `name`'s label in `labels`, null for none.
template <std::size_t N>
const char* labelOf(const FieldLabel (&labels)[N], const QString& name) {
  const QByteArray key = name.toUtf8();
  const auto found = std::find_if(std::begin(labels), std::end(labels),
                                  [&key](const FieldLabel& entry) { return std::strcmp(entry.name, key.constData()) == 0; });
  return found == std::end(labels) ? nullptr : found->label;
}

// A slot's parts without the items' ids: `dimensions[k3].length` gives
// dimensions, length; `radii[2]` gives radii.
QStringList slotParts(const QString& slot) {
  QStringList parts;
  for (QString part : slot.split(QLatin1Char('.'), Qt::SkipEmptyParts)) {
    const int item = part.indexOf(QLatin1Char('['));
    if (item >= 0) {
      part.truncate(item);
    }
    parts << part;
  }
  return parts;
}

// Whether a slot is a second side's (`extent.side2.distance`,
// `thin.side2.thickness`): a part before its name is side2.
bool secondSide(const QStringList& parts) {
  return parts.mid(0, parts.size() - 1).contains(QStringLiteral("side2"));
}

// Extrude's fields by the panel's own labels (ExtrudeCommands.cpp,
// sideInputs and the thin inputs), a second side's with its 2 as the
// panel shows it; empty for a field the panel does not show.
QString extrudeLabel(const QStringList& parts) {
  if (parts.size() < 2) {
    return {};
  }
  const QString& name = parts.last();
  const QString& group = parts.first();
  const bool second = secondSide(parts);
  const QString two = QStringLiteral("2");
  if (group == QStringLiteral("start") && name == QStringLiteral("offset")) {
    return QCoreApplication::translate("WhereUsedField", "Start Offset");
  }
  if (group == QStringLiteral("extent")) {
    if (name == QStringLiteral("distance")) {
      return second ? QObject::tr("Distance %1").arg(two) : QObject::tr("Distance");
    }
    if (name == QStringLiteral("taper")) {
      return second ? QObject::tr("Taper Angle %1").arg(two) : QObject::tr("Taper Angle");
    }
    if (name == QStringLiteral("offset")) {
      return second ? QObject::tr("Offset %1").arg(two) : QObject::tr("Offset");
    }
  }
  if (group == QStringLiteral("thin") && name == QStringLiteral("thickness")) {
    return second ? QObject::tr("Wall Thickness 2") : QObject::tr("Wall Thickness");
  }
  return {};
}

} // namespace

QString whereUsedField(const QJsonObject& use) {
  const QString slot = text(use, "slot");
  const QStringList parts = slotParts(slot);
  // The model's words, English: only for a slot of a name without a label.
  const QString words = capitalized(text(use, "field"));
  if (parts.isEmpty()) {
    return words;
  }
  const QString& name = parts.last();
  if (text(use, "kind") == QStringLiteral("dimension")) {
    const char* label = labelOf(kDimensionLabels, name);
    return label != nullptr ? QCoreApplication::translate("WhereUsedDimension", label) : words;
  }
  if (text(use, "owner_type") == QStringLiteral("extrude")) {
    const QString label = extrudeLabel(parts);
    if (!label.isEmpty()) {
      return label;
    }
  }
  // A joint's offset along its Z axis, as its panel names it beside X
  // Offset and Y Offset (mitcad#5683); other features' Offset stays.
  if (text(use, "owner_type") == QStringLiteral("joint") && parts.size() == 1 && name == QStringLiteral("offset")) {
    return QCoreApplication::translate("WhereUsedField", "Z Offset");
  }
  const char* label = nullptr;
  if (parts.size() >= 2) {
    label = labelOf(kSketchValueLabels, parts.at(parts.size() - 2) + QLatin1Char('.') + name);
  }
  if (label == nullptr) {
    label = labelOf(kFieldLabels, name);
  }
  if (label == nullptr) {
    return words;
  }
  const QString translated = QCoreApplication::translate("WhereUsedField", label);
  return secondSide(parts) ? QCoreApplication::translate("WhereUsedField", "%1 of Side 2").arg(translated)
                           : translated;
}

WhereUsedRow whereUsedRow(const QJsonObject& use) {
  WhereUsedRow row;
  const QString kind = text(use, "kind");
  const QString parameter = text(use, "parameter");
  const QString field = whereUsedField(use);
  const bool own = use.value(QStringLiteral("own")).toBool();
  row.owner = text(use, "owner");
  if (row.owner.isEmpty() && kind == QStringLiteral("formula")) {
    row.owner = WhereUsedDialog::tr("User Parameters");
  }
  // A use inside a component other than the design's root names it
  // (mitcad#3308).
  const QString component = text(use, "component");
  if (!row.owner.isEmpty() && !component.isEmpty()) {
    row.owner = WhereUsedDialog::tr("%1 in %2").arg(row.owner, component);
  }
  if (!row.owner.isEmpty() && use.value(QStringLiteral("suppressed")).toBool()) {
    row.owner = WhereUsedDialog::tr("%1 (suppressed)").arg(row.owner);
  }
  if (kind == QStringLiteral("dimension")) {
    row.use = own ? WhereUsedDialog::tr("%1 dimension %2").arg(field, parameter)
                  : WhereUsedDialog::tr("%1 dimension").arg(field);
  } else if (kind == QStringLiteral("field")) {
    row.use = own ? WhereUsedDialog::tr("%1 (%2)").arg(field, parameter) : field;
  } else if (kind == QStringLiteral("formula")) {
    row.use = WhereUsedDialog::tr("Formula of %1").arg(parameter);
  } else {
    row.use = capitalized(modelMessage(text(use, "text")));
  }
  if (kind != QStringLiteral("other")) {
    row.value = text(use, "expression");
  }
  QStringList via;
  for (const QJsonValue& name : use.value(QStringLiteral("via")).toArray()) {
    via << name.toString();
  }
  row.reached = via.isEmpty() ? WhereUsedDialog::tr("Directly")
                              : WhereUsedDialog::tr("Through %1").arg(via.join(QStringLiteral(", ")));
  return row;
}

QStringList whereUsedParameters(const ParameterSource& source, const QString& expression, const QString& own) {
  if (!source.query) {
    return {};
  }
  QJsonObject query{{QStringLiteral("expression"), expression}};
  if (!own.trimmed().isEmpty()) {
    query.insert(QStringLiteral("own"), own.trimmed());
  }
  try {
    QStringList names;
    for (const QJsonValue& name : runQuery(source, query).value(QStringLiteral("parameters")).toArray()) {
      names << name.toString();
    }
    return names;
  } catch (const std::exception&) {
    return {};
  }
}

WhereUsedDialog::WhereUsedDialog(ParameterSource source, const QStringList& parameters, QWidget* parent)
    : QDialog(parent), m_source(std::move(source)) {
  setWindowTitle(tr("Where Used"));
  setObjectName(QStringLiteral("whereUsed"));
  auto* layout = new QVBoxLayout(this);
  auto* form = new QFormLayout;
  m_choice = new QComboBox;
  m_choice->setObjectName(QStringLiteral("whereUsedParameter"));
  m_choice->setAccessibleName(tr("Parameter"));
  m_choice->setToolTip(tr("The parameter whose uses are listed"));
  m_choice->addItems(parameters);
  // One parameter: nothing to choose.
  m_choice->setEnabled(parameters.size() > 1);
  form->addRow(tr("Parameter"), m_choice);
  layout->addLayout(form);
  m_summary = new QLabel;
  m_summary->setObjectName(QStringLiteral("whereUsedSummary"));
  m_summary->setWordWrap(true);
  m_summary->setTextInteractionFlags(Qt::TextSelectableByMouse);
  layout->addWidget(m_summary);
  m_list = new QTreeWidget;
  panel::setCompactIndentation(m_list, panel::Indent::Flat);
  m_list->setObjectName(QStringLiteral("whereUsedList"));
  m_list->setAccessibleName(tr("Uses"));
  m_list->setColumnCount(4);
  m_list->setHeaderLabels({tr("Owner"), tr("Use"), tr("Value"), tr("Reached")});
  m_list->setRootIsDecorated(false);
  m_list->setUniformRowHeights(true);
  m_list->setSelectionMode(QAbstractItemView::SingleSelection);
  m_list->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_list->header()->setStretchLastSection(true);
  layout->addWidget(m_list, 1);
  m_empty = new QLabel;
  m_empty->setObjectName(QStringLiteral("whereUsedEmpty"));
  m_empty->setWordWrap(true);
  m_empty->hide();
  layout->addWidget(m_empty);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(buttons);
  connect(m_choice, &QComboBox::currentIndexChanged, this, [this] { refresh(); });
  refresh();
}

QString WhereUsedDialog::parameter() const {
  return m_choice->currentText();
}

void WhereUsedDialog::showParameter(const QString& name) {
  const int index = m_choice->findText(name);
  if (index >= 0) {
    m_choice->setCurrentIndex(index);
  }
}

QSize WhereUsedDialog::sizeHint() const {
  return QDialog::sizeHint().expandedTo(QSize(640, 360));
}

void WhereUsedDialog::refresh() {
  const QString name = parameter();
  m_list->clear();
  m_empty->hide();
  m_summary->clear();
  if (name.isEmpty() || !m_source.query) {
    return;
  }
  QJsonObject answer;
  try {
    answer = runQuery(m_source, {{QStringLiteral("name"), name}});
  } catch (const ModelBusy&) {
    m_empty->setText(tr("Could not list the uses while the design is computing. Try again when it is done."));
    m_empty->show();
    qDebug().noquote() << QStringLiteral("Where used %1 failed: the design is computing").arg(name);
    return;
  } catch (const std::exception& error) {
    m_empty->setText(tr("Could not list the uses of %1: %2").arg(name, modelMessage(error.what())));
    m_empty->show();
    qDebug().noquote() << QStringLiteral("Where used %1 failed: %2")
                              .arg(name, logname::text(QString::fromUtf8(error.what())));
    return;
  }
  const QString kind = text(answer, "kind");
  const QString expression = text(answer, "expression");
  if (kind == QStringLiteral("user")) {
    m_summary->setText(tr("User parameter %1 = %2").arg(name, expression));
  } else if (kind == QStringLiteral("linked")) {
    m_summary->setText(tr("Linked parameter %1 = %2").arg(name, expression));
  } else if (kind == QStringLiteral("reference")) {
    m_summary->setText(tr("Measured value %1 of a driven dimension").arg(name));
  } else {
    m_summary->setText(tr("Model parameter %1 = %2").arg(name, expression));
  }
  QStringList logged;
  const QJsonArray uses = answer.value(QStringLiteral("uses")).toArray();
  for (const QJsonValue& value : uses) {
    const WhereUsedRow row = whereUsedRow(value.toObject());
    auto* item = new QTreeWidgetItem(m_list, {row.owner, row.use, row.value, row.reached});
    item->setToolTip(2, row.value);
    logged << QStringLiteral("%1 | %2 | %3 | %4").arg(row.owner, row.use, row.value, row.reached);
  }
  for (int column = 0; column < 3; ++column) {
    m_list->resizeColumnToContents(column);
  }
  if (uses.isEmpty()) {
    m_empty->setText(tr("Nothing in this design uses %1.").arg(name));
    m_empty->show();
    qDebug().noquote() << QStringLiteral("Where used %1: no use").arg(name);
  } else {
    qDebug().noquote() << QStringLiteral("Where used %1: %2 use(s): %3")
                              .arg(name)
                              .arg(uses.size())
                              .arg(logged.join(QStringLiteral("; ")));
  }
}

bool openWhereUsed(QWidget* from, const QStringList& parameters) {
  const ParameterSource* source = parameterSourceOf(from);
  if (source == nullptr || !source->query || parameters.isEmpty()) {
    return false;
  }
  const QPointer<QWidget> field(from);
  qDebug().noquote() << QStringLiteral("Where used opened: %1").arg(parameters.join(QStringLiteral(", ")));
  WhereUsedDialog dialog(*source, parameters, from->window());
  prepareModal(&dialog);
  execDialog(&dialog);
  qDebug().noquote() << QStringLiteral("Where used closed: %1").arg(dialog.parameter());
  // The keyboard back where it was: an open command's field keeps its text.
  if (field && field->isVisible()) {
    field->setFocus(Qt::OtherFocusReason);
  }
  return true;
}

} // namespace mitcad
