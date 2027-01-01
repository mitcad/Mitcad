// SPDX-License-Identifier: MIT
// The sketch snapper's body targets (mitcad#258, mitcad#1967): body
// vertices, the middles of body edges and the edges in the sketch plane
// are found within the pixel tolerances when a tool's switch gives them,
// never without it, and the sketch's own geometry wins ties against them;
// those out of the plane (mitcad#866) are read but never snapped to, but for
// the centres of circles and arcs (mitcad#2324). Where the sketch plane cuts
// the bodies (mitcad#2324): points on the section curves, their ends and
// the centres of circles and arcs, which body edges and vertices at the
// same place win; a section item's existing projection is a section of its
// face. The sketch's x and y axes
// (mitcad#948) as curves to snap onto, and the coincident that holds a
// point placed there on the axis's entity. What a drawing tool adds
// automatically (mitcad#1024): a quadrant's coincident and centre
// alignment, the horizontal, vertical and tangent candidates, and the
// reason a refused (redundant) candidate is skipped with. The extensions
// of acquired lines (mitcad#2035): onto a line's extension beyond its
// ends, where two acquired lines' extensions meet and where one crosses a
// circle, only with the switch on; a sketch point there wins; parallel
// lines meet nowhere. A line tool's end snapped onto a sketch line with a
// level or plumb direction near (mitcad#2771): moved to where the
// direction crosses the line's segment. Level and plumb with acquired
// points (mitcad#4282): onto a point's horizontal and vertical guides, to
// where two points' guides cross and where a guide crosses a curve, only
// with the switch on and points acquired; the sketch's own points,
// midpoints and curves win ties. The midpoints of lines and arcs as
// acquired points (mitcad#5755): their guides, crossings, a deleted source
// and the pixel limits at several zoom levels, and the reported setup with
// Line Extensions, Point Alignment or both. The control polygon segments of
// Control Point Splines and their middles (mitcad#6573) as lines, left out
// where the spline or a control point is, and the constraints for them.
// The snap that holds a point which landed elsewhere than the snapped place
// (mitcad#7597). The object snaps unchecked in the Object snap menu and the
// Temporary Track Point (mitcad#8194).
#include "UnitTests.hpp"
#include "sketch/SketchSnap.hpp"
#include "sketch/SnapChoices.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QPointF>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_snap.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

// 10 pixels per millimetre, y up.
QPointF screenOf(const V2& p) { return QPointF(p.x * 10.0, -p.y * 10.0); }

bool sameAt(const V2& a, const V2& b) { return dist(a, b) <= 1e-9; }

// Lines are all this test needs of the model's curve JSON.
Curve2 readLine(const QString& type, const QJsonObject& geometry) {
  const auto at = [&geometry](const char* key) {
    const QJsonArray xy = geometry.value(QLatin1String(key)).toArray();
    return V2{xy.at(0).toDouble(), xy.at(1).toDouble()};
  };
  return type == QStringLiteral("line") ? Curve2::line(at("start"), at("end")) : Curve2();
}

QJsonObject vertex(const char* source, double x, double y) {
  return {{QStringLiteral("source"), QLatin1String(source)},
          {QStringLiteral("body"), QStringLiteral("F2.b0")},
          {QStringLiteral("kind"), QStringLiteral("vertex")},
          {QStringLiteral("geometry"), QJsonObject{{QStringLiteral("at"), QJsonArray{x, y}}}}};
}

QJsonObject line(const char* source, double x0, double y0, double x1, double y1) {
  return {{QStringLiteral("source"), QLatin1String(source)},
          {QStringLiteral("body"), QStringLiteral("F2.b0")},
          {QStringLiteral("kind"), QStringLiteral("line")},
          {QStringLiteral("geometry"),
           QJsonObject{{QStringLiteral("start"), QJsonArray{x0, y0}}, {QStringLiteral("end"), QJsonArray{x1, y1}}}}};
}

Snap snapAt(const SnapSettings& settings, const V2& at) { return snap(settings, at, screenOf(at)); }

void bodyTargetTests() {
  // The sketch: a point at the origin's right (10, 0) and a line from
  // (0, 20) to (10, 20). The bodies: corners at (10, 0) (the sketch point's
  // place), (30, 0) and (0, 50) (the origin's other side), a line from
  // (30, 0) to (30, 10) and one from (0, 20) to (10, 20) (the sketch line's
  // place).
  SketchModel model;
  PointData point;
  point.id = QStringLiteral("p1");
  point.at = V2{10.0, 0.0};
  model.points.push_back(point);
  const std::pair<const char*, V2> ends[] = {{"p2", V2{0.0, 20.0}}, {"p3", V2{10.0, 20.0}}};
  for (const auto& [id, at] : ends) {
    PointData end;
    end.id = QLatin1String(id);
    end.at = at;
    model.points.push_back(end);
  }
  CurveData sketchLine;
  sketchLine.id = QStringLiteral("c4");
  sketchLine.type = QStringLiteral("line");
  sketchLine.curve = Curve2::line(V2{0.0, 20.0}, V2{10.0, 20.0});
  sketchLine.start = QStringLiteral("p2");
  sketchLine.end = QStringLiteral("p3");
  sketchLine.points << sketchLine.start << sketchLine.end;
  model.curves.push_back(sketchLine);

  BodyGeometry body;
  body.load(QJsonArray{vertex("V{a}", 10.0, 0.0), vertex("V{b}", 30.0, 0.0), vertex("V{c}", 0.0, 50.0),
                       line("E{d}", 30.0, 0.0, 30.0, 10.0), line("E{e}", 0.0, 20.0, 10.0, 20.0)},
            &readLine);
  CHECK(body.items().size() == 5);
  CHECK(body.vertexCount() == 3 && body.edgeCount() == 2);

  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;

  // The switch off (other tools): no body targets.
  Snap s = snapAt(settings, V2{30.3, 0.0});
  CHECK(s.kind == Snap::Kind::None);

  settings.body = &body;
  // A body corner 3 pixels away.
  s = snapAt(settings, V2{30.3, 0.0});
  CHECK(s.kind == Snap::Kind::BodyVertex);
  CHECK(sameAt(s.at, V2{30.0, 0.0}));
  CHECK(s.bodyItem.source == QStringLiteral("V{b}"));
  CHECK(s.bodyItem.body == QStringLiteral("F2.b0"));
  CHECK(s.onGeometry() && !s.atPoint());
  CHECK(s.describe() == QStringLiteral("body vertex V{b}"));
  // 9 pixels away: within the point tolerance (10); 12 pixels: not.
  CHECK(snapAt(settings, V2{30.0, 0.9}).kind == Snap::Kind::BodyVertex);
  s = snapAt(settings, V2{0.0, 51.2});
  CHECK(s.kind == Snap::Kind::None);
  CHECK(sameAt(s.at, V2{0.0, 51.2}));
  // The middle of a body line, 2 pixels away, rather than the line's end
  // 5 mm away.
  s = snapAt(settings, V2{30.2, 5.0});
  CHECK(s.kind == Snap::Kind::BodyMidpoint);
  CHECK(sameAt(s.at, V2{30.0, 5.0}));
  CHECK(s.bodyItem.source == QStringLiteral("E{d}"));
  CHECK(s.bodyItem.type == QStringLiteral("line"));
  CHECK(s.describe() == QStringLiteral("midpoint of body edge E{d}"));
  // 7 pixels from the middle (within 8); 9 pixels: neither the middle nor
  // a corner, and too far from the edge to snap onto it (6).
  CHECK(snapAt(settings, V2{30.7, 5.0}).kind == Snap::Kind::BodyMidpoint);
  CHECK(snapAt(settings, V2{30.9, 5.0}).kind == Snap::Kind::None);
  // Onto a body edge away from its middle and ends (mitcad#1967): 3
  // pixels from the line at (30, 2), the nearest point of the edge; 7
  // pixels: not.
  s = snapAt(settings, V2{30.3, 2.0});
  CHECK(s.kind == Snap::Kind::BodyOnEdge);
  CHECK(sameAt(s.at, V2{30.0, 2.0}));
  CHECK(s.bodyItem.source == QStringLiteral("E{d}"));
  CHECK(s.onGeometry() && !s.atPoint() && s.alongCurve() && s.onBody());
  CHECK(s.describe() == QStringLiteral("on body edge E{d}"));
  CHECK(snapAt(settings, V2{30.7, 2.0}).kind == Snap::Kind::None);
  // The edge's end corner and its middle win over the edge.
  CHECK(snapAt(settings, V2{30.2, 0.3}).kind == Snap::Kind::BodyVertex);
  CHECK(snapAt(settings, V2{30.2, 5.3}).kind == Snap::Kind::BodyMidpoint);
  // Without the switch: no edge either.
  settings.body = nullptr;
  CHECK(snapAt(settings, V2{30.3, 2.0}).kind == Snap::Kind::None);
  settings.body = &body;

  // Ties: the sketch's point at the body corner's place wins, also when
  // the cursor is a little nearer the corner; the sketch line's middle wins
  // over the body line's at the same place.
  s = snapAt(settings, V2{10.0, 0.0});
  CHECK(s.kind == Snap::Kind::Point);
  CHECK(s.point == QStringLiteral("p1"));
  s = snapAt(settings, V2{10.05, 0.0});
  CHECK(s.kind == Snap::Kind::Point);
  s = snapAt(settings, V2{5.0, 20.1});
  CHECK(s.kind == Snap::Kind::Midpoint);
  CHECK(s.curve == QStringLiteral("c4"));
  // The sketch line wins over the body edge under it (mitcad#1967).
  s = snapAt(settings, V2{2.0, 20.2});
  CHECK(s.kind == Snap::Kind::OnCurve);
  CHECK(s.curve == QStringLiteral("c4"));
  // A body corner still wins over a sketch point clearly further away.
  PointData beside;
  beside.id = QStringLiteral("p5");
  beside.at = V2{30.8, 0.0};
  model.points.push_back(beside);
  s = snapAt(settings, V2{30.0, 0.0});
  CHECK(s.kind == Snap::Kind::BodyVertex);
  s = snapAt(settings, V2{30.8, 0.0});
  CHECK(s.kind == Snap::Kind::Point && s.point == QStringLiteral("p5"));

  // A body item's ids: the item, its points, and nothing else.
  CHECK(BodyGeometry::isBodyId(QStringLiteral("body:3")) && !BodyGeometry::isBodyId(QStringLiteral("p3")));
  CHECK(body.pointAt(QStringLiteral("body:1")).has_value());
  CHECK(sameAt(*body.pointAt(QStringLiteral("body:3:end")), V2{30.0, 10.0}));
  CHECK(body.curve(QStringLiteral("body:3")) != nullptr);
  CHECK(body.curve(QStringLiteral("body:1")) == nullptr);
  CHECK(!body.pointAt(QStringLiteral("body:9")).has_value());
  CHECK(!body.pointAt(QStringLiteral("body:1:start")).has_value());
}

