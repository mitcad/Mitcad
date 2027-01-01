// SPDX-License-Identifier: MIT
// The INSPECT group of the SOLID tab (U4): Measure, Interference, Section
// Analysis, Print Analysis, Draft Analysis (mitcad#2166), Point Cloud
// Deviation (mitcad#2240), Minimum Radius (mitcad#2518), Continuity
// Analysis (mitcad#2521), Minimum Distance (mitcad#2519), Thickness
// Analysis (mitcad#2639), Check Geometry (mitcad#3113), Symmetry Check
// (mitcad#3867) and Physical Properties, on the model's analysis queries
// (reference/construction-measure.md, "Physical Properties", "Measure", "Print analysis").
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
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <set>
#include <utility>
#include <vector>

#include <QApplication>
#include <QByteArray>
#include <QCheckBox>
#include <QClipboard>
#include <QComboBox>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QElapsedTimer>
#include <QEvent>
#include <QFont>
#include <QFormLayout>
#include <QGridLayout>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QMouseEvent>
#include <QPushButton>
#include <QRadioButton>
#include <QScrollArea>
#include <QSet>
#include <QSettings>
#include <QSignalBlocker>
#include <QSizePolicy>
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
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Standard_Failure.hxx>
#include <GProp_GProps.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../files/Print3d.hpp"
#include "../forms/FormData.hpp"
#include "../framework/AlignedValues.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/Appearances.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/ExpressionCheck.hpp"
#include "../framework/Json.hpp"
#include "../framework/KeyNames.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/MeasureCurves.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelShapes.hpp"
#include "../framework/Numbers.hpp"
#include "../framework/OpeningEdges.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "../sketch/SketchChains.hpp"
#include "../sketch/SketchModel.hpp"
#include "../view/OriginPlaneNames.hpp"
#include "AccessibilityAnalysis.hpp"
#include "CheckGeometry.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "ContinuityAnalysis.hpp"
#include "CurvatureCombCommand.hpp"
#include "DraftAnalysis.hpp"
#include "AcceptOverlapDialog.hpp"
#include "InterferenceMotion.hpp"
#include "InterferenceMotionInputs.hpp"
#include "InterferenceResult.hpp"
#include "MinRadiusAnalysis.hpp"
#include "MinimumDistance.hpp"
#include "PointCloudDeviation.hpp"
#include "PrintAnalysis.hpp"
#include "PropertiesReport.hpp"
#include "SurfaceAnalysis.hpp"
#include "SymmetryCheck.hpp"
#include "SurfaceTypeAnalysis.hpp"
#include "ThicknessAnalysis.hpp"
#include "ThreadOfFace.hpp"
#include "ToleranceStack.hpp"
#include "MeasureSets.hpp"
#include "MeasuredParameterCommand.hpp"
#include "WingParameterCommand.hpp"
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
    // Measure's Coordinates (mitcad#3702).
    QT_TRANSLATE_NOOP("Choice", "Design"),
    QT_TRANSLATE_NOOP("Choice", "Sketch"),
    // Symmetry Check's Plane (mitcad#3867).
    QT_TRANSLATE_NOOP("Choice", "Single Reference"),
    QT_TRANSLATE_NOOP("Choice", "Two Faces"),
    QT_TRANSLATE_NOOP("Choice", "Two Points"),
    // Measure's Points on Faces (mitcad#4114).
    QT_TRANSLATE_NOOP("Choice", "Points on Faces"),
    // Measure's Main Distance (mitcad#5531).
    QT_TRANSLATE_NOOP("Choice", "Minimum"),
    QT_TRANSLATE_NOOP("Choice", "Axis"),
    QT_TRANSLATE_NOOP("Choice", "Maximum"),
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

