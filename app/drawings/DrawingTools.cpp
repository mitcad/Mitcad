// SPDX-License-Identifier: MIT
#include "DrawingTools.hpp"

#include <algorithm>
#include <cmath>

#include <QCoreApplication>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QSet>
#include <QStringList>

#include "../framework/LengthUnits.hpp"
#include "../framework/Numbers.hpp"

namespace mitcad::drawings {
namespace {

// The file's texts in the context DrawingTools, where lupdate records them
// too (mitcad#1472).
struct Text {
  Q_DECLARE_TR_FUNCTIONS(DrawingTools)
};

QJsonArray point(const QPointF& p) { return QJsonArray{p.x(), p.y()}; }

bool yes(const QString& value) { return value == QStringLiteral("true"); }

// A text before or after a value, trimmed, with a line break kept at its
// end next to the value (`atEnd`: a text before; else one after,
// mitcad#2212): a hole callout's own lines then stand above or below the
// hole's. Spaces around that line break are trimmed; a line break alone is
// nothing. The model keeps it so (`FormatEdit`).
QString trimmedKeepingBreak(const QString& value, bool atEnd) {
  const QString trimmed = value.trimmed();
  if (trimmed.isEmpty()) {
    return trimmed;
  }
  const auto isSpace = [](QChar c) { return c.isSpace() && c != QLatin1Char('\n') && c != QLatin1Char('\r'); };
  qsizetype i = atEnd ? value.size() - 1 : 0;
  while (i >= 0 && i < value.size() && isSpace(value.at(i))) {
    i += atEnd ? -1 : 1;
  }
  const bool breaks =
      i >= 0 && i < value.size() && (value.at(i) == QLatin1Char('\n') || value.at(i) == QLatin1Char('\r'));
  if (!breaks) {
    return trimmed;
  }
  return atEnd ? QString(trimmed + QStringLiteral("\n")) : QString(QStringLiteral("\n") + trimmed);
}

// A scale option: "auto" and "fit" leave it to the model (a base view's
// fits the sheet, another's follows its parent's).
void addScale(QJsonObject& command, const QString& scale) {
  if (!scale.isEmpty() && scale != QStringLiteral("auto") && scale != QStringLiteral("fit")) {
    command.insert(QStringLiteral("scale"), scale);
  }
}

QJsonObject view(const QString& drawing, int sheet, const QString& type) {
  return {{QStringLiteral("cmd"), QStringLiteral("add_drawing_view")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("sheet"), sheet},
          {QStringLiteral("type"), type}};
}

QJsonObject baseView(const QString& drawing, int sheet, const ToolPicks& picks,
                     const QHash<QString, QString>& options) {
  if (picks.points.isEmpty()) {
    return {};
  }
  const DrawingToolDef& tool = *drawingTool(QStringLiteral("drawing.base_view"));
  // Along the 3D view's Current View or a named view (mitcad#4361): its
  // camera, which the workspace gives; none, nothing to place.
  const QString direction = optionValue(tool, options, QStringLiteral("direction"));
  const bool current = direction == QStringLiteral("current") || !namedViewOf(direction).isEmpty();
  if (current && picks.camera.isEmpty()) {
    return {};
  }
  QJsonObject command = view(drawing, sheet, QStringLiteral("base"));
  // Current View as the camera (mitcad#3661): the model turns it into the
  // view's frame. A named view's the same way, copied when placed.
  if (current) {
    command.insert(QStringLiteral("camera"), picks.camera);
  } else {
    command.insert(QStringLiteral("direction"), direction);
  }
  command.insert(QStringLiteral("at"), point(picks.points.first()));
  const QJsonObject subject = subjectOf(optionValue(tool, options, QStringLiteral("subject")));
  if (!subject.isEmpty()) {
    command.insert(QStringLiteral("subject"), subject);
  }
  // Orient In (mitcad#3661): a single component or subassembly in its own
  // axes or the assembly's; any other Shows is the assembly's.
  if (subject.value(QStringLiteral("type")).toString() == QStringLiteral("occurrence")) {
    command.insert(QStringLiteral("frame"), optionValue(tool, options, QStringLiteral("frame")));
  }
  addScale(command, optionValue(tool, options, QStringLiteral("scale")));
  // An explode view of the drawing's component (mitcad#2113); none:
  // assembled.
  const QString explode = optionValue(tool, options, QStringLiteral("explode"));
  if (!explode.isEmpty()) {
    command.insert(QStringLiteral("explode"), explode);
    // One step of it alone (mitcad#7285), by its number; 0: every step.
    const int step = optionValue(tool, options, QStringLiteral("explode_step")).toInt();
    if (step > 0) {
      command.insert(QStringLiteral("explode_step"), step);
    }
  }
  command.insert(QStringLiteral("style"),
                 QJsonObject{{QStringLiteral("hidden_lines"), yes(optionValue(tool, options, QStringLiteral("hidden_lines")))},
                             {QStringLiteral("tangent_edges"), yes(optionValue(tool, options, QStringLiteral("tangent_edges")))},
                             {QStringLiteral("shaded"), yes(optionValue(tool, options, QStringLiteral("shaded")))},
                             // Edges (mitcad#4621): a shaded view's strokes
                             // over its faces, on unless turned off.
                             {QStringLiteral("edges"), yes(optionValue(tool, options, QStringLiteral("edges")))}});
  return command;
}

// Flat Pattern View (mitcad#2446): a base view of the Flat Pattern its
// Shows names, where the click is.
QJsonObject flatPatternViewTool(const QString& drawing, int sheet, const ToolPicks& picks,
                                const QHash<QString, QString>& options) {
  if (picks.points.isEmpty()) {
    return {};
  }
  const DrawingToolDef& tool = *drawingTool(QStringLiteral("drawing.flat_pattern_view"));
  const QPointF at = picks.points.first();
  // Flip at placement (mitcad#4781): the blank seen from the other side of
  // the body's Seen From from the start.
  return flatPatternView(drawing, sheet, optionValue(tool, options, QStringLiteral("subject")),
                         optionValue(tool, options, QStringLiteral("scale")),
                         yes(optionValue(tool, options, QStringLiteral("bend_notes"))), &at,
                         yes(optionValue(tool, options, QStringLiteral("flipped"))));
}

QJsonObject projectedView(const QString& drawing, int sheet, const ToolPicks& picks,
                          const QHash<QString, QString>& /*options*/) {
  if (picks.view <= 0 || picks.points.isEmpty()) {
    return {};
  }
  QJsonObject command = view(drawing, sheet, QStringLiteral("projected"));
  command.insert(QStringLiteral("parent"), picks.view);
  command.insert(QStringLiteral("at"), point(picks.points.last()));
  return command;
}

// Auxiliary View (mitcad#5184): square to the straight edge clicked on a
// view (the model finds the edge at the click), placed where the second
// click is, which says the side it looks from.
QJsonObject auxiliaryView(const QString& drawing, int sheet, const ToolPicks& picks,
                          const QHash<QString, QString>& options) {
  if (picks.view <= 0 || picks.points.size() < 2) {
    return {};
  }
  const DrawingToolDef& tool = *drawingTool(QStringLiteral("drawing.auxiliary_view"));
  QJsonObject command = view(drawing, sheet, QStringLiteral("auxiliary"));
  command.insert(QStringLiteral("parent"), picks.view);
  command.insert(QStringLiteral("edge"), point(picks.points.first()));
  command.insert(QStringLiteral("at"), point(picks.points.last()));
  const QString letter = optionValue(tool, options, QStringLiteral("letter")).trimmed();
  if (!letter.isEmpty()) {
    command.insert(QStringLiteral("letter"), letter);
  }
  return command;
}

QJsonObject sectionView(const QString& drawing, int sheet, const ToolPicks& picks,
                        const QHash<QString, QString>& options) {
  const DrawingToolDef& tool = *drawingTool(QStringLiteral("drawing.section_view"));
  // A local section (mitcad#3519): the boundary's corners cut in the view
  // they were drawn on, to the depth the panel gives (a depth that is no
  // number goes as 0, which the model refuses in words).
  if (yes(optionValue(tool, options, QStringLiteral("local")))) {
    // Its depth picked on a view across it (mitcad#3854): the click there
    // (`local_depth_view`, `local_depth_at` as "x,y" on the sheet), which
    // the model finds an edge, an axis or a hole's center at.
    QJsonObject depthFrom;
    bool viewOk = false;
    const int depthView = options.value(QStringLiteral("local_depth_view")).toInt(&viewOk);
    const QStringList depthAt = options.value(QStringLiteral("local_depth_at")).split(QLatin1Char(','));
    if (viewOk && depthView > 0 && depthAt.size() == 2) {
      depthFrom = QJsonObject{{QStringLiteral("view"), depthView},
                              {QStringLiteral("at"), QJsonArray{depthAt.at(0).trimmed().toDouble(),
                                                                depthAt.at(1).trimmed().toDouble()}}};
    }
    // A local section already cut (`local_index` among those of the view
    // drawn on), changed from the view's panel (mitcad#3854).
    bool indexOk = false;
    const int index = options.value(QStringLiteral("local_index")).toInt(&indexOk);
    const bool editing = indexOk && index >= 0;
    const auto edited = [&drawing](int view, QJsonObject change) {
      return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                         {QStringLiteral("drawing"), drawing},
                         {QStringLiteral("view"), view},
                         {QStringLiteral("edit_local_section"), change}};
    };
    // Only its depth, picked on a view across the local section's view
    // (`local_view`).
    if (yes(options.value(QStringLiteral("local_depth_only")))) {
      const int host = options.value(QStringLiteral("local_view")).toInt();
      if (!editing || host <= 0 || depthFrom.isEmpty()) {
        return {};
      }
      return edited(host, QJsonObject{{QStringLiteral("index"), index}, {QStringLiteral("depth_from"), depthFrom}});
    }
    bool ok = false;
    const double depth = optionValue(tool, options, QStringLiteral("local_depth")).trimmed().toDouble(&ok);
    QJsonObject local{{QStringLiteral("depth"), ok ? depth : 0.0}};
    // Its boundary (mitcad#3589): the loop of the lines and arcs drawn
    // in the view through the one clicked, or the corners clicked joined
    // in a freehand line, a spline or straight.
    const QString shape = optionValue(tool, options, QStringLiteral("local_boundary"));
    if (shape == QStringLiteral("sketched")) {
      if (picks.view <= 0 || picks.points.isEmpty()) {
        return {};
      }
      local.insert(QStringLiteral("sketch_at"), point(picks.points.last()));
    } else {
      if (picks.view <= 0 || picks.points.size() < 3) {
        return {};
      }
      QJsonArray boundary;
      for (const QPointF& p : picks.points) {
        boundary.append(point(p));
      }
      local.insert(QStringLiteral("boundary"), boundary);
      local.insert(QStringLiteral("shape"), shape.isEmpty() ? QStringLiteral("freehand") : shape);
    }
    // Its boundary drawn again (mitcad#3854): its depth and its depth's
    // pick kept.
    if (editing) {
      local.remove(QStringLiteral("depth"));
      local.insert(QStringLiteral("index"), index);
      return edited(picks.view, local);
    }
    // The depth picked on a view across it: nothing until that click.
    if (optionValue(tool, options, QStringLiteral("local_depth_from")) == QStringLiteral("picked")) {
      if (depthFrom.isEmpty()) {
        return {};
      }
      local.insert(QStringLiteral("depth_from"), depthFrom);
    }
    return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                       {QStringLiteral("drawing"), drawing},
                       {QStringLiteral("view"), picks.view},
                       {QStringLiteral("add_local_section"), local}};
  }
  if (picks.view <= 0 || picks.points.size() < 2) {
    return {};
  }
  QJsonObject command = view(drawing, sheet, QStringLiteral("section"));
  command.insert(QStringLiteral("parent"), picks.view);
  // An offset or an angled section (mitcad#3954): the corners of its line,
  // then where the view goes.
  const QString cut = optionValue(tool, options, QStringLiteral("cut"));
  if (cut == QStringLiteral("offset") || cut == QStringLiteral("angled")) {
    if (picks.points.size() < 4) {
      return {};
    }
    QJsonArray corners;
    for (qsizetype k = 0; k + 1 < picks.points.size(); ++k) {
      corners.append(point(picks.points[k]));
    }
    command.insert(QStringLiteral("path"), corners);
    command.insert(QStringLiteral("cut"), cut);
    command.insert(QStringLiteral("at"), point(picks.points.last()));
  } else {
    command.insert(QStringLiteral("line"), QJsonArray{point(picks.points[0]), point(picks.points[1])});
    if (picks.points.size() > 2) {
      command.insert(QStringLiteral("at"), point(picks.points[2]));
    }
  }
  command.insert(QStringLiteral("flip"), yes(optionValue(tool, options, QStringLiteral("flip"))));
  command.insert(QStringLiteral("hatch"), yes(optionValue(tool, options, QStringLiteral("hatch"))));
  // Only along the two clicks (mitcad#2479); the whole plane otherwise. A
  // half section (mitcad#3466) is such a cut from an outside edge to the
  // symmetry axis: its one side cut, the other as it is.
  command.insert(QStringLiteral("bounded"), yes(optionValue(tool, options, QStringLiteral("bounded"))) ||
                                                yes(optionValue(tool, options, QStringLiteral("half"))));
  // A section view or a cross-section, removed or revolved onto its line
  // (mitcad#3892); only a cross-section is revolved.
  const QString placement = optionValue(tool, options, QStringLiteral("placement"));
  const bool revolved = placement == QStringLiteral("revolved");
  const QString type = optionValue(tool, options, QStringLiteral("section_type"));
  if (revolved) {
    command.insert(QStringLiteral("section_type"), QStringLiteral("cross_section"));
  } else if (!type.isEmpty()) {
    command.insert(QStringLiteral("section_type"), type);
  }
  if (!placement.isEmpty()) {
    command.insert(QStringLiteral("placement"), placement);
  }
  // Its depth behind the cut (mitcad#6983): a section view's only, whose
  // field is grayed for a cross-section. What is no number the model turns
  // down in words, as 0.
  const QString depth = optionValue(tool, options, QStringLiteral("depth")).trimmed();
  if (!depth.isEmpty() && !revolved && type != QStringLiteral("cross_section")) {
    command.insert(QStringLiteral("depth"), parsePlainNumber(depth).value_or(0.0));
  }
  const QString letter = optionValue(tool, options, QStringLiteral("letter")).trimmed();
  if (!letter.isEmpty()) {
    command.insert(QStringLiteral("letter"), letter);
  }
  return command;
}

QJsonObject detailView(const QString& drawing, int sheet, const ToolPicks& picks,
                       const QHash<QString, QString>& options) {
  if (picks.view <= 0 || picks.points.isEmpty() || !(picks.radius > 0.0)) {
    return {};
  }
  const DrawingToolDef& tool = *drawingTool(QStringLiteral("drawing.detail_view"));
  QJsonObject command = view(drawing, sheet, QStringLiteral("detail"));
  command.insert(QStringLiteral("parent"), picks.view);
  command.insert(QStringLiteral("center"), point(picks.points.first()));
  command.insert(QStringLiteral("radius"), picks.radius);
  if (picks.points.size() > 1) {
    command.insert(QStringLiteral("at"), point(picks.points[1]));
  }
  addScale(command, optionValue(tool, options, QStringLiteral("scale")));
  const QString letter = optionValue(tool, options, QStringLiteral("letter")).trimmed();
  if (!letter.isEmpty()) {
    command.insert(QStringLiteral("letter"), letter);
  }
  return command;
}

QJsonObject breakView(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                      const QHash<QString, QString>& options) {
  if (picks.view <= 0 || picks.points.size() < 2) {
    return {};
  }
  const DrawingToolDef& tool = *drawingTool(QStringLiteral("drawing.break"));
  return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("view"), picks.view},
          {QStringLiteral("add_break"),
           QJsonObject{{QStringLiteral("direction"), optionValue(tool, options, QStringLiteral("direction"))},
                       {QStringLiteral("from"), point(picks.points[0])},
                       {QStringLiteral("to"), point(picks.points[1])}}}};
}

// --- The annotations' tools (mitcad#707 phase 2) ---------------------------

// An annotation on the view its picks are on: its type, the model's picks
// the workspace found, and where its placing click put it.
QJsonObject annotationOn(const QString& drawing, const ToolPicks& picks, const QString& type) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_drawing_annotation")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("type"), type},
                      {QStringLiteral("picks"), picks.picks}};
  // Of what is drawn on the sheet (mitcad#5553): no view; the workspace
  // names the sheet.
  if (picks.view > 0) {
    command.insert(QStringLiteral("view"), picks.view);
  }
  if (!picks.points.isEmpty()) {
    command.insert(QStringLiteral("at"), point(picks.points.last()));
  }
  return command;
}

// The command with where its first pick was clicked (mitcad#4109,
// `picked_at`): on a round face seen from the side the symbol's arrow goes
// to the outline clicked, not the one the model would take from the face's
// axis (elsewhere the model leaves the arrow where it was).
QJsonObject withPickedAt(QJsonObject command, const ToolPicks& picks) {
  if (!picks.clicks.isEmpty()) {
    command.insert(QStringLiteral("picked_at"), point(picks.clicks.first()));
  }
  return command;
}

// Whether the picks are there: on a view, `count` of them (kOpenPicks: two
// at least; kAutoPicks: one or two), and the placing click when the tool
// has one.
// Whether every pick names a line, an arc or a circle drawn on the sheet
// (mitcad#5553): the annotation is on the sheet, not on a view.
bool drawnOnSheet(const QJsonArray& picks) {
  for (const QJsonValue& pick : picks) {
    const QJsonObject object = pick.toObject();
    if (!object.contains(QStringLiteral("item")) || object.contains(QStringLiteral("body"))) {
      return false;
    }
  }
  return !picks.isEmpty();
}

bool picked(const ToolPicks& picks, int count, bool place) {
  if (picks.view <= 0 && !drawnOnSheet(picks.picks)) {
    return false;
  }
  const qsizetype n = picks.picks.size();
  const bool enough = count == kOpenPicks   ? n >= 2
                      : count == kAutoPicks ? n == 1 || n == 2
                                            : n == count;
  if (!enough) {
    return false;
  }
  return !place || !picks.points.isEmpty();
}

QString toolOption(const char* tool, const QHash<QString, QString>& options, const char* id) {
  const DrawingToolDef* def = drawingTool(QString::fromLatin1(tool));
  return def != nullptr ? optionValue(*def, options, QString::fromLatin1(id)) : QString();
}

int onePick(const QHash<QString, QString>& /*options*/) { return 1; }
int twoPicks(const QHash<QString, QString>& /*options*/) { return 2; }
int openPicks(const QHash<QString, QString>& /*options*/) { return kOpenPicks; }

// The Dimension tool's Type Parallel to Edge or Perpendicular to Edge
// (mitcad#5429): a linear dimension whose third pick is the straight edge
// that sets its direction. The type is also its `along`.
bool dimensionByEdge(const QString& type) {
  return type == QStringLiteral("parallel_to_edge") || type == QStringLiteral("perpendicular_to_edge");
}

int dimensionPicks(const QHash<QString, QString>& options) {
  const QString type = toolOption("drawing.dimension", options, "type");
  if (type == QStringLiteral("auto")) {
    return kAutoPicks;
  }
  if (dimensionByEdge(type)) {
    return 3; // its two picks, then its reference edge (mitcad#5429)
  }
  return type == QStringLiteral("radius") || type == QStringLiteral("diameter") ? 1 : 2;
}

QString dimensionType(const QHash<QString, QString>& options) {
  const QString type = toolOption("drawing.dimension", options, "type");
  // Auto: the picks choose (mitcad#1272). Tangent Near and Tangent Far
  // (mitcad#5674): two picks, one a round's tangent point, measured as the
  // Auto measures it (square to a straight edge, along the line from a
  // point).
  if (type == QStringLiteral("auto") || !dimensionTangentSide(type).isEmpty()) {
    return QStringLiteral("dimension");
  }
  return type == QStringLiteral("aligned") || dimensionByEdge(type) ? QStringLiteral("linear") : type;
}

QString ordinateType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("ordinate"); }
QString linearType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("linear"); }
QString centerMarkType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("center_mark"); }
QString centerlineType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("centerline"); }
QString noteType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("note"); }
QString holeCalloutType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("hole_callout"); }
QString datumType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("datum"); }
QString frameType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("frame"); }
QString finishType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("finish"); }

QJsonObject dimension(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                      const QHash<QString, QString>& options) {
  if (!picked(picks, dimensionPicks(options), true)) {
    return {};
  }
  QJsonObject command = annotationOn(drawing, picks, dimensionType(options));
  const QString type = toolOption("drawing.dimension", options, "type");
  if (type == QStringLiteral("aligned")) {
    command.insert(QStringLiteral("along"), QStringLiteral("aligned"));
  }
  // Horizontal or Vertical chosen by a right click for two rounds' sides
  // (mitcad#7829), before the Type's own direction.
  const QString axis = options.value(QLatin1String(kPlacingAxisOption));
  if (!axis.isEmpty()) {
    command.insert(QStringLiteral("along"), axis);
  }
  // Parallel to Edge or Perpendicular to Edge (mitcad#5429): its two
  // picks measured, its third the reference edge.
  if (dimensionByEdge(type) && picks.picks.size() == 3) {
    command.insert(QStringLiteral("picks"), QJsonArray{picks.picks.at(0), picks.picks.at(1)});
    command.insert(QStringLiteral("reference"), picks.picks.at(2));
    command.insert(QStringLiteral("along"), type);
  }
  return command;
}

QJsonObject ordinate(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                     const QHash<QString, QString>& options) {
  if (!picked(picks, 2, true)) {
    return {};
  }
  QJsonObject command = annotationOn(drawing, picks, QStringLiteral("ordinate"));
  command.insert(QStringLiteral("along"), toolOption("drawing.ordinate", options, "along"));
  return command;
}

QJsonObject baseline(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                     const QHash<QString, QString>& options) {
  if (!picked(picks, kOpenPicks, false)) {
    return {};
  }
  QJsonObject command = annotationOn(drawing, picks, QStringLiteral("linear"));
  command.insert(QStringLiteral("series"), toolOption("drawing.baseline", options, "series"));
  command.insert(QStringLiteral("along"), toolOption("drawing.baseline", options, "along"));
  return command;
}

// Model Items (mitcad#1406): the sketch dimensions and the model's
// annotations switched on, each as its check box says, for the views the
// picks name by their ids (the selected ones; none: all the sheet's).
QJsonObject modelItems(const QString& drawing, int sheet, const ToolPicks& picks,
                       const QHash<QString, QString>& options) {
  const bool sketch = toolOption("drawing.model_items", options, "sketch_dimensions") == QStringLiteral("true");
  const bool annotations = toolOption("drawing.model_items", options, "model_annotations") == QStringLiteral("true");
  if (!sketch && !annotations) {
    return {};
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drawing_model_items")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("sheet"), sheet},
                      {QStringLiteral("sketch_dimensions"), sketch},
                      {QStringLiteral("model_annotations"), annotations}};
  QJsonArray views;
  for (const QJsonValue& view : picks.picks) {
    if (view.isDouble() && view.toInt() > 0) {
      views.append(view.toInt());
    }
  }
  if (!views.isEmpty()) {
    command.insert(QStringLiteral("views"), views);
  }
  return command;
}

QJsonObject centerMark(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                       const QHash<QString, QString>& /*options*/) {
  return picked(picks, 1, false) ? annotationOn(drawing, picks, QStringLiteral("center_mark")) : QJsonObject();
}

QJsonObject centerline(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                       const QHash<QString, QString>& /*options*/) {
  return picked(picks, 2, false) ? annotationOn(drawing, picks, QStringLiteral("centerline")) : QJsonObject();
}

// What is drawn outside the model (mitcad#729): in the view under the
// first click when the tool's Drawn option says so and there is one, else
// on the sheet.
QJsonObject drawnOutside(const QString& drawing, int sheet, const ToolPicks& picks, const QString& type,
                         const QString& attach) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_drawing_annotation")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("type"), type}};
  if (attach == QStringLiteral("view") && picks.view > 0) {
    command.insert(QStringLiteral("view"), picks.view);
  } else {
    command.insert(QStringLiteral("sheet"), sheet);
  }
  return command;
}

