// SPDX-License-Identifier: MIT
// Tangent Arc started partway along a curve (mitcad#6025): from the middle
// of a line, an arc, a circle and an ellipse the preview's arc starts at
// the clicked place, leaves along the curve's direction there in the sense
// toward its end (the shorter of the two arcs to it), chosen again as the
// end moves to the other side, and touches the curve there (its centre on
// the curve's normal). From a point on several curves (mitcad#6119) it
// leaves the one running nearest the way to its end. Plain plane geometry,
// as the tool draws it (DrawTools.cpp, curveStart and ArcTool::arcFor); the
// model's own arc is tested in core/model-tests/sketch-curves
// (sketch_tangent_arc_partway_6025_tests.rs), the tool itself in
// tools/ui-sketch-tangent-arc-partway-test.sh.
#include "UnitTests.hpp"
#include "sketch/LineArcs.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <optional>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "tangent_arc_partway.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::sketch::Curve2;
using mitcad::sketch::kPi;
using mitcad::sketch::V2;

bool same(double a, double b) { return std::abs(a - b) <= 1e-6 * std::max(1.0, std::abs(b)); }
bool same(const V2& a, const V2& b) { return same(a.x, b.x) && same(a.y, b.y); }

// The direction the arc runs at `p` (one of its ends), from `p` into it.
V2 leavingAt(const Curve2& arc, const V2& p) {
  using mitcad::sketch::dist;
  using mitcad::sketch::unit;
  if (dist(arc.startPoint(), p) < dist(arc.endPoint(), p)) {
    return unit(arc.tangent(arc.t0()));
  }
  return unit(arc.tangent(arc.t1())) * -1.0;
}

// The arc the tool previews from the click `click` on `curve` to `end`, as
// ArcTool::arcFor draws it for a start partway along a curve; `start` gets
// the place on the curve and `along` the curve's direction there.
std::optional<Curve2> partwayArc(const Curve2& curve, const V2& click, const V2& end, V2* start, V2* along) {
  using mitcad::sketch::alongCurveLeaving;
  using mitcad::sketch::tangentArc;
  double t = 0.0;
  *start = curve.nearest(click, &t);
  *along = curve.tangent(t);
  return tangentArc(*start, alongCurveLeaving(*along, *start, end), end);
}

// The arc starts at `start`, leaves along `along` (one sense or the
// other: `sense`), ends at `end`, sweeps less than half a turn and touches
// the curve there: its centre on the curve's normal at `start`.
void checkArc(const std::optional<Curve2>& arc, const V2& start, const V2& along, const V2& end, double sense,
              int line) {
  using mitcad::sketch::cross;
  using mitcad::sketch::sweep;
  using mitcad::sketch::unit;
  check(arc.has_value(), "the arc is made", line);
  if (!arc) {
    return;
  }
  const bool ends = (same(arc->startPoint(), start) && same(arc->endPoint(), end)) ||
                    (same(arc->endPoint(), start) && same(arc->startPoint(), end));
  check(ends, "the arc runs from the click to its end", line);
  check(same(leavingAt(*arc, start), unit(along) * sense), "the arc leaves along the curve toward its end", line);
  check(sweep(arc->start, arc->end) < kPi, "the shorter of the two arcs", line);
  check(std::abs(cross(unit(along), unit(arc->center - start))) > 1.0 - 1e-9, "its centre on the curve's normal",
        line);
}

void lineTests() {
  const Curve2 line = Curve2::line({0.0, 0.0}, {20.0, 0.0});
  V2 start;
  V2 along;
  // Ended ahead (+x) and up: leaves along +x, centre (8, 6.5).
  auto arc = partwayArc(line, {8.0, 0.0}, {14.0, 4.0}, &start, &along);
  CHECK(same(start, V2{8.0, 0.0}));
  checkArc(arc, start, along, {14.0, 4.0}, 1.0, __LINE__);
  CHECK(arc && same(arc->center, V2{8.0, 6.5}));
  // The end moved behind (-x): the sense turns round, still short.
  arc = partwayArc(line, {8.0, 0.0}, {2.0, 4.0}, &start, &along);
  checkArc(arc, start, along, {2.0, 4.0}, -1.0, __LINE__);
  // Below the line too.
  arc = partwayArc(line, {8.0, 0.0}, {12.0, -3.0}, &start, &along);
  checkArc(arc, start, along, {12.0, -3.0}, 1.0, __LINE__);
  // The end square across the line: the line's own sense (+x), a half turn.
  CHECK(same(mitcad::sketch::alongCurveLeaving({20.0, 0.0}, {8.0, 0.0}, {8.0, 5.0}), V2{20.0, 0.0}));
}

