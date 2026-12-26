// SPDX-License-Identifier: MIT
// Which sketch curves and points Convert to Unlinked Sketch Geometry takes
// (mitcad#2840, GitHub mitcad/Mitcad#906): the toolbar command and the
// sketch context menus offer it for what the model converts
// (`SketchEdit::projected` in core/sketch/src/convert.rs): reference
// geometry, a curve or point a linked projection lists without the
// reference flag, and a curve an offset made; not for ordinary geometry,
// also where it is drawn over projected geometry and ends on its points.
#include "UnitTests.hpp"
#include "sketch/SketchModel.hpp"

#include <cstdio>

#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_convertible.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

PointData point(const char* id, double x, double y, bool reference) {
  PointData p;
  p.id = QString::fromLatin1(id);
  p.at = V2{x, y};
  p.reference = reference;
  p.fixed = reference;
  return p;
}

CurveData line(const char* id, const char* start, const char* end, V2 a, V2 b, bool reference) {
  CurveData c;
  c.id = QString::fromLatin1(id);
  c.type = QStringLiteral("line");
  c.curve = Curve2::line(a, b);
  c.start = QString::fromLatin1(start);
  c.end = QString::fromLatin1(end);
  c.points = {c.start, c.end};
  c.reference = reference;
  c.fixed = reference;
  return c;
}

// The reported sketch's layout:
// - c1 from p2 to p3: a projected body edge (reference, listed by its
//   projection);
// - c4 from p3 to p2: an ordinary line drawn over it, ending on its
//   projected points;
// - c5 from p6 to p7: listed by a projection without the reference flag,
//   as p6 is; p7 is neither;
// - c8: a curve an offset made from c4, c9 an ordinary circle.
SketchModel reported() {
  SketchModel model;
  model.uid = QStringLiteral("F3");
  model.points = {point("p2", 0, 0, true), point("p3", 40, 0, true), point("p6", 0, 20, false),
                  point("p7", 40, 20, false)};
  model.curves = {line("c1", "p2", "p3", V2{0, 0}, V2{40, 0}, true),
                  line("c4", "p3", "p2", V2{40, 0}, V2{0, 0}, false),
                  line("c5", "p6", "p7", V2{0, 20}, V2{40, 20}, false),
                  line("c8", "p10", "p11", V2{0, 5}, V2{40, 5}, false)};
  CurveData circle;
  circle.id = QStringLiteral("c9");
  circle.type = QStringLiteral("circle");
  circle.curve = Curve2::circle(V2{20, 10}, 2.5);
  model.curves.push_back(circle);
  ProjectionData edge;
  edge.source = QStringLiteral("E{F2:import(1)|F2:import(5)}");
  edge.entities = {QStringLiteral("p2"), QStringLiteral("p3"), QStringLiteral("c1")};
  model.projections.push_back(edge);
  ProjectionData unflagged;
  unflagged.source = QStringLiteral("E{F2:import(5)|F2:import(7)}");
  unflagged.entities = {QStringLiteral("p6"), QStringLiteral("c5")};
  model.projections.push_back(unflagged);
  OffsetData offset;
  offset.id = QStringLiteral("k12");
  offset.curves = {QStringLiteral("c4")};
  offset.made = {QStringLiteral("c8")};
  model.offsets.push_back(offset);
  return model;
}

} // namespace

int sketchConvertibleTests() {
  failures = 0;
  const SketchModel model = reported();
  // Reference geometry converts, as before.
  CHECK(model.convertible(QStringLiteral("c1")));
  CHECK(model.convertible(QStringLiteral("p2")));
  CHECK(model.convertible(QStringLiteral("p3")));
  // A curve and a point a projection lists without the reference flag
  // convert too (the model's convert_projected takes them).
  CHECK(model.convertible(QStringLiteral("c5")));
  CHECK(model.convertible(QStringLiteral("p6")));
  // An offset's curve converts (mitcad#1755).
  CHECK(model.convertible(QStringLiteral("c8")));
  // Ordinary geometry does not: the line drawn over the projected edge
  // (also ending on projected points), the circle, and a point of no
  // projection.
  CHECK(!model.convertible(QStringLiteral("c4")));
  CHECK(!model.convertible(QStringLiteral("c9")));
  CHECK(!model.convertible(QStringLiteral("p7")));
  // Nothing by an unknown or empty id.
  CHECK(!model.convertible(QStringLiteral("c99")));
  CHECK(!model.convertible(QString()));
  // A spline that follows its original pieces converts, its record going
  // (mitcad#4153); its pieces stay ordinary.
  SketchModel linked = reported();
  CurveData spline;
  spline.id = QStringLiteral("c20");
  spline.type = QStringLiteral("spline");
  spline.curve = Curve2::line(V2{0, 20}, V2{40, 20});
  linked.curves.push_back(spline);
  CurveFitData fit;
  fit.id = QStringLiteral("k21");
  fit.sources = {QStringLiteral("c4"), QStringLiteral("c9")};
  fit.splines = {QStringLiteral("c20")};
  linked.curveFits.push_back(fit);
  CHECK(linked.convertible(QStringLiteral("c20")));
  CHECK(!linked.convertible(QStringLiteral("c4")));
  // Any curve or point of an airfoil converts it whole (mitcad#6184).
  SketchModel drawn = reported();
  AirfoilData airfoil;
  airfoil.id = QStringLiteral("k30");
  airfoil.upper = QStringLiteral("c9");
  airfoil.members = {QStringLiteral("c9"), QStringLiteral("p7")};
  drawn.airfoils.push_back(airfoil);
  CHECK(drawn.convertible(QStringLiteral("c9")));
  CHECK(drawn.convertible(QStringLiteral("p7")));
  CHECK(!drawn.convertible(QStringLiteral("c4")));
  return failures;
}

MITCAD_UNIT_TEST(sketchConvertibleTests);
