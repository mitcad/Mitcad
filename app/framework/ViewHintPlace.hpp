// SPDX-License-Identifier: MIT
#pragma once

#include <algorithm>

#include <QMargins>
#include <QRectF>
#include <QSizeF>

namespace mitcad {

// Where the pill of a running command's view hint goes in the 3D view
// (Inspection::viewHint, mitcad#394; ManipulatorOverlay), in the view's
// coordinates (mitcad#2190): its top kViewHintTop below the part of the view
// that the cards floating over it cover (OcctViewer::overlayInsets: the
// Floating layout's title row and toolbar panel; none in the Docked layout,
// where the pill keeps its place 16 px from the view's top), and below the
// view's banner (ModeBanner) when one shows (`banner` not empty, the
// banner's rectangle in the view), kViewHintGap under it; centered between
// the left and the right insets and at most as wide as the room there
// (12 px from each side, as the banner; at least 120 px). `pill` is the
// size the pill wants: its text with the padding.
// The rendered view's message (RenderMode::placeMessage, mitcad#3054) goes
// the same way, at most 520 px wide, with `banner` the banner and a shown
// view hint together, so that it keeps below both.
constexpr double kViewHintTop = 16.0;
constexpr double kViewHintGap = 6.0;
constexpr double kViewHintSide = 12.0;

inline QRectF viewHintRect(const QSizeF& view, const QMargins& insets, const QRectF& banner, const QSizeF& pill) {
  const double left = insets.left() + kViewHintSide;
  const double room = std::max(120.0, view.width() - insets.left() - insets.right() - 2.0 * kViewHintSide);
  const double width = std::min(room, pill.width());
  double top = insets.top() + kViewHintTop;
  if (!banner.isEmpty()) {
    top = std::max(top, banner.bottom() + kViewHintGap);
  }
  return {left + (room - width) / 2.0, top, width, pill.height()};
}

// The orientation cube's corner moved by the user (mitcad#3347,
// OcctViewer::movedCubeArea; empty at the default place, where the cards
// and the insets keep the hint clear of it): a hint or message whose span
// across meets the corner's and whose top lies within it goes kViewHintGap
// below the corner.
inline QRectF belowMovedCube(QRectF place, const QRectF& cube) {
  if (cube.isEmpty()) {
    return place;
  }
  const bool across = place.left() < cube.right() && place.right() > cube.left();
  const double bottom = place.top() + std::max(1.0, place.height());
  if (across && place.top() < cube.bottom() && bottom > cube.top()) {
    place.moveTop(cube.bottom() + kViewHintGap);
  }
  return place;
}

} // namespace mitcad