void arcTests() {
  // The upper half circle of radius 10 about the origin, counter-clockwise
  // (at its top it runs toward -x).
  const Curve2 upper = Curve2::arc({0.0, 0.0}, 10.0, 0.0, kPi);
  V2 start;
  V2 along;
  auto arc = partwayArc(upper, {0.0, 10.0}, {6.0, 14.0}, &start, &along);
  CHECK(same(start, V2{0.0, 10.0}));
  checkArc(arc, start, along, {6.0, 14.0}, -1.0, __LINE__);
  CHECK(arc && same(arc->center.x, 0.0));
  arc = partwayArc(upper, {0.0, 10.0}, {-6.0, 14.0}, &start, &along);
  checkArc(arc, start, along, {-6.0, 14.0}, 1.0, __LINE__);
  // Inside the arc: an arc touching it from within.
  arc = partwayArc(upper, {0.0, 10.0}, {3.0, 7.0}, &start, &along);
  checkArc(arc, start, along, {3.0, 7.0}, -1.0, __LINE__);
}

void circleTests() {
  const Curve2 circle = Curve2::circle({0.0, 0.0}, 10.0);
  V2 start;
  V2 along;
  // At (10, 0) the circle runs toward +y; ended down and out: -y.
  auto arc = partwayArc(circle, {10.0, 0.0}, {12.0, -6.0}, &start, &along);
  CHECK(same(start, V2{10.0, 0.0}));
  checkArc(arc, start, along, {12.0, -6.0}, -1.0, __LINE__);
  CHECK(arc && same(arc->center.y, 0.0));
  arc = partwayArc(circle, {10.0, 0.0}, {12.0, 6.0}, &start, &along);
  checkArc(arc, start, along, {12.0, 6.0}, 1.0, __LINE__);
}

void ellipseTests() {
  Curve2 ellipse;
  ellipse.type = Curve2::Type::Ellipse;
  ellipse.center = {0.0, 0.0};
  ellipse.radius = 20.0;
  ellipse.minor = 10.0;
  V2 start;
  V2 along;
  // At its top (0, 10) it runs level; ended up and to the right: +x.
  auto arc = partwayArc(ellipse, {0.0, 10.0}, {8.0, 16.0}, &start, &along);
  CHECK(same(start, V2{0.0, 10.0}));
  checkArc(arc, start, along, {8.0, 16.0}, along.x > 0.0 ? 1.0 : -1.0, __LINE__);
  CHECK(arc && same(arc->center.x, 0.0));
}

// A point on several curves partway along them (mitcad#6119).
void severalCurvesTests() {
  using mitcad::sketch::nearestAlong;
  const V2 at{-5.0, -25.0};
  // A level and an upright line crossing there: each to both its sides.
  const std::vector<V2> cross{{16.0, 0.0}, {0.0, 16.0}};
  CHECK(nearestAlong(cross, at, {3.0, -21.0}) == 0);
  CHECK(nearestAlong(cross, at, {-13.0, -21.0}) == 0);
  CHECK(nearestAlong(cross, at, {-9.0, -17.0}) == 1);
  CHECK(nearestAlong(cross, at, {-1.0, -33.0}) == 1);
  // The end at the point: the first.
  CHECK(nearestAlong(cross, at, at) == 0);
  // Curves running the same way, in either sense, count as one, the first.
  const std::vector<V2> touching{{1.0, 0.0}, {-3.0, 0.0}};
  CHECK(nearestAlong(touching, at, {-9.0, -24.0}) == 0);
  CHECK(nearestAlong(touching, at, {1.0, -24.0}) == 0);
  CHECK(nearestAlong({}, at, {0.0, 0.0}) == -1);
}

} // namespace

int tangentArcPartwayTests() {
  lineTests();
  arcTests();
  circleTests();
  ellipseTests();
  severalCurvesTests();
  return failures;
}
MITCAD_UNIT_TEST(tangentArcPartwayTests);