QJsonObject textNote(const QString& drawing, int sheet, const ToolPicks& picks, const QHash<QString, QString>& options) {
  const QString text = toolOption("drawing.text", options, "text");
  if (picks.points.isEmpty() || text.trimmed().isEmpty()) {
    return {};
  }
  QJsonObject command =
      drawnOutside(drawing, sheet, picks, QStringLiteral("text"), toolOption("drawing.text", options, "attach"));
  command.insert(QStringLiteral("at"), point(picks.points.first()));
  command.insert(QStringLiteral("text"), text);
  // Its Bold, Italic and Underline (mitcad#5430), left out when Normal.
  const QJsonValue style = toolTextStyle(QStringLiteral("drawing.text"), options);
  if (style.isObject()) {
    command.insert(QStringLiteral("style"), style);
  }
  return command;
}

// A custom table (mitcad#5430): on the sheet, its upper left corner where
// the click was, 2 x 2 empty cells; its cells are filled in its panel or
// in place.
QJsonObject customTable(const QString& drawing, int sheet, const ToolPicks& picks,
                        const QHash<QString, QString>& /*options*/) {
  if (picks.points.isEmpty()) {
    return {};
  }
  return {{QStringLiteral("cmd"), QStringLiteral("add_drawing_annotation")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("sheet"), sheet},
          {QStringLiteral("type"), QStringLiteral("custom_table")},
          {QStringLiteral("at"), point(picks.points.first())}};
}

// A page of the Notebook, or one section of it (mitcad#8137): on the sheet,
// its frame's upper left corner where the click was, its size the model's.
QJsonObject notebookPageAt(const QString& drawing, int sheet, const ToolPicks& picks,
                           const QHash<QString, QString>& options) {
  const QString page = toolOption("drawing.notebook_page", options, "page");
  if (picks.points.isEmpty() || page.isEmpty()) {
    return {};
  }
  QJsonObject shown{{QStringLiteral("page"), page}};
  if (const QString section = toolOption("drawing.notebook_page", options, "section"); !section.isEmpty()) {
    shown.insert(QStringLiteral("section"), section);
  }
  return {{QStringLiteral("cmd"), QStringLiteral("add_drawing_annotation")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("sheet"), sheet},
          {QStringLiteral("type"), QStringLiteral("notebook_page")},
          {QStringLiteral("at"), point(picks.points.first())},
          {QStringLiteral("notebook_page"), shown}};
}

QJsonObject sketchLine(const QString& drawing, int sheet, const ToolPicks& picks,
                       const QHash<QString, QString>& options) {
  if (picks.points.size() < 2) {
    return {};
  }
  QJsonObject command =
      drawnOutside(drawing, sheet, picks, QStringLiteral("line"), toolOption("drawing.line", options, "attach"));
  command.insert(QStringLiteral("points"), QJsonArray{point(picks.points[0]), point(picks.points[1])});
  command.insert(QStringLiteral("width"), toolOption("drawing.line", options, "width"));
  command.insert(QStringLiteral("pattern"), toolOption("drawing.line", options, "pattern"));
  return command;
}

QJsonObject sketchArc(const QString& drawing, int sheet, const ToolPicks& picks,
                      const QHash<QString, QString>& options) {
  if (picks.points.size() < 3) {
    return {};
  }
  QJsonObject command =
      drawnOutside(drawing, sheet, picks, QStringLiteral("arc"), toolOption("drawing.arc", options, "attach"));
  command.insert(QStringLiteral("points"),
                 QJsonArray{point(picks.points[0]), point(picks.points[1]), point(picks.points[2])});
  command.insert(QStringLiteral("width"), toolOption("drawing.arc", options, "width"));
  command.insert(QStringLiteral("pattern"), toolOption("drawing.arc", options, "pattern"));
  return command;
}

// A circle (mitcad#4685): a whole arc about the first click through the
// second, which ends where it starts.
QJsonObject sketchCircle(const QString& drawing, int sheet, const ToolPicks& picks,
                         const QHash<QString, QString>& options) {
  if (picks.points.size() < 2 || picks.points[0] == picks.points[1]) {
    return {};
  }
  QJsonObject command =
      drawnOutside(drawing, sheet, picks, QStringLiteral("arc"), toolOption("drawing.circle", options, "attach"));
  command.insert(QStringLiteral("points"),
                 QJsonArray{point(picks.points[0]), point(picks.points[1]), point(picks.points[1])});
  command.insert(QStringLiteral("width"), toolOption("drawing.circle", options, "width"));
  command.insert(QStringLiteral("pattern"), toolOption("drawing.circle", options, "pattern"));
  return command;
}

// A rectangle (mitcad#4685): its two opposite corners; the model makes its
// four lines in one step.
QJsonObject sketchRectangle(const QString& drawing, int sheet, const ToolPicks& picks,
                            const QHash<QString, QString>& options) {
  // No width or no height: nothing to draw.
  if (picks.points.size() < 2 || std::abs(picks.points[0].x() - picks.points[1].x()) < 1e-9 ||
      std::abs(picks.points[0].y() - picks.points[1].y()) < 1e-9) {
    return {};
  }
  QJsonObject command = drawnOutside(drawing, sheet, picks, QStringLiteral("rectangle"),
                                     toolOption("drawing.rectangle", options, "attach"));
  command.insert(QStringLiteral("points"), QJsonArray{point(picks.points[0]), point(picks.points[1])});
  command.insert(QStringLiteral("width"), toolOption("drawing.rectangle", options, "width"));
  command.insert(QStringLiteral("pattern"), toolOption("drawing.rectangle", options, "pattern"));
  return command;
}

// A hatch of the closed area clicked in a view (mitcad#3323), at its angle
// and spacing; nothing outside a view or with a spacing that is no size.
QJsonObject hatchArea(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                      const QHash<QString, QString>& options) {
  if (picks.points.isEmpty() || picks.view <= 0) {
    return {};
  }
  bool number = false;
  const double spacing = toolOption("drawing.hatch", options, "spacing").trimmed().toDouble(&number);
  if (!number || !(spacing > 0.0)) {
    return {};
  }
  return {{QStringLiteral("cmd"), QStringLiteral("add_drawing_annotation")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("type"), QStringLiteral("hatch")},
          {QStringLiteral("view"), picks.view},
          {QStringLiteral("at"), point(picks.points.first())},
          {QStringLiteral("angle"), toolOption("drawing.hatch", options, "angle").toInt()},
          {QStringLiteral("spacing"), spacing}};
}

QString centerPatternType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("center_pattern"); }
QString edgeExtensionType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("edge_extension"); }

int extensionPicks(const QHash<QString, QString>& options) {
  return toolOption("drawing.edge_extension", options, "edges") == QStringLiteral("one") ? 1 : 2;
}

QJsonObject centerPattern(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                          const QHash<QString, QString>& /*options*/) {
  return picked(picks, 1, false) ? annotationOn(drawing, picks, QStringLiteral("center_pattern")) : QJsonObject();
}

QJsonObject edgeExtension(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                          const QHash<QString, QString>& options) {
  return picked(picks, extensionPicks(options), false) ? annotationOn(drawing, picks, QStringLiteral("edge_extension"))
                                                       : QJsonObject();
}

QJsonObject leaderNote(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                       const QHash<QString, QString>& options) {
  const QString text = toolOption("drawing.note", options, "text");
  if (!picked(picks, 1, true) || text.trimmed().isEmpty()) {
    return {};
  }
  QJsonObject command = annotationOn(drawing, picks, QStringLiteral("note"));
  command.insert(QStringLiteral("text"), text);
  // Its Bold, Italic and Underline (mitcad#5430), left out when Normal.
  const QJsonValue style = toolTextStyle(QStringLiteral("drawing.note"), options);
  if (style.isObject()) {
    command.insert(QStringLiteral("style"), style);
  }
  return command;
}

// A hole callout (mitcad#2054): the hole picked, then where its text goes;
// its lines are the hole's, worked out by the model.
QJsonObject holeCallout(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                        const QHash<QString, QString>& /*options*/) {
  return picked(picks, 1, true) ? annotationOn(drawing, picks, QStringLiteral("hole_callout")) : QJsonObject();
}

QJsonObject datumLabel(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                       const QHash<QString, QString>& options) {
  if (!picked(picks, 1, true)) {
    return {};
  }
  QJsonObject command = withPickedAt(annotationOn(drawing, picks, QStringLiteral("datum")), picks);
  const QString letter = toolOption("drawing.datum", options, "letter").trimmed().toUpper();
  if (!letter.isEmpty()) {
    command.insert(QStringLiteral("letter"), letter);
  }
  // Auto: a dot on a face, a triangle on an edge (mitcad#1296).
  const QString terminator = toolOption("drawing.datum", options, "terminator");
  if (terminator == QStringLiteral("triangle") || terminator == QStringLiteral("dot")) {
    command.insert(QStringLiteral("terminator"), terminator);
  }
  return command;
}

QJsonObject controlFrame(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                         const QHash<QString, QString>& options) {
  // The frame's tolerance comes from its dialog, as the model's JSON.
  const QJsonObject frame = QJsonDocument::fromJson(options.value(QStringLiteral("frame")).toUtf8()).object();
  if (!picked(picks, 1, true) || frame.isEmpty()) {
    return {};
  }
  QJsonObject command = withPickedAt(annotationOn(drawing, picks, QStringLiteral("frame")), picks);
  command.insert(QStringLiteral("frame"), frame);
  return command;
}

QJsonObject surfaceFinish(const QString& drawing, int sheet, const ToolPicks& picks,
                          const QHash<QString, QString>& options) {
  QJsonObject finish{{QStringLiteral("process"), toolOption("drawing.finish", options, "process")}};
  const QString text = toolOption("drawing.finish", options, "text").trimmed();
  if (!text.isEmpty()) {
    finish.insert(QStringLiteral("text"), text);
  }
  // Clicked on the sheet away from every view: a symbol of the sheet, its
  // root there (mitcad#4170: a general requirement, a legend's symbol).
  if (picks.view == 0 && picks.picks.isEmpty() && picks.points.size() == 1) {
    return {{QStringLiteral("cmd"), QStringLiteral("add_drawing_annotation")},
            {QStringLiteral("drawing"), drawing},
            {QStringLiteral("type"), QStringLiteral("finish")},
            {QStringLiteral("sheet"), sheet},
            {QStringLiteral("at"), point(picks.points.first())},
            {QStringLiteral("finish"), finish}};
  }
  if (!picked(picks, 1, false)) {
    return {};
  }
  QJsonObject command = withPickedAt(annotationOn(drawing, picks, QStringLiteral("finish")), picks);
  command.insert(QStringLiteral("finish"), finish);
  return command;
}

// --- Weld symbols (mitcad#2350) ---------------------------------------------

QString weldType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("weld"); }

// A weld symbol on the edge, corner or joint picked, its reference line
// where the placing click is; its welds from the panel.
QJsonObject weldSymbol(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                       const QHash<QString, QString>& options) {
  if (!picked(picks, 1, true)) {
    return {};
  }
  QHash<QString, QString> chosen;
  if (const DrawingToolDef* tool = drawingTool(QStringLiteral("drawing.weld"))) {
    for (const ToolOption& option : tool->options) {
      chosen.insert(option.id, optionValue(*tool, options, option.id));
    }
  }
  const QJsonObject weld = weldOf(chosen);
  if (weld.isEmpty()) {
    return {};
  }
  QJsonObject command = withPickedAt(annotationOn(drawing, picks, QStringLiteral("weld")), picks);
  command.insert(QStringLiteral("weld"), weld);
  return command;
}

// Weld symbols proposed for the BUILD joints of the members picked on a
// view (one at least), placed by a click beside them; each a fillet with
// the panel's size and tail. With From the Model (mitcad#2644): the
// symbols of the model's welds of the parts picked, as the welds give
// them (no size or tail of the panel's).
QJsonObject proposeWelds(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                         const QHash<QString, QString>& options) {
  if (picks.view <= 0 || picks.picks.isEmpty()) {
    return {};
  }
  if (toolOption("drawing.propose_welds", options, "from_model") == QStringLiteral("true")) {
    return {{QStringLiteral("cmd"), QStringLiteral("propose_drawing_welds")},
            {QStringLiteral("drawing"), drawing},
            {QStringLiteral("view"), picks.view},
            {QStringLiteral("picks"), picks.picks},
            {QStringLiteral("from_model"), true}};
  }
  QJsonObject weld{{QStringLiteral("arrow_side"), QJsonObject{{QStringLiteral("symbol"), QStringLiteral("fillet")}}}};
  for (const char* field : {"size", "tail"}) {
    weld = weldEdit(weld, QString::fromLatin1(field), toolOption("drawing.propose_welds", options, field));
    if (weld.isEmpty()) {
      return {};
    }
  }
  return {{QStringLiteral("cmd"), QStringLiteral("propose_drawing_welds")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("view"), picks.view},
          {QStringLiteral("picks"), picks.picks},
          {QStringLiteral("weld"), weld}};
}

void addWeldTools(QVector<DrawingToolDef>& tools) {
  const auto choice = [](const QString& id, const QString& label, const QList<QPair<QString, QString>>& choices,
                         const QString& value) {
    return ToolOption{id, label, ToolOption::Kind::Choice, choices, value};
  };
  const auto check = [](const QString& id, const QString& label) {
    return ToolOption{id, label, ToolOption::Kind::Check, {}, QStringLiteral("false")};
  };
  const auto text = [](const QString& id, const QString& label) {
    return ToolOption{id, label, ToolOption::Kind::Text, {}, QString()};
  };
  const auto icons = [](const QString& id, const QString& label, const QString& value) {
    return ToolOption{id, label, ToolOption::Kind::Icons, weldSymbolChoices(true), value};
  };
  tools.append({QStringLiteral("drawing.weld"), Text::tr("Weld Symbol"), QStringLiteral("drawing-weld"),
                Text::tr("Puts a weld symbol on an edge, a corner or a joint"), SheetPick::Picks,
                Text::tr("Click the edge, corner or joint the arrow points at"),
                {icons(QStringLiteral("arrow_symbol"), Text::tr("Arrow Side"), QStringLiteral("fillet")),
                 text(QStringLiteral("size"), Text::tr("Size")),
                 choice(QStringLiteral("measure"), Text::tr("Fillet Size"),
                        {{QStringLiteral("throat"), Text::tr("Throat (a)")}, {QStringLiteral("leg"), Text::tr("Leg (z)")}},
                        QStringLiteral("throat")),
                 text(QStringLiteral("leg2"), Text::tr("Second Leg")),
                 text(QStringLiteral("penetration"), Text::tr("Penetration")),
                 text(QStringLiteral("count"), Text::tr("Count")),
                 text(QStringLiteral("length"), Text::tr("Length")),
                 text(QStringLiteral("pitch"), Text::tr("Pitch")),
                 choice(QStringLiteral("contour"), Text::tr("Contour"),
                        {{QStringLiteral("none"), Text::tr("None")},
                         {QStringLiteral("flush"), Text::tr("Flush")},
                         {QStringLiteral("convex"), Text::tr("Convex")},
                         {QStringLiteral("concave"), Text::tr("Concave")}},
                        QStringLiteral("none")),
                 choice(QStringLiteral("finish"), Text::tr("Finish"),
                        {{QStringLiteral("none"), Text::tr("None")},
                         {QStringLiteral("grind"), Text::tr("Ground (G)")},
                         {QStringLiteral("machine"), Text::tr("Machined (M)")},
                         {QStringLiteral("chip"), Text::tr("Chipped (C)")},
                         {QStringLiteral("hammer"), Text::tr("Hammered (H)")},
                         {QStringLiteral("roll"), Text::tr("Rolled (R)")},
                         {QStringLiteral("unspecified"), Text::tr("Any Way (U)")}},
                        QStringLiteral("none")),
                 check(QStringLiteral("toes_blended"), Text::tr("Toes Blended")),
                 icons(QStringLiteral("other_symbol"), Text::tr("Other Side"), QStringLiteral("none")),
                 text(QStringLiteral("other_size"), Text::tr("Other Side Size")),
                 check(QStringLiteral("staggered"), Text::tr("Staggered")),
                 check(QStringLiteral("all_around"), Text::tr("All Around")),
                 check(QStringLiteral("field"), Text::tr("Field Weld")),
                 text(QStringLiteral("tail"), Text::tr("Tail"))},
                &weldSymbol, true, Text::tr("Click where the reference line starts"), &onePick, &weldType, true});
  tools.append({QStringLiteral("drawing.propose_welds"), Text::tr("Propose Welds"), QStringLiteral("weld-propose"),
                Text::tr("Proposes a weld symbol for each joint of the BUILD members clicked"), SheetPick::Picks,
                Text::tr("Click the members whose joints are welded, then beside them"),
                {text(QStringLiteral("size"), Text::tr("Size")), text(QStringLiteral("tail"), Text::tr("Tail")),
                 // The model's welds instead of BUILD's joints (mitcad#2644).
                 check(QStringLiteral("from_model"), Text::tr("From the Model"))},
                &proposeWelds, false, QString(), &openPicks, &weldType, true});
}

// --- Edge break symbols (ISO 13715, mitcad#3793) ----------------------------

QString edgeBreakType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("edge_break"); }

// An edge break symbol on the edge or corner picked, its reference line
// where the placing click is; its type of edge and sizes from the panel.
QJsonObject edgeBreakSymbol(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                            const QHash<QString, QString>& options) {
  if (!picked(picks, 1, true)) {
    return {};
  }
  QHash<QString, QString> chosen;
  if (const DrawingToolDef* tool = drawingTool(QStringLiteral("drawing.edge_break"))) {
    for (const ToolOption& option : tool->options) {
      chosen.insert(option.id, optionValue(*tool, options, option.id));
    }
  }
  const QJsonObject edge = edgeBreakOf(chosen);
  if (edge.isEmpty()) {
    return {};
  }
  QJsonObject command = annotationOn(drawing, picks, QStringLiteral("edge_break"));
  command.insert(QStringLiteral("edge_break"), edge);
  return command;
}

void addEdgeBreakTools(QVector<DrawingToolDef>& tools) {
  const auto text = [](const QString& id, const QString& label) {
    return ToolOption{id, label, ToolOption::Kind::Text, {}, QString()};
  };
  tools.append({QStringLiteral("drawing.edge_break"), Text::tr("Edge Break Symbol"), QStringLiteral("drawing-edge-break"),
                Text::tr("Puts an edge break symbol (ISO 13715) on an edge or a corner"), SheetPick::Picks,
                Text::tr("Click the edge or corner the arrow points at"),
                {ToolOption{QStringLiteral("deviation"), Text::tr("Edge"), ToolOption::Kind::Choice,
                            edgeDeviationChoices(), QStringLiteral("undercut")},
                 text(QStringLiteral("size"), Text::tr("Size")),
                 text(QStringLiteral("second_size"), Text::tr("Second Size"))},
                &edgeBreakSymbol, true, Text::tr("Click where the reference line starts"), &onePick, &edgeBreakType,
                true});
}

// --- The tables' tools (mitcad#707 phase 3) --------------------------------

QString balloonType(const QHash<QString, QString>& /*options*/) { return QStringLiteral("balloon"); }

// A table on the view clicked, where the placing click put it, with its
// settings.
QJsonObject tableOn(const QString& drawing, const ToolPicks& picks, const QString& type, const QJsonObject& table) {
  if (picks.view <= 0 || picks.points.size() < 2) {
    return {};
  }
  return {{QStringLiteral("cmd"), QStringLiteral("add_drawing_annotation")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("view"), picks.view},
          {QStringLiteral("type"), type},
          {QStringLiteral("at"), point(picks.points.last())},
          {QStringLiteral("table"), table}};
}

// A tool's option sent only when it is not its default (mitcad#5676): a
// sheet template's table format then gives what the option left at its
// default does not.
void insertChanged(QJsonObject& table, const QString& key, const QString& value, const QString& standard) {
  if (value != standard) {
    table.insert(key, value);
  }
}

QJsonObject holeTable(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                      const QHash<QString, QString>& options) {
  QJsonObject table;
  insertChanged(table, QStringLiteral("origin"), toolOption("drawing.hole_table", options, "origin"),
                QStringLiteral("corner"));
  insertChanged(table, QStringLiteral("tags"), toolOption("drawing.hole_table", options, "tags"),
                QStringLiteral("by_size"));
  return tableOn(drawing, picks, QStringLiteral("hole_table"), table);
}

QJsonObject partsList(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                      const QHash<QString, QString>& options) {
  QJsonObject table;
  insertChanged(table, QStringLiteral("levels"), toolOption("drawing.parts_list", options, "levels"),
                QStringLiteral("top"));
  if (yes(toolOption("drawing.parts_list", options, "group_identical"))) {
    table.insert(QStringLiteral("group_identical"), true);
  }
  QJsonObject command = tableOn(drawing, picks, QStringLiteral("parts_list"), table);
  // Its balloons with it, on by default (mitcad#725).
  if (!command.isEmpty() && yes(toolOption("drawing.parts_list", options, "balloons"))) {
    command.insert(QStringLiteral("balloons"), true);
  }
  return command;
}

// The bends of a Flat Pattern view in their order (mitcad#3124).
QJsonObject bendTable(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                      const QHash<QString, QString>& /*options*/) {
  return tableOn(drawing, picks, QStringLiteral("bend_table"), QJsonObject());
}

QJsonObject balloonOn(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                      const QHash<QString, QString>& /*options*/) {
  return picked(picks, 1, true) ? annotationOn(drawing, picks, QStringLiteral("balloon")) : QJsonObject();
}

// --- Inspection items (mitcad#6963) -----------------------------------------

// A balloon on each annotation picked, in their order, whatever sheet it is
// on.
QJsonObject inspectionBalloons(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                               const QHash<QString, QString>& /*options*/) {
  if (picks.picks.isEmpty()) {
    return {};
  }
  return {{QStringLiteral("cmd"), QStringLiteral("add_inspection_balloons")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("annotations"), picks.picks}};
}

// The table's upper left corner where the click was.
QJsonObject inspectionTable(const QString& drawing, int sheet, const ToolPicks& picks,
                            const QHash<QString, QString>& /*options*/) {
  if (picks.points.isEmpty()) {
    return {};
  }
  return {{QStringLiteral("cmd"), QStringLiteral("add_inspection_table")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("sheet"), sheet},
          {QStringLiteral("at"), point(picks.points.first())}};
}

// The design's parameters in a table (mitcad#8220), its upper left corner
// where the click was: Rows' choice, and with Chosen the names checked, one
// a line in the option.
QJsonObject parameterTable(const QString& drawing, int sheet, const ToolPicks& picks,
                           const QHash<QString, QString>& options) {
  if (picks.points.isEmpty()) {
    return {};
  }
  const QString rows = toolOption("drawing.parameter_table", options, "rows");
  QJsonObject shown{{QStringLiteral("rows"), rows}};
  if (rows == QStringLiteral("chosen")) {
    shown.insert(QStringLiteral("parameters"),
                 QJsonArray::fromStringList(options.value(QStringLiteral("parameters"))
                                                .split(QLatin1Char('\n'), Qt::SkipEmptyParts)));
  }
  return {{QStringLiteral("cmd"), QStringLiteral("add_drawing_annotation")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("sheet"), sheet},
          {QStringLiteral("type"), QStringLiteral("parameter_table")},
          {QStringLiteral("at"), point(picks.points.first())},
          {QStringLiteral("parameter_table"), shown}};
}

// The chosen item's number at the click, on the view under it.
QJsonObject fiducialAt(const QString& drawing, int sheet, const ToolPicks& picks,
                       const QHash<QString, QString>& options) {
  const int item = toolOption("drawing.fiducial", options, "item").toInt();
  if (item <= 0 || picks.points.isEmpty()) {
    return {};
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_fiducial")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("sheet"), sheet},
                      {QStringLiteral("item"), item},
                      {QStringLiteral("at"), point(picks.points.last())}};
  if (picks.view > 0) {
    command.insert(QStringLiteral("view"), picks.view);
  }
  return command;
}

