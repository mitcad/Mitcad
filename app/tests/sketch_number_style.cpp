// SPDX-License-Identifier: MIT
// New-design sketch display (mitcad#3618). The readouts' texts
// (sketch/SketchLengthText.hpp) with trailing zeros trimmed: rounded to at
// most the places, then without the zeros at the end and without the
// point when nothing is left after it (25, 12.5, 12.25, 30.25), rounded
// values (12.255 at two), negative values and never a negative zero.
#include "UnitTests.hpp"
#include "sketch/SketchLengthText.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_number_style.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;

double radians(double degrees) { return degrees * kPi / 180.0; }

void trimmedTests() {
  using namespace mitcad::sketch;
  const NumberStyle two(2, true);
  // Whole, fractional and rounded values, as the report asks for.
  CHECK(lengthText(25.0, 1.0, two) == QStringLiteral("25"));
  CHECK(lengthText(12.5, 1.0, two) == QStringLiteral("12.5"));
  CHECK(lengthText(12.25, 1.0, two) == QStringLiteral("12.25"));
  CHECK(lengthText(12.2549, 1.0, two) == QStringLiteral("12.25"));
  CHECK(lengthText(12.999, 1.0, two) == QStringLiteral("13"));
  CHECK(lengthText(100.0, 1.0, two) == QStringLiteral("100"));
  CHECK(lengthText(0.5, 1.0, two) == QStringLiteral("0.5"));
  CHECK(lengthText(0.0, 1.0, two) == QStringLiteral("0"));
  // Negative values keep their sign; a value that rounds to zero has none.
  CHECK(lengthText(-12.5, 1.0, two) == QStringLiteral("-12.5"));
  CHECK(lengthText(-25.0, 1.0, two) == QStringLiteral("-25"));
  CHECK(lengthText(-0.004, 1.0, two) == QStringLiteral("0"));
  CHECK(lengthText(-0.006, 1.0, two) == QStringLiteral("-0.01"));
  // Rounded after the conversion: 12.7 mm is half an inch.
  CHECK(lengthText(12.7, 25.4, two) == QStringLiteral("0.5"));
  CHECK(lengthText(25.4, 25.4, NumberStyle(4, true)) == QStringLiteral("1"));
  // The most places with trimming.
  CHECK(lengthText(1.5, 1.0, NumberStyle(12, true)) == QStringLiteral("1.5"));
  // Zero places: whole numbers, trimmed or not.
  CHECK(lengthText(12.4, 1.0, NumberStyle(0, true)) == QStringLiteral("12"));
  CHECK(lengthText(12.4, 1.0, NumberStyle(0, false)) == QStringLiteral("12"));
  // Angles: 30.25° at two trimmed, 90° whole, a tiny negative is 0.
  CHECK(angleNumberText(radians(30.25), two) == QStringLiteral("30.25"));
  CHECK(angleNumberText(radians(90.0), two) == QStringLiteral("90"));
  CHECK(angleNumberText(radians(45.5), two) == QStringLiteral("45.5"));
  CHECK(angleNumberText(-1e-9, two) == QStringLiteral("0"));
  CHECK(angleNumberText(radians(-30.25), two) == QStringLiteral("-30.25"));
}

} // namespace

int sketchNumberStyleTests() {
  trimmedTests();
  return failures;
}

MITCAD_UNIT_TEST(sketchNumberStyleTests);
