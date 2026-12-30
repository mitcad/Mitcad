// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Design › Use drop-down lists for command options
// (mitcad#5705, GitHub mitcad/Mitcad#1787, for Extrude; every command panel
// since mitcad#7660, GitHub mitcad/Mitcad#2063): the choices shown as rows of
// icon buttons (InputDef::choiceIcons) shown as drop-down lists of their
// options' names instead. Off by default. Kept in the application's settings
// under the key it had for Extrude alone, so that who turned it on keeps it
// on, and applied at once: saveChoiceDropDownsPreferred tells
// ChoiceDropDownsNotifier, which every open command panel follows. Plain Qt
// Core; the lists' entries come from choiceListEntries (Command.hpp).

#include <QObject>

namespace mitcad {

inline constexpr const char* kChoiceDropDownsSetting = "panels/extrudeDropDowns";

bool choiceDropDownsPreferred();
// Saves it and tells ChoiceDropDownsNotifier; false when it was already so.
bool saveChoiceDropDownsPreferred(bool on);

// Tells the open command panels that the setting changed (from Preferences,
// Restore Defaults or an import of the settings).
class ChoiceDropDownsNotifier : public QObject {
  Q_OBJECT

public:
  static ChoiceDropDownsNotifier& instance();

signals:
  void choiceDropDownsChanged();
};

} // namespace mitcad
