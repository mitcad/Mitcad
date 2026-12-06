// SPDX-License-Identifier: MIT
// Preferences › Sketch › Hide a sketch when a feature uses it (mitcad#2393;
// a choice since mitcad#3414, GitHub mitcad/Mitcad#1145;
// sketch/UsedSketchHiding.hpp):
// - the ids both ways; an unknown or missing value is All features;
// - nothing saved: All features, the model's default;
// - the check box's saved values: on reads as All features, off as None;
// - each choice saved by its id and read back as the next start reads it;
// - Restore Defaults' All features saved over another choice;
// - the settings transfer (export and import) carries the key with the
//   other preferences, a new choice and a legacy value alike.
#include "UnitTests.hpp"

#include <cstdio>
#include <initializer_list>

#include <QCoreApplication>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVariant>

#include "framework/SettingsTransfer.hpp"
#include "sketch/UsedSketchHiding.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "used_sketch_hiding.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;
using sketch::UsedSketchHiding;

const QString kKey = QStringLiteral("sketch/hideUsedSketches");

// The choice a settings file's value reads as.
UsedSketchHiding choiceIn(const QSettings& settings) {
  return sketch::usedSketchHidingOf(settings.value(kKey).toString());
}

// Exported from one settings file and imported into another, as Export
// Settings and Import Settings do with the Preferences group.
void transferTests(const QString& folder) {
  for (const QVariant& value : {QVariant(QStringLiteral("non_construction")), QVariant(QStringLiteral("none")),
                                QVariant(false), QVariant(true)}) {
    QSettings from(folder + QStringLiteral("/from.ini"), QSettings::IniFormat);
    from.clear();
    from.setValue(kKey, value);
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
    to.setValue(kKey, QStringLiteral("all"));
    const SettingsImportPlan plan = planSettingsImport(read, {QStringLiteral("preferences")}, to);
    applySettingsImport(to, plan);
    CHECK(choiceIn(to) == choiceIn(from));
  }
  QSettings from(folder + QStringLiteral("/from.ini"), QSettings::IniFormat);
  from.setValue(kKey, QStringLiteral("non_construction"));
  CHECK(choiceIn(from) == UsedSketchHiding::NonConstruction);
  from.setValue(kKey, false);
  CHECK(choiceIn(from) == UsedSketchHiding::None);
}

} // namespace

int usedSketchHidingTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have: app.unit names no organization, and
  // QSettings' Windows registry then keeps nothing.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadUsedSketchHidingTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadUsedSketchHidingTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  // The setting as it was, put back at the end.
  const QVariant before = QSettings().value(kKey);
  QSettings().remove(kKey);

  // The ids, both ways; the model's ids (core/model UsedSketchHiding::id).
  CHECK(sketch::usedSketchHidingId(UsedSketchHiding::None) == QStringLiteral("none"));
  CHECK(sketch::usedSketchHidingId(UsedSketchHiding::All) == QStringLiteral("all"));
  CHECK(sketch::usedSketchHidingId(UsedSketchHiding::NonConstruction) == QStringLiteral("non_construction"));
  for (const UsedSketchHiding choice :
       {UsedSketchHiding::None, UsedSketchHiding::All, UsedSketchHiding::NonConstruction}) {
    CHECK(sketch::usedSketchHidingOf(sketch::usedSketchHidingId(choice)) == choice);
  }
  CHECK(sketch::usedSketchHidingOf(QStringLiteral("some")) == UsedSketchHiding::All);
  CHECK(sketch::usedSketchHidingOf(QString()) == UsedSketchHiding::All);

  // Nothing saved: All features.
  CHECK(sketch::usedSketchHiding() == UsedSketchHiding::All);

  // The check box's values (mitcad#2393): on is All features, off None.
  QSettings().setValue(kKey, true);
  CHECK(sketch::usedSketchHiding() == UsedSketchHiding::All);
  QSettings().setValue(kKey, false);
  CHECK(sketch::usedSketchHiding() == UsedSketchHiding::None);
  // As an ini file written by such a version has them.
  QSettings().setValue(kKey, QStringLiteral("false"));
  CHECK(sketch::usedSketchHiding() == UsedSketchHiding::None);
  QSettings().setValue(kKey, QStringLiteral("true"));
  CHECK(sketch::usedSketchHiding() == UsedSketchHiding::All);

  // Each choice saved by its id and read back.
  for (const UsedSketchHiding choice :
       {UsedSketchHiding::None, UsedSketchHiding::NonConstruction, UsedSketchHiding::All}) {
    sketch::storeUsedSketchHiding(choice);
    CHECK(QSettings().value(kKey).toString() == sketch::usedSketchHidingId(choice));
    CHECK(sketch::usedSketchHiding() == choice);
  }

  // Restore Defaults (PreferencesRestore.cpp): All features saved over
  // another choice.
  sketch::storeUsedSketchHiding(UsedSketchHiding::None);
  sketch::storeUsedSketchHiding(UsedSketchHiding::All);
  CHECK(sketch::usedSketchHiding() == UsedSketchHiding::All);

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
MITCAD_UNIT_TEST(usedSketchHidingTests);
