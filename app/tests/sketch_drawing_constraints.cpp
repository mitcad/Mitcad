// SPDX-License-Identifier: MIT
// Preferences › Sketch › Add constraints while drawing (mitcad#4341;
// sketch/DrawingConstraints.hpp):
// - nothing saved: on, today's behaviour;
// - off and on saved and read back as the next start reads them, also as
//   an ini file has them (text);
// - Restore Defaults (no saved value) turns it on again;
// - the settings transfer (export and import) carries the key with the
//   other preferences, off and on alike.
#include "UnitTests.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>
#include <QVariant>

#include "framework/SettingsTransfer.hpp"
#include "sketch/DrawingConstraints.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_drawing_constraints.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kKey = QStringLiteral("sketch/addConstraintsWhileDrawing");

// Exported from one settings file and imported into another, as Export
// Settings and Import Settings do with the Preferences group.
void transferTests(const QString& folder) {
  for (const bool on : {false, true}) {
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

int sketchDrawingConstraintsTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadDrawingConstraintsTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadDrawingConstraintsTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  // The setting as it was, put back at the end.
  const QVariant before = QSettings().value(kKey);
  QSettings().remove(kKey);

  CHECK(sketch::addConstraintsWhileDrawingKey() == kKey);

  // Nothing saved: on.
  CHECK(sketch::addConstraintsWhileDrawing());

  // Off and on, saved and read back.
  sketch::saveAddConstraintsWhileDrawing(false);
  CHECK(QSettings().contains(kKey));
  CHECK(!sketch::addConstraintsWhileDrawing());
  sketch::saveAddConstraintsWhileDrawing(true);
  CHECK(sketch::addConstraintsWhileDrawing());
  // As an ini file has them after a restart.
  QSettings().setValue(kKey, QStringLiteral("false"));
  CHECK(!sketch::addConstraintsWhileDrawing());
  QSettings().setValue(kKey, QStringLiteral("true"));
  CHECK(sketch::addConstraintsWhileDrawing());

  // Restore Defaults (PreferencesRestore.cpp): no saved value, on again.
  sketch::saveAddConstraintsWhileDrawing(false);
  sketch::resetAddConstraintsWhileDrawing();
  CHECK(!QSettings().contains(kKey));
  CHECK(sketch::addConstraintsWhileDrawing());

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
MITCAD_UNIT_TEST(sketchDrawingConstraintsTests);
