// SPDX-License-Identifier: MIT
// The projection a body item already has in the sketch, found far from the
// sketch's origin (mitcad#3555, after mitcad#3422): the point or curve that
// SketchOp::projectBody reuses for a snap or a dimension (existingProjection,
// projectedLike) is the one where the item projects to within a tolerance of
// the item's size plus a floating-point allowance of its distance from the
// origin, as the model's Project allows. It was a share of that distance:
// 215 km from the origin 215 mm, so that a body corner 10 mm from one
// projected before was taken for it, and so was an edge beside one. Each case
// runs at the origin and 215 km from it, with the same results.
#include "UnitTests.hpp"
#include "sketch/BodyGeometry.hpp"

#include <cstdio>

#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "body_projection_far.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

// The reported distance from the sketch's origin, and none.
constexpr double kPlaces[] = {0.0, -215000000.0};

BodyItem vertexAt(const char* source, const V2& at) {
  BodyItem item;
  item.source = QLatin1String(source);
  item.body = QStringLiteral("F2.b0");
  item.type = QStringLiteral("vertex");
  item.at = at;
  return item;
}

BodyItem lineItem(const char* source, const V2& a, const V2& b) {
  BodyItem item;
  item.source = QLatin1String(source);
  item.body = QStringLiteral("F2.b0");
  item.type = QStringLiteral("line");
  item.curve = Curve2::line(a, b);
  return item;
}

BodyItem circleItem(const char* source, const V2& center, double radius) {
  BodyItem item;
  item.source = QLatin1String(source);
  item.body = QStringLiteral("F2.b0");
  item.type = QStringLiteral("circle");
  item.curve = Curve2::circle(center, radius);
  return item;
}

void addPoint(SketchModel& model, const char* id, const V2& at) {
  PointData p;
  p.id = QLatin1String(id);
  p.at = at;
  p.fixed = true;
  p.reference = true;
  model.points.push_back(p);
}

void addProjection(SketchModel& model, const char* source, const QStringList& entities) {
  ProjectionData projection;
  projection.source = QLatin1String(source);
  projection.body = QStringLiteral("F2.b0");
  projection.entities = entities;
  model.projections.push_back(projection);
}

// A sketch with the projections of a 10 mm extrusion's corner V{a} at
// (x0, 0) (point p1), its side edge E{a} from (x0, 0) to (x0, -20) seen from
// the side (line c4 on p2 and p3) and its round edge E{r}, a circle of
// radius 8 about (x0 + 30, -20) (c5).
SketchModel projected(double x0) {
  SketchModel model;
  addPoint(model, "p1", V2{x0, 0.0});
  addProjection(model, "V{a}", {QStringLiteral("p1")});
  addPoint(model, "p2", V2{x0, 0.0});
  addPoint(model, "p3", V2{x0, -20.0});
  CurveData side;
  side.id = QStringLiteral("c4");
  side.type = QStringLiteral("line");
  side.curve = Curve2::line(V2{x0, 0.0}, V2{x0, -20.0});
  side.start = QStringLiteral("p2");
  side.end = QStringLiteral("p3");
  side.points << side.start << side.end;
  side.fixed = true;
  side.reference = true;
  model.curves.push_back(side);
  addProjection(model, "E{a}", {QStringLiteral("c4"), QStringLiteral("p2"), QStringLiteral("p3")});
  CurveData round;
  round.id = QStringLiteral("c5");
  round.type = QStringLiteral("circle");
  round.curve = Curve2::circle(V2{x0 + 30.0, -20.0}, 8.0);
  round.fixed = true;
  round.reference = true;
  model.curves.push_back(round);
  addProjection(model, "E{r}", {QStringLiteral("c5")});
  return model;
}

void farMatchTests() {
  for (const double x0 : kPlaces) {
    const SketchModel model = projected(x0);

    // The corner projected before: its point, by its source and where it
    // is; half a micrometre's thousandth off (what rounding leaves of the
    // numbers) still the same.
    const auto corner = existingProjection(model, vertexAt("V{a}", V2{x0, 0.0}));
    CHECK(corner.has_value() && corner->point == QStringLiteral("p1"));
    const auto rounded = existingProjection(model, vertexAt("V{a}", V2{x0 + 5e-7, 0.0}));
    CHECK(rounded.has_value() && rounded->point == QStringLiteral("p1"));
    // A corner 10 mm away (the extrusion's other side edge seen end on) is
    // not that point, by its source's projection or by any projection.
    CHECK(!existingProjection(model, vertexAt("V{a}", V2{x0 + 10.0, 0.0})).has_value());
    CHECK(!projectedLike(model, vertexAt("V{b}", V2{x0 + 10.0, 0.0})).has_value());
    // Nor 0.1 mm away.
    CHECK(!projectedLike(model, vertexAt("V{b}", V2{x0 + 0.1, 0.0})).has_value());
    // Another source's corner at the same place: the point it joined.
    const auto joined = projectedLike(model, vertexAt("V{c}", V2{x0, 0.0}));
    CHECK(joined.has_value() && joined->point == QStringLiteral("p1"));

    // The side edge projected before: its line, either way round.
    const auto side = existingProjection(model, lineItem("E{a}", V2{x0, -20.0}, V2{x0, 0.0}));
    CHECK(side.has_value() && side->curve == QStringLiteral("c4"));
    // The side edge 10 mm beside it is not that line.
    CHECK(!projectedLike(model, lineItem("E{b}", V2{x0 + 10.0, 0.0}, V2{x0 + 10.0, -20.0})).has_value());
    // An edge on the same line that reaches 0.1 mm further is not it either.
    CHECK(!projectedLike(model, lineItem("E{b}", V2{x0, 0.1}, V2{x0, -20.0})).has_value());
    // Another source's edge on it: that line.
    const auto under = projectedLike(model, lineItem("E{c}", V2{x0, 0.0}, V2{x0, -20.0}));
    CHECK(under.has_value() && under->curve == QStringLiteral("c4"));

    // The round edge: its circle; one 10 mm along, or 0.1 mm larger, not.
    const auto round = existingProjection(model, circleItem("E{r}", V2{x0 + 30.0, -20.0}, 8.0));
    CHECK(round.has_value() && round->curve == QStringLiteral("c5"));
    CHECK(!projectedLike(model, circleItem("E{s}", V2{x0 + 40.0, -20.0}, 8.0)).has_value());
    CHECK(!projectedLike(model, circleItem("E{s}", V2{x0 + 30.0, -20.0}, 8.1)).has_value());
  }
}

} // namespace

int bodyProjectionFarTests() {
  failures = 0;
  farMatchTests();
  return failures;
}
MITCAD_UNIT_TEST(bodyProjectionFarTests);