// The radius of the cylindrical face beside a picked edge that is no circle
// and goes once round it (the measure query's `wall`, mitcad#6404: the rim
// of a hole out of a ball or a slanted plane); none for any other pick.
std::optional<double> wallRadius(const QJsonObject& item) {
  const QJsonValue radius = item.value(QStringLiteral("wall")).toObject().value(QStringLiteral("radius"));
  return radius.isDouble() ? std::optional<double>(radius.toDouble()) : std::nullopt;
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
  // The cylindrical face a rim goes round (mitcad#6404).
  if (const std::optional<double> radius = wallRadius(item)) {
    lines << QObject::tr("Cylinder diameter: %1").arg(lengthInUnit(2.0 * *radius, unit));
    lines << QObject::tr("Cylinder radius: %1").arg(lengthInUnit(*radius, unit));
    log << QStringLiteral("cylinder diameter %1").arg(n(2.0 * *radius))
        << QStringLiteral("cylinder radius %1").arg(n(*radius));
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
// (mitcad#1167); signed, with more decimals where a component kept in the
// view would read 0, and their subtraction order in their tooltips; each
// row paints its segment of the components' path while the pointer is over
// it and draws its line and callout in the view hovered (mitcad#3551, the
// same texts as the view's callouts).
void insertComponentRows(std::vector<Inspection::Value>& values, const std::array<MeasureComponent, 3>& components) {
  std::vector<Inspection::Value> deltas;
  for (const MeasureComponent& component : components) {
    Inspection::Value row = valueRow(component.name, component.value);
    row.tip = component.tip;
    row.hover = true;
    if (component.retained) {
      row.places = segmentPlaces(component.from, component.to);
    }
    deltas.push_back(row);
  }
  values.insert(values.empty() ? values.end() : values.begin() + 1, deltas.begin(), deltas.end());
}

// A coordinate as a row of its own (mitcad#3551: X, Y and Z in place of
// Position), in the design's unit with the unit.
QString coordinateRowText(double millimetres, const LengthFormat& unit) {
  return QStringLiteral("%1 %2").arg(coordinateInUnit(millimetres, unit),
                                     unit.unit.isEmpty() ? QStringLiteral("mm") : unit.unit);
}

void addPointRows(std::vector<Inspection::Value>& values, const gp_Pnt& p, const LengthFormat& unit) {
  values.push_back(valueRow(QObject::tr("X"), coordinateRowText(p.X(), unit)));
  values.push_back(valueRow(QObject::tr("Y"), coordinateRowText(p.Y(), unit)));
  values.push_back(valueRow(QObject::tr("Z"), coordinateRowText(p.Z(), unit)));
}

// A rim's Cylinder diameter and Cylinder radius (mitcad#6404): named as the
// cylindrical face's, since the edge itself is no circle and has none.
std::vector<Inspection::Value> wallRows(double radius, const LengthFormat& unit) {
  Inspection::Value diameterRow = valueRow(QObject::tr("Cylinder diameter"), lengthInUnit(2.0 * radius, unit));
  diameterRow.tip = QObject::tr("The diameter of the cylindrical face this edge goes round");
  Inspection::Value radiusRow = valueRow(QObject::tr("Cylinder radius"), lengthInUnit(radius, unit));
  radiusRow.tip = QObject::tr("The radius of the cylindrical face this edge goes round");
  return {diameterRow, radiusRow};
}

// Whether an arc's sweep (radians) is a whole circle.
bool fullCircle(double sweep) {
  constexpr double kFullTurn = 6.283185307179586;
  return sweep >= kFullTurn - 1e-9;
}

// A circular edge's length by what it is (mitcad#3551): a full circle's
// Circumference, a trimmed arc's Arc length and the Chord length between
// its ends.
void addCircleLengthRows(std::vector<Inspection::Value>& values, double length, double chord, bool full,
                         const LengthFormat& unit) {
  if (full) {
    values.push_back(valueRow(QObject::tr("Circumference"), lengthInUnit(length, unit)));
    return;
  }
  values.push_back(valueRow(QObject::tr("Arc length"), lengthInUnit(length, unit)));
  Inspection::Value chordRow = valueRow(QObject::tr("Chord length"), lengthInUnit(chord, unit));
  chordRow.tip = QObject::tr("The straight distance between the arc's ends");
  values.push_back(chordRow);
}

// A face's Total boundary length (mitcad#3551).
Inspection::Value boundaryRow(double length, const LengthFormat& unit) {
  Inspection::Value row = valueRow(QObject::tr("Total boundary length"), lengthInUnit(length, unit));
  row.tip = QObject::tr("The face's outer boundary and the boundaries of all its holes added together");
  return row;
}

// A face's Outer and Inner under its Total boundary length
// (mitcad#4132): its outer boundary alone and its holes' boundaries added
// together, when the measure query gives them (a face with holes, planar
// or curved, mitcad#4688).
void addBoundarySplitRows(std::vector<Inspection::Value>& values, const QJsonObject& item, const LengthFormat& unit) {
  const QJsonValue outer = item.value(QStringLiteral("outer_boundary_length"));
  const QJsonValue inner = item.value(QStringLiteral("inner_boundary_length"));
  if (!outer.isDouble() || !inner.isDouble()) {
    return;
  }
  Inspection::Value outerRow = valueRow(QObject::tr("Outer"), lengthInUnit(outer.toDouble(), unit));
  outerRow.tip = QObject::tr("The length of the face's outer boundary alone");
  values.push_back(outerRow);
  Inspection::Value innerRow = valueRow(QObject::tr("Inner"), lengthInUnit(inner.toDouble(), unit));
  innerRow.tip = QObject::tr("The boundaries of all the face's holes added together");
  values.push_back(innerRow);
}

// A picked face's thread (mitcad#4533): a Thread row, "M12x1.75,
// cosmetic", when the `threads` query lists the face (a Thread feature's,
// a Hole's, Mount Component's tapped holes); nothing else.
void addThreadRow(std::vector<Inspection::Value>& values, const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::Face || item.name.isEmpty() || item.owner.isEmpty()) {
    return;
  }
  QJsonArray threads;
  try {
    threads = context.query(QJsonObject{{QStringLiteral("query"), QStringLiteral("threads")}}).toArray();
  } catch (const std::exception&) {
    return;
  }
  // The face, or a piece of it a later feature split off (mitcad#4533: a
  // mount's tapped hole through both walls of a tube).
  const QJsonObject thread = threadOfFace(threads, item.owner, item.name);
  if (!thread.isEmpty()) {
    QString text = thread.value(QStringLiteral("designation")).toString();
    const double pitch = thread.value(QStringLiteral("pitch")).toDouble();
    if (!text.contains(QLatin1Char('x'), Qt::CaseInsensitive) && pitch > 0.0) {
      text += QStringLiteral("x%1").arg(QString::number(pitch, 'g', 6));
    }
    text += thread.value(QStringLiteral("modeled")).toBool() ? QObject::tr(", modeled") : QObject::tr(", cosmetic");
    Inspection::Value row = valueRow(QObject::tr("Thread"), text);
    row.tip = QObject::tr("The thread on this face: its size and pitch, modeled, or cosmetic and drawn as rings");
    values.push_back(row);
  }
}

// What the measure query says of one selection as the rows of its group in
// the panel (mitcad#1010): Diameter, Radius, a rim's Cylinder diameter and
// Cylinder radius (mitcad#6404), a toroidal face's Inner
// diameter, Outer diameter and Tube radius (mitcad#3101), a body's Volume and
// Surface area, a face's Area and Total boundary length (a face with
// holes its Outer and Inner under it, mitcad#4132), an edge's Length (a
// full circle's Circumference, an arc's Arc length and Chord length), a
// point's X, Y and Z (mitcad#3551), the axis through its point and its
// direction, as they apply; a circle without an axis its centre.
std::vector<Inspection::Value> measuredValues(const QJsonObject& item, const LengthFormat& unit) {
  std::vector<Inspection::Value> values;
  const QJsonObject circle = item.value(QStringLiteral("circle")).toObject();
  const bool round = circle.value(QStringLiteral("radius")).isDouble();
  if (round) {
    const double radius = circle.value(QStringLiteral("radius")).toDouble();
    values.push_back(valueRow(QObject::tr("Diameter"), lengthInUnit(2.0 * radius, unit)));
    values.push_back(valueRow(QObject::tr("Radius"), lengthInUnit(radius, unit)));
  }
  if (const std::optional<double> wall = wallRadius(item)) {
    values = wallRows(*wall, unit);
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
  // A body's Volume and Surface area, a face's Area (mitcad#3551).
  const bool body = item.value(QStringLiteral("volume")).isDouble();
  add("volume", QObject::tr("Volume"), &volumeInUnit);
  add("area", body ? QObject::tr("Surface area") : QObject::tr("Area"), &areaInUnit);
  if (item.value(QStringLiteral("boundary_length")).isDouble()) {
    values.push_back(boundaryRow(item.value(QStringLiteral("boundary_length")).toDouble(), unit));
    addBoundarySplitRows(values, item, unit);
  }
  // An edge's Length; a circle's by what it is: a trimmed arc's sweep is
  // under a whole turn (mitcad#3551).
  const double sweep = circle.value(QStringLiteral("sweep")).toDouble();
  if (item.value(QStringLiteral("length")).isDouble()) {
    const double length = item.value(QStringLiteral("length")).toDouble();
    if (round && sweep > 0.0) {
      const double radius = circle.value(QStringLiteral("radius")).toDouble();
      addCircleLengthRows(values, length, 2.0 * radius * std::sin(sweep / 2.0), fullCircle(sweep), unit);
    } else {
      values.push_back(valueRow(QObject::tr("Length"), lengthInUnit(length, unit)));
    }
  }
  // A point's X, Y and Z, rows of their own (mitcad#3551).
  if (item.value(QStringLiteral("point")).toArray().size() == 3) {
    addPointRows(values, pointOf(item.value(QStringLiteral("point"))), unit);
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
// arc"), else the kind of the pick ("vertex", "body", "plane"). An open
// edge of a surface body says so (mitcad#6374): "straight edge (open)".
QString pickKind(const SelectionItem& item, const CommandContext& context) {
  if (isOpeningEdge(item)) {
    QString title = SelectionItem::kindText(item.kind);
    try {
      if (TopExp_Explorer edges(context.itemShape(item), TopAbs_EDGE); edges.More()) {
        const QString typed = edgeTypeTitle(TopoDS::Edge(edges.Current()), false);
        title = typed.isEmpty() ? title : typed;
      }
    } catch (const std::exception&) {
      // The kind alone.
    }
    return QObject::tr("%1 (open)").arg(title);
  }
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
  // Every face and edge type by its name (mitcad#5960,
  // SurfaceTypeAnalysis.hpp): a spline face on a cylinder "cylindrical
  // face (spline)", another "spline face", a curved spline edge "spline
  // edge"; the pick's kind for any other.
  if (item.kind == SelectKind::Face) {
    TopExp_Explorer faces(shape, TopAbs_FACE);
    if (!faces.More()) {
      return kind;
    }
    const QString title = faceTypeTitle(TopoDS::Face(faces.Current()));
    return title.isEmpty() ? kind : title;
  }
  TopExp_Explorer edges(shape, TopAbs_EDGE);
  if (!edges.More()) {
    return kind;
  }
  const QString title = edgeTypeTitle(TopoDS::Edge(edges.Current()), item.kind == SelectKind::SketchCurve);
  return title.isEmpty() ? kind : title;
}

QString pickedName(const SelectionItem& item, const CommandContext& context);

// A pick's group in the panel's rows: "Selection 1: cylindrical face"
// (with the Bodies filter "Body 1: body", as its input is named). An open
// edge's rows, and so its callout's in the view, name it in their tooltips
// ("Open edge of Body1", mitcad#6374).
Inspection::Group pickGroup(int number, bool bodies, const SelectionItem& item, const CommandContext& context,
                            std::vector<Inspection::Value> values) {
  Inspection::Group group;
  group.title = (bodies ? QObject::tr("Body %1: %2") : QObject::tr("Selection %1: %2"))
                    .arg(number)
                    .arg(pickKind(item, context));
  group.values = std::move(values);
  if (isOpeningEdge(item)) {
    const QString name = pickedName(item, context);
    for (Inspection::Value& value : group.values) {
      if (value.tip.isEmpty()) {
        value.tip = name;
      }
    }
  }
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
  // A circle's length and a body's area by their own names (mitcad#3551).
  for (const QString& name : {QObject::tr("Volume"), QObject::tr("Diameter"), QObject::tr("Length"),
                              QObject::tr("Circumference"), QObject::tr("Arc length"), QObject::tr("Area"),
                              QObject::tr("Surface area")}) {
    for (const Inspection::Value& value : values) {
      if (value.name == name) {
        return value.value;
      }
    }
  }
  // A point's position from its X, Y and Z rows (mitcad#3551).
  QStringList coordinates;
  for (const QString& name : {QObject::tr("X"), QObject::tr("Y"), QObject::tr("Z")}) {
    for (const Inspection::Value& value : values) {
      if (value.name == name) {
        coordinates << value.value;
      }
    }
  }
  if (coordinates.size() == 3) {
    return QStringLiteral("(%1)").arg(coordinates.join(QStringLiteral(", ")));
  }
  return values.empty() ? QString() : values.front().value;
}

// The picks' kinds for a history row: "Face ↔ Edge".
QString pickedKinds(const SelectionItem& first, const SelectionItem* second) {
  const auto kind = [](const SelectionItem& item) {
    if (isOpeningEdge(item)) {
      return QObject::tr("Open edge");
    }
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
// "Open edge of Body1" (mitcad#6374), a body's name, "Sketch curve of
// Sketch1", a construction feature's name, or an origin datum ("Plane XY").
QString pickedName(const SelectionItem& item, const CommandContext& context) {
  QString kind = isOpeningEdge(item) ? QObject::tr("Open edge") : SelectionItem::kindText(item.kind);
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

// A pick of a measure query's answer that is one fixed point: a body's
// vertex or a construction point, which has its one position (mitcad#3611).
bool fixedPoint(const QJsonObject& item) {
  return item.value(QStringLiteral("kind")).toString() == QStringLiteral("vertex") &&
         item.value(QStringLiteral("point")).isArray();
}

// The name of a measure query's main distance between two picks: a plane
// gap's and two fixed points' is their Distance (mitcad#3611); every other
// pair's is the closest one, its Minimum distance (mitcad#1979).
// Measure's Main Distance (mitcad#5531, GitHub mitcad/Mitcad#1761): which
// distance of a round pair is the main one: the closest (Minimum, as
// before), the axes' (Axis) or the farthest across the axes (Maximum).
const QString kMainDistance = QStringLiteral("main_distance");
const QString kMainMinimum = QStringLiteral("minimum");
const QString kMainAxis = QStringLiteral("axis");
const QString kMainMaximum = QStringLiteral("maximum");

// The main distance a measure query's answer shows for the option chosen:
// Axis where the pair has an axis distance, Maximum where it has a maximum
// distance, else Minimum (today's main distance: also when the panel's
// choice was made for other picks).
QString mainDistanceShown(const QJsonObject& answer, const QString& chosen) {
  const QJsonObject between = answer.value(QStringLiteral("between")).toObject();
  const auto has = [&between](const char* value, const char* points) {
    return between.value(QLatin1String(value)).isDouble() && between.value(QLatin1String(points)).toArray().size() == 2;
  };
  if (chosen == kMainAxis && has("axis_distance", "axis_points")) {
    return kMainAxis;
  }
  if (chosen == kMainMaximum && has("max_distance", "max_points")) {
    return kMainMaximum;
  }
  return kMainMinimum;
}

// The name of a measure query's main distance between two picks: a plane
// gap's and two fixed points' is their Distance (mitcad#3611); every other
// pair's is the closest one, its Minimum distance (mitcad#1979); the Axis
// distance or the Maximum distance where Main Distance chose it
// (mitcad#5531).
QString mainDistanceName(const QJsonObject& answer, const QString& main = kMainMinimum) {
  if (main == kMainAxis) {
    return QObject::tr("Axis distance");
  }
  if (main == kMainMaximum) {
    return QObject::tr("Maximum distance");
  }
  const QJsonObject between = answer.value(QStringLiteral("between")).toObject();
  const bool planeGap = between.value(QStringLiteral("main")).toString() == QStringLiteral("offset");
  const bool points = fixedPoint(answer.value(QStringLiteral("a")).toObject()) &&
                      fixedPoint(answer.value(QStringLiteral("b")).toObject());
  return planeGap || points ? QObject::tr("Distance") : QObject::tr("Minimum distance");
}

// The main values of a measure query's answer for the history
// (mitcad#648): a single pick's volume, area, length or position; a circle's
// radius and diameter; between two picks the main distance (a plane gap's
// or two points' Distance, else the Minimum distance, mitcad#1979,
// mitcad#3611), a plane gap's distinct minimum, the angle and the axis and
// centre distances. With Main Distance's Axis or Maximum (mitcad#5531,
// `main`) that distance first, then the Minimum distance, the Axis
// distance not twice.
QStringList recordValues(const QJsonObject& answer, const LengthFormat& unit, const QString& main = kMainMinimum) {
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
      // A body's Surface area, a circle's Circumference or Arc length, as
      // the panel names them (mitcad#3551).
      if (item.value(QStringLiteral("area")).isDouble()) {
        const QString name =
            item.value(QStringLiteral("volume")).isDouble() ? QObject::tr("Surface area") : QObject::tr("Area");
        values << QStringLiteral("%1 %2").arg(name, areaInUnit(item.value(QStringLiteral("area")).toDouble(), unit));
      }
      if (item.value(QStringLiteral("length")).isDouble()) {
        const double sweep = item.value(QStringLiteral("circle")).toObject().value(QStringLiteral("sweep")).toDouble();
        const QString name = sweep <= 0.0     ? QObject::tr("Length")
                             : fullCircle(sweep) ? QObject::tr("Circumference")
                                                 : QObject::tr("Arc length");
        values << millimetres(name, item.value(QStringLiteral("length")).toDouble());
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
    if (const std::optional<double> wall = wallRadius(item)) {
      values << millimetres(QObject::tr("Cylinder radius"), *wall)
             << millimetres(QObject::tr("Cylinder diameter"), 2.0 * *wall);
    }
  }
  const QJsonObject between = answer.value(QStringLiteral("between")).toObject();
  const bool planeGap = between.value(QStringLiteral("main")).toString() == QStringLiteral("offset");
  const bool byMinimum = main == kMainMinimum;
  const QString mainKey = main == kMainAxis      ? QStringLiteral("axis_distance")
                          : main == kMainMaximum ? QStringLiteral("max_distance")
                          : planeGap             ? QStringLiteral("offset")
                                                 : QStringLiteral("distance");
  const double distance = between.value(mainKey).toDouble();
  if (between.value(QStringLiteral("distance")).isDouble()) {
    values << millimetres(mainDistanceName(answer, main), distance);
    const double minimum = between.value(QStringLiteral("distance")).toDouble();
    if (!byMinimum || (planeGap && std::abs(minimum - distance) > 1e-6)) {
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
    if (main == kMainAxis && QLatin1String(key) == QLatin1String("axis_distance")) {
      continue; // the main value already
    }
    if (between.value(QLatin1String(key)).isDouble()) {
      values << millimetres(label, between.value(QLatin1String(key)).toDouble());
    }
  }
  return values;
}

// A pick as the measure query takes it, with the occurrence that places it
// (mitcad#646), so that the model measures it where the view shows it. An
// open edge of a surface body by its opening and its point (mitcad#6374).
QJsonValue measureRef(const SelectionItem& item) {
  QJsonObject ref;
  if (isFreeEdge(item)) {
    ref = freeEdgeReference(item);
  } else if (item.kind == SelectKind::Plane || item.kind == SelectKind::Axis || item.kind == SelectKind::Point) {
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

// ---------------------------------------------------------------------------
// Make Parameter… (mitcad#4708, GitHub mitcad/Mitcad#1590; app/COMMANDS.md
// "Make Parameter from Measure"): a value row of Measure offers the
// Measured Parameter its value makes (Inspection::Value::parameter); the
// session asks for the name and adds it.

// A pick as the measured_parameter feature takes it: its geometry and the
// occurrence path that places it; none for what the feature does not
// measure (sketch curves and points, fixed planes, mount frames, and open
// edges, which have no name of their own to keep, mitcad#6374).
std::optional<QJsonObject> parameterPick(const SelectionItem& item) {
  if (isOpeningEdge(item)) {
    return std::nullopt;
  }
  switch (item.kind) {
  case SelectKind::Face:
  case SelectKind::Edge:
  case SelectKind::Vertex:
  case SelectKind::Body:
  case SelectKind::Axis:
  case SelectKind::Point:
    break;
  case SelectKind::Plane:
    if (isFixedPlane(item) || isMountFrame(item)) {
      return std::nullopt;
    }
    break;
  default:
    return std::nullopt;
  }
  const QJsonValue geometry = item.reference();
  if (geometry.isNull() || geometry.isUndefined()) {
    return std::nullopt;
  }
  QJsonObject pick{{QStringLiteral("geometry"), geometry}};
  if (!item.occurrence.isEmpty()) {
    pick.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  return pick;
}

// What a row offers: the definition without its parameter, the start of
// the name proposed (the value's kind: "total_length") and the value as
// the model reads it (millimetres, square or cubic ones, or degrees).
QJsonObject parameterOffer(const QString& value, const QString& measured, const QJsonArray& picks,
                           const QJsonArray& second = QJsonArray()) {
  QJsonObject offer{{QStringLiteral("type"), QStringLiteral("measured_parameter")},
                    {QStringLiteral("value"), value},
                    {QStringLiteral("picks"), picks},
                    {QStringLiteral("name"), value},
                    {QStringLiteral("measured"), measured}};
  if (!second.isEmpty()) {
    offer.insert(QStringLiteral("second"), second);
  }
  return offer;
}

// Where an occurrence path ("O1/O4") places its component in the design;
// the identity for the root's ("").
gp_Trsf placedWorld(const QString& path, const CommandContext& context) {
  gp_Trsf found;
  if (path.isEmpty()) {
    return found;
  }
  eachOccurrence(context, [&found, &path](const QJsonObject& node, const QString& at) {
    if (at == path) {
      found = trsfOf(node.value(QStringLiteral("world")).toArray());
    }
  });
  return found;
}

// Why an offer of a position cannot be kept as Measure shows it
// (mitcad#6005): a point's X, Y or Z, or a pair's Δx, Δy or Δz. An exploded
// view shows the picks away from where the design has them; the
// component that keeps the parameter (`active`) measures in its own
// coordinates, which its placement may move (X, Y and Z) or turn (all of
// them) from the design's. Empty for any other offer, or where they agree.
QString positionRefusal(const QJsonObject& offer, const QString& active, const CommandContext& context) {
  const QString value = str(offer, "value");
  const bool coordinate =
      value == QStringLiteral("x") || value == QStringLiteral("y") || value == QStringLiteral("z");
  const bool delta = value == QStringLiteral("dx") || value == QStringLiteral("dy") || value == QStringLiteral("dz");
  if (!coordinate && !delta) {
    return QString();
  }
  if (!context.shownExplode().isEmpty()) {
    return QObject::tr("The exploded view shows the picks away from where the design has them. Show the "
                       "assembled design to keep a position as a parameter.");
  }
  if (active.isEmpty() || active == QStringLiteral("C0")) {
    return QString();
  }
  const QJsonArray picks = offer.value(QStringLiteral("picks")).toArray();
  if (picks.isEmpty()) {
    return QString();
  }
  const std::optional<OccurrenceFrom> from =
      occurrenceFrom(str(picks.first().toObject(), "occurrence"), active, context);
  if (!from) {
    return QString(); // measuredPicksFrom says why
  }
  const gp_Trsf world = placedWorld(from->at, context);
  constexpr double kSame = 1e-9;
  bool turned = false;
  for (const gp_Vec& axis : {gp_Vec(1, 0, 0), gp_Vec(0, 1, 0), gp_Vec(0, 0, 1)}) {
    turned = turned || axis.Transformed(world).Subtracted(axis).Magnitude() > kSame;
  }
  const bool moved = gp_Pnt(0, 0, 0).Transformed(world).Distance(gp_Pnt(0, 0, 0)) > kSame;
  if (turned || (coordinate && moved)) {
    return QObject::tr("The component that keeps the parameter is placed moved or turned in the design, so it "
                       "would measure this value otherwise than Measure shows it. Activate the root component "
                       "to keep it.");
  }
  return QString();
}

// Make Parameter… while a sub-component is active (mitcad#4787): the
// feature goes into the active component's timeline, which reads its picks'
// occurrence paths from there. Each offer's paths, from the root as Measure
// picks them, are made paths from the active component; an offer whose
// picks that component cannot read keeps the reason in "refused", which
// Make Parameter… shows instead of asking for a name. So does an offer of
// a position the component would measure otherwise (mitcad#6005).
void placeParameterOffers(Inspection& result, const CommandContext& context) {
  std::optional<QString> active;
  const auto place = [&active, &context](QJsonObject& offer) {
    if (offer.isEmpty()) {
      return;
    }
    if (!active) {
      active = activeComponentUid(context);
    }
    QString refused = positionRefusal(offer, *active, context);
    if (refused.isEmpty()) {
      refused = measuredPicksFrom(offer, *active, context);
    }
    if (!refused.isEmpty()) {
      offer.insert(QStringLiteral("refused"), refused);
    }
  };
  for (Inspection::Value& row : result.values) {
    place(row.parameter);
  }
  for (Inspection::Group& group : result.groups) {
    for (Inspection::Value& row : group.values) {
      place(row.parameter);
    }
  }
}

// A measured number with its unit, as an expression reads it.
QString measuredText(double value, const char* unit) {
  return QStringLiteral("%1 %2").arg(QString::number(value, 'g', 12), QLatin1String(unit));
}

// The offers of one pick's rows: an edge's Length (a circle's
// Circumference, an arc's Arc length), a face's Area or a body's Surface
// area, a body's Volume, a round pick's Diameter and Radius, a face's Total
// boundary length, Outer and Inner, and a vertex's or a point's X, Y and Z
// (mitcad#6005), from the measure query's answer about it (`item`).
void offerPickParameters(std::vector<Inspection::Value>& rows, const SelectionItem& picked, const QJsonObject& item) {
  const std::optional<QJsonObject> pick = parameterPick(picked);
  if (!pick) {
    return;
  }
  const QJsonArray picks{*pick};
  const double radius = item.value(QStringLiteral("circle")).toObject().value(QStringLiteral("radius")).toDouble(-1.0);
  const QJsonArray point = item.value(QStringLiteral("point")).toArray();
  const bool pointPick = (picked.kind == SelectKind::Vertex || picked.kind == SelectKind::Point) && point.size() == 3;
  // One face's boundary rows (mitcad#6005): the value's kind and the
  // query's key, by the row's name.
  const auto boundaryOffer = [&item, &picked, &picks](const char* value, const char* key) {
    const QJsonValue length = item.value(QLatin1String(key));
    if (picked.kind != SelectKind::Face || !length.isDouble()) {
      return QJsonObject();
    }
    return parameterOffer(QLatin1String(value), measuredText(length.toDouble(), "mm"), picks);
  };
  for (Inspection::Value& row : rows) {
    const QString& name = row.name;
    // A face's Total boundary length, Outer and Inner (mitcad#6005).
    if (name == QObject::tr("Total boundary length")) {
      row.parameter = boundaryOffer("boundary_length", "boundary_length");
      continue;
    }
    if (name == QObject::tr("Outer")) {
      row.parameter = boundaryOffer("outer_boundary", "outer_boundary_length");
      continue;
    }
    if (name == QObject::tr("Inner")) {
      row.parameter = boundaryOffer("inner_boundary", "inner_boundary_length");
      continue;
    }
    // A vertex's or a construction point's X, Y and Z (mitcad#6005), in
    // the design's coordinates as the rows show them.
    if (pointPick && (name == QObject::tr("X") || name == QObject::tr("Y") || name == QObject::tr("Z"))) {
      const int axis = name == QObject::tr("X") ? 0 : name == QObject::tr("Y") ? 1 : 2;
      const QString value = axis == 0 ? QStringLiteral("x") : axis == 1 ? QStringLiteral("y") : QStringLiteral("z");
      row.parameter = parameterOffer(value, measuredText(point.at(axis).toDouble(), "mm"), picks);
      continue;
    }
    if ((name == QObject::tr("Length") || name == QObject::tr("Circumference") ||
         name == QObject::tr("Arc length")) &&
        picked.kind == SelectKind::Edge && item.value(QStringLiteral("length")).isDouble()) {
      row.parameter = parameterOffer(QStringLiteral("length"),
                                     measuredText(item.value(QStringLiteral("length")).toDouble(), "mm"), picks);
    } else if ((name == QObject::tr("Area") || name == QObject::tr("Surface area")) &&
               item.value(QStringLiteral("area")).isDouble()) {
      row.parameter = parameterOffer(QStringLiteral("area"),
                                     measuredText(item.value(QStringLiteral("area")).toDouble(), "mm^2"), picks);
    } else if (name == QObject::tr("Volume") && item.value(QStringLiteral("volume")).isDouble()) {
      row.parameter = parameterOffer(QStringLiteral("volume"),
                                     measuredText(item.value(QStringLiteral("volume")).toDouble(), "mm^3"), picks);
    } else if (name == QObject::tr("Diameter") && radius > 0.0) {
      row.parameter = parameterOffer(QStringLiteral("diameter"), measuredText(2.0 * radius, "mm"), picks);
    } else if (name == QObject::tr("Radius") && radius > 0.0) {
      row.parameter = parameterOffer(QStringLiteral("radius"), measuredText(radius, "mm"), picks);
    }
  }
}

// The offers of the rows between two picks: the main Distance (across two
// parallel planes, or between two points) or Minimum distance, the
// Minimum distance beside a plane gap, the Axis distance and the Maximum
// distance (main or not, mitcad#5597), the Angle, and two edges' Total
// length or two faces' Total area, from the measure query's `answer`; the
// main distance's Δx, Δy and Δz (mitcad#6005), `deltas` (the second point
// minus the first, as the rows show them), along the distance Main
// Distance chose (`along`: "axis_distance", "maximum_distance", empty for
// the Distance or the Minimum distance).
void offerPairParameters(std::vector<Inspection::Value>& rows, const SelectionItem& first,
                         const SelectionItem& second, const QJsonObject& answer,
                         const std::optional<std::array<double, 3>>& deltas, const QString& along) {
  const std::optional<QJsonObject> a = parameterPick(first);
  const std::optional<QJsonObject> b = parameterPick(second);
  if (!a || !b) {
    return;
  }
  if (deltas) {
    const std::array<QString, 3> names = {QObject::tr("Δx"), QObject::tr("Δy"), QObject::tr("Δz")};
    const std::array<QString, 3> values = {QStringLiteral("dx"), QStringLiteral("dy"), QStringLiteral("dz")};
    for (Inspection::Value& row : rows) {
      for (std::size_t i = 0; i < names.size(); ++i) {
        if (row.name == names[i]) {
          row.parameter = parameterOffer(values[i], measuredText((*deltas)[i], "mm"), {*a}, {*b});
          if (!along.isEmpty()) {
            row.parameter.insert(QStringLiteral("along"), along);
          }
        }
      }
    }
  }
  const QJsonObject between = answer.value(QStringLiteral("between")).toObject();
  const QJsonObject itemA = answer.value(QStringLiteral("a")).toObject();
  const QJsonObject itemB = answer.value(QStringLiteral("b")).toObject();
  const bool planeGap = between.value(QStringLiteral("main")).toString() == QStringLiteral("offset");
  const double minimum = between.value(QStringLiteral("distance")).toDouble();
  const double main = planeGap ? between.value(QStringLiteral("offset")).toDouble() : minimum;
  for (Inspection::Value& row : rows) {
    const QString& name = row.name;
    if (name == QObject::tr("Distance") && row.main) {
      row.parameter = parameterOffer(QStringLiteral("distance"), measuredText(main, "mm"), {*a}, {*b});
    } else if (name == QObject::tr("Minimum distance")) {
      row.parameter = parameterOffer(QStringLiteral("minimum_distance"), measuredText(minimum, "mm"), {*a}, {*b});
    } else if (name == QObject::tr("Axis distance") && between.value(QStringLiteral("axis_distance")).isDouble()) {
      // The axes' distance (mitcad#5597), its own row or the main one
      // while Main Distance is Axis: the parameter follows the axes.
      row.parameter = parameterOffer(QStringLiteral("axis_distance"),
                                     measuredText(between.value(QStringLiteral("axis_distance")).toDouble(), "mm"),
                                     {*a}, {*b});
    } else if (name == QObject::tr("Maximum distance") && between.value(QStringLiteral("max_distance")).isDouble()) {
      // The farthest points across the axes (mitcad#5597), the main row
      // while Main Distance is Maximum.
      row.parameter = parameterOffer(QStringLiteral("maximum_distance"),
                                     measuredText(between.value(QStringLiteral("max_distance")).toDouble(), "mm"),
                                     {*a}, {*b});
    } else if (name == QObject::tr("Angle") && between.value(QStringLiteral("angle")).isDouble()) {
      const double angle = qRadiansToDegrees(between.value(QStringLiteral("angle")).toDouble());
      row.parameter = parameterOffer(QStringLiteral("angle"), measuredText(angle, "deg"), {*a}, {*b});
    } else if (name == QObject::tr("Total length") && first.kind == SelectKind::Edge &&
               second.kind == SelectKind::Edge) {
      const double total =
          itemA.value(QStringLiteral("length")).toDouble() + itemB.value(QStringLiteral("length")).toDouble();
      row.parameter = parameterOffer(QStringLiteral("total_length"), measuredText(total, "mm"), {*a, *b});
    } else if (name == QObject::tr("Total area") && first.kind == SelectKind::Face &&
               second.kind == SelectKind::Face) {
      const double total =
          itemA.value(QStringLiteral("area")).toDouble() + itemB.value(QStringLiteral("area")).toDouble();
      row.parameter = parameterOffer(QStringLiteral("total_area"), measuredText(total, "mm^2"), {*a, *b});
    }
  }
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

// The circle of an edge measured on the shape the view shows. `bodyEdge`: a
// body's edge picked, which has one too where it is stored as another curve
// that runs on a circle (mitcad#6252, as the measure query reads it); a
// sketch's curve is what it is drawn as.
std::optional<geometry::EdgeCircle> shownCircle(const TopoDS_Edge& edge, bool bodyEdge) {
  if (!bodyEdge && BRepAdaptor_Curve(edge).GetType() != GeomAbs_Circle) {
    return std::nullopt;
  }
  return geometry::edge_circle(edge);
}

// The circle of a pick measured on the shape the view shows, for the Center
// distance: a sketch's circle or arc, or a body's round edge (shownCircle).
std::optional<gp_Circ> pickCircle(const SelectionItem& item, const TopoDS_Shape& shape) {
  if (const std::optional<gp_Circ> stored = circleOf(shape)) {
    return stored;
  }
  TopExp_Explorer edges(shape, TopAbs_EDGE);
  if (item.kind != SelectKind::Edge || !edges.More()) {
    return std::nullopt;
  }
  const std::optional<geometry::EdgeCircle> found = shownCircle(TopoDS::Edge(edges.Current()), true);
  edges.Next();
  return found && !edges.More() ? std::optional<gp_Circ>(found->circle) : std::nullopt;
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
    if (const std::optional<geometry::EdgeCircle> found =
            shownCircle(TopoDS::Edge(edges.Current()), item.kind == SelectKind::Edge)) {
      describeCircle(found->circle.Radius(), pointTextIn(found->circle.Location(), unit), lines, log, unit);
    }
  }
  return lines.join(QStringLiteral("<br>"));
}

bool isPointShape(const TopoDS_Shape& shape);

// A sketch curve's or point's rows in the panel (mitcad#1010), in the
// order of a model pick's: Diameter, Radius, Length (a full circle's
// Circumference, a trimmed arc's Arc length and Chord length between its
// ends), a point's X, Y and Z (mitcad#3551), a circle's centre. `bodyEdge`:
// a body's edge picked (shownCircle).
std::vector<Inspection::Value> shapeValues(const TopoDS_Shape& shape, const LengthFormat& unit, bool bodyEdge) {
  std::vector<Inspection::Value> values;
  if (isPointShape(shape)) {
    TopExp_Explorer vertex(shape, TopAbs_VERTEX);
    addPointRows(values, BRep_Tool::Pnt(TopoDS::Vertex(vertex.Current())), unit);
    return values;
  }
  QString centre;
  std::optional<std::pair<bool, double>> circular; // whole, chord
  TopExp_Explorer edges(shape, TopAbs_EDGE);
  if (edges.More()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
    const std::optional<geometry::EdgeCircle> found = shownCircle(TopoDS::Edge(edges.Current()), bodyEdge);
    edges.Next();
    if (found) {
      const gp_Circ& circle = found->circle;
      values.push_back(valueRow(QObject::tr("Diameter"), lengthInUnit(2.0 * circle.Radius(), unit)));
      values.push_back(valueRow(QObject::tr("Radius"), lengthInUnit(circle.Radius(), unit)));
      centre = pointTextIn(circle.Location(), unit);
      // One edge: a full circle, or an arc trimmed between its ends.
      if (!edges.More()) {
        const double first = curve.FirstParameter();
        const double last = curve.LastParameter();
        circular = std::make_pair(fullCircle(found->sweep) || curve.IsClosed(),
                                  curve.Value(first).Distance(curve.Value(last)));
      }
    }
  }
  GProp_GProps props;
  BRepGProp::LinearProperties(shape, props);
  if (circular) {
    addCircleLengthRows(values, props.Mass(), circular->second, circular->first, unit);
  } else {
    values.push_back(valueRow(QObject::tr("Length"), lengthInUnit(props.Mass(), unit)));
  }
  if (!centre.isEmpty()) {
    values.push_back(valueRow(QObject::tr("Center"), centre));
  }
  return values;
}

// A shape the view shows that is one point: a vertex, or a compound that
// holds only one (a body's vertex comes so, mitcad#3611).
bool isPointShape(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return false;
  }
  if (shape.ShapeType() == TopAbs_VERTEX) {
    return true;
  }
  if (TopExp_Explorer(shape, TopAbs_EDGE).More()) {
    return false;
  }
  int vertices = 0;
  for (TopExp_Explorer it(shape, TopAbs_VERTEX); it.More(); it.Next()) {
    ++vertices;
  }
  return vertices == 1;
}

// The name of the distance between two shapes the view shows: two
// points' (sketch points, vertices, construction points) is their Distance
// (mitcad#3611), else the closest distance, its Minimum distance
// (mitcad#1979).
QString pointPairDistanceName(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  return isPointShape(a) && isPointShape(b) ? QObject::tr("Distance") : QObject::tr("Minimum distance");
}

// ---------------------------------------------------------------------------
// Measure's sketch curves, chains and coordinates (mitcad#3702, GitHub
// mitcad/Mitcad#1227; framework/MeasureCurves.hpp, app/COMMANDS.md
// "Measure's sketch curves, chains and coordinates")

// The inputs that hold Measure's picks under its Selection Filter.
QStringList measurePickInputs(const CommandState& state) {
  const QString filter = state.choice(QStringLiteral("filter"));
  if (filter == QStringLiteral("bodies")) {
    return {QStringLiteral("body_a"), QStringLiteral("body_b")};
  }
  if (filter == QStringLiteral("sketch")) {
    return {QStringLiteral("sketch_a"), QStringLiteral("sketch_b")};
  }
  if (filter == QStringLiteral("points")) { // mitcad#4114
    return {QStringLiteral("point_a"), QStringLiteral("point_b")};
  }
  return {QStringLiteral("a"), QStringLiteral("b")};
}

// Whether every pick is a curve or a point of one sketch where one
// occurrence places it: Measure then offers its Coordinates, Design or
// Sketch.
bool picksOfOneSketch(const CommandState& state) {
  std::optional<std::pair<QString, QString>> sketch;
  for (const QString& input : measurePickInputs(state)) {
    for (const SelectionItem& item : state.items(input)) {
      if (!isSketchItem(item)) {
        return false;
      }
      const std::pair<QString, QString> key(item.owner, item.occurrence);
      if (sketch && *sketch != key) {
        return false;
      }
      sketch = key;
    }
  }
  return sketch.has_value();
}

// A sketch's answer as Measure reads it: a 2D sketch's `sketch` query or a
// 3D sketch's `sketch3d` query; read once per measurement.
struct PickedSketch {
  QJsonObject answer;
  bool spatial = false;
};

// By the sketch's uid; a std::map, whose entries stay where they are as more come.
using SketchAnswers = std::map<QString, std::optional<PickedSketch>>;

const PickedSketch* pickedSketch(const QString& uid, const CommandContext& context, SketchAnswers& known) {
  auto found = known.find(uid);
  if (found == known.end()) {
    std::optional<PickedSketch> read;
    try {
      read = PickedSketch{context.queryObject({{QStringLiteral("query"), QStringLiteral("sketch")},
                                               {QStringLiteral("uid"), uid}}),
                          false};
    } catch (const std::exception&) {
      try {
        read = PickedSketch{context.queryObject({{QStringLiteral("query"), QStringLiteral("sketch3d")},
                                                 {QStringLiteral("uid"), uid}}),
                            true};
      } catch (const std::exception&) {
        read = std::nullopt; // gone: no frame, no chain
      }
    }
    found = known.emplace(uid, read).first;
  }
  return found->second.has_value() ? &*found->second : nullptr;
}

// Where an item's occurrence places its component (identity in the root):
// the move between the item's shape there and in its component.
gp_Trsf occurrencePlacement(const SelectionItem& item, const CommandContext& context) {
  if (item.occurrence.isEmpty()) {
    return gp_Trsf();
  }
  SelectionItem own = item;
  own.occurrence.clear();
  try {
    const TopoDS_Shape placed = context.itemShape(item);
    const TopoDS_Shape unplaced = context.itemShape(own);
    if (!placed.IsNull() && !unplaced.IsNull()) {
      return placed.Location().Multiplied(unplaced.Location().Inverted()).Transformation();
    }
  } catch (const std::exception&) {
    // As the root places it.
  }
  return gp_Trsf();
}

// A sketch item's own sketch's frame where its occurrence places it: its
// origin, X and normal (a 2D sketch's X × Y); the design's when there is
// none.
MeasureFrame ownSketchFrame(const SelectionItem& item, const CommandContext& context, SketchAnswers& known) {
  const PickedSketch* sketch = pickedSketch(item.owner, context, known);
  if (sketch == nullptr) {
    return MeasureFrame();
  }
  const QJsonObject frame = sketch->answer.value(QStringLiteral("frame")).toObject();
  const QJsonArray origin = frame.value(QStringLiteral("origin")).toArray();
  const QJsonArray x = frame.value(QStringLiteral("x_axis")).toArray();
  const QJsonArray y = frame.value(QStringLiteral("y_axis")).toArray();
  const QJsonArray normal = frame.value(QStringLiteral("normal")).toArray();
  if (origin.size() != 3 || x.size() != 3) {
    return MeasureFrame();
  }
  const gp_Vec xAxis = vectorOf(x);
  const gp_Vec z = normal.size() == 3 ? vectorOf(normal) : y.size() == 3 ? xAxis.Crossed(vectorOf(y)) : gp_Vec();
  if (!(z.Magnitude() > 1e-12)) {
    return MeasureFrame();
  }
  return sketchMeasureFrame(pointOf(origin), xAxis, z, occurrencePlacement(item, context));
}

// The coordinates Measure shows its picks' positions and directions in:
// the sketch's, with Sketch chosen while every pick is of that one sketch
// occurrence; else the design's.
MeasureFrame shownFrame(const CommandState& state, const SelectionItem& first, const CommandContext& context,
                        SketchAnswers& known) {
  if (state.choice(QStringLiteral("coordinates")) != QStringLiteral("sketch") || !picksOfOneSketch(state)) {
    return MeasureFrame();
  }
  return ownSketchFrame(first, context, known);
}

// A unit direction as Measure shows it: three numbers, no unit.
QString directionText(const gp_Vec& v) {
  return QStringLiteral("(%1, %2, %3)").arg(n(v.X()), n(v.Y()), n(v.Z()));
}

std::optional<gp_Pnt> jsonPoint(const QJsonValue& value);

// A place that paints one point while the pointer is over a row.
QJsonArray pointPlaces(const gp_Pnt& p) {
  QJsonArray places;
  places.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("point")},
                            {QStringLiteral("at"), QJsonArray{p.X(), p.Y(), p.Z()}}});
  return places;
}

// A sketch curve's Smallest radius of curvature (mitcad#3702): the curve's
// tightest bend as Curvature Comb finds it (the `curvature_comb` query's
// `tightest`, the same calculation), approximate, its point painted while
// the pointer is over the row; ∞ for a straight spline, with no point;
// unavailable where the curve stands still. None when the query cannot
// read the curve.
std::optional<Inspection::Value> smallestRadiusRow(const SelectionItem& item, const CommandContext& context,
                                                   const LengthFormat& unit) {
  QJsonObject curve{{QStringLiteral("sketch"), item.owner}, {QStringLiteral("curve"), item.name}};
  if (!item.occurrence.isEmpty()) {
    curve.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  QJsonObject comb;
  try {
    const QJsonObject answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("curvature_comb")},
                                                    {QStringLiteral("items"), QJsonArray{curve}},
                                                    {QStringLiteral("teeth"), 2}});
    const QJsonArray combs = answer.value(QStringLiteral("combs")).toArray();
    comb = combs.isEmpty() ? QJsonObject() : combs.first().toObject();
  } catch (const std::exception&) {
    return std::nullopt;
  }
  if (comb.isEmpty() || comb.contains(QStringLiteral("error"))) {
    return std::nullopt;
  }
  Inspection::Value row = valueRow(QObject::tr("Smallest radius of curvature"), QString());
  const QJsonObject tightest = comb.value(QStringLiteral("tightest")).toObject();
  const std::optional<gp_Pnt> at = jsonPoint(tightest.value(QStringLiteral("point")));
  if (comb.value(QStringLiteral("straight")).toBool()) {
    row.value = QStringLiteral("∞");
    row.tip = QObject::tr("The spline is straight: its radius of curvature is infinite all along it");
  } else if (comb.value(QStringLiteral("undefined")).toBool() || !tightest.value(QStringLiteral("radius")).isDouble() ||
             !at) {
    row.value = QObject::tr("unavailable");
    row.tip = QObject::tr("The spline stands still at a point, where its curvature is not defined");
  } else {
    row.value = QStringLiteral("≈ %1").arg(lengthInUnit(tightest.value(QStringLiteral("radius")).toDouble(), unit));
    row.tip = QObject::tr("Approximate: found by a search along the spline; pointing here shows where it is");
    row.places = pointPlaces(*at);
  }
  return row;
}

// A sketch curve's or point's rows in the panel (mitcad#3702), its
// positions and directions in `frame`, the lengths, radii and sweeps as
// they are:
//   a point: X, Y and Z;
//   a line: Length, Start, End, Direction (the unit vector from Start to
//     End) and, in a 2D sketch, its Angle from the sketch's +X;
//   a circle: Diameter, Radius, Circumference, Center; an arc: Diameter,
//     Radius, Arc length, Chord length, Sweep angle, Start, End, Center;
//   an ellipse: Major radius, Minor radius, Length, Center; an elliptical
//     arc also its Start and End;
//   a spline: Length, Smallest radius of curvature; an open one also its
//     Start, End, Distance between ends, Start direction and End direction;
//   a polyline (a curve laid on a face, a helix) or another curve: Length,
//     and an open one's Start and End.
// Start and End follow the curve's own direction (framework/
// MeasureCurves.hpp); a position paints its point while the pointer is
// over its row. `sketchFrame` is the pick's 2D sketch's own frame (the
// line's Angle), none for a 3D sketch.
std::vector<Inspection::Value> sketchPickValues(const SelectionItem& item, const TopoDS_Shape& shape,
                                                const CommandContext& context, const LengthFormat& unit,
                                                const MeasureFrame& frame, const std::optional<MeasureFrame>& sketchFrame) {
  std::vector<Inspection::Value> values;
  if (isPointShape(shape)) {
    TopExp_Explorer vertex(shape, TopAbs_VERTEX);
    addPointRows(values, frame.point(BRep_Tool::Pnt(TopoDS::Vertex(vertex.Current()))), unit);
    return values;
  }
  const std::optional<MeasureCurveFacts> facts = measureCurveFacts(shape);
  if (!facts) {
    return shapeValues(shape, unit, false);
  }
  const auto length = [&values, &unit](const QString& name, double millimetres) {
    values.push_back(valueRow(name, lengthInUnit(millimetres, unit)));
  };
  const auto position = [&values, &unit, &frame](const QString& name, const gp_Pnt& p) {
    Inspection::Value row = valueRow(name, pointTextIn(frame.point(p), unit));
    row.places = pointPlaces(p);
    values.push_back(row);
  };
  const auto direction = [&values, &frame](const QString& name, const std::optional<gp_Dir>& d) {
    if (d) {
      values.push_back(valueRow(name, directionText(frame.direction(gp_Vec(*d)))));
    }
  };
  const auto ends = [&facts, &position]() {
    if (facts->start && facts->end) {
      position(QObject::tr("Start"), *facts->start);
      position(QObject::tr("End"), *facts->end);
    }
  };
  switch (facts->kind) {
  case MeasureCurveKind::Line:
    length(QObject::tr("Length"), facts->length);
    ends();
    direction(QObject::tr("Direction"), facts->startDirection);
    if (sketchFrame && facts->startDirection) {
      // Counterclockwise from the sketch's +X as seen from its +Z, in
      // either coordinates.
      QString angle = degrees(sketchLineAngle(sketchFrame->direction(gp_Vec(*facts->startDirection))) *
                              (std::acos(-1.0) / 180.0));
      if (angle == QStringLiteral("360")) {
        angle = QStringLiteral("0");
      }
      Inspection::Value row = valueRow(QObject::tr("Angle"), QStringLiteral("%1°").arg(angle));
      row.tip = QObject::tr("Counterclockwise from the sketch's X axis, seen from the sketch's Z side");
      values.push_back(row);
    }
    break;
  case MeasureCurveKind::Circle:
    length(QObject::tr("Diameter"), 2.0 * facts->radius);
    length(QObject::tr("Radius"), facts->radius);
    if (facts->closed) {
      addCircleLengthRows(values, facts->length, 0.0, true, unit);
    } else {
      addCircleLengthRows(values, facts->length,
                          facts->start && facts->end ? facts->start->Distance(*facts->end) : 0.0, false, unit);
      Inspection::Value sweep = valueRow(QObject::tr("Sweep angle"), QStringLiteral("%1°").arg(degrees(facts->sweep)));
      sweep.tip = QObject::tr("The angle the arc turns through about its center, from Start to End");
      values.push_back(sweep);
      ends();
    }
    position(QObject::tr("Center"), facts->center);
    break;
  case MeasureCurveKind::Ellipse:
    length(QObject::tr("Major radius"), facts->majorRadius);
    length(QObject::tr("Minor radius"), facts->minorRadius);
    length(QObject::tr("Length"), facts->length);
    ends();
    position(QObject::tr("Center"), facts->center);
    break;
  case MeasureCurveKind::Spline:
    length(QObject::tr("Length"), facts->length);
    if (facts->start && facts->end) {
      ends();
      length(QObject::tr("Distance between ends"), facts->start->Distance(*facts->end));
      direction(QObject::tr("Start direction"), facts->startDirection);
      direction(QObject::tr("End direction"), facts->endDirection);
    }
    if (const std::optional<Inspection::Value> smallest = smallestRadiusRow(item, context, unit)) {
      values.push_back(*smallest);
    }
    break;
  case MeasureCurveKind::Other:
  case MeasureCurveKind::Polyline:
    length(QObject::tr("Length"), facts->length);
    ends();
    break;
  }
  return values;
}

// The sketch curves of a pick's chain or loop as places painted together
// (mitcad#3702), where the pick's occurrence places them.
QJsonArray sketchCurvePlaces(const SelectionItem& item, const QStringList& curves) {
  QJsonArray places;
  for (const QString& curve : curves) {
    QJsonObject place{{QStringLiteral("kind"), QStringLiteral("sketch_curve")},
                      {QStringLiteral("sketch"), item.owner},
                      {QStringLiteral("name"), curve}};
    if (!item.occurrence.isEmpty()) {
      place.insert(QStringLiteral("occurrence"), item.occurrence);
    }
    places.append(place);
  }
  return places;
}

// A 3D sketch's curve as its chain reads it: its ends' point ids by its
// type (a line's, an arc's and an elliptical arc's start and end, a
// spline's first and last control or fit point), none for a closed curve
// or a reference.
MeasureSpatialCurve spatialChainCurve(const QJsonObject& curve) {
  MeasureSpatialCurve read;
  read.curve = curve.value(QStringLiteral("id")).toString();
  read.construction = curve.value(QStringLiteral("construction")).toBool();
  const QString type = curve.value(QStringLiteral("type")).toString();
  if (type == QStringLiteral("line") || type == QStringLiteral("arc") || type == QStringLiteral("elliptical_arc")) {
    read.start = curve.value(QStringLiteral("start")).toString();
    read.end = curve.value(QStringLiteral("end")).toString();
  } else if ((type == QStringLiteral("spline") || type == QStringLiteral("fitted_spline")) &&
             !curve.value(QStringLiteral("closed")).toBool()) {
    const QJsonArray points =
        curve.value(type == QStringLiteral("spline") ? QStringLiteral("control") : QStringLiteral("points")).toArray();
    if (points.size() >= 2) {
      read.start = points.first().toString();
      read.end = points.last().toString();
    }
  }
  read.joins = !read.start.isEmpty() && !read.end.isEmpty() && read.start != read.end;
  return read;
}

// A single sketch curve's chain or loop (mitcad#3702): the curves joined to
// it end to end as a double-click selects them in a 2D sketch (the model's
// smallest loop first, else the open chain, SketchChains.hpp), or in a 3D
// sketch through shared end points (MeasureCurves.hpp). A group "Chain (n
// curves)" or "Loop (n curves)" with their Total length (each curve once),
// and an open chain's Start, End and Distance between ends; its header and
// its Total length paint all its curves. None when the curve joins nothing.
std::optional<Inspection::Group> chainGroup(const SelectionItem& item, const CommandContext& context,
                                            const LengthFormat& unit, const MeasureFrame& frame,
                                            SketchAnswers& known) {
  const PickedSketch* picked = pickedSketch(item.owner, context, known);
  if (picked == nullptr || item.kind != SelectKind::SketchCurve) {
    return std::nullopt;
  }
  QStringList members;
  std::vector<MeasureChainLink> links;
  bool modelLoop = false;
  if (!picked->spatial) {
    sketch::SketchModel model;
    if (!model.load(picked->answer)) {
      return std::nullopt;
    }
    // As a double-click takes it: an axis, a text's, an offset's or a
    // pattern's curve is no chain.
    if (model.curve(item.name) == nullptr || !model.axisOf(item.name).isEmpty() || model.text(item.name) != nullptr ||
        model.offsetOf(item.name) != nullptr || model.patternOf(item.name) != nullptr) {
      return std::nullopt;
    }
    QStringList loop;
    try {
      const QJsonObject answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("sketch_loop")},
                                                      {QStringLiteral("sketch"), item.owner},
                                                      {QStringLiteral("curve"), item.name}});
      for (const QJsonValue& value : answer.value(QStringLiteral("curves")).toArray()) {
        if (model.curve(value.toString()) != nullptr) {
          loop << value.toString();
        }
      }
    } catch (const std::exception&) {
      loop.clear(); // the open chain then
    }
    members = sketch::doubleClickChain(model, item.name, loop);
    modelLoop = !loop.isEmpty();
    for (const QString& id : members) {
      if (const sketch::CurveData* curve = model.curve(id)) {
        links.push_back({id, curve->start, curve->end});
      }
    }
  } else {
    std::vector<MeasureSpatialCurve> curves;
    for (const QJsonValue& value : picked->answer.value(QStringLiteral("curves")).toArray()) {
      curves.push_back(spatialChainCurve(value.toObject()));
    }
    members = spatialMeasureChain(curves, item.name);
    for (const QString& id : members) {
      for (const MeasureSpatialCurve& curve : curves) {
        if (curve.curve == id) {
          links.push_back({id, curve.start, curve.end});
        }
      }
    }
  }
  if (members.size() < 2) {
    return std::nullopt;
  }
  const MeasureChainOrder order = orderMeasureChain(links, item.name);
  const bool loop = modelLoop || order.loop;
  const QStringList curves = order.ordered ? order.curves : members;
  // Each curve's length once, as the view shows it.
  double total = 0.0;
  for (const QString& id : curves) {
    SelectionItem curve = item;
    curve.name = id;
    try {
      const TopoDS_Shape shape = context.itemShape(curve);
      if (!shape.IsNull()) {
        GProp_GProps props;
        BRepGProp::LinearProperties(shape, props);
        total += props.Mass();
      }
    } catch (const std::exception&) {
      // Gone: not counted.
    }
  }
  Inspection::Group group;
  group.title = (loop ? QObject::tr("Loop (%1 curves)") : QObject::tr("Chain (%1 curves)")).arg(curves.size());
  group.places = sketchCurvePlaces(item, curves);
  Inspection::Value totalLength = valueRow(QObject::tr("Total length"), lengthInUnit(total, unit));
  totalLength.tip = QObject::tr("The lengths of the curves joined end to end with the picked one, added together");
  totalLength.places = group.places;
  group.values.push_back(totalLength);
  // An open chain's ends, the picked curve passed from its start to its
  // end.
  if (!loop && order.ordered) {
    const auto pointAt = [&item, &context](const QString& id) -> std::optional<gp_Pnt> {
      SelectionItem point = item;
      point.kind = SelectKind::SketchPoint;
      point.name = id;
      try {
        const TopoDS_Shape shape = context.itemShape(point);
        if (isPointShape(shape)) {
          TopExp_Explorer vertex(shape, TopAbs_VERTEX);
          return BRep_Tool::Pnt(TopoDS::Vertex(vertex.Current()));
        }
      } catch (const std::exception&) {
        // No point there.
      }
      return std::nullopt;
    };
    const std::optional<gp_Pnt> start = pointAt(order.start);
    const std::optional<gp_Pnt> end = pointAt(order.end);
    if (start && end) {
      for (const auto& [name, p] : {std::make_pair(QObject::tr("Start"), *start), std::make_pair(QObject::tr("End"), *end)}) {
        Inspection::Value row = valueRow(name, pointTextIn(frame.point(p), unit));
        row.places = pointPlaces(p);
        group.values.push_back(row);
      }
      Inspection::Value between = valueRow(QObject::tr("Distance between ends"), lengthInUnit(start->Distance(*end), unit));
      between.places = segmentPlaces(*start, *end);
      group.values.push_back(between);
    }
  }
  return group;
}

// ---------------------------------------------------------------------------
// Measure's readout in the view (mitcad#3551, framework/MeasureReadout.hpp)

// What a measurement is, for the readout: a new one places its callouts
// afresh, the same one shown again keeps them.
QString readoutIdentity(const SelectionItem& first, const SelectionItem* second) {
  QString identity = first.logDescription() + QLatin1Char('@') + first.occurrence;
  if (second != nullptr) {
    identity += QLatin1Char('\n') + second->logDescription() + QLatin1Char('@') + second->occurrence;
  }
  return identity;
}

// The main distance's row as its callout shows it: the panel row's name,
// value and tooltip, in the dimension color.
MeasureReadoutRow distanceReadoutRow(const Inspection::Value& row) {
  MeasureReadoutRow shown;
  shown.name = row.name;
  shown.value = row.value;
  shown.tip = row.tip;
  shown.key = row.name;
  shown.tag = ColorRole::SketchDimension;
  return shown;
}

bool hasRow(const std::vector<Inspection::Value>& values, const QString& name) {
  return std::any_of(values.begin(), values.end(), [&name](const Inspection::Value& v) { return v.name == name; });
}

// The rows of a pick's callout, by what was picked (mitcad#3551):
// a point's X, Y and Z; a body's Volume and Surface area; a full circle's
// Diameter and Circumference; an arc's Diameter, Arc length and Chord
// length; a planar face's Area and Total boundary length; a cylindrical
// (or spherical) face's Diameter and Area (and a threaded one's Thread,
// mitcad#4533); a toroidal face's ring and Area;
// a straight or other edge's Length, a rim's Cylinder diameter and Cylinder
// radius before it (mitcad#6404); anything else the panel's values that
// are not positions or directions, by their names.
QStringList calloutNames(const std::vector<Inspection::Value>& values, bool planar) {
  if (hasRow(values, QObject::tr("X"))) {
    return {QObject::tr("X"), QObject::tr("Y"), QObject::tr("Z")};
  }
  if (hasRow(values, QObject::tr("Volume"))) {
    return {QObject::tr("Volume"), QObject::tr("Surface area")};
  }
  if (hasRow(values, QObject::tr("Circumference"))) {
    return {QObject::tr("Diameter"), QObject::tr("Circumference")};
  }
  if (hasRow(values, QObject::tr("Arc length"))) {
    return {QObject::tr("Diameter"), QObject::tr("Arc length"), QObject::tr("Chord length")};
  }
  if (hasRow(values, QObject::tr("Area"))) {
    if (hasRow(values, QObject::tr("Outer diameter"))) {
      return {QObject::tr("Inner diameter"), QObject::tr("Outer diameter"), QObject::tr("Tube radius"),
              QObject::tr("Area")};
    }
    if (!planar && hasRow(values, QObject::tr("Diameter"))) {
      // A threaded hole's Thread under them, as on the card (mitcad#4533).
      if (hasRow(values, QObject::tr("Thread"))) {
        return {QObject::tr("Diameter"), QObject::tr("Area"), QObject::tr("Thread")};
      }
      return {QObject::tr("Diameter"), QObject::tr("Area")};
    }
    return {QObject::tr("Area"), QObject::tr("Total boundary length")};
  }
  if (hasRow(values, QObject::tr("Length"))) {
    if (hasRow(values, QObject::tr("Cylinder diameter"))) {
      return {QObject::tr("Cylinder diameter"), QObject::tr("Cylinder radius"), QObject::tr("Length")};
    }
    return {QObject::tr("Length")};
  }
  QStringList names;
  for (const Inspection::Value& value : values) {
    if (value.name != QObject::tr("Axis through") && value.name != QObject::tr("Axis direction") &&
        value.name != QObject::tr("Center")) {
      names << value.name;
    }
  }
  return names;
}

// A pick's callout at `anchor`: its group's rows by `names`, keyed as the
// group's rows hover ("2 Area"), tagged in the pick's input color; the
// rows marked to tell the session when the pointer is over them. Each
// pick's callout has a key of its own ("pick1", "pick2"; mitcad#5213: both
// shown after the second pick), by which it keeps its place and its drag.
void addPickCallout(MeasureReadout& readout, Inspection::Group& group, int number, const QStringList& names,
                    const gp_Pnt& anchor) {
  MeasureCallout callout;
  callout.key = QStringLiteral("pick%1").arg(number);
  callout.anchor = anchor;
  for (const QString& name : names) {
    for (Inspection::Value& value : group.values) {
      if (value.name != name) {
        continue;
      }
      value.hover = true;
      MeasureReadoutRow row;
      row.name = value.name;
      row.value = value.value;
      row.tip = value.tip;
      row.key = QStringLiteral("%1 %2").arg(number).arg(value.name);
      row.tag = number == 1 ? ColorRole::Input1 : ColorRole::Input2;
      callout.rows.push_back(row);
    }
  }
  if (!callout.rows.empty() && finitePoint(anchor)) {
    readout.callouts.push_back(callout);
  }
}

std::optional<gp_Pnt> jsonPoint(const QJsonValue& value) {
  const QJsonArray a = value.toArray();
  if (a.size() != 3 || !a.at(0).isDouble() || !a.at(1).isDouble() || !a.at(2).isDouble()) {
    return std::nullopt;
  }
  const gp_Pnt p = pointOf(a);
  return finitePoint(p) ? std::optional<gp_Pnt>(p) : std::nullopt;
}

// A point on a shape the view shows: the middle of its first face's
// parameters, else of its first edge's, else its first vertex; none for an
// empty shape.
std::optional<gp_Pnt> pointOnShape(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return std::nullopt;
  }
  try {
    if (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More()) {
      const BRepAdaptor_Surface surface(TopoDS::Face(faces.Current()));
      return surface.Value((surface.FirstUParameter() + surface.LastUParameter()) / 2.0,
                           (surface.FirstVParameter() + surface.LastVParameter()) / 2.0);
    }
    if (TopExp_Explorer edges(shape, TopAbs_EDGE); edges.More()) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
      return curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
    }
    if (TopExp_Explorer vertices(shape, TopAbs_VERTEX); vertices.More()) {
      return BRep_Tool::Pnt(TopoDS::Vertex(vertices.Current()));
    }
  } catch (const Standard_Failure&) {
    // No point of it: the callout goes elsewhere.
  }
  return std::nullopt;
}

