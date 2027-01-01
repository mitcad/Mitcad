// SPDX-License-Identifier: MIT
// The CONSTRUCT group (U4): every construction plane, axis and point of the
// model (reference/construction-measure.md, "construction_plane, construction_axis,
// construction_point"), one command each in the menu. They share
// one shape: a definition type with references and values, so they are
// made from a table. Coordinate System (mitcad#1775) has a command of its
// own at the end.
#include "Commands.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <limits>
#include <memory>
#include <optional>
#include <utility>

#include <QDebug>
#include <QJsonArray>
#include <QRegularExpression>

#include "mitcad/geometry/datum.hpp"

#include "../framework/CommandRegistry.hpp"
#include "../framework/ModelShapes.hpp"
#include "CommandSupport.hpp"
#include "FramePicks.hpp"
#include "PlaceInputs.hpp"
#include "SketchNormal.hpp"
#include "SpatialPaths.hpp"

namespace mitcad {
namespace {

using namespace cmd;

// What a field of a definition takes.
enum class Field {
  Plane,    // a plane or planar face
  Line,     // an axis, a straight edge or sketch line
  Point,    // a point, vertex or sketch point
  Round,    // a cylinder, cone or torus face
  Tangent,  // a cylinder or cone face
  Face,     // any face, or a plane (mitcad#2282)
  Center,   // a circular edge or sketch circle, a sphere or torus face
  Path,     // sketch curves or edges joined end to end
  Distance, // a length
  Angle,    // an angle
  Along,    // a fraction of a path, or a length along it
  Offset,   // a length along the plane's normal, none when 0 (mitcad#1779)
  // Optional: an axis, an edge, a plane or a face of revolution, for its
  // direction (mitcad#2111).
  Direction,
  // A solid body, for its center of mass (mitcad#4148).
  Body,
};

struct FieldSpec {
  const char* key;
  const char* label;
  Field kind;
};

struct Spec {
  const char* id;
  const char* name;
  const char* icon;
  const char* tooltip;
  const char* featureType;
  const char* type;
  std::vector<FieldSpec> fields;
};

const std::vector<Spec>& specs() {
  static const std::vector<Spec> all = {
      // Planes
      {"construct.offset_plane", QT_TRANSLATE_NOOP("QObject", "Offset Plane"), "offset-plane",
       QT_TRANSLATE_NOOP("QObject", "A construction plane parallel to a plane or planar face"),
       "construction_plane", "offset",
       {{"plane", QT_TRANSLATE_NOOP("QObject", "Plane"), Field::Plane},
        {"distance", QT_TRANSLATE_NOOP("QObject", "Distance"), Field::Distance}}},
      {"construct.plane_angle", QT_TRANSLATE_NOOP("QObject", "Plane at Angle"), "plane-angle",
       QT_TRANSLATE_NOOP("QObject", "A plane through a line, turned from a reference plane"),
       "construction_plane", "angle",
       {{"line", QT_TRANSLATE_NOOP("QObject", "Line"), Field::Line},
        {"angle", QT_TRANSLATE_NOOP("QObject", "Angle"), Field::Angle},
        {"plane", QT_TRANSLATE_NOOP("QObject", "Reference Plane"), Field::Plane}}},
      {"construct.tangent_plane", QT_TRANSLATE_NOOP("QObject", "Tangent Plane"), "plane-tangent",
       QT_TRANSLATE_NOOP("QObject", "A plane touching a cylinder or cone, turned from a reference plane"),
       "construction_plane", "tangent",
       {{"face", QT_TRANSLATE_NOOP("QObject", "Face"), Field::Tangent},
        {"angle", QT_TRANSLATE_NOOP("QObject", "Angle"), Field::Angle},
        {"plane", QT_TRANSLATE_NOOP("QObject", "Reference Plane"), Field::Plane},
        {"offset", QT_TRANSLATE_NOOP("QObject", "Offset"), Field::Offset}}},
      {"construct.midplane", QT_TRANSLATE_NOOP("QObject", "Midplane"), "plane-mid",
       QT_TRANSLATE_NOOP("QObject", "A plane halfway between two planes"),
       "construction_plane", "midplane",
       {{"plane1", QT_TRANSLATE_NOOP("QObject", "Plane 1"), Field::Plane},
        {"plane2", QT_TRANSLATE_NOOP("QObject", "Plane 2"), Field::Plane}}},
      {"construct.plane_two_edges", QT_TRANSLATE_NOOP("QObject", "Plane Through Two Edges"), "plane-edges",
       QT_TRANSLATE_NOOP("QObject", "A plane through two lines that lie in one plane"),
       "construction_plane", "two_edges",
       {{"line1", QT_TRANSLATE_NOOP("QObject", "Line 1"), Field::Line},
        {"line2", QT_TRANSLATE_NOOP("QObject", "Line 2"), Field::Line}}},
      {"construct.plane_three_points", QT_TRANSLATE_NOOP("QObject", "Plane Through Three Points"), "plane-points",
       QT_TRANSLATE_NOOP("QObject", "A plane through three points"),
       "construction_plane", "three_points",
       {{"point1", QT_TRANSLATE_NOOP("QObject", "Point 1"), Field::Point},
        {"point2", QT_TRANSLATE_NOOP("QObject", "Point 2"), Field::Point},
        {"point3", QT_TRANSLATE_NOOP("QObject", "Point 3"), Field::Point}}},
      {"construct.plane_tangent_point", QT_TRANSLATE_NOOP("QObject", "Plane Tangent to Face at Point"), "plane-tangent",
       QT_TRANSLATE_NOOP("QObject", "A plane touching a face where it is nearest to a point"),
       "construction_plane", "tangent_at_point",
       {{"face", QT_TRANSLATE_NOOP("QObject", "Face"), Field::Face},
        {"point", QT_TRANSLATE_NOOP("QObject", "Point"), Field::Point},
        {"offset", QT_TRANSLATE_NOOP("QObject", "Offset"), Field::Offset}}},
      {"construct.plane_perpendicular_point", QT_TRANSLATE_NOOP("QObject", "Plane Perpendicular to Face at Point"),
       "plane-perpendicular",
       QT_TRANSLATE_NOOP("QObject", "A plane square to a face where it is nearest to a point, turned about its normal"),
       "construction_plane", "perpendicular_at_point",
       {{"face", QT_TRANSLATE_NOOP("QObject", "Face"), Field::Face},
        {"point", QT_TRANSLATE_NOOP("QObject", "Point"), Field::Point},
        {"angle", QT_TRANSLATE_NOOP("QObject", "Angle"), Field::Angle},
        {"reference", QT_TRANSLATE_NOOP("QObject", "Reference"), Field::Direction}}},
      {"construct.plane_along_path", QT_TRANSLATE_NOOP("QObject", "Plane Along Path"), "plane-path",
       QT_TRANSLATE_NOOP("QObject", "A plane across a path, part way along it"),
       "construction_plane", "along_path",
       {{"path", QT_TRANSLATE_NOOP("QObject", "Path"), Field::Path},
        {"distance", QT_TRANSLATE_NOOP("QObject", "Distance"), Field::Along}}},
      {"construct.plane_edge_point", QT_TRANSLATE_NOOP("QObject", "Plane Through Edge and Point"), "plane-edges",
       QT_TRANSLATE_NOOP("QObject", "A plane through a line and a point"),
       "construction_plane", "edge_and_point",
       {{"line", QT_TRANSLATE_NOOP("QObject", "Line"), Field::Line},
        {"point", QT_TRANSLATE_NOOP("QObject", "Point"), Field::Point}}},
      {"construct.plane_normal_point", QT_TRANSLATE_NOOP("QObject", "Plane Normal to Path at Point"), "plane-path",
       QT_TRANSLATE_NOOP("QObject", "A plane across a path where it is nearest to a point"),
       "construction_plane", "normal_at_point",
       {{"path", QT_TRANSLATE_NOOP("QObject", "Path"), Field::Path},
        {"point", QT_TRANSLATE_NOOP("QObject", "Point"), Field::Point}}},
      {"construct.plane_offset_point", QT_TRANSLATE_NOOP("QObject", "Offset Plane Through Point"), "offset-plane",
       QT_TRANSLATE_NOOP("QObject", "A plane parallel to a plane or planar face, through a point"),
       "construction_plane", "offset_through_point",
       {{"plane", QT_TRANSLATE_NOOP("QObject", "Plane"), Field::Plane},
        {"point", QT_TRANSLATE_NOOP("QObject", "Point"), Field::Point}}},
      // Axes
      {"construct.axis_cylinder", QT_TRANSLATE_NOOP("QObject", "Axis Through Cylinder/Cone/Torus"), "construction-axis",
       QT_TRANSLATE_NOOP("QObject", "The axis of a cylinder, cone or torus"),
       "construction_axis", "circular_face",
       {{"face", QT_TRANSLATE_NOOP("QObject", "Face"), Field::Round}}},
      {"construct.axis_perpendicular", QT_TRANSLATE_NOOP("QObject", "Axis Perpendicular at Point"), "construction-axis",
       QT_TRANSLATE_NOOP("QObject", "Normal to a face where it is nearest to a point"),
       "construction_axis", "perpendicular_at_point",
       {{"face", QT_TRANSLATE_NOOP("QObject", "Face"), Field::Face},
        {"point", QT_TRANSLATE_NOOP("QObject", "Point"), Field::Point}}},
      {"construct.axis_two_planes", QT_TRANSLATE_NOOP("QObject", "Axis Through Two Planes"), "construction-axis",
       QT_TRANSLATE_NOOP("QObject", "Where two planes meet"),
       "construction_axis", "two_planes",
       {{"plane1", QT_TRANSLATE_NOOP("QObject", "Plane 1"), Field::Plane},
        {"plane2", QT_TRANSLATE_NOOP("QObject", "Plane 2"), Field::Plane}}},
      {"construct.axis_two_points", QT_TRANSLATE_NOOP("QObject", "Axis Through Two Points"), "construction-axis",
       QT_TRANSLATE_NOOP("QObject", "From one point to another"),
       "construction_axis", "two_points",
       {{"point1", QT_TRANSLATE_NOOP("QObject", "Point 1"), Field::Point},
        {"point2", QT_TRANSLATE_NOOP("QObject", "Point 2"), Field::Point}}},
      {"construct.axis_edge", QT_TRANSLATE_NOOP("QObject", "Axis Through Edge"), "construction-axis",
       QT_TRANSLATE_NOOP("QObject", "Along a straight edge"),
       "construction_axis", "edge",
       {{"edge", QT_TRANSLATE_NOOP("QObject", "Edge"), Field::Line}}},
      // Through a point, parallel to an axis, a straight edge or a sketch
      // line (mitcad#5563).
      {"construct.axis_parallel_point", QT_TRANSLATE_NOOP("QObject", "Axis Parallel Through Point"), "construction-axis",
       QT_TRANSLATE_NOOP("QObject", "Through a point, parallel to an axis or straight edge"),
       "construction_axis", "parallel_through_point",
       {{"line", QT_TRANSLATE_NOOP("QObject", "Line"), Field::Line},
        {"point", QT_TRANSLATE_NOOP("QObject", "Point"), Field::Point}}},
      {"construct.axis_normal_face", QT_TRANSLATE_NOOP("QObject", "Axis Perpendicular to Face at Point"), "construction-axis",
       QT_TRANSLATE_NOOP("QObject", "Through a point, along the face's normal nearest to it"),
       "construction_axis", "normal_to_face_at_point",
       {{"face", QT_TRANSLATE_NOOP("QObject", "Face"), Field::Face},
        {"point", QT_TRANSLATE_NOOP("QObject", "Point"), Field::Point}}},
      // Points
      {"construct.point_vertex", QT_TRANSLATE_NOOP("QObject", "Point at Vertex"), "construction-point",
       QT_TRANSLATE_NOOP("QObject", "At a vertex or another point"),
       "construction_point", "point",
       {{"point", QT_TRANSLATE_NOOP("QObject", "Point"), Field::Point}}},
      {"construct.point_two_edges", QT_TRANSLATE_NOOP("QObject", "Point Through Two Edges"), "construction-point",
       QT_TRANSLATE_NOOP("QObject", "Where two lines or their extensions meet"),
       "construction_point", "two_edges",
       {{"line1", QT_TRANSLATE_NOOP("QObject", "Line 1"), Field::Line},
        {"line2", QT_TRANSLATE_NOOP("QObject", "Line 2"), Field::Line}}},
      {"construct.point_three_planes", QT_TRANSLATE_NOOP("QObject", "Point Through Three Planes"), "construction-point",
       QT_TRANSLATE_NOOP("QObject", "Where three planes meet"),
       "construction_point", "three_planes",
       {{"plane1", QT_TRANSLATE_NOOP("QObject", "Plane 1"), Field::Plane},
        {"plane2", QT_TRANSLATE_NOOP("QObject", "Plane 2"), Field::Plane},
        {"plane3", QT_TRANSLATE_NOOP("QObject", "Plane 3"), Field::Plane}}},
      {"construct.point_center", QT_TRANSLATE_NOOP("QObject", "Point at Center of Circle/Sphere/Torus"), "construction-point",
       QT_TRANSLATE_NOOP("QObject", "The center of a circular edge, a sphere or a torus"),
       "construction_point", "center",
       {{"entity", QT_TRANSLATE_NOOP("QObject", "Entity"), Field::Center}}},
      {"construct.point_edge_plane", QT_TRANSLATE_NOOP("QObject", "Point at Edge and Plane"), "construction-point",
       QT_TRANSLATE_NOOP("QObject", "Where a line meets a plane"),
       "construction_point", "edge_and_plane",
       {{"line", QT_TRANSLATE_NOOP("QObject", "Line"), Field::Line},
        {"plane", QT_TRANSLATE_NOOP("QObject", "Plane"), Field::Plane}}},
      {"construct.point_along_path", QT_TRANSLATE_NOOP("QObject", "Point Along Path"), "construction-point",
       QT_TRANSLATE_NOOP("QObject", "Part way along a path"),
       "construction_point", "along_path",
       {{"path", QT_TRANSLATE_NOOP("QObject", "Path"), Field::Path},
        {"distance", QT_TRANSLATE_NOOP("QObject", "Distance"), Field::Along}}},
      // A body's volume centroid at uniform density (mitcad#4148), listed
      // last among the points (default.json).
      {"construct.point_body_center", QT_TRANSLATE_NOOP("QObject", "Point at Body Center of Mass"),
       "construction-point",
       QT_TRANSLATE_NOOP("QObject", "At the center of mass of a solid body, its density taken as even throughout"),
       "construction_point", "body_center",
       {{"body", QT_TRANSLATE_NOOP("QObject", "Body"), Field::Body}}},
  };
  return all;
}

bool isSelection(Field kind) {
  return kind != Field::Distance && kind != Field::Angle && kind != Field::Along && kind != Field::Offset;
}

// Whether a value's text is a plain zero ("0", "0 mm", "-0.0 in"): a
// tangent plane's offset is then left out of the definition (mitcad#1779),
// so that the plane is saved as one without it.
bool plainZero(const QString& text) {
  static const QRegularExpression zero(QStringLiteral(R"(^\s*[-+]?(0+\.?0*|\.0+)\s*[A-Za-z"]*\s*$)"));
  return text.trimmed().isEmpty() || zero.match(text).hasMatch();
}

// Where a tangent plane touches its face, and the normal there before
// Reverse Normal,
// from the shown preview (CommandDef::previewReported): the previewed plane
// moved back by its offset, for the offset's arrow (mitcad#1779). Nothing to
// compute again.
const QString kTouch = QStringLiteral("tangent_touch");

bool keepTouch(QJsonObject& report, CommandState& state) {
  QJsonObject touch;
  const QJsonObject datum = report.value(QStringLiteral("datum")).toObject();
  const QJsonArray origin = datum.value(QStringLiteral("origin")).toArray();
  const QJsonArray normal = datum.value(QStringLiteral("normal")).toArray();
  if (origin.size() == 3 && normal.size() == 3) {
    double offset = state.value(QStringLiteral("offset"));
    if (!std::isfinite(offset)) {
      offset = 0.0;
    }
    const double sign = state.checked(QStringLiteral("flip")) ? -1.0 : 1.0;
    QJsonArray at;
    QJsonArray along;
    for (int i = 0; i < 3; ++i) {
      const double n = sign * normal.at(i).toDouble();
      along.append(n);
      at.append(origin.at(i).toDouble() - offset * n);
    }
    touch.insert(QStringLiteral("origin"), at);
    touch.insert(QStringLiteral("normal"), along);
  }
  state.setObject(kTouch, touch);
  return false;
}

// A construction plane's normal in its preview (mitcad#2048): a short arrow
// along the previewed plane's normal, Reverse Normal included, from the
// plane's origin (mitcad#6564, GitHub mitcad/Mitcad#1910: at a corner of the
// drawn rectangle, which is fitted to what the plane is made from, its place
// read as random). The plane is drawn without a front or a back, so the
// marker is what shows Reverse Normal. Left out where the command's own
// arrow shows the normal there: Offset Plane's Distance, a tangent plane's
// Offset.
std::vector<PreviewMarker> planeNormalMarker(const QJsonObject& report) {
  const QJsonObject datum = report.value(QStringLiteral("datum")).toObject();
  if (datum.value(QStringLiteral("type")).toString() != QStringLiteral("plane") ||
      datum.value(QStringLiteral("origin")).toArray().size() != 3) {
    return {};
  }
  const gp_Vec normal = vectorOf(datum.value(QStringLiteral("normal")));
  if (normal.Magnitude() < 1e-9) {
    return {};
  }
  PreviewMarker marker;
  marker.label = QStringLiteral("normal");
  marker.point = pointOf(datum.value(QStringLiteral("origin")));
  marker.direction = gp_Dir(normal);
  marker.unlessArrow = true;
  // Captioned Plane normal (mitcad#3895, GitHub mitcad/Mitcad#1195): an
  // arrow that takes no drag says what it is, so that it is not read
  // as a handle that does not work. The log keeps "normal".
  marker.captioned = true;
  marker.caption = QObject::tr("Plane normal");
  return {marker};
}

// Plane Along Path's preview (mitcad#3529, GitHub mitcad/Mitcad#1194): the
// path marked where Distance 0 and Distance 1 put the plane, as the model
// reports them with the preview (`path_limits`: the path resolved as the
// plane resolves it, its chain's order, its stored direction and the
// occurrences it is linked from included, in the datum's coordinates and
// placed as the datum is). With Physical Distance on, the marks say the
// Length there: 0 and the path's length in the document's unit. At a
// closed path's seam one mark says both. The plane's normal is no marker
// here (mitcad#3895, GitHub mitcad/Mitcad#1195: a dark arrow that took no
// drag read as a disabled handle): the Distance handle (alongPathHandle)
// is an arrow along it that drags the plane along the path.
std::vector<PreviewMarker> alongPathMarkers(const QJsonObject& report, const CommandState& state,
                                            const CommandContext& context) {
  std::vector<PreviewMarker> markers;
  const QJsonObject limits = report.value(QStringLiteral("path_limits")).toObject();
  const QJsonValue start = limits.value(QStringLiteral("start"));
  const QJsonValue end = limits.value(QStringLiteral("end"));
  const double length = limits.value(QStringLiteral("length")).toDouble();
  if (start.toArray().size() == 3 && end.toArray().size() == 3 && std::isfinite(length)) {
    const bool physical = state.checked(QStringLiteral("physical"));
    const QString first = physical ? lengthText(0.0, context) : QStringLiteral("0");
    const QString last = physical ? lengthText(length, context) : QStringLiteral("1");
    if (limits.value(QStringLiteral("closed")).toBool()) {
      const QString both = physical ? QObject::tr("Length %1 and %2") : QObject::tr("Distance %1 and %2");
      markers.push_back({both.arg(first, last), pointOf(start)});
    } else {
      const QString one = physical ? QObject::tr("Length %1") : QObject::tr("Distance %1");
      markers.push_back({one.arg(first), pointOf(start)});
      markers.push_back({one.arg(last), pointOf(end)});
    }
  }
  return markers;
}

// Plane Along Path's Distance handle (mitcad#3895, GitHub
// mitcad/Mitcad#1195): an arrow from where the shown preview's plane
// stands on its path, along the plane's normal (the path's tangent there,
// Reverse Normal included, so that it still shows which way the normal
// points), which drags the Distance, or with Physical Distance the
// Length: a drag along it moves the plane along the path. Placed by the
// preview's own report (`datum` and `path_limits`' `at` and `tangent`), so
// that the value it starts from and the place it stands at are of one
// preview. Its origin is where the plane stands, so each preview places it
// again; one named handle (element 0) keeps its drag through that, and a
// path that bends is followed as the drag goes on, each step along the
// tangent where the plane is. Against the tangent (Reverse Normal) a drag
// towards the head lowers the value. The value stays on the path, from 0
// to 1 (or to the path's length). None without a preview or limits.
//
// Point Along Path's Distance handle (mitcad#4639, GitHub
// mitcad/Mitcad#1524) is the same arrow from where the previewed point
// stands (the datum's `point`), along the path's tangent there: a point has
// no normal of its own, and the Distance grows along the tangent.
std::optional<Manipulator> alongPathHandle(const QJsonObject& report, bool physical) {
  const QJsonObject datum = report.value(QStringLiteral("datum")).toObject();
  const QJsonObject limits = report.value(QStringLiteral("path_limits")).toObject();
  const double length = limits.value(QStringLiteral("length")).toDouble();
  const QJsonValue at = limits.value(QStringLiteral("at"));
  const gp_Vec tangent = vectorOf(limits.value(QStringLiteral("tangent")));
  if (!at.isDouble() || !std::isfinite(at.toDouble()) || !std::isfinite(length) || length <= 0.0 ||
      tangent.Magnitude() < 1e-9) {
    return std::nullopt;
  }
  const QString type = datum.value(QStringLiteral("type")).toString();
  gp_Pnt from;
  gp_Vec way;
  double sign = 1.0;
  if (type == QStringLiteral("plane")) {
    const gp_Vec normal = vectorOf(datum.value(QStringLiteral("normal")));
    if (datum.value(QStringLiteral("origin")).toArray().size() != 3 || normal.Magnitude() < 1e-9) {
      return std::nullopt;
    }
    // The plane's normal is the tangent, or against it with Reverse Normal.
    const double along = normal.Normalized().Dot(tangent.Normalized());
    if (std::abs(along) < 0.5) {
      return std::nullopt;
    }
    from = pointOf(datum.value(QStringLiteral("origin")));
    way = normal;
    sign = along > 0.0 ? 1.0 : -1.0;
  } else if (type == QStringLiteral("point")) {
    if (datum.value(QStringLiteral("point")).toArray().size() != 3) {
      return std::nullopt;
    }
    from = pointOf(datum.value(QStringLiteral("point")));
    way = tangent;
  } else {
    return std::nullopt;
  }
  Manipulator handle = arrow(from, gp_Dir(way));
  // Millimetres along the arrow per unit of the value: the path's length
  // per Distance, one per millimetre of Length.
  handle.factor = sign * (physical ? 1.0 : length);
  handle.base = physical ? at.toDouble() : at.toDouble() / length;
  handle.minimum = 0.0;
  handle.maximum = physical ? length : 1.0;
  // The path's whole size in the value's unit: a drag steps finely enough
  // on a short path (Manipulator::scale, mitcad#1431).
  handle.scale = physical ? length : 1.0;
  handle.element = 0;
  return handle;
}

// Plane Perpendicular to Face at Point (mitcad#2111): where the shown
// preview stands on its face, the face's normal there (the plane's y axis
// before Flip) and where its angle 0 points, for the Angle's ring. Nothing
// to compute again.
const QString kPerpendicular = QStringLiteral("perpendicular_frame");

bool keepPerpendicular(QJsonObject& report, CommandState& state) {
  QJsonObject frame;
  const QJsonObject datum = report.value(QStringLiteral("datum")).toObject();
  const QJsonArray origin = datum.value(QStringLiteral("origin")).toArray();
  const gp_Vec x = vectorOf(datum.value(QStringLiteral("x_axis")));
  gp_Vec normal = vectorOf(datum.value(QStringLiteral("y_axis")));
  if (origin.size() == 3 && x.Magnitude() > 1e-9 && normal.Magnitude() > 1e-9) {
    if (state.checked(QStringLiteral("flip"))) {
      normal.Reverse();
    }
    double angle = state.value(QStringLiteral("angle"));
    if (!std::isfinite(angle)) {
      angle = 0.0;
    }
    // The x axis turned back about the normal by the angle.
    const gp_Vec start = x * std::cos(angle) - normal.Normalized().Crossed(x) * std::sin(angle);
    QJsonArray along;
    QJsonArray zero;
    for (int i = 1; i <= 3; ++i) {
      along.append(normal.Coord(i));
      zero.append(start.Coord(i));
    }
    frame.insert(QStringLiteral("origin"), origin);
    frame.insert(QStringLiteral("normal"), along);
    frame.insert(QStringLiteral("reference"), zero);
  }
  state.setObject(kPerpendicular, frame);
  return false;
}

// The plane a sketch lies in, for a plane input given the sketch's profile
// or the sketch itself (mitcad#2167): the sketch's own plane reference (an
// origin or construction plane, a planar face), so that the new plane
// follows it. A sketch off that plane (a placement's offset), on a curved
// face or one the model does not answer for stays as picked, and the model
// then says that it is no plane.
SelectionItem sketchPlaneItem(const SelectionItem& item, const CommandContext& context) {
  if (item.kind != SelectKind::Profile && item.kind != SelectKind::Sketch) {
    return item;
  }
  try {
    const QJsonObject sketch = context.queryObject(
        {{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), item.owner}});
    if (sketch.value(QStringLiteral("surface")).isObject()) {
      return item;
    }
    SelectionItem plane = itemOf(sketch.value(QStringLiteral("plane")), context);
    if (!plane.isValid() || !isPlanar(plane)) {
      return item;
    }
    plane.occurrence = item.occurrence;
    // In the plane, not moved off it by the sketch's placement: in the
    // design's own coordinates both frames compare as they are.
    if (item.occurrence.isEmpty()) {
      const auto own = frameOf(item, context);
      const auto carrier = frameOf(plane, context);
      if (own && carrier &&
          (!own->normal.IsParallel(carrier->normal, 1e-9) ||
           std::abs(gp_Vec(carrier->origin, own->origin).Dot(gp_Vec(carrier->normal))) > 1e-6)) {
        return item;
      }
    }
    qDebug().noquote() << QStringLiteral("Construction plane: %1 of %2 taken as its sketch's plane: %3")
                              .arg(item.kind == SelectKind::Profile ? QStringLiteral("a profile")
                                                                    : QStringLiteral("the sketch"),
                                   item.owner, plane.logDescription());
    return plane;
  } catch (const std::exception&) {
    return item;
  }
}

InputDef fieldInput(const FieldSpec& field, const CommandContext& context) {
  const QString key = QString::fromLatin1(field.key);
  const QString name = QObject::tr(field.label);
  const auto face = [&](std::function<bool(const QString&)> geometry) {
    return selectionInput(key, name, SelectKind::Face, 1, 1)
        .withAccepts([geometry](const SelectionItem& item) { return geometry(item.geometry); });
  };
  switch (field.kind) {
  case Field::Plane:
    // A sketch's profile clicked in the view, or the sketch picked in the
    // Browser or the timeline, stands for the plane the sketch lies in
    // (mitcad#2167).
    return selectionInput(key, name, kPlaneKinds | SelectKind::Profile | SelectKind::Sketch, 1, 1)
        .withTooltip(QObject::tr("A plane or a planar face"))
        .withAccepts([](const SelectionItem& item) {
          return isPlanar(item) || item.kind == SelectKind::Profile || item.kind == SelectKind::Sketch;
        })
        .withConvertNow([](const SelectionItem& item, const CommandState&, const CommandContext& context) {
          return sketchPlaneItem(item, context);
        });
  case Field::Line:
    // A curve feature's straight curve too (mitcad#5478: a Curve Through
    // Points of two points made Straight); the model says in words when
    // the curve is not one straight line.
    return selectionInput(key, name, kLineInputKinds, 1, 1)
        .withTooltip(QObject::tr("An axis, a straight edge, a sketch line or a curve feature's straight curve"))
        .withAccepts(isLineInputItem)
        .withRefusedHint([](const SelectionItem& item, const CommandState&) { return notACurveFeature(item); });
  case Field::Point:
    return selectionInput(key, name, kPointKinds, 1, 1)
        .withTooltip(QObject::tr("A vertex, a sketch point or a construction point"));
  case Field::Round: {
    // Several faces for new axes, an axis through each (mitcad#2670, GitHub
    // mitcad/Mitcad#726); an axis's edit keeps its one face.
    InputDef input = face([](const QString& g) {
      return g == QStringLiteral("cylinder") || g == QStringLiteral("cone") || g == QStringLiteral("torus");
    });
    input.max = 0;
    input.editMax = 1;
    return input.withTooltip(QObject::tr("A cylinder, cone or torus face; several make an axis each"));
  }
  case Field::Tangent:
    return face([](const QString& g) { return g == QStringLiteral("cylinder") || g == QStringLiteral("cone"); });
  case Field::Face:
    // A face, or a plane standing for a planar face: its whole plane
    // (mitcad#2282, the model's `FaceOrPlane`).
    return selectionInput(key, name, kPlaneKinds, 1, 1).withTooltip(QObject::tr("A face or a plane"));
  case Field::Center:
    return selectionInput(key, name, SelectKind::Edge | SelectKind::SketchCurve | SelectKind::Face, 1, 1)
        .withTooltip(QObject::tr("A circular edge or sketch circle, a sphere or a torus"))
        .withAccepts([](const SelectionItem& item) {
          return isCircular(item) || item.geometry == QStringLiteral("sphere") ||
                 item.geometry == QStringLiteral("torus");
        });
  case Field::Path:
    // A 3D sketch's curves too, or its route whole from the Browser or the
    // timeline (mitcad#1550); a surface body's free edges, single ones
    // (mitcad#2889).
    return selectionInput(key, name, kPathKinds | SelectKind::Sketch, 1, 0)
        .withTooltip(
            QObject::tr("Sketch curves or edges joined end to end, an intersection curve, or 3D sketch curves"))
        .withAccepts([&context](const SelectionItem& item) { return spatialPathTakes(item, context); })
        .withRefusedHint(
            [&context](const SelectionItem& item, const CommandState&) { return spatialPathRefusal(item, context); })
        .withOnPick([key](const SelectionItem& item, CommandState& state,
                          const CommandContext& model) { takeWholeRoute(item, state, model, key); },
                    false)
        .withItemsText([key](const Selection& items, const CommandState& state, const CommandContext& model) {
          return spatialRouteListing(items, false, keptPathReversed(state, key), model, key);
        })
        .withItemsWords([key](const Selection& items, const CommandState& state, const CommandContext& model) {
          return spatialRouteWords(items, false, keptPathReversed(state, key), model, key);
        })
        .withFreeEdges();
  case Field::Distance:
    // Offset Plane's: signed, so that the plane can lie on the other side
    // (mitcad#2048).
    // Preferences › General › Default distance when one is set (mitcad#3245).
    return valueInput(key, name, ValueKind::Length, QStringLiteral("10 mm"))
        .withTooltip(QObject::tr("Along the reference's normal; negative puts the plane on the other side"))
        .withDefaultDistance();
  case Field::Angle:
    return valueInput(key, name, ValueKind::Angle, QStringLiteral("45 deg"));
  case Field::Offset:
    return valueInput(key, name, ValueKind::Length, QStringLiteral("0 mm"))
        .withTooltip(QObject::tr("Moves the plane along its normal: away from the face, or into it when negative"));
  case Field::Direction:
    return selectionInput(key, name, kAxisKinds | SelectKind::Plane, 0, 1)
        .withTooltip(QObject::tr("Where the angle starts: an edge, an axis, a plane or a cylinder"))
        .withAccepts([](const SelectionItem& item) { return isAxial(item) || isPlanar(item); });
  case Field::Body:
    // A mesh body is not taken; the model says so of a surface body
    // (mitcad#4148).
    return selectionInput(key, name, SelectKind::Body, 1, 1)
        .withoutMeshes()
        .withTooltip(QObject::tr("A solid body, of this component or another"));
  case Field::Along:
    break;
  }
  return valueInput(key, name, ValueKind::Unitless, QStringLiteral("0.5"));
}

// The selection input a manipulator stands on.
QString firstSelection(const Spec& spec) {
  for (const FieldSpec& field : spec.fields) {
    if (isSelection(field.kind)) {
      return QString::fromLatin1(field.key);
    }
  }
  return QString();
}

QJsonValue pathRef(const Selection& items, Built& error, const CommandContext& context, bool reversed) {
  // Free edges of a surface body among edges of it (mitcad#2889).
  if (std::any_of(items.begin(), items.end(), [](const SelectionItem& item) { return isOpeningEdge(item); })) {
    return edgePathOf(items, false, error, QStringLiteral("path"), context, reversed);
  }
  // Curves of a 3D sketch, or the sketch whole: its typed path
  // (mitcad#1550), one curve or a route of several.
  if (!spatialOwner(items, context).isEmpty() || (items.size() == 1 && wholeSketchPick(items.first()))) {
    return pathOf(items, false, error, QStringLiteral("path"), context, reversed);
  }
  if (items.first().kind == SelectKind::SketchCurve) {
    // One curve of a 2D sketch, or several of one sketch joined end to end
    // (the model's `{"sketch", "curves"}`, mitcad#3700), picked in the view
    // or kept from the edited datum; a kept direction against the chain
    // stays (keep2dPathDirection).
    QJsonValue path = items.size() == 1 ? QJsonValue(items.first().reference())
                                        : pathOf(items, false, error, QStringLiteral("path"), PathPicks::CurveFeatures);
    if (!error.error.isEmpty()) {
      return QJsonValue();
    }
    if (reversed && path.isObject()) {
      QJsonObject o = path.toObject();
      o.insert(QStringLiteral("reversed"), true);
      path = o;
    }
    return path;
  }
  return pathOf(items, false, error, QStringLiteral("path"), PathPicks::CurveFeatures);
}

// The direction of an edited datum's path along curves of a 2D sketch
// (mitcad#3700), kept as a 3D sketch's is (keepPathDirection): a path the
// model's commands saved against its chain keeps running that way while
// its first curve stays the same.
void keep2dPathDirection(const QJsonValue& path, CommandState& state, const QString& key) {
  const QJsonObject o = path.toObject();
  if (!o.value(QStringLiteral("sketch")).isString()) {
    return;
  }
  SpatialPathParts parts;
  parts.sketch = o.value(QStringLiteral("sketch")).toString();
  if (o.value(QStringLiteral("curve")).isString()) {
    parts.curves << o.value(QStringLiteral("curve")).toString();
  }
  for (const QJsonValue& curve : o.value(QStringLiteral("curves")).toArray()) {
    parts.curves << curve.toString();
  }
  parts.reversed = o.value(QStringLiteral("reversed")).toBool();
  state.setObject(key + QStringLiteral("_direction"), keptDirection(parts));
}

// Where the occurrence at `path` places its component in the design; the
// identity for the root's empty path and for one that leads nowhere.
gp_Trsf placementAt(const QString& path, const CommandContext& context) {
  if (path.isEmpty()) {
    return gp_Trsf();
  }
  try {
    return occurrenceWorldIn(componentsOf(context).value(QStringLiteral("occurrences")).toArray(), path)
        .value_or(gp_Trsf());
  } catch (const std::exception&) {
    return gp_Trsf();
  }
}

// The normal of `plane` as the view shows it beside `pick`, the geometry a
// Construct command is about (mitcad#6581; below, after DatumHome).
std::optional<gp_Dir> normalBeside(const SelectionItem& plane, const SelectionItem& pick, const CommandState& state,
                                   const CommandContext& context);

// Tangent Plane's reference plane at first (mitcad#446): the origin plane
// whose normal, turned onto the face's axis at right angles, points closest
// to the clicked point, so that angle 0 (180 deg when it points away from
// it) gives the plane touching the face there. An origin plane at right
// angles to the axis cannot be the reference. All compared in the design,
// where the face is seen (mitcad#6581): the axis is read there, the click
// is in the face's component's coordinates and the origin planes in the
// datum's component's.
void tangentReference(const SelectionItem& item, CommandState& state, const CommandContext& context) {
  const QString plane = QStringLiteral("plane");
  if (!item.at || !state.items(plane).isEmpty()) {
    return;
  }
  const auto axis = axisOf(item, context);
  if (!axis) {
    return;
  }
  const gp_Vec along(axis->second);
  const gp_Pnt clicked =
      gp_Pnt((*item.at)[0], (*item.at)[1], (*item.at)[2]).Transformed(placementAt(item.occurrence, context));
  gp_Vec towards(axis->first, clicked);
  towards -= along * towards.Dot(along);
  if (towards.Magnitude() < 1e-9) {
    return;
  }
  towards.Normalize();
  SelectionItem best;
  double closest = 0.0;
  for (const char* origin : {"xy", "xz", "yz"}) {
    const SelectionItem candidate = itemOf(QString::fromLatin1(origin), context);
    const std::optional<gp_Dir> facing = normalBeside(candidate, item, state, context);
    if (!facing) {
      continue;
    }
    gp_Vec normal(*facing);
    normal -= along * normal.Dot(along);
    if (normal.Magnitude() < 1e-6) {
      continue;
    }
    const double cosine = normal.Normalized().Dot(towards);
    if (std::abs(cosine) > std::abs(closest) + 1e-9) {
      best = candidate;
      closest = cosine;
    }
  }
  if (!best.isValid()) {
    return;
  }
  // Where the view draws the origin, as a click on the plane gives it.
  best.occurrence = context.originDrawnAt();
  state.setItems(plane, {best});
  // The side of the face, unless an angle was typed.
  const QString angle = QStringLiteral("angle");
  const QString typed = state.text(angle).trimmed();
  if (typed.isEmpty() || typed == QStringLiteral("0 deg") || typed == QStringLiteral("180 deg")) {
    state.setText(angle, closest < 0.0 ? QStringLiteral("180 deg") : QStringLiteral("0 deg"));
    state.setValue(angle, std::numeric_limits<double>::quiet_NaN());
  }
  qDebug().noquote() << QStringLiteral("Tangent Plane: reference plane %1, angle %2")
                            .arg(best.owner, state.text(angle));
}

// Geometry of other components (mitcad#1029): the datum is made in its
// component (an edited datum's own, else the active one), seen where the
// view shows the finished datum (seenOccurrence(): the component's first
// shown occurrence, mitcad#6471), or at the occurrence an edited datum's
// links were made at while it still places the component. A face, edge or
// vertex picked in an occurrence of another component is linked from there
// (the model's `links`, reference/construction-measure.md
// "construction_plane, construction_axis, construction_point"), so that the
// other component need not be activated.
struct DatumHome {
  QString component = QStringLiteral("C0");
  QString occurrence; // empty: the root
};

// What an edited datum keeps for homeOf(): its component and its links'
// target.
const QString kHome = QStringLiteral("datum_home");

DatumHome homeOf(const CommandState& state, const CommandContext& context) {
  DatumHome home;
  const QJsonObject kept = state.object(kHome);
  if (kept.contains(QStringLiteral("component"))) {
    home.component = str(kept, "component");
  } else {
    try {
      home.component = componentsOf(context).value(QStringLiteral("active")).toString(QStringLiteral("C0"));
    } catch (const std::exception&) {
      // The root then.
    }
  }
  if (home.component == QStringLiteral("C0")) {
    return home;
  }
  const QString target = str(kept, "target");
  if (!target.isEmpty() && occurrenceComponent(target, context) == home.component) {
    home.occurrence = target;
    return home;
  }
  home.occurrence = seenOccurrence(home.component, context);
  return home;
}

// A face, edge or vertex picked in an occurrence of another component than
// the datum's: its body's link into `links`, `{"source": <its occurrence>,
// "target": <the datum's>}` with an empty path (the root) left out. False
// when the body is linked from another occurrence already (one link per
// body).
bool addDatumLink(QJsonObject& links, const SelectionItem& item, const DatumHome& home,
                  const CommandContext& context) {
  // A whole body too, for its center of mass (mitcad#4148).
  if (item.kind != SelectKind::Face && item.kind != SelectKind::Edge && item.kind != SelectKind::Vertex &&
      item.kind != SelectKind::Body) {
    return true;
  }
  const QString component = occurrenceComponent(item.occurrence, context);
  if (component.isEmpty() || component == home.component) {
    return true;
  }
  QJsonObject link;
  if (!item.occurrence.isEmpty()) {
    link.insert(QStringLiteral("source"), item.occurrence);
  }
  if (!home.occurrence.isEmpty()) {
    link.insert(QStringLiteral("target"), home.occurrence);
  }
  if (links.contains(item.owner) && links.value(item.owner).toObject() != link) {
    return false;
  }
  links.insert(item.owner, link);
  return true;
}

// Picks the model reads from a construction feature or a sketch (the item's
// owner) rather than from a body.
bool onDatumOrSketch(const SelectionItem& item) {
  // A curve feature's curve (mitcad#5478), which the model reads through
  // the same links.
  return item.kind == SelectKind::Plane || item.kind == SelectKind::Axis || item.kind == SelectKind::Point ||
         item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint || isFeatureCurve(item);
}

// A plane datum's frame is in its component's coordinates (frameOf), a
// pick's axis and middle where its occurrence places it in the design. The
// datum's component's own planes (its origin planes too) are turned as the
// pick is seen: by the pick's occurrence when that places the component,
// else by the one the pick is linked to (homeOf). Another component's plane
// is turned by the occurrence it is linked from. A face is read in the
// design already.
std::optional<gp_Dir> normalBeside(const SelectionItem& plane, const SelectionItem& pick, const CommandState& state,
                                   const CommandContext& context) {
  const std::optional<PlaneFrame> frame = frameOf(plane, context);
  if (!frame) {
    return std::nullopt;
  }
  if (plane.kind == SelectKind::Face) {
    return frame->normal;
  }
  const DatumHome home = homeOf(state, context);
  const QString component = planeComponent(plane, context); // empty: an origin plane
  QString seenAt = home.occurrence;
  if (!component.isEmpty() && component != home.component) {
    seenAt = linkSource(plane, component, context);
  } else if (occurrenceComponent(pick.occurrence, context) == home.component) {
    seenAt = pick.occurrence;
  }
  return frame->normal.Transformed(placementAt(seenAt, context));
}

// A construction plane, axis or point (mitcad#1035), or a sketch curve or
// point (mitcad#1039), of another component than the datum's: a link for
// its feature (the datum's, or the sketch) into `datumLinks` (the model's
// `datum_links`), from the occurrence the view shows it at, as
// addDatumLink() links a body. Origin datums are every component's own and
// need none.
void addDatumRefLink(QJsonObject& datumLinks, const SelectionItem& item, const DatumHome& home,
                     const CommandContext& context) {
  if (!onDatumOrSketch(item)) {
    return;
  }
  static const QStringList originDatums = {QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz"),
                                           QStringLiteral("x"),  QStringLiteral("y"),  QStringLiteral("z"),
                                           QStringLiteral("origin")};
  if (originDatums.contains(item.owner)) {
    return;
  }
  QString component;
  try {
    component = context
                    .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                  {QStringLiteral("uid"), item.owner}})
                    .value(QStringLiteral("component"))
                    .toString(QStringLiteral("C0"));
  } catch (const std::exception&) {
    return; // not a feature the model knows: left to the model
  }
  if (component == home.component) {
    return;
  }
  const QString source = linkSource(item, component, context);
  QJsonObject link;
  if (!source.isEmpty()) {
    link.insert(QStringLiteral("source"), source);
  }
  if (!home.occurrence.isEmpty()) {
    link.insert(QStringLiteral("target"), home.occurrence);
  }
  datumLinks.insert(item.owner, link);
}

