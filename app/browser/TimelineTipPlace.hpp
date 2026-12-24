// SPDX-License-Identifier: MIT
// Where a Timeline strip cell's or the marker's tooltip goes (mitcad#6004):
// never over the cell or the marker it tells about, so that a click on any
// part of the cell's icon reaches the cell. Qt puts a tooltip just below
// and right of the point it is given, which lay over the lower half of the
// icon. Plain Qt Core, for the unit test (tests/timeline_tip_place.cpp).
#pragma once

#include <algorithm>
#include <cmath>

#include <QPoint>
#include <QRect>
#include <QSize>
#include <Qt>

namespace mitcad {

// The gap between the cell or the marker and its tooltip, in pixels.
constexpr int kTimelineTipGap = 4;

// The top-left corner (global coordinates) of a tooltip of size `tip` for
// `anchor` (the cell or the marker, global coordinates) on a screen whose
// usable area is `screen`: right above the anchor, its bottom `gap` above
// the anchor's top, centered over it and moved in from the screen's left
// and right edges; below the anchor only where the screen has no room
// above. `preferBelow` turns the sides round (a 2D sketch's cell, whose
// steps card opens right above it, mitcad#5214): below the anchor, above it
// only where the screen has no room below. Where neither side has room, the
// side with more of it, the tooltip moved in from the screen's edges.
inline QPoint timelineTipPlace(const QSize& tip, const QRect& anchor, const QRect& screen, int gap,
                               bool preferBelow = false) {
  const int above = anchor.top() - gap - tip.height();
  const int below = anchor.bottom() + 1 + gap;
  const bool roomAbove = above >= screen.top();
  const bool roomBelow = below + tip.height() - 1 <= screen.bottom();
  int y = 0;
  if (roomAbove && (!preferBelow || !roomBelow)) {
    y = above;
  } else if (roomBelow) {
    y = below;
  } else {
    // No room on either side: the side with more of it, kept on the screen.
    const int spaceAbove = anchor.top() - screen.top();
    const int spaceBelow = screen.bottom() - anchor.bottom();
    y = spaceAbove >= spaceBelow ? std::max(screen.top(), above)
                                 : std::max(screen.top(), std::min(below, screen.bottom() + 1 - tip.height()));
  }
  int x = anchor.left() + (anchor.width() - tip.width()) / 2;
  x = std::min(x, screen.right() + 1 - tip.width());
  x = std::max(x, screen.left());
  return QPoint(x, y);
}

// The same rule as a request to a Wayland compositor (mitcad#6192), which
// places the tooltip itself: the program knows neither where its window is
// on the screen nor where the screen's edges are from it.
struct TimelineTipRequest {
  // The cell or the marker with the gap above and below it, in the
  // coordinates of the window it is in, in that window's native pixels.
  QRect anchor;
  // The anchor's edge the tooltip lies at, centered on it and away from it.
  Qt::Edge edge = Qt::TopEdge;
  // What the compositor may do where the screen has no room there
  // (xdg_positioner.constraint_adjustment): the anchor's other edge, then
  // moved in from the screen's edges.
  uint adjustment = 0;
};

// `anchor`: the cell or the marker in the coordinates of its window;
// `scale`: Qt's scale factor (QT_SCALE_FACTOR), native pixels to one of
// those. `gap` and `preferBelow` as for timelineTipPlace.
inline TimelineTipRequest timelineTipRequest(const QRect& anchor, double scale, int gap, bool preferBelow = false) {
  constexpr uint kSlideX = 1;
  constexpr uint kSlideY = 2;
  constexpr uint kFlipY = 8;
  // Outwards to whole pixels, so that the tooltip never lies on the cell.
  const int left = static_cast<int>(std::floor(anchor.left() * scale));
  const int top = static_cast<int>(std::floor((anchor.top() - gap) * scale));
  const int right = static_cast<int>(std::ceil((anchor.left() + anchor.width()) * scale));
  const int bottom = static_cast<int>(std::ceil((anchor.top() + anchor.height() + gap) * scale));
  TimelineTipRequest request;
  request.anchor = QRect(left, top, right - left, bottom - top);
  request.edge = preferBelow ? Qt::BottomEdge : Qt::TopEdge;
  request.adjustment = kSlideX | kSlideY | kFlipY;
  return request;
}

} // namespace mitcad
