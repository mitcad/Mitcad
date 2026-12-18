// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QList>
#include <QPoint>
#include <QRect>

// Open windows follow the screens (mitcad#5442). A dialog shown while the
// screens were changing (a remote session disconnected, a display
// unplugged) was placed for screens that are no longer there, and Qt does
// not place it again: a save question stayed in a screen's corner far from
// its window. When a screen is added or removed or a screen's available
// area changes, every visible top-level dialog of MitCad (message boxes
// included) is placed again as QDialog places one it shows: centred on its
// parent window, inside the screen's available area, and kept there
// (keepWindowOnScreen). A dialog the user has moved since it was shown
// stays where it is while it is fully on a screen. A main window that is
// off every screen is moved onto the nearest one.
namespace mitcad {

// Where a dialog goes when the screens change: `frame` is its frame now,
// `parent` its parent window's frame (a null QRect: none), `screens` the
// screens' available areas and `moved` whether the user moved it since it
// was shown. The new top-left of its frame, or nothing when it stays.
std::optional<QPoint> dialogPlaceAgain(const QRect& frame, const QRect& parent, const QList<QRect>& screens,
                                       bool moved);

// A main window's frame off every screen's available area: the top-left
// that puts it inside the nearest one; nothing when it is on a screen.
std::optional<QPoint> windowOntoScreen(const QRect& frame, const QList<QRect>& screens);

// Every visible top-level dialog and main window placed again (as above)
// for `screens`, the available areas (empty: the screens' own). Nothing
// while there is no screen.
void placeWindowsAgain(const QList<QRect>& screens = {});

// From now on: placeWindowsAgain whenever a screen is added or removed or
// a screen's available area changes; where each dialog was placed when it
// was shown is kept, to tell the user's moves. Call once, after the
// QApplication exists; further calls do nothing.
void followScreenChanges();

} // namespace mitcad
