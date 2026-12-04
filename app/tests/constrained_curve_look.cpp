// SPDX-License-Identifier: MIT
// Preferences › Sketch › Custom style for fully constrained curves
// (mitcad#3201): automatic by default, with the default green and Normal
// kept for the custom style; kept in the settings
// (sketch/constrainedCustomStyle, sketch/constrainedColor,
// sketch/constrainedLineWidth) and read back, unknown values the defaults;
// the colour and the width kept while the custom style is off; the widths
// in logical pixels, Thin as wide as the other curves, Thin under Normal
// under Thick.
#include "UnitTests.hpp"
#include "view/ConstrainedCurveLook.hpp"

#include <cstdio>

#include <QSettings>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "constrained_curve_look.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int constrainedCurveLookTests() {
  using mitcad::ConstrainedCurveLook;
  using mitcad::ConstrainedLineWidth;
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings settings(directory.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);

  // The defaults: automatic, the green and Normal ready for the custom style.
  const ConstrainedCurveLook defaults = ConstrainedCurveLook::load(settings);
  CHECK(!defaults.custom);
  CHECK(defaults.color == mitcad::defaultConstrainedCurveColor());
  CHECK(defaults.color.alpha() == 255);
  CHECK(defaults.width == ConstrainedLineWidth::Normal);
  CHECK(defaults == ConstrainedCurveLook());
  CHECK(defaults.describe() == QStringLiteral("automatic (color %1, line width normal kept)")
                                   .arg(mitcad::defaultConstrainedCurveColor().name()));

  // Kept and read back under their keys.
  ConstrainedCurveLook chosen;
  chosen.custom = true;
  chosen.color = QColor(QStringLiteral("#d02090"));
  chosen.width = ConstrainedLineWidth::Thick;
  chosen.save(settings);
  settings.sync();
  CHECK(settings.value(QStringLiteral("sketch/constrainedCustomStyle")).toBool());
  CHECK(settings.value(QStringLiteral("sketch/constrainedColor")).toString() == QStringLiteral("#d02090"));
  CHECK(settings.value(QStringLiteral("sketch/constrainedLineWidth")).toString() == QStringLiteral("thick"));
  CHECK(ConstrainedCurveLook::load(settings) == chosen);
  CHECK(ConstrainedCurveLook::load(settings) != defaults);
  CHECK(chosen.describe() == QStringLiteral("custom, color #d02090, line width thick"));

  // Switched off: automatic again, the colour and the width kept for the
  // next time.
  ConstrainedCurveLook off = chosen;
  off.custom = false;
  off.save(settings);
  settings.sync();
  const ConstrainedCurveLook readOff = ConstrainedCurveLook::load(settings);
  CHECK(!readOff.custom);
  CHECK(readOff.color == QColor(QStringLiteral("#d02090")));
  CHECK(readOff.width == ConstrainedLineWidth::Thick);
  CHECK(readOff != chosen);
  CHECK(readOff.describe() == QStringLiteral("automatic (color #d02090, line width thick kept)"));
  ConstrainedCurveLook on = readOff;
  on.custom = true;
  CHECK(on == chosen);

  // Unknown values are the defaults.
  settings.setValue(QStringLiteral("sketch/constrainedCustomStyle"), false);
  settings.setValue(QStringLiteral("sketch/constrainedColor"), QStringLiteral("not a color"));
  settings.setValue(QStringLiteral("sketch/constrainedLineWidth"), QStringLiteral("huge"));
  CHECK(ConstrainedCurveLook::load(settings) == defaults);

  // The ids round trip.
  for (const ConstrainedLineWidth width :
       {ConstrainedLineWidth::Thin, ConstrainedLineWidth::Normal, ConstrainedLineWidth::Thick}) {
    CHECK(mitcad::constrainedLineWidthFromId(mitcad::constrainedLineWidthId(width)) == width);
  }
  CHECK(!mitcad::constrainedLineWidthFromId(QStringLiteral("medium")).has_value());

  // The widths: Thin as wide as the other curves (2 logical pixels), each
  // wider than the one before.
  CHECK(mitcad::constrainedCurveWidth(ConstrainedLineWidth::Thin) == 2.0);
  CHECK(mitcad::constrainedCurveWidth(ConstrainedLineWidth::Normal) == 3.0);
  CHECK(mitcad::constrainedCurveWidth(ConstrainedLineWidth::Thick) == 4.0);
  return failures;
}
MITCAD_UNIT_TEST(constrainedCurveLookTests);
