// SPDX-License-Identifier: MIT
// Which curves the pick list of sketch editing lists (mitcad#2957, GitHub
// mitcad/Mitcad#966, sketch/SketchPickList): a press held still on a
// construction line drawn along a projected edge, or on an ordinary line
// over a construction line, lists both, each once, nearest first and in the
// sketch's order where they are equally near; the selection filter's rules
// leave out what a click could not take; a lone curve opens no list; the
// lines standing for the sketch's axes are never listed. Which curves read
// as projected in the rows' words. The points under a press on a point
// (mitcad#3182, GitHub mitcad/Mitcad#1103): a line's start held on a
// projected point lists both; a lone point opens no list.
#include "UnitTests.hpp"
#include "sketch/SketchModel.hpp"
#include "sketch/SketchPickList.hpp"

#include <cstdio>
#include <initializer_list>

#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_pick_list.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

CurveData line(const char* id, V2 a, V2 b) {
  CurveData c;
  c.id = QString::fromLatin1(id);
  c.type = QStringLiteral("line");
  c.curve = Curve2::line(a, b);
  return c;
}

QStringList ids(std::initializer_list<const char*> names) {
  QStringList list;
  for (const char* name : names) {
    list << QString::fromLatin1(name);
  }
  return list;
}

// The reported case and the ordinary line over a construction line:
// - c1 from (0, 0) to (40, 0): a projected straight edge (reference);
// - c2 from (10, 0) to (30, 0): a construction line drawn along part of it;
// - c3 from (10, 20) to (30, 20): a construction line;
// - c4 from (5, 20) to (35, 20): an ordinary line over all of c3;
// - c5 from (0, 1) to (40, 1): an ordinary line 1 mm above c1, listed by a
//   projection without the reference flag;
// - c6: the line standing for the sketch's x axis, along c1;
// - c7: a circle far away.
SketchModel reported() {
  SketchModel model;
  model.uid = QStringLiteral("F3");
  CurveData projected = line("c1", V2{0, 0}, V2{40, 0});
  projected.reference = true;
  projected.fixed = true;
  CurveData along = line("c2", V2{10, 0}, V2{30, 0});
  along.construction = true;
  CurveData construction = line("c3", V2{10, 20}, V2{30, 20});
  construction.construction = true;
  CurveData axis = line("c6", V2{0, 0}, V2{100, 0});
  axis.axis = QStringLiteral("x");
  CurveData circle;
  circle.id = QStringLiteral("c7");
  circle.type = QStringLiteral("circle");
  circle.curve = Curve2::circle(V2{100, 100}, 5.0);
  model.curves = {projected, along, construction, line("c4", V2{5, 20}, V2{35, 20}),
                  line("c5", V2{0, 1}, V2{40, 1}), axis, circle};
  ProjectionData unflagged;
  unflagged.source = QStringLiteral("E{F2:import(5)|F2:import(7)}");
  unflagged.entities = {QStringLiteral("c5")};
  model.projections.push_back(unflagged);
  return model;
}

bool anyCurve(const CurveData&) { return true; }

PointData point(const char* id, V2 at) {
  PointData p;
  p.id = QString::fromLatin1(id);
  p.at = at;
  return p;
}

// The reported case of mitcad#3182 (GitHub mitcad/Mitcad#1103):
// - p1 at (20, 0): the end point of another sketch's line projected here
//   (reference, fixed);
// - p2 at (20, 0) and p3 at (20, 30): a line c1 drawn from the projected
//   point, its own start held on it;
// - p4 at (50, 0): a point a projection lists without the reference flag;
// - p5 at (0, 0) and p6 at (100, 0): the ends of c2, the line standing for
//   the x axis, p6 its hidden far end;
// - p7 at (60, 60): a circle c3's centre.
SketchModel coincidentPoints() {
  SketchModel model;
  model.uid = QStringLiteral("F2");
  PointData projected = point("p1", V2{20, 0});
  projected.reference = true;
  projected.fixed = true;
  PointData farEnd = point("p6", V2{100, 0});
  farEnd.axis = QStringLiteral("x");
  model.points = {projected,         point("p2", V2{20, 0}), point("p3", V2{20, 30}), point("p4", V2{50, 0}),
                  point("p5", V2{0, 0}), farEnd, point("p7", V2{60, 60})};
  CurveData drawn = line("c1", V2{20, 0}, V2{20, 30});
  drawn.start = QStringLiteral("p2");
  drawn.end = QStringLiteral("p3");
  CurveData axis = line("c2", V2{0, 0}, V2{100, 0});
  axis.axis = QStringLiteral("x");
  axis.start = QStringLiteral("p5");
  axis.end = QStringLiteral("p6");
  CurveData circle;
  circle.id = QStringLiteral("c3");
  circle.type = QStringLiteral("circle");
  circle.curve = Curve2::circle(V2{60, 60}, 5.0);
  circle.center = QStringLiteral("p7");
  model.curves = {drawn, axis, circle};
  ProjectionData unflagged;
  unflagged.source = QStringLiteral("E{F1:import(5)|F1:import(7)}");
  unflagged.entities = {QStringLiteral("p4")};
  model.projections.push_back(unflagged);
  return model;
}

