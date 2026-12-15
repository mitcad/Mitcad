// SPDX-License-Identifier: MIT
#include "RibbonLabels.hpp"

#include <QChar>
#include <QCoreApplication>
#include <QSettings>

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
    {"view.annotations", QT_TRANSLATE_NOOP("RibbonLabel", "Notes")},
    {"inspect.print_analysis", QT_TRANSLATE_NOOP("RibbonLabel", "Analysis")},
    {"sheet.export_dxf", QT_TRANSLATE_NOOP("RibbonLabel", "Flat DXF")},
    {"make.export_face_dxf", QT_TRANSLATE_NOOP("RibbonLabel", "Face DXF")},
    {"make.split_for_bed", QT_TRANSLATE_NOOP("RibbonLabel", "Split")},
    {"make.print_regions", QT_TRANSLATE_NOOP("RibbonLabel", "Regions")},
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
    {"sketch.constraint.perpendicular", QT_TRANSLATE_NOOP("RibbonLabel", "Perpend.")},
    {"sketch.insert_dxf", QT_TRANSLATE_NOOP("RibbonLabel", "DXF")},
    {"sketch.finish", QT_TRANSLATE_NOOP("RibbonLabel", "Finish")},
    {"sketch.cancel", QT_TRANSLATE_NOOP("RibbonLabel", "Cancel")},
    // Drawing and Cut Sheet
    {"drawing.close", QT_TRANSLATE_NOOP("RibbonLabel", "Close")},
    {"drawing.flat_pattern_view", QT_TRANSLATE_NOOP("RibbonLabel", "Flat View")},
    {"drawing.projected_view", QT_TRANSLATE_NOOP("RibbonLabel", "Projected")},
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
    // Manage's Libraries (mitcad#2774).
    {"tools.library_parts", QT_TRANSLATE_NOOP("RibbonLabel", "Components")},
    {"tools.publish_library", QT_TRANSLATE_NOOP("RibbonLabel", "Publish")},
    // The Library Manager (mitcad#2776).
    {"tools.library_manager", QT_TRANSLATE_NOOP("RibbonLabel", "Manager")},
    // CNC › Setup's Libraries button: the Libraries window (tools, machines,
    // holders; ML1), opened on its Tools tab.
    {"tools.cam_tool_library", QT_TRANSLATE_NOOP("RibbonLabel", "Libraries")},
    // Manage's Share (mitcad#2777): apart from Libraries' Publish.
    {"cloud.publish_design", QT_TRANSLATE_NOOP("RibbonLabel", "Cloud")},
    // The Manage and Laser tabs' long names, elided under their icons
    // (mitcad#2791).
    {"solid.materials", QT_TRANSLATE_NOOP("RibbonLabel", "Materials")},
    {"file.design_properties", QT_TRANSLATE_NOOP("RibbonLabel", "Properties")},
    {"sheet.export_bend_table", QT_TRANSLATE_NOOP("RibbonLabel", "Bend Table")},
    // The Assembly tab's wide Assemble group and its Insert group
    // (mitcad#2859): names too long under an icon in some languages.
    {"assemble.as_built_joint", QT_TRANSLATE_NOOP("RibbonLabel", "As-Built")},
    {"assemble.joint_origin", QT_TRANSLATE_NOOP("RibbonLabel", "Origin")},
    {"assemble.rigid_group", QT_TRANSLATE_NOOP("RibbonLabel", "Rigid")},
    {"assemble.drive_joint", QT_TRANSLATE_NOOP("RibbonLabel", "Drive")},
    {"assemble.animate_joint", QT_TRANSLATE_NOOP("RibbonLabel", "Animate")},
    {"insert.library_component", QT_TRANSLATE_NOOP("RibbonLabel", "Library")},
    // The Surface tab's Curves group (mitcad#3532); Offset Curve keeps its
    // name, Offset being Offset Plane's label on the same tab.
    {"surface.curve_on_face", QT_TRANSLATE_NOOP("RibbonLabel", "On Face")},
    {"solid.blend_curve", QT_TRANSLATE_NOOP("RibbonLabel", "Blend")},
    {"solid.intersection_curve", QT_TRANSLATE_NOOP("RibbonLabel", "Intersect")},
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
    {"build.flip", QT_TRANSLATE_NOOP("RibbonLabel", "Flip")},
    {"build.rotate", QT_TRANSLATE_NOOP("RibbonLabel", "Rotate 90°")},
    {"build.cut_list", QT_TRANSLATE_NOOP("RibbonLabel", "Cut List")},
    {"build.welds", QT_TRANSLATE_NOOP("RibbonLabel", "Welds")},
    {"make.plates", QT_TRANSLATE_NOOP("RibbonLabel", "Plates")},
    {"make.cam_contour", QT_TRANSLATE_NOOP("RibbonLabel", "Contour")},
    {"manage.units", QT_TRANSLATE_NOOP("RibbonLabel", "Units")},
    {"sketch.constraint.coincident", QT_TRANSLATE_NOOP("RibbonLabel", "Coincident")},
    {"sketch.constraint.tangent", QT_TRANSLATE_NOOP("RibbonLabel", "Tangent")},
    {"sketch.constraint.parallel", QT_TRANSLATE_NOOP("RibbonLabel", "Parallel")},
    {"sketch.constraint.fix", QT_TRANSLATE_NOOP("RibbonLabel", "Fix/Unfix")},
    {"drawing.base_view", QT_TRANSLATE_NOOP("RibbonLabel", "Base View")},
    {"solid.appearance", QT_TRANSLATE_NOOP("RibbonLabel", "Appearance")},
    {"view.rendered", QT_TRANSLATE_NOOP("RibbonLabel", "Rendered")},
};

// The short labels whose English word means another thing on another
// button, each in a context of its own so that a language can tell them
// apart (mitcad#4598): Drawing's Finish is a surface finish, Sketch's
// Finish ends the sketch.
struct OwnContextLabel {
  const char* command;
  const char* context;
  const char* label;
};

const OwnContextLabel kOwnContextLabels[] = {
    {"drawing.finish", "DrawingRibbonLabel", QT_TRANSLATE_NOOP("DrawingRibbonLabel", "Finish")},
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

int ribbonLabelWidthLimit(int iconPixels) { return iconPixels * 5 / 2; }

} // namespace mitcad
