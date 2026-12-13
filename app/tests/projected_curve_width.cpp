// SPDX-License-Identifier: MIT
// Preferences › Sketch › Projected line width (mitcad#4536): Thin by
// default; kept in the settings (sketch/projectedLineWidth) and read back,
// an unknown value Thin; the ids round trip; the widths in logical pixels
// as Constrained line width's, Thin as wide as the other curves, Thin under
// Normal under Thick.
#include "UnitTests.hpp"
#include "view/ProjectedCurveWidth.hpp"

#include <cstdio>

#include <QSettings>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "projected_curve_width.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int projectedCurveWidthTests() {
  using mitcad::ProjectedLineWidth;
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings settings(directory.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);

  // The default: Thin, as the projected curves were drawn before.
  CHECK(mitcad::loadProjectedLineWidth(settings) == ProjectedLineWidth::Thin);

  // Kept and read back under its key.
  for (const ProjectedLineWidth width :
       {ProjectedLineWidth::Thick, ProjectedLineWidth::Normal, ProjectedLineWidth::Thin}) {
    mitcad::storeProjectedLineWidth(settings, width);
    settings.sync();
    CHECK(mitcad::loadProjectedLineWidth(settings) == width);
  }
  mitcad::storeProjectedLineWidth(settings, ProjectedLineWidth::Thick);
  settings.sync();
  CHECK(settings.value(QStringLiteral("sketch/projectedLineWidth")).toString() == QStringLiteral("thick"));
  mitcad::storeProjectedLineWidth(settings, ProjectedLineWidth::Normal);
  CHECK(settings.value(QStringLiteral("sketch/projectedLineWidth")).toString() == QStringLiteral("normal"));
  mitcad::storeProjectedLineWidth(settings, ProjectedLineWidth::Thin);
  CHECK(settings.value(QStringLiteral("sketch/projectedLineWidth")).toString() == QStringLiteral("thin"));

  // Unknown values are the default.
  settings.setValue(QStringLiteral("sketch/projectedLineWidth"), QStringLiteral("huge"));
  CHECK(mitcad::loadProjectedLineWidth(settings) == ProjectedLineWidth::Thin);
  settings.setValue(QStringLiteral("sketch/projectedLineWidth"), 4);
  CHECK(mitcad::loadProjectedLineWidth(settings) == ProjectedLineWidth::Thin);

  // The ids round trip.
  for (const ProjectedLineWidth width :
       {ProjectedLineWidth::Thin, ProjectedLineWidth::Normal, ProjectedLineWidth::Thick}) {
    CHECK(mitcad::projectedLineWidthFromId(mitcad::projectedLineWidthId(width)) == width);
  }
  CHECK(!mitcad::projectedLineWidthFromId(QStringLiteral("medium")).has_value());

  // The widths: Thin as wide as the other curves (2 logical pixels), each
  // wider than the one before.
  CHECK(mitcad::projectedCurveWidth(ProjectedLineWidth::Thin) == 2.0);
  CHECK(mitcad::projectedCurveWidth(ProjectedLineWidth::Normal) == 3.0);
  CHECK(mitcad::projectedCurveWidth(ProjectedLineWidth::Thick) == 4.0);
  return failures;
}
MITCAD_UNIT_TEST(projectedCurveWidthTests);
