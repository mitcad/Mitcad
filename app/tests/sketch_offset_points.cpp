// SPDX-License-Identifier: MIT
// The sketch's own point where a derived offset computes one at the same
// place (mitcad#6424, GitHub mitcad/Mitcad#1898): found by the Coincident
// that holds it there, on the computed point or on the curve that ends
// there, not for a computed point alone nor for a point that only lies there;
// and a Coincident's picks, which keep the computed point where the other is
// a point of the sketch.
#include "UnitTests.hpp"
#include "sketch/OffsetPoints.hpp"

#include <cstdio>

#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_offset_points.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;
using namespace mitcad::sketch;

PointData pointAt(const char* id, double x, double y, bool derived = false) {
  PointData p;
  p.id = QString::fromLatin1(id);
  p.at = V2{x, y};
  p.derived = derived;
  return p;
}

ConstraintData coincident(const char* point, const char* entity) {
  ConstraintData k;
  k.id = QStringLiteral("k1");
  k.type = QStringLiteral("coincident");
  k.json = QJsonObject{{QStringLiteral("type"), k.type},
                       {QStringLiteral("point"), QString::fromLatin1(point)},
                       {QStringLiteral("entity"), QString::fromLatin1(entity)}};
  return k;
}

// The report's layout: the offset's spline c1 starts at p2 (0, 49) and ends
// at p3 (30, 0), both computed; the line c4 from p5, at p2's place, to p6;
// p7 a free point.
SketchModel offsetSketch() {
  SketchModel model;
  model.uid = QStringLiteral("F1");
  model.points = {pointAt("p2", 0, 49, true), pointAt("p3", 30, 0, true), pointAt("p5", 0, 49),
                  pointAt("p6", 0, 54), pointAt("p7", 9, 9)};
  CurveData spline;
  spline.id = QStringLiteral("c1");
  spline.type = QStringLiteral("spline");
  spline.start = QStringLiteral("p2");
  spline.end = QStringLiteral("p3");
  CurveData line;
  line.id = QStringLiteral("c4");
  line.type = QStringLiteral("line");
  line.curve = Curve2::line(V2{0, 49}, V2{0, 54});
  line.start = QStringLiteral("p5");
  line.end = QStringLiteral("p6");
  model.curves = {spline, line};
  return model;
}

QString own(const SketchModel& model, const char* point) { return ownPointAt(model, QString::fromLatin1(point)); }

void ownPointTests() {
  // No Coincident: the line's end only lies there.
  CHECK(own(offsetSketch(), "p2").isEmpty());
  // Held on the computed point, named either way round.
  SketchModel model = offsetSketch();
  model.constraints = {coincident("p5", "p2")};
  CHECK(own(model, "p2") == QStringLiteral("p5"));
  CHECK(own(model, "p3").isEmpty()); // the computed point alone
  CHECK(own(model, "p5").isEmpty() && own(model, "p7").isEmpty() && own(model, "c1").isEmpty());
  model.constraints = {coincident("p2", "p5")};
  CHECK(own(model, "p2") == QStringLiteral("p5"));
  // Not by an inactive Coincident.
  model.constraints.front().active = false;
  CHECK(own(model, "p2").isEmpty());
  // Held on the offset's curve and lying at its end; away from it not.
  model.constraints = {coincident("p5", "c1")};
  CHECK(own(model, "p2") == QStringLiteral("p5"));
  CHECK(own(model, "p3").isEmpty());
  // One held on the point itself goes before one on the curve.
  model.points.push_back(pointAt("p8", 0, 49));
  model.constraints = {coincident("p5", "c1"), coincident("p8", "p2")};
  CHECK(own(model, "p2") == QStringLiteral("p8"));
}

void coincidentTests() {
  SketchModel model = offsetSketch();
  model.constraints = {coincident("p5", "p2")};
  const auto picks = [&model](const char* a, const char* b) {
    return coincidentPicks(model, {QString::fromLatin1(a), QString::fromLatin1(b)}).join(QLatin1Char(' '));
  };
  // A point of the sketch is held on the computed one.
  CHECK(picks("p2", "p7") == QStringLiteral("p2 p7"));
  CHECK(picks("p7", "p2") == QStringLiteral("p7 p2"));
  // A curve, a midpoint or another computed point takes the own one.
  CHECK(picks("p2", "c4") == QStringLiteral("p5 c4"));
  CHECK(picks("c4:mid", "p2") == QStringLiteral("c4:mid p5"));
  CHECK(picks("p2", "p3") == QStringLiteral("p5 p3"));
  // With no point of the sketch there it stays, for the model's refusal.
  CHECK(picks("p3", "c4") == QStringLiteral("p3 c4"));
  CHECK(coincidentPicks(model, {QStringLiteral("p2")}) == QStringList{QStringLiteral("p2")});
}

} // namespace

int sketchOffsetPointsTests() {
  failures = 0;
  ownPointTests();
  coincidentTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchOffsetPointsTests);
