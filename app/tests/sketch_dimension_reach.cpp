// SPDX-License-Identifier: MIT
// An angle dimension's value placed out of the view while its arc crosses
// the view (mitcad#2809, GitHub mitcad/Mitcad#872): the value goes on the
// arc's part in the view, at the middle of its longest piece there; a value
// placed in the view stays where it is, and so does one whose arc misses
// the view. The arc is the reported one: two lines meeting at 60 degrees
// at (11.16, 0) mm, its value placed about 77 mm above the sketch origin,
// so that its arc of 78.8 mm runs left of the profile, in view at this
// zoom, while the value is above the view.
//
// An arc dimension's value placed beyond its arc's sweep (mitcad#4437,
// GitHub mitcad/Mitcad#1541): the arc runs on from its nearer end to the
// value, beyond either end and in either turning of the sweep; a value
// within the sweep adds nothing; a value out of reach is drawn on the arc
// with its run-on.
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

double degrees(double d) { return d * kPi / 180.0; }

// The same direction, whatever whole turns lie between.
bool sameDirection(double a, double b) { return std::abs(std::remainder(a - b, 2.0 * kPi)) < 1e-9; }

// The run-on expected: from `from` to `to` (degrees, `to` unwrapped from
// `from`), leaving the start or the end.
bool runsOn(const std::optional<ArcRunOn>& run, double from, double to, bool atStart) {
  return run && sameDirection(run->from, degrees(from)) && std::abs(run->to - run->from - degrees(to - from)) < 1e-9 &&
         run->atStart == atStart;
}

void runOnTests() {
  // The reported angle: 75 degrees from a ray at 15 degrees to the vertical
  // one, its value left of the vertical ray at 120 degrees: the arc runs on
  // from its end at 90 degrees to 120.
  CHECK(runsOn(arcRunOn(degrees(15.0), degrees(75.0), degrees(120.0)), 90.0, 120.0, false));
  // Beyond the start: from 15 degrees back to -10.
  CHECK(runsOn(arcRunOn(degrees(15.0), degrees(75.0), degrees(-10.0)), 15.0, -10.0, true));
  CHECK(runsOn(arcRunOn(degrees(15.0), degrees(75.0), degrees(350.0)), 15.0, -10.0, true));
  // The same arc drawn the other way round (clockwise from the vertical
  // ray): the same run-ons, from the other ends.
  CHECK(runsOn(arcRunOn(degrees(90.0), degrees(-75.0), degrees(120.0)), 90.0, 120.0, true));
  CHECK(runsOn(arcRunOn(degrees(90.0), degrees(-75.0), degrees(-10.0)), 15.0, -10.0, false));
  // Far round the circle: from the nearer end, the shorter way.
  CHECK(runsOn(arcRunOn(degrees(15.0), degrees(75.0), degrees(200.0)), 90.0, 200.0, false));
  CHECK(runsOn(arcRunOn(degrees(15.0), degrees(75.0), degrees(280.0)), 15.0, -80.0, true));
  // An arc's sweep of 300 degrees (mitcad#3389), its value in the gap.
  CHECK(runsOn(arcRunOn(degrees(30.0), degrees(300.0), degrees(340.0)), 330.0, 340.0, false));
  CHECK(runsOn(arcRunOn(degrees(30.0), degrees(300.0), degrees(20.0)), 30.0, 20.0, true));
  // A value within the sweep or on an arrow, whatever whole turns its
  // direction carries: nothing more is drawn.
  CHECK(!arcRunOn(degrees(15.0), degrees(75.0), degrees(50.0)).has_value());
  CHECK(!arcRunOn(degrees(15.0), degrees(75.0), degrees(50.0 + 360.0)).has_value());
  CHECK(!arcRunOn(degrees(15.0), degrees(75.0), degrees(15.0)).has_value());
  CHECK(!arcRunOn(degrees(15.0), degrees(75.0), degrees(90.0)).has_value());
  CHECK(!arcRunOn(degrees(90.0), degrees(-75.0), degrees(50.0)).has_value());
  CHECK(!arcRunOn(degrees(30.0), degrees(300.0), degrees(180.0)).has_value());
  // A whole circle has no gap to run on in.
  CHECK(!arcRunOn(0.0, 2.0 * kPi, degrees(90.0)).has_value());
}

void runOnReachTests() {
  // The reported arc (210 to 150 degrees) with its value placed above the
  // view at 120 degrees, beyond its end: the arc runs on from 150 to 120
  // degrees.
  const std::optional<ArcRunOn> run = arcRunOn(degrees(210.0), degrees(-60.0), degrees(120.0));
  CHECK(runsOn(run, 150.0, 120.0, false));
  if (!run) {
    return;
  }
  QPolygonF whole;
  const double start = degrees(210.0);
  for (int i = 0; i <= 48; ++i) {
    const double angle = start + (run->to - start) * i / 48.0;
    whole << QPointF(kCorner.x() + kRadius * std::cos(angle), kCorner.y() - kRadius * std::sin(angle));
  }
  const QPointF placed(kCorner.x() + kRadius * std::cos(run->to), kCorner.y() - kRadius * std::sin(run->to));
  // Only the run-on (about 132 to 141 degrees) in reach: the value drawn
  // there, on the run-on, where the arc alone would leave it unreachable.
  const QRectF upper(150.0, 0.0, 300.0, 90.0);
  CHECK(!upper.contains(placed));
  CHECK(!valueInReach(reportedArc(), placed, upper).has_value());
  const std::optional<QPointF> at = valueInReach(whole, placed, upper);
  CHECK(at.has_value());
  if (at) {
    CHECK(upper.contains(*at));
    CHECK(onArc(*at));
  }
}

} // namespace

int sketchDimensionReachTests() {
  failures = 0;
  outsideTests();
  inViewTests();
  missedTests();
  longestTests();
  runOnTests();
  runOnReachTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchDimensionReachTests);
