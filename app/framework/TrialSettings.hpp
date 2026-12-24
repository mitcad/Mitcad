// SPDX-License-Identifier: MIT
#pragma once

// A trial version's preferences (mitcad#5973): its own, under its stored
// name (AppSettings.hpp). Its first start copies the release's, once: those
// that Export Settings carries (SettingsTransfer.hpp), but not the updates'
// (another source), MitCad Cloud's address nor that it is on (the trial
// signs in for itself). Plain Qt Core.

class QSettings;
class QString;

namespace mitcad {

// Whether a trial takes the release's setting `key`.
bool trialTakesSetting(const QString& key);

// Copies them from `release` to `trial` unless that was done before
// (trial/preferencesTaken, set whether or not there were any). Returns how
// many were copied, or -1 when it had been done.
int copyReleasePreferences(const QSettings& release, QSettings& trial);

// The above for this run's settings; logged.
void takeReleasePreferences();

} // namespace mitcad
