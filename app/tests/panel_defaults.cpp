// SPDX-License-Identifier: MIT
// Make Default (D16, framework/PanelDefaults.hpp): an input's made default
// is kept under panel-defaults/<command>/<input>, read back trimmed,
// cleared by an empty text or Back to Built-in Default, and kept apart
// from the remembered values (commands/<command>/<input>).
#include "UnitTests.hpp"
#include "framework/PanelDefaults.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "panel_defaults.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

void storeTests() {
  const QString drill = QStringLiteral("cam.drill");
  CHECK(mitcad::madeDefaultKey(drill, QStringLiteral("drill_cycle")) ==
        QStringLiteral("panel-defaults/cam.drill/drill_cycle"));
  CHECK(mitcad::madeDefault(drill, QStringLiteral("drill_cycle")).isEmpty());
  mitcad::makeDefault(drill, QStringLiteral("drill_cycle"), QStringLiteral(" auto "));
  CHECK(mitcad::madeDefault(drill, QStringLiteral("drill_cycle")) == QStringLiteral("auto"));
  // Another command's input of the same id is its own.
  CHECK(mitcad::madeDefault(QStringLiteral("cam.pocket"), QStringLiteral("drill_cycle")).isEmpty());
  // Not a remembered value.
  CHECK(!QSettings().contains(QStringLiteral("commands/cam.drill/drill_cycle")));
  // A value keeps its expression; an empty field (Auto) clears it.
  mitcad::makeDefault(drill, QStringLiteral("drill_dwell"), QStringLiteral("0.5"));
  CHECK(mitcad::madeDefault(drill, QStringLiteral("drill_dwell")) == QStringLiteral("0.5"));
  mitcad::makeDefault(drill, QStringLiteral("drill_dwell"), QString());
  CHECK(mitcad::madeDefault(drill, QStringLiteral("drill_dwell")).isEmpty());
  CHECK(!QSettings().contains(mitcad::madeDefaultKey(drill, QStringLiteral("drill_dwell"))));
  // Back to Built-in Default.
  mitcad::makeDefault(drill, QStringLiteral("tip_through"), QStringLiteral("on"));
  CHECK(mitcad::madeDefault(drill, QStringLiteral("tip_through")) == QStringLiteral("on"));
  mitcad::clearMadeDefault(drill, QStringLiteral("tip_through"));
  CHECK(mitcad::madeDefault(drill, QStringLiteral("tip_through")).isEmpty());
}

void switchTests() {
  const QByteArray before = qgetenv("MITCAD_PANEL_DEFAULTS");
  qputenv("MITCAD_PANEL_DEFAULTS", "0");
  CHECK(!mitcad::panelDefaultsUsed());
  qputenv("MITCAD_PANEL_DEFAULTS", "1");
  CHECK(mitcad::panelDefaultsUsed());
  qunsetenv("MITCAD_PANEL_DEFAULTS");
  CHECK(mitcad::panelDefaultsUsed());
  if (!before.isNull()) {
    qputenv("MITCAD_PANEL_DEFAULTS", before);
  }
}

} // namespace

int panelDefaultsTests() {
  switchTests();
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("panel_defaults"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  CHECK(QSettings().fileName().startsWith(directory.path()));
  storeTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(panelDefaultsTests);