bool anyPoint(const PointData&) { return true; }

void pickPointsTests() {
  const SketchModel model = coincidentPoints();
  constexpr double kPixel = 0.1;
  constexpr double kReach = 8.0;

  // Held on the projected point and the line's own start: both, equally
  // near, in the sketch's order; the list opens for a press on a point.
  const QStringList both = pointsUnder(model, V2{20, 0}, kPixel, kReach, anyPoint);
  CHECK(both == ids({"p1", "p2"}));
  const QStringList curves = curvesUnder(model, V2{20, 0}, kPixel, 6.0, anyCurve);
  CHECK(curves == ids({"c1"}));
  CHECK(pickListOffered(both, curves, true));
  // A little off: still both, still equally near.
  CHECK(pointsUnder(model, V2{20.3, 0.3}, kPixel, kReach, anyPoint) == ids({"p1", "p2"}));
  // A lone point opens no list, on a point; a press on a curve opens it
  // for two curves as before, not for points.
  const QStringList lone = pointsUnder(model, V2{20, 30}, kPixel, kReach, anyPoint);
  CHECK(lone == ids({"p3"}));
  CHECK(!pickListOffered(lone, curves, true));
  CHECK(!pickListOffered(both, curves, false));
  CHECK(pickListOffered(QStringList(), ids({"c1", "c4"}), false));
  // The selection filter: no projected geometry leaves the line's start
  // alone, so no list opens.
  const auto noProjected = [&model](const PointData& p) { return !projectedPoint(model, p); };
  const QStringList filtered = pointsUnder(model, V2{20, 0}, kPixel, kReach, noProjected);
  CHECK(filtered == ids({"p2"}));
  CHECK(!pickListOffered(filtered, curves, true));
  // Nearest first: p2 moved 0.5 mm away comes second.
  SketchModel apart = model;
  apart.points[1].at = V2{20.5, 0};
  CHECK(pointsUnder(apart, V2{20.6, 0}, kPixel, kReach, anyPoint) == ids({"p2", "p1"}));
  // Each point once; the hidden far end of an axis line never; nothing
  // without a pixel size.
  SketchModel twice = model;
  twice.points.push_back(twice.points.front());
  CHECK(pointsUnder(twice, V2{20, 0}, kPixel, kReach, anyPoint) == ids({"p1", "p2"}));
  CHECK(pointsUnder(model, V2{100, 0}, kPixel, kReach, anyPoint).isEmpty());
  CHECK(pointsUnder(model, V2{20, 0}, 0.0, kReach, anyPoint).isEmpty());

  // Projected in the rows' words: the reference point and the point a
  // projection lists; not the line's own points.
  CHECK(projectedPoint(model, model.points[0]));
  CHECK(projectedPoint(model, model.points[3]));
  CHECK(!projectedPoint(model, model.points[1]));
  CHECK(!projectedPoint(model, model.points[2]));

  // What each point belongs to, for its words: the line's ends, the
  // circle's centre; a free point and the projected point none; the axis
  // line is no owner.
  bool center = true;
  CHECK(pointOwner(model, QStringLiteral("p2"), &center) == &model.curves[0] && !center);
  CHECK(pointOwner(model, QStringLiteral("p3"), &center) == &model.curves[0] && !center);
  CHECK(pointOwner(model, QStringLiteral("p7"), &center) == &model.curves[2] && center);
  CHECK(pointOwner(model, QStringLiteral("p1"), &center) == nullptr && !center);
  CHECK(pointOwner(model, QStringLiteral("p5"), &center) == nullptr);
  CHECK(pointOwner(model, QString(), nullptr) == nullptr);
}

} // namespace