// The point of a shape nearest a click (a sketch pick's callout, at its
// click in the coordinates of its component: on the curve it picked).
std::optional<gp_Pnt> nearestOnShape(const TopoDS_Shape& shape, const std::array<double, 3>& at) {
  const gp_Pnt click(at[0], at[1], at[2]);
  if (shape.IsNull() || !finitePoint(click)) {
    return std::nullopt;
  }
  try {
    BRepExtrema_DistShapeShape nearest(BRepBuilderAPI_MakeVertex(click).Vertex(), shape);
    if (nearest.IsDone() && nearest.NbSolution() > 0) {
      return nearest.PointOnShape2(1);
    }
  } catch (const Standard_Failure&) {
    // Its own point instead.
  }
  return std::nullopt;
}

// A shape the view shows that is a curve (sketch curves, a body's edges),
// not a point or a face.
bool isCurveShape(const TopoDS_Shape& shape) {
  return !shape.IsNull() && TopExp_Explorer(shape, TopAbs_EDGE).More() && !TopExp_Explorer(shape, TopAbs_FACE).More();
}

// Measure's lengths: the design's unit and display (mitcad#1165,
// mitcad#3252), with "Also show in inches|millimeters" on each length,
// area and volume also in the other unit (mitcad#4288: "25.4 mm (1.000
// in)"); coordinates stay in the design's unit alone.
LengthFormat measureLengthFormat(const CommandContext& context) {
  LengthFormat format = context.lengthFormat();
  format.otherUnit = measureOtherUnitSetting();
  return format;
}

// Two faces' Total area and two edges' Total length (mitcad#3551): the sum
// of the picks' own values, a row of the pair's under the others.
Inspection::Value totalRow(const QString& name, const QString& value) {
  Inspection::Value row = valueRow(name, value);
  row.tip = QObject::tr("Selection 1's and Selection 2's values added together");
  return row;
}

// The radius of the cylindrical face a body's picked edge goes round
// (wallRadius), asked of the model: for an edge measured with sketch
// geometry on the shape the view shows. None for other picks.
std::optional<double> pickedWallRadius(const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::Edge) {
    return std::nullopt;
  }
  try {
    const QJsonObject answer = context.queryObject(
        QJsonObject{{QStringLiteral("query"), QStringLiteral("measure")}, {QStringLiteral("a"), measureRef(item)}});
    return wallRadius(answer.value(QStringLiteral("a")).toObject());
  } catch (const std::exception&) {
    return std::nullopt; // its Length stays, from the shape
  }
}

// `frame` (mitcad#3702): the coordinates the picks' positions, directions
// and the components are shown in (shownFrame); `known` the sketches read.
Inspection measureShapes(const SelectionItem& first, const SelectionItem* second, const CommandContext& context,
                         const MeasureFrame& frame, SketchAnswers& known) {
  Inspection result;
  QStringList log;
  QStringList parts;
  const TopoDS_Shape a = context.itemShape(first);
  const TopoDS_Shape b = second != nullptr ? context.itemShape(*second) : TopoDS_Shape();
  if (a.IsNull() || (second != nullptr && b.IsNull())) {
    result.error = QObject::tr("The selection is not there any more.");
    return result;
  }
  const LengthFormat unit = measureLengthFormat(context);
  // A pick's rows: a sketch curve's or point's by what it is, in the shown
  // coordinates (mitcad#3702), a 2D sketch line's angle in its own sketch;
  // a body's edge or vertex as the view shows it.
  const auto pickValues = [&](const SelectionItem& item, const TopoDS_Shape& shape) {
    if (!isSketchItem(item)) {
      std::vector<Inspection::Value> values = shapeValues(shape, unit, item.kind == SelectKind::Edge);
      // The shape is the edge alone: the face beside it is the model's to
      // tell (mitcad#6404).
      if (const std::optional<double> wall = pickedWallRadius(item, context)) {
        const std::vector<Inspection::Value> rows = wallRows(*wall, unit);
        values.insert(values.begin(), rows.begin(), rows.end());
      }
      return values;
    }
    std::optional<MeasureFrame> own;
    if (const PickedSketch* sketch = pickedSketch(item.owner, context, known); sketch != nullptr && !sketch->spatial) {
      own = ownSketchFrame(item, context, known);
    }
    return sketchPickValues(item, shape, context, unit, frame, own);
  };
  parts << describeShape(first, a, log, unit);
  // The panel's rows (mitcad#1010): the pair's values, then each pick's.
  result.groups.push_back(pickGroup(1, false, first, context, pickValues(first, a)));
  // Each pick's own point of the distance (its callout's place without a
  // click).
  std::optional<gp_Pnt> firstEnd;
  std::optional<gp_Pnt> lastEnd;
  // Values for the history besides the logged ones (mitcad#3702).
  QStringList recorded;
  if (second != nullptr) {
    parts << describeShape(*second, b, log, unit);
    result.groups.push_back(pickGroup(2, false, *second, context, pickValues(*second, b)));
    QStringList lines;
    const QString distanceName = pointPairDistanceName(a, b);
    BRepExtrema_DistShapeShape distance(a, b);
    if (distance.IsDone() && distance.NbSolution() > 0) {
      // The closest distance, named so (mitcad#1979), drawn as a dimension
      // line with its end marks; hovering its row paints it. Two points'
      // is their Distance (mitcad#3611).
      lines << QStringLiteral("<b>%1: %2</b>").arg(distanceName, lengthInUnit(distance.Value(), unit));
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
      Inspection::Value row = valueRow(distanceName, lengthInUnit(distance.Value(), unit));
      row.main = true;
      // Its points in the shown coordinates (mitcad#3702).
      row.tip = QObject::tr("From %1 to %2").arg(pointTextIn(frame.point(p), unit), pointTextIn(frame.point(q), unit));
      row.places = segmentPlaces(p, q);
      result.values.push_back(row);
      // The same components in the rows and the view (mitcad#3551), along
      // the shown coordinates' axes (mitcad#3702: a sketch's).
      const std::array<MeasureComponent, 3> components =
          measureComponents(p, q, unit, frame.axes(), frame.sketch);
      insertComponentRows(result.values, components);
      addDistanceReadout(result.readout, p, q, distanceReadoutRow(row), components);
      firstEnd = p;
      lastEnd = q;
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
    // Two curves' Total length (mitcad#3551): sketch curves, or a sketch
    // curve and a body's edge.
    if (isCurveShape(a) && isCurveShape(b)) {
      GProp_GProps propsA;
      GProp_GProps propsB;
      BRepGProp::LinearProperties(a, propsA);
      BRepGProp::LinearProperties(b, propsB);
      const double total = propsA.Mass() + propsB.Mass();
      result.values.push_back(totalRow(QObject::tr("Total length"), lengthInUnit(total, unit)));
    }
    // Two circular curves' Center distance (mitcad#3702): sketch circles
    // and arcs, or one and a body's circular edge, between their centres
    // where the view places them; as the model's pairs name it.
    const std::optional<gp_Circ> circleA = pickCircle(first, a);
    const std::optional<gp_Circ> circleB = pickCircle(*second, b);
    if (circleA && circleB) {
      const double centres = circleA->Location().Distance(circleB->Location());
      lines << QObject::tr("<b>Center distance: %1</b>").arg(lengthInUnit(centres, unit));
      log << QStringLiteral("center distance %1").arg(n(centres));
      Inspection::Value centreRow = valueRow(QObject::tr("Center distance"), lengthInUnit(centres, unit));
      centreRow.tip = QObject::tr("Between the centers of the two circles or arcs");
      centreRow.places = segmentPlaces(circleA->Location(), circleB->Location());
      result.values.push_back(centreRow);
      recorded << QStringLiteral("%1 %2").arg(QObject::tr("Center distance"), lengthInUnit(centres, unit));
    }
    parts << lines.join(QStringLiteral("<br>"));
  }
  // Each pick's callout (mitcad#3551; mitcad#5213: the first pick's stays
  // after the second): at its click, on the curve or point it picked; else
  // at its own point of the distance, or a point of it.
  {
    const int picks = second != nullptr ? 2 : 1;
    for (int number = 1; number <= picks; ++number) {
      const SelectionItem& item = number == 2 ? *second : first;
      const TopoDS_Shape& shape = number == 2 ? b : a;
      const std::optional<gp_Pnt>& end = number == 2 ? lastEnd : firstEnd;
      std::optional<gp_Pnt> anchor = item.at ? nearestOnShape(shape, *item.at) : std::nullopt;
      if (!anchor) {
        anchor = end ? end : pointOnShape(shape);
      }
      Inspection::Group& group = result.groups[static_cast<std::size_t>(number - 1)];
      if (anchor) {
        addPickCallout(result.readout, group, number, calloutNames(group.values, false), *anchor);
      }
    }
    result.readout.identity = readoutIdentity(first, second);
  }
  // The picks' Sweep angle and Smallest radius of curvature (mitcad#3702) and
  // a rim's cylinder (mitcad#6404) for the history, as their rows say them.
  for (const Inspection::Group& group : result.groups) {
    for (const Inspection::Value& value : group.values) {
      if (value.name == QObject::tr("Sweep angle") || value.name == QObject::tr("Smallest radius of curvature") ||
          value.name == QObject::tr("Cylinder diameter") || value.name == QObject::tr("Cylinder radius")) {
        recorded << QStringLiteral("%1 %2").arg(value.name, value.value);
      }
    }
  }
  // A single sketch curve's chain or loop (mitcad#3702), a group after the
  // pick's own.
  if (second == nullptr && first.kind == SelectKind::SketchCurve) {
    if (std::optional<Inspection::Group> chain = chainGroup(first, context, unit, frame, known)) {
      result.groups.push_back(std::move(*chain));
    }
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
      // The one pick is the point (a sketch point), in the design's unit
      // and the shown coordinates (mitcad#3702).
      const QString position =
          a.ShapeType() == TopAbs_VERTEX ? pointTextIn(frame.point(BRep_Tool::Pnt(TopoDS::Vertex(a))), unit) : value;
      result.record.values << QStringLiteral("%1 %2").arg(QObject::tr("Position"), position);
    } else if (key == QStringLiteral("distance")) {
      // The closest distance, as the panel's row names it (mitcad#1979,
      // mitcad#3611).
      result.record.values << QStringLiteral("%1 %2").arg(pointPairDistanceName(a, b),
                                                          lengthInUnit(value.toDouble(), unit));
    } else if (key == QStringLiteral("radius") || key == QStringLiteral("diameter") ||
               (key == QStringLiteral("length") && second == nullptr)) {
      QString label = key;
      label[0] = label[0].toUpper();
      result.record.values << QStringLiteral("%1 %2").arg(label, lengthInUnit(value.toDouble(), unit));
    }
  }
  result.record.values << recorded;
  result.record.main = mainValue(result);
  result.record.kinds = pickedKinds(first, second);
  return result;
}

// ---------------------------------------------------------------------------
// Measure's several edges or sketch curves in Selection 1 (mitcad#4419,
// GitHub mitcad/Mitcad#1528; app/COMMANDS.md "Measure's several edges in
// Selection 1"): a Ctrl + click (Cmd on macOS) adds an edge or a sketch
// curve to Selection 1 or takes it out (InputDef::ctrlAddsKinds); while it
// holds several, Selection 2 is hidden and empty, and Measure shows their
// count and Total length (each pick once) in the panel, the view and the
// history.

// Where a row's hover paints a pick of the set: a body's edge or a sketch
// curve, where its occurrence places it.
QJsonObject pickSetPlace(const SelectionItem& item) {
  if (item.kind == SelectKind::SketchCurve) {
    return sketchCurvePlaces(item, {item.name}).first().toObject();
  }
  QJsonObject place{{QStringLiteral("kind"), QStringLiteral("edge")},
                    {QStringLiteral("body"), item.owner},
                    {QStringLiteral("name"), item.name}};
  if (!item.occurrence.isEmpty()) {
    place.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  return place;
}

// Selection 1's several edges or sketch curves (one kind, two or more):
// the group "Selection 1: n edges" ("n curves") with their Total length,
// whose hover, as the group's header's, paints them all; the view's
// callout of the last pick shows it; the history records the count and
// the Total length.
Inspection measurePickSet(const Selection& picks, const CommandContext& context) {
  Inspection result;
  const LengthFormat unit = measureLengthFormat(context);
  const bool curves = std::all_of(picks.cbegin(), picks.cend(),
                                  [](const SelectionItem& item) { return item.kind == SelectKind::SketchCurve; });
  double total = 0.0;
  QJsonArray places;
  QStringList owners;
  TopoDS_Shape lastShape;
  for (const SelectionItem& item : picks) {
    TopoDS_Shape shape;
    try {
      shape = context.itemShape(item);
    } catch (const std::exception&) {
      shape.Nullify();
    }
    if (shape.IsNull()) {
      result.error = QObject::tr("The selection is not there any more.");
      return result;
    }
    try {
      GProp_GProps props;
      BRepGProp::LinearProperties(shape, props);
      total += props.Mass();
    } catch (const Standard_Failure&) {
      result.error = QObject::tr("The length of a picked edge or curve could not be measured.");
      return result;
    }
    places.append(pickSetPlace(item));
    QString owner;
    try {
      owner = curves ? context.featureName(item.owner) : context.bodyName(item.owner);
    } catch (const std::exception&) {
      owner.clear(); // the count alone names them
    }
    if (!owner.isEmpty() && !owners.contains(owner)) {
      owners << owner;
    }
    lastShape = shape;
  }
  const int count = static_cast<int>(picks.size());
  const QString totalText = lengthInUnit(total, unit);
  Inspection::Group group;
  group.title = (curves ? QObject::tr("Selection 1: %1 curves") : QObject::tr("Selection 1: %1 edges")).arg(count);
  group.places = places;
  Inspection::Value totalLength = valueRow(QObject::tr("Total length"), totalText);
  totalLength.tip = curves ? QObject::tr("The lengths of the picked curves added together, each curve once")
                           : QObject::tr("The lengths of the picked edges added together, each edge once");
  totalLength.places = places;
  // The edges' Total length as a parameter (mitcad#4708); sketch curves
  // are no picks of a Measured Parameter.
  if (!curves) {
    QJsonArray edges;
    for (const SelectionItem& item : picks) {
      if (const std::optional<QJsonObject> pick = parameterPick(item)) {
        edges.append(*pick);
      }
    }
    if (edges.size() == picks.size()) {
      totalLength.parameter = parameterOffer(QStringLiteral("total_length"), measuredText(total, "mm"), edges);
    }
  }
  group.values.push_back(totalLength);
  result.groups.push_back(std::move(group));
  // The last pick's callout: at its click, on the edge or curve it picked;
  // else at a point of it.
  const SelectionItem& last = picks.last();
  std::optional<gp_Pnt> anchor = last.at ? nearestOnShape(lastShape, *last.at) : std::nullopt;
  if (!anchor) {
    anchor = pointOnShape(lastShape);
  }
  if (anchor) {
    addPickCallout(result.readout, result.groups.back(), 1, {QObject::tr("Total length")}, *anchor);
  }
  QStringList identity;
  for (const SelectionItem& item : picks) {
    identity << item.logDescription() + QLatin1Char('@') + item.occurrence;
  }
  result.readout.identity = identity.join(QLatin1Char('\n'));
  const QString counted = (curves ? QObject::tr("%1 curves") : QObject::tr("%1 edges")).arg(count);
  result.text = QStringLiteral("%1<br><b>%2: %3</b>").arg(counted, QObject::tr("Total length"), totalText);
  result.log = QStringLiteral("%1 %2, total length %3")
                   .arg(count)
                   .arg(curves ? QStringLiteral("curves") : QStringLiteral("edges"), n(total));
  // For the history (mitcad#648): "3 edges of Body1" and their Total length.
  result.record.picked =
      owners.isEmpty() ? counted : QObject::tr("%1 of %2").arg(counted, owners.join(QStringLiteral(", ")));
  result.record.values << QStringLiteral("%1 %2").arg(QObject::tr("Total length"), totalText);
  result.record.main = totalText;
  result.record.kinds = counted;
  return result;
}

// ---------------------------------------------------------------------------
// Measure's Points on Faces (mitcad#4114, app/COMMANDS.md "Measure's Points
// on Faces"): each pick is the point where its click hit a face, with no
// snap to the face's vertices, edges or the sketches on it; two such points
// give their straight Distance with Δx, Δy and Δz, as two fixed points do
// (mitcad#3611), and the click after the pair starts a new one.

const QString kPointsFilter = QStringLiteral("points");
const QString kClickPoint1 = QStringLiteral("point_a");
const QString kClickPoint2 = QStringLiteral("point_b");
// Set (a state text, not an input) while Point 2 completes the pair that
// Point 1 started: the next click on a face is the next pair's Point 1.
const QString kClickPointsPaired = QStringLiteral("points_paired");

bool pointsOnFaces(const CommandState& state) {
  return state.choice(QStringLiteral("filter")) == kPointsFilter;
}

// Where a pick's click hit its face, in the design's coordinates: the
// `measure` query's `at`, placed by the pick's occurrence and the explode
// view shown, as the click's callout is placed (mitcad#3551); none without
// a click.
std::optional<gp_Pnt> clickedPoint(const SelectionItem& item, const CommandContext& context) {
  if (!item.at) {
    return std::nullopt;
  }
  const std::array<double, 3>& at = *item.at;
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("measure")},
                      {QStringLiteral("a"), measureRef(item)},
                      {QStringLiteral("a_at"), QJsonArray{at[0], at[1], at[2]}}};
  if (const QJsonObject exploded = context.shownExplode(); !exploded.isEmpty()) {
    request.insert(QStringLiteral("explode"), exploded);
  }
  const QJsonObject answer = context.queryObject(request);
  return jsonPoint(answer.value(QStringLiteral("a")).toObject().value(QStringLiteral("at")));
}

