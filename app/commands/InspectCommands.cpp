// SPDX-License-Identifier: MIT
// The INSPECT group of the SOLID tab (U4): Measure, Interference, Section
// Analysis, Print Analysis, Draft Analysis (mitcad#2166), Point Cloud
// Deviation (mitcad#2240), Minimum Radius (mitcad#2518), Continuity
// Analysis (mitcad#2521), Minimum Distance (mitcad#2519), Thickness
// Analysis (mitcad#2639), Check Geometry (mitcad#3113) and Physical
// Properties, on the model's analysis queries (commands.md, "Analysis
// queries", "Print analysis").
// They show answers; only Section, Print and Draft Analysis and the
// other analyses leave
// something behind: OK keeps them in the document as analyses (the
// browser's Analysis folder, mitcad#41, mitcad#620), and while one is shown
// the bodies stay cut at its plane, its overhangs and thin walls stay
// colored over them, or a minimum distance's closest points stay joined
// by a line. OK keeps an Interference check too (mitcad#2664), not drawn:
// opened from the folder, it runs again on its bodies.
#include "Commands.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <exception>
#include <functional>
#include <initializer_list>
#include <limits>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QClipboard>
#include <QComboBox>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QEvent>
#include <QFont>
#include <QFormLayout>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeySequence>
#include <QLabel>
#include <QMouseEvent>
#include <QPushButton>
#include <QScrollArea>
#include <QSettings>
#include <QStringList>
#include <QToolButton>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>
#include <QtMath>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>

#include "../files/Print3d.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/Appearances.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelShapes.hpp"
#include "../framework/Numbers.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "../view/OriginPlaneNames.hpp"
#include "AccessibilityAnalysis.hpp"
#include "CheckGeometry.hpp"
#include "CommandSupport.hpp"
#include "ContinuityAnalysis.hpp"
#include "CurvatureCombCommand.hpp"
#include "DraftAnalysis.hpp"
#include "MinRadiusAnalysis.hpp"
#include "MinimumDistance.hpp"
#include "PointCloudDeviation.hpp"
#include "PrintAnalysis.hpp"
#include "PropertiesReport.hpp"
#include "SurfaceAnalysis.hpp"
#include "ThicknessAnalysis.hpp"
#include "../view/MeasurementWire.hpp"
#include "mitcad/geometry/datum.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/shape.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kInspectCommandsChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Faces, Edges and Vertices"),
    QT_TRANSLATE_NOOP("Choice", "Bodies"),
    QT_TRANSLATE_NOOP("Choice", "Sketch Curves and Points"),
    QT_TRANSLATE_NOOP("Choice", "The bodies' material (else PLA)"),
    QT_TRANSLATE_NOOP("Choice", "Gaussian"),
    QT_TRANSLATE_NOOP("Choice", "Mean"),
    QT_TRANSLATE_NOOP("Choice", "Largest Principal"),
    QT_TRANSLATE_NOOP("Choice", "Smallest Principal"),
    QT_TRANSLATE_NOOP("Choice", "Bodies and Components"),
    // Accessibility Analysis and Thickness Analysis (mitcad#2638, mitcad#2639).
    QT_TRANSLATE_NOOP("Choice", "Direction"),
    QT_TRANSLATE_NOOP("Choice", "Plane"),
    QT_TRANSLATE_NOOP("Choice", "All Visible"),
    QT_TRANSLATE_NOOP("Choice", "Selected"),
    QT_TRANSLATE_NOOP("Choice", "Thinnest to Thickest"),
    QT_TRANSLATE_NOOP("Choice", "Minimum to Maximum"),
};