void addTableTools(QVector<DrawingToolDef>& tools) {
  const auto choice = [](const QString& id, const QString& label, const QList<QPair<QString, QString>>& choices,
                         const QString& value) {
    return ToolOption{id, label, ToolOption::Kind::Choice, choices, value};
  };
  tools.append({QStringLiteral("drawing.hole_table"), Text::tr("Hole Table"), QStringLiteral("drawing-hole-table"),
                Text::tr("Lists the holes a view sees end on, tagged in the view"), SheetPick::ViewThenPlace,
                Text::tr("Click the view whose holes the table lists"),
                {choice(QStringLiteral("origin"), Text::tr("Origin"),
                        {{QStringLiteral("corner"), Text::tr("Lower Left Corner")},
                         {QStringLiteral("model"), Text::tr("Component Origin")}},
                        QStringLiteral("corner")),
                 choice(QStringLiteral("tags"), Text::tr("Tags"),
                        {{QStringLiteral("by_size"), Text::tr("By Size")}, {QStringLiteral("numbers"), Text::tr("Numbers")}},
                        QStringLiteral("by_size"))},
                &holeTable, true, Text::tr("Click where the table goes"), nullptr, nullptr, true});
  tools.append({QStringLiteral("drawing.parts_list"), Text::tr("Bill of Materials"), QStringLiteral("drawing-parts-list"),
                Text::tr("Lists the components a view shows, numbered"), SheetPick::ViewThenPlace,
                Text::tr("Click the view whose components the list shows"),
                {choice(QStringLiteral("levels"), Text::tr("Rows"),
                        {{QStringLiteral("top"), Text::tr("First Level")}, {QStringLiteral("parts"), Text::tr("Components Only")}},
                        QStringLiteral("top")),
                 ToolOption{QStringLiteral("group_identical"), Text::tr("Group identical parts"), ToolOption::Kind::Check, {},
                            QStringLiteral("false")},
                 ToolOption{QStringLiteral("balloons"), Text::tr("Balloons"), ToolOption::Kind::Check, {},
                            QStringLiteral("true")}},
                &partsList, true, Text::tr("Click where the list goes"), nullptr, nullptr, true});
  // The bends of a Flat Pattern view in the order they are made (mitcad#3124).
  tools.append({QStringLiteral("drawing.bend_table"), Text::tr("Bend Table"), QStringLiteral("drawing-bend-table"),
                Text::tr("Lists the bends of a Flat Pattern view in their order"), SheetPick::ViewThenPlace,
                Text::tr("Click the Flat Pattern view whose bends the table lists"), {}, &bendTable, true,
                Text::tr("Click where the table goes"), nullptr, nullptr, true});
  tools.append({QStringLiteral("drawing.balloon"), Text::tr("Balloon"), QStringLiteral("drawing-balloon"),
                Text::tr("Shows a component's number in the bill of materials"), SheetPick::Picks,
                Text::tr("Click an edge of the component on a view"), {}, &balloonOn, true,
                Text::tr("Click where the balloon goes"), &onePick, &balloonType, true});
  // An inspection report's items (mitcad#6963): their balloons, the table
  // that lists them and the marks that show them.
  tools.append({QStringLiteral("drawing.inspection_balloon"), Text::tr("Inspection Balloon"),
                QStringLiteral("drawing-inspection-balloon"),
                Text::tr("Numbers dimensions and annotations for an inspection report"), SheetPick::Annotation,
                Text::tr("Click a dimension or an annotation to number (Esc: done)"), {}, &inspectionBalloons, false,
                QString(), nullptr, nullptr, true});
  tools.append({QStringLiteral("drawing.inspection_table"), Text::tr("Inspection Table"),
                QStringLiteral("drawing-inspection-table"),
                Text::tr("Lists the drawing's inspection balloons with cells to fill in"), SheetPick::Point,
                Text::tr("Click where the table's upper left corner goes"), {}, &inspectionTable, false, QString(),
                nullptr, nullptr, true});
  // The design's parameters and their values (mitcad#8220); with Chosen the
  // panel lists the parameters under Rows (DrawingParameterTable.cpp).
  tools.append({QStringLiteral("drawing.parameter_table"), Text::tr("Parameter Table"),
                QStringLiteral("drawing-parameter-table"), Text::tr("Lists the design's parameters with their values"),
                SheetPick::Point, Text::tr("Click where the table's upper left corner goes"),
                {choice(QStringLiteral("rows"), Text::tr("Rows"), parameterRowChoices(), QStringLiteral("user"))},
                &parameterTable, false, QString(), nullptr, nullptr, true});
  tools.append({QStringLiteral("drawing.fiducial"), Text::tr("Fiducial"), QStringLiteral("drawing-fiducial"),
                Text::tr("Marks a place with an inspection item's number in a triangle"), SheetPick::InspectionItem,
                Text::tr("Click an inspection balloon or its row in the inspection table"),
                // The drawing's items follow this choice in the panel.
                {choice(QStringLiteral("item"), Text::tr("Item"), {{QString(), Text::tr("Click on the Sheet")}},
                        QString())},
                &fiducialAt, false, QString(), nullptr, nullptr, true});
  // A table filled by hand on the sheet (mitcad#5430), the TABLES group's
  // last.
  tools.append({QStringLiteral("drawing.custom_table"), Text::tr("Custom Table"),
                QStringLiteral("drawing-custom-table"), Text::tr("Places a table whose cells you fill in"),
                SheetPick::Point, Text::tr("Click where the table's upper left corner goes"), {}, &customTable, false,
                QString(), nullptr, nullptr, true});
}

void addAnnotationTools(QVector<DrawingToolDef>& tools) {
  const auto choice = [](const QString& id, const QString& label, const QList<QPair<QString, QString>>& choices,
                         const QString& value) {
    return ToolOption{id, label, ToolOption::Kind::Choice, choices, value};
  };
  const auto text = [](const QString& id, const QString& label) {
    return ToolOption{id, label, ToolOption::Kind::Text, {}, QString()};
  };
  const QList<QPair<QString, QString>> axes = {{QStringLiteral("horizontal"), Text::tr("Horizontal")},
                                               {QStringLiteral("vertical"), Text::tr("Vertical")}};
  tools.append({QStringLiteral("drawing.dimension"), Text::tr("Dimension"), QStringLiteral("dimension"),
                Text::tr("Dimensions edges, circles and corners of a view"), SheetPick::Picks,
                Text::tr("Click a straight edge for its length, or the edges, circles or corners to dimension"),
                // Auto: the picks choose (mitcad#1272); the others
                // override it.
                {choice(QStringLiteral("type"), Text::tr("Type"),
                        {{QStringLiteral("auto"), Text::tr("Auto")},
                         {QStringLiteral("linear"), Text::tr("Linear")},
                         {QStringLiteral("aligned"), Text::tr("Aligned")},
                         {QStringLiteral("angle"), Text::tr("Angle")},
                         {QStringLiteral("radius"), Text::tr("Radius")},
                         // Along or square to a third pick, a straight
                         // edge (mitcad#5429); after the first four, which
                         // keep their places, and before Diameter, which
                         // stays last.
                         {QStringLiteral("parallel_to_edge"), Text::tr("Parallel to Edge")},
                         {QStringLiteral("perpendicular_to_edge"), Text::tr("Perpendicular to Edge")},
                         // To a round's near or far side against the
                         // other pick (mitcad#5674), as the right-click
                         // menu's choice; before Diameter too.
                         {QStringLiteral("tangent_near"), Text::tr("Tangent Near")},
                         {QStringLiteral("tangent_far"), Text::tr("Tangent Far")},
                         {QStringLiteral("diameter"), Text::tr("Diameter")}},
                        QStringLiteral("auto"))},
                &dimension, true, Text::tr("Click where the dimension goes (Shift: no snap)"), &dimensionPicks, &dimensionType, true});
  tools.append({QStringLiteral("drawing.ordinate"), Text::tr("Ordinate"), QStringLiteral("drawing-ordinate"),
                Text::tr("Dimensions a point from an origin along the view"), SheetPick::Picks,
                Text::tr("Click the origin, then the point to dimension"),
                {choice(QStringLiteral("along"), Text::tr("Direction"), axes, QStringLiteral("horizontal"))}, &ordinate,
                // Its axis is Direction's, never the pointer's (mitcad#3566).
                true, Text::tr("Click where the value goes; Direction sets its axis (Shift: no snap)"), &twoPicks,
                &ordinateType, true});
  tools.append({QStringLiteral("drawing.baseline"), Text::tr("Baseline"), QStringLiteral("drawing-baseline"),
                Text::tr("Dimensions several points from the first, or each from the last"), SheetPick::Picks,
                Text::tr("Click the points to dimension, then a free place for the dimension lines"),
                {choice(QStringLiteral("series"), Text::tr("Type"),
                        {{QStringLiteral("baseline"), Text::tr("Baseline")}, {QStringLiteral("chain"), Text::tr("Chain")}},
                        QStringLiteral("baseline")),
                 choice(QStringLiteral("along"), Text::tr("Direction"), axes, QStringLiteral("horizontal"))},
                &baseline, false, QString(), &openPicks, &linearType, true});
  // The model's items in the selected views, or all the sheet's
  // (mitcad#1406): no picks, its panel's Apply runs it.
  const auto check = [](const QString& id, const QString& label) {
    return ToolOption{id, label, ToolOption::Kind::Check, {}, QStringLiteral("true")};
  };
  tools.append({QStringLiteral("drawing.model_items"), Text::tr("Model Items"), QStringLiteral("drawing-model-items"),
                Text::tr("Brings the model's dimensions and annotations into views"), SheetPick::None,
                Text::tr("Select views (none: all the sheet's), then Apply"),
                {check(QStringLiteral("sketch_dimensions"), Text::tr("Sketch Dimensions")),
                 check(QStringLiteral("model_annotations"), Text::tr("Model Annotations"))},
                &modelItems, false, QString(), nullptr, nullptr, false});
  tools.append({QStringLiteral("drawing.center_mark"), Text::tr("Center Mark"), QStringLiteral("drawing-center-mark"),
                Text::tr("Marks a circle's center, or a round face's centerline"), SheetPick::Picks,
                Text::tr("Click a circle, or a round face seen from the side"), {}, &centerMark, false, QString(),
                &onePick, &centerMarkType, true});
  tools.append({QStringLiteral("drawing.centerline"), Text::tr("Centerline"), QStringLiteral("centerline"),
                Text::tr("Draws a centerline through two circles or between two edges"), SheetPick::Picks,
                Text::tr("Click two circles, or two parallel edges (edge-on circles count as edges)"), {},
                &centerline, false, QString(), &twoPicks,
                &centerlineType, true});
  // Drawn outside the model, on the sheet or in a view (mitcad#729).
  const auto attach = [&choice](const QString& value) {
    return choice(QStringLiteral("attach"), Text::tr("Drawn"),
                  {{QStringLiteral("view"), Text::tr("In the View Clicked")}, {QStringLiteral("sheet"), Text::tr("On the Sheet")}},
                  value);
  };
  tools.append({QStringLiteral("drawing.line"), Text::tr("Line"), QStringLiteral("line"),
                Text::tr("Draws a line on the sheet, or in a view that it then follows"), SheetPick::Segment,
                Text::tr("Click the line's two ends"),
                {attach(QStringLiteral("view")),
                 choice(QStringLiteral("width"), Text::tr("Width"), widthChoices(), QStringLiteral("thin")),
                 choice(QStringLiteral("pattern"), Text::tr("Pattern"), patternChoices(), QStringLiteral("continuous"))},
                &sketchLine, false, QString(), nullptr, nullptr, true});
  tools.append({QStringLiteral("drawing.arc"), Text::tr("Arc"), QStringLiteral("arc-center"),
                Text::tr("Draws an arc on the sheet, or in a view that it then follows"), SheetPick::ArcPoints,
                Text::tr("Click the arc's center, its start, then its end (counter-clockwise)"),
                {attach(QStringLiteral("view")),
                 choice(QStringLiteral("width"), Text::tr("Width"), widthChoices(), QStringLiteral("thin")),
                 choice(QStringLiteral("pattern"), Text::tr("Pattern"), patternChoices(), QStringLiteral("continuous"))},
                &sketchArc, false, QString(), nullptr, nullptr, true});
  // A circle and a rectangle (mitcad#4685), with Line's options.
  tools.append({QStringLiteral("drawing.circle"), Text::tr("Circle"), QStringLiteral("circle"),
                Text::tr("Draws a circle on the sheet, or in a view that it then follows"), SheetPick::CirclePoints,
                Text::tr("Click the circle's center, then a point on it"),
                {attach(QStringLiteral("view")),
                 choice(QStringLiteral("width"), Text::tr("Width"), widthChoices(), QStringLiteral("thin")),
                 choice(QStringLiteral("pattern"), Text::tr("Pattern"), patternChoices(), QStringLiteral("continuous"))},
                &sketchCircle, false, QString(), nullptr, nullptr, true});
  tools.append({QStringLiteral("drawing.rectangle"), Text::tr("Rectangle"), QStringLiteral("rectangle"),
                Text::tr("Draws a rectangle on the sheet, or in a view that it then follows"),
                SheetPick::Corners, Text::tr("Click two opposite corners of the rectangle"),
                {attach(QStringLiteral("view")),
                 choice(QStringLiteral("width"), Text::tr("Width"), widthChoices(), QStringLiteral("thin")),
                 choice(QStringLiteral("pattern"), Text::tr("Pattern"), patternChoices(), QStringLiteral("continuous"))},
                &sketchRectangle, false, QString(), nullptr, nullptr, true});
  // A closed area of a view hatched (mitcad#3323): section hatching's
  // angle and spacing by default.
  tools.append({QStringLiteral("drawing.hatch"), Text::tr("Hatch"), QStringLiteral("drawing-hatch"),
                Text::tr("Hatches a closed area of a view"), SheetPick::Point,
                Text::tr("Click inside a closed area of a view"),
                {choice(QStringLiteral("angle"), Text::tr("Angle"), hatchAngleChoices(), QStringLiteral("45")),
                 ToolOption{QStringLiteral("spacing"), Text::tr("Spacing (mm)"), ToolOption::Kind::Text, {},
                            QStringLiteral("2.5")}},
                &hatchArea, false, QString(), nullptr, nullptr, true});
  tools.append({QStringLiteral("drawing.center_pattern"), Text::tr("Center Pattern"), QStringLiteral("circular-pattern"),
                Text::tr("Marks every hole of a pattern from one of them"), SheetPick::Picks,
                Text::tr("Click one hole of the pattern, seen end on"), {}, &centerPattern, false, QString(), &onePick,
                &centerPatternType, true});
  tools.append({QStringLiteral("drawing.edge_extension"), Text::tr("Edge Extension"), QStringLiteral("extend"),
                Text::tr("Runs straight edges on to where they meet"), SheetPick::Picks,
                Text::tr("Click the straight edges to run on"),
                {choice(QStringLiteral("edges"), Text::tr("Edges"),
                        {{QStringLiteral("two"), Text::tr("Two, to Their Corner")},
                         {QStringLiteral("one"), Text::tr("One, Both Ways")}},
                        QStringLiteral("two"))},
                &edgeExtension, false, QString(), &extensionPicks, &edgeExtensionType, true});
  // A text's Bold, Italic and Underline (mitcad#5430), each a check box,
  // all off: Normal.
  const auto styleCheck = [](const QString& id, const QString& label) {
    return ToolOption{id, label, ToolOption::Kind::Check, {}, QStringLiteral("false")};
  };
  tools.append({QStringLiteral("drawing.text"), Text::tr("Text"), QStringLiteral("drawing-text"),
                Text::tr("Writes a note on the sheet or in a view"), SheetPick::Point, Text::tr("Click where the text goes"),
                {text(QStringLiteral("text"), Text::tr("Text")), attach(QStringLiteral("sheet")),
                 styleCheck(QStringLiteral("bold"), Text::tr("Bold")),
                 styleCheck(QStringLiteral("italic"), Text::tr("Italic")),
                 styleCheck(QStringLiteral("underline"), Text::tr("Underline"))},
                &textNote, false, QString(), nullptr, nullptr, true});
  tools.append({QStringLiteral("drawing.note"), Text::tr("Note"), QStringLiteral("drawing-note"),
                Text::tr("Writes a note on a leader to an edge or a point"), SheetPick::Picks,
                Text::tr("Click the edge or point the note's arrow points at"),
                {text(QStringLiteral("text"), Text::tr("Text")), styleCheck(QStringLiteral("bold"), Text::tr("Bold")),
                 styleCheck(QStringLiteral("italic"), Text::tr("Italic")),
                 styleCheck(QStringLiteral("underline"), Text::tr("Underline"))},
                &leaderNote, true, Text::tr("Click where the note's text goes"), &onePick, &noteType, true});
  tools.append({QStringLiteral("drawing.hole_callout"), Text::tr("Hole Callout"), QStringLiteral("hole"),
                Text::tr("Writes a hole's size, depth or thread on a leader to it"), SheetPick::Picks,
                Text::tr("Click a hole: its circle, or its round face seen from the side"), {}, &holeCallout, true,
                Text::tr("Click where the callout's text goes"), &onePick, &holeCalloutType, true});
  // A page of the Notebook on the sheet (mitcad#8137), the TEXT group's last;
  // its pages and their sections follow these choices in the panel.
  tools.append({QStringLiteral("drawing.notebook_page"), Text::tr("Notebook Page"), QStringLiteral("notebook-page"),
                Text::tr("Shows a page of the Notebook, or a section of it, on the sheet"), SheetPick::Point,
                Text::tr("Click where the page's upper left corner goes"),
                {choice(QStringLiteral("page"), Text::tr("Page"), {}, QString()),
                 choice(QStringLiteral("section"), Text::tr("Section"), {{QString(), Text::tr("Whole Page")}},
                        QString())},
                &notebookPageAt, false, QString(), nullptr, nullptr, true});
  tools.append({QStringLiteral("drawing.datum"), Text::tr("Datum Label"), QStringLiteral("drawing-datum"),
                Text::tr("Labels a face or an axis as a datum"), SheetPick::Picks,
                Text::tr("Click the edge of the face, the round face, or inside a face seen face on, that is the datum"),
                {text(QStringLiteral("letter"), Text::tr("Letter")),
                 // mitcad#1296: Auto, a dot on a face and a triangle on
                 // an edge.
                 choice(QStringLiteral("terminator"), Text::tr("Terminator"),
                        {{QStringLiteral("auto"), Text::tr("Auto")},
                         {QStringLiteral("triangle"), Text::tr("Triangle")},
                         {QStringLiteral("dot"), Text::tr("Dot")}},
                        QStringLiteral("auto"))},
                &datumLabel, true, Text::tr("Click where its label goes"), &onePick, &datumType, true});
  tools.append({QStringLiteral("drawing.frame"), Text::tr("Feature Control Frame"), QStringLiteral("drawing-frame"),
                Text::tr("Adds a geometric tolerance to a face or an axis"), SheetPick::Picks,
                Text::tr("Click the edge of the face, or the round face, to tolerance"), {}, &controlFrame, true,
                Text::tr("Click where the frame goes"), &onePick, &frameType, true});
  tools.append({QStringLiteral("drawing.finish"), Text::tr("Surface Finish"), QStringLiteral("drawing-finish"),
                Text::tr("Puts a surface finish symbol on a face or on the sheet"), SheetPick::Picks,
                Text::tr("Click the edge of the face the symbol stands on, or the sheet for a general symbol"),
                {choice(QStringLiteral("process"), Text::tr("Surface"),
                        {{QStringLiteral("any"), Text::tr("Any Process")},
                         {QStringLiteral("removal"), Text::tr("Material Removed")},
                         {QStringLiteral("no_removal"), Text::tr("No Material Removed")}},
                        QStringLiteral("removal")),
                 text(QStringLiteral("text"), Text::tr("Requirement"))},
                &surfaceFinish, false, QString(), &onePick, &finishType, true});
}

// --- Drawing sketches (mitcad#5811) -----------------------------------------

// One edit of the open sketch; nothing without one.
QJsonObject sketchEdit(const QJsonObject& edit) {
  const SketchSession& open = activeSketch();
  if (open.view <= 0) {
    return {};
  }
  return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_sketch")},
          {QStringLiteral("drawing"), open.drawing},
          {QStringLiteral("view"), open.view},
          {QStringLiteral("sketch"), open.sketch},
          {QStringLiteral("edits"), QJsonArray{edit}}};
}

// Drawing Sketch: a new sketch of the view clicked, its lines projected.
QJsonObject newSketch(const QString& drawing, int /*sheet*/, const ToolPicks& picks,
                      const QHash<QString, QString>& /*options*/) {
  if (picks.view <= 0) {
    return {};
  }
  return {{QStringLiteral("cmd"), QStringLiteral("add_drawing_sketch")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("view"), picks.view},
          {QStringLiteral("project"), true}};
}

// The edit of one click at a sheet point: `op` with `at`.
QJsonObject sketchClick(const QString& op, const ToolPicks& picks) {
  if (picks.points.isEmpty()) {
    return {};
  }
  return sketchEdit({{QStringLiteral("op"), op}, {QStringLiteral("at"), point(picks.points.first())}});
}

QJsonObject sketchHideEdit(const QString& /*drawing*/, int /*sheet*/, const ToolPicks& picks,
                           const QHash<QString, QString>& /*options*/) {
  return sketchClick(QStringLiteral("hide"), picks);
}

QJsonObject sketchDeleteEdit(const QString& /*drawing*/, int /*sheet*/, const ToolPicks& picks,
                             const QHash<QString, QString>& /*options*/) {
  return sketchClick(QStringLiteral("delete"), picks);
}

// Line Type: the Width and the Pattern of the line clicked, each unless
// Unchanged; a projected line's in its view.
QJsonObject sketchLineTypeEdit(const QString& /*drawing*/, int /*sheet*/, const ToolPicks& picks,
                               const QHash<QString, QString>& options) {
  if (picks.points.isEmpty()) {
    return {};
  }
  QJsonObject edit{{QStringLiteral("op"), QStringLiteral("pen")}, {QStringLiteral("at"), point(picks.points.first())}};
  const QString width = toolOption("drawing.sketch_line_type", options, "width");
  const QString pattern = toolOption("drawing.sketch_line_type", options, "pattern");
  if (width != QStringLiteral("unchanged")) {
    edit.insert(QStringLiteral("width"), width);
  }
  if (pattern != QStringLiteral("unchanged")) {
    edit.insert(QStringLiteral("pattern"), pattern);
  }
  if (edit.size() == 2) {
    return {};
  }
  return sketchEdit(edit);
}

// Hatch Fill: the drawing's Hatch, in the open sketch.
QJsonObject sketchHatchEdit(const QString& /*drawing*/, int /*sheet*/, const ToolPicks& picks,
                            const QHash<QString, QString>& options) {
  if (picks.points.isEmpty()) {
    return {};
  }
  bool number = false;
  const double spacing = toolOption("drawing.sketch_hatch", options, "spacing").trimmed().toDouble(&number);
  if (!number || !(spacing > 0.0)) {
    return {};
  }
  return sketchEdit({{QStringLiteral("op"), QStringLiteral("hatch")},
                     {QStringLiteral("at"), point(picks.points.first())},
                     {QStringLiteral("angle"), toolOption("drawing.sketch_hatch", options, "angle").toInt()},
                     {QStringLiteral("spacing"), spacing}});
}

void addSketchTools(QVector<DrawingToolDef>& tools) {
  const auto choice = [](const QString& id, const QString& label, const QList<QPair<QString, QString>>& choices,
                         const QString& value) {
    return ToolOption{id, label, ToolOption::Kind::Choice, choices, value};
  };
  const QPair<QString, QString> unchanged{QStringLiteral("unchanged"), Text::tr("Unchanged")};
  tools.append({QStringLiteral("drawing.sketch"), Text::tr("Drawing Sketch"), QStringLiteral("sketch"),
                Text::tr("Sketches in a view at true size, with constraints and dimensions"), SheetPick::Point,
                Text::tr("Click the view to sketch in"), {}, &newSketch, false, QString(), nullptr, nullptr, false});
  // The open sketch's own tools: what the Sketch tab has nothing for
  // (mitcad#6816). Its lines, circles, constraints and dimensions are the
  // Design sketch editor's (mitcad#5845).
  QList<QPair<QString, QString>> widths{unchanged};
  widths.append(widthChoices());
  QList<QPair<QString, QString>> patterns{unchanged};
  patterns.append(patternChoices());
  tools.append({QStringLiteral("drawing.sketch_line_type"), Text::tr("Line Type"), QStringLiteral("centerline"),
                Text::tr("Sets the width and the pattern of a sketch line or a projected line"), SheetPick::Point,
                Text::tr("Click a line of the open sketch"),
                {choice(QStringLiteral("width"), Text::tr("Width"), widths, QStringLiteral("unchanged")),
                 choice(QStringLiteral("pattern"), Text::tr("Pattern"), patterns, QStringLiteral("unchanged"))},
                &sketchLineTypeEdit, false, QString(), nullptr, nullptr, true});
  tools.append({QStringLiteral("drawing.sketch_hide"), Text::tr("Hide"), QStringLiteral("eye-off"),
                Text::tr("Leaves a sketch line off the sheet, still bounding hatches"), SheetPick::Point,
                Text::tr("Click a line of the open sketch (a hidden one to show it again)"), {}, &sketchHideEdit,
                false, QString(),
                nullptr, nullptr, true});
  tools.append({QStringLiteral("drawing.sketch_hatch"), Text::tr("Hatch Fill"), QStringLiteral("drawing-hatch"),
                Text::tr("Hatches a closed area of the open sketch and its view"), SheetPick::Point,
                Text::tr("Click inside a closed area"),
                {choice(QStringLiteral("angle"), Text::tr("Angle"), hatchAngleChoices(), QStringLiteral("45")),
                 ToolOption{QStringLiteral("spacing"), Text::tr("Spacing (mm)"), ToolOption::Kind::Text, {},
                            QStringLiteral("2.5")}},
                &sketchHatchEdit, false, QString(), nullptr, nullptr, true});
  tools.append({QStringLiteral("drawing.sketch_delete"), Text::tr("Delete Sketch Item"), QStringLiteral("delete"),
                Text::tr("Deletes a line, a point or a hatch of the open sketch"), SheetPick::Point,
                Text::tr("Click what to delete"), {}, &sketchDeleteEdit, false, QString(), nullptr, nullptr, true});
  tools.append({QStringLiteral("drawing.sketch_finish"), Text::tr("Finish Sketch"), QStringLiteral("finish-sketch"),
                Text::tr("Closes the open drawing sketch, its changes one undo step"), SheetPick::None, QString(), {},
                nullptr, false, QString(), nullptr, nullptr, false});
  tools.append({QStringLiteral("drawing.sketch_cancel"), Text::tr("Cancel Sketch"), QStringLiteral("cancel"),
                Text::tr("Closes the open drawing sketch as it was before it was opened"), SheetPick::None, QString(),
                {}, nullptr, false, QString(), nullptr, nullptr, false});
  // A click meant for Finish Sketch never takes the sketch's changes back
  // (mitcad#6154), as the Design sketch's pair (mitcad#4622).
  tools.last().spacedApart = true;
}