// A clicked point's group: "Point 1: on spherical face" with its X, Y and
// Z, each painting the point while the pointer is over it.
Inspection::Group clickedPointGroup(int number, const SelectionItem& item, const gp_Pnt& p,
                                    const CommandContext& context, const LengthFormat& unit) {
  Inspection::Group group;
  group.title = QObject::tr("Point %1: on %2").arg(number).arg(pickKind(item, context));
  const std::array<std::pair<QString, double>, 3> coordinates = {
      std::make_pair(QObject::tr("X"), p.X()), std::make_pair(QObject::tr("Y"), p.Y()),
      std::make_pair(QObject::tr("Z"), p.Z())};
  for (const auto& [name, value] : coordinates) {
    Inspection::Value row = valueRow(name, coordinateRowText(value, unit));
    row.places = pointPlaces(p);
    group.values.push_back(row);
  }
  return group;
}

// Point 1 alone, or Point 1 and Point 2: their Distance first, larger, with
// Δx, Δy and Δz under it, then each point's group; in the view the line
// between them with a dot at each end, the marks 1 and 2, the components'
// path and the callouts (mitcad#3551); Point 1 alone its dot and mark 1.
Inspection measureClickedPoints(const CommandState& state, const CommandContext& context) {
  Inspection result;
  result.record.inputs = QStringList{kClickPoint1, kClickPoint2};
  result.record.clicks = true;
  const Selection& firsts = state.items(kClickPoint1);
  if (firsts.isEmpty()) {
    return result;
  }
  const SelectionItem& first = firsts.first();
  const Selection& seconds = state.items(kClickPoint2);
  const SelectionItem* second = seconds.isEmpty() ? nullptr : &seconds.first();
  const std::optional<gp_Pnt> p = clickedPoint(first, context);
  const std::optional<gp_Pnt> q = second != nullptr ? clickedPoint(*second, context) : std::nullopt;
  if (!p || (second != nullptr && !q)) {
    result.error = QObject::tr("Where the face was clicked is not known: click the face again.");
    return result;
  }
  const LengthFormat unit = measureLengthFormat(context);
  const QString unitName = unit.unit.isEmpty() ? QStringLiteral("mm") : unit.unit;
  QStringList lines;
  // In mm for the UI tests, as Measure's other log lines.
  QStringList log{QStringLiteral("point 1 %1").arg(pointText(*p))};
  TopoDS_Compound drawn;
  BRep_Builder builder;
  builder.MakeCompound(drawn);
  if (q) {
    const double distance = p->Distance(*q);
    const QString between = QObject::tr("From %1 to %2").arg(pointTextIn(*p, unit), pointTextIn(*q, unit));
    Inspection::Value distanceRow = valueRow(QObject::tr("Distance"), lengthInUnit(distance, unit));
    distanceRow.main = true;
    distanceRow.tip = between;
    distanceRow.places = segmentPlaces(*p, *q);
    result.values.push_back(distanceRow);
    // The same components in the rows and the view.
    const std::array<MeasureComponent, 3> components = measureComponents(*p, *q, unit);
    insertComponentRows(result.values, components);
    addDistanceReadout(result.readout, *p, *q, distanceReadoutRow(result.values.front()), components);
    addDimension(builder, drawn, *p, *q);
    lines << QStringLiteral("<b>%1: %2</b>").arg(QObject::tr("Distance"), lengthInUnit(distance, unit));
    lines << QObject::tr("Δx %1, Δy %2, Δz %3 %4")
                 .arg(coordinateInUnit(q->X() - p->X(), unit), coordinateInUnit(q->Y() - p->Y(), unit),
                      coordinateInUnit(q->Z() - p->Z(), unit), unitName);
    lines << between;
    log << QStringLiteral("point 2 %1").arg(pointText(*q)) << QStringLiteral("distance %1").arg(n(distance))
        << QStringLiteral("delta %1").arg(pointText(gp_Pnt(q->XYZ() - p->XYZ())));
    result.record.values << QStringLiteral("%1 %2").arg(QObject::tr("Distance"), lengthInUnit(distance, unit));
  } else {
    // Point 1 alone: its dot and mark 1 until Point 2 is clicked.
    result.readout.first = *p;
    addDimension(builder, drawn, *p, *p);
    lines << QObject::tr("Position: %1").arg(pointTextIn(*p, unit));
    result.record.values << QStringLiteral("%1 %2").arg(QObject::tr("Position"), pointTextIn(*p, unit));
  }
  result.groups.push_back(clickedPointGroup(1, first, *p, context, unit));
  if (q) {
    result.groups.push_back(clickedPointGroup(2, *second, *q, context, unit));
  }
  // Each point's callout with its X, Y and Z, at the point (mitcad#5213:
  // Point 1's stays after Point 2).
  addPickCallout(result.readout, result.groups[0], 1, calloutNames(result.groups[0].values, false), *p);
  if (q) {
    addPickCallout(result.readout, result.groups[1], 2, calloutNames(result.groups[1].values, false), *q);
  }
  // Another spot on the same face is another measurement: its callouts
  // placed afresh.
  result.readout.identity = readoutIdentity(first, second) + QLatin1Char('\n') + pointText(*p) +
                            (q ? QLatin1Char('\n') + pointText(*q) : QString());
  TopoDS_Iterator anything(drawn);
  if (anything.More()) {
    result.shape = drawn;
    result.measurementWire = true;
  }
  result.text = lines.join(QStringLiteral("<br>"));
  result.log = log.join(QStringLiteral(", "));
  // For the history (mitcad#648): "Point on Face of Body1 ↔ Point on Face
  // of Body1", its main value and "Point ↔ Point".
  result.record.picked = QObject::tr("Point on %1").arg(pickedName(first, context));
  result.record.kinds = QObject::tr("Point");
  if (second != nullptr) {
    result.record.picked += QStringLiteral(" ↔ ") + QObject::tr("Point on %1").arg(pickedName(*second, context));
    result.record.kinds += QStringLiteral(" ↔ ") + QObject::tr("Point");
  }
  result.record.main = mainValue(result);
  return result;
}

// Point 2's click (mitcad#4114): with the pair complete, the next pair's
// Point 1, Point 2 emptied for its click; else Point 2, where it was
// clicked now (also on the face it holds already).
void clickPoint2(const SelectionItem& item, CommandState& state, const CommandContext&) {
  if (!state.text(kClickPointsPaired).isEmpty()) {
    state.setItems(kClickPoint1, Selection{item});
    state.setItems(kClickPoint2, Selection());
  } else {
    state.setItems(kClickPoint2, Selection{item});
  }
}

// ---------------------------------------------------------------------------
// Measure's face sets with Tangent Chain and a sheet body's Flat Pattern
// (mitcad#5421, GitHub mitcad/Mitcad#1740; app/COMMANDS.md "Measure: face
// sets with Tangent Chain and a sheet's Flat Pattern"). Ctrl + click (Cmd
// on macOS) adds faces to Selection 1 as it adds edges; with Tangent Chain
// on a face picked takes its whole tangent chain. Several faces show
// their Total area and the Boundary length of the set, edges two picked
// faces share left out; a Ctrl + click on an edge of that boundary turns
// Selection 1 into the edges of the edge's loop. Under Bodies, a sheet
// body's group is followed by its Flat Pattern's Outer and Inner.

const QString kMeasureTangentChain = QStringLiteral("tangent_chain");

// The sheets the view shows as their Flat Pattern (Show Flat Pattern,
// mitcad#210: the developed solid drawn in place of the folded body).
QSet<QString> shownFlatBodies(const CommandContext& context) {
  QSet<QString> flat;
  try {
    for (const QJsonValue& value : context.queryArray(QStringLiteral("sheet_bodies"))) {
      const QJsonObject pattern = value.toObject().value(QStringLiteral("flat_pattern")).toObject();
      if (pattern.value(QStringLiteral("shown")).toBool() &&
          pattern.value(QStringLiteral("status")).toString() == QStringLiteral("valid")) {
        flat.insert(value.toObject().value(QStringLiteral("body")).toString());
      }
    }
  } catch (const std::exception&) {
    flat.clear(); // no sheets read: none shown flat
  }
  return flat;
}

// Why a face, edge or vertex picked on a sheet shown as its Flat Pattern
// is not measured (mitcad#5421): the `measure` query measures picks on the
// folded body, whose face of the same name is not the developed face the
// view shows. Empty when no pick is on such a sheet.
QString flatShownRefusal(const Selection& first, const Selection& second, const CommandContext& context) {
  const auto onBody = [](const Selection& picks) {
    return std::any_of(picks.cbegin(), picks.cend(), [](const SelectionItem& item) {
      return item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex;
    });
  };
  if (!onBody(first) && !onBody(second)) {
    return QString();
  }
  const QSet<QString> flat = shownFlatBodies(context);
  if (flat.isEmpty()) {
    return QString();
  }
  for (const Selection* picks : {&first, &second}) {
    for (const SelectionItem& item : *picks) {
      if ((item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex) &&
          flat.contains(item.owner)) {
        qDebug().noquote() << QStringLiteral("Measure: %1 is on a sheet shown as its Flat Pattern: not measured")
                                  .arg(item.logDescription());
        return QObject::tr("This sheet is shown as its Flat Pattern, and Measure measures faces, edges and vertices "
                           "on the folded sheet. Turn off Show Flat Pattern to measure them, or choose Bodies in "
                           "Selection Filter for the Flat Pattern's Outer and Inner.");
      }
    }
  }
  return QString();
}

// A face picked into `key` with Tangent Chain on (mitcad#5421): the faces
// of its tangent chain (the model's `tangent_chains` query, as the hover
// shows it) that the input does not hold yet are added after it, so that a
// click on a flange takes the bends and flanges that continue it smoothly.
void addTangentChain(const QString& key, const SelectionItem& item, CommandState& state,
                     const CommandContext& context) {
  if (item.kind != SelectKind::Face || item.owner.isEmpty() || !state.checked(kMeasureTangentChain)) {
    return;
  }
  QJsonArray chains;
  try {
    chains = context
                 .queryObject(QJsonObject{{QStringLiteral("query"), QStringLiteral("tangent_chains")},
                                          {QStringLiteral("body"), item.owner},
                                          {QStringLiteral("faces"), true}})
                 .value(QStringLiteral("chains"))
                 .toArray();
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("Measure: the tangent chain of %1 could not be read: %2")
                                .arg(item.logDescription(), logname::text(QString::fromUtf8(error.what())));
    return;
  }
  for (const QJsonValue& value : chains) {
    const QJsonArray chain = value.toArray();
    if (!chain.contains(QJsonValue(item.name))) {
      continue;
    }
    Selection& picks = state.items(key);
    int added = 0;
    for (const QJsonValue& name : chain) {
      SelectionItem face;
      face.kind = SelectKind::Face;
      face.owner = item.owner;
      face.name = name.toString();
      face.occurrence = item.occurrence;
      if (!face.name.isEmpty() && !picks.contains(face)) {
        picks.append(face);
        ++added;
      }
    }
    qDebug().noquote() << QStringLiteral("Measure Tangent Chain: %1 takes %2 faces (%3 added)")
                              .arg(item.logDescription())
                              .arg(chain.size())
                              .arg(added);
    return;
  }
}

// A body's edges as a face set's boundary reads them (MeasureSets.hpp):
// the faces each lies between, its vertices, and, for those on a face of
// the set, its length and whether it lies on that face's outer wire.
std::vector<FaceSetEdge> faceSetEdges(const geometry::Shape& body, const std::set<int>& faces) {
  std::set<int> outer;
  for (const int face : faces) {
    const TopoDS_Wire wire = BRepTools::OuterWire(body.face(face));
    if (wire.IsNull()) {
      continue;
    }
    for (TopExp_Explorer edges(wire, TopAbs_EDGE); edges.More(); edges.Next()) {
      outer.insert(body.edge_index(edges.Current()));
    }
  }
  std::vector<FaceSetEdge> edges(static_cast<std::size_t>(body.edge_count()));
  for (int i = 0; i < body.edge_count(); ++i) {
    FaceSetEdge& edge = edges[static_cast<std::size_t>(i)];
    edge.faces = body.edge_faces(i);
    if (faces.count(edge.faces[0]) == 0 && faces.count(edge.faces[1]) == 0) {
      continue; // not on the set: no length needed
    }
    const TopoDS_Edge& shape = body.edge(i);
    edge.vertices = {{body.vertex_index(TopExp::FirstVertex(shape)), body.vertex_index(TopExp::LastVertex(shape))}};
    if (!BRep_Tool::Degenerated(shape)) {
      GProp_GProps props;
      BRepGProp::LinearProperties(shape, props);
      edge.length = props.Mass();
    }
    edge.outerWire = outer.count(i) > 0;
  }
  return edges;
}

// The faces of a body placement among Selection 1's picks, with the
// body's shape and their boundary.
struct PlacedFaceSet {
  QString owner;
  QString occurrence;
  Selection picks;
  std::shared_ptr<geometry::Shape> body;
  std::set<int> faces;
  FaceSetBoundary boundary;
};

// Selection 1's faces by body placement, each with its boundary; an error
// in words when a pick is not there any more.
std::vector<PlacedFaceSet> placedFaceSets(const Selection& picks, const CommandContext& context, QString& error) {
  std::vector<PlacedFaceSet> sets;
  for (const SelectionItem& item : picks) {
    const auto found = std::find_if(sets.begin(), sets.end(), [&item](const PlacedFaceSet& placed) {
      return placed.owner == item.owner && placed.occurrence == item.occurrence;
    });
    if (found != sets.end()) {
      found->picks.append(item);
      continue;
    }
    sets.push_back(PlacedFaceSet{item.owner, item.occurrence, Selection{item}, nullptr, {}, {}});
  }
  for (PlacedFaceSet& set : sets) {
    set.body = context.bodyShape(set.owner);
    if (!set.body) {
      error = QObject::tr("The selection is not there any more.");
      return {};
    }
    for (const SelectionItem& item : std::as_const(set.picks)) {
      const std::vector<int> found = set.body->find_faces(item.name.toStdString());
      if (found.empty()) {
        error = QObject::tr("The selection is not there any more.");
        return {};
      }
      set.faces.insert(found.cbegin(), found.cend());
    }
    try {
      const std::vector<FaceSetEdge> edges = faceSetEdges(*set.body, set.faces);
      set.boundary = faceSetBoundary(edges, std::vector<int>(set.faces.cbegin(), set.faces.cend()));
    } catch (const Standard_Failure&) {
      error = QObject::tr("The boundary of the picked faces could not be measured.");
      return {};
    }
  }
  return sets;
}

// Where a row's hover paints a body's face or edge, where its occurrence
// places it.
QJsonObject placedTopology(const QString& kind, const QString& body, const QString& name, const QString& occurrence) {
  QJsonObject place{{QStringLiteral("kind"), kind}, {QStringLiteral("body"), body}, {QStringLiteral("name"), name}};
  if (!occurrence.isEmpty()) {
    place.insert(QStringLiteral("occurrence"), occurrence);
  }
  return place;
}

// Selection 1's several faces (mitcad#5421): the group "Selection 1: n
// faces" with their Total area and the set's Boundary length (with Outer
// and Inner where it has holes), whose hovers paint the faces and the
// boundary's edges; the view's callout of the last pick shows them; the
// history records the count and both values.
Inspection measureFaceSet(const Selection& picks, const CommandContext& context) {
  Inspection result;
  const LengthFormat unit = measureLengthFormat(context);
  QString error;
  const std::vector<PlacedFaceSet> sets = placedFaceSets(picks, context, error);
  if (!error.isEmpty()) {
    result.error = error;
    return result;
  }
  double area = 0.0;
  double boundary = 0.0;
  double outer = 0.0;
  double inner = 0.0;
  bool holes = false;
  QJsonArray facePlaces;
  QJsonArray edgePlaces;
  QStringList owners;
  for (const PlacedFaceSet& set : sets) {
    // Each face's area as the `measure` query gives it, the model's own
    // integral: the value a Total area parameter of these faces keeps
    // (mitcad#5629), as one face's Area and two faces' Total area are.
    for (const SelectionItem& item : std::as_const(set.picks)) {
      const QJsonObject request{{QStringLiteral("query"), QStringLiteral("measure")},
                                {QStringLiteral("a"), measureRef(item)}};
      QJsonValue faceArea;
      try {
        faceArea = context.queryObject(request).value(QStringLiteral("a")).toObject().value(QStringLiteral("area"));
      } catch (const std::exception&) {
        faceArea = QJsonValue(); // said below
      }
      if (!faceArea.isDouble()) {
        result.error = QObject::tr("The area of a picked face could not be measured.");
        return result;
      }
      area += faceArea.toDouble();
    }
    boundary += set.boundary.total;
    outer += set.boundary.outerLength;
    inner += set.boundary.innerLength;
    holes = holes || set.boundary.loops.size() > 1;
    for (const SelectionItem& item : set.picks) {
      facePlaces.append(placedTopology(QStringLiteral("face"), set.owner, item.name, set.occurrence));
    }
    for (const int edge : set.boundary.edges) {
      const QString name = QString::fromStdString(set.body->edge_name(edge));
      if (!name.isEmpty()) {
        edgePlaces.append(placedTopology(QStringLiteral("edge"), set.owner, name, set.occurrence));
      }
    }
    QString owner;
    try {
      owner = context.bodyName(set.owner);
    } catch (const std::exception&) {
      owner.clear(); // the count alone names them
    }
    if (!owner.isEmpty() && !owners.contains(owner)) {
      owners << owner;
    }
  }
  const int count = static_cast<int>(picks.size());
  const QString areaText = areaInUnit(area, unit);
  const QString boundaryText = lengthInUnit(boundary, unit);
  // The rows as parameters (mitcad#5629): the faces as Selection 1 holds
  // them (after Tangent Chain), each a pick of the Measured Parameter.
  QJsonArray faces;
  for (const SelectionItem& item : picks) {
    if (const std::optional<QJsonObject> pick = parameterPick(item)) {
      faces.append(*pick);
    }
  }
  const bool offers = faces.size() == picks.size();
  Inspection::Group group;
  group.title = QObject::tr("Selection 1: %1 faces").arg(count);
  group.places = facePlaces;
  Inspection::Value areaRow = valueRow(QObject::tr("Total area"), areaText);
  areaRow.tip = QObject::tr("The areas of the picked faces added together, each face once");
  areaRow.places = facePlaces;
  if (offers) {
    areaRow.parameter = parameterOffer(QStringLiteral("total_area"), measuredText(area, "mm^2"), faces);
  }
  group.values.push_back(areaRow);
  Inspection::Value boundaryRow = valueRow(QObject::tr("Boundary length"), boundaryText);
  boundaryRow.tip = QObject::tr("The faces' boundary without the edges they share; on a sheet, not the Flat Pattern");
  boundaryRow.places = edgePlaces;
  if (offers) {
    boundaryRow.parameter = parameterOffer(QStringLiteral("boundary_length"), measuredText(boundary, "mm"), faces);
  }
  group.values.push_back(boundaryRow);
  if (holes) {
    Inspection::Value outerRow = valueRow(QObject::tr("Outer"), lengthInUnit(outer, unit));
    outerRow.tip = QObject::tr("The length of the outer loop of the picked faces' boundary alone");
    if (offers) {
      outerRow.parameter = parameterOffer(QStringLiteral("outer_boundary"), measuredText(outer, "mm"), faces);
    }
    group.values.push_back(outerRow);
    Inspection::Value innerRow = valueRow(QObject::tr("Inner"), lengthInUnit(inner, unit));
    innerRow.tip = QObject::tr("The loops of the holes in the picked faces added together");
    if (offers) {
      innerRow.parameter = parameterOffer(QStringLiteral("inner_boundary"), measuredText(inner, "mm"), faces);
    }
    group.values.push_back(innerRow);
  }
  result.groups.push_back(std::move(group));
  // The last pick's callout: at its click, on the face it picked; else at
  // a point of it.
  const SelectionItem& last = picks.last();
  TopoDS_Shape lastShape;
  try {
    lastShape = context.itemShape(last);
  } catch (const std::exception&) {
    lastShape.Nullify();
  }
  if (!lastShape.IsNull()) {
    std::optional<gp_Pnt> anchor = last.at ? nearestOnShape(lastShape, *last.at) : std::nullopt;
    if (!anchor) {
      anchor = pointOnShape(lastShape);
    }
    if (anchor) {
      addPickCallout(result.readout, result.groups.back(), 1,
                     {QObject::tr("Total area"), QObject::tr("Boundary length")}, *anchor);
    }
  }
  QStringList identity;
  for (const SelectionItem& item : picks) {
    identity << item.logDescription() + QLatin1Char('@') + item.occurrence;
  }
  result.readout.identity = identity.join(QLatin1Char('\n'));
  const QString counted = QObject::tr("%1 faces").arg(count);
  result.text = QStringLiteral("%1<br><b>%2: %3</b><br><b>%4: %5</b>")
                    .arg(counted, QObject::tr("Total area"), areaText, QObject::tr("Boundary length"), boundaryText);
  result.log = QStringLiteral("%1 faces, total area %2, boundary length %3, outer %4, inner %5")
                   .arg(count)
                   .arg(n(area), n(boundary), n(outer), n(inner));
  // For the history (mitcad#648): "3 faces of Body1", the Total area and
  // the Boundary length.
  result.record.picked =
      owners.isEmpty() ? counted : QObject::tr("%1 of %2").arg(counted, owners.join(QStringLiteral(", ")));
  result.record.values << QStringLiteral("%1 %2").arg(QObject::tr("Total area"), areaText)
                       << QStringLiteral("%1 %2").arg(QObject::tr("Boundary length"), boundaryText);
  result.record.main = boundaryText;
  result.record.kinds = counted;
  return result;
}

// A Ctrl + click (Cmd on macOS) on an edge while `key` holds faces
// (InputDef::ctrlClickTurns, mitcad#5421): the edges of the boundary loop
// of the faces of the edge's body placement that the edge lies on (the
// outer loop or a hole's), in the loop's order; none for an edge off the
// boundary, which stays a plain click.
std::optional<Selection> boundaryLoopEdges(const QString& key, const SelectionItem& clicked,
                                           const CommandState& state, const CommandContext& context) {
  const Selection& held = state.items(key);
  if (clicked.kind != SelectKind::Edge || held.isEmpty() ||
      !std::all_of(held.cbegin(), held.cend(), [](const SelectionItem& item) { return item.kind == SelectKind::Face; })) {
    return std::nullopt;
  }
  Selection faces;
  for (const SelectionItem& item : held) {
    if (item.owner == clicked.owner && item.occurrence == clicked.occurrence) {
      faces.append(item);
    }
  }
  if (faces.isEmpty()) {
    return std::nullopt;
  }
  QString error;
  const std::vector<PlacedFaceSet> sets = placedFaceSets(faces, context, error);
  if (!error.isEmpty() || sets.size() != 1) {
    return std::nullopt;
  }
  const PlacedFaceSet& set = sets.front();
  // An open edge, which has no name, by its opening and its point
  // (mitcad#6374).
  std::vector<int> clickedEdges;
  if (const auto at = freeEdgePoint(clicked)) {
    if (const auto edge = freeEdgeAt(*set.body, openingOf(clicked), *at)) {
      clickedEdges.push_back(*edge);
    }
  } else {
    clickedEdges = set.body->find_edges(clicked.name.toStdString());
  }
  for (const int edge : clickedEdges) {
    const std::vector<int> loop = boundaryLoopOf(set.boundary, edge);
    if (loop.empty()) {
      continue;
    }
    Selection edges;
    for (const int member : loop) {
      SelectionItem item;
      item.kind = SelectKind::Edge;
      item.owner = set.owner;
      item.name = QString::fromStdString(set.body->edge_name(member));
      item.occurrence = set.occurrence;
      if (item.name.isEmpty()) { // an open edge of the loop
        if (const auto opening = openingOfEdge(*set.body, member)) {
          item = freeEdgeItem(set.owner, *opening, edgeMiddle(*set.body, member), set.occurrence);
          item.geometry.clear(); // not said, as the named ones
        }
      }
      if (!item.name.isEmpty() && !edges.contains(item)) {
        edges.append(item);
      }
    }
    qDebug().noquote() << QStringLiteral("Measure boundary loop: %1 lies on a loop of %2 edges of %3 faces")
                              .arg(clicked.logDescription())
                              .arg(edges.size())
                              .arg(faces.size());
    return edges;
  }
  qDebug().noquote() << QStringLiteral("Measure boundary loop: %1 is not on the boundary of the picked faces")
                            .arg(clicked.logDescription());
  return std::nullopt;
}

// A sheet body's Flat Pattern group under Bodies (mitcad#5421): "Body 1:
// Flat Pattern" with its Total boundary length, Outer and Inner, or one row
// saying why it cannot be developed; none for a body that is no sheet.
// Its three lengths offer Make Parameter… (mitcad#5629) with the body
// `picked` as the pick; the row of a sheet that cannot be developed offers
// nothing.
std::optional<Inspection::Group> flatPatternGroup(int number, const QJsonObject& measured, const LengthFormat& unit,
                                                  const SelectionItem& picked) {
  const std::vector<MeasureRow> rows =
      flatPatternRows(measured, unit, [](const QString& text) { return modelMessage(text); });
  if (rows.empty()) {
    return std::nullopt;
  }
  const QJsonObject flat = measured.value(QStringLiteral("flat_pattern")).toObject();
  const QJsonValue outer = flat.value(QStringLiteral("outer_boundary_length"));
  const QJsonValue inner = flat.value(QStringLiteral("inner_boundary_length"));
  const std::optional<QJsonObject> pick =
      outer.isDouble() && inner.isDouble() ? parameterPick(picked) : std::nullopt;
  Inspection::Group group;
  group.title = QObject::tr("Body %1: Flat Pattern").arg(number);
  for (const MeasureRow& row : rows) {
    Inspection::Value value = valueRow(row.name, row.value);
    value.tip = row.tip;
    if (pick) {
      const QJsonArray picks{*pick};
      if (row.name == QObject::tr("Total boundary length")) {
        const double total =
            flat.value(QStringLiteral("boundary_length")).toDouble(outer.toDouble() + inner.toDouble());
        value.parameter = parameterOffer(QStringLiteral("flat_total"), measuredText(total, "mm"), picks);
      } else if (row.name == QObject::tr("Outer")) {
        value.parameter = parameterOffer(QStringLiteral("flat_outer"), measuredText(outer.toDouble(), "mm"), picks);
      } else if (row.name == QObject::tr("Inner")) {
        value.parameter = parameterOffer(QStringLiteral("flat_inner"), measuredText(inner.toDouble(), "mm"), picks);
      }
    }
    group.values.push_back(value);
  }
  return group;
}

// ---------------------------------------------------------------------------
// Measure

// What Main Distance offers for the picks (mitcad#5531), kept in the state
// by the picks' change: "<the picks>|axis maximum" (each pick's log
// description and occurrence, then the options the pair has besides
// Minimum); empty while there are none.
const QString kMainDistanceOffers = QStringLiteral("main_distance_offers");

