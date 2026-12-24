// SPDX-License-Identifier: MIT
// The arcs of the sketch Line tool's drag (mitcad#1393): a drag along the
// curve (within 45 degrees of the way it leaves its end) draws a tangent
// arc, one across or back a normal arc, from a curve that takes one; a
// normal arc leaves the end square to the curve on the end's side, its
// centre on the curve's line; typed radius and sweep place the arc's end.
#include "UnitTests.hpp"
#include "sketch/LineArcs.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <optional>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "line_arcs.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::sketch::Curve2;
using mitcad::sketch::kPi;
using mitcad::sketch::LineArcKind;
using mitcad::sketch::V2;

bool same(double a, double b) { return std::abs(a - b) <= 1e-9 * std::max(1.0, std::abs(b)); }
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

void kindTests() {
  using mitcad::sketch::lineArcKind;
  const V2 along{1.0, 0.0};
  CHECK(lineArcKind(along, {1.0, 0.3}, true) == LineArcKind::Tangent);
  CHECK(lineArcKind(along, {1.0, -0.9}, true) == LineArcKind::Tangent);
  CHECK(lineArcKind(along, {0.3, 1.0}, true) == LineArcKind::Normal);
  CHECK(lineArcKind(along, {0.3, -1.0}, true) == LineArcKind::Normal);
  // Back over the curve: normal too.
  CHECK(lineArcKind(along, {-1.0, 0.1}, true) == LineArcKind::Normal);
  // 45 degrees is the boundary.
  CHECK(lineArcKind(along, {1.0, 0.99}, true) == LineArcKind::Tangent);
  CHECK(lineArcKind(along, {1.0, 1.01}, true) == LineArcKind::Normal);
  // A curve that takes no normal arc (a spline): always tangent.
  CHECK(lineArcKind(along, {0.0, 1.0}, false) == LineArcKind::Tangent);
  // Leaving at an angle: measured from that direction, any length.
  const V2 diagonal{3.0, 3.0};
  CHECK(lineArcKind(diagonal, {1.0, 5.0}, true) == LineArcKind::Tangent);
  CHECK(lineArcKind(diagonal, {-5.0, 5.0}, true) == LineArcKind::Normal);
}

void arcTests() {
  using mitcad::sketch::dot;
  using mitcad::sketch::lineArc;
  using mitcad::sketch::lineArcDirection;
  const V2 start{10.0, 0.0};
  const V2 along{1.0, 0.0};
  // Tangent: leaves along the line, centre beside it.
  const auto tangent = lineArc(LineArcKind::Tangent, start, along, {20.0, 10.0});
  CHECK(tangent.has_value());
  if (tangent) {
    CHECK(same(tangent->center, V2{10.0, 10.0}));
    CHECK(same(tangent->radius, 10.0));
    CHECK(same(leavingAt(*tangent, start), along));
  }
  // Normal: leaves square to the line toward the end's side, its centre on
  // the line, as `sketch.arc` with `normal` makes it.
  const auto up = lineArc(LineArcKind::Normal, start, along, {15.0, 5.0});
  CHECK(up.has_value());
  if (up) {
    CHECK(same(up->center, V2{15.0, 0.0}));
    CHECK(same(up->radius, 5.0));
    CHECK(same(leavingAt(*up, start), V2{0.0, 1.0}));
    CHECK(same(dot(leavingAt(*up, start), along), 0.0));
  }
  const auto down = lineArc(LineArcKind::Normal, start, along, {15.0, -5.0});
  CHECK(down.has_value());
  if (down) {
    CHECK(same(down->center, V2{15.0, 0.0}));
    CHECK(same(leavingAt(*down, start), V2{0.0, -1.0}));
  }
  CHECK(same(lineArcDirection(LineArcKind::Normal, along, start, {12.0, -3.0}), V2{0.0, -1.0}));
  CHECK(same(lineArcDirection(LineArcKind::Tangent, along, start, {12.0, -3.0}), along));
  // Straight: none (a tangent arc straight ahead, a normal one straight
  // across).
  CHECK(!lineArc(LineArcKind::Tangent, start, along, {30.0, 0.0}).has_value());
  CHECK(!lineArc(LineArcKind::Normal, start, along, {10.0, 8.0}).has_value());
}

void endTests() {
  using mitcad::sketch::dist;
  using mitcad::sketch::lineArcEnd;
  using mitcad::sketch::tangentArc;
  const V2 start{0.0, 0.0};
  const V2 along{1.0, 0.0};
  // Nothing typed: the cursor.
  CHECK(same(lineArcEnd(start, along, {3.0, 8.0}, std::nullopt, std::nullopt), V2{3.0, 8.0}));
  // A radius: on that circle, on the cursor's side, toward the cursor.
  const V2 onCircle = lineArcEnd(start, along, {3.0, 8.0}, 5.0, std::nullopt);
  CHECK(same(dist(onCircle, V2{0.0, 5.0}), 5.0));
  const auto arc = tangentArc(start, along, onCircle);
  CHECK(arc.has_value() && same(arc->radius, 5.0));
  const V2 below = lineArcEnd(start, along, {3.0, -8.0}, 5.0, std::nullopt);
  CHECK(same(dist(below, V2{0.0, -5.0}), 5.0));
  // A radius and a sweep: exactly there, round either way.
  CHECK(same(lineArcEnd(start, along, {3.0, 8.0}, 5.0, kPi / 2.0), V2{5.0, 5.0}));
  CHECK(same(lineArcEnd(start, along, {3.0, -8.0}, 5.0, kPi / 2.0), V2{5.0, -5.0}));
  CHECK(same(lineArcEnd(start, along, {3.0, 8.0}, 5.0, kPi), V2{0.0, 10.0}));
  // A sweep alone: the chord at half the sweep, as long as the cursor
  // reaches along it.
  const V2 quarter = lineArcEnd(start, along, {10.0, 0.0}, std::nullopt, kPi / 2.0);
  CHECK(same(quarter, V2{5.0, 5.0}));
  const auto swept = tangentArc(start, along, quarter);
  CHECK(swept.has_value() && same(swept->radius, 5.0));
}

