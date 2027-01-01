// SPDX-License-Identifier: MIT
// Hole and Thread (U4; reference/holes-machine-elements.md, "hole", "thread"). A hole is placed by
// clicks on a planar face, each click a row of the position table, or at
// sketch points; it may be counterdrilled and tapered (mitcad#27, as the
// FreeCAD import makes them). A thread's size is suggested from the
// cylinder picked while none is chosen (mitcad#1781); its free ends may be
// chamfered (mitcad#304). Sizes, designations and classes are chosen from
// the model's table (`thread_sizes`, P9), ISO metric first (P11); Thread Type
// Custom takes a major diameter and a pitch of its own instead, and a
// modelled one a number of starts (mitcad#893).
#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>
#include <memory>
#include <optional>
#include <utility>

#include <QApplication>
#include <QDebug>
#include <QHash>
#include <QInputDialog>
#include <QJsonArray>
#include <QJsonDocument>
#include <QKeySequence>
#include <QLineEdit>
#include <QMessageBox>
#include <QSet>
#include <QSettings>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepGProp_Face.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>

#include "../browser/DocumentHost.hpp"
#include "../framework/Numbers.hpp"
#include "../framework/KeyNames.hpp"
#include "../framework/ModelMessages.hpp"
#include "../mcp/LogNames.hpp"
#include "../view/AnnotationDialogs.hpp"
#include "../view/ToleranceUnit.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "HolePresets.hpp"
#include "HoleChoices.hpp"
#include "HoleSizes.hpp"
#include "PlaceInputs.hpp"
#include "SketchNormal.hpp"

namespace mitcad::cmd {
namespace {

// A face hole of several positions written before (mitcad#656), or a hole
// placed at distances from two edges of its face, on a plane or along a
// shaft (as the .f3d import writes them, mitcad#733): kept as it was while
// the placement stays as it is, its distances editable.
const QString kKept = QStringLiteral("kept_placement");
const QString kOffset1 = QStringLiteral("kept_offset1");
const QString kOffset2 = QStringLiteral("kept_offset2");
const QString kShaftOffset = QStringLiteral("kept_offset");
// A kept hole on every point of its sketch (mitcad#4777): its number of
// holes as the model counted them when the panel opened ({"count": n};
// mitcad#4873), for the panel's line.
const QString kKeptHoles = QStringLiteral("kept_holes");

// The type of the placement kept as it was (`face`, `face_offsets`,
// `plane`, `cylinder_offset`); empty when none is.
QString keptType(const CommandState& state) { return str(state.object(kKept), "type"); }

// Whether the placement is kept as it was and of this type.
std::function<bool(const CommandState&)> keptIs(const QString& type) {
  return [type](const CommandState& state) {
    return state.choice(QStringLiteral("placement")) == QStringLiteral("positions") && keptType(state) == type;
  };
}

// --- Several holes clicked on one face (mitcad#4777, GitHub #1639;
// app/COMMANDS.md "Several holes by clicks on one face"). Place On places
// the hole a click put last, its distances editable in the view as before;
// Ctrl + click (Cmd on macOS) on the same face of a body keeps that one
// where it is and places the next one there, Ctrl + click on a hole placed
// takes it out, and a plain click places one hole again. The holes placed
// before the last are kept here, each with its `at` and where it is (its
// `point` in the hole's component). With two or more, OK adds a placement
// sketch on the face (a point at each hole, its two distances as
// dimensions to the edges projected into it) and the hole on every point
// of it, in one undo step (the model's `placement_sketch`).
const QString kMorePoints = QStringLiteral("hole_more_points");

// The two distances of each hole placed before the last, in the view as
// the last one's are (mitcad#4873): a list the panel never shows, a row
// per hole of kMorePoints in its order, with Distance 1 and Distance 2
// from the edges the hole was placed from, each a dimension with its value
// box. A hole's entry also keeps `values` (its distances as numbers) and
// `s1`, `s2` (the ways they are measured, toward the hole; PlaceInputs'
// placeSides); a distance typed or dragged moves its hole there (the
// model's `place_frame`), and OK writes the distances as given into the
// placement sketch's dimensions (its `at`'s offset1 and offset2).
const QString kMoreDistances = QStringLiteral("hole_more_distances");
const QString kMoreDistance1 = QStringLiteral("distance1");
const QString kMoreDistance2 = QStringLiteral("distance2");

// The holes placed before the one Place On places now.
QJsonArray morePoints(const CommandState& state) {
  return state.object(kMorePoints).value(QStringLiteral("points")).toArray();
}

// The key of a hole's distance (0: Distance 1, 1: Distance 2) in the whole
// state.
QString moreDistanceKey(qsizetype hole, int which) {
  return CommandState::rowKey(kMoreDistances, static_cast<int>(hole), which == 0 ? kMoreDistance1 : kMoreDistance2);
}

void setMorePoints(CommandState& state, const QJsonArray& points) {
  state.setObject(kMorePoints, points.isEmpty() ? QJsonObject() : QJsonObject{{QStringLiteral("points"), points}});
  // Their distances, a row each, as their entries have them (mitcad#4873).
  state.setRows(kMoreDistances, static_cast<int>(points.size()));
  for (qsizetype i = 0; i < points.size(); ++i) {
    const QJsonObject placed = points.at(i).toObject();
    const QJsonObject at = placed.value(QStringLiteral("at")).toObject();
    const QJsonArray values = placed.value(QStringLiteral("values")).toArray();
    for (int which = 0; which < 2; ++which) {
      const QString key = moreDistanceKey(i, which);
      QString expression = at.value(which == 0 ? QStringLiteral("offset1") : QStringLiteral("offset2")).toString();
      double value = values.at(which).toDouble(std::numeric_limits<double>::quiet_NaN());
      // A hole without its distances as numbers (none measured from its
      // edges) has no dimensions (moreDistance) and is not moved by them
      // (moreDistancesChanged): its row holds a value all the same, so
      // that no hidden field waits for one.
      if (!std::isfinite(value)) {
        value = 0.0;
      }
      if (expression.isEmpty()) {
        expression = QStringLiteral("%1 mm").arg(number(value));
      }
      state.setText(key, expression);
      state.setExpression(key, expression);
      state.setValue(key, value);
    }
  }
}

QJsonArray pointJson(const gp_Pnt& point) { return QJsonArray{point.X(), point.Y(), point.Z()}; }

gp_Pnt pointOfJson(const QJsonValue& value) {
  const QJsonArray xyz = value.toArray();
  return gp_Pnt(xyz.at(0).toDouble(), xyz.at(1).toDouble(), xyz.at(2).toDouble());
}

QJsonArray dirJson(const gp_Dir& dir) { return QJsonArray{dir.X(), dir.Y(), dir.Z()}; }

// A way kept as dirJson wrote it; none when there is none.
std::optional<gp_Dir> dirOfJson(const QJsonValue& value) {
  const QJsonArray xyz = value.toArray();
  if (xyz.size() != 3) {
    return std::nullopt;
  }
  const gp_Vec way(xyz.at(0).toDouble(), xyz.at(1).toDouble(), xyz.at(2).toDouble());
  if (!(way.Magnitude() > 1e-9)) {
    return std::nullopt;
  }
  return gp_Dir(way);
}

// A hole's entry in kMorePoints, the one Place On places now as it is
// before the next click: where it is (`at` with its distances as typed,
// `values` as numbers, `s1` and `s2` the ways they are measured,
// mitcad#4873) and its `point`.
QJsonObject morePoint(const QJsonObject& at, const QJsonObject& numbers,
                      const std::optional<std::pair<gp_Dir, gp_Dir>>& sides, const gp_Pnt& point) {
  QJsonObject placed{{QStringLiteral("at"), at}, {QStringLiteral("point"), pointJson(point)}};
  const double first = numbers.value(QStringLiteral("offset1")).toDouble(std::numeric_limits<double>::quiet_NaN());
  const double second = numbers.value(QStringLiteral("offset2")).toDouble(std::numeric_limits<double>::quiet_NaN());
  if (sides && std::isfinite(first) && std::isfinite(second)) {
    placed.insert(QStringLiteral("values"), QJsonArray{first, second});
    placed.insert(QStringLiteral("s1"), dirJson(sides->first));
    placed.insert(QStringLiteral("s2"), dirJson(sides->second));
  }
  return placed;
}

// A distance of a hole placed before the last typed or dragged
// (mitcad#4873): the hole moves to where its distances put it (the
// model's `place_frame` of its `at` with them), its `at` keeps them as
// typed for the placement sketch's dimensions. A hole whose distances do
// not place it stays where it was.
void moreDistancesChanged(CommandState& state, const CommandContext& context) {
  QJsonArray more = morePoints(state);
  bool moved = false;
  for (qsizetype i = 0; i < more.size(); ++i) {
    QJsonObject placed = more.at(i).toObject();
    const QJsonArray values = placed.value(QStringLiteral("values")).toArray();
    const double first = state.value(moreDistanceKey(i, 0));
    const double second = state.value(moreDistanceKey(i, 1));
    if (values.size() != 2 || !std::isfinite(first) || !std::isfinite(second) ||
        (std::abs(first - values.at(0).toDouble()) < 1e-9 && std::abs(second - values.at(1).toDouble()) < 1e-9)) {
      continue;
    }
    QJsonObject at = placed.value(QStringLiteral("at")).toObject();
    QJsonObject numbers = at;
    numbers.insert(QStringLiteral("offset1"), first);
    numbers.insert(QStringLiteral("offset2"), second);
    QJsonArray origin;
    try {
      origin = context
                   .queryObject({{QStringLiteral("query"), QStringLiteral("place_frame")},
                                 {QStringLiteral("at"), numbers}})
                   .value(QStringLiteral("origin"))
                   .toArray();
    } catch (const std::exception&) {
      origin = QJsonArray();
    }
    if (origin.size() != 3) {
      qInfo().noquote() << QStringLiteral("Hole Place On: hole %1 is not placed at its distances; it stays").arg(i + 1);
      continue;
    }
    at.insert(QStringLiteral("offset1"), state.expression(moreDistanceKey(i, 0)));
    at.insert(QStringLiteral("offset2"), state.expression(moreDistanceKey(i, 1)));
    placed.insert(QStringLiteral("at"), at);
    placed.insert(QStringLiteral("values"), QJsonArray{first, second});
    placed.insert(QStringLiteral("point"), origin);
    more.replace(i, placed);
    moved = true;
    qDebug().noquote() << QStringLiteral("Hole Place On: hole %1 at distances %2 and %3")
                              .arg(i + 1)
                              .arg(state.text(moreDistanceKey(i, 0)), state.text(moreDistanceKey(i, 1)));
  }
  if (moved) {
    // (The rows have the values already.)
    state.setObject(kMorePoints, QJsonObject{{QStringLiteral("points"), more}});
  }
}

// Set while the panel edits a hole (`load`): its By Pick places one hole,
// and a Ctrl + click is a plain click (a placement sketch is made only
// with a new hole, before it in the timeline).
const QString kEditedHole = QStringLiteral("hole_edited");

// Whether an `at` places on a face of a body (not an origin or a
// construction plane): only there do Ctrl + clicks add holes.
bool onBodyFace(const QJsonObject& at) {
  const QJsonObject face = at.value(QStringLiteral("face")).toObject();
  return face.value(QStringLiteral("body")).isString() && face.value(QStringLiteral("face")).isString();
}

// The number of holes the panel makes, as its describe line gives it.
int holeCount(const CommandState& state) {
  const QString placed = state.choice(QStringLiteral("placement"));
  // Several clicked on one face (mitcad#4777).
  if (placed == QStringLiteral("face")) {
    return 1 + static_cast<int>(morePoints(state).size());
  }
  if (placed != QStringLiteral("positions")) {
    return static_cast<int>(state.items(QStringLiteral("points")).size());
  }
  // A kept placement: its points; one at distances or along a shaft; on
  // every point of its sketch, that sketch's points (mitcad#4873).
  const QJsonObject kept = state.object(kKept);
  const int listed = static_cast<int>(kept.value(QStringLiteral("points")).toArray().size());
  const int everyPoint = str(kept, "type") == QStringLiteral("sketch_points")
                             ? state.object(kKeptHoles).value(QStringLiteral("count")).toInt()
                             : 0;
  return std::max({1, listed, everyPoint});
}

// Whether `item` is the face `held` (Place On's).
bool onHeldFace(const SelectionItem& item, const SelectionItem& held) {
  return item.kind == SelectKind::Face && held.kind == SelectKind::Face && held.name == item.name &&
         held.owner == item.owner && held.occurrence == item.occurrence;
}

// Whether a Ctrl + click on `item` can add no hole to those on the face
// `held` (mitcad#4873): another face, of this body or another, or a point,
// either of which would place one hole elsewhere. A line stays a
// reference to measure from, as without Ctrl.
bool offHolesFace(const SelectionItem& item, const SelectionItem& held) {
  return isPointLike(item) || (item.kind == SelectKind::Face && !onHeldFace(item, held));
}

// Whether `held` is a face of a body (not a plane): only there do Ctrl +
// clicks add holes (onBodyFace).
bool bodyFaceItem(const SelectionItem& held) {
  return held.kind == SelectKind::Face && onBodyFace(QJsonObject{{QStringLiteral("face"), held.reference()}});
}

// What the pointer's marker says there (mitcad#4873).
QString offHolesFaceText() { return QObject::tr("Not here: further holes go on the same face"); }

// How near a click must be to a hole placed to take it out: within the
// hole's radius, or 10 pixels of the view where that is more.
double nearHole(const CommandState& state, const CommandContext& context, const gp_Pnt& click) {
  const double radius = state.value(QStringLiteral("diameter")) / 2.0;
  const double pixel = context.pixelSize(click);
  const double pixels = std::isfinite(pixel) ? 10.0 * pixel : 1.0;
  return std::max(std::isfinite(radius) ? radius : 0.0, pixels);
}

// The key a Ctrl + click is made with, as the platform names it ("Ctrl",
// Cmd's sign on macOS; docs/ui-conventions.md: QKeySequence::NativeText).
QString ctrlKeyText() { return nativeModifierText(Qt::ControlModifier); }

// The component an edited hole belongs to (mitcad#762); a new hole's is
// the active one.
const QString kHoleOwner = QStringLiteral("hole_owner");

// The component a picked object is in when it is another than the hole's
// (mitcad#762): the model reads a hole's faces, bodies and construction
// planes (mitcad#772) only in the hole's own component; empty when it can.
QString foreignComponent(const SelectionItem& object, const CommandState& state, const CommandContext& context) {
  const bool plane = object.kind == SelectKind::Plane;
  // A point or a straight line (mitcad#1329) is in the component where it
  // was picked, as a face is; the origin point and axes are every
  // component's own.
  const bool origin = object.owner == QStringLiteral("origin") || object.owner == QStringLiteral("x") ||
                      object.owner == QStringLiteral("y") || object.owner == QStringLiteral("z");
  const bool point = (isPointLike(object) || isStraightLine(object)) && !origin;
  if (object.kind != SelectKind::Face && object.kind != SelectKind::Body && !plane && !point) {
    return QString();
  }
  // A construction plane's component is its feature's (none for an origin
  // plane, every component's own); a face's, body's or point's, where it
  // was picked.
  const QString at = plane ? planeComponent(object, context) : occurrenceComponent(object.occurrence, context);
  if (at.isEmpty()) {
    return QString();
  }
  QString own = state.object(kHoleOwner).value(QStringLiteral("component")).toString();
  if (own.isEmpty()) {
    try {
      own = componentsOf(context).value(QStringLiteral("active")).toString(QStringLiteral("C0"));
    } catch (const std::exception&) {
      return QString();
    }
  }
  return at == own ? QString() : at;
}

// Why a hole cannot end at the object (mitcad#762); empty when it can.
QString foreignObject(const CommandState& state, const CommandContext& context) {
  const Selection& objects = state.items(QStringLiteral("object"));
  const QString at = objects.isEmpty() ? QString() : foreignComponent(objects.first(), state, context);
  if (at.isEmpty()) {
    return QString();
  }
  return QObject::tr("The object is in %1: a hole ends at a plane, face, body, point or line of its own component.")
      .arg(componentName(at, context));
}

// Where the holes of a sketch's points start (mitcad#6134, the model's
// `start` of `sketch_points`): on the sketch's plane, or on a planar face or
// a plane the points are carried to along the sketch's normal. A row of icon
// buttons, as Extrude's Start (mitcad#4784), with its icons.
const QString kHoleStart = QStringLiteral("start");
const QString kStartObject = QStringLiteral("start_object");
const QString kAtObject = QStringLiteral("object");
const QString kAtSketchPlane = QStringLiteral("sketch_plane");
const Choices kHoleStarts = {{kAtSketchPlane, QStringLiteral("Sketch Plane")},
                             {kAtObject, QStringLiteral("Object")}};
const QHash<QString, QString> kHoleStartIcons = {
    {kAtSketchPlane, QStringLiteral("extrude-start-profile-plane")},
    {kAtObject, QStringLiteral("extrude-start-object")}};

bool startsAtObject(const CommandState& state) {
  return state.choice(QStringLiteral("placement")) == QStringLiteral("sketch") &&
         state.choice(kHoleStart) == kAtObject;
}

// The body of the face the holes start on; empty at a plane, or with no
// Start Object.
QString startBody(const CommandState& state) {
  if (!startsAtObject(state)) {
    return QString();
  }
  const Selection& object = state.items(kStartObject);
  return !object.isEmpty() && object.first().kind == SelectKind::Face ? object.first().owner : QString();
}

// The body Objects to Cut took from the Start Object, `{"body": uid}`.
const QString kStartBody = QStringLiteral("start_object_body");

// The face the holes start on says which body they go into: Objects to Cut
// takes its body, and lets it go with the face. Bodies the user picked there
// stay, and so does a list the user emptied, until another face is picked.
void followStartBody(CommandState& state, const CommandContext&) {
  const QString before = state.object(kStartBody).value(QStringLiteral("body")).toString();
  const QString body = startBody(state);
  if (body == before) {
    return;
  }
  const Selection objects = state.items(QStringLiteral("objects"));
  if (objects.isEmpty() || (objects.size() == 1 && objects.first().owner == before)) {
    state.setItems(QStringLiteral("objects"), body.isEmpty() ? Selection() : bodiesOf(QJsonArray{body}));
    qDebug().noquote() << QStringLiteral("Hole Start Object: Objects to Cut %1")
                              .arg(body.isEmpty() ? QStringLiteral("cleared") : body);
  }
  state.setObject(kStartBody, body.isEmpty() ? QJsonObject() : QJsonObject{{QStringLiteral("body"), body}});
}

std::function<bool(const CommandState&)> choiceIs(const QString& id, const QString& value) {
  return [id, value](const CommandState& state) { return state.choice(id) == value; };
}

// A cylindrical face's diameter and whether it is a bore (its normal points
// to the axis).
std::optional<std::pair<double, bool>> cylinderOf(const SelectionItem& item, const CommandContext& context) {
  const TopoDS_Shape shape = context.itemShape(item);
  TopExp_Explorer faces(shape, TopAbs_FACE);
  if (!faces.More()) {
    return std::nullopt;
  }
  const TopoDS_Face face = TopoDS::Face(faces.Current());
  const BRepAdaptor_Surface surface(face);
  if (surface.GetType() != GeomAbs_Cylinder) {
    return std::nullopt;
  }
  const gp_Cylinder cylinder = surface.Cylinder();
  const double u = (surface.FirstUParameter() + surface.LastUParameter()) / 2.0;
  const double v = (surface.FirstVParameter() + surface.LastVParameter()) / 2.0;
  gp_Pnt point;
  gp_Vec normal;
  BRepGProp_Face(face).Normal(u, v, point, normal);
  const gp_Ax1 axis = cylinder.Axis();
  const gp_Vec out(axis.Location(), point);
  const gp_Vec radial = out - gp_Vec(axis.Direction()) * out.Dot(gp_Vec(axis.Direction()));
  return std::make_pair(2.0 * cylinder.Radius(), normal.Dot(radial) < 0.0);
}

// The thread size table of the model (`thread_sizes`), read once: the
// standards in the model's order (ISO metric first), each with its sizes
// and their designations (the coarse pitch first) and its classes.
struct ThreadStandard {
  QString id;
  QString title;
  QVector<QPair<QString, QStringList>> sizes;
  // A taper pipe thread's tap drill by size (mitcad#733).
  QHash<QString, double> tapDrills;
  // The major diameter by size (mitcad#903: a tapped hole's countersink).
  QHash<QString, double> majors;
  // The sizes without a coarse pitch (mitcad#7866: M65x2 and its like).
  QSet<QString> withoutCoarse;
  QStringList external;
  QStringList internal;
  QString defaultExternal;
  QString defaultInternal;
  // For holes only (mitcad#6297: ISO 7-1's parallel pipe threads, Rp).
  bool internalOnly = false;
  // The designations that name their side, true for a hole's (mitcad#6306:
  // ISO 7-1's taper pipe threads, `R 1/4` on a shaft, `Rc 1/4` in a hole).
  QHash<QString, bool> designationInside;
  // Custom's bases (mitcad#4503): the standards a custom thread may be
  // based on (id, title), ISO metric first, and what a suggested
  // designation starts with on each that suggests one (`M`, `Tr`).
  QVector<QPair<QString, QString>> bases;
  QHash<QString, QString> designationPrefixes;
};

const QVector<ThreadStandard>& threadTable(const CommandContext& context) {
  static QVector<ThreadStandard> table;
  if (!table.isEmpty()) {
    return table;
  }
  QJsonObject answer;
  try {
    answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("thread_sizes")}});
  } catch (const std::exception&) {
    return table;
  }
  const auto strings = [](const QJsonValue& value) { return value.toVariant().toStringList(); };
  for (const QJsonValue& value : answer.value(QStringLiteral("standards")).toArray()) {
    const QJsonObject standard = value.toObject();
    ThreadStandard entry;
    entry.id = str(standard, "standard");
    entry.title = str(standard, "title");
    for (const QJsonValue& size : standard.value(QStringLiteral("sizes")).toArray()) {
      const QJsonObject sized = size.toObject();
      entry.sizes.append({str(sized, "size"), strings(sized.value(QStringLiteral("designations")))});
      // (One in both lists goes on either side.)
      const QStringList outside = strings(sized.value(QStringLiteral("designations_external")));
      const QStringList inside = strings(sized.value(QStringLiteral("designations_internal")));
      for (const QString& designation : outside + inside) {
        if (outside.contains(designation) != inside.contains(designation)) {
          entry.designationInside.insert(designation, inside.contains(designation));
        }
      }
      if (sized.contains(QStringLiteral("tap_drill"))) {
        entry.tapDrills.insert(str(sized, "size"), sized.value(QStringLiteral("tap_drill")).toDouble());
      }
      if (sized.contains(QStringLiteral("major_diameter"))) {
        entry.majors.insert(str(sized, "size"), sized.value(QStringLiteral("major_diameter")).toDouble());
      }
      if (sized.value(QStringLiteral("pitch_required")).toBool()) {
        entry.withoutCoarse.insert(str(sized, "size"));
      }
    }
    entry.external = strings(standard.value(QStringLiteral("classes_external")));
    entry.internal = strings(standard.value(QStringLiteral("classes_internal")));
    entry.defaultExternal = str(standard, "default_class_external");
    entry.defaultInternal = str(standard, "default_class_internal");
    entry.internalOnly = standard.value(QStringLiteral("internal_only")).toBool();
    for (const QJsonValue& basis : standard.value(QStringLiteral("bases")).toArray()) {
      const QJsonObject based = basis.toObject();
      entry.bases.append({str(based, "basis"), str(based, "title")});
      if (based.value(QStringLiteral("designation_prefix")).isString()) {
        entry.designationPrefixes.insert(str(based, "basis"), str(based, "designation_prefix"));
      }
    }
    table.append(entry);
  }
  return table;
}

const ThreadStandard* standardOf(const CommandContext& context, const QString& id) {
  for (const ThreadStandard& standard : threadTable(context)) {
    if (standard.id == id) {
      return &standard;
    }
  }
  return nullptr;
}

QVector<QPair<QString, QString>> labelled(const QStringList& values) {
  QVector<QPair<QString, QString>> options;
  for (const QString& value : values) {
    options.append({value, value});
  }
  return options;
}

// Thread sizes of one's own (mitcad#4520): the sizes of My library and This
// project the `thread_sizes` query offers with `library` (neither shadowed
// nor conflicting), read again each time a panel starts. The Thread and
// Hole panels offer them under the standard of their basis without Custom:
// Size gets the further major diameters they need, Designation lists them
// after the built-in designations, each marked with its place (and its list
// when the designation is shown twice). Their choice value is
// `library:<library>:<id>`; the definition then names the size
// (`custom.library_size`) and the model stores it as a named custom thread
// with its origin.
struct LibraryThread {
  QString key;
  QString library;
  QString list;
  QString id;
  QString basis;
  QString designation;
  double major = 0.0;
  double pitch = 0.0;
  QJsonObject majorStored;
  QJsonObject pitchStored;
};

struct LibraryThreads {
  QVector<LibraryThread> sizes;
  // The project's folder, for This project's sizes.
  QString project;
};

LibraryThreads& libraryThreads() {
  static LibraryThreads library;
  return library;
}

const QString kLibraryPrefix = QStringLiteral("library:");

QString projectOf(const CommandContext& context) {
  const auto* host = dynamic_cast<const DocumentHost*>(&context);
  return host != nullptr ? host->projectFolder() : QString();
}

// Reads the library sizes again (a panel's start).
void readLibraryThreads(const CommandContext& context) {
  LibraryThreads& library = libraryThreads();
  library = LibraryThreads();
  library.project = projectOf(context);
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("thread_sizes")}, {QStringLiteral("library"), true}};
  if (!library.project.isEmpty()) {
    request.insert(QStringLiteral("project"), library.project);
  }
  QJsonObject answer;
  try {
    answer = context.queryObject(request);
  } catch (const std::exception&) {
    return;
  }
  const QJsonObject offered = answer.value(QStringLiteral("library")).toObject();
  for (const QJsonValue& value : offered.value(QStringLiteral("sizes")).toArray()) {
    const QJsonObject size = value.toObject();
    if (!size.value(QStringLiteral("choosable")).toBool()) {
      continue;
    }
    LibraryThread entry;
    entry.library = str(size, "library");
    entry.list = str(size, "list");
    entry.id = str(size, "id");
    entry.key = kLibraryPrefix + entry.library + QLatin1Char(':') + entry.id;
    entry.basis = str(size, "basis");
    entry.designation = str(size, "designation");
    entry.major = size.value(QStringLiteral("major_diameter")).toDouble();
    entry.pitch = size.value(QStringLiteral("pitch_mm")).toDouble();
    entry.majorStored = size.value(QStringLiteral("major")).toObject();
    entry.pitchStored = size.value(QStringLiteral("pitch")).toObject();
    library.sizes.append(entry);
  }
}

// The Hole and Thread panels read the library sizes again as they start,
// new (`init`) or editing (`load`), so a size saved with Save as Size… or
// changed in the Thread Library window is offered at the next start
// (mitcad#4647; the definitions are built once). A hover text loads the
// feature without reading the folders (`hoverLoad`).
void offerCurrentLibrarySizes(CommandDef& def) {
  const auto init = def.init;
  def.init = [init](CommandState& state, const CommandContext& model) {
    readLibraryThreads(model);
    if (init) {
      init(state, model);
    }
  };
  const auto load = def.load;
  if (!load) {
    return;
  }
  def.hoverLoad = load;
  def.load = [load](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    readLibraryThreads(model);
    load(feature, state, model);
  };
}

// The library size a Designation choice names, if it names one.
const LibraryThread* libraryThreadOf(const QString& choice) {
  if (!choice.startsWith(kLibraryPrefix)) {
    return nullptr;
  }
  for (const LibraryThread& size : libraryThreads().sizes) {
    if (size.key == choice) {
      return &size;
    }
  }
  return nullptr;
}

bool sameMajor(double a, double b) { return std::abs(a - b) <= 1e-6; }

// The Size of a major diameter that no built-in size has.
QString librarySizeKey(double major) { return QStringLiteral("library-major:%1").arg(major, 0, 'f', 6); }

