// SPDX-License-Identifier: MIT
// Roll near the edge (view/OrbitRoll.hpp, mitcad#5006, GitHub
// mitcad/Mitcad#1650): whether a press lies in the band along the view's
// edges (each edge, each corner, the centre, the band's inner limits, a
// view taller than wide) and the signed angle a pointer sweeps about the
// view's centre (clockwise positive as the user sees it).
#include "UnitTests.hpp"
#include <cmath>
#include <cstdio>

#include <QPointF>
#include <QSizeF>

#include "view/OrbitRoll.hpp"

namespace {
namespace OrbitRoll = mitcad::OrbitRoll;

int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "orbit_roll.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

bool approx(double a, double b) {
  return std::abs(a - b) < 1e-9;
}

void bandTests() {
  // 1000 x 600: the band is a fifth of 600, 120 pixels, on every edge.
  const QSizeF view(1000.0, 600.0);
  CHECK(approx(OrbitRoll::bandWidth(view), 120.0));
  CHECK(!OrbitRoll::inBand(view, QPointF(500.0, 300.0))); // the centre
  // Each edge, half-way along it.
  CHECK(OrbitRoll::inBand(view, QPointF(990.0, 300.0)));  // right
  CHECK(OrbitRoll::inBand(view, QPointF(10.0, 300.0)));   // left
  CHECK(OrbitRoll::inBand(view, QPointF(500.0, 10.0)));   // top
  CHECK(OrbitRoll::inBand(view, QPointF(500.0, 590.0)));  // bottom
  // Each corner.
  CHECK(OrbitRoll::inBand(view, QPointF(5.0, 5.0)));
  CHECK(OrbitRoll::inBand(view, QPointF(995.0, 5.0)));
  CHECK(OrbitRoll::inBand(view, QPointF(5.0, 595.0)));
  CHECK(OrbitRoll::inBand(view, QPointF(995.0, 595.0)));
  // Just inside and just outside the band's inner limits.
  CHECK(OrbitRoll::inBand(view, QPointF(881.0, 300.0)));
  CHECK(!OrbitRoll::inBand(view, QPointF(879.0, 300.0)));
  CHECK(OrbitRoll::inBand(view, QPointF(119.0, 300.0)));
  CHECK(!OrbitRoll::inBand(view, QPointF(121.0, 300.0)));
  CHECK(OrbitRoll::inBand(view, QPointF(500.0, 119.0)));
  CHECK(!OrbitRoll::inBand(view, QPointF(500.0, 121.0)));
  CHECK(OrbitRoll::inBand(view, QPointF(500.0, 481.0)));
  CHECK(!OrbitRoll::inBand(view, QPointF(500.0, 479.0)));
  // The inner area's corners are outside the band.
  CHECK(!OrbitRoll::inBand(view, QPointF(121.0, 121.0)));
  CHECK(!OrbitRoll::inBand(view, QPointF(879.0, 479.0)));
  // The edges of the view themselves, and beyond them.
  CHECK(OrbitRoll::inBand(view, QPointF(0.0, 300.0)));
  CHECK(OrbitRoll::inBand(view, QPointF(1000.0, 300.0)));
  CHECK(OrbitRoll::inBand(view, QPointF(-5.0, 300.0)));
  // A view taller than wide: the band is a fifth of its width.
  const QSizeF tall(400.0, 900.0);
  CHECK(approx(OrbitRoll::bandWidth(tall), 80.0));
  CHECK(!OrbitRoll::inBand(tall, QPointF(200.0, 100.0)));
  CHECK(OrbitRoll::inBand(tall, QPointF(200.0, 70.0)));
  CHECK(OrbitRoll::inBand(tall, QPointF(330.0, 450.0)));
  CHECK(!OrbitRoll::inBand(tall, QPointF(310.0, 450.0)));
  // An empty view has no band.
  CHECK(!OrbitRoll::inBand(QSizeF(0.0, 600.0), QPointF(0.0, 0.0)));
  CHECK(!OrbitRoll::inBand(QSizeF(), QPointF(0.0, 0.0)));
}

void sweptTests() {
  const QPointF centre(500.0, 300.0);
  // Down along the right edge: clockwise as the user sees it, positive.
  const double down = OrbitRoll::sweptDegrees(centre, QPointF(900.0, 300.0), QPointF(900.0, 700.0));
  CHECK(approx(down, 45.0));
  // Up along it: counterclockwise, negative, as large.
  const double up = OrbitRoll::sweptDegrees(centre, QPointF(900.0, 700.0), QPointF(900.0, 300.0));
  CHECK(approx(up, -45.0));
  // A small step down from half-way along the right edge.
  const double step = OrbitRoll::sweptDegrees(centre, QPointF(900.0, 300.0), QPointF(900.0, 310.0));
  CHECK(step > 0.0 && approx(step, std::atan2(10.0, 400.0) * 180.0 / 3.14159265358979323846));
  // The other edges turn the same way round: right along the bottom and
  // left along the top are clockwise, up along the left edge too.
  CHECK(OrbitRoll::sweptDegrees(centre, QPointF(500.0, 590.0), QPointF(400.0, 590.0)) > 0.0);
  CHECK(OrbitRoll::sweptDegrees(centre, QPointF(500.0, 10.0), QPointF(600.0, 10.0)) > 0.0);
  CHECK(OrbitRoll::sweptDegrees(centre, QPointF(10.0, 300.0), QPointF(10.0, 200.0)) > 0.0);
  // A quarter turn from the right to the bottom: 90 degrees clockwise.
  CHECK(approx(OrbitRoll::sweptDegrees(centre, QPointF(900.0, 300.0), QPointF(500.0, 700.0)), 90.0));
  // A move straight away from the centre sweeps nothing.
  CHECK(approx(OrbitRoll::sweptDegrees(centre, QPointF(800.0, 300.0), QPointF(950.0, 300.0)), 0.0));
  // The centre itself has no direction.
  CHECK(OrbitRoll::sweptDegrees(centre, centre, QPointF(900.0, 300.0)) == 0.0);
  CHECK(OrbitRoll::sweptDegrees(centre, QPointF(900.0, 300.0), centre) == 0.0);
}
} // namespace

int orbitRollTests() {
  bandTests();
  sweptTests();
  return failures;
}
MITCAD_UNIT_TEST(orbitRollTests);
