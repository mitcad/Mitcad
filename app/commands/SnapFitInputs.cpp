// SPDX-License-Identifier: MIT
// The Snap Fit's inputs in the Plastic Feature panel (mitcad#6982): see
// SnapFitInputs.hpp.
#include "SnapFitInputs.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <exception>
#include <memory>
#include <string>
#include <utility>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp_Face.hxx>
#include <BRep_Tool.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include <QJsonArray>
#include <QObject>
#include <QStringList>
#include <QtLogging>

#include "../framework/ModelShapes.hpp"
#include "CommandSupport.hpp"
#include "SketchNormal.hpp"
#include "SnapFitFigure.hpp"

namespace mitcad::cmd::snapfit {
namespace {

const QString kFaces = QStringLiteral("snap_faces");
const QString kSlideU = QStringLiteral("slide_u");
const QString kSlideV = QStringLiteral("slide_v");
const QString kHook = QStringLiteral("hook");
const QString kSquareTo = QStringLiteral("square_to");
const QString kFlip = QStringLiteral("flip");
const QString kOtherSide = QStringLiteral("other_side");
const QString kMatingBody = QStringLiteral("mating_body");
const QString kMatingFace = QStringLiteral("mating_face");
const QString kWindow = QStringLiteral("window");
const QString kClearance = QStringLiteral("window_clearance");
// Kept beside the inputs: the points clicked, the last one's in Point X, Y
// and Z; the handle's plane; that the user chose the catch's way; what a
// loaded definition has that no row shows.
const QString kPoints = QStringLiteral("snap_points");
const QString kSlide = QStringLiteral("snap_slide");
const QString kChosen = QStringLiteral("snap_catch_chosen");
const QString kKept = QStringLiteral("snap_kept");

// Catch Toward's option for a face.
const QString kFace = QStringLiteral("face");
const std::array<QString, 3> kAxes = {QStringLiteral("x"), QStringLiteral("y"), QStringLiteral("z")};

bool isSnapFit(const CommandState& state) {
  return state.choice(QStringLiteral("type")) == QStringLiteral("snap_fit");
}

bool isSquare(const CommandState& state) { return isSnapFit(state) && state.choice(kHook) == kFace; }

bool hasMate(const CommandState& state) { return isSnapFit(state) && !state.items(kMatingBody).isEmpty(); }

// --- The points

// A point on a face, in the face's component's coordinates.
struct SnapPoint {
  SelectionItem face;
  gp_Pnt at;
};

QJsonArray json(const gp_Pnt& p) { return QJsonArray{p.X(), p.Y(), p.Z()}; }
QJsonArray json(const gp_Dir& d) { return QJsonArray{d.X(), d.Y(), d.Z()}; }

// A face as a definition refers to it.
QJsonObject faceRef(const SelectionItem& face) {
  return QJsonObject{{QStringLiteral("body"), face.owner}, {QStringLiteral("face"), face.name}};
}

QJsonObject json(const SnapPoint& point) {
  return QJsonObject{{QStringLiteral("body"), point.face.owner},
                     {QStringLiteral("face"), point.face.name},
                     {QStringLiteral("geometry"), point.face.geometry},
                     {QStringLiteral("occurrence"), point.face.occurrence},
                     {QStringLiteral("at"), json(point.at)}};
}

SnapPoint snapPointOf(const QJsonObject& value) {
  SnapPoint point;
  point.face.kind = SelectKind::Face;
  point.face.owner = value.value(QStringLiteral("body")).toString();
  point.face.name = value.value(QStringLiteral("face")).toString();
  point.face.geometry = value.value(QStringLiteral("geometry")).toString();
  point.face.occurrence = value.value(QStringLiteral("occurrence")).toString();
  point.at = pointOf(value.value(QStringLiteral("at")));
  return point;
}

// Point X, Y and Z; none while one has no value.
std::optional<gp_Pnt> fieldsPoint(const CommandState& state) {
  const gp_Pnt p(state.value(kAxes[0]), state.value(kAxes[1]), state.value(kAxes[2]));
  if (!std::isfinite(p.X()) || !std::isfinite(p.Y()) || !std::isfinite(p.Z())) {
    return std::nullopt;
  }
  return p;
}

void setLength(CommandState& state, const QString& key, double millimetres, const CommandContext& context) {
  const QString text = lengthText(millimetres, context);
  state.setText(key, text);
  state.setExpression(key, text);
  state.setValue(key, millimetres);
}

void setFields(CommandState& state, const gp_Pnt& p, const CommandContext& context) {
  setLength(state, kAxes[0], p.X(), context);
  setLength(state, kAxes[1], p.Y(), context);
  setLength(state, kAxes[2], p.Z(), context);
}

// The points as kept, the last one where Point X, Y and Z put it.
std::vector<SnapPoint> keptPoints(const CommandState& state) {
  const QJsonObject kept = state.object(kPoints);
  std::vector<SnapPoint> points;
  for (const QJsonValue& value : kept.value(QStringLiteral("list")).toArray()) {
    points.push_back(snapPointOf(value.toObject()));
  }
  if (!points.empty()) {
    if (const std::optional<gp_Pnt> typed = fieldsPoint(state)) {
      // A field as `load` wrote it says the saved coordinate, which has more
      // digits than its text.
      const QJsonArray loaded = kept.value(QStringLiteral("loaded")).toArray();
      for (int i = 0; i < 3; ++i) {
        if (loaded.size() != 3 || state.text(kAxes[static_cast<std::size_t>(i)]) != loaded.at(i).toString()) {
          points.back().at.SetCoord(i + 1, typed->Coord(i + 1));
        }
      }
    }
  }
  return points;
}

// Those whose face is still picked.
std::vector<SnapPoint> pointsIn(const CommandState& state) {
  std::vector<SnapPoint> points = keptPoints(state);
  const Selection& faces = state.items(kFaces);
  points.erase(std::remove_if(points.begin(), points.end(),
                              [&faces](const SnapPoint& p) { return !faces.contains(p.face); }),
               points.end());
  return points;
}

// Keeps the points and their faces in the row; the last point is Point X,
// Y and Z's.
void keepPoints(CommandState& state, const std::vector<SnapPoint>& points, const CommandContext& context) {
  QJsonArray list;
  Selection faces;
  for (const SnapPoint& point : points) {
    list.append(json(point));
    if (!faces.contains(point.face)) {
      faces.append(point.face);
    }
  }
  state.setObject(kPoints, QJsonObject{{QStringLiteral("list"), list}});
  state.setItems(kFaces, faces);
  if (!points.empty()) {
    setFields(state, points.back().at, context);
  }
}

// --- The faces' geometry

// The face a loaded definition stands on, as the model has it now: its kind
// of surface, and the occurrence the view shows its component at, by which
// the row's items are told apart (mitcad#8162).
SelectionItem faceFound(const QJsonObject& ref, const CommandContext& context) {
  SelectionItem face = itemOf(ref, context);
  if (face.isValid()) {
    face.occurrence = context.bodyOccurrence(face.owner);
  }
  return face;
}

struct Place {
  gp_Pnt point;
  gp_Dir normal; // out of the material
};

// The place of a body's face nearest to a point; none where the face has
// no normal.
std::optional<Place> placeOn(const TopoDS_Face& face, const gp_Pnt& to) {
  try {
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(to).Vertex(), face);
    if (!distance.IsDone() || distance.NbSolution() < 1) {
      return std::nullopt;
    }
    const gp_Pnt point = distance.PointOnShape2(1);
    GeomAPI_ProjectPointOnSurf foot(point, BRep_Tool::Surface(face));
    if (foot.NbPoints() < 1) {
      return std::nullopt;
    }
    double u = 0.0;
    double v = 0.0;
    foot.LowerDistanceParameters(u, v);
    gp_Pnt on;
    gp_Vec normal;
    BRepGProp_Face(face).Normal(u, v, on, normal);
    if (normal.Magnitude() < 1e-12) {
      return std::nullopt;
    }
    return Place{point, gp_Dir(normal)};
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

// The picked face's piece nearest to a point, by its index in the body.
struct Stands {
  std::shared_ptr<geometry::Shape> body;
  int face = -1;
  Place place;
};

std::optional<Stands> standsOn(const SnapPoint& point, const CommandContext& context) {
  std::shared_ptr<geometry::Shape> body;
  try {
    body = context.bodyShape(point.face.owner);
  } catch (const std::exception&) {
    return std::nullopt;
  }
  if (!body) {
    return std::nullopt;
  }
  std::optional<Stands> best;
  for (const int index : body->find_faces(point.face.name.toStdString())) {
    const std::optional<Place> place = placeOn(body->face(index), point.at);
    if (place && (!best || place->point.Distance(point.at) < best->place.point.Distance(point.at))) {
      best = Stands{body, index, *place};
    }
  }
  return best;
}

// Whether a direction runs along X, Y or Z.
bool alongAxis(const gp_Dir& d) {
  return std::max({std::abs(d.X()), std::abs(d.Y()), std::abs(d.Z())}) > 1.0 - 1e-9;
}

// The wall beside a point: the face across the nearest edge of the point's
// face that the catch can be square to, and the way the catch points then.
struct Beside {
  SelectionItem face;
  gp_Dir way;
};

std::optional<Beside> wallBeside(const SnapPoint& point, const Stands& stands, const CommandContext& context) {
  const gp_Vec normal(stands.place.normal);
  const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(stands.place.point).Vertex();
  std::vector<std::pair<double, int>> walls;
  for (TopExp_Explorer edges(stands.body->face(stands.face), TopAbs_EDGE); edges.More(); edges.Next()) {
    const int edge = stands.body->edge_index(edges.Current());
    if (edge < 0 || BRep_Tool::Degenerated(TopoDS::Edge(edges.Current()))) {
      continue;
    }
    const std::array<int, 2> faces = stands.body->edge_faces(edge);
    const int other = faces[0] == stands.face ? faces[1] : faces[0];
    if (other < 0 || other == stands.face || stands.body->face_names(other).empty()) {
      continue;
    }
    try {
      BRepExtrema_DistShapeShape distance(vertex, edges.Current());
      if (distance.IsDone() && distance.NbSolution() > 0) {
        walls.emplace_back(distance.Value(), other);
      }
    } catch (const Standard_Failure&) {
      continue;
    }
  }
  std::sort(walls.begin(), walls.end());
  for (const auto& wall : walls) {
    const std::optional<Place> place = placeOn(stands.body->face(wall.second), stands.place.point);
    if (!place) {
      continue;
    }
    // A face that goes on smoothly from this one (a rounding) gives the
    // catch no way across the arm.
    const gp_Vec across = gp_Vec(place->normal) - normal * gp_Vec(place->normal).Dot(normal);
    if (across.Magnitude() < 0.05) {
      continue;
    }
    SelectionItem face =
        itemOf(QJsonObject{{QStringLiteral("body"), point.face.owner},
                           {QStringLiteral("face"),
                            QString::fromStdString(stands.body->face_names(wall.second).front())}},
               context);
    if (!face.isValid()) {
      continue;
    }
    face.occurrence = point.face.occurrence;
    return Beside{face, gp_Dir(across)};
  }
  return std::nullopt;
}

// The catch of new snap fits, from the first point clicked until the user
// chooses its way: along +X where the walls run along the axes, else square
// to the wall beside the point.
void alignCatch(CommandState& state, const CommandContext& context) {
  if (!state.startsNewFeature() || !state.object(kChosen).isEmpty()) {
    return;
  }
  const std::vector<SnapPoint> points = keptPoints(state);
  const std::optional<Stands> stands = points.empty() ? std::nullopt : standsOn(points.back(), context);
  const std::optional<Beside> beside = stands ? wallBeside(points.back(), *stands, context) : std::nullopt;
  // +X does not run across an arm that grows along it.
  const bool square = beside && (!alongAxis(stands->place.normal) || !alongAxis(beside->way) ||
                                 std::abs(stands->place.normal.X()) > 0.5);
  state.setChoice(kHook, square ? kFace : kAxes[0]);
  state.setItems(kSquareTo, square ? Selection{beside->face} : Selection());
  qDebug().noquote() << QStringLiteral("Snap Fit catch toward %1")
                            .arg(square ? beside->face.logDescription() : QStringLiteral("+X"));
}

// --- The handle

QString coordinates(const gp_Pnt& p) {
  const auto rounded = [](double v) { return number(std::round(v * 1e4) / 1e4 + 0.0); };
  return QStringLiteral("%1, %2, %3").arg(rounded(p.X()), rounded(p.Y()), rounded(p.Z()));
}

// The handle's plane through the last point, along its face there: one way
// level, the other up the face.
void placeHandle(CommandState& state, const CommandContext& context) {
  setLength(state, kSlideU, 0.0, context);
  setLength(state, kSlideV, 0.0, context);
  const std::vector<SnapPoint> points = pointsIn(state);
  const std::optional<Stands> stands = points.empty() ? std::nullopt : standsOn(points.back(), context);
  if (!stands) {
    state.setObject(kSlide, QJsonObject());
    return;
  }
  const gp_Dir& normal = stands->place.normal;
  const gp_Dir level = std::abs(normal.Z()) > 0.99 ? gp_Dir(1, 0, 0) : gp_Dir(gp_Vec(0, 0, 1).Crossed(gp_Vec(normal)));
  const gp_Dir up = normal.Crossed(level);
  const gp_Dir u = up.Crossed(normal);
  state.setObject(kSlide, {{QStringLiteral("o"), json(points.back().at)},
                           {QStringLiteral("u"), json(u)},
                           {QStringLiteral("v"), json(up)}});
}

gp_Vec vector(const QJsonValue& value) { return gp_Vec(pointOf(value).XYZ()); }

// A drag of the handle set its two distances: the point follows.
void slid(CommandState& state, const CommandContext& context) {
  const QJsonObject slide = state.object(kSlide);
  const double u = state.value(kSlideU);
  const double v = state.value(kSlideV);
  if (slide.isEmpty() || !std::isfinite(u) || !std::isfinite(v)) {
    return;
  }
  setFields(state,
            pointOf(slide.value(QStringLiteral("o")))
                .Translated(vector(slide.value(QStringLiteral("u"))) * u + vector(slide.value(QStringLiteral("v"))) * v),
            context);
}

// The handle let go: the point goes onto the face (round a curved one, and
// no farther than its edge), the handle with it.
void released(CommandState& state, const CommandContext& context) {
  std::vector<SnapPoint> points = pointsIn(state);
  if (points.empty()) {
    return;
  }
  if (const std::optional<Stands> stands = standsOn(points.back(), context)) {
    points.back().at = stands->place.point;
    keepPoints(state, points, context);
  }
  placeHandle(state, context);
  qDebug().noquote() << QStringLiteral("Snap Fit point %1 dragged to %2")
                            .arg(static_cast<int>(points.size()))
                            .arg(coordinates(points.back().at));
}

std::vector<Manipulator> slideHandle(const CommandState& state, const CommandContext&) {
  const QJsonObject slide = state.object(kSlide);
  if (!isSnapFit(state) || slide.isEmpty() || pointsIn(state).empty()) {
    return {};
  }
  Manipulator handle;
  handle.kind = Manipulator::Kind::Plane;
  handle.origin = pointOf(slide.value(QStringLiteral("o")));
  handle.direction = gp_Dir(vector(slide.value(QStringLiteral("u"))));
  handle.reference = gp_Dir(vector(slide.value(QStringLiteral("v"))));
  handle.partner = kSlideV;
  handle.partnerValue = state.value(kSlideV);
  return {handle};
}

// --- Picks

std::optional<gp_Trsf> worldOf(const QString& occurrence, const CommandContext& context) {
  if (occurrence.isEmpty()) {
    return std::nullopt;
  }
  try {
    return occurrenceWorldIn(componentsOf(context).value(QStringLiteral("occurrences")).toArray(), occurrence);
  } catch (const std::exception&) {
    return std::nullopt;
  }
}

// Where a picked vertex or construction point is, in the coordinates of
// the component seen at `occurrence`.
std::optional<gp_Pnt> pointPicked(const SelectionItem& item, const QString& occurrence,
                                  const CommandContext& context) {
  std::optional<gp_Pnt> at;
  try {
    if (item.kind == SelectKind::Vertex) {
      if (const auto body = context.bodyShape(item.owner)) {
        const std::vector<int> found = body->find_vertices(item.name.toStdString());
        if (!found.empty()) {
          at = BRep_Tool::Pnt(body->vertex(found.front()));
        }
      }
    } else if (item.owner == QStringLiteral("origin")) {
      at = gp_Pnt(0, 0, 0);
    } else {
      // The answer's `point`; none (never 0, 0, 0) without one.
      at = pointFrom(context
                         .queryObject({{QStringLiteral("query"), QStringLiteral("datum")},
                                       {QStringLiteral("uid"), item.owner}})
                         .value(QStringLiteral("point")));
    }
  } catch (const std::exception&) {
    return std::nullopt;
  }
  if (at && item.occurrence != occurrence) {
    if (const std::optional<gp_Trsf> from = worldOf(item.occurrence, context)) {
      at->Transform(*from);
    }
    if (const std::optional<gp_Trsf> to = worldOf(occurrence, context)) {
      at->Transform(to->Inverted());
    }
  }
  return at;
}

// How near to a point a click means it, mm.
double reachAt(const SnapPoint& point, const CommandContext& context) {
  gp_Pnt seen = point.at;
  if (const std::optional<gp_Trsf> world = worldOf(point.face.occurrence, context)) {
    seen.Transform(*world);
  }
  const double pixel = context.pixelSize(seen);
  return std::isfinite(pixel) && pixel > 0.0 ? 10.0 * pixel : 0.5;
}

bool sameBody(const SelectionItem& a, const SelectionItem& b) {
  return a.owner == b.owner && a.occurrence == b.occurrence;
}

// A click on a face adds a point there, or takes out the point clicked; in
// an edit, and on another body, it moves the one there is. A vertex or a
// construction point moves the last point there, put onto its face.
void picked(const SelectionItem& item, CommandState& state, const CommandContext& context) {
  std::vector<SnapPoint> points = keptPoints(state);
  const auto log = [&points](const QString& what) {
    qDebug().noquote() << QStringLiteral("Snap Fit point %1, %2 in all").arg(what).arg(static_cast<int>(points.size()));
  };
  if (item.kind != SelectKind::Face) {
    if (!points.empty()) {
      SnapPoint& last = points.back();
      if (const std::optional<gp_Pnt> at = pointPicked(item, last.face.occurrence, context)) {
        last.at = *at;
        if (const std::optional<Stands> stands = standsOn(last, context)) {
          last.at = stands->place.point;
        }
        log(QStringLiteral("%1 on %2 at %3")
                .arg(static_cast<int>(points.size()))
                .arg(item.logDescription(), coordinates(last.at)));
      }
    }
    // The row holds faces only.
    keepPoints(state, points, context);
    placeHandle(state, context);
    return;
  }
  SnapPoint clicked;
  clicked.face = item;
  clicked.face.at.reset();
  if (item.at) {
    // To a hundredth, as the boss's and the rest's points.
    const auto rounded = [&item](std::size_t i) { return std::round((*item.at)[i] * 100.0) / 100.0; };
    clicked.at = gp_Pnt(rounded(0), rounded(1), rounded(2));
  } else {
    clicked.at = centerOf({item}, context).value_or(gp_Pnt(0, 0, 0));
  }
  const bool moves = !state.startsNewFeature() || (!points.empty() && !sameBody(points.front().face, item));
  if (moves) {
    points.clear();
    state.setObject(kKept, QJsonObject()); // a direction of the face before
  }
  const auto clickedOne = std::find_if(points.begin(), points.end(), [&](const SnapPoint& p) {
    return p.face == clicked.face && p.at.Distance(clicked.at) <= reachAt(p, context);
  });
  if (clickedOne != points.end()) {
    points.erase(clickedOne);
    log(QStringLiteral("taken out"));
  } else {
    points.push_back(clicked);
    log(QStringLiteral("%1 at %2").arg(static_cast<int>(points.size())).arg(coordinates(clicked.at)));
  }
  keepPoints(state, points, context);
  if (points.size() == 1 && points.front().at.IsEqual(clicked.at, 1e-9)) {
    alignCatch(state, context); // the first one's; the others follow it
  }
  placeHandle(state, context);
}

// The faces changed otherwise (cleared, one taken out in the row's list):
// their points go with them.
void facesChanged(CommandState& state, const CommandContext& context) {
  const std::vector<SnapPoint> points = pointsIn(state);
  if (static_cast<qsizetype>(points.size()) == state.object(kPoints).value(QStringLiteral("list")).toArray().size()) {
    return;
  }
  keepPoints(state, points, context);
  placeHandle(state, context);
}

} // namespace

InputDef facesInput() {
  InputDef input =
      selectionInput(kFaces, QObject::tr("Faces"), SelectKind::Face | SelectKind::Vertex | SelectKind::Point, 1, 0)
          .withTooltip(QObject::tr("Click where each snap fit stands, or a vertex or point to move the last one "
                                   "there"))
          .withoutMeshes()
          .withVisible(isSnapFit)
          .withPickRule(
              [](const CommandState& state) -> SelectFilter {
                // A vertex or a point says where on a face: once there is one.
                return pointsIn(state).empty() ? SelectFilter(SelectKind::Face)
                                               : SelectKind::Face | SelectKind::Vertex | SelectKind::Point;
              },
              [](const SelectionItem& item, const CommandState& state) {
                const std::vector<SnapPoint> points = pointsIn(state);
                return item.kind != SelectKind::Face || points.size() < 2 || sameBody(points.front().face, item);
              })
          .withRefusedHint([](const SelectionItem&, const CommandState&) {
            return QObject::tr("Snap fits added together stand on one body. Clear Faces to start on another body.");
          })
          .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext& context) {
            picked(item, state, context);
          })
          .withOnChange(facesChanged);
  input.editMax = 1;
  input.keepOnRepick = true;
  return input;
}

