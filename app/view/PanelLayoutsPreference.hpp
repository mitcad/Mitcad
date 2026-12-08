// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Panel layouts (mitcad#3634, GitHub
// mitcad/Mitcad#1232, framework/PanelLayouts.hpp; app/COMMANDS.md "Panel
// layouts and design tags"): the list of captured Docked panel layouts,
// the default marked "(default)", and its buttons: Capture… (the design
// worked in, named), Apply (to the design worked in), Set as Default /
// Clear Default, Rename…, Move Up, Move Down and Remove. Each acts at once,
// in the dialog and in the Settings window alike, and logs "Panel layouts:
// 'Second screen' (default) | 'Wide'". Only in the Docked layout.

class QWidget;

namespace mitcad {

// The list and its buttons, `parent`'s child.
QWidget* createPanelLayoutsEditor(QWidget* parent);

} // namespace mitcad
