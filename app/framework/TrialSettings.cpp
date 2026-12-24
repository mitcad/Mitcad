// SPDX-License-Identifier: MIT
#include "TrialSettings.hpp"

#include <QSettings>
#include <QString>
#include <QtLogging>

#include "AppSettings.hpp"
#include "SettingsTransfer.hpp"

namespace mitcad {
namespace {

const QString kTaken = QStringLiteral("trial/preferencesTaken");

} // namespace

bool trialTakesSetting(const QString& key) {
  return !settingsGroupOf(key).isEmpty() && !key.startsWith(QStringLiteral("updates/")) &&
         key != QStringLiteral("cloud/service") && key != QStringLiteral("cloud/enabled");
}

int copyReleasePreferences(const QSettings& release, QSettings& trial) {
  if (trial.value(kTaken, false).toBool()) {
    return -1;
  }
  int copied = 0;
  for (const QString& key : release.allKeys()) {
    if (trialTakesSetting(key)) {
      trial.setValue(key, release.value(key));
      ++copied;
    }
  }
  trial.setValue(kTaken, true);
  return copied;
}

void takeReleasePreferences() {
  // The same place as this run's (a UI test's folder too), the release's
  // names; nothing else of the system's settings.
  QSettings release(QSettings::defaultFormat(), QSettings::UserScope, releaseStoredName(), releaseStoredName());
  release.setFallbacksEnabled(false);
  QSettings trial;
  if (const int copied = copyReleasePreferences(release, trial); copied >= 0) {
    trial.sync();
    qInfo().noquote() << QStringLiteral("Trial: %1 preference(s) taken from the release").arg(copied);
  }
}

} // namespace mitcad