namespace mitcad {
namespace {

using namespace cmd;

QString n(double value, int decimals = 3) {
  QString text = QString::number(value, 'f', decimals);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

QString xyz(const QJsonValue& value) {
  const QJsonArray a = value.toArray();
  return QStringLiteral("(%1, %2, %3)").arg(n(a.at(0).toDouble()), n(a.at(1).toDouble()), n(a.at(2).toDouble()));
}

// Measure shows its lengths, areas, volumes and points in the design's
// unit (mitcad#1165); the log lines for tests stay in mm, as do `xyz` and
// `n`, which also write directions. Lengths follow the design's display
// (mitcad#3252: fractional inches); points stay decimals of the unit.
QString xyzIn(const QJsonValue& value, const LengthFormat& unit) {
  const QJsonArray a = value.toArray();
  return QStringLiteral("(%1, %2, %3)")
      .arg(coordinateInUnit(a.at(0).toDouble(), unit), coordinateInUnit(a.at(1).toDouble(), unit),
           coordinateInUnit(a.at(2).toDouble(), unit));
}

// A circle or arc (mitcad#194): its radius with its centre, and the
// diameter, twice the radius before either is rounded for display.
void describeCircle(double radius, const QString& centre, QStringList& lines, QStringList& log,
                    const LengthFormat& unit) {
  const double diameter = 2.0 * radius;
  lines << QObject::tr("Radius: %1, center %2").arg(lengthInUnit(radius, unit), centre);
  lines << QObject::tr("Diameter: %1").arg(lengthInUnit(diameter, unit));
  log << QStringLiteral("radius %1").arg(n(radius)) << QStringLiteral("diameter %1").arg(n(diameter));
}

// What the measure query says of one selection.
QString describeMeasured(const QJsonObject& item, QStringList& log, const LengthFormat& unit) {
  QStringList lines;
  const QString kind = item.value(QStringLiteral("kind")).toString();
  lines << QStringLiteral("<b>%1</b>").arg(kind);
  const auto add = [&](const char* key, const QString& label, QString (*shown)(double, const LengthFormat&)) {
    if (item.contains(QLatin1String(key))) {
      const double value = item.value(QLatin1String(key)).toDouble();
      lines << QStringLiteral("%1: %2").arg(label, shown(value, unit));
      log << QStringLiteral("%1 %2").arg(QString::fromLatin1(key), n(value));
    }
  };
  add("volume", QObject::tr("Volume"), &volumeInUnit);
  add("area", QObject::tr("Area"), &areaInUnit);
  add("length", QObject::tr("Length"), &lengthInUnit);
  if (item.contains(QStringLiteral("point"))) {
    lines << QObject::tr("Position: %1").arg(xyzIn(item.value(QStringLiteral("point")), unit));
    log << QStringLiteral("point %1").arg(xyz(item.value(QStringLiteral("point"))));
  }
  const QJsonObject circle = item.value(QStringLiteral("circle")).toObject();
  if (!circle.isEmpty()) {
    describeCircle(circle.value(QStringLiteral("radius")).toDouble(),
                   xyzIn(circle.value(QStringLiteral("center")), unit), lines, log, unit);
  }
  // A toroidal face's supporting ring (mitcad#3101).
  const QJsonObject torus = item.value(QStringLiteral("torus")).toObject();
  const auto ring = [&](const char* key, const QString& label) {
    if (torus.value(QLatin1String(key)).isDouble()) {
      const double value = torus.value(QLatin1String(key)).toDouble();
      lines << QStringLiteral("%1: %2").arg(label, lengthInUnit(value, unit));
      log << QStringLiteral("%1 %2").arg(QString::fromLatin1(key), n(value));
    }
  };
  ring("inner_diameter", QObject::tr("Inner diameter"));
  ring("outer_diameter", QObject::tr("Outer diameter"));
  ring("tube_radius", QObject::tr("Tube radius"));
  // A cylinder's, cone's or circle's axis, or a construction axis
  // (mitcad#647): its point (the centre) and direction.
  const QJsonObject axis = item.value(QStringLiteral("axis")).toObject();
  if (!axis.isEmpty()) {
    const QString origin = xyz(axis.value(QStringLiteral("origin")));
    const QString direction = xyz(axis.value(QStringLiteral("direction")));
    lines << QObject::tr("Axis: through %1, direction %2")
                 .arg(xyzIn(axis.value(QStringLiteral("origin")), unit), direction);
    log << QStringLiteral("axis %1 along %2").arg(origin, direction);
  }
  return lines.join(QStringLiteral("<br>"));
}

// The panel's rows (mitcad#1010): a name and a value with its unit.
Inspection::Value valueRow(const QString& name, const QString& value) {
  Inspection::Value row;
  row.name = name;
  row.value = value;
  return row;
}

// A place that paints the straight line between two points while the
// pointer is over a row (Inspection::Value::places, mitcad#1979).
QJsonArray segmentPlaces(const gp_Pnt& p, const gp_Pnt& q) {
  QJsonObject segment{{QStringLiteral("kind"), QStringLiteral("segment")}};
  segment.insert(QStringLiteral("from"), QJsonArray{p.X(), p.Y(), p.Z()});
  segment.insert(QStringLiteral("to"), QJsonArray{q.X(), q.Y(), q.Z()});
  QJsonArray places;
  places.append(segment);
  return places;
}

// The main distance as a dimension line (mitcad#1979): the line between its
// points and each end as a vertex of its own, which the measurement wire
// draws as a ball (its end marks), seen where the axis distance's guide
// runs on through them; coincident points one mark (mitcad#2989,
// view/MeasurementWire.hpp).
void addDimension(BRep_Builder& builder, TopoDS_Compound& drawn, const gp_Pnt& p, const gp_Pnt& q) {
  addMeasurementDimension(builder, drawn, p, q);
}

// Δx, Δy and Δz from the first point to the second as rows of their own
// right under the distance, the pair's first row, always in sight
// (mitcad#1167).
void insertDeltaRows(std::vector<Inspection::Value>& values, const gp_Pnt& p, const gp_Pnt& q,
                     const LengthFormat& unit) {
  const std::vector<Inspection::Value> deltas{valueRow(QObject::tr("Δx"), lengthInUnit(q.X() - p.X(), unit)),
                                              valueRow(QObject::tr("Δy"), lengthInUnit(q.Y() - p.Y(), unit)),
                                              valueRow(QObject::tr("Δz"), lengthInUnit(q.Z() - p.Z(), unit))};
  values.insert(values.empty() ? values.end() : values.begin() + 1, deltas.begin(), deltas.end());
}

// What the measure query says of one selection as the rows of its group in
// the panel (mitcad#1010): Diameter, Radius, a toroidal face's Inner
// diameter, Outer diameter and Tube radius (mitcad#3101), Area, Length,
// Volume, Position, the axis through its point and its direction, as they apply;
// a circle without an axis its centre.
std::vector<Inspection::Value> measuredValues(const QJsonObject& item, const LengthFormat& unit) {
  std::vector<Inspection::Value> values;
  const QJsonObject circle = item.value(QStringLiteral("circle")).toObject();
  const bool round = circle.value(QStringLiteral("radius")).isDouble();
  if (round) {
    const double radius = circle.value(QStringLiteral("radius")).toDouble();
    values.push_back(valueRow(QObject::tr("Diameter"), lengthInUnit(2.0 * radius, unit)));
    values.push_back(valueRow(QObject::tr("Radius"), lengthInUnit(radius, unit)));
  }
  // A toroidal face's supporting ring (mitcad#3101): its inner diameter
  // where it has an opening, its outer one and its tube's radius.
  const QJsonObject torus = item.value(QStringLiteral("torus")).toObject();
  if (torus.value(QStringLiteral("inner_diameter")).isDouble()) {
    values.push_back(valueRow(QObject::tr("Inner diameter"),
                              lengthInUnit(torus.value(QStringLiteral("inner_diameter")).toDouble(), unit)));
  }
  if (torus.value(QStringLiteral("outer_diameter")).isDouble()) {
    values.push_back(valueRow(QObject::tr("Outer diameter"),
                              lengthInUnit(torus.value(QStringLiteral("outer_diameter")).toDouble(), unit)));
  }
  if (torus.value(QStringLiteral("tube_radius")).isDouble()) {
    values.push_back(valueRow(QObject::tr("Tube radius"),
                              lengthInUnit(torus.value(QStringLiteral("tube_radius")).toDouble(), unit)));
  }
  const auto add = [&](const char* key, const QString& name, QString (*shown)(double, const LengthFormat&)) {
    if (item.value(QLatin1String(key)).isDouble()) {
      values.push_back(valueRow(name, shown(item.value(QLatin1String(key)).toDouble(), unit)));
    }
  };
  add("area", QObject::tr("Area"), &areaInUnit);
  add("length", QObject::tr("Length"), &lengthInUnit);
  add("volume", QObject::tr("Volume"), &volumeInUnit);
  if (item.contains(QStringLiteral("point"))) {
    values.push_back(valueRow(QObject::tr("Position"), xyzIn(item.value(QStringLiteral("point")), unit)));
  }
  const QJsonObject axis = item.value(QStringLiteral("axis")).toObject();
  if (!axis.isEmpty()) {
    values.push_back(valueRow(QObject::tr("Axis through"), xyzIn(axis.value(QStringLiteral("origin")), unit)));
    values.push_back(valueRow(QObject::tr("Axis direction"), xyz(axis.value(QStringLiteral("direction")))));
  } else if (round) {
    values.push_back(valueRow(QObject::tr("Center"), xyzIn(circle.value(QStringLiteral("center")), unit)));
  }
  return values;
}

// A pick's kind in the words of its group's title (mitcad#1010): a face's
// or an edge's geometry ("cylindrical face", "straight edge", "sketch
// arc"), else the kind of the pick ("vertex", "body", "plane").
QString pickKind(const SelectionItem& item, const CommandContext& context) {
  const QString kind = SelectionItem::kindText(item.kind);
  if (item.kind != SelectKind::Face && item.kind != SelectKind::Edge && item.kind != SelectKind::SketchCurve) {
    return kind;
  }
  TopoDS_Shape shape;
  try {
    shape = context.itemShape(item);
  } catch (const std::exception&) {
    return kind;
  }
  if (shape.IsNull()) {
    return kind;
  }
  if (item.kind == SelectKind::Face) {
    TopExp_Explorer faces(shape, TopAbs_FACE);
    if (!faces.More()) {
      return kind;
    }
    switch (BRepAdaptor_Surface(TopoDS::Face(faces.Current())).GetType()) {
    case GeomAbs_Plane:
      return QObject::tr("planar face");
    case GeomAbs_Cylinder:
      return QObject::tr("cylindrical face");
    case GeomAbs_Cone:
      return QObject::tr("conical face");
    case GeomAbs_Sphere:
      return QObject::tr("spherical face");
    case GeomAbs_Torus:
      return QObject::tr("toroidal face");
    default:
      // A flat spline face (a sheet body's wall) is planar, as its pick
      // says (mitcad#1537, mitcad#1554).
      return geometry::face_plane(TopoDS::Face(faces.Current())) ? QObject::tr("planar face") : kind;
    }
  }
  TopExp_Explorer edges(shape, TopAbs_EDGE);
  if (!edges.More()) {
    return kind;
  }
  const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
  const bool sketch = item.kind == SelectKind::SketchCurve;
  switch (curve.GetType()) {
  case GeomAbs_Line:
    return sketch ? QObject::tr("sketch line") : QObject::tr("straight edge");
  case GeomAbs_Circle:
    if (sketch) {
      return curve.IsClosed() ? QObject::tr("sketch circle") : QObject::tr("sketch arc");
    }
    return QObject::tr("circular edge");
  case GeomAbs_Ellipse:
    return sketch ? QObject::tr("sketch ellipse") : QObject::tr("elliptical edge");
  default:
    // A straight spline edge (a sheet body's edge) is straight, as its
    // pick says (mitcad#1537).
    if (!sketch && geometry::is_straight(TopoDS::Edge(edges.Current()))) {
      return QObject::tr("straight edge");
    }
    return kind;
  }
}

// A pick's group in the panel's rows: "Selection 1: cylindrical face"
// (with the Bodies filter "Body 1: body", as its input is named).
Inspection::Group pickGroup(int number, bool bodies, const SelectionItem& item, const CommandContext& context,
                            std::vector<Inspection::Value> values) {
  Inspection::Group group;
  group.title = (bodies ? QObject::tr("Body %1: %2") : QObject::tr("Selection %1: %2"))
                    .arg(number)
                    .arg(pickKind(item, context));
  group.values = std::move(values);
  return group;
}

// The main value of a measurement for its history row (mitcad#1010): of
// two picks the main pair value (the distance), of one its volume,
// diameter, length, area or position, the first it has.
QString mainValue(const Inspection& result) {
  for (const Inspection::Value& value : result.values) {
    if (value.main) {
      return value.value;
    }
  }
  if (result.groups.empty()) {
    return QString();
  }
  const std::vector<Inspection::Value>& values = result.groups.front().values;
  for (const QString& name : {QObject::tr("Volume"), QObject::tr("Diameter"), QObject::tr("Length"),
                              QObject::tr("Area"), QObject::tr("Position")}) {
    for (const Inspection::Value& value : values) {
      if (value.name == name) {
        return value.value;
      }
    }
  }
  return values.empty() ? QString() : values.front().value;
}

// The picks' kinds for a history row: "Face ↔ Edge".
QString pickedKinds(const SelectionItem& first, const SelectionItem* second) {
  const auto kind = [](const SelectionItem& item) {
    QString text = SelectionItem::kindText(item.kind);
    if (!text.isEmpty()) {
      text[0] = text[0].toUpper();
    }
    return text;
  };
  QString text = kind(first);
  if (second != nullptr) {
    text += QStringLiteral(" ↔ ") + kind(*second);
  }
  return text;
}

// The axis of a measured item drawn as a line through its point while the
// panel is open (mitcad#647): a round face's line runs its length along
// the axis (a whole cylinder's, from its area) and a radius beyond each
// end, a circle's twice its radius each way, a cone's (no radius) the
// square root of its area each way, a construction axis 25 mm each way.
TopoDS_Shape axisLine(const QJsonObject& item) {
  const QJsonObject axis = item.value(QStringLiteral("axis")).toObject();
  if (axis.isEmpty()) {
    return TopoDS_Shape();
  }
  const gp_Pnt origin = pointOf(axis.value(QStringLiteral("origin")));
  const gp_Vec direction = vectorOf(axis.value(QStringLiteral("direction")));
  if (direction.Magnitude() < 1e-9) {
    return TopoDS_Shape();
  }
  const double radius = item.value(QStringLiteral("circle")).toObject().value(QStringLiteral("radius")).toDouble();
  const double area = item.value(QStringLiteral("area")).toDouble();
  double half = 25.0;
  if (radius > 0.0 && area > 0.0) {
    const double circumference = 4.0 * std::asin(1.0) * radius;
    half = area / circumference / 2.0 + radius;
  } else if (radius > 0.0) {
    half = 2.0 * radius;
  } else if (area > 0.0) {
    half = std::sqrt(area);
  }
  const gp_Vec along = direction.Normalized() * half;
  // Null where the query's numbers give no finite line (mitcad#2989).
  return measurementSegment(origin.Translated(-along), origin.Translated(along));
}

// A pick in the words of Measure's history (mitcad#648): "Face of Body1",
// a body's name, "Sketch curve of Sketch1", a construction feature's name,
// or an origin datum ("Plane XY").
QString pickedName(const SelectionItem& item, const CommandContext& context) {
  QString kind = SelectionItem::kindText(item.kind);
  if (!kind.isEmpty()) {
    kind[0] = kind[0].toUpper();
  }
  try {
    switch (item.kind) {
    case SelectKind::Body:
      return context.bodyName(item.owner);
    case SelectKind::Face:
    case SelectKind::Edge:
    case SelectKind::Vertex:
      return QObject::tr("%1 of %2").arg(kind, context.bodyName(item.owner));
    case SelectKind::SketchCurve:
    case SelectKind::SketchPoint:
      return QObject::tr("%1 of %2").arg(kind, context.featureName(item.owner));
    case SelectKind::Plane:
    case SelectKind::Axis:
    case SelectKind::Point: {
      if (item.owner == QStringLiteral("origin")) {
        return QObject::tr("Origin");
      }
      const QString name = context.featureName(item.owner);
      // An origin plane by the name Preferences gives it (mitcad#3284).
      return name != item.owner
                 ? name
                 : originPlaneLabel(item.owner, QStringLiteral("%1 %2").arg(kind, item.owner.toUpper()));
    }
    default:
      break;
    }
  } catch (const std::exception&) {
    // The kind alone: the model could not name it.
  }
  return kind;
}

// The picks of a measurement for the history: "Face of Body1 ↔ Edge of
// Body2".
QString pickedNames(const SelectionItem& first, const SelectionItem* second, const CommandContext& context) {
  QString text = pickedName(first, context);
  if (second != nullptr) {
    text += QStringLiteral(" ↔ ") + pickedName(*second, context);
  }
  return text;
}

// The main values of a measure query's answer for the history
// (mitcad#648): a single pick's volume, area, length or position; a circle's
// radius and diameter; between two picks the main distance (a plane gap's
// Distance, else the Minimum distance, mitcad#1979), a plane gap's distinct
// minimum, the angle and the axis and centre distances.
QStringList recordValues(const QJsonObject& answer, const LengthFormat& unit) {
  QStringList values;
  const bool pair = answer.contains(QStringLiteral("b"));
  const auto millimetres = [&unit](const QString& label, double value) {
    return QStringLiteral("%1 %2").arg(label, lengthInUnit(value, unit));
  };
  for (const QString& key : {QStringLiteral("a"), QStringLiteral("b")}) {
    const QJsonObject item = answer.value(key).toObject();
    if (item.isEmpty()) {
      continue;
    }
    if (!pair) {
      if (item.value(QStringLiteral("volume")).isDouble()) {
        values << QStringLiteral("%1 %2")
                      .arg(QObject::tr("Volume"), volumeInUnit(item.value(QStringLiteral("volume")).toDouble(), unit));
      }
      if (item.value(QStringLiteral("area")).isDouble()) {
        values << QStringLiteral("%1 %2")
                      .arg(QObject::tr("Area"), areaInUnit(item.value(QStringLiteral("area")).toDouble(), unit));
      }
      if (item.value(QStringLiteral("length")).isDouble()) {
        values << millimetres(QObject::tr("Length"), item.value(QStringLiteral("length")).toDouble());
      }
      if (item.contains(QStringLiteral("point"))) {
        values << QStringLiteral("%1 %2").arg(QObject::tr("Position"),
                                              xyzIn(item.value(QStringLiteral("point")), unit));
      }
    }
    const QJsonObject circle = item.value(QStringLiteral("circle")).toObject();
    if (circle.value(QStringLiteral("radius")).isDouble()) {
      const double radius = circle.value(QStringLiteral("radius")).toDouble();
      values << millimetres(QObject::tr("Radius"), radius) << millimetres(QObject::tr("Diameter"), 2.0 * radius);
    }
  }
  const QJsonObject between = answer.value(QStringLiteral("between")).toObject();
  const bool planeGap = between.value(QStringLiteral("main")).toString() == QStringLiteral("offset");
  const double distance = between.value(planeGap ? QStringLiteral("offset") : QStringLiteral("distance")).toDouble();
  if (between.value(QStringLiteral("distance")).isDouble()) {
    values << millimetres(planeGap ? QObject::tr("Distance") : QObject::tr("Minimum distance"), distance);
    const double minimum = between.value(QStringLiteral("distance")).toDouble();
    if (planeGap && std::abs(minimum - distance) > 1e-6) {
      values << millimetres(QObject::tr("Minimum distance"), minimum);
    }
  }
  if (between.value(QStringLiteral("angle")).isDouble()) {
    values << QStringLiteral("%1 %2°")
                  .arg(QObject::tr("Angle"), degrees(between.value(QStringLiteral("angle")).toDouble()));
  }
  const std::pair<const char*, QString> distances[] = {
      {"axis_distance", QObject::tr("Axis distance")},
      {"center_distance", QObject::tr("Center distance")}};
  for (const auto& [key, label] : distances) {
    if (between.value(QLatin1String(key)).isDouble()) {
      values << millimetres(label, between.value(QLatin1String(key)).toDouble());
    }
  }
  return values;
}

// A pick as the measure query takes it, with the occurrence that places it
// (mitcad#646), so that the model measures it where the view shows it.
QJsonValue measureRef(const SelectionItem& item) {
  QJsonObject ref;
  if (item.kind == SelectKind::Plane || item.kind == SelectKind::Axis || item.kind == SelectKind::Point) {
    ref = QJsonObject{{QStringLiteral("datum"), item.owner}};
  } else {
    const QJsonValue reference = item.reference();
    if (!reference.isObject()) {
      return reference;
    }
    ref = reference.toObject();
  }
  if (!item.occurrence.isEmpty()) {
    ref.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  return ref;
}

bool isSketchItem(const SelectionItem& item) {
  return item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint;
}

QString pointText(const gp_Pnt& p) { return QStringLiteral("(%1, %2, %3)").arg(n(p.X()), n(p.Y()), n(p.Z())); }
// A point as Measure shows it, in the design's unit (mitcad#1165).
QString pointTextIn(const gp_Pnt& p, const LengthFormat& unit) {
  return QStringLiteral("(%1, %2, %3)")
      .arg(coordinateInUnit(p.X(), unit), coordinateInUnit(p.Y(), unit), coordinateInUnit(p.Z(), unit));
}

// The single straight edge of a shape, if it is one.
std::optional<gp_Dir> lineDirection(const TopoDS_Shape& shape) {
  TopExp_Explorer edges(shape, TopAbs_EDGE);
  if (!edges.More()) {
    return std::nullopt;
  }
  const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
  edges.Next();
  if (edges.More() || curve.GetType() != GeomAbs_Line) {
    return std::nullopt;
  }
  return curve.Line().Direction();
}

// Measure with sketch geometry (P9): the model measures bodies and datums;
// sketch curves and points (in sketch mode, or shown sketches) are measured
// here on the shapes the view shows.
QString describeShape(const SelectionItem& item, const TopoDS_Shape& shape, QStringList& log,
                      const LengthFormat& unit) {
  QStringList lines;
  lines << QStringLiteral("<b>%1</b>").arg(SelectionItem::kindText(item.kind));
  if (shape.ShapeType() == TopAbs_VERTEX) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(shape));
    lines << QObject::tr("Position: %1").arg(pointTextIn(p, unit));
    log << QStringLiteral("point %1").arg(pointText(p));
    return lines.join(QStringLiteral("<br>"));
  }
  GProp_GProps props;
  BRepGProp::LinearProperties(shape, props);
  lines << QObject::tr("Length: %1").arg(lengthInUnit(props.Mass(), unit));
  log << QStringLiteral("length %1").arg(n(props.Mass()));
  TopExp_Explorer edges(shape, TopAbs_EDGE);
  if (edges.More()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
    if (curve.GetType() == GeomAbs_Circle) {
      const gp_Circ circle = curve.Circle();
      describeCircle(circle.Radius(), pointTextIn(circle.Location(), unit), lines, log, unit);
    }
  }
  return lines.join(QStringLiteral("<br>"));
}

// A sketch curve's or point's rows in the panel (mitcad#1010), in the
// order of a model pick's: Diameter, Radius, Length, Position, a circle's
// centre.
std::vector<Inspection::Value> shapeValues(const TopoDS_Shape& shape, const LengthFormat& unit) {
  std::vector<Inspection::Value> values;
  if (shape.ShapeType() == TopAbs_VERTEX) {
    values.push_back(valueRow(QObject::tr("Position"), pointTextIn(BRep_Tool::Pnt(TopoDS::Vertex(shape)), unit)));
    return values;
  }
  QString centre;
  TopExp_Explorer edges(shape, TopAbs_EDGE);
  if (edges.More()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
    if (curve.GetType() == GeomAbs_Circle) {
      const gp_Circ circle = curve.Circle();
      values.push_back(valueRow(QObject::tr("Diameter"), lengthInUnit(2.0 * circle.Radius(), unit)));
      values.push_back(valueRow(QObject::tr("Radius"), lengthInUnit(circle.Radius(), unit)));
      centre = pointTextIn(circle.Location(), unit);
    }
  }
  GProp_GProps props;
  BRepGProp::LinearProperties(shape, props);
  values.push_back(valueRow(QObject::tr("Length"), lengthInUnit(props.Mass(), unit)));
  if (!centre.isEmpty()) {
    values.push_back(valueRow(QObject::tr("Center"), centre));
  }
  return values;
}

Inspection measureShapes(const SelectionItem& first, const SelectionItem* second, const CommandContext& context) {
  Inspection result;
  QStringList log;
  QStringList parts;
  const TopoDS_Shape a = context.itemShape(first);
  const TopoDS_Shape b = second != nullptr ? context.itemShape(*second) : TopoDS_Shape();
  if (a.IsNull() || (second != nullptr && b.IsNull())) {
    result.error = QObject::tr("The selection is not there any more.");
    return result;
  }
  const LengthFormat unit = context.lengthFormat();
  parts << describeShape(first, a, log, unit);
  // The panel's rows (mitcad#1010): the pair's values, then each pick's.
  result.groups.push_back(pickGroup(1, false, first, context, shapeValues(a, unit)));
  if (second != nullptr) {
    parts << describeShape(*second, b, log, unit);
    result.groups.push_back(pickGroup(2, false, *second, context, shapeValues(b, unit)));
    QStringList lines;
    BRepExtrema_DistShapeShape distance(a, b);
    if (distance.IsDone() && distance.NbSolution() > 0) {
      // The closest distance, named so (mitcad#1979), drawn as a dimension
      // line with its end marks; hovering its row paints it.
      lines << QObject::tr("<b>Minimum distance: %1</b>").arg(lengthInUnit(distance.Value(), unit));
      log << QStringLiteral("distance %1").arg(n(distance.Value()));
      const gp_Pnt p = distance.PointOnShape1(1);
      const gp_Pnt q = distance.PointOnShape2(1);
      TopoDS_Compound drawn;
      BRep_Builder builder;
      builder.MakeCompound(drawn);
      addDimension(builder, drawn, p, q);
      result.shape = drawn;
      result.measurementWire = true;
      lines << QObject::tr("From %1 to %2").arg(pointTextIn(p, unit), pointTextIn(q, unit));
      Inspection::Value row = valueRow(QObject::tr("Minimum distance"), lengthInUnit(distance.Value(), unit));
      row.main = true;
      row.tip = QObject::tr("From %1 to %2").arg(pointTextIn(p, unit), pointTextIn(q, unit));
      row.places = segmentPlaces(p, q);
      result.values.push_back(row);
      insertDeltaRows(result.values, p, q, unit);
    }
    const auto da = lineDirection(a);
    const auto db = lineDirection(b);
    if (da && db) {
      // The angle between the lines, 0 to 90 degrees.
      const QString angle = degrees(std::acos(std::min(1.0, std::abs(da->Dot(*db)))));
      lines << QObject::tr("<b>Angle: %1°</b>").arg(angle);
      log << QStringLiteral("angle %1 deg").arg(angle);
      result.values.push_back(valueRow(QObject::tr("Angle"), QStringLiteral("%1°").arg(angle)));
    }
    parts << lines.join(QStringLiteral("<br>"));
  }
  result.text = parts.join(QStringLiteral("<br><br>"));
  result.log = log.join(QStringLiteral(", "));
  // For the history (mitcad#648): the logged values in words; of two picks
  // their circles, the distance and the angle.
  result.record.picked = pickedNames(first, second, context);
  for (const QString& entry : log) {
    const QString key = entry.section(QLatin1Char(' '), 0, 0);
    const QString value = entry.section(QLatin1Char(' '), 1);
    if (key == QStringLiteral("angle")) {
      result.record.values << QStringLiteral("%1 %2°").arg(QObject::tr("Angle"), value.section(QLatin1Char(' '), 0, 0));
    } else if (key == QStringLiteral("point") && second == nullptr) {
      // The one pick is the point (a sketch point), in the design's unit.
      const QString position =
          a.ShapeType() == TopAbs_VERTEX ? pointTextIn(BRep_Tool::Pnt(TopoDS::Vertex(a)), unit) : value;
      result.record.values << QStringLiteral("%1 %2").arg(QObject::tr("Position"), position);
    } else if (key == QStringLiteral("distance")) {
      // The closest distance, as the panel's row names it (mitcad#1979).
      result.record.values << QStringLiteral("%1 %2").arg(QObject::tr("Minimum distance"),
                                                          lengthInUnit(value.toDouble(), unit));
    } else if (key == QStringLiteral("radius") || key == QStringLiteral("diameter") ||
               (key == QStringLiteral("length") && second == nullptr)) {
      QString label = key;
      label[0] = label[0].toUpper();
      result.record.values << QStringLiteral("%1 %2").arg(label, lengthInUnit(value.toDouble(), unit));
    }
  }
  result.record.main = mainValue(result);
  result.record.kinds = pickedKinds(first, second);
  return result;
}

// ---------------------------------------------------------------------------
// Measure

CommandDef measureCommand() {
  CommandDef def;
  def.id = QStringLiteral("inspect.measure");
  def.name = QObject::tr("Measure");
  def.icon = QStringLiteral("measure");
  def.tooltip = QObject::tr("Distances, angles, lengths, areas and positions of what is picked");
  def.shortcut = QKeySequence(Qt::Key_I);
  def.keywords = {QStringLiteral("distance"), QStringLiteral("angle"), QStringLiteral("dimension")};
  // A download or a dropped file comes in beside it (mitcad#2281).
  def.changesNoDesign = true;
  // Also during a modeling command, which waits set aside until Close
  // (mitcad#2769).
  def.opensOverCommands = true;
  // An explode view shown stays shown, and the picks are measured where
  // it shows them (mitcad#2328).
  def.keepsExplode = true;
  // Faces, edges and vertices, which Measure picks by default, or
  // whole bodies (the Selection Filter; a body would win over its faces
  // in the view, so it is a choice); datums that are shown (construction
  // features, the origin when its light bulb is on); and sketch curves and
  // points (P9), also in sketch mode, where Measure starts without leaving
  // the sketch. With Faces, Edges and Vertices a body's face, edge or
  // vertex under the pointer comes before a shown sketch's curve or point
  // there (a sketch in the body's middle plane, mitcad#869), except the
  // curves and points of the sketch being edited; Sketch Curves and Points
  // picks only those.
  def.mode = CommandDef::Mode::Any;
  const SelectFilter kinds = SelectKind::Face | SelectKind::Edge | SelectKind::Vertex |
                             SelectKind::Plane | SelectKind::Axis | SelectKind::Point |
                             SelectKind::SketchCurve | SelectKind::SketchPoint;
  const auto bodies = [](const CommandState& s) {
    return s.choice(QStringLiteral("filter")) == QStringLiteral("bodies");
  };
  const auto sketches = [](const CommandState& s) {
    return s.choice(QStringLiteral("filter")) == QStringLiteral("sketch");
  };
  const auto geometry = [bodies, sketches](const CommandState& s) { return !bodies(s) && !sketches(s); };
  const SelectFilter sketchKinds = SelectKind::SketchCurve | SelectKind::SketchPoint;
  def.inputs = {
      choiceInput(QStringLiteral("filter"), QObject::tr("Selection Filter"),
                  {{QStringLiteral("geometry"), QStringLiteral("Faces, Edges and Vertices")},
                   {QStringLiteral("bodies"), QStringLiteral("Bodies")},
                   {QStringLiteral("sketch"), QStringLiteral("Sketch Curves and Points")}},
                  QStringLiteral("geometry")),
      selectionInput(QStringLiteral("a"), QObject::tr("Selection 1"), kinds, 1, 1)
          .withVisible(geometry)
          .withSketchesBehind(),
      // After an item selected before the command, the next click is the
      // second (mitcad#3168).
      selectionInput(QStringLiteral("b"), QObject::tr("Selection 2"), kinds, 0, 1)
          .withVisible(geometry)
          .withSketchesBehind()
          .withActiveAfterPreselection(),
      selectionInput(QStringLiteral("body_a"), QObject::tr("Body 1"), SelectKind::Body, 1, 1).withVisible(bodies),
      selectionInput(QStringLiteral("body_b"), QObject::tr("Body 2"), SelectKind::Body, 0, 1)
          .withVisible(bodies)
          .withActiveAfterPreselection(),
      selectionInput(QStringLiteral("sketch_a"), QObject::tr("Selection 1"), sketchKinds, 1, 1).withVisible(sketches),
      selectionInput(QStringLiteral("sketch_b"), QObject::tr("Selection 2"), sketchKinds, 0, 1)
          .withVisible(sketches)
          .withActiveAfterPreselection(),
  };
  // A body selected before the command is Body 1, under Bodies; sketch
  // curves and points are also the Sketch Curves and Points filter's picks
  // (mitcad#3168).
  def.preselected = [](const Selection&, CommandState& state, const CommandContext&) {
    if (state.items(QStringLiteral("a")).isEmpty() && !state.items(QStringLiteral("body_a")).isEmpty()) {
      state.setChoice(QStringLiteral("filter"), QStringLiteral("bodies"));
    }
    const auto sketchOnly = [](const Selection& items) {
      return !items.isEmpty() && std::all_of(items.cbegin(), items.cend(), [](const SelectionItem& item) {
        return item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint;
      });
    };
    if (sketchOnly(state.items(QStringLiteral("a"))) && state.items(QStringLiteral("sketch_a")).isEmpty()) {
      state.items(QStringLiteral("sketch_a")) = state.items(QStringLiteral("a"));
      if (sketchOnly(state.items(QStringLiteral("b"))) && state.items(QStringLiteral("sketch_b")).isEmpty()) {
        state.items(QStringLiteral("sketch_b")) = state.items(QStringLiteral("b"));
      }
    }
  };
  // The filter's choices on a line of their own under its label, whole at
  // the panel's default width (mitcad#1010).
  def.inputs.front().fieldBelow = true;
  // It only shows: Close (mitcad#1010). What Keep as Dimension and the
  // Annotate menu add are undo steps of their own outside the panel.
  def.closeOnly = true;
  def.inspect = [bodies, sketches](const CommandState& state, const CommandContext& context) {
    Inspection result;
    // The inputs that hold the picks, also for the history (mitcad#648).
    const QStringList inputs = bodies(state)     ? QStringList{QStringLiteral("body_a"), QStringLiteral("body_b")}
                               : sketches(state) ? QStringList{QStringLiteral("sketch_a"), QStringLiteral("sketch_b")}
                                                 : QStringList{QStringLiteral("a"), QStringLiteral("b")};
    const Selection& first = state.items(inputs.at(0));
    const Selection& second = state.items(inputs.at(1));
    if (isSketchItem(first.first()) || (!second.isEmpty() && isSketchItem(second.first()))) {
      result = measureShapes(first.first(), second.isEmpty() ? nullptr : &second.first(), context);
      result.record.inputs = inputs;
      return result;
    }
    QJsonObject request{{QStringLiteral("query"), QStringLiteral("measure")},
                        {QStringLiteral("a"), measureRef(first.first())}};
    if (!second.isEmpty()) {
      request.insert(QStringLiteral("b"), measureRef(second.first()));
    }
    // Where an explode view shows the picks (mitcad#2328).
    if (const QJsonObject exploded = context.shownExplode(); !exploded.isEmpty()) {
      request.insert(QStringLiteral("explode"), exploded);
    }
    const QJsonObject answer = context.queryObject(request);
    QStringList log;
    QStringList parts;
    // Shown in the design's unit (mitcad#1165) and its display of lengths
    // (mitcad#3252); the log stays in mm.
    const LengthFormat unit = context.lengthFormat();
    const auto delta = [&unit](double millimetres) { return coordinateInUnit(millimetres, unit); };
    parts << describeMeasured(answer.value(QStringLiteral("a")).toObject(), log, unit);
    if (answer.contains(QStringLiteral("b"))) {
      parts << describeMeasured(answer.value(QStringLiteral("b")).toObject(), log, unit);
    }
    // Drawn over the view: the main distance as a dimension line with its
    // end marks, opaque (`drawn`); the axes of the picks (mitcad#647) and
    // the axis distance dashed beside it (`guides`), so that the two
    // distances are told apart where they lie on one line (mitcad#1979).
    TopoDS_Compound drawn;
    TopoDS_Compound guides;
    BRep_Builder builder;
    builder.MakeCompound(drawn);
    builder.MakeCompound(guides);
    int axes = 0;
    for (const QString& key : {QStringLiteral("a"), QStringLiteral("b")}) {
      const TopoDS_Shape line = axisLine(answer.value(key).toObject());
      if (!line.IsNull()) {
        builder.Add(guides, line);
        ++axes;
      }
    }
    const QJsonObject between = answer.value(QStringLiteral("between")).toObject();
    if (!between.isEmpty()) {
      QStringList lines;
      const bool planeGap = between.value(QStringLiteral("main")).toString() == QStringLiteral("offset");
      const double minimum = between.value(QStringLiteral("distance")).toDouble();
      const double distance = between.value(planeGap ? QStringLiteral("offset") : QStringLiteral("distance")).toDouble();
      // A plane gap's main value is its Distance; every other pair's is
      // the closest one, its Minimum distance (mitcad#1979), as the idle
      // card names it.
      const QString distanceName = planeGap ? QObject::tr("Distance") : QObject::tr("Minimum distance");
      lines << QStringLiteral("<b>%1: %2</b>").arg(distanceName, lengthInUnit(distance, unit));
      log << QStringLiteral("distance %1").arg(n(distance));
      // The panel's rows (mitcad#1010): the distance first, larger, the
      // points it is measured between in its tooltip, Δx, Δy and Δz as
      // rows under it (mitcad#1167).
      Inspection::Value distanceRow = valueRow(distanceName, lengthInUnit(distance, unit));
      distanceRow.main = true;
      result.values.push_back(distanceRow);
      if (planeGap && std::abs(minimum - distance) > 1e-6) {
        lines << QObject::tr("<b>Minimum distance: %1</b>").arg(lengthInUnit(minimum, unit));
        log << QStringLiteral("minimum distance %1").arg(n(minimum));
        Inspection::Value minimumRow = valueRow(QObject::tr("Minimum distance"), lengthInUnit(minimum, unit));
        minimumRow.tip = QObject::tr("From %1 to %2")
                            .arg(xyzIn(between.value(QStringLiteral("on_a")), unit),
                                 xyzIn(between.value(QStringLiteral("on_b")), unit));
        // Its own points painted while the pointer is over it (mitcad#1979).
        const QJsonArray onA = between.value(QStringLiteral("on_a")).toArray();
        const QJsonArray onB = between.value(QStringLiteral("on_b")).toArray();
        if (onA.size() == 3 && onB.size() == 3) {
          minimumRow.places = segmentPlaces(pointOf(onA), pointOf(onB));
        }
        result.values.push_back(minimumRow);
      }
      if (between.value(QStringLiteral("angle")).isDouble()) {
        const QString angle = degrees(between.value(QStringLiteral("angle")).toDouble());
        lines << QObject::tr("<b>Angle: %1°</b>").arg(angle);
        log << QStringLiteral("angle %1 deg").arg(angle);
        result.values.push_back(valueRow(QObject::tr("Angle"), QStringLiteral("%1°").arg(angle)));
      }
      // The query chooses the main dimension's points: a perpendicular
      // plane gap, including faces with no common projection (mitcad#1161).
      const QJsonArray mainPoints = between.value(QStringLiteral("main_points")).toArray();
      const QJsonArray a = mainPoints.size() == 2 ? mainPoints.at(0).toArray()
                                                : between.value(QStringLiteral("on_a")).toArray();
      const QJsonArray c = mainPoints.size() == 2 ? mainPoints.at(1).toArray()
                                                : between.value(QStringLiteral("on_b")).toArray();
      if (a.size() == 3 && c.size() == 3) {
        const gp_Pnt p = pointOf(a);
        const gp_Pnt q = pointOf(c);
        const QString deltas = QObject::tr("Δx %1, Δy %2, Δz %3 %4")
                                   .arg(delta(q.X() - p.X()), delta(q.Y() - p.Y()), delta(q.Z() - p.Z()),
                                        unit.unit.isEmpty() ? QStringLiteral("mm") : unit.unit);
        lines << deltas;
        lines << QObject::tr("From %1 to %2").arg(xyzIn(a, unit), xyzIn(c, unit));
        result.values.front().tip = QObject::tr("From %1 to %2").arg(xyzIn(a, unit), xyzIn(c, unit));
        result.values.front().places = segmentPlaces(p, q);
        insertDeltaRows(result.values, p, q, unit);
        addDimension(builder, drawn, p, q);
        result.measurementWire = true;
        if (planeGap) {
          log << QStringLiteral("plane dimension from %1 to %2").arg(xyz(a), xyz(c));
        }
      }
      // With an axis (mitcad#647): the axes' distance beside the closest
      // one (parallel, skew or meeting axes, an axis and a point or a
      // parallel plane), where it is measured, and two circles' centres.
      if (between.value(QStringLiteral("axis_distance")).isDouble()) {
        const double axisDistance = between.value(QStringLiteral("axis_distance")).toDouble();
        lines << QObject::tr("<b>Axis distance: %1</b>").arg(lengthInUnit(axisDistance, unit));
        log << QStringLiteral("axis distance %1").arg(n(axisDistance));
        Inspection::Value axisRow = valueRow(QObject::tr("Axis distance"), lengthInUnit(axisDistance, unit));
        const QJsonArray points = between.value(QStringLiteral("axis_points")).toArray();
        if (points.size() == 2) {
          lines << QObject::tr("Axis from %1 to %2").arg(xyzIn(points.at(0), unit), xyzIn(points.at(1), unit));
          axisRow.tip = QObject::tr("From %1 to %2").arg(xyzIn(points.at(0), unit), xyzIn(points.at(1), unit));
          const gp_Pnt p = pointOf(points.at(0));
          const gp_Pnt q = pointOf(points.at(1));
          axisRow.places = segmentPlaces(p, q);
          if (const TopoDS_Edge segment = measurementSegment(p, q); !segment.IsNull()) {
            builder.Add(guides, segment);
          }
        }
        result.values.push_back(axisRow);
      }
      if (between.value(QStringLiteral("center_distance")).isDouble()) {
        const double centres = between.value(QStringLiteral("center_distance")).toDouble();
        lines << QObject::tr("<b>Center distance: %1</b>").arg(lengthInUnit(centres, unit));
        log << QStringLiteral("center distance %1").arg(n(centres));
        result.values.push_back(valueRow(QObject::tr("Center distance"), lengthInUnit(centres, unit)));
      }
      parts << lines.join(QStringLiteral("<br>"));
    }
    // Each pick's rows under its kind (mitcad#1010).
    const bool pickBodies = bodies(state);
    result.groups.push_back(pickGroup(1, pickBodies, first.first(), context,
                                      measuredValues(answer.value(QStringLiteral("a")).toObject(), unit)));
    if (!second.isEmpty() && answer.contains(QStringLiteral("b"))) {
      result.groups.push_back(pickGroup(2, pickBodies, second.first(), context,
                                        measuredValues(answer.value(QStringLiteral("b")).toObject(), unit)));
    }
    if (axes > 0) {
      log << QStringLiteral("axis lines %1").arg(axes);
    }
    TopoDS_Iterator anything(drawn);
    if (anything.More()) {
      result.shape = drawn;
    }
    TopoDS_Iterator anyGuide(guides);
    if (anyGuide.More()) {
      result.guide = guides;
    }
    result.text = parts.join(QStringLiteral("<br><br>"));
    result.log = log.join(QStringLiteral(", "));
    result.record.picked = pickedNames(first.first(), second.isEmpty() ? nullptr : &second.first(), context);
    result.record.values = recordValues(answer, unit);
    result.record.inputs = inputs;
    result.record.main = mainValue(result);
    result.record.kinds = pickedKinds(first.first(), second.isEmpty() ? nullptr : &second.first());
    return result;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Interference

// The check, which takes minutes over many bodies (mitcad#2577: about 100
// bodies took 159 s): in the window as a model job on the model's worker,
// with the progress and its Cancel (CommandHost::jobQuery), as an agent's
// interference query runs (mitcad#2540); a cancel throws
// ComputationCancelled, which the panel shows as a cancelled inspection.
// An inspection of the native window runs on the worker already and asks
// the document as it is.
QJsonObject interferenceQuery(const CommandContext& context, const QJsonObject& request) {
  if (const auto* host = dynamic_cast<const CommandHost*>(&context)) {
    return const_cast<CommandHost*>(host)->jobQuery(request, QObject::tr("Checking the bodies for interference"));
  }
  return context.queryObject(request);
}

// A kept Interference check (mitcad#2664): its bodies' places in the Bodies
// selection that are not in the design at the timeline marker (a body
// deleted since the check was kept).
const QString kInterferenceBodies = QStringLiteral("bodies");

// The design's body placements, "F2.b0@O1/O4" each (mitcad#2685): the
// `instances` query's, hidden ones too.
QStringList placedBodies(const CommandContext& context) {
  QStringList placed;
  const QJsonArray instances =
      context.query({{QStringLiteral("query"), QStringLiteral("instances")}, {QStringLiteral("hidden"), true}})
          .toArray();
  for (const QJsonValue& value : instances) {
    const QJsonObject instance = value.toObject();
    QStringList path;
    for (const QJsonValue& occurrence : instance.value(QStringLiteral("path")).toArray()) {
      path << occurrence.toString();
    }
    placed << instance.value(QStringLiteral("body")).toString() + QLatin1Char('@') + path.join(QLatin1Char('/'));
  }
  return placed;
}

// A body picked at an occurrence (mitcad#2685) is gone too when that
// occurrence no longer places it (the occurrence deleted).
QList<int> goneBodies(const Selection& items, const CommandContext& context) {
  QStringList present;
  for (const QJsonValue& value : context.queryArray(QStringLiteral("bodies"))) {
    present << value.toObject().value(QStringLiteral("uid")).toString();
  }
  const bool picked =
      std::any_of(items.begin(), items.end(), [](const SelectionItem& item) { return !item.occurrence.isEmpty(); });
  const QStringList placed = picked ? placedBodies(context) : QStringList();
  QList<int> gone;
  for (int i = 0; i < items.size(); ++i) {
    const SelectionItem& item = items[i];
    if (!present.contains(item.owner) ||
        (!item.occurrence.isEmpty() && !placed.contains(item.owner + QLatin1Char('@') + item.occurrence))) {
      gone << i;
    }
  }
  return gone;
}

// What the panel says while picks of Bodies are gone (mitcad#2664), in the
// words of a feature's gone picks (CommandSession::markMissingPicks).
QString goneBodiesText(qsizetype gone) {
  return gone == 1 ? QObject::tr("A body of %1 is gone: remove it from the list").arg(QObject::tr("Bodies"))
                   : QObject::tr("Some bodies of %1 are gone: remove them from the list").arg(QObject::tr("Bodies"));
}

// The bodies as the check takes them (mitcad#2685): a body picked at an
// occurrence as {"body", "occurrence"}, that placement only, so that two
// placements of one body are checked against each other; a root body (or
// one a kept check lists by its uid alone: every placement of it) as its
// uid. Each placement once; a body listed by its uid takes in its picks.
QJsonArray interferenceBodies(const Selection& items) {
  QStringList everywhere;
  for (const SelectionItem& item : items) {
    if (item.occurrence.isEmpty() && !everywhere.contains(item.owner)) {
      everywhere << item.owner;
    }
  }
  QJsonArray bodies;
  for (const SelectionItem& item : items) {
    if (item.occurrence.isEmpty()) {
      if (!bodies.contains(item.owner)) {
        bodies.append(item.owner);
      }
      continue;
    }
    if (everywhere.contains(item.owner)) {
      continue;
    }
    const QJsonObject placed{{QStringLiteral("body"), item.owner}, {QStringLiteral("occurrence"), item.occurrence}};
    if (!bodies.contains(placed)) {
      bodies.append(placed);
    }
  }
  return bodies;
}

// A kept check's bodies as the panel's picks (mitcad#2685): a uid as the
// body, {"body", "occurrence"} as the body at that occurrence.
Selection interferenceItems(const QJsonArray& bodies) {
  Selection items;
  for (const QJsonValue& value : bodies) {
    if (value.isObject()) {
      const QJsonObject placed = value.toObject();
      SelectionItem item{SelectKind::Body, placed.value(QStringLiteral("body")).toString(), QString(), QString()};
      item.occurrence = placed.value(QStringLiteral("occurrence")).toString();
      items.append(item);
    } else {
      items.append({SelectKind::Body, value.toString(), QString(), QString()});
    }
  }
  return items;
}

// The pairs' sides as the panel's table and log name them (mitcad#2685):
// each body by its name, and where another side of that name is placed
// elsewhere (the same body in two placements, or bodies of one name in
// sibling components) with its occurrence's names in brackets, from below
// the occurrences every placed side shares ("A:1", not "Component1:1/A:1").
std::vector<std::array<QString, 2>> interferenceLabels(const QJsonArray& pairs) {
  struct Side {
    QString name;
    QStringList place;
  };
  std::vector<std::array<Side, 2>> sides;
  for (const QJsonValue& value : pairs) {
    const QJsonObject pair = value.toObject();
    const QJsonArray names = pair.value(QStringLiteral("names")).toArray();
    const QJsonArray places = pair.value(QStringLiteral("occurrence_names")).toArray();
    std::array<Side, 2> both;
    for (int i = 0; i < 2; ++i) {
      both[static_cast<std::size_t>(i)] = {names.at(i).toString(),
                                           places.at(i).toString().split(QLatin1Char('/'), Qt::SkipEmptyParts)};
    }
    sides.push_back(both);
  }
  // The leading occurrences every placed side shares.
  std::optional<QStringList> shared;
  for (const auto& both : sides) {
    for (const Side& side : both) {
      if (side.place.isEmpty()) {
        continue;
      }
      if (!shared) {
        shared = side.place;
        continue;
      }
      qsizetype n = 0;
      while (n < shared->size() && n < side.place.size() && shared->at(n) == side.place.at(n)) {
        ++n;
      }
      *shared = shared->mid(0, n);
    }
  }
  const qsizetype skip = shared ? shared->size() : 0;
  const auto ambiguous = [&sides](const Side& side) {
    return std::any_of(sides.begin(), sides.end(), [&side](const std::array<Side, 2>& both) {
      return std::any_of(both.begin(), both.end(),
                         [&side](const Side& other) { return other.name == side.name && other.place != side.place; });
    });
  };
  std::vector<std::array<QString, 2>> labels;
  for (const auto& both : sides) {
    std::array<QString, 2> pair;
    for (std::size_t i = 0; i < 2; ++i) {
      const Side& side = both[i];
      pair[i] = side.name;
      if (!side.place.isEmpty() && ambiguous(side)) {
        // At least the last occurrence: a side placed where the others share.
        const QStringList below = side.place.mid(std::min(skip, side.place.size() - 1));
        pair[i] = QStringLiteral("%1 (%2)").arg(side.name, below.join(QLatin1Char('/')));
      }
    }
    labels.push_back(pair);
  }
  return labels;
}

// A pair's side for the overlap's request (mitcad#2685): the body at the
// occurrence that places it, or its uid in the root.
QJsonValue interferencePart(const QJsonObject& pair, const QString& key, int side) {
  const QString occurrence = pair.value(QStringLiteral("occurrences")).toArray().at(side).toString();
  if (occurrence.isEmpty()) {
    return pair.value(key);
  }
  return QJsonObject{{QStringLiteral("body"), pair.value(key)}, {QStringLiteral("occurrence"), occurrence}};
}

// The panel's bodies as a kept check's definition (each placement once,
// interferenceBodies; none: every body), or what is wrong.
Built interferenceDefinition(const CommandState& state, const CommandContext& context) {
  const Selection& items = state.items(kInterferenceBodies);
  const QList<int> gone = goneBodies(items, context);
  if (!gone.isEmpty()) {
    return Built::failure(goneBodiesText(gone.size()), kInterferenceBodies);
  }
  const QJsonArray bodies = interferenceBodies(items);
  QJsonObject definition{{QStringLiteral("type"), QStringLiteral("interference")}};
  if (!bodies.isEmpty()) {
    definition.insert(QStringLiteral("bodies"), bodies);
  }
  return Built::of(definition);
}

CommandDef interferenceCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("inspect.interference");
  def.name = QObject::tr("Interference");
  def.icon = QStringLiteral("interference");
  def.tooltip = QObject::tr("Where bodies overlap, and by how much; OK keeps the check to run again");
  def.keywords = {QStringLiteral("clash"), QStringLiteral("overlap"), QStringLiteral("collision")};
  def.changesNoDesign = true; // mitcad#2281
  // OK keeps the check in the Analysis folder, not drawn; opened from
  // there it runs again on its bodies (mitcad#2664).
  def.keepsAnalysis = true;
  def.inputs = {
      selectionInput(kInterferenceBodies, QObject::tr("Bodies"), SelectKind::Body, 0, 0)
          .withTooltip(QObject::tr("The bodies to check; none: all"))
          // A kept check's gone bodies stay marked in the list until they
          // are removed (mitcad#2664).
          .withOnChange([](CommandState& state, const CommandContext& context) {
            state.setMissingItems(kInterferenceBodies, goneBodies(state.items(kInterferenceBodies), context));
          }),
  };
  // Two bodies, or one body placed twice (mitcad#2685: its placements can
  // overlap each other).
  def.enabled = [&context] {
    const qsizetype bodies = context.queryArray(QStringLiteral("bodies")).size();
    return bodies > 1 || (bodies == 1 && placedBodies(context).size() > 1);
  };
  def.build = [](const CommandState& state, const CommandContext& context) {
    return interferenceDefinition(state, context);
  };
  // A kept check opened from the Analysis folder: its bodies, those gone
  // since marked (CommandState::missingItems), or none for every body.
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    const Selection items = interferenceItems(analysis.value(QStringLiteral("bodies")).toArray());
    state.setItems(kInterferenceBodies, items);
    const QList<int> gone = goneBodies(items, context);
    state.setMissingItems(kInterferenceBodies, gone);
    if (!gone.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Interference Bodies: %1 of %2 pick(s) gone").arg(gone.size()).arg(items.size());
    }
  };
  def.inspect = [](const CommandState& state, const CommandContext& model) {
    Inspection result;
    QJsonObject request{{QStringLiteral("query"), QStringLiteral("interference")}};
    const Selection& bodies = state.items(kInterferenceBodies);
    // A kept check's body that is gone (mitcad#2664): said, not checked.
    if (const QList<int> gone = goneBodies(bodies, model); !gone.isEmpty()) {
      result.error = goneBodiesText(gone.size());
      return result;
    }
    if (!bodies.isEmpty()) {
      request.insert(QStringLiteral("bodies"), interferenceBodies(bodies));
    }
    const QJsonObject answer = interferenceQuery(model, request);
    const QJsonArray pairs = answer.value(QStringLiteral("pairs")).toArray();
    TopoDS_Compound overlaps;
    BRep_Builder builder;
    builder.MakeCompound(overlaps);
    QStringList rows;
    QStringList log;
    const std::vector<std::array<QString, 2>> labels = interferenceLabels(pairs);
    for (qsizetype i = 0; i < pairs.size(); ++i) {
      const QJsonObject pair = pairs.at(i).toObject();
      const std::array<QString, 2>& names = labels[static_cast<std::size_t>(i)];
      const double cubicMillimetres = pair.value(QStringLiteral("volume")).toDouble();
      const QString volume = n(cubicMillimetres);
      // Shown in the design's length unit (mitcad#3391); the log stays in
      // mm³, a mm design's row as it was.
      const QString unit = model.lengthUnit();
      const QString shownVolume = lengthUnitSize(unit) == 1.0 ? volume + QStringLiteral(" mm³")
                                                              : volumeInUnit(cubicMillimetres, unit);
      rows << QStringLiteral("<tr><td>%1</td><td>%2</td><td align='right'>%3</td></tr>")
                  .arg(names[0].toHtmlEscaped(), names[1].toHtmlEscaped(), shownVolume);
      log << QStringLiteral("%1 x %2: %3").arg(names[0], names[1], volume);
      // Where the two placements meet in the design (mitcad#2685).
      const TopoDS_Shape overlap = model.analysisShape({{QStringLiteral("shape"), QStringLiteral("interference")},
                                                        {QStringLiteral("a"), interferencePart(pair, QStringLiteral("a"), 0)},
                                                        {QStringLiteral("b"), interferencePart(pair, QStringLiteral("b"), 1)}});
      if (!overlap.IsNull()) {
        builder.Add(overlaps, overlap);
      }
    }
    if (pairs.isEmpty()) {
      result.text = QObject::tr("No interference between %1 bodies.").arg(answer.value(QStringLiteral("bodies")).toInt());
      result.log = QStringLiteral("none");
    } else {
      result.text = QObject::tr("%n interference(s):", nullptr, static_cast<int>(pairs.size())) +
                    QStringLiteral("<table width='100%'>%1</table>").arg(rows.join(QString()));
      result.log = log.join(QStringLiteral("; "));
      result.shape = overlaps;
      result.red = true;
    }
    return result;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Section Analysis

// A pick that has an axis the section's plane contains and turns about
// (mitcad#1769): a cylindrical, conical or toroidal face, a circular edge
// or arc.
bool ownsSectionAxis(const SelectionItem& item) {
  switch (item.kind) {
  case SelectKind::Face:
    return item.geometry == QStringLiteral("cylinder") || item.geometry == QStringLiteral("cone") ||
           item.geometry == QStringLiteral("torus");
  case SelectKind::Edge:
    return isCircular(item);
  default:
    return false;
  }
}

// What Section Analysis' plane input takes (mitcad#1769): a plane or a
// planar face; a face round about an axis or a circular edge (the plane
// through its axis); a straight edge (the plane through its middle,
// normal to it).
bool placesSectionPlane(const SelectionItem& item) {
  return isPlanar(item) || ownsSectionAxis(item) || (item.kind == SelectKind::Edge && isLine(item));
}

// The model's `section_plane` answer for the panel's plane and axis: moved
// by `offset`, flipped with `flip`, and turned by the panel's Angle about
// its Axis when `turned` (mitcad#823); none when it cannot be found.
std::optional<QJsonObject> sectionQuery(const CommandState& state, const CommandContext& context, double offset,
                                        bool flip, bool turned) {
  const Selection& plane = state.items(QStringLiteral("plane"));
  if (plane.isEmpty() || !std::isfinite(offset)) {
    return std::nullopt;
  }
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("section_plane")},
                      {QStringLiteral("plane"), plane.first().reference()},
                      {QStringLiteral("occurrence"), plane.first().occurrence},
                      {QStringLiteral("offset"), offset},
                      {QStringLiteral("flip"), flip}};
  const Selection& axis = state.items(QStringLiteral("axis"));
  if (!axis.isEmpty()) {
    request.insert(QStringLiteral("axis"), axis.first().reference());
    request.insert(QStringLiteral("axis_occurrence"), axis.first().occurrence);
  }
  if (turned) {
    const double angle = state.value(QStringLiteral("angle"));
    if (!std::isfinite(angle)) {
      return std::nullopt;
    }
    request.insert(QStringLiteral("angle"), angle);
  }
  try {
    return context.queryObject(request);
  } catch (const std::exception&) {
    return std::nullopt;
  }
}

// What the panel says instead of the zero totals when the plane cuts none
// of the bodies shown (mitcad#824), from the `section` query's counts of the
// bodies the clip cuts, keeps whole and removes whole; empty when it cuts
// one, or when the section has an area or an outline after all (a plane on
// a face of a body behind it).
QString sectionMissWarning(const QJsonObject& answer) {
  const int cut = answer.value(QStringLiteral("cut")).toInt();
  const int kept = answer.value(QStringLiteral("kept")).toInt();
  const int removed = answer.value(QStringLiteral("removed")).toInt();
  if (cut > 0 || kept + removed == 0 || answer.value(QStringLiteral("area")).toDouble() > 0.0 ||
      answer.value(QStringLiteral("length")).toDouble() > 0.0) {
    return QString();
  }
  if (kept == 0) {
    return QObject::tr("The plane is beyond the bodies: it cuts them all away. Change Distance or turn on Flip.");
  }
  if (removed == 0) {
    return QObject::tr("The plane is beyond the bodies: it cuts nothing.");
  }
  return QObject::tr("The plane passes between the bodies: it cuts none of them.");
}

// Preview and saved analyses resolve the same occurrence-aware plane in
// the model. The displayed item is in design coordinates, while a datum
// query or a body's underlying shape is in its component's coordinates.
std::optional<std::pair<gp_Pnt, gp_Dir>> sectionPlane(const CommandState& state, const CommandContext& context,
                                                    bool basePlane = false) {
  // The base plane (the arrow's) is the turned plane before Distance and
  // Flip: Distance moves along the normal of the plane shown.
  const double offset = basePlane ? 0.0 : state.value(QStringLiteral("offset"));
  const auto resolved =
      sectionQuery(state, context, offset, !basePlane && state.checked(QStringLiteral("flip")), true);
  if (!resolved) {
    return std::nullopt;
  }
  return std::make_pair(pointOf(resolved->value(QStringLiteral("origin"))),
                        gp_Dir(vectorOf(resolved->value(QStringLiteral("normal")))));
}

// The Angle's ring (mitcad#823): about the axis at its point nearest the
// picked plane's centre, its 0 along the picked plane's normal across the
// axis, so that the knob follows the turned normal.
std::optional<Manipulator> sectionRing(const CommandState& state, const CommandContext& context) {
  const Selection& plane = state.items(QStringLiteral("plane"));
  // About the Axis, else about the picked face's or circle's own axis
  // (mitcad#1769), which the model's answer gives too.
  if (plane.isEmpty() || (state.items(QStringLiteral("axis")).isEmpty() && !ownsSectionAxis(plane.first()))) {
    return std::nullopt;
  }
  const auto picked = sectionQuery(state, context, 0.0, false, false);
  const auto center = centerOf(plane, context);
  if (!picked || !center) {
    return std::nullopt;
  }
  const QJsonObject axis = picked->value(QStringLiteral("axis")).toObject();
  if (axis.isEmpty()) {
    return std::nullopt;
  }
  const gp_Pnt through = pointOf(axis.value(QStringLiteral("origin")));
  const gp_Vec along = gp_Vec(gp_Dir(vectorOf(axis.value(QStringLiteral("direction")))));
  gp_Pnt origin = through;
  origin.Translate(along * gp_Vec(through, *center).Dot(along));
  Manipulator handle = ring(origin, gp_Dir(along));
  gp_Vec normal = vectorOf(picked->value(QStringLiteral("normal")));
  normal -= along * normal.Dot(along);
  if (normal.Magnitude() > 1e-9) {
    handle.reference = gp_Dir(normal);
  }
  return handle;
}

CommandDef sectionCommand() {
  CommandDef def;
  def.id = QStringLiteral("inspect.section");
  def.name = QObject::tr("Section Analysis");
  def.shortLabel = QCoreApplication::translate("RibbonLabel", "Section"); // under its button (mitcad#1936)
  def.icon = QStringLiteral("section-analysis");
  def.tooltip = QObject::tr("Shows the bodies cut at a plane, with the cut's area");
  def.keywords = {QStringLiteral("cut"), QStringLiteral("clip"), QStringLiteral("cross section")};
  def.keepsSection = true;
  def.changesNoDesign = true; // mitcad#2281
  def.inputs = {
      // A face round about an axis, a circular or a straight edge places
      // the plane too (mitcad#1769).
      selectionInput(QStringLiteral("plane"), QObject::tr("Faces/Plane"), kPlaneKinds | SelectKind::Edge, 1, 1)
          .withAccepts(placesSectionPlane)
          .withTooltip(QObject::tr("A plane or planar face; through the axis of a round face or circular edge; across a straight edge")),
      valueInput(QStringLiteral("offset"), QObject::tr("Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withManipulator([](const CommandState& state, const CommandContext& context) -> std::optional<Manipulator> {
            const Selection& plane = state.items(QStringLiteral("plane"));
            if (plane.isEmpty()) {
              return std::nullopt;
            }
            const auto frame = sectionPlane(state, context, true);
            const auto center = centerOf(plane, context);
            if (!frame || !center) {
              return std::nullopt;
            }
            gp_Pnt origin = *center;
            origin.Translate(-gp_Vec(frame->second) * gp_Vec(frame->first, origin).Dot(gp_Vec(frame->second)));
            return arrow(origin, frame->second);
          }),
      // A slanted cut (mitcad#823): the plane turned by Angle about Axis.
      selectionInput(QStringLiteral("axis"), QObject::tr("Axis"), kAxisKinds, 0, 1)
          .withAccepts(isAxial)
          .withTooltip(QObject::tr("An axis to turn the plane about")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withManipulator(sectionRing),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withTooltip(QObject::tr("Cut away the other side")),
  };
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    Inspection result;
    const auto plane = sectionPlane(state, context);
    if (!plane) {
      const double angle = state.value(QStringLiteral("angle"));
      const Selection& picked = state.items(QStringLiteral("plane"));
      const bool ownAxis = !picked.isEmpty() && ownsSectionAxis(picked.first());
      result.error =
          state.items(QStringLiteral("axis")).isEmpty() && !ownAxis && std::isfinite(angle) && angle != 0.0
              ? QObject::tr("Select an axis for the angle.")
              : QObject::tr("The plane cannot be found.");
      return result;
    }
    const QJsonObject fixed{{QStringLiteral("origin"), QJsonArray{plane->first.X(), plane->first.Y(), plane->first.Z()}},
                            {QStringLiteral("normal"),
                             QJsonArray{plane->second.X(), plane->second.Y(), plane->second.Z()}}};
    // The view shows the bodies cut at the plane with the cut faces as caps
    // (MainWindow::showSectionCaps, U5); the panel's totals of all bodies
    // are measured after the view has its cut bodies, off the UI thread
    // (mitcad#438: seconds on a large design).
    result.text = QObject::tr("Section area: …<br>Outline length: …");
    result.log = QStringLiteral("measuring");
    result.section = fixed;
    result.laterQuery = {{QStringLiteral("query"), QStringLiteral("section")},
                         {QStringLiteral("plane"), fixed},
                         {QStringLiteral("world"), true}};
    // The totals in the design's length unit (mitcad#3449); the log in mm.
    const QString unit = context.lengthUnit();
    result.measured = [unit](const QJsonObject& answer, Inspection& shown) {
      const double area = answer.value(QStringLiteral("area")).toDouble();
      const double length = answer.value(QStringLiteral("length")).toDouble();
      // A plane past every body shown (mitcad#824): the view is empty or
      // shows them whole, and the panel says why instead of zero totals.
      const QString warning = sectionMissWarning(answer);
      if (!warning.isEmpty()) {
        shown.text = QStringLiteral("<span style=\"color: %1\">%2</span>")
                         .arg(warningColor().name(), warning.toHtmlEscaped());
        shown.log = warning;
        return;
      }
      shown.text = QObject::tr("Section area: %1<br>Outline length: %2")
                       .arg(readoutArea(area, unit, QStringLiteral("%1 mm²").arg(n(area))),
                            readoutLength(length, unit, QStringLiteral("%1 mm").arg(n(length))));
      shown.log = QStringLiteral("area %1, length %2").arg(n(area), n(length));
    };
    return result;
  };
  // OK keeps it in the document as an analysis (mitcad#41): the plane as
  // a reference, so that a face's section follows the model.
  def.build = [](const CommandState& state, const CommandContext&) {
    const Selection& plane = state.items(QStringLiteral("plane"));
    if (plane.isEmpty()) {
      return Built::failure(QObject::tr("Select a plane."), QStringLiteral("plane"));
    }
    const double offset = state.value(QStringLiteral("offset"));
    if (!std::isfinite(offset)) {
      return Built::failure(QObject::tr("Distance: check the value."), QStringLiteral("offset"));
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("section")},
                      {QStringLiteral("plane"), refsOf(plane).first()},
                      {QStringLiteral("offset"), offset},
                      {QStringLiteral("flip"), state.checked(QStringLiteral("flip"))}};
    if (!plane.first().occurrence.isEmpty()) {
      definition.insert(QStringLiteral("occurrence"), plane.first().occurrence);
    }
    // Turned by Angle about Axis (mitcad#823).
    const double angle = state.value(QStringLiteral("angle"));
    if (!std::isfinite(angle)) {
      return Built::failure(QObject::tr("Angle: check the value."), QStringLiteral("angle"));
    }
    const Selection& axis = state.items(QStringLiteral("axis"));
    // A round face or a circular edge turns about its own axis (mitcad#1769).
    const bool ownAxis = ownsSectionAxis(plane.first());
    if (axis.isEmpty() && !ownAxis && angle != 0.0) {
      return Built::failure(QObject::tr("Select an axis for the angle."), QStringLiteral("axis"));
    }
    if (!axis.isEmpty()) {
      definition.insert(QStringLiteral("axis"), refsOf(axis).first());
      if (!axis.first().occurrence.isEmpty()) {
        definition.insert(QStringLiteral("axis_occurrence"), axis.first().occurrence);
      }
      definition.insert(QStringLiteral("angle"), angle);
    } else if (angle != 0.0) {
      definition.insert(QStringLiteral("angle"), angle);
    }
    return Built::of(definition);
  };
  // Started with one item selected that places a plane (mitcad#1769): it is
  // the plane, and the section shows at once. Any other selection, or
  // several items, starts with nothing picked.
  def.preselected = [](const Selection& selection, CommandState& state, const CommandContext&) {
    if (selection.size() != 1 || state.items(QStringLiteral("plane")).isEmpty()) {
      state.items(QStringLiteral("plane")).clear();
      state.items(QStringLiteral("axis")).clear();
    }
  };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    SelectionItem plane = itemOf(analysis.value(QStringLiteral("plane")), context);
    if (plane.isValid()) {
      if (analysis.value(QStringLiteral("occurrence")).isString()) {
        plane.occurrence = analysis.value(QStringLiteral("occurrence")).toString();
      } else {
        // Older saved analyses had no occurrence. Resolve only an
        // unambiguous component; never silently pick a repeated instance.
        plane.occurrence = context.queryObject({{QStringLiteral("query"), QStringLiteral("section_plane")},
            {QStringLiteral("plane"), analysis.value(QStringLiteral("plane"))}})
                               .value(QStringLiteral("occurrence")).toString();
      }
      state.items(QStringLiteral("plane")) = {plane};
    }
    state.setText(QStringLiteral("offset"), lengthText(analysis.value(QStringLiteral("offset")).toDouble(), context));
    state.setChecked(QStringLiteral("flip"), analysis.value(QStringLiteral("flip")).toBool());
    // The axis and angle of a turned section (mitcad#823).
    SelectionItem axis = itemOf(analysis.value(QStringLiteral("axis")), context);
    if (axis.isValid()) {
      if (analysis.value(QStringLiteral("axis_occurrence")).isString()) {
        axis.occurrence = analysis.value(QStringLiteral("axis_occurrence")).toString();
      } else {
        // Written without a path: the model's (the root, or the axis'
        // component's only placement).
        QJsonObject request{{QStringLiteral("query"), QStringLiteral("section_plane")},
                            {QStringLiteral("plane"), analysis.value(QStringLiteral("plane"))},
                            {QStringLiteral("axis"), analysis.value(QStringLiteral("axis"))}};
        if (analysis.value(QStringLiteral("occurrence")).isString()) {
          request.insert(QStringLiteral("occurrence"), analysis.value(QStringLiteral("occurrence")));
        }
        try {
          axis.occurrence = context.queryObject(request).value(QStringLiteral("axis_occurrence")).toString();
        } catch (const std::exception&) {
          // Not found at the marker: the axis as it was picked.
        }
      }
      state.items(QStringLiteral("axis")) = {axis};
    }
    const double angle = qRadiansToDegrees(analysis.value(QStringLiteral("angle")).toDouble());
    state.setText(QStringLiteral("angle"), QStringLiteral("%1 deg").arg(n(angle, 9)));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Print Analysis (mitcad#620)

// Solids and mesh bodies can be printed (as 3D Print takes them); sheet and
// empty bodies cannot.
bool printable(const std::shared_ptr<geometry::Shape>& shape) {
  const geometry::BodyKind kind = shape ? geometry::body_kind(shape->occt()) : geometry::BodyKind::Empty;
  return kind == geometry::BodyKind::Solid || kind == geometry::BodyKind::Mesh;
}

// The Material row: the bodies' own (PLA for a body without one), or one
// of the physical materials, the woods and panels left out (mitcad#1706:
// not printed).
// The materials' names in English, as the model stores them: the panel
// translates them in the context Choice like the row's other label
// (mitcad#2737; translated in another context, a name spelt the same in a
// language was looked up in Choice again and not found).
QVector<QPair<QString, QString>> printMaterials() {
  QVector<QPair<QString, QString>> choices{{QStringLiteral("bodies"), QStringLiteral("The bodies' material (else PLA)")}};
  for (const auto& material : physicalMaterialSources()) {
    if (!isBuiltInWood(material.first)) {
      choices.append(material);
    }
  }
  return choices;
}

// The printed fit parameter of the gap between bodies printed in place
// (commands.md, "Printed fit parameters").
const QString kPrintInPlaceGap = QStringLiteral("print_in_place_gap");

// The panel's inputs from settings: the settings group's (a new analysis)
// or an analysis' own (its definition).
void setPrintSettings(CommandState& state, const PrintAnalysisSettings& s, const CommandContext& context) {
  state.setChecked(QStringLiteral("overhang"), s.overhang);
  state.setText(QStringLiteral("angle"), QStringLiteral("%1 deg").arg(n(s.angle)));
  state.setChecked(QStringLiteral("thin_wall"), s.thinWall);
  state.setText(QStringLiteral("minimum"), lengthText(s.minimum, context));
  state.setChecked(QStringLiteral("estimate"), s.estimate);
  state.setChoice(QStringLiteral("material"), s.material.isEmpty() ? QStringLiteral("bodies") : s.material);
  state.setText(QStringLiteral("line_width"), lengthText(s.lineWidth, context));
  state.setText(QStringLiteral("walls"), QString::number(s.walls));
  state.setText(QStringLiteral("layer_height"), lengthText(s.layerHeight, context));
  state.setText(QStringLiteral("top_bottom_layers"), QString::number(s.topBottomLayers));
  state.setText(QStringLiteral("infill"), n(s.infill * 100.0));
  state.setText(QStringLiteral("filament_diameter"), lengthText(s.filamentDiameter, context));
  state.setText(QStringLiteral("price"), s.pricePerKg ? n(*s.pricePerKg, 2) : QString());
  // Narrow gaps (mitcad#1519): the analysis' own gap, else the design's
  // printed fit parameter by its name (the analysis then follows it), else
  // the default.
  state.setChecked(QStringLiteral("min_gap"), s.minGap);
  QString gap = lengthText(0.3, context);
  if (s.gap) {
    gap = lengthText(*s.gap, context);
  } else {
    try {
      const QJsonObject answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("evaluate")},
                                                      {QStringLiteral("expression"), kPrintInPlaceGap}});
      if (std::isfinite(answer.value(QStringLiteral("value")).toDouble(std::numeric_limits<double>::quiet_NaN()))) {
        gap = kPrintInPlaceGap;
      }
    } catch (const std::exception&) {
      // The design has no such parameter: the default.
    }
  }
  state.setText(QStringLiteral("gap"), gap);
}