int sketchPickListTests() {
  failures = 0;
  const SketchModel model = reported();
  // 0.1 mm a pixel: c5 lies 10 pixels from c1, out of reach (6 pixels).
  constexpr double kPixel = 0.1;
  constexpr double kReach = 6.0;

  // Held on the shared part, away from the ends: the projected edge and
  // the construction line, equally near, in the sketch's order; not the
  // axis line on top of them.
  const QStringList shared = curvesUnder(model, V2{20, 0}, kPixel, kReach, anyCurve);
  CHECK(shared == ids({"c1", "c2"}));
  CHECK(pickListOffered(shared));
  // A little off the line, both still at the same distance (3 pixels).
  CHECK(curvesUnder(model, V2{20, 0.3}, kPixel, kReach, anyCurve) == ids({"c1", "c2"}));
  // Where only the projected edge lies: one curve, no list.
  const QStringList alone = curvesUnder(model, V2{35, 0}, kPixel, kReach, anyCurve);
  CHECK(alone == ids({"c1"}));
  CHECK(!pickListOffered(alone));
  // The ordinary line over the construction line: both.
  CHECK(curvesUnder(model, V2{20, 20}, kPixel, kReach, anyCurve) == ids({"c3", "c4"}));

  // Nearest first: between c1 and c5, nearer c5 (2 pixels against 8, out
  // of reach), nearer c1 (4.5 against 5.5 pixels), nearer c5 again (4.5
  // against 5.5 pixels).
  CHECK(curvesUnder(model, V2{35, 0.8}, kPixel, kReach, anyCurve) == ids({"c5"}));
  CHECK(curvesUnder(model, V2{35, 0.45}, kPixel, kReach, anyCurve) == ids({"c1", "c5"}));
  CHECK(curvesUnder(model, V2{35, 0.55}, kPixel, kReach, anyCurve) == ids({"c5", "c1"}));
  // Equally near (5 pixels each): the sketch's order.
  CHECK(curvesUnder(model, V2{35, 0.5}, kPixel, kReach, anyCurve) == ids({"c1", "c5"}));

  // The selection filter: a filter that takes no projected geometry leaves
  // the construction line alone on the shared part, so no list opens.
  const auto noProjected = [&model](const CurveData& curve) { return !projectedCurve(model, curve); };
  const QStringList filtered = curvesUnder(model, V2{20, 0}, kPixel, kReach, noProjected);
  CHECK(filtered == ids({"c2"}));
  CHECK(!pickListOffered(filtered));
  // One that takes only construction geometry: c3 over c4 alone too.
  const auto constructionOnly = [](const CurveData& curve) { return curve.construction; };
  CHECK(curvesUnder(model, V2{20, 20}, kPixel, kReach, constructionOnly) == ids({"c3"}));
  // One that takes nothing: nothing.
  CHECK(curvesUnder(model, V2{20, 0}, kPixel, kReach, [](const CurveData&) { return false; }).isEmpty());

  // Nothing under an empty place, nor without a pixel size.
  CHECK(curvesUnder(model, V2{60, 60}, kPixel, kReach, anyCurve).isEmpty());
  CHECK(curvesUnder(model, V2{20, 0}, 0.0, kReach, anyCurve).isEmpty());
  // Zoomed out (1 mm a pixel) c5 is in reach on the shared part too.
  CHECK(curvesUnder(model, V2{20, 0}, 1.0, kReach, anyCurve) == ids({"c1", "c2", "c5"}));

  // Each curve once, also when the sketch lists it twice.
  SketchModel twice = model;
  twice.curves.push_back(twice.curves.front());
  CHECK(curvesUnder(twice, V2{20, 0}, kPixel, kReach, anyCurve) == ids({"c1", "c2"}));

  // Projected in the rows' words: the reference edge and the curve a
  // projection lists; not the construction or the ordinary lines.
  CHECK(projectedCurve(model, model.curves[0]));
  CHECK(projectedCurve(model, model.curves[4]));
  CHECK(!projectedCurve(model, model.curves[1]));
  CHECK(!projectedCurve(model, model.curves[2]));
  CHECK(!projectedCurve(model, model.curves[3]));

  // Points (mitcad#3182).
  pickPointsTests();
  return failures;
}

MITCAD_UNIT_TEST(sketchPickListTests);