QString mainDistancePicks(const CommandState& state) {
  QStringList picks;
  for (const QString& input : {QStringLiteral("a"), QStringLiteral("b")}) {
    for (const SelectionItem& item : state.items(input)) {
      picks << item.logDescription() + QLatin1Char('@') + item.occurrence;
    }
    picks << QStringLiteral("/");
  }
  return picks.join(QLatin1Char(' '));
}

// Whether Main Distance offers `option` for the picks now: Minimum always;
// Axis and Maximum where the measure query gave the pair an axis distance
// or a maximum distance (a choice kept from other picks offers neither).
bool mainDistanceOffered(const CommandState& state, const QString& option) {
  if (option == kMainMinimum) {
    return true;
  }
  const QString offers = state.text(kMainDistanceOffers);
  const qsizetype bar = offers.lastIndexOf(QLatin1Char('|'));
  if (bar < 0 || offers.left(bar) != mainDistancePicks(state)) {
    return false;
  }
  return offers.mid(bar + 1).split(QLatin1Char(' '), Qt::SkipEmptyParts).contains(option);
}

// A pick that may have an axis (a cylindrical, conical or toroidal face, a
// circle or an arc, an axis), or whose kind of geometry the view did not
// say.
bool mayHaveAxis(const SelectionItem& item) {
  static const QStringList kRound = {QStringLiteral("cylinder"), QStringLiteral("cone"), QStringLiteral("torus"),
                                     QStringLiteral("circle"), QStringLiteral("arc")};
  return item.kind == SelectKind::Axis || item.geometry.isEmpty() || kRound.contains(item.geometry);
}

// After a change of the picks or the model (mitcad#5531): asks the measure
// query whether the pair of Selection 1 and Selection 2 has an axis
// distance and a maximum distance, and keeps what Main Distance offers
// then. Only for one model pick in each (sketch items, several picks and
// pairs without a round pick or an axis offer Minimum only).
void updateMainDistanceOffers(CommandState& state, const CommandContext& context) {
  const Selection& a = state.items(QStringLiteral("a"));
  const Selection& b = state.items(QStringLiteral("b"));
  QStringList offers;
  if (a.size() == 1 && b.size() == 1 && !isSketchItem(a.first()) && !isSketchItem(b.first()) &&
      (mayHaveAxis(a.first()) || mayHaveAxis(b.first()))) {
    QJsonObject request{{QStringLiteral("query"), QStringLiteral("measure")},
                        {QStringLiteral("a"), measureRef(a.first())},
                        {QStringLiteral("b"), measureRef(b.first())}};
    if (const QJsonObject exploded = context.shownExplode(); !exploded.isEmpty()) {
      request.insert(QStringLiteral("explode"), exploded);
    }
    QJsonObject between;
    try {
      between = context.queryObject(request).value(QStringLiteral("between")).toObject();
    } catch (const std::exception&) {
      between = QJsonObject(); // Measure's own answer says why; Minimum only
    }
    if (between.value(QStringLiteral("axis_distance")).isDouble()) {
      offers << kMainAxis;
    }
    if (between.value(QStringLiteral("max_distance")).isDouble()) {
      offers << kMainMaximum;
    }
  }
  const QString kept = offers.isEmpty() ? QString()
                                        : mainDistancePicks(state) + QLatin1Char('|') + offers.join(QLatin1Char(' '));
  if (kept == state.text(kMainDistanceOffers)) {
    return;
  }
  state.setText(kMainDistanceOffers, kept);
  qDebug().noquote() << QStringLiteral("Measure Main Distance offers: %1")
                            .arg(offers.isEmpty() ? QStringLiteral("minimum only")
                                                  : QStringLiteral("minimum, ") + offers.join(QStringLiteral(", ")));
  // A chosen option the shown row no longer offers goes back to the first
  // one, Minimum (docs/ui-conventions.md, "A choice as a row of icon
  // buttons"); while the row is hidden the choice stays for the next
  // round pair, and the readout shows the Minimum distance meanwhile
  // (mainDistanceShown).
  const QString chosen = state.choice(kMainDistance);
  if (!offers.isEmpty() && chosen != kMainMinimum && !offers.contains(chosen)) {
    state.setChoice(kMainDistance, kMainMinimum);
    qDebug().noquote() << QStringLiteral("Measure Main Distance: %1 not offered, back to minimum").arg(chosen);
  }
}

// Selection 1's change (mitcad#4419): once it holds several items,
// Selection 2, hidden then, is emptied, so that it measures nothing with
// them and is empty when Selection 1 is down to one again.
std::function<void(CommandState&, const CommandContext&)> onePickBeside(const QString& first,
                                                                       const QString& second) {
  return [first, second](CommandState& state, const CommandContext&) {
    if (state.items(first).size() > 1 && !state.items(second).isEmpty()) {
      state.setItems(second, {});
    }
  };
}

// ---------------------------------------------------------------------------
// Measure's Direction (mitcad#8215, GitHub mitcad/Mitcad#2200;
// app/command-notes/measure-direction.md): the main distance's component
// along a straight edge, a sketch line or an axis, or along the normal of a
// plane or planar face.

const QString kMeasureDirection = QStringLiteral("direction");

bool givesPull(const SelectionItem& item);

// The direction of an item givesPull takes, where the view shows it: the
// `measure` query's `line`, `axis` or `plane` of it, placed by its occurrence
// and the explode view shown as the measured picks are; a sketch line's from
// its shape, as sketch picks are measured (measureShapes). None when the item
// is not there any more or has become another shape.
std::optional<gp_Vec> pickedDirection(const SelectionItem& item, const CommandContext& context) {
  try {
    if (item.kind == SelectKind::SketchCurve) {
      const TopoDS_Shape shape = context.itemShape(item);
      const std::optional<gp_Dir> line = shape.IsNull() ? std::nullopt : lineDirection(shape);
      return line ? std::optional<gp_Vec>(gp_Vec(*line)) : std::nullopt;
    }
    QJsonObject request{{QStringLiteral("query"), QStringLiteral("measure")},
                        {QStringLiteral("a"), measureRef(item)}};
    if (const QJsonObject exploded = context.shownExplode(); !exploded.isEmpty()) {
      request.insert(QStringLiteral("explode"), exploded);
    }
    const QJsonObject measured = context.queryObject(request).value(QStringLiteral("a")).toObject();
    const QJsonArray direction =
        isPlanar(item)
            ? measured.value(QStringLiteral("plane")).toObject().value(QStringLiteral("normal")).toArray()
            : measured.value(item.kind == SelectKind::Axis ? QStringLiteral("axis") : QStringLiteral("line"))
                  .toObject()
                  .value(QStringLiteral("direction"))
                  .toArray();
    return direction.size() == 3 ? std::optional<gp_Vec>(vectorOf(direction)) : std::nullopt;
  } catch (const std::exception&) {
    return std::nullopt; // the row says so
  }
}

// What the row is measured along, for its tooltip: a component, as Δx, Δy and
// Δz are, not the length of a line in the direction between two faces.
QString alongDirectionTip(const SelectionItem& item, const QString& direction) {
  switch (item.kind) {
  case SelectKind::Face:
    return QObject::tr("The component of the distance along the planar face's normal, direction %1").arg(direction);
  case SelectKind::Plane:
    return QObject::tr("The component of the distance along the plane's normal, direction %1").arg(direction);
  case SelectKind::Axis:
    return QObject::tr("The component of the distance along the axis, direction %1").arg(direction);
  case SelectKind::SketchCurve:
    return QObject::tr("The component of the distance along the sketch line, direction %1").arg(direction);
  default:
    return QObject::tr("The component of the distance along the straight edge, direction %1").arg(direction);
  }
}