// The panel's values as an analysis' definition, or what is wrong (and in
// which input). Values of a part switched off are not checked: they keep
// the defaults when they cannot be read.
Built printDefinition(const CommandState& state) {
  PrintAnalysisSettings s;
  const auto valueOf = [&state](const char* key) { return state.value(QLatin1String(key)); };
  const auto whole = [](double value) { return value >= 0.0 && value <= 1000.0 && std::floor(value) == value; };
  s.overhang = state.checked(QStringLiteral("overhang"));
  if (s.overhang) {
    const double angle = qRadiansToDegrees(valueOf("angle"));
    if (!(angle >= 0.0 && angle <= 90.0)) {
      return Built::failure(QObject::tr("Angle: between 0° and 90°."), QStringLiteral("angle"));
    }
    s.angle = angle;
  }
  s.thinWall = state.checked(QStringLiteral("thin_wall"));
  if (s.thinWall) {
    const double minimum = valueOf("minimum");
    if (!(minimum > 0.0 && minimum <= 100.0)) {
      return Built::failure(QObject::tr("Minimum wall: more than 0 mm."), QStringLiteral("minimum"));
    }
    s.minimum = minimum;
  }
  s.estimate = state.checked(QStringLiteral("estimate"));
  if (s.estimate) {
    const QString material = state.choice(QStringLiteral("material"));
    s.material = material == QStringLiteral("bodies") ? QString() : material;
    const double lineWidth = valueOf("line_width");
    if (!(lineWidth > 0.0 && lineWidth <= 100.0)) {
      return Built::failure(QObject::tr("Line width: more than 0 mm."), QStringLiteral("line_width"));
    }
    s.lineWidth = lineWidth;
    const double walls = valueOf("walls");
    if (!whole(walls)) {
      return Built::failure(QObject::tr("Walls: a whole number, 0 or more."), QStringLiteral("walls"));
    }
    s.walls = static_cast<int>(walls);
    const double layerHeight = valueOf("layer_height");
    if (!(layerHeight > 0.0 && layerHeight <= 100.0)) {
      return Built::failure(QObject::tr("Layer height: more than 0 mm."), QStringLiteral("layer_height"));
    }
    s.layerHeight = layerHeight;
    const double layers = valueOf("top_bottom_layers");
    if (!whole(layers)) {
      return Built::failure(QObject::tr("Top/bottom layers: a whole number, 0 or more."),
                            QStringLiteral("top_bottom_layers"));
    }
    s.topBottomLayers = static_cast<int>(layers);
    const double infill = valueOf("infill");
    if (!(infill >= 0.0 && infill <= 100.0)) {
      return Built::failure(QObject::tr("Infill: between 0 and 100 %."), QStringLiteral("infill"));
    }
    s.infill = infill / 100.0;
    const double diameter = valueOf("filament_diameter");
    if (!(diameter > 0.0 && diameter <= 100.0)) {
      return Built::failure(QObject::tr("Filament diameter: more than 0 mm."), QStringLiteral("filament_diameter"));
    }
    s.filamentDiameter = diameter;
    const QString price = state.text(QStringLiteral("price")).trimmed();
    if (!price.isEmpty()) {
      const std::optional<double> perKg = parsePlainNumber(price);
      if (!perKg || !std::isfinite(*perKg) || *perKg < 0.0) {
        return Built::failure(QObject::tr("Price: a number, or empty for no cost."), QStringLiteral("price"));
      }
      s.pricePerKg = *perKg;
    }
  }
  s.minGap = state.checked(QStringLiteral("min_gap"));
  if (s.minGap) {
    // The parameter's name: the analysis follows the design's gap.
    if (state.text(QStringLiteral("gap")).trimmed() != kPrintInPlaceGap) {
      const double gap = valueOf("gap");
      if (!(gap > 0.0 && gap <= 100.0)) {
        return Built::failure(QObject::tr("Minimum gap: more than 0 mm."), QStringLiteral("gap"));
      }
      s.gap = gap;
    }
  }
  // Each body once, in the order picked (a body shown more than once is
  // one body of the analysis).
  QJsonArray bodies;
  for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
    if (!bodies.contains(item.owner)) {
      bodies.append(item.owner);
    }
  }
  if (bodies.isEmpty()) {
    return Built::failure(QObject::tr("Select the bodies."), QStringLiteral("bodies"));
  }
  const Selection& bed = state.items(QStringLiteral("bed_face"));
  if (!bed.isEmpty() && !bodies.contains(bed.first().owner)) {
    return Built::failure(QObject::tr("The bed face is not a face of the bodies."), QStringLiteral("bed_face"));
  }
  return Built::of(s.def(bodies, bed.isEmpty() ? QJsonValue() : bed.first().reference()));
}

