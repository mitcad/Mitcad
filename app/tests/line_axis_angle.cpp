// SPDX-License-Identifier: MIT
// The angle dimension of a typed Angle of a Line chain's first line
// (mitcad#3598): from the sketch's x axis to the line, the typed angle above
// the axis and 360 degrees less it below, in every quadrant; none along an
// axis (Horizontal or Vertical holds those); a number becomes the angle
// measured, a formula is turned so that its parameters still drive the
// line, and a typed name for the parameter is kept.
#include "UnitTests.hpp"
#include "sketch/LineAxisAngle.hpp"

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <optional>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "line_axis_angle.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::sketch::axisAngleDimension;
using mitcad::sketch::AxisAngleDimension;

constexpr double kPiValue = 3.14159265358979323846;

double rad(double degrees) { return degrees * kPiValue / 180.0; }

bool same(double a, double b) { return std::abs(a - b) <= 1e-12; }

// The dimension of `degrees` typed as `text`: its value in degrees and its
// expression.
bool gives(double degrees, const QString& text, double valueDegrees, const QString& expression) {
  const std::optional<AxisAngleDimension> d = axisAngleDimension(rad(degrees), text);
  if (!d) {
    std::fprintf(stderr, "line_axis_angle.cpp: no dimension for %g deg (%s)\n", degrees, qPrintable(text));
    return false;
  }
  if (!same(d->value, rad(valueDegrees)) || d->expression != expression) {
    std::fprintf(stderr, "line_axis_angle.cpp: %g deg (%s) gave %.15g deg (%s)\n", degrees, qPrintable(text),
                 d->value * 180.0 / kPiValue, qPrintable(d->expression));
    return false;
  }
  return true;
}

void quadrantTests() {
  // The reported case: 30 degrees above the axis, as typed.
  CHECK(gives(30.0, QStringLiteral("30 deg"), 30.0, QStringLiteral("30 deg")));
  // Each quadrant: the sector from +x to the line, below the axis measured
  // the other way round.
  CHECK(gives(120.0, QStringLiteral("120 deg"), 120.0, QStringLiteral("120 deg")));
  CHECK(gives(225.0, QStringLiteral("225 deg"), 135.0, QStringLiteral("135 deg")));
  CHECK(gives(300.0, QStringLiteral("300"), 60.0, QStringLiteral("60 deg")));
  // Negative angles and more than a turn: the same directions.
  CHECK(gives(-30.0, QStringLiteral("-30 deg"), 30.0, QStringLiteral("30 deg")));
  CHECK(gives(-225.0, QStringLiteral("-225 deg"), 135.0, QStringLiteral("135 deg")));
  CHECK(gives(390.0, QStringLiteral("390 deg"), 30.0, QStringLiteral("30 deg")));
  CHECK(gives(-400.0, QStringLiteral("-400 deg"), 40.0, QStringLiteral("40 deg")));
  // Another unit as typed.
  CHECK(gives(0.5 * 180.0 / kPiValue, QStringLiteral("0.5 rad"), 0.5 * 180.0 / kPiValue, QStringLiteral("0.5 rad")));
  // Every value lies strictly between 0 and 180 degrees.
  for (int degrees = -719; degrees <= 719; ++degrees) {
    const auto d = axisAngleDimension(rad(degrees), QStringLiteral("x"));
    if (degrees % 90 == 0) {
      CHECK(!d.has_value());
    } else {
      CHECK(d.has_value() && d->value > 0.0 && d->value < kPiValue);
    }
  }
}

void axisTests() {
  // Along an axis: Horizontal or Vertical, no angle dimension.
  for (const double degrees : {0.0, 90.0, 180.0, 270.0, 360.0, -90.0, -180.0}) {
    CHECK(!axisAngleDimension(rad(degrees), QStringLiteral("0 deg")).has_value());
  }
  CHECK(!axisAngleDimension(rad(90.0) + 1e-12, QStringLiteral("a")).has_value());
  CHECK(axisAngleDimension(rad(90.0) + 1e-6, QStringLiteral("a")).has_value());
  CHECK(!axisAngleDimension(std::nan(""), QStringLiteral("a")).has_value());
}

void formulaTests() {
  // Above the axis: the formula itself.
  CHECK(gives(30.0, QStringLiteral("d2"), 30.0, QStringLiteral("d2")));
  CHECK(gives(60.0, QStringLiteral("d2 * 2"), 60.0, QStringLiteral("d2 * 2")));
  // Below the axis: 360 degrees less it.
  CHECK(gives(330.0, QStringLiteral("a"), 30.0, QStringLiteral("360 deg - a")));
  CHECK(gives(300.0, QStringLiteral("d2 * 10"), 60.0, QStringLiteral("360 deg - (d2 * 10)")));
  // A negative formula: its sign reversed, and back.
  CHECK(gives(-30.0, QStringLiteral("-d2"), 30.0, QStringLiteral("d2")));
  CHECK(gives(-60.0, QStringLiteral("d2 * 2"), 60.0, QStringLiteral("-(d2 * 2)")));
  CHECK(gives(-60.0, QStringLiteral("-(d2 * 2)"), 60.0, QStringLiteral("d2 * 2")));
  CHECK(gives(-30.0, QStringLiteral("a"), 30.0, QStringLiteral("-a")));
  // Less than -180 degrees: a turn added.
  CHECK(gives(-200.0, QStringLiteral("b - 20 deg"), 160.0, QStringLiteral("360 deg + (b - 20 deg)")));
  // More than a turn: the angle measured.
  CHECK(gives(400.0, QStringLiteral("c * 2"), 40.0, QStringLiteral("40 deg")));
}

void nameTests() {
  // A typed name for the parameter stays before the value.
  CHECK(gives(30.0, QStringLiteral("a1 = 30 deg"), 30.0, QStringLiteral("a1 = 30 deg")));
  CHECK(gives(225.0, QStringLiteral("a1 = 225 deg"), 135.0, QStringLiteral("a1 = 135 deg")));
  CHECK(gives(225.0, QStringLiteral("a1 = x"), 135.0, QStringLiteral("a1 = 360 deg - x")));
  CHECK(gives(-30.0, QStringLiteral("a1 = -d2"), 30.0, QStringLiteral("a1 = d2")));
}

} // namespace

int lineAxisAngleTests() {
  failures = 0;
  quadrantTests();
  axisTests();
  formulaTests();
  nameTests();
  return failures;
}
MITCAD_UNIT_TEST(lineAxisAngleTests);