// Body edges and vertices out of the plane (mitcad#866): read with where
// they are, counted apart, taken as the points and curves they project to,
// and never snapped to.
void outOfPlaneTests() {
  const auto lifted = [](QJsonObject item, QJsonArray path, double height) {
    item.insert(QStringLiteral("in_plane"), false);
    item.insert(QStringLiteral("path"), path);
    item.insert(QStringLiteral("height"), height);
    return item;
  };
  // A path of one point. MSVC takes QJsonArray{QJsonArray{x, y, z}} for a copy
  // of the inner array (one element in braces), not a list holding it.
  QJsonArray onePoint;
  onePoint.append(QJsonArray{30.0, 0.0, -10.0});
  // A corner 10 below (30, 0), an edge 10 below from (30, 0) to (30, 10),
  // and an edge along the normal seen end on at (0, 50).
  QJsonObject seenEndOn{{QStringLiteral("source"), QStringLiteral("E{g}")},
                        {QStringLiteral("body"), QStringLiteral("F2.b0")},
                        {QStringLiteral("kind"), QStringLiteral("point")},
                        {QStringLiteral("geometry"), QJsonObject{{QStringLiteral("at"), QJsonArray{0.0, 50.0}}}}};
  BodyGeometry body;
  body.load(QJsonArray{vertex("V{a}", 10.0, 0.0),
                       lifted(vertex("V{b}", 30.0, 0.0), onePoint, -10.0),
                       lifted(line("E{d}", 30.0, 0.0, 30.0, 10.0),
                              QJsonArray{QJsonArray{30.0, 0.0, -10.0}, QJsonArray{30.0, 10.0, -10.0}}, -10.0),
                       lifted(seenEndOn, QJsonArray{QJsonArray{0.0, 50.0, -20.0}, QJsonArray{0.0, 50.0, 0.0}}, -10.0),
                       // Out of the plane without a path: nowhere to pick it.
                       lifted(vertex("V{h}", 5.0, 5.0), QJsonArray{}, -10.0)},
            &readLine);
  CHECK(body.items().size() == 4);
  CHECK(body.vertexCount() == 1 && body.edgeCount() == 0 && body.outOfPlaneCount() == 3);
  const BodyItem& corner = body.items()[1];
  CHECK(!corner.inPlane && corner.isVertex() && corner.isPoint());
  CHECK(corner.path.size() == 1 && std::abs(corner.height + 10.0) < 1e-12);
  const BodyItem& edge = body.items()[2];
  CHECK(!edge.inPlane && !edge.isPoint() && edge.path.size() == 2);
  CHECK(std::abs(edge.path[1].height + 10.0) < 1e-12 && sameAt(edge.path[1].at, V2{30.0, 10.0}));
  const BodyItem& endOn = body.items()[3];
  CHECK(endOn.isPoint() && !endOn.isVertex() && sameAt(endOn.at, V2{0.0, 50.0}));
  CHECK(endOn.describe() == QStringLiteral("the body edge E{g}"));
  // Taken as what they project to: the edge seen end on as a point.
  CHECK(sameAt(*body.pointAt(QStringLiteral("body:3")), V2{0.0, 50.0}));
  CHECK(body.curve(QStringLiteral("body:3")) == nullptr);
  CHECK(!body.pointAt(QStringLiteral("body:3:start")).has_value());
  CHECK(body.curve(QStringLiteral("body:2")) != nullptr);
  SketchModel view;
  body.addTo(view);
  // (By the lists: this test links no model lookups.)
  CHECK(std::any_of(view.points.begin(), view.points.end(),
                    [](const PointData& p) { return p.id == QStringLiteral("body:3"); }));
  CHECK(std::any_of(view.curves.begin(), view.curves.end(),
                    [](const CurveData& c) { return c.id == QStringLiteral("body:2"); }));

  // The snapper takes only what lies in the plane.
  SketchModel model;
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;
  settings.body = &body;
  CHECK(snapAt(settings, V2{30.2, 0.0}).kind == Snap::Kind::None);
  CHECK(snapAt(settings, V2{30.2, 5.0}).kind == Snap::Kind::None);
  CHECK(snapAt(settings, V2{0.0, 50.2}).kind == Snap::Kind::None);
  CHECK(snapAt(settings, V2{10.2, 0.0}).kind == Snap::Kind::BodyVertex);

  // A projection the sketch has at the place an item projects to, of
  // another source: what a projection of the item joins (projectedLike).
  SketchModel projected;
  PointData at;
  at.id = QStringLiteral("p7");
  at.at = V2{30.0, 0.0};
  projected.points.push_back(at);
  ProjectionData projection;
  projection.source = QStringLiteral("V{other}");
  projection.body = QStringLiteral("F2.b0");
  projection.entities << QStringLiteral("p7");
  projected.projections.push_back(projection);
  CHECK(!existingProjection(projected, corner).has_value());
  const auto like = projectedLike(projected, corner);
  CHECK(like.has_value() && like->point == QStringLiteral("p7"));
}

// A sketch with a free point p1 at (20, 30), a line c2 from (10, 0) to
// (30, 0) (p3 to p4) along the x axis, and nothing at the origin.
SketchModel axisSketch() {
  SketchModel model;
  const std::pair<const char*, V2> points[] = {
      {"p1", V2{20.0, 30.0}}, {"p3", V2{10.0, 0.0}}, {"p4", V2{30.0, 0.0}}};
  for (const auto& [id, at] : points) {
    PointData p;
    p.id = QLatin1String(id);
    p.at = at;
    model.points.push_back(p);
  }
  CurveData along;
  along.id = QStringLiteral("c2");
  along.type = QStringLiteral("line");
  along.curve = Curve2::line(V2{10.0, 0.0}, V2{30.0, 0.0});
  along.start = QStringLiteral("p3");
  along.end = QStringLiteral("p4");
  along.points << along.start << along.end;
  model.curves.push_back(along);
  return model;
}

// The sketch's x and y axes as curves to snap onto (mitcad#948): within
// the curves' tolerance across the view, only with the switch on, the
// sketch's own geometry and the origin winning ties; along the axis on
// the grid; the axis's pick id until the model made its line. A point
// placed there is held by a coincident with the axis's entity, made by the
// action's step (here a stand-in records it), never while only hovering.
void axisSnapTests() {
  SketchModel model = axisSketch();
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;

  // The switch off: nothing near the x axis away from c2.
  CHECK(snapAt(settings, V2{-40.0, 0.3}).kind == Snap::Kind::None);
  settings.axes = true;
  // 3 pixels from the x axis (10 px per mm), far beyond where the model's
  // axis line would end: onto the axis, by its pick id.
  Snap s = snapAt(settings, V2{-140.0, 0.3});
  CHECK(s.kind == Snap::Kind::OnCurve);
  CHECK(s.axis == QStringLiteral("x") && s.curve == QStringLiteral("x_axis"));
  CHECK(sameAt(s.at, V2{-140.0, 0.0}));
  CHECK(s.onGeometry() && !s.atPoint());
  CHECK(s.describe() == QStringLiteral("on the x axis (x_axis)"));
  // The curves' tolerance (6 pixels): 5.5 pixels on, 6.5 off.
  CHECK(snapAt(settings, V2{-40.0, -0.55}).axis == QStringLiteral("x"));
  CHECK(snapAt(settings, V2{-40.0, 0.65}).kind == Snap::Kind::None);
  // The y axis, below the origin.
  s = snapAt(settings, V2{-0.2, -25.0});
  CHECK(s.kind == Snap::Kind::OnCurve && s.axis == QStringLiteral("y"));
  CHECK(s.curve == QStringLiteral("y_axis") && sameAt(s.at, V2{0.0, -25.0}));
  // Ties: c2 along the x axis wins over the axis, also a little further;
  // its end and middle, and the origin, win as points.
  s = snapAt(settings, V2{15.0, 0.0});
  CHECK(s.kind == Snap::Kind::OnCurve && s.curve == QStringLiteral("c2") && s.axis.isEmpty());
  s = snapAt(settings, V2{25.0, 0.05});
  CHECK(s.kind == Snap::Kind::OnCurve && s.curve == QStringLiteral("c2"));
  CHECK(snapAt(settings, V2{30.2, 0.1}).kind == Snap::Kind::Point);
  CHECK(snapAt(settings, V2{20.3, 0.1}).kind == Snap::Kind::Midpoint);
  CHECK(snapAt(settings, V2{0.3, 0.2}).kind == Snap::Kind::Origin);
  // A curve the tool leaves out: the axis under it.
  settings.skipCurves.insert(QStringLiteral("c2"));
  s = snapAt(settings, V2{15.0, 0.2});
  CHECK(s.kind == Snap::Kind::OnCurve && s.axis == QStringLiteral("x"));
  settings.skipCurves.clear();
  // With grid snapping, along the axis on the grid; off it, the grid.
  settings.grid = true;
  settings.gridStep = 5.0;
  s = snapAt(settings, V2{-0.3, 41.7});
  CHECK(s.kind == Snap::Kind::OnCurve && s.axis == QStringLiteral("y") && sameAt(s.at, V2{0.0, 40.0}));
  s = snapAt(settings, V2{-61.4, -0.2});
  CHECK(s.axis == QStringLiteral("x") && sameAt(s.at, V2{-60.0, 0.0}) && sameAt(s.unrounded, V2{-61.4, 0.0}));
  CHECK(!std::signbit(s.at.y));
  s = snapAt(settings, V2{-61.4, 3.0});
  CHECK(s.kind == Snap::Kind::Grid && sameAt(s.at, V2{-60.0, 5.0}));
  settings.grid = false;

  // The axes a placed point lies on.
  CHECK(axesAt(model, snapAt(settings, V2{-140.0, 0.3})) == QStringLiteral("x"));
  CHECK(axesAt(model, snapAt(settings, V2{0.3, 0.2})) == QStringLiteral("xy"));
  CHECK(axesAt(model, snapAt(settings, V2{15.0, 0.0})).isEmpty());
  CHECK(axesAt(model, snapAt(settings, V2{20.0, 30.2})).isEmpty());

  // A circle's centre snapped onto the y axis, which the sketch lacks: the
  // step makes the axis's line (the stand-in for SketchOp::axisInput gives
  // c5) and holds the centre p7 on it by a coincident.
  const Snap centre = snapAt(settings, V2{0.3, 12.0});
  CHECK(centre.kind == Snap::Kind::OnCurve && centre.axis == QStringLiteral("y"));
  CHECK(sameAt(centre.at, V2{0.0, 12.0}));
  QStringList asked;
  const auto makeAxis = [&asked](const QString& pick) {
    asked << pick;
    return isAxisPick(pick) ? QStringLiteral("c5") : pick;
  };
  auto hold = axisHold(QStringLiteral("p7"), centre, makeAxis);
  CHECK(asked == (QStringList() << QStringLiteral("y_axis")));
  CHECK(hold.has_value());
  if (hold) {
    CHECK(hold->value(QStringLiteral("type")).toString() == QStringLiteral("coincident"));
    CHECK(hold->value(QStringLiteral("point")).toString() == QStringLiteral("p7"));
    CHECK(hold->value(QStringLiteral("entity")).toString() == QStringLiteral("c5"));
  }
  // Snaps elsewhere, and no point to hold: no axis asked for.
  asked.clear();
  CHECK(!axisHold(QStringLiteral("p7"), snapAt(settings, V2{15.0, 0.0}), makeAxis).has_value());
  CHECK(!axisHold(QStringLiteral("p7"), snapAt(settings, V2{30.2, 0.1}), makeAxis).has_value());
  CHECK(!axisHold(QString(), centre, makeAxis).has_value());
  CHECK(asked.isEmpty());
  // The axis refused: nothing to hold the point with.
  CHECK(!axisHold(QStringLiteral("p7"), centre, [](const QString&) { return QString(); }).has_value());

  // The model made the y axis's line c5 from the origin point p6 and held
  // p7 on it; a fixed far end p8. The snap takes the line, which the step
  // uses as it is.
  PointData origin;
  origin.id = QStringLiteral("p6");
  origin.fixed = true;
  model.points.push_back(origin);
  PointData far;
  far.id = QStringLiteral("p8");
  far.at = V2{0.0, kAxisLineLength};
  far.fixed = true;
  far.axis = QStringLiteral("y");
  model.points.push_back(far);
  PointData held;
  held.id = QStringLiteral("p7");
  held.at = V2{0.0, 12.0};
  model.points.push_back(held);
  CurveData yLine;
  yLine.id = QStringLiteral("c5");
  yLine.type = QStringLiteral("line");
  yLine.curve = Curve2::line(V2{}, far.at);
  yLine.start = QStringLiteral("p6");
  yLine.end = QStringLiteral("p8");
  yLine.points << yLine.start << yLine.end;
  yLine.construction = true;
  yLine.fixed = true;
  yLine.axis = QStringLiteral("y");
  model.curves.push_back(yLine);
  ConstraintData on;
  on.id = QStringLiteral("k9");
  on.type = QStringLiteral("coincident");
  on.refs << QStringLiteral("p7") << QStringLiteral("c5");
  model.constraints.push_back(on);
  // Beyond the line's far end, and below the origin: the axis all along.
  s = snapAt(settings, V2{0.4, 160.0});
  CHECK(s.kind == Snap::Kind::OnCurve && s.axis == QStringLiteral("y") && s.curve == QStringLiteral("c5"));
  s = snapAt(settings, V2{0.4, -30.0});
  CHECK(s.curve == QStringLiteral("c5") && sameAt(s.at, V2{0.0, -30.0}));
  // The line's far end is no point to snap to.
  CHECK(snapAt(settings, V2{0.2, kAxisLineLength}).kind == Snap::Kind::OnCurve);
  asked.clear();
  hold = axisHold(QStringLiteral("p9"), s, makeAxis);
  CHECK(asked == (QStringList() << QStringLiteral("c5")));
  CHECK(hold.has_value() && hold->value(QStringLiteral("entity")).toString() == QStringLiteral("c5"));
  // The held point and the origin point lie on the axes; an inactive
  // coincident holds nothing.
  CHECK(model.pointAxes(QStringLiteral("p7")) == QStringLiteral("y"));
  CHECK(model.pointAxes(QStringLiteral("p6")) == QStringLiteral("xy"));
  CHECK(model.pointAxes(QStringLiteral("p1")).isEmpty());
  CHECK(axesAt(model, snapAt(settings, V2{0.1, 12.1})) == QStringLiteral("y"));
  model.constraints.back().active = false;
  CHECK(model.pointAxes(QStringLiteral("p7")).isEmpty());
}