// A construction plane's or axis's Display Size (mitcad#4634): how large
// the view draws it, its square's side or its line's length, given with the
// feature (add_feature's and edit_feature's `display_size`, one undo step
// with the feature). Empty: drawn fitted to what it is made from, or at the
// default size; an edit's emptied field clears the size its resize handles
// or an earlier panel set, and where a plane's handles moved it
// (mitcad#8084).
const QString kDisplaySize = QStringLiteral("display_size");
// Keep Screen Size (mitcad#8084), the menus' entry as a check box after it:
// add_feature's and edit_feature's `screen_size`.
const QString kScreenSize = QStringLiteral("screen_size");
// The shown preview's datum with its `drawn` (previewReported), for the
// empty field's placeholder: the size it is drawn at without one.
const QString kDrawnDatum = QStringLiteral("display_drawn");
// An edit's Display Size as the panel loaded it: left as it was, the edit
// keeps the stored size as it is (no rounding through the field's text).
// `rectangle`: the text is a plane's width and height, "220 mm × 30 mm",
// which can only be left or replaced; `screen`: Keep Screen Size as loaded.
const QString kLoadedSize = QStringLiteral("display_size_loaded");
// The largest display size the model keeps, mm (a kilometre).
constexpr double kMaxDisplaySize = 1.0e6;