QVector<DrawingToolDef> makeTools() {
  const QList<QPair<QString, QString>> directions = {
      {QStringLiteral("front"), Text::tr("Front")},
      {QStringLiteral("top"), Text::tr("Top")},
      {QStringLiteral("right"), Text::tr("Right")},
      {QStringLiteral("back"), Text::tr("Back")},
      {QStringLiteral("bottom"), Text::tr("Bottom")},
      {QStringLiteral("left"), Text::tr("Left")},
      {QStringLiteral("iso"), Text::tr("Isometric")},
      {QStringLiteral("iso_top_left"), Text::tr("Isometric, Top Left")},
      {QStringLiteral("iso_bottom_right"), Text::tr("Isometric, Bottom Right")},
      {QStringLiteral("iso_bottom_left"), Text::tr("Isometric, Bottom Left")},
      // The 3D view's direction and up as they are (mitcad#725).
      {QStringLiteral("current"), Text::tr("Current View")},
  };
  const auto choice = [](const QString& id, const QString& label, const QList<QPair<QString, QString>>& choices,
                         const QString& value) {
    return ToolOption{id, label, ToolOption::Kind::Choice, choices, value};
  };
  const auto check = [](const QString& id, const QString& label, bool value) {
    return ToolOption{id, label, ToolOption::Kind::Check, {}, value ? QStringLiteral("true") : QStringLiteral("false")};
  };
  const auto text = [](const QString& id, const QString& label) {
    return ToolOption{id, label, ToolOption::Kind::Text, {}, QString()};
  };
  // A detail's scale follows its parent's, twice it, as the view panel
  // says.
  QList<QPair<QString, QString>> detailScales = scaleChoices();
  detailScales.first().second = Text::tr("Twice Its Parent's");
  QVector<DrawingToolDef> tools;
  tools.append({QStringLiteral("drawing.base_view"), Text::tr("Base View"), QStringLiteral("drawing-base-view"),
                Text::tr("Places a view of the design on the sheet"), SheetPick::Point,
                Text::tr("Click where the view goes"),
                // The whole component; the workspace lists its occurrences
                // and bodies by name (subjectChoices).
                {choice(QStringLiteral("subject"), Text::tr("Shows"), {{QStringLiteral("design"), Text::tr("The Design")}},
                        QStringLiteral("design")),
                 choice(QStringLiteral("direction"), Text::tr("Orientation"), directions, QStringLiteral("front")),
                 // Orient In (mitcad#3661): Shows' single component or
                 // subassembly in its own axes, else the assembly's.
                 choice(QStringLiteral("frame"), Text::tr("Orient In"), frameChoices(), QStringLiteral("component")),
                 choice(QStringLiteral("scale"), Text::tr("Scale"), scaleChoices(true), QStringLiteral("fit")),
                 // The workspace lists the component's explode views
                 // (mitcad#2113, explodeChoices).
                 choice(QStringLiteral("explode"), Text::tr("Exploded View"), {{QString(), Text::tr("Assembled")}},
                        QString()),
                 // One step of it (mitcad#7285, explodeStepChoices).
                 choice(QStringLiteral("explode_step"), Text::tr("Step"),
                        {{QStringLiteral("0"), Text::tr("All Steps")}}, QStringLiteral("0")),
                 check(QStringLiteral("hidden_lines"), Text::tr("Hidden Edges"), false),
                 check(QStringLiteral("tangent_edges"), Text::tr("Tangent Edges"), false),
                 check(QStringLiteral("shaded"), Text::tr("Shaded"), false),
                 // A shaded view's strokes over its faces (mitcad#4621);
                 // the panel offers it while Shaded is on.
                 check(QStringLiteral("edges"), Text::tr("Edges"), true)},
                &baseView, false, QString(), nullptr, nullptr, false});
  // A sheet-metal body's Flat Pattern (mitcad#2446): Shows lists only the
  // Flat Patterns (the workspace's, flatPatternChoices), the first chosen.
  tools.append({QStringLiteral("drawing.flat_pattern_view"), Text::tr("Flat Pattern View"),
                QStringLiteral("flat-pattern"), Text::tr("Places a sheet-metal body's Flat Pattern on the sheet"),
                SheetPick::Point, Text::tr("Click where the Flat Pattern goes"),
                {choice(QStringLiteral("subject"), Text::tr("Shows"), {}, QString()),
                 choice(QStringLiteral("scale"), Text::tr("Scale"), scaleChoices(true), QStringLiteral("fit")),
                 check(QStringLiteral("bend_notes"), Text::tr("Bend Notes"), true),
                 // The view's Flip from the start (mitcad#4781), off by default.
                 check(QStringLiteral("flipped"), Text::tr("Flip"), false)},
                &flatPatternViewTool, false, QString(), nullptr, nullptr, false});
  tools.append({QStringLiteral("drawing.projected_view"), Text::tr("Projected View"),
                QStringLiteral("drawing-projected-view"), Text::tr("Projects a view from one beside it"),
                SheetPick::OutOfView, Text::tr("Drag out of a view, or click where the next view goes"), {},
                &projectedView, false, QString(), nullptr, nullptr, false});
  // An auxiliary view (mitcad#5184): square to a straight edge of a view, so
  // that a face seen edge on there shows its true shape.
  tools.append({QStringLiteral("drawing.auxiliary_view"), Text::tr("Auxiliary View"),
                QStringLiteral("drawing-auxiliary-view"), Text::tr("Projects a view square to an edge of a view"),
                SheetPick::EdgeThenPlace, Text::tr("Click a straight edge on a view, then where the auxiliary view goes"),
                {text(QStringLiteral("letter"), Text::tr("Letter"))}, &auxiliaryView, true,
                Text::tr("Click where the auxiliary view goes"), nullptr, nullptr, false});
  tools.append({QStringLiteral("drawing.section_view"), Text::tr("Section View"), QStringLiteral("drawing-section-view"),
                Text::tr("Cuts a view along a line drawn on it"), SheetPick::Line,
                Text::tr("Click the two ends of the section line on a view (Shift: no snap)"),
                {text(QStringLiteral("letter"), Text::tr("Letter")),
                 // A section view or a cross-section (mitcad#3892, ISO 128-44):
                 // only what lies in the plane; removed beside the view or
                 // revolved onto its line.
                 choice(QStringLiteral("section_type"), Text::tr("Section Type"),
                        {{QStringLiteral("view"), Text::tr("Section View")},
                         {QStringLiteral("cross_section"), Text::tr("Cross-Section")}},
                        QStringLiteral("view")),
                 choice(QStringLiteral("placement"), Text::tr("Placement"),
                        {{QStringLiteral("removed"), Text::tr("Removed")}, {QStringLiteral("revolved"), Text::tr("Revolved")}},
                        QStringLiteral("removed")),
                 check(QStringLiteral("hatch"), Text::tr("Hatching"), true),
                 // Its line (mitcad#3954): straight, or of parallel legs at
                 // different depths joined by jogs (an offset section), or of
                 // legs meeting at bends (an angled section).
                 choice(QStringLiteral("cut"), Text::tr("Cut"),
                        {{QStringLiteral("straight"), Text::tr("Straight")},
                         {QStringLiteral("offset"), Text::tr("Offset Section")},
                         {QStringLiteral("angled"), Text::tr("Angled Section")}},
                        QStringLiteral("straight")),
                 check(QStringLiteral("flip"), Text::tr("Look the Other Way"), false),
                 // A section limited to its line (mitcad#2479).
                 check(QStringLiteral("bounded"), Text::tr("Only Along the Line"), false),
                 // A half section (mitcad#3466): Only Along the Line from
                 // an outside edge to the symmetry axis.
                 check(QStringLiteral("half"), Text::tr("Half Section"), false),
                 // How far behind the cut it shows (mitcad#6983): empty,
                 // everything behind it.
                 text(QStringLiteral("depth"), Text::tr("Section Depth (mm)")),
                 // A local section (mitcad#3519): an in-place cut of the
                 // view within a boundary of clicks, to its depth.
                 check(QStringLiteral("local"), Text::tr("Local Section"), false),
                 ToolOption{QStringLiteral("local_depth"), Text::tr("Local Section Depth (mm)"),
                            ToolOption::Kind::Text, {}, QStringLiteral("10")},
                 // Or the depth to an edge, an axis or a hole's center
                 // clicked on a view across it after the boundary
                 // (mitcad#3854).
                 choice(QStringLiteral("local_depth_from"), Text::tr("Local Section Depth From"),
                        {{QStringLiteral("value"), Text::tr("Depth Value")},
                         {QStringLiteral("picked"), Text::tr("Picked on a View")}},
                        QStringLiteral("value")),
                 // How its boundary runs (mitcad#3589): a thin freehand
                 // line through the clicks by convention, a spline,
                 // straight, or along lines and arcs drawn in the view.
                 choice(QStringLiteral("local_boundary"), Text::tr("Local Section Boundary"),
                        {{QStringLiteral("freehand"), Text::tr("Freehand")},
                         {QStringLiteral("spline"), Text::tr("Spline")},
                         {QStringLiteral("straight"), Text::tr("Straight")},
                         {QStringLiteral("sketched"), Text::tr("Sketched")}},
                        QStringLiteral("freehand"))},
                &sectionView, true, Text::tr("Click where the section view goes"), nullptr, nullptr, false});
  tools.append({QStringLiteral("drawing.detail_view"), Text::tr("Detail View"), QStringLiteral("drawing-detail-view"),
                Text::tr("Enlarges a circle of a view"), SheetPick::Circle,
                Text::tr("Click the middle of the detail on a view, then its edge"),
                {text(QStringLiteral("letter"), Text::tr("Letter")),
                 choice(QStringLiteral("scale"), Text::tr("Scale"), detailScales, QStringLiteral("auto"))},
                &detailView, true, Text::tr("Click where the detail view goes"), nullptr, nullptr, false});
  tools.append({QStringLiteral("drawing.break"), Text::tr("Break"), QStringLiteral("drawing-break"),
                Text::tr("Shortens a view by taking a band out"), SheetPick::Line,
                Text::tr("Click the two sides of the band on a view (Shift: no snap)"),
                {choice(QStringLiteral("direction"), Text::tr("Direction"),
                        {{QStringLiteral("horizontal"), Text::tr("Horizontal")}, {QStringLiteral("vertical"), Text::tr("Vertical")}},
                        QStringLiteral("horizontal"))},
                &breakView, false, QString(), nullptr, nullptr, false});
  addAnnotationTools(tools);
  addTableTools(tools);
  addWeldTools(tools);
  addEdgeBreakTools(tools);
  // Drawing sketches (mitcad#5811).
  addSketchTools(tools);
  return tools;
}

SketchSession& sketchSession() {
  static SketchSession session;
  return session;
}

} // namespace

const SketchSession& activeSketch() { return sketchSession(); }

void setActiveSketch(const SketchSession& session) { sketchSession() = session; }

bool isSketchTool(const QString& id) {
  return id.startsWith(QStringLiteral("drawing.sketch_"));
}

const QVector<DrawingToolDef>& drawingTools() {
  static const QVector<DrawingToolDef> tools = makeTools();
  return tools;
}

const DrawingToolDef* drawingTool(const QString& id) {
  for (const DrawingToolDef& tool : drawingTools()) {
    if (tool.id == id) {
      return &tool;
    }
  }
  return nullptr;
}

int toolGroup(const DrawingToolDef& tool) {
  const QString& id = tool.id;
  if (id == QStringLiteral("drawing.center_mark") || id == QStringLiteral("drawing.centerline") ||
      id == QStringLiteral("drawing.line") || id == QStringLiteral("drawing.arc") ||
      id == QStringLiteral("drawing.hatch") || id == QStringLiteral("drawing.center_pattern") ||
      id == QStringLiteral("drawing.edge_extension") || id == QStringLiteral("drawing.circle") ||
      id == QStringLiteral("drawing.rectangle")) {
    return 1;
  }
  // Drawing sketches (mitcad#5811): Geometry too.
  if (id == QStringLiteral("drawing.sketch") || isSketchTool(id)) {
    return 1;
  }
  if (id == QStringLiteral("drawing.dimension") || id == QStringLiteral("drawing.ordinate") ||
      id == QStringLiteral("drawing.baseline") || id == QStringLiteral("drawing.model_items")) {
    return 2;
  }
  if (id == QStringLiteral("drawing.text") || id == QStringLiteral("drawing.note") ||
      id == QStringLiteral("drawing.hole_callout") || id == QStringLiteral("drawing.notebook_page")) {
    return 3;
  }
  if (id == QStringLiteral("drawing.datum") || id == QStringLiteral("drawing.frame") ||
      id == QStringLiteral("drawing.finish") || id == QStringLiteral("drawing.weld") ||
      id == QStringLiteral("drawing.propose_welds") || id == QStringLiteral("drawing.edge_break")) {
    return 4;
  }
  if (id == QStringLiteral("drawing.hole_table") || id == QStringLiteral("drawing.parts_list") ||
      id == QStringLiteral("drawing.bend_table") || id == QStringLiteral("drawing.balloon") ||
      id == QStringLiteral("drawing.custom_table") || id == QStringLiteral("drawing.inspection_balloon") ||
      id == QStringLiteral("drawing.inspection_table") || id == QStringLiteral("drawing.fiducial") ||
      id == QStringLiteral("drawing.parameter_table")) {
    return 5;
  }
  return 0;
}

QString toolGroupName(int group) {
  switch (group) {
  case 0:
    return Text::tr("Create");
  case 1:
    return Text::tr("Geometry");
  case 2:
    return Text::tr("Dimensions");
  case 3:
    return Text::tr("Text");
  case 4:
    return Text::tr("Symbols");
  case 5:
    return Text::tr("Tables");
  default:
    return QString();
  }
}

QString toolGroupId(int group) {
  static const QStringList ids = {QStringLiteral("CREATE"), QStringLiteral("GEOMETRY"), QStringLiteral("DIMENSIONS"),
                                  QStringLiteral("TEXT"),   QStringLiteral("SYMBOLS"),  QStringLiteral("TABLES")};
  return ids.value(group);
}

QStringList modelSpaceInputs(const QString& id) {
  static const QHash<QString, QStringList> inputs = {
      {QStringLiteral("drawing.line"), {QStringLiteral("line")}},
      {QStringLiteral("drawing.arc"), {QStringLiteral("arc")}},
      {QStringLiteral("drawing.circle"), {QStringLiteral("circle")}},
      {QStringLiteral("drawing.rectangle"), {QStringLiteral("rectangle")}},
      {QStringLiteral("drawing.hatch"), {QStringLiteral("hatch")}},
      {QStringLiteral("drawing.text"), {QStringLiteral("text")}},
      {QStringLiteral("drawing.note"), {QStringLiteral("mleader")}},
      // Enter at its first point: the object to dimension.
      {QStringLiteral("drawing.dimension"), {QStringLiteral("dim_linear"), QString()}},
      {QStringLiteral("drawing.ordinate"), {QStringLiteral("dim_ordinate")}},
      {QStringLiteral("drawing.baseline"), {QStringLiteral("dim_baseline")}},
  };
  return inputs.value(id);
}

QStringList toolKeywords(const QString& id) {
  QStringList out{QStringLiteral("drawing"), QStringLiteral("sheet")};
  if (id == QStringLiteral("drawing.note")) {
    out << QStringLiteral("leader");
  } else if (id == QStringLiteral("drawing.baseline")) {
    out << QStringLiteral("chain");
  } else if (id == QStringLiteral("drawing.datum")) {
    out << QStringLiteral("datum identifier");
  } else if (id == QStringLiteral("drawing.finish")) {
    out << QStringLiteral("surface texture");
  } else if (id == QStringLiteral("drawing.break")) {
    out << QStringLiteral("break view");
  } else if (id == QStringLiteral("drawing.auxiliary_view")) {
    // mitcad#5184.
    out << QStringLiteral("auxiliary") << QStringLiteral("inclined") << QStringLiteral("true shape");
  } else if (id == QStringLiteral("drawing.parts_list")) {
    out << QStringLiteral("bom") << QStringLiteral("bill of materials");
  } else if (id == QStringLiteral("drawing.bend_table")) {
    // mitcad#3124.
    out << QStringLiteral("sheet metal") << QStringLiteral("bend order") << QStringLiteral("flat pattern");
  } else if (id == QStringLiteral("drawing.line") || id == QStringLiteral("drawing.arc")) {
    out << QStringLiteral("sketch");
  } else if (id == QStringLiteral("drawing.circle")) {
    // mitcad#4685.
    out << QStringLiteral("sketch") << QStringLiteral("pitch circle") << QStringLiteral("bolt circle");
  } else if (id == QStringLiteral("drawing.rectangle")) {
    out << QStringLiteral("sketch") << QStringLiteral("box") << QStringLiteral("frame");
  } else if (id == QStringLiteral("drawing.hatch")) {
    // mitcad#3323.
    out << QStringLiteral("hatch fill") << QStringLiteral("area") << QStringLiteral("sketch");
  } else if (id == QStringLiteral("drawing.center_pattern")) {
    out << QStringLiteral("bolt circle") << QStringLiteral("centered pattern");
  } else if (id == QStringLiteral("drawing.edge_extension")) {
    out << QStringLiteral("virtual sharp") << QStringLiteral("intersection");
  } else if (id == QStringLiteral("drawing.model_items")) {
    out << QStringLiteral("model annotations") << QStringLiteral("retrieve dimensions");
  } else if (id == QStringLiteral("drawing.hole_callout")) {
    out << QStringLiteral("leader") << QStringLiteral("thread") << QStringLiteral("counterbore")
        << QStringLiteral("countersink");
  } else if (id == QStringLiteral("drawing.weld")) {
    // mitcad#2350.
    out << QStringLiteral("welding") << QStringLiteral("fillet weld") << QStringLiteral("butt weld");
  } else if (id == QStringLiteral("drawing.propose_welds")) {
    out << QStringLiteral("welding") << QStringLiteral("weld symbols") << QStringLiteral("frame joints");
  } else if (id == QStringLiteral("drawing.flat_pattern_view")) {
    // mitcad#2446.
    out << flatPatternKeywords();
  } else if (id == QStringLiteral("drawing.edge_break")) {
    // mitcad#3793.
    out << QStringLiteral("iso 13715") << QStringLiteral("edge break") << QStringLiteral("deburr")
        << QStringLiteral("burr") << QStringLiteral("undercut") << QStringLiteral("passing")
        << QStringLiteral("edges of undefined shape");
  } else if (id == QStringLiteral("drawing.custom_table")) {
    // mitcad#5430.
    out << QStringLiteral("table") << QStringLiteral("general notes") << QStringLiteral("revision history")
        << QStringLiteral("specifications") << QStringLiteral("cells") << QStringLiteral("grid");
  } else if (id == QStringLiteral("drawing.parameter_table")) {
    // mitcad#8220.
    out << QStringLiteral("table") << QStringLiteral("user parameters") << QStringLiteral("variables")
        << QStringLiteral("values") << QStringLiteral("published");
  } else if (id == QStringLiteral("drawing.inspection_balloon") || id == QStringLiteral("drawing.inspection_table")) {
    // mitcad#6963.
    out << QStringLiteral("first article") << QStringLiteral("quality") << QStringLiteral("report")
        << QStringLiteral("item number") << QStringLiteral("characteristic");
  } else if (id == QStringLiteral("drawing.notebook_page")) {
    // mitcad#8137.
    out << QStringLiteral("notes") << QStringLiteral("documentation") << QStringLiteral("instructions")
        << QStringLiteral("section") << QStringLiteral("to-dos");
  } else if (id == QStringLiteral("drawing.fiducial")) {
    out << QStringLiteral("inspection") << QStringLiteral("triangle") << QStringLiteral("mark");
  }
  return out;
}

QStringList flatPatternKeywords() {
  return {QStringLiteral("flat"),  QStringLiteral("flat pattern"), QStringLiteral("unfold"),
          QStringLiteral("blank"), QStringLiteral("development"),  QStringLiteral("sheet metal")};
}

namespace {

// The occurrences of an occurrence tree (the `components` query's, each
// `uid`, `name`, `children`), depth first, as Shows choices: their paths
// of uids and of names from the tree's top.
void addOccurrences(const QJsonArray& tree, const QString& uids, const QString& names,
                    QList<QPair<QString, QString>>& out) {
  for (const QJsonValue& value : tree) {
    const QJsonObject occurrence = value.toObject();
    const QString uid = occurrence.value(QStringLiteral("uid")).toString();
    if (uid.isEmpty()) {
      continue;
    }
    const QString path = uids.isEmpty() ? uid : uids + QLatin1Char('/') + uid;
    const QString name = occurrence.value(QStringLiteral("name")).toString();
    const QString named = names.isEmpty() ? name : names + QLatin1Char('/') + name;
    out.append({QStringLiteral("occurrence:") + path, named});
    addOccurrences(occurrence.value(QStringLiteral("children")).toArray(), path, named, out);
  }
}

// The children of the first occurrence of `component` in a tree, or
// nothing when it is not placed.
QJsonArray childrenOf(const QJsonArray& tree, const QString& component, bool* found) {
  for (const QJsonValue& value : tree) {
    const QJsonObject occurrence = value.toObject();
    const QJsonArray children = occurrence.value(QStringLiteral("children")).toArray();
    if (occurrence.value(QStringLiteral("component")).toString() == component) {
      *found = true;
      return children;
    }
    const QJsonArray inner = childrenOf(children, component, found);
    if (*found) {
      return inner;
    }
  }
  return {};
}

} // namespace

QList<QPair<QString, QString>> subjectChoices(const QString& component, const QString& name,
                                              const QJsonObject& components, const QJsonArray& bodies,
                                              const QJsonArray& sheetBodies) {
  const bool root = component.isEmpty() || component == QStringLiteral("C0");
  QList<QPair<QString, QString>> out;
  out.append({QStringLiteral("design"), name.isEmpty() ? Text::tr("The Design") : name});
  const QJsonArray tree = components.value(QStringLiteral("occurrences")).toArray();
  bool found = false;
  addOccurrences(root ? tree : childrenOf(tree, component, &found), QString(), QString(), out);
  // The component's own bodies.
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    const QString owner = body.value(QStringLiteral("component")).toString();
    const bool mine = root ? owner.isEmpty() || owner == QStringLiteral("C0") : owner == component;
    const QString uid = body.value(QStringLiteral("uid")).toString();
    if (mine && !uid.isEmpty()) {
      const QString bodyName = body.value(QStringLiteral("name")).toString();
      out.append({QStringLiteral("body:") + uid, bodyName.isEmpty() ? uid : bodyName});
    }
  }
  // Each sheet-metal body's Flat Pattern (mitcad#2280): its own in the
  // bodies' order, then its occurrences' (mitcad#7661).
  out.append(flatPatternChoices(component, components, bodies, sheetBodies));
  return out;
}