bool inchBasis(const QString& basis) {
  return basis == QStringLiteral("unified") || basis == QStringLiteral("whitworth");
}

// The label of such a Size: inches on the Unified and Whitworth bases.
QString librarySizeLabel(const LibraryThread& size) {
  if (inchBasis(size.basis)) {
    const double inches = size.majorStored.contains(QStringLiteral("in"))
                              ? size.majorStored.value(QStringLiteral("in")).toDouble()
                              : size.major / 25.4;
    return QObject::tr("%1 in").arg(QString::number(inches, 'g', 8));
  }
  return QObject::tr("%1 mm").arg(QString::number(size.major, 'g', 8));
}

QString placeTitle(const QString& library) {
  return library == QStringLiteral("project") ? QObject::tr("This project") : QObject::tr("My library");
}

// The library sizes of a standard (their basis) at a Size: those of its
// built-in major diameter, or of a further one.
QVector<const LibraryThread*> librarySizesAt(const QString& standard, const QString& size, double builtInMajor) {
  QVector<const LibraryThread*> found;
  for (const LibraryThread& entry : libraryThreads().sizes) {
    if (entry.basis != standard) {
      continue;
    }
    if (std::isfinite(builtInMajor) ? sameMajor(entry.major, builtInMajor) : size == librarySizeKey(entry.major)) {
      found.append(&entry);
    }
  }
  return found;
}

// The text a description shows for a Designation choice: a library size's
// designation, else the choice.
QString designationText(const QString& choice) {
  const LibraryThread* size = libraryThreadOf(choice);
  return size != nullptr ? size->designation : choice;
}

// The size whose designations hold `designation` (a coarse "M10" is the
// size "10"), with the designation as the table writes it.
std::optional<std::pair<QString, QString>> sizeOfDesignation(const ThreadStandard& standard,
                                                             const QString& designation) {
  for (const auto& [size, designations] : standard.sizes) {
    if (designations.contains(designation)) {
      return std::make_pair(size, designation);
    }
  }
  for (const auto& [size, designations] : standard.sizes) {
    if (!designations.isEmpty() && designation.compare(QStringLiteral("M") + size, Qt::CaseInsensitive) == 0) {
      return std::make_pair(size, designations.first());
    }
  }
  return std::nullopt;
}

// A taper pipe thread tapered 1:16 (mitcad#733): the check, shown for the
// NPT and ISO 7-1 standards; on for new threads. Threads and holes saved
// before have it off (their taper pipe threads are straight).
const QString kTaperThread = QStringLiteral("taper_thread");

bool taperStandard(const CommandState& state) {
  const QString standard = state.choice(QStringLiteral("standard"));
  return standard == QStringLiteral("npt") || standard == QStringLiteral("iso_taper");
}

// Whether the thread is a taper pipe thread that tapers.
bool tapers(const CommandState& state) { return taperStandard(state) && state.checked(kTaperThread); }

// A custom thread (mitcad#893): Thread Type Custom (the `thread_sizes`
// query's last standard, without sizes or classes) takes a major diameter
// and a pitch of its own, expressions, instead of a size of the table, and
// a modelled one a number of starts (kCustom, kThreadMajor and
// customThread: HoleSizes.hpp).
const QString kThreadPitch = QStringLiteral("thread_pitch");
const QString kStarts = QStringLiteral("starts");

// A custom thread's basis, designation and class (mitcad#4503): Based On
// (the standards the `thread_sizes` query's custom entry lists, ISO metric
// by default) gives the profile; Designation is a name of its own (empty:
// its numerical one, `10x0.5`), which Suggest fills in once from the
// values (Use Suggested Designation); Class is one of the basis's of the
// faces' side, or none. The designation and the class are labels only.
const QString kThreadBasis = QStringLiteral("thread_basis");
const QString kCustomDesignation = QStringLiteral("custom_designation");
const QString kCustomClass = QStringLiteral("custom_class");
const QString kIsoBasis = QStringLiteral("iso_metric");
// A library size's origin as the feature was loaded with it (mitcad#4520),
// a hidden text, and the note that shows it.
const QString kThreadOrigin = QStringLiteral("thread_origin");
const QString kThreadLibraryNote = QStringLiteral("thread_library_note");

// A custom thread's size in a definition: `{"major", "pitch"}`, with its
// basis when it is not ISO metric and its designation when it has one.
QJsonObject customSize(const CommandState& state) {
  QJsonObject size{{QStringLiteral("major"), state.expression(kThreadMajor)},
                   {QStringLiteral("pitch"), state.expression(kThreadPitch)}};
  const QString basis = state.choice(kThreadBasis);
  if (!basis.isEmpty() && basis != kIsoBasis) {
    size.insert(QStringLiteral("basis"), basis);
  }
  const QString designation = state.text(kCustomDesignation).trimmed();
  if (!designation.isEmpty()) {
    size.insert(QStringLiteral("designation"), designation);
  }
  return size;
}

// A custom thread's class in its definition's `thread`, when it has one.
void insertCustomClass(const CommandState& state, QJsonObject& thread) {
  const QString threadClass = state.choice(kCustomClass);
  if (!threadClass.isEmpty()) {
    thread.insert(QStringLiteral("class"), threadClass);
  }
}

// Fills a custom thread's inputs from its size (`custom`) and starts.
void loadCustomSize(const QJsonObject& custom, const QJsonValue& starts, const QJsonObject& feature,
                    CommandState& state, const CommandContext& context) {
  loadValue(state, kThreadMajor, custom.value(QStringLiteral("major")), feature, context);
  loadValue(state, kThreadPitch, custom.value(QStringLiteral("pitch")), feature, context);
  loadCount(state, kStarts, starts, feature, context);
  state.setChoice(kThreadBasis, custom.value(QStringLiteral("basis")).toString(kIsoBasis));
  state.setText(kCustomDesignation, str(custom, "designation"));
  // A library size's origin and the values saved with it (mitcad#4520):
  // shown with the thread, and what a change detaches it from.
  QString origin;
  if (custom.value(QStringLiteral("origin")).isObject()) {
    QJsonObject saved = custom.value(QStringLiteral("origin")).toObject();
    saved.insert(QStringLiteral("saved_basis"), state.choice(kThreadBasis));
    saved.insert(QStringLiteral("saved_designation"), state.text(kCustomDesignation).trimmed());
    // The saved values as numbers (mitcad#4647): the fields are evaluated
    // only after the load, so their values are not read here.
    const QString uid = str(feature, "uid");
    const double major = evaluatedSlot(custom.value(QStringLiteral("major")), uid, QStringLiteral("length"), context);
    const double pitch = evaluatedSlot(custom.value(QStringLiteral("pitch")), uid, QStringLiteral("length"), context);
    if (std::isfinite(major)) {
      saved.insert(QStringLiteral("saved_major"), major);
    }
    if (std::isfinite(pitch)) {
      saved.insert(QStringLiteral("saved_pitch"), pitch);
    }
    origin = QString::fromUtf8(QJsonDocument(saved).toJson(QJsonDocument::Compact));
  }
  state.setText(kThreadOrigin, origin);
}

// A library size chosen in Designation (mitcad#4520) as a definition's
// custom size: `{"library_size": {"library", "id", "project"}}`; empty for
// a built-in designation.
QJsonObject librarySizeChoice(const CommandState& state) {
  const LibraryThread* size = libraryThreadOf(state.choice(QStringLiteral("designation")));
  if (size == nullptr) {
    return QJsonObject();
  }
  QJsonObject choice{{QStringLiteral("library"), size->library}, {QStringLiteral("id"), size->id}};
  if (!libraryThreads().project.isEmpty()) {
    choice.insert(QStringLiteral("project"), libraryThreads().project);
  }
  return {{QStringLiteral("library_size"), choice}};
}

// The origin a custom thread was loaded with (mitcad#4520); empty without.
QJsonObject threadOrigin(const CommandState& state) {
  const QString text = state.text(kThreadOrigin);
  return text.isEmpty() ? QJsonObject() : QJsonDocument::fromJson(text.toUtf8()).object();
}

// Whether committing the panel's values would detach the thread from its
// library size: another basis, designation, major diameter or pitch (the
// same values in other units do not).
bool detachesFromLibrary(const CommandState& state) {
  const QJsonObject origin = threadOrigin(state);
  if (origin.isEmpty() || !customThread(state)) {
    return false;
  }
  // A value not evaluated (yet, or a saved one that did not evaluate) is
  // compared with nothing (mitcad#4647).
  const auto differs = [](double now, const QJsonValue& saved) {
    if (!std::isfinite(now) || !saved.isDouble()) {
      return false;
    }
    const double was = saved.toDouble();
    return !(std::abs(now - was) <= 1e-9 * std::max({1.0, std::abs(now), std::abs(was)}));
  };
  return state.choice(kThreadBasis) != origin.value(QStringLiteral("saved_basis")).toString() ||
         state.text(kCustomDesignation).trimmed() != origin.value(QStringLiteral("saved_designation")).toString() ||
         differs(state.value(kThreadMajor), origin.value(QStringLiteral("saved_major"))) ||
         differs(state.value(kThreadPitch), origin.value(QStringLiteral("saved_pitch")));
}

// The note under a custom thread (mitcad#4520): where its size came from
// and whether a change detaches it; Save as Size… keeps the values as a
// library size.
InputNote libraryNote(const CommandState& state) {
  InputNote note;
  const QJsonObject origin = threadOrigin(state);
  if (!origin.isEmpty()) {
    note.text = QObject::tr("From the thread library of %1, version %2.")
                    .arg(placeTitle(origin.value(QStringLiteral("library")).toString()))
                    .arg(origin.value(QStringLiteral("version")).toInt());
    if (detachesFromLibrary(state)) {
      note.text += QLatin1Char(' ') + QObject::tr("These values detach the thread from the library size; Undo "
                                                  "takes it back.");
    }
  }
  note.actions = {QObject::tr("Save as Size…")};
  return note;
}

QString suggestedDesignation(const CommandState& state, const CommandContext& context);

// Save as Size… (mitcad#4520, item 9): the custom thread's evaluated major
// diameter and pitch, its basis and designation as a size of a library and
// list; asks for a designation first when it has none. The feature does
// not change.
void saveAsLibrarySize(const CommandState& state, const CommandContext& context) {
  auto* host = const_cast<DocumentHost*>(dynamic_cast<const DocumentHost*>(&context));
  const double major = state.value(kThreadMajor);
  const double pitch = state.value(kThreadPitch);
  if (host == nullptr || !std::isfinite(major) || !std::isfinite(pitch)) {
    return;
  }
  QWidget* parent = QApplication::activeWindow();
  bool ok = false;
  QString designation = state.text(kCustomDesignation).trimmed();
  if (designation.isEmpty()) {
    designation = QInputDialog::getText(parent, QObject::tr("Save as Size"),
                                        QObject::tr("A library size needs a designation"), QLineEdit::Normal,
                                        suggestedDesignation(state, context), &ok)
                      .trimmed();
    if (!ok || designation.isEmpty()) {
      return;
    }
  }
  const QString project = projectOf(context);
  QStringList places{QObject::tr("My library")};
  if (!project.isEmpty()) {
    places << QObject::tr("This project");
  }
  const QString place =
      QInputDialog::getItem(parent, QObject::tr("Save as Size"), QObject::tr("Save into"), places, 0, false, &ok);
  if (!ok) {
    return;
  }
  const QString list = QInputDialog::getText(parent, QObject::tr("Save as Size"), QObject::tr("Into the list"),
                                             QLineEdit::Normal, QObject::tr("My Threads"), &ok)
                           .trimmed();
  if (!ok || list.isEmpty()) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("thread_library.save_size")},
                      {QStringLiteral("library"), places.indexOf(place) == 1 ? QStringLiteral("project")
                                                                               : QStringLiteral("user")},
                      {QStringLiteral("list"), list},
                      {QStringLiteral("designation"), designation},
                      {QStringLiteral("basis"), state.choice(kThreadBasis).isEmpty() ? kIsoBasis : state.choice(kThreadBasis)},
                      {QStringLiteral("major"), major},
                      {QStringLiteral("pitch"), pitch}};
  if (!project.isEmpty()) {
    command.insert(QStringLiteral("project"), project);
  }
  const bool done = host->runModelCommand(command);
  // What a UI test reads (mitcad#4647).
  qDebug().noquote() << QStringLiteral("Thread saved as a library size: %1 in %2, list %3: %4")
                            .arg(designation, command.value(QStringLiteral("library")).toString(), list,
                                 done ? QStringLiteral("done") : QStringLiteral("refused"));
}

// The standard a custom thread is based on (its classes); none while not
// known.
const ThreadStandard* basisOf(const CommandContext& context, const CommandState& state) {
  return standardOf(context, state.choice(kThreadBasis));
}

// Use Suggested Designation (mitcad#4503): the basis's prefix and the
// values in millimetres with up to four decimals, as the model writes them
// (ThreadBasis::suggested_designation: `M10x0.5`, `Tr12x3`); empty on a
// basis that suggests none or while a value is not known.
QString suggestedDesignation(const CommandState& state, const CommandContext& context) {
  const ThreadStandard* custom = standardOf(context, kCustom);
  const QString basis = state.choice(kThreadBasis);
  const double major = state.value(kThreadMajor);
  const double pitch = state.value(kThreadPitch);
  if (custom == nullptr || !custom->designationPrefixes.contains(basis) || !std::isfinite(major) ||
      !std::isfinite(pitch) || major <= 0.0 || pitch <= 0.0) {
    return QString();
  }
  const auto millimetres = [](double value) {
    return QString::number(std::round(value * 10000.0) / 10000.0, 'g', 12);
  };
  return QStringLiteral("%1%2x%3")
      .arg(custom->designationPrefixes.value(basis), millimetres(major), millimetres(pitch));
}

// The size a description names: a designation and its class, or a custom
// thread's diameter and pitch with its designation, class and starts.
QString sizeText(const CommandState& state) {
  if (!customThread(state)) {
    return QStringLiteral("%1 %2").arg(designationText(state.choice(QStringLiteral("designation"))),
                                       state.choice(QStringLiteral("class")));
  }
  QString text = QStringLiteral("custom %1x%2").arg(number(state.value(kThreadMajor)), number(state.value(kThreadPitch)));
  const QString designation = state.text(kCustomDesignation).trimmed();
  if (!designation.isEmpty()) {
    text += QStringLiteral(" (%1)").arg(designation);
  }
  if (!state.choice(kCustomClass).isEmpty()) {
    text += QStringLiteral(" %1").arg(state.choice(kCustomClass));
  }
  if (state.checked(QStringLiteral("modeled")) && state.value(kStarts) > 1.0) {
    text += QStringLiteral(", %1 starts").arg(number(state.value(kStarts)));
  }
  return text;
}

// A modelled custom thread's Starts, shown while `shown` holds.
InputDef startsInput(const std::function<bool(const CommandState&)>& shown) {
  return valueInput(kStarts, QObject::tr("Starts"), ValueKind::Unitless, QStringLiteral("1"))
      .withTooltip(QObject::tr("The number of starts: grooves evenly spaced round the axis, the lead that many pitches"))
      .withVisible([shown](const CommandState& s) {
        return (!shown || shown(s)) && customThread(s) && s.checked(QStringLiteral("modeled"));
      });
}

InputDef taperInput(const std::function<bool(const CommandState&)>& shown) {
  return checkInput(kTaperThread, QObject::tr("Tapered"), true)
      .withTooltip(QObject::tr("Taper the thread 1:16 on the diameter; a cosmetic one tapers the bore or the shaft too"))
      .withVisible([shown](const CommandState& s) { return taperStandard(s) && (!shown || shown(s)); });
}

// A tapped hole's Diameter at its taper pipe thread's tap drill (the
// `thread_sizes` query's, mitcad#733), when it tapers.
void startTapDrill(CommandState& state, const CommandContext& model) {
  if (state.choice(QStringLiteral("tap")) != QStringLiteral("tapped") || !tapers(state)) {
    return;
  }
  const ThreadStandard* standard = standardOf(model, state.choice(QStringLiteral("standard")));
  if (standard == nullptr || !standard->tapDrills.contains(state.choice(QStringLiteral("size")))) {
    return;
  }
  const double drill = standard->tapDrills.value(state.choice(QStringLiteral("size")));
  state.setText(QStringLiteral("diameter"), lengthText(std::round(drill * 1000.0) / 1000.0, model));
  state.setValue(QStringLiteral("diameter"), std::numeric_limits<double>::quiet_NaN());
  qDebug().noquote() << QStringLiteral("Hole tap drill: %1 mm").arg(number(std::round(drill * 1000.0) / 1000.0));
}

// The side of the faces a thread goes on (mitcad#691), kept in the state
// beside the inputs: `internal` (hole walls), `external` (shafts), empty
// while no face is picked or the faces are of both sides.
const QString kSide = QStringLiteral("faces_side");
const QString kInternal = QStringLiteral("internal");
const QString kExternal = QStringLiteral("external");

// The side of the cylindrical faces: one side for all, else empty.
QString sideOf(const Selection& faces, const CommandContext& model) {
  QString side;
  for (const SelectionItem& item : faces) {
    const auto cylinder = cylinderOf(item, model);
    if (!cylinder) {
      continue;
    }
    const QString own = cylinder->second ? kInternal : kExternal;
    if (!side.isEmpty() && side != own) {
      return QString();
    }
    side = own;
  }
  return side;
}

// The classes a custom thread may have on the faces' side (`internalOnly`:
// a tapped hole's), both sides' while the side is not known (mitcad#4503).
QStringList customClasses(const CommandContext& context, const CommandState& state, bool internalOnly) {
  const ThreadStandard* basis = basisOf(context, state);
  if (basis == nullptr) {
    return {};
  }
  const QString side = internalOnly ? kInternal : state.choice(kSide);
  return side == kInternal ? basis->internal : side == kExternal ? basis->external : basis->external + basis->internal;
}

// Keeps a custom thread's class one of its basis's on the faces' side:
// none otherwise (a custom thread need not have a class).
void keepCustomClassOnSide(CommandState& state, const CommandContext& context, bool internalOnly) {
  const QString current = state.choice(kCustomClass);
  if (!current.isEmpty() && !customClasses(context, state, internalOnly).contains(current)) {
    state.setChoice(kCustomClass, QString());
  }
}

// A custom thread's Class without one (mitcad#4503).
[[maybe_unused]] constexpr const char* kCustomClassChoiceLabels[] = {QT_TRANSLATE_NOOP("Choice", "None")};

// A hole's Hole Type options, also named by its hover text (mitcad#1235).
// Static keys use literals so the table is independent of the
// initialization order of the command constants in HoleSizes.cpp.
const QVector<QPair<QString, QString>> kHoleTypes{{QStringLiteral("simple"), QStringLiteral("Simple")},
                                                  {QStringLiteral("counterbore"), QStringLiteral("Counterbore")},
                                                  {QStringLiteral("countersink"), QStringLiteral("Countersink")},
                                                  {QStringLiteral("counterdrill"), QStringLiteral("Counterdrill")},
                                                  {QStringLiteral("nut_pocket"), QStringLiteral("Nut Pocket")}};

[[maybe_unused]] constexpr const char* kNutPocketChoiceLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "Nut Pocket"), QT_TRANSLATE_NOOP("Choice", "Hex Nut (ISO 4032)"),
    QT_TRANSLATE_NOOP("Choice", "Thin Nut (ISO 4035)"), QT_TRANSLATE_NOOP("Choice", "At Start"),
    QT_TRANSLATE_NOOP("Choice", "Inside"), QT_TRANSLATE_NOOP("Choice", "Up to Face")};

const QString kPocketPosition = QStringLiteral("pocket_position");
const QString kPocketOffset = QStringLiteral("pocket_offset");
const QString kPocketSlot = QStringLiteral("pocket_slot");
const QString kPocketSlotMode = QStringLiteral("pocket_slot_mode");
const QString kPocketAngle = QStringLiteral("pocket_angle");
const QString kPocketSlotDistance = QStringLiteral("pocket_slot_distance");
const QString kPocketObjectSuffix = QStringLiteral("_slot");
const QString kPocketObject = QStringLiteral("object") + kPocketObjectSuffix;
const QString kPocketLegacy = QStringLiteral("pocket_legacy_size");

bool existingNutPocket(const CommandState& state) {
  return nutPocket(state) && !state.object(kPocketSeat).isEmpty();
}

Choices pocketScrewSizes(const CommandState& state, const CommandContext& model) {
  Choices choices;
  const bool thin = state.choice(kPocketNut) == QStringLiteral("thin");
  for (const HoleSize& size : holeSizeTable(model).sizes) {
    const double nominal = size.size.mid(1).toDouble();
    if (size.family == kMetric && nominal >= 3.0 && nominal <= 12.0 && (thin ? size.thinNut : size.nut)) {
      choices.append({size.size, size.size});
    }
  }
  return choices;
}

void fillPocketSize(CommandState& state, const CommandContext& model) {
  const Choices sizes = pocketScrewSizes(state, model);
  const QString current = state.choice(kScrewSize);
  if (std::none_of(sizes.cbegin(), sizes.cend(), [&current](const auto& size) { return size.first == current; })) {
    state.setChoice(kScrewSize, holeSizeTable(model).defaultSize);
  }
  fillSized(state, model);
}

void chooseHoleSize(CommandState& state, const CommandContext& model) {
  if (nutPocket(state)) {
    state.setChecked(kPocketLegacy, false);
  }
  fillSized(state, model);
}

void updatePocketSeat(CommandState& state, const CommandContext& model) {
  if (!nutPocket(state)) {
    state.setObject(kPocketSeat, {});
    return;
  }
  QJsonObject seat;
  const Selection& placement = state.items(QStringLiteral("at"));
  if (state.choice(QStringLiteral("placement")) == QStringLiteral("face") && !placement.isEmpty() &&
      placement.first().kind == SelectKind::Edge && isCircular(placement.first())) {
    const TopoDS_Shape shape = model.itemShape(placement.first());
    if (!shape.IsNull() && shape.ShapeType() == TopAbs_EDGE) {
      const BRepAdaptor_Curve curve(TopoDS::Edge(shape));
      if (curve.GetType() == GeomAbs_Circle) {
        seat.insert(QStringLiteral("diameter"), 2.0 * curve.Circle().Radius());
      }
    }
  }
  state.setObject(kPocketSeat, seat);
  fillPocketSize(state, model);
}