// The Display Size typed, mm; none when the field is empty or not a value.
std::optional<double> typedDisplaySize(const CommandState& state) {
  if (state.text(kDisplaySize).trimmed().isEmpty()) {
    return std::nullopt;
  }
  const double value = state.value(kDisplaySize);
  if (!std::isfinite(value)) {
    return std::nullopt;
  }
  return value;
}

InputDef displaySizeInput(bool plane) {
  return valueInput(kDisplaySize, QObject::tr("Display Size"), ValueKind::Length, QString())
      .withStepMinimum(0.0, true)
      .withTooltip(plane ? QObject::tr("The side of the plane's square; empty: the size and position fitted to what "
                                       "it is made from")
                         : QObject::tr("How long the axis is drawn. Empty: fitted to what it is made from."))
      .withKeptText([](const QString& text, const CommandState& state) {
        // A rectangle its handles set, as the edit loaded it (mitcad#8084).
        const QJsonObject loaded = state.object(kLoadedSize);
        return loaded.value(QStringLiteral("rectangle")).toBool() &&
               loaded.value(QStringLiteral("text")).toString() == text;
      })
      .withAuto([](const CommandState& state, const CommandContext& context) {
        // The size the preview draws it at without one.
        const std::optional<DrawnDatum> drawn = drawnDatum(state.object(kDrawnDatum));
        if (!drawn || !std::isfinite(drawn->width) || drawn->width <= 0.0) {
          return QString();
        }
        if (!drawn->plane || std::abs(drawn->width - drawn->height) < 1e-6) {
          return lengthText(drawn->width, context);
        }
        return QObject::tr("%1 × %2").arg(lengthText(drawn->width, context), lengthText(drawn->height, context));
      });
}