namespace {

// Sheet-metal bodies (uid, name) by the component that owns them.
using SheetsByComponent = QHash<QString, QList<QPair<QString, QString>>>;

// The Flat Patterns of the bodies `left` in an occurrence tree, depth first
// (mitcad#7661): each body at the first occurrence that shows it, and taken
// out of `left` there. An occurrence that assembly cuts machine shows pieces
// in place of the bodies cut (its `machined`), which are listed at the next
// one that shows them.
void addFlatPatterns(const QJsonArray& tree, const QString& uids, const QString& names, SheetsByComponent& left,
                     QList<QPair<QString, QString>>& out) {
  for (const QJsonValue& value : tree) {
    if (left.isEmpty()) {
      return;
    }
    const QJsonObject occurrence = value.toObject();
    const QString uid = occurrence.value(QStringLiteral("uid")).toString();
    if (uid.isEmpty()) {
      continue;
    }
    const QString path = uids.isEmpty() ? uid : uids + QLatin1Char('/') + uid;
    const QString name = occurrence.value(QStringLiteral("name")).toString();
    const QString named = names.isEmpty() ? name : names + QLatin1Char('/') + name;
    const QString component = occurrence.value(QStringLiteral("component")).toString();
    const QJsonArray cut =
        occurrence.value(QStringLiteral("machined")).toObject().value(QStringLiteral("bodies")).toArray();
    QList<QPair<QString, QString>> later;
    for (const auto& body : left.take(component)) {
      if (cut.contains(QJsonValue(body.first))) {
        later.append(body);
        continue;
      }
      out.append({QStringLiteral("flat:%1@%2").arg(body.first, path),
                  flatPatternLabel(named + QLatin1Char('/') + body.second)});
    }
    if (!later.isEmpty()) {
      left.insert(component, later);
    }
    addFlatPatterns(occurrence.value(QStringLiteral("children")).toArray(), path, named, left, out);
  }
}

// The occurrences in a drawing's component: the design's tree for the
// root's ("C0" or empty).
QJsonArray occurrencesIn(const QString& component, const QJsonObject& components) {
  const QJsonArray tree = components.value(QStringLiteral("occurrences")).toArray();
  if (component.isEmpty() || component == QStringLiteral("C0")) {
    return tree;
  }
  bool found = false;
  return childrenOf(tree, component, &found);
}

} // namespace

QString occurrenceNames(const QString& component, const QJsonObject& components, const QString& path) {
  QJsonArray tree = occurrencesIn(component, components);
  QStringList names;
  for (const QString& uid : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
    bool found = false;
    for (const QJsonValue& value : std::as_const(tree)) {
      const QJsonObject occurrence = value.toObject();
      if (occurrence.value(QStringLiteral("uid")).toString() == uid) {
        names << occurrence.value(QStringLiteral("name")).toString();
        const QJsonArray children = occurrence.value(QStringLiteral("children")).toArray();
        tree = children;
        found = true;
        break;
      }
    }
    if (!found) {
      return {};
    }
  }
  return names.join(QLatin1Char('/'));
}

QList<QPair<QString, QString>> flatPatternChoices(const QString& component, const QJsonObject& components,
                                                  const QJsonArray& bodies, const QJsonArray& sheetBodies) {
  const bool root = component.isEmpty() || component == QStringLiteral("C0");
  QSet<QString> sheets;
  for (const QJsonValue& value : sheetBodies) {
    sheets.insert(value.toObject().value(QStringLiteral("body")).toString());
  }
  QList<QPair<QString, QString>> out;
  if (sheets.isEmpty()) {
    return out;
  }
  SheetsByComponent others;
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    const QString owner = body.value(QStringLiteral("component")).toString();
    const bool mine = root ? owner.isEmpty() || owner == QStringLiteral("C0") : owner == component;
    const QString uid = body.value(QStringLiteral("uid")).toString();
    if (uid.isEmpty() || !sheets.contains(uid)) {
      continue;
    }
    const QString bodyName = body.value(QStringLiteral("name")).toString();
    const QString named = bodyName.isEmpty() ? uid : bodyName;
    if (mine) {
      out.append({QStringLiteral("flat:") + uid, flatPatternLabel(named)});
    } else {
      others[owner].append({uid, named});
    }
  }
  addFlatPatterns(occurrencesIn(component, components), QString(), QString(), others, out);
  return out;
}

int firstFlatPattern(const QList<QPair<QString, QString>>& choices) {
  for (qsizetype i = 0; i < choices.size(); ++i) {
    if (choices.at(i).first.startsWith(QStringLiteral("flat:"))) {
      return static_cast<int>(i);
    }
  }
  return -1;
}

QJsonObject flatPatternView(const QString& drawing, int sheet, const QString& choice, const QString& scale,
                            bool bendNotes, const QPointF* at, bool flipped) {
  QJsonObject subject = subjectOf(choice);
  if (subject.value(QStringLiteral("type")).toString() != QStringLiteral("flat_pattern")) {
    return {};
  }
  // On when left out (the model's default).
  if (!bendNotes) {
    subject.insert(QStringLiteral("bend_notes"), false);
  }
  // Off when left out (mitcad#4781).
  if (flipped) {
    subject.insert(QStringLiteral("flipped"), true);
  }
  QJsonObject command = view(drawing, sheet, QStringLiteral("base"));
  command.insert(QStringLiteral("subject"), subject);
  if (at != nullptr) {
    command.insert(QStringLiteral("at"), point(*at));
  }
  addScale(command, scale);
  return command;
}

QString flatPatternLabel(const QString& body) { return Text::tr("%1 Flat Pattern").arg(body); }

QList<QPair<QString, QString>> frameChoices() {
  return {{QStringLiteral("component"), Text::tr("Component")}, {QStringLiteral("assembly"), Text::tr("Assembly")}};
}

QString namedViewChoice(const QString& name) { return QStringLiteral("named:") + name; }

QString namedViewOf(const QString& choice) {
  return choice.startsWith(QStringLiteral("named:")) ? choice.mid(QStringLiteral("named:").size()) : QString();
}

QList<QPair<QString, QString>> namedViewChoices(const QJsonArray& namedViews) {
  QList<QPair<QString, QString>> out;
  for (const QJsonValue& value : namedViews) {
    const QString name = value.toObject().value(QStringLiteral("name")).toString();
    if (!name.isEmpty()) {
      out.append({namedViewChoice(name), name});
    }
  }
  return out;
}

QJsonObject namedViewCamera(const QJsonObject& namedView) {
  const auto vector = [&namedView](const char* key, double out[3]) {
    const QJsonArray array = namedView.value(QLatin1String(key)).toArray();
    for (int i = 0; i < 3; ++i) {
      out[i] = array.at(i).toDouble();
    }
    return array.size() == 3;
  };
  double eye[3];
  double target[3];
  double up[3];
  if (!vector("eye", eye) || !vector("target", target) || !vector("up", up)) {
    return {};
  }
  // Toward the eye, as Current View's (the camera looks the other way).
  double toward[3] = {eye[0] - target[0], eye[1] - target[1], eye[2] - target[2]};
  const double length = std::sqrt(toward[0] * toward[0] + toward[1] * toward[1] + toward[2] * toward[2]);
  if (!(length > 1e-9)) {
    return {};
  }
  for (double& c : toward) {
    c /= length;
  }
  // Up square to it, as the 3D view's is.
  const double along = up[0] * toward[0] + up[1] * toward[1] + up[2] * toward[2];
  for (int i = 0; i < 3; ++i) {
    up[i] -= along * toward[i];
  }
  const double upLength = std::sqrt(up[0] * up[0] + up[1] * up[1] + up[2] * up[2]);
  if (!(upLength > 1e-9)) {
    return {};
  }
  for (double& c : up) {
    c /= upLength;
  }
  // + 0.0: no negative zero in the command.
  return {{QStringLiteral("toward_eye"), QJsonArray{toward[0] + 0.0, toward[1] + 0.0, toward[2] + 0.0}},
          {QStringLiteral("up"), QJsonArray{up[0] + 0.0, up[1] + 0.0, up[2] + 0.0}}};
}

QJsonObject namedViewCamera(const QJsonArray& namedViews, const QString& name) {
  for (const QJsonValue& value : namedViews) {
    const QJsonObject view = value.toObject();
    if (!name.isEmpty() && view.value(QStringLiteral("name")).toString() == name) {
      return namedViewCamera(view);
    }
  }
  return {};
}

QJsonObject subjectOf(const QString& choice) {
  // The selection's bodies (mitcad#2399): the subject itself.
  if (choice.startsWith(QStringLiteral("selection:"))) {
    return QJsonDocument::fromJson(choice.mid(QStringLiteral("selection:").size()).toUtf8()).object();
  }
  if (choice.startsWith(QStringLiteral("flat:"))) {
    // The body, and for one in an occurrence its path (mitcad#7661).
    const QString of = choice.mid(QStringLiteral("flat:").size());
    const QString path = of.section(QLatin1Char('@'), 1);
    QJsonObject subject{{QStringLiteral("type"), QStringLiteral("flat_pattern")},
                        {QStringLiteral("body"), of.section(QLatin1Char('@'), 0, 0)}};
    if (!path.isEmpty()) {
      subject.insert(QStringLiteral("occurrence"), path);
    }
    return subject;
  }
  if (choice.startsWith(QStringLiteral("occurrence:"))) {
    return {{QStringLiteral("type"), QStringLiteral("occurrence")},
            {QStringLiteral("occurrence"), choice.mid(QStringLiteral("occurrence:").size())}};
  }
  if (choice.startsWith(QStringLiteral("body:"))) {
    return {{QStringLiteral("type"), QStringLiteral("bodies")},
            {QStringLiteral("bodies"),
             QJsonArray{QJsonObject{{QStringLiteral("body"), choice.mid(QStringLiteral("body:").size())}}}}};
  }
  return {};
}

QString subjectChoice(const QJsonObject& subject) {
  const QString type = subject.value(QStringLiteral("type")).toString();
  if (type.isEmpty() || type == QStringLiteral("design")) {
    return QStringLiteral("design");
  }
  if (type == QStringLiteral("occurrence")) {
    return QStringLiteral("occurrence:") + subject.value(QStringLiteral("occurrence")).toString();
  }
  // A Flat Pattern (mitcad#2280), of a body in an occurrence by its path
  // (mitcad#7661).
  if (type == QStringLiteral("flat_pattern")) {
    const QString path = subject.value(QStringLiteral("occurrence")).toString();
    const QString choice = QStringLiteral("flat:") + subject.value(QStringLiteral("body")).toString();
    return path.isEmpty() ? choice : choice + QLatin1Char('@') + path;
  }
  const QJsonArray bodies = subject.value(QStringLiteral("bodies")).toArray();
  if (type == QStringLiteral("bodies") && bodies.size() == 1) {
    const QJsonObject body = bodies.first().toObject();
    if (!body.contains(QStringLiteral("occurrence"))) {
      return QStringLiteral("body:") + body.value(QStringLiteral("body")).toString();
    }
  }
  return QString();
}

namespace {

using NamedBodies = QHash<QString, QVector<QPair<QString, QString>>>;

// The rows of an occurrence tree (the `components` query's) below the
// path `uids`: each occurrence, then its component's bodies and its own
// occurrences one level deeper.
void addSubjectRows(const QJsonArray& tree, const QString& uids, int depth, const NamedBodies& byComponent,
                    QVector<SubjectRow>& out) {
  for (const QJsonValue& value : tree) {
    const QJsonObject occurrence = value.toObject();
    const QString uid = occurrence.value(QStringLiteral("uid")).toString();
    if (uid.isEmpty()) {
      continue;
    }
    const QString path = uids.isEmpty() ? uid : uids + QLatin1Char('/') + uid;
    out.append(SubjectRow{occurrence.value(QStringLiteral("name")).toString(), QString(), path, depth});
    for (const auto& [bodyUid, bodyName] : byComponent.value(occurrence.value(QStringLiteral("component")).toString())) {
      out.append(SubjectRow{bodyName, bodyUid, path, depth + 1});
    }
    addSubjectRows(occurrence.value(QStringLiteral("children")).toArray(), path, depth + 1, byComponent, out);
  }
}

} // namespace

QVector<SubjectRow> subjectRows(const QString& component, const QJsonObject& components, const QJsonArray& bodies) {
  const bool root = component.isEmpty() || component == QStringLiteral("C0");
  // Each component's bodies by name (the root's under "C0").
  NamedBodies byComponent;
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    const QString uid = body.value(QStringLiteral("uid")).toString();
    if (uid.isEmpty()) {
      continue;
    }
    QString owner = body.value(QStringLiteral("component")).toString();
    if (owner.isEmpty()) {
      owner = QStringLiteral("C0");
    }
    const QString bodyName = body.value(QStringLiteral("name")).toString();
    byComponent[owner].append({uid, bodyName.isEmpty() ? uid : bodyName});
  }
  QVector<SubjectRow> out;
  for (const auto& [bodyUid, bodyName] : byComponent.value(root ? QStringLiteral("C0") : component)) {
    out.append(SubjectRow{bodyName, bodyUid, QString(), 0});
  }
  const QJsonArray tree = components.value(QStringLiteral("occurrences")).toArray();
  bool found = false;
  addSubjectRows(root ? tree : childrenOf(tree, component, &found), QString(), 0, byComponent, out);
  return out;
}

bool subjectShows(const QJsonObject& subject, const QString& body, const QString& occurrence) {
  const QString type = subject.value(QStringLiteral("type")).toString();
  if (type == QStringLiteral("occurrence")) {
    const QString path = subject.value(QStringLiteral("occurrence")).toString();
    return !path.isEmpty() && (occurrence == path || occurrence.startsWith(path + QLatin1Char('/')));
  }
  if (type == QStringLiteral("bodies")) {
    for (const QJsonValue& value : subject.value(QStringLiteral("bodies")).toArray()) {
      const QJsonObject chosen = value.toObject();
      // Without an occurrence: wherever the design places it.
      if (chosen.value(QStringLiteral("body")).toString() == body &&
          (!chosen.contains(QStringLiteral("occurrence")) ||
           chosen.value(QStringLiteral("occurrence")).toString() == occurrence)) {
        return true;
      }
    }
    return false;
  }
  // The whole component, as the 3D view shows it (an unrecorded subject).
  return true;
}

QSet<QString> displayStateRows(const QString& component, const QJsonArray& state, const QJsonArray& all) {
  const auto pathOf = [](const QJsonObject& instance) {
    const QJsonValue path = instance.value(QStringLiteral("path"));
    if (!path.isArray()) {
      return path.toString();
    }
    QStringList steps;
    for (const QJsonValue& step : path.toArray()) {
      steps << step.toString();
    }
    return steps.join(QLatin1Char('/'));
  };
  const bool root = component.isEmpty() || component == QStringLiteral("C0");
  // Where the component is placed: the path of its own bodies' first
  // placement (none placed: the paths as they are).
  QString prefix;
  bool placed = root;
  if (!root) {
    for (const QJsonValue& value : all) {
      const QJsonObject instance = value.toObject();
      if (instance.value(QStringLiteral("component")).toString() == component) {
        prefix = pathOf(instance);
        placed = true;
        break;
      }
    }
  }
  QSet<QString> rows;
  for (const QJsonValue& value : state) {
    const QJsonObject instance = value.toObject();
    const QString body = instance.value(QStringLiteral("body")).toString();
    const QString path = pathOf(instance);
    if (!placed || prefix.isEmpty()) {
      rows.insert(body + QLatin1Char('@') + path);
    } else if (path == prefix) {
      rows.insert(body + QLatin1Char('@'));
    } else if (path.startsWith(prefix + QLatin1Char('/'))) {
      rows.insert(body + QLatin1Char('@') + path.mid(prefix.size() + 1));
    }
  }
  return rows;
}

QJsonObject chosenSubject(const QVector<QPair<QString, QString>>& chosen) {
  QJsonArray bodies;
  for (const auto& [bodyUid, path] : chosen) {
    QJsonObject entry{{QStringLiteral("body"), bodyUid}};
    if (!path.isEmpty()) {
      entry.insert(QStringLiteral("occurrence"), path);
    }
    bodies.append(entry);
  }
  return {{QStringLiteral("type"), QStringLiteral("bodies")}, {QStringLiteral("bodies"), bodies}};
}

SelectionSubject selectionSubject(const QVector<QPair<QString, QString>>& items, const QJsonObject& components,
                                  const QJsonArray& allBodies) {
  const QList<QPair<QString, QString>> choices = subjectChoices(QStringLiteral("C0"), QString(), components, allBodies);
  const QVector<SubjectRow> rows = subjectRows(QStringLiteral("C0"), components, allBodies);
  const auto labelOf = [&choices](const QString& choice) {
    for (const auto& [value, label] : choices) {
      if (value == choice) {
        return label;
      }
    }
    return QString();
  };
  // The items found in the design, each once, and their names: an
  // occurrence's own ("Pin:2"), a body's.
  QStringList occurrences;
  QVector<QPair<QString, QString>> bodies;
  QStringList names;
  for (const auto& [body, path] : items) {
    for (const SubjectRow& row : rows) {
      if (row.body != body || row.occurrence != path) {
        continue;
      }
      if (body.isEmpty() ? !occurrences.contains(path) : !bodies.contains(qMakePair(body, path))) {
        if (body.isEmpty()) {
          occurrences.append(path);
        } else {
          bodies.append({body, path});
        }
        names.append(row.label);
      }
      break;
    }
  }
  SelectionSubject out;
  if (names.isEmpty()) {
    return out;
  }
  if (names.size() == 1) {
    out.shows = names.first();
  } else if (names.size() == 2) {
    out.shows = Text::tr("%1 and %2").arg(names.at(0), names.at(1));
  } else {
    out.shows = Text::tr("%1 and %n More", nullptr, static_cast<int>(names.size()) - 1).arg(names.first());
  }
  // One occurrence, one body of the root's own: as the Shows list has them.
  QString single;
  if (occurrences.size() == 1 && bodies.isEmpty()) {
    single = QStringLiteral("occurrence:") + occurrences.first();
  } else if (occurrences.isEmpty() && bodies.size() == 1 && bodies.first().second.isEmpty()) {
    single = QStringLiteral("body:") + bodies.first().first;
  }
  if (!single.isEmpty() && !labelOf(single).isEmpty()) {
    out.choice = single;
    out.label = labelOf(single);
    out.subject = subjectOf(single);
    return out;
  }
  // The bodies: those selected and those of the occurrences selected, in
  // the Shows list's order.
  const auto under = [&occurrences](const QString& path) {
    return std::any_of(occurrences.cbegin(), occurrences.cend(), [&path](const QString& occurrence) {
      return path == occurrence || path.startsWith(occurrence + QLatin1Char('/'));
    });
  };
  QVector<QPair<QString, QString>> chosen;
  for (const SubjectRow& row : rows) {
    const QPair<QString, QString> body{row.body, row.occurrence};
    if (!row.body.isEmpty() && (bodies.contains(body) || under(row.occurrence)) && !chosen.contains(body)) {
      chosen.append(body);
    }
  }
  if (chosen.isEmpty()) {
    // Occurrences without bodies: nothing to draw.
    out.shows.clear();
    return out;
  }
  out.subject = chosenSubject(chosen);
  out.bodies = static_cast<int>(chosen.size());
  out.choice = QStringLiteral("selection:") + QString::fromUtf8(QJsonDocument(out.subject).toJson(QJsonDocument::Compact));
  out.label = Text::tr("The Selection (%n body(s))", nullptr, out.bodies);
  return out;
}

QString drawingNameFor(const QString& shows, const QStringList& taken) {
  const QString name = Text::tr("%1 Drawing").arg(shows);
  if (!taken.contains(name)) {
    return name;
  }
  for (int n = 2;; ++n) {
    const QString numbered = QStringLiteral("%1 %2").arg(name).arg(n);
    if (!taken.contains(numbered)) {
      return numbered;
    }
  }
}

QString optionValue(const DrawingToolDef& tool, const QHash<QString, QString>& options, const QString& id) {
  const auto found = options.constFind(id);
  if (found != options.constEnd()) {
    return found.value();
  }
  for (const ToolOption& option : tool.options) {
    if (option.id == id) {
      return option.defaultValue;
    }
  }
  return QString();
}

QString dimensionTangentSide(const QString& type) {
  if (type == QStringLiteral("tangent_near")) {
    return QStringLiteral("near");
  }
  return type == QStringLiteral("tangent_far") ? QStringLiteral("far") : QString();
}

QString pickSide(const QJsonValue& pick) {
  return pick.toObject().value(QStringLiteral("tangent")).toObject().value(QStringLiteral("side")).toString();
}

bool hasPick(const QJsonArray& picks, const QJsonValue& pick) {
  const auto whole = [](const QJsonValue& value) {
    QJsonObject out = value.toObject();
    out.remove(QStringLiteral("tangent"));
    return out;
  };
  const QJsonObject wanted = whole(pick);
  return pick.isObject() && std::any_of(picks.begin(), picks.end(), [&](const QJsonValue& made) {
           return made.isObject() && whole(made) == wanted;
         });
}

QString sheetScaleLabel(const QString& sheet) {
  return sheet.isEmpty() ? QString() : Text::tr("The Sheet's (%1)").arg(sheet);
}

QList<QPair<QString, QString>> scaleChoices(bool fit, bool imperial, const QString& sheet) {
  QList<QPair<QString, QString>> out;
  if (fit) {
    out.append({QStringLiteral("fit"), Text::tr("Fit the Sheet")});
  } else {
    out.append({QStringLiteral("auto"), Text::tr("Its Parent's")});
  }
  if (!sheet.isEmpty()) {
    out.append({QStringLiteral("sheet"), sheetScaleLabel(sheet)});
  }
  for (const char* scale : {"10:1", "5:1", "2:1", "1:1", "1:2", "1:5", "1:10", "1:20", "1:50", "1:100"}) {
    out.append({QString::fromLatin1(scale), QString::fromLatin1(scale)});
  }
  // On an inch or foot sheet the architectural scales after them
  // (mitcad#5022).
  if (imperial) {
    out.append(architecturalScaleChoices());
  }
  return out;
}

QList<int> fractionPrecisions() { return {2, 4, 8, 16, 32, 64}; }

QList<QPair<QString, QString>> fractionPrecisionChoices() {
  QList<QPair<QString, QString>> out;
  for (const int precision : fractionPrecisions()) {
    out.append({QString::number(precision), QStringLiteral("1/%1").arg(precision)});
  }
  return out;
}

QList<QPair<QString, QString>> lengthDisplayChoices() {
  return {{QStringLiteral("decimal"), Text::tr("Decimals")},
          {QStringLiteral("fractional_inches"), Text::tr("Fractional Inches")},
          {QStringLiteral("feet_inches"), Text::tr("Feet and Fractional Inches")}};
}

QList<QPair<QString, QString>> dimensionDisplayChoices(bool drawings) {
  QList<QPair<QString, QString>> out;
  if (drawings) {
    out.append({QString(), Text::tr("Drawing's")});
  }
  for (const auto& choice : lengthDisplayChoices()) {
    if (drawings || choice.first != QStringLiteral("decimal")) {
      out.append(choice);
    }
  }
  for (const char* unit : {"mm", "cm", "m", "in", "ft"}) {
    out.append({QString::fromLatin1(unit), QString::fromLatin1(unit)});
  }
  return out;
}

QList<QPair<QString, QString>> architecturalScaleChoices() {
  QList<QPair<QString, QString>> out;
  for (const char* paper : {"3", "1 1/2", "1", "3/4", "1/2", "3/8", "1/4", "3/16", "1/8", "3/32", "1/16"}) {
    const QString inches = QString::fromLatin1(paper) + QLatin1Char('"');
    out.append({inches + QStringLiteral(" = 1'-0\""), inches + QStringLiteral(" = 1'")});
  }
  return out;
}

namespace {

// A positive number typed as a whole number, a decimal (point or comma), a
// fraction or a mixed number ("1 1/2", "1-1/2").
std::optional<double> mixedNumber(const QString& text) {
  const QString trimmed = text.trimmed();
  const qsizetype slash = trimmed.indexOf(QLatin1Char('/'));
  if (slash < 0) {
    return parsePlainNumber(trimmed);
  }
  const std::optional<double> denominator = parsePlainNumber(trimmed.mid(slash + 1));
  const QString left = trimmed.left(slash).trimmed();
  const qsizetype split = std::max(left.lastIndexOf(QLatin1Char(' ')), left.lastIndexOf(QLatin1Char('-')));
  double whole = 0.0;
  if (split >= 0) {
    const std::optional<double> wholePart = parsePlainNumber(left.left(split));
    if (!wholePart) {
      return std::nullopt;
    }
    whole = *wholePart;
  }
  const std::optional<double> numerator = parsePlainNumber(left.mid(split + 1));
  if (!denominator || !numerator || !(*denominator > 0.0) || whole < 0.0 || *numerator < 0.0) {
    return std::nullopt;
  }
  return whole + *numerator / *denominator;
}

} // namespace