// What a long query's progress says.
QString printStage(const QJsonObject& request) {
  const QString query = request.value(QStringLiteral("query")).toString();
  if (query == QStringLiteral("print_min_gap")) {
    return QObject::tr("Measuring the gaps");
  }
  // Draft Analysis (mitcad#2166).
  if (query == QStringLiteral("draft_analysis")) {
    return QObject::tr("Measuring the draft");
  }
  // Point Cloud Deviation (mitcad#2240).
  if (query == QStringLiteral("point_cloud_deviation")) {
    return QObject::tr("Measuring the points");
  }
  // Minimum Radius (mitcad#2518).
  if (query == QStringLiteral("min_radius_analysis")) {
    return QObject::tr("Measuring the curvature");
  }
  // Minimum Distance (mitcad#2519).
  if (query == QStringLiteral("minimum_distance")) {
    return QObject::tr("Measuring the distance");
  }
  // The surface quality analyses (mitcad#2517).
  if (query == QStringLiteral("surface_analysis")) {
    return QObject::tr("Analyzing the faces");
  }
  return query == QStringLiteral("print_thickness") ? QObject::tr("Measuring the walls")
                                                    : QObject::tr("Finding the overhangs");
}

// Overhangs and thickness, which may take long on large meshes: in the
// window as a model job on the model's worker, with the progress and its
// Cancel (CommandHost::jobQuery); an inspection of the native window runs on
// the worker already and asks the document as it is.
QJsonObject printQuery(const CommandContext& context, const QJsonObject& request, bool slow) {
  if (slow) {
    if (const auto* host = dynamic_cast<const CommandHost*>(&context)) {
      return const_cast<CommandHost*>(host)->jobQuery(request, printStage(request));
    }
  }
  return context.queryObject(request);
}

// The bed face a new analysis starts from (mitcad#731), by the export's
// rule: the print bed face of the one analysed body that has a usable one,
// in the occurrence the body was taken in; invalid when none or several
// bodies have one.
SelectionItem storedBedFace(const Selection& bodies, const CommandContext& context) {
  const QJsonArray all = context.queryArray(QStringLiteral("bodies"));
  QStringList seen;
  SelectionItem found;
  int usable = 0;
  for (const SelectionItem& body : bodies) {
    if (seen.contains(body.owner)) {
      continue; // a body shown more than once is one body of the analysis
    }
    seen << body.owner;
    for (const QJsonValue& value : all) {
      const QJsonObject entry = value.toObject();
      if (entry.value(QStringLiteral("uid")).toString() != body.owner) {
        continue;
      }
      const QJsonObject bed = entry.value(QStringLiteral("print_bed_face")).toObject();
      const QJsonArray faces = bed.value(QStringLiteral("faces")).toArray();
      if (!bed.contains(QStringLiteral("error")) && !faces.isEmpty() && ++usable == 1) {
        found =
            itemOf(QJsonObject{{QStringLiteral("body"), body.owner}, {QStringLiteral("face"), faces.first()}}, context);
        found.occurrence = body.occurrence;
      }
      break;
    }
  }
  // Several bodies with bed faces: kept as assembled, so none.
  return usable == 1 && isPlanar(found) ? found : SelectionItem();
}

CommandDef printAnalysisCommand(const CommandContext& model) {
  CommandDef def;
  def.id = QStringLiteral("inspect.print_analysis");
  def.name = QObject::tr("Print Analysis");
  def.icon = QStringLiteral("print-analysis");
  def.tooltip = QObject::tr("Overhangs, thin walls, narrow gaps and an estimate of weight, filament and cost");
  // The Make tab's 3D Print group (mitcad#1049).
  def.keywords = {QStringLiteral("3d print"), QStringLiteral("overhang"), QStringLiteral("thin wall"),
                  QStringLiteral("filament"), QStringLiteral("weight"), QStringLiteral("support"),
                  QStringLiteral("print estimate"), QStringLiteral("gap"), QStringLiteral("print in place")};
  // OK keeps it in the document as an analysis, shown (mitcad#41).
  def.keepsSection = true;
  def.changesNoDesign = true; // mitcad#2281
  const auto checked = [](const QString& key) {
    return [key](const CommandState& state) { return state.checked(key); };
  };
  const auto overhang = checked(QStringLiteral("overhang"));
  const auto thin = checked(QStringLiteral("thin_wall"));
  const auto estimate = checked(QStringLiteral("estimate"));
  const auto gaps = checked(QStringLiteral("min_gap"));
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Bodies"), SelectKind::Body, 1, 0)
          .withAccepts([&model](const SelectionItem& item) { return printable(model.bodyShape(item.owner)); })
          .withTooltip(QObject::tr("The bodies to check: a click on a body adds or removes it")),
      selectionInput(QStringLiteral("bed_face"), QObject::tr("Bed Face"), SelectKind::Face, 0, 1)
          .withAccepts(isPlanar)
          .withTooltip(QObject::tr("The planar face that lies on the bed; none: -Z is down")),
      checkInput(QStringLiteral("overhang"), QObject::tr("Overhangs"), true)
          .withTooltip(QObject::tr("Faces that face down more steeply than the angle need support")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("45 deg"))
          .withVisible(overhang)
          .withTooltip(QObject::tr("The steepest overhang the printer makes without support, from the vertical")),
      checkInput(QStringLiteral("thin_wall"), QObject::tr("Thin Walls"), true)
          .withTooltip(QObject::tr("Walls thinner than the printer can make")),
      valueInput(QStringLiteral("minimum"), QObject::tr("Minimum wall"), ValueKind::Length, QStringLiteral("0.8 mm")).withStepMinimum(0.0, true)
          .withExactDefault()
          .withVisible(thin)
          .withTooltip(QObject::tr("The thinnest wall the printer makes: about twice the line width")),
      checkInput(QStringLiteral("min_gap"), QObject::tr("Narrow Gaps"), true)
          .withTooltip(QObject::tr("Bodies printed in place closer than the gap may fuse")),
      valueInput(QStringLiteral("gap"), QObject::tr("Minimum gap"), ValueKind::Length, QStringLiteral("0.3 mm"))
          .withStepMinimum(0.0, true)
          .withExactDefault()
          .withVisible(gaps)
          .withTooltip(QObject::tr("The narrowest gap the printer keeps open between bodies, or print_in_place_gap")),
      checkInput(QStringLiteral("estimate"), QObject::tr("Estimate"), true)
          .withTooltip(QObject::tr("About the weight, filament length and cost of the print")),
      choiceInput(QStringLiteral("material"), QObject::tr("Material"), printMaterials(), QStringLiteral("bodies"))
          .withVisible(estimate),
      valueInput(QStringLiteral("line_width"), QObject::tr("Line width"), ValueKind::Length, QStringLiteral("0.4 mm")).withStepMinimum(0.0, true)
          .withExactDefault()
          .withVisible(estimate),
      valueInput(QStringLiteral("walls"), QObject::tr("Walls"), ValueKind::Unitless, QStringLiteral("2"))
          .withVisible(estimate)
          .withTooltip(QObject::tr("The perimeters around each layer")),
      valueInput(QStringLiteral("layer_height"), QObject::tr("Layer Height"), ValueKind::Length,
                 QStringLiteral("0.2 mm")).withStepMinimum(0.0, true)
          .withExactDefault()
          .withVisible(estimate),
      valueInput(QStringLiteral("top_bottom_layers"), QObject::tr("Top/bottom layers"), ValueKind::Unitless,
                 QStringLiteral("4"))
          .withVisible(estimate),
      valueInput(QStringLiteral("infill"), QObject::tr("Infill %"), ValueKind::Unitless, QStringLiteral("15"))
          .withVisible(estimate)
          .withTooltip(QObject::tr("How much of the inside is filled, in per cent")),
      valueInput(QStringLiteral("filament_diameter"), QObject::tr("Filament diameter"), ValueKind::Length,
                 QStringLiteral("1.75 mm")).withStepMinimum(0.0, true)
          .withExactDefault()
          .withVisible(estimate),
      textInput(QStringLiteral("price"), QObject::tr("Price €/kg"))
          .withVisible(estimate)
          .withTooltip(QObject::tr("The filament's price per kilogram; empty: no cost")),
  };
  // What the selection stands for (a face, edge or vertex its body, an
  // occurrence the bodies shown in it), else every shown body; while
  // Isolate is on, of those the bodies the view shows (mitcad#2490). Each
  // body once, sheets and empty bodies left out (as 3D Print starts).
  def.preselect = [](const Selection& before, CommandState& state, const CommandContext& context) {
    bool selected = false;
    const Selection start =
        printStartBodies(before, context.queryArray(QStringLiteral("instances")), &selected, context.isolation());
    Selection bodies;
    QStringList seen;
    for (const SelectionItem& item : start) {
      if (seen.contains(item.owner)) {
        continue;
      }
      seen << item.owner;
      if (printable(context.bodyShape(item.owner))) {
        bodies.append(item);
      }
    }
    state.setItems(QStringLiteral("bodies"), bodies);
    // Printed on the bodies' print bed face (mitcad#731), unless another
    // is picked.
    const SelectionItem bed = storedBedFace(bodies, context);
    if (bed.isValid()) {
      state.items(QStringLiteral("bed_face")) = {bed};
      qDebug().noquote() << QStringLiteral("Print Analysis bed face: %1/%2").arg(bed.owner, bed.name);
    }
  };
  // A new analysis starts with the settings group's numbers.
  def.init = [](CommandState& state, const CommandContext& context) {
    QSettings settings;
    setPrintSettings(state, PrintAnalysisSettings::load(settings), context);
  };
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    Inspection result;
    const Built built = printDefinition(state);
    if (!built.error.isEmpty()) {
      result.error = built.error;
      return result;
    }
    PrintAnswers answers;
    const QString error = runPrintAnalysis(
        built.def,
        [&context](const QJsonObject& request, bool slow) { return printQuery(context, request, slow); }, answers);
    if (!error.isEmpty()) {
      result.error = error;
      return result;
    }
    const BodyNames name = [&context](const QString& uid) { return context.bodyName(uid); };
    // In the design's length unit (mitcad#3449).
    result.text = printAnalysisText(answers, name, context.lengthUnit());
    result.log = printAnalysisLog(answers, name);
    // Drawn over the bodies (CommandHost::showPrintAnalysis).
    result.printOverlay = printOverlayJson(built.def, answers, QObject::tr("Print Analysis"));
    return result;
  };
  // OK keeps it (add_analysis, or edit_analysis of the one edited), and the
  // numbers become the settings group's for the next one. An inspection's
  // `build` runs only then (CommandSession::keepAnalysis).
  def.build = [](const CommandState& state, const CommandContext&) {
    const Built built = printDefinition(state);
    if (built.error.isEmpty()) {
      QSettings settings;
      PrintAnalysisSettings::fromDef(built.def).save(settings);
    }
    return built;
  };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("bodies"), bodiesOf(analysis.value(QStringLiteral("bodies")).toArray()));
    const QJsonValue bed = analysis.value(QStringLiteral("bed_face"));
    if (bed.isObject() || bed.isString()) {
      const SelectionItem face = itemOf(bed, context);
      if (face.isValid()) {
        state.items(QStringLiteral("bed_face")) = {face};
      }
    }
    setPrintSettings(state, PrintAnalysisSettings::fromDef(analysis), context);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Draft Analysis (mitcad#2166; app/COMMANDS.md "Draft Analysis"): the
// bodies' faces by their draft from a pull direction, kept in the document
// as Print Analysis is.

// What the Pull Direction input takes: a plane or planar face (its normal),
// an axis, a straight edge or a sketch line (its direction).
bool givesPull(const SelectionItem& item) { return isPlanar(item) || isStraightLine(item); }

// The panel's values as an analysis' definition, or what is wrong.
Built draftDefinition(const CommandState& state) {
  QJsonArray bodies;
  for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
    if (!bodies.contains(item.owner)) {
      bodies.append(item.owner);
    }
  }
  if (bodies.isEmpty()) {
    return Built::failure(QObject::tr("Select the bodies."), QStringLiteral("bodies"));
  }
  const double angle = qRadiansToDegrees(state.value(QStringLiteral("angle")));
  if (!(angle >= 0.0 && angle < 90.0)) {
    return Built::failure(QObject::tr("Angle: from 0° to less than 90°."), QStringLiteral("angle"));
  }
  const Selection& pull = state.items(QStringLiteral("pull"));
  return Built::of(draftAnalysisDef(bodies, pull.isEmpty() ? QJsonValue() : refsOf(pull).first(),
                                    pull.isEmpty() ? QString() : pull.first().occurrence,
                                    state.checked(QStringLiteral("flip")), angle));
}

