// SPDX-License-Identifier: MIT
// The feedback diagnostics' Window line (mitcad#2923, report/ReportText):
// the device pixel ratio the window draws at, fractional as it is (1.35 at
// a system scale of 135 %), whole at integer scales.
#include "UnitTests.hpp"
#include "report/ReportText.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "report_window_line.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::report::windowDiagnosticsLine;

void fractionalTests() {
  // The reported setup: a system scale of 135 %, as the window draws
  // (162/120, the fractional-scale protocol's steps of 1/120).
  CHECK(windowDiagnosticsLine(QStringLiteral("floating"), 1422, 800, 162.0 / 120.0) ==
        QStringLiteral("Window: floating layout, 1422 x 800, device pixel ratio 1.35"));
  CHECK(windowDiagnosticsLine(QStringLiteral("docked"), 1280, 720, 1.25) ==
        QStringLiteral("Window: docked layout, 1280 x 720, device pixel ratio 1.25"));
  CHECK(windowDiagnosticsLine(QStringLiteral("floating"), 1280, 720, 1.5) ==
        QStringLiteral("Window: floating layout, 1280 x 720, device pixel ratio 1.5"));
  // A value that is not a round step: three decimals at most.
  CHECK(windowDiagnosticsLine(QStringLiteral("floating"), 900, 600, 4.0 / 3.0) ==
        QStringLiteral("Window: floating layout, 900 x 600, device pixel ratio 1.333"));
  // A ratio a hair off a round value, as floating point may give it.
  CHECK(windowDiagnosticsLine(QStringLiteral("floating"), 900, 600, 1.3499999999) ==
        QStringLiteral("Window: floating layout, 900 x 600, device pixel ratio 1.35"));
}

void integerTests() {
  CHECK(windowDiagnosticsLine(QStringLiteral("floating"), 1920, 1080, 1.0) ==
        QStringLiteral("Window: floating layout, 1920 x 1080, device pixel ratio 1"));
  CHECK(windowDiagnosticsLine(QStringLiteral("docked"), 1440, 900, 2.0) ==
        QStringLiteral("Window: docked layout, 1440 x 900, device pixel ratio 2"));
  CHECK(windowDiagnosticsLine(QStringLiteral("floating"), 1280, 720, 3.0) ==
        QStringLiteral("Window: floating layout, 1280 x 720, device pixel ratio 3"));
}

} // namespace

int reportWindowLineTests() {
  failures = 0;
  fractionalTests();
  integerTests();
  return failures;
}
MITCAD_UNIT_TEST(reportWindowLineTests);
