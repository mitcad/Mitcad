// SPDX-License-Identifier: MIT
// The Program Units a new CAM setup starts with (mitcad#3314,
// cam/CamProgramUnits.hpp): Inches in an inch or foot design, Millimeters
// in a millimetre, centimetre or metre design (and when no unit is known).
#include "UnitTests.hpp"
#include "cam/CamProgramUnits.hpp"

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_program_units.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int camProgramUnitsTests() {
  using mitcad::cam::programUnitsFor;
  CHECK(programUnitsFor(QStringLiteral("in")) == QStringLiteral("inches"));
  CHECK(programUnitsFor(QStringLiteral("ft")) == QStringLiteral("inches"));
  CHECK(programUnitsFor(QStringLiteral("mm")) == QStringLiteral("millimetres"));
  CHECK(programUnitsFor(QStringLiteral("cm")) == QStringLiteral("millimetres"));
  CHECK(programUnitsFor(QStringLiteral("m")) == QStringLiteral("millimetres"));
  CHECK(programUnitsFor(QString()) == QStringLiteral("millimetres"));
  // The unit Simulate's readouts are in (mitcad#6456); a setup without
  // chosen units writes millimetres.
  using mitcad::cam::programLengthUnit;
  CHECK(programLengthUnit(QStringLiteral("inches")) == QStringLiteral("in"));
  CHECK(programLengthUnit(QStringLiteral("millimetres")) == QStringLiteral("mm"));
  CHECK(programLengthUnit(QString()) == QStringLiteral("mm"));
  return failures;
}
MITCAD_UNIT_TEST(camProgramUnitsTests);
