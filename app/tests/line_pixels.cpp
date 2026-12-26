// SPDX-License-Identifier: MIT
// The pixels a UI test step reads across a line (framework/LinePixels.hpp):
// the point's own and its neighbours, none left out between them where the
// point lies a rounding error off a pixel's border.
#include "UnitTests.hpp"
#include "framework/LinePixels.hpp"

#include <array>
#include <cmath>
#include <cstdio>

#include <QPoint>
#include <QPointF>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "line_pixels.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

void neighboursOfAPixel() {
  const std::array<QPoint, 3> beside = pixelsAcrossLine(QPointF(100.4, 50.6), QPointF(1.0, 0.0));
  CHECK(beside[0] == QPoint(100, 50));
  CHECK(beside[1] == QPoint(99, 50));
  CHECK(beside[2] == QPoint(101, 50));
  const std::array<QPoint, 3> above = pixelsAcrossLine(QPointF(100.4, 50.6), QPointF(0.0, -1.0));
  CHECK(above[0] == QPoint(100, 50));
  CHECK(above[1] == QPoint(100, 51));
  CHECK(above[2] == QPoint(100, 49));
}

// A line in the middle of a view 1024 pixels wide, its place computed just
// below 512: one more than that is 513 in a double.
void borderOfAPixel() {
  const double below = std::nextafter(512.0, 0.0);
  const double above = std::nextafter(512.0, 1024.0);
  for (const double place : {below, 512.0, above}) {
    const std::array<QPoint, 3> beside = pixelsAcrossLine(QPointF(place, 20.5), QPointF(1.0, 0.0));
    CHECK(beside[0] == QPoint(512, 20));
    CHECK(beside[1] == QPoint(511, 20));
    CHECK(beside[2] == QPoint(513, 20));
    const std::array<QPoint, 3> down = pixelsAcrossLine(QPointF(20.5, place), QPointF(0.0, 1.0));
    CHECK(down[0] == QPoint(20, 512));
    CHECK(down[1] == QPoint(20, 511));
    CHECK(down[2] == QPoint(20, 513));
  }
}

} // namespace

int linePixelsTests() {
  failures = 0;
  neighboursOfAPixel();
  borderOfAPixel();
  return failures;
}
MITCAD_UNIT_TEST(linePixelsTests);