CommandDef construction(const Spec& spec, const CommandContext& context) {
  CommandDef def;
  def.id = QString::fromLatin1(spec.id);
  def.name = QObject::tr(spec.name);
  def.icon = QString::fromLatin1(spec.icon);
  def.tooltip = QObject::tr(spec.tooltip);
  def.keywords = {QStringLiteral("construction"), QStringLiteral("datum"),
                  QStringLiteral("work plane"), QStringLiteral("reference")};
  def.featureType = QString::fromLatin1(spec.featureType);
  const QString type = QString::fromLatin1(spec.type);
  const bool plane = def.featureType == QStringLiteral("construction_plane");
  const QString base = firstSelection(spec);
  for (const FieldSpec& field : spec.fields) {
    InputDef input = fieldInput(field, context);
    if (field.kind == Field::Angle &&
        (type == QStringLiteral("tangent") || type == QStringLiteral("perpendicular_at_point"))) {
      // At the clicked side of the face by default (mitcad#446); square to
      // the face along the reference (mitcad#2111).
      input.defaultText = QStringLiteral("0 deg");
    }
    if (field.kind == Field::Tangent) {
      input.withOnPick(tangentReference, false);
    }
    if (field.kind == Field::Distance) {
      // An arrow along the plane's normal from the plane picked.
      input.withManipulator([base](const CommandState& state,
                                   const CommandContext& context) -> std::optional<Manipulator> {
        const Selection& items = state.items(base);
        if (items.isEmpty()) {
          return std::nullopt;
        }
        const auto normal = normalBeside(items.first(), items.first(), state, context);
        const auto center = centerOf(items, context);
        if (!normal || !center) {
          return std::nullopt;
        }
        return arrow(*center, *normal);
      });
    } else if (field.kind == Field::Offset) {
      // An arrow along the plane's normal from where it touches the face,
      // as Offset Plane's distance has (mitcad#1779). In the coordinates of
      // the report's datum: the session places it where the view shows the
      // previewed plane, as the plane's normal marker (mitcad#6579).
      input.withPreviewManipulator([](const CommandState& state, const CommandContext&,
                                      const QJsonObject& report) -> std::optional<Manipulator> {
        const QJsonObject touch = state.object(kTouch);
        if (touch.isEmpty() || !report.contains(QStringLiteral("datum"))) {
          return std::nullopt; // no preview shown
        }
        const gp_Vec normal = vectorOf(touch.value(QStringLiteral("normal")));
        if (normal.Magnitude() < 1e-9) {
          return std::nullopt;
        }
        return arrow(pointOf(touch.value(QStringLiteral("origin"))), gp_Dir(normal));
      });
      def.previewReported = keepTouch;
    } else if (field.kind == Field::Angle && type == QStringLiteral("perpendicular_at_point")) {
      // A ring about the face's normal where the plane stands on the face,
      // angle 0 along the reference (mitcad#2111). Placed as the Offset's
      // arrow above (mitcad#6579).
      input.withPreviewManipulator([](const CommandState& state, const CommandContext&,
                                      const QJsonObject& report) -> std::optional<Manipulator> {
        const QJsonObject frame = state.object(kPerpendicular);
        if (frame.isEmpty() || !report.contains(QStringLiteral("datum"))) {
          return std::nullopt; // no preview shown
        }
        const gp_Vec normal = vectorOf(frame.value(QStringLiteral("normal")));
        const gp_Vec reference = vectorOf(frame.value(QStringLiteral("reference")));
        if (normal.Magnitude() < 1e-9 || reference.Magnitude() < 1e-9) {
          return std::nullopt;
        }
        Manipulator handle = ring(pointOf(frame.value(QStringLiteral("origin"))), gp_Dir(normal));
        handle.reference = gp_Dir(reference);
        return handle;
      });
      def.previewReported = keepPerpendicular;
    } else if (field.kind == Field::Angle) {
      // A ring about the line (or the face's axis).
      input.withManipulator([base](const CommandState& state,
                                   const CommandContext& context) -> std::optional<Manipulator> {
        const Selection& items = state.items(base);
        if (items.isEmpty()) {
          return std::nullopt;
        }
        const auto axis = axisOf(items.first(), context);
        const auto center = centerOf(items, context);
        if (!axis || !center) {
          return std::nullopt;
        }
        // An origin or construction axis is read in its component's
        // coordinates, everything else where it is seen (mitcad#6581).
        const gp_Dir about = items.first().kind == SelectKind::Axis
                                 ? axis->second.Transformed(placementAt(items.first().occurrence, context))
                                 : axis->second;
        Manipulator handle = ring(*center, about);
        // Angle 0 lies in the reference plane, across the line.
        const Selection& reference = state.items(QStringLiteral("plane"));
        if (!reference.isEmpty()) {
          if (const auto normal = normalBeside(reference.first(), items.first(), state, context)) {
            const gp_Vec across = gp_Vec(*normal).Crossed(gp_Vec(about));
            if (across.Magnitude() > 1e-9) {
              handle.reference = gp_Dir(across);
            }
          }
        }
        return handle;
      });
    } else if (field.kind == Field::Line && type == QStringLiteral("angle")) {
      // A sketch line's own sketch plane is the reference plane at first,
      // when the sketch is of the datum's component: another component's
      // origin plane, or its face picked nowhere, is no pick of this one
      // (mitcad#1039), so the user picks the reference plane then.
      input.withOnPick(
          [](const SelectionItem& item, CommandState& state, const CommandContext& context) {
            if (item.kind != SelectKind::SketchCurve || !state.items(QStringLiteral("plane")).isEmpty()) {
              return;
            }
            try {
              const QString sketchComponent = context
                                                  .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                                                {QStringLiteral("uid"), item.owner}})
                                                  .value(QStringLiteral("component"))
                                                  .toString(QStringLiteral("C0"));
              if (sketchComponent != homeOf(state, context).component) {
                return;
              }
              const QJsonObject sketch = context.queryObject(
                  {{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), item.owner}});
              SelectionItem reference = itemOf(sketch.value(QStringLiteral("plane")), context);
              if (reference.isValid()) {
                // Seen beside the line picked (mitcad#6581), a face of
                // another component where the sketch's link saw it.
                const QJsonValue link = sketch.value(QStringLiteral("plane_link"));
                reference.occurrence = reference.kind == SelectKind::Face && link.isObject()
                                           ? str(link.toObject(), "source")
                                           : item.occurrence;
                state.setItems(QStringLiteral("plane"), {reference});
              }
            } catch (const std::exception&) {
              // No reference plane: the user picks one.
            }
          },
          false);
    }
    // Plane Along Path's Distance dragged along the path (mitcad#3895),
    // and Point Along Path's (mitcad#4639).
    const bool alongPath = field.kind == Field::Along && type == QStringLiteral("along_path");
    if (alongPath) {
      input.withPreviewManipulator([](const CommandState&, const CommandContext&, const QJsonObject& report) {
        return alongPathHandle(report, false);
      });
    }
    def.inputs.append(input);
    if (field.kind == Field::Along) {
      // The distance type: a fraction of the path, or a length.
      def.inputs.append(checkInput(QStringLiteral("physical"), QObject::tr("Physical Distance"), false)
                            .withTooltip(QObject::tr("A length along the path instead of a fraction")));
      InputDef length = valueInput(QStringLiteral("length"), QObject::tr("Length"), ValueKind::Length,
                                   QStringLiteral("10 mm"))
                            .withTooltip(QObject::tr("The distance along the path from its start"))
                            .withVisible([](const CommandState& state) {
                              return state.checked(QStringLiteral("physical"));
                            });
      if (alongPath) {
        // With Physical Distance the same handle drags the Length.
        length.withPreviewManipulator([](const CommandState&, const CommandContext&, const QJsonObject& report) {
          return alongPathHandle(report, true);
        });
      }
      def.inputs.append(length);
      def.inputs[def.inputs.size() - 3].withVisible([](const CommandState& state) {
        return !state.checked(QStringLiteral("physical"));
      });
    }
  }
  if (plane) {
    // A plane's `flip` turns its normal only, the plane staying where it
    // is: Reverse Normal, not Flip, which elsewhere puts a feature on the
    // other side (mitcad#2048). Its marker in the preview shows the normal.
    def.inputs.append(flipInput(QStringLiteral("flip"), QObject::tr("Reverse Normal"))
                          .withTooltip(QObject::tr("Turn the plane's normal round. The plane stays where it is.")));
    if (type == QStringLiteral("along_path")) {
      // The path's ends and the captioned normal (mitcad#3529).
      def.previewMarkersIn = [&context](const QJsonObject& report, const CommandState& state) {
        return alongPathMarkers(report, state, context);
      };
    } else {
      def.previewMarkers = planeNormalMarker;
    }
  } else if (def.featureType != QStringLiteral("construction_point")) {
    def.inputs.append(flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
                          .withTooltip(QObject::tr("Turn the axis round")));
  } else if (type == QStringLiteral("along_path")) {
    // Point Along Path's path ends, as the plane's (mitcad#4639).
    def.previewMarkersIn = [&context](const QJsonObject& report, const CommandState& state) {
      return alongPathMarkers(report, state, context);
    };
  }
  // Display Size and Keep Screen Size, the last inputs of a plane's or an
  // axis's panel (mitcad#4634, mitcad#8084).
  const bool sized = plane || def.featureType == QStringLiteral("construction_axis");
  if (sized) {
    def.inputs.append(displaySizeInput(plane));
    def.inputs.append(checkInput(kScreenSize, QObject::tr("Keep Screen Size"))
                          .withTooltip(plane ? QObject::tr("Draw the plane at the same size on the screen, whatever the "
                                                           "zoom.")
                                             : QObject::tr("Draw the axis at the same size on the screen, whatever the "
                                                           "zoom.")));
    // A new plane or axis (each of a batch, mitcad#2670) with its size;
    // empty: none.
    def.addOptions = [](QJsonObject& command, const CommandState& state) {
      if (const std::optional<double> size = typedDisplaySize(state)) {
        command.insert(kDisplaySize, *size);
      }
      if (state.checked(kScreenSize)) {
        command.insert(kScreenSize, true);
      }
    };
    // An edit: the size typed, or null when emptied, with which a plane goes
    // back to its fitted place too (mitcad#8084); left as loaded, the stored
    // size and place stay as they are.
    def.editOptions = [plane](QJsonObject& command, const CommandState& state) {
      const QString text = state.text(kDisplaySize).trimmed();
      const QJsonObject loaded = state.object(kLoadedSize);
      if (state.checked(kScreenSize) != loaded.value(QStringLiteral("screen")).toBool()) {
        command.insert(kScreenSize, state.checked(kScreenSize));
      }
      if (loaded.contains(QStringLiteral("text")) && loaded.value(QStringLiteral("text")).toString() == text) {
        return;
      }
      const std::optional<double> size = typedDisplaySize(state);
      command.insert(kDisplaySize, size ? QJsonValue(*size) : QJsonValue(QJsonValue::Null));
      if (plane && !size) {
        command.insert(QStringLiteral("display_offset"), QJsonValue::Null);
      }
    };
    // The preview's drawn extent, for the empty field's placeholder.
    def.previewReported = [kept = def.previewReported](QJsonObject& report, CommandState& state) {
      state.setObject(kDrawnDatum, report.value(QStringLiteral("datum")).toObject());
      return kept ? kept(report, state) : false;
    };
  }

  if (type == QStringLiteral("perpendicular_at_point")) {
    // The view's context menu offers it for a face with a point too
    // (mitcad#2111): the face goes to Face, the point to Point.
    const InputDef faceInput = def.inputs.at(0);
    const InputDef pointInput = def.inputs.at(1);
    def.takesSpread = [faceInput, pointInput](const Selection& selection) {
      return selection.size() == 2 &&
             ((faceInput.takes(selection.at(0)) && pointInput.takes(selection.at(1))) ||
              (faceInput.takes(selection.at(1)) && pointInput.takes(selection.at(0))));
    };
  }

  const std::vector<FieldSpec> fields = spec.fields;
  const QString featureType = def.featureType;
  def.build = [fields, type, featureType](const CommandState& state, const CommandContext& context) {
    Built result;
    QJsonObject definition{{QStringLiteral("type"), type}};
    // Picks of other components' geometry, linked from where they were
    // picked (mitcad#1029), and of their construction geometry (mitcad#1035)
    // and sketches (mitcad#1039).
    const DatumHome home = homeOf(state, context);
    QJsonObject links;
    QJsonObject datumLinks;
    for (const FieldSpec& field : fields) {
      const QString key = QString::fromLatin1(field.key);
      if (isSelection(field.kind)) {
        for (const SelectionItem& item : state.items(key)) {
          if (!addDatumLink(links, item, home, context)) {
            return Built::failure(
                QObject::tr("Pick the geometry of %1 in one occurrence of it.")
                    .arg(componentName(occurrenceComponent(item.occurrence, context), context)),
                key);
          }
          addDatumRefLink(datumLinks, item, home, context);
        }
      }
      switch (field.kind) {
      case Field::Distance:
      case Field::Angle:
        definition.insert(key, state.expression(key));
        break;
      case Field::Offset:
        if (!plainZero(state.expression(key))) {
          definition.insert(key, state.expression(key));
        }
        break;
      case Field::Along:
        if (state.checked(QStringLiteral("physical"))) {
          definition.insert(key, state.expression(QStringLiteral("length")));
          definition.insert(QStringLiteral("physical"), true);
        } else {
          // A fraction: a unitless slot (mitcad#662).
          definition.insert(key, state.expression(key));
        }
        break;
      case Field::Path: {
        const QJsonValue path = pathRef(state.items(key), result, context, keptPathReversed(state, key));
        if (!result.error.isEmpty()) {
          return result;
        }
        definition.insert(key, path);
        break;
      }
      case Field::Direction: // optional: none leaves it out
        if (!state.items(key).isEmpty()) {
          definition.insert(key, state.items(key).first().reference());
        }
        break;
      default:
        definition.insert(key, state.items(key).first().reference());
        break;
      }
    }
    result.def = {{QStringLiteral("type"), featureType}, {QStringLiteral("definition"), definition}};
    if (state.checked(QStringLiteral("flip"))) {
      result.def.insert(QStringLiteral("flip"), true);
    }
    if (!links.isEmpty()) {
      result.def.insert(QStringLiteral("links"), links);
    }
    if (!datumLinks.isEmpty()) {
      result.def.insert(QStringLiteral("datum_links"), datumLinks);
    }
    return result;
  };

  // Axis Through Cylinder/Cone/Torus on several faces (mitcad#2670, GitHub
  // mitcad/Mitcad#726): an axis through each, made as one face makes it
  // (its own face and link, the panel's Flip), all of them added by one OK
  // as one undo step (Built::more). The preview shows the first face's.
  QString batch;
  for (const FieldSpec& field : fields) {
    if (field.kind == Field::Round) {
      batch = QString::fromLatin1(field.key);
    }
  }
  if (!batch.isEmpty()) {
    def.build = [single = def.build, batch](const CommandState& state, const CommandContext& context) {
      const Selection faces = state.items(batch);
      if (faces.size() <= 1) {
        return single(state, context);
      }
      Built result;
      for (const SelectionItem& face : faces) {
        CommandState one = state;
        one.setItems(batch, {face});
        Built built = single(one, context);
        if (!built.error.isEmpty()) {
          return built;
        }
        if (result.def.isEmpty()) {
          result.def = built.def;
        } else {
          result.more.append(built.def);
        }
      }
      return result;
    };
    def.note = [batch](const CommandState& state, const CommandContext&) {
      const int faces = static_cast<int>(state.items(batch).size());
      return faces > 1 ? QObject::tr("OK adds %n axis(es), one through each face.", nullptr, faces) : QString();
    };
  }
  // Every construction feature (mitcad#2670: the commands of several
  // picks; mitcad#5784: the one-pick ones too, Offset Plane, Point at
  // Vertex and the rest): Shift + click on OK adds it and opens the
  // command again for the next one, its values kept, its picks empty.
  // An edit never offers it (CommandPanel, CommandSession).
  def.okAgain = true;
  if (sized) {
    // A Display Size the model does not keep is refused here, in words
    // (mitcad#4634); a batch's axes each take the same size.
    def.build = [inner = def.build](const CommandState& state, const CommandContext& context) {
      if (const std::optional<double> size = typedDisplaySize(state);
          size && !(*size > 0.0 && *size <= kMaxDisplaySize)) {
        return Built::failure(
            QObject::tr("Enter a display size greater than zero and no larger than one kilometer."), kDisplaySize);
      }
      return inner(state, context);
    };
  }

  def.load = [fields](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QJsonObject definition = feature.value(QStringLiteral("definition")).toObject();
    for (const FieldSpec& field : fields) {
      const QString key = QString::fromLatin1(field.key);
      const QJsonValue slot = definition.value(key);
      switch (field.kind) {
      case Field::Distance:
      case Field::Angle:
      case Field::Offset: // none: the input's 0 mm
        loadValue(state, key, slot, feature, context);
        break;
      case Field::Along:
        if (definition.value(QStringLiteral("physical")).toBool()) {
          state.setChecked(QStringLiteral("physical"), true);
          loadValue(state, QStringLiteral("length"), slot, feature, context);
        } else {
          loadCount(state, key, slot, feature, context);
        }
        break;
      case Field::Path:
        // Free edges too (mitcad#2889).
        if (const auto items = edgePathItems(slot, context)) {
          state.setItems(key, *items);
        }
        // A 3D sketch's path keeps its direction (mitcad#1550), a 2D
        // sketch's too (mitcad#3700).
        keepPathDirection(slot, state, key);
        keep2dPathDirection(slot, state, key);
        break;
      case Field::Direction: // optional
        if (slot.isObject() || slot.isString()) {
          state.setItems(key, {itemOf(slot, context)});
        }
        break;
      default:
        state.setItems(key, {itemOf(slot, context)});
        break;
      }
    }
    state.setChecked(QStringLiteral("flip"), feature.value(QStringLiteral("flip")).toBool());
    // Geometry of other components (mitcad#1029) where its links saw it,
    // so that the picks show and are kept as they were made; the datum's
    // component and the links' target kept for `build`.
    const QJsonObject links = feature.value(QStringLiteral("links")).toObject();
    const QJsonObject datumLinks = feature.value(QStringLiteral("datum_links")).toObject();
    for (const FieldSpec& field : fields) {
      if (!isSelection(field.kind)) {
        continue;
      }
      for (SelectionItem& item : state.items(QString::fromLatin1(field.key))) {
        const bool onBody = item.kind == SelectKind::Face || item.kind == SelectKind::Edge ||
                            item.kind == SelectKind::Vertex || item.kind == SelectKind::Body;
        if (onBody && links.contains(item.owner)) {
          item.occurrence = str(links.value(item.owner).toObject(), "source");
        } else if (onDatumOrSketch(item) && datumLinks.contains(item.owner)) {
          item.occurrence = str(datumLinks.value(item.owner).toObject(), "source");
        }
      }
    }
    QJsonObject home;
    try {
      home.insert(QStringLiteral("component"),
                  context
                      .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                    {QStringLiteral("uid"), feature.value(QStringLiteral("uid")).toString()}})
                      .value(QStringLiteral("component"))
                      .toString(QStringLiteral("C0")));
    } catch (const std::exception&) {
      // Not known: the active component, as for a new datum.
    }
    if (!links.isEmpty()) {
      home.insert(QStringLiteral("target"), str(links.constBegin().value().toObject(), "target"));
    } else if (!datumLinks.isEmpty()) {
      home.insert(QStringLiteral("target"), str(datumLinks.constBegin().value().toObject(), "target"));
    }
    state.setObject(kHome, home);
  };

  if (sized) {
    // Its Display Size as the model keeps it (mitcad#4634), set in a panel
    // or by its resize handles; read from the `feature` query, which
    // answers while the edit has rolled the timeline back.
    def.load = [load = def.load](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
      load(feature, state, context);
      QString text;
      bool rectangle = false;
      bool screen = false;
      try {
        const QJsonObject kept =
            context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                 {QStringLiteral("uid"), feature.value(QStringLiteral("uid")).toString()}});
        screen = kept.value(kScreenSize).toBool();
        const QJsonArray sides = kept.value(kDisplaySize).toArray();
        const double size = kept.value(kDisplaySize).toDouble(0.0);
        if (sides.size() == 2) {
          // A width and a height its handles set (mitcad#8084).
          rectangle = true;
          text = QObject::tr("%1 × %2").arg(lengthText(sides.at(0).toDouble(), context),
                                            lengthText(sides.at(1).toDouble(), context));
        } else if (size > 0.0) {
          text = lengthText(size, context);
        }
      } catch (const std::exception&) {
        // Not known: none, as for a new one.
      }
      state.setText(kDisplaySize, text);
      state.setChecked(kScreenSize, screen);
      state.setObject(kLoadedSize, QJsonObject{{QStringLiteral("text"), text},
                                               {QStringLiteral("rectangle"), rectangle},
                                               {QStringLiteral("screen"), screen}});
    };
  }

  def.canEdit = [fields, type](const QJsonObject& feature) {
    const QJsonObject definition = feature.value(QStringLiteral("definition")).toObject();
    if (definition.value(QStringLiteral("type")).toString() != type) {
      return false;
    }
    for (const FieldSpec& field : fields) {
      const QJsonValue slot = definition.value(QString::fromLatin1(field.key));
      if (field.kind == Field::Path) {
        const QJsonObject path = slot.toObject();
        if (!path.contains(QStringLiteral("sketch")) && !path.contains(QStringLiteral("edges")) &&
            !path.contains(QStringLiteral("openings")) && !path.contains(QStringLiteral("feature"))) {
          return false; // a fixed line
        }
      } else if (isSelection(field.kind)) {
        if (field.kind == Field::Direction && slot.isUndefined()) {
          continue; // an optional reference left out
        }
        const QJsonObject object = slot.toObject();
        // Fixed geometry has no item to show.
        if (object.contains(QStringLiteral("origin")) ||
            (object.contains(QStringLiteral("point")) && !object.contains(QStringLiteral("sketch")))) {
          return false;
        }
      }
    }
    return true;
  };

  def.describe = [featureType](const CommandState&, const CommandContext& context) {
    // The datum just added: the last one.
    const QJsonArray datums = context.query({{QStringLiteral("query"), QStringLiteral("datums")}}).toArray();
    if (datums.isEmpty()) {
      return QStringLiteral("Added %1").arg(featureType);
    }
    const QJsonObject datum = datums.last().toObject();
    const QString kind = datum.value(QStringLiteral("type")).toString();
    QString geometry = datumText(datum);
    // A datum of a placed component also where the view shows it, at the
    // component's first shown occurrence (mitcad#1029, mitcad#6471), for
    // logs and UI tests.
    try {
      const QString component = context
                                    .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                                  {QStringLiteral("uid"), datum.value(QStringLiteral("uid"))}})
                                    .value(QStringLiteral("component"))
                                    .toString(QStringLiteral("C0"));
      if (component != QStringLiteral("C0")) {
        const QJsonObject components = componentsOf(context);
        const QString at = seenOccurrencePath(components, component);
        const QJsonArray occurrences = components.value(QStringLiteral("occurrences")).toArray();
        if (const auto world = at.isEmpty() ? std::nullopt : occurrenceWorldIn(occurrences, at)) {
          geometry += QStringLiteral("; in the design: %1").arg(datumText(placedDatum(datum, *world)));
        }
      }
    } catch (const std::exception&) {
      // Its own coordinates only.
    }
    return QStringLiteral("Added %1 %2: %3")
        .arg(kind, datum.value(QStringLiteral("name")).toString(), geometry);
  };
  return def;
}

