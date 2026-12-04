// SPDX-License-Identifier: MIT
// The sketch points one turn about a curved face's axis before and after a
// sketch point (mitcad#3324, SketchSurface::turns): on a cylinder its
// circumference along x, on a cone its development turned about the apex;
// each goes to the same point of the face, which is how the constraint
// tools find an end circle of the face under the pointer past the turn its
// development was laid on.
#include "UnitTests.hpp"
#include "sketch/SketchSurface.hpp"

#include <cmath>
#include <cstdio>
#include <optional>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_surface_turns.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

constexpr double kPi = 3.14159265358979323846;

QJsonArray xyz(double x, double y, double z) { return QJsonArray{x, y, z}; }

QJsonObject frame(const QJsonArray& origin, const QJsonArray& x, const QJsonArray& y) {
  return QJsonObject{{QStringLiteral("origin"), origin}, {QStringLiteral("x_axis"), x}, {QStringLiteral("y_axis"), y}};
}

// Each turned point goes where the point goes, and they lie a turn apart.
void sameOnFace(const SketchSurface& surface, const V2& p, double turn) {
  const std::vector<V2> turned = surface.turns(p);
  CHECK(turned.size() == 2);
  for (const V2& q : turned) {
    CHECK(surface.point(q).Distance(surface.point(p)) < 1e-8);
    CHECK(std::abs(norm(q - p)) > 0.5 * turn);
  }
}

void cylinderTurns() {
  // Radius 10 about Z, the origin at (10, 0, 0).
  const std::optional<SketchSurface> surface = SketchSurface::fromJson(QJsonObject{
      {QStringLiteral("kind"), QStringLiteral("cylinder")},
      {QStringLiteral("axis"),
       QJsonObject{{QStringLiteral("origin"), xyz(0, 0, 0)}, {QStringLiteral("direction"), xyz(0, 0, 1)}}},
      {QStringLiteral("radius"), 10.0},
      {QStringLiteral("internal"), false},
      {QStringLiteral("frame"), frame(xyz(10, 0, 0), xyz(0, 1, 0), xyz(0, 0, 1))}});
  if (!surface) {
    CHECK(false);
    return;
  }
  const std::vector<V2> turned = surface->turns(V2{-3.0, 7.0});
  CHECK(turned.size() == 2);
  if (turned.size() == 2) {
    CHECK(std::abs(turned[0].x - (-3.0 - 20.0 * kPi)) < 1e-9 && std::abs(turned[0].y - 7.0) < 1e-9);
    CHECK(std::abs(turned[1].x - (-3.0 + 20.0 * kPi)) < 1e-9 && std::abs(turned[1].y - 7.0) < 1e-9);
  }
  sameOnFace(*surface, V2{-3.0, 7.0}, 20.0 * kPi);
  // Moved where an occurrence shows it: the same in the sketch.
  SketchSurface moved = *surface;
  gp_Trsf shift;
  shift.SetTranslation(gp_Vec(100, 0, 5));
  moved.transform(shift);
  sameOnFace(moved, V2{4.0, 1.0}, 20.0 * kPi);
}

void coneTurns() {
  // Half angle 15° (a turn is 2 pi sin 15° of the fan), its apex at the
  // origin, opening along +Z; the sketch's origin on it at height 20.
  const double half = kPi / 12.0;
  const double r = 20.0 * std::tan(half);
  const std::optional<SketchSurface> surface = SketchSurface::fromJson(QJsonObject{
      {QStringLiteral("kind"), QStringLiteral("cone")},
      {QStringLiteral("axis"),
       QJsonObject{{QStringLiteral("origin"), xyz(0, 0, 0)}, {QStringLiteral("direction"), xyz(0, 0, 1)}}},
      {QStringLiteral("radius"), r},
      {QStringLiteral("half_angle"), half},
      {QStringLiteral("apex"), xyz(0, 0, 0)},
      {QStringLiteral("internal"), false},
      {QStringLiteral("frame"), frame(xyz(r, 0, 20), xyz(0, 1, 0), xyz(0, 0, 1))}});
  if (!surface) {
    CHECK(false);
    return;
  }
  sameOnFace(*surface, V2{-1.5, 2.0}, 1.0);
  // The turned points are as far from the apex's image as the point.
  const double rho = 20.0 / std::cos(half);
  const V2 apex{0.0, -rho};
  const V2 p{-1.5, 2.0};
  for (const V2& q : surface->turns(p)) {
    CHECK(std::abs(norm(q - apex) - norm(p - apex)) < 1e-9);
  }
}

} // namespace

int sketchSurfaceTurnsTests() {
  failures = 0;
  cylinderTurns();
  coneTurns();
  return failures;
}
MITCAD_UNIT_TEST(sketchSurfaceTurnsTests);
