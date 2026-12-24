// SPDX-License-Identifier: MIT
// Preferences › Sketch › Project body references as construction and the
// Sketch Palette's Project Body References as Construction (mitcad#5897,
// GitHub mitcad/Mitcad#1834; sketch/BodyReferenceConstruction.hpp):
// - nothing saved: off, as before;
// - off and on saved and read back as the next start reads them, also as
//   an ini file has them (text); a store tells whether it changed it;
// - independent of Project's Geometry Type (sketch/projectGeometryType)
//   and of Add constraints while drawing: neither is written or read by it;
// - Restore Defaults (saved off) turns it off again;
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
#include "sketch/BodyReferenceConstruction.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_body_reference_construction.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kKey = QStringLiteral("sketch/projectBodyReferencesAsConstruction");
const QString kProjectType = QStringLiteral("sketch/projectGeometryType");
const QString kDrawingConstraints = QStringLiteral("sketch/addConstraintsWhileDrawing");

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

int sketchBodyReferenceConstructionTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadBodyReferenceConstructionTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadBodyReferenceConstructionTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  // The settings as they were, put back at the end.
  const QVariant before = QSettings().value(kKey);
  QSettings().remove(kKey);
  QSettings().remove(kProjectType);
  QSettings().remove(kDrawingConstraints);

  CHECK(sketch::projectBodyReferencesAsConstructionKey() == kKey);

  // Nothing saved: off.
  CHECK(!sketch::projectBodyReferencesAsConstruction());

  // On and off, saved and read back; a store tells whether it changed it.
  CHECK(sketch::storeProjectBodyReferencesAsConstruction(true));
  CHECK(QSettings().contains(kKey));
  CHECK(sketch::projectBodyReferencesAsConstruction());
  CHECK(!sketch::storeProjectBodyReferencesAsConstruction(true));
  CHECK(sketch::storeProjectBodyReferencesAsConstruction(false));
  CHECK(!sketch::projectBodyReferencesAsConstruction());
  CHECK(!sketch::storeProjectBodyReferencesAsConstruction(false));
  // As an ini file has them after a restart.
  QSettings().setValue(kKey, QStringLiteral("true"));
  CHECK(sketch::projectBodyReferencesAsConstruction());
  QSettings().setValue(kKey, QStringLiteral("false"));
  CHECK(!sketch::projectBodyReferencesAsConstruction());

  // Its own setting: Project's Geometry Type and Add constraints while
  // drawing are neither written nor read by it (the commenter's
  // combination: Project saved as Construction, this one off).
  QSettings().setValue(kProjectType, QStringLiteral("construction"));
  CHECK(!sketch::projectBodyReferencesAsConstruction());
  CHECK(sketch::storeProjectBodyReferencesAsConstruction(true));
  QSettings().setValue(kProjectType, QStringLiteral("normal"));
  CHECK(sketch::projectBodyReferencesAsConstruction());
  CHECK(QSettings().value(kProjectType).toString() == QStringLiteral("normal"));
  CHECK(!QSettings().contains(kDrawingConstraints));

  // Restore Defaults (PreferencesRestore.cpp saves it off).
  CHECK(sketch::storeProjectBodyReferencesAsConstruction(false));
  CHECK(!sketch::projectBodyReferencesAsConstruction());

  // Exported and imported with the preferences.
  CHECK(settingsGroupOf(kKey) == QStringLiteral("preferences"));
  transferTests(directory.path());

  if (before.isValid()) {
    QSettings().setValue(kKey, before);
  } else {
    QSettings().remove(kKey);
  }
  QSettings().remove(kProjectType);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(sketchBodyReferenceConstructionTests);