// A point, a circle, a line and an arc of a test sketch.
void addPoint(SketchModel& model, const char* id, const V2& at) {
  PointData p;
  p.id = QLatin1String(id);
  p.at = at;
  model.points.push_back(p);
}

void addCurve(SketchModel& model, const char* id, const char* type, const Curve2& curve, const char* start,
              const char* end, const char* center) {
  CurveData c;
  c.id = QLatin1String(id);
  c.type = QLatin1String(type);
  c.curve = curve;
  c.start = QLatin1String(start);
  c.end = QLatin1String(end);
  c.center = QLatin1String(center);
  const QStringList points{c.start, c.end, c.center};
  for (const QString& point : points) {
    if (!point.isEmpty()) {
      c.points << point;
    }
  }
  model.curves.push_back(c);
}

bool isConstraint(const QJsonObject& c, const char* type, const char* first, const char* second) {
  const bool coincident = c.value(QStringLiteral("type")).toString() == QStringLiteral("coincident");
  const QString a = c.value(coincident ? QStringLiteral("point") : QStringLiteral("a")).toString();
  const QString b = c.value(coincident ? QStringLiteral("entity") : QStringLiteral("b")).toString();
  return c.value(QStringLiteral("type")).toString() == QLatin1String(type) && a == QLatin1String(first) &&
         b == QLatin1String(second);
}

void autoConstraintTests() {
  // A circle c2 of radius 10 about p1 at the origin.
  SketchModel model;
  addPoint(model, "p1", V2{});
  addCurve(model, "c2", "circle", Curve2::circle(V2{}, 10.0), "", "", "p1");
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;

  // Its top quadrant, 3 pixels off: on the circle and plumb with its
  // centre.
  const Snap top = snapAt(settings, V2{0.3, 10.0});
  CHECK(top.kind == Snap::Kind::Quadrant && top.curve == QStringLiteral("c2"));
  CHECK(sameAt(top.at, V2{0.0, 10.0}));
  auto hold = quadrantHold(model, QStringLiteral("p7"), top);
  CHECK(hold.size() == 2);
  if (hold.size() == 2) {
    CHECK(isConstraint(hold[0], "coincident", "p7", "c2"));
    CHECK(isConstraint(hold[1], "vertical_points", "p7", "p1"));
    CHECK(constraintText(hold[0]) == QStringLiteral("coincident p7 on c2"));
    CHECK(constraintText(hold[1]) == QStringLiteral("vertical_points p7 p1"));
  }
  // The left one: level with it.
  const Snap left = snapAt(settings, V2{-10.0, 0.3});
  CHECK(left.kind == Snap::Kind::Quadrant);
  hold = quadrantHold(model, QStringLiteral("p7"), left);
  CHECK(hold.size() == 2 && isConstraint(hold[1], "horizontal_points", "p7", "p1"));
  // On the circle elsewhere, or no point: no quadrant's hold.
  const Snap edge = snapAt(settings, polar(kPi / 4.0, 10.0));
  CHECK(edge.kind == Snap::Kind::OnCurve);
  CHECK(quadrantHold(model, QStringLiteral("p7"), edge).empty());
  CHECK(quadrantHold(model, QString(), top).empty());

  // Horizontal and vertical candidates: exactly level or plumb only.
  CHECK(axisAlignment(V2{-20.0, 10.0}, V2{0.0, 10.0}) == QStringLiteral("horizontal"));
  CHECK(axisAlignment(V2{5.0, -3.0}, V2{5.0, 30.0}) == QStringLiteral("vertical"));
  CHECK(axisAlignment(V2{0.0, 0.0}, V2{10.0, 0.01}).isEmpty());
  CHECK(axisAlignment(V2{1.0, 1.0}, V2{1.0, 1.0}).isEmpty());
  const QJsonObject level{{QStringLiteral("type"), QStringLiteral("horizontal")},
                          {QStringLiteral("line"), QStringLiteral("c5")}};
  CHECK(constraintText(level) == QStringLiteral("horizontal c5"));

  // The line tool's tangent inference: from (-20, 10) a line touches the
  // circle at its top; the cursor 0.3 mm away finds it within 0.6 mm, not
  // within 0.2 mm; from inside the circle nothing touches.
  auto touch = tangentTouch(model, V2{-20.0, 10.0}, V2{0.3, 10.0}, 0.6);
  CHECK(touch.has_value());
  if (touch) {
    CHECK(touch->kind == Snap::Kind::OnCurve && touch->curve == QStringLiteral("c2"));
    CHECK(sameAt(touch->at, V2{0.0, 10.0}));
  }
  CHECK(!tangentTouch(model, V2{-20.0, 10.0}, V2{0.3, 10.0}, 0.2).has_value());
  CHECK(!tangentTouch(model, V2{1.0, 1.0}, V2{0.3, 10.0}, 0.6).has_value());
  CHECK(!tangentTouch(model, V2{-20.0, 10.0}, V2{0.3, 10.0}, 0.6, {QStringLiteral("c2")}).has_value());
  // The other touching point, at (-8, -6): found where it is, the line to
  // it square to the radius there.
  const V2 from{-20.0, 10.0};
  const double spread = std::acos(10.0 / norm(from));
  const V2 low = polar(angleOf(from) + spread, 10.0);
  touch = tangentTouch(model, from, low + V2{0.1, 0.0}, 0.6);
  CHECK(touch.has_value() && sameAt(touch->at, low));
  if (touch) {
    CHECK(std::abs(dot(touch->at - from, touch->at)) <= 1e-9);
  }

  // Tangent candidates. A line c5 from (-20, 10) to the circle's top runs
  // along it there: tangent to c2. A line c6 from (-20, 5) to the top
  // does not.
  addPoint(model, "p3", V2{-20.0, 10.0});
  addPoint(model, "p4", V2{0.0, 10.0});
  addCurve(model, "c5", "line", Curve2::line(V2{-20.0, 10.0}, V2{0.0, 10.0}), "p3", "p4", "");
  auto candidates = tangentCandidates(model, QStringLiteral("c5"));
  CHECK(candidates.size() == 1);
  if (candidates.size() == 1) {
    CHECK(isConstraint(candidates[0], "tangent", "c2", "c5"));
    CHECK(constraintText(candidates[0]) == QStringLiteral("tangent c2 c5"));
  }
  addPoint(model, "p6", V2{-20.0, 5.0});
  addCurve(model, "c6", "line", Curve2::line(V2{-20.0, 5.0}, V2{0.0, 10.0}), "p6", "p4", "");
  CHECK(tangentCandidates(model, QStringLiteral("c6")).empty());
  // An arc c8 about (0, 20) from the circle's top a quarter round: its
  // start lies on the circle and on the line's end, running level like
  // both: tangent to each.
  addPoint(model, "p7", V2{0.0, 20.0});
  addPoint(model, "p9", V2{10.0, 20.0});
  addCurve(model, "c8", "arc", Curve2::arc(V2{0.0, 20.0}, 10.0, -kPi / 2.0, 0.0), "p4", "p9", "p7");
  candidates = tangentCandidates(model, QStringLiteral("c8"));
  CHECK(candidates.size() == 2);
  if (candidates.size() == 2) {
    CHECK(isConstraint(candidates[0], "tangent", "c2", "c8"));
    CHECK(isConstraint(candidates[1], "tangent", "c5", "c8"));
  }
  // A tangent the sketch has already is no candidate: the line c5 is
  // tangent to c2 already, and only the arc c8 starting at its end is left.
  ConstraintData tangent;
  tangent.id = QStringLiteral("k10");
  tangent.type = QStringLiteral("tangent");
  tangent.refs << QStringLiteral("c2") << QStringLiteral("c5");
  model.constraints.push_back(tangent);
  candidates = tangentCandidates(model, QStringLiteral("c5"));
  CHECK(candidates.size() == 1 && isConstraint(candidates[0], "tangent", "c8", "c5"));
  // Nor is a curve that is neither a line nor an arc.
  CHECK(tangentCandidates(model, QStringLiteral("c2")).empty());

  // A refused candidate is skipped with the model's reason: a redundant
  // one, one that would move the geometry; any other message as it is.
  CHECK(autoConstraintReason(QStringLiteral("Add Constraint to Sketch1: auto constraint k11: redundant")) ==
        QStringLiteral("redundant"));
  CHECK(autoConstraintReason(QStringLiteral("auto constraint k12: moves p4 by 1.000e-02 mm")) ==
        QStringLiteral("moves p4 by 1.000e-02 mm"));
  CHECK(autoConstraintReason(QStringLiteral("something else")) == QStringLiteral("something else"));
}

// The reported setup with each switch (mitcad#5755), below.
void reportedSetupTests();