QVector<InputDef> nutPocketInputs() {
  const auto inside = [](const CommandState& state) {
    return nutPocket(state) && state.choice(kPocketPosition) == QStringLiteral("inside");
  };
  const auto hasSlot = [](const CommandState& state) { return nutPocket(state) && state.checked(kPocketSlot); };
  const auto toFace = [hasSlot](const CommandState& state) {
    return hasSlot(state) && state.choice(kPocketSlotMode) == QStringLiteral("face");
  };
  const auto byAngle = [hasSlot](const CommandState& state) {
    return hasSlot(state) && state.choice(kPocketSlotMode) == QStringLiteral("angle");
  };
  return {
      valueInput(kPocketClearance, QObject::tr("Nut Clearance"), ValueKind::Length, QStringLiteral("0.3 mm"))
          .withSameLengthDefault().withStepMinimum(0.0).withOnChange(chooseHoleSize)
          .withTooltip(QObject::tr("Added to the nut's width across flats and to its height for the pocket"))
          .withVisible(nutPocket),
      sizedValueInput(kPocketWidth, QObject::tr("Width Across Flats"), ValueKind::Length, QStringLiteral("10.3 mm"))
          .withStepMinimum(0.0, true).withVisible(nutPocket),
      sizedValueInput(kPocketDepth, QObject::tr("Pocket Depth"), ValueKind::Length, QStringLiteral("5.3 mm"))
          .withStepMinimum(0.0, true).withVisible(nutPocket),
      choiceInput(kPocketPosition, QObject::tr("Pocket"),
                  {{QStringLiteral("start"), QStringLiteral("At Start")},
                   {QStringLiteral("inside"), QStringLiteral("Inside")}}, QStringLiteral("start"))
          .withTooltip(QObject::tr("At Start: the pocket opens on the entry face. Inside: moved in by Pocket Offset"))
          .withVisible(nutPocket),
      valueInput(kPocketOffset, QObject::tr("Pocket Offset"), ValueKind::Length, QStringLiteral("5 mm"))
          .withSameLengthDefault().withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far the pocket's top lies below the hole's start"))
          .withVisible(inside),
      checkInput(kPocketSlot, QObject::tr("Insertion Slot"), false)
          .withTooltip(QObject::tr("A slot as wide as the pocket, run out sideways to slide the nut in"))
          .withVisible(nutPocket),
      choiceInput(kPocketSlotMode, QObject::tr("Slot Direction"),
                  {{QStringLiteral("angle"), QStringLiteral("Angle")},
                   {QStringLiteral("face"), QStringLiteral("Up to Face")}}, QStringLiteral("angle"))
          .withTooltip(QObject::tr("Angle: the slot runs out by Slot Distance. Up to Face: it reaches the Exit Face"))
          .withVisible(hasSlot),
      valueInput(kPocketAngle, QObject::tr("Pocket Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("The hexagon turned about the hole's axis; a slot leaves along its first flat"))
          .withVisible([toFace](const CommandState& state) { return nutPocket(state) && !toFace(state); }),
      valueInput(kPocketSlotDistance, QObject::tr("Slot Distance"), ValueKind::Length, QStringLiteral("15 mm"))
          .withSameLengthDefault().withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far from the hole's axis the slot runs out, usually out of the body"))
          .withVisible(byAngle),
      selectionInput(kPocketObject, QObject::tr("Exit Face"), SelectKind::Face | SelectKind::Plane, 1, 1)
          .withPlanesByDepth().withPlaces().withoutMeshes()
          .withTooltip(QObject::tr("The face or plane the insertion slot runs out to, from each hole"))
          .withVisible(toFace),
  };
}

// A thread's key value for the hover text (mitcad#1235): its designation
// and class as the Thread panel shows them (`M76x2 6H`, a trapezoidal or a
// multi-start thread's own designation), or a custom thread's major
// diameter and pitch (`Custom Ø76 mm × 2 mm`, with its starts), then its side
// and whether it is modelled: `M76x2 6H, internal, modelled`. The side is
// the class's (6H internal, 6g external), else `side` (the faces' side).
QString threadKey(const CommandState& state, const CommandContext& context, const QString& side) {
  const bool custom = customThread(state);
  QStringList parts;
  QString thread;
  if (custom) {
    // The loaded texts (a loaded definition has no evaluated values), in
    // the document's units: `Custom Ø76 mm × 2 mm`; a designation instead
    // when it has one, then its class (mitcad#4503): `M10x0.5 6H`.
    const QString designation = state.text(kCustomDesignation).trimmed();
    thread = !designation.isEmpty() ? designation
                                    : QObject::tr("Custom %1%2 × %3")
                                          .arg(QChar(0x00D8))
                                          .arg(state.text(kThreadMajor).trimmed(), state.text(kThreadPitch).trimmed());
    if (!state.choice(kCustomClass).isEmpty()) {
      thread += QStringLiteral(" %1").arg(state.choice(kCustomClass));
    }
    const QString starts = state.text(kStarts).trimmed();
    if (state.checked(QStringLiteral("modeled")) && !starts.isEmpty() && starts != QStringLiteral("1")) {
      thread += QObject::tr(" (%1 starts)").arg(starts);
    }
  } else {
    thread = QStringLiteral("%1 %2")
                 .arg(designationText(state.choice(QStringLiteral("designation"))), state.choice(QStringLiteral("class")))
                 .trimmed();
  }
  if (thread.isEmpty()) {
    return QString();
  }
  parts << thread;
  QString own = side;
  // (A custom thread's class is its basis's, mitcad#4503.)
  if (const ThreadStandard* standard =
          custom ? basisOf(context, state) : standardOf(context, state.choice(QStringLiteral("standard")))) {
    const QString cls = state.choice(custom ? kCustomClass : QStringLiteral("class"));
    const bool inside = standard->internal.contains(cls);
    const bool outside = standard->external.contains(cls);
    if (inside != outside) {
      own = inside ? kInternal : kExternal;
    }
  }
  if (own == kInternal) {
    parts << QObject::tr("internal");
  } else if (own == kExternal) {
    parts << QObject::tr("external");
  }
  parts << (state.checked(QStringLiteral("modeled")) ? QObject::tr("modeled") : QObject::tr("cosmetic"));
  return parts.join(QStringLiteral(", "));
}

// Whether a designation goes on a side (mitcad#6306): those that name the
// other one do not (`R 1/4` in a hole); any does while the side is unknown.
bool goesOnSide(const ThreadStandard& standard, const QString& designation, const QString& side) {
  const auto named = standard.designationInside.constFind(designation);
  return side.isEmpty() || named == standard.designationInside.cend() || named.value() == (side == kInternal);
}

// Keeps the designation on the faces' side (mitcad#6306): one that names
// the other side becomes the size's first of the faces' side (`R 1/4` on a
// hole's wall becomes `Rc 1/4`).
void keepDesignationOnSide(CommandState& state, const CommandContext& context) {
  const ThreadStandard* standard = standardOf(context, state.choice(QStringLiteral("standard")));
  const QString side = state.choice(kSide);
  if (standard == nullptr || goesOnSide(*standard, state.choice(QStringLiteral("designation")), side)) {
    return;
  }
  const QString size = state.choice(QStringLiteral("size"));
  for (const auto& entry : standard->sizes) {
    if (entry.first != size) {
      continue;
    }
    for (const QString& designation : entry.second) {
      if (goesOnSide(*standard, designation, side)) {
        state.setChoice(QStringLiteral("designation"), designation);
        return;
      }
    }
  }
}

// Keeps the class on the faces' side (mitcad#691): a class of the other
// side becomes the standard's default of the faces' side (6g on a hole
// becomes 6H); `internalOnly`: always the internal side (tapped holes).
void keepClassOnSide(CommandState& state, const CommandContext& context, bool internalOnly) {
  // A custom thread's own class (mitcad#4503).
  if (customThread(state)) {
    keepCustomClassOnSide(state, context, internalOnly);
    return;
  }
  const ThreadStandard* standard = standardOf(context, state.choice(QStringLiteral("standard")));
  if (standard == nullptr) {
    return;
  }
  const QString side = internalOnly ? kInternal : state.choice(kSide);
  const QString current = state.choice(QStringLiteral("class"));
  if (side == kInternal && !standard->internal.contains(current)) {
    state.setChoice(QStringLiteral("class"), standard->defaultInternal);
  } else if (side == kExternal && !standard->external.contains(current)) {
    state.setChoice(QStringLiteral("class"), standard->defaultExternal);
  }
}

// Whether the thread's size is chosen (mitcad#1781), kept in the state
// beside the inputs: set when Size, Designation, Class or a custom
// thread's Major Diameter changes in the panel (their onChange, also a
// Repeat's restored settings) and when a thread is edited. A picked face
// then suggests no size (Thread's suggestSize).
const QString kSizeChosen = QStringLiteral("size_chosen");

void markSizeChosen(CommandState& state) { state.setChecked(kSizeChosen, true); }

// The designation an edited thread was saved with, kept in the state beside
// the inputs: its size lists it whatever the faces' side (mitcad#6306).
const QString kSavedDesignation = QStringLiteral("saved_designation");

// The size table's inputs: Thread Type, Size, Designation and Class,
// starting at an ISO metric size (M6x1 6H for holes,
// M10x1.5 6g for threads); `internalOnly`: the designations and the classes
// are a nut's (tapped holes), else those of the faces' side (`kSide`), both
// while it is unknown (threads).
struct ThreadStart {
  QString size;
  QString designation;
  QString threadClass;
};

QVector<InputDef> threadInputs(const CommandContext& context, const ThreadStart& start, bool internalOnly,
                               const std::function<bool(const CommandState&)>& shown,
                               const std::function<void(CommandState&, const CommandContext&)>& sized = nullptr) {
  const auto standardIn = [&context](const CommandState& state) {
    return standardOf(context, state.choice(QStringLiteral("standard")));
  };
  // A new size or designation keeps the class on the faces' side (and
  // tells `sized`).
  const auto keepClass = [internalOnly, sized](CommandState& state, const CommandContext& model) {
    keepClassOnSide(state, model, internalOnly);
    if (sized) {
      sized(state, model);
    }
  };
  // The library sizes as this panel starts (mitcad#4520).
  readLibraryThreads(context);
  const auto sideIn = [internalOnly](const CommandState& state) {
    return internalOnly ? kInternal : state.choice(kSide);
  };
  // The designations of the state's size: the built-in ones of the faces'
  // side (and an edited thread's own, mitcad#6306), then the library sizes
  // of its major diameter, each marked with its place, and with its list
  // where the designation is shown twice (mitcad#4520).
  const auto designationsIn = [standardIn, sideIn](const CommandState& state) {
    QVector<QPair<QString, QString>> options;
    const ThreadStandard* standard = standardIn(state);
    if (standard == nullptr) {
      return options;
    }
    const QString size = state.choice(QStringLiteral("size"));
    QStringList shown;
    for (const auto& [name, designations] : standard->sizes) {
      if (name != size) {
        continue;
      }
      for (const QString& designation : designations) {
        if (goesOnSide(*standard, designation, sideIn(state)) || designation == state.choice(kSavedDesignation)) {
          options.append({designation, designation});
          shown << designation;
        }
      }
    }
    const double major =
        standard->majors.contains(size) ? standard->majors.value(size) : std::numeric_limits<double>::quiet_NaN();
    const QVector<const LibraryThread*> library = librarySizesAt(standard->id, size, major);
    for (const LibraryThread* entry : library) {
      shown << entry->designation;
    }
    for (const LibraryThread* entry : library) {
      const QString label = shown.count(entry->designation) > 1
                                ? QObject::tr("%1 (%2, %3)").arg(entry->designation, placeTitle(entry->library), entry->list)
                                : QObject::tr("%1 (%2)").arg(entry->designation, placeTitle(entry->library));
      options.append({entry->key, label});
    }
    return options;
  };
  // The designation a new size starts with: its coarse one, of the faces'
  // side where the designation names it (mitcad#6306).
  const auto startDesignation = [standardIn, sideIn, designationsIn](const CommandState& state) {
    const ThreadStandard* standard = standardIn(state);
    const QVector<QPair<QString, QString>> options = designationsIn(state);
    for (const auto& option : options) {
      if (standard != nullptr && goesOnSide(*standard, option.first, sideIn(state))) {
        return option.first;
      }
    }
    return options.value(0).first;
  };
  // ISO metric starts at the start size, whose name is in millimeters;
  // another standard at 1/4, else at its first size (a name such as 6 is
  // inches there, mitcad#6304). The size's start designation and the
  // default class of the same side go with it.
  const auto startStandard = [&context, standardIn, startDesignation, start, internalOnly,
                              sized](CommandState& state, const CommandContext& model) {
    const ThreadStandard* standard = standardIn(state);
    if (standard == nullptr || standard->sizes.isEmpty()) {
      return;
    }
    const QString preferred = standard->id == kIsoBasis ? start.size : QStringLiteral("1/4");
    auto size = std::find_if(standard->sizes.begin(), standard->sizes.end(),
                             [&preferred](const auto& entry) { return entry.first == preferred; });
    if (size == standard->sizes.end()) {
      size = standard->sizes.begin();
    }
    state.setChoice(QStringLiteral("size"), size->first);
    state.setChoice(QStringLiteral("designation"), startDesignation(state));
    const QString current = state.choice(QStringLiteral("class"));
    const auto& all = threadTable(context);
    const bool internal = internalOnly || std::any_of(all.begin(), all.end(), [&current](const ThreadStandard& s) {
                            return s.internal.contains(current);
                          });
    state.setChoice(QStringLiteral("class"), internal ? standard->defaultInternal : standard->defaultExternal);
    keepClassOnSide(state, context, internalOnly);
    if (sized) {
      sized(state, model);
    }
  };
  QVector<QPair<QString, QString>> standards;
  for (const ThreadStandard& standard : threadTable(context)) {
    standards.append({standard.id, standard.title});
  }
  if (standards.isEmpty()) {
    standards = {{QStringLiteral("iso_metric"), QStringLiteral("ISO Metric profile")},
                 {QStringLiteral("unified"), QStringLiteral("ANSI Unified Screw Threads")}};
  }
  // A size of the table, or a custom thread's own (mitcad#893).
  const auto tabled = [shown](const CommandState& s) { return (!shown || shown(s)) && !customThread(s); };
  const auto custom = [shown](const CommandState& s) { return (!shown || shown(s)) && customThread(s); };
  QVector<InputDef> inputs = {
      choiceInput(QStringLiteral("standard"), QObject::tr("Thread Type"), standards, standards.first().first)
          .withTooltip(QObject::tr("A standard's table of sizes, or Custom: a major diameter and a pitch of your own"))
          .withVisible(shown)
          // A standard of internal threads only is not offered for a shaft
          // (mitcad#6297); one chosen before the shaft was picked stays, and
          // the model says which thread to use.
          .withChoiceOffered([&context](const CommandState& state, const QString& id) {
            const ThreadStandard* standard = standardOf(context, id);
            return standard == nullptr || !standard->internalOnly || state.choice(kSide) != kExternal;
          })
          .withOnChange(startStandard),
      choiceInput(QStringLiteral("size"), QObject::tr("Size"), {}, start.size)
          .withTooltip(QObject::tr("The nominal size"))
          .withChoices([standardIn](const CommandState& state) {
            QVector<QPair<QString, QString>> options;
            QVector<double> majors;
            if (const ThreadStandard* standard = standardIn(state)) {
              for (const auto& [size, designations] : standard->sizes) {
                options.append({size, size});
                majors.append(standard->majors.value(size, std::numeric_limits<double>::quiet_NaN()));
              }
              // The further major diameters library sizes of this basis
              // need, in order of size (mitcad#4520).
              for (const LibraryThread& entry : libraryThreads().sizes) {
                const QString key = librarySizeKey(entry.major);
                const bool builtIn = std::any_of(majors.begin(), majors.end(),
                                                 [&entry](double major) { return sameMajor(major, entry.major); });
                if (entry.basis != standard->id || builtIn ||
                    std::any_of(options.begin(), options.end(), [&key](const auto& o) { return o.first == key; })) {
                  continue;
                }
                int at = 0;
                while (at < majors.size() && !(majors.at(at) > entry.major)) {
                  ++at;
                }
                options.insert(at, {key, librarySizeLabel(entry)});
                majors.insert(at, entry.major);
              }
            }
            return options;
          })
          .withOnChange([startDesignation, keepClass](CommandState& state, const CommandContext& model) {
            markSizeChosen(state);
            state.setChoice(QStringLiteral("designation"), startDesignation(state));
            keepClass(state, model);
          })
          .withVisible(tabled),
      choiceInput(QStringLiteral("designation"), QObject::tr("Designation"), {}, start.designation)
          // A pitch the table does not list is a custom thread (mitcad#3908).
          .withTooltip(QObject::tr("The size and pitch, such as M10x1.5; for a pitch not listed, set Thread Type to Custom"))
          .withChoices([designationsIn](const CommandState& state) { return designationsIn(state); })
          .withOnChange([keepClass](CommandState& state, const CommandContext& model) {
            markSizeChosen(state);
            keepClass(state, model);
          })
          .withVisible(tabled),
      // Once the faces are known, only the classes of their side (mitcad#691).
      choiceInput(QStringLiteral("class"), QObject::tr("Class"), {}, start.threadClass)
          .withTooltip(internalOnly ? QObject::tr("The tolerance class of the tapped hole")
                                    : QObject::tr("The tolerance class: 6g outside, 6H inside"))
          .withChoices([standardIn, sideIn](const CommandState& state) {
            const ThreadStandard* standard = standardIn(state);
            if (standard == nullptr) {
              return QVector<QPair<QString, QString>>();
            }
            const QString side = sideIn(state);
            return labelled(side == kInternal   ? standard->internal
                            : side == kExternal ? standard->external
                                                : standard->external + standard->internal);
          })
          .withOnChange([](CommandState& state, const CommandContext&) { markSizeChosen(state); })
          .withVisible(tabled),
      // The standard a custom thread is based on (mitcad#4503).
      choiceInput(kThreadBasis, QObject::tr("Based On"), {}, kIsoBasis)
          .withTooltip(QObject::tr("The standard whose profile, flank angle and classes the custom thread takes"))
          .withChoices([&context](const CommandState&) {
            const ThreadStandard* customs = standardOf(context, kCustom);
            if (customs == nullptr || customs->bases.isEmpty()) {
              return QVector<QPair<QString, QString>>{{kIsoBasis, QStringLiteral("ISO Metric profile")}};
            }
            return customs->bases;
          })
          .withOnChange([internalOnly](CommandState& state, const CommandContext& model) {
            markSizeChosen(state);
            keepCustomClassOnSide(state, model, internalOnly);
          })
          .withVisible(custom)
          .withUnloggedAtStart(),
      valueInput(kThreadMajor, QObject::tr("Major Diameter"), ValueKind::Length, QStringLiteral("10 mm")).withStepMinimum(0.0, true)
          .withExactDefault()
          .withTooltip(QObject::tr("The custom thread's major diameter, on the profile it is based on"))
          .withOnChange([sized](CommandState& state, const CommandContext& model) {
            markSizeChosen(state);
            // (A tapped hole's countersink follows it, mitcad#903.)
            if (sized) {
              sized(state, model);
            }
          })
          .withVisible(custom),
      valueInput(kThreadPitch, QObject::tr("Pitch"), ValueKind::Length, QStringLiteral("1.5 mm")).withStepMinimum(0.0, true)
          .withExactDefault()
          .withTooltip(QObject::tr("The distance from one tooth to the next along the axis"))
          .withVisible(custom),
      // A custom thread's name and class, labels only (mitcad#4503).
      textInput(kCustomDesignation, QObject::tr("Designation"))
          .withPlaceholder(QObject::tr("Diameter x pitch"))
          .withTooltip(QObject::tr("A name for the size, such as M10x0.5, without class, hand or starts"))
          .withButtonEdit(QObject::tr("Suggest"),
                          QObject::tr("Use Suggested Designation: a name from the basis, the major diameter and the pitch"),
                          [](CommandState& state, const CommandContext& model) {
                            const QString suggested = suggestedDesignation(state, model);
                            if (!suggested.isEmpty()) {
                              state.setText(kCustomDesignation, suggested);
                              markSizeChosen(state);
                            }
                          })
          .withButtonEnabled([&context](const CommandState& state) {
            return !suggestedDesignation(state, context).isEmpty();
          })
          .withVisible(custom),
      choiceInput(kCustomClass, QObject::tr("Class"), {}, QString())
          .withTooltip(internalOnly ? QObject::tr("The tolerance class of the tapped hole, a label only")
                                    : QObject::tr("The tolerance class, a label only: 6g outside, 6H inside"))
          .withChoices([&context, internalOnly](const CommandState& state) {
            QVector<QPair<QString, QString>> options{{QString(), QStringLiteral("None")}};
            options += labelled(customClasses(context, state, internalOnly));
            return options;
          })
          .withOnChange([](CommandState& state, const CommandContext&) { markSizeChosen(state); })
          .withVisible(custom)
          .withUnloggedAtStart(),
      // A library size's origin (hidden) and the note that shows it, with
      // Save as Size… (mitcad#4520).
      textInput(kThreadOrigin, QString()).withVisible([](const CommandState&) { return false; }),
      noteInput(kThreadLibraryNote, libraryNote,
                [](int, const CommandState& state, const CommandContext& model) { saveAsLibrarySize(state, model); })
          .withVisible(custom),
  };
  return inputs;
}

// Fills the size table's inputs from a thread definition (a custom
// thread's size: loadCustomSize).
void loadThreadInputs(const QJsonObject& thread, CommandState& state, const CommandContext& context) {
  const QString id = thread.value(QStringLiteral("standard")).toString(QStringLiteral("iso_metric"));
  state.setChoice(QStringLiteral("standard"), id);
  const QString designation = str(thread, "designation");
  state.setChoice(QStringLiteral("designation"), designation);
  if (const ThreadStandard* standard = standardOf(context, id)) {
    if (const auto found = sizeOfDesignation(*standard, designation)) {
      state.setChoice(QStringLiteral("size"), found->first);
      state.setChoice(QStringLiteral("designation"), found->second);
    }
  }
  state.setChoice(kSavedDesignation, state.choice(QStringLiteral("designation")));
  // (A custom thread's class is its own input, mitcad#4503.)
  if (id == kCustom) {
    state.setChoice(kCustomClass, str(thread, "class"));
  } else {
    state.setChoice(QStringLiteral("class"), str(thread, "class"));
  }
}

// A modelled thread's Extra clearance (mitcad#195): two lengths, 0 by
// default, shown while `shown` holds.
const QString kRadialClearance = QStringLiteral("radial_clearance");
const QString kFlankClearance = QStringLiteral("flank_clearance");

QVector<InputDef> clearanceInputs(const std::function<bool(const CommandState&)>& shown) {
  return {
      valueInput(kRadialClearance, QObject::tr("Radial Clearance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withHeading(QObject::tr("Extra clearance"))
          .withTooltip(QObject::tr("Extra clearance per side, along the radius, not on the diameter"))
          .withVisible(shown),
      valueInput(kFlankClearance, QObject::tr("Flank clearance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Extra clearance on each flank, measured perpendicular to the flank"))
          .withVisible(shown),
  };
}

// Keep zero-valued expressions too: their parameter may change later.
void insertClearance(const CommandState& state, QJsonObject& def) {
  for (const QString& key : {kRadialClearance, kFlankClearance}) {
    if (std::isfinite(state.value(key))) {
      def.insert(key, state.expression(key));
    }
  }
}

// A modelled Whitworth thread's rounded crests and roots (mitcad#4160,
// mitcad#4186; the thread's `rounded`): the Thread panel's check, shown
// with Modeled for a Whitworth size (BSW, BSF, G) and a custom thread
// based on the Whitworth standard (mitcad#4503) only. The model rounds no
// other standard's; a Whitworth size has no starts and no taper in the
// panel (a custom thread of several starts is refused by the model). The
// model refuses a rounded thread with extra clearance, and a new modelled
// thread's clearances start at the printed fits (0.1 mm, not zero): while
// the box is checked, the Extra clearance inputs are hidden and left out
// of the definition (kept in the panel for when it is cleared again).
const QString kRounded = QStringLiteral("rounded");

bool roundedOffered(const CommandState& state) {
  const QString whitworth = QStringLiteral("whitworth");
  return state.checked(QStringLiteral("modeled")) &&
         (customThread(state) ? state.choice(kThreadBasis) == whitworth
                              : state.choice(QStringLiteral("standard")) == whitworth);
}

// Whether the thread is built with rounded crests and roots.
bool roundsThread(const CommandState& state) { return roundedOffered(state) && state.checked(kRounded); }

InputDef roundedInput() {
  return checkInput(kRounded, QObject::tr("Rounded Crests and Roots"), false)
      .withTooltip(QObject::tr("Round the crests and roots as the Whitworth profile does; without extra clearance"))
      .withVisible(roundedOffered);
}

// The diameters of a modelled thread's profile (mitcad#7288; the thread's
// `diameters`): calculated from the size, or given. A modelled custom
// thread shows them, Profile Size From Thread Size or Custom and then the
// three diameters, apart from its Major Diameter and Pitch, which are the
// size's. Another thread saved with diameters (an import's, a tolerance
// class's; a taper pipe thread's where it starts) keeps them unshown.
const QString kProfileSize = QStringLiteral("profile_size");
const QString kProfileMajor = QStringLiteral("profile_major");
const QString kProfilePitch = QStringLiteral("profile_pitch");
const QString kProfileMinor = QStringLiteral("profile_minor");
const QString kDiameters = QStringLiteral("diameters");

// What an edited thread was saved with that the panel does not show, or
// shows only for some threads (mitcad#7288), kept in the state beside the
// inputs: `diameters`, `angle`, `whole_faces`, `ends` and its undercut's
// `grooves` as the definition has them (parameters by their names, so that
// each stays the one it was); `saved`, the size, the class and Modeled as
// loaded; and `absent`, the texts of the values it was saved without.
const QString kKeptThread = QStringLiteral("kept_thread");
const QString kKeptAngle = QStringLiteral("angle");
const QString kKeptSaved = QStringLiteral("saved");
const QString kKeptAbsent = QStringLiteral("absent");
const QString kKeptGrooves = QStringLiteral("grooves");
const QString kKeptModeled = QStringLiteral("modeled");

bool ownProfile(const CommandState& state) { return state.choice(kProfileSize) == QStringLiteral("custom"); }

// Whether the panel shows the profile's diameters.
bool profileOffered(const CommandState& state) {
  return customThread(state) && state.checked(QStringLiteral("modeled"));
}

QVector<InputDef> profileInputs() {
  const auto given = [](const CommandState& s) { return profileOffered(s) && ownProfile(s); };
  // Given values start at the size's calculated ones (the `thread_profile`
  // query), but for a thread saved with its own, whose fields have them. A
  // pitch that leaves the calculated profile no core has only the major
  // one: the others start empty, to be typed.
  const auto startValues = [](CommandState& state, const CommandContext& model) {
    markSizeChosen(state);
    if (!ownProfile(state) || state.object(kKeptThread).contains(kDiameters)) {
      return;
    }
    const double major = state.value(kThreadMajor);
    const double pitch = state.value(kThreadPitch);
    if (!std::isfinite(major) || !std::isfinite(pitch)) {
      return;
    }
    QJsonObject request{{QStringLiteral("query"), QStringLiteral("thread_profile")},
                        {QStringLiteral("major"), major},
                        {QStringLiteral("pitch"), pitch},
                        {QStringLiteral("internal"), state.choice(kSide) == kInternal}};
    if (!state.choice(kThreadBasis).isEmpty()) {
      request.insert(QStringLiteral("basis"), state.choice(kThreadBasis));
    }
    QJsonObject answer;
    try {
      answer = model.queryObject(request);
    } catch (const std::exception&) {
      return;
    }
    const std::pair<QString, QString> fields[] = {{QStringLiteral("major_diameter"), kProfileMajor},
                                                  {QStringLiteral("pitch_diameter"), kProfilePitch},
                                                  {QStringLiteral("minor_diameter"), kProfileMinor}};
    for (const auto& [key, field] : fields) {
      const QJsonValue diameter = answer.value(key);
      state.setText(field, diameter.isDouble()
                               ? lengthText(std::round(diameter.toDouble() * 1000.0) / 1000.0, model)
                               : QString());
      state.setValue(field, std::numeric_limits<double>::quiet_NaN());
    }
  };
  return {
      choiceInput(kProfileSize, QObject::tr("Profile Size"),
                  {{QStringLiteral("default"), QStringLiteral("From Thread Size")},
                   {QStringLiteral("custom"), QStringLiteral("Custom")}},
                  QStringLiteral("default"))
          .withHeading(QObject::tr("Profile diameters"))
          .withTooltip(QObject::tr("The diameters the thread is cut to: from its size, following it, or your own"))
          .withVisible(profileOffered)
          .withOnChange(startValues),
      valueInput(kProfileMajor, QObject::tr("Profile Major Diameter"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The profile's outer diameter: a shaft's crests, a hole's roots"))
          .withVisible(given),
      valueInput(kProfilePitch, QObject::tr("Pitch Diameter"), ValueKind::Length, QStringLiteral("9.026 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The diameter where the teeth and the gaps between them are equally wide"))
          .withVisible(given),
      valueInput(kProfileMinor, QObject::tr("Minor Diameter"), ValueKind::Length, QStringLiteral("8.376 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The profile's inner diameter: a shaft's core, a hole's crests"))
          .withVisible(given),
  };
}

// What a changed size, type, class or check leaves of the values an edited
// thread keeps unshown that it cannot have (mitcad#7288): OK waits until
// the user clears them or takes the change back.
struct KeptConflict {
  QString message;
  QString input;
  bool profile = false;
  bool angle = false;
};

// The input whose change took the thread off the size and class it was
// saved with; empty while it has them. (A custom thread's are its fields,
// beside its diameters'.)
QString changedSizeInput(const CommandState& state, const QJsonObject& saved) {
  if (state.choice(QStringLiteral("standard")) != str(saved, "standard")) {
    return QStringLiteral("standard");
  }
  if (customThread(state)) {
    return QString();
  }
  // (A thread saved without a class takes any.)
  for (const QString& key : {QStringLiteral("designation"), QStringLiteral("class")}) {
    const QString was = saved.value(key).toString();
    if (!was.isEmpty() && state.choice(key) != was) {
      return key;
    }
  }
  return QString();
}

std::optional<KeptConflict> keptConflict(const CommandState& state) {
  const QJsonObject kept = state.object(kKeptThread);
  const bool profile = kept.contains(kDiameters) && ownProfile(state) && !profileOffered(state);
  const bool cosmetic = !state.checked(QStringLiteral("modeled"));
  const bool angle = cosmetic && kept.contains(kKeptAngle);
  KeptConflict conflict;
  if (profile) {
    conflict.profile = true;
    conflict.input = changedSizeInput(state, kept.value(kKeptSaved).toObject());
    if (!conflict.input.isEmpty()) {
      conflict.message = QObject::tr("This thread keeps its own profile diameters, which belong to the size and class "
                                     "it was saved with. Clear them to use the new size, or choose the saved one "
                                     "again.");
      return conflict;
    }
    if (taperStandard(state) && !tapers(state)) {
      conflict.input = kTaperThread;
      conflict.message = QObject::tr("This thread keeps its own diameters where its taper starts, which a straight "
                                     "thread does not have. Clear them, or check Tapered.");
      return conflict;
    }
  }
  // (A cosmetic taper pipe thread has the diameters where it starts.)
  conflict.profile = profile && cosmetic && !tapers(state);
  conflict.angle = angle;
  if (!conflict.profile && !conflict.angle) {
    return std::nullopt;
  }
  conflict.input = QStringLiteral("modeled");
  if (conflict.profile && conflict.angle) {
    conflict.message = QObject::tr("This thread keeps its own profile diameters and its rotation about the axis, which "
                                   "a cosmetic thread does not have. Clear them, or check Modeled.");
  } else if (conflict.profile) {
    conflict.message = QObject::tr("This thread keeps its own profile diameters, which a cosmetic thread does not "
                                   "have. Clear them, or check Modeled.");
  } else {
    conflict.message = QObject::tr("This thread keeps its rotation about the axis, which a cosmetic thread does not "
                                   "have. Clear it, or check Modeled.");
  }
  return conflict;
}

// The button that clears them; no row while nothing conflicts.
InputNote keptNote(const CommandState& state) {
  InputNote note;
  if (const std::optional<KeptConflict> conflict = keptConflict(state)) {
    note.actions = {conflict->profile && conflict->angle ? QObject::tr("Clear Diameters and Rotation")
                    : conflict->angle                    ? QObject::tr("Clear Rotation")
                                                         : QObject::tr("Clear Profile Diameters")};
  }
  return note;
}

void clearKept(int, CommandState& state, const CommandContext&) {
  const std::optional<KeptConflict> conflict = keptConflict(state);
  if (!conflict) {
    return;
  }
  QJsonObject kept = state.object(kKeptThread);
  if (conflict->profile) {
    kept.remove(kDiameters);
    state.setChoice(kProfileSize, QStringLiteral("default"));
  }
  if (conflict->angle) {
    kept.remove(kKeptAngle);
  }
  state.setObject(kKeptThread, kept);
}

// The values a thread may be saved without; the panel shows them at their
// defaults.
const QStringList& optionalValues() {
  static const QStringList keys{kRadialClearance, kFlankClearance, kStarts, QStringLiteral("offset")};
  return keys;
}

// Keeps what an edited thread's definition (`feature`) has beside the
// inputs, once those are loaded, and fills the profile's.
void loadKeptThread(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  const QJsonObject diameters = feature.value(kDiameters).toObject();
  state.setChoice(kProfileSize, diameters.isEmpty() ? QStringLiteral("default") : QStringLiteral("custom"));
  loadValue(state, kProfileMajor, diameters.value(QStringLiteral("major")), feature, context);
  loadValue(state, kProfilePitch, diameters.value(QStringLiteral("pitch")), feature, context);
  loadValue(state, kProfileMinor, diameters.value(QStringLiteral("minor")), feature, context);
  QJsonObject kept;
  for (const QString& key : {kDiameters, kKeptAngle, QStringLiteral("whole_faces"), QStringLiteral("ends")}) {
    const QJsonValue value = feature.value(key);
    if (!value.isUndefined() && !value.isNull()) {
      kept.insert(key, value);
    }
  }
  const QJsonValue grooves = feature.value(QStringLiteral("undercut")).toObject().value(kKeptGrooves);
  if (grooves.isString()) {
    kept.insert(kKeptGrooves, grooves);
  }
  QJsonObject saved;
  for (const QString& key : {QStringLiteral("standard"), QStringLiteral("designation"), QStringLiteral("class")}) {
    saved.insert(key, state.choice(key));
  }
  saved.insert(kKeptModeled, state.checked(QStringLiteral("modeled")));
  kept.insert(kKeptSaved, saved);
  QJsonObject absent;
  for (const QString& key : optionalValues()) {
    const QJsonValue value = feature.value(key);
    if (value.isUndefined() || value.isNull()) {
      absent.insert(key, state.text(key));
    }
  }
  kept.insert(kKeptAbsent, absent);
  state.setObject(kKeptThread, kept);
}

// Puts the profile's diameters and what an edited thread keeps into its
// definition, when nothing of it conflicts (keptConflict). Values it was
// saved without and nobody typed stay out of it.
void insertKeptThread(const CommandState& state, QJsonObject& def) {
  const QJsonObject kept = state.object(kKeptThread);
  if (profileOffered(state)) {
    if (ownProfile(state)) {
      def.insert(kDiameters, QJsonObject{{QStringLiteral("major"), state.expression(kProfileMajor)},
                                         {QStringLiteral("minor"), state.expression(kProfileMinor)},
                                         {QStringLiteral("pitch"), state.expression(kProfilePitch)}});
    }
  } else if (ownProfile(state) && kept.contains(kDiameters)) {
    def.insert(kDiameters, kept.value(kDiameters));
  }
  for (const QString& key : {kKeptAngle, QStringLiteral("whole_faces")}) {
    if (kept.contains(key)) {
      def.insert(key, kept.value(key));
    }
  }
  // How a modelled thread's grooves end, unless Modeled was cleared here: a
  // cosmetic thread has no grooves, and one modelled again later gets the
  // run-outs of a new one.
  if (state.checked(QStringLiteral("modeled")) || !kept.value(kKeptSaved).toObject().value(kKeptModeled).toBool()) {
    const QString endsKey = QStringLiteral("ends");
    if (kept.contains(endsKey)) {
      def.insert(endsKey, kept.value(endsKey));
    }
    const QString undercutKey = QStringLiteral("undercut");
    if (kept.contains(kKeptGrooves) && def.contains(undercutKey)) {
      QJsonObject undercut = def.value(undercutKey).toObject();
      undercut.insert(kKeptGrooves, kept.value(kKeptGrooves));
      def.insert(undercutKey, undercut);
    }
  }
  const QJsonObject absent = kept.value(kKeptAbsent).toObject();
  for (const QString& key : optionalValues()) {
    if (absent.contains(key) && state.text(key) == absent.value(key).toString()) {
      def.remove(key);
    }
  }
}

// Fills the clearance inputs from a thread's definition (`thread`) in a
// feature.
void loadClearance(const QJsonObject& thread, const QJsonObject& feature, CommandState& state,
                   const CommandContext& context) {
  for (const QString& key : {kRadialClearance, kFlankClearance}) {
    loadValue(state, key, thread.value(key), feature, context);
  }
}

// The fit check's allowance (mitcad#1262), as the model's `fit_allowance`
// (core/model/src/features/thread.rs), which the app cannot call: a face's
// diameter may lie a quarter of a pitch (`CLASS_TOLERANCE`), half a
// millimetre (`FIT_MARGIN`) and twice the radial clearance from the
// thread's crest diameter without a warning.
double fitAllowance(double pitch, double radialClearance) { return 0.25 * pitch + 0.5 + 2.0 * radialClearance; }

// An ISO metric designation's pitch (`M60x3`: 3), NaN without one.
double isoPitch(const QString& designation) {
  const int x = designation.lastIndexOf(QLatin1Char('x'));
  bool ok = false;
  const double pitch = x < 0 ? 0.0 : designation.mid(x + 1).toDouble(&ok);
  return ok && pitch > 0.0 ? pitch : std::numeric_limits<double>::quiet_NaN();
}

// The ISO metric thread's crest diameter a face meets: the major diameter
// on a shaft, the minor one in a hole (ISO 68-1: D1 = D - 1.082532 P).
double isoCrest(double major, double pitch, bool internal) { return internal ? major - 1.082532 * pitch : major; }

// The size a cylindrical face suggests (mitcad#691, mitcad#1781), a face
// picked in the open command and one selected before it alike, only while
// the size is not chosen (kSizeChosen: never in an edit). ISO metric: the
// size there is kept when it fits the face (within the fit check's
// allowance); else, from the model's whole table (`thread_sizes`), the size
// whose crest diameter is the nearest to the face's, at its coarse pitch
// (the table's first designation), the class kept when it is one of the
// face's side, else the side's default (6H in a hole, 6g on a shaft). A
// size without a coarse pitch (M65, M135: mitcad#7866) is suggested only
// when it fits the face and the nearest of the others does not. A
// custom thread's Major Diameter is a shaft's own (mitcad#893); nothing for
// another standard or another surface.
void suggestSize(const SelectionItem& item, CommandState& state, const CommandContext& model) {
  if (state.checked(kSizeChosen)) {
    qDebug().noquote() << QStringLiteral("Thread size kept: %1 (chosen)").arg(sizeText(state));
    return;
  }
  const auto cylinder = cylinderOf(item, model);
  if (!cylinder) {
    return;
  }
  const double diameter = cylinder->first;
  const bool internal = cylinder->second;
  if (customThread(state) && !internal) {
    state.setText(kThreadMajor, lengthText(std::round(diameter * 1000.0) / 1000.0, model));
    state.setValue(kThreadMajor, std::numeric_limits<double>::quiet_NaN());
    return;
  }
  const QString id = state.choice(QStringLiteral("standard"));
  const ThreadStandard* standard = id == QStringLiteral("iso_metric") ? standardOf(model, id) : nullptr;
  if (standard == nullptr) {
    return;
  }
  const QString face = QStringLiteral("%1%2 mm %3")
                           .arg(QChar(0x00D8))
                           .arg(number(std::round(diameter * 1000.0) / 1000.0), internal ? kInternal : kExternal);
  // The size there now, when it fits (a modelled thread's radial clearance
  // moves its crest away from the material).
  const QString size = state.choice(QStringLiteral("size"));
  const double pitch = isoPitch(state.choice(QStringLiteral("designation")));
  const double radial = state.value(kRadialClearance);
  const double clearance = state.checked(QStringLiteral("modeled")) && std::isfinite(radial) ? radial : 0.0;
  if (standard->majors.contains(size) && std::isfinite(pitch) &&
      std::abs(isoCrest(standard->majors.value(size), pitch, internal) - diameter) <= fitAllowance(pitch, clearance)) {
    qDebug().noquote() << QStringLiteral("Thread size kept: %1 fits the face (%2)").arg(sizeText(state), face);
    return;
  }
  // The nearest of the sizes with a coarse pitch, and of the others.
  struct Nearest {
    const QPair<QString, QStringList>* size = nullptr;
    double off = std::numeric_limits<double>::infinity();
    bool fits = false;
  };
  Nearest withCoarse;
  Nearest other;
  for (const auto& entry : standard->sizes) {
    const double coarse = entry.second.isEmpty() ? std::numeric_limits<double>::quiet_NaN()
                                                 : isoPitch(entry.second.first());
    if (!std::isfinite(coarse) || !standard->majors.contains(entry.first)) {
      continue;
    }
    const double off = std::abs(isoCrest(standard->majors.value(entry.first), coarse, internal) - diameter);
    Nearest& nearest = standard->withoutCoarse.contains(entry.first) ? other : withCoarse;
    if (off < nearest.off) {
      nearest = {&entry, off, off <= fitAllowance(coarse, clearance)};
    }
  }
  const QPair<QString, QStringList>* best = other.fits && !withCoarse.fits ? other.size : withCoarse.size;
  if (best == nullptr) {
    return;
  }
  state.setChoice(QStringLiteral("size"), best->first);
  state.setChoice(QStringLiteral("designation"), best->second.first());
  if (!(internal ? standard->internal : standard->external).contains(state.choice(QStringLiteral("class")))) {
    state.setChoice(QStringLiteral("class"), internal ? standard->defaultInternal : standard->defaultExternal);
  }
  qDebug().noquote() << QStringLiteral("Thread size suggested: %1 for the face (%2)").arg(sizeText(state), face);
}

// A thread's end chamfers (mitcad#304): the check, the ends, and the size
// from the thread's size (the model's default, which follows the size) or
// given as an angle and a diameter.
const QString kChamfer = QStringLiteral("chamfer");
const QString kChamferEnds = QStringLiteral("chamfer_ends");
const QString kChamferSize = QStringLiteral("chamfer_size");
const QString kChamferAngle = QStringLiteral("chamfer_angle");
const QString kChamferDiameter = QStringLiteral("chamfer_diameter");

QVector<InputDef> chamferInputs(const CommandContext& context) {
  const auto chamfered = [](const CommandState& s) { return s.checked(kChamfer) && !tapers(s); };
  const auto given = [](const CommandState& s) {
    return s.checked(kChamfer) && !tapers(s) && s.choice(kChamferSize) == QStringLiteral("custom");
  };
  // Given values start at the size's defaults (the `thread_chamfer` query),
  // inside when the class is an internal one.
  const auto startValues = [&context](CommandState& state, const CommandContext& model) {
    if (state.choice(kChamferSize) != QStringLiteral("custom")) {
      return;
    }
    const QString standardId = state.choice(QStringLiteral("standard"));
    const ThreadStandard* standard = standardOf(context, standardId);
    // (A custom thread has no classes: the faces' side, mitcad#893.)
    const bool internal = customThread(state)
                              ? state.choice(kSide) == kInternal
                              : standard != nullptr && standard->internal.contains(state.choice(QStringLiteral("class")));
    QJsonObject request{{QStringLiteral("query"), QStringLiteral("thread_chamfer")},
                        {QStringLiteral("standard"), standardId},
                        {QStringLiteral("internal"), internal}};
    if (customThread(state)) {
      request.insert(QStringLiteral("major"), state.value(kThreadMajor));
      request.insert(QStringLiteral("pitch"), state.value(kThreadPitch));
      // (On its basis, mitcad#4503.)
      if (!state.choice(kThreadBasis).isEmpty()) {
        request.insert(QStringLiteral("basis"), state.choice(kThreadBasis));
      }
      // (Past the root of the diameters it gives, mitcad#7288.)
      const double profileMajor = state.value(kProfileMajor);
      const double profileMinor = state.value(kProfileMinor);
      const double profilePitch = state.value(kProfilePitch);
      if (profileOffered(state) && ownProfile(state) && std::isfinite(profileMajor) && std::isfinite(profileMinor) &&
          std::isfinite(profilePitch)) {
        request.insert(kDiameters, QJsonObject{{QStringLiteral("major"), profileMajor},
                                               {QStringLiteral("minor"), profileMinor},
                                               {QStringLiteral("pitch"), profilePitch}});
      }
    } else {
      request.insert(QStringLiteral("designation"), state.choice(QStringLiteral("designation")));
    }
    QJsonObject answer;
    try {
      answer = model.queryObject(request);
    } catch (const std::exception&) {
      return;
    }
    const double diameter = answer.value(QStringLiteral("diameter")).toDouble();
    if (diameter > 0.0) {
      state.setText(kChamferDiameter, lengthText(std::round(diameter * 1000.0) / 1000.0, model));
      state.setValue(kChamferDiameter, std::numeric_limits<double>::quiet_NaN());
    }
    state.setText(kChamferAngle, number(answer.value(QStringLiteral("angle")).toDouble(45.0)) + QChar(0x00B0));
    state.setValue(kChamferAngle, std::numeric_limits<double>::quiet_NaN());
  };
  return {
      // A tapered taper pipe thread has no end chamfers (mitcad#733).
      checkInput(kChamfer, QObject::tr("Chamfer Ends"), false)
          .withHeading(QObject::tr("End chamfer"))
          .withTooltip(QObject::tr("Cut a cone at the free ends the thread runs out through"))
          .withVisible([](const CommandState& s) { return !tapers(s); }),
      choiceInput(kChamferEnds, QObject::tr("Ends"),
                  {{QStringLiteral("both"), QStringLiteral("Both")},
                   {QStringLiteral("start"), QStringLiteral("Start")},
                   {QStringLiteral("end"), QStringLiteral("End")}},
                  QStringLiteral("both"))
          .withTooltip(QObject::tr("Which ends are chamfered; the start is where the thread location measures from"))
          .withVisible(chamfered),
      choiceInput(kChamferSize, QObject::tr("Chamfer Size"),
                  {{QStringLiteral("default"), QStringLiteral("From Thread Size")},
                   {QStringLiteral("custom"), QStringLiteral("Custom")}},
                  QStringLiteral("default"))
          .withTooltip(QObject::tr("From the thread size, following it, or an angle and a diameter of your own"))
          .withVisible(chamfered)
          .withOnChange(startValues),
      valueInput(kChamferAngle, QObject::tr("Chamfer Angle"), ValueKind::Angle, QStringLiteral("45") + QChar(0x00B0))
          .withTooltip(QObject::tr("The cone's angle to the axis: 45 degrees is a 90-degree countersink"))
          .withVisible(given),
      valueInput(kChamferDiameter, QObject::tr("Chamfer Diameter"), ValueKind::Length, QStringLiteral("6.5 mm"))
          .withTooltip(QObject::tr("The cone's diameter at the end of the face"))
          .withVisible(given),
  };
}

// Puts the end chamfer into a thread's definition.
void insertChamfer(const CommandState& state, QJsonObject& def) {
  if (!state.checked(kChamfer) || tapers(state)) {
    return;
  }
  def.insert(kChamfer, state.choice(kChamferEnds));
  if (state.choice(kChamferSize) == QStringLiteral("custom")) {
    def.insert(kChamferAngle, state.expression(kChamferAngle));
    def.insert(kChamferDiameter, state.expression(kChamferDiameter));
  }
}

// Fills the end chamfer's inputs from a thread's definition.
void loadChamfer(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  const QString ends = feature.value(kChamfer).toString();
  state.setChecked(kChamfer, !ends.isEmpty());
  if (!ends.isEmpty()) {
    state.setChoice(kChamferEnds, ends);
  }
  const bool custom = feature.contains(kChamferAngle) || feature.contains(kChamferDiameter);
  state.setChoice(kChamferSize, custom ? QStringLiteral("custom") : QStringLiteral("default"));
  loadValue(state, kChamferAngle, feature.value(kChamferAngle), feature, context);
  loadValue(state, kChamferDiameter, feature.value(kChamferDiameter), feature, context);
}

// A modelled straight thread's fade (mitcad#3136): the check, the ends
// (Thread only; a tapped hole's fades at its deep end) and the length, 2.5
// pitches of the size (the model's default, which follows the size) or
// given.
const QString kFade = QStringLiteral("fade");
const QString kFadeEnds = QStringLiteral("fade_ends");
const QString kFadeSize = QStringLiteral("fade_size");
const QString kFadeLength = QStringLiteral("fade_length");

// Whether the fade is offered: on a modelled thread that does not taper,
// while `shown` holds.
std::function<bool(const CommandState&)> fadeOffered(const std::function<bool(const CommandState&)>& shown) {
  return [shown](const CommandState& s) {
    return (!shown || shown(s)) && s.checked(QStringLiteral("modeled")) && !tapers(s);
  };
}

QVector<InputDef> fadeInputs(const std::function<bool(const CommandState&)>& shown, bool withEnds) {
  const auto offered = fadeOffered(shown);
  const auto fading = [offered](const CommandState& s) { return offered(s) && s.checked(kFade); };
  const auto given = [fading](const CommandState& s) {
    return fading(s) && s.choice(kFadeSize) == QStringLiteral("custom");
  };
  QVector<InputDef> inputs{
      checkInput(kFade, QObject::tr("Fade Out"), false)
          .withHeading(QObject::tr("Thread fade"))
          .withTooltip(withEnds ? QObject::tr("Let the grooves taper out to the face past an end of the thread")
                                : QObject::tr("Let the grooves taper out to the wall past the thread's depth"))
          .withVisible(offered),
  };
  if (withEnds) {
    inputs.append(choiceInput(kFadeEnds, QObject::tr("Fade Ends"),
                              {{QStringLiteral("end"), QStringLiteral("End")},
                               {QStringLiteral("start"), QStringLiteral("Start")},
                               {QStringLiteral("both"), QStringLiteral("Both")}},
                              QStringLiteral("end"))
                      .withTooltip(QObject::tr("Which ends fade out; the start is where the thread location measures "
                                               "from"))
                      .withVisible(fading));
  }
  inputs += {
      choiceInput(kFadeSize, QObject::tr("Fade Size"),
                  {{QStringLiteral("pitch"), QStringLiteral("From Pitch")},
                   {QStringLiteral("custom"), QStringLiteral("Custom")}},
                  QStringLiteral("pitch"))
          .withTooltip(QObject::tr("2.5 pitches of the thread size, following it, or a length of your own"))
          .withVisible(fading),
      valueInput(kFadeLength, QObject::tr("Fade Length"), ValueKind::Length, QStringLiteral("2.5 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far along the axis the grooves take to taper out"))
          .withVisible(given),
  };
  return inputs;
}

// Puts the fade into a thread's definition (`def`: the thread feature's,
// or a tapped hole's `thread`), when offered and asked for.
void insertFade(const CommandState& state, QJsonObject& def, bool withEnds) {
  if (!state.checked(kFade) || !state.checked(QStringLiteral("modeled")) || tapers(state)) {
    return;
  }
  QJsonObject fade;
  if (state.choice(kFadeSize) == QStringLiteral("custom")) {
    fade.insert(QStringLiteral("length"), state.expression(kFadeLength));
  }
  if (withEnds && state.choice(kFadeEnds) != QStringLiteral("end")) {
    fade.insert(QStringLiteral("ends"), state.choice(kFadeEnds));
  }
  def.insert(kFade, fade);
}

// Fills the fade's inputs from a thread's definition (`def`, in `feature`).
void loadFade(const QJsonObject& def, const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  const QJsonValue value = def.value(kFade);
  state.setChecked(kFade, value.isObject());
  const QJsonObject fade = value.toObject();
  state.setChoice(kFadeEnds, fade.value(QStringLiteral("ends")).toString(QStringLiteral("end")));
  state.setChoice(kFadeSize, fade.contains(QStringLiteral("length")) ? QStringLiteral("custom") : QStringLiteral("pitch"));
  loadValue(state, kFadeLength, fade.value(QStringLiteral("length")), feature, context);
}

// The fade in a description: ` (fade 2.5 pitches)`, ` (fade 3 mm)`.
QString fadeText(const CommandState& state) {
  if (!state.checked(kFade) || !state.checked(QStringLiteral("modeled")) || tapers(state)) {
    return QString();
  }
  return state.choice(kFadeSize) == QStringLiteral("custom")
             ? QStringLiteral(" (fade %1)").arg(number(state.value(kFadeLength)))
             : QStringLiteral(" (fade 2.5 pitches)");
}

// A thread undercut (mitcad#3137): its form (None, or the tables' Normal
// and, in a hole, Short: IS 1369-3's forms C and D; ISO 4755 has one form
// for external threads), its ends (Thread only; a tapped hole's recess is
// at its deep end) and its dimensions from the thread size (the model's
// tables, which follow the size) or given, starting at the size's (the
// `thread_undercut` query). Modelled or cosmetic: the groove is geometry.
const QString kUndercut = QStringLiteral("undercut");
const QString kUndercutEnds = QStringLiteral("undercut_ends");
const QString kUndercutSize = QStringLiteral("undercut_size");
const QString kUndercutWidth = QStringLiteral("undercut_width");
const QString kUndercutDiameter = QStringLiteral("undercut_diameter");
const QString kUndercutRadius = QStringLiteral("undercut_radius");
const QString kUndercutAngle = QStringLiteral("undercut_angle");

bool undercutAsked(const CommandState& state) {
  return state.choice(kUndercut) != QStringLiteral("none") && !tapers(state);
}

// `hole`: a tapped hole's (an internal thread, its deep end); otherwise
// the Thread panel's, internal by the class or a custom thread's side.
QVector<InputDef> undercutInputs(const CommandContext& context, const std::function<bool(const CommandState&)>& shown,
                                 bool hole) {
  const auto offered = [shown](const CommandState& s) { return (!shown || shown(s)) && !tapers(s); };
  const auto asked = [offered](const CommandState& s) { return offered(s) && undercutAsked(s); };
  const auto given = [asked](const CommandState& s) {
    return asked(s) && s.choice(kUndercutSize) == QStringLiteral("custom");
  };
  // Given values start at the size's row of the table.
  const auto startValues = [&context, hole](CommandState& state, const CommandContext& model) {
    if (!undercutAsked(state) || state.choice(kUndercutSize) != QStringLiteral("custom")) {
      return;
    }
    const QString standardId = state.choice(QStringLiteral("standard"));
    const ThreadStandard* standard = standardOf(context, standardId);
    const bool internal =
        hole || (customThread(state) ? state.choice(kSide) == kInternal
                                     : standard != nullptr &&
                                           standard->internal.contains(state.choice(QStringLiteral("class"))));
    QJsonObject request{{QStringLiteral("query"), QStringLiteral("thread_undercut")},
                        {QStringLiteral("standard"), standardId},
                        {QStringLiteral("internal"), internal},
                        {QStringLiteral("form"), state.choice(kUndercut)}};
    if (customThread(state)) {
      request.insert(QStringLiteral("major"), state.value(kThreadMajor));
      request.insert(QStringLiteral("pitch"), state.value(kThreadPitch));
      // (On its basis, mitcad#4503.)
      if (!state.choice(kThreadBasis).isEmpty()) {
        request.insert(QStringLiteral("basis"), state.choice(kThreadBasis));
      }
    } else {
      request.insert(QStringLiteral("designation"), state.choice(QStringLiteral("designation")));
    }
    QJsonObject answer;
    try {
      answer = model.queryObject(request);
    } catch (const std::exception&) {
      return;
    }
    const std::pair<QString, QString> fields[] = {{QStringLiteral("width"), kUndercutWidth},
                                                  {QStringLiteral("diameter"), kUndercutDiameter},
                                                  {QStringLiteral("radius"), kUndercutRadius}};
    for (const auto& [key, field] : fields) {
      if (answer.contains(key)) {
        state.setText(field, lengthText(std::round(answer.value(key).toDouble() * 1000.0) / 1000.0, model));
        state.setValue(field, std::numeric_limits<double>::quiet_NaN());
      }
    }
    state.setText(kUndercutAngle, number(answer.value(QStringLiteral("angle")).toDouble(30.0)) + QChar(0x00B0));
    state.setValue(kUndercutAngle, std::numeric_limits<double>::quiet_NaN());
  };
  QVector<InputDef> inputs{
      choiceInput(kUndercut, QObject::tr("Undercut"),
                  {{QStringLiteral("none"), QStringLiteral("None")},
                   {QStringLiteral("normal"), QStringLiteral("Normal")},
                   {QStringLiteral("short"), QStringLiteral("Short")}},
                  QStringLiteral("none"))
          .withHeading(QObject::tr("Thread undercut"))
          .withTooltip(hole ? QObject::tr("A recess past the thread's depth, from the standard tables")
                            : QObject::tr("A groove at an end of the thread, from the standard tables; Short is for holes"))
          .withVisible(offered)
          .withOnChange(startValues),
  };
  if (!hole) {
    inputs.append(choiceInput(kUndercutEnds, QObject::tr("Undercut Ends"),
                              {{QStringLiteral("end"), QStringLiteral("End")},
                               {QStringLiteral("start"), QStringLiteral("Start")},
                               {QStringLiteral("both"), QStringLiteral("Both")}},
                              QStringLiteral("end"))
                      .withTooltip(QObject::tr("Which ends get the groove; the start is where the thread location "
                                               "measures from"))
                      .withVisible(asked));
  }
  inputs += {
      choiceInput(kUndercutSize, QObject::tr("Undercut Size"),
                  {{QStringLiteral("default"), QStringLiteral("From Thread Size")},
                   {QStringLiteral("custom"), QStringLiteral("Custom")}},
                  QStringLiteral("default"))
          .withTooltip(QObject::tr("The thread size's row of the table, following it, or values of your own"))
          .withVisible(asked)
          .withOnChange(startValues),
      valueInput(kUndercutWidth, QObject::tr("Undercut Width"), ValueKind::Length, QStringLiteral("3 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The groove's whole width along the axis, its transition included"))
          .withVisible(given),
      valueInput(kUndercutDiameter, QObject::tr("Undercut Diameter"), ValueKind::Length, QStringLiteral("4.4 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The diameter of the groove's bottom"))
          .withVisible(given),
      valueInput(kUndercutRadius, QObject::tr("Undercut Radius"), ValueKind::Length, QStringLiteral("0.6 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The rounding of the bottom's corner at the groove's far end"))
          .withVisible(given),
      valueInput(kUndercutAngle, QObject::tr("Undercut Angle"), ValueKind::Angle, QStringLiteral("30") + QChar(0x00B0))
          .withTooltip(QObject::tr("The transition's angle to the axis on the thread's side"))
          .withVisible(given),
  };
  return inputs;
}

// Puts the undercut into a thread's definition (`def`: the thread
// feature's, or a tapped hole's `thread`), when asked for.
void insertUndercut(const CommandState& state, QJsonObject& def, bool hole) {
  if (!undercutAsked(state)) {
    return;
  }
  QJsonObject undercut;
  if (state.choice(kUndercut) == QStringLiteral("short")) {
    undercut.insert(QStringLiteral("form"), QStringLiteral("short"));
  }
  if (state.choice(kUndercutSize) == QStringLiteral("custom")) {
    undercut.insert(QStringLiteral("width"), state.expression(kUndercutWidth));
    undercut.insert(QStringLiteral("diameter"), state.expression(kUndercutDiameter));
    undercut.insert(QStringLiteral("radius"), state.expression(kUndercutRadius));
    undercut.insert(QStringLiteral("angle"), state.expression(kUndercutAngle));
  }
  if (!hole && state.choice(kUndercutEnds) != QStringLiteral("end")) {
    undercut.insert(QStringLiteral("ends"), state.choice(kUndercutEnds));
  }
  def.insert(kUndercut, undercut);
}

// Fills the undercut's inputs from a thread's definition (`def`, in
// `feature`).
void loadUndercut(const QJsonObject& def, const QJsonObject& feature, CommandState& state,
                  const CommandContext& context) {
  const QJsonValue value = def.value(kUndercut);
  const QJsonObject undercut = value.toObject();
  state.setChoice(kUndercut, !value.isObject() ? QStringLiteral("none")
                             : undercut.value(QStringLiteral("form")).toString() == QStringLiteral("short")
                                 ? QStringLiteral("short")
                                 : QStringLiteral("normal"));
  state.setChoice(kUndercutEnds, undercut.value(QStringLiteral("ends")).toString(QStringLiteral("end")));
  const bool custom = undercut.contains(QStringLiteral("width")) || undercut.contains(QStringLiteral("diameter")) ||
                      undercut.contains(QStringLiteral("radius")) || undercut.contains(QStringLiteral("angle"));
  state.setChoice(kUndercutSize, custom ? QStringLiteral("custom") : QStringLiteral("default"));
  loadValue(state, kUndercutWidth, undercut.value(QStringLiteral("width")), feature, context);
  loadValue(state, kUndercutDiameter, undercut.value(QStringLiteral("diameter")), feature, context);
  loadValue(state, kUndercutRadius, undercut.value(QStringLiteral("radius")), feature, context);
  loadValue(state, kUndercutAngle, undercut.value(QStringLiteral("angle")), feature, context);
}

// The undercut in a description: ` (undercut)`, ` (short undercut)`.
QString undercutText(const CommandState& state) {
  if (!undercutAsked(state)) {
    return QString();
  }
  return state.choice(kUndercut) == QStringLiteral("short") ? QStringLiteral(" (short undercut)")
                                                             : QStringLiteral(" (undercut)");
}

// A tapped hole's thread depth (mitcad#3136): over the whole wall, or a
// length of its own, measured from where the bore's wall starts (the
// hole's start, or below its counterbore, countersink or counterdrill); the
// hole's Depth stays the drill's. A stored offset (an import's) is kept
// and shown while the thread has a depth.
const QString kThreadFullWall = QStringLiteral("thread_full_wall");
const QString kThreadLength = QStringLiteral("thread_length");
const QString kThreadOffset = QStringLiteral("thread_offset");
const QString kThreadOffsetKept = QStringLiteral("thread_offset_kept");

QVector<InputDef> threadDepthInputs(const std::function<bool(const CommandState&)>& tapped) {
  const auto partial = [tapped](const CommandState& s) { return tapped(s) && !s.checked(kThreadFullWall); };
  return {
      checkInput(kThreadFullWall, QObject::tr("Full Wall"), true)
          .withTooltip(QObject::tr("Thread the whole wall of the bore, or only to a thread depth of its own"))
          .withVisible(tapped),
      valueInput(kThreadLength, QObject::tr("Thread Depth"), ValueKind::Length, QStringLiteral("10 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("From where the bore's wall starts, below any counterbore or countersink"))
          .withVisible(partial),
      valueInput(kThreadOffset, QObject::tr("Thread Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far below where the bore's wall starts the thread begins"))
          .withVisible([partial](const CommandState& s) { return partial(s) && s.checked(kThreadOffsetKept); }),
  };
}

// ---------------------------------------------------------------------------
// Clearance holes and recesses by screw size (mitcad#903, mitcad#980):
// HoleSizes.hpp.

// A new Hole Tap Type: a tapered pipe thread's tap drill, and the size's
// values in every field again (but expressions).
void startTap(CommandState& state, const CommandContext& model) {
  startTapDrill(state, model);
  followSizeAgain(state, model);
}

// ---------------------------------------------------------------------------
// Press-fit holes for printed parts (mitcad#1517): Hole Tap Type Press
// Fit, a hex or square hole or crush ribs whose flats or tips lie the
// Interference (the printed fit press_fit_interference) under the
// Diameter, the pin's; a simple hole with a flat bottom.
const QString kPressFit = QStringLiteral("press_fit");
const QString kPressShape = QStringLiteral("press_shape");
const QString kInterference = QStringLiteral("interference");
const QString kRibs = QStringLiteral("ribs");
const QString kRibHeight = QStringLiteral("rib_height");
const QString kPressAngle = QStringLiteral("press_angle");

const QVector<QPair<QString, QString>> kPressShapes{{QStringLiteral("hex"), QStringLiteral("Hex")},
                                                    {QStringLiteral("square"), QStringLiteral("Square")},
                                                    {QStringLiteral("crush_ribs"), QStringLiteral("Crush Ribs")}};

bool pressFit(const CommandState& state) { return state.choice(QStringLiteral("tap")) == kPressFit; }

// The diameter's own tolerance (mitcad#8219), kept in the state as the
// model's `diameter_tolerance`; empty without one.
const QString kDiameterTolerance = QStringLiteral("diameter_tolerance");

// Whether the hole's callout writes its diameter, so that it may have a
// tolerance: not a tapped or a press-fit hole's, nor one that is there.
bool tolerancedDiameter(const CommandState& state) {
  const QString tap = state.choice(QStringLiteral("tap"));
  return tap != QStringLiteral("tapped") && !pressFit(state) && !existingNutPocket(state);
}

// ± beside Diameter: the annotations' tolerance dialog in the design's unit.
void askDiameterTolerance(CommandState& state, const CommandContext& context) {
  const QJsonObject now = state.object(kDiameterTolerance);
  const std::optional<QJsonValue> chosen = askAnnotationTolerance(
      QApplication::activeWindow(), now.isEmpty() ? QJsonValue() : QJsonValue(now), false,
      QObject::tr("Diameter %1").arg(state.text(QStringLiteral("diameter")).trimmed()), context.lengthUnit());
  if (chosen) {
    state.setObject(kDiameterTolerance, chosen->toObject());
  }
}

bool crushRibs(const CommandState& state) {
  return pressFit(state) && state.choice(kPressShape) == QStringLiteral("crush_ribs");
}

// The press fit's inputs, shown for Hole Tap Type Press Fit. Interference
// and Ribs are texts of their own (mitcad#7947): not the inspection's
// overlap, nor a wing's or a boss's ribs.
QVector<InputDef> pressFitInputs() {
  return {
      choiceInput(kPressShape, QObject::tr("Press Fit Shape"), kPressShapes, QStringLiteral("hex"))
          .withTooltip(QObject::tr("Hex or Square: flats grip the pin; Crush Ribs: ribs the pin crushes, for parts assembled once"))
          .withVisible(pressFit),
      valueInput(kInterference, QObject::tr("Interference", "press fit"), ValueKind::Length, QStringLiteral("0.1 mm"))
          .withPrintedFit(QStringLiteral("hole"))
          .withTooltip(QObject::tr("How much smaller than the Diameter, on the diameter, the flats or the ribs' "
                                   "tips are"))
          .withVisible(pressFit),
      valueInput(kRibs, QObject::tr("Ribs", "crush ribs"), ValueKind::Unitless, QStringLiteral("3"))
          .withStepMinimum(3.0)
          .withTooltip(QObject::tr("The number of crush ribs, evenly spaced round the bore"))
          .withVisible(crushRibs),
      valueInput(kRibHeight, QObject::tr("Rib Height"), ValueKind::Length, QStringLiteral("0.3 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far each rib stands out of the bore; the bore is the tips' diameter plus "
                                   "twice this"))
          .withVisible(crushRibs),
      valueInput(kPressAngle, QObject::tr("Rotation"), ValueKind::Angle, QStringLiteral("0") + QChar(0x00B0))
          .withTooltip(QObject::tr("The shape turned about the hole's axis"))
          .withVisible(pressFit),
  };
}

// The press fit in a hole's definition.
QJsonObject pressFitOf(const CommandState& state) {
  QJsonObject fit{{QStringLiteral("shape"), state.choice(kPressShape)},
                  {kInterference, state.expression(kInterference)}};
  if (crushRibs(state)) {
    fit.insert(kRibs, state.expression(kRibs));
    fit.insert(kRibHeight, state.expression(kRibHeight));
  }
  if (nonZero(state, kPressAngle)) {
    fit.insert(QStringLiteral("angle"), state.expression(kPressAngle));
  }
  return fit;
}

// Choosing Press Fit offers the printed fit in Interference, as a new
// hole's field starts with it (withPrintedFit), also in a hole being
// edited, whose field starts at the plain default: a value typed in it
// stays. Typing the name would open the field's suggestions, whose Enter
// creates a parameter rather than confirming the hole.
const QString kPressFitInterference = QStringLiteral("press_fit_interference");

void offerPrintedFit(CommandState& state) {
  if (!pressFit(state)) {
    return;
  }
  const QString text = state.text(kInterference).trimmed();
  if (!text.isEmpty() && text != QStringLiteral("0.1 mm")) {
    return;
  }
  state.setText(kInterference, kPressFitInterference);
  state.setValue(kInterference, std::numeric_limits<double>::quiet_NaN());
  qDebug().noquote() << QStringLiteral("Hole interference: the printed fit %1").arg(kPressFitInterference);
}

// Fills the press fit's inputs from a hole's `press_fit`.
void loadPressFit(const QJsonObject& fit, const QJsonObject& feature, CommandState& state,
                  const CommandContext& context) {
  state.setChoice(QStringLiteral("tap"), kPressFit);
  state.setChoice(kPressShape, str(fit, "shape"));
  loadValue(state, kInterference, fit.value(kInterference), feature, context);
  loadValue(state, kRibs, fit.value(kRibs), feature, context);
  loadValue(state, kRibHeight, fit.value(kRibHeight), feature, context);
  loadValue(state, kPressAngle, fit.value(QStringLiteral("angle")), feature, context);
}

// The Thread panel's fit of its faces to the thread (mitcad#1632): what
// the previews said of the faces that do not fit (`thread_fits`, the fits
// a preview with fit_faces made, `fitted`, and what it left, `fit_left`),
// kept by previewReported; the hidden choice the note's button sets; the
// choice of what a fit does with a named parameter other places use.
const QString kFitReport = QStringLiteral("fit_report");
const QString kFitFaces = QStringLiteral("fit_faces");
const QString kFitShared = QStringLiteral("fit_shared");
const QString kFitEditing = QStringLiteral("fit_editing");

bool fitting(const CommandState& state) { return state.choice(kFitFaces) == QStringLiteral("fit"); }

QJsonArray fitMisses(const CommandState& state) {
  return state.object(kFitReport).value(QStringLiteral("thread_fits")).toArray();
}

// Whether the faces that do not fit are holes (else shafts).
bool fitInternal(const CommandState& state) {
  const QJsonArray misses = fitMisses(state);
  return misses.isEmpty() || misses.first().toObject().value(QStringLiteral("internal")).toBool(true);
}

// The named parameter a fit would ask about, if any.
QString fitChoice(const CommandState& state) {
  for (const QJsonValue& miss : fitMisses(state)) {
    const QString parameter =
        miss.toObject().value(QStringLiteral("choice")).toObject().value(QStringLiteral("parameter")).toString();
    if (!parameter.isEmpty()) {
      return parameter;
    }
  }
  return QString();
}

// Keeps what a preview's report says of the faces that do not fit. A
// preview that fitted them has none: the faces seen before stay, for the
// note and the shared parameter's choice. True when it changed, so that the
// panel shows its note row again.
bool keepFitReport(QJsonObject& report, CommandState& state) {
  QJsonObject kept = state.object(kFitReport);
  const QJsonArray misses = report.value(QStringLiteral("thread_fits")).toArray();
  const QJsonArray fitted = report.value(QStringLiteral("fitted")).toArray();
  if (!fitting(state) || !misses.isEmpty() || fitted.isEmpty()) {
    kept.insert(QStringLiteral("thread_fits"), misses);
  }
  kept.insert(QStringLiteral("fitted"), fitted);
  kept.insert(QStringLiteral("fit_left"), report.value(QStringLiteral("fit_left")).toArray());
  // The note row follows the report: a changed report shows the inputs
  // again (the preview, computed already, comes from the cache).
  const bool changed = kept != state.object(kFitReport);
  state.setObject(kFitReport, kept);
  return changed;
}

// The note's button: Fit the Hole to the Thread while a face does not fit
// and something Auto Fix can change sets it, Keep the Hole once fitted.
// None while a thread is edited (Auto Fix in the timeline fits it then).
InputNote fitNote(const CommandState& state) {
  InputNote note;
  if (state.checked(kFitEditing)) {
    return note;
  }
  const bool hole = fitInternal(state);
  if (fitting(state)) {
    note.actions = {hole ? QObject::tr("Keep the Hole") : QObject::tr("Keep the Shaft")};
    return note;
  }
  for (const QJsonValue& miss : fitMisses(state)) {
    if (miss.toObject().value(QStringLiteral("fixable")).toBool()) {
      note.actions = {hole ? QObject::tr("Fit the Hole to the Thread") : QObject::tr("Fit the Shaft to the Thread")};
      break;
    }
  }
  return note;
}

void fitNoteAction(int, const CommandState& state, const CommandContext& context) {
  auto* host = const_cast<DocumentHost*>(dynamic_cast<const DocumentHost*>(&context));
  const QString value = fitting(state) ? QStringLiteral("keep") : QStringLiteral("fit");
  if (host == nullptr || !host->chooseInCommand(QStringLiteral("solid.thread"), kFitFaces, value)) {
    qInfo().noquote() << QStringLiteral("Thread: the fit was not taken");
  }
}

// What the panel says under its inputs once the faces are fitted: what
// was changed (the model's words), and why a face was not fitted. Before
// the fit the model's warning says in words what the face's diameter and
// the thread's are (the panel's message) and the note row offers the fit.
// Each of the model's texts is translated as the model gave it: with its
// capital and full stop, or inside "Not fitted", it matches no template
// (mitcad#7742).
QString fitText(const CommandState& state, const CommandContext&) {
  if (!fitting(state)) {
    return QString();
  }
  const QJsonObject kept = state.object(kFitReport);
  QStringList lines;
  for (const QJsonValue& fit : kept.value(QStringLiteral("fitted")).toArray()) {
    QString message = modelMessage(fit.toObject().value(QStringLiteral("message")).toString());
    if (!message.isEmpty()) {
      message[0] = message[0].toUpper();
      lines.append(message + QLatin1Char('.'));
    }
  }
  for (const QJsonValue& value : kept.value(QStringLiteral("fit_left")).toArray()) {
    const QString reason = modelMessage(value.toObject().value(QStringLiteral("reason")).toString());
    if (!reason.isEmpty()) {
      lines.append(QObject::tr("Not fitted: %1.").arg(reason));
    }
  }
  return lines.join(QLatin1Char('\n'));
}

// ---------------------------------------------------------------------------
// Print shapes for holes printed lying (mitcad#1515): Print Shape Round,
// Teardrop or Flat Roof, whose Roof Sag is the printed fit hole_roof_sag.
// The model points the roof away from the print bed face, up the design's
// Z when no body the hole cuts has one; the panel offers it on every hole
// that can have one, with or without a print bed face (mitcad#1744).
const QString kPrintShape = QStringLiteral("print_shape");
const QString kRoofSag = QStringLiteral("roof_sag");
const QString kRound = QStringLiteral("round");
const QString kFlatRoof = QStringLiteral("flat_roof");

const QVector<QPair<QString, QString>> kPrintShapes{{kRound, QStringLiteral("Round")},
                                                    {QStringLiteral("teardrop"), QStringLiteral("Teardrop")},
                                                    {kFlatRoof, QStringLiteral("Flat Roof")}};

// Print Shape: on every hole but a press fit, a modelled or tapering
// thread and a tapered hole, which the model cuts as they are and refuses
// a print shape for (HoleDef::validate in core/model/src/features/hole.rs).
bool printShapeOffered(const CommandState& state) {
  const bool tapped = state.choice(QStringLiteral("tap")) == QStringLiteral("tapped");
  const bool roundThread = tapped && (state.checked(QStringLiteral("modeled")) || tapers(state));
  const bool tapered = !tapped && nonZero(state, QStringLiteral("taper"));
  return !pressFit(state) && !nutPocket(state) && !roundThread && !tapered;
}

bool flatRoof(const CommandState& state) { return printShapeOffered(state) && state.choice(kPrintShape) == kFlatRoof; }

// Choosing Flat Roof offers the printed fit in Roof Sag also in a hole being
// edited, as offerPrintedFit does for a press fit; a value typed stays.
const QString kHoleRoofSag = QStringLiteral("hole_roof_sag");

void offerRoofSag(CommandState& state, const CommandContext&) {
  if (!flatRoof(state)) {
    return;
  }
  const QString text = state.text(kRoofSag).trimmed();
  if (!text.isEmpty() && text != QStringLiteral("0.4 mm")) {
    return;
  }
  state.setText(kRoofSag, kHoleRoofSag);
  state.setValue(kRoofSag, std::numeric_limits<double>::quiet_NaN());
  qDebug().noquote() << QStringLiteral("Hole roof sag: the printed fit %1").arg(kHoleRoofSag);
}

// The print shape's inputs.
QVector<InputDef> printShapeInputs() {
  return {
      choiceInput(kPrintShape, QObject::tr("Print Shape"), kPrintShapes, kRound)
          .withTooltip(QObject::tr("The roof points away from the print bed face, or to +Z if none is set; see Set as "
                                   "Print Bed Face"))
          .withOnChange(offerRoofSag)
          .withVisible(printShapeOffered),
      valueInput(kRoofSag, QObject::tr("Roof Sag"), ValueKind::Length, QStringLiteral("0.4 mm"))
          .withPrintedFit(QStringLiteral("hole"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How far above the hole's circle the flat roof is printed, so that its bridge "
                                   "sags onto it"))
          .withVisible(flatRoof),
  };
}

// A hole across components (mitcad#2160): made in a component that has
// components placed in it, the hole cuts across them with a scope, as an
// extrusion's cut (mitcad#200), which the Affected components list edits;
// it may drill an occurrence of a linked or multiply placed component there
// only (mitcad#2131). The components that have components in them, kept
// when the panel opens.
const QString kCutAssemblies = QStringLiteral("cut_assemblies");
// An edited hole that has a scope keeps it, wherever its component is.
const QString kScopeStored = QStringLiteral("cut_scope_stored");

// The component the hole goes into: where the placement goes (a pick may
// activate the picked body's component, mitcad#1634), else its scope's.
QString holeComponent(const CommandState& state) {
  const QString placed = placedComponent(state).first;
  return placed.isEmpty() ? state.object(QStringLiteral("cut_scope"))
                                .value(QStringLiteral("context"))
                                .toObject()
                                .value(QStringLiteral("component"))
                                .toString(QStringLiteral("C0"))
                          : placed;
}

// Whether the hole cuts with its scope: not one saved with Objects to Cut or
// without a scope (its own component's bodies), not in a component without
// components (a part: its own bodies, as before), and not one whose thread
// the model cuts as a solid of its own (modelled or tapering), which it
// refuses with a scope.
bool holeScoped(const CommandState& state) {
  if (state.object(QStringLiteral("cut_scope")).isEmpty() || state.checked(QStringLiteral("cut_scope_legacy"))) {
    return false;
  }
  if (state.choice(QStringLiteral("tap")) == QStringLiteral("tapped") &&
      (state.checked(QStringLiteral("modeled")) || tapers(state))) {
    return false;
  }
  return state.checked(kScopeStored) ||
         state.object(kCutAssemblies).value(QStringLiteral("components")).toArray().contains(
             QJsonValue(holeComponent(state)));
}

// The components that have components in them, for holeScoped.
void keepAssemblies(CommandState& state, const CommandContext& model) {
  try {
    const QJsonObject components = model.queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
    state.setObject(kCutAssemblies, {{QStringLiteral("components"), assemblyComponents(components)}});
  } catch (const std::exception&) {
    state.setObject(kCutAssemblies, {});
  }
}

// The walls a hole leaves in sheet metal where it is not square to it
// (mitcad#3377, the model's `sheet_walls`, as an Extrude cut's,
// mitcad#3088): square to the sheet's faces (a new hole's default), the
// hole's own, or, for a hole saved before the choice, square in the bends
// only (the field left out), offered only there. The labels are in
// ExtrudeCommands.cpp's catalogue.
const QString kHoleSheetWalls = QStringLiteral("sheet_walls");
const QString kHoleWallsBends = QStringLiteral("bends");
const QString kHoleWallsSavedBefore = QStringLiteral("sheet_walls_saved_before");
const QString kHoleHasSheets = QStringLiteral("design_has_sheets");
const Choices kHoleWalls = {{QStringLiteral("square"), QStringLiteral("Square to Sheet")},
                            {QStringLiteral("cutter"), QStringLiteral("Cutter's Walls")},
                            {kHoleWallsBends, QStringLiteral("Square in Bends Only")}};

// Whether the design has sheet metal bodies, for the Sheet Walls row.
bool holeDesignHasSheets(const CommandContext& model) {
  try {
    return !model.queryArray(QStringLiteral("sheet_bodies")).isEmpty();
  } catch (const std::exception&) {
    return false;
  }
}

// ---------------------------------------------------------------------------
// User presets (mitcad#3865, HolePresets.hpp): the User Preset row at the
// panel's top, choosing one fills the panel from it (the placement and
// the bodies stay), and its buttons Save Preset…, Rename Preset… and
// Delete Preset, kept in the user's profile.
const QString kHolePreset = QStringLiteral("hole_preset");
const QString kHolePresetActions = QStringLiteral("hole_preset_actions");
// (No preset's name: names never start with "__", holePresetNameProblem.)
const QString kNoPreset = QStringLiteral("__none");

[[maybe_unused]] constexpr const char* kPresetChoiceLabels[] = {QT_TRANSLATE_NOOP("Choice", "None"),
                                                                QT_TRANSLATE_NOOP("Choice", "Heat-Set Insert")};
// Hole Tap Type Rivet Nut (mitcad#4346).
[[maybe_unused]] constexpr const char* kRivetNutChoiceLabels[] = {QT_TRANSLATE_NOOP("Choice", "Rivet Nut")};

using PresetFields = std::shared_ptr<const QVector<HolePresetField>>;

// A preset chosen by the panel's own buttons (saved or renamed): shown,
// not applied again over what the panel holds.
QString& quietPresetChoice() {
  static QString quiet;
  return quiet;
}

bool presetChosen(const CommandState& state) {
  const QString name = state.choice(kHolePreset);
  return !name.isEmpty() && name != kNoPreset;
}

// "None" in the interface language, each preset's name as saved
// (mitcad#3934, holePresetChoices).
Choices presetChoices() {
  QSettings settings;
  return holePresetChoices(HolePresetStore(settings).names(), kNoPreset);
}

// The preset of a state: its choices and values, an extent up to an
// object left out (the object is the design's).
QJsonObject holeStatePreset(const CommandState& state, const QVector<HolePresetField>& fields) {
  QJsonObject preset = holePresetOf(state, fields);
  QJsonObject choices = preset.value(QStringLiteral("choices")).toObject();
  if (choices.value(QStringLiteral("extent")).toString() == QStringLiteral("to_object")) {
    choices.remove(QStringLiteral("extent"));
    preset.insert(QStringLiteral("choices"), choices);
  }
  return preset;
}

// Choosing a preset fills the panel from it; nothing is committed.
void applyChosenPreset(CommandState& state, const CommandContext& model, const PresetFields& fields) {
  const QString name = state.choice(kHolePreset);
  const bool quiet = !quietPresetChoice().isEmpty() && name == quietPresetChoice();
  quietPresetChoice().clear();
  if (quiet || !presetChosen(state)) {
    return;
  }
  QSettings settings;
  const QJsonObject preset = HolePresetStore(settings).preset(name);
  if (preset.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Hole preset %1: not found").arg(name);
    return;
  }
  const QStringList set = applyHolePreset(preset, *fields, state, model);
  markApplied(state, model);
  QStringList shown;
  for (const QString& id : set) {
    const QString text = state.text(id);
    shown << (text.isEmpty() ? QStringLiteral("%1=%2").arg(id, state.choice(id)) : QStringLiteral("%1=%2").arg(id, text));
  }
  qDebug().noquote() << QStringLiteral("Hole preset %1 applied: %2").arg(name, shown.join(QStringLiteral(", ")));
}

// The row of buttons under User Preset: Save Preset…, and with a preset
// chosen Rename Preset… and Delete Preset; small icons, which fit a
// narrow panel, each named by its tooltip.
InputNote presetNote(const CommandState& state) {
  InputNote note;
  note.actions << QObject::tr("Save Preset…");
  note.icons << QStringLiteral("save");
  if (presetChosen(state)) {
    note.actions << QObject::tr("Rename Preset…") << QObject::tr("Delete Preset");
    note.icons << QStringLiteral("edit") << QStringLiteral("delete");
  }
  return note;
}

// Shows a preset's name in the User Preset row without applying it again.
void showPreset(const CommandState& state, const CommandContext& context, const QString& name) {
  auto* host = const_cast<DocumentHost*>(dynamic_cast<const DocumentHost*>(&context));
  if (host == nullptr) {
    return;
  }
  if (name != kNoPreset && name != state.choice(kHolePreset)) {
    quietPresetChoice() = name;
  }
  if (!host->chooseInCommand(QStringLiteral("solid.hole"), kHolePreset, name)) {
    quietPresetChoice().clear();
  }
}

// Asks for a preset's name until one can be used, or Cancel (empty).
QString askPresetName(const QString& title, const QString& start, const QStringList& names, const QString& renaming) {
  QString name = start;
  for (;;) {
    bool ok = false;
    name = QInputDialog::getText(QApplication::activeWindow(), title, QObject::tr("Name"), QLineEdit::Normal, name, &ok)
               .trimmed();
    if (!ok) {
      return {};
    }
    const QString problem = holePresetNameProblem(name, names, renaming);
    if (problem.isEmpty()) {
      return name;
    }
    qInfo().noquote() << QStringLiteral("Hole preset name refused: %1").arg(logname::text(problem));
    QMessageBox::information(QApplication::activeWindow(), title, problem);
  }
}

void presetAction(int action, const CommandState& state, const CommandContext& context, const PresetFields& fields) {
  QSettings settings;
  HolePresetStore store(settings);
  const QStringList names = store.names();
  const QString chosen = presetChosen(state) ? state.choice(kHolePreset) : QString();
  if (action == 0) {
    // Save Preset…: a new name, or the chosen preset's to replace it.
    const QString start = !chosen.isEmpty() ? chosen : QObject::tr("Hole preset %1").arg(names.size() + 1);
    QString name;
    for (;;) {
      bool ok = false;
      name = QInputDialog::getText(QApplication::activeWindow(), QObject::tr("Save Preset"), QObject::tr("Name"),
                                   QLineEdit::Normal, start, &ok)
                 .trimmed();
      if (!ok) {
        return;
      }
      // Saving under the chosen preset's name replaces it, after asking.
      const auto same = std::find_if(names.cbegin(), names.cend(), [&name](const QString& other) {
        return other.compare(name, Qt::CaseInsensitive) == 0;
      });
      if (same == names.cend()) {
        const QString problem = holePresetNameProblem(name, names);
        if (problem.isEmpty()) {
          break;
        }
        qInfo().noquote() << QStringLiteral("Hole preset name refused: %1").arg(logname::text(problem));
        QMessageBox::information(QApplication::activeWindow(), QObject::tr("Save Preset"), problem);
        continue;
      }
      name = *same;
      if (QMessageBox::question(QApplication::activeWindow(), QObject::tr("Save Preset"),
                                QObject::tr("Replace the preset \"%1\" with the panel's settings?").arg(name)) ==
          QMessageBox::Yes) {
        break;
      }
    }
    const QJsonObject preset = holeStatePreset(state, *fields);
    store.save(name, preset);
    qDebug().noquote() << QStringLiteral("Hole preset saved: %1 (%2 values, %3 choices)")
                              .arg(name)
                              .arg(preset.value(QStringLiteral("values")).toObject().size())
                              .arg(preset.value(QStringLiteral("choices")).toObject().size());
    showPreset(state, context, name);
  } else if (action == 1 && !chosen.isEmpty()) {
    const QString name = askPresetName(QObject::tr("Rename Preset"), chosen, names, chosen);
    if (name.isEmpty() || name == chosen) {
      return;
    }
    if (!store.rename(chosen, name)) {
      qInfo().noquote() << QStringLiteral("Hole preset %1: not renamed").arg(chosen);
      return;
    }
    qDebug().noquote() << QStringLiteral("Hole preset renamed: %1 to %2").arg(chosen, name);
    showPreset(state, context, name);
  } else if (action == 2 && !chosen.isEmpty()) {
    store.remove(chosen);
    qDebug().noquote() << QStringLiteral("Hole preset deleted: %1").arg(chosen);
    showPreset(state, context, kNoPreset);
  }
}

// A hole's fits as the Fit input shows them (mitcad#3938): the model's
// titles (Fine, Normal, Coarse; Close and Loose of inch screws) in the
// interface language. The medium fit's Normal is looked up with a
// disambiguation of its own (mitcad#5197): the Normal of the choices
// without one is a direction normal to a face or a curve, a different word
// in many languages.
Choices shownFits(Choices fits) {
  for (auto& fit : fits) {
    if (fit.second == QStringLiteral("Normal")) {
      fit.second = QCoreApplication::translate("Choice", "Normal",
                                               "A hole's fit: the medium one, between Fine and Coarse");
    } else {
      fit.second = shownLabel({}, fit.second);
    }
  }
  return fits;
}

} // namespace

// ---------------------------------------------------------------------------
// Hole

CommandDef holeCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.hole");
  def.name = QObject::tr("Hole");
  def.icon = QStringLiteral("hole");
  def.tooltip = QObject::tr("Drilled holes: simple, counterbore, countersink or counterdrill, tapped or not");
  def.shortcut = QKeySequence(Qt::Key_H);
  def.keywords = {QStringLiteral("drill"), QStringLiteral("tap"), QStringLiteral("counterbore"),
                  QStringLiteral("countersink"), QStringLiteral("counterdrill"), QStringLiteral("taper"),
                  QStringLiteral("clearance"), QStringLiteral("press fit"), QStringLiteral("hex"),
                  QStringLiteral("crush ribs"), QStringLiteral("teardrop"), QStringLiteral("flat roof")};
  def.featureType = QStringLiteral("hole");
  // Repeat keeps the size fields typed at the OK typed, and only those
  // (mitcad#1845); the others follow the size, the thread, again.
  def.repeatState = typedState();
  const auto tapped = choiceIs(QStringLiteral("tap"), QStringLiteral("tapped"));
  // (A press-fit hole is a simple one, mitcad#1517.)
  const auto type = [](const char* kind) {
    return [is = choiceIs(QStringLiteral("type"), QString::fromLatin1(kind))](const CommandState& s) {
      return is(s) && !pressFit(s);
    };
  };
  // One hole where a pick puts it (mitcad#656, PlaceInputs.hpp): on a face
  // at distances from two of its edges, at a point, or into a shaft or a
  // hole along its axis. The hole has its own Flip, on the Placement line.
  PlacePanel place;
  place.command = def.name;
  place.along = false;
  place.offered = choiceIs(QStringLiteral("placement"), QStringLiteral("face"));
  def.inputs = {
      // User presets (mitcad#3865): first, so that Repeat's later inputs
      // are set again after the preset's reaction.
      choiceInput(kHolePreset, QObject::tr("User Preset"), {}, kNoPreset)
          .withTooltip(QObject::tr("Saved hole settings; choosing one fills the panel and keeps the placement"))
          .withChoices([](const CommandState&) { return presetChoices(); }),
      noteInput(kHolePresetActions, presetNote, nullptr).withFieldColumn(),
      choiceInput(QStringLiteral("placement"), QObject::tr("Placement"), {}, QStringLiteral("face"))
          .withTooltip(QObject::tr("By Pick: where Place On puts it, on a face, a point or a shaft. From Sketch: "
                                   "at sketch points"))
          .withChoices([](const CommandState& state) {
            // A face hole of several positions made before keeps them; a
            // hole at distances from edges, on a plane or along a shaft
            // keeps its placement (mitcad#733). The labels in the
            // interface language (HoleChoices.hpp, mitcad#3938).
            return holePlacementChoices(!state.object(kKept).isEmpty(), keptType(state));
          })
          .withOnChange([](CommandState& state, const CommandContext& model) {
            updatePocketSeat(state, model);
            followStartBody(state, model); // (From Sketch's Start Object, mitcad#6134)
          }),
      // Beside the placement (mitcad#656), on a face or from a sketch.
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withBesidePrevious(),
      // A kept placement's distances (mitcad#733).
      valueInput(kOffset1, QObject::tr("Edge Offset 1"), ValueKind::Length, QStringLiteral("10 mm"))
          .withTooltip(QObject::tr("The hole's distance from the line of the first edge"))
          .withVisible(keptIs(QStringLiteral("face_offsets"))),
      valueInput(kOffset2, QObject::tr("Edge Offset 2"), ValueKind::Length, QStringLiteral("10 mm"))
          .withTooltip(QObject::tr("The hole's distance from the line of the second edge"))
          .withVisible(keptIs(QStringLiteral("face_offsets"))),
      valueInput(kShaftOffset, QObject::tr("Offset"), ValueKind::Length, QStringLiteral("10 mm"))
          .withTooltip(QObject::tr("The hole's distance from the plane it is measured from, along the shaft"))
          .withVisible(keptIs(QStringLiteral("cylinder_offset"))),
  };
  auto placeFields = placeInputs(place);
  const auto picked = placeFields.first().onPick;
  const auto changed = placeFields.first().onChange;
  // Several holes by clicks on one face (mitcad#4777, kMorePoints): Ctrl +
  // click (Cmd on macOS) on the face of the hole placed adds the next one,
  // on a hole placed takes it out; a plain click places one hole; Shift +
  // click places at once (mitcad#451), the last of the holes added.
  placeFields.first().withOnPick([picked, place](const SelectionItem& item, CommandState& state,
                                                 const CommandContext& model) {
    const Qt::KeyboardModifiers keys = model.pointerModifiers();
    const bool several = state.object(kEditedHole).isEmpty();
    const bool ctrl = several && keys.testFlag(Qt::ControlModifier) && !keys.testFlag(Qt::ShiftModifier);
    const bool shift = keys.testFlag(Qt::ShiftModifier) && !keys.testFlag(Qt::ControlModifier);
    QJsonArray more = morePoints(state);
    // Off the face of the holes (another face, another body, a point;
    // mitcad#4873): no hole can go there, and the holes placed stay as they
    // are, Place On on their face (the selection has the item clicked
    // already; the face before is Place On's own record). The pointer's
    // marker said so (hoverMarker).
    const SelectionItem held = placeHeldItem(state);
    if (ctrl && bodyFaceItem(held) && offHolesFace(item, held)) {
      state.setItems(QStringLiteral("at"), Selection{held});
      qInfo().noquote() << QStringLiteral("Hole Place On: Ctrl+click off the face of the holes, %1 hole(s) kept")
                               .arg(more.size() + 1);
      return;
    }
    const QJsonObject before = atOf(state, model, place);
    const std::optional<PlaneFrame> was =
        onBodyFace(before) ? placeFrame(state, model, place) : std::optional<PlaneFrame>();
    if (ctrl && was && item.kind == SelectKind::Face && item.at) {
      const gp_Pnt click((*item.at)[0], (*item.at)[1], (*item.at)[2]);
      const double near = nearHole(state, model, click);
      for (qsizetype i = 0; i < more.size(); ++i) {
        if (pointOfJson(more.at(i).toObject().value(QStringLiteral("point"))).Distance(click) <= near) {
          more.removeAt(i);
          setMorePoints(state, more);
          qDebug().noquote() << QStringLiteral("Hole Place On: Ctrl+click takes out hole %1, %2 hole(s)")
                                    .arg(i + 1)
                                    .arg(more.size() + 1);
          updatePocketSeat(state, model);
          return;
        }
      }
      if (was->origin.Distance(click) <= near) {
        if (more.isEmpty()) {
          clearPlace(state);
          state.setItems(QStringLiteral("at"), Selection());
          qDebug().noquote() << QStringLiteral("Hole Place On: Ctrl+click takes out the hole, none placed");
          updatePocketSeat(state, model);
          return;
        }
        // The hole placed before it is Place On's again, where it was.
        const gp_Pnt last = pointOfJson(more.last().toObject().value(QStringLiteral("point")));
        more.removeLast();
        setMorePoints(state, more);
        SelectionItem again = item;
        again.at = std::array<double, 3>{last.X(), last.Y(), last.Z()};
        picked(again, state, model);
        qDebug().noquote() << QStringLiteral("Hole Place On: Ctrl+click takes out the hole placed last, %1 hole(s)")
                                  .arg(more.size() + 1);
        updatePocketSeat(state, model);
        return;
      }
    }
    // Its distances as numbers and the ways they are measured, for its
    // dimensions once it is no longer the last (mitcad#4873).
    const QJsonObject numbers = was ? atOf(state, model, place, true) : QJsonObject();
    const std::optional<std::pair<gp_Dir, gp_Dir>> sides =
        was ? placeSides(state, place) : std::optional<std::pair<gp_Dir, gp_Dir>>();
    picked(item, state, model);
    const QJsonObject after = atOf(state, model, place);
    const bool sameFace = onBodyFace(before) && onBodyFace(after) &&
                          after.value(QStringLiteral("face")) == before.value(QStringLiteral("face"));
    if (was && sameFace && item.kind == SelectKind::Face && (ctrl || (shift && !more.isEmpty()))) {
      more.append(morePoint(before, numbers, sides, was->origin));
      setMorePoints(state, more);
      qDebug().noquote() << QStringLiteral("Hole Place On: %1+click adds a hole, %2 hole(s)")
                                .arg(ctrl ? QStringLiteral("Ctrl") : QStringLiteral("Shift"))
                                .arg(more.size() + 1);
    } else if (!more.isEmpty() && (item.kind == SelectKind::Face || !sameFace)) {
      setMorePoints(state, QJsonArray());
      qDebug().noquote() << QStringLiteral("Hole Place On: a click places one hole");
    }
    updatePocketSeat(state, model);
  }).withOnChange([changed](CommandState& state, const CommandContext& model) {
    changed(state, model);
    // Place On emptied: no holes stay.
    if (state.items(QStringLiteral("at")).isEmpty()) {
      setMorePoints(state, QJsonArray());
    }
    updatePocketSeat(state, model);
  }).withShiftClickApplies()
    .withRowNote([place](const CommandState& state, const CommandContext& model) {
      // What Ctrl + click does, on the face of a body (mitcad#4777).
      if (!state.object(kEditedHole).isEmpty() || placeForm(state, place) != PlaceForm::Face ||
          !onBodyFace(atOf(state, model, place))) {
        return QString();
      }
      const int count = static_cast<int>(morePoints(state).size()) + 1;
      return count > 1 ? QObject::tr("%n holes; %1 + click on the face adds one or takes one out", nullptr, count)
                             .arg(ctrlKeyText())
                       : QObject::tr("%1 + click on the face adds another hole").arg(ctrlKeyText());
    });
  def.inputs += placeFields;
  // Each hole placed before the last with its two distances in the view
  // (mitcad#4873, kMoreDistances): dimensions from the edges it was placed
  // from, with value boxes, as the last hole's; never rows of the panel.
  const auto moreDistance = [](int which) {
    return [which](const CommandState& row, const CommandContext&) -> std::optional<Manipulator> {
      const CommandState whole = row.whole();
      const int index = row.rowIndex();
      const QJsonArray more = morePoints(whole);
      if (whole.choice(QStringLiteral("placement")) != QStringLiteral("face") ||
          !whole.object(kEditedHole).isEmpty() || index < 0 || index >= more.size()) {
        return std::nullopt;
      }
      const QJsonObject placed = more.at(index).toObject();
      const std::optional<gp_Dir> side =
          dirOfJson(placed.value(which == 0 ? QStringLiteral("s1") : QStringLiteral("s2")));
      const double value = row.value(which == 0 ? kMoreDistance1 : kMoreDistance2);
      if (!side || !std::isfinite(value)) {
        return std::nullopt;
      }
      // From its reference line to the hole, as Place On's dimensions.
      const gp_Pnt hole = pointOfJson(placed.value(QStringLiteral("point")));
      Manipulator m = arrow(hole.Translated(-gp_Vec(*side) * value), *side);
      m.valueBox = true;
      m.valueScale = false;
      return m;
    };
  };
  def.inputs.append(
      listInput(kMoreDistances, QObject::tr("Holes"),
                {valueInput(kMoreDistance1, QObject::tr("Distance 1"), ValueKind::Length, QStringLiteral("0 mm"))
                     .withTooltip(QObject::tr("The hole's distance from the line of the first edge"))
                     .withManipulator(moreDistance(0))
                     .withViewBoxWhenHidden()
                     .withOnChange(moreDistancesChanged),
                 valueInput(kMoreDistance2, QObject::tr("Distance 2"), ValueKind::Length, QStringLiteral("0 mm"))
                     .withTooltip(QObject::tr("The hole's distance from the line of the second edge"))
                     .withManipulator(moreDistance(1))
                     .withViewBoxWhenHidden()
                     .withOnChange(moreDistancesChanged)},
                QObject::tr("Add Hole"), QObject::tr("Hole %1"), 0)
          .withVisible([](const CommandState&) { return false; }));
  // The handles at the hole where its component is seen (mitcad#1743); its
  // preview shows the material it removes, see-through red as a cut's.
  def.handlesSeenAt = [](const CommandState& state, const CommandContext& model) { return placeSeenAt(state, model); };
  def.cutPreview = true;
  // The holes placed before the last by Ctrl + click (mitcad#4777): each
  // marked where it is, numbered, in Place On's colour.
  def.pickMarkers = [](const CommandState& state, const CommandContext& model) {
    std::vector<PreviewMarker> markers;
    if (state.choice(QStringLiteral("placement")) != QStringLiteral("face")) {
      return markers;
    }
    const QJsonArray more = morePoints(state);
    const std::optional<gp_Trsf> seen = more.isEmpty() ? std::nullopt : placeSeenAt(state, model);
    for (qsizetype i = 0; i < more.size(); ++i) {
      PreviewMarker marker;
      marker.label = QObject::tr("Hole %1").arg(i + 1);
      marker.point = pointOfJson(more.at(i).toObject().value(QStringLiteral("point")));
      if (seen) {
        marker.point.Transform(*seen);
      }
      marker.input = QStringLiteral("at");
      markers.push_back(marker);
    }
    return markers;
  };
  // Where the next hole would go while Ctrl (Cmd on macOS) is held over the
  // face of the hole placed (mitcad#4777, docs/ui-conventions.md "Where the
  // next one would go"), in Place On's hover colour; over a hole placed,
  // that a click takes it out. Over another face, of this body or another,
  // or a point (mitcad#4873): in the error colour, that further holes go
  // on the same face; a Ctrl + click there keeps the holes.
  def.hoverMarker = [](const QString& input, const SelectionItem& item, const CommandState& state,
                       const CommandContext& model) -> std::optional<PreviewMarker> {
    if (input != QStringLiteral("at") || !item.at ||
        state.choice(QStringLiteral("placement")) != QStringLiteral("face")) {
      return std::nullopt;
    }
    const Qt::KeyboardModifiers keys = model.pointerModifiers();
    if (!keys.testFlag(Qt::ControlModifier) || keys.testFlag(Qt::ShiftModifier) ||
        !state.object(kEditedHole).isEmpty()) {
      return std::nullopt;
    }
    const gp_Pnt pointer((*item.at)[0], (*item.at)[1], (*item.at)[2]);
    const SelectionItem held = placeHeldItem(state);
    if (offHolesFace(item, held)) {
      // Only while a hole is on a body's face (else Ctrl + click is a
      // plain click), as the click's refusal; where the item is seen, in
      // its own occurrence.
      if (!bodyFaceItem(held)) {
        return std::nullopt;
      }
      PreviewMarker refused;
      refused.label = offHolesFaceText();
      refused.point = pointer;
      if (!item.occurrence.isEmpty()) {
        std::optional<gp_Trsf> seen;
        try {
          seen = occurrenceWorldIn(componentsOf(model).value(QStringLiteral("occurrences")).toArray(), item.occurrence);
        } catch (const std::exception&) {
          seen.reset();
        }
        if (seen) {
          refused.point.Transform(*seen);
        }
      }
      refused.input = QStringLiteral("at");
      refused.provisional = true;
      refused.refused = true;
      return refused;
    }
    if (!onHeldFace(item, held) || state.items(QStringLiteral("at")).size() != 1) {
      return std::nullopt; // a line: a reference to measure from
    }
    const double near = nearHole(state, model, pointer);
    bool onHole = false;
    for (const QJsonValue& placed : morePoints(state)) {
      onHole = onHole || pointOfJson(placed.toObject().value(QStringLiteral("point"))).Distance(pointer) <= near;
    }
    if (!onHole) {
      if (const std::optional<PlaneFrame> last = placeFrame(state, model)) {
        onHole = last->origin.Distance(pointer) <= near;
      }
    }
    PreviewMarker marker;
    marker.label = onHole ? QObject::tr("Take out") : QObject::tr("Next hole");
    marker.point = pointer;
    if (const std::optional<gp_Trsf> seen = placeSeenAt(state, model)) {
      marker.point.Transform(*seen);
    }
    marker.input = QStringLiteral("at");
    marker.provisional = true;
    return marker;
  };
  def.inputs += {
      selectionInput(QStringLiteral("points"), QObject::tr("Sketch Points"),
                     SelectKind::SketchPoint | SelectKind::SketchCurve, 1, 0)
          .withTooltip(QObject::tr("Sketch points, or circles and arcs by their centers"))
          .withAccepts([](const SelectionItem& item) {
            return item.kind == SelectKind::SketchPoint || isCircular(item) ||
                   item.geometry == QStringLiteral("ellipse");
          })
          .withPreviewOnPause() // (mitcad#7526)
          .withVisible(choiceIs(QStringLiteral("placement"), QStringLiteral("sketch"))),
      // Where the holes start (mitcad#6134): a sketch below the bodies
      // places holes on the face picked, one Hole per face.
      choiceInput(kHoleStart, QObject::tr("Start"), kHoleStarts, kAtSketchPlane)
          .withChoiceIcons(kHoleStartIcons)
          .withTooltip(QObject::tr("Start the holes on the sketch's plane, or on a face or plane the points are "
                                   "carried to"))
          .withVisible(choiceIs(QStringLiteral("placement"), QStringLiteral("sketch")))
          .withOnChange(followStartBody),
      selectionInput(kStartObject, QObject::tr("Start Object"), kPlaneKinds, 1, 1)
          .withTooltip(QObject::tr("The flat face or plane the holes start on; a face's body goes into Objects to Cut"))
          .withAccepts([](const SelectionItem& item) { return isPlanar(item); })
          .withoutMeshes()
          .withPlanesByDepth() // a face in front of an origin plane is the pick (mitcad#762)
          .withVisible(startsAtObject)
          .withOnChange(followStartBody),
      choiceInput(QStringLiteral("extent"), QObject::tr("Extents"),
                  {{QStringLiteral("distance"), QStringLiteral("Distance")},
                   {QStringLiteral("to_object"), QStringLiteral("To")},
                   {QStringLiteral("through_all"), QStringLiteral("All")},
                   {QStringLiteral("to_next"), QStringLiteral("To Next")}},
                  QStringLiteral("distance"))
          .withTooltip(QObject::tr("Distance: to Depth. To: to an object. All: through all bodies. "
                                   "To Next: through the first wall")),
  };
  const auto objectFields = objectInputs(QString(), choiceIs(QStringLiteral("extent"), QStringLiteral("to_object")), true);
  def.inputs += objectFields;
  def.inputs += {
      valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("How far beyond the object the hole ends; negative: short of it"))
          .withVisible(choiceIs(QStringLiteral("extent"), QStringLiteral("to_object"))),
      // A press-fit hole is a simple one (mitcad#1517).
      choiceInput(QStringLiteral("type"), QObject::tr("Hole Type"), kHoleTypes, QStringLiteral("simple"))
          .withTooltip(QObject::tr("A plain bore, or one with a counterbore, countersink or counterdrill at its "
                                   "start, or a nut pocket"))
          .withOnChange([](CommandState& state, const CommandContext& model) {
            if (nutPocket(state)) {
              state.setChoice(QStringLiteral("tap"), QStringLiteral("simple"));
              state.setChecked(kPocketLegacy, false);
              updatePocketSeat(state, model);
            } else {
              fillSized(state, model);
            }
          })
          // (A heat-set insert's hole is a simple one, mitcad#3865, a rivet
          // nut's too, mitcad#4346.)
          .withVisible([](const CommandState& s) { return !pressFit(s) && !insertHole(s) && !rivetNutHole(s); }),
      // Clearance (mitcad#903): the hole and its recesses for a screw size;
      // Press Fit (mitcad#1517): flats or crush ribs that grip a pin;
      // Heat-Set Insert (mitcad#3865): the insert series' hole; Rivet Nut
      // (mitcad#4346): a blind rivet nut's mounting hole.
      choiceInput(QStringLiteral("tap"), QObject::tr("Hole Tap Type"),
                  {{QStringLiteral("simple"), QStringLiteral("Simple")},
                   {QStringLiteral("tapped"), QStringLiteral("Tapped")},
                   {kClearance, QStringLiteral("Clearance")},
                   {kPressFit, QStringLiteral("Press Fit")},
                   {kInsert, QStringLiteral("Heat-Set Insert")},
                   {kRivetNut, QStringLiteral("Rivet Nut")}},
                  QStringLiteral("simple"))
          .withTooltip(QObject::tr("Simple, Tapped, Clearance for a screw, Press Fit for a pin, Heat-Set Insert or "
                                   "Rivet Nut"))
          .withOnChange([](CommandState& state, const CommandContext& model) {
            startInsert(state, model);
            startRivetNut(state, model);
            startTap(state, model);
            offerPrintedFit(state);
          }).withVisible([](const CommandState& state) { return !nutPocket(state); }),
      // A press-fit hole has a flat bottom (mitcad#1517).
      choiceInput(QStringLiteral("drill"), QObject::tr("Drill Point"),
                  {{QStringLiteral("angle"), QStringLiteral("Angle")}, {QStringLiteral("flat"), QStringLiteral("Flat")}},
                  QStringLiteral("angle"))
          .withTooltip(QObject::tr("The bottom of a hole of a depth: Angle, a drill's cone, or Flat"))
          .withVisible([](const CommandState& s) { return !pressFit(s); }),
      // Metric or inch screws (mitcad#3034): the sizes and fits offered.
      choiceInput(kScrewFamily, QObject::tr("Screw Standard"), {}, kMetric)
          .withTooltip(QObject::tr("Metric or inch screws; an inch flat head's countersink is 82 degrees"))
          .withChoices([&context](const CommandState&) {
            QVector<QPair<QString, QString>> options;
            // The model's titles (Metric, Inch) in the interface language
            // (mitcad#3938).
            for (const HoleSizeFamily& family : holeSizeTable(context).families) {
              options.append({family.family, family.title});
            }
            return shownChoices(options);
          })
          .withOnChange(startScrewFamily)
          .withVisible([](const CommandState& state) {
            return (state.choice(QStringLiteral("tap")) == kClearance || insertHole(state)) && !nutPocket(state);
          }),
      choiceInput(kPocketNut, QObject::tr("Nut"),
                  {{QStringLiteral("hex"), QStringLiteral("Hex Nut (ISO 4032)")},
                   {QStringLiteral("thin"), QStringLiteral("Thin Nut (ISO 4035)")}}, QStringLiteral("hex"))
          .withTooltip(QObject::tr("The nut the pocket holds; with Screw Size it fills the pocket's width and depth"))
          .withOnChange([](CommandState& state, const CommandContext& model) {
            state.setChecked(kPocketLegacy, false);
            fillPocketSize(state, model);
          }).withVisible(nutPocket),
      choiceInput(kScrewSize, QObject::tr("Screw Size"), {}, holeSizeTable(context).defaultSize)
          .withTooltip(QObject::tr("The screw the hole is for; it sizes the hole and its recesses"))
          .withChoices([&context](const CommandState& state) {
            return nutPocket(state)       ? pocketScrewSizes(state, context)
                   : insertHole(state)   ? insertSizeChoices(state, context)
                   : rivetNutHole(state) ? rivetNutSizeChoices(context)
                                         : screwSizeChoices(state, context);
          })
          .withOnChange(chooseHoleSize)
          .withVisible([](const CommandState& state) {
            return nutPocket(state) || insertHole(state) || rivetNutHole(state) ||
                   state.choice(QStringLiteral("tap")) == kClearance;
          }),
      // An insert's Fit (mitcad#3865): Normal its published hole, the
      // others tighter and looser (hole_sizes.json, heat_set_insert).
      choiceInput(kFit, QObject::tr("Fit"), {}, holeSizeTable(context).defaultFit)
          .withTooltip(QObject::tr("A screw's ISO 273 or ASME clearance; an insert's hole made tighter or looser"))
          .withChoices([&context](const CommandState& state) {
            // The model's titles in the interface language (shownFits).
            return shownFits(holeSizeFamily(context, nutPocket(state) ? kMetric : state.choice(kScrewFamily)).fits);
          })
          .withOnChange(chooseHoleSize)
          .withVisible([](const CommandState& state) {
            return nutPocket(state) || insertHole(state) || state.choice(QStringLiteral("tap")) == kClearance;
          }),
      // A tapered taper pipe thread's hole keeps its diameter, the tap
      // drill (mitcad#733); another thread sets it.
      sizedValueInput(QStringLiteral("diameter"), QObject::tr("Diameter"), ValueKind::Length, QStringLiteral("6 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Hole diameter; a tapered pipe thread's tap drill; the screw's for Clearance, the "
                                   "pin's for Press Fit"))
          .withEnabled([](const CommandState& state) { return !existingNutPocket(state); })
          // Its own tolerance (mitcad#8219), written in the hole's callouts.
          .withButtonEdit(QStringLiteral("±"),
                          QObject::tr("Tolerance…: the diameter's own, written in the hole's callouts"),
                          askDiameterTolerance)
          .withButtonEnabled(tolerancedDiameter)
          .withVisible([tapped](const CommandState& s) { return !tapped(s) || tapers(s); }),
      noteInput(QStringLiteral("diameter_tolerance_note"),
                [&context](const CommandState& state) {
                  InputNote note;
                  const QJsonObject tolerance = state.object(kDiameterTolerance);
                  if (!tolerance.isEmpty() && tolerancedDiameter(state)) {
                    note.text = QObject::tr("Tolerance %1").arg(toleranceWords(tolerance, toleranceUnit(context.lengthUnit())));
                  }
                  return note;
                },
                nullptr)
          .withFieldColumn(),
      // A tapped or press-fit hole has no taper (the model refuses it).
      valueInput(QStringLiteral("taper"), QObject::tr("Taper Angle"), ValueKind::Angle, QStringLiteral("0") + QChar(0x00B0))
          .withTooltip(QObject::tr("The wall's angle to the axis; positive narrows the hole as it goes deeper"))
          .withVisible([tapped](const CommandState& s) { return !tapped(s) && !pressFit(s) && !nutPocket(s); }),
      valueInput(QStringLiteral("depth"), QObject::tr("Depth"), ValueKind::Length, QStringLiteral("10 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("From the hole's start to the shoulder; the drill point is extra"))
          .withVisible(choiceIs(QStringLiteral("extent"), QStringLiteral("distance")))
          // Raised to fit a recess the size fills until typed (mitcad#980);
          // a heat-set insert's follows its size until typed, marked as
          // the size's fields (mitcad#3865).
          .withOnChange([](CommandState& state, const CommandContext& model) {
            markDepthTyped(state, model);
            if (insertHole(state)) {
              markTyped(QStringLiteral("depth"))(state, model);
            }
          })
          .withMark([](const CommandState& state) { return sizeMark(state, QStringLiteral("depth")); },
                    [](CommandState& state, const CommandContext& model) {
                      resetToSize(QStringLiteral("depth"), state, model);
                    })
          .withManipulator([place](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
            // From where the hole starts, the way it goes: along the axis
            // into a shaft or a hole, into a face or at a point against
            // the normal; the hole's Flip turns it round.
            const auto frame = placeFrame(state, model, place);
            if (!frame) {
              return std::nullopt;
            }
            const bool along = placeForm(state, place) == PlaceForm::Axis;
            const bool flipped = state.checked(QStringLiteral("flip"));
            Manipulator m = arrow(frame->origin, along != flipped ? frame->normal : frame->normal.Reversed());
            m.valueBox = true; // the depth at its tip (mitcad#656)
            m.boxAtTip = true;
            // Stepped by the hole's diameter (mitcad#1431).
            const double diameter = state.value(QStringLiteral("diameter"));
            m.scale = std::isfinite(diameter) && diameter > 0.0 ? diameter : 0.0;
            return m;
          }),
      // The recesses' fields follow the size until typed (mitcad#980).
      sizedValueInput(QStringLiteral("cb_diameter"), QObject::tr("Counterbore Diameter"), ValueKind::Length,
                      QStringLiteral("10 mm")).withStepMinimum(0.0, true)
          .withVisible(type("counterbore")),
      sizedValueInput(QStringLiteral("cb_depth"), QObject::tr("Counterbore Depth"), ValueKind::Length,
                      QStringLiteral("3 mm")).withStepMinimum(0.0, true)
          .withVisible(type("counterbore")),
      sizedValueInput(QStringLiteral("cs_diameter"), QObject::tr("Countersink Diameter"), ValueKind::Length,
                      QStringLiteral("10 mm")).withStepMinimum(0.0, true)
          .withVisible(type("countersink")),
      sizedValueInput(QStringLiteral("cs_angle"), QObject::tr("Countersink Angle"), ValueKind::Angle,
                      QStringLiteral("90") + QChar(0x00B0)).withStepMinimum(0.0, true)
          .withVisible(type("countersink")),
      sizedValueInput(QStringLiteral("cd_diameter"), QObject::tr("Counterdrill Diameter"), ValueKind::Length,
                      QStringLiteral("10 mm")).withStepMinimum(0.0, true)
          .withVisible(type("counterdrill")),
      sizedValueInput(QStringLiteral("cd_depth"), QObject::tr("Counterdrill Depth"), ValueKind::Length,
                      QStringLiteral("3 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The depth of its cylinder; the cone narrowing to the hole is below it"))
          .withVisible(type("counterdrill")),
      sizedValueInput(QStringLiteral("cd_angle"), QObject::tr("Counterdrill Angle"), ValueKind::Angle,
                      QStringLiteral("90") + QChar(0x00B0)).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The full angle of the cone at its floor"))
          .withVisible(type("counterdrill")),
      valueInput(QStringLiteral("tip_angle"), QObject::tr("Drill Point Angle"), ValueKind::Angle, QStringLiteral("118") + QChar(0x00B0)).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("The full angle of the drill's cone at the hole's bottom"))
          .withVisible([](const CommandState& s) {
            return s.choice(QStringLiteral("drill")) == QStringLiteral("angle") && !pressFit(s);
          }),
  };
  def.inputs += nutPocketInputs();
  def.inputs += pressFitInputs();
  // A new size: a tapered pipe thread's tap drill, the recesses' values
  // (mitcad#903, mitcad#980).
  def.inputs += threadInputs(context, {QStringLiteral("6"), QStringLiteral("M6x1"), QStringLiteral("6H")}, true, tapped,
                             [](CommandState& state, const CommandContext& model) {
                               startTapDrill(state, model);
                               fillSized(state, model);
                             });
  def.inputs.append(taperInput(tapped).withOnChange(startTapDrill));
  // The thread's hand (mitcad#893: a custom thread's too).
  def.inputs.append(choiceInput(QStringLiteral("direction"), QObject::tr("Direction"),
                                {{QStringLiteral("right"), QStringLiteral("Right Hand")},
                                 {QStringLiteral("left"), QStringLiteral("Left Hand")}},
                                QStringLiteral("right"))
                        .withTooltip(QObject::tr("The thread's hand; a right-hand thread tightens turning clockwise"))
                        .withVisible(tapped));
  def.inputs.append(checkInput(QStringLiteral("modeled"), QObject::tr("Modeled"), false)
                        .withTooltip(QObject::tr("Cut the thread into the hole's wall; otherwise only listed"))
                        .withVisible(tapped));
  def.inputs.append(startsInput(tapped));
  def.inputs += clearanceInputs(
      [tapped](const CommandState& s) { return tapped(s) && s.checked(QStringLiteral("modeled")); });
  // The thread's depth and its fade at the deep end (mitcad#3136).
  def.inputs += threadDepthInputs(tapped);
  def.inputs += fadeInputs(tapped, false);
  // A recess past the thread (mitcad#3137).
  def.inputs += undercutInputs(context, tapped, true);
  // A teardrop or flat roof for holes printed lying (mitcad#1515).
  def.inputs += printShapeInputs();
  def.inputs += {
      selectionInput(QStringLiteral("objects"), QObject::tr("Objects to Cut"), SelectKind::Body, 0, 0)
          .withoutMeshes()
          .withTargetScope() // none picked: every body reached (mitcad#3545)
          .withTooltip(QObject::tr("The bodies the holes cut; none: every body they reach"))
          .withVisible([](const CommandState& s) { return !holeScoped(s); }),
  };
  // Across the components of an assembly (mitcad#2160): the Affected
  // components list in place of Objects to Cut.
  def.inputs.append(cutTargetsInput(holeScoped));
  // In a design with sheet metal (mitcad#3377): the walls of a hole across
  // a bend or through an inclined face square to the sheet's faces, or the
  // hole's own.
  def.inputs.append(
      choiceInput(kHoleSheetWalls, QObject::tr("Sheet Walls"), kHoleWalls, QStringLiteral("square"))
          .withTooltip(QObject::tr("Across a bend or a leaning face: walls square to the sheet, or the hole's own"))
          .withChoiceOffered([](const CommandState& state, const QString& walls) {
            return walls != kHoleWallsBends || state.checked(kHoleWallsSavedBefore);
          })
          .withVisible([](const CommandState& state) { return state.checked(kHoleHasSheets); }));
  // What a user preset keeps (mitcad#3865): the geometry's choices and
  // values, not the placement, the object a hole goes up to, the bodies
  // cut or the Sheet Walls of the design's sheet metal.
  QSet<QString> leftOut{kHolePreset,
                        kHolePresetActions,
                        QStringLiteral("placement"),
                        QStringLiteral("flip"),
                        kHoleStart, // the placement's (mitcad#6134)
                        kOffset1,
                        kOffset2,
                        kShaftOffset,
                        QStringLiteral("offset"),
                        kHoleSheetWalls,
                        // (A custom thread's basis and class are not kept,
                        // as before them, mitcad#4503.)
                        kThreadBasis,
                        kCustomClass};
  for (const InputDef& input : placeFields) {
    leftOut.insert(input.id);
  }
  for (const InputDef& input : objectFields) {
    leftOut.insert(input.id);
  }
  const PresetFields presetFields = std::make_shared<const QVector<HolePresetField>>(holePresetFields(def.inputs, leftOut));
  for (InputDef& input : def.inputs) {
    if (input.id == kHolePreset) {
      input.withOnChange([presetFields](CommandState& state, const CommandContext& model) {
        applyChosenPreset(state, model, presetFields);
      });
    } else if (input.id == kHolePresetActions) {
      input.onNoteAction = [presetFields](int action, const CommandState& state, const CommandContext& model) {
        presetAction(action, state, model, presetFields);
      };
    }
  }
  def.enabled = [&context] { return hasBodies(context); };

  def.init = [place](CommandState& state, const CommandContext& model) {
    initPlace(state, model, place);
    updatePocketSeat(state, model);
    // A new hole's automatic scope, and what the view hides now
    // (mitcad#475); it cuts with it in an assembly (holeScoped).
    initializeCutScope(state, model);
    keepAssemblies(state, model);
    // The Sheet Walls row shows where there is sheet metal (mitcad#3377).
    state.setChecked(kHoleHasSheets, holeDesignHasSheets(model));
  };
  // Several holes clicked on one face (mitcad#4777): the places of all of
  // them, the last one's as Place On has it now, for the placement sketch
  // OK adds before the hole (the model's add_feature `placement_sketch`).
  def.addOptions = [&context, place](QJsonObject& command, const CommandState& state) {
    const QJsonArray more = morePoints(state);
    const QJsonObject placement =
        command.value(QStringLiteral("def")).toObject().value(QStringLiteral("placement")).toObject();
    if (more.isEmpty() || state.choice(QStringLiteral("placement")) != QStringLiteral("face") ||
        str(placement, "type") != QStringLiteral("face")) {
      return;
    }
    const QJsonObject last = atOf(state, context, place);
    if (!onBodyFace(last)) {
      return;
    }
    QJsonArray places;
    for (const QJsonValue& placed : more) {
      places.append(placed.toObject().value(QStringLiteral("at")));
    }
    places.append(last);
    command.insert(QStringLiteral("placement_sketch"), places);
  };
  def.previewReported = [](QJsonObject& report, CommandState& state) {
    return cutTargetsReported(report, state, holeScoped(state), QStringLiteral("Hole"));
  };

  def.build = [place](const CommandState& state, const CommandContext& model) {
    Built result;
    QJsonObject placement;
    const QString placed = state.choice(QStringLiteral("placement"));
    if (placed == QStringLiteral("face")) {
      QJsonObject at;
      if (!addPlace(at, state, model, place, result)) {
        return result;
      }
      if (at.contains(QStringLiteral("placement"))) {
        // A position on a face written before, unchanged: as it was.
        placement = at.value(QStringLiteral("placement")).toObject();
      } else if (!at.contains(QStringLiteral("at"))) {
        return Built::failure(QObject::tr("Pick a shaft or a hole of the active component"), QStringLiteral("at"));
      } else {
        placement = {{QStringLiteral("type"), QStringLiteral("at")}, {QStringLiteral("at"), at.value(QStringLiteral("at"))}};
        // Several holes clicked on the face (mitcad#4777): the preview
        // shows them where they are; OK makes their placement sketch
        // (addOptions' placement_sketch) and puts them on its points.
        const QJsonArray more = morePoints(state);
        const QJsonObject last = at.value(QStringLiteral("at")).toObject();
        if (!more.isEmpty() && onBodyFace(last)) {
          const std::optional<PlaneFrame> frame = placeFrame(state, model, place);
          if (!frame) {
            return Built::failure(QObject::tr("The last hole is not on its face; click the face again"),
                                  QStringLiteral("at"));
          }
          QJsonArray points;
          for (const QJsonValue& clicked : more) {
            points.append(clicked.toObject().value(QStringLiteral("point")));
          }
          points.append(pointJson(frame->origin));
          const QJsonObject face = last.value(QStringLiteral("face")).toObject();
          placement = {{QStringLiteral("type"), QStringLiteral("face")},
                       {QStringLiteral("body"), face.value(QStringLiteral("body"))},
                       {QStringLiteral("face"), face.value(QStringLiteral("face"))},
                       {QStringLiteral("points"), points}};
        }
      }
    } else if (placed == QStringLiteral("positions")) {
      placement = state.object(kKept);
      // Its distances as typed (mitcad#733).
      if (str(placement, "type") == QStringLiteral("face_offsets")) {
        placement.insert(QStringLiteral("offset1"), state.expression(kOffset1));
        placement.insert(QStringLiteral("offset2"), state.expression(kOffset2));
      } else if (str(placement, "type") == QStringLiteral("cylinder_offset")) {
        placement.insert(QStringLiteral("offset"), state.expression(kShaftOffset));
      }
    } else {
      const Selection& items = state.items(QStringLiteral("points"));
      const QString sketch = oneSketch(items, result, QStringLiteral("points"), model);
      if (sketch.isEmpty()) {
        return result;
      }
      QJsonArray points;
      for (const SelectionItem& item : items) {
        points.append(item.name);
      }
      placement = {{QStringLiteral("type"), QStringLiteral("sketch_points")},
                   {QStringLiteral("sketch"), sketch},
                   {QStringLiteral("points"), points}};
      // The face or plane the holes start on (mitcad#6134).
      if (startsAtObject(state)) {
        const Selection& object = state.items(kStartObject);
        if (object.isEmpty()) {
          return Built::failure(QObject::tr("Select the face or plane the holes start on."), kStartObject);
        }
        const QString at = foreignComponent(object.first(), state, model);
        if (!at.isEmpty()) {
          return Built::failure(
              QObject::tr("The start is in %1: the holes start on a face or plane of their own component.")
                  .arg(componentName(at, model)),
              kStartObject);
        }
        placement.insert(QStringLiteral("start"), object.first().reference());
      }
    }
    // A press-fit hole is a simple one (mitcad#1517), a heat-set insert's
    // too (mitcad#3865), and a rivet nut's (mitcad#4346).
    const QString type = pressFit(state) || insertHole(state) || rivetNutHole(state)
                             ? QStringLiteral("simple")
                             : state.choice(QStringLiteral("type"));
    QJsonObject kind{{QStringLiteral("type"), type}};
    if (type == QStringLiteral("counterbore")) {
      kind.insert(QStringLiteral("diameter"), state.expression(QStringLiteral("cb_diameter")));
      kind.insert(QStringLiteral("depth"), state.expression(QStringLiteral("cb_depth")));
    } else if (type == QStringLiteral("countersink")) {
      kind.insert(QStringLiteral("diameter"), state.expression(QStringLiteral("cs_diameter")));
      kind.insert(QStringLiteral("angle"), state.expression(QStringLiteral("cs_angle")));
    } else if (type == QStringLiteral("counterdrill")) {
      kind.insert(QStringLiteral("diameter"), state.expression(QStringLiteral("cd_diameter")));
      kind.insert(QStringLiteral("depth"), state.expression(QStringLiteral("cd_depth")));
      kind.insert(QStringLiteral("angle"), state.expression(QStringLiteral("cd_angle")));
    } else if (type == kNutPocket) {
      const double clearance = state.value(kPocketClearance);
      if (!std::isfinite(clearance) || clearance < 0.0) {
        return Built::failure(QObject::tr("Enter a clearance of zero or more"), kPocketClearance);
      }
      kind.insert(QStringLiteral("across_flats"), state.expression(kPocketWidth));
      kind.insert(QStringLiteral("depth"), state.expression(kPocketDepth));
      if (!state.checked(kPocketLegacy)) {
        kind.insert(QStringLiteral("source"),
                    QJsonObject{{QStringLiteral("nut"), state.choice(kPocketNut)},
                                {QStringLiteral("size"), state.choice(kScrewSize)},
                                {QStringLiteral("fit"), state.choice(kFit)},
                                {QStringLiteral("clearance"), state.expression(kPocketClearance)}});
      }
      if (state.choice(kPocketPosition) == QStringLiteral("inside")) {
        kind.insert(QStringLiteral("offset"), state.expression(kPocketOffset));
      }
      const bool toFace = state.checked(kPocketSlot) && state.choice(kPocketSlotMode) == QStringLiteral("face");
      if (toFace) {
        if (state.items(kPocketObject).isEmpty()) {
          return Built::failure(QObject::tr("Pick a face or plane for the insertion slot to reach"), kPocketObject);
        }
        kind.insert(QStringLiteral("slot_end"), objectOf(state, kPocketObjectSuffix));
      } else {
        kind.insert(QStringLiteral("angle"), state.expression(kPocketAngle));
        if (state.checked(kPocketSlot)) {
          kind.insert(QStringLiteral("slot"), state.expression(kPocketSlotDistance));
        }
      }
      if (existingNutPocket(state)) {
        kind.insert(QStringLiteral("existing"), true);
      }
    }
    const QString extentType = state.choice(QStringLiteral("extent"));
    QJsonObject extent{{QStringLiteral("type"), extentType}};
    if (extentType == QStringLiteral("distance")) {
      extent.insert(QStringLiteral("depth"), state.expression(QStringLiteral("depth")));
    } else if (extentType == QStringLiteral("to_object")) {
      const QString foreign = foreignObject(state, model);
      if (!foreign.isEmpty()) {
        return Built::failure(foreign, QStringLiteral("object"));
      }
      extent.insert(QStringLiteral("object"), objectOf(state, QString()));
      if (nonZero(state, QStringLiteral("offset"))) {
        extent.insert(QStringLiteral("offset"), state.expression(QStringLiteral("offset")));
      }
    }
    const bool tapped = state.choice(QStringLiteral("tap")) == QStringLiteral("tapped");
    result.def = {{QStringLiteral("type"), QStringLiteral("hole")},
                  {QStringLiteral("placement"), placement},
                  // A tapped hole's bore comes from its thread (but a taper
                  // pipe thread's, mitcad#733); the model ignores this then.
                  {QStringLiteral("diameter"), state.expression(QStringLiteral("diameter"))},
                  {QStringLiteral("kind"), kind},
                  {QStringLiteral("extent"), extent}};
    // The diameter's own tolerance (mitcad#8219).
    if (const QJsonObject tolerance = state.object(kDiameterTolerance);
        !tolerance.isEmpty() && tolerancedDiameter(state)) {
      result.def.insert(kDiameterTolerance, tolerance);
    }
    // A press-fit hole: its shape, with a flat bottom (mitcad#1517).
    if (pressFit(state)) {
      result.def.insert(QStringLiteral("flat"), true);
      result.def.insert(kPressFit, pressFitOf(state));
    } else if (state.choice(QStringLiteral("drill")) == QStringLiteral("flat")) {
      result.def.insert(QStringLiteral("flat"), true);
    } else {
      result.def.insert(QStringLiteral("tip_angle"), state.expression(QStringLiteral("tip_angle")));
    }
    if (!tapped && !pressFit(state) && !nutPocket(state) && nonZero(state, QStringLiteral("taper"))) {
      result.def.insert(QStringLiteral("taper"), state.expression(QStringLiteral("taper")));
    }
    if (tapped) {
      QJsonObject thread{{QStringLiteral("standard"), state.choice(QStringLiteral("standard"))},
                         {QStringLiteral("modeled"), state.checked(QStringLiteral("modeled"))}};
      // A size of the table, or a custom thread's own (mitcad#893).
      if (customThread(state)) {
        thread.insert(QStringLiteral("custom"), customSize(state));
        insertCustomClass(state, thread);
        if (state.checked(QStringLiteral("modeled"))) {
          thread.insert(kStarts, state.expression(kStarts));
        }
      } else if (const QJsonObject library = librarySizeChoice(state); !library.isEmpty()) {
        // A library size without Custom (mitcad#4520).
        thread.insert(QStringLiteral("standard"), kCustom);
        thread.insert(QStringLiteral("custom"), library);
        thread.insert(QStringLiteral("class"), state.choice(QStringLiteral("class")));
      } else {
        thread.insert(QStringLiteral("designation"), state.choice(QStringLiteral("designation")));
        thread.insert(QStringLiteral("class"), state.choice(QStringLiteral("class")));
      }
      if (state.choice(QStringLiteral("direction")) == QStringLiteral("left")) {
        thread.insert(QStringLiteral("right_handed"), false);
      }
      if (state.checked(QStringLiteral("modeled"))) {
        insertClearance(state, thread);
      }
      // A tapered taper pipe thread: drilled at the Diameter, the bore
      // tapered (mitcad#733).
      if (tapers(state)) {
        thread.insert(QStringLiteral("taper"), true);
      }
      // Its depth, with a stored offset kept, and its fade (mitcad#3136).
      if (!state.checked(kThreadFullWall)) {
        thread.insert(QStringLiteral("length"), state.expression(kThreadLength));
        if (state.checked(kThreadOffsetKept)) {
          thread.insert(QStringLiteral("offset"), state.expression(kThreadOffset));
        }
      }
      insertFade(state, thread, false);
      // Its recess (mitcad#3137).
      insertUndercut(state, thread, true);
      result.def.insert(QStringLiteral("thread"), thread);
    }
    // A clearance hole names its screw size and fit (mitcad#903); a size
    // loaded as written (`1/4-20`) stays so while unchanged (mitcad#3078).
    if (state.choice(QStringLiteral("tap")) == kClearance) {
      result.def.insert(QStringLiteral("clearance"), QJsonObject{{QStringLiteral("size"), savedScrewSize(state)},
                                                                 {QStringLiteral("fit"), state.choice(kFit)}});
    }
    // A heat-set insert's hole names its size and, unless Normal, its fit
    // (mitcad#3865): a hole saved before the fits reads as Normal.
    if (insertHole(state)) {
      QJsonObject insert{{QStringLiteral("size"), savedScrewSize(state)}};
      if (state.choice(kFit) != QStringLiteral("normal")) {
        insert.insert(QStringLiteral("fit"), state.choice(kFit));
      }
      result.def.insert(kInsert, insert);
    }
    // A rivet nut's mounting hole names its size (mitcad#4346).
    if (rivetNutHole(state)) {
      result.def.insert(kRivetNut, QJsonObject{{QStringLiteral("size"), savedScrewSize(state)}});
    }
    // A print shape for holes printed lying, a flat roof's sag (mitcad#1515).
    if (printShapeOffered(state) && state.choice(kPrintShape) != kRound) {
      result.def.insert(kPrintShape, state.choice(kPrintShape));
      if (flatRoof(state)) {
        result.def.insert(kRoofSag, state.expression(kRoofSag));
      }
    }
    if (state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("flip"), true);
    }
    // Across components (mitcad#2160): the scope in the hole's component,
    // seen where the placement is (where the view shows it otherwise);
    // else the bodies picked, or every body of its own component.
    const Selection& objects = state.items(QStringLiteral("objects"));
    if (holeScoped(state)) {
      QJsonObject scope = state.object(QStringLiteral("cut_scope"));
      if (state.checked(QStringLiteral("cut_context_from_profile"))) {
        const auto [component, seen] = placedComponent(state);
        const QString own = holeComponent(state);
        QString path = component == own ? seen : QString();
        if (path.isEmpty() && own != QStringLiteral("C0")) {
          path = seenOccurrencePath(
              model.queryObject({{QStringLiteral("query"), QStringLiteral("components")}}), own);
        }
        scope.insert(QStringLiteral("context"),
                     QJsonObject{{QStringLiteral("component"), own}, {QStringLiteral("occurrence"), path}});
      }
      scope.remove(QStringLiteral("initialize_on_cut"));
      result.def.insert(QStringLiteral("cut_scope"), scope);
    } else if (!objects.isEmpty()) {
      result.def.insert(QStringLiteral("participants"), bodyUids(objects));
    }
    // The walls the hole leaves in sheet metal (mitcad#3377); a hole saved
    // before the choice keeps leaving the field out until another is
    // chosen.
    const QString walls = state.choice(kHoleSheetWalls);
    if (state.checked(kHoleHasSheets) && !walls.isEmpty() && walls != kHoleWallsBends) {
      result.def.insert(kHoleSheetWalls, walls);
    }
    return result;
  };

  def.load = [place](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QJsonObject placement = feature.value(QStringLiteral("placement")).toObject();
    state.setObject(kKept, QJsonObject());
    state.setObject(kKeptHoles, QJsonObject());
    // An edited hole's By Pick places one hole (mitcad#4777).
    setMorePoints(state, QJsonArray());
    state.setObject(kEditedHole, feature.contains(QStringLiteral("uid"))
                                     ? QJsonObject{{QStringLiteral("edited"), true}}
                                     : QJsonObject());
    // From Sketch's start (mitcad#6134), set below for a hole that has one.
    state.setChoice(kHoleStart, kAtSketchPlane);
    state.setItems(kStartObject, Selection());
    const QString placed = str(placement, "type");
    if (placed == QStringLiteral("at")) {
      state.setChoice(QStringLiteral("placement"), QStringLiteral("face"));
      loadPlace({{QStringLiteral("uid"), feature.value(QStringLiteral("uid"))}, {QStringLiteral("at"), placement.value(QStringLiteral("at"))}},
                state, context, place);
    } else if (placed == QStringLiteral("sketch_points") && placement.value(QStringLiteral("all")).toBool()) {
      // On every point of its placement sketch (mitcad#4777): kept as it
      // is; Edit Sketch (Edit Hole Positions) moves, adds and removes the
      // holes. Another placement chosen replaces it.
      loadPlace({{QStringLiteral("uid"), feature.value(QStringLiteral("uid"))}}, state, context, place);
      state.setObject(kKept, placement);
      state.setChoice(QStringLiteral("placement"), QStringLiteral("positions"));
      // Its number of holes, the sketch's points, for the panel's line
      // (mitcad#4873: the `feature` query's `holes`).
      int holes = 0;
      try {
        holes = context
                    .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                  {QStringLiteral("uid"), feature.value(QStringLiteral("uid"))}})
                    .value(QStringLiteral("holes"))
                    .toInt();
      } catch (const std::exception&) {
        holes = 0; // not known: the line says one
      }
      state.setObject(kKeptHoles, holes > 0 ? QJsonObject{{QStringLiteral("count"), holes}} : QJsonObject());
      qDebug().noquote() << QStringLiteral("Hole placement kept: every point of %1, %2 hole(s)")
                                .arg(str(placement, "sketch"))
                                .arg(holeCount(state));
    } else if (placed == QStringLiteral("face")) {
      // Positions on a face written before (mitcad#656): one is placed on
      // the face from the origin axes and saved as it was until it is
      // moved (then as `at`); several stay as they were until Place On is
      // picked again.
      const QJsonArray points = placement.value(QStringLiteral("points")).toArray();
      const QJsonObject face{{QStringLiteral("body"), placement.value(QStringLiteral("body"))},
                             {QStringLiteral("face"), placement.value(QStringLiteral("face"))}};
      loadPlace({{QStringLiteral("uid"), feature.value(QStringLiteral("uid"))}}, state, context, place);
      const QJsonArray first = points.at(0).toArray();
      const bool onFace = placeOnPlaneAt(state, context, face,
                                         gp_Pnt(first.at(0).toDouble(), first.at(1).toDouble(), first.at(2).toDouble()));
      if (points.size() > 1 || !onFace) {
        state.setObject(kKept, placement);
        state.setChoice(QStringLiteral("placement"), QStringLiteral("positions"));
      } else {
        state.setChoice(QStringLiteral("placement"), QStringLiteral("face"));
        logPlacement(state, context, place);
        keepEarlierForm(state, context, place, {{QStringLiteral("placement"), placement}});
      }
    } else if (placed == QStringLiteral("face_offsets") || placed == QStringLiteral("cylinder_offset") ||
               placed == QStringLiteral("plane")) {
      // At distances from two edges, along a shaft or on a plane (the .f3d
      // import's, mitcad#733): kept as it was, its distances editable.
      loadPlace({{QStringLiteral("uid"), feature.value(QStringLiteral("uid"))}}, state, context, place);
      state.setObject(kKept, placement);
      state.setChoice(QStringLiteral("placement"), QStringLiteral("positions"));
      loadValue(state, kOffset1, placement.value(QStringLiteral("offset1")), feature, context);
      loadValue(state, kOffset2, placement.value(QStringLiteral("offset2")), feature, context);
      loadValue(state, kShaftOffset, placement.value(QStringLiteral("offset")), feature, context);
      qDebug().noquote() << QStringLiteral("Hole placement kept: %1").arg(placed);
    } else {
      state.setChoice(QStringLiteral("placement"), QStringLiteral("sketch"));
      const QString sketch = str(placement, "sketch");
      Selection items;
      for (const QJsonValue& point : placement.value(QStringLiteral("points")).toArray()) {
        const QString id = point.toString();
        items.append(id.startsWith(QLatin1Char('p'))
                         ? itemOf(QJsonObject{{QStringLiteral("sketch"), sketch}, {QStringLiteral("point"), id}}, context)
                         : itemOf(QJsonObject{{QStringLiteral("sketch"), sketch}, {QStringLiteral("curve"), id}}, context));
      }
      state.setItems(QStringLiteral("points"), items);
      if (placement.contains(QStringLiteral("start"))) {
        const SelectionItem start = itemOf(placement.value(QStringLiteral("start")), context);
        if (start.isValid()) {
          state.setChoice(kHoleStart, kAtObject);
          state.setItems(kStartObject, {start});
        }
      }
    }
    loadValue(state, QStringLiteral("diameter"), feature.value(QStringLiteral("diameter")), feature, context);
    state.setObject(kDiameterTolerance, feature.value(kDiameterTolerance).toObject());
    const QJsonObject kind = feature.value(QStringLiteral("kind")).toObject();
    const QString type = kind.value(QStringLiteral("type")).toString(QStringLiteral("simple"));
    state.setChoice(QStringLiteral("type"), type);
    if (type == QStringLiteral("counterbore")) {
      loadValue(state, QStringLiteral("cb_diameter"), kind.value(QStringLiteral("diameter")), feature, context);
      loadValue(state, QStringLiteral("cb_depth"), kind.value(QStringLiteral("depth")), feature, context);
    } else if (type == QStringLiteral("countersink")) {
      loadValue(state, QStringLiteral("cs_diameter"), kind.value(QStringLiteral("diameter")), feature, context);
      loadValue(state, QStringLiteral("cs_angle"), kind.value(QStringLiteral("angle")), feature, context);
    } else if (type == QStringLiteral("counterdrill")) {
      loadValue(state, QStringLiteral("cd_diameter"), kind.value(QStringLiteral("diameter")), feature, context);
      loadValue(state, QStringLiteral("cd_depth"), kind.value(QStringLiteral("depth")), feature, context);
      loadValue(state, QStringLiteral("cd_angle"), kind.value(QStringLiteral("angle")), feature, context);
    } else if (type == kNutPocket) {
      loadValue(state, kPocketWidth, kind.value(QStringLiteral("across_flats")), feature, context);
      loadValue(state, kPocketDepth, kind.value(QStringLiteral("depth")), feature, context);
      loadValue(state, kPocketAngle, kind.value(QStringLiteral("angle")), feature, context);
      loadValue(state, kPocketOffset, kind.value(QStringLiteral("offset")), feature, context);
      loadValue(state, kPocketSlotDistance, kind.value(QStringLiteral("slot")), feature, context);
      state.setChoice(kPocketPosition, kind.contains(QStringLiteral("offset")) ? QStringLiteral("inside")
                                                                              : QStringLiteral("start"));
      const QJsonObject exit = kind.value(QStringLiteral("slot_end")).toObject();
      state.setChecked(kPocketSlot, !exit.isEmpty() || kind.contains(QStringLiteral("slot")));
      state.setChoice(kPocketSlotMode, exit.isEmpty() ? QStringLiteral("angle") : QStringLiteral("face"));
      if (!exit.isEmpty()) {
        loadObject(exit, state, kPocketObjectSuffix, context);
      }
      const QJsonObject source = kind.value(QStringLiteral("source")).toObject();
      state.setChecked(kPocketLegacy, source.isEmpty());
      state.setChoice(kPocketNut, source.value(QStringLiteral("nut")).toString(QStringLiteral("hex")));
      if (!source.isEmpty()) {
        loadScrewSize(str(source, "size"), state, context);
        state.setChoice(kFit, source.value(QStringLiteral("fit")).toString(QStringLiteral("normal")));
        loadValue(state, kPocketClearance, source.value(QStringLiteral("clearance")), feature, context);
      }
      state.setObject(kPocketSeat, kind.value(QStringLiteral("existing")).toBool()
                                     ? QJsonObject{{QStringLiteral("diameter"), state.value(QStringLiteral("diameter"))}}
                                     : QJsonObject());
    }
    loadValue(state, QStringLiteral("taper"), feature.value(QStringLiteral("taper")), feature, context);
    const QJsonObject extent = feature.value(QStringLiteral("extent")).toObject();
    state.setChoice(QStringLiteral("extent"), str(extent, "type"));
    loadValue(state, QStringLiteral("depth"), extent.value(QStringLiteral("depth")), feature, context);
    loadValue(state, QStringLiteral("offset"), extent.value(QStringLiteral("offset")), feature, context);
    if (str(extent, "type") == QStringLiteral("to_object")) {
      loadObject(extent.value(QStringLiteral("object")).toObject(), state, QString(), context);
    }
    // The hole's own component, which its object must be of (mitcad#762).
    state.setObject(kHoleOwner, QJsonObject());
    if (feature.contains(QStringLiteral("uid"))) {
      try {
        const QJsonObject stored = context.queryObject(
            {{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), feature.value(QStringLiteral("uid"))}});
        state.setObject(kHoleOwner, {{QStringLiteral("component"),
                                      stored.value(QStringLiteral("component")).toString(QStringLiteral("C0"))}});
      } catch (const std::exception&) {
        // The active component then.
      }
    }
    if (feature.value(QStringLiteral("flat")).toBool()) {
      state.setChoice(QStringLiteral("drill"), QStringLiteral("flat"));
    }
    loadValue(state, QStringLiteral("tip_angle"), feature.value(QStringLiteral("tip_angle")), feature, context);
    const QJsonObject thread = feature.value(QStringLiteral("thread")).toObject();
    if (!thread.isEmpty()) {
      state.setChoice(QStringLiteral("tap"), QStringLiteral("tapped"));
      loadThreadInputs(thread, state, context);
      loadCustomSize(thread.value(QStringLiteral("custom")).toObject(), thread.value(kStarts), feature, state, context);
      state.setChoice(QStringLiteral("direction"),
                      thread.value(QStringLiteral("right_handed")).toBool(true) ? QStringLiteral("right") : QStringLiteral("left"));
      state.setChecked(QStringLiteral("modeled"), thread.value(QStringLiteral("modeled")).toBool());
      loadClearance(thread, feature, state, context);
      // A hole saved before mitcad#733 keeps its straight thread.
      state.setChecked(kTaperThread, thread.value(QStringLiteral("taper")).toBool());
      // Its depth, a stored offset (an import's) and its fade (mitcad#3136).
      state.setChecked(kThreadFullWall, !thread.contains(QStringLiteral("length")));
      loadValue(state, kThreadLength, thread.value(QStringLiteral("length")), feature, context);
      state.setChecked(kThreadOffsetKept, thread.contains(QStringLiteral("offset")));
      loadValue(state, kThreadOffset, thread.value(QStringLiteral("offset")), feature, context);
      loadFade(thread, feature, state, context);
      loadUndercut(thread, feature, state, context);
    }
    // A clearance hole's size and fit (mitcad#903); its values that the
    // size does not give stay as they are when the size changes.
    const QJsonObject clearance = feature.value(QStringLiteral("clearance")).toObject();
    if (!clearance.isEmpty()) {
      state.setChoice(QStringLiteral("tap"), kClearance);
      // (Its standard follows from the size, mitcad#3034, also one written
      // with its pitch, `1/4-20`, mitcad#3078.)
      loadScrewSize(str(clearance, "size"), state, context);
      state.setChoice(kFit, clearance.value(QStringLiteral("fit")).toString(QStringLiteral("normal")));
    }
    // A heat-set insert's size and fit (mitcad#3865; Normal for a hole
    // saved before the fits); its stored values stay its own (markLoaded).
    const QJsonObject insert = feature.value(kInsert).toObject();
    if (!insert.isEmpty()) {
      state.setChoice(QStringLiteral("tap"), kInsert);
      state.setChoice(QStringLiteral("type"), QStringLiteral("simple"));
      loadScrewSize(str(insert, "size"), state, context);
      state.setChoice(kFit, insert.value(QStringLiteral("fit")).toString(QStringLiteral("normal")));
    }
    // A rivet nut's size (mitcad#4346); its stored diameter stays its own
    // (markLoaded).
    const QJsonObject rivetNut = feature.value(kRivetNut).toObject();
    if (!rivetNut.isEmpty()) {
      state.setChoice(QStringLiteral("tap"), kRivetNut);
      state.setChoice(QStringLiteral("type"), QStringLiteral("simple"));
      loadScrewSize(str(rivetNut, "size"), state, context);
    }
    // A press-fit hole's shape and fit (mitcad#1517).
    const QJsonObject fit = feature.value(kPressFit).toObject();
    if (!fit.isEmpty()) {
      loadPressFit(fit, feature, state, context);
    }
    // A hole's print shape and its flat roof's sag (mitcad#1515).
    state.setChoice(kPrintShape, feature.value(kPrintShape).toString(kRound));
    loadValue(state, kRoofSag, feature.value(kRoofSag), feature, context);
    markLoaded(feature, state, context);
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    state.setItems(QStringLiteral("objects"), bodiesOf(feature.value(QStringLiteral("participants")).toArray()));
    // The only body cut is the one the holes start on (mitcad#6134): it goes
    // with the Start Object, as when it was picked.
    const Selection& cut = state.items(QStringLiteral("objects"));
    const QString started = startBody(state);
    state.setObject(kStartBody, !started.isEmpty() && cut.size() == 1 && cut.first().owner == started
                                    ? QJsonObject{{QStringLiteral("body"), started}}
                                    : QJsonObject());
    // Its scope across components (mitcad#2160), kept wherever its component
    // is; a hole saved without one cuts its own component's bodies.
    loadCutScope(feature, state, context, true);
    state.setChecked(kScopeStored, !state.object(QStringLiteral("cut_scope")).isEmpty());
    keepAssemblies(state, context);
    // The walls the hole chose in sheet metal (mitcad#3377): its stored
    // choice; a hole saved before it, as it was, square in the bends only.
    const bool stored = feature.contains(kHoleSheetWalls);
    state.setChecked(kHoleHasSheets, holeDesignHasSheets(context) || stored);
    state.setChecked(kHoleWallsSavedBefore, !stored);
    state.setChoice(kHoleSheetWalls, stored ? str(feature, "sheet_walls") : kHoleWallsBends);
  };

  // Holes at sketch coordinates have no inputs (a left-handed thread has
  // its Direction since mitcad#893, a partial thread its Thread Depth and
  // a stored offset its Thread Offset since mitcad#3136).
  def.canEdit = [&context](const QJsonObject& feature) {
    const QJsonObject placement = feature.value(QStringLiteral("placement")).toObject();
    const QString type = str(placement, "type");
    if (type == QStringLiteral("at") &&
        !placeShowable({{QStringLiteral("at"), placement.value(QStringLiteral("at"))}}, context)) {
      return false;
    }
    if (type == QStringLiteral("sketch_points")) {
      for (const QJsonValue& point : placement.value(QStringLiteral("points")).toArray()) {
        if (!point.isString()) {
          return false;
        }
      }
      // A start that no pick shows (mitcad#6134); a hole on every point of
      // its sketch keeps its placement whole.
      if (!placement.value(QStringLiteral("all")).toBool() && placement.contains(QStringLiteral("start")) &&
          !isShowable(placement.value(QStringLiteral("start")), context)) {
        return false;
      }
    }
    const QJsonObject thread = feature.value(QStringLiteral("thread")).toObject();
    // Starts are offered for a custom thread only (mitcad#893).
    if (thread.contains(kStarts) && str(thread, "standard") != kCustom) {
      return false;
    }
    const QJsonObject extent = feature.value(QStringLiteral("extent")).toObject();
    const QJsonObject exit = feature.value(QStringLiteral("kind")).toObject().value(QStringLiteral("slot_end")).toObject();
    return (exit.isEmpty() || objectShowable(exit, context)) &&
           (str(extent, "type") != QStringLiteral("to_object") ||
            objectShowable(extent.value(QStringLiteral("object")).toObject(), context));
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    const int count = holeCount(state);
    const bool tapped = state.choice(QStringLiteral("tap")) == QStringLiteral("tapped");
    const QString taper = !tapped && nonZero(state, QStringLiteral("taper"))
                              ? QStringLiteral(", taper %1 deg").arg(degrees(state.value(QStringLiteral("taper"))))
                              : QString();
    // (A custom thread's diameter and pitch, mitcad#893; a library size by
    // its designation, mitcad#4647.)
    QString tap = !tapped ? QStringLiteral("diameter %1").arg(number(state.value(QStringLiteral("diameter"))))
                  : customThread(state) ? sizeText(state)
                                        : designationText(state.choice(QStringLiteral("designation")));
    // (A thread depth and a fade, mitcad#3136.)
    if (tapped && !state.checked(kThreadFullWall)) {
      tap += QStringLiteral(" (thread depth %1)").arg(number(state.value(kThreadLength)));
    }
    if (tapped) {
      tap += fadeText(state);
      // (A recess, mitcad#3137.)
      tap += undercutText(state);
    }
    // (A clearance hole's screw size and fit, mitcad#903.)
    if (state.choice(QStringLiteral("tap")) == kClearance) {
      tap += QStringLiteral(" (clearance %1 %2)").arg(state.choice(kScrewSize), state.choice(kFit));
    }
    // (A heat-set insert's size, fit and depth, mitcad#3865.)
    if (insertHole(state)) {
      tap += QStringLiteral(" (insert %1 %2, depth %3)")
                 .arg(state.choice(kScrewSize), state.choice(kFit), number(state.value(QStringLiteral("depth"))));
    }
    // (A rivet nut's size, mitcad#4346.)
    if (rivetNutHole(state)) {
      tap += QStringLiteral(" (rivet nut %1)").arg(state.choice(kScrewSize));
    }
    // (A press fit's shape and interference, mitcad#1517.)
    if (pressFit(state)) {
      tap += QStringLiteral(" (press fit %1, interference %2)")
                 .arg(state.choice(kPressShape), number(state.value(kInterference)));
    }
    // (A print shape and a flat roof's sag, mitcad#1515.)
    if (printShapeOffered(state) && state.choice(kPrintShape) != kRound) {
      tap += flatRoof(state) ? QStringLiteral(" (print flat_roof, roof sag %1)").arg(number(state.value(kRoofSag)))
                             : QStringLiteral(" (print %1)").arg(state.choice(kPrintShape));
    }
    const QString type = pressFit(state) ? QStringLiteral("simple") : state.choice(QStringLiteral("type"));
    return QStringLiteral("Added %1 hole(s) (%2), %3%4").arg(count).arg(type, tap, taper);
  };
  // The hover text's key line (mitcad#1235): the Hole Type and the size, a
  // tapped hole's thread as a Thread shows it (`Simple hole, M6x1 6H,
  // internal, cosmetic`), else the diameter (`Counterbore hole, Ø6.6 mm`).
  def.keyText = [](const CommandState& state, const CommandContext& model) {
    QString holeType = state.choice(QStringLiteral("type"));
    for (const auto& option : kHoleTypes) {
      if (option.first == holeType) {
        holeType = option.second;
      }
    }
    // A press fit by its shape (mitcad#1517): `Hex press-fit hole, Ø5 mm`.
    if (pressFit(state)) {
      for (const auto& option : kPressShapes) {
        if (option.first == state.choice(kPressShape)) {
          holeType = QObject::tr("%1 press-fit").arg(option.second);
        }
      }
    }
    // A heat-set insert's (mitcad#3865): `Heat-set insert hole, Ø4 mm`.
    if (insertHole(state)) {
      holeType = QObject::tr("Heat-set insert");
    }
    // A rivet nut's (mitcad#4346): `Rivet nut hole, Ø7 mm`.
    if (rivetNutHole(state)) {
      holeType = QObject::tr("Rivet nut");
    }
    const QString holeSize =
        state.choice(QStringLiteral("tap")) == QStringLiteral("tapped")
            ? threadKey(state, model, kInternal)
            : QStringLiteral("%1%2").arg(QChar(0x00D8)).arg(state.text(QStringLiteral("diameter")).trimmed());
    return QObject::tr("%1 hole, %2").arg(holeType, holeSize);
  };
  offerCurrentLibrarySizes(def);
  return def;
}

// ---------------------------------------------------------------------------
// Thread

namespace {

// Thread Location's tooltip: which end is which, and a tapered thread's own
// rule (mitcad#733, mitcad#6672).
QString locationTooltip(bool tapered) {
  return tapered ? QObject::tr("A tapered thread starts at a free end, else at this one; the cylinder axis points to "
                               "High End")
                 : QObject::tr("The end the thread is measured from; the cylinder axis points to High End, Low End is "
                               "opposite");
}

} // namespace

CommandDef threadCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.thread");
  def.name = QObject::tr("Thread");
  def.icon = QStringLiteral("thread");
  def.tooltip = QObject::tr("Threads on cylindrical faces: cosmetic, or modeled into the geometry");
  def.keywords = {QStringLiteral("tap"), QStringLiteral("screw"), QStringLiteral("bolt")};
  def.featureType = QStringLiteral("thread");
  // Repeat keeps the size chosen only when it was chosen at the OK
  // (mitcad#1845): one a face suggested is suggested by a face again.
  def.repeatState = {kSizeChosen};
  // The faces are what it threads, not where it goes: the view's context
  // menu offers it first for them (mitcad#494).
  def.completes = [](const Selection&) { return true; };
  const auto partial = [](const CommandState& s) { return !s.checked(QStringLiteral("full_length")); };
  def.inputs = {
      selectionInput(QStringLiteral("faces"), QObject::tr("Faces"), SelectKind::Face, 1, 0)
          .withTooltip(QObject::tr("Cylindrical faces, either all of holes or all outside"))
          .withAccepts([](const SelectionItem& item) { return item.geometry == QStringLiteral("cylinder"); })
          .withOnPick(
              [](const SelectionItem& item, CommandState& state, const CommandContext& model) {
                // The first face suggests the size, while it is not chosen
                // (mitcad#1781: not in an edit, nor after a size chosen by
                // hand).
                if (state.items(QStringLiteral("faces")).size() == 1) {
                  suggestSize(item, state, model);
                }
              },
              false)
          // The faces' side keeps the designation (mitcad#6306) and the
          // class (mitcad#691) on it.
          .withOnChange([](CommandState& state, const CommandContext& model) {
            state.setChoice(kSide, sideOf(state.items(QStringLiteral("faces")), model));
            keepDesignationOnSide(state, model);
            keepClassOnSide(state, model, false);
          }),
  };
  // Faces selected before the command (the view's context menu offers
  // Thread first for them) suggest the size as a face picked in the open
  // command does: the first cylindrical one (mitcad#691).
  def.preselected = [](const Selection&, CommandState& state, const CommandContext& model) {
    const Selection& faces = state.items(QStringLiteral("faces"));
    for (const SelectionItem& item : faces) {
      if (cylinderOf(item, model)) {
        suggestSize(item, state, model);
        break;
      }
    }
    state.setChoice(kSide, sideOf(faces, model));
    keepDesignationOnSide(state, model);
    keepClassOnSide(state, model, false);
  };
  // An edited thread's side, read where its faces are before it (a modeled
  // or tapered thread replaces them): its designations and classes are
  // offered, what it was saved with stays (mitcad#6306).
  def.rolledBack = [](CommandState& state, const CommandContext& model) {
    state.setChoice(kSide, sideOf(state.items(QStringLiteral("faces")), model));
  };
  // The size the panel's settings are kept with (mitcad#1298): the first
  // cylindrical face's, the one that suggests the size. A new Thread on a
  // face of the same diameter and side starts from the last thread's
  // settings (CommandDef::settingsKey).
  def.settingsKey = [](const CommandState& state, const CommandContext& model) -> std::optional<PanelSizeKey> {
    for (const SelectionItem& item : state.items(QStringLiteral("faces"))) {
      if (const auto cylinder = cylinderOf(item, model)) {
        PanelSizeKey key;
        key.diameter = cylinder->first;
        key.side = cylinder->second ? kInternal : kExternal;
        return key;
      }
    }
    return std::nullopt;
  };
  def.inputs += threadInputs(context, {QStringLiteral("10"), QStringLiteral("M10x1.5"), QStringLiteral("6g")}, false,
                             nullptr);
  def.inputs.append(taperInput(nullptr));
  def.inputs += {
      choiceInput(QStringLiteral("direction"), QObject::tr("Direction"),
                  {{QStringLiteral("right"), QStringLiteral("Right Hand")},
                   {QStringLiteral("left"), QStringLiteral("Left Hand")}},
                  QStringLiteral("right"))
          .withTooltip(QObject::tr("The thread's hand; a right-hand thread tightens turning clockwise")),
      checkInput(QStringLiteral("modeled"), QObject::tr("Modeled"), false)
          .withTooltip(QObject::tr("Cut the thread into the geometry; otherwise only listed")),
      startsInput(nullptr),
      // A Whitworth thread's rounded crests and roots (mitcad#4186).
      roundedInput(),
      // An edited thread's values a change cannot go with (mitcad#7288).
      noteInput(QStringLiteral("kept_note"), keptNote, {}).withNoteEdit(clearKept),
  };
  // A modelled custom thread's own profile diameters (mitcad#7288).
  def.inputs += profileInputs();
  def.inputs += clearanceInputs(
      [](const CommandState& s) { return s.checked(QStringLiteral("modeled")) && !roundsThread(s); });
  for (InputDef& input : def.inputs) {
    if (input.id == kRadialClearance || input.id == kFlankClearance) {
      input.withPrintedFit(QStringLiteral("thread"));
    }
  }
  def.inputs += {
      checkInput(QStringLiteral("full_length"), QObject::tr("Full Length"), true)
          .withTooltip(QObject::tr("Thread the whole face; off: only Length of it, Offset from Thread Location's end")),
      valueInput(QStringLiteral("length"), QObject::tr("Length"), ValueKind::Length, QStringLiteral("10 mm")).withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("How long the thread is along the face's axis"))
          .withVisible(partial),
      valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm")).withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far from the end Thread Location names the thread starts"))
          .withVisible(partial),
      // Always there (mitcad#6672): over the whole face, too, it is the end
      // that Start names in the end treatments below. A tapered thread over
      // the whole face starts at it where both ends or neither is free
      // (mitcad#733).
      choiceInput(QStringLiteral("location"), QObject::tr("Thread Location"),
                  {{QStringLiteral("high_end"), QStringLiteral("High End")},
                   {QStringLiteral("low_end"), QStringLiteral("Low End")}},
                  QStringLiteral("high_end"))
          .withTooltip(locationTooltip(false))
          .withTooltipFor([](const CommandState& s) { return locationTooltip(tapers(s)); }),
  };
  def.inputs += chamferInputs(context);
  // A modelled thread's fade past ends of its part (mitcad#3136).
  def.inputs += fadeInputs(nullptr, true);
  // An undercut at ends of the thread (mitcad#3137).
  def.inputs += undercutInputs(context, nullptr, false);
  // A face that does not fit the thread (mitcad#1632): the note's button
  // fits it (the hole's or the shaft's value or dimension set to the
  // thread's diameter), the preview shows what moves with it, and OK adds
  // the thread and the fit as one undo step. The fit's choice is hidden;
  // the shared parameter's shows when the fit would change one.
  def.inputs += {
      choiceInput(kFitFaces, QObject::tr("Fit to Thread"),
                  {{QStringLiteral("keep"), QStringLiteral("Keep")}, {QStringLiteral("fit"), QStringLiteral("Fit")}},
                  QStringLiteral("keep"))
          .withVisible([](const CommandState&) { return false; }),
      choiceInput(kFitShared, QObject::tr("Shared Parameter"),
                  {{QStringLiteral("own"), QStringLiteral("Own Value")},
                   {QStringLiteral("parameter"), QStringLiteral("Change the Parameter")}},
                  QStringLiteral("own"))
          .withTooltip(QObject::tr("A parameter other places use too: change it everywhere, or give the dimension "
                                   "its own value"))
          .withVisible([](const CommandState& s) { return fitting(s) && !fitChoice(s).isEmpty(); }),
      noteInput(QStringLiteral("fit_note"), fitNote, fitNoteAction),
  };
  def.previewReported = keepFitReport;
  def.addOptions = [](QJsonObject& command, const CommandState& state) {
    if (fitting(state)) {
      command.insert(QStringLiteral("fit_faces"), true);
      command.insert(QStringLiteral("shared"), state.choice(kFitShared));
    }
  };
  def.note = fitText;
  def.enabled = [&context] { return hasBodies(context); };

  def.build = [](const CommandState& state, const CommandContext&) {
    // Values the thread keeps are never dropped in silence (mitcad#7288).
    if (const std::optional<KeptConflict> conflict = keptConflict(state)) {
      return Built::failure(conflict->message, conflict->input);
    }
    Built result;
    QJsonArray faces;
    for (const SelectionItem& item : state.items(QStringLiteral("faces"))) {
      faces.append(item.reference());
    }
    QJsonObject thread{{QStringLiteral("standard"), state.choice(QStringLiteral("standard"))}};
    // A library size without Custom (mitcad#4520).
    const QJsonObject library = customThread(state) ? QJsonObject() : librarySizeChoice(state);
    // A size of the table, or a custom thread's own (mitcad#893).
    if (!library.isEmpty()) {
      thread.insert(QStringLiteral("standard"), kCustom);
      thread.insert(QStringLiteral("class"), state.choice(QStringLiteral("class")));
    } else if (!customThread(state)) {
      thread.insert(QStringLiteral("designation"), state.choice(QStringLiteral("designation")));
      // (One saved without a class stays without, mitcad#7288.)
      if (const QString threadClass = state.choice(QStringLiteral("class")); !threadClass.isEmpty()) {
        thread.insert(QStringLiteral("class"), threadClass);
      }
    } else {
      // (Its class, when it has one, mitcad#4503.)
      insertCustomClass(state, thread);
    }
    if (state.choice(QStringLiteral("direction")) == QStringLiteral("left")) {
      thread.insert(QStringLiteral("right_handed"), false);
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("thread")},
                  {QStringLiteral("faces"), faces},
                  {QStringLiteral("thread"), thread},
                  {QStringLiteral("modeled"), state.checked(QStringLiteral("modeled"))}};
    if (!library.isEmpty()) {
      result.def.insert(QStringLiteral("custom"), library);
    } else if (customThread(state)) {
      result.def.insert(QStringLiteral("custom"), customSize(state));
      if (state.checked(QStringLiteral("modeled"))) {
        result.def.insert(kStarts, state.expression(kStarts));
      }
    }
    // Rounded crests and roots, without extra clearance (mitcad#4186).
    if (roundsThread(state)) {
      result.def.insert(kRounded, true);
    } else if (state.checked(QStringLiteral("modeled"))) {
      insertClearance(state, result.def);
    }
    if (!state.checked(QStringLiteral("full_length"))) {
      result.def.insert(QStringLiteral("length"), state.expression(QStringLiteral("length")));
      result.def.insert(QStringLiteral("offset"), state.expression(QStringLiteral("offset")));
      result.def.insert(QStringLiteral("location"), state.choice(QStringLiteral("location")));
    } else if (state.choice(QStringLiteral("location")) != QStringLiteral("high_end")) {
      // Over the whole face the location still says which end is the start
      // of the end treatments, a straight thread's too (mitcad#6672).
      result.def.insert(QStringLiteral("location"), state.choice(QStringLiteral("location")));
    }
    // A tapered taper pipe thread (mitcad#733).
    if (tapers(state)) {
      result.def.insert(QStringLiteral("taper"), true);
    }
    insertChamfer(state, result.def);
    insertFade(state, result.def, true);
    insertUndercut(state, result.def, false);
    insertKeptThread(state, result.def);
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    Selection faces;
    for (const QJsonValue& face : feature.value(QStringLiteral("faces")).toArray()) {
      faces.append(itemOf(face, context));
    }
    state.setItems(QStringLiteral("faces"), faces);
    const QJsonObject thread = feature.value(QStringLiteral("thread")).toObject();
    loadThreadInputs(thread, state, context);
    loadCustomSize(feature.value(QStringLiteral("custom")).toObject(), feature.value(kStarts), feature, state, context);
    state.setChoice(QStringLiteral("direction"),
                    thread.value(QStringLiteral("right_handed")).toBool(true) ? QStringLiteral("right") : QStringLiteral("left"));
    state.setChecked(QStringLiteral("modeled"), feature.value(QStringLiteral("modeled")).toBool());
    loadClearance(feature, feature, state, context);
    // An imported or JSON-made rounded thread stays rounded (mitcad#4186).
    state.setChecked(kRounded, feature.value(kRounded).toBool());
    const bool partial = feature.contains(QStringLiteral("length"));
    state.setChecked(QStringLiteral("full_length"), !partial);
    loadValue(state, QStringLiteral("length"), feature.value(QStringLiteral("length")), feature, context);
    loadValue(state, QStringLiteral("offset"), feature.value(QStringLiteral("offset")), feature, context);
    state.setChoice(QStringLiteral("location"), feature.value(QStringLiteral("location")).toString(QStringLiteral("high_end")));
    // A thread saved before mitcad#733 stays straight.
    state.setChecked(kTaperThread, feature.value(QStringLiteral("taper")).toBool());
    loadChamfer(feature, state, context);
    loadFade(feature, feature, state, context);
    loadUndercut(feature, feature, state, context);
    loadKeptThread(feature, state, context);
    // An edited thread is fitted by Auto Fix, not by the panel (mitcad#1632).
    state.setChecked(kFitEditing, true);
    // Its size stays when its faces are picked again (mitcad#1781).
    markSizeChosen(state);
  };

  // Starts are offered for a custom thread only (mitcad#893): a thread of a
  // standard size with starts has no inputs.
  def.canEdit = [](const QJsonObject& feature) {
    return !feature.contains(kStarts) ||
           str(feature.value(QStringLiteral("thread")).toObject(), "standard") == kCustom;
  };

  // The hover text's key line (mitcad#1235): `M76x2 6H, internal, modelled`.
  // A custom thread has no class, so its side is the faces' (measured only
  // then).
  def.keyText = [](const CommandState& state, const CommandContext& model) {
    return threadKey(state, model,
                     customThread(state) ? sideOf(state.items(QStringLiteral("faces")), model) : QString());
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added %1 thread %2 on %3 face(s)%4")
        .arg(state.checked(QStringLiteral("modeled")) ? QStringLiteral("modeled") : QStringLiteral("cosmetic"),
             sizeText(state))
        .arg(state.items(QStringLiteral("faces")).size())
        .arg(fadeText(state) + undercutText(state));
  };
  offerCurrentLibrarySizes(def);
  return def;
}

} // namespace mitcad::cmd