CommandDef draftAnalysisCommand(const CommandContext& model) {
  CommandDef def;
  def.id = QStringLiteral("inspect.draft_analysis");
  def.name = QObject::tr("Draft Analysis");
  def.icon = QStringLiteral("draft-analysis");
  def.tooltip = QObject::tr("Faces colored by their draft from a pull direction, before molding");
  def.keywords = {QStringLiteral("draft"), QStringLiteral("mold"), QStringLiteral("mould"),
                  QStringLiteral("pull direction"), QStringLiteral("taper"), QStringLiteral("casting")};
  // OK keeps it in the document as an analysis, shown (mitcad#41).
  def.keepsSection = true;
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Bodies"), SelectKind::Body, 1, 0)
          .withAccepts([&model](const SelectionItem& item) { return printable(model.bodyShape(item.owner)); })
          .withTooltip(QObject::tr("The bodies to check: a click on a body adds or removes it")),
      selectionInput(QStringLiteral("pull"), QObject::tr("Pull Direction"), kPlaneKinds | kAxisKinds, 0, 1)
          .withAccepts(givesPull)
          .withTooltip(QObject::tr("A plane or planar face (its normal), an axis, a straight edge or a sketch line; "
                                   "none: +Z")),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withTooltip(QObject::tr("Pull the other way")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("1 deg"))
          .withTooltip(QObject::tr("The least draft a face needs to release from the mold")),
  };
  // The bodies the selection stands for, else every shown body (with
  // Isolate on, those it leaves shown: mitcad#2490), as Print Analysis
  // starts.
  def.preselect = [](const Selection& before, CommandState& state, const CommandContext& context) {
    bool selected = false;
    const Selection start =
        printStartBodies(before, context.queryArray(QStringLiteral("instances")), &selected, context.isolation());
    Selection bodies;
    QStringList seen;
    for (const SelectionItem& item : start) {
      if (!seen.contains(item.owner) && printable(context.bodyShape(item.owner))) {
        seen << item.owner;
        bodies.append(item);
      }
    }
    state.setItems(QStringLiteral("bodies"), bodies);
  };
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    Inspection result;
    const Built built = draftDefinition(state);
    if (!built.error.isEmpty()) {
      result.error = built.error;
      return result;
    }
    QJsonObject answer;
    const QString error = runDraftAnalysis(
        built.def, [&context](const QJsonObject& request, bool slow) { return printQuery(context, request, slow); },
        answer);
    if (!error.isEmpty()) {
      result.error = error;
      return result;
    }
    const BodyNames name = [&context](const QString& uid) { return context.bodyName(uid); };
    // The legend's swatches in the panel's colors; the view draws the
    // classes in the view's (CommandHost::showPrintAnalysis).
    const std::array<QColor, 3> colors = {themeColor(ColorRole::DraftPositive), themeColor(ColorRole::DraftUnder),
                                          themeColor(ColorRole::DraftNegative)};
    result.text = draftAnalysisText(answer, name, colors, context.lengthUnit()); // mitcad#3449
    result.log = draftAnalysisLog(answer, name);
    result.printOverlay = draftOverlayJson(built.def, answer, QObject::tr("Draft Analysis"));
    return result;
  };
  // OK keeps it (add_analysis, or edit_analysis of the one edited;
  // CommandSession::keepAnalysis).
  def.build = [](const CommandState& state, const CommandContext&) { return draftDefinition(state); };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("bodies"), bodiesOf(analysis.value(QStringLiteral("bodies")).toArray()));
    SelectionItem pull = itemOf(analysis.value(QStringLiteral("pull")), context);
    if (pull.isValid()) {
      pull.occurrence = analysis.value(QStringLiteral("occurrence")).toString();
      state.items(QStringLiteral("pull")) = {pull};
    }
    state.setChecked(QStringLiteral("flip"), analysis.value(QStringLiteral("flip")).toBool());
    state.setText(QStringLiteral("angle"), QStringLiteral("%1 deg").arg(n(draftAngleOf(analysis))));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Point Cloud Deviation (mitcad#2240; app/COMMANDS.md "Point Cloud
// Deviation"): a point cloud's points by their distance from a body's
// faces, kept in the document as Draft Analysis is.

// The design's point clouds' names, kept in the panel's state for the
// Point Cloud input's choices.
void keepCloudNames(CommandState& state, const CommandContext& context) {
  QJsonArray names;
  try {
    for (const QJsonValue& cloud : context.queryArray(QStringLiteral("point_clouds"))) {
      names.append(cloud.toObject().value(QStringLiteral("name")).toString());
    }
  } catch (const std::exception&) {
  }
  state.setObject(QStringLiteral("clouds"), {{QStringLiteral("names"), names}});
}

// The panel's values as an analysis' definition, or what is wrong.
Built deviationDefinition(const CommandState& state) {
  const QString cloud = state.choice(QStringLiteral("cloud"));
  if (cloud.isEmpty()) {
    return Built::failure(QObject::tr("Insert a point cloud first (Insert › Point Cloud)."), QStringLiteral("cloud"));
  }
  const Selection& body = state.items(QStringLiteral("body"));
  if (body.isEmpty()) {
    return Built::failure(QObject::tr("Select the body to measure from."), QStringLiteral("body"));
  }
  const double tolerance = state.value(QStringLiteral("tolerance"));
  if (!(tolerance > 0.0)) {
    return Built::failure(QObject::tr("Tolerance: more than 0 mm."), QStringLiteral("tolerance"));
  }
  const double samples = state.value(QStringLiteral("samples"));
  if (!(samples >= 1.0 && samples <= 2000000.0)) {
    return Built::failure(QObject::tr("Points: from 1 to 2000000."), QStringLiteral("samples"));
  }
  const double limit = state.value(QStringLiteral("limit"));
  if (!(limit >= 0.0)) {
    return Built::failure(QObject::tr("Color Limit: 0 mm or more."), QStringLiteral("limit"));
  }
  // Some of the body's faces only (mitcad#2265); none: all of them. A face
  // shown by two occurrences is one face of the body.
  QJsonArray faces;
  for (const SelectionItem& face : state.items(QStringLiteral("faces"))) {
    if (face.owner != body.first().owner) {
      return Built::failure(QObject::tr("Pick faces of the chosen body, or none to measure from all of them."),
                            QStringLiteral("faces"));
    }
    if (!faces.contains(face.name)) {
      faces.append(face.name);
    }
  }
  return Built::of(pointCloudDeviationDef(cloud, body.first().owner, tolerance, static_cast<int>(std::lround(samples)),
                                          state.checked(QStringLiteral("signed")), limit, faces));
}

CommandDef pointCloudDeviationCommand() {
  CommandDef def;
  def.id = QStringLiteral("inspect.point_cloud_deviation");
  def.name = QObject::tr("Point Cloud Deviation");
  def.icon = QStringLiteral("point-cloud-deviation");
  def.tooltip = QObject::tr("A scan's points colored by their distance from a body's faces, with statistics");
  def.keywords = {QStringLiteral("scan"), QStringLiteral("point cloud"), QStringLiteral("deviation"),
                  QStringLiteral("inspection"), QStringLiteral("compare"), QStringLiteral("tolerance"),
                  QStringLiteral("ply"), QStringLiteral("xyz")};
  // OK keeps it in the document as an analysis, shown (mitcad#41).
  def.keepsSection = true;
  def.inputs = {
      choiceInput(QStringLiteral("cloud"), QObject::tr("Point Cloud"), {}, QString())
          .withChoices([](const CommandState& state) {
            QVector<QPair<QString, QString>> choices;
            for (const QJsonValue& name :
                 state.object(QStringLiteral("clouds")).value(QStringLiteral("names")).toArray()) {
              choices.append({name.toString(), name.toString()});
            }
            return choices;
          })
          .withTooltip(QObject::tr("The scanned points to compare with the body")),
      selectionInput(QStringLiteral("body"), QObject::tr("Body"), SelectKind::Body, 1, 1)
          .withTooltip(QObject::tr("The body whose faces the points are measured from")),
      // mitcad#2265: some of its faces only.
      selectionInput(QStringLiteral("faces"), QObject::tr("Faces"), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Measure from these faces of the body only; none: from all of them"))
          .withActiveAfterPreselection(), // after a body selected before (mitcad#3168)
      valueInput(QStringLiteral("tolerance"), QObject::tr("Tolerance"), ValueKind::Length, QStringLiteral("0.1 mm"))
          .withTooltip(QObject::tr("A point at most this far from the faces is within tolerance")),
      checkInput(QStringLiteral("signed"), QObject::tr("Signed"), true)
          .withTooltip(QObject::tr("Tell points inside the material from those outside; a closed solid only")),
      valueInput(QStringLiteral("limit"), QObject::tr("Color Limit"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("The colors reach their full strength at this distance; 0: at the farthest "
                                   "point")),
      valueInput(QStringLiteral("samples"), QObject::tr("Points"), ValueKind::Unitless, QStringLiteral("100000"))
          .withTooltip(QObject::tr("At most this many points are measured: one in every few of a larger cloud")),
  };
  // The first point cloud, and the body the selection stands for, else the
  // first shown body (with Isolate on, of those it leaves shown:
  // mitcad#2490); faces selected of that body are the faces measured
  // from (mitcad#2265), else all of them.
  def.preselect = [](const Selection& before, CommandState& state, const CommandContext& context) {
    keepCloudNames(state, context);
    const QJsonArray names = state.object(QStringLiteral("clouds")).value(QStringLiteral("names")).toArray();
    if (state.choice(QStringLiteral("cloud")).isEmpty() && !names.isEmpty()) {
      state.setChoice(QStringLiteral("cloud"), names.first().toString());
    }
    bool selected = false;
    const Selection start =
        printStartBodies(before, context.queryArray(QStringLiteral("instances")), &selected, context.isolation());
    if (!start.isEmpty()) {
      state.setItems(QStringLiteral("body"), {start.first()});
      Selection faces;
      for (const SelectionItem& item : before) {
        if (item.kind == SelectKind::Face && item.owner == start.first().owner) {
          faces.append(item);
        }
      }
      state.setItems(QStringLiteral("faces"), faces);
    }
  };
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    Inspection result;
    const Built built = deviationDefinition(state);
    if (!built.error.isEmpty()) {
      result.error = built.error;
      return result;
    }
    QJsonObject answer;
    std::vector<float> places;
    const QString error = runPointCloudDeviation(
        built.def, [&context](const QJsonObject& request, bool slow) { return printQuery(context, request, slow); },
        answer, places);
    if (!error.isEmpty()) {
      result.error = error;
      return result;
    }
    const QString body = context.bodyName(built.def.value(QStringLiteral("body")).toString());
    // The legend's swatches in the panel's colors; the view draws the
    // points in the view's (CommandHost::showPrintAnalysis).
    const std::array<QColor, 3> colors = {themeColor(ColorRole::DeviationInside),
                                          themeColor(ColorRole::DeviationNeutral),
                                          themeColor(ColorRole::DeviationOutside)};
    result.text = pointCloudDeviationText(built.def, answer, body, colors, context.lengthUnit()); // mitcad#3449
    result.log = pointCloudDeviationLog(answer, body);
    result.printOverlay = pointCloudDeviationOverlayJson(built.def, answer, places, QObject::tr("Point Cloud Deviation"));
    return result;
  };
  // OK keeps it (add_analysis, or edit_analysis of the one edited;
  // CommandSession::keepAnalysis).
  def.build = [](const CommandState& state, const CommandContext&) { return deviationDefinition(state); };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    keepCloudNames(state, context);
    state.setChoice(QStringLiteral("cloud"), analysis.value(QStringLiteral("cloud")).toString());
    const QString body = analysis.value(QStringLiteral("body")).toString();
    state.setItems(QStringLiteral("body"), bodiesOf(QJsonArray{body}));
    // Its faces, when it measures from some only (mitcad#2265).
    Selection faces;
    for (const QJsonValue& face : deviationFacesOf(analysis)) {
      const SelectionItem item =
          itemOf(QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("face"), face.toString()}}, context);
      if (item.isValid()) {
        faces.append(item);
      }
    }
    state.setItems(QStringLiteral("faces"), faces);
    state.setText(QStringLiteral("tolerance"), QStringLiteral("%1 mm").arg(n(deviationToleranceOf(analysis))));
    state.setChecked(QStringLiteral("signed"), analysis.value(QStringLiteral("signed")).toBool(true));
    state.setText(QStringLiteral("limit"), QStringLiteral("%1 mm").arg(n(deviationLimitOf(analysis))));
    state.setText(QStringLiteral("samples"), QString::number(deviationSamplesOf(analysis)));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Minimum Radius (mitcad#2518; app/COMMANDS.md "Minimum Radius"): the
// smallest radius of curvature of the faces of bodies and of faces picked,
// marked where it is, and the faces under a limit (a milling tool's
// radius), kept in the document as Draft Analysis is.

// The panel's values as an analysis' definition, or what is wrong.
Built minRadiusDefinition(const CommandState& state) {
  // Each body and face once, in the order picked (one shown more than once
  // is one of the analysis).
  QJsonArray bodies;
  for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
    if (!bodies.contains(item.owner)) {
      bodies.append(item.owner);
    }
  }
  QJsonArray faces;
  for (const QJsonValue& face : refsOf(state.items(QStringLiteral("faces")))) {
    if (!faces.contains(face)) {
      faces.append(face);
    }
  }
  if (bodies.isEmpty() && faces.isEmpty()) {
    return Built::failure(QObject::tr("Select the bodies or the faces."), QStringLiteral("bodies"));
  }
  const double limit = state.value(QStringLiteral("limit"));
  if (!(limit >= 0.0)) {
    return Built::failure(QObject::tr("Radius Limit: 0 mm or more."), QStringLiteral("limit"));
  }
  return Built::of(minRadiusAnalysisDef(bodies, faces, limit));
}

CommandDef minRadiusCommand(const CommandContext& model) {
  CommandDef def;
  def.id = QStringLiteral("inspect.min_radius");
  def.name = QObject::tr("Minimum Radius");
  def.icon = QStringLiteral("min-radius");
  def.tooltip = QObject::tr("The smallest curvature radius of the faces, and the faces under a radius");
  def.keywords = {QStringLiteral("minimum radius"), QStringLiteral("curvature"), QStringLiteral("radius"),
                  QStringLiteral("fillet"), QStringLiteral("milling"), QStringLiteral("tool radius"),
                  QStringLiteral("cutter"), QStringLiteral("machining")};
  // OK keeps it in the document as an analysis, shown (mitcad#41).
  def.keepsSection = true;
  def.changesNoDesign = true;
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Bodies"), SelectKind::Body, 0, 0)
          .withAccepts([&model](const SelectionItem& item) { return model.bodyShape(item.owner) != nullptr; })
          .withTooltip(QObject::tr("Bodies whose every face is analysed: a click on a body adds or removes it")),
      selectionInput(QStringLiteral("faces"), QObject::tr("Faces"), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Faces analysed besides the bodies' faces")),
      valueInput(QStringLiteral("limit"), QObject::tr("Radius Limit"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0, false)
          .withTooltip(QObject::tr("Mark the faces whose smallest radius is under this, e.g. a milling tool's "
                                   "radius; 0: none")),
  };
  // Faces selected before are the faces analysed; else the bodies the
  // selection stands for, or every shown body (with Isolate on, those it
  // leaves shown: mitcad#2490), as Draft Analysis starts.
  def.preselect = [](const Selection& before, CommandState& state, const CommandContext& context) {
    Selection faces;
    for (const SelectionItem& item : before) {
      if (item.kind == SelectKind::Face) {
        faces.append(item);
      }
    }
    if (!faces.isEmpty()) {
      state.setItems(QStringLiteral("faces"), faces);
      return;
    }
    bool selected = false;
    const Selection start =
        printStartBodies(before, context.queryArray(QStringLiteral("instances")), &selected, context.isolation());
    Selection bodies;
    QStringList seen;
    for (const SelectionItem& item : start) {
      if (!seen.contains(item.owner) && context.bodyShape(item.owner) != nullptr) {
        seen << item.owner;
        bodies.append(item);
      }
    }
    state.setItems(QStringLiteral("bodies"), bodies);
  };
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    Inspection result;
    const Built built = minRadiusDefinition(state);
    if (!built.error.isEmpty()) {
      result.error = built.error;
      return result;
    }
    QJsonObject answer;
    const QString error = runMinRadiusAnalysis(
        built.def, [&context](const QJsonObject& request, bool slow) { return printQuery(context, request, slow); },
        answer);
    if (!error.isEmpty()) {
      result.error = error;
      return result;
    }
    const BodyNames name = [&context](const QString& uid) { return context.bodyName(uid); };
    // The swatch in the panel's colour; the view draws the faces in the
    // view's (CommandHost::showPrintAnalysis).
    result.text = minRadiusAnalysisText(answer, name, themeColor(ColorRole::PrintThin), context.lengthUnit());
    result.log = minRadiusAnalysisLog(answer, name);
    result.printOverlay = minRadiusOverlayJson(built.def, answer, QObject::tr("Minimum Radius"));
    return result;
  };
  // OK keeps it (add_analysis, or edit_analysis of the one edited;
  // CommandSession::keepAnalysis).
  def.build = [](const CommandState& state, const CommandContext&) { return minRadiusDefinition(state); };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("bodies"), bodiesOf(analysis.value(QStringLiteral("bodies")).toArray()));
    Selection faces;
    for (const QJsonValue& face : analysis.value(QStringLiteral("faces")).toArray()) {
      const SelectionItem item = itemOf(face, context);
      if (item.isValid()) {
        faces.append(item);
      }
    }
    state.setItems(QStringLiteral("faces"), faces);
    state.setText(QStringLiteral("limit"), QStringLiteral("%1 mm").arg(n(minRadiusLimitOf(analysis))));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Continuity Analysis (mitcad#2521; app/COMMANDS.md "Continuity Analysis"):
// how smoothly the faces meet across the picked edges, the edges of the
// picked faces and every edge of the picked bodies, each edge drawn in the
// colour of the class it reaches (ContinuityAnalysis.hpp). Nothing is kept.

CommandDef continuityAnalysisCommand(const CommandContext& model) {
  CommandDef def;
  def.id = QStringLiteral("inspect.continuity_analysis");
  def.name = QObject::tr("Continuity Analysis");
  def.icon = QStringLiteral("continuity-analysis");
  def.tooltip = QObject::tr("How smoothly faces meet across edges: G0, G1 or G2, colored by class");
  def.keywords = {QStringLiteral("continuity"), QStringLiteral("curvature"), QStringLiteral("tangency"),
                  QStringLiteral("tangent"),    QStringLiteral("smoothness"), QStringLiteral("G0"),
                  QStringLiteral("G1"),         QStringLiteral("G2"),         QStringLiteral("edge check")};
  def.changesNoDesign = true; // mitcad#2281
  def.inputs = {
      selectionInput(QStringLiteral("items"), QObject::tr("Edges"), SelectKind::Edge | SelectKind::Face | SelectKind::Body,
                     1, 0)
          .withTooltip(QObject::tr("The edges to check; a face or a body stands for all its edges")),
      valueInput(QStringLiteral("gap"), QObject::tr("Gap"), ValueKind::Length, QStringLiteral("0.01 mm"))
          .withTooltip(QObject::tr("Faces at most this far apart along an edge touch: G0")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0.1 deg"))
          .withTooltip(QObject::tr("Faces whose normals are at most this far apart are tangent: G1")),
      valueInput(QStringLiteral("curvature"), QObject::tr("Curvature (%)"), ValueKind::Unitless, QStringLiteral("2"))
          .withTooltip(QObject::tr("Tangent faces whose curvatures across the edge differ at most this much are G2")),
      valueInput(QStringLiteral("samples"), QObject::tr("Samples"), ValueKind::Unitless, QStringLiteral("16"))
          .withTooltip(QObject::tr("How many times each edge is measured along its length, besides its start")),
  };
  def.enabled = [&model] { return hasBodies(model); };
  // The edges, faces and bodies the selection has.
  def.preselect = [](const Selection& before, CommandState& state, const CommandContext&) {
    Selection picks;
    for (const SelectionItem& item : before) {
      if (item.kind == SelectKind::Edge || item.kind == SelectKind::Face || item.kind == SelectKind::Body) {
        picks.append(item);
      }
    }
    state.setItems(QStringLiteral("items"), picks);
  };
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    Inspection result;
    const QJsonArray bodies = continuityBodies(state.items(QStringLiteral("items")));
    if (bodies.isEmpty()) {
      result.error = QObject::tr("Select the edges, faces or bodies to check.");
      return result;
    }
    const double gap = state.value(QStringLiteral("gap"));
    if (!(gap >= 0.0)) {
      result.error = QObject::tr("Gap: 0 mm or more.");
      return result;
    }
    const double angle = qRadiansToDegrees(state.value(QStringLiteral("angle")));
    if (!(angle >= 0.0 && angle < 90.0)) {
      result.error = QObject::tr("Angle: from 0° to less than 90°.");
      return result;
    }
    const double curvature = state.value(QStringLiteral("curvature"));
    if (!(curvature >= 0.0)) {
      result.error = QObject::tr("Curvature: 0 % or more.");
      return result;
    }
    const double samples = state.value(QStringLiteral("samples"));
    if (!(samples >= 1.0 && samples <= 1000.0)) {
      result.error = QObject::tr("Samples: from 1 to 1000.");
      return result;
    }
    const QJsonObject answer = context.queryObject(
        continuityQuery(bodies, static_cast<int>(std::lround(samples)), gap, angle, curvature));
    const QJsonValue error = answer.value(QStringLiteral("error"));
    if (error.isString()) {
      result.error = userText(error.toString()); // in plain words (mitcad#1612)
      return result;
    }
    // The legend's swatches in the panel's colors; the view draws the
    // edges in the view's (OcctViewer::setPreviewEdges).
    const std::array<QColor, 4> colors = {themeColor(ColorRole::ContinuityG2), themeColor(ColorRole::ContinuityG1),
                                          themeColor(ColorRole::ContinuityG0), themeColor(ColorRole::ContinuityNone)};
    result.text = continuityText(answer, colors, context.lengthUnit()); // mitcad#3449
    result.log = continuityLog(answer);
    result.coloredEdges = continuityEdges(answer);
    return result;
  };
  return def;
}

// ---------------------------------------------------------------------------
// Surface quality analyses (mitcad#2517; app/COMMANDS.md "Zebra", "Curvature
// Map", "Isocurve Analysis", "Environment Map"): kept in the document as
// Draft Analysis is, on bodies (all their faces) or on faces of other
// bodies; refreshed with the model (MainWindowPrintAnalysis.cpp).

// The Bodies and Faces inputs every surface analysis starts with.
QVector<InputDef> surfaceTargetInputs(const CommandContext& model) {
  return {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Bodies"), SelectKind::Body, 0, 0)
          .withAccepts([&model](const SelectionItem& item) { return model.bodyShape(item.owner) != nullptr; })
          .withTooltip(QObject::tr("Bodies analyzed with all their faces: a click on a body adds or removes it")),
      selectionInput(QStringLiteral("faces"), QObject::tr("Faces"), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Faces analyzed on their own, of bodies not picked whole")),
  };
}

// The Bodies and Faces inputs as a definition's `bodies` and `faces`: each
// body once in the order picked, each face once (one shown by two
// occurrences is one face of its body) unless its body is picked whole; or
// what is wrong.
QString surfaceTargets(const CommandState& state, QJsonArray& bodies, QJsonArray& faces) {
  for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
    if (!bodies.contains(item.owner)) {
      bodies.append(item.owner);
    }
  }
  for (const SelectionItem& item : state.items(QStringLiteral("faces"))) {
    const QJsonValue face = item.reference();
    if (!bodies.contains(item.owner) && !faces.contains(face)) {
      faces.append(face);
    }
  }
  return bodies.isEmpty() && faces.isEmpty() ? QObject::tr("Select the bodies or faces.") : QString();
}

// The faces the selection has, else the bodies it stands for, else every
// shown body (with Isolate on, those it leaves shown: mitcad#2490).
void preselectSurfaceTargets(const Selection& before, CommandState& state, const CommandContext& context) {
  Selection faces;
  for (const SelectionItem& item : before) {
    if (item.kind == SelectKind::Face) {
      faces.append(item);
    }
  }
  if (!faces.isEmpty()) {
    state.setItems(QStringLiteral("faces"), faces);
    return;
  }
  bool selected = false;
  const Selection start =
      printStartBodies(before, context.queryArray(QStringLiteral("instances")), &selected, context.isolation());
  Selection bodies;
  QStringList seen;
  for (const SelectionItem& item : start) {
    if (!seen.contains(item.owner) && context.bodyShape(item.owner) != nullptr) {
      seen << item.owner;
      bodies.append(item);
    }
  }
  state.setItems(QStringLiteral("bodies"), bodies);
}

// A kept analysis' bodies and faces back in the inputs.
void loadSurfaceTargets(const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
  state.setItems(QStringLiteral("bodies"), bodiesOf(analysis.value(QStringLiteral("bodies")).toArray()));
  Selection faces;
  for (const QJsonValue& face : analysis.value(QStringLiteral("faces")).toArray()) {
    const SelectionItem item = itemOf(face, context);
    if (item.isValid()) {
      faces.append(item);
    }
  }
  state.setItems(QStringLiteral("faces"), faces);
}

// A definition's analysis in the panel: the result area, the log's line
// and the overlay the view draws (its legend titled `title`).
Inspection inspectSurface(const Built& built, const CommandContext& context, const QString& title) {
  Inspection result;
  if (!built.error.isEmpty()) {
    result.error = built.error;
    return result;
  }
  QJsonObject answer;
  const QString error = runSurfaceAnalysis(
      built.def, [&context](const QJsonObject& request, bool slow) { return printQuery(context, request, slow); },
      answer);
  if (!error.isEmpty()) {
    result.error = error;
    return result;
  }
  const BodyNames name = [&context](const QString& uid) { return context.bodyName(uid); };
  const SurfaceColors colors = surfaceColors();
  // The areas, curvatures and points in the design's length unit (mitcad#3449).
  result.text = surfaceAnalysisText(answer, name, colors.scale, colors.zebra, context.lengthUnit());
  result.log = surfaceAnalysisLog(answer, name);
  result.printOverlay = surfaceOverlayJson(built.def, answer, title);
  return result;
}

// A Color Limit's value: none for 0 (the largest magnitude found), else
// more than 0; false for a negative one.
bool colorLimitOf(const CommandState& state, std::optional<double>& limit) {
  const double value = state.value(QStringLiteral("limit"));
  if (!(value >= 0.0) || !std::isfinite(value)) {
    return false;
  }
  limit = value > 0.0 ? std::optional<double>(value) : std::nullopt;
  return true;
}

// The command's common part: OK keeps it in the document as an analysis,
// shown (mitcad#41); the bodies or faces it starts with.
CommandDef surfaceCommand(const QString& type, const QString& tooltip, const QStringList& keywords) {
  CommandDef def;
  def.id = surfaceAnalysisCommand(type);
  def.name = surfaceAnalysisTitle(type);
  def.icon = surfaceAnalysisIcon(type);
  def.tooltip = tooltip;
  def.keywords = keywords;
  def.keepsSection = true;
  def.preselect = [](const Selection& before, CommandState& state, const CommandContext& context) {
    preselectSurfaceTargets(before, state, context);
  };
  return def;
}

Built zebraDefinition(const CommandState& state) {
  QJsonArray bodies;
  QJsonArray faces;
  const QString missing = surfaceTargets(state, bodies, faces);
  if (!missing.isEmpty()) {
    return Built::failure(missing, QStringLiteral("bodies"));
  }
  const double stripes = state.value(QStringLiteral("stripes"));
  if (!(stripes >= 2.0 && stripes <= 200.0)) {
    return Built::failure(QObject::tr("Stripes: from 2 to 200."), QStringLiteral("stripes"));
  }
  const double width = state.value(QStringLiteral("width"));
  if (!(width > 0.0 && width < 100.0)) {
    return Built::failure(QObject::tr("Stripe Width: more than 0 % and less than 100 %."), QStringLiteral("width"));
  }
  const Selection& direction = state.items(QStringLiteral("direction"));
  return Built::of(zebraAnalysisDef(bodies, faces, direction.isEmpty() ? QJsonValue() : refsOf(direction).first(),
                                    direction.isEmpty() ? QString() : direction.first().occurrence,
                                    static_cast<int>(std::lround(stripes)), width / 100.0));
}

CommandDef zebraCommand(const CommandContext& model) {
  CommandDef def = surfaceCommand(
      QStringLiteral("zebra"), QObject::tr("Stripes from a direction over the faces, to see how smoothly they join"),
      {QStringLiteral("zebra"), QStringLiteral("stripes"), QStringLiteral("reflection lines"),
       QStringLiteral("isophotes"), QStringLiteral("continuity"), QStringLiteral("G2"), QStringLiteral("class A"),
       QStringLiteral("surface quality")});
  def.inputs = surfaceTargetInputs(model);
  def.inputs.push_back(
      selectionInput(QStringLiteral("direction"), QObject::tr("Direction"), kPlaneKinds | kAxisKinds, 0, 1)
          .withAccepts(givesPull)
          .withTooltip(QObject::tr("Where the stripes come from: a plane's normal or a line's direction; none: +Z")));
  def.inputs.push_back(valueInput(QStringLiteral("stripes"), QObject::tr("Stripes"), ValueKind::Unitless,
                                  QString::number(kDefaultZebraStripes))
                           .withTooltip(QObject::tr("How many stripes over the half turn from the direction to its "
                                                    "reverse: their density")));
  def.inputs.push_back(valueInput(QStringLiteral("width"), QObject::tr("Stripe Width %"), ValueKind::Unitless,
                                  QString::number(100.0 * kDefaultZebraWidth))
                           .withTooltip(QObject::tr("The dark part of each stripe, in percent")));
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    return inspectSurface(zebraDefinition(state), context, QObject::tr("Zebra"));
  };
  def.build = [](const CommandState& state, const CommandContext&) { return zebraDefinition(state); };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    loadSurfaceTargets(analysis, state, context);
    SelectionItem direction = itemOf(analysis.value(QStringLiteral("direction")), context);
    if (direction.isValid()) {
      direction.occurrence = analysis.value(QStringLiteral("occurrence")).toString();
      state.items(QStringLiteral("direction")) = {direction};
    }
    state.setText(QStringLiteral("stripes"),
                  QString::number(analysis.value(QStringLiteral("stripes")).toInt(kDefaultZebraStripes)));
    state.setText(QStringLiteral("width"),
                  n(100.0 * analysis.value(QStringLiteral("width")).toDouble(kDefaultZebraWidth)));
  };
  return def;
}

