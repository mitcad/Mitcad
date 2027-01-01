// SPDX-License-Identifier: MIT
// Preferences › Display › Toolbar labels (mitcad#1936, GitHub
// mitcad/Mitcad#356): a button's label is its command's short label or its
// name without the mnemonic and the ellipsis; the labels' font follows Icon
// size and is elided past two and a half icons (macOS: a little over three).
#include "UnitTests.hpp"
#include "framework/RibbonLabels.hpp"

#include <cmath>
#include <cstdio>

#include <QChar>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "ribbon_labels.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

void labelTests() {
  CHECK(mitcad::ribbonButtonLabel(QStringLiteral("Extrude")) == QStringLiteral("Extrude"));
  CHECK(mitcad::ribbonButtonLabel(QStringLiteral("Create Sketch"), QStringLiteral("Sketch")) ==
        QStringLiteral("Sketch"));
  CHECK(mitcad::ribbonButtonLabel(QStringLiteral("&Hole")) == QStringLiteral("Hole"));
  CHECK(mitcad::ribbonButtonLabel(QStringLiteral("Nuts && Bolts")) == QStringLiteral("Nuts & Bolts"));
  CHECK(mitcad::ribbonButtonLabel(QStringLiteral("Printers") + QChar(0x2026)) == QStringLiteral("Printers"));
  CHECK(mitcad::ribbonButtonLabel(QStringLiteral("Edit Parameters...")) == QStringLiteral("Edit Parameters"));
  // One line.
  CHECK(mitcad::ribbonButtonLabel(QStringLiteral("Floor\n/ Roof")) == QStringLiteral("Floor / Roof"));

  CHECK(std::abs(mitcad::ribbonLabelFontScale(100, 100) - 0.85) < 1e-9);
  CHECK(std::abs(mitcad::ribbonLabelFontScale(150, 100) - 1.275) < 1e-9);
  CHECK(std::abs(mitcad::ribbonLabelFontScale(100, 125) - 0.68) < 1e-9);
#ifdef Q_OS_MACOS
  // A little over three icons, for its wider system font (mitcad#5196).
  CHECK(mitcad::ribbonLabelWidthLimit(30) == 93);
  CHECK(mitcad::ribbonLabelWidthLimit(20) == 62);
#else
  CHECK(mitcad::ribbonLabelWidthLimit(28) == 70);
  CHECK(mitcad::ribbonLabelWidthLimit(26) == 65);
#endif

  // The short labels of long names (mitcad#1975): each id once, each label
  // at most twenty letters, none for a command without one. Since
  // mitcad#5039 the table also holds names whole under an icon in English
  // whose translations are not ("Focused See-Through"); the app.unit test
  // ribbon_label_fit measures each label whole under its icon in English.
  QStringList ids = mitcad::shortLabelIds();
  CHECK(ids.size() > 30);
  CHECK(ids.removeDuplicates() == 0);
  for (const QString& id : ids) {
    const QString label = mitcad::defaultShortLabel(id);
    CHECK(!label.isEmpty() && label.size() <= 20);
  }
  CHECK(mitcad::defaultShortLabel(QStringLiteral("construct.offset_plane")) == QStringLiteral("Offset"));
  CHECK(mitcad::defaultShortLabel(QStringLiteral("solid.extrude")).isEmpty());
  // Mount Component's name is elided under its icon in German (mitcad#4453).
  CHECK(mitcad::defaultShortLabel(QStringLiteral("build.mount")) == QStringLiteral("Mount"));
  // Round Finishing's name is a pixel too wide: its caption is the name's
  // first word (mitcad#6279).
  CHECK(mitcad::defaultShortLabel(QStringLiteral("make.cam_round_finish")) == QStringLiteral("Round"));
  // Inspection Balloon's and Inspection Table's names are too wide: a word
  // of each (mitcad#7123: they read Inspect Balloon and Inspect Table).
  CHECK(mitcad::defaultShortLabel(QStringLiteral("drawing.inspection_balloon")) == QStringLiteral("Inspection"));
  CHECK(mitcad::defaultShortLabel(QStringLiteral("drawing.inspection_table")) == QStringLiteral("Table"));
  // Linear Dimension's and Radial Dimension's names are too wide: each
  // caption is made of words of its command's name, and the two differ
  // (mitcad#7970: they read Face Distance and Face Radius).
  const QString linear = mitcad::defaultShortLabel(QStringLiteral("solid.linear_dimension"));
  const QString radial = mitcad::defaultShortLabel(QStringLiteral("solid.radial_dimension"));
  for (const QString& word : linear.split(QLatin1Char(' '))) {
    CHECK(QStringLiteral("Linear Dimension").split(QLatin1Char(' ')).contains(word));
  }
  for (const QString& word : radial.split(QLatin1Char(' '))) {
    CHECK(QStringLiteral("Radial Dimension").split(QLatin1Char(' ')).contains(word));
  }
  CHECK(linear != radial);
  // The drawing view sketch's Finish Sketch keeps its name in English; a
  // language shortens it where the name is too wide (mitcad#5882).
  CHECK(mitcad::defaultShortLabel(QStringLiteral("drawing.sketch_finish")) == QStringLiteral("Finish Sketch"));
  // Plot Style Tables… is too wide in English too in Linux's interface font
  // (mitcad#6414).
  CHECK(mitcad::defaultShortLabel(QStringLiteral("drawing.plot_style_tables")) == QStringLiteral("Plot Styles"));
  // Thermal Settings and Heat Generation are too wide in English too in
  // Linux's interface font; Copy Study keeps its name.
  CHECK(mitcad::defaultShortLabel(QStringLiteral("simulate.thermal_settings")) == QStringLiteral("Thermal Set."));
  CHECK(mitcad::defaultShortLabel(QStringLiteral("simulate.heat_generation")) == QStringLiteral("Heat Gen."));
  CHECK(mitcad::defaultShortLabel(QStringLiteral("simulate.copy_study")) == QStringLiteral("Copy Study"));
  // So are these four, in every interface font.
  CHECK(mitcad::defaultShortLabel(QStringLiteral("simulate.nonlinear_settings")) == QStringLiteral("Nonlinear Set."));
  CHECK(mitcad::defaultShortLabel(QStringLiteral("simulate.topology_settings")) == QStringLiteral("Topology Set."));
  CHECK(mitcad::defaultShortLabel(QStringLiteral("simulate.load_displacement")) == QString::fromUtf8("Load–Displ."));
  CHECK(mitcad::defaultShortLabel(QStringLiteral("simulate.temperature_history")) == QStringLiteral("Over Time"));
  // Perpendicular is whole under its icon, on both tabs (mitcad#6451).
  CHECK(mitcad::defaultShortLabel(QStringLiteral("sketch.constraint.perpendicular")) ==
        QStringLiteral("Perpendicular"));
  CHECK(mitcad::defaultShortLabel(QStringLiteral("drafting.constraint_perpendicular")) ==
        QStringLiteral("Perpendicular"));
  // The sketch repair commands keep their names in English (Join Open
  // Ends… without its dots); a language shortens them where the name is too
  // wide under the icon (mitcad#5942).
  CHECK(mitcad::defaultShortLabel(QStringLiteral("sketch.join_open_ends")) == QStringLiteral("Join Open Ends"));
  CHECK(mitcad::defaultShortLabel(QStringLiteral("sketch.merge_regions")) == QStringLiteral("Merge Regions"));
  CHECK(mitcad::defaultShortLabel(QStringLiteral("sketch.check")) == QStringLiteral("Check Sketch"));
  // Drawing Sketch keeps its name in English; a language shortens it where
  // the name is too wide under the icon (mitcad#6221).
  CHECK(mitcad::defaultShortLabel(QStringLiteral("drawing.sketch")) == QStringLiteral("Drawing Sketch"));
}

} // namespace

int ribbonLabelsTests() {
  labelTests();
  return failures;
}
MITCAD_UNIT_TEST(ribbonLabelsTests);
