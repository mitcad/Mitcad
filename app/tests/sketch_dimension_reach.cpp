// SPDX-License-Identifier: MIT
// An angle dimension's value placed out of the view while its arc crosses
// the view (mitcad#2809, GitHub mitcad/Mitcad#872): the value goes on the
// arc's part in the view, at the middle of its longest piece there; a value
// placed in the view stays where it is, and so does one whose arc misses
// the view. The arc is the reported one: two lines meeting at 60 degrees
// at (11.16, 0) mm, its value placed about 77 mm above the sketch origin,
// so that its arc of 78.8 mm runs left of the profile, in view at this
// zoom, while the value is above the view.
#include "UnitTests.hpp"
#include "sketch/DimensionReach.hpp"

#include <cmath>
#include <cstdio>
#include <optional>

#include <QLineF>
#include <QPointF>
#include <QPolygonF>
#include <QRectF>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_dimension_reach.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

constexpr double kPi = 3.14159265358979323846;

// A view of 900 x 700 pixels, 6 pixels per millimetre, the sketch origin
// at its middle, y up.
QPointF screen(double x, double y) { return QPointF(450.0 + 6.0 * x, 350.0 - 6.0 * y); }

const QRectF kView(0.0, 0.0, 900.0, 700.0);
// The overlay's reach: a value's middle this far inside the view.
const QRectF kReach = kView.adjusted(30.0, 10.0, -30.0, -10.0);

const QPointF kCorner = screen(11.160254, 0.0);
const double kRadius = 6.0 * 78.8;

// The reported angle's arc: from the first line reversed (210 degrees) to
// the second (150 degrees), in 32 pieces as the overlay draws it.
QPolygonF reportedArc() {
  QPolygonF arc;
  const double start = 210.0 * kPi / 180.0;
  const double span = -60.0 * kPi / 180.0;
  for (int i = 0; i <= 32; ++i) {
    const double angle = start + span * i / 32.0;
    arc << QPointF(kCorner.x() + kRadius * std::cos(angle), kCorner.y() - kRadius * std::sin(angle));
  }
  return arc;
}

bool onArc(const QPointF& p) { return std::abs(QLineF(kCorner, p).length() - kRadius) < 0.5; }

void outsideTests() {
  // The placed value above the view: drawn on the arc, at its middle (the
  // whole arc is in the view), in reach.
  const QPointF placed = screen(-3.667783, 77.370369);
  CHECK(!kView.contains(placed));
  const std::optional<QPointF> at = valueInReach(reportedArc(), placed, kReach);
  CHECK(at.has_value());
  if (at) {
    CHECK(kReach.contains(*at));
    CHECK(onArc(*at));
    CHECK(QLineF(*at, screen(11.160254 - 78.8, 0.0)).length() < 0.5);
  }
  // Only the arc's lower part in reach: the middle of that part.
  const QRectF lower(0.0, 400.0, 900.0, 290.0);
  const std::optional<QPointF> low = valueInReach(reportedArc(), placed, lower);
  CHECK(low.has_value());
  if (low) {
    CHECK(lower.contains(*low));
    CHECK(onArc(*low));
    CHECK(low->y() > 401.0);
    CHECK(low->y() < reportedArc().first().y() - 1.0);
  }
  // A value placed beside the view (left of it) moves just the same.
  CHECK(valueInReach(reportedArc(), QPointF(-200.0, 350.0), kReach).has_value());
}

void inViewTests() {
  // A value placed in reach stays where it was placed, also beside its arc.
  CHECK(!valueInReach(reportedArc(), screen(-60.0, 0.0), kReach).has_value());
  CHECK(!valueInReach(reportedArc(), screen(0.0, 0.0), kReach).has_value());
  // A value placed in the view's margin, out of reach, comes onto the arc.
  CHECK(valueInReach(reportedArc(), QPointF(450.0, 4.0), kReach).has_value());
}

void missedTests() {
  // The arc wholly out of the view: the value stays where it was placed.
  const QRectF right(600.0, 0.0, 300.0, 700.0);
  CHECK(!valueInReach(reportedArc(), screen(-3.667783, 77.370369), right).has_value());
  // No room in the view (a view smaller than a value): as placed.
  CHECK(!valueInReach(reportedArc(), screen(-3.667783, 77.370369), QRectF(10.0, 10.0, -5.0, 20.0)).has_value());
  CHECK(!valueInReach(QPolygonF(), screen(-3.667783, 77.370369), kReach).has_value());
}

void longestTests() {
  // A path that leaves the reach and comes back: the middle of its longer
  // piece in reach, (175, 0) to (200, 50) and on to (500, 50).
  QPolygonF path;
  path << QPointF(0.0, 50.0) << QPointF(100.0, 50.0) << QPointF(150.0, -50.0) << QPointF(200.0, 50.0)
       << QPointF(500.0, 50.0);
  const QRectF reach(0.0, 0.0, 600.0, 100.0);
  const std::optional<QPointF> at = valueInReach(path, QPointF(300.0, 300.0), reach);
  CHECK(at.has_value());
  if (at) {
    const double second = std::hypot(25.0, 50.0) + 300.0;
    CHECK(std::abs(at->x() - (200.0 + second / 2.0 - std::hypot(25.0, 50.0))) < 1e-6);
    CHECK(std::abs(at->y() - 50.0) < 1e-6);
  }
}

} // namespace

int sketchDimensionReachTests() {
  failures = 0;
  outsideTests();
  inViewTests();
  missedTests();
  longestTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchDimensionReachTests);