Built curvatureDefinition(const CommandState& state) {
  QJsonArray bodies;
  QJsonArray faces;
  const QString missing = surfaceTargets(state, bodies, faces);
  if (!missing.isEmpty()) {
    return Built::failure(missing, QStringLiteral("bodies"));
  }
  std::optional<double> limit;
  if (!colorLimitOf(state, limit)) {
    return Built::failure(QObject::tr("Color Limit: 0 or more."), QStringLiteral("limit"));
  }
  return Built::of(curvatureAnalysisDef(bodies, faces, state.choice(QStringLiteral("kind")), limit));
}

CommandDef curvatureMapCommand(const CommandContext& model) {
  CommandDef def = surfaceCommand(
      QStringLiteral("curvature"), QObject::tr("Faces colored by their curvature, to find bumps, dents and flat spots"),
      {QStringLiteral("curvature"), QStringLiteral("gaussian"), QStringLiteral("mean curvature"),
       QStringLiteral("principal curvature"), QStringLiteral("radius"), QStringLiteral("surface quality")});
  def.inputs = surfaceTargetInputs(model);
  def.inputs.push_back(choiceInput(QStringLiteral("kind"), QObject::tr("Curvature"),
                                   {{QStringLiteral("gaussian"), QStringLiteral("Gaussian")},
                                    {QStringLiteral("mean"), QStringLiteral("Mean")},
                                    {QStringLiteral("maximum"), QStringLiteral("Largest Principal")},
                                    {QStringLiteral("minimum"), QStringLiteral("Smallest Principal")}},
                                   QStringLiteral("gaussian"))
                           .withTooltip(QObject::tr("Gaussian: the two principal curvatures multiplied (1/mm²); "
                                                    "mean, largest or smallest: in 1/mm")));
  def.inputs.push_back(valueInput(QStringLiteral("limit"), QObject::tr("Color Limit"), ValueKind::Unitless,
                                  QStringLiteral("0"))
                           .withTooltip(QObject::tr("The colors reach their full strength at this curvature either "
                                                    "way; 0: at the largest one found")));
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    return inspectSurface(curvatureDefinition(state), context, QObject::tr("Curvature Map"));
  };
  def.build = [](const CommandState& state, const CommandContext&) { return curvatureDefinition(state); };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    loadSurfaceTargets(analysis, state, context);
    const QString kind = analysis.value(QStringLiteral("kind")).toString();
    state.setChoice(QStringLiteral("kind"), kind.isEmpty() ? QStringLiteral("gaussian") : kind);
    state.setText(QStringLiteral("limit"), n(analysis.value(QStringLiteral("limit")).toDouble(0.0), 9));
  };
  return def;
}

Built isocurveDefinition(const CommandState& state) {
  QJsonArray bodies;
  QJsonArray faces;
  const QString missing = surfaceTargets(state, bodies, faces);
  if (!missing.isEmpty()) {
    return Built::failure(missing, QStringLiteral("bodies"));
  }
  const double count = state.value(QStringLiteral("count"));
  if (!(count >= 1.0 && count <= 100.0)) {
    return Built::failure(QObject::tr("Curves per Face: from 1 to 100."), QStringLiteral("count"));
  }
  const bool colored = state.checked(QStringLiteral("curvature"));
  std::optional<double> limit;
  if (colored && !colorLimitOf(state, limit)) {
    return Built::failure(QObject::tr("Color Limit: 0 or more."), QStringLiteral("limit"));
  }
  return Built::of(isocurveAnalysisDef(bodies, faces, static_cast<int>(std::lround(count)), colored, limit));
}

CommandDef isocurveAnalysisCommand(const CommandContext& model) {
  CommandDef def = surfaceCommand(
      QStringLiteral("isocurve"), QObject::tr("The faces' u and v iso curves, to see how their surfaces flow"),
      {QStringLiteral("isocurve"), QStringLiteral("iso curves"), QStringLiteral("isoparametric"),
       QStringLiteral("parameter lines"), QStringLiteral("UV"), QStringLiteral("surface quality")});
  def.inputs = surfaceTargetInputs(model);
  def.inputs.push_back(valueInput(QStringLiteral("count"), QObject::tr("Curves per Face"), ValueKind::Unitless,
                                  QString::number(kDefaultIsocurves))
                           .withTooltip(QObject::tr("How many u and how many v iso curves each face gets: their "
                                                    "density")));
  def.inputs.push_back(checkInput(QStringLiteral("curvature"), QObject::tr("Color by Curvature"), false)
                           .withTooltip(QObject::tr("Each curve colored by the surface's curvature along it")));
  def.inputs.push_back(valueInput(QStringLiteral("limit"), QObject::tr("Color Limit"), ValueKind::Unitless,
                                  QStringLiteral("0"))
                           .withVisible([](const CommandState& state) {
                             return state.checked(QStringLiteral("curvature"));
                           })
                           .withTooltip(QObject::tr("The colors' full strength at this curvature (1/mm) either way; "
                                                    "0: the largest found")));
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    return inspectSurface(isocurveDefinition(state), context, QObject::tr("Isocurve Analysis"));
  };
  def.build = [](const CommandState& state, const CommandContext&) { return isocurveDefinition(state); };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    loadSurfaceTargets(analysis, state, context);
    state.setText(QStringLiteral("count"),
                  QString::number(analysis.value(QStringLiteral("count")).toInt(kDefaultIsocurves)));
    state.setChecked(QStringLiteral("curvature"), analysis.value(QStringLiteral("curvature")).toBool());
    state.setText(QStringLiteral("limit"), n(analysis.value(QStringLiteral("limit")).toDouble(0.0), 9));
  };
  return def;
}

Built environmentDefinition(const CommandState& state) {
  QJsonArray bodies;
  QJsonArray faces;
  const QString missing = surfaceTargets(state, bodies, faces);
  if (!missing.isEmpty()) {
    return Built::failure(missing, QStringLiteral("bodies"));
  }
  return Built::of(environmentAnalysisDef(bodies, faces, state.text(QStringLiteral("image")).trimmed()));
}

CommandDef environmentMapCommand(const CommandContext& model) {
  CommandDef def = surfaceCommand(
      QStringLiteral("environment"),
      QObject::tr("A picture reflected in the faces as the view turns, to judge their smoothness"),
      {QStringLiteral("environment map"), QStringLiteral("reflection"), QStringLiteral("chrome"),
       QStringLiteral("mirror"), QStringLiteral("highlight"), QStringLiteral("surface quality")});
  def.inputs = surfaceTargetInputs(model);
  def.inputs.push_back(textInput(QStringLiteral("image"), QObject::tr("Picture"))
                           .withTooltip(QObject::tr("A picture file reflected in the faces; empty: the studio "
                                                    "picture")));
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    return inspectSurface(environmentDefinition(state), context, QObject::tr("Environment Map"));
  };
  def.build = [](const CommandState& state, const CommandContext&) { return environmentDefinition(state); };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    loadSurfaceTargets(analysis, state, context);
    state.setText(QStringLiteral("image"), analysis.value(QStringLiteral("image")).toString());
  };
  return def;
}

// ---------------------------------------------------------------------------
// Physical Properties (mitcad#1816; app/COMMANDS.md "Physical Properties"):
// several bodies as a summary and a table of rows, equal bodies merged; one
// body (or a row clicked) as its values in three groups, the last, More,
// collapsed unless it was opened earlier in the session.

// A body's or the total's box and counts as the log has written them since
// mitcad#1095: "10 × 20 × 20 mm" along the design's axes and "6 / 12 / 8".
QString boxSizeText(const QJsonObject& value) {
  const QJsonArray size = value.value(QStringLiteral("bbox")).toObject().value(QStringLiteral("size")).toArray();
  if (size.size() != 3) {
    return QString();
  }
  return QStringLiteral("%1 x %2 x %3 mm").arg(n(size[0].toDouble()), n(size[1].toDouble()), n(size[2].toDouble()));
}

QString topologyText(const QJsonObject& value) {
  if (!value.contains(QStringLiteral("faces"))) {
    return QString();
  }
  return QStringLiteral("%1 / %2 / %3")
      .arg(value.value(QStringLiteral("faces")).toInt())
      .arg(value.value(QStringLiteral("edges")).toInt())
      .arg(value.value(QStringLiteral("vertices")).toInt());
}

// The window's title: the components the properties are of, when a
// component was selected (mitcad#1095).
QString propertiesTitle(const QJsonObject& answer) {
  QStringList names;
  for (const QJsonValue& value : answer.value(QStringLiteral("components")).toArray()) {
    names << value.toObject().value(QStringLiteral("name")).toString();
  }
  return names.isEmpty() ? QObject::tr("Properties")
                         : QObject::tr("Properties: %1").arg(names.join(QStringLiteral(", ")));
}

// Off the UI thread: the answer for the window and the log lines the UI
// tests have read since mitcad#1095 and #1110 (each body's volume, mass
// and center by its occurrence; its box and counts, and the total's).
Inspection propertiesInspection(const QJsonObject& answer) {
  QStringList log;
  QStringList boxes;
  const auto boxLine = [&boxes](const QString& name, const QJsonObject& value) {
    QStringList shown;
    const QString box = boxSizeText(value);
    if (!box.isEmpty()) {
      shown << QStringLiteral("Bounding Box %1").arg(box);
    }
    const QString topology = topologyText(value);
    if (!topology.isEmpty()) {
      shown << QStringLiteral("Faces / Edges / Vertices %1").arg(topology);
    }
    if (!shown.isEmpty()) {
      boxes << QStringLiteral("%1: %2").arg(name, shown.join(QStringLiteral(", ")));
    }
  };
  for (const QJsonValue& value : answer.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject body = value.toObject();
    const QString bodyName = body.value(QStringLiteral("name")).toString();
    const QString occurrence = body.value(QStringLiteral("occurrence")).toString();
    const QString name = occurrence.isEmpty() ? bodyName : QStringLiteral("%1 in %2").arg(bodyName, occurrence);
    // The material shown, "No material" and "mass none" for a body without
    // one (mitcad#1817): never a default's.
    const bool noMaterial = body.value(QStringLiteral("no_material")).toBool();
    const QString materialId = body.value(QStringLiteral("material")).toString();
    const QString madeOf = noMaterial ? QStringLiteral("No material")
                                      : body.value(QStringLiteral("material_name")).toString(materialId);
    log << QStringLiteral("%1 volume %2 mass %3 center %4 material %5")
               .arg(name, n(body.value(QStringLiteral("volume")).toDouble()),
                    body.contains(QStringLiteral("mass")) ? n(body.value(QStringLiteral("mass")).toDouble(), 6)
                                                          : QStringLiteral("none"),
                    xyz(body.value(QStringLiteral("center_of_mass"))), madeOf);
    boxLine(name, body);
  }
  boxLine(QStringLiteral("Total"), answer.value(QStringLiteral("total")).toObject());
  Inspection result;
  result.report.insert(QStringLiteral("answer"), answer);
  result.report.insert(QStringLiteral("title"), propertiesTitle(answer));
  result.report.insert(QStringLiteral("boxes"), boxes.join(QStringLiteral("; ")));
  result.log = log.join(QStringLiteral("; "));
  return result;
}

// Whether More is open: kept while MitCad runs (mitcad#1816).
bool g_propertiesMoreOpen = false;

// The row of the table under the pointer, read from the moves the table's
// viewport gets (as the command panel's choices, mitcad#1794: the UI
// tests' moves count as the pointer's): `hovered` with its number, -1
// once the pointer leaves the rows.
class PropertiesRowHover : public QObject {
public:
  PropertiesRowHover(QTreeWidget* table, std::function<void(int)> hovered)
      : QObject(table), m_table(table), m_hovered(std::move(hovered)) {
    table->setMouseTracking(true);
    table->viewport()->setMouseTracking(true);
    table->viewport()->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::MouseMove) {
      const QTreeWidgetItem* item = m_table->itemAt(static_cast<QMouseEvent*>(event)->position().toPoint());
      update(item != nullptr ? item->data(0, Qt::UserRole).toInt() : -1);
    } else if (event->type() == QEvent::Leave || event->type() == QEvent::Hide) {
      update(-1);
    }
    return QObject::eventFilter(watched, event);
  }

private:
  void update(int row) {
    if (row != m_row) {
      m_row = row;
      m_hovered(row);
    }
  }

  QTreeWidget* m_table;
  std::function<void(int)> m_hovered;
  int m_row = -1;
};

using PropertyValues = QVector<QPair<QString, QString>>;

// Label and value rows into a form; a value can be selected and copied.
void addValueRows(QFormLayout* form, const PropertyValues& values, const QString& key) {
  int index = 0;
  for (const auto& [caption, text] : values) {
    auto* value = new QLabel(text);
    value->setObjectName(QStringLiteral("%1_%2").arg(key).arg(index++));
    value->setTextFormat(Qt::PlainText);
    value->setTextInteractionFlags(Qt::TextSelectableByMouse | Qt::TextSelectableByKeyboard);
    value->setWordWrap(true);
    value->setAccessibleName(caption);
    auto* label = new QLabel(caption);
    label->setTextFormat(Qt::PlainText);
    label->setBuddy(value);
    form->addRow(label, value);
  }
}

QFormLayout* valueForm(QWidget* parent) {
  auto* form = new QFormLayout(parent);
  form->setContentsMargins(4, 2, 4, 2);
  form->setHorizontalSpacing(12);
  form->setVerticalSpacing(4);
  form->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
  return form;
}

QLabel* groupHeading(const QString& text, const QString& key) {
  auto* heading = new QLabel(QStringLiteral("<b>%1</b>").arg(text.toHtmlEscaped()));
  heading->setObjectName(key);
  heading->setTextFormat(Qt::RichText);
  return heading;
}

QString valuesLog(const PropertyValues& values) {
  QStringList shown;
  for (const auto& [caption, text] : values) {
    shown << QStringLiteral("%1 %2").arg(caption, text);
  }
  return propertiesLogText(shown.join(QStringLiteral(", ")));
}

