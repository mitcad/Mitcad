// SPDX-License-Identifier: MIT
#pragma once

// What a settings profile would change on this computer, asked before it
// does (mitcad#1959): each setting with its value now and in the profile,
// those an organization locks and those that need a restart. Object names
// for the UI tests: syncPreview (the dialog), syncPreviewChanges (the
// list), syncPreviewTake, syncPreviewKeep. Logs "Settings sync preview:
// <profile>, <n> changes, <n> locked, <n> at the next start".

#include <QJsonObject>
#include <QString>

class QWidget;

namespace mitcad {

struct SyncPreviewTexts {
  QString title;  // "Take the profile “Desktop”?"
  QString accept; // "Take Desktop"
};

// Shows the core's settings_sync_preview answer; true to go on.
bool confirmSyncPreview(QWidget* parent, const QJsonObject& preview, const SyncPreviewTexts& texts);

} // namespace mitcad