// The extensions of acquired lines (mitcad#2035): a vertical line c1 from
// (0, 0) to (0, 20), a level line c4 from (30, 40) to (45, 40) (their
// extensions meet at (0, 40)), a circle c7 about (3, 50) of radius 5 that
// c1's extension crosses at (0, 46) and (0, 54), and a line c9 from
// (10, 0) to (10, 20) parallel to c1.
void extensionSnapTests() {
  SketchModel model;
  addPoint(model, "p2", V2{0.0, 0.0});
  addPoint(model, "p3", V2{0.0, 20.0});
  addCurve(model, "c1", "line", Curve2::line(V2{0.0, 0.0}, V2{0.0, 20.0}), "p2", "p3", "");
  addPoint(model, "p5", V2{30.0, 40.0});
  addPoint(model, "p6", V2{45.0, 40.0});
  addCurve(model, "c4", "line", Curve2::line(V2{30.0, 40.0}, V2{45.0, 40.0}), "p5", "p6", "");
  addPoint(model, "p8", V2{3.0, 50.0});
  addCurve(model, "c7", "circle", Curve2::circle(V2{3.0, 50.0}, 5.0), "", "", "p8");
  addPoint(model, "p10", V2{10.0, 0.0});
  addPoint(model, "p11", V2{10.0, 20.0});
  addCurve(model, "c9", "line", Curve2::line(V2{10.0, 0.0}, V2{10.0, 20.0}), "p10", "p11", "");
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;
  settings.extensions = true;

  // Not acquired: nothing 3 pixels off c1's extension above its end.
  CHECK(snapAt(settings, V2{0.3, 30.0}).kind == Snap::Kind::None);
  // Acquired: onto its extension above and below it, as an OnCurve onto c1.
  settings.acquired = QStringList{QStringLiteral("c1")};
  Snap s = snapAt(settings, V2{0.3, 30.0});
  CHECK(s.kind == Snap::Kind::OnCurve && s.curve == QStringLiteral("c1") && s.extended && !s.extended2);
  CHECK(s.axis.isEmpty() && s.onExtension() && s.alongCurve());
  CHECK(sameAt(s.at, V2{0.0, 30.0}));
  CHECK(s.describe() == QStringLiteral("on the extension of a line (c1)"));
  s = snapAt(settings, V2{-0.2, -12.0});
  CHECK(s.kind == Snap::Kind::OnCurve && s.extended && sameAt(s.at, V2{0.0, -12.0}));
  // The curves' tolerance (6 pixels): 5.5 pixels on, 6.5 off.
  CHECK(snapAt(settings, V2{0.55, 30.0}).extended);
  CHECK(snapAt(settings, V2{0.65, 30.0}).kind == Snap::Kind::None);
  // Along the line itself: its own OnCurve, not the extension.
  s = snapAt(settings, V2{0.3, 7.0});
  CHECK(s.kind == Snap::Kind::OnCurve && s.curve == QStringLiteral("c1") && !s.onExtension());
  // Its guide: from its nearer end, the top one.
  s = snapAt(settings, V2{0.3, 30.0});
  auto guides = extensionGuides(model, s);
  CHECK(guides.size() == 1);
  if (guides.size() == 1) {
    CHECK(sameAt(guides[0].first, V2{0.0, 20.0}) && sameAt(guides[0].second, V2{0.0, 30.0}));
  }
  CHECK(extensionGuides(model, snapAt(settings, V2{0.3, 7.0})).empty());

  // The switch off: an acquired line gives no extension, nor any crossing
  // of extensions.
  settings.extensions = false;
  CHECK(snapAt(settings, V2{0.3, 30.0}).kind == Snap::Kind::None);
  CHECK(snapAt(settings, V2{0.3, 46.3}).kind != Snap::Kind::Intersection);
  settings.acquired = QStringList{QStringLiteral("c1"), QStringLiteral("c4")};
  CHECK(snapAt(settings, V2{0.3, 40.2}).kind == Snap::Kind::None);
  settings.extensions = true;

  // Two acquired lines: where their extensions meet, beyond both.
  s = snapAt(settings, V2{0.3, 40.2});
  CHECK(s.kind == Snap::Kind::Intersection && s.extended && s.extended2);
  CHECK(s.curve == QStringLiteral("c1") && s.curve2 == QStringLiteral("c4"));
  CHECK(sameAt(s.at, V2{0.0, 40.0}));
  CHECK(s.describe() == QStringLiteral("where two line extensions meet (c1, c4)"));
  guides = extensionGuides(model, s);
  CHECK(guides.size() == 2);
  if (guides.size() == 2) {
    CHECK(sameAt(guides[0].first, V2{0.0, 20.0}) && sameAt(guides[1].first, V2{30.0, 40.0}));
    CHECK(sameAt(guides[0].second, V2{0.0, 40.0}) && sameAt(guides[1].second, V2{0.0, 40.0}));
  }
  // Not acquired, they meet nowhere to snap to.
  settings.acquired.clear();
  CHECK(snapAt(settings, V2{0.3, 40.2}).kind == Snap::Kind::None);

  // An acquired line's extension crossing the circle: an intersection with
  // it, the extended line first.
  settings.acquired = QStringList{QStringLiteral("c1")};
  s = snapAt(settings, V2{0.3, 46.3});
  CHECK(s.kind == Snap::Kind::Intersection && s.extended && !s.extended2);
  CHECK(s.curve == QStringLiteral("c1") && s.curve2 == QStringLiteral("c7"));
  CHECK(sameAt(s.at, V2{0.0, 46.0}));
  CHECK(s.describe() == QStringLiteral("where the extension of a line meets a curve (c1, c7)"));
  CHECK(extensionGuides(model, s).size() == 1);
  // Not acquired: on the circle only.
  settings.acquired.clear();
  s = snapAt(settings, V2{0.3, 46.3});
  CHECK(s.kind == Snap::Kind::OnCurve && s.curve == QStringLiteral("c7"));

  // Parallel acquired lines meet nowhere: each gives its extension only.
  CHECK(!lineMeet(model.curves[0].curve, model.curves[3].curve).has_value());
  settings.acquired = QStringList{QStringLiteral("c1"), QStringLiteral("c9")};
  for (const double y : {-30.0, 30.0, 300.0}) {
    CHECK(snapAt(settings, V2{0.3, y}).kind == Snap::Kind::OnCurve);
    CHECK(snapAt(settings, V2{10.3, y}).kind == Snap::Kind::OnCurve);
  }
  CHECK(snapAt(settings, V2{10.3, 30.0}).curve == QStringLiteral("c9"));

  // A sketch point on the extension wins, and so does one where two
  // extensions meet.
  addPoint(model, "p12", V2{0.0, 70.0});
  addPoint(model, "p13", V2{0.0, 40.0});
  settings.acquired = QStringList{QStringLiteral("c1")};
  s = snapAt(settings, V2{0.3, 70.2});
  CHECK(s.kind == Snap::Kind::Point && s.point == QStringLiteral("p12"));
  settings.acquired = QStringList{QStringLiteral("c1"), QStringLiteral("c4")};
  s = snapAt(settings, V2{0.3, 40.2});
  CHECK(s.kind == Snap::Kind::Point && s.point == QStringLiteral("p13"));
  // A curve the tool leaves out is no extension.
  settings.skipCurves.insert(QStringLiteral("c1"));
  CHECK(!snapAt(settings, V2{0.3, 30.0}).onExtension());

  // The reported setup with Line Extensions, Point Alignment or both
  // (mitcad#5755).
  reportedSetupTests();
}

// Lines, circles and ellipses of the model's curve JSON, for the section
// tests.
Curve2 readCurve(const QString& type, const QJsonObject& geometry) {
  const auto at = [&geometry](const char* key) {
    const QJsonArray xy = geometry.value(QLatin1String(key)).toArray();
    return V2{xy.at(0).toDouble(), xy.at(1).toDouble()};
  };
  const auto number = [&geometry](const char* key) { return geometry.value(QLatin1String(key)).toDouble(); };
  if (type == QStringLiteral("circle")) {
    return Curve2::circle(at("center"), number("radius"));
  }
  if (type == QStringLiteral("ellipse")) {
    Curve2 c;
    c.type = Curve2::Type::Ellipse;
    c.center = at("center");
    c.radius = number("major_radius");
    c.minor = number("minor_radius");
    c.rotation = number("rotation");
    return c;
  }
  return readLine(type, geometry);
}

QJsonObject circleItem(const char* source, const V2& center, double radius) {
  return {{QStringLiteral("source"), QLatin1String(source)},
          {QStringLiteral("body"), QStringLiteral("F2.b0")},
          {QStringLiteral("kind"), QStringLiteral("circle")},
          {QStringLiteral("geometry"), QJsonObject{{QStringLiteral("center"), QJsonArray{center.x, center.y}},
                                                   {QStringLiteral("radius"), radius}}}};
}

QJsonObject sectionOf(QJsonObject item) {
  item.insert(QStringLiteral("section"), true);
  return item;
}

// The centres of circular body edges and where the sketch plane cuts the
// bodies (mitcad#2324). A sketch on a plane parallel to a cylinder's cap,
// through the cylinder: no edge lies in the plane, the caps' circles (out
// of it) project onto the section's circle, and the centre is offered as
// BodyEdgeCenter; the section's circle as a curve (BodySection) and its
// centre (BodySectionCenter), which the cap's projected centre wins at the
// same place. A sketch on a plane through a cylinder at an angle: its
// section, an ellipse, as a curve to snap onto; a box cut by the plane: the
// section lines' ends (BodySectionVertex). Section items are read with
// their faces as sources, and only a section of the same face is their
// existing projection.
void sectionSnapTests() {
  // The cylinder of radius 10 round (40, 30): its caps 10 above and 20
  // below the sketch plane, as the query lists them out of the plane.
  QJsonArray capPath;
  for (int i = 0; i <= 4; ++i) {
    const double a = i * kPi / 2.0;
    capPath.append(QJsonArray{40.0 + 10.0 * std::cos(a), 30.0 + 10.0 * std::sin(a), 10.0});
  }
  QJsonObject cap = circleItem("E{cap}", V2{40.0, 30.0}, 10.0);
  cap.insert(QStringLiteral("in_plane"), false);
  cap.insert(QStringLiteral("path"), capPath);
  cap.insert(QStringLiteral("height"), 10.0);
  BodyGeometry body;
  body.load(QJsonArray{cap}, &readCurve);
  CHECK(body.items().size() == 1 && body.outOfPlaneCount() == 1 && body.edgeCount() == 0);
  CHECK(!body.items()[0].section);

  SketchModel model;
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;

  // Without body snaps (other tools): nothing.
  CHECK(snapAt(settings, V2{40.3, 30.0}).kind == Snap::Kind::None);
  settings.body = &body;
  // The cap's centre, 3 pixels away, projected onto the plane.
  Snap s = snapAt(settings, V2{40.3, 30.0});
  CHECK(s.kind == Snap::Kind::BodyEdgeCenter);
  CHECK(sameAt(s.at, V2{40.0, 30.0}));
  CHECK(s.bodyItem.source == QStringLiteral("E{cap}"));
  CHECK(s.onGeometry() && s.onBody() && !s.atPoint() && !s.alongCurve() && !s.onSection());
  CHECK(s.describe() == QStringLiteral("center of body edge E{cap}"));
  // The cap's circle itself, out of the plane, is not snapped to.
  CHECK(snapAt(settings, V2{50.2, 30.0}).kind == Snap::Kind::None);
  // A sketch point at the centre wins the tie.
  PointData own;
  own.id = QStringLiteral("p1");
  own.at = V2{40.0, 30.0};
  model.points.push_back(own);
  CHECK(snapAt(settings, V2{40.3, 30.0}).kind == Snap::Kind::Point);
  model.points.clear();

  // The section: the side face's circle where the plane cuts it.
  BodyGeometry section;
  section.load(QJsonArray{sectionOf(circleItem("F2:side(c1)", V2{40.0, 30.0}, 10.0))}, &readCurve);
  CHECK(section.items().size() == 1 && section.items()[0].section);
  CHECK(section.items()[0].describe() == QStringLiteral("the section of the body face F2:side(c1)"));
  settings.section = &section;
  // Onto the section's circle, 2 pixels off it.
  s = snapAt(settings, V2{50.2, 30.0});
  CHECK(s.kind == Snap::Kind::BodySection);
  CHECK(sameAt(s.at, V2{50.0, 30.0}));
  CHECK(s.bodyItem.source == QStringLiteral("F2:side(c1)") && s.bodyItem.section);
  CHECK(s.onBody() && s.onSection() && s.alongCurve() && !s.atPoint());
  CHECK(s.describe() == QStringLiteral("on the section of body face F2:side(c1)"));
  // At the centre the cap's projected centre wins over the section's.
  CHECK(snapAt(settings, V2{40.3, 30.0}).kind == Snap::Kind::BodyEdgeCenter);
  // Without the caps (a cylinder whose caps are not edges the query lists):
  // the section's centre.
  settings.body = nullptr;
  s = snapAt(settings, V2{40.3, 30.0});
  CHECK(s.kind == Snap::Kind::BodySectionCenter);
  CHECK(sameAt(s.at, V2{40.0, 30.0}));
  CHECK(s.onBody() && s.onSection() && !s.alongCurve());
  CHECK(s.describe() == QStringLiteral("center of the section of body face F2:side(c1)"));
  // A sketch circle on the section's place wins over it (away from the
  // circle's quadrants, which would win either way).
  CurveData drawn;
  drawn.id = QStringLiteral("c9");
  drawn.type = QStringLiteral("circle");
  drawn.curve = Curve2::circle(V2{40.0, 30.0}, 10.0);
  model.curves.push_back(drawn);
  const V2 offCircle = V2{40.0, 30.0} + V2{1.0, 1.0} * (10.2 / std::sqrt(2.0));
  s = snapAt(settings, offCircle);
  CHECK(s.kind == Snap::Kind::OnCurve && s.curve == QStringLiteral("c9"));
  model.curves.clear();
  s = snapAt(settings, offCircle);
  CHECK(s.kind == Snap::Kind::BodySection);
  settings.body = &body;

  // A plane through a cylinder at an angle: its section is an ellipse,
  // 20 by 10 round (100, 50) here; points on it are offered, no centre.
  Curve2 ellipse;
  ellipse.type = Curve2::Type::Ellipse;
  ellipse.center = V2{100.0, 50.0};
  ellipse.radius = 20.0;
  ellipse.minor = 10.0;
  BodyItem slanted;
  slanted.source = QStringLiteral("F7:side(c2)");
  slanted.body = QStringLiteral("F7.b0");
  slanted.type = QStringLiteral("ellipse");
  slanted.curve = ellipse;
  slanted.section = true;
  BodyGeometry angled;
  angled.set({slanted});
  settings.section = &angled;
  s = snapAt(settings, V2{120.3, 50.0});
  CHECK(s.kind == Snap::Kind::BodySection);
  CHECK(dist(s.at, V2{120.0, 50.0}) < 1e-6);
  CHECK(s.bodyItem.source == QStringLiteral("F7:side(c2)"));
  s = snapAt(settings, V2{100.0, 60.2});
  CHECK(s.kind == Snap::Kind::BodySection && std::abs(s.at.y - 60.0) < 1e-6);
  CHECK(snapAt(settings, V2{100.2, 50.0}).kind == Snap::Kind::None);

  // A box cut by the plane: the ends of its section's lines are points.
  BodyGeometry box;
  box.load(QJsonArray{sectionOf(line("F3:side(c1)", 0.0, 0.0, 60.0, 0.0)),
                      sectionOf(line("F3:side(c2)", 60.0, 0.0, 60.0, 40.0))},
           &readCurve);
  settings.section = &box;
  s = snapAt(settings, V2{59.7, 0.2});
  CHECK(s.kind == Snap::Kind::BodySectionVertex);
  CHECK(sameAt(s.at, V2{60.0, 0.0}));
  CHECK(s.describe().startsWith(QStringLiteral("end of the section of body face F3:side(c")));
  CHECK(snapAt(settings, V2{30.0, 0.3}).kind == Snap::Kind::BodySection);
  // A body vertex at the same place wins over the section's end.
  BodyGeometry corner;
  corner.load(QJsonArray{vertex("V{k}", 60.0, 0.0)}, &readCurve);
  settings.body = &corner;
  CHECK(snapAt(settings, V2{59.7, 0.2}).kind == Snap::Kind::BodyVertex);
  settings.body = nullptr;
  settings.section = nullptr;
  CHECK(snapAt(settings, V2{59.7, 0.2}).kind == Snap::Kind::None);

  // The existing projection of a section item: a section of the same face
  // whose curve is where it is, not the face's projected outline.
  SketchModel projected;
  CurveData circle;
  circle.id = QStringLiteral("c4");
  circle.type = QStringLiteral("circle");
  circle.curve = Curve2::circle(V2{40.0, 30.0}, 10.0);
  projected.curves.push_back(circle);
  ProjectionData outline;
  outline.source = QStringLiteral("F2:side(c1)");
  outline.body = QStringLiteral("F2.b0");
  outline.entities << QStringLiteral("c4");
  projected.projections.push_back(outline);
  const BodyItem& cut = section.items()[0];
  CHECK(!existingProjection(projected, cut).has_value());
  projected.projections[0].section = true;
  const auto found = existingProjection(projected, cut);
  CHECK(found.has_value() && found->curve == QStringLiteral("c4"));
  // A cap edge is never matched by a section.
  CHECK(!existingProjection(projected, body.items()[0]).has_value());
}