// ---------------------------------------------------------------------------
// Coordinate System (mitcad#1775): a frame at a point with its axes along
// edges, axes or faces (reference/construction-measure.md, "coordinate_system").

// What gives an axis's direction: an axis, a straight or circular edge, a
// sketch line, a cylinder, cone or torus face, a plane or a planar face;
// a sketch circle or arc, a curve feature's straight curve and a point
// (the direction from Origin to it) too (mitcad#5478).
InputDef directionInput(const QString& key, const QString& label, const QString& tooltip) {
  return selectionInput(key, label, kFrameDirectionKinds, 0, 1)
      .withTooltip(tooltip)
      .withAccepts(isFrameDirection)
      .withRefusedHint([](const SelectionItem& item, const CommandState&) { return notACurveFeature(item); });
}

// Which of Z Axis, X Axis and Y Axis follows from the other two
// (mitcad#5478, the model's `coordinate_system`): Y unless Y Axis has a
// pick, then Z when X Axis has one too, else X. Its flip is hidden and
// not written: the flips of the axes given turn it.
QString followingAxis(const CommandState& state) {
  if (state.items(QStringLiteral("y_axis")).isEmpty()) {
    return QStringLiteral("y_axis");
  }
  return state.items(QStringLiteral("x_axis")).isEmpty() ? QStringLiteral("x_axis") : QStringLiteral("z_axis");
}

