// SPDX-License-Identifier: MIT
// A value box squeezed between two dots goes out sideways (mitcad#7196,
// framework/ClearBeside.hpp).
#include "UnitTests.hpp"
#include "framework/ClearBeside.hpp"

#include <QRectF>

#include <cstdio>
#include <optional>
#include <vector>

namespace {

int failures = 0;

#define CHECK(condition)                                                                                               \
  do {                                                                                                                 \
    if (!(condition)) {                                                                                                \
      std::fprintf(stderr, "clear_beside.cpp:%d: %s\n", __LINE__, #condition);                                         \
      ++failures;                                                                                                      \
    }                                                                                                                  \
  } while (false)

} // namespace

int clearBesideTests() {
  failures = 0;
  using mitcad::clearBeside;
  const QRectF area(0, 0, 400, 300);
  const QRectF box(100, 100, 60, 24);
  // A dot over it and one under it, both reaching into it: past the right
  // edge of the one that reaches further, 125, and half a pixel.
  const std::vector<QRectF> dots{QRectF(90, 80, 26, 26), QRectF(95, 118, 30, 26)};
  CHECK(clearBeside(box, dots, area) == std::optional<QRectF>(QRectF(125.5, 100, 60, 24)));
  // Another box there: left of the dots is the shorter way then.
  std::vector<QRectF> more = dots;
  more.emplace_back(150, 90, 60, 40);
  CHECK(clearBeside(box, more, area) == std::optional<QRectF>(QRectF(29.5, 100, 60, 24)));
  // No room on the left: past the other box; none on either side: unset.
  CHECK(clearBeside(box, more, QRectF(40, 0, 360, 300)) == std::optional<QRectF>(QRectF(210.5, 100, 60, 24)));
  CHECK(!clearBeside(box, more, QRectF(40, 0, 200, 300)));
  // Clear already: where it is.
  CHECK(clearBeside(box, {QRectF(0, 0, 50, 50)}, area) == std::optional<QRectF>(box));
  return failures;
}
MITCAD_UNIT_TEST(clearBesideTests);