// A body's values in their groups (Physical, Place and size, More), with
// the line the log gives them: "<name>: Physical: Material Steel, ...;
// Place and size: ...; More (collapsed): ...".
QWidget* bodyGroups(const PropertiesBody& body, const PropertiesUnits& units, QString& logged) {
  const PropertiesGroups groups = propertiesGroups(body, units);
  auto* widget = new QWidget;
  widget->setObjectName(QStringLiteral("propertiesGroups"));
  auto* layout = new QVBoxLayout(widget);
  layout->setContentsMargins(0, 0, 0, 0);
  layout->setSpacing(2);
  layout->addWidget(groupHeading(QObject::tr("Physical"), QStringLiteral("propertiesPhysical")));
  auto* physical = new QWidget;
  addValueRows(valueForm(physical), groups.physical, QStringLiteral("propertiesPhysical"));
  layout->addWidget(physical);
  layout->addWidget(groupHeading(QObject::tr("Place and size"), QStringLiteral("propertiesPlace")));
  auto* place = new QWidget;
  addValueRows(valueForm(place), groups.place, QStringLiteral("propertiesPlace"));
  layout->addWidget(place);
  // More: rarely needed values, behind a toggle.
  auto* toggle = new QToolButton;
  toggle->setObjectName(QStringLiteral("propertiesMoreToggle"));
  toggle->setText(QObject::tr("More"));
  toggle->setCheckable(true);
  toggle->setChecked(g_propertiesMoreOpen);
  toggle->setAutoRaise(true);
  toggle->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  toggle->setArrowType(g_propertiesMoreOpen ? Qt::DownArrow : Qt::RightArrow);
  QFont bold = toggle->font();
  bold.setBold(true);
  toggle->setFont(bold);
  layout->addWidget(toggle);
  auto* more = new QWidget;
  more->setObjectName(QStringLiteral("propertiesMore"));
  addValueRows(valueForm(more), groups.more, QStringLiteral("propertiesMore"));
  more->setVisible(g_propertiesMoreOpen);
  layout->addWidget(more);
  QObject::connect(toggle, &QToolButton::toggled, more, [toggle, more](bool open) {
    g_propertiesMoreOpen = open;
    toggle->setArrowType(open ? Qt::DownArrow : Qt::RightArrow);
    more->setVisible(open);
    qDebug().noquote() << QStringLiteral("Properties More: %1").arg(open ? QStringLiteral("open")
                                                                         : QStringLiteral("collapsed"));
  });
  logged = QStringLiteral("%1: Physical: %2; Place and size: %3; More (%4): %5")
               .arg(body.name, valuesLog(groups.physical), valuesLog(groups.place),
                    g_propertiesMoreOpen ? QStringLiteral("open") : QStringLiteral("collapsed"), valuesLog(groups.more));
  return widget;
}

// Where a row's bodies are, for the view's highlight (mitcad#1816): each
// placed body as a `body` place.
QJsonArray rowPlaces(const PropertiesReport& report, int row) {
  QJsonArray places;
  if (row < 0 || row >= static_cast<int>(report.rows.size())) {
    return places;
  }
  for (const int i : report.rows[static_cast<std::size_t>(row)]) {
    const PropertiesBody& body = report.bodies[static_cast<std::size_t>(i)];
    QJsonObject place{{QStringLiteral("kind"), QStringLiteral("body")}, {QStringLiteral("body"), body.uid}};
    if (!body.path.isEmpty()) {
      place.insert(QStringLiteral("occurrence"), body.path);
    }
    places.append(place);
  }
  return places;
}

// Takes a layout's items out and deletes their widgets: values shown again.
void clearPropertiesLayout(QLayout* layout) {
  while (QLayoutItem* old = layout->takeAt(0)) {
    delete old->widget();
    delete old;
  }
}

// The Properties window's Units choice (mitcad#2905): the design's units
// (saying which system they are), metric or imperial ones.
QComboBox* propertiesUnitsChoice(PropertiesSystem designSystem) {
  auto* choice = new QComboBox;
  choice->setObjectName(QStringLiteral("propertiesUnits"));
  const QString system =
      designSystem == PropertiesSystem::Imperial ? QObject::tr("Imperial") : QObject::tr("Metric");
  choice->addItem(QObject::tr("Design (%1)").arg(system), static_cast<int>(PropertiesUnitChoice::Design));
  choice->addItem(QObject::tr("Metric"), static_cast<int>(PropertiesUnitChoice::Metric));
  choice->addItem(QObject::tr("Imperial"), static_cast<int>(PropertiesUnitChoice::Imperial));
  choice->setToolTip(QObject::tr("Show the values in the design's units, in metric or in imperial units"));
  choice->setAccessibleName(QObject::tr("Units"));
  return choice;
}

// The Properties window's Decimals choice (mitcad#3189): the design's
// decimals of masses, volumes and areas, Automatic (-1) or 0 to 6.
QComboBox* propertiesDecimalsChoice(std::optional<int> decimals) {
  auto* choice = new QComboBox;
  choice->setObjectName(QStringLiteral("propertiesDecimals"));
  choice->addItem(QObject::tr("Automatic"), -1);
  for (int d = 0; d <= kPropertiesMaxDecimals; ++d) {
    choice->addItem(QString::number(d), d);
  }
  choice->setCurrentIndex(decimals ? std::clamp(*decimals, 0, kPropertiesMaxDecimals) + 1 : 0);
  choice->setToolTip(QObject::tr("Decimals of masses, volumes and areas, saved with the design for its title blocks too"));
  choice->setAccessibleName(QObject::tr("Decimals"));
  return choice;
}

void presentProperties(const Inspection& result, QWidget* window, CommandHost* host, const QString& unit) {
  qDebug().noquote() << QStringLiteral("Physical properties: %1").arg(result.log);
  const QString title = result.report.value(QStringLiteral("title")).toString(QObject::tr("Properties"));
  // What the window shows of the boxes and counts, as before (UI tests,
  // mitcad#1095): "Body1: Bounding Box 10 x 20 x 20 mm, ...; Total: ...".
  qDebug().noquote() << QStringLiteral("Physical properties window \"%1\": %2")
                            .arg(title, result.report.value(QStringLiteral("boxes")).toString());
  QHash<QString, QString> materialNames;
  for (const auto& [id, shown] : physicalMaterials()) {
    materialNames.insert(id, shown);
  }
  const auto report = std::make_shared<PropertiesReport>(
      propertiesReport(result.report.value(QStringLiteral("answer")).toObject(), materialNames));
  // The units the values are shown in: the design's until Units says
  // otherwise (mitcad#2905); a choice only changes what is shown.
  const auto units =
      std::make_shared<PropertiesUnits>(propertiesUnits(PropertiesUnitChoice::Design, unit, report->designSystem));
  // The design's decimals of masses, volumes and areas (mitcad#3189).
  units->decimals = report->decimals;

  QDialog dialog(window);
  dialog.setObjectName(QStringLiteral("physicalPropertiesDialog"));
  dialog.setWindowTitle(title);
  auto* layout = new QVBoxLayout(&dialog);
  auto* unitsRow = new QHBoxLayout;
  auto* unitsLabel = new QLabel(QObject::tr("Units"));
  QComboBox* unitsBox = propertiesUnitsChoice(report->designSystem);
  unitsLabel->setBuddy(unitsBox);
  unitsRow->addWidget(unitsLabel);
  unitsRow->addWidget(unitsBox);
  auto* decimalsLabel = new QLabel(QObject::tr("Decimals"));
  QComboBox* decimalsBox = propertiesDecimalsChoice(report->decimals);
  decimalsLabel->setBuddy(decimalsBox);
  unitsRow->addSpacing(12);
  unitsRow->addWidget(decimalsLabel);
  unitsRow->addWidget(decimalsBox);
  unitsRow->addStretch(1);
  layout->addLayout(unitsRow);
  qDebug().noquote() << QStringLiteral("Properties units: %1").arg(unitsBox->currentText());
  qDebug().noquote() << QStringLiteral("Properties decimals: %1").arg(decimalsBox->currentText());
  auto* content = new QWidget;
  content->setObjectName(QStringLiteral("physicalPropertiesReport"));
  auto* contentLayout = new QVBoxLayout(content);
  contentLayout->setContentsMargins(4, 4, 4, 4);
  // Shows the values again in `units` (a Units choice).
  std::function<void()> refresh;
  if (report->bodies.size() == 1) {
    const auto showBody = [contentLayout, report, units] {
      clearPropertiesLayout(contentLayout);
      QString logged;
      contentLayout->addWidget(groupHeading(report->bodies.front().name, QStringLiteral("propertiesBodyName")));
      contentLayout->addWidget(bodyGroups(report->bodies.front(), *units, logged));
      contentLayout->addStretch(1);
      qDebug().noquote() << QStringLiteral("Properties body: %1").arg(logged);
    };
    showBody();
    refresh = showBody;
    auto* scroll = new QScrollArea;
    scroll->setObjectName(QStringLiteral("physicalPropertiesScroll"));
    scroll->setWidget(content);
    scroll->setWidgetResizable(true);
    layout->addWidget(scroll);
    dialog.resize(420, 420);
  } else {
    // The summary of all the bodies.
    auto* summary = new QWidget;
    summary->setObjectName(QStringLiteral("propertiesSummary"));
    auto* summaryLayout = new QVBoxLayout(summary);
    summaryLayout->setContentsMargins(0, 0, 0, 0);
    contentLayout->addWidget(summary);
    const auto showSummary = [summaryLayout, report, units] {
      clearPropertiesLayout(summaryLayout);
      auto* values = new QWidget;
      const PropertyValues summaryValues = propertiesSummaryValues(report->summary, *units);
      addValueRows(valueForm(values), summaryValues, QStringLiteral("propertiesSummary"));
      summaryLayout->addWidget(values);
      qDebug().noquote() << QStringLiteral("Properties summary: %1").arg(valuesLog(summaryValues));
    };
    showSummary();
    // The table, one row per part.
    auto* table = new QTreeWidget;
    table->setObjectName(QStringLiteral("propertiesTable"));
    table->setRootIsDecorated(false);
    panel::setCompactIndentation(table, panel::Indent::Flat);
    table->setUniformRowHeights(true);
    table->setAlternatingRowColors(true);
    table->setSelectionMode(QAbstractItemView::SingleSelection);
    table->setHeaderLabels(propertiesHeadings());
    table->setAccessibleName(QObject::tr("Bodies"));
    for (int row = 0; row < static_cast<int>(report->rows.size()); ++row) {
      auto* item = new QTreeWidgetItem;
      item->setData(0, Qt::UserRole, row);
      for (const int column : {0, 3, 4}) {
        item->setTextAlignment(column, Qt::AlignRight | Qt::AlignVCenter);
      }
      table->addTopLevelItem(item);
    }
    // The rows' texts; the rows themselves, their bodies and the one
    // chosen stay as they are when the units change.
    const auto showRows = [table, report, units] {
      for (int row = 0; row < table->topLevelItemCount(); ++row) {
        QTreeWidgetItem* item = table->topLevelItem(row);
        const QStringList cells = propertiesRowCells(*report, item->data(0, Qt::UserRole).toInt(), *units);
        for (int column = 0; column < cells.size(); ++column) {
          item->setText(column, cells.at(column));
        }
        qDebug().noquote() << QStringLiteral("Properties row %1: %2")
                                  .arg(row + 1)
                                  .arg(propertiesLogText(cells.join(QStringLiteral(" | "))));
      }
      for (int column = 0; column < table->columnCount(); ++column) {
        table->resizeColumnToContents(column);
      }
    };
    showRows();
    contentLayout->addWidget(table, 1);
    // A row clicked: its (first) body's values below the table.
    auto* details = new QWidget;
    details->setObjectName(QStringLiteral("propertiesDetails"));
    auto* detailsLayout = new QVBoxLayout(details);
    detailsLayout->setContentsMargins(0, 4, 0, 0);
    details->hide();
    auto* scroll = new QScrollArea;
    scroll->setObjectName(QStringLiteral("physicalPropertiesScroll"));
    scroll->setWidget(details);
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);
    contentLayout->addWidget(scroll, 1);
    const auto showDetails = [table, details, detailsLayout, report, units] {
      clearPropertiesLayout(detailsLayout);
      const QList<QTreeWidgetItem*> chosen = table->selectedItems();
      if (chosen.isEmpty()) {
        details->hide();
        return;
      }
      const int row = chosen.front()->data(0, Qt::UserRole).toInt();
      const PropertiesBody& body =
          report->bodies[static_cast<std::size_t>(report->rows[static_cast<std::size_t>(row)].front())];
      QString logged;
      detailsLayout->addWidget(groupHeading(body.name, QStringLiteral("propertiesBodyName")));
      detailsLayout->addWidget(bodyGroups(body, *units, logged));
      detailsLayout->addStretch(1);
      details->show();
      qDebug().noquote() << QStringLiteral("Properties details of row %1: %2").arg(row + 1).arg(logged);
    };
    QObject::connect(table, &QTreeWidget::itemSelectionChanged, details, showDetails);
    refresh = [showSummary, showRows, showDetails] {
      showSummary();
      showRows();
      showDetails();
    };
    if (host != nullptr) {
      new PropertiesRowHover(table, [host, report](int row) {
        host->hoverNoticePlaces(QStringLiteral("properties"), rowPlaces(*report, row), std::vector<BodyDisplay>());
      });
    }
    layout->addWidget(content);
    dialog.resize(680, 520);
  }
  QObject::connect(unitsBox, &QComboBox::currentIndexChanged, &dialog, [unitsBox, units, report, unit, refresh] {
    const std::optional<int> decimals = units->decimals;
    *units = propertiesUnits(static_cast<PropertiesUnitChoice>(unitsBox->currentData().toInt()), unit,
                             report->designSystem);
    units->decimals = decimals;
    qDebug().noquote() << QStringLiteral("Properties units: %1").arg(unitsBox->currentText());
    refresh();
  });
  // Decimals is the design's (mitcad#3189): the values are shown with
  // them at once, and the design keeps them (one undo step), so that its
  // title blocks and exported drawings read the same.
  QObject::connect(decimalsBox, &QComboBox::currentIndexChanged, &dialog, [decimalsBox, units, refresh, host] {
    const int chosen = decimalsBox->currentData().toInt();
    units->decimals = chosen < 0 ? std::nullopt : std::optional<int>(chosen);
    qDebug().noquote() << QStringLiteral("Properties decimals: %1").arg(decimalsBox->currentText());
    refresh();
    if (host != nullptr) {
      host->runCommand({{QStringLiteral("cmd"), QStringLiteral("set_physical_decimals")},
                        {QStringLiteral("decimals"), chosen < 0 ? QJsonValue(QJsonValue::Null) : QJsonValue(chosen)}});
    }
  });
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  auto* copy = buttons->addButton(QObject::tr("Copy"), QDialogButtonBox::ActionRole);
  copy->setObjectName(QStringLiteral("propertiesCopy"));
  copy->setAutoDefault(false);
  copy->setToolTip(QObject::tr("Copy the values as tab-separated text"));
  QObject::connect(copy, &QPushButton::clicked, &dialog, [report, units] {
    const QString text = propertiesCopyText(*report, *units);
    if (QClipboard* clipboard = QGuiApplication::clipboard()) {
      clipboard->setText(text);
    }
    qDebug().noquote() << QStringLiteral("Properties copied: %1 line(s)").arg(text.count(QLatin1Char('\n')) + 1);
  });
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  prepareModal(&dialog);
  execDialog(&dialog);
  if (host != nullptr) {
    host->hoverNoticePlaces(QStringLiteral("properties"), QJsonArray(), std::vector<BodyDisplay>());
  }
}

void showProperties(const CommandContext& context, QWidget* window, const Selection& selection) {
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("properties")}};
  // Materials' temperatures in the unit the user prefers (mitcad#1213).
  request.insert(QStringLiteral("temperature"), GeneralSettings::load().temperatureUnit);
  QJsonArray uids;
  for (const SelectionItem& item : selection) {
    const bool onBody = item.kind == SelectKind::Body || item.kind == SelectKind::Face ||
                        item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex;
    if (onBody && !uids.contains(item.owner)) {
      uids.append(item.owner);
    }
  }
  if (!uids.isEmpty()) {
    request.insert(QStringLiteral("bodies"), uids);
  }
  // A selected component counts its own bodies, sub-components' included,
  // as the occurrence it was picked through places them (mitcad#1095).
  QJsonArray components;
  for (const SelectionItem& item : selection) {
    if (item.kind != SelectKind::Component || (item.owner.isEmpty() && item.occurrence.isEmpty())) {
      continue;
    }
    QJsonObject component;
    if (!item.owner.isEmpty()) {
      component.insert(QStringLiteral("component"), item.owner);
    }
    if (!item.occurrence.isEmpty()) {
      component.insert(QStringLiteral("occurrence"), item.occurrence);
    }
    if (!components.contains(component)) {
      components.append(component);
    }
  }
  if (!components.isEmpty()) {
    request.insert(QStringLiteral("components"), components);
  }
  // Lengths in the design's unit (mitcad#1816).
  const QString unit = context.lengthUnit();
  auto* host = dynamic_cast<CommandHost*>(const_cast<CommandContext*>(&context));
  if (host && host->asynchronousCommands()) {
    host->modelInspectionAsync(QObject::tr("Physical Properties"), window,
        [request](const Document& document) {
          return propertiesInspection(parseObject(document.query(rustStr(compactJson(request)))));
        }, [window, host, unit](const Inspection& result, const CommandHost::AsyncResult& outcome) {
          if (outcome.succeeded()) {
            presentProperties(result, window, host, unit);
          } else if (!outcome.cancelled) {
            qWarning().noquote() << "Physical properties:" << outcome.error;
          }
        });
    return;
  }
  try {
    presentProperties(propertiesInspection(context.queryObject(request)), window, host, unit);
  } catch (const std::exception& e) {
    qWarning().noquote() << "Physical properties:" << e.what();
  }
}

// ---------------------------------------------------------------------------
// Minimum Distance (mitcad#2519; app/COMMANDS.md "Minimum Distance"): the
// smallest distance between two selections, drawn as a line between the
// closest points with its value, kept in the document as Draft Analysis is
// and measured again whenever the model changes; with a clearance, the line
// is marked when the selections come closer than it.

const QString kDistanceFilter = QStringLiteral("filter");
const QString kDistanceBodies = QStringLiteral("bodies");
const QString kDistanceGeometry = QStringLiteral("geometry");
const QString kCheckClearance = QStringLiteral("check_clearance");
const QString kClearance = QStringLiteral("clearance");

bool distanceGeometry(const CommandState& state) { return state.choice(kDistanceFilter) == kDistanceGeometry; }

// The selection inputs of the filter chosen: bodies and components, or
// faces, edges and vertices.
QString firstInput(const CommandState& state) {
  return distanceGeometry(state) ? QStringLiteral("first_geometry") : QStringLiteral("first");
}

QString secondInput(const CommandState& state) {
  return distanceGeometry(state) ? QStringLiteral("second_geometry") : QStringLiteral("second");
}

// The panel's values as an analysis' definition, or what is wrong.
Built distanceDefinition(const CommandState& state) {
  const QJsonArray first = distancePicks(state.items(firstInput(state)));
  if (first.isEmpty()) {
    return Built::failure(QObject::tr("Select the first selection."), firstInput(state));
  }
  const QJsonArray second = distancePicks(state.items(secondInput(state)));
  if (second.isEmpty()) {
    return Built::failure(QObject::tr("Select the second selection."), secondInput(state));
  }
  std::optional<double> clearance;
  if (state.checked(kCheckClearance)) {
    const double value = state.value(kClearance);
    if (!(value > 0.0) || !std::isfinite(value)) {
      return Built::failure(QObject::tr("Clearance: more than 0 mm."), kClearance);
    }
    clearance = value;
  }
  return Built::of(minimumDistanceDef(first, second, clearance));
}

CommandDef minimumDistanceCommand() {
  CommandDef def;
  def.id = QStringLiteral("inspect.minimum_distance");
  def.name = QObject::tr("Minimum Distance");
  def.icon = QStringLiteral("minimum-distance");
  def.tooltip = QObject::tr("Smallest distance between two selections, kept and updated, with a clearance");
  def.keywords = {QStringLiteral("clearance"), QStringLiteral("gap"),      QStringLiteral("closest"),
                  QStringLiteral("distance"),  QStringLiteral("proximity"), QStringLiteral("min distance")};
  // OK keeps it in the document as an analysis, shown (mitcad#41).
  def.keepsSection = true;
  const SelectFilter bodies = SelectKind::Body | SelectKind::Component;
  const SelectFilter geometry = SelectKind::Face | SelectKind::Edge | SelectKind::Vertex;
  const auto onBodies = [](const CommandState& state) { return !distanceGeometry(state); };
  def.inputs = {
      choiceInput(kDistanceFilter, QObject::tr("Selection Filter"),
                  {{kDistanceBodies, QStringLiteral("Bodies and Components")},
                   {kDistanceGeometry, QStringLiteral("Faces, Edges and Vertices")}},
                  kDistanceBodies),
      selectionInput(QStringLiteral("first"), QObject::tr("Selection 1"), bodies, 1, 0)
          .withVisible(onBodies)
          .withTooltip(QObject::tr("Bodies and components measured from: a click adds or removes one")),
      selectionInput(QStringLiteral("second"), QObject::tr("Selection 2"), bodies, 1, 0)
          .withVisible(onBodies)
          .withTooltip(QObject::tr("Bodies and components measured to: a click adds or removes one")),
      selectionInput(QStringLiteral("first_geometry"), QObject::tr("Selection 1"), geometry, 1, 0)
          .withVisible(distanceGeometry)
          .withTooltip(QObject::tr("Faces, edges and vertices measured from")),
      selectionInput(QStringLiteral("second_geometry"), QObject::tr("Selection 2"), geometry, 1, 0)
          .withVisible(distanceGeometry)
          .withTooltip(QObject::tr("Faces, edges and vertices measured to")),
      checkInput(kCheckClearance, QObject::tr("Check Clearance"), false)
          .withTooltip(QObject::tr("Mark the selections when they come closer than the clearance")),
      valueInput(kClearance, QObject::tr("Clearance"), ValueKind::Length, QStringLiteral("1 mm"))
          .withVisible([](const CommandState& state) { return state.checked(kCheckClearance); })
          .withTooltip(QObject::tr("Closer than this, the line is drawn as a problem")),
  };
  // The selection's first item to measure from and the others to measure
  // to: bodies and components, else faces, edges and vertices.
  def.preselect = [](const Selection& before, CommandState& state, const CommandContext&) {
    Selection parts;
    Selection picks;
    for (const SelectionItem& item : before) {
      if (item.kind == SelectKind::Body || item.kind == SelectKind::Component) {
        parts.append(item);
      } else if (item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex) {
        picks.append(item);
      }
    }
    const bool onGeometry = parts.isEmpty() && !picks.isEmpty();
    state.setChoice(kDistanceFilter, onGeometry ? kDistanceGeometry : kDistanceBodies);
    const Selection& start = onGeometry ? picks : parts;
    if (!start.isEmpty()) {
      state.setItems(firstInput(state), {start.first()});
      state.setItems(secondInput(state), start.mid(1));
    }
  };
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    Inspection result;
    const Built built = distanceDefinition(state);
    if (!built.error.isEmpty()) {
      result.error = built.error;
      return result;
    }
    QJsonObject answer;
    const QString error = runMinimumDistance(
        built.def, [&context](const QJsonObject& request, bool slow) { return printQuery(context, request, slow); },
        answer);
    if (!error.isEmpty()) {
      result.error = error;
      return result;
    }
    // The swatch in the panel's colors; the view draws the line in the
    // view's (CommandHost::showPrintAnalysis).
    const std::array<QColor, 2> colors = {themeColor(ColorRole::PreviewTarget), themeColor(ColorRole::Interference)};
    // The distance, the closest points and the view's label in the design's
    // length unit (mitcad#3391).
    const QString unit = context.lengthUnit();
    result.text = minimumDistanceText(
        answer, [&context](double millimetres) { return lengthText(millimetres, context); }, colors, unit);
    result.log = minimumDistanceLog(answer);
    result.printOverlay = minimumDistanceOverlayJson(answer, QObject::tr("Minimum Distance"), unit);
    return result;
  };
  // OK keeps it (add_analysis, or edit_analysis of the one edited;
  // CommandSession::keepAnalysis).
  def.build = [](const CommandState& state, const CommandContext&) { return distanceDefinition(state); };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    // Faces, edges or vertices among the picks: the filter that shows them.
    bool named = false;
    for (const char* side : {"first", "second"}) {
      for (const QJsonValue& pick : analysis.value(QLatin1String(side)).toArray()) {
        const QJsonObject fields = pick.toObject();
        named = named || fields.contains(QStringLiteral("face")) || fields.contains(QStringLiteral("edge")) ||
                fields.contains(QStringLiteral("vertex"));
      }
    }
    state.setChoice(kDistanceFilter, named ? kDistanceGeometry : kDistanceBodies);
    const auto itemsOf = [&context](const QJsonArray& picks) {
      Selection items;
      for (const QJsonValue& value : picks) {
        const QJsonObject pick = value.toObject();
        SelectionItem item = distancePickItem(pick);
        if (!item.isValid() && pick.value(QStringLiteral("occurrence")).isString()) {
          // A component, as the occurrence it was picked through places it.
          const QString path = pick.value(QStringLiteral("occurrence")).toString();
          item = SelectionItem{SelectKind::Component, occurrenceComponent(path, context), QString(), QString()};
          item.occurrence = path;
        }
        if (item.isValid()) {
          items.append(item);
        }
      }
      return items;
    };
    state.setItems(firstInput(state), itemsOf(analysis.value(QStringLiteral("first")).toArray()));
    state.setItems(secondInput(state), itemsOf(analysis.value(QStringLiteral("second")).toArray()));
    const std::optional<double> clearance = clearanceOf(analysis);
    state.setChecked(kCheckClearance, clearance.has_value());
    if (clearance) {
      state.setText(kClearance, QStringLiteral("%1 mm").arg(n(*clearance)));
    }
  };
  return def;
}

