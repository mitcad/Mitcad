// SPDX-License-Identifier: MIT
// The pick at a line's or arc's middle in the constraint tools
// (mitcad#3403, mitcad#4629, GitHub mitcad/Mitcad#1605;
// sketch/MiddlePick.hpp), where both the curve and its midpoint are taken:
// - Coincident takes the midpoint, also as its second pick, after which the
//   curve would complete it (an end point, then a line's middle; a
//   midpoint, then another line's middle);
// - Horizontal/Vertical's line picked first, which completes it alone, is
//   the line; after a point the midpoint;
// - Symmetry's last pick, which completes it, is the line to mirror about;
//   its first two picks the midpoint.
#include "UnitTests.hpp"

#include <cstdio>

#include <QString>

#include "sketch/MiddlePick.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_middle_pick.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::sketch::middlePicksCurve;

} // namespace

int sketchMiddlePickTests() {
  failures = 0;
  const QString coincident = QStringLiteral("coincident");
  const QString horizontalVertical = QStringLiteral("horizontal_vertical");
  const QString symmetric = QStringLiteral("symmetric");

  // Coincident: the midpoint as the first pick and as the second, which
  // the curve would complete (GitHub mitcad/Mitcad#1605).
  CHECK(!middlePicksCurve(coincident, false));
  CHECK(!middlePicksCurve(coincident, true));

  // Horizontal/Vertical: a line first is the line (mitcad#3403); after a
  // point its midpoint.
  CHECK(middlePicksCurve(horizontalVertical, true));
  CHECK(!middlePicksCurve(horizontalVertical, false));

  // Symmetry: the last pick is the line to mirror about; the first two
  // picks the midpoint.
  CHECK(middlePicksCurve(symmetric, true));
  CHECK(!middlePicksCurve(symmetric, false));

  return failures;
}
MITCAD_UNIT_TEST(sketchMiddlePickTests);