// The places a tutorial's guide step names where a drawing tool's point
// snapped (mitcad#2440, snapPlaces): the origin with the axes it lies on,
// a point, a midpoint, along a curve, onto an axis, a centre, a body
// vertex, a line's extension, the grid, nothing.
void snapPlaceTests() {
  SketchModel model = axisSketch();
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;
  settings.axes = true;
  const auto places = [&model, &settings](const V2& at) { return snapPlaces(model, snapAt(settings, at)); };
  CHECK(places(V2{0.3, 0.2}) == (QStringList{QStringLiteral("origin"), QStringLiteral("x_axis"),
                                             QStringLiteral("y_axis"), QStringLiteral("point")}));
  CHECK(places(V2{30.2, 0.1}) == QStringList{QStringLiteral("point")});
  CHECK(places(V2{20.3, 0.1}) == QStringList{QStringLiteral("midpoint")});
  CHECK(places(V2{15.0, 0.0}) == QStringList{QStringLiteral("curve")});
  CHECK(places(V2{-140.0, 0.3}) == QStringList{QStringLiteral("x_axis")});
  CHECK(places(V2{-0.2, -25.0}) == QStringList{QStringLiteral("y_axis")});
  CHECK(places(V2{-40.0, 20.0}) == QStringList{QStringLiteral("free")});
  settings.grid = true;
  settings.gridStep = 5.0;
  CHECK(places(V2{-41.2, 21.4}) == QStringList{QStringLiteral("grid")});

  Snap center;
  center.kind = Snap::Kind::Center;
  center.point = QStringLiteral("p1");
  center.curve = QStringLiteral("c9");
  CHECK(snapPlaces(model, center) == (QStringList{QStringLiteral("center"), QStringLiteral("point")}));
  Snap vertex;
  vertex.kind = Snap::Kind::BodyVertex;
  CHECK(snapPlaces(model, vertex) == QStringList{QStringLiteral("body_vertex")});
  Snap extension;
  extension.kind = Snap::Kind::OnCurve;
  extension.curve = QStringLiteral("c2");
  extension.extended = true;
  CHECK(snapPlaces(model, extension) == QStringList{QStringLiteral("extension")});
  CHECK(snapPlaces(model, Snap()) == QStringList{QStringLiteral("free")});
}

// An end snapped onto a sketch line with the line tool's direction near
// (mitcad#2771, GitHub mitcad/Mitcad#846): the snap moves to where the
// level or plumb direction crosses the line, exactly on the direction, and
// only onto a line's segment, near the snapped place, ahead of the start;
// a parallel line, the axes, a line's extension, a circle and a point give
// none.
void alignedLineSnapTests() {
  SketchModel model = axisSketch();
  addPoint(model, "p20", V2{30.0, 10.0});
  addPoint(model, "p21", V2{30.0, 50.0});
  addCurve(model, "c22", "line", Curve2::line(V2{30.0, 10.0}, V2{30.0, 50.0}), "p20", "p21", "");
  addPoint(model, "p23", V2{40.0, 40.0});
  addPoint(model, "p24", V2{90.0, 40.0});
  addCurve(model, "c25", "line", Curve2::line(V2{40.0, 40.0}, V2{90.0, 40.0}), "p23", "p24", "");
  addPoint(model, "p26", V2{60.0, 80.0});
  addCurve(model, "c27", "circle", Curve2::circle(V2{60.0, 80.0}, 5.0), "", "", "p26");
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;
  settings.axes = true;

  // Level from (5, 22): the vertical c22 snapped 0.1 mm above the
  // crossing; the end goes to (30, 22), its y exactly the start's.
  const V2 start{5.0, 22.0};
  Snap onto = snapAt(settings, V2{30.05, 22.1});
  CHECK(onto.kind == Snap::Kind::OnCurve && onto.curve == QStringLiteral("c22"));
  CHECK(sameAt(onto.at, V2{30.0, 22.1}));
  auto moved = alignedLineSnap(model, onto, start, V2{30.0, 22.0}, 0.6);
  CHECK(moved.has_value());
  if (moved) {
    CHECK(moved->kind == Snap::Kind::OnCurve && moved->curve == QStringLiteral("c22"));
    CHECK(moved->at.y == start.y);
    CHECK(sameAt(moved->at, V2{30.0, 22.0}));
    CHECK(axisAlignment(start, moved->at) == QStringLiteral("horizontal"));
  }
  // Below the crossing alike; farther than the tolerance, none.
  onto = snapAt(settings, V2{29.9, 21.9});
  moved = alignedLineSnap(model, onto, start, V2{29.9, 22.0}, 0.6);
  CHECK(moved.has_value() && sameAt(moved->at, V2{30.0, 22.0}));
  CHECK(!alignedLineSnap(model, onto, start, V2{29.9, 22.0}, 0.05).has_value());

  // Plumb from (60, 15) onto the horizontal c25: (60, 40), its x exactly
  // the start's.
  const V2 below{60.0, 15.0};
  onto = snapAt(settings, V2{60.1, 40.05});
  CHECK(onto.kind == Snap::Kind::OnCurve && onto.curve == QStringLiteral("c25"));
  moved = alignedLineSnap(model, onto, below, V2{60.0, 40.0}, 0.6);
  CHECK(moved.has_value());
  if (moved) {
    CHECK(moved->at.x == below.x);
    CHECK(sameAt(moved->at, V2{60.0, 40.0}));
    CHECK(axisAlignment(below, moved->at) == QStringLiteral("vertical"));
  }

  // Off the segment: level from (5, 52) the direction crosses c22's line
  // above its end at (30, 50).
  Snap nearEnd;
  nearEnd.kind = Snap::Kind::OnCurve;
  nearEnd.curve = QStringLiteral("c22");
  nearEnd.at = V2{30.0, 50.0};
  CHECK(!alignedLineSnap(model, nearEnd, V2{5.0, 50.4}, V2{30.0, 50.4}, 0.6).has_value());
  // Parallel: a level direction along the horizontal c25 crosses nowhere.
  onto = snapAt(settings, V2{70.0, 40.05});
  CHECK(!alignedLineSnap(model, onto, V2{10.0, 40.0}, V2{70.0, 40.0}, 0.6).has_value());
  // Behind the start: a direction away from the line.
  onto = snapAt(settings, V2{30.05, 22.1});
  CHECK(!alignedLineSnap(model, onto, start, V2{-20.0, 22.0}, 0.6).has_value());

  // Other snaps: none.
  Snap axis = snapAt(settings, V2{-40.0, 0.2});
  CHECK(axis.kind == Snap::Kind::OnCurve && !axis.axis.isEmpty());
  CHECK(!alignedLineSnap(model, axis, V2{-40.0, -20.0}, V2{-40.0, 0.0}, 0.6).has_value());
  Snap extension = snapAt(settings, V2{30.05, 22.1});
  extension.extended = true;
  CHECK(!alignedLineSnap(model, extension, start, V2{30.0, 22.0}, 0.6).has_value());
  // On the circle away from its quadrants.
  Snap circle = snapAt(settings, V2{60.0, 80.0} + polar(-kPi / 3.0, 5.05));
  CHECK(circle.kind == Snap::Kind::OnCurve && circle.curve == QStringLiteral("c27"));
  CHECK(!alignedLineSnap(model, circle, V2{62.5, 60.0}, V2{62.5, 75.67}, 0.6).has_value());
  Snap point = snapAt(settings, V2{30.1, 10.1});
  CHECK(point.kind == Snap::Kind::Point);
  CHECK(!alignedLineSnap(model, point, V2{5.0, 10.0}, V2{30.0, 10.0}, 0.6).has_value());
}

} // namespace

// A projected point (mitcad#3182, GitHub mitcad/Mitcad#1103): the snap
// onto it says so, so a curve drawn from it gets a point of its own held
// by a Coincident instead of sharing it; the sketch's own points are
// shared as before. p1 a projected point (reference), p2 one a linked
// projection lists without the flag, p3 an ordinary point, p4 the centre
// of a projected circle.
void projectedPointSnapTests() {
  SketchModel model;
  addPoint(model, "p1", V2{20.0, 0.0});
  model.points.back().reference = true;
  model.points.back().fixed = true;
  addPoint(model, "p2", V2{40.0, 0.0});
  addPoint(model, "p3", V2{0.0, 30.0});
  addPoint(model, "p4", V2{60.0, 60.0});
  addCurve(model, "c5", "circle", Curve2::circle(V2{60.0, 60.0}, 5.0), "", "", "p4");
  model.curves.back().reference = true;
  model.points.back().reference = true;
  ProjectionData unflagged;
  unflagged.source = QStringLiteral("E{F1:import(5)|F1:import(7)}");
  unflagged.entities = {QStringLiteral("p2")};
  model.projections.push_back(unflagged);
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;

  Snap s = snapAt(settings, V2{20.1, 0.1});
  CHECK(s.kind == Snap::Kind::Point && s.point == QStringLiteral("p1"));
  CHECK(s.projected && s.atPoint() && !s.sharesPoint());
  s = snapAt(settings, V2{40.1, 0.1});
  CHECK(s.kind == Snap::Kind::Point && s.point == QStringLiteral("p2"));
  CHECK(s.projected && !s.sharesPoint());
  s = snapAt(settings, V2{0.1, 30.1});
  CHECK(s.kind == Snap::Kind::Point && s.point == QStringLiteral("p3"));
  CHECK(!s.projected && s.sharesPoint());
  s = snapAt(settings, V2{60.1, 60.1});
  CHECK(s.kind == Snap::Kind::Center && s.point == QStringLiteral("p4"));
  CHECK(s.projected && !s.sharesPoint());
}

