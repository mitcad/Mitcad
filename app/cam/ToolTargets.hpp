// SPDX-License-Identifier: MIT
// The machines that the tools of a tool table can go to, in its menus:
// Copy to Machine and Move to Machine of Machines and Tools… and the
// Libraries window (CamToolTable.cpp), Add to Design of the Libraries window
// (CamToolLibraryDialog.cpp). One machine is an entry of the menu itself that
// names it, and its library when it is elsewhere; several are a submenu
// (mitcad#7264: no submenu of one entry). app/COMMANDS-3.md, "Machine
// libraries and the tool table".
#pragma once

#include <functional>

#include <QList>
#include <QString>

class QAction;
class QMenu;

namespace mitcad::cammachines {

struct ToolTarget {
  QString id;
  QString name; // as the menu shows it: Router 2 (grbl)
};

// Where a place's machines are: in the window's own list, in the design, in
// your library or in the project's.
enum class ToolPlaceKind { Here, Design, MyLibrary, ProjectLibrary };

struct ToolPlace {
  ToolPlaceKind kind = ToolPlaceKind::Here;
  QString label; // My library: a submenu's title
  QList<ToolTarget> machines;
};

// Adds Copy to Machine (`move`: Move to Machine) for the places: with one
// machine in all of them "Copy to Router 2 (grbl)", elsewhere "Copy to Router 2
// (grbl) in My Library"; with several the submenu, a place elsewhere with
// several machines a submenu of its own; with none a disabled entry that says
// why. `transfer` takes the place's index and the machine's id. Returns the
// entry (a submenu's own), disabled unless `enabled`.
QAction* addToolTransfer(QMenu& menu, const QList<ToolPlace>& places, bool move, bool enabled,
                         const std::function<void(int, const QString&)>& transfer);

// Adds Add to Design for the design's machines, likewise: "Add to Router 2 in
// This Design" for one.
QAction* addToolsToDesign(QMenu& menu, const QList<ToolTarget>& machines, bool enabled,
                          const std::function<void(const QString&)>& add);

} // namespace mitcad::cammachines
