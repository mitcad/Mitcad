// SPDX-License-Identifier: MIT
// The tool families' chosen variants (mitcad#3202, GitHub
// mitcad/Mitcad#750): the Sketch Palette's choice is kept for the session;
// Remember variants keeps it in the settings for the next sessions (and
// forgets it when turned off); Share variants with toolbar makes the
// toolbar's split buttons show it and takes a toolbar choice for both,
// while off the toolbar keeps its configured default and its choices are
// not taken.
#include "UnitTests.hpp"
#include "framework/ToolVariants.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "tool_variants.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::ToolVariants;

const QString kLines = QStringLiteral("SKETCH/CREATE/Lines");
const QString kCircles = QStringLiteral("SKETCH/CREATE/Circles");
const QString kMidpoint = QStringLiteral("sketch.line_midpoint");

void sessionTests() {
  // A fresh session: both options off, nothing chosen.
  ToolVariants variants;
  CHECK(!variants.remember());
  CHECK(!variants.sync());
  CHECK(variants.chosen(kLines).isEmpty());
  CHECK(variants.describe() == QStringLiteral("none"));
  int chosenSignals = 0;
  QObject::connect(&variants, &ToolVariants::chosenChanged, [&chosenSignals](const QString&) { ++chosenSignals; });
  // Midpoint Line chosen in the palette: kept for the session, the toolbar
  // keeps its default while not shared.
  variants.choose(kLines, kMidpoint);
  CHECK(variants.chosen(kLines) == kMidpoint);
  CHECK(variants.toolbarVariant(kLines).isEmpty());
  CHECK(chosenSignals == 1);
  // The same choice again changes nothing.
  variants.choose(kLines, kMidpoint);
  CHECK(chosenSignals == 1);
  // Another family's choice leaves it as it is.
  variants.choose(kCircles, QStringLiteral("sketch.circle_3pt"));
  CHECK(variants.chosen(kLines) == kMidpoint);
  CHECK(variants.describe() == QStringLiteral("Circles=sketch.circle_3pt, Lines=sketch.line_midpoint"));
  // A toolbar choice is not taken while not shared.
  CHECK(!variants.chooseFromToolbar(kLines, QStringLiteral("sketch.line")));
  CHECK(variants.chosen(kLines) == kMidpoint);
  // Not remembered: nothing in the settings, a new session starts from the
  // defaults.
  CHECK(!QSettings().contains(ToolVariants::chosenKey()));
  ToolVariants next;
  CHECK(next.chosen(kLines).isEmpty());
}

void shareTests() {
  ToolVariants variants;
  variants.choose(kLines, kMidpoint);
  int toolbarSignals = 0;
  QObject::connect(&variants, &ToolVariants::toolbarChanged, [&toolbarSignals] { ++toolbarSignals; });
  // Shared: the toolbar shows the palette's choice at once.
  variants.setSync(true);
  CHECK(variants.sync());
  CHECK(toolbarSignals == 1);
  CHECK(variants.toolbarVariant(kLines) == kMidpoint);
  // A toolbar choice is both's.
  CHECK(variants.chooseFromToolbar(kLines, QStringLiteral("sketch.line")));
  CHECK(variants.chosen(kLines) == QStringLiteral("sketch.line"));
  CHECK(variants.toolbarVariant(kLines) == QStringLiteral("sketch.line"));
  // The option is kept in the settings; off again, the toolbar's default.
  CHECK(QSettings().value(ToolVariants::syncKey()).toBool());
  CHECK(ToolVariants().sync());
  variants.setSync(false);
  CHECK(toolbarSignals == 2);
  CHECK(variants.toolbarVariant(kLines).isEmpty());
  CHECK(variants.chosen(kLines) == QStringLiteral("sketch.line"));
  CHECK(!ToolVariants().sync());
}

void rememberTests() {
  ToolVariants variants;
  variants.choose(kLines, kMidpoint);
  // Turned on: the current choices are kept at once, and the later ones.
  variants.setRemember(true);
  CHECK(QSettings().value(ToolVariants::rememberKey()).toBool());
  variants.choose(kCircles, QStringLiteral("sketch.circle_2pt"));
  {
    // The next session (reopening MitCad, whatever design it opens).
    ToolVariants next;
    CHECK(next.remember());
    CHECK(next.chosen(kLines) == kMidpoint);
    CHECK(next.chosen(kCircles) == QStringLiteral("sketch.circle_2pt"));
    // Remember and Share are independent.
    CHECK(!next.sync());
    CHECK(next.toolbarVariant(kLines).isEmpty());
  }
  // Turned off: what was kept is forgotten; this session keeps its choices.
  variants.setRemember(false);
  CHECK(!QSettings().contains(ToolVariants::chosenKey()));
  CHECK(variants.chosen(kLines) == kMidpoint);
  ToolVariants fresh;
  CHECK(!fresh.remember());
  CHECK(fresh.chosen(kLines).isEmpty());
}

} // namespace

int toolVariantsTests() {
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("tool_variants"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  CHECK(QSettings().fileName().startsWith(directory.path()));
  sessionTests();
  shareTests();
  // Each part from fresh settings.
  QSettings().clear();
  rememberTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(toolVariantsTests);
