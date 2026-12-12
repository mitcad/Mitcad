// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

namespace mitcad {

// Made defaults of command panels (D16, "Make Default", app/COMMANDS.md
// "Make Default"): right-click a value, choice or check of a panel ›
// Make Default keeps it as where that command's new features start
// (an operation's, a setup's …), from any design, ahead of the built-in
// default; editing shows what the feature has. Kept in the local
// settings ("panel-defaults/<command id>/<input id>": a value's
// expression, a choice's option id, a check's "on" / "off"), apart from
// the remembered values (RememberedValues.hpp) of the last OK. Plain Qt
// Core: CommandSession asks, CommandPanel's menus tell.

// Whether made defaults are used: on unless MITCAD_PANEL_DEFAULTS is 0,
// which the UI test libraries set (as MITCAD_REMEMBER_PANEL_VALUES), so
// that a default made in one step never changes where a later starts.
bool panelDefaultsUsed();

// The settings key of an input's made default.
QString madeDefaultKey(const QString& command, const QString& input);

// The made default of an input; empty when none is kept.
QString madeDefault(const QString& command, const QString& input);

// Keeps `text` as the input's made default; an empty text clears it (an
// empty CAM field is Auto: back to the built-in start).
void makeDefault(const QString& command, const QString& input, const QString& text);

// Forgets the input's made default (Back to Built-in Default).
void clearMadeDefault(const QString& command, const QString& input);

} // namespace mitcad
