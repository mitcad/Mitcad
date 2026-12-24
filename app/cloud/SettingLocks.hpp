// SPDX-License-Identifier: MIT
#pragma once

// The settings an organization's profile locks, shown as locked on their
// own pages of Preferences (mitcad#1959): their controls disabled with
// "Set by the organization's profile" and a line at the top of the page. Object name of
// the line for the UI tests: preferencesLockedNote.

#include <QString>
#include <QStringList>

class QVBoxLayout;
class QWidget;

namespace mitcad {

// Whether `locks` (keys, or groups as "units/*") lock the setting `key`; a
// key ending in `/` or `*` stands for its whole group.
bool settingLocked(const QString& key, const QStringList& locks);

// The object names of the controls in Preferences that `locks` lock; one
// ending in `*` stands for every control whose name starts so.
QStringList lockedSettingControls(const QStringList& locks);

// Shows `locks`, those of the organization's profile named `profile`, on a
// page of Preferences; the line goes to the top of `layout` (null: none).
// Nothing without locks.
void showSettingLocks(QWidget* page, QVBoxLayout* layout, const QStringList& locks, const QString& profile);

} // namespace mitcad