// Level and plumb with acquired points (mitcad#4282): free points p1 at
// (10, 10) and p2 at (40, 30); a vertical line c3 from (60, 0) to (60, 50)
// that p1's level guide crosses at (60, 10); a level line c8 from (0, 40)
// to (20, 40) whose middle p1's plumb guide passes; a point p9 at (10, 70)
// on p1's plumb guide; a level line c10 from (70, 30) to (90, 30) along
// p2's level guide; a point p13 at (90, 90).
namespace {

// The midpoints of lines and arcs as acquired points (mitcad#5755, GitHub
// mitcad/Mitcad#1808), on the reported setup: a sloping line c1 from (10,
// 10) to (30, 20), its midpoint at (20, 15), and a sketch point p4 at (50,
// 40); with an arc c5 (centre p8 at (80, 0), radius 10, its midpoint at
// (80, 10)), a plumb line c9 from (60, 0) to (60, 40) and a circle c12
// about (25, 100) of radius 5, halfway along it at (20, 100).
SketchModel midpointAlignmentModel() {
  SketchModel model;
  addPoint(model, "p2", V2{10.0, 10.0});
  addPoint(model, "p3", V2{30.0, 20.0});
  addCurve(model, "c1", "line", Curve2::line(V2{10.0, 10.0}, V2{30.0, 20.0}), "p2", "p3", "");
  addPoint(model, "p4", V2{50.0, 40.0});
  addPoint(model, "p6", V2{90.0, 0.0});
  addPoint(model, "p7", V2{70.0, 0.0});
  addPoint(model, "p8", V2{80.0, 0.0});
  addCurve(model, "c5", "arc", Curve2::arc(V2{80.0, 0.0}, 10.0, 0.0, kPi), "p6", "p7", "p8");
  addPoint(model, "p10", V2{60.0, 0.0});
  addPoint(model, "p11", V2{60.0, 40.0});
  addCurve(model, "c9", "line", Curve2::line(V2{60.0, 0.0}, V2{60.0, 40.0}), "p10", "p11", "");
  addCurve(model, "c12", "circle", Curve2::circle(V2{25.0, 100.0}, 5.0), "", "", "");
  return model;
}

void midpointAlignmentTests() {
  const SketchModel model = midpointAlignmentModel();
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;
  settings.alignment = true;
  const QString mid1 = QStringLiteral("c1:mid");
  const QString mid5 = QStringLiteral("c5:mid");

  // The line's midpoint acquired: onto its plumb guide and its level one,
  // as for a point; the guide runs from the midpoint.
  settings.alignPoints = QStringList{mid1};
  Snap s = snapAt(settings, V2{20.3, 30.0});
  CHECK(s.kind == Snap::Kind::Aligned && s.plumb == mid1 && s.level.isEmpty());
  CHECK(sameAt(s.at, V2{20.0, 30.0}));
  CHECK(s.describe() == QStringLiteral("plumb with c1:mid"));
  CHECK(snapPlaces(model, s) == QStringList{QStringLiteral("alignment")});
  auto guides = alignmentGuides(model, s);
  CHECK(guides.size() == 1);
  if (guides.size() == 1) {
    CHECK(sameAt(guides[0].first, V2{20.0, 15.0}) && sameAt(guides[0].second, V2{20.0, 30.0}));
  }
  s = snapAt(settings, V2{40.0, 15.3});
  CHECK(s.kind == Snap::Kind::Aligned && s.level == mid1 && sameAt(s.at, V2{40.0, 15.0}));
  // At the midpoint itself the direct midpoint snap stays.
  s = snapAt(settings, V2{20.2, 15.2});
  CHECK(s.kind == Snap::Kind::Midpoint && s.curve == QStringLiteral("c1") && !s.aligned());

  // The reported corner: plumb with the midpoint, level with p4, where the
  // two guides cross at (20, 40).
  settings.alignPoints = QStringList{mid1, QStringLiteral("p4")};
  s = snapAt(settings, V2{20.3, 39.7});
  CHECK(s.kind == Snap::Kind::Aligned && s.plumb == mid1 && s.level == QStringLiteral("p4"));
  CHECK(s.at.x == 20.0 && s.at.y == 40.0);
  CHECK(s.describe() == QStringLiteral("level with p4 and plumb with c1:mid"));
  guides = alignmentGuides(model, s);
  CHECK(guides.size() == 2);
  if (guides.size() == 2) {
    CHECK(sameAt(guides[0].first, V2{50.0, 40.0}) && sameAt(guides[1].first, V2{20.0, 15.0}));
  }

  // The arc's midpoint, halfway along it.
  settings.alignPoints = QStringList{mid5};
  s = snapAt(settings, V2{80.3, 30.0});
  CHECK(s.kind == Snap::Kind::Aligned && s.plumb == mid5 && sameAt(s.at, V2{80.0, 30.0}));
  guides = alignmentGuides(model, s);
  CHECK(guides.size() == 1 && sameAt(guides[0].first, V2{80.0, 10.0}));
  // Two midpoints: the line's level guide across the arc's plumb one, and
  // the arc's level guide across the line's plumb one.
  settings.alignPoints = QStringList{mid1, mid5};
  s = snapAt(settings, V2{80.3, 15.3});
  CHECK(s.kind == Snap::Kind::Aligned && s.level == mid1 && s.plumb == mid5 && sameAt(s.at, V2{80.0, 15.0}));
  s = snapAt(settings, V2{20.3, 10.3});
  CHECK(s.kind == Snap::Kind::Aligned && s.level == mid5 && s.plumb == mid1 && sameAt(s.at, V2{20.0, 10.0}));
  // An end point and a centre point as before.
  settings.alignPoints = QStringList{QStringLiteral("p3")};
  s = snapAt(settings, V2{30.3, 45.0});
  CHECK(s.kind == Snap::Kind::Aligned && s.plumb == QStringLiteral("p3") && sameAt(s.at, V2{30.0, 45.0}));
  settings.alignPoints = QStringList{QStringLiteral("p8")};
  s = snapAt(settings, V2{79.7, -20.0});
  CHECK(s.kind == Snap::Kind::Aligned && s.plumb == QStringLiteral("p8") && sameAt(s.at, V2{80.0, -20.0}));

  // The midpoint's level guide across the plumb line c9: on c9, level with
  // the midpoint, exactly so.
  settings.alignPoints = QStringList{mid1};
  s = snapAt(settings, V2{60.3, 15.3});
  CHECK(s.kind == Snap::Kind::OnCurve && s.curve == QStringLiteral("c9") && s.level == mid1);
  CHECK(s.at.y == 15.0 && sameAt(s.at, V2{60.0, 15.0}));
  CHECK(snapPlaces(model, s) == (QStringList{QStringLiteral("curve"), QStringLiteral("alignment")}));

  // A midpoint of the curve the tool leaves out (its own) gives none.
  settings.skipCurves.insert(QStringLiteral("c1"));
  CHECK(snapAt(settings, V2{20.3, 30.0}).kind == Snap::Kind::None);
  settings.skipCurves.clear();
  // The switch off: none.
  settings.alignment = false;
  CHECK(snapAt(settings, V2{20.3, 30.0}).kind == Snap::Kind::None);
  settings.alignment = true;
  // A deleted source: no guide, and no stale one drawn.
  SketchModel without = model;
  without.curves.erase(std::remove_if(without.curves.begin(), without.curves.end(),
                                      [](const CurveData& c) { return c.id == QStringLiteral("c1"); }),
                       without.curves.end());
  settings.model = &without;
  CHECK(snapAt(settings, V2{20.3, 30.0}).kind == Snap::Kind::None);
  Snap stale;
  stale.kind = Snap::Kind::Aligned;
  stale.at = V2{20.0, 30.0};
  stale.plumb = mid1;
  CHECK(alignmentGuides(without, stale).empty());
  settings.model = &model;
  // A midpoint id of a curve the sketch never had, or of a curve without
  // one (a circle has no midpoint), gives none.
  settings.alignPoints = QStringList{QStringLiteral("c99:mid")};
  CHECK(snapAt(settings, V2{20.3, 30.0}).kind == Snap::Kind::None);
  settings.alignPoints = QStringList{QStringLiteral("c12:mid")};
  CHECK(snapAt(settings, V2{20.3, 30.0}).kind == Snap::Kind::None);

  // The tolerances in pixels at three zoom levels: 6 pixels onto a guide,
  // 8 to a crossing of two (else the guide the cursor is on alone).
  for (const double k : {2.0, 10.0, 40.0}) { // pixels per millimetre
    settings.toScreen = [k](const V2& p) { return QPointF(p.x * k, -p.y * k); };
    const auto at = [&settings](const V2& p) { return snap(settings, p, settings.toScreen(p)); };
    settings.alignPoints = QStringList{mid1};
    s = at(V2{20.0 + 5.8 / k, 30.0});
    CHECK(s.kind == Snap::Kind::Aligned && s.plumb == mid1);
    CHECK(at(V2{20.0 + 6.2 / k, 30.0}).kind == Snap::Kind::None);
    settings.alignPoints = QStringList{mid1, QStringLiteral("p4")};
    s = at(V2{20.0 + 7.8 / k, 40.0});
    CHECK(s.kind == Snap::Kind::Aligned && s.plumb == mid1 && s.level == QStringLiteral("p4"));
    CHECK(sameAt(s.at, V2{20.0, 40.0}));
    s = at(V2{20.0 + 8.2 / k, 40.0});
    CHECK(s.kind == Snap::Kind::Aligned && s.level == QStringLiteral("p4") && s.plumb.isEmpty());
  }
}

// The reported setup (the sloping line c1 from (10, 10) to (30, 20), the
// point p4 at (50, 40)) with Line Extensions only, Point Alignment only and
// both, the line acquired for its extension and its midpoint and p4 for
// their guides: the sloping extension beyond the end (30, 20) is Line
// extensions' alone, the guides plumb with the midpoint and level with p4
// Point Alignment's alone, and with both each place gets its own.
void reportedSetupTests() {
  const SketchModel model = midpointAlignmentModel();
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;
  settings.acquired = QStringList{QStringLiteral("c1")};
  settings.alignPoints = QStringList{QStringLiteral("c1:mid"), QStringLiteral("p4")};
  // Beyond the end along the slope (2.7 pixels off it), and above the
  // midpoint where the two guides cross.
  const V2 beyond{40.0, 25.3};
  const V2 corner{20.3, 39.7};
  const auto onSlope = [](const V2& p) { return std::abs(p.y - (0.5 * p.x + 5.0)) <= 1e-9; };

  // Line Extensions only.
  settings.extensions = true;
  settings.alignment = false;
  Snap s = snapAt(settings, beyond);
  CHECK(s.kind == Snap::Kind::OnCurve && s.curve == QStringLiteral("c1") && s.extended && !s.aligned());
  CHECK(onSlope(s.at) && s.at.x > 30.0);
  auto guides = extensionGuides(model, s);
  CHECK(guides.size() == 1 && sameAt(guides[0].first, V2{30.0, 20.0}));
  CHECK(snapAt(settings, corner).kind == Snap::Kind::None);

  // Point Alignment only.
  settings.extensions = false;
  settings.alignment = true;
  CHECK(snapAt(settings, beyond).kind == Snap::Kind::None);
  s = snapAt(settings, corner);
  CHECK(s.kind == Snap::Kind::Aligned && s.plumb == QStringLiteral("c1:mid") && s.level == QStringLiteral("p4"));
  CHECK(sameAt(s.at, V2{20.0, 40.0}) && !s.onExtension());

  // Both: each place its own target; the midpoint and the line itself as
  // before.
  settings.extensions = true;
  s = snapAt(settings, beyond);
  CHECK(s.kind == Snap::Kind::OnCurve && s.extended && !s.aligned());
  s = snapAt(settings, corner);
  CHECK(s.kind == Snap::Kind::Aligned && s.plumb == QStringLiteral("c1:mid") && s.level == QStringLiteral("p4"));
  s = snapAt(settings, V2{20.2, 15.2});
  CHECK(s.kind == Snap::Kind::Midpoint && s.curve == QStringLiteral("c1"));
  s = snapAt(settings, V2{15.0, 12.7});
  CHECK(s.kind == Snap::Kind::OnCurve && s.curve == QStringLiteral("c1") && !s.extended && !s.aligned());
}

} // namespace

