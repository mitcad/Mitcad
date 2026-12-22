// SPDX-License-Identifier: MIT
// Preferences › Sketch › Hide construction geometry of finished sketches
// (mitcad#5841, GitHub mitcad/Mitcad#1835; sketch/FinishedConstruction.hpp):
// - nothing saved: off, so nothing changes for anyone who does not turn it
//   on; saved on and off and read back as the next start reads it;
// - the sketches whose construction curves are left out: with it on, a
//   finished sketch's while no input takes sketch curves; never the edited
//   sketch's; every one's again while an input (Revolve's Axis) takes
//   sketch curves; nothing with it off;
// - the entities left out: a finished sketch's construction line, and
//   only its construction curves of any kind; its rectangle's lines, points
//   (construction ones too), texts, centre lines and projected curves stay;
// - Restore Defaults' off saved over on;
// - the settings transfer (export and import) carries the key with the
//   other preferences.
#include "UnitTests.hpp"

#include <cstdio>
#include <initializer_list>

#include <QCoreApplication>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>
#include <QVariant>

#include "framework/SettingsTransfer.hpp"
#include "sketch/FinishedConstruction.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "finished_construction.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kKey = QStringLiteral("sketch/hideFinishedConstruction");

// The rule as MainWindow::setShownSketchEntities applies it to one entity
// of a sketch.
bool leftOut(bool hiding, bool edited, bool inputTakesCurves, bool construction, const QString& geometry,
             bool centerline = false, bool projected = false) {
  return sketch::leavesOutConstructionOf(hiding, edited, inputTakesCurves) &&
         sketch::isLeftOutConstruction(construction, geometry, centerline, projected);
}

void ruleTests() {
  const QString line = QStringLiteral("line");
  // The reported case: a finished sketch with a construction line and a
  // rectangle shows only the rectangle with the preference on.
  CHECK(leftOut(true, false, false, true, line));
  CHECK(!leftOut(true, false, false, false, line));
  // Off (the default): everything as before.
  CHECK(!leftOut(false, false, false, true, line));
  CHECK(!sketch::leavesOutConstructionOf(false, false, false));
  // The edited sketch shows its construction geometry; finished, it hides
  // again.
  CHECK(!leftOut(true, true, false, true, line));
  CHECK(!sketch::leavesOutConstructionOf(true, true, false));
  CHECK(sketch::leavesOutConstructionOf(true, false, false));
  // An input that takes sketch curves (Revolve's Axis): drawn and
  // pickable; hidden again when no input takes them.
  CHECK(!leftOut(true, false, true, true, line));
  CHECK(!sketch::leavesOutConstructionOf(true, false, true));
  // Construction curves of every kind go.
  for (const char* curve : {"line", "arc", "circle", "ellipse", "spline", "polyline"}) {
    CHECK(sketch::isLeftOutConstruction(true, QString::fromLatin1(curve), false, false));
  }
  // Points (construction ones too), texts, centre lines and projected
  // curves stay.
  CHECK(!sketch::isLeftOutConstruction(true, QStringLiteral("point"), false, false));
  CHECK(!sketch::isLeftOutConstruction(true, QStringLiteral("text"), false, false));
  CHECK(!sketch::isLeftOutConstruction(true, line, true, false));
  CHECK(!sketch::isLeftOutConstruction(true, line, false, true));
  CHECK(!sketch::isLeftOutConstruction(false, line, false, false));
}

// Exported from one settings file and imported into another, as Export
// Settings and Import Settings do with the Preferences group.
void transferTests(const QString& folder) {
  for (const bool on : {true, false}) {
    QSettings from(folder + QStringLiteral("/from.ini"), QSettings::IniFormat);
    from.clear();
    from.setValue(kKey, on);
    from.sync();
    const QString path = folder + QStringLiteral("/out.mitcad-settings");
    QString error;
    int count = 0;
    CHECK(writeSettingsFile(from, {QStringLiteral("preferences")}, path, &error, &count));
    CHECK(error.isEmpty());
    CHECK(count == 1);
    const SettingsFileContents read = readSettingsFile(path);
    CHECK(read.problem == SettingsFileContents::Problem::None);
    CHECK(read.values.contains(kKey));

    QSettings to(folder + QStringLiteral("/to.ini"), QSettings::IniFormat);
    to.clear();
    to.setValue(kKey, !on);
    const SettingsImportPlan plan = planSettingsImport(read, {QStringLiteral("preferences")}, to);
    applySettingsImport(to, plan);
    CHECK(to.value(kKey).toBool() == on);
  }
}

} // namespace

int finishedConstructionTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadFinishedConstructionTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadFinishedConstructionTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  const QVariant before = QSettings().value(kKey);
  QSettings().remove(kKey);

  // Nothing saved: off.
  CHECK(!sketch::hideFinishedConstruction());
  // Saved on and off, read back.
  sketch::storeHideFinishedConstruction(true);
  CHECK(QSettings().value(kKey).toBool());
  CHECK(sketch::hideFinishedConstruction());
  sketch::storeHideFinishedConstruction(false);
  CHECK(!sketch::hideFinishedConstruction());
  // Restore Defaults (PreferencesRestore.cpp): off saved over on.
  sketch::storeHideFinishedConstruction(true);
  sketch::storeHideFinishedConstruction(false);
  CHECK(!sketch::hideFinishedConstruction());

  ruleTests();

  // Exported and imported with the preferences.
  CHECK(settingsGroupOf(kKey) == QStringLiteral("preferences"));
  transferTests(directory.path());

  if (before.isValid()) {
    QSettings().setValue(kKey, before);
  } else {
    QSettings().remove(kKey);
  }
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(finishedConstructionTests);
