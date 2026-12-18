// SPDX-License-Identifier: MIT
#pragma once

// A submenu that fills itself from the model as it opens (the context
// menus' Material ▸ and Appearance ▸, mitcad#5273). Qt opens a submenu
// from inside the menu above it (QMenu's delayed popup, the pointer resting
// on its row): the submenu's aboutToShow runs there, and Qt goes on with the
// submenu after it. A read of the model that has to wait (a job that gives
// way to reads, the selection card's, is stopped first and waited for with
// the window's events running) ran an event loop inside that opening, in
// which the pointer, a timer or a closing design could close the submenu or
// its parent menu, and Qt then went on with a submenu that was no longer
// there (a crash). fillMenuWhenShown fills the menu once: as it opens when
// the reads need no waiting, else after it has opened (once no job holds
// the model, or at once from the main loop where the reads give way), so no
// event loop runs inside the opening.

#include <functional>

#include <QString>

class QMenu;
class QObject;

namespace mitcad {

// How the reads of a menu's fill meet the model's jobs.
struct MenuReads {
  // Whether the reads run now without waiting: no job computes the model.
  // Unset: always.
  std::function<bool()> now;
  // Whether a job holds the model, so that the reads wait for its end; else
  // the job gives way to them.
  std::function<bool()> held;
  // Calls the function once no job computes the model, unless the object
  // is gone by then.
  std::function<void(QObject*, std::function<void()>)> whenIdle;
};

// Fills `menu` with `fill` once, as it is about to show for the first time
// or, when the reads would wait (reads.now false), right after that opening:
// once no job holds the model (reads.held and reads.whenIdle), else from the
// main loop. The menu shows what it has meanwhile and grows when the fill
// adds its entries; a sorted copy of it refills then (sortedMenuCopy). A
// later fill is logged "Menu <name> fills after it opens: <why>". Nothing
// runs once the menu is gone.
void fillMenuWhenShown(QMenu* menu, const QString& name, const MenuReads& reads, std::function<void()> fill);

} // namespace mitcad
