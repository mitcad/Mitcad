// SPDX-License-Identifier: MIT
#pragma once

// The Docked layout's panels in a form another computer can take
// (mitcad#3258, GitHub mitcad/Mitcad#971; app/COMMANDS.md "Exporting and
// importing settings"): Export Settings carries it in the "layout" group,
// where the kept arrangement of DockState.hpp (QMainWindow::saveState, the
// floating panels' frames and screens) never goes. Each panel of a fixed
// list of known panels, by its name, with the side of the window it is
// docked at, its place among the panels of that side and whether it shows:
// no Qt state, no screen names, no coordinates. A floating panel is carried
// as docked at the side it docks back to (the side it was floated from,
// else its own default side).
//
// Kept in the application's settings, group "dockLayout" (written at quit
// beside the kept arrangement, and from the window in use at export):
//   dockLayout/<panel>/area      "left", "right", "top" or "bottom"
//   dockLayout/<panel>/position  its place among the panels of that side, 0 first
//   dockLayout/<panel>/shown     true or false
// An imported arrangement (dockState/imported, kDockLayoutImportedKey in
// SettingsTransfer.hpp) is taken by the first window of the next start in
// place of the kept one; until then the window's arrangement is not kept
// over it at quit.

#include <QHash>
#include <QList>
#include <QString>
#include <QStringList>

#include <Qt>

class QMainWindow;
class QSettings;

namespace mitcad {

// The panels the arrangement may name, in the order they are written. A
// tutorial's pane, the Drawings panel and the Render workspace's panels are
// not among them: they open at their own places.
const QStringList& portableDockNames();

struct PortableDock {
  QString name;
  Qt::DockWidgetArea area = Qt::LeftDockWidgetArea;
  int position = 0;
  bool shown = true;
};

struct PortableDockLayout {
  // By side, then by position (the order they are placed in).
  QList<PortableDock> docks;
  bool valid() const { return !docks.isEmpty(); }
  // The dock's entry; nullptr when it names none.
  const PortableDock* find(const QString& name) const;
};

// "left", "right", "top", "bottom"; Qt::NoDockWidgetArea for anything else.
Qt::DockWidgetArea portableDockArea(const QString& text);
QString portableDockAreaText(Qt::DockWidgetArea area);

// The arrangement kept in `settings`: only known panels with a valid side;
// a place that is not a number puts the panel after the others of its side,
// and a visibility that is not true or false leaves it shown. Invalid when
// none is kept.
PortableDockLayout savedPortableDockLayout(const QSettings& settings);
// Replaces the kept arrangement (nothing kept for an invalid one).
void savePortableDockLayout(QSettings& settings, const PortableDockLayout& layout);

// The arrangement of `window`'s known docks (its direct children), but for
// `leftOut`; `shownOutside` count as shown although hidden now (the Start
// page, the Render workspace or a drawing hid them). A floating dock is
// taken at the side it docks back to, else at its side in `defaultAreas`.
PortableDockLayout portableDockLayoutOf(const QMainWindow& window, const QStringList& leftOut,
                                        const QStringList& shownOutside,
                                        const QHash<QString, Qt::DockWidgetArea>& defaultAreas);

// What applyPortableDockLayout did, for the log.
struct PortableDockRestore {
  QStringList placed;   // "browserDock right", "chatDock left hidden"
  QStringList absent;   // panels named that this window has not, or left out
};

// Gives `window`'s docks the arrangement: each one it names and the window
// has (not in `leftOut`) docked at its side, in its place among the docks
// placed there, shown or hidden. Docks it does not name stay as they are.
PortableDockRestore applyPortableDockLayout(QMainWindow& window, const PortableDockLayout& layout,
                                            const QStringList& leftOut);

// "browserDock right, chatDock left hidden" for the logs.
QString portableDockLayoutDescription(const PortableDockLayout& layout);

} // namespace mitcad
