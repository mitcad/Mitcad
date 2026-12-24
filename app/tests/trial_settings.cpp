// SPDX-License-Identifier: MIT
// A trial version's first start copies the release's preferences once
// (mitcad#5973, framework/TrialSettings.hpp): without the updates' settings,
// MitCad Cloud's address and that it is on; the release's file stays as it
// was, and a later start copies nothing.
#include "UnitTests.hpp"
#include "framework/TrialSettings.hpp"

#include <cstdio>

#include <QSettings>
#include <QString>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "trial_settings.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int trialSettingsTests() {
  const QString theme = QStringLiteral("appearance/theme");
  const QString channel = QStringLiteral("updates/channel");
  const QString service = QStringLiteral("cloud/service");
  const QString enabled = QStringLiteral("cloud/enabled");
  CHECK(mitcad::trialTakesSetting(theme));
  CHECK(!mitcad::trialTakesSetting(channel));
  CHECK(!mitcad::trialTakesSetting(service));
  CHECK(!mitcad::trialTakesSetting(enabled));

  QTemporaryDir folder;
  CHECK(folder.isValid());
  QSettings release(folder.filePath(QStringLiteral("release.ini")), QSettings::IniFormat);
  QSettings trial(folder.filePath(QStringLiteral("trial.ini")), QSettings::IniFormat);
  release.setValue(theme, QStringLiteral("dark"));
  release.setValue(channel, QStringLiteral("prerelease"));
  release.setValue(service, QStringLiteral("https://example.org"));
  release.setValue(enabled, true);
  CHECK(mitcad::copyReleasePreferences(release, trial) == 1);
  CHECK(trial.value(theme).toString() == QStringLiteral("dark"));
  CHECK(!trial.contains(channel) && !trial.contains(service) && !trial.contains(enabled));
  CHECK(release.value(channel).toString() == QStringLiteral("prerelease") && release.allKeys().size() == 4);

  // Once: what the person changes in the trial stays theirs.
  trial.setValue(theme, QStringLiteral("light"));
  CHECK(mitcad::copyReleasePreferences(release, trial) == -1);
  CHECK(trial.value(theme).toString() == QStringLiteral("light"));
  return failures;
}
MITCAD_UNIT_TEST(trialSettingsTests);