void alignmentSnapTests() {
  SketchModel model;
  addPoint(model, "p1", V2{10.0, 10.0});
  addPoint(model, "p2", V2{40.0, 30.0});
  addPoint(model, "p4", V2{60.0, 0.0});
  addPoint(model, "p5", V2{60.0, 50.0});
  addCurve(model, "c3", "line", Curve2::line(V2{60.0, 0.0}, V2{60.0, 50.0}), "p4", "p5", "");
  addPoint(model, "p6", V2{0.0, 40.0});
  addPoint(model, "p7", V2{20.0, 40.0});
  addCurve(model, "c8", "line", Curve2::line(V2{0.0, 40.0}, V2{20.0, 40.0}), "p6", "p7", "");
  addPoint(model, "p9", V2{10.0, 70.0});
  addPoint(model, "p11", V2{70.0, 30.0});
  addPoint(model, "p12", V2{90.0, 30.0});
  addCurve(model, "c10", "line", Curve2::line(V2{70.0, 30.0}, V2{90.0, 30.0}), "p11", "p12", "");
  addPoint(model, "p13", V2{90.0, 90.0});
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;
  settings.alignment = true;

  // Nothing acquired: no guide 3 pixels off p1's plumb line.
  CHECK(snapAt(settings, V2{10.3, 25.0}).kind == Snap::Kind::None);
  // p1 acquired: onto its plumb guide, and onto its level one.
  settings.alignPoints = QStringList{QStringLiteral("p1")};
  Snap s = snapAt(settings, V2{10.3, 25.0});
  CHECK(s.kind == Snap::Kind::Aligned && s.plumb == QStringLiteral("p1") && s.level.isEmpty());
  CHECK(s.aligned() && s.onGeometry() && !s.alongCurve() && !s.onExtension());
  CHECK(sameAt(s.at, V2{10.0, 25.0}));
  CHECK(s.describe() == QStringLiteral("plumb with p1"));
  CHECK(snapPlaces(model, s) == QStringList{QStringLiteral("alignment")});
  auto guides = alignmentGuides(model, s);
  CHECK(guides.size() == 1);
  if (guides.size() == 1) {
    CHECK(sameAt(guides[0].first, V2{10.0, 10.0}) && sameAt(guides[0].second, V2{10.0, 25.0}));
  }
  CHECK(extensionGuides(model, s).empty());
  s = snapAt(settings, V2{25.0, 9.6});
  CHECK(s.kind == Snap::Kind::Aligned && s.level == QStringLiteral("p1") && s.plumb.isEmpty());
  CHECK(sameAt(s.at, V2{25.0, 10.0}));
  CHECK(s.describe() == QStringLiteral("level with p1"));
  // The curves' tolerance (6 pixels): 5.5 pixels on, 6.5 off.
  CHECK(snapAt(settings, V2{10.55, 25.0}).plumb == QStringLiteral("p1"));
  CHECK(snapAt(settings, V2{10.65, 25.0}).kind == Snap::Kind::None);
  // Along the guide the point keeps to the grid while it is on.
  settings.grid = true;
  settings.gridStep = 5.0;
  s = snapAt(settings, V2{10.3, 23.1});
  CHECK(s.kind == Snap::Kind::Aligned && sameAt(s.at, V2{10.0, 25.0}));
  settings.grid = false;

  // The switch off: an acquired point gives no guide.
  settings.alignment = false;
  CHECK(snapAt(settings, V2{10.3, 25.0}).kind == Snap::Kind::None);
  CHECK(snapAt(settings, V2{25.0, 9.6}).kind == Snap::Kind::None);
  settings.alignment = true;
  // A point the tool leaves out (its own) gives none either.
  settings.skipPoints.insert(QStringLiteral("p1"));
  CHECK(snapAt(settings, V2{10.3, 25.0}).kind == Snap::Kind::None);
  settings.skipPoints.clear();

  // A line's direction near a guide (mitcad#7599): the end goes to where
  // they cross, exactly on both, the guide's point kept. Level from
  // (-20, 25.13) onto p1's plumb guide, the pointer 1 pixel below it, and
  // plumb from (25.07, 40) onto its level one.
  const V2 west{-20.0, 25.13};
  s = snapAt(settings, V2{10.3, 25.03});
  auto met = alignedGuideSnap(s, west, V2{10.0, west.y}, 0.6);
  CHECK(met && met->at.x == 10.0 && met->at.y == west.y);
  CHECK(met && met->kind == Snap::Kind::Aligned && met->plumb == QStringLiteral("p1") && met->level.isEmpty());
  // Exactly level already: where it snapped.
  met = alignedGuideSnap(s, V2{-20.0, s.at.y}, s.at, 0.6);
  CHECK(met && sameAt(met->at, s.at));
  // Farther than the tolerance, and away from the guide: none.
  CHECK(!alignedGuideSnap(s, west, V2{10.0, west.y}, 0.05));
  CHECK(!alignedGuideSnap(s, west, V2{-50.0, west.y}, 0.6));
  const V2 north{25.07, 40.0};
  s = snapAt(settings, V2{25.17, 9.6});
  met = alignedGuideSnap(s, north, V2{north.x, 10.0}, 0.6);
  CHECK(met && met->at.x == north.x && met->at.y == 10.0 && met->level == QStringLiteral("p1"));
  met = alignedGuideSnap(s, V2{s.at.x, 40.0}, s.at, 0.6);
  CHECK(met && sameAt(met->at, s.at));
  // Along the guide they cross nowhere; a sloping direction (parallel or
  // perpendicular to another line) crosses it off the snapped place.
  CHECK(!alignedGuideSnap(s, V2{5.0, 10.1}, V2{25.0, 10.1}, 0.6));
  met = alignedGuideSnap(s, V2{5.17, 30.1}, V2{25.17, 10.1}, 0.6);
  CHECK(met && met->at.y == 10.0 && sameAt(met->at, V2{25.27, 10.0}));

  // Two acquired points: where p1's level guide crosses p2's plumb one,
  // and p2's level guide p1's plumb one; both guides drawn.
  settings.alignPoints = QStringList{QStringLiteral("p1"), QStringLiteral("p2")};
  s = snapAt(settings, V2{40.3, 10.3});
  CHECK(s.kind == Snap::Kind::Aligned && s.level == QStringLiteral("p1") && s.plumb == QStringLiteral("p2"));
  CHECK(sameAt(s.at, V2{40.0, 10.0}));
  CHECK(s.describe() == QStringLiteral("level with p1 and plumb with p2"));
  guides = alignmentGuides(model, s);
  CHECK(guides.size() == 2);
  if (guides.size() == 2) {
    CHECK(sameAt(guides[0].first, V2{10.0, 10.0}) && sameAt(guides[1].first, V2{40.0, 30.0}));
    CHECK(sameAt(guides[0].second, V2{40.0, 10.0}) && sameAt(guides[1].second, V2{40.0, 10.0}));
  }
  // No line tool's direction moves the end off either (mitcad#7599).
  CHECK(!alignedGuideSnap(s, V2{0.0, 10.1}, V2{40.0, 10.1}, 1.0));
  s = snapAt(settings, V2{10.3, 30.2});
  CHECK(s.kind == Snap::Kind::Aligned && s.level == QStringLiteral("p2") && s.plumb == QStringLiteral("p1"));
  CHECK(sameAt(s.at, V2{10.0, 30.0}));
  // Only p1 acquired: no crossing there, only p1's plumb guide.
  settings.alignPoints = QStringList{QStringLiteral("p1")};
  s = snapAt(settings, V2{40.3, 10.3});
  CHECK(s.kind == Snap::Kind::Aligned && s.level == QStringLiteral("p1") && s.plumb.isEmpty());

  // A guide across a curve near the cursor: on c3, level with p1, exactly.
  s = snapAt(settings, V2{60.3, 10.3});
  CHECK(s.kind == Snap::Kind::OnCurve && s.curve == QStringLiteral("c3") && s.level == QStringLiteral("p1"));
  CHECK(s.at.y == 10.0 && sameAt(s.at, V2{60.0, 10.0}));
  CHECK(s.describe() == QStringLiteral("on c3, level with p1"));
  CHECK(snapPlaces(model, s) == (QStringList{QStringLiteral("curve"), QStringLiteral("alignment")}));
  CHECK(alignmentGuides(model, s).size() == 1);
  // No line tool's direction moves it off the guide (mitcad#2771).
  CHECK(!alignedLineSnap(model, s, V2{50.0, 10.0}, V2{55.0, 10.0}, 1.0).has_value());
  CHECK(!alignedGuideSnap(s, V2{50.0, 10.1}, V2{60.0, 10.1}, 1.0));

  // The sketch's own snaps win: c8's middle on p1's plumb guide, the point
  // p9 on it, the line c10 along p2's level guide.
  s = snapAt(settings, V2{10.2, 40.2});
  CHECK(s.kind == Snap::Kind::Midpoint && s.curve == QStringLiteral("c8") && !s.aligned());
  s = snapAt(settings, V2{10.3, 70.2});
  CHECK(s.kind == Snap::Kind::Point && s.point == QStringLiteral("p9") && !s.aligned());
  settings.alignPoints = QStringList{QStringLiteral("p2")};
  s = snapAt(settings, V2{75.0, 30.3});
  CHECK(s.kind == Snap::Kind::OnCurve && s.curve == QStringLiteral("c10") && !s.aligned());
  // At the acquired point itself, the point.
  s = snapAt(settings, V2{40.2, 30.2});
  CHECK(s.kind == Snap::Kind::Point && s.point == QStringLiteral("p2"));

  // At most two points: a third is left out.
  settings.alignPoints = QStringList{QStringLiteral("p1"), QStringLiteral("p2"), QStringLiteral("p13")};
  CHECK(snapAt(settings, V2{90.3, 60.0}).kind == Snap::Kind::None);
  settings.alignPoints = QStringList{QStringLiteral("p13")};
  CHECK(snapAt(settings, V2{90.3, 60.0}).plumb == QStringLiteral("p13"));

  // The origin by its pick, where the sketch has no point.
  settings.alignPoints = QStringList{originPick()};
  s = snapAt(settings, V2{0.3, 25.0});
  CHECK(s.kind == Snap::Kind::Aligned && s.plumb == originPick() && sameAt(s.at, V2{0.0, 25.0}));
  guides = alignmentGuides(model, s);
  CHECK(guides.size() == 1 && sameAt(guides[0].first, V2{0.0, 0.0}));
  // An id that is no point of the sketch gives nothing.
  settings.alignPoints = QStringList{QStringLiteral("p99")};
  CHECK(snapAt(settings, V2{0.3, 25.0}).kind == Snap::Kind::None);

  midpointAlignmentTests();
}

// The Object snap menu's checks (mitcad#8194): a snap that does not run is
// left out before the ranking, so what lies there else wins; a point is what
// its curves make it. The Temporary Track Point's guides.
void objectSnapChoiceTests() {
  SketchModel model;
  addPoint(model, "p1", V2{10.0, 10.0});
  addPoint(model, "p2", V2{50.0, 10.0});
  addCurve(model, "c3", "line", Curve2::line(V2{10.0, 10.0}, V2{50.0, 10.0}), "p1", "p2", "");
  addPoint(model, "p4", V2{50.0, 60.0});
  addCurve(model, "c5", "line", Curve2::line(V2{50.0, 10.0}, V2{50.0, 60.0}), "p2", "p4", "");
  addPoint(model, "p6", V2{80.0, 30.0});
  addCurve(model, "c7", "circle", Curve2::circle(V2{50.0, 60.0}, 20.0), "", "", "p4");
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;
  SnapChoices choices;
  const auto without = [&settings](const QStringList& kinds, const V2& at) {
    settings.off = QSet<QString>(kinds.begin(), kinds.end());
    return snapAt(settings, at);
  };

  // Every snap runs until one is unchecked, and again once it is forgotten.
  CHECK(choices.off(false).isEmpty() && choices.off(true).size() == objectSnapKinds().size());
  choices.set(QStringLiteral("midpoint"), false);
  CHECK(choices.off(false) == QSet<QString>{QStringLiteral("midpoint")});
  choices.forget(QStringLiteral("midpoint"));
  CHECK(choices.off(false).isEmpty() && !choices.runs(QStringLiteral("extension"), false));

  // Beside a middle: the middle, else the line there, else nothing.
  const V2 beside{30.3, 10.2};
  CHECK(without({}, beside).kind == Snap::Kind::Midpoint);
  Snap s = without({QStringLiteral("midpoint")}, beside);
  CHECK(s.kind == Snap::Kind::OnCurve && sameAt(s.at, V2{30.3, 10.0}));
  CHECK(without({QStringLiteral("midpoint"), QStringLiteral("nearest")}, beside).kind == Snap::Kind::None);
  CHECK(without(objectSnapKinds(), beside).kind == Snap::Kind::None);

  // At a corner the crossing of its lines wins once Endpoint is out.
  const V2 corner{50.2, 10.2};
  CHECK(without({}, corner).kind == Snap::Kind::Point);
  s = without({QStringLiteral("endpoint")}, corner);
  CHECK(s.kind == Snap::Kind::Intersection && sameAt(s.at, V2{50.0, 10.0}));
  // An end that is a center too is taken for either, as what still runs.
  const V2 both{50.2, 60.2};
  CHECK(without({QStringLiteral("endpoint")}, both).kind == Snap::Kind::Center);
  CHECK(without({QStringLiteral("center")}, both).kind == Snap::Kind::Point);
  CHECK(!without({QStringLiteral("endpoint"), QStringLiteral("center")}, both).atPoint());
  // A point of no curve is a node.
  CHECK(without({QStringLiteral("endpoint")}, V2{80.2, 30.2}).point == QStringLiteral("p6"));
  CHECK(without({QStringLiteral("node")}, V2{80.2, 30.2}).kind == Snap::Kind::None);

  // What the bodies' snaps are; a guide and a placed point are none.
  const auto runs = [&model](Snap::Kind kind, const char* off) {
    Snap snapped;
    snapped.kind = kind;
    return snapRuns(model, snapped, QSet<QString>{QLatin1String(off)});
  };
  CHECK(!runs(Snap::Kind::BodyVertex, "endpoint") && !runs(Snap::Kind::BodySectionVertex, "endpoint"));
  CHECK(!runs(Snap::Kind::BodyMidpoint, "midpoint") && !runs(Snap::Kind::BodyEdgeCenter, "center"));
  CHECK(!runs(Snap::Kind::BodySectionCenter, "center") && !runs(Snap::Kind::BodyOnEdge, "nearest"));
  CHECK(!runs(Snap::Kind::BodySection, "nearest") && runs(Snap::Kind::BodySection, "endpoint"));
  settings.off = QSet<QString>(objectSnapKinds().begin(), objectSnapKinds().end());
  Snap guide;
  guide.kind = Snap::Kind::Aligned;
  Snap placed;
  placed.kind = Snap::Kind::Placed;
  CHECK(snapRuns(model, guide, settings.off) && snapRuns(model, placed, settings.off));

  // A track point off every point, with the alignment guides off: plumb with
  // it, and the guide drawn from it.
  settings.track = V2{20.0, 40.0};
  s = snapAt(settings, V2{20.3, 25.0});
  CHECK(s.kind == Snap::Kind::Aligned && s.plumb == trackPick() && sameAt(s.at, V2{20.0, 25.0}));
  const auto guides = alignmentGuides(model, s);
  CHECK(guides.size() == 1 && sameAt(guides[0].first, V2{20.0, 40.0}));
  // At a point of the sketch: that point, which the constraint takes.
  settings.track = V2{80.0, 30.0};
  settings.trackId = QStringLiteral("p6");
  CHECK(snapAt(settings, V2{25.0, 30.3}).level == QStringLiteral("p6"));
}

