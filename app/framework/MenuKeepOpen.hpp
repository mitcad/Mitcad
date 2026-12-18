// SPDX-License-Identifier: MIT
#pragma once

// Menu rows that leave their menu open when chosen (mitcad#5424, Cloud
// report #2078): the Selection Filters menu's filter rows, Unrestricted and
// Select All Filters, so that several filters are ticked and unticked with
// one opening of the menu. A marked row (setKeepsMenuOpen) of a menu given
// to keepMenuOpenOnMarkedRows runs as Qt runs a chosen row (its action
// triggered, a checkable one toggled, the menu's triggered signal), and the
// menu stays shown with the row current:
//
// - a left click on the row (the press in the menu, the release on the
//   row; a press on the menu's button dragged onto the row too, as Qt
//   chooses it);
// - Return, Enter or Space while the row is current (the arrow keys move
//   to it).
//
// Every other row (unmarked, a submenu's row, a row in a submenu) closes the
// menu as before, and so do a click outside it, Esc and a second click on
// the button that opened it: Qt's own handling, untouched. A disabled,
// hidden or separator row is never treated as marked.
//
// For the UI tests, once the menu is shown, each marked row's place in
// `window` (its centre, as the other "… at x,y" lines give theirs):
// "Menu Selection Filters row Bodies at x,y", and "Menu Selection Filters
// hidden" when it closes.

class QAction;
class QMenu;
class QWidget;

namespace mitcad {

// Marks a row that leaves its menu open (or, with false, unmarks it).
void setKeepsMenuOpen(QAction* action, bool keeps = true);
// Whether the row is marked and can be chosen now (enabled, visible, no
// separator and no submenu).
bool keepsMenuOpen(const QAction* action);

// Lets the menu's marked rows be chosen with the menu staying open; the
// rows' places logged relative to `window` (none without one). Once per
// menu; a second call does nothing.
void keepMenuOpenOnMarkedRows(QMenu* menu, QWidget* window);
// Whether keepMenuOpenOnMarkedRows was called for the menu.
bool keepsMarkedRowsOpen(const QMenu* menu);

} // namespace mitcad