std::optional<double> architecturalScale(const QString& text, QString* normalized) {
  const qsizetype equals = text.indexOf(QLatin1Char('='));
  if (equals < 0) {
    return std::nullopt;
  }
  QString paper = text.left(equals).trimmed();
  QString model = text.mid(equals + 1).trimmed();
  if (!paper.endsWith(QLatin1Char('"'))) {
    return std::nullopt;
  }
  paper.chop(1);
  // An inch mark of nothing after the feet: 1'-0", 1' 0", 1'0".
  for (const QString& nothing : {QStringLiteral("-0\""), QStringLiteral(" 0\""), QStringLiteral("0\"")}) {
    if (model.endsWith(nothing) && model.left(model.size() - nothing.size()).trimmed().endsWith(QLatin1Char('\''))) {
      model = model.left(model.size() - nothing.size()).trimmed();
      break;
    }
  }
  if (!model.endsWith(QLatin1Char('\''))) {
    return std::nullopt;
  }
  model.chop(1);
  const std::optional<double> inches = mixedNumber(paper);
  const std::optional<double> feet = parsePlainNumber(model.trimmed());
  if (!inches || !feet || !std::isfinite(*inches) || !std::isfinite(*feet) || !(*inches > 0.0) || !(*feet > 0.0)) {
    return std::nullopt;
  }
  const double scale = *inches / (12.0 * *feet);
  if (!std::isfinite(scale) || !(scale > 0.0)) {
    return std::nullopt;
  }
  if (normalized != nullptr) {
    // As the model writes it: the inches in lowest terms where they are a
    // whole count of 1/64 inch (the model's parse_architectural_scale).
    const double steps = *inches * kInchFractions;
    const QString inchText = std::abs(steps - std::round(steps)) < 1e-9
                                 ? fractionalLengthText(*inches * 25.4, LengthDisplay::FractionalInches)
                                 : QString::number(*inches, 'g', 7) + QLatin1Char('"');
    *normalized = inchText + QStringLiteral(" = ") + QString::number(*feet, 'g', 7) + QStringLiteral("'-0\"");
  }
  return scale;
}

std::optional<double> scaleRatio(const QString& text, QString* normalized) {
  // An architectural scale as its ratio (mitcad#5022).
  if (!text.contains(QLatin1Char(':')) && text.contains(QLatin1Char('='))) {
    return architecturalScale(text, normalized);
  }
  const QStringList sides = text.split(QLatin1Char(':'));
  if (sides.size() != 2) {
    return std::nullopt;
  }
  const std::optional<double> a = parsePlainNumber(sides[0]);
  const std::optional<double> b = parsePlainNumber(sides[1]);
  if (!a || !b || !(*a > 0.0) || !(*b > 0.0) || !std::isfinite(*a / *b) || !(*a / *b > 0.0)) {
    return std::nullopt;
  }
  if (normalized != nullptr) {
    *normalized = QString::number(*a, 'g', 12) + QLatin1Char(':') + QString::number(*b, 'g', 12);
  }
  return *a / *b;
}

std::optional<QString> scaleEntry(const QString& text, const QList<QPair<QString, QString>>& choices) {
  const QString typed = text.trimmed();
  for (const auto& [value, label] : choices) {
    if (typed.compare(label, Qt::CaseInsensitive) == 0 || typed.compare(value, Qt::CaseInsensitive) == 0) {
      return value;
    }
  }
  QString ratio;
  if (!scaleRatio(typed, &ratio)) {
    return std::nullopt;
  }
  return ratio;
}

QList<QPair<QString, QString>> sideChoices() {
  return {{QStringLiteral("right"), Text::tr("Right")},
          {QStringLiteral("left"), Text::tr("Left")},
          {QStringLiteral("above"), Text::tr("Above")},
          {QStringLiteral("below"), Text::tr("Below")},
          {QStringLiteral("above_right"), Text::tr("Above Right")},
          {QStringLiteral("above_left"), Text::tr("Above Left")},
          {QStringLiteral("below_right"), Text::tr("Below Right")},
          {QStringLiteral("below_left"), Text::tr("Below Left")}};
}

QJsonObject viewEdit(const QString& drawing, int view, const QString& field, const QString& value,
                     const QJsonObject& style) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("view"), view}};
  if (field == QStringLiteral("scale")) {
    command.insert(QStringLiteral("scale"), value == QStringLiteral("auto") ? QStringLiteral("parent") : value);
  } else if (field == QStringLiteral("hidden_lines") || field == QStringLiteral("tangent_edges") ||
             field == QStringLiteral("shaded") || field == QStringLiteral("edges")) {
    QJsonObject changed;
    for (const char* key : {"hidden_lines", "tangent_edges", "shaded", "polygonal", "edges"}) {
      const QString name = QString::fromLatin1(key);
      // Edges (mitcad#4621) is on unless the style says otherwise.
      changed.insert(name, style.value(name).toBool(name == QStringLiteral("edges")));
    }
    changed.insert(field, yes(value));
    command.insert(QStringLiteral("style"), changed);
  } else if (field == QStringLiteral("aligned") || field == QStringLiteral("hatch") ||
             field == QStringLiteral("flip") || field == QStringLiteral("bounded") ||
             field == QStringLiteral("center_marks") ||
             field == QStringLiteral("retrieved_dimensions") || field == QStringLiteral("model_annotations") ||
             field == QStringLiteral("bend_notes") ||
             // A Flat Pattern view's Flip (mitcad#4696).
             field == QStringLiteral("flipped") ||
             // Warn When View Is Out of Date (mitcad#3649).
             field == QStringLiteral("warn_out_of_date") ||
             // Inherit Break (mitcad#4712).
             field == QStringLiteral("inherit_breaks") ||
             // Thread Symbols (mitcad#4690): the view's own.
             field == QStringLiteral("thread_symbols") ||
             // Show Zone in Label (mitcad#6959).
             field == QStringLiteral("show_zone")) {
    command.insert(field, yes(value));
  } else if (field == QStringLiteral("radius")) {
    bool number = false;
    const double radius = value.toDouble(&number);
    if (!number || !(radius > 0.0)) {
      return {};
    }
    command.insert(field, radius);
  } else if (field == QStringLiteral("depth")) {
    // A section's depth (mitcad#6983); empty: none again.
    if (value.trimmed().isEmpty()) {
      command.insert(field, QJsonValue(QJsonValue::Null));
    } else {
      const std::optional<double> depth = parsePlainNumber(value);
      if (!depth || !(*depth > 0.0)) {
        return {};
      }
      command.insert(field, *depth);
    }
  } else if (field == QStringLiteral("center")) {
    // "x y", sheet mm.
    const QStringList parts = value.split(QLatin1Char(' '), Qt::SkipEmptyParts);
    bool x = false;
    bool y = false;
    const double cx = parts.size() == 2 ? parts[0].toDouble(&x) : 0.0;
    const double cy = parts.size() == 2 ? parts[1].toDouble(&y) : 0.0;
    if (!x || !y) {
      return {};
    }
    command.insert(field, QJsonArray{cx, cy});
  } else if (field == QStringLiteral("subject")) {
    const QJsonObject subject = QJsonDocument::fromJson(value.toUtf8()).object();
    if (subject.isEmpty()) {
      return {};
    }
    command.insert(field, subject);
  } else if (field == QStringLiteral("explode_step")) {
    // A step of its exploded view by its number (mitcad#7285); 0: every
    // step.
    bool number = false;
    const int step = value.toInt(&number);
    if (!number || step < 0) {
      return {};
    }
    command.insert(field, step);
  } else if (field == QStringLiteral("rotation")) {
    // Degrees, counter-clockwise (mitcad#729).
    bool number = false;
    const double degrees = value.toDouble(&number);
    if (!number || !std::isfinite(degrees)) {
      return {};
    }
    command.insert(field, degrees);
  } else {
    command.insert(field, value);
  }
  return command;
}

QJsonObject annotationEdit(const QString& drawing, int annotation, const QString& field, const QString& value,
                           const QJsonObject& finish) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("annotation"), annotation}};
  if (field == QStringLiteral("along")) {
    command.insert(field, value);
  } else if (field == QStringLiteral("prefix")) {
    // "auto": the kind's own (Ø, R), back to the default.
    command.insert(QStringLiteral("format"),
                   QJsonObject{{field, value == QStringLiteral("auto") ? QJsonValue(QJsonValue::Null) : QJsonValue(value)}});
  } else if (field == QStringLiteral("before") || field == QStringLiteral("after")) {
    command.insert(QStringLiteral("format"),
                   QJsonObject{{field, trimmedKeepingBreak(value, field == QStringLiteral("before"))}});
  } else if (field == QStringLiteral("replace")) {
    // A text in place of the value and its tolerance; empty: the measured
    // value again (mitcad#1292).
    const QString replace = value.trimmed();
    command.insert(QStringLiteral("format"),
                   QJsonObject{{field, replace.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(replace)}});
  } else if (field == QStringLiteral("pitch_circle") || field == QStringLiteral("angular_spacing") ||
             field == QStringLiteral("inspection_outline")) {
    // A hole callout's line of the circle its holes lie on (mitcad#6706);
    // the outline around a dimension's value (mitcad#7749).
    command.insert(field, yes(value));
  } else if (field == QStringLiteral("length_display") || field == QStringLiteral("alternate_units")) {
    // A length's own Length Display and its alternate units (mitcad#5022);
    // empty: the drawing's; "off": no alternate units (mitcad#8119).
    const QString choice = value.trimmed();
    const auto offered = dimensionDisplayChoices(field == QStringLiteral("length_display"));
    const bool known = std::any_of(offered.cbegin(), offered.cend(),
                                   [&choice](const QPair<QString, QString>& c) { return c.first == choice; });
    const bool off = field == QStringLiteral("alternate_units") && choice == QStringLiteral("off");
    if (!choice.isEmpty() && !known && !off) {
      return {};
    }
    command.insert(QStringLiteral("format"),
                   QJsonObject{{field, choice.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(choice)}});
  } else if (field == QStringLiteral("fraction_precision")) {
    // A length's own Fraction Precision (mitcad#5022); empty: the
    // drawing's.
    const QString text = value.trimmed();
    if (text.isEmpty()) {
      command.insert(QStringLiteral("format"), QJsonObject{{field, QJsonValue(QJsonValue::Null)}});
      return command;
    }
    bool number = false;
    const int precision = text.toInt(&number);
    if (!number || !fractionPrecisions().contains(precision)) {
      return {};
    }
    command.insert(QStringLiteral("format"), QJsonObject{{field, precision}});
  } else if (field == QStringLiteral("letter")) {
    const QString letter = value.trimmed().toUpper();
    if (letter.isEmpty()) {
      return {};
    }
    command.insert(field, letter);
  } else if (field == QStringLiteral("text")) {
    if (value.trimmed().isEmpty()) {
      return {};
    }
    command.insert(field, value);
  } else if (field == QStringLiteral("finish_rotation")) {
    // Degrees counter-clockwise (mitcad#4170); empty: Auto, square to its
    // edge (upright on the sheet).
    QJsonObject changed = finish;
    const QString text = value.trimmed();
    if (text.isEmpty()) {
      changed.remove(QStringLiteral("rotation"));
    } else {
      bool number = false;
      const double degrees = text.toDouble(&number);
      if (!number || !std::isfinite(degrees) || std::abs(degrees) > 360.0) {
        return {};
      }
      changed.insert(QStringLiteral("rotation"), degrees);
    }
    command.insert(QStringLiteral("finish"), changed);
  } else if (field == QStringLiteral("process") || field == QStringLiteral("finish_text")) {
    QJsonObject changed = finish;
    if (field == QStringLiteral("process")) {
      changed.insert(QStringLiteral("process"), value);
    } else if (value.trimmed().isEmpty()) {
      changed.remove(QStringLiteral("text"));
    } else {
      changed.insert(QStringLiteral("text"), value.trimmed());
    }
    command.insert(QStringLiteral("finish"), changed);
  } else if (field == QStringLiteral("height")) {
    // Empty: the drawing's letters again (mitcad#729).
    if (value.trimmed().isEmpty()) {
      command.insert(field, QJsonValue(QJsonValue::Null));
      return command;
    }
    bool number = false;
    const double height = value.toDouble(&number);
    if (!number || !(height > 0.0)) {
      return {};
    }
    command.insert(field, height);
  } else if (field == QStringLiteral("text_width")) {
    // A note's width, paper mm (mitcad#8119); empty: as wide as its text.
    if (value.trimmed().isEmpty()) {
      command.insert(field, QJsonValue(QJsonValue::Null));
      return command;
    }
    bool number = false;
    const double width = value.trimmed().toDouble(&number);
    if (!number || !(width >= kNoteWidthLeast) || width > kNoteWidthMost) {
      return {};
    }
    command.insert(field, width);
  } else if (field == QStringLiteral("text_align")) {
    // A note's alignment (mitcad#8119); empty: Auto.
    static const QStringList aligns{QStringLiteral("left"), QStringLiteral("center"), QStringLiteral("right")};
    if (!value.isEmpty() && !aligns.contains(value)) {
      return {};
    }
    command.insert(field, value.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(value));
  } else if (field == QStringLiteral("pen") || field == QStringLiteral("width") || field == QStringLiteral("pattern") ||
             field == QStringLiteral("terminator")) {
    // A line's pen, its width or its pattern (mitcad#1447); a datum
    // label's terminator (mitcad#1296).
    command.insert(field, value);
  } else if (field == QStringLiteral("length")) {
    // An edge extension's reach beyond its edge's ends, mm (mitcad#729);
    // empty: its own default.
    if (value.trimmed().isEmpty()) {
      command.insert(QStringLiteral("line_offset"), QJsonValue(QJsonValue::Null));
      return command;
    }
    bool number = false;
    const double length = value.toDouble(&number);
    if (!number || !(length > 0.0)) {
      return {};
    }
    command.insert(QStringLiteral("line_offset"), length);
  } else if (field == QStringLiteral("angle") || field == QStringLiteral("spacing")) {
    // A hatch's angle, degrees, and spacing, mm (mitcad#3323).
    bool number = false;
    const double chosen = value.trimmed().toDouble(&number);
    if (!number || !(chosen > 0.0)) {
      return {};
    }
    command.insert(field, chosen);
  } else if (field == QStringLiteral("columns")) {
    // A table's columns, in order: none would leave the type's own.
    QJsonArray columns;
    for (const QString& column : value.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
      if (!column.trimmed().isEmpty()) {
        columns.append(column.trimmed());
      }
    }
    if (columns.isEmpty()) {
      return {};
    }
    command.insert(QStringLiteral("table"), QJsonObject{{field, columns}});
  } else if (field == QStringLiteral("sort")) {
    // Empty: the table's own.
    const QString text = value.trimmed();
    command.insert(QStringLiteral("table"),
                   QJsonObject{{field, text.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(text)}});
  } else if (field == QStringLiteral("title")) {
    // Empty: no title at all (mitcad#5427); `null` (its own) is the
    // panel's to send.
    command.insert(QStringLiteral("table"), QJsonObject{{field, value.trimmed()}});
  } else if (field == QStringLiteral("descending") || field == QStringLiteral("group_identical")) {
    command.insert(QStringLiteral("table"), QJsonObject{{field, yes(value)}});
  } else if (field == QStringLiteral("origin") || field == QStringLiteral("tags") || field == QStringLiteral("levels")) {
    command.insert(QStringLiteral("table"), QJsonObject{{field, value}});
  } else {
    return {};
  }
  return command;
}

QJsonValue textStyleValue(bool bold, bool italic, bool underline) {
  if (!bold && !italic && !underline) {
    return QJsonValue(QJsonValue::Null);
  }
  QJsonObject style;
  if (bold) {
    style.insert(QStringLiteral("bold"), true);
  }
  if (italic) {
    style.insert(QStringLiteral("italic"), true);
  }
  if (underline) {
    style.insert(QStringLiteral("underline"), true);
  }
  return style;
}

QString textStyleWords(const QJsonObject& style) {
  QStringList words;
  for (const QString& key : {QStringLiteral("bold"), QStringLiteral("italic"), QStringLiteral("underline")}) {
    if (style.value(key).toBool()) {
      words << key;
    }
  }
  return words.isEmpty() ? QStringLiteral("normal") : words.join(QLatin1Char(' '));
}

QJsonValue toolTextStyle(const QString& tool, const QHash<QString, QString>& options) {
  const DrawingToolDef* def = drawingTool(tool);
  if (def == nullptr) {
    return QJsonValue(QJsonValue::Null);
  }
  const auto on = [def, &options](const char* id) {
    return yes(optionValue(*def, options, QString::fromLatin1(id)));
  };
  return textStyleValue(on("bold"), on("italic"), on("underline"));
}

QJsonObject customTableEdit(const QString& drawing, int annotation, const QJsonObject& edit) {
  return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("annotation"), annotation},
          {QStringLiteral("custom_table_edit"), edit}};
}

QJsonObject notebookPageEdit(const QString& drawing, int annotation, const QJsonObject& edit) {
  return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("annotation"), annotation},
          {QStringLiteral("notebook_page"), edit}};
}

QJsonObject parameterTableEdit(const QString& drawing, int annotation, const QJsonObject& edit) {
  return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("annotation"), annotation},
          {QStringLiteral("parameter_table"), edit}};
}

QList<QPair<QString, QString>> parameterRowChoices() {
  return {{QStringLiteral("user"), Text::tr("User Parameters")},
          {QStringLiteral("published"), Text::tr("Published")},
          {QStringLiteral("all"), Text::tr("All Parameters")},
          {QStringLiteral("chosen"), Text::tr("Chosen")}};
}

bool takesInspectionBalloon(const QString& type) {
  return !type.isEmpty() && type != QStringLiteral("line") && type != QStringLiteral("arc") &&
         type != QStringLiteral("hatch") && type != QStringLiteral("inspection_balloon") &&
         type != QStringLiteral("fiducial") && type != QStringLiteral("inspection_table") &&
         type != QStringLiteral("notebook_page");
}

QJsonObject inspectionTableEdit(const QString& drawing, int annotation, const QJsonObject& edit) {
  return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("annotation"), annotation},
          {QStringLiteral("inspection"), edit}};
}

QJsonObject inspectionCellEdit(const QString& drawing, int balloon, const QString& column, const QString& text) {
  const QString typed = text.trimmed();
  const QJsonValue value = typed.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(typed);
  return inspectionTableEdit(drawing, balloon, {{QStringLiteral("cells"), QJsonObject{{column, value}}}});
}

QJsonObject tableColumnsEdit(const QString& drawing, int annotation, const QStringList& columns) {
  return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("annotation"), annotation},
          {QStringLiteral("table"), QJsonObject{{QStringLiteral("columns"), QJsonArray::fromStringList(columns)}}}};
}

QJsonArray inspectionColumnNames(const QString& typed) {
  QStringList names;
  for (const QString& part : typed.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
    const QString name = part.trimmed();
    if (!name.isEmpty() && !names.contains(name)) {
      names << name;
    }
  }
  return QJsonArray::fromStringList(names);
}

QString annotationName(const QString& type, const QJsonObject& entry) {
  if (type == QStringLiteral("arc") && entry.value(QStringLiteral("circle")).toBool()) {
    return Text::tr("Circle");
  }
  return annotationName(type);
}

QString annotationName(const QString& type) {
  if (type == QStringLiteral("center_mark")) {
    return Text::tr("Center Mark");
  }
  if (type == QStringLiteral("centerline")) {
    return Text::tr("Centerline");
  }
  if (type == QStringLiteral("note")) {
    return Text::tr("Note");
  }
  if (type == QStringLiteral("text")) {
    return Text::tr("Text");
  }
  if (type == QStringLiteral("notebook_page")) {
    return Text::tr("Notebook Page");
  }
  if (type == QStringLiteral("datum")) {
    return Text::tr("Datum Label");
  }
  if (type == QStringLiteral("frame")) {
    return Text::tr("Feature Control Frame");
  }
  if (type == QStringLiteral("finish")) {
    return Text::tr("Surface Finish");
  }
  if (type == QStringLiteral("hole_table")) {
    return Text::tr("Hole Table");
  }
  if (type == QStringLiteral("parts_list")) {
    return Text::tr("Bill of Materials");
  }
  if (type == QStringLiteral("custom_table")) {
    return Text::tr("Custom Table");
  }
  if (type == QStringLiteral("bend_table")) {
    return Text::tr("Bend Table");
  }
  if (type == QStringLiteral("inspection_balloon")) {
    return Text::tr("Inspection Balloon");
  }
  if (type == QStringLiteral("inspection_table")) {
    return Text::tr("Inspection Table");
  }
  if (type == QStringLiteral("parameter_table")) {
    return Text::tr("Parameter Table");
  }
  if (type == QStringLiteral("fiducial")) {
    return Text::tr("Fiducial");
  }
  if (type == QStringLiteral("balloon")) {
    return Text::tr("Balloon");
  }
  if (type == QStringLiteral("line")) {
    return Text::tr("Line");
  }
  if (type == QStringLiteral("arc")) {
    return Text::tr("Arc");
  }
  if (type == QStringLiteral("hatch")) {
    return Text::tr("Hatch");
  }
  // Four sides as one, in the `drawings` query's rows (mitcad#7451).
  if (type == QStringLiteral("rectangle")) {
    return Text::tr("Rectangle");
  }
  if (type == QStringLiteral("center_pattern")) {
    return Text::tr("Center Pattern");
  }
  if (type == QStringLiteral("edge_extension")) {
    return Text::tr("Edge Extension");
  }
  if (type == QStringLiteral("hole_callout")) {
    return Text::tr("Hole Callout");
  }
  if (type == QStringLiteral("weld")) {
    return Text::tr("Weld Symbol");
  }
  if (type == QStringLiteral("edge_break")) {
    return Text::tr("Edge Break Symbol");
  }
  return Text::tr("Dimension");
}