// A cubic Control Point Spline c5 by p1 (0, 60), p2 (10, 90), p3 (30, 90)
// and p4 (40, 60): its span p2-p3 runs level, well above the curve.
SketchModel splineSketch() {
  SketchModel model;
  addPoint(model, "p1", V2{0.0, 60.0});
  addPoint(model, "p2", V2{10.0, 90.0});
  addPoint(model, "p3", V2{30.0, 90.0});
  addPoint(model, "p4", V2{40.0, 60.0});
  Curve2 cubic;
  cubic.type = Curve2::Type::Spline;
  cubic.degree = 3;
  cubic.control = {V2{0.0, 60.0}, V2{10.0, 90.0}, V2{30.0, 90.0}, V2{40.0, 60.0}};
  cubic.knots = {0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0};
  addCurve(model, "c5", "spline", cubic, "", "", "");
  model.curves.back().points = QStringList{QStringLiteral("p1"), QStringLiteral("p2"), QStringLiteral("p3"),
                                           QStringLiteral("p4")};
  return model;
}

// Onto the control polygon segments of a Control Point Spline and to their
// middles (mitcad#6573, GitHub mitcad/Mitcad#1920), as onto a line, and the
// constraint that holds a point placed there.
void polygonSegmentSnapTests() {
  const QString span = QStringLiteral("c5:p2-p3");
  const V2 onto{14.0, 90.3};
  SketchModel model = splineSketch();
  SnapSettings settings;
  settings.model = &model;
  settings.toScreen = screenOf;
  settings.grid = false;

  Snap s = snapAt(settings, onto);
  CHECK(s.kind == Snap::Kind::OnCurve && s.segment && s.curve == span && sameAt(s.at, V2{14.0, 90.0}));
  CHECK(s.onGeometry() && s.alongCurve() && !s.atPoint());
  auto hold = segmentHold(QStringLiteral("p9"), s);
  CHECK(hold.has_value());
  if (hold) {
    CHECK(hold->value(QStringLiteral("type")).toString() == QStringLiteral("segment_coincident"));
    CHECK(hold->value(QStringLiteral("point")).toString() == QStringLiteral("p9"));
    CHECK(hold->value(QStringLiteral("segment")).toString() == span);
  }
  // Not the segment's own control point, and not without a point.
  CHECK(!segmentHold(QStringLiteral("p2"), s) && !segmentHold(QString(), s));

  // The middle, within its larger distance; past it, along the segment.
  s = snapAt(settings, V2{20.3, 90.6});
  CHECK(s.kind == Snap::Kind::Midpoint && s.segment && s.curve == span && sameAt(s.at, V2{20.0, 90.0}));
  hold = segmentHold(QStringLiteral("p9"), s);
  CHECK(hold && hold->value(QStringLiteral("type")).toString() == QStringLiteral("segment_midpoint"));
  CHECK(snapAt(settings, V2{21.0, 90.3}).kind == Snap::Kind::OnCurve);
  // A control point wins over the segments that end there.
  s = snapAt(settings, V2{10.4, 90.0});
  CHECK(s.kind == Snap::Kind::Point && s.point == QStringLiteral("p2") && !s.segment);
  // Farther than a line's distance (6 px), nothing.
  CHECK(snapAt(settings, V2{14.0, 90.7}).kind == Snap::Kind::None);

  // Left out: the spline, a single segment and those at a control point
  // that moves.
  settings.skipCurves = {QStringLiteral("c5")};
  CHECK(snapAt(settings, onto).kind == Snap::Kind::None);
  settings.skipCurves = {span};
  CHECK(snapAt(settings, onto).kind == Snap::Kind::None);
  settings.skipCurves.clear();
  settings.skipPoints = {QStringLiteral("p3")};
  CHECK(snapAt(settings, onto).kind == Snap::Kind::None);
  settings.skipPoints.clear();

  // A line's level or plumb end goes to where it crosses the segment.
  s = snapAt(settings, V2{14.1, 90.1});
  const V2 start{14.0, 50.0};
  const auto moved = alignedLineSnap(model, s, start, V2{14.0, 90.1}, 0.6);
  CHECK(moved.has_value());
  if (moved) {
    CHECK(moved->segment && moved->curve == span && sameAt(moved->at, V2{14.0, 90.0}));
  }

  // A line drawn along the segment wins, and the sketch's axis does not.
  SketchModel covered = splineSketch();
  addCurve(covered, "c7", "line", Curve2::line(V2{10.0, 90.0}, V2{30.0, 90.0}), "p2", "p3", "");
  settings.model = &covered;
  s = snapAt(settings, onto);
  CHECK(s.kind == Snap::Kind::OnCurve && !s.segment && s.curve == QStringLiteral("c7"));
  CHECK(!segmentHold(QStringLiteral("p9"), s));

  // None on a projected spline, by its flag or its projection, nor at a
  // control point the model computes.
  SketchModel reference = splineSketch();
  reference.curves.back().reference = true;
  settings.model = &reference;
  CHECK(snapAt(settings, onto).kind == Snap::Kind::None);
  SketchModel projected = splineSketch();
  ProjectionData projection;
  projection.entities << QStringLiteral("c5");
  projected.projections.push_back(projection);
  settings.model = &projected;
  CHECK(snapAt(settings, onto).kind == Snap::Kind::None);
  SketchModel derived = splineSketch();
  derived.points[1].derived = true;
  settings.model = &derived;
  CHECK(snapAt(settings, onto).kind == Snap::Kind::None);
}

// A Center Point Arc's end lies at the start's radius, not where its click
// snapped (mitcad#7597, GitHub mitcad/Mitcad#2050): held on the curve of a
// snap along one only where the end itself lies on it, and never by a snap
// to a particular place the end missed.
void snapHeldAtTests() {
  SketchModel model = splineSketch();
  // A line away from (0, 0), 50 long, and a circle the x axis crosses at
  // (10, 0) and (30, 0).
  addPoint(model, "p6", V2{0.0, 0.0});
  addPoint(model, "p7", V2{30.0, 40.0});
  addCurve(model, "c8", "line", Curve2::line(V2{0.0, 0.0}, V2{30.0, 40.0}), "p6", "p7", "");
  addPoint(model, "p9", V2{20.0, 0.0});
  addCurve(model, "c10", "circle", Curve2::circle(V2{20.0, 0.0}, 10.0), "", "", "p9");
  const auto on = [](Snap::Kind kind, const char* curve, const V2& at) {
    Snap s;
    s.kind = kind;
    s.curve = QLatin1String(curve);
    s.at = at;
    return s;
  };

  // Along the line, the end nearer the center and farther than the click.
  Snap along = on(Snap::Kind::OnCurve, "c8", V2{18.0, 24.0});
  along.level = QStringLiteral("p2");
  for (const V2& end : {V2{6.0, 8.0}, V2{27.0, 36.0}}) {
    const auto held = snapHeldAt(model, along, end);
    CHECK(held && held->kind == Snap::Kind::OnCurve && held->curve == QStringLiteral("c8") && sameAt(held->at, end));
    CHECK(held && !held->aligned());
  }
  // Beside it and beyond its end: no contact; beyond its end on the line's
  // extension, when that is what the click snapped onto.
  CHECK(!snapHeldAt(model, along, V2{6.0, 8.00001}));
  CHECK(!snapHeldAt(model, along, V2{36.0, 48.0}));
  Snap extension = on(Snap::Kind::OnCurve, "c8", V2{33.0, 44.0});
  extension.extended = true;
  auto held = snapHeldAt(model, extension, V2{36.0, 48.0});
  CHECK(held && held->extended);
  held = snapHeldAt(model, extension, V2{6.0, 8.0});
  CHECK(held && !held->extended);

  // The circle's other crossing, and a place off the circle.
  const Snap circle = on(Snap::Kind::OnCurve, "c10", V2{30.0, 0.0});
  CHECK(snapHeldAt(model, circle, V2{10.0, 0.0}).has_value());
  CHECK(!snapHeldAt(model, circle, V2{15.0, 0.0}));

  // A sketch axis without a line yet, a control polygon segment and a body
  // edge.
  Snap axis = on(Snap::Kind::OnCurve, "y_axis", V2{0.0, 5.0});
  axis.axis = QStringLiteral("y");
  CHECK(snapHeldAt(model, axis, V2{0.0, -70.0}).has_value() && !snapHeldAt(model, axis, V2{1.0, 5.0}));
  Snap segment = on(Snap::Kind::OnCurve, "c5:p2-p3", V2{14.0, 90.0});
  segment.segment = true;
  CHECK(snapHeldAt(model, segment, V2{25.0, 90.0}).has_value() && !snapHeldAt(model, segment, V2{35.0, 90.0}));
  Snap edge = on(Snap::Kind::BodyOnEdge, "", V2{50.0, 2.0});
  edge.bodyItem.type = QStringLiteral("line");
  edge.bodyItem.curve = Curve2::line(V2{50.0, 0.0}, V2{50.0, 10.0});
  CHECK(snapHeldAt(model, edge, V2{50.0, 7.0}).has_value() && !snapHeldAt(model, edge, V2{50.0, 12.0}));

  // A midpoint holds the end that landed there, none elsewhere on its line.
  const Snap middle = on(Snap::Kind::Midpoint, "c8", V2{15.0, 20.0});
  held = snapHeldAt(model, middle, V2{15.0, 20.0});
  CHECK(held && held->kind == Snap::Kind::Midpoint);
  CHECK(!snapHeldAt(model, middle, V2{6.0, 8.0}));
  CHECK(!snapHeldAt(model, on(Snap::Kind::Grid, "", V2{6.0, 8.0}), V2{6.0, 8.0}));
}

int sketchSnapTests() {
  failures = 0;
  bodyTargetTests();
  outOfPlaneTests();
  axisSnapTests();
  autoConstraintTests();
  extensionSnapTests();
  sectionSnapTests();
  snapPlaceTests();
  alignedLineSnapTests();
  projectedPointSnapTests();
  alignmentSnapTests();
  objectSnapChoiceTests();
  polygonSegmentSnapTests();
  snapHeldAtTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchSnapTests);