QVector<InputDef> slideInputs() {
  const auto never = [](const CommandState&) { return false; };
  InputDef across = valueInput(kSlideU, QObject::tr("Point"), ValueKind::Length, QStringLiteral("0 mm"))
                        .withTooltip(QObject::tr("Drag to slide the snap fit over its face"))
                        .withVisible(never)
                        .withHandleWhenHidden()
                        .withoutMakeDefault()
                        .withOnChange(slid);
  across.manipulators = slideHandle;
  across.onHandleReleased = released;
  InputDef along = valueInput(kSlideV, QObject::tr("Point"), ValueKind::Length, QStringLiteral("0 mm"))
                       .withTooltip(QObject::tr("Drag to slide the snap fit over its face"))
                       .withVisible(never)
                       .withHandleWhenHidden()
                       .withoutMakeDefault()
                       .withOnChange(slid);
  return {across, along};
}

void pointTyped(CommandState& state, const CommandContext& context) {
  if (isSnapFit(state)) {
    placeHandle(state, context);
  }
}

QVector<InputDef> catchInputs(const QVector<QPair<QString, QString>>& directions) {
  QVector<QPair<QString, QString>> ways = directions;
  ways.append({kFace, QStringLiteral("Square to a Face")});
  const auto chosen = [](CommandState& state) { state.setObject(kChosen, {{QStringLiteral("by"), true}}); };
  return {
      choiceInput(kHook, QObject::tr("Catch Toward"), ways, kAxes[0])
          .withTooltip(QObject::tr("The direction the catch points in, across the arm: along an axis, or square to a "
                                   "wall"))
          .withVisible(isSnapFit)
          .withOnChange([chosen](CommandState& state, const CommandContext& context) {
            chosen(state);
            if (state.choice(kHook) != kFace || !state.items(kSquareTo).isEmpty()) {
              return;
            }
            const std::vector<SnapPoint> points = pointsIn(state);
            const std::optional<Stands> stands = points.empty() ? std::nullopt : standsOn(points.back(), context);
            if (const auto beside = stands ? wallBeside(points.back(), *stands, context) : std::nullopt) {
              state.setItems(kSquareTo, {beside->face});
            }
          }),
      selectionInput(kSquareTo, QObject::tr("Square To"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("The wall beside the arm, or another face: the catch points square out of it"))
          .withoutMeshes()
          .withVisible(isSquare)
          .withOnPick([chosen](const SelectionItem&, CommandState& state, const CommandContext&) { chosen(state); }),
      checkInput(kFlip, QObject::tr("Flip"), false)
          .withTooltip(QObject::tr("The catch points the other way"))
          .withVisible(isSquare),
      checkInput(kOtherSide, QObject::tr("Other Side"), false)
          .withTooltip(QObject::tr("The arm stands on the other side of the wall and grows away from it"))
          .withVisible(isSnapFit),
  };
}

QVector<InputDef> matingInputs() {
  InputDef face =
      selectionInput(kMatingFace, QObject::tr("Mating Face"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("The flat face of the mating body that the catch points at; the window is cut "
                                   "into it"))
          .withoutMeshes()
          .withVisible(hasMate)
          .withPickRule([](const CommandState&) -> SelectFilter { return SelectKind::Face; },
                        [](const SelectionItem& item, const CommandState& state) {
                          const Selection& body = state.items(kMatingBody);
                          return isPlanar(item) && (body.isEmpty() || body.first().owner == item.owner);
                        })
          .withRefusedHint([](const SelectionItem&, const CommandState&) {
            return QObject::tr("Click a flat face of the mating body, across from the catch.");
          });
  face.activeWhenShown = true;
  return {
      selectionInput(kMatingBody, QObject::tr("Mating Body"), SelectKind::Body, 0, 1)
          .withTooltip(QObject::tr("The body the snap fits hold: it gets a window for each catch; empty: none"))
          .withoutMeshes()
          .withVisible(isSnapFit)
          .withEmptyText(QObject::tr("No window"))
          .withPickRule([](const CommandState&) -> SelectFilter { return SelectKind::Body; },
                        [](const SelectionItem& item, const CommandState& state) {
                          const std::vector<SnapPoint> points = pointsIn(state);
                          return points.empty() || (points.front().face.owner != item.owner &&
                                                    points.front().face.occurrence == item.occurrence);
                        })
          .withRefusedHint([](const SelectionItem& item, const CommandState& state) {
            const std::vector<SnapPoint> points = pointsIn(state);
            return !points.empty() && points.front().face.owner != item.owner
                       ? QObject::tr("The mating body must be in the same component as the snap fits.")
                       : QObject::tr("The mating body is another body than the one the snap fits stand on.");
          })
          .withOnChange([](CommandState& state, const CommandContext&) {
            const Selection body = state.items(kMatingBody);
            const Selection held = state.items(kMatingFace);
            if (!held.isEmpty() && (body.isEmpty() || held.first().owner != body.first().owner)) {
              state.setItems(kMatingFace, {});
            }
          }),
      face,
      choiceInput(kWindow, QObject::tr("Window"),
                  {{QStringLiteral("catch"), QStringLiteral("As Deep as the Catch")},
                   {QStringLiteral("through"), QStringLiteral("Through the Wall")}},
                  QStringLiteral("catch"))
          .withTooltip(QObject::tr("How deep the window goes: the catch and the clearance, or through the wall"))
          .withVisible(hasMate),
      valueInput(kClearance, QObject::tr("Clearance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("The gap round the catch in its window, on every side; 0: the plastic rule's "
                                   "clearance"))
          .withVisible(hasMate),
      noteInput(
          QStringLiteral("window_figure"),
          [](const CommandState&) {
            InputNote note;
            note.figure = snapWindowFigure();
            return note;
          },
          nullptr)
          .withVisible(hasMate),
  };
}

void typeChosen(CommandState& state, const CommandContext& context) {
  const QString one = QStringLiteral("face");
  if (isSnapFit(state)) {
    const Selection held = state.items(one);
    if (held.isEmpty() || !state.items(kFaces).isEmpty()) {
      return;
    }
    SnapPoint point;
    point.face = held.first();
    point.face.at.reset();
    point.at = fieldsPoint(state).value_or(gp_Pnt(0, 0, 0));
    state.setItems(one, {});
    keepPoints(state, {point}, context);
    alignCatch(state, context);
    placeHandle(state, context);
    return;
  }
  const std::vector<SnapPoint> points = pointsIn(state);
  if (!points.empty()) {
    state.setItems(one, {points.back().face});
    state.setItems(kFaces, {});
    state.setObject(kPoints, QJsonObject());
    state.setObject(kSlide, QJsonObject());
  }
}

Built build(const CommandState& state, const QJsonObject& sizes) {
  const std::vector<SnapPoint> points = pointsIn(state);
  if (points.empty()) {
    return Built::asking(QObject::tr("Click the face the snap fit stands on."), kFaces);
  }
  if (!fieldsPoint(state)) {
    return Built::failure(QObject::tr("The point needs its X, Y and Z."), kAxes[0]);
  }
  QJsonObject common = sizes;
  common.insert(QStringLiteral("type"), QStringLiteral("snap_fit"));
  if (isSquare(state)) {
    const Selection& square = state.items(kSquareTo);
    if (square.isEmpty()) {
      return Built::asking(QObject::tr("Click the wall the catch is square to."), kSquareTo);
    }
    common.insert(QStringLiteral("square_to"), faceRef(square.first()));
    if (state.checked(kFlip)) {
      common.insert(QStringLiteral("flip"), true);
    }
  } else {
    const QString way = state.choice(kHook);
    const double sign = way.startsWith(QLatin1Char('-')) ? -1.0 : 1.0;
    QJsonArray hook;
    for (const QString& axis : kAxes) {
      hook.append(way.endsWith(axis) ? sign : 0.0);
    }
    common.insert(QStringLiteral("hook"), hook);
  }
  const bool otherSide = state.checked(kOtherSide);
  if (otherSide) {
    common.insert(QStringLiteral("other_side"), true);
  }
  // A direction of its own, which no row shows, stays as it was loaded.
  const QJsonValue direction = state.object(kKept).value(QStringLiteral("direction"));
  if (direction.isArray()) {
    common.insert(QStringLiteral("direction"), direction);
  }
  if (hasMate(state)) {
    const Selection& mate = state.items(kMatingFace);
    if (mate.isEmpty()) {
      return Built::asking(QObject::tr("Click the flat face of the mating body that the catch points at."), kMatingFace);
    }
    common.insert(QStringLiteral("mating_face"), faceRef(mate.first()));
    if (state.choice(kWindow) == QStringLiteral("through")) {
      common.insert(QStringLiteral("window_through"), true);
    }
    if (nonZero(state, kClearance)) {
      common.insert(QStringLiteral("clearance"), state.expression(kClearance));
    }
  }
  Built result;
  for (std::size_t i = 0; i < points.size(); ++i) {
    const SnapPoint& point = points[i];
    QJsonObject def = common;
    def.insert(QStringLiteral("body"), point.face.owner);
    def.insert(QStringLiteral("face"), point.face.name);
    def.insert(QStringLiteral("point"), json(point.at));
    // On a flat wall square to the arm the foot is flat in any case.
    if (!isPlanar(point.face) || otherSide || direction.isArray()) {
      def.insert(QStringLiteral("fit_foot"), true);
    }
    if (i == 0) {
      result.def = def;
    } else {
      result.more.append(def);
    }
    if (points.size() > 1) {
      result.names.append(QObject::tr("Snap Fit %1").arg(static_cast<int>(i) + 1));
    }
  }
  result.previewMore = points.size() > 1;
  result.input = kFaces;
  return result;
}

void load(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  const auto faceItem = [&context](const QJsonValue& ref) { return itemOf(ref, context); };
  SnapPoint point;
  point.face = faceFound(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                                     {QStringLiteral("face"), feature.value(QStringLiteral("face"))}},
                         context);
  point.at = pointOf(feature.value(QStringLiteral("point")));
  keepPoints(state, {point}, context);
  QJsonObject kept = state.object(kPoints);
  kept.insert(QStringLiteral("loaded"),
              QJsonArray{state.text(kAxes[0]), state.text(kAxes[1]), state.text(kAxes[2])});
  state.setObject(kPoints, kept);
  state.setObject(kChosen, {{QStringLiteral("by"), true}});
  state.setObject(kKept, feature.contains(QStringLiteral("direction"))
                             ? QJsonObject{{QStringLiteral("direction"), feature.value(QStringLiteral("direction"))}}
                             : QJsonObject());
  const bool flip = feature.value(QStringLiteral("flip")).toBool();
  if (feature.contains(QStringLiteral("square_to"))) {
    state.setChoice(kHook, kFace);
    state.setItems(kSquareTo, {faceItem(feature.value(QStringLiteral("square_to")))});
    state.setChecked(kFlip, flip);
  } else {
    // Flipped along an axis is the axis' other way.
    const QJsonArray hook = feature.value(QStringLiteral("hook")).toArray();
    for (int i = 0; i < 3; ++i) {
      const double c = flip ? -hook.at(i).toDouble() : hook.at(i).toDouble();
      if (std::abs(std::abs(c) - 1.0) < 1e-9) {
        const QString& axis = kAxes[static_cast<std::size_t>(i)];
        state.setChoice(kHook, c < 0.0 ? QStringLiteral("-") + axis : axis);
      }
    }
  }
  state.setChecked(kOtherSide, feature.value(QStringLiteral("other_side")).toBool());
  if (const QJsonObject mate = feature.value(QStringLiteral("mating_face")).toObject(); !mate.isEmpty()) {
    state.setItems(kMatingBody, bodiesOf(QJsonArray{mate.value(QStringLiteral("body"))}));
    state.setItems(kMatingFace, {faceItem(mate)});
    state.setChoice(kWindow, feature.value(QStringLiteral("window_through")).toBool() ? QStringLiteral("through")
                                                                                      : QStringLiteral("catch"));
    loadValue(state, kClearance, feature.value(QStringLiteral("clearance")), feature, context);
  }
  placeHandle(state, context);
}

void rolledBack(CommandState& state, const CommandContext& context) {
  QJsonObject kept = state.object(kPoints);
  const QJsonArray before = kept.value(QStringLiteral("list")).toArray();
  if (!isSnapFit(state) || before.isEmpty()) {
    return;
  }
  QJsonArray list;
  Selection faces;
  for (const QJsonValue& value : before) {
    SnapPoint point = snapPointOf(value.toObject());
    const SelectionItem found = faceFound(faceRef(point.face), context);
    if (found.isValid() && !found.geometry.isEmpty()) {
      point.face = found;
    }
    list.append(json(point));
    if (!faces.contains(point.face)) {
      faces.append(point.face);
    }
  }
  kept.insert(QStringLiteral("list"), list);
  state.setObject(kPoints, kept);
  state.setItems(kFaces, faces);
  placeHandle(state, context);
}

bool canEdit(const QJsonObject& feature, const CommandContext& context) {
  const auto shown = [&](const char* key) {
    return !feature.contains(QLatin1String(key)) || isShowable(feature.value(QLatin1String(key)), context);
  };
  if (!shown("square_to") || !shown("mating_face")) {
    return false;
  }
  if (feature.contains(QStringLiteral("hook"))) {
    // Along an axis: Catch Toward has no other direction.
    const QJsonArray hook = feature.value(QStringLiteral("hook")).toArray();
    const auto whole = [](const QJsonValue& c) { return std::abs(std::abs(c.toDouble()) - 1.0) < 1e-9; };
    if (std::none_of(hook.begin(), hook.end(), whole)) {
      return false;
    }
  }
  return isShowable(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                                {QStringLiteral("face"), feature.value(QStringLiteral("face"))}},
                    context);
}

