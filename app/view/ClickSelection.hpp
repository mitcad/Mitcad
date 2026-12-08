// SPDX-License-Identifier: MIT
#pragma once

#include <QtCore/qnamespace.h>

namespace mitcad {

// "Click adds to the selection in the 3D view" (mitcad#3242, GitHub
// mitcad/Mitcad#822; Preferences › General, setting
// "view/clickAddsToSelection"), off by default: while it is on, a click in
// the 3D view outside sketch mode and outside command panels adds to the
// selection or removes from it, as Ctrl+click does; a click on empty space
// or Esc clears it, and a right click on what is not selected adds it.
// Windows, command inputs and sketch mode (which has its own "Click adds to
// the selection in sketches", sketch/SketchPreferences.hpp) are unchanged.
// It is read at each pick, so a change applies at once in every window.
bool viewClickAddsToSelection();
// Saves it; true when the saved value changed.
bool saveViewClickAddsToSelection(bool on);

// What a pick of the view (MainWindow::onPicked, no command panel open)
// does with the selection there was.
struct ClickSelectionRule {
  bool sketching = false; // sketch mode with no sketch tool running
  bool window = false;    // a window selection, not a click
  bool clickAdds = false; // the mode's click-adds preference (the sketch's or the 3D view's)
};

// Whether the pick keeps the selection and adds to it or removes from it
// (true), or replaces it (false). Ctrl or Shift adds, to a click and to a
// window, in sketch mode too (mitcad#3607, GitHub mitcad/Mitcad#1219), where
// Shift also widens a click to the filter's empty rows (mitcad#217). With
// the mode's click-adds preference a click that picked something adds too,
// and one on empty space clears unless the adding key is down; a window
// never follows the preference. Command (macOS) arrives as
// Qt::ControlModifier.
bool clickKeepsSelection(const ClickSelectionRule& rule, bool pickedSomething, Qt::KeyboardModifiers modifiers);

} // namespace mitcad