// The flip of an axis, shown and written unless the axis follows.
bool flipApplies(const CommandState& state, const QString& axis) { return followingAxis(state) != axis; }

// Why a pick cannot be used: geometry of another component than the
// coordinate system's own, which it reads only in its component (empty
// when it can).
QString foreignPick(const SelectionItem& item, const DatumHome& home, const CommandContext& context) {
  QString component;
  if (item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex) {
    component = occurrenceComponent(item.occurrence, context);
  } else if (onDatumOrSketch(item)) {
    static const QStringList originDatums = {QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz"),
                                             QStringLiteral("x"),  QStringLiteral("y"),  QStringLiteral("z"),
                                             QStringLiteral("origin")};
    if (originDatums.contains(item.owner)) {
      return QString();
    }
    try {
      component = context
                      .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                    {QStringLiteral("uid"), item.owner}})
                      .value(QStringLiteral("component"))
                      .toString(QStringLiteral("C0"));
    } catch (const std::exception&) {
      return QString(); // left to the model
    }
  }
  if (component.isEmpty() || component == home.component) {
    return QString();
  }
  return QObject::tr("Select geometry of %1 itself.").arg(componentName(home.component, context));
}

// Coordinate System's frame before its Offset and Angle (mitcad#4639,
// GitHub mitcad/Mitcad#1524), from the shown preview's frame
// (CommandDef::previewReported): its origin moved back by the Offset along
// Z, Z itself, and its X turned back about Z by the Angle (where Angle 0
// points), for the Offset's arrow and the Angle's ring. Nothing to compute
// again; empty while no preview is shown.
const QString kFrameBase = QStringLiteral("frame_base");

// A value input's number, 0 while it is none (as the model takes an Offset
// or Angle left out).
double valueOrZero(const CommandState& state, const QString& key) {
  const double value = state.value(key);
  return std::isfinite(value) ? value : 0.0;
}

bool keepFrameBase(QJsonObject& report, CommandState& state) {
  QJsonObject base;
  const QJsonObject datum = report.value(QStringLiteral("datum")).toObject();
  const QJsonArray origin = datum.value(QStringLiteral("origin")).toArray();
  const gp_Vec z = vectorOf(datum.value(QStringLiteral("normal")));
  const gp_Vec x = vectorOf(datum.value(QStringLiteral("x_axis")));
  if (datum.value(QStringLiteral("type")).toString() == QStringLiteral("plane") && origin.size() == 3 &&
      z.Magnitude() > 1e-9 && x.Magnitude() > 1e-9) {
    const gp_Vec normal = z.Normalized();
    const double offset = valueOrZero(state, QStringLiteral("offset"));
    const double angle = valueOrZero(state, QStringLiteral("angle"));
    const gp_Vec start = x * std::cos(angle) - normal.Crossed(x) * std::sin(angle);
    QJsonArray at;
    QJsonArray along;
    QJsonArray zero;
    for (int i = 0; i < 3; ++i) {
      at.append(origin.at(i).toDouble() - offset * normal.Coord(i + 1));
      along.append(normal.Coord(i + 1));
      zero.append(start.Coord(i + 1));
    }
    base.insert(QStringLiteral("origin"), at);
    base.insert(QStringLiteral("normal"), along);
    base.insert(QStringLiteral("reference"), zero);
  }
  state.setObject(kFrameBase, base);
  return false;
}

// Offset's arrow (mitcad#4639): along Z from the frame's origin before the
// Offset, its knob where the origin is moved to, as a construction
// plane's Distance arrow from its reference. None while no preview is
// shown.
std::optional<Manipulator> frameOffsetHandle(const CommandState& state, const CommandContext&,
                                             const QJsonObject& report) {
  const QJsonObject base = state.object(kFrameBase);
  const gp_Vec normal = vectorOf(base.value(QStringLiteral("normal")));
  if (report.isEmpty() || base.isEmpty() || normal.Magnitude() < 1e-9) {
    return std::nullopt;
  }
  Manipulator handle = arrow(pointOf(base.value(QStringLiteral("origin"))), gp_Dir(normal));
  // Named (element 0): it keeps its drag while each preview places it
  // again, as Plane Along Path's arrow (Manipulator::element).
  handle.element = 0;
  return handle;
}

// Angle's ring (mitcad#4639): about Z at the frame's origin (the Offset
// as it is now), Angle 0 where X points before the Angle, as a
// construction plane's Angle ring about its line. None while no preview
// is shown.
std::optional<Manipulator> frameAngleHandle(const CommandState& state, const CommandContext&,
                                            const QJsonObject& report) {
  const QJsonObject base = state.object(kFrameBase);
  const gp_Vec normal = vectorOf(base.value(QStringLiteral("normal")));
  const gp_Vec reference = vectorOf(base.value(QStringLiteral("reference")));
  if (report.isEmpty() || base.isEmpty() || normal.Magnitude() < 1e-9 || reference.Magnitude() < 1e-9) {
    return std::nullopt;
  }
  const gp_Pnt at = pointOf(base.value(QStringLiteral("origin")))
                        .Translated(normal.Normalized() * valueOrZero(state, QStringLiteral("offset")));
  Manipulator handle = ring(at, gp_Dir(normal));
  handle.reference = gp_Dir(reference);
  handle.element = 0; // as the Offset's arrow
  return handle;
}