// ---------------------------------------------------------------------------
// Accessibility Analysis (mitcad#2638; app/COMMANDS.md "Accessibility
// Analysis"): the bodies' faces by whether a tool reaches them from a
// direction or a plane, the rest of the design in the way, kept in the
// document as Draft Analysis is.

const QString kAccessMethod = QStringLiteral("method");
const QString kAccessDirection = QStringLiteral("direction");
const QString kAccessPlane = QStringLiteral("plane");
const QString kAccessObstacles = QStringLiteral("obstacles");
const QString kAccessVisible = QStringLiteral("visible");
const QString kAccessSelected = QStringLiteral("selected");
const QString kAccessObstacleItems = QStringLiteral("obstacle_items");

bool accessByPlane(const CommandState& state) { return state.choice(kAccessMethod) == kAccessPlane; }

bool accessBySelection(const CommandState& state) { return state.choice(kAccessObstacles) == kAccessSelected; }

// The panel's values as an analysis' definition, or what is wrong.
Built accessibilityDefinition(const CommandState& state) {
  QJsonArray bodies;
  for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
    if (!bodies.contains(item.owner)) {
      bodies.append(item.owner);
    }
  }
  if (bodies.isEmpty()) {
    return Built::failure(QObject::tr("Select the bodies."), QStringLiteral("bodies"));
  }
  const bool byPlane = accessByPlane(state);
  const Selection& reference = state.items(byPlane ? kAccessPlane : kAccessDirection);
  if (byPlane && reference.isEmpty()) {
    return Built::failure(QObject::tr("Select the plane the tool comes from."), kAccessPlane);
  }
  const double radius = state.value(QStringLiteral("tool_radius"));
  if (!(radius >= 0.0) || !std::isfinite(radius)) {
    return Built::failure(QObject::tr("Tool Radius: 0 mm or more."), QStringLiteral("tool_radius"));
  }
  std::optional<QJsonArray> obstacles;
  if (accessBySelection(state)) {
    // Bodies and components; an empty selection: only the analysed bodies.
    obstacles = distancePicks(state.items(kAccessObstacleItems));
  }
  return Built::of(accessibilityAnalysisDef(bodies, byPlane, reference.isEmpty() ? QJsonValue() : refsOf(reference).first(),
                                            reference.isEmpty() ? QString() : reference.first().occurrence,
                                            !byPlane && state.checked(QStringLiteral("flip")), radius, obstacles));
}

CommandDef accessibilityAnalysisCommand(const CommandContext& model) {
  CommandDef def;
  def.id = QStringLiteral("inspect.accessibility_analysis");
  def.name = QObject::tr("Accessibility Analysis");
  def.icon = QStringLiteral("accessibility-analysis");
  def.tooltip = QObject::tr("Faces colored by whether a tool reaches them from a direction or a plane");
  def.keywords = {QStringLiteral("accessibility"), QStringLiteral("reach"),    QStringLiteral("reachable"),
                  QStringLiteral("line of sight"), QStringLiteral("tool access"), QStringLiteral("nozzle"),
                  QStringLiteral("probe"),         QStringLiteral("laser")};
  // OK keeps it in the document as an analysis, shown (mitcad#41).
  def.keepsSection = true;
  const auto byDirection = [](const CommandState& state) { return !accessByPlane(state); };
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Bodies"), SelectKind::Body, 1, 0)
          .withAccepts([&model](const SelectionItem& item) { return printable(model.bodyShape(item.owner)); })
          .withTooltip(QObject::tr("The bodies whose faces are checked: a click adds or removes one")),
      choiceInput(kAccessMethod, QObject::tr("Method"),
                  {{kAccessDirection, QStringLiteral("Direction")}, {kAccessPlane, QStringLiteral("Plane")}},
                  kAccessDirection)
          .withTooltip(QObject::tr("Whether the tool comes from far away along a direction or from a plane")),
      selectionInput(kAccessDirection, QObject::tr("Direction"), kPlaneKinds | kAxisKinds, 0, 1)
          .withAccepts(givesPull)
          .withVisible(byDirection)
          .withTooltip(QObject::tr("A plane or face (its normal), an axis, an edge or a sketch line towards the tool; "
                                   "none: +Z")),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
          .withVisible(byDirection)
          .withTooltip(QObject::tr("The tool comes from the other way")),
      selectionInput(kAccessPlane, QObject::tr("Plane"), kPlaneKinds, 0, 1)
          .withAccepts(isPlanar)
          .withVisible(accessByPlane)
          .withTooltip(QObject::tr("The plane the tool comes from, on either side of it")),
      valueInput(QStringLiteral("tool_radius"), QObject::tr("Tool Radius"), ValueKind::Length,
                 QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("A ball of this radius must reach the face; 0: a ray")),
      choiceInput(kAccessObstacles, QObject::tr("Obstacles"),
                  {{kAccessVisible, QStringLiteral("All Visible")}, {kAccessSelected, QStringLiteral("Selected")}},
                  kAccessVisible)
          .withTooltip(QObject::tr("What is in the tool's way besides the checked bodies")),
      selectionInput(kAccessObstacleItems, QObject::tr("Obstacle Bodies"), SelectKind::Body | SelectKind::Component,
                     0, 0)
          .withVisible(accessBySelection)
          .withTooltip(QObject::tr("Bodies and components in the tool's way: a click adds or removes one")),
  };
  // The bodies the selection stands for, else every shown body (with
  // Isolate on, those it leaves shown: mitcad#2490), as Draft Analysis
  // starts.
  def.preselect = [](const Selection& before, CommandState& state, const CommandContext& context) {
    bool selected = false;
    const Selection start =
        printStartBodies(before, context.queryArray(QStringLiteral("instances")), &selected, context.isolation());
    Selection bodies;
    QStringList seen;
    for (const SelectionItem& item : start) {
      if (!seen.contains(item.owner) && printable(context.bodyShape(item.owner))) {
        seen << item.owner;
        bodies.append(item);
      }
    }
    state.setItems(QStringLiteral("bodies"), bodies);
  };
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    Inspection result;
    const Built built = accessibilityDefinition(state);
    if (!built.error.isEmpty()) {
      result.error = built.error;
      return result;
    }
    QJsonObject answer;
    const QString error = runAccessibilityAnalysis(
        built.def, [&context](const QJsonObject& request, bool slow) { return printQuery(context, request, slow); },
        answer);
    if (!error.isEmpty()) {
      result.error = error;
      return result;
    }
    const BodyNames name = [&context](const QString& uid) { return context.bodyName(uid); };
    // The swatches in the panel's colors; the view draws the classes in the
    // view's (CommandHost::showPrintAnalysis): accessible in Draft
    // Analysis' blue, partly in its violet, not in its raspberry.
    const AccessColors colors = {themeColor(ColorRole::DraftPositive), themeColor(ColorRole::DraftNegative),
                                 themeColor(ColorRole::DraftUnder)};
    const QString unit = context.lengthUnit(); // mitcad#3449
    result.text = accessibilityAnalysisText(answer, name, colors, unit);
    accessibilityRows(answer, name, colors, result, unit);
    result.log = accessibilityAnalysisLog(answer, name);
    result.printOverlay = accessibilityOverlayJson(answer, QObject::tr("Accessibility Analysis"));
    return result;
  };
  // OK keeps it (add_analysis, or edit_analysis of the one edited;
  // CommandSession::keepAnalysis).
  def.build = [](const CommandState& state, const CommandContext&) { return accessibilityDefinition(state); };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("bodies"), bodiesOf(analysis.value(QStringLiteral("bodies")).toArray()));
    const bool byPlane = accessibilityPlaneMethod(analysis);
    state.setChoice(kAccessMethod, byPlane ? kAccessPlane : kAccessDirection);
    SelectionItem reference = itemOf(analysis.value(byPlane ? kAccessPlane : kAccessDirection), context);
    if (reference.isValid()) {
      reference.occurrence = analysis.value(QStringLiteral("occurrence")).toString();
      state.items(byPlane ? kAccessPlane : kAccessDirection) = {reference};
    }
    state.setChecked(QStringLiteral("flip"), analysis.value(QStringLiteral("flip")).toBool());
    state.setText(QStringLiteral("tool_radius"), QStringLiteral("%1 mm").arg(n(accessibilityToolRadiusOf(analysis))));
    const QJsonValue obstacles = analysis.value(kAccessObstacles);
    state.setChoice(kAccessObstacles, obstacles.isArray() ? kAccessSelected : kAccessVisible);
    Selection items;
    for (const QJsonValue& value : obstacles.toArray()) {
      const QJsonObject pick = value.toObject();
      SelectionItem item = distancePickItem(pick);
      if (!item.isValid() && pick.value(QStringLiteral("occurrence")).isString()) {
        // A component, as the occurrence it was picked through places it.
        const QString path = pick.value(QStringLiteral("occurrence")).toString();
        item = SelectionItem{SelectKind::Component, occurrenceComponent(path, context), QString(), QString()};
        item.occurrence = path;
      }
      if (item.isValid()) {
        items.append(item);
      }
    }
    state.setItems(kAccessObstacleItems, items);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Thickness Analysis (mitcad#2639; app/COMMANDS.md "Thickness Analysis"):
// every face of the bodies colored by the wall behind it, from the rays
// Print Analysis casts, the walls under a minimum and over a maximum
// marked (the design's Plastic Rules' limits by default), kept in the
// document as Draft Analysis is (ThicknessAnalysis.hpp).

// The panel's values as an analysis' definition, or what is wrong.
Built thicknessDefinition(const CommandState& state) {
  // Each body once, in the order picked.
  QJsonArray bodies;
  for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
    if (!bodies.contains(item.owner)) {
      bodies.append(item.owner);
    }
  }
  if (bodies.isEmpty()) {
    return Built::failure(QObject::tr("Select the bodies."), QStringLiteral("bodies"));
  }
  const bool rules = state.checked(QStringLiteral("rules"));
  double minimum = 0.0;
  double maximum = 0.0;
  if (!rules) {
    minimum = state.value(QStringLiteral("minimum"));
    if (!(minimum > 0.0 && std::isfinite(minimum))) {
      return Built::failure(QObject::tr("Minimum: more than 0 mm."), QStringLiteral("minimum"));
    }
    maximum = state.value(QStringLiteral("maximum"));
    if (!(maximum >= 0.0 && std::isfinite(maximum))) {
      return Built::failure(QObject::tr("Maximum: 0 mm or more."), QStringLiteral("maximum"));
    }
    if (maximum > 0.0 && maximum <= minimum) {
      return Built::failure(QObject::tr("Maximum: more than the minimum, or 0 for none."),
                            QStringLiteral("maximum"));
    }
  }
  const bool limits = state.choice(QStringLiteral("scale")) == QStringLiteral("limits");
  return Built::of(thicknessAnalysisDef(bodies, rules, minimum, maximum, limits));
}

CommandDef thicknessAnalysisCommand(const CommandContext& model) {
  CommandDef def;
  def.id = QStringLiteral("inspect.thickness_analysis");
  def.name = QObject::tr("Thickness Analysis");
  def.icon = QStringLiteral("thickness-analysis");
  def.tooltip = QObject::tr("Faces colored by the wall thickness behind them, thin and thick walls marked");
  def.keywords = {QStringLiteral("thickness"), QStringLiteral("wall thickness"), QStringLiteral("thin wall"),
                  QStringLiteral("thick wall"), QStringLiteral("sink mark"), QStringLiteral("molding"),
                  QStringLiteral("casting"), QStringLiteral("plastic")};
  // OK keeps it in the document as an analysis, shown (mitcad#41).
  def.keepsSection = true;
  def.changesNoDesign = true;
  const auto own = [](const CommandState& state) { return !state.checked(QStringLiteral("rules")); };
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Bodies"), SelectKind::Body, 0, 0)
          .withAccepts([&model](const SelectionItem& item) { return model.bodyShape(item.owner) != nullptr; })
          .withTooltip(QObject::tr("Bodies whose every face is analysed: a click on a body adds or removes it")),
      checkInput(QStringLiteral("rules"), QObject::tr("Limits from Plastic Rules"), true)
          .withTooltip(QObject::tr("The design's Plastic Rules give the limits; else 0.8 mm and no maximum")),
      valueInput(QStringLiteral("minimum"), QObject::tr("Minimum"), ValueKind::Length,
                 QStringLiteral("%1 mm").arg(n(kDefaultThicknessMinimum)))
          .withStepMinimum(0.0, true)
          .withVisible(own)
          .withTooltip(QObject::tr("Walls thinner than this are marked")),
      valueInput(QStringLiteral("maximum"), QObject::tr("Maximum"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0, false)
          .withVisible(own)
          .withTooltip(QObject::tr("Walls thicker than this are marked; 0: none")),
      choiceInput(QStringLiteral("scale"), QObject::tr("Color Scale"),
                  {{QStringLiteral("found"), QStringLiteral("Thinnest to Thickest")},
                   {QStringLiteral("limits"), QStringLiteral("Minimum to Maximum")}},
                  QStringLiteral("found"))
          .withTooltip(QObject::tr("What the colors run between: the walls found, or the limits")),
  };
  // The bodies the selection stands for, or every shown body (with Isolate
  // on, those it leaves shown: mitcad#2490), as Draft Analysis starts.
  def.preselect = [](const Selection& before, CommandState& state, const CommandContext& context) {
    bool selected = false;
    const Selection start =
        printStartBodies(before, context.queryArray(QStringLiteral("instances")), &selected, context.isolation());
    Selection bodies;
    QStringList seen;
    for (const SelectionItem& item : start) {
      if (!seen.contains(item.owner) && context.bodyShape(item.owner) != nullptr) {
        seen << item.owner;
        bodies.append(item);
      }
    }
    state.setItems(QStringLiteral("bodies"), bodies);
  };
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    Inspection result;
    const Built built = thicknessDefinition(state);
    if (!built.error.isEmpty()) {
      result.error = built.error;
      return result;
    }
    QJsonObject answer;
    const QString error = runThicknessAnalysis(
        built.def, [&context](const QJsonObject& request, bool slow) { return printQuery(context, request, slow); },
        answer);
    if (!error.isEmpty()) {
      result.error = error;
      return result;
    }
    const BodyNames name = [&context](const QString& uid) { return context.bodyName(uid); };
    // The swatches in the panel's colors; the view draws the faces in the
    // view's (CommandHost::showPrintAnalysis).
    ThicknessColors colors = thicknessColors(false);
    colors.thin = themeColor(ColorRole::PrintThin);
    result.text = thicknessAnalysisText(answer, name, colors, context.lengthUnit()); // mitcad#3449
    result.log = thicknessAnalysisLog(answer, name);
    result.printOverlay = thicknessOverlayJson(answer, QObject::tr("Thickness Analysis"));
    return result;
  };
  // OK keeps it (add_analysis, or edit_analysis of the one edited;
  // CommandSession::keepAnalysis).
  def.build = [](const CommandState& state, const CommandContext&) { return thicknessDefinition(state); };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext&) {
    state.setItems(QStringLiteral("bodies"), bodiesOf(analysis.value(QStringLiteral("bodies")).toArray()));
    const bool rules = thicknessRulesOf(analysis);
    state.setChecked(QStringLiteral("rules"), rules);
    const double minimum = thicknessMinimumOf(analysis);
    state.setText(QStringLiteral("minimum"),
                  QStringLiteral("%1 mm").arg(n(minimum > 0.0 ? minimum : kDefaultThicknessMinimum)));
    state.setText(QStringLiteral("maximum"), QStringLiteral("%1 mm").arg(n(thicknessMaximumOf(analysis))));
    state.setChoice(QStringLiteral("scale"),
                    thicknessScaleLimitsOf(analysis) ? QStringLiteral("limits") : QStringLiteral("found"));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Check Geometry (mitcad#3113; app/COMMANDS.md "Check Geometry"): what is
// wrong with the picked solid and surface bodies' B-rep, each finding a
// row that paints what it is about while the pointer is over it and frames
// it when clicked (CheckGeometry.hpp). Read only: nothing is kept, the
// design is untouched.

// The check, which reads every face of large bodies and compares their
// pairs for crossing: in the window as a model job with the progress and
// its Cancel, as Interference runs; a cancel throws ComputationCancelled,
// which the panel shows as a cancelled inspection.
QJsonObject checkGeometryJob(const CommandContext& context, const QJsonObject& request) {
  if (const auto* host = dynamic_cast<const CommandHost*>(&context)) {
    return const_cast<CommandHost*>(host)->jobQuery(request, QObject::tr("Checking the bodies' geometry"));
  }
  return context.queryObject(request);
}

CommandDef checkGeometryCommand(const CommandContext& model) {
  CommandDef def;
  def.id = QStringLiteral("inspect.check_geometry");
  def.name = QObject::tr("Check Geometry");
  def.icon = QStringLiteral("check-geometry");
  def.tooltip = QObject::tr("Finds openings, gaps, small, collapsed, crossing and turned faces and edges");
  def.keywords = {QStringLiteral("check"),        QStringLiteral("validity"),     QStringLiteral("defect"),
                  QStringLiteral("repair"),       QStringLiteral("free edge"),    QStringLiteral("gap"),
                  QStringLiteral("non-manifold"), QStringLiteral("sliver"),       QStringLiteral("micro edge"),
                  QStringLiteral("self-intersection"), QStringLiteral("normals"), QStringLiteral("orientation")};
  def.changesNoDesign = true;
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Bodies"), SelectKind::Body, 1, 0)
          .withoutMeshes()
          .withAccepts([&model](const SelectionItem& item) { return model.bodyShape(item.owner) != nullptr; })
          .withTooltip(QObject::tr("The solid and surface bodies to check: a click on a body adds or removes it")),
      valueInput(QStringLiteral("gap"), QObject::tr("Gap Search"), ValueKind::Length,
                 QStringLiteral("%1 mm").arg(n(kDefaultCheckGap)))
          .withSameLengthDefault()
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Free edges at most this far apart are listed as a gap")),
      valueInput(QStringLiteral("small"), QObject::tr("Small Geometry"), ValueKind::Length,
                 QStringLiteral("%1 mm").arg(n(kDefaultCheckSmall)))
          .withSameLengthDefault()
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Edges shorter and faces narrower than this are listed as small")),
      checkInput(QStringLiteral("intersections"), QObject::tr("Crossing Faces"), true)
          .withTooltip(QObject::tr("Also looks for faces that cross each other, the slowest part of the check")),
  };
  def.enabled = [&model] { return hasBodies(model); };
  // The bodies the selection has, or those of its faces, edges and
  // vertices; none: the panel waits for a pick.
  def.preselect = [](const Selection& before, CommandState& state, const CommandContext& context) {
    Selection bodies;
    QStringList seen;
    for (const SelectionItem& item : before) {
      const bool takes = item.kind == SelectKind::Body || item.kind == SelectKind::Face ||
                         item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex;
      const QString key = item.owner + QLatin1Char('@') + item.occurrence;
      if (!takes || item.owner.isEmpty() || seen.contains(key) || context.bodyShape(item.owner) == nullptr) {
        continue;
      }
      seen << key;
      bodies.append(SelectionItem{SelectKind::Body, item.owner, QString(), QString(), item.occurrence});
    }
    state.setItems(QStringLiteral("bodies"), bodies);
  };
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    Inspection result;
    const QJsonArray bodies = checkGeometryBodies(state.items(QStringLiteral("bodies")));
    if (bodies.isEmpty()) {
      result.error = QObject::tr("Select the solid or surface bodies to check.");
      result.asks = true;
      return result;
    }
    const double gap = state.value(QStringLiteral("gap"));
    if (!(gap >= 0.0 && std::isfinite(gap))) {
      result.error = QObject::tr("Gap Search: 0 mm or more.");
      return result;
    }
    const double small = state.value(QStringLiteral("small"));
    if (!(small >= 0.0 && std::isfinite(small))) {
      result.error = QObject::tr("Small Geometry: 0 mm or more.");
      return result;
    }
    const QJsonObject answer = checkGeometryJob(
        context, checkGeometryQuery(bodies, gap, small, state.checked(QStringLiteral("intersections"))));
    const QJsonValue error = answer.value(QStringLiteral("error"));
    if (error.isString()) {
      result.error = userText(error.toString()); // in plain words (mitcad#1612)
      return result;
    }
    const QString unit = context.lengthUnit();
    result.text = checkGeometryText(answer, unit);
    result.log = checkGeometryLog(answer);
    checkGeometryRows(answer, unit, result);
    return result;
  };
  return def;
}

} // namespace

void registerInspectCommands(CommandRegistry& registry, const CommandContext& context,
                             QWidget* window, std::function<Selection()> selection) {
  registry.add(measureCommand());
  registry.add(interferenceCommand(context));
  registry.add(sectionCommand());
  registry.add(printAnalysisCommand(context));
  registry.add(draftAnalysisCommand(context)); // mitcad#2166
  registry.add(pointCloudDeviationCommand()); // mitcad#2240
  registry.add(minRadiusCommand(context));    // mitcad#2518
  registry.add(continuityAnalysisCommand(context)); // mitcad#2521
  registry.add(minimumDistanceCommand());           // mitcad#2519
  // Surface quality analyses (mitcad#2517).
  registry.add(zebraCommand(context));
  registry.add(curvatureMapCommand(context));
  registry.add(isocurveAnalysisCommand(context));
  registry.add(environmentMapCommand(context));
  registry.add(curvatureCombCommand());       // mitcad#2520
  registry.add(accessibilityAnalysisCommand(context)); // mitcad#2638
  registry.add(thicknessAnalysisCommand(context)); // mitcad#2639
  registry.add(checkGeometryCommand(context));     // mitcad#3113

  CommandDef properties;
  properties.id = QStringLiteral("inspect.properties");
  properties.name = QObject::tr("Physical Properties");
  properties.icon = QStringLiteral("properties");
  properties.tooltip = QObject::tr("Mass, volume, size and counts of the selected bodies or components");
  properties.kind = CommandDef::Kind::Action;
  properties.keywords = {QStringLiteral("mass"), QStringLiteral("weight"), QStringLiteral("center of mass"),
                         QStringLiteral("inertia")};
  properties.enabled = [&context] { return hasBodies(context); };
  properties.run = [&context, window, selection] { showProperties(context, window, selection()); };
  registry.add(properties);
}

} // namespace mitcad