QJsonObject drawingDefaultsEdit(const QString& drawing, const QString& field, const QString& value) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing")}, {QStringLiteral("drawing"), drawing}};
  const QString text = value.trimmed();
  if (field == QStringLiteral("decimals")) {
    if (text == QStringLiteral("auto") || text.isEmpty()) {
      command.insert(field, QJsonValue(QJsonValue::Null));
      return command;
    }
    bool number = false;
    const int decimals = text.toInt(&number);
    if (!number || decimals < 0 || decimals > 6) {
      return {};
    }
    command.insert(field, decimals);
    return command;
  }
  if (field == QStringLiteral("text_height")) {
    if (text.isEmpty()) {
      command.insert(field, QJsonValue(QJsonValue::Null));
      return command;
    }
    bool number = false;
    const double height = text.toDouble(&number);
    if (!number || !(height > 0.0) || height > 100.0) {
      return {};
    }
    command.insert(field, height);
    return command;
  }
  // The drawing's dimensioning standard (mitcad#2047).
  if (field == QStringLiteral("standard")) {
    if (text != QStringLiteral("iso") && text != QStringLiteral("asme")) {
      return {};
    }
    command.insert(field, text);
    return command;
  }
  // Drawing Settings (mitcad#3466): the center lines' pattern (empty or
  // "auto": the default), their extra reach and the section letters' gap
  // (empty: the default), and the two switches.
  if (field == QStringLiteral("center_pattern")) {
    if (text.isEmpty() || text == QStringLiteral("auto")) {
      command.insert(field, QJsonValue(QJsonValue::Null));
      return command;
    }
    for (const auto& choice : patternChoices()) {
      if (choice.first == text) {
        command.insert(field, text);
        return command;
      }
    }
    return {};
  }
  if (field == QStringLiteral("center_reach") || field == QStringLiteral("letter_gap")) {
    if (text.isEmpty()) {
      command.insert(field, QJsonValue(QJsonValue::Null));
      return command;
    }
    bool number = false;
    const double amount = text.toDouble(&number);
    const bool gap = field == QStringLiteral("letter_gap");
    if (!number || !std::isfinite(amount) || amount > 100.0 || amount < (gap ? 0.0 : -100.0)) {
      return {};
    }
    command.insert(field, amount);
    return command;
  }
  // Its View Label Height (mitcad#4360): empty for the default, 5 mm.
  if (field == QStringLiteral("label_height")) {
    if (text.isEmpty()) {
      command.insert(field, QJsonValue(QJsonValue::Null));
      return command;
    }
    bool number = false;
    const double height = text.toDouble(&number);
    if (!number || !std::isfinite(height) || height < 1.8 || height > 20.0) {
      return {};
    }
    command.insert(field, height);
    return command;
  }
  // Extension Line Gap (mitcad#4359): empty for the default, 1 mm.
  if (field == QStringLiteral("extension_gap")) {
    if (text.isEmpty()) {
      command.insert(field, QJsonValue(QJsonValue::Null));
      return command;
    }
    bool number = false;
    const double gap = text.toDouble(&number);
    if (!number || !std::isfinite(gap) || gap < 0.0 || gap > 10.0) {
      return {};
    }
    command.insert(field, gap);
    return command;
  }
  // Its grid's step (mitcad#4137): empty for the default, 5 mm.
  if (field == QStringLiteral("grid")) {
    if (text.isEmpty()) {
      command.insert(field, QJsonValue(QJsonValue::Null));
      return command;
    }
    bool number = false;
    const double step = text.toDouble(&number);
    if (!number || !std::isfinite(step) || step < 0.1 || step > 100.0) {
      return {};
    }
    command.insert(field, step);
    return command;
  }
  if (field == QStringLiteral("sections_along_line") || field == QStringLiteral("drag_box") ||
      field == QStringLiteral("snap_grid") || field == QStringLiteral("center_dimension_text")) {
    if (text != QStringLiteral("true") && text != QStringLiteral("false")) {
      return {};
    }
    command.insert(field, text == QStringLiteral("true"));
    return command;
  }
  // Paper Units (mitcad#4580): the unit its paper lengths are shown in;
  // empty for the sheet's Units.
  if (field == QStringLiteral("paper_units")) {
    if (text.isEmpty()) {
      command.insert(field, QJsonValue(QJsonValue::Null));
      return command;
    }
    static const QStringList units{QStringLiteral("mm"), QStringLiteral("cm"), QStringLiteral("m"),
                                   QStringLiteral("in"), QStringLiteral("ft"), QStringLiteral("um"),
                                   QStringLiteral("mil")};
    if (!units.contains(text)) {
      return {};
    }
    command.insert(field, text);
    return command;
  }
  // Decimal Separator (mitcad#4118): the numbers the drawing writes with a
  // point or a comma.
  if (field == QStringLiteral("decimal_separator")) {
    if (text != QStringLiteral("point") && text != QStringLiteral("comma")) {
      return {};
    }
    command.insert(field, text);
    return command;
  }
  // Length Display (mitcad#5022): the lengths on its inch and foot sheets
  // as decimals, fractional inches or feet and fractional inches.
  if (field == QStringLiteral("length_display")) {
    if (text != QStringLiteral("decimal") && text != QStringLiteral("fractional_inches") &&
        text != QStringLiteral("feet_inches")) {
      return {};
    }
    command.insert(field, text);
    return command;
  }
  // Fraction Precision (mitcad#5022): 2 to 64 (1/2 to 1/64 inch); empty
  // for 64.
  if (field == QStringLiteral("fraction_precision")) {
    if (text.isEmpty()) {
      command.insert(field, QJsonValue(QJsonValue::Null));
      return command;
    }
    bool number = false;
    const int precision = text.toInt(&number);
    if (!number || !fractionPrecisions().contains(precision)) {
      return {};
    }
    command.insert(field, precision);
    return command;
  }
  // Alternate Units (mitcad#8119): a unit or a fractional display; empty
  // for off.
  if (field == QStringLiteral("alternate_units")) {
    const auto offered = dimensionDisplayChoices(false);
    const bool known = std::any_of(offered.cbegin(), offered.cend(),
                                   [&text](const QPair<QString, QString>& c) { return c.first == text; });
    if (!text.isEmpty() && !known) {
      return {};
    }
    command.insert(field, text.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(text));
    return command;
  }
  // Line Widths (mitcad#4683): ISO 128, ASME Y14.2 or the drawing's own.
  if (field == QStringLiteral("line_widths")) {
    if (text != QStringLiteral("iso_128") && text != QStringLiteral("asme_y14_2") && text != QStringLiteral("custom")) {
      return {};
    }
    command.insert(field, text);
    return command;
  }
  // Custom's Thin, Thick and Extra Thick Line Width (mitcad#4683): empty
  // for ISO 128's, else 0.05 to 2 mm.
  if (field == QStringLiteral("thin_width") || field == QStringLiteral("thick_width") ||
      field == QStringLiteral("extra_thick_width")) {
    if (text.isEmpty()) {
      command.insert(field, QJsonValue(QJsonValue::Null));
      return command;
    }
    bool number = false;
    const double width = text.toDouble(&number);
    if (!number || !std::isfinite(width) || width < 0.05 || width > 2.0) {
      return {};
    }
    command.insert(field, width);
    return command;
  }
  // New Dimension Color (mitcad#6704): empty or "auto" for none, else a
  // color by its key, one of the drawing query's `annotation_colors` (the
  // model refuses another).
  if (field == QStringLiteral("dimension_color")) {
    const bool none = text.isEmpty() || text == QStringLiteral("auto");
    command.insert(field, none ? QJsonValue(QJsonValue::Null) : QJsonValue(text));
    return command;
  }
  return {};
}

QList<QPair<QString, QString>> widthChoices() {
  return {{QStringLiteral("thin"), Text::tr("Thin")},
          {QStringLiteral("thick"), Text::tr("Thick")},
          {QStringLiteral("extra_thick"), Text::tr("Extra Thick")}};
}

QList<QPair<QString, QString>> patternChoices() {
  return {{QStringLiteral("continuous"), Text::tr("Continuous")},
          {QStringLiteral("dashed"), Text::tr("Dashed")},
          {QStringLiteral("chain"), Text::tr("Center Line")},
          // ISO 128 type 05, the phantom line (mitcad#1546).
          {QStringLiteral("phantom"), Text::tr("Long Dash Double Dot")},
          // ISO 128 types 07 and 10 (mitcad#5811).
          {QStringLiteral("dotted"), Text::tr("Dotted")},
          {QStringLiteral("dash_dotted"), Text::tr("Dash Dot")}};
}

QList<QPair<QString, QString>> hatchAngleChoices() {
  // As Edit Hatching names them (mitcad#3135).
  return {{QStringLiteral("45"), Text::tr("45°")}, {QStringLiteral("135"), Text::tr("135°")}};
}

bool drawsOutside(SheetPick pick) {
  return pick == SheetPick::Segment || pick == SheetPick::ArcPoints || pick == SheetPick::CirclePoints ||
         pick == SheetPick::Corners;
}

QJsonObject withPointRefs(QJsonObject command, const ToolPicks& picks, const QVector<SnappedPoint>& snapped) {
  const QString type = command.value(QStringLiteral("type")).toString();
  const int view = command.value(QStringLiteral("view")).toInt();
  if ((type != QStringLiteral("line") && type != QStringLiteral("arc") && type != QStringLiteral("rectangle")) ||
      view <= 0) {
    return command;
  }
  // One reference per point of the command (mitcad#4685): a circle's point
  // on it is its start and its end, a rectangle's corners are its clicks.
  QVector<QPointF> points;
  for (const QJsonValue& value : command.value(QStringLiteral("points")).toArray()) {
    const QJsonArray xy = value.toArray();
    points.append(QPointF(xy.at(0).toDouble(), xy.at(1).toDouble()));
  }
  if (points.isEmpty()) {
    points = picks.points;
  }
  QJsonArray refs;
  bool any = false;
  for (const QPointF& point : std::as_const(points)) {
    // The snap of this click: on the view the item is drawn in, at the
    // point the click took.
    QJsonValue ref(QJsonValue::Null);
    for (auto it = snapped.crbegin(); it != snapped.crend(); ++it) {
      if (it->view == view && std::hypot(it->at.x() - point.x(), it->at.y() - point.y()) < 1e-9) {
        ref = it->pick;
        any = true;
        break;
      }
    }
    refs.append(ref);
  }
  if (any) {
    command.insert(QStringLiteral("refs"), refs);
  }
  return command;
}

QStringList projectionLines(const QJsonArray& projections) {
  QStringList lines;
  for (const QJsonValue& value : projections) {
    const QJsonObject note = value.toObject();
    const QString how = note.value(QStringLiteral("cached")).toBool() ? QStringLiteral("from the cache")
                        : note.value(QStringLiteral("polygonal")).toBool()
                            ? QStringLiteral("projected from a triangulation")
                            : QStringLiteral("projected exactly");
    lines << QStringLiteral("Drawing projection of view %1: %2 bodies, %3 ms, %4")
                 .arg(note.value(QStringLiteral("view")).toInt())
                 .arg(note.value(QStringLiteral("bodies")).toInt())
                 .arg(note.value(QStringLiteral("ms")).toDouble(), 0, 'f', 1)
                 .arg(how);
  }
  return lines;
}

std::optional<LineAngleSnap> snapLineAngle(const QPointF& from, const QPointF& to, double within) {
  const double dx = to.x() - from.x();
  const double dy = to.y() - from.y();
  const double length = std::hypot(dx, dy);
  if (!(length > 1e-9)) {
    return std::nullopt;
  }
  constexpr double kStep = 45.0;
  constexpr double kDegrees = 57.29577951308232; // 180 / pi
  const double angle = std::atan2(dy, dx) * kDegrees;
  const double snapped = std::round(angle / kStep) * kStep;
  if (std::abs(angle - snapped) > within) {
    return std::nullopt;
  }
  const double radians = snapped / kDegrees;
  LineAngleSnap out;
  // Exactly along the axes: no rounding off them.
  const double c = std::abs(std::fmod(snapped, 180.0)) == 90.0 ? 0.0 : std::cos(radians);
  const double s = std::abs(std::fmod(snapped, 180.0)) == 0.0 ? 0.0 : std::sin(radians);
  out.to = QPointF(from.x() + length * c, from.y() + length * s);
  // 0 to 315, no -0 along the x axis.
  out.angle = std::fmod(snapped + 360.0, 360.0) + 0.0;
  return out;
}

std::optional<LineAngleSnap> snapLineAngleAlong(const QPointF& from, const QPointF& to, std::optional<double> along,
                                                double within) {
  std::optional<LineAngleSnap> best = snapLineAngle(from, to, within);
  const double dx = to.x() - from.x();
  const double dy = to.y() - from.y();
  const double length = std::hypot(dx, dy);
  if (!along || !std::isfinite(*along) || !(length > 1e-9)) {
    return best;
  }
  constexpr double kDegrees = 57.29577951308232; // 180 / pi
  const double angle = std::atan2(dy, dx) * kDegrees;
  const auto off = [angle](double toward) { return std::abs(std::remainder(angle - toward, 360.0)); };
  double nearest = best ? off(best->angle) : within + 1.0;
  // The edge's direction both ways and square to it both ways.
  for (int k = 0; k < 4; ++k) {
    const double toward = *along + 90.0 * k;
    const double by = off(toward);
    if (by <= within && by < nearest) {
      nearest = by;
      const double radians = toward / kDegrees;
      LineAngleSnap out;
      out.to = QPointF(from.x() + length * std::cos(radians), from.y() + length * std::sin(radians));
      out.angle = std::fmod(std::fmod(toward, 360.0) + 360.0, 360.0) + 0.0;
      best = out;
    }
  }
  return best;
}

namespace {

// What a line style names for a pick (mitcad#1546): its body, occurrence
// and edge as the model's `lines` hold them ("" for none); false when the
// pick cannot name it.
struct LineTarget {
  QString body;
  QString occurrence;
  QString edge;
};

std::optional<LineTarget> lineTarget(const QJsonObject& pick, const QString& of) {
  const QString edge = pick.value(QStringLiteral("edge")).toString();
  const QString occurrence = pick.value(QStringLiteral("occurrence")).toString();
  if (edge.isEmpty()) {
    return std::nullopt;
  }
  LineTarget target;
  target.occurrence = occurrence;
  if (of == QStringLiteral("component")) {
    if (occurrence.isEmpty()) {
      return std::nullopt;
    }
    return target;
  }
  target.body = pick.value(QStringLiteral("body")).toString();
  if (of == QStringLiteral("edge")) {
    target.edge = edge;
  } else if (of != QStringLiteral("body")) {
    return std::nullopt;
  }
  return target;
}

} // namespace

QJsonObject lineStyleEdit(const QString& drawing, int view, const QJsonObject& pick, const QString& of,
                          const QString& width, const QString& pattern, bool reset) {
  const std::optional<LineTarget> target = lineTarget(pick, of);
  if (!target) {
    return {};
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_line")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("view"), view}};
  if (!target->body.isEmpty()) {
    command.insert(QStringLiteral("body"), target->body);
  }
  if (!target->occurrence.isEmpty()) {
    command.insert(QStringLiteral("occurrence"), target->occurrence);
  }
  if (!target->edge.isEmpty()) {
    command.insert(QStringLiteral("edge"), target->edge);
  }
  if (reset) {
    command.insert(QStringLiteral("reset"), true);
  } else {
    command.insert(QStringLiteral("width"), width);
    command.insert(QStringLiteral("pattern"), pattern);
  }
  return command;
}

std::optional<QPair<QString, QString>> lineStyleOf(const QJsonArray& lines, const QJsonObject& pick,
                                                  const QString& of) {
  const std::optional<LineTarget> target = lineTarget(pick, of);
  if (!target) {
    return std::nullopt;
  }
  for (const QJsonValue& value : lines) {
    const QJsonObject line = value.toObject();
    if (line.value(QStringLiteral("body")).toString() == target->body &&
        line.value(QStringLiteral("occurrence")).toString() == target->occurrence &&
        line.value(QStringLiteral("edge")).toString() == target->edge) {
      return QPair<QString, QString>(line.value(QStringLiteral("width")).toString(),
                                     line.value(QStringLiteral("pattern")).toString());
    }
  }
  return std::nullopt;
}

QString lineStylesText(const QJsonArray& lines) {
  QStringList parts;
  for (const QJsonValue& value : lines) {
    const QJsonObject line = value.toObject();
    const QString body = line.value(QStringLiteral("body")).toString();
    const QString occurrence = line.value(QStringLiteral("occurrence")).toString();
    const QString edge = line.value(QStringLiteral("edge")).toString();
    QString what;
    if (!edge.isEmpty()) {
      what = QStringLiteral("edge %1 of %2").arg(edge, body);
    } else if (!body.isEmpty()) {
      what = QStringLiteral("body %1").arg(body);
    } else {
      what = QStringLiteral("occurrence %1").arg(occurrence);
    }
    if (!body.isEmpty() && !occurrence.isEmpty()) {
      what += QStringLiteral(" in %1").arg(occurrence);
    }
    QString part = QStringLiteral("%1 %2 %3").arg(what, line.value(QStringLiteral("width")).toString(),
                                                  line.value(QStringLiteral("pattern")).toString());
    // Its color and its lines left out (mitcad#5933), only where chosen.
    const QString color = line.value(QStringLiteral("color")).toString();
    if (!color.isEmpty()) {
      part += QStringLiteral(" %1").arg(color);
    }
    if (!line.value(QStringLiteral("shown")).toBool(true)) {
      part += QStringLiteral(" hidden");
    }
    parts << part;
  }
  return parts.isEmpty() ? QStringLiteral("none") : parts.join(QStringLiteral("; "));
}

QJsonObject lineLookEdit(const QString& drawing, int view, const QJsonObject& pick, const QString& of,
                         const LineLook& look, bool reset, const QList<QJsonObject>& more) {
  QJsonObject command = lineStyleEdit(drawing, view, pick, of, look.width, look.pattern, reset);
  if (command.isEmpty()) {
    return command;
  }
  if (!reset) {
    command.insert(QStringLiteral("color"), look.color.isEmpty() ? QStringLiteral("auto") : look.color);
    command.insert(QStringLiteral("shown"), look.shown);
  }
  // The other edges picked with Ctrl+click: all of them at once.
  if (of != QStringLiteral("edge") || more.isEmpty()) {
    return command;
  }
  QJsonArray edges;
  const auto addEdge = [&edges](const QJsonObject& edgePick) {
    const QString body = edgePick.value(QStringLiteral("body")).toString();
    const QString edge = edgePick.value(QStringLiteral("edge")).toString();
    if (body.isEmpty() || edge.isEmpty()) {
      return;
    }
    QJsonObject entry{{QStringLiteral("body"), body}, {QStringLiteral("edge"), edge}};
    const QString occurrence = edgePick.value(QStringLiteral("occurrence")).toString();
    if (!occurrence.isEmpty()) {
      entry.insert(QStringLiteral("occurrence"), occurrence);
    }
    edges.append(entry);
  };
  addEdge(pick);
  for (const QJsonObject& other : more) {
    if (!sameEdgePick(other, pick)) {
      addEdge(other);
    }
  }
  if (edges.size() < 2) {
    return command;
  }
  command.remove(QStringLiteral("body"));
  command.remove(QStringLiteral("occurrence"));
  command.remove(QStringLiteral("edge"));
  command.insert(QStringLiteral("edges"), edges);
  return command;
}

std::optional<LineLook> lineLookOf(const QJsonArray& lines, const QJsonObject& pick, const QString& of) {
  const std::optional<LineTarget> target = lineTarget(pick, of);
  if (!target) {
    return std::nullopt;
  }
  for (const QJsonValue& value : lines) {
    const QJsonObject line = value.toObject();
    if (line.value(QStringLiteral("body")).toString() == target->body &&
        line.value(QStringLiteral("occurrence")).toString() == target->occurrence &&
        line.value(QStringLiteral("edge")).toString() == target->edge) {
      LineLook look;
      look.width = line.value(QStringLiteral("width")).toString();
      look.pattern = line.value(QStringLiteral("pattern")).toString();
      look.color = line.value(QStringLiteral("color")).toString(QStringLiteral("auto"));
      look.shown = line.value(QStringLiteral("shown")).toBool(true);
      return look;
    }
  }
  return std::nullopt;
}

bool sameEdgePick(const QJsonObject& a, const QJsonObject& b) {
  const auto key = [](const QJsonObject& p, const char* name) { return p.value(QLatin1String(name)).toString(); };
  return !key(a, "edge").isEmpty() && key(a, "edge") == key(b, "edge") && key(a, "body") == key(b, "body") &&
         key(a, "occurrence") == key(b, "occurrence");
}

namespace {

// The edge of a pick as edit_drawing_line names it: its body, its
// occurrence when it has one and its name; empty for no edge.
QJsonObject edgeOfPick(const QJsonObject& pick) {
  const QString body = pick.value(QStringLiteral("body")).toString();
  const QString edge = pick.value(QStringLiteral("edge")).toString();
  if (body.isEmpty() || edge.isEmpty()) {
    return {};
  }
  QJsonObject entry{{QStringLiteral("body"), body}, {QStringLiteral("edge"), edge}};
  const QString occurrence = pick.value(QStringLiteral("occurrence")).toString();
  if (!occurrence.isEmpty()) {
    entry.insert(QStringLiteral("occurrence"), occurrence);
  }
  return entry;
}

} // namespace

QJsonObject edgesShown(const QString& drawing, int view, const QList<QJsonObject>& picks, bool shown) {
  QJsonArray edges;
  for (const QJsonObject& pick : picks) {
    const QJsonObject edge = edgeOfPick(pick);
    if (!edge.isEmpty() && !edges.contains(edge)) {
      edges.append(edge);
    }
  }
  if (edges.isEmpty()) {
    return {};
  }
  return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_line")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("view"), view},
          {QStringLiteral("edges"), edges},
          {QStringLiteral("shown"), shown}};
}

QList<QPair<QString, QJsonObject>> hiddenEdges(const QJsonObject& view) {
  QList<QPair<QString, QJsonObject>> out;
  for (const QJsonValue& value : view.value(QStringLiteral("hidden_edges")).toArray()) {
    const QJsonObject hidden = value.toObject();
    const QJsonObject edge = edgeOfPick(hidden);
    if (edge.isEmpty()) {
      continue;
    }
    const QString kind = hidden.value(QStringLiteral("kind")).toString();
    const QString size = hidden.value(QStringLiteral("size")).toString();
    QString what = Text::tr("Curve");
    if (kind == QStringLiteral("line")) {
      what = Text::tr("Line %1").arg(size);
    } else if (kind == QStringLiteral("circle")) {
      what = Text::tr("Circle %1").arg(size);
    } else if (kind == QStringLiteral("arc")) {
      what = Text::tr("Arc %1").arg(size);
    }
    QString body = hidden.value(QStringLiteral("name")).toString();
    const QString component = hidden.value(QStringLiteral("occurrence_name")).toString();
    if (!component.isEmpty()) {
      body = QStringLiteral("%1 (%2)").arg(body, component);
    }
    out.append(qMakePair(QStringLiteral("%1, %2").arg(what, body), edge));
  }
  return out;
}

QJsonObject centerMarkHide(const QString& drawing, int view, const QJsonObject& mark) {
  const QString body = mark.value(QStringLiteral("body")).toString();
  if (body.isEmpty()) {
    return {};
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("hide_drawing_center_mark")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("view"), view},
                      {QStringLiteral("body"), body}};
  for (const char* key : {"occurrence", "edge", "face"}) {
    const QString value = mark.value(QLatin1String(key)).toString();
    if (!value.isEmpty()) {
      command.insert(QLatin1String(key), value);
    }
  }
  return command;
}

QJsonObject placementsEdit(const QString& drawing, int view, bool hide, const QJsonArray& placements,
                           const QString& inViews) {
  if (placements.isEmpty()) {
    return {};
  }
  return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("view"), view},
          {hide ? QStringLiteral("hide_placements") : QStringLiteral("show_placements"), placements},
          {QStringLiteral("in_views"), inViews}};
}

QJsonObject placementsShowAll(const QString& drawing, int view) {
  return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("view"), view},
          {QStringLiteral("hidden_placements"), QJsonArray()}};
}

QList<QPair<QString, QJsonObject>> hiddenPlacements(const QJsonObject& view) {
  const QJsonArray hidden = view.value(QStringLiteral("hidden_placements")).toArray();
  const QJsonArray names = view.value(QStringLiteral("hidden_placement_names")).toArray();
  QList<QPair<QString, QJsonObject>> out;
  for (qsizetype i = 0; i < hidden.size() && i < names.size(); ++i) {
    const QJsonObject named = names.at(i).toObject();
    if (named.value(QStringLiteral("gone")).toBool()) {
      continue;
    }
    const QString body = named.value(QStringLiteral("name")).toString();
    const QString component = named.value(QStringLiteral("occurrence_name")).toString();
    QString label = body.isEmpty() ? component : body;
    if (!body.isEmpty() && !component.isEmpty()) {
      label = QStringLiteral("%1 (%2)").arg(body, component);
    }
    out.append(qMakePair(label, hidden.at(i).toObject()));
  }
  return out;
}