CommandDef coordinateSystem(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("construct.coordinate_system");
  def.name = QObject::tr("Coordinate System");
  def.icon = QStringLiteral("coordinate-system");
  // The plane through a point with a direction as its normal
  // (mitcad#3955): Origin and Z Axis picked independently.
  def.tooltip = QObject::tr("A frame and plane: at 0 mm Offset, through Origin with Z Axis as its normal");
  def.keywords = {QStringLiteral("frame"), QStringLiteral("triad"), QStringLiteral("ucs"),
                  QStringLiteral("datum"), QStringLiteral("construction")};
  def.featureType = QStringLiteral("coordinate_system");
  // A sketch circle's center too, of a 2D or a 3D sketch (mitcad#5478).
  def.inputs = {
      selectionInput(QStringLiteral("origin"), QObject::tr("Origin"), kFrameOriginKinds, 1, 1)
          .withTooltip(QObject::tr("A vertex, a point, a sketch point, or the center of a circular edge or a "
                                   "sketch circle"))
          .withAccepts(isFrameOrigin),
      directionInput(QStringLiteral("z_axis"), QObject::tr("Z Axis"),
                     QObject::tr("An edge, axis, straight curve, circle, plane, cylinder or point; the component's Z "
                                 "when empty")),
      flipInput(QStringLiteral("flip_z"), QObject::tr("Flip Z"))
          .withTooltip(QObject::tr("Turn the Z axis round"))
          .withVisible([](const CommandState& state) { return flipApplies(state, QStringLiteral("z_axis")); }),
      directionInput(QStringLiteral("x_axis"), QObject::tr("X Axis"),
                     QObject::tr("As Z Axis takes, turned square to Z; the component's X when empty")),
      flipInput(QStringLiteral("flip_x"), QObject::tr("Flip X"))
          .withTooltip(QObject::tr("Turn the X axis round"))
          .withVisible([](const CommandState& state) { return flipApplies(state, QStringLiteral("x_axis")); }),
      // Origin + X Axis + Y Axis (mitcad#5478): with Z Axis empty, Z is
      // X × Y; with X Axis empty, X is Y × Z.
      directionInput(QStringLiteral("y_axis"), QObject::tr("Y Axis"),
                     QObject::tr("Instead of Z or X, as they take; the axis left empty follows from the other two")),
      flipInput(QStringLiteral("flip_y"), QObject::tr("Flip Y"))
          .withTooltip(QObject::tr("Turn the Y axis round"))
          .withVisible([](const CommandState& state) { return flipApplies(state, QStringLiteral("y_axis")); }),
      // An arrow along Z and a ring about it in the view (mitcad#4639).
      valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Along the Z axis"))
          .withPreviewManipulator(frameOffsetHandle),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("About the Z axis"))
          .withPreviewManipulator(frameAngleHandle),
  };
  def.previewReported = keepFrameBase;

  def.build = [](const CommandState& state, const CommandContext& context) {
    const DatumHome home = homeOf(state, context);
    const QStringList axes = {QStringLiteral("z_axis"), QStringLiteral("x_axis"), QStringLiteral("y_axis")};
    for (const QString& key : QStringList{QStringLiteral("origin")} + axes) {
      for (const SelectionItem& item : state.items(key)) {
        const QString refusal = foreignPick(item, home, context);
        if (!refusal.isEmpty()) {
          return Built::failure(refusal, key);
        }
      }
    }
    // Two of the three axes at most (mitcad#5478).
    if (std::all_of(axes.begin(), axes.end(), [&state](const QString& key) { return !state.items(key).isEmpty(); })) {
      return Built::failure(QObject::tr("Pick two of Z Axis, X Axis and Y Axis."), QStringLiteral("y_axis"));
    }
    QJsonObject frame{{QStringLiteral("type"), QStringLiteral("coordinate_system")},
                      {QStringLiteral("origin"), state.items(QStringLiteral("origin")).first().reference()}};
    for (const QString& key : axes) {
      const Selection& items = state.items(key);
      if (!items.isEmpty()) {
        frame.insert(key, items.first().reference());
      }
    }
    // The flip of the axis that follows is hidden and not written.
    for (const QString& axis : axes) {
      const QString key = QStringLiteral("flip_") + axis.left(1);
      if (state.checked(key) && flipApplies(state, axis)) {
        frame.insert(key, true);
      }
    }
    for (const QString& key : {QStringLiteral("offset"), QStringLiteral("angle")}) {
      if (nonZero(state, key)) {
        frame.insert(key, state.expression(key));
      }
    }
    return Built::of(frame);
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    state.setItems(QStringLiteral("origin"), {itemOf(feature.value(QStringLiteral("origin")), context)});
    // Y Axis and Flip Y too (mitcad#5478).
    for (const QString& key : {QStringLiteral("z_axis"), QStringLiteral("x_axis"), QStringLiteral("y_axis")}) {
      if (feature.contains(key)) {
        state.setItems(key, {itemOf(feature.value(key), context)});
      }
    }
    for (const QString& key : {QStringLiteral("flip_z"), QStringLiteral("flip_x"), QStringLiteral("flip_y")}) {
      state.setChecked(key, feature.value(key).toBool());
    }
    for (const QString& key : {QStringLiteral("offset"), QStringLiteral("angle")}) {
      loadValue(state, key, feature.value(key), feature, context);
    }
    // The coordinate system's own component, for homeOf().
    try {
      const QString component = context
                                    .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                                  {QStringLiteral("uid"), feature.value(QStringLiteral("uid")).toString()}})
                                    .value(QStringLiteral("component"))
                                    .toString(QStringLiteral("C0"));
      state.setObject(kHome, QJsonObject{{QStringLiteral("component"), component}});
    } catch (const std::exception&) {
      // Not known: the active component, as for a new one.
    }
  };

  def.canEdit = [&context](const QJsonObject& feature) {
    for (const char* key : {"origin", "z_axis", "x_axis", "y_axis"}) {
      const QJsonValue ref = feature.value(QLatin1String(key));
      if (!ref.isUndefined() && !isShowable(ref, context)) {
        return false;
      }
    }
    return true;
  };

  def.describe = [](const CommandState&, const CommandContext& context) {
    // The newest coordinate system's frame, for logs and UI tests.
    const QJsonArray features = context.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}})
                                    .value(QStringLiteral("features"))
                                    .toArray();
    QJsonObject made;
    for (const QJsonValue& value : features) {
      if (str(value.toObject(), "type") == QStringLiteral("coordinate_system")) {
        made = value.toObject();
      }
    }
    if (made.isEmpty()) {
      return QStringLiteral("Added coordinate system");
    }
    QJsonObject datum;
    try {
      datum = context.queryObject({{QStringLiteral("query"), QStringLiteral("datum")}, {QStringLiteral("uid"), str(made, "uid")}});
    } catch (const std::exception&) {
      return QStringLiteral("Added coordinate system %1: no frame").arg(str(made, "name"));
    }
    const auto xyz = [&datum](const char* key) {
      QStringList parts;
      for (const QJsonValue& c : datum.value(QLatin1String(key)).toArray()) {
        parts << QString::number(std::abs(c.toDouble()) < 1e-9 ? 0.0 : c.toDouble(), 'g', 6);
      }
      return QStringLiteral("(%1)").arg(parts.join(QStringLiteral(", ")));
    };
    return QStringLiteral("Added coordinate system %1: origin %2, x %3, y %4, z %5")
        .arg(str(made, "name"), xyz("origin"), xyz("x_axis"), xyz("y_axis"), xyz("normal"));
  };
  // Shift + click on OK adds it and opens the command again, its values
  // kept, its picks empty (mitcad#5784); not in an edit.
  def.okAgain = true;
  return def;
}

// ---------------------------------------------------------------------------
// Point Offset from Plane or Face and Points from Coordinates (mitcad#3953,
// GitHub mitcad/Mitcad#1352): construction points for cabling and piping
// (reference/construction-measure.md, "Points offset from a face and at
// coordinates").

// An edited construction point's own component, for homeOf().
void keepHome(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  try {
    const QString component = context
                                  .queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                                {QStringLiteral("uid"), feature.value(QStringLiteral("uid")).toString()}})
                                  .value(QStringLiteral("component"))
                                  .toString(QStringLiteral("C0"));
    state.setObject(kHome, QJsonObject{{QStringLiteral("component"), component}});
  } catch (const std::exception&) {
    // Not known: the active component, as for a new point.
  }
}

// The point just added, for logs and UI tests: "Added point Point3: ...".
QString describeNewPoint(const CommandContext& context) {
  const QJsonArray datums = context.query({{QStringLiteral("query"), QStringLiteral("datums")}}).toArray();
  if (datums.isEmpty()) {
    return QStringLiteral("Added construction_point");
  }
  const QJsonObject datum = datums.last().toObject();
  return QStringLiteral("Added %1 %2: %3")
      .arg(datum.value(QStringLiteral("type")).toString(), datum.value(QStringLiteral("name")).toString(),
           datumText(datum));
}

// Point Offset from Plane or Face: the base on an origin plane, a
// construction plane or a planar face placed as Hole's By Pick places a hole
// (PlaceInputs.hpp: Place On, Reference 1 and 2 with their distances), or
// on a curved face where it is clicked; Offset along the normal there,
// either way (the model's `face_offset`).
const QString kPlaceOn = QStringLiteral("at");
const QString kOffsetValue = QStringLiteral("offset");
// A curved face's pick: `near`, where it was clicked in the face's
// component's coordinates; empty while the base is placed on a plane.
const QString kCurvedPick = QStringLiteral("curved_pick");

PlacePanel offsetPointPanel() {
  PlacePanel panel;
  panel.command = QStringLiteral("Point Offset from Plane or Face");
  panel.along = false; // the point's own Offset, either way
  return panel;
}

bool isCurvedFace(const SelectionItem& item) {
  return item.kind == SelectKind::Face && item.geometry != QStringLiteral("plane");
}

bool isPlaneOrPlanarFace(const SelectionItem& item) {
  return item.kind == SelectKind::Plane || (item.kind == SelectKind::Face && item.geometry == QStringLiteral("plane"));
}

// The base point and the normal there: the placement's frame on a plane,
// the curved face's point nearest the click with its normal; none while
// they do not resolve.
std::optional<std::pair<gp_Pnt, gp_Dir>> offsetBase(const CommandState& state, const CommandContext& context,
                                                    const PlacePanel& panel) {
  const QJsonObject curved = state.object(kCurvedPick);
  const Selection& on = state.items(kPlaceOn);
  if (!curved.isEmpty()) {
    // (Not `near`: a macro of the Windows headers.)
    const QJsonArray clicked = curved.value(QStringLiteral("near")).toArray();
    if (on.isEmpty() || clicked.size() != 3) {
      return std::nullopt;
    }
    const std::shared_ptr<geometry::Shape> shape = context.bodyShape(on.first().owner);
    if (!shape) {
      return std::nullopt;
    }
    try {
      const geometry::SurfacePoint found = geometry::face_point_normal(
          *shape, on.first().name.toStdString(),
          gp_Pnt(clicked.at(0).toDouble(), clicked.at(1).toDouble(), clicked.at(2).toDouble()));
      return std::make_pair(found.point, found.normal);
    } catch (...) {
      return std::nullopt;
    }
  }
  const auto frame = placeFrame(state, context, panel);
  if (!frame) {
    return std::nullopt;
  }
  return std::make_pair(frame->origin, frame->normal);
}