// A normal arc whose typed sweep is 180 degrees or more (mitcad#1608): its
// end lies behind the curve, on the other side than the cursor, and the
// arc still leaves toward the cursor's side and sweeps as typed.
void sweepTests() {
  using mitcad::sketch::lineArc;
  using mitcad::sketch::lineArcDirection;
  using mitcad::sketch::lineArcEnd;
  using mitcad::sketch::sweep;
  const V2 start{0.0, 0.0};
  const V2 along{1.0, 0.0};
  const V2 above{3.0, 5.0};
  const V2 below{3.0, -5.0};
  // Radius 10 and 270 degrees with the cursor above: round (10, 0) to
  // (10, -10), below the line.
  const V2 up = lineArcDirection(LineArcKind::Normal, along, start, above);
  CHECK(same(up, V2{0.0, 1.0}));
  const V2 end = lineArcEnd(start, up, above, 10.0, 1.5 * kPi);
  CHECK(same(end, V2{10.0, -10.0}));
  const auto arc = lineArc(LineArcKind::Normal, start, along, end, above);
  CHECK(arc.has_value());
  if (arc) {
    CHECK(same(arc->center, V2{10.0, 0.0}));
    CHECK(same(arc->radius, 10.0));
    CHECK(same(sweep(arc->start, arc->end), 1.5 * kPi));
    CHECK(same(leavingAt(*arc, start), V2{0.0, 1.0}));
  }
  // From the end's side alone it would be the quarter leaving downward.
  const auto quarter = lineArc(LineArcKind::Normal, start, along, end);
  CHECK(quarter.has_value() && same(sweep(quarter->start, quarter->end), kPi / 2.0));
  // Half a turn: the end on the line's own line, the side the cursor's,
  // above or below.
  for (const V2& cursor : {above, below}) {
    const V2 direction = lineArcDirection(LineArcKind::Normal, along, start, cursor);
    const V2 half = lineArcEnd(start, direction, cursor, 10.0, kPi);
    CHECK(same(half, V2{20.0, 0.0}));
    const auto halfArc = lineArc(LineArcKind::Normal, start, along, half, cursor);
    CHECK(halfArc.has_value());
    if (halfArc) {
      CHECK(std::abs(sweep(halfArc->start, halfArc->end) - kPi) <= 1e-9);
      CHECK(same(leavingAt(*halfArc, start), V2{0.0, cursor.y > 0.0 ? 1.0 : -1.0}));
    }
  }
}

// A Tangent Arc from a point where two arcs meet (mitcad#6010, cloud report
// #2323): the first arc goes on past the joint down and to the right, the
// second up and to the left. An arc ended on either side continues the
// curve on that side, a short arc leaving along it, instead of always the
// first curve (a near full turn round for an end on the left).
void nearestLeavingTests() {
  using mitcad::sketch::nearestLeaving;
  using mitcad::sketch::sweep;
  using mitcad::sketch::tangentArc;
  using mitcad::sketch::unit;
  const V2 joint{35.0, 20.0};
  const std::vector<V2> leaving{unit(V2{0.956, -0.293}), unit(V2{-0.956, 0.293})};
  // Ended to the left, below and above the joint's height: the second.
  for (const V2& end : {V2{-20.0, 0.0}, V2{0.0, 45.0}}) {
    const int chosen = nearestLeaving(leaving, joint, end);
    CHECK(chosen == 1);
    const auto arc = tangentArc(joint, leaving[1], end);
    CHECK(arc.has_value());
    if (arc) {
      CHECK(same(leavingAt(*arc, joint), leaving[1]));
      CHECK(sweep(arc->start, arc->end) < kPi / 2.0);
    }
    // The first curve's arc to the same end: nearly a full turn round.
    const auto loop = tangentArc(joint, leaving[0], end);
    CHECK(loop.has_value() && sweep(loop->start, loop->end) > kPi);
  }
  // Ended to the right: the first, as before.
  const V2 right{70.0, 0.0};
  CHECK(nearestLeaving(leaving, joint, right) == 0);
  const auto arc = tangentArc(joint, leaving[0], right);
  CHECK(arc.has_value() && same(leavingAt(*arc, joint), leaving[0]) && sweep(arc->start, arc->end) < kPi / 2.0);
  // The cursor on the joint: the first.
  CHECK(nearestLeaving(leaving, joint, joint) == 0);
  // Curves leaving the same way (held tangent to each other) count as one,
  // the first of them, whichever is a hair nearer.
  const std::vector<V2> same3{V2{-1.0, 0.0}, V2{1.0, 0.0}, unit(V2{1.0, 1e-9})};
  CHECK(nearestLeaving(same3, V2{0.0, 0.0}, V2{10.0, 1.0}) == 1);
  // One curve: kept whatever the end, also behind it.
  const std::vector<V2> one{V2{1.0, 0.0}};
  CHECK(nearestLeaving(one, V2{0.0, 0.0}, V2{-10.0, 1.0}) == 0);
  CHECK(nearestLeaving({}, V2{0.0, 0.0}, V2{1.0, 0.0}) == -1);
}

} // namespace

int lineArcsTests() {
  kindTests();
  arcTests();
  endTests();
  sweepTests();
  nearestLeavingTests();
  return failures;
}
MITCAD_UNIT_TEST(lineArcsTests);
