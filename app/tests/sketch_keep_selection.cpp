// SPDX-License-Identifier: MIT
// Keep the selection after a constraint (mitcad#4537, GitHub
// mitcad/Mitcad#1543; sketch/KeepSelection.hpp), the setting the Sketch
// Palette's Keep selection and Preferences › Sketch share:
// - nothing saved: on, the kept selection of mitcad#3232;
// - off and on stored and read back as the next start reads them, also as
//   an ini file has them (text); a store that changes nothing says so, so
//   that the palettes are told only of a change;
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
#include "sketch/KeepSelection.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_keep_selection.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kKey = QStringLiteral("sketch/keepSelectionAfterConstraint");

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

int sketchKeepSelectionTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadKeepSelectionTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadKeepSelectionTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  // The setting as it was, put back at the end.
  const QVariant before = QSettings().value(kKey);
  QSettings().remove(kKey);

  CHECK(sketch::keepSelectionAfterConstraintKey() == kKey);

  // Nothing saved: on (the selection stays, mitcad#3232).
  CHECK(sketch::keepSelectionAfterConstraint());
  // On again changes nothing.
  CHECK(!sketch::storeKeepSelectionAfterConstraint(true));

  // Off and on, stored and read back; each a change once.
  CHECK(sketch::storeKeepSelectionAfterConstraint(false));
  CHECK(QSettings().contains(kKey));
  CHECK(!sketch::keepSelectionAfterConstraint());
  CHECK(!sketch::storeKeepSelectionAfterConstraint(false));
  CHECK(sketch::storeKeepSelectionAfterConstraint(true));
  CHECK(sketch::keepSelectionAfterConstraint());
  // As an ini file has them after a restart.
  QSettings().setValue(kKey, QStringLiteral("false"));
  CHECK(!sketch::keepSelectionAfterConstraint());
  QSettings().setValue(kKey, QStringLiteral("true"));
  CHECK(sketch::keepSelectionAfterConstraint());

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
MITCAD_UNIT_TEST(sketchKeepSelectionTests);
