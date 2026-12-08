// SPDX-License-Identifier: MIT
#pragma once

// Where the Timeline's own window comes back (mitcad#3663, GitHub
// mitcad/Mitcad#1238; app/COMMANDS.md "The Timeline hidden, revealed and in
// a window of its own"): the Floating layout's Timeline in a window of its
// own keeps its place between starts, also on a second display, and comes
// back on a display that is connected when the kept one is gone.

#include <QList>
#include <QMargins>
#include <QRect>
#include <QString>

#include "../framework/WindowPlace.hpp"

namespace mitcad {

// The window's own area (without the system's title bar and borders) at the
// next start, from the kept `frame` (with them; invalid when not known),
// `geometry` and the name of its `screen`:
//   - the kept area where it is on that connected screen
//     (floatingPlaceStays: also when the system tiled it to an edge or
//     maximized it and its borders reach past the screen);
//   - otherwise (that screen gone, the window half off it) the kept frame
//     moved, and made smaller where it is larger, into the available area
//     of the connected screen `preferred` (an index into `screens`, the
//     design window's screen; out of range: the first), its own area inside
//     it by the kept borders;
//   - invalid when no area was kept (the window's first opening).
inline QRect timelineWindowGeometry(const QRect& frame, const QRect& geometry, const QString& screen,
                                    const QList<ScreenArea>& screens, int preferred) {
  if (!geometry.isValid()) {
    return {};
  }
  const QRect kept = frame.isValid() && frame.contains(geometry) ? frame : geometry;
  if (floatingPlaceStays(kept, geometry, screen, screens)) {
    return geometry;
  }
  QList<QRect> available;
  for (const ScreenArea& area : screens) {
    available.append(area.available);
  }
  if (available.isEmpty()) {
    return geometry;
  }
  const QMargins borders(geometry.left() - kept.left(), geometry.top() - kept.top(), kept.right() - geometry.right(),
                         kept.bottom() - geometry.bottom());
  return fitFrameToScreens(kept, available, preferred).marginsRemoved(borders);
}

} // namespace mitcad
