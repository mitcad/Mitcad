// SPDX-License-Identifier: MIT
// The settings' move to another macOS preferences domain (mitcad#3940).
// Up to 0.95 Qt kept the settings in a domain that differed from the
// bundle identifier only in its case. The preferences daemon keeps two such
// domains apart, but both are the same file on a volume that ignores case:
// a write to the bundle's domain (the system's save panel makes one) then
// put its own old copy over MitCad's settings. The settings are now in a
// domain of the project's own, and the first start brings them over.
#pragma once

#include <QString>
#include <QStringList>

namespace mitcad::mac {

struct StoredSettingsMove {
  enum class Result {
    Kept,    // the domain has settings already: nothing is read or written
    Nothing, // no earlier domain has settings (a new installation)
    Moved,   // copied, all of them in one write
    Failed   // the preferences daemon did not store them: the next start tries again
  };
  Result result = Result::Nothing;
  QString from;     // the earlier domain, for Moved and Failed
  qsizetype count = 0; // the settings copied
};

// Copies the current user's settings into the domain `to` from the first of
// `earlier` that has any, unless `to` has settings of its own. The earlier
// domain is left as it is, for an earlier version. The system's own keys
// (NSNavLastRootDirectory, AppleLanguages, ...) neither count nor are
// copied. Needs no application object; call before the first QSettings.
StoredSettingsMove moveStoredSettings(const QString& to, const QStringList& earlier);

// The log's line of it.
QString storedSettingsMoveText(const StoredSettingsMove& move);

} // namespace mitcad::mac
