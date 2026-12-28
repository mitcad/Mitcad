// SPDX-License-Identifier: MIT
#pragma once

// The Docked layout's docks kept between starts (mitcad#2070, GitHub
// mitcad/Mitcad#451, app/COMMANDS.md "The window's size and place"): at
// quit, beside the window's place, the active window's arrangement of its
// docks (QMainWindow::saveState: each dock's area, size, docked or floating,
// shown or hidden) and each floating dock's own frame and screen; restored
// in the first window of the next start, where a floating dock whose kept
// frame is not wholly on its connected screen goes back into its dock
// (floatingPlaceStays, WindowPlace.hpp). A new window takes the arrangement
// of the window it opens from, its floating docks at the same frames under
// the same rule (mitcad#3900). Nothing of it in the Floating layout or
// the AppKit frontend, and not in Export Settings (it names this machine's
// screens: Export Settings carries the arrangement without them,
// DockLayoutTransfer.hpp, mitcad#3258).
//
// Kept in the application's settings, group "dockState":
//   version   kDockStateVersion when it was saved
//   state     QMainWindow::saveState(kDockStateVersion)
//   docks     the docks the state stands for (the Render workspace's are
//             left out: they open at their own areas)
//   shown     docks saved as hidden only because the Start page or the
//             Render workspace hid them: shown after the restore
//   floating/<dock>/frame     a floating dock's frame (title bar and
//                             borders included), global logical pixels
//   floating/<dock>/geometry  its own area
//   floating/<dock>/screen    the name of the screen it was on

#include <QByteArray>
#include <QHash>
#include <QRect>
#include <QString>
#include <QStringList>

#include <Qt>

class QDockWidget;
class QMainWindow;
class QSettings;

namespace mitcad {

// Raised whenever a dock is renamed or added at another default area, so
// that an older arrangement is dropped rather than misapplied.
constexpr int kDockStateVersion = 1;

struct KeptDockState {
  struct Floating {
    QRect frame;
    QRect geometry;
    QString screen;
  };
  int version = 0;
  QByteArray state;
  QStringList docks;
  QStringList shown;
  QHash<QString, Floating> floating;
  bool valid() const { return !state.isEmpty(); }
};

// The kept arrangement (invalid when none is kept), kept, and forgotten
// (Restore Default Layout).
KeptDockState savedDockState(const QSettings& settings);
void saveDockState(QSettings& settings, const KeptDockState& kept);
void forgetDockState(QSettings& settings);
// The same in another group of the settings, the keys as above under
// `group` (a captured panel layout and a design's own arrangement,
// framework/PanelLayouts.hpp, mitcad#3634): "<group>/state",
// "<group>/floating/<dock>/frame" and the rest.
KeptDockState savedDockStateIn(const QSettings& settings, const QString& group);
void saveDockStateIn(QSettings& settings, const QString& group, const KeptDockState& kept);

// From now on `dock` remembers the place it floats at as it is hidden, until
// it is shown again (mitcad#6947, GitHub mitcad/Mitcad#1972). Once per dock;
// nothing for a null dock. The place Qt gives for a hidden floating panel is
// not the one it had: a window manager on X11 that takes the title bar off
// the window it unmaps moves the window to its frame's corner (GNOME on
// XWayland: from 1410,69 to 1410,32, or to 0,0). Kept so, with the title
// bar still counted above it, the panel's frame was above its screen, and
// the next start docked it: at each update installed from the Start page,
// which hides the docks.
void rememberPlaceWhileHidden(QDockWidget* dock);

// Where a floating `dock` is, or, hidden, where it was when it was last
// shown (rememberPlaceWhileHidden; else where Qt has it).
KeptDockState::Floating floatingPlaceOf(const QDockWidget& dock);

// A hidden floating `dock` back at floatingPlaceOf, before it is shown
// again. Nothing for one that is docked, shown or not moved meanwhile.
void placeWhereLastShown(QDockWidget* dock);

// The arrangement of `window`'s docks (its direct children with an object
// name) to keep: `leftOut` are not among its docks, `shownOutside` are
// kept as shown although hidden now. A floating dock at floatingPlaceOf.
KeptDockState dockStateOf(QMainWindow& window, const QStringList& leftOut, const QStringList& shownOutside);

// What a restore did, for the log.
struct DockRestore {
  bool restored = false;
  QString ignored;          // why a kept arrangement was not used
  QStringList docked;       // "<dock> docked: screen gone" and the like
  QStringList misplaced;    // docks the state does not name, not at their areas
};

// Gives `window`'s docks the kept arrangement. A dock the arrangement does
// not name (`leftOut`, or one added in a later version) keeps its area and
// visibility; one that is not at its area in `defaultAreas` afterwards is
// listed in `misplaced`, for placeDocksAtTheirAreas() once the window has
// shown. With `keepFloating` (the first window of a start, a window opened
// from another, a panel layout) a floating dock stays at its kept frame
// when floatingPlaceStays() says so, else (its screen gone, or the frame
// off its screen's available area: "<dock> docked: screen gone", "<dock>
// docked: off its screen at x,y wxh") it goes back into its dock; without
// it every floating dock goes back into its dock. A floating dock with
// FloatingPanelWindow's behaviour is made the system's window before it
// shows and is shown once, at its place (mitcad#4334): Qt's own restore
// does not show it as a tool window first.
DockRestore restoreDockState(QMainWindow& window, const KeptDockState& kept,
                             const QHash<QString, Qt::DockWidgetArea>& defaultAreas, const QStringList& leftOut,
                             bool keepFloating);

// The docks `names` docked at their areas in `defaultAreas`, shown or
// hidden as they are. Not on a window that has not shown since its last
// restoreState (see restoreDockState).
void placeDocksAtTheirAreas(QMainWindow& window, const QStringList& names,
                            const QHash<QString, Qt::DockWidgetArea>& defaultAreas);

// "browserDock right, timelineDock floating 100,80 400x200 on <screen>,
// chatDock right hidden" for the logs: the docks among `names`, the
// floating ones at floatingPlaceOf.
QString dockArrangementDescription(const QMainWindow& window, const QStringList& names);

// "left", "right", "top", "bottom" or "floating" for a dock of `window`.
QString dockAreaName(const QMainWindow& window, const QDockWidget& dock);

} // namespace mitcad