// With a Direction picked, the Along direction row right under Δx, Δy and Δz
// of `result`, between the same two points (MeasureReadout::from and to), its
// dashed segment and callout in the view, its text and log, and its value in
// the History. Nothing where the result has no main distance.
void addAlongDirection(Inspection& result, const CommandState& state, const CommandContext& context) {
  const Selection& picked = state.items(kMeasureDirection);
  if (picked.isEmpty() || !result.error.isEmpty() || !result.readout.from || !result.readout.to) {
    return;
  }
  const SelectionItem& item = picked.first();
  const gp_Pnt p = *result.readout.from;
  const LengthFormat unit = measureLengthFormat(context);
  const std::optional<gp_Vec> direction = pickedDirection(item, context);
  const std::optional<MeasureAlong> along =
      direction ? measureAlong(p, *result.readout.to, *direction, unit) : std::nullopt;
  Inspection::Value row = valueRow(QObject::tr("Along direction"), along ? along->value : QObject::tr("unavailable"));
  if (along) {
    // Its direction in the coordinates the panel shows (mitcad#3702).
    SketchAnswers known;
    const Selection& firsts = state.items(measurePickInputs(state).front());
    const MeasureFrame frame =
        firsts.isEmpty() ? MeasureFrame() : shownFrame(state, firsts.first(), context, known);
    const QString shown = directionText(frame.direction(along->direction));
    row.tip = alongDirectionTip(item, shown);
    row.hover = true;
    if (along->retained) {
      row.places = segmentPlaces(p, along->foot);
    }
    addAlongReadout(result.readout, p, along->foot, distanceReadoutRow(row));
    if (const TopoDS_Edge segment = measurementSegment(p, along->foot); !segment.IsNull()) {
      TopoDS_Compound guides;
      BRep_Builder builder;
      builder.MakeCompound(guides);
      if (!result.guide.IsNull()) {
        for (TopoDS_Iterator it(result.guide); it.More(); it.Next()) {
          builder.Add(guides, it.Value());
        }
      }
      builder.Add(guides, segment);
      result.guide = guides;
    }
    result.log += QStringLiteral(", along direction %1 %2").arg(n(along->millimetres), directionText(along->direction));
    // Part of the measurement in the History: shown again, it is measured
    // along the same direction.
    result.record.values << QStringLiteral("%1 %2").arg(row.name, row.value);
    result.record.inputs << kMeasureDirection;
  } else {
    row.tip = QObject::tr("The item picked as Direction gives no direction any more: pick another");
    result.log += QStringLiteral(", along direction unavailable");
  }
  result.text += QStringLiteral("<br><b>%1: %2</b>").arg(row.name, row.value);
  // Under the distance and its three components (insertComponentRows).
  constexpr std::size_t kAfterComponents = 4;
  const std::size_t at = std::min(result.values.size(), kAfterComponents);
  result.values.insert(result.values.begin() + static_cast<std::ptrdiff_t>(at), row);
}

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
  const auto geometry = [bodies, sketches](const CommandState& s) {
    return !bodies(s) && !sketches(s) && !pointsOnFaces(s);
  };
  const SelectFilter sketchKinds = SelectKind::SketchCurve | SelectKind::SketchPoint;
  def.inputs = {
      choiceInput(QStringLiteral("filter"), QObject::tr("Selection Filter"),
                  {{QStringLiteral("geometry"), QStringLiteral("Faces, Edges and Vertices")},
                   {QStringLiteral("bodies"), QStringLiteral("Bodies")},
                   {QStringLiteral("sketch"), QStringLiteral("Sketch Curves and Points")},
                   {kPointsFilter, QStringLiteral("Points on Faces")}},
                  QStringLiteral("geometry"))
          .withTooltip(QObject::tr("What a click picks: faces, edges and vertices, whole bodies, sketch geometry "
                                   "or points on faces")),
      // Several edges, or several sketch curves, by Ctrl + click
      // (mitcad#4419): their count and Total length, Selection 2 hidden and
      // emptied meanwhile. Several faces too (mitcad#5421): their Total
      // area and Boundary length; with Tangent Chain on a face picked
      // takes its tangent chain (the hover shows it), and a Ctrl + click
      // on an edge of the faces' boundary turns them into the edges of its
      // loop. A surface body's open edges are edges of their own too, one
      // per click (mitcad#6374).
      selectionInput(QStringLiteral("a"), QObject::tr("Selection 1"), kinds, 1, 1)
          //: %1 a modifier's name: "Ctrl+click adds faces and edges".
          .withTooltip(QObject::tr("The item measured: a face, edge, vertex, datum or sketch item; "
                                   "%1+click adds faces and edges")
                           .arg(nativeModifierText(Qt::ControlModifier)))
          .withVisible(geometry)
          .withSketchesBehind()
          .withFreeEdges()
          .withCtrlAdds(SelectKind::Face | SelectKind::Edge | SelectKind::SketchCurve)
          .withCtrlClickTurns([](const SelectionItem& clicked, const CommandState& s, const CommandContext& context) {
            return boundaryLoopEdges(QStringLiteral("a"), clicked, s, context);
          })
          .withHoverChain(SelectKind::Face, kMeasureTangentChain)
          .withOnPick(
              [](const SelectionItem& item, CommandState& s, const CommandContext& context) {
                addTangentChain(QStringLiteral("a"), item, s, context);
              },
              false)
          .withOnChange([](CommandState& s, const CommandContext& context) {
            onePickBeside(QStringLiteral("a"), QStringLiteral("b"))(s, context);
            updateMainDistanceOffers(s, context); // mitcad#5531
          }),
      // After an item selected before the command, the next click is the
      // second (mitcad#3168).
      selectionInput(QStringLiteral("b"), QObject::tr("Selection 2"), kinds, 0, 1)
          .withTooltip(QObject::tr("A second item: the distance and angle between the two; empty: the first alone"))
          .withVisible([geometry](const CommandState& s) {
            return geometry(s) && s.items(QStringLiteral("a")).size() <= 1;
          })
          .withSketchesBehind()
          .withFreeEdges()
          .withActiveAfterPreselection()
          .withOnChange(updateMainDistanceOffers), // mitcad#5531
      // Off by default: Measure measures the item clicked (mitcad#5421).
      checkInput(kMeasureTangentChain, QObject::tr("Tangent Chain"), false)
          .withTooltip(QObject::tr("A face picked takes the faces that continue it smoothly, up to sharp edges"))
          .withVisible(geometry),
      // Main Distance (mitcad#5531, GitHub mitcad/Mitcad#1761): which
      // distance of two round picks is the main row, the dimension line,
      // Δx, Δy, Δz and the main callout; shown only while the pair has an
      // Axis distance, Maximum only where it has a Maximum distance.
      // Minimum, today's readout, stays the default (Right-click › Make
      // Default chooses another).
      choiceInput(kMainDistance, QObject::tr("Main Distance"),
                  {{kMainMinimum, QStringLiteral("Minimum")},
                   {kMainAxis, QStringLiteral("Axis")},
                   {kMainMaximum, QStringLiteral("Maximum")}},
                  kMainMinimum)
          .withTooltip(QObject::tr("The distance shown first: between the closest points, the axes or the "
                                   "farthest points"))
          .withChoiceIcons({{kMainMinimum, QStringLiteral("measure-main-minimum")},
                            {kMainAxis, QStringLiteral("measure-main-axis")},
                            {kMainMaximum, QStringLiteral("measure-main-maximum")}})
          .withChoiceOffered([](const CommandState& s, const QString& option) {
            return mainDistanceOffered(s, option);
          })
          .withVisible([geometry](const CommandState& s) {
            return geometry(s) && mainDistanceOffered(s, kMainAxis);
          }),
      selectionInput(QStringLiteral("body_a"), QObject::tr("Body 1"), SelectKind::Body, 1, 1)
          .withTooltip(
              QObject::tr("The body measured: its volume and surface area, a sheet's Flat Pattern outline too"))
          .withVisible(bodies),
      selectionInput(QStringLiteral("body_b"), QObject::tr("Body 2"), SelectKind::Body, 0, 1)
          .withTooltip(QObject::tr("A second body: the distance between the two; empty: the first alone"))
          .withVisible(bodies)
          .withActiveAfterPreselection(),
      selectionInput(QStringLiteral("sketch_a"), QObject::tr("Selection 1"), sketchKinds, 1, 1)
          //: %1 a modifier's name: "Ctrl+click adds curves".
          .withTooltip(QObject::tr("The sketch curve or point measured; %1+click adds curves")
                           .arg(nativeModifierText(Qt::ControlModifier)))
          .withVisible(sketches)
          .withCtrlAdds(SelectKind::SketchCurve)
          .withOnChange(onePickBeside(QStringLiteral("sketch_a"), QStringLiteral("sketch_b"))),
      selectionInput(QStringLiteral("sketch_b"), QObject::tr("Selection 2"), sketchKinds, 0, 1)
          .withTooltip(QObject::tr("A second sketch curve or point: the distance and angle between the two"))
          .withVisible([sketches](const CommandState& s) {
            return sketches(s) && s.items(QStringLiteral("sketch_a")).size() <= 1;
          })
          .withActiveAfterPreselection(),
      // Points on Faces (mitcad#4114): the points where two clicks hit
      // faces, the point under the pointer marked instead of the face; a
      // new pick of Point 1 opens a pair, Point 2's completes it, and the
      // click after it starts the next pair (clickPoint2).
      selectionInput(kClickPoint1, QObject::tr("Point 1"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("Where the first click hits a face, without snapping: the distance starts there"))
          .withVisible(pointsOnFaces)
          .withClickPoints()
          .withOnChange([](CommandState& s, const CommandContext&) { s.setText(kClickPointsPaired, QString()); }),
      selectionInput(kClickPoint2, QObject::tr("Point 2"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("Where the second click hits a face: the distance ends there"))
          .withVisible(pointsOnFaces)
          .withClickPoints()
          .withOnPick(clickPoint2, true)
          .withOnChange([](CommandState& s, const CommandContext&) {
            s.setText(kClickPointsPaired,
                      s.items(kClickPoint2).isEmpty() ? QString() : QStringLiteral("paired"));
          }),
      // Direction (mitcad#8215): the main distance's component along it as
      // a row of its own. It stays while pair after pair is measured, and
      // takes picks only when its row is clicked, so that the clicks go on
      // to the selections as without it. Not for several picks in Selection
      // 1 (mitcad#4419), which have no distance.
      selectionInput(kMeasureDirection, QObject::tr("Direction"), kPlaneKinds | kAxisKinds, 0, 1)
          .withAccepts(givesPull)
          .withTooltip(QObject::tr("Also measures along a straight edge, sketch line or axis, or a plane's or planar "
                                   "face's normal"))
          .withVisible([](const CommandState& s) { return s.items(measurePickInputs(s).front()).size() <= 1; })
          .withFreeEdges()
          .withStandingReference(),
      // The coordinates of the positions, directions and Δx, Δy, Δz
      // (mitcad#3702): the design's, or the sketch's own while every pick
      // is of one sketch occurrence; shown only then.
      choiceInput(QStringLiteral("coordinates"), QObject::tr("Coordinates"),
                  {{QStringLiteral("design"), QStringLiteral("Design")},
                   {QStringLiteral("sketch"), QStringLiteral("Sketch")}},
                  QStringLiteral("design"))
          .withTooltip(QObject::tr("Design: positions and directions in the design's coordinates. Sketch: in the "
                                   "sketch's own"))
          .withVisible([](const CommandState& s) {
            // Not for several picks in Selection 1 (mitcad#4419), which
            // show no positions or directions.
            return picksOfOneSketch(s) && s.items(measurePickInputs(s).front()).size() <= 1;
          }),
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
  // What Main Distance offers (mitcad#5531) for picks made before the
  // command and after a change of the model; the picks' own changes ask
  // again by themselves.
  def.init = updateMainDistanceOffers;
  def.modelChanged = updateMainDistanceOffers;
  // The filter's choices on a line of their own under its label, whole at
  // the panel's default width (mitcad#1010).
  def.inputs.front().fieldBelow = true;
  // It only shows: Close (mitcad#1010). What Keep as Dimension and the
  // Annotate menu add are undo steps of their own outside the panel.
  def.closeOnly = true;
  // A plain click on empty space clears the picks of the Selection Filter,
  // Selection 1 (Body 1, Point 1) taking the next click; the History keeps
  // the measurement (mitcad#5069), and Direction stays (mitcad#8215).
  def.emptyClickClears = true;
  // Ctrl + click (Cmd + click on macOS) while Selection 2 (Body 2, Point 2)
  // holds a pick chains the measurements (mitcad#5069): Selection 2 becomes
  // Selection 1, the clicked item Selection 2. With Selection 2 empty or
  // hidden, Ctrl + click adds edges and sketch curves to Selection 1
  // (mitcad#4419).
  def.ctrlClickChains = {{QStringLiteral("a"), QStringLiteral("b")},
                         {QStringLiteral("body_a"), QStringLiteral("body_b")},
                         {QStringLiteral("sketch_a"), QStringLiteral("sketch_b")},
                         {kClickPoint1, kClickPoint2}};
  const auto measure = [bodies, sketches](const CommandState& state, const CommandContext& context) -> Inspection {
    // Faces, edges and vertices of a sheet shown as its Flat Pattern are
    // not measured on the folded sheet (mitcad#5421).
    if (!bodies(state) && !sketches(state)) {
      const QStringList keys = pointsOnFaces(state) ? QStringList{kClickPoint1, kClickPoint2}
                                                    : QStringList{QStringLiteral("a"), QStringLiteral("b")};
      const QString refusal = flatShownRefusal(state.items(keys.at(0)), state.items(keys.at(1)), context);
      if (!refusal.isEmpty()) {
        Inspection refused;
        refused.error = refusal;
        refused.record.inputs = keys;
        return refused;
      }
    }
    if (pointsOnFaces(state)) {
      return measureClickedPoints(state, context); // mitcad#4114
    }
    Inspection result;
    // The inputs that hold the picks, also for the history (mitcad#648).
    const QStringList inputs = bodies(state)     ? QStringList{QStringLiteral("body_a"), QStringLiteral("body_b")}
                               : sketches(state) ? QStringList{QStringLiteral("sketch_a"), QStringLiteral("sketch_b")}
                                                 : QStringList{QStringLiteral("a"), QStringLiteral("b")};
    const Selection& first = state.items(inputs.at(0));
    const Selection& second = state.items(inputs.at(1));
    // Several edges or sketch curves in Selection 1 (mitcad#4419), several
    // faces (mitcad#5421).
    if (first.size() > 1) {
      const bool faces = std::all_of(first.cbegin(), first.cend(),
                                     [](const SelectionItem& item) { return item.kind == SelectKind::Face; });
      result = faces ? measureFaceSet(first, context) : measurePickSet(first, context);
      result.record.inputs = inputs;
      return result;
    }
    if (isSketchItem(first.first()) || (!second.isEmpty() && isSketchItem(second.first()))) {
      // In the coordinates chosen (mitcad#3702), the sketches read once.
      SketchAnswers known;
      const MeasureFrame frame = shownFrame(state, first.first(), context, known);
      result = measureShapes(first.first(), second.isEmpty() ? nullptr : &second.first(), context, frame, known);
      result.record.inputs = inputs;
      return result;
    }
    QJsonObject request{{QStringLiteral("query"), QStringLiteral("measure")},
                        {QStringLiteral("a"), measureRef(first.first())}};
    if (!second.isEmpty()) {
      request.insert(QStringLiteral("b"), measureRef(second.first()));
    }
    // Where the picks were clicked (mitcad#3551): the model places the
    // clicks where it measures the picks, for the last pick's callout.
    if (first.first().at) {
      const std::array<double, 3>& at = *first.first().at;
      request.insert(QStringLiteral("a_at"), QJsonArray{at[0], at[1], at[2]});
    }
    if (!second.isEmpty() && second.first().at) {
      const std::array<double, 3>& at = *second.first().at;
      request.insert(QStringLiteral("b_at"), QJsonArray{at[0], at[1], at[2]});
    }
    // Where an explode view shows the picks (mitcad#2328).
    if (const QJsonObject exploded = context.shownExplode(); !exploded.isEmpty()) {
      request.insert(QStringLiteral("explode"), exploded);
    }
    const QJsonObject answer = context.queryObject(request);
    QStringList log;
    QStringList parts;
    // Each pick's point of the main distance (mitcad#3551).
    std::optional<gp_Pnt> firstEnd;
    std::optional<gp_Pnt> lastEnd;
    // Shown in the design's unit (mitcad#1165) and its display of lengths
    // (mitcad#3252); the log stays in mm.
    const LengthFormat unit = measureLengthFormat(context);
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
    // Main Distance (mitcad#5531): Minimum unless the pair has the Axis or
    // the Maximum distance chosen.
    const QString main = mainDistanceShown(answer, state.choice(kMainDistance));
    if (!between.isEmpty()) {
      QStringList lines;
      // The main distance's Δx, Δy and Δz, for their offers (mitcad#6005).
      std::optional<std::array<double, 3>> mainDeltas;
      const bool planeGap = between.value(QStringLiteral("main")).toString() == QStringLiteral("offset");
      const bool byMinimum = main == kMainMinimum;
      const double minimum = between.value(QStringLiteral("distance")).toDouble();
      const QString mainKey = main == kMainAxis      ? QStringLiteral("axis_distance")
                              : main == kMainMaximum ? QStringLiteral("max_distance")
                              : planeGap             ? QStringLiteral("offset")
                                                     : QStringLiteral("distance");
      const double distance = between.value(mainKey).toDouble();
      // A plane gap's and two fixed points' main value is their Distance
      // (mitcad#3611); every other pair's is the closest one, its Minimum
      // distance (mitcad#1979), as the idle card names it; or the Axis or
      // Maximum distance Main Distance chose (mitcad#5531).
      const QString distanceName = mainDistanceName(answer, main);
      lines << QStringLiteral("<b>%1: %2</b>").arg(distanceName, lengthInUnit(distance, unit));
      log << QStringLiteral("distance %1").arg(n(distance));
      if (!byMinimum) {
        log << QStringLiteral("main %1").arg(main);
      }
      // The panel's rows (mitcad#1010): the distance first, larger, the
      // points it is measured between in its tooltip, Δx, Δy and Δz as
      // rows under it (mitcad#1167).
      Inspection::Value distanceRow = valueRow(distanceName, lengthInUnit(distance, unit));
      distanceRow.main = true;
      result.values.push_back(distanceRow);
      // The closest distance beside another main one: a plane gap's
      // distinct minimum, or Axis's and Maximum's Minimum distance
      // (mitcad#5531), each an ordinary row with its own points.
      if (!byMinimum || (planeGap && std::abs(minimum - distance) > 1e-6)) {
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
      // plane gap, including faces with no common projection (mitcad#1161);
      // Main Distance's Axis or Maximum their own (mitcad#5531).
      const QJsonArray mainPoints = between
                                        .value(main == kMainAxis      ? QStringLiteral("axis_points")
                                               : main == kMainMaximum ? QStringLiteral("max_points")
                                                                      : QStringLiteral("main_points"))
                                        .toArray();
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
        // The Maximum distance says what it is (mitcad#5531): not the idle
        // card's Maximum distance between faces.
        result.values.front().tip =
            main == kMainMaximum
                ? QObject::tr("The farthest points of the two picks across their axes, from %1 to %2")
                      .arg(xyzIn(a, unit), xyzIn(c, unit))
                : QObject::tr("From %1 to %2").arg(xyzIn(a, unit), xyzIn(c, unit));
        result.values.front().places = segmentPlaces(p, q);
        // The same components in the rows and the view (mitcad#3551).
        const std::array<MeasureComponent, 3> components = measureComponents(p, q, unit);
        insertComponentRows(result.values, components);
        addDistanceReadout(result.readout, p, q, distanceReadoutRow(result.values.front()), components);
        mainDeltas = std::array<double, 3>{components[0].millimetres, components[1].millimetres,
                                           components[2].millimetres};
        firstEnd = p;
        lastEnd = q;
        addDimension(builder, drawn, p, q);
        result.measurementWire = true;
        if (planeGap) {
          log << QStringLiteral("plane dimension from %1 to %2").arg(xyz(a), xyz(c));
        }
      }
      // With an axis (mitcad#647): the axes' distance beside the closest
      // one (parallel, skew or meeting axes, an axis and a point or a
      // parallel plane), where it is measured, and two circles' centres.
      // The main distance already where Main Distance chose it
      // (mitcad#5531): no second row, dashed segment or callout then.
      if (between.value(QStringLiteral("axis_distance")).isDouble() && main == kMainAxis) {
        log << QStringLiteral("axis distance %1").arg(n(between.value(QStringLiteral("axis_distance")).toDouble()));
      } else if (between.value(QStringLiteral("axis_distance")).isDouble()) {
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
          // Its callout in the view too (mitcad#5213), beside the main
          // distance's, on a leader to the dashed segment's middle, keyed
          // by the row (hovering either lights the other).
          axisRow.hover = true;
          if (finitePoint(p) && finitePoint(q)) {
            addAxisReadout(result.readout, p, q, distanceReadoutRow(axisRow));
          }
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
      if (main == kMainMaximum) {
        log << QStringLiteral("maximum distance %1").arg(n(between.value(QStringLiteral("max_distance")).toDouble()));
      }
      // Two faces' Total area, two edges' Total length (mitcad#3551): the
      // picks' own values added; other pairs have none.
      const QJsonObject itemA = answer.value(QStringLiteral("a")).toObject();
      const QJsonObject itemB = answer.value(QStringLiteral("b")).toObject();
      const auto both = [&itemA, &itemB](const QString& kind, const QString& key) {
        return itemA.value(QStringLiteral("kind")).toString() == kind &&
               itemB.value(QStringLiteral("kind")).toString() == kind && itemA.value(key).isDouble() &&
               itemB.value(key).isDouble();
      };
      const auto sum = [&itemA, &itemB](const QString& key) {
        return itemA.value(key).toDouble() + itemB.value(key).toDouble();
      };
      if (both(QStringLiteral("face"), QStringLiteral("area"))) {
        result.values.push_back(totalRow(QObject::tr("Total area"), areaInUnit(sum(QStringLiteral("area")), unit)));
      } else if (both(QStringLiteral("edge"), QStringLiteral("length"))) {
        result.values.push_back(
            totalRow(QObject::tr("Total length"), lengthInUnit(sum(QStringLiteral("length")), unit)));
      }
      // Their values as parameters (mitcad#4708), Δx, Δy and Δz along the
      // main distance too (mitcad#6005).
      if (!second.isEmpty()) {
        const QString along = main == kMainAxis      ? QStringLiteral("axis_distance")
                              : main == kMainMaximum ? QStringLiteral("maximum_distance")
                                                     : QString();
        offerPairParameters(result.values, first.first(), second.first(), answer, mainDeltas, along);
      }
      parts << lines.join(QStringLiteral("<br>"));
    }
    // Each pick's rows under its kind (mitcad#1010).
    // A threaded face's Thread too (mitcad#4533).
    const bool pickBodies = bodies(state);
    std::vector<Inspection::Value> rowsA = measuredValues(answer.value(QStringLiteral("a")).toObject(), unit);
    // Each value as a parameter (mitcad#4708).
    offerPickParameters(rowsA, first.first(), answer.value(QStringLiteral("a")).toObject());
    addThreadRow(rowsA, first.first(), context);
    result.groups.push_back(pickGroup(1, pickBodies, first.first(), context, rowsA));
    const bool pair = !second.isEmpty() && answer.contains(QStringLiteral("b"));
    if (pair) {
      std::vector<Inspection::Value> rowsB = measuredValues(answer.value(QStringLiteral("b")).toObject(), unit);
      offerPickParameters(rowsB, second.first(), answer.value(QStringLiteral("b")).toObject());
      addThreadRow(rowsB, second.first(), context);
      result.groups.push_back(pickGroup(2, pickBodies, second.first(), context, rowsB));
    }
    // Each pick's callout in the view (mitcad#3551; mitcad#5213: the first
    // pick's stays after the second): at its click, placed where the model
    // measured it; else, in a pair, at its own point of the distance; else
    // its point, its plane's middle, or a point of its shape.
    {
      const int picks = pair ? 2 : 1;
      for (int number = 1; number <= picks; ++number) {
        const QJsonObject item = answer.value(number == 2 ? QStringLiteral("b") : QStringLiteral("a")).toObject();
        const SelectionItem& picked = number == 2 ? second.first() : first.first();
        std::optional<gp_Pnt> anchor = jsonPoint(item.value(QStringLiteral("at")));
        if (!anchor && pair) {
          anchor = number == 2 ? lastEnd : firstEnd;
        }
        if (!anchor) {
          anchor = jsonPoint(item.value(QStringLiteral("point")));
        }
        if (!anchor) {
          anchor = jsonPoint(item.value(QStringLiteral("plane")).toObject().value(QStringLiteral("origin")));
        }
        if (!anchor) {
          try {
            anchor = pointOnShape(context.itemShape(picked));
          } catch (const std::exception&) {
            anchor = std::nullopt; // no callout of it; its rows stay in the panel
          }
        }
        Inspection::Group& group = result.groups[static_cast<std::size_t>(number - 1)];
        if (anchor) {
          addPickCallout(result.readout, group, number,
                         calloutNames(group.values, item.value(QStringLiteral("plane")).isObject()), *anchor);
        }
      }
      result.readout.identity = readoutIdentity(first.first(), pair ? &second.first() : nullptr);
    }
    // A sheet body's Flat Pattern under Bodies (mitcad#5421): its group
    // after the bodies' own (which the callouts above count from 1), and
    // its Outer and Inner in the log and, for one body, the history.
    QStringList flatRecord;
    if (pickBodies) {
      for (int number = 1; number <= (pair ? 2 : 1); ++number) {
        const QJsonObject item = answer.value(number == 2 ? QStringLiteral("b") : QStringLiteral("a")).toObject();
        if (std::optional<Inspection::Group> group =
                flatPatternGroup(number, item, unit, number == 2 ? second.first() : first.first())) {
          result.groups.push_back(std::move(*group));
        }
        const QJsonObject flat = item.value(QStringLiteral("flat_pattern")).toObject();
        if (flat.value(QStringLiteral("outer_boundary_length")).isDouble()) {
          const double outer = flat.value(QStringLiteral("outer_boundary_length")).toDouble();
          const double inner = flat.value(QStringLiteral("inner_boundary_length")).toDouble();
          log << QStringLiteral("flat pattern %1 outer %2, inner %3").arg(number).arg(n(outer), n(inner));
          flatRecord << QObject::tr("Flat Pattern outer %1").arg(lengthInUnit(outer, unit))
                     << QObject::tr("Flat Pattern inner %1").arg(lengthInUnit(inner, unit));
        } else if (flat.value(QStringLiteral("refusal")).isString()) {
          log << QStringLiteral("flat pattern %1 refused: %2")
                     .arg(number)
                     .arg(flat.value(QStringLiteral("detail")).toString(flat.value(QStringLiteral("refusal")).toString()));
        }
      }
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
    result.record.values = recordValues(answer, unit, main);
    if (!pair) {
      result.record.values << flatRecord;
    }
    result.record.inputs = inputs;
    result.record.main = mainValue(result);
    result.record.kinds = pickedKinds(first.first(), second.isEmpty() ? nullptr : &second.first());
    return result;
  };
  // The rows' Make Parameter… as the active component reads its picks
  // (mitcad#4787).
  def.inspect = [measure](const CommandState& state, const CommandContext& context) {
    Inspection result = measure(state, context);
    addAlongDirection(result, state, context); // mitcad#8215
    placeParameterOffers(result, context);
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

// Its switches for mating cosmetic threads (mitcad#6575): recognised, kept
// with the check; and the threaded joints found listed, which only the panel
// knows.
const QString kInterferenceThreads = QStringLiteral("threads");
const QString kInterferenceJoints = QStringLiteral("joints");

// The design's body placements, "F2.b0@O1/O4" each (mitcad#2685), hidden
// ones too, in the order a check of the bodies `asked` (none: every body)
// takes them.
QStringList placedBodies(const CommandContext& context, const QJsonArray& asked = {}) {
  return checkedOrder(
      context.query({{QStringLiteral("query"), QStringLiteral("instances")}, {QStringLiteral("hidden"), true}})
          .toArray(),
      asked);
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

// The query over a motion (mitcad#7238).
QJsonObject motionRequest(const CommandState& state, const QJsonObject& motion) {
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("interference")}, {QStringLiteral("motion"), motion}};
  if (!state.checked(kInterferenceThreads)) {
    request.insert(QStringLiteral("threads"), false);
  }
  if (const Selection& bodies = state.items(kInterferenceBodies); !bodies.isEmpty()) {
    request.insert(QStringLiteral("bodies"), interferenceBodies(bodies));
  }
  if (const QJsonValue clearance = wantedClearance(state); clearance.isDouble()) {
    request.insert(QStringLiteral("clearance"), clearance);
  }
  return request;
}

// What the panel shows over a motion (mitcad#7238): the answer's rows, the
// bodies at the position asked for, what is there drawn, and Keep Position.
Inspection motionInspection(const QJsonObject& answer, const CommandState& state, const CommandContext& model,
                            const std::shared_ptr<InterferenceAnswer>& last,
                            const std::function<TopoDS_Shape(const QJsonObject&)>& overlapOf) {
  const QJsonObject motion = answer.value(QStringLiteral("motion")).toObject();
  InterferenceMotionView view;
  view.lengthUnit = model.lengthUnit();
  view.positionInput = positionInputOf(motion);
  view.at = shownPosition(state, motion);
  view.overlapOf = overlapOf;
  // The range the answer is of: a turn without limits begins where the
  // joint is, which Keep Position changes.
  view.motion = askedMotion(state).motion;
  if (!motion.contains(QStringLiteral("study"))) {
    view.motion.insert(QStringLiteral("from"), motion.value(QStringLiteral("from")));
    view.motion.insert(QStringLiteral("to"), motion.value(QStringLiteral("to")));
  }
  {
    const std::lock_guard<std::mutex> lock(last->mutex);
    const QString now =
        answer.value(QStringLiteral("check")).toObject().value(QStringLiteral("checked")).toString();
    view.changed = !last->keptState.isEmpty() && last->keptRequest == last->request && last->keptState != now;
  }
  Inspection result = interferenceMotionInspection(answer, view);
  if (!view.at) {
    return result;
  }
  try {
    result.pose = model
                      .queryObject({{QStringLiteral("query"), QStringLiteral("motion_pose")},
                                    {QStringLiteral("motion"), view.motion},
                                    {QStringLiteral("at"), *view.at}})
                      .value(QStringLiteral("placements"))
                      .toArray();
  } catch (const std::exception& e) {
    // The motion cannot be made there: the design as it is, and why.
    result.notices.append(QJsonObject{{QStringLiteral("level"), QStringLiteral("warning")},
                                      {QStringLiteral("message"), errorText(e)},
                                      {QStringLiteral("places"), QJsonArray()}});
    return result;
  }
  Inspection::Action keep;
  keep.label = QObject::tr("Keep Position");
  keep.tooltip = QObject::tr("Moves the design to the shown position: one step to undo");
  keep.command = keepPositionCommand(motion, *view.at);
  // The motion passes through this position whatever the design's own is:
  // the check holds, and is not made again.
  keep.ran = [last](const CommandContext& design) {
    const QJsonValue revision =
        design.queryObject({{QStringLiteral("query"), QStringLiteral("document")}}).value(QStringLiteral("revision"));
    const std::lock_guard<std::mutex> lock(last->mutex);
    last->revision = revision;
    last->overlaps.clear();
  };
  result.actions.push_back(std::move(keep));
  return result;
}

// The panel's bodies as a kept check's definition (each placement once,
// interferenceBodies; none: every body), or what is wrong. A check over a
// motion (mitcad#7238) with its motion and its least
// clearance as the last check of the same request read them, and what the
// design was then (`check` of its answer).
Built interferenceDefinition(const CommandState& state, const CommandContext& context, InterferenceAnswer& last) {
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
  // Left out while on, as checks kept before it was there (mitcad#6575).
  if (!state.checked(kInterferenceThreads)) {
    definition.insert(QStringLiteral("threads"), false);
  }
  if (checksMotion(state)) {
    const AskedMotion asked = askedMotion(state);
    if (!asked.error.isEmpty()) {
      return Built::failure(asked.error);
    }
    const std::lock_guard<std::mutex> lock(last.mutex);
    const QJsonObject check = last.answer.value(QStringLiteral("check")).toObject();
    if (!last.known || check.isEmpty() || last.request != motionRequest(state, asked.motion)) {
      return Built::failure(QObject::tr("The motion has not been checked."));
    }
    for (const QString& key : {QStringLiteral("motion"), QStringLiteral("clearance"), QStringLiteral("checked")}) {
      if (check.contains(key)) {
        definition.insert(key, check.value(key));
      }
    }
  }
  return Built::of(definition);
}

// The revision of the design the window shows.
QJsonValue designRevision(const CommandContext& context) {
  return context.queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
      .value(QStringLiteral("revision"));
}

// Whether a component places one of the rows' bodies: its other placements
// may be meant too (mitcad#7242).
bool overlapPlaced(const QJsonArray& rows) {
  return std::any_of(rows.begin(), rows.end(), [](const QJsonValue& row) {
    const QJsonArray occurrences = row.toObject().value(QStringLiteral("occurrences")).toArray();
    return std::any_of(occurrences.begin(), occurrences.end(),
                       [](const QJsonValue& path) { return !path.toString().isEmpty(); });
  });
}

// What Accept Overlap… and Edit… say of the rows (mitcad#7242): the bodies
// and the volume of one, else how many.
QString overlapsText(const QJsonArray& rows, const QString& unit) {
  if (rows.size() != 1) {
    return QObject::tr("%n overlap(s)", nullptr, static_cast<int>(rows.size()));
  }
  const QJsonObject row = rows.first().toObject();
  const QJsonArray names = row.value(QStringLiteral("names")).toArray();
  const QString bodies = QStringLiteral("%1 × %2").arg(names.at(0).toString(), names.at(1).toString());
  const double volume = row.value(QStringLiteral("remaining_volume")).toDouble(row.value(QStringLiteral("volume")).toDouble());
  return volume > 0.0 ? QStringLiteral("%1: %2").arg(bodies, keptOnOneLine(volumeInUnit(volume, unit))) : bodies;
}

// The model's command for a row command of Interference (mitcad#7242), as
// the user answers its dialog; nothing when they cancel it.
std::optional<QJsonObject> overlapCommand(const QString& id, const QJsonArray& rows, bool threads,
                                          const QString& unit) {
  QJsonObject command{{QStringLiteral("cmd"), id}};
  const auto accepted = [](const QJsonValue& row) { return acceptedOf(row.toObject()); };
  if (id == QLatin1String(kStopAcceptingOverlap)) {
    // An overlap accepted for every placement has a row for each.
    QJsonArray ids;
    for (const QJsonValue& row : rows) {
      const QJsonValue number = accepted(row).value(QStringLiteral("id"));
      if (!number.isUndefined() && !ids.contains(number)) {
        ids.append(number);
      }
    }
    command.insert(QStringLiteral("ids"), ids);
    return command;
  }
  const bool edited = id == QLatin1String(kEditAcceptedOverlap);
  // Its own values, also of one that has grown and is accepted anew.
  AcceptedOverlapChoice now;
  if (const QJsonObject known = accepted(rows.first()); rows.size() == 1 && !known.isEmpty()) {
    now.note = known.value(QStringLiteral("note")).toString();
    now.every = known.value(QStringLiteral("every")).toBool();
    now.volumeLimit = known.value(QStringLiteral("volume_limit")).toDouble(now.volumeLimit);
    now.depthLimit = known.value(QStringLiteral("depth_limit")).toDouble(now.depthLimit);
  }
  AcceptOverlapDialog dialog(overlapsText(rows, unit), now, overlapPlaced(rows), edited, unit,
                             QApplication::activeWindow());
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("Accept overlap dialog: cancelled");
    return std::nullopt;
  }
  const AcceptedOverlapChoice chosen = dialog.choice();
  command.insert(QStringLiteral("note"), chosen.note);
  command.insert(QStringLiteral("volume_limit"), chosen.volumeLimit);
  command.insert(QStringLiteral("depth_limit"), chosen.depthLimit);
  if (edited) {
    command.insert(QStringLiteral("id"), accepted(rows.first()).value(QStringLiteral("id")));
    return command;
  }
  QJsonArray pairs;
  for (const QJsonValue& row : rows) {
    pairs.append(overlapPair(row.toObject()));
  }
  command.insert(QStringLiteral("pairs"), pairs);
  command.insert(QStringLiteral("every"), chosen.every);
  if (!threads) {
    command.insert(QStringLiteral("threads"), false);
  }
  return command;
}

// After a row command changed what is accepted of the rows' bodies: the
// panel's last answer with these bodies checked again, not every pair of the
// design, which takes minutes over many. Only while the answer was the
// design's (`before`: its revision before the command) and the bodies can be
// asked for alone; else it is forgotten, and the whole check runs again.
void checkRowsAgain(InterferenceAnswer& last, const QJsonArray& rows, const QJsonValue& before, CommandHost& host) {
  QJsonObject request;
  QJsonObject answer;
  {
    const std::lock_guard<std::mutex> lock(last.mutex);
    if (!last.known || last.revision != before) {
      last.known = false;
      return;
    }
    request = last.request;
    answer = last.answer;
    last.known = false; // until it is whole again
  }
  QStringList present;
  for (const QJsonValue& value : host.queryArray(QStringLiteral("bodies"))) {
    present << value.toObject().value(QStringLiteral("uid")).toString();
  }
  const QJsonArray asked = request.value(QStringLiteral("bodies")).toArray();
  const QStringList order = placedBodies(host, asked);
  QStringList done;
  for (const QJsonValue& value : rows) {
    const QJsonObject row = value.toObject();
    const QString a = row.value(QStringLiteral("a")).toString();
    const QString b = row.value(QStringLiteral("b")).toString();
    // A body that is gone, or a piece an assembly cut shows in its place.
    if (!present.contains(a) || !present.contains(b) ||
        row.value(QStringLiteral("state")).toString() == QStringLiteral("broken")) {
      return;
    }
    const QString key = a < b ? a + QLatin1Char(' ') + b : b + QLatin1Char(' ') + a;
    if (done.contains(key)) {
      continue;
    }
    done << key;
    QJsonArray bodies;
    if (asked.isEmpty()) {
      bodies.append(a);
      if (b != a) {
        bodies.append(b);
      }
    }
    for (const QJsonValue& body : asked) {
      const QString uid =
          body.isObject() ? body.toObject().value(QStringLiteral("body")).toString() : body.toString();
      if (uid == a || uid == b) {
        bodies.append(body);
      }
    }
    QJsonObject alone = request;
    alone.insert(QStringLiteral("bodies"), bodies);
    try {
      answer = withPairChecked(answer, a, b, interferenceQuery(host, alone), order);
    } catch (const std::exception&) {
      return; // canceled or refused: the whole check says it
    }
  }
  const QJsonValue revision = designRevision(host);
  qDebug().noquote() << QStringLiteral("Interference: %1 pair(s) of bodies checked again").arg(done.size());
  const std::lock_guard<std::mutex> lock(last.mutex);
  last.known = true;
  last.revision = revision;
  last.answer = answer;
}

CommandDef interferenceCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("inspect.interference");
  def.name = QObject::tr("Interference");
  def.icon = QStringLiteral("interference");
  def.tooltip = QObject::tr("Where bodies overlap, and by how much; OK keeps the check to run again");
  def.keywords = {QStringLiteral("clash"), QStringLiteral("overlap"), QStringLiteral("collision"),
                  QStringLiteral("clearance"), QStringLiteral("motion")};
  def.changesNoDesign = true; // mitcad#2281
  // OK keeps the check in the Analysis folder, not drawn; opened from
  // there it runs again on its bodies (mitcad#2664).
  def.keepsAnalysis = true;
  // The placeholders of a motion's range say the joint's limits
  // (mitcad#7238).
  def.autoTextsFollowInputs = true;
  const auto last = std::make_shared<InterferenceAnswer>();
  def.inputs = interferenceMotionInputs(context);
  def.inputs << QVector<InputDef>{
      selectionInput(kInterferenceBodies, QObject::tr("Bodies"), SelectKind::Body, 0, 0)
          .withTooltip(QObject::tr("The bodies to check; none: all"))
          // A kept check's gone bodies stay marked in the list until they
          // are removed (mitcad#2664).
          .withOnChange([](CommandState& state, const CommandContext& context) {
            state.setMissingItems(kInterferenceBodies, goneBodies(state.items(kInterferenceBodies), context));
          }),
      interferenceClearanceInput(),
      checkInput(kInterferenceThreads, QObject::tr("Recognize Threads"), true)
          .withTooltip(QObject::tr("Leaves out the overlap of threads that fit each other and tells which do not")),
      checkInput(kInterferenceJoints, QObject::tr("Show Threaded Joints"), false)
          .withVisible(
              [](const CommandState& state) { return state.checked(kInterferenceThreads) && !checksMotion(state); })
          .withTooltip(QObject::tr("Lists the pairs that only overlap where their threads fit each other")),
  };
  def.inputs << interferencePositionInputs(context, last);
  def.init = [last](CommandState& state, const CommandContext& model) {
    last->forget();
    startInterferenceMotion(state, model);
  };
  // The position's slider comes with an answer (mitcad#7238).
  def.inspected = [last](const Inspection&) {
    const std::lock_guard<std::mutex> lock(last->mutex);
    return std::exchange(last->fresh, false);
  };
  // Two bodies, or one body placed twice (mitcad#2685: its placements can
  // overlap each other).
  def.enabled = [&context] {
    const qsizetype bodies = context.queryArray(QStringLiteral("bodies")).size();
    return bodies > 1 || (bodies == 1 && placedBodies(context).size() > 1);
  };
  def.build = [last](const CommandState& state, const CommandContext& context) {
    return interferenceDefinition(state, context, *last);
  };
  // A kept check opened from the Analysis folder: its bodies, those gone
  // since marked (CommandState::missingItems), or none for every body.
  def.load = [last](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    last->forget();
    state.setChecked(kInterferenceThreads, analysis.value(QStringLiteral("threads")).toBool(true));
    const Selection items = interferenceItems(analysis.value(QStringLiteral("bodies")).toArray());
    state.setItems(kInterferenceBodies, items);
    const QList<int> gone = goneBodies(items, context);
    state.setMissingItems(kInterferenceBodies, gone);
    if (!gone.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Interference Bodies: %1 of %2 pick(s) gone").arg(gone.size()).arg(items.size());
    }
    loadInterferenceMotion(analysis, state, context);
    if (checksMotion(state)) {
      const QJsonObject request = motionRequest(state, askedMotion(state).motion);
      const std::lock_guard<std::mutex> lock(last->mutex);
      last->keptState = analysis.value(QStringLiteral("checked")).toString();
      last->keptRequest = request;
    }
  };
  def.inspect = [last](const CommandState& state, const CommandContext& model) {
    Inspection result;
    QJsonObject request{{QStringLiteral("query"), QStringLiteral("interference")}};
    if (!state.checked(kInterferenceThreads)) {
      request.insert(QStringLiteral("threads"), false);
    }
    const Selection& bodies = state.items(kInterferenceBodies);
    // A kept check's body that is gone (mitcad#2664): said, not checked.
    if (const QList<int> gone = goneBodies(bodies, model); !gone.isEmpty()) {
      result.error = goneBodiesText(gone.size());
      return result;
    }
    if (!bodies.isEmpty()) {
      request.insert(QStringLiteral("bodies"), interferenceBodies(bodies));
    }
    // Over a motion (mitcad#7238).
    const bool motion = checksMotion(state);
    std::optional<double> resting;
    if (motion) {
      const AskedMotion asked = askedMotion(state);
      if (!asked.error.isEmpty()) {
        result.error = asked.error;
        result.asks = asked.asks;
        return result;
      }
      request = motionRequest(state, asked.motion);
      resting = restingPosition(asked.motion, model);
    }
    const QJsonValue revision = designRevision(model);
    QJsonObject answer;
    bool known = false;
    {
      const std::lock_guard<std::mutex> lock(last->mutex);
      known = last->known && last->request == request && last->revision == revision;
      answer = last->answer;
    }
    if (!known) {
      answer = interferenceQuery(model, request);
      const std::lock_guard<std::mutex> lock(last->mutex);
      last->known = true;
      last->request = request;
      last->revision = revision;
      last->answer = answer;
      last->overlaps.clear();
      last->fresh = true;
    }
    {
      const std::lock_guard<std::mutex> lock(last->mutex);
      last->fresh = last->fresh || last->resting != resting;
      last->resting = resting;
    }
    const auto overlapOf = [&model, &last](const QJsonObject& shape) {
      const QByteArray key = QJsonDocument(shape).toJson(QJsonDocument::Compact);
      {
        const std::lock_guard<std::mutex> lock(last->mutex);
        if (const auto kept = last->overlaps.find(key); kept != last->overlaps.end()) {
          return kept->second;
        }
      }
      const TopoDS_Shape overlap = model.analysisShape(shape);
      const std::lock_guard<std::mutex> lock(last->mutex);
      last->overlaps[key] = overlap;
      return overlap;
    };
    if (motion) {
      return motionInspection(answer, state, model, last, overlapOf);
    }
    // The pairs as rows, those whose overlap could not be computed as a
    // warning (mitcad#6392), and the threads' joints and mismatches
    // (mitcad#6575).
    // The overlaps accepted as meant (mitcad#7242) apart from the pairs.
    return interferenceInspection(answer, model.lengthUnit(), overlapOf, state.checked(kInterferenceJoints));
  };
  // Accept Overlap…, Edit… and Stop Accepting of the rows (mitcad#7242): an
  // undo step of its own each, kept when the check is canceled.
  def.rowCommand = [last](const QString& id, const QJsonArray& rows, const CommandState& state, CommandHost& host,
                          const CommandDef::RunRowCommands& run) {
    const std::optional<QJsonObject> command =
        overlapCommand(id, rows, state.checked(kInterferenceThreads), host.lengthUnit());
    if (!command) {
      return false;
    }
    const QJsonValue before = designRevision(host);
    const QString label = id == QLatin1String(kAcceptOverlap)         ? QObject::tr("Accept Overlap")
                          : id == QLatin1String(kEditAcceptedOverlap) ? QObject::tr("Edit Accepted Overlap")
                                                                      : QObject::tr("Stop Accepting Overlap");
    if (!run(QJsonArray{*command}, label)) {
      return false;
    }
    if (host.asynchronousCommands()) {
      last->forget(); // the command runs yet
    } else {
      checkRowsAgain(*last, rows, before, host);
    }
    return true;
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
          .withTooltip(QObject::tr("How far the cut plane lies from the plane picked, along its normal"))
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
          .withTooltip(QObject::tr("Turns the cut plane about the Axis, or about the round face's own axis"))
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
      bool resolved = true;
      if (analysis.value(QStringLiteral("occurrence")).isString()) {
        plane.occurrence = analysis.value(QStringLiteral("occurrence")).toString();
      } else {
        // Older saved analyses had no occurrence. Resolve only an
        // unambiguous component; never silently pick a repeated instance.
        // Refused (the plane's body or sketch deleted since, or a repeated
        // component), the plane is left to pick again instead of the
        // refusal ending the application (mitcad#4158).
        try {
          plane.occurrence = context.queryObject({{QStringLiteral("query"), QStringLiteral("section_plane")},
              {QStringLiteral("plane"), analysis.value(QStringLiteral("plane"))}})
                                 .value(QStringLiteral("occurrence")).toString();
        } catch (const std::exception& refused) {
          resolved = false;
          qInfo().noquote() << QStringLiteral("Section Analysis: the saved plane left unpicked: %1")
                                   .arg(logname::text(QString::fromUtf8(refused.what())));
        }
      }
      if (resolved) {
        state.items(QStringLiteral("plane")) = {plane};
      }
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
// (reference/holes-machine-elements.md, "Printed fit parameters").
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
  // Symmetry Check (mitcad#3867).
  if (query == QStringLiteral("symmetry_check")) {
    return QObject::tr("Checking the symmetry");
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
  // Surface Type Analysis (mitcad#5960).
  if (query == QStringLiteral("surface_type_analysis")) {
    return QObject::tr("Reading the surface types");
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
          .withVisible(estimate)
          .withTooltip(QObject::tr("Its density gives the weight: the bodies' own material, or one for them all")),
      valueInput(QStringLiteral("line_width"), QObject::tr("Line width"), ValueKind::Length, QStringLiteral("0.4 mm")).withStepMinimum(0.0, true)
          .withExactDefault()
          .withVisible(estimate)
          .withTooltip(QObject::tr("How wide each extruded line is; with the walls, how thick the shell is")),
      valueInput(QStringLiteral("walls"), QObject::tr("Walls"), ValueKind::Unitless, QStringLiteral("2"))
          .withVisible(estimate)
          .withTooltip(QObject::tr("The perimeters around each layer")),
      valueInput(QStringLiteral("layer_height"), QObject::tr("Layer Height"), ValueKind::Length,
                 QStringLiteral("0.2 mm")).withStepMinimum(0.0, true)
          .withExactDefault()
          .withVisible(estimate)
          .withTooltip(QObject::tr("How thick each printed layer is")),
      valueInput(QStringLiteral("top_bottom_layers"), QObject::tr("Top/bottom layers"), ValueKind::Unitless,
                 QStringLiteral("4"))
          .withVisible(estimate)
          .withTooltip(QObject::tr("How many solid layers close the print at the top and at the bottom")),
      valueInput(QStringLiteral("infill"), QObject::tr("Infill %"), ValueKind::Unitless, QStringLiteral("15"))
          .withVisible(estimate)
          .withTooltip(QObject::tr("How much of the inside is filled, in percent")),
      valueInput(QStringLiteral("filament_diameter"), QObject::tr("Filament diameter"), ValueKind::Length,
                 QStringLiteral("1.75 mm")).withStepMinimum(0.0, true)
          .withExactDefault()
          .withVisible(estimate)
          .withTooltip(QObject::tr("The filament's diameter, which turns the volume printed into a length")),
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

// How finely the bodies are meshed (mitcad#6673, DraftRefinement).
const QString kDraftRefinement = QStringLiteral("refinement");
const QString kDraftSurfaceDeviation = QStringLiteral("surface_deviation");
const QString kDraftNormalDeviation = QStringLiteral("normal_deviation");
// The option to go on with Silhouette Curve (mitcad#8108).
const QString kDraftSilhouette = QStringLiteral("open_silhouette");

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
  DraftRefinement refinement;
  refinement.choice = state.choice(kDraftRefinement);
  if (refinement.choice == QStringLiteral("custom")) {
    refinement.surfaceDeviation = state.value(kDraftSurfaceDeviation);
    refinement.normalDeviation = qRadiansToDegrees(state.value(kDraftNormalDeviation));
  }
  if (const auto [input, why] = refinement.problem(); !input.isEmpty()) {
    return Built::failure(why, input);
  }
  const Selection& pull = state.items(QStringLiteral("pull"));
  return Built::of(draftAnalysisDef(bodies, pull.isEmpty() ? QJsonValue() : refsOf(pull).first(),
                                    pull.isEmpty() ? QString() : pull.first().occurrence,
                                    state.checked(QStringLiteral("flip")), angle, refinement));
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
  const auto custom = [](const CommandState& state) {
    return state.choice(kDraftRefinement) == QStringLiteral("custom");
  };
  // The Silhouette Curve the shown analysis starts (the `draft_silhouette`
  // query's answer, mitcad#8108); empty while there is none to show.
  const auto silhouette = std::make_shared<QJsonObject>();
  const auto startsSilhouette = [silhouette](const CommandState& state) {
    return silhouette->contains(QStringLiteral("definition")) && !state.items(QStringLiteral("bodies")).isEmpty();
  };
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Bodies"), SelectKind::Body, 1, 0)
          .withAccepts([&model](const SelectionItem& item) { return printable(model.bodyShape(item.owner)); })
          .withTooltip(QObject::tr("The bodies to check: a click on a body adds or removes it")),
      selectionInput(QStringLiteral("pull"), QObject::tr("Pull Direction"), kPlaneKinds | kAxisKinds, 0, 1)
          .withAccepts(givesPull)
          .withTooltip(QObject::tr("The normal of a plane or planar face, an axis, a straight edge or a sketch line; "
                                   "none: +Z")),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withTooltip(QObject::tr("Pull the other way")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("1 deg"))
          .withTooltip(QObject::tr("The least draft a face needs to release from the mold")),
      choiceInput(kDraftRefinement, QObject::tr("Refinement"),
                  {{QStringLiteral("low"), QStringLiteral("Low")},
                   {QStringLiteral("medium"), QStringLiteral("Medium")},
                   {QStringLiteral("high"), QStringLiteral("High")},
                   {QStringLiteral("custom"), QStringLiteral("Custom")}},
                  QStringLiteral("medium"))
          .withTooltip(QObject::tr("How finely curved faces are divided for the colors and areas; finer takes longer")),
      valueInput(kDraftSurfaceDeviation, QObject::tr("Surface Deviation"), ValueKind::Length,
                 QStringLiteral("0.03 mm"))
          .withStepMinimum(0.0, true)
          .withExactDefault()
          .withVisible(custom)
          .withTooltip(QObject::tr("The largest distance between the triangles and the face")),
      valueInput(kDraftNormalDeviation, QObject::tr("Normal Deviation"), ValueKind::Angle, QStringLiteral("15 deg"))
          .withVisible(custom)
          .withTooltip(QObject::tr("The largest angle between neighboring triangles of a face")),
      // Last, so right above the results it goes on from (mitcad#8108).
      checkInput(kDraftSilhouette, QObject::tr("Open Silhouette Curve after OK"))
          .withEnabled(startsSilhouette)
          .withRowNote([silhouette](const CommandState&, const CommandContext& context) {
            return draftSilhouetteNote(*silhouette,
                                       [&context](const QString& uid) { return context.bodyName(uid); });
          })
          .withTooltip(QObject::tr("Keep the analysis, then find the parting line of its solid bodies along its pull")),
  };
  // The bodies the selection stands for, else every shown body (with
  // Isolate on, those it leaves shown: mitcad#2490), as Print Analysis
  // starts.
  def.preselect = [silhouette](const Selection& before, CommandState& state, const CommandContext& context) {
    *silhouette = QJsonObject(); // the last panel's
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
    // The swatches in the view's colors: these roles are the same on every
    // background (mitcad#6673).
    const std::array<QColor, 3> colors = {themeColor(ColorRole::DraftPositive), themeColor(ColorRole::DraftUnder),
                                          themeColor(ColorRole::DraftNegative)};
    result.text = draftAnalysisText(answer, name, colors, context.lengthUnit()); // mitcad#3449
    result.log = draftAnalysisLog(answer, name);
    result.printOverlay = draftOverlayJson(built.def, answer, QObject::tr("Draft Analysis"));
    try {
      result.report = context.queryObject(draftSilhouetteQuery(built.def));
    } catch (const std::exception& e) {
      // The analysis stands without it; the option stays off.
      qWarning().noquote() << QStringLiteral("Draft Analysis: no silhouette: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
    }
    return result;
  };
  def.inspected = [silhouette](const Inspection& result) {
    const bool changed = *silhouette != result.report;
    *silhouette = result.report;
    return changed;
  };
  def.opensNext = [silhouette, startsSilhouette](const CommandState& state) -> std::optional<CommandDef::Next> {
    if (!state.checked(kDraftSilhouette) || !startsSilhouette(state)) {
      return std::nullopt;
    }
    return CommandDef::Next{QStringLiteral("surface.silhouette_curve"),
                            silhouette->value(QStringLiteral("definition")).toObject(),
                            silhouette->value(QStringLiteral("component")).toString()};
  };
  // OK keeps it (add_analysis, or edit_analysis of the one edited;
  // CommandSession::keepAnalysis).
  def.build = [](const CommandState& state, const CommandContext&) { return draftDefinition(state); };
  def.load = [silhouette](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    *silhouette = QJsonObject(); // the last panel's
    state.setItems(QStringLiteral("bodies"), bodiesOf(analysis.value(QStringLiteral("bodies")).toArray()));
    SelectionItem pull = itemOf(analysis.value(QStringLiteral("pull")), context);
    if (pull.isValid()) {
      pull.occurrence = analysis.value(QStringLiteral("occurrence")).toString();
      state.items(QStringLiteral("pull")) = {pull};
    }
    state.setChecked(QStringLiteral("flip"), analysis.value(QStringLiteral("flip")).toBool());
    state.setText(QStringLiteral("angle"), QStringLiteral("%1 deg").arg(n(draftAngleOf(analysis))));
    const DraftRefinement refinement = DraftRefinement::of(analysis);
    state.setChoice(kDraftRefinement, refinement.choice);
    if (refinement.choice == QStringLiteral("custom")) {
      // In mm whatever the design's unit: a few thousandths would round.
      state.setText(kDraftSurfaceDeviation, QStringLiteral("%1 mm").arg(n(refinement.surfaceDeviation, 6)));
      state.setText(kDraftNormalDeviation, QStringLiteral("%1 deg").arg(n(refinement.normalDeviation, 6)));
    }
  };
  return def;
}

// ---------------------------------------------------------------------------
// Symmetry Check (mitcad#3867; app/COMMANDS.md "Symmetry Check"): each face
// of solid bodies by whether its mirror image in a plane lies on the same
// body within a tolerance (symmetric, asymmetric or unique), kept in the
// document as Draft Analysis is (SymmetryCheck.hpp).

const QString kSymmetryMode = QStringLiteral("mode");
const QString kSymmetryPlane = QStringLiteral("plane");
const QString kSymmetryFirstFace = QStringLiteral("first_face");
const QString kSymmetrySecondFace = QStringLiteral("second_face");
const QString kSymmetryFirstPoint = QStringLiteral("first_point");
const QString kSymmetrySecondPoint = QStringLiteral("second_point");

// Only solid bodies are checked: a sheet has no inside to mirror, a mesh
// no exact faces.
bool solidBody(const std::shared_ptr<geometry::Shape>& shape) {
  return shape && geometry::body_kind(shape->occt()) == geometry::BodyKind::Solid;
}

// The inputs that hold a mode's references, in their order.
QStringList symmetryInputs(const QString& mode) {
  if (mode == QLatin1String(kSymmetryByFaces)) {
    return {kSymmetryFirstFace, kSymmetrySecondFace};
  }
  if (mode == QLatin1String(kSymmetryByPoints)) {
    return {kSymmetryFirstPoint, kSymmetrySecondPoint};
  }
  return {kSymmetryPlane};
}

// The panel's values as an analysis' definition, or what is wrong; a
// missing plane reference asks for it.
Built symmetryDefinition(const CommandState& state) {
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
  const double tolerance = state.value(QStringLiteral("tolerance"));
  if (!(tolerance > 0.0 && std::isfinite(tolerance))) {
    return Built::failure(QObject::tr("Tolerance: more than 0 mm."), QStringLiteral("tolerance"));
  }
  const QString mode = symmetryModeOf(QJsonObject{{kSymmetryMode, state.choice(kSymmetryMode)}});
  Selection picked;
  for (const QString& input : symmetryInputs(mode)) {
    const Selection& items = state.items(input);
    if (items.isEmpty()) {
      const QString asked = mode == QLatin1String(kSymmetryByFaces)    ? QObject::tr("Select two parallel planar faces.")
                            : mode == QLatin1String(kSymmetryByPoints) ? QObject::tr("Select two points.")
                                                                       : QObject::tr("Select the plane of symmetry.");
      return Built::asking(asked, input);
    }
    picked.append(items.first());
  }
  QStringList occurrences;
  for (const SelectionItem& item : picked) {
    occurrences << item.occurrence;
  }
  return Built::of(symmetryCheckDef(bodies, mode, refsOf(picked), occurrences, tolerance));
}

CommandDef symmetryCheckCommand(const CommandContext& model) {
  CommandDef def;
  def.id = QStringLiteral("inspect.symmetry_check");
  def.name = QObject::tr("Symmetry Check");
  def.icon = QStringLiteral("symmetry-check");
  def.tooltip = QObject::tr("Faces colored by whether their mirror image in a plane lies on the same body");
  def.keywords = {QStringLiteral("symmetry"),   QStringLiteral("symmetric"),          QStringLiteral("asymmetric"),
                  QStringLiteral("mirror"),     QStringLiteral("mirror image"),       QStringLiteral("half model"),
                  QStringLiteral("plane of symmetry"), QStringLiteral("mid-plane")};
  // OK keeps it in the document as an analysis, shown (mitcad#41).
  def.keepsSection = true;
  def.changesNoDesign = true;
  const auto shownIn = [](const char* mode) {
    return [mode](const CommandState& state) {
      return symmetryModeOf(QJsonObject{{kSymmetryMode, state.choice(kSymmetryMode)}}) == QLatin1String(mode);
    };
  };
  const auto byReference = shownIn(kSymmetryByReference);
  const auto byFaces = shownIn(kSymmetryByFaces);
  const auto byPoints = shownIn(kSymmetryByPoints);
  const auto planarFace = [](const SelectionItem& item) { return item.kind == SelectKind::Face && isPlanar(item); };
  def.inputs = {
      selectionInput(QStringLiteral("bodies"), QObject::tr("Bodies"), SelectKind::Body, 1, 0)
          .withoutMeshes()
          .withAccepts([&model](const SelectionItem& item) { return solidBody(model.bodyShape(item.owner)); })
          .withTooltip(QObject::tr("The solid bodies to check, each against itself: a click adds or removes one")),
      choiceInput(kSymmetryMode, QObject::tr("Plane"),
                  {{QString::fromLatin1(kSymmetryByReference), QStringLiteral("Single Reference")},
                   {QString::fromLatin1(kSymmetryByFaces), QStringLiteral("Two Faces")},
                   {QString::fromLatin1(kSymmetryByPoints), QStringLiteral("Two Points")}},
                  QString::fromLatin1(kSymmetryByReference))
          .withTooltip(QObject::tr("How the plane of symmetry is given: one plane, two parallel faces or two points")),
      selectionInput(kSymmetryPlane, QObject::tr("Reference"), kPlaneKinds, 0, 1)
          .withAccepts(isPlanar)
          .withVisible(byReference)
          .withTooltip(QObject::tr("An origin plane, a construction plane or a planar face")),
      selectionInput(kSymmetryFirstFace, QObject::tr("First Face"), SelectKind::Face, 0, 1)
          .withAccepts(planarFace)
          .withVisible(byFaces)
          .withTooltip(QObject::tr("A planar face; the plane lies midway to the second, parallel face")),
      selectionInput(kSymmetrySecondFace, QObject::tr("Second Face"), SelectKind::Face, 0, 1)
          .withAccepts(planarFace)
          .withVisible(byFaces)
          .withTooltip(QObject::tr("A planar face parallel to the first")),
      selectionInput(kSymmetryFirstPoint, QObject::tr("First Point"), kPointKinds, 0, 1)
          .withAccepts(isPointLike)
          .withVisible(byPoints)
          .withTooltip(QObject::tr("A vertex, a construction point or a sketch point")),
      selectionInput(kSymmetrySecondPoint, QObject::tr("Second Point"), kPointKinds, 0, 1)
          .withAccepts(isPointLike)
          .withVisible(byPoints)
          .withTooltip(QObject::tr("The other point: the plane lies midway, across the line joining them")),
      valueInput(QStringLiteral("tolerance"), QObject::tr("Tolerance"), ValueKind::Length,
                 QStringLiteral("%1 mm").arg(n(kDefaultSymmetryTolerance)))
          .withSameLengthDefault()
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far a mirrored point may lie from the body and still match")),
  };
  // The solid bodies the selection stands for, else every shown solid body
  // (with Isolate on, those it leaves shown: mitcad#2490), as Draft
  // Analysis starts. The plane waits for a pick.
  def.preselect = [](const Selection& before, CommandState& state, const CommandContext& context) {
    bool selected = false;
    const Selection start =
        printStartBodies(before, context.queryArray(QStringLiteral("instances")), &selected, context.isolation());
    Selection bodies;
    QStringList seen;
    for (const SelectionItem& item : start) {
      if (!seen.contains(item.owner) && solidBody(context.bodyShape(item.owner))) {
        seen << item.owner;
        bodies.append(item);
      }
    }
    state.setItems(QStringLiteral("bodies"), bodies);
  };
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    Inspection result;
    const Built built = symmetryDefinition(state);
    if (!built.error.isEmpty()) {
      result.error = built.error;
      result.asks = built.asks;
      return result;
    }
    QJsonObject answer;
    const QString error = runSymmetryCheck(
        built.def, [&context](const QJsonObject& request, bool slow) { return printQuery(context, request, slow); },
        answer);
    if (!error.isEmpty()) {
      result.error = error;
      return result;
    }
    const BodyNames name = [&context](const QString& uid) { return context.bodyName(uid); };
    // The swatches in the panel's colors; the view draws the classes in the
    // view's (CommandHost::showPrintAnalysis).
    const std::array<QColor, 3> colors = {themeColor(ColorRole::SymmetrySymmetric),
                                          themeColor(ColorRole::SymmetryAsymmetric),
                                          themeColor(ColorRole::SymmetryUnique)};
    result.text = symmetryCheckText(answer, name, colors, context.lengthUnit()); // mitcad#3449
    result.log = symmetryCheckLog(answer, name);
    result.printOverlay = symmetryOverlayJson(answer, QObject::tr("Symmetry Check"));
    return result;
  };
  // OK keeps it (add_analysis, or edit_analysis of the one edited;
  // CommandSession::keepAnalysis).
  def.build = [](const CommandState& state, const CommandContext&) { return symmetryDefinition(state); };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("bodies"), bodiesOf(analysis.value(QStringLiteral("bodies")).toArray()));
    const QString mode = symmetryModeOf(analysis);
    state.setChoice(kSymmetryMode, mode);
    // Each reference in its input, in the occurrence it was picked in; one
    // that cannot be shown (gone) leaves its input empty to pick again.
    const QJsonArray references = analysis.value(QStringLiteral("references")).toArray();
    const QJsonArray occurrences = analysis.value(QStringLiteral("occurrences")).toArray();
    const QStringList inputs = symmetryInputs(mode);
    for (qsizetype i = 0; i < inputs.size() && i < references.size(); ++i) {
      SelectionItem item = itemOf(references.at(i), context);
      if (item.isValid()) {
        item.occurrence = i < occurrences.size() ? occurrences.at(i).toString() : QString();
        state.items(inputs.at(i)) = {item};
      }
    }
    // In the design's length unit at the same length (0.01 mm stays 0.01
    // mm in an inch design).
    state.setText(QStringLiteral("tolerance"),
                  exactLengthText(symmetryToleranceOf(analysis), context.lengthUnit()));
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
          .withTooltip(QObject::tr("Bodies whose every face is analyzed: a click on a body adds or removes it")),
      selectionInput(QStringLiteral("faces"), QObject::tr("Faces"), SelectKind::Face, 0, 0)
          .withTooltip(QObject::tr("Faces analyzed besides the bodies' faces")),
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
// Surface Type Analysis (mitcad#5960; app/COMMANDS.md "Surface Type
// Analysis"): the faces of bodies, or faces picked, colored by the type of
// their surface, kept in the document as Draft Analysis is, with the
// surface quality analyses' Bodies and Faces inputs; refreshed with the
// model (MainWindowPrintAnalysis.cpp).

Built surfaceTypeDefinition(const CommandState& state) {
  QJsonArray bodies;
  QJsonArray faces;
  const QString missing = surfaceTargets(state, bodies, faces);
  if (!missing.isEmpty()) {
    return Built::failure(missing, QStringLiteral("bodies"));
  }
  return Built::of(surfaceTypeAnalysisDef(bodies, faces));
}

CommandDef surfaceTypeAnalysisCommand(const CommandContext& model) {
  CommandDef def;
  def.id = QStringLiteral("inspect.surface_type_analysis");
  def.name = QObject::tr("Surface Type Analysis");
  def.icon = QStringLiteral("surface-type-analysis");
  def.tooltip = QObject::tr("Faces colored by the type of their surface");
  def.keywords = {QStringLiteral("surface type"), QStringLiteral("face type"),  QStringLiteral("geometry type"),
                  QStringLiteral("B-spline"),     QStringLiteral("NURBS"),      QStringLiteral("cylindrical"),
                  QStringLiteral("planar"),       QStringLiteral("analytic")};
  // OK keeps it in the document as an analysis, shown (mitcad#41).
  def.keepsSection = true;
  def.inputs = surfaceTargetInputs(model);
  // The selection's faces, else the bodies it stands for, else every
  // shown body (with Isolate on, those it leaves shown: mitcad#2490).
  def.preselect = [](const Selection& before, CommandState& state, const CommandContext& context) {
    preselectSurfaceTargets(before, state, context);
  };
  def.inspect = [](const CommandState& state, const CommandContext& context) {
    Inspection result;
    const Built built = surfaceTypeDefinition(state);
    if (!built.error.isEmpty()) {
      result.error = built.error;
      return result;
    }
    QJsonObject answer;
    const QString error = runSurfaceTypeAnalysis(
        built.def, [&context](const QJsonObject& request, bool slow) { return printQuery(context, request, slow); },
        answer);
    if (!error.isEmpty()) {
      result.error = error;
      return result;
    }
    const BodyNames name = [&context](const QString& uid) { return context.bodyName(uid); };
    // The areas in the design's length unit (mitcad#3449); the classes'
    // colors are the same in the panel and the view.
    result.text = surfaceTypeAnalysisText(answer, name, surfaceTypeColors(), context.lengthUnit());
    result.log = surfaceTypeAnalysisLog(answer, name);
    result.printOverlay = surfaceTypeOverlayJson(answer, QObject::tr("Surface Type Analysis"));
    return result;
  };
  // OK keeps it (add_analysis, or edit_analysis of the one edited;
  // CommandSession::keepAnalysis).
  def.build = [](const CommandState& state, const CommandContext&) { return surfaceTypeDefinition(state); };
  def.load = [](const QJsonObject& analysis, CommandState& state, const CommandContext& context) {
    loadSurfaceTargets(analysis, state, context);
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

// The Properties window's Mass and Density choices (mitcad#7415): the unit
// of each on its own, for the open window alone.
QComboBox* propertiesMassChoice() {
  auto* choice = new QComboBox;
  choice->setObjectName(QStringLiteral("propertiesMassUnit"));
  for (const PropertiesMassUnit unit : kPropertiesMassUnits) {
    choice->addItem(propertiesUnitSymbol(unit), static_cast<int>(unit));
  }
  choice->setToolTip(QObject::tr("Show masses in grams, kilograms, ounces or pounds"));
  choice->setAccessibleName(QObject::tr("Mass"));
  return choice;
}

QComboBox* propertiesDensityChoice() {
  auto* choice = new QComboBox;
  choice->setObjectName(QStringLiteral("propertiesDensityUnit"));
  for (const PropertiesDensityUnit unit : kPropertiesDensityUnits) {
    choice->addItem(propertiesUnitSymbol(unit), static_cast<int>(unit));
  }
  choice->setToolTip(QObject::tr("Show the density, the mass per volume, in this unit"));
  choice->setAccessibleName(QObject::tr("Density"));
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
  choice->setToolTip(
      QObject::tr("Decimals of masses, areas, volumes and of stored values on Automatic, saved with the design"));
  choice->setAccessibleName(QObject::tr("Decimals"));
  return choice;
}

// The Properties window's Thousands separator (mitcad#4791): the design's
// grouping of property values of 1000 and more, as Property Sets has it.
QCheckBox* propertiesThousandsCheck(bool on) {
  auto* check = new QCheckBox(QObject::tr("Thousands separator"));
  check->setObjectName(QStringLiteral("propertiesThousands"));
  check->setChecked(on);
  check->setToolTip(QObject::tr("Group the digits of property values from 1000 up in title blocks and bills of materials"));
  return check;
}

// What Override Mass Properties… and Restore Automatic act on
// (mitcad#5822): the one body or the one component the window measures;
// for a component picked through an occurrence, its definition (every
// occurrence) or that occurrence alone. `why` says why there is none.
struct MassTargets {
  QString body;
  QString bodyName;
  QString component;
  QString componentName;
  // The occurrence picked through, by uids ("O1/O4") and by names.
  QString occurrencePath;
  QString occurrenceName;
  // Each one's stored override, as the commands take its values; empty
  // without one.
  QJsonObject bodyStored;
  QJsonObject componentStored;
  QJsonObject occurrenceStored;
  // Each one's values from its linked design (mitcad#8185), which count
  // while it has none of its own: what the fields start from then, and
  // nothing that Restore Automatic can take away.
  QJsonObject bodyInherited;
  QJsonObject componentInherited;
  QJsonObject occurrenceInherited;
  // The window's total mass, kg: what the mass field starts from.
  std::optional<double> mass;
  QString why;
  bool valid() const { return why.isEmpty(); }
};

MassTargets massTargets(const QJsonObject& request, const QJsonObject& answer) {
  MassTargets targets;
  const QJsonObject total = answer.value(QStringLiteral("total")).toObject();
  for (const QString& key : {QStringLiteral("mass"), QStringLiteral("known_mass")}) {
    if (!targets.mass && total.value(key).isDouble()) {
      targets.mass = total.value(key).toDouble();
    }
  }
  const QJsonArray bodies = request.value(QStringLiteral("bodies")).toArray();
  const QJsonArray components = request.value(QStringLiteral("components")).toArray();
  if (bodies.size() == 1 && components.isEmpty()) {
    targets.body = bodies.at(0).toString();
    const QJsonArray rows = answer.value(QStringLiteral("bodies")).toArray();
    targets.bodyName = rows.isEmpty() ? targets.body : rows.at(0).toObject().value(QStringLiteral("name")).toString();
    for (const QJsonValue& row : rows) {
      const QJsonObject manual = row.toObject().value(QStringLiteral("mass_override")).toObject();
      const QJsonObject target = manual.value(QStringLiteral("target")).toObject();
      if (target.value(QStringLiteral("body")).toString() == targets.body &&
          !target.contains(QStringLiteral("occurrence"))) {
        QJsonObject& values = manual.contains(QStringLiteral("inherited")) ? targets.bodyInherited : targets.bodyStored;
        values = manual.value(QStringLiteral("stored")).toObject();
      }
    }
    return targets;
  }
  if (components.size() == 1 && bodies.isEmpty()) {
    const QJsonObject described = answer.value(QStringLiteral("components")).toArray().at(0).toObject();
    targets.component = described.value(QStringLiteral("uid")).toString();
    if (targets.component.isEmpty() || targets.component == QStringLiteral("C0")) {
      targets.why = QObject::tr("The root component's mass is that of its bodies and components");
      return targets;
    }
    targets.componentName = described.value(QStringLiteral("name")).toString();
    targets.occurrencePath = described.value(QStringLiteral("path")).toString();
    targets.occurrenceName = described.value(QStringLiteral("occurrence")).toString();
    targets.componentStored = described.value(QStringLiteral("component_override")).toObject();
    targets.occurrenceStored = described.value(QStringLiteral("occurrence_override")).toObject();
    targets.componentInherited = described.value(QStringLiteral("component_inherited")).toObject();
    targets.occurrenceInherited = described.value(QStringLiteral("occurrence_inherited")).toObject();
    return targets;
  }
  targets.why = QObject::tr("Select one body or one component to override its mass properties");
  return targets;
}

// The fields of a command's target: the body, the component's definition
// or the occurrence alone.
QJsonObject massTargetFields(const MassTargets& targets, bool occurrenceOnly) {
  if (!targets.body.isEmpty()) {
    return {{QStringLiteral("body"), targets.body}};
  }
  if (occurrenceOnly) {
    return {{QStringLiteral("occurrence"), targets.occurrencePath}};
  }
  return {{QStringLiteral("component"), targets.component}};
}

// A number field of the override dialog.
QLineEdit* massField(const QString& key, const QString& accessible) {
  auto* field = new QLineEdit;
  field->setObjectName(key);
  field->setAccessibleName(accessible);
  field->setMinimumWidth(70);
  return field;
}

QString numberText(double value) { return QString::number(value, 'g', 12); }

// One of the override dialog's values as typed (mitcad#6172): its numbers
// (none where a field is empty), whether a number it needs is still to be
// given, what is wrong with it in words, and the fields that is about.
struct TypedMassValue {
  std::vector<std::optional<double>> numbers;
  bool missing = false;
  QString problem;
  std::vector<QLineEdit*> wrong;
  bool whole() const { return !missing && problem.isEmpty(); }
};

// The numbers of `fields`, the first `needed` of which must be given;
// `notNumber` says what is wrong with a text that is no number.
TypedMassValue typedMassValue(const std::vector<QLineEdit*>& fields, std::size_t needed, const QString& notNumber) {
  TypedMassValue typed;
  for (std::size_t i = 0; i < fields.size(); ++i) {
    if (fields[i]->text().trimmed().isEmpty()) {
      typed.missing = typed.missing || i < needed;
      typed.numbers.push_back(std::nullopt);
      continue;
    }
    typed.numbers.push_back(parsePlainNumber(fields[i]->text()));
    if (!typed.numbers.back()) {
      typed.problem = notNumber;
      typed.wrong.push_back(fields[i]);
    }
  }
  return typed;
}

// A line under a value of the override dialog for what is wrong with it.
QLabel* massProblem(const QString& key) {
  auto* label = new QLabel;
  label->setObjectName(key);
  label->setWordWrap(true);
  label->setTextFormat(Qt::PlainText);
  setErrorStyleSheet(label);
  label->hide();
  return label;
}

// Override Mass Properties… (mitcad#5822): the measured mass in kg or g,
// and optionally the center of mass and the moments of inertia in the
// target's own coordinates, run as override_mass_properties. The values are
// checked while they are typed (mitcad#6172), as Add User Parameter checks
// its expression: the model's check_mass_properties says what is wrong, in
// words under the value, its fields are marked, and OK is disabled until it
// is right. True when the design took them.
bool overrideMassDialog(QWidget* parent, CommandHost* host, const MassTargets& targets) {
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("overrideMassDialog"));
  dialog.setWindowTitle(QObject::tr("Override Mass Properties"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* form = new QFormLayout;
  layout->addLayout(form);
  // What it applies to: a component's definition or one occurrence of it
  // (docs/ui-conventions.md, the design hierarchy).
  QRadioButton* every = nullptr;
  QRadioButton* only = nullptr;
  if (!targets.body.isEmpty()) {
    auto* name = new QLabel(QObject::tr("%1, wherever it is placed").arg(targets.bodyName));
    name->setTextFormat(Qt::PlainText);
    form->addRow(QObject::tr("Applies to"), name);
  } else {
    auto* choices = new QWidget;
    auto* box = new QVBoxLayout(choices);
    box->setContentsMargins(0, 0, 0, 0);
    every = new QRadioButton(QObject::tr("Every occurrence of %1").arg(targets.componentName));
    every->setObjectName(QStringLiteral("overrideMassEvery"));
    every->setToolTip(QObject::tr("The component's definition: every occurrence of it with all it holds"));
    box->addWidget(every);
    if (!targets.occurrencePath.isEmpty()) {
      only = new QRadioButton(QObject::tr("Only %1").arg(targets.occurrenceName));
      only->setObjectName(QStringLiteral("overrideMassOnly"));
      only->setToolTip(QObject::tr("This occurrence alone, before the definition's override"));
      box->addWidget(only);
    }
    (only != nullptr && !targets.occurrenceStored.isEmpty() ? only : every)->setChecked(true);
    form->addRow(QObject::tr("Applies to"), choices);
  }
  auto* mass = massField(QStringLiteral("overrideMassValue"), QObject::tr("Mass"));
  auto* unit = new QComboBox;
  unit->setObjectName(QStringLiteral("overrideMassUnit"));
  unit->addItem(QStringLiteral("kg"), QStringLiteral("kg"));
  unit->addItem(QStringLiteral("g"), QStringLiteral("g"));
  unit->setAccessibleName(QObject::tr("Mass unit"));
  auto* massRow = new QHBoxLayout;
  massRow->addWidget(mass, 1);
  massRow->addWidget(unit);
  form->addRow(QObject::tr("Mass"), massRow);
  QLabel* massWrong = massProblem(QStringLiteral("overrideMassValueProblem"));
  form->addRow(QString(), massWrong);

  auto* centerCheck = new QCheckBox(QObject::tr("Center of mass"));
  centerCheck->setObjectName(QStringLiteral("overrideMassCenter"));
  centerCheck->setToolTip(QObject::tr("Off: the center calculated from the geometry"));
  std::array<QLineEdit*, 3> center{};
  auto* centerRow = new QHBoxLayout;
  const std::array<QString, 3> axes{QStringLiteral("X"), QStringLiteral("Y"), QStringLiteral("Z")};
  for (std::size_t i = 0; i < 3; ++i) {
    center[i] = massField(QStringLiteral("overrideMassCenter%1").arg(axes[i]), axes[i]);
    centerRow->addWidget(new QLabel(axes[i]));
    centerRow->addWidget(center[i], 1);
  }
  centerRow->addWidget(new QLabel(QStringLiteral("mm")));
  form->addRow(centerCheck);
  form->addRow(QString(), centerRow);
  QLabel* centerWrong = massProblem(QStringLiteral("overrideMassCenterProblem"));
  form->addRow(QString(), centerWrong);

  auto* inertiaCheck = new QCheckBox(QObject::tr("Moments of inertia"));
  inertiaCheck->setObjectName(QStringLiteral("overrideMassInertia"));
  inertiaCheck->setToolTip(QObject::tr("Off: the moments calculated from the geometry, scaled to the mass"));
  const std::array<QString, 6> moments{QStringLiteral("ixx"), QStringLiteral("iyy"), QStringLiteral("izz"),
                                       QStringLiteral("ixy"), QStringLiteral("ixz"), QStringLiteral("iyz")};
  const std::array<QString, 6> momentLabels{QStringLiteral("Ixx"), QStringLiteral("Iyy"), QStringLiteral("Izz"),
                                            QStringLiteral("Ixy"), QStringLiteral("Ixz"), QStringLiteral("Iyz")};
  std::array<QLineEdit*, 6> inertia{};
  auto* inertiaGrid = new QGridLayout;
  for (std::size_t i = 0; i < 6; ++i) {
    inertia[i] = massField(QStringLiteral("overrideMass%1").arg(momentLabels[i]), momentLabels[i]);
    const int row = static_cast<int>(i / 3);
    const int column = static_cast<int>(i % 3) * 2;
    inertiaGrid->addWidget(new QLabel(momentLabels[i]), row, column);
    inertiaGrid->addWidget(inertia[i], row, column + 1);
  }
  inertiaGrid->addWidget(new QLabel(QStringLiteral("kg mm²")), 0, 6);
  form->addRow(inertiaCheck);
  form->addRow(QString(), inertiaGrid);
  QLabel* inertiaWrong = massProblem(QStringLiteral("overrideMassInertiaProblem"));
  form->addRow(QString(), inertiaWrong);

  auto* note = new QLabel(QObject::tr("The center and the moments are in the component's own coordinates, the "
                                      "moments about the center of mass. The material and the geometry stay as "
                                      "they are; Restore Automatic brings their values back."));
  note->setWordWrap(true);
  layout->addWidget(note);
  // What the design refused after OK (a target gone since).
  QLabel* problem = massProblem(QStringLiteral("overrideMassProblem"));
  layout->addWidget(problem);

  const auto enableFields = [centerCheck, center, inertiaCheck, inertia] {
    for (QLineEdit* field : center) {
      field->setEnabled(centerCheck->isChecked());
    }
    for (QLineEdit* field : inertia) {
      field->setEnabled(inertiaCheck->isChecked());
    }
  };
  // The fields start from the chosen target's stored values, else from those
  // of its linked design, else from the window's total mass.
  const auto fill = [&targets, only, mass, unit, centerCheck, center, inertiaCheck, inertia, moments,
                     enableFields] {
    const bool one = only != nullptr && only->isChecked();
    const QJsonObject& own = !targets.body.isEmpty() ? targets.bodyStored
                             : one                   ? targets.occurrenceStored
                                                     : targets.componentStored;
    const QJsonObject& inherited = !targets.body.isEmpty() ? targets.bodyInherited
                                   : one                   ? targets.occurrenceInherited
                                                           : targets.componentInherited;
    const QJsonObject stored = own.isEmpty() ? inherited : own;
    unit->setCurrentIndex(0);
    const QJsonValue kilograms = stored.value(QStringLiteral("mass"));
    mass->setText(kilograms.isDouble() ? numberText(kilograms.toDouble())
                  : targets.mass && *targets.mass > 0.0 ? numberText(*targets.mass)
                                                        : QString());
    const QJsonArray point = stored.value(QStringLiteral("center")).toArray();
    centerCheck->setChecked(point.size() == 3);
    for (std::size_t i = 0; i < 3; ++i) {
      center[i]->setText(point.size() == 3 ? numberText(point.at(static_cast<int>(i)).toDouble()) : QString());
    }
    const QJsonObject tensor = stored.value(QStringLiteral("inertia")).toObject();
    inertiaCheck->setChecked(!tensor.isEmpty());
    for (std::size_t i = 0; i < 6; ++i) {
      const QJsonValue value = tensor.value(moments[i]);
      inertia[i]->setText(value.isDouble() ? numberText(value.toDouble()) : QString());
    }
    enableFields();
  };
  fill();

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setObjectName(QStringLiteral("overrideMassOk"));
  layout->addWidget(buttons);

  // The values as typed, checked (mitcad#6172). `values`: those that are
  // whole, as override_mass_properties and check_mass_properties take them.
  const std::vector<QLineEdit*> massFields{mass};
  const std::vector<QLineEdit*> centerFields(center.begin(), center.end());
  const std::vector<QLineEdit*> inertiaFields(inertia.begin(), inertia.end());
  QJsonObject values;
  std::set<QLineEdit*> marked;
  QString logged;
  const auto check = [&] {
    TypedMassValue typedMass = typedMassValue(massFields, 1, QObject::tr("Enter the mass as a number."));
    TypedMassValue typedCenter;
    TypedMassValue typedInertia;
    values = QJsonObject{{QStringLiteral("unit"), unit->currentData().toString()}};
    if (typedMass.whole()) {
      values.insert(QStringLiteral("mass"), *typedMass.numbers.front());
    }
    if (centerCheck->isChecked()) {
      typedCenter = typedMassValue(centerFields, centerFields.size(),
                                   QObject::tr("Enter each coordinate of the center of mass as a number."));
      if (typedCenter.whole()) {
        QJsonArray point;
        for (const std::optional<double>& coordinate : typedCenter.numbers) {
          point.append(*coordinate);
        }
        values.insert(QStringLiteral("center"), point);
      }
    }
    if (inertiaCheck->isChecked()) {
      // The products may be left empty: zero.
      typedInertia = typedMassValue(inertiaFields, 3, QObject::tr("Enter each moment of inertia as a number."));
      if (typedInertia.whole()) {
        QJsonObject tensor;
        for (std::size_t i = 0; i < moments.size(); ++i) {
          if (typedInertia.numbers[i]) {
            tensor.insert(moments[i], *typedInertia.numbers[i]);
          }
        }
        values.insert(QStringLiteral("inertia"), tensor);
      }
    }
    // The model says which numbers no object has; when it cannot answer now
    // (a job computes it), the command says it after OK.
    QJsonArray refused;
    if (host != nullptr) {
      QJsonObject request = values;
      request.insert(QStringLiteral("query"), QStringLiteral("check_mass_properties"));
      try {
        refused = host->queryObject(request).value(QStringLiteral("problems")).toArray();
      } catch (const std::exception&) {
        refused = QJsonArray();
      }
    }
    for (const QJsonValue& entry : refused) {
      const QString field = entry.toObject().value(QStringLiteral("field")).toString();
      const bool ofCenter = field == QStringLiteral("center");
      const bool ofInertia = field == QStringLiteral("inertia");
      TypedMassValue& typed = ofInertia ? typedInertia : ofCenter ? typedCenter : typedMass;
      typed.problem =
          forms::sentence(modelMessage(entry.toObject().value(QStringLiteral("message")).toString()));
      typed.wrong = ofInertia ? inertiaFields : ofCenter ? centerFields : massFields;
    }
    // In words under each value, its fields marked, OK disabled until all
    // are right; a number still to be given is no error.
    QStringList problems;
    std::set<QLineEdit*> wrong;
    const auto show = [&problems, &wrong](QLabel* label, const TypedMassValue& typed) {
      label->setText(typed.problem);
      label->setVisible(!typed.problem.isEmpty());
      if (!typed.problem.isEmpty()) {
        problems << typed.problem;
      }
      wrong.insert(typed.wrong.begin(), typed.wrong.end());
    };
    show(massWrong, typedMass);
    show(centerWrong, typedCenter);
    show(inertiaWrong, typedInertia);
    problem->hide();
    for (QLineEdit* field : marked) {
      if (wrong.count(field) == 0) {
        markExpressionRange(field, -1, -1);
      }
    }
    for (QLineEdit* field : wrong) {
      markExpressionRange(field, 0, static_cast<int>(field->text().size()));
    }
    marked = wrong;
    ok->setEnabled(typedMass.whole() && typedCenter.whole() && typedInertia.whole());
    // Room for the words: the dialog grows, and never shrinks by itself.
    if (dialog.isVisible()) {
      layout->activate();
      const int needed = layout->totalHeightForWidth(dialog.width());
      if (needed > dialog.height()) {
        dialog.resize(dialog.width(), needed);
      }
    }
    QStringList markedNames;
    for (const std::vector<QLineEdit*>& fields : {massFields, centerFields, inertiaFields}) {
      for (QLineEdit* field : fields) {
        if (wrong.count(field) > 0 && !field->text().isEmpty()) {
          markedNames << field->accessibleName();
        }
      }
    }
    const QString found = problems.isEmpty()
                              ? QStringLiteral("none")
                              : QStringLiteral("%1 (marked %2)")
                                    .arg(problems.join(QLatin1Char(' ')), markedNames.join(QStringLiteral(", ")));
    const QString state = QStringLiteral("%1; OK %2")
                              .arg(found, ok->isEnabled() ? QStringLiteral("enabled") : QStringLiteral("disabled"));
    if (state != logged) {
      logged = state;
      qDebug().noquote() << QStringLiteral("Override Mass Properties problem: %1").arg(logname::text(state));
    }
  };
  check();
  // Filling the fields again changes many at once: checked when all are in.
  bool filling = false;
  const auto changed = [&check, &filling] {
    if (!filling) {
      check();
    }
  };
  for (const std::vector<QLineEdit*>& fields : {massFields, centerFields, inertiaFields}) {
    for (QLineEdit* field : fields) {
      QObject::connect(field, &QLineEdit::textChanged, &dialog, changed);
    }
  }
  // Another unit keeps the mass and converts its number (mitcad#8184); what
  // is no mass yet stays as typed. 15 digits: switching back gives the same
  // number again.
  QObject::connect(unit, &QComboBox::currentIndexChanged, &dialog, [&check, &filling, mass, unit] {
    if (filling) {
      return;
    }
    const std::optional<double> number = parsePlainNumber(mass->text());
    if (number && *number > 0.0) {
      const double gramsPerKilogram = propertiesMassIn(1.0, PropertiesMassUnit::Grams);
      const bool toGrams = unit->currentData().toString() == QStringLiteral("g");
      filling = true;
      mass->setText(QString::number(toGrams ? *number * gramsPerKilogram : *number / gramsPerKilogram, 'g', 15));
      filling = false;
    }
    check();
  });
  for (QCheckBox* box : {centerCheck, inertiaCheck}) {
    QObject::connect(box, &QCheckBox::toggled, &dialog, [enableFields, changed] {
      enableFields();
      changed();
    });
  }
  if (only != nullptr) {
    QObject::connect(only, &QRadioButton::toggled, &dialog, [&filling, &check, fill] {
      filling = true;
      fill();
      filling = false;
      check();
    });
  }

  bool taken = false;
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, [&] {
    QJsonObject command = massTargetFields(targets, only != nullptr && only->isChecked());
    command.insert(QStringLiteral("cmd"), QStringLiteral("override_mass_properties"));
    for (auto value = values.constBegin(); value != values.constEnd(); ++value) {
      command.insert(value.key(), value.value());
    }
    qDebug().noquote() << QStringLiteral("Override Mass Properties: %1")
                              .arg(QString::fromUtf8(compactJson(command)));
    if (host == nullptr) {
      return;
    }
    if (!host->runCommand(command)) {
      // The model's words: what is wrong with the values.
      const QString error = host->lastError();
      problem->setText(error.isEmpty() ? QObject::tr("Could not override the mass properties.")
                                       : QObject::tr("Could not override the mass properties: %1.").arg(error));
      problem->show();
      return;
    }
    taken = true;
    dialog.accept();
  });
  prepareModal(&dialog);
  execDialog(&dialog);
  return taken;
}

void presentProperties(const Inspection& result, QWidget* window, CommandHost* host, const QString& unit,
                       const QJsonObject& request, const std::function<void()>& reopen) {
  QElapsedTimer clock;
  clock.start();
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
  // Units, Decimals and Thousands separator in one row; Mass and Density
  // (mitcad#7415) under Units and Decimals.
  auto* choices = new QWidget;
  choices->setObjectName(QStringLiteral("propertiesChoices"));
  choices->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
  auto* choicesGrid = new QGridLayout(choices);
  choicesGrid->setContentsMargins(0, 0, 0, 0);
  choicesGrid->setColumnStretch(4, 1);
  auto* unitsLabel = new QLabel(QObject::tr("Units"));
  QComboBox* unitsBox = propertiesUnitsChoice(report->designSystem);
  unitsLabel->setBuddy(unitsBox);
  choicesGrid->addWidget(unitsLabel, 0, 0);
  choicesGrid->addWidget(unitsBox, 0, 1);
  auto* decimalsLabel = new QLabel(QObject::tr("Decimals"));
  QComboBox* decimalsBox = propertiesDecimalsChoice(report->decimals);
  decimalsLabel->setBuddy(decimalsBox);
  decimalsLabel->setContentsMargins(12, 0, 0, 0);
  choicesGrid->addWidget(decimalsLabel, 0, 2);
  choicesGrid->addWidget(decimalsBox, 0, 3);
  QCheckBox* thousandsBox = propertiesThousandsCheck(report->thousandsSeparator);
  auto* thousandsRow = new QHBoxLayout;
  thousandsRow->addSpacing(12);
  thousandsRow->addWidget(thousandsBox);
  thousandsRow->addStretch(1);
  choicesGrid->addLayout(thousandsRow, 0, 4);
  auto* massLabel = new QLabel(QObject::tr("Mass"));
  QComboBox* massBox = propertiesMassChoice();
  massLabel->setBuddy(massBox);
  choicesGrid->addWidget(massLabel, 1, 0);
  choicesGrid->addWidget(massBox, 1, 1);
  auto* densityLabel = new QLabel(QObject::tr("Density"));
  QComboBox* densityBox = propertiesDensityChoice();
  densityLabel->setBuddy(densityBox);
  densityLabel->setContentsMargins(12, 0, 0, 0);
  choicesGrid->addWidget(densityLabel, 1, 2);
  choicesGrid->addWidget(densityBox, 1, 3);
  layout->addWidget(choices);
  const auto logMassUnit = [massBox] {
    qDebug().noquote() << QStringLiteral("Properties mass unit: %1").arg(massBox->currentText());
  };
  const auto logDensityUnit = [densityBox] {
    qDebug().noquote() << QStringLiteral("Properties density unit: %1")
                              .arg(propertiesLogText(densityBox->currentText()));
  };
  // Both at the pair of `units`: when the window opens and after a Units
  // choice, which shows the values again itself.
  const auto showUnitPair = [massBox, densityBox, units, logMassUnit, logDensityUnit] {
    const QSignalBlocker massBlocked(massBox);
    const QSignalBlocker densityBlocked(densityBox);
    massBox->setCurrentIndex(massBox->findData(static_cast<int>(units->mass)));
    densityBox->setCurrentIndex(densityBox->findData(static_cast<int>(units->density)));
    logMassUnit();
    logDensityUnit();
  };
  qDebug().noquote() << QStringLiteral("Properties units: %1").arg(unitsBox->currentText());
  showUnitPair();
  qDebug().noquote() << QStringLiteral("Properties decimals: %1").arg(decimalsBox->currentText());
  qDebug().noquote() << QStringLiteral("Properties thousands separator: %1")
                            .arg(thousandsBox->isChecked() ? QStringLiteral("on") : QStringLiteral("off"));
  auto* content = new QWidget;
  content->setObjectName(QStringLiteral("physicalPropertiesReport"));
  auto* contentLayout = new QVBoxLayout(content);
  contentLayout->setContentsMargins(4, 4, 4, 4);
  // Shows the values again in `units` (a Units choice).
  std::function<void()> refresh;
  // One body alone shows its groups; a component's override over it
  // (mitcad#5822) shows in the summary of the other layout.
  if (report->bodies.size() == 1 && report->summary.overrides.empty()) {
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
      // Mass in tabular digits (mitcad#4540): one unit and three decimals
      // in every row, so its digits stand under each other.
      item->setFont(3, tabularDigits(table->font()));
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
  // Units sets everything to its preset, Mass and Density too; those two
  // each change their own unit alone (mitcad#7415).
  QObject::connect(unitsBox, &QComboBox::currentIndexChanged, &dialog,
                   [unitsBox, units, report, unit, refresh, showUnitPair] {
    const std::optional<int> decimals = units->decimals;
    *units = propertiesUnits(static_cast<PropertiesUnitChoice>(unitsBox->currentData().toInt()), unit,
                             report->designSystem);
    units->decimals = decimals;
    qDebug().noquote() << QStringLiteral("Properties units: %1").arg(unitsBox->currentText());
    showUnitPair();
    refresh();
  });
  QObject::connect(massBox, &QComboBox::currentIndexChanged, &dialog, [massBox, units, refresh, logMassUnit] {
    units->mass = static_cast<PropertiesMassUnit>(massBox->currentData().toInt());
    logMassUnit();
    refresh();
  });
  QObject::connect(densityBox, &QComboBox::currentIndexChanged, &dialog,
                   [densityBox, units, refresh, logDensityUnit] {
    units->density = static_cast<PropertiesDensityUnit>(densityBox->currentData().toInt());
    logDensityUnit();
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
  // The Thousands separator is the design's too (mitcad#4791): one undo
  // step; the window's own values stay as they are, property values in
  // Property Sets, title blocks and bills of materials follow it.
  QObject::connect(thousandsBox, &QCheckBox::toggled, &dialog, [host](bool on) {
    qDebug().noquote() << QStringLiteral("Properties thousands separator: %1")
                              .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
    if (host != nullptr) {
      host->runCommand({{QStringLiteral("cmd"), QStringLiteral("set_thousands_separator")},
                        {QStringLiteral("on"), on}});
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
  // Mass property overrides (mitcad#5822): of the one body or component
  // measured; the window opens again with the values the design gives
  // then.
  const MassTargets targets = massTargets(request, result.report.value(QStringLiteral("answer")).toObject());
  bool measureAgain = false;
  auto* overrideButton =
      buttons->addButton(QObject::tr("Override Mass Properties…"), QDialogButtonBox::ActionRole);
  overrideButton->setObjectName(QStringLiteral("propertiesOverrideMass"));
  overrideButton->setAutoDefault(false);
  overrideButton->setEnabled(host != nullptr && targets.valid());
  overrideButton->setToolTip(
      targets.valid() ? QObject::tr("Enter a measured mass, center of mass and moments of inertia") : targets.why);
  QObject::connect(overrideButton, &QPushButton::clicked, &dialog, [&dialog, host, &targets, &measureAgain] {
    if (overrideMassDialog(&dialog, host, targets)) {
      measureAgain = true;
      dialog.accept();
    }
  });
  // Restore Automatic: the override of what the window measures (an
  // occurrence's own before its definition's) goes; the material stays.
  QJsonObject restore;
  if (!targets.body.isEmpty() && !targets.bodyStored.isEmpty()) {
    restore = massTargetFields(targets, false);
  } else if (!targets.occurrenceStored.isEmpty()) {
    restore = massTargetFields(targets, true);
  } else if (!targets.component.isEmpty() && !targets.componentStored.isEmpty()) {
    restore = massTargetFields(targets, false);
  }
  auto* automatic = buttons->addButton(QObject::tr("Restore Automatic"), QDialogButtonBox::ActionRole);
  automatic->setObjectName(QStringLiteral("propertiesRestoreMass"));
  automatic->setAutoDefault(false);
  automatic->setEnabled(host != nullptr && !restore.isEmpty());
  automatic->setToolTip(QObject::tr("Use the mass, center and moments calculated from the geometry and material"));
  QObject::connect(automatic, &QPushButton::clicked, &dialog, [&dialog, host, restore, &measureAgain] {
    QJsonObject command = restore;
    command.insert(QStringLiteral("cmd"), QStringLiteral("restore_mass_properties"));
    qDebug().noquote() << QStringLiteral("Restore Automatic: %1").arg(QString::fromUtf8(compactJson(command)));
    if (host != nullptr && host->runCommand(command)) {
      measureAgain = true;
      dialog.accept();
    }
  });
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  prepareModal(&dialog);
  qDebug().noquote() << QStringLiteral("Properties measured in %1 ms, window built in %2 ms")
                            .arg(result.report.value(QStringLiteral("ms")).toInt())
                            .arg(clock.elapsed());
  execDialog(&dialog);
  if (host != nullptr) {
    host->hoverNoticePlaces(QStringLiteral("properties"), QJsonArray(), std::vector<BodyDisplay>());
  }
  if (measureAgain && reopen) {
    reopen();
  }
}

// The answer of a `properties` query for the window, with the time it took
// for the log (mitcad#8051).
Inspection timedProperties(const std::function<QJsonObject()>& ask) {
  QElapsedTimer clock;
  clock.start();
  Inspection result = propertiesInspection(ask());
  result.report.insert(QStringLiteral("ms"), clock.elapsed());
  return result;
}

// Measures `request` and shows the window; once a mass override or its
// restore changed what it shows (mitcad#5822), it measures and opens again
// when the model is idle.
void inspectProperties(const CommandContext& context, QWidget* window, const QJsonObject& request) {
  // Lengths in the design's unit (mitcad#1816).
  const QString unit = context.lengthUnit();
  auto* host = dynamic_cast<CommandHost*>(const_cast<CommandContext*>(&context));
  const CommandContext* again = &context;
  const std::function<void()> reopen = [again, window, request, host] {
    if (host != nullptr) {
      host->whenIdle(window, [again, window, request] { inspectProperties(*again, window, request); });
    } else {
      inspectProperties(*again, window, request);
    }
  };
  if (host && host->asynchronousCommands()) {
    host->modelInspectionAsync(QObject::tr("Physical Properties"), window,
        [request](const Document& document) {
          return timedProperties([&] { return parseObject(document.query(rustStr(compactJson(request)))); });
        }, [window, host, unit, request, reopen](const Inspection& result, const CommandHost::AsyncResult& outcome) {
          if (outcome.succeeded()) {
            presentProperties(result, window, host, unit, request, reopen);
          } else if (!outcome.cancelled) {
            qWarning().noquote() << "Physical properties:" << logname::text(outcome.error);
          }
        });
    return;
  }
  try {
    presentProperties(timedProperties([&] { return context.queryObject(request); }), window, host, unit, request,
                      reopen);
  } catch (const std::exception& e) {
    qWarning().noquote() << "Physical properties:" << logname::text(e.what());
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
  inspectProperties(context, window, request);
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
                  kDistanceBodies)
          .withTooltip(QObject::tr("What a click picks: whole bodies and components, or faces, edges and vertices")),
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
          .withTooltip(QObject::tr("The normal of a plane or face, an axis, an edge or a sketch line towards the tool; "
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
    // view's (CommandHost::showPrintAnalysis).
    const AccessColors colors = {themeColor(ColorRole::AccessReached), themeColor(ColorRole::AccessPartly),
                                 themeColor(ColorRole::AccessUnreached)};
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
          .withTooltip(QObject::tr("Bodies whose every face is analyzed: a click on a body adds or removes it")),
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
  registry.add(toleranceStackCommand(context)); // mitcad#7237
  registry.add(manufacturingCheckCommand(context)); // mitcad#7292
  registry.add(sectionCommand());
  registry.add(printAnalysisCommand(context));
  registry.add(draftAnalysisCommand(context)); // mitcad#2166
  registry.add(symmetryCheckCommand(context)); // mitcad#3867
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
  // The feature Measure's Make Parameter… adds, edited from the timeline
  // (mitcad#4708).
  registry.add(measuredParameterCommand());
  // Surface Type Analysis (mitcad#5960).
  registry.add(surfaceTypeAnalysisCommand(context));
  // A value of a wing kept by the same feature (mitcad#7785).
  registry.add(wingParameterCommand());

  CommandDef properties;
  properties.id = QStringLiteral("inspect.properties");
  properties.name = QObject::tr("Physical Properties");
  properties.icon = QStringLiteral("properties");
  properties.tooltip = QObject::tr("Mass, volume, size and counts of the selected bodies or components");
  properties.kind = CommandDef::Kind::Action;
  properties.keywords = {QStringLiteral("mass"), QStringLiteral("weight"), QStringLiteral("center of mass"),
                         QStringLiteral("inertia"), QStringLiteral("mass properties"),
                         QStringLiteral("override mass")};
  properties.enabled = [&context] { return hasBodies(context); };
  properties.run = [&context, window, selection] { showProperties(context, window, selection()); };
  registry.add(properties);
}

} // namespace mitcad