QJsonObject hatchEdit(const QString& drawing, int view, const QJsonObject& found, const QString& of,
                      const QString& angle, double spacing, const QString& sectioned, bool reset) {
  const QString body = found.value(QStringLiteral("body")).toString();
  const QString occurrence = found.value(QStringLiteral("occurrence")).toString();
  if (body.isEmpty()) {
    return {};
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_hatch")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("view"), view}};
  if (of == QStringLiteral("component")) {
    if (occurrence.isEmpty()) {
      return {};
    }
    command.insert(QStringLiteral("occurrence"), occurrence);
  } else {
    command.insert(QStringLiteral("body"), body);
    if (!occurrence.isEmpty()) {
      command.insert(QStringLiteral("occurrence"), occurrence);
    }
  }
  if (reset) {
    command.insert(QStringLiteral("reset"), true);
    return command;
  }
  command.insert(QStringLiteral("angle"), angle == QStringLiteral("45")    ? QJsonValue(45)
                                          : angle == QStringLiteral("135") ? QJsonValue(135)
                                                                           : QJsonValue(QJsonValue::Null));
  command.insert(QStringLiteral("spacing"), spacing > 0.0 ? QJsonValue(spacing) : QJsonValue(QJsonValue::Null));
  command.insert(QStringLiteral("sectioned"), sectioned == QStringLiteral("yes")  ? QJsonValue(true)
                                              : sectioned == QStringLiteral("no") ? QJsonValue(false)
                                                                                  : QJsonValue(QJsonValue::Null));
  return command;
}

HatchChoiceText hatchChoiceOf(const QJsonObject& found, const QString& of) {
  const QJsonValue value = found.value(of == QStringLiteral("component") ? QStringLiteral("component_choice")
                                                                         : QStringLiteral("body_choice"));
  HatchChoiceText out;
  if (!value.isObject()) {
    return out;
  }
  const QJsonObject choice = value.toObject();
  out.chosen = true;
  const int angle = choice.value(QStringLiteral("angle")).toInt();
  if (angle == 45 || angle == 135) {
    out.angle = QString::number(angle);
  }
  out.spacing = choice.value(QStringLiteral("spacing")).toDouble();
  const QJsonValue sectioned = choice.value(QStringLiteral("sectioned"));
  if (sectioned.isBool()) {
    out.sectioned = sectioned.toBool() ? QStringLiteral("yes") : QStringLiteral("no");
  }
  return out;
}

// --- Weld symbols (mitcad#2350) ---------------------------------------------

QString choiceIcon(const ToolOption& /*option*/, const QString& value) {
  QString name = value;
  name.replace(QLatin1Char('_'), QLatin1Char('-'));
  return QStringLiteral("weld-") + name;
}

QList<QPair<QString, QString>> weldSymbolChoices(bool none) {
  QList<QPair<QString, QString>> out;
  if (none) {
    out.append({QStringLiteral("none"), Text::tr("No Weld")});
  }
  out.append({{QStringLiteral("fillet"), Text::tr("Fillet")},
              {QStringLiteral("square"), Text::tr("Square Butt (I)")},
              {QStringLiteral("v"), Text::tr("V Butt")},
              {QStringLiteral("bevel"), Text::tr("Bevel Butt (Half V)")},
              {QStringLiteral("y"), Text::tr("Y Butt")},
              // A bevel with a broad root face in both hands (mitcad#4710),
              // named for the side its sloping branch is on.
              {QStringLiteral("bevel_root_face_left"), Text::tr("Bevel Butt with Broad Root Face (Left Chamfer)")},
              {QStringLiteral("bevel_root_face_right"), Text::tr("Bevel Butt with Broad Root Face (Right Chamfer)")},
              {QStringLiteral("u"), Text::tr("U Butt")},
              {QStringLiteral("j"), Text::tr("J Butt")},
              {QStringLiteral("flare_v"), Text::tr("Flare V")},
              {QStringLiteral("flare_bevel"), Text::tr("Flare Bevel")},
              {QStringLiteral("plug"), Text::tr("Plug or Slot")},
              {QStringLiteral("spot"), Text::tr("Spot")},
              {QStringLiteral("seam"), Text::tr("Seam")},
              {QStringLiteral("back_weld"), Text::tr("Back Weld")},
              {QStringLiteral("backing"), Text::tr("Backing")},
              {QStringLiteral("surfacing"), Text::tr("Surfacing")}});
  return out;
}

namespace {

// A side's number field from its text: empty takes it away; false for no
// plain number, or not more than 0 (a count: no whole number of 1 or more).
bool setWeldNumber(QJsonObject& side, const QString& key, const QString& value) {
  const QString text = value.trimmed();
  if (text.isEmpty()) {
    side.remove(key);
    return true;
  }
  const std::optional<double> number = parsePlainNumber(text);
  if (!number || !std::isfinite(*number) || !(*number > 0.0)) {
    return false;
  }
  if (key == QStringLiteral("count")) {
    if (*number != std::floor(*number)) {
      return false;
    }
    side.insert(key, static_cast<int>(*number));
  } else {
    side.insert(key, *number);
  }
  return true;
}

QString weldNumberText(const QJsonValue& value) {
  return value.isDouble() ? QString::number(value.toDouble(), 'g', 6) : QString();
}

} // namespace

QJsonObject weldEdit(const QJsonObject& weld, const QString& field, const QString& value) {
  QJsonObject out = weld;
  const auto flag = [&out](const QString& key, const QString& on) {
    if (on == QStringLiteral("true")) {
      out.insert(key, true);
    } else {
      out.remove(key);
    }
  };
  if (field == QStringLiteral("arrow_symbol") || field == QStringLiteral("other_symbol")) {
    const QString key = field == QStringLiteral("arrow_symbol") ? QStringLiteral("arrow_side") : QStringLiteral("other_side");
    if (value == QStringLiteral("none") || value.isEmpty()) {
      out.remove(key);
      return out;
    }
    QJsonObject side = out.value(key).toObject();
    side.insert(QStringLiteral("symbol"), value);
    // Only a fillet's size measures its throat or its leg.
    if (value != QStringLiteral("fillet")) {
      side.remove(QStringLiteral("measure"));
      side.remove(QStringLiteral("leg2"));
    }
    out.insert(key, side);
    return out;
  }
  if (field == QStringLiteral("all_around") || field == QStringLiteral("field") || field == QStringLiteral("staggered")) {
    flag(field, value);
    return out;
  }
  if (field == QStringLiteral("tail")) {
    const QString tail = value.trimmed();
    if (tail.isEmpty()) {
      out.remove(field);
    } else {
      out.insert(field, tail);
    }
    return out;
  }
  if (field == QStringLiteral("other_size")) {
    if (!out.value(QStringLiteral("other_side")).isObject()) {
      return value.trimmed().isEmpty() ? out : QJsonObject();
    }
    QJsonObject side = out.value(QStringLiteral("other_side")).toObject();
    if (!setWeldNumber(side, QStringLiteral("size"), value)) {
      return {};
    }
    if (!side.contains(QStringLiteral("size"))) {
      side.remove(QStringLiteral("leg2"));
    }
    out.insert(QStringLiteral("other_side"), side);
    return out;
  }
  // The arrow side's own fields.
  static const QStringList own = {QStringLiteral("size"),    QStringLiteral("measure"),      QStringLiteral("leg2"),
                                  QStringLiteral("penetration"),
                                  QStringLiteral("count"),   QStringLiteral("length"),       QStringLiteral("pitch"),
                                  QStringLiteral("contour"), QStringLiteral("finish"),       QStringLiteral("toes_blended")};
  if (!own.contains(field)) {
    return {};
  }
  if (!out.value(QStringLiteral("arrow_side")).isObject()) {
    // Nothing to change on a side without a weld; a field left empty
    // changes nothing.
    const bool empty = value.trimmed().isEmpty() || value == QStringLiteral("none") ||
                       value == QStringLiteral("false") || value == QStringLiteral("throat");
    return empty ? out : QJsonObject();
  }
  QJsonObject side = out.value(QStringLiteral("arrow_side")).toObject();
  if (field == QStringLiteral("measure")) {
    if (value == QStringLiteral("leg") && side.value(QStringLiteral("symbol")).toString() == QStringLiteral("fillet")) {
      side.insert(field, value);
    } else {
      side.remove(field);
      side.remove(QStringLiteral("leg2")); // a throat has no second leg (mitcad#6571)
    }
  } else if (field == QStringLiteral("contour") || field == QStringLiteral("finish")) {
    if (value == QStringLiteral("none") || value.isEmpty()) {
      side.remove(field);
    } else {
      side.insert(field, value);
    }
  } else if (field == QStringLiteral("toes_blended")) {
    if (value == QStringLiteral("true")) {
      side.insert(field, true);
    } else {
      side.remove(field);
    }
  } else if (!setWeldNumber(side, field, value)) {
    return {};
  }
  if (field == QStringLiteral("leg2") && side.contains(field) &&
      side.value(QStringLiteral("symbol")).toString() == QStringLiteral("fillet")) {
    // The size measures the first leg then (mitcad#6571).
    side.insert(QStringLiteral("measure"), QStringLiteral("leg"));
  } else if (field == QStringLiteral("size") && !side.contains(field)) {
    side.remove(QStringLiteral("leg2"));
  }
  out.insert(QStringLiteral("arrow_side"), side);
  // An intermittent weld on both sides: its count, length and pitch the
  // other side's too when it has none of its own.
  if ((field == QStringLiteral("count") || field == QStringLiteral("length") || field == QStringLiteral("pitch")) &&
      out.value(QStringLiteral("other_side")).isObject()) {
    QJsonObject other = out.value(QStringLiteral("other_side")).toObject();
    if (!other.contains(field) || weld.value(QStringLiteral("arrow_side")).toObject().value(field) == other.value(field)) {
      if (side.contains(field)) {
        other.insert(field, side.value(field));
      } else {
        other.remove(field);
      }
      out.insert(QStringLiteral("other_side"), other);
    }
  }
  return out;
}

QJsonObject weldOf(const QHash<QString, QString>& options) {
  // The symbols first: the sides' fields go on them.
  static const QStringList order = {
      QStringLiteral("arrow_symbol"), QStringLiteral("other_symbol"), QStringLiteral("size"),
      QStringLiteral("measure"),      QStringLiteral("leg2"),         QStringLiteral("penetration"),
      QStringLiteral("count"),
      QStringLiteral("length"),       QStringLiteral("pitch"),        QStringLiteral("contour"),
      QStringLiteral("finish"),       QStringLiteral("toes_blended"), QStringLiteral("other_size"),
      QStringLiteral("staggered"),    QStringLiteral("all_around"),   QStringLiteral("field"),
      QStringLiteral("tail")};
  QJsonObject weld;
  for (const QString& field : order) {
    const auto found = options.constFind(field);
    if (found == options.constEnd()) {
      continue;
    }
    const QJsonObject changed = weldEdit(weld, field, found.value());
    if (changed.isEmpty() && !found.value().trimmed().isEmpty() && found.value() != QStringLiteral("none")) {
      return {};
    }
    if (!changed.isEmpty()) {
      weld = changed;
    }
  }
  return weld;
}

QHash<QString, QString> weldFields(const QJsonObject& weld) {
  const QJsonObject arrow = weld.value(QStringLiteral("arrow_side")).toObject();
  const QJsonObject other = weld.value(QStringLiteral("other_side")).toObject();
  const auto onOff = [](bool on) { return on ? QStringLiteral("true") : QStringLiteral("false"); };
  return {{QStringLiteral("arrow_symbol"), arrow.value(QStringLiteral("symbol")).toString(QStringLiteral("none"))},
          {QStringLiteral("size"), weldNumberText(arrow.value(QStringLiteral("size")))},
          {QStringLiteral("measure"), arrow.value(QStringLiteral("measure")).toString(QStringLiteral("throat"))},
          {QStringLiteral("leg2"), weldNumberText(arrow.value(QStringLiteral("leg2")))},
          {QStringLiteral("penetration"), weldNumberText(arrow.value(QStringLiteral("penetration")))},
          {QStringLiteral("count"), weldNumberText(arrow.value(QStringLiteral("count")))},
          {QStringLiteral("length"), weldNumberText(arrow.value(QStringLiteral("length")))},
          {QStringLiteral("pitch"), weldNumberText(arrow.value(QStringLiteral("pitch")))},
          {QStringLiteral("contour"), arrow.value(QStringLiteral("contour")).toString(QStringLiteral("none"))},
          {QStringLiteral("finish"), arrow.value(QStringLiteral("finish")).toString(QStringLiteral("none"))},
          {QStringLiteral("toes_blended"), onOff(arrow.value(QStringLiteral("toes_blended")).toBool())},
          {QStringLiteral("other_symbol"), other.value(QStringLiteral("symbol")).toString(QStringLiteral("none"))},
          {QStringLiteral("other_size"), weldNumberText(other.value(QStringLiteral("size")))},
          {QStringLiteral("staggered"), onOff(weld.value(QStringLiteral("staggered")).toBool())},
          {QStringLiteral("all_around"), onOff(weld.value(QStringLiteral("all_around")).toBool())},
          {QStringLiteral("field"), onOff(weld.value(QStringLiteral("field")).toBool())},
          {QStringLiteral("tail"), weld.value(QStringLiteral("tail")).toString()}};
}

// --- Edge break symbols (ISO 13715, mitcad#3793) ----------------------------

QList<QPair<QString, QString>> edgeDeviationChoices() {
  return {{QStringLiteral("undercut"), Text::tr("Undercut (-)")},
          {QStringLiteral("passing"), Text::tr("Passing (+)")},
          {QStringLiteral("either"), Text::tr("Passing or Undercut (±)")}};
}

namespace {

// A size field's text: empty is none (nullopt in `size`, true); false for
// no plain number, or one not more than 0.
bool edgeBreakSize(const QString& value, std::optional<double>& size) {
  const QString text = value.trimmed();
  size.reset();
  if (text.isEmpty()) {
    return true;
  }
  const std::optional<double> number = parsePlainNumber(text);
  if (!number || !std::isfinite(*number) || !(*number > 0.0)) {
    return false;
  }
  size = *number;
  return true;
}

QString edgeBreakNumberText(double value) { return QString::number(value, 'g', 6); }

} // namespace

QJsonObject edgeBreakOf(const QHash<QString, QString>& options) {
  QString deviation = options.value(QStringLiteral("deviation"), QStringLiteral("undercut"));
  if (deviation != QStringLiteral("passing") && deviation != QStringLiteral("either")) {
    deviation = QStringLiteral("undercut");
  }
  std::optional<double> size;
  std::optional<double> second;
  if (!edgeBreakSize(options.value(QStringLiteral("size")), size) ||
      !edgeBreakSize(options.value(QStringLiteral("second_size")), second)) {
    return {};
  }
  QJsonObject edge{{QStringLiteral("deviation"), deviation}};
  if (!size) {
    size = second;
    second.reset();
  }
  if (!size) {
    return edge; // the sign alone (refused by the model for Passing or Undercut)
  }
  if (deviation == QStringLiteral("either")) {
    // The passing's size, the undercut's the second's or the same.
    edge.insert(QStringLiteral("upper"), *size);
    edge.insert(QStringLiteral("lower"), -second.value_or(*size));
    return edge;
  }
  const bool passing = deviation == QStringLiteral("passing");
  if (!second || *second == *size) {
    edge.insert(passing ? QStringLiteral("upper") : QStringLiteral("lower"), passing ? *size : -*size);
    return edge;
  }
  // A range: the upper limit deviation the larger number either way.
  const double larger = std::max(*size, *second);
  const double smaller = std::min(*size, *second);
  edge.insert(QStringLiteral("upper"), passing ? larger : -smaller);
  edge.insert(QStringLiteral("lower"), passing ? smaller : -larger);
  return edge;
}

QHash<QString, QString> edgeBreakFields(const QJsonObject& edge) {
  const QString deviation = edge.value(QStringLiteral("deviation")).toString(QStringLiteral("undercut"));
  const QJsonValue upper = edge.value(QStringLiteral("upper"));
  const QJsonValue lower = edge.value(QStringLiteral("lower"));
  QString size;
  QString second;
  if (deviation == QStringLiteral("passing")) {
    if (upper.isDouble()) {
      size = edgeBreakNumberText(upper.toDouble());
    }
    if (lower.isDouble()) {
      second = edgeBreakNumberText(lower.toDouble());
    }
  } else if (deviation == QStringLiteral("either")) {
    if (upper.isDouble()) {
      size = edgeBreakNumberText(upper.toDouble());
    }
    if (lower.isDouble() && edgeBreakNumberText(-lower.toDouble()) != size) {
      second = edgeBreakNumberText(-lower.toDouble());
    }
  } else {
    // An undercut's largest size first.
    if (lower.isDouble()) {
      size = edgeBreakNumberText(-lower.toDouble());
    }
    if (upper.isDouble()) {
      second = edgeBreakNumberText(-upper.toDouble());
    }
  }
  return {{QStringLiteral("deviation"), deviation},
          {QStringLiteral("size"), size},
          {QStringLiteral("second_size"), second}};
}

QJsonObject edgeBreakEdit(const QJsonObject& edge, const QString& field, const QString& value) {
  QHash<QString, QString> fields = edgeBreakFields(edge);
  if (!fields.contains(field)) {
    return {};
  }
  fields.insert(field, value);
  return edgeBreakOf(fields);
}

QVector<RepeatedText> repeatedTexts(const QStringList& texts) {
  QVector<RepeatedText> out;
  QHash<QString, qsizetype> at;
  for (const QString& text : texts) {
    const auto found = at.constFind(text);
    if (found != at.constEnd()) {
      ++out[found.value()].count;
      continue;
    }
    at.insert(text, out.size());
    out.append({text, 1});
  }
  return out;
}

// A drawing dimension's Prefix row (mitcad#4356).
QList<QPair<QString, QString>> annotationPrefixChoices() {
  return {{QStringLiteral("auto"), Text::tr("Auto")},
          {QStringLiteral("Ø"), QStringLiteral("Ø")},
          {QString(), Text::tr("None")}};
}

QString annotationPrefixValue(const QString& text, const QList<QPair<QString, QString>>& choices) {
  for (const auto& [value, label] : choices) {
    if (text == label) {
      return value;
    }
  }
  return text.trimmed();
}

QString annotationPrefixShown(const QJsonObject& format) {
  const QJsonValue prefix = format.value(QStringLiteral("prefix"));
  return prefix.isString() ? prefix.toString() : QStringLiteral("auto");
}

namespace {

// The occurrences of a path "O1/O2", none for an empty one.
QStringList pathParts(const QString& path) {
  return path.isEmpty() ? QStringList() : path.split(QLatin1Char('/'));
}

// Whether the path `path` lies in (or is) the occurrence `within`.
bool pathWithin(const QStringList& path, const QStringList& within) {
  if (within.isEmpty() || path.size() < within.size()) {
    return false;
  }
  for (qsizetype i = 0; i < within.size(); ++i) {
    if (path.at(i) != within.at(i)) {
      return false;
    }
  }
  return true;
}

} // namespace

BodyEdgesShown bodyEdgesOf(const QJsonArray& choices, bool viewHidden, bool viewTangent, const QString& body,
                           const QString& occurrence) {
  BodyEdgesShown out;
  out.hidden = viewHidden;
  out.tangent = viewTangent;
  const QStringList path = pathParts(occurrence);
  // The closest choice of each: rank 0 the body's own, then its
  // occurrences from the deepest (BodyEdges::rank in the model).
  qsizetype hiddenRank = -1;
  qsizetype tangentRank = -1;
  for (const QJsonValue& value : choices) {
    const QJsonObject choice = value.toObject();
    const QString own = choice.value(QStringLiteral("body")).toString();
    const QStringList ownPath = pathParts(choice.value(QStringLiteral("occurrence")).toString());
    qsizetype rank = -1;
    if (!own.isEmpty()) {
      if (own == body && ownPath == path) {
        rank = 0;
      }
    } else if (pathWithin(path, ownPath)) {
      rank = 1 + path.size() - ownPath.size();
    }
    if (rank < 0) {
      continue;
    }
    const QJsonValue hidden = choice.value(QStringLiteral("hidden"));
    if (hidden.isBool() && (hiddenRank < 0 || rank < hiddenRank)) {
      hiddenRank = rank;
      out.hidden = hidden.toBool();
      out.ownHidden = true;
    }
    const QJsonValue tangent = choice.value(QStringLiteral("tangent"));
    if (tangent.isBool() && (tangentRank < 0 || rank < tangentRank)) {
      tangentRank = rank;
      out.tangent = tangent.toBool();
      out.ownTangent = true;
    }
  }
  return out;
}

QJsonObject bodyEdgesEdit(const QString& drawing, int view, const QString& body, const QString& occurrence,
                          const QString& field, bool on, bool reset) {
  if (body.isEmpty() && occurrence.isEmpty()) {
    return {};
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_body_edges")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("view"), view}};
  if (!body.isEmpty()) {
    command.insert(QStringLiteral("body"), body);
  }
  if (!occurrence.isEmpty()) {
    command.insert(QStringLiteral("occurrence"), occurrence);
  }
  if (reset) {
    command.insert(QStringLiteral("reset"), true);
    return command;
  }
  if (field != QStringLiteral("hidden") && field != QStringLiteral("tangent")) {
    return {};
  }
  command.insert(field, on);
  return command;
}

bool bodyEdgesChosen(const QJsonArray& choices, const QString& body, const QString& occurrence) {
  const QStringList path = pathParts(occurrence);
  for (const QJsonValue& value : choices) {
    const QJsonObject choice = value.toObject();
    const QString own = choice.value(QStringLiteral("body")).toString();
    const QStringList ownPath = pathParts(choice.value(QStringLiteral("occurrence")).toString());
    if (!body.isEmpty() ? own == body && ownPath == path : pathWithin(ownPath, path)) {
      return true;
    }
  }
  return false;
}

// --- Several selected items' shared rows (mitcad#5471) ---------------------

namespace {

bool isDimensionType(const QString& type) {
  return type == QStringLiteral("linear") || type == QStringLiteral("angle") || type == QStringLiteral("radius") ||
         type == QStringLiteral("diameter") || type == QStringLiteral("ordinate");
}

} // namespace

bool selectionRowTakes(const QString& row, const QString& type, bool view) {
  if (view) {
    if (type == QStringLiteral("linked") || type.isEmpty()) {
      return false;
    }
    if (row == QStringLiteral("rotation")) {
      return type != QStringLiteral("detail");
    }
    return row == QStringLiteral("scale") || row == QStringLiteral("hidden_lines") ||
           row == QStringLiteral("tangent_edges") || row == QStringLiteral("shaded") ||
           row == QStringLiteral("center_marks");
  }
  if (row == QStringLiteral("prefix")) {
    return type == QStringLiteral("linear") || type == QStringLiteral("radius") || type == QStringLiteral("diameter");
  }
  if (row == QStringLiteral("tolerance") || row == QStringLiteral("inspection_outline") ||
      row == QStringLiteral("decimals")) {
    return isDimensionType(type);
  }
  if (row == QStringLiteral("before") || row == QStringLiteral("after")) {
    return isDimensionType(type) || type == QStringLiteral("hole_callout");
  }
  if (row == QStringLiteral("terminator")) {
    return type == QStringLiteral("datum");
  }
  if (row == QStringLiteral("process") || row == QStringLiteral("finish_text") ||
      row == QStringLiteral("finish_rotation")) {
    return type == QStringLiteral("finish");
  }
  if (row == QStringLiteral("weld")) {
    return type == QStringLiteral("weld");
  }
  if (row == QStringLiteral("arrows")) {
    return type == QStringLiteral("linear") || type == QStringLiteral("diameter") || type == QStringLiteral("angle");
  }
  if (row == QStringLiteral("center_text")) {
    return type == QStringLiteral("linear"); // Center Text (mitcad#7441)
  }
  if (row == QStringLiteral("height")) {
    // As the single panel's Text Height: whatever writes letters.
    static const QStringList kSilent = {QStringLiteral("line"),        QStringLiteral("arc"),
                                        QStringLiteral("hatch"),       QStringLiteral("center_mark"),
                                        QStringLiteral("centerline"),  QStringLiteral("center_pattern"),
                                        QStringLiteral("edge_extension")};
    return !type.isEmpty() && !kSilent.contains(type);
  }
  return false;
}

QStringList selectionRows(const QStringList& viewTypes, const QStringList& annotationTypes) {
  if (viewTypes.isEmpty() == annotationTypes.isEmpty()) {
    return {}; // nothing selected, or views and annotations together
  }
  const bool views = !viewTypes.isEmpty();
  const QStringList& types = views ? viewTypes : annotationTypes;
  static const QStringList kViewRows = {QStringLiteral("scale"),         QStringLiteral("rotation"),
                                        QStringLiteral("hidden_lines"),  QStringLiteral("tangent_edges"),
                                        QStringLiteral("shaded"),        QStringLiteral("center_marks")};
  static const QStringList kAnnotationRows = {
      QStringLiteral("prefix"),     QStringLiteral("tolerance"),       QStringLiteral("inspection_outline"),
      QStringLiteral("decimals"),
      QStringLiteral("before"),     QStringLiteral("after"),           QStringLiteral("terminator"),
      QStringLiteral("process"),    QStringLiteral("finish_text"),     QStringLiteral("finish_rotation"),
      QStringLiteral("weld"),       QStringLiteral("arrows"),          QStringLiteral("height"),
      QStringLiteral("center_text")};
  QStringList rows;
  for (const QString& row : views ? kViewRows : kAnnotationRows) {
    const bool every = std::all_of(types.begin(), types.end(),
                                   [&row, views](const QString& type) { return selectionRowTakes(row, type, views); });
    if (!every) {
      continue;
    }
    // A tolerance in degrees and one in lengths are not one value.
    if (row == QStringLiteral("tolerance")) {
      const auto angles = std::count(types.begin(), types.end(), QStringLiteral("angle"));
      if (angles != 0 && angles != types.size()) {
        continue;
      }
    }
    rows << row;
  }
  return rows;
}

QString viewConversion(const QString& type, bool ofModel) {
  if (type == QStringLiteral("projected")) {
    return QStringLiteral("base");
  }
  // A view of a Flat Pattern or of the model space has no projected views.
  return type == QStringLiteral("base") && ofModel ? QStringLiteral("projected") : QString();
}

QString viewConversionName(const QString& to) {
  return to == QStringLiteral("base") ? Text::tr("Convert to Base View") : Text::tr("Convert to Projected View…");
}

} // namespace mitcad::drawings