QString note(const CommandState& state) {
  const int count = isSnapFit(state) ? static_cast<int>(pointsIn(state).size()) : 0;
  return count > 1 ? QObject::tr("OK adds %n snap fits, a Timeline feature each.", nullptr, count) : QString();
}

std::vector<PreviewMarker> markers(const CommandState& state, const CommandContext& context) {
  std::vector<PreviewMarker> made;
  const std::vector<SnapPoint> points = isSnapFit(state) ? pointsIn(state) : std::vector<SnapPoint>();
  if (points.size() < 2) {
    return made;
  }
  const std::optional<gp_Trsf> world = worldOf(points.front().face.occurrence, context);
  for (std::size_t i = 0; i < points.size(); ++i) {
    PreviewMarker marker;
    marker.label = QObject::tr("Snap Fit %1").arg(static_cast<int>(i) + 1);
    marker.point = world ? points[i].at.Transformed(*world) : points[i].at;
    marker.input = kFaces;
    made.push_back(marker);
  }
  return made;
}

std::optional<gp_Trsf> seenAt(const CommandState& state, const CommandContext& context) {
  const Selection& faces = state.items(kFaces);
  return isSnapFit(state) && !faces.isEmpty() ? worldOf(faces.first().occurrence, context) : std::nullopt;
}

} // namespace mitcad::cmd::snapfit
