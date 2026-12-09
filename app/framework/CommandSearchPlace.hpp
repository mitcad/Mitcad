// SPDX-License-Identifier: MIT
#pragma once

// Where the Recent Commands window shows (R, mitcad#3849, app/COMMANDS.md
// "Recent Commands: Keep visible and its place"): centred over the 3D view
// as the command search opens until the user moves it by its handle, then
// where it was dropped, for as long as its design window is open. The
// window may go anywhere on the connected screens, onto another screen too;
// a place that is no longer wholly on one of them (a screen disconnected, a
// smaller resolution, dropped half off a screen's edge) is moved, and made
// smaller if needed, into one screen's available area as the design window's
// kept place is (fitFrameToScreens), so that the window stays reachable.
//
// The functions here are pure (plain Qt Core and Gui, no widgets); read by
// the unit test command_search_place.

#include <QList>
#include <QPoint>
#include <QRect>
#include <QSize>
#include <QString>

namespace mitcad {

// The window's frame of `size` at its default place: centred across
// `globalCenter` (the view's middle), a third of it above, as the command
// search opens.
QRect defaultCommandSearchFrame(const QPoint& globalCenter, const QSize& size);

// The index in `available` (the screens' available areas) of the screen
// that holds `point`; else of the screen nearest to it; -1 without screens.
int screenIndexNear(const QList<QRect>& available, const QPoint& point);

// The window's frame `frame` on the screens whose available areas are
// `available`: unchanged when it lies wholly within one of them; else moved,
// and made smaller where it is larger, into the screen that holds its
// middle, or, when no screen does (its screen disconnected), the screen of
// `ownerCenter` (the design window's middle).
QRect fitCommandSearchFrame(const QRect& frame, const QList<QRect>& available, const QPoint& ownerCenter);

// The keyboard's step on the window's handle (docs/ui-conventions.md, the
// orientation cube's handle: "Any overlay the user can move gets the
// same"): an arrow key moves the window this many pixels.
constexpr int kCommandSearchStep = 16;

// How a drag of the handle moves the window (mitcad#3921) on the window
// system `platformName` (QGuiApplication::platformName()), the window being
// `ownWindow` (Keep visible: a window of its own) or a popup of its design
// window:
// - SystemMove: the window system's own move (QWindow::startSystemMove):
//   on Wayland, where an application cannot place a window of its own, the
//   compositor moves it, onto another display too, and keeps its place;
// - FollowPointer: the window moved to the pointer as it goes and fitted to
//   the screens on the drop (xcb, Windows, macOS; a popup on Wayland, which
//   is placed relative to its design window).
enum class CommandSearchDrag { FollowPointer, SystemMove };
CommandSearchDrag commandSearchDrag(const QString& platformName, bool ownWindow);

// Whether the application places the window itself (mitcad#3921): the
// handle's arrow keys, Delete, Backspace and double-click move it, and its
// kept place is the one it was moved to. Not for a window of its own on
// Wayland: the compositor places it there.
bool commandSearchPlacesItself(const QString& platformName, bool ownWindow);

} // namespace mitcad