CommandDef pointOffset() {
  const PlacePanel panel = offsetPointPanel();
  CommandDef def;
  def.id = QStringLiteral("construct.point_offset_face");
  def.name = QObject::tr("Point Offset from Plane or Face");
  def.icon = QStringLiteral("construction-point");
  def.tooltip = QObject::tr("A point along the normal from a point picked on a plane or a face");
  def.keywords = {QStringLiteral("offset"), QStringLiteral("normal"),   QStringLiteral("perpendicular"),
                  QStringLiteral("cable"),  QStringLiteral("pipe"),     QStringLiteral("route"),
                  QStringLiteral("datum"),  QStringLiteral("construction")};
  def.featureType = QStringLiteral("construction_point");
  def.inputs = placeInputs(panel);
  // Place On takes a plane or any face here, and lines as the references of
  // a plane or planar face; not the shafts, axes and points a part is
  // placed on. A curved face is the face clicked with the point of the
  // click; a plane or a planar face goes to the shared placement.
  const SelectFilter onKinds = SelectKind::Face | SelectKind::Plane | SelectKind::Edge | SelectKind::Axis |
                               SelectKind::SketchCurve;
  for (InputDef& input : def.inputs) {
    if (input.id != kPlaceOn) {
      continue;
    }
    input.filter = onKinds;
    input.withTooltip(QObject::tr("A plane or a face: where you click is the base point"));
    input.test = [](const SelectionItem& item) {
      return item.kind == SelectKind::Face || item.kind == SelectKind::Plane || item.kind == SelectKind::Axis ||
             isLine(item);
    };
    const auto takes = input.testNow;
    input.filterNow = [onKinds](const CommandState&) { return onKinds; };
    input.testNow = [takes, panel](const SelectionItem& item, const CommandState& state) {
      if (item.kind == SelectKind::Face || item.kind == SelectKind::Plane) {
        return true;
      }
      // A line: a reference of the plane or planar face the base is on.
      return placeForm(state, panel) == PlaceForm::Face && (!takes || takes(item, state));
    };
    const auto place = input.onPick;
    input.onPick = [place](const SelectionItem& item, CommandState& state, const CommandContext& model) {
      if (!isCurvedFace(item)) {
        state.setObject(kCurvedPick, QJsonObject());
        if (place) {
          place(item, state, model);
        }
        return;
      }
      // A curved face: no references; the click is the base.
      clearPlace(state);
      state.setItems(kPlaceOn, {item});
      QJsonObject pick{{QStringLiteral("face"), item.name}};
      if (item.at) {
        pick.insert(QStringLiteral("near"), QJsonArray{(*item.at)[0], (*item.at)[1], (*item.at)[2]});
      }
      state.setObject(kCurvedPick, pick);
      qDebug().noquote() << QStringLiteral("Point Offset from Plane or Face: on the curved face %1")
                                .arg(item.logDescription());
    };
    const auto changed = input.onChange;
    input.onChange = [changed](CommandState& state, const CommandContext& model) {
      if (state.items(kPlaceOn).isEmpty()) {
        state.setObject(kCurvedPick, QJsonObject());
      }
      if (changed) {
        changed(state, model);
      }
    };
  }
  def.inputs.append(
      valueInput(kOffsetValue, QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Along the normal at the base point; negative goes the other way"))
          .withManipulator([panel](const CommandState& state, const CommandContext& model) -> std::optional<Manipulator> {
            const auto base = offsetBase(state, model, panel);
            if (!base) {
              return std::nullopt;
            }
            Manipulator handle = arrow(base->first, base->second);
            handle.valueBox = true;
            return handle;
          }));
  def.handlesSeenAt = [](const CommandState& state, const CommandContext& model) { return placeSeenAt(state, model); };
  def.init = [panel](CommandState& state, const CommandContext& model) {
    // Selected before: a plane or a planar face is placed on as a click in
    // its middle would; a curved face needs the click on it.
    const Selection& before = state.items(kPlaceOn);
    if (!before.isEmpty() && !isPlaneOrPlanarFace(before.first())) {
      state.setItems(kPlaceOn, {});
    }
    state.setObject(kCurvedPick, QJsonObject());
    initPlace(state, model, panel);
  };

  def.build = [panel](const CommandState& state, const CommandContext& context) {
    const Selection& on = state.items(kPlaceOn);
    if (on.isEmpty()) {
      return Built::failure(QObject::tr("Pick a plane or a face where the point goes"), kPlaceOn);
    }
    const QString refusal = foreignPick(on.first(), homeOf(state, context), context);
    if (!refusal.isEmpty()) {
      return Built::failure(refusal, kPlaceOn);
    }
    QJsonObject definition{{QStringLiteral("type"), QStringLiteral("face_offset")}};
    const QJsonObject curved = state.object(kCurvedPick);
    if (!curved.isEmpty()) {
      if (!curved.value(QStringLiteral("near")).isArray()) {
        return Built::failure(QObject::tr("Click the face where the point goes"), kPlaceOn);
      }
      definition.insert(QStringLiteral("face"), on.first().reference());
      definition.insert(QStringLiteral("near"), curved.value(QStringLiteral("near")));
    } else {
      QJsonObject placed;
      Built error;
      if (!addPlace(placed, state, context, panel, error)) {
        return error;
      }
      if (!placed.value(QStringLiteral("at")).isObject()) {
        return Built::failure(QObject::tr("Pick a plane or a face where the point goes"), kPlaceOn);
      }
      definition.insert(QStringLiteral("at"), placed.value(QStringLiteral("at")));
    }
    definition.insert(kOffsetValue, state.expression(kOffsetValue));
    return Built::of({{QStringLiteral("type"), QStringLiteral("construction_point")},
                      {QStringLiteral("definition"), definition}});
  };

  def.load = [panel](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QJsonObject definition = feature.value(QStringLiteral("definition")).toObject();
    state.setObject(kCurvedPick, QJsonObject());
    if (definition.contains(QStringLiteral("at"))) {
      loadPlace({{QStringLiteral("uid"), feature.value(QStringLiteral("uid"))},
                 {QStringLiteral("at"), definition.value(QStringLiteral("at"))}},
                state, context, panel);
    } else {
      clearPlace(state);
      const SelectionItem face = itemOf(definition.value(QStringLiteral("face")), context);
      state.setItems(kPlaceOn, {face});
      state.setObject(kCurvedPick, {{QStringLiteral("face"), face.name},
                                    {QStringLiteral("near"), definition.value(QStringLiteral("near"))}});
    }
    loadValue(state, kOffsetValue, definition.value(kOffsetValue), feature, context);
    keepHome(feature, state, context);
  };

  def.canEdit = [](const QJsonObject& feature) {
    const QJsonObject definition = feature.value(QStringLiteral("definition")).toObject();
    return str(definition, "type") == QStringLiteral("face_offset");
  };
  def.describe = [](const CommandState&, const CommandContext& context) { return describeNewPoint(context); };
  // Shift + click on OK adds the point and opens the command again, its
  // Offset kept, its pick empty (mitcad#5784); not in an edit. Points
  // from Coordinates has none: its Add Point rows make several in one OK.
  def.okAgain = true;
  return def;
}

// Points from Coordinates: a row of X, Y and Z for each point, along the
// axes of the active component's origin or of a coordinate system; each
// row a construction point of its own (the model's `coordinates`), all of
// them added by one OK as one undo step (Built::more).
const QString kFrameOn = QStringLiteral("frame");
const QString kRows = QStringLiteral("points");

bool isFrame(const SelectionItem& item) {
  return item.kind == SelectKind::Plane || (item.kind == SelectKind::Point && item.owner == QStringLiteral("origin"));
}

// The frame a row's X, Y and Z run along, as the model's `coordinates`
// takes it: the component's own axes for its origin, else the picked
// plane datum's origin, x and y axes and normal.
std::optional<PlaneFrame> coordinateFrame(const SelectionItem& item, const CommandContext& context) {
  if (item.kind == SelectKind::Point) {
    return PlaneFrame{}; // the origin and the component's X, Y and Z
  }
  return frameOf(item, context);
}

// A row's arrow along the frame's axis `axis` (0: X, 1: Y, 2: Z;
// mitcad#4639, GitHub mitcad/Mitcad#1524), which drags that row's value:
// as Free Move's arrows, each starts from the row's point without its own
// value, so that its knob is at the point, in the axis' color. Placed in
// the design where the shown preview places the points (the session moves
// a preview's handle as the datum is placed, mitcad#1029); none while no
// preview is shown or a value of the row is no number.
std::function<std::optional<Manipulator>(const CommandState&, const CommandContext&, const QJsonObject&)>
coordinateHandle(int axis) {
  return [axis](const CommandState& row, const CommandContext& context,
                const QJsonObject& report) -> std::optional<Manipulator> {
    if (!report.contains(QStringLiteral("datum"))) {
      return std::nullopt;
    }
    const CommandState whole = row.whole(); // the frame is outside the list
    const Selection& frames = whole.items(kFrameOn);
    if (frames.isEmpty()) {
      return std::nullopt;
    }
    const std::optional<PlaneFrame> frame = coordinateFrame(frames.first(), context);
    if (!frame) {
      return std::nullopt;
    }
    const gp_Dir axes[3] = {frame->x, frame->y, frame->normal};
    gp_Pnt at = frame->origin;
    const char* ids[3] = {"x", "y", "z"};
    for (int i = 0; i < 3; ++i) {
      const double value = row.value(QString::fromLatin1(ids[i]));
      if (!std::isfinite(value)) {
        return std::nullopt;
      }
      if (i != axis) {
        at.Translate(gp_Vec(axes[i]) * value);
      }
    }
    Manipulator handle = arrow(at, axes[axis]);
    handle.color = axis == 0 ? ColorRole::AxisX : axis == 1 ? ColorRole::AxisY : ColorRole::AxisZ;
    handle.large = true;
    return handle;
  };
}

CommandDef pointsFromCoordinates() {
  CommandDef def;
  def.id = QStringLiteral("construct.points_coordinates");
  def.name = QObject::tr("Points from Coordinates");
  def.icon = QStringLiteral("construction-point");
  def.tooltip = QObject::tr("Points at X, Y and Z from the origin or a coordinate system, a row each");
  def.keywords = {QStringLiteral("xyz"),   QStringLiteral("table"), QStringLiteral("coordinates"),
                  QStringLiteral("cable"), QStringLiteral("pipe"),  QStringLiteral("route"),
                  QStringLiteral("datum"), QStringLiteral("construction")};
  def.featureType = QStringLiteral("construction_point");
  def.inputs = {
      selectionInput(kFrameOn, QObject::tr("Origin"), SelectKind::Point | SelectKind::Plane, 1, 1)
          .withTooltip(QObject::tr("The component's origin or a coordinate system, whose axes the values run along"))
          .withAccepts(isFrame),
      // An arrow along each axis at the point of the row being edited
      // (mitcad#4639).
      listInput(kRows, QObject::tr("Points"),
                {valueInput(QStringLiteral("x"), QObject::tr("X"), ValueKind::Length, QStringLiteral("0 mm"))
                     .withTooltip(QObject::tr("The point's distance from the origin along its X axis"))
                     .withPreviewManipulator(coordinateHandle(0))
                     .withHandlesInEditedRow(),
                 valueInput(QStringLiteral("y"), QObject::tr("Y"), ValueKind::Length, QStringLiteral("0 mm"))
                     .withTooltip(QObject::tr("The point's distance from the origin along its Y axis"))
                     .withPreviewManipulator(coordinateHandle(1))
                     .withHandlesInEditedRow(),
                 valueInput(QStringLiteral("z"), QObject::tr("Z"), ValueKind::Length, QStringLiteral("0 mm"))
                     .withTooltip(QObject::tr("The point's distance from the origin along its Z axis"))
                     .withPreviewManipulator(coordinateHandle(2))
                     .withHandlesInEditedRow()},
                QObject::tr("Add Point"), QObject::tr("Point %1"), 1)
          .withTooltip(QObject::tr("Each row is a point of its own")),
  };
  def.init = [](CommandState& state, const CommandContext& model) {
    // The active component's origin unless a frame was selected before.
    if (state.items(kFrameOn).isEmpty()) {
      state.setItems(kFrameOn, {itemOf(QJsonValue(QStringLiteral("origin")), model)});
    }
  };

  def.build = [](const CommandState& state, const CommandContext& context) {
    const Selection& frames = state.items(kFrameOn);
    if (frames.isEmpty()) {
      return Built::failure(QObject::tr("Pick the origin or a coordinate system"), kFrameOn);
    }
    const SelectionItem& frame = frames.first();
    const QString refusal = foreignPick(frame, homeOf(state, context), context);
    if (!refusal.isEmpty()) {
      return Built::failure(refusal, kFrameOn);
    }
    const int rows = state.rows(kRows);
    if (rows < 1) {
      return Built::failure(QObject::tr("Add a row for each point"), kRows);
    }
    // An edit changes its one point (Built::more is not for an edit).
    if (!state.startsNewFeature() && rows > 1) {
      return Built::failure(QObject::tr("An edited point keeps one row; add more points with a new command"), kRows);
    }
    const QJsonValue reference =
        frame.kind == SelectKind::Point ? QJsonValue(QStringLiteral("origin")) : frame.reference();
    Built result;
    for (int r = 0; r < rows; ++r) {
      const CommandState row = state.row(kRows, r);
      QJsonObject definition{{QStringLiteral("type"), QStringLiteral("coordinates")},
                             {QStringLiteral("frame"), reference}};
      for (const char* axis : {"x", "y", "z"}) {
        const QString id = QString::fromLatin1(axis);
        // Nothing of the batch is added while a row is incomplete or wrong.
        if (row.expression(id).isEmpty()) {
          return Built::failure(QObject::tr("Point %1 needs a value in X, Y and Z").arg(r + 1),
                                CommandState::rowKey(kRows, r, id));
        }
        if (!std::isfinite(row.value(id))) {
          return Built::failure(QObject::tr("Point %1 has a value that is not a length").arg(r + 1),
                                CommandState::rowKey(kRows, r, id));
        }
        definition.insert(id, row.expression(id));
      }
      const QJsonObject made{{QStringLiteral("type"), QStringLiteral("construction_point")},
                             {QStringLiteral("definition"), definition}};
      if (r == 0) {
        result.def = made;
      } else {
        result.more.append(made);
      }
      result.names.append(QObject::tr("Point %1").arg(r + 1));
    }
    // Every row's point in the preview.
    result.previewMore = rows > 1;
    return result;
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QJsonObject definition = feature.value(QStringLiteral("definition")).toObject();
    state.setItems(kFrameOn, {itemOf(definition.value(QStringLiteral("frame")), context)});
    state.setRows(kRows, 1);
    for (const char* axis : {"x", "y", "z"}) {
      const QString id = QString::fromLatin1(axis);
      loadValue(state, CommandState::rowKey(kRows, 0, id), definition.value(id), feature, context);
    }
    keepHome(feature, state, context);
  };

  def.canEdit = [](const QJsonObject& feature) {
    const QJsonObject definition = feature.value(QStringLiteral("definition")).toObject();
    return str(definition, "type") == QStringLiteral("coordinates");
  };
  def.describe = [](const CommandState&, const CommandContext& context) { return describeNewPoint(context); };
  return def;
}

} // namespace

void registerConstructCommands(CommandRegistry& registry, const CommandContext& context) {
  for (const Spec& spec : specs()) {
    registry.add(construction(spec, context));
  }
  // Coordinate System (mitcad#1775), after the planes, axes and points.
  registry.add(coordinateSystem(context));
  // Point Offset from Plane or Face and Points from Coordinates
  // (mitcad#3953), listed with the other points (default.json).
  registry.add(pointOffset());
  registry.add(pointsFromCoordinates());
}

} // namespace mitcad
