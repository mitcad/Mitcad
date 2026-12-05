// SPDX-License-Identifier: MIT
#pragma once

// A submenu kept open while the pointer leaves the menu straight from the
// submenu's entry (mitcad#3505, follow-up of mitcad#2998).
//
// With SH_Menu_SubMenuDontStartSloppyOnLeave (IconSizeStyle), an open
// submenu stays open when the pointer leaves it and every menu. Left by
// that: the pointer leaving the menu straight from the submenu's entry
// (File under the title row's ☰ menu) did not go through the submenu, and
// the menu's own timer, which Qt restarts on every pointer move over that
// entry, closed the submenu when it ran out with the pointer outside.
//
// keepSubmenusOpen() watches a menu and every submenu it has or gains: it
// notes where the pointer was last seen in their mouse moves, and while
// that place is on no open menu, a timer of a menu whose current entry has
// its submenu open does not reach the menu, so the submenu stays open. The
// pointer back on the menu lets the timer through again: another entry
// switches the submenus after the menu delay as before, and a command,
// Escape, a click outside and the arrow keys are not touched
// (tests/submenu_stray_pointer.cpp).

class QMenu;

namespace mitcad {

// `menu`'s open submenus (and theirs) kept open while the pointer is off
// every open menu. The watcher lives with `menu`.
void keepSubmenusOpen(QMenu& menu);

} // namespace mitcad
