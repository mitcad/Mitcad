// SPDX-License-Identifier: MIT
#pragma once

#include <optional>
#include <vector>

#include <QPointF>
#include <QRect>
#include <QRectF>
#include <QSize>

namespace mitcad {

// Where the close-up of a pick list goes and what it shows (mitcad#3544,
// GitHub mitcad/Mitcad#1191, view/PickCloseUp.hpp): the arithmetic alone,
// in the view's widget pixels, read by the unit test pick_close_up.

// How much the close-up enlarges the area around the held pointer.
inline constexpr double kCloseUpZoom = 2.0;
// The close-up's sides tried, largest first (its area's side is this over
// kCloseUpZoom): a smaller one where the larger has no room; none below
// the smallest (the list alone then, as in a small view).
inline constexpr int kCloseUpSides[] = {176, 144, 112};
// Between the close-up and the list.
inline constexpr int kCloseUpGap = 8;
// How far from a point's mark the pointer over the close-up takes it.
inline constexpr double kCloseUpReach = 9.0;

struct CloseUpLayout {
  // The close-up's rectangle in the view.
  QRect place;
  // The area of the view it enlarges (kCloseUpZoom times): around the
  // pointer, moved inside the view where the pointer is near its edge.
  QRectF source;
};

// The close-up beside the pick list at `list`, for a press held at
// `pointer` in a view of `view` (its whole rectangle): to the right of the
// list, else to its left, below it or above it, the largest side of
// kCloseUpSides that has room, inside `area` (the view without what lies
// over its edges), covering neither the list nor the area it enlarges, and
// clear of the cards at `covered` where one place of any side is (a
// smaller side clear before a larger one under a card); none where no
// side fits.
std::optional<CloseUpLayout> closeUpLayout(const QPointF& pointer, const QRect& view, const QRect& area,
                                           const QRect& list, const std::vector<QRect>& covered);

// Where a point of the view at `at` lies in the close-up (its own
// pixels, from its top left corner) that enlarges `source`.
QPointF closeUpPoint(const QPointF& at, const QRectF& source);

// The mark under `position` in the close-up: the index into `marks` of the
// nearest within kCloseUpReach, the first of marks at the same place
// (candidates that share a screen position: the nearest row, the list
// keeps the others); -1 for none.
int closeUpMarkAt(const std::vector<QPointF>& marks, const QPointF& position);

// Marks closer together than this in the close-up (one pixel of the view)
// are one place: candidates that share a screen position, which the
// rounding of their projections sets a fraction of a pixel apart.
inline constexpr double kCloseUpSharedPlace = kCloseUpZoom;

// The marks kept of `marks` (in the list's order, nearest first): the
// indices of those with no earlier mark within kCloseUpSharedPlace, so
// that candidates at one place share the first one's mark.
std::vector<int> closeUpDistinctMarks(const std::vector<QPointF>& marks);

// The tile of the view a close-up's picture is rendered from
// (OcctViewer::closeUpPicture, mitcad#3738): the view enlarged `zoom`
// times in device pixels at the device pixel ratio `ratio`, and the part
// of it that shows `source` (the view's widget pixels), rounded to its
// device pixels as OCCT renders a tile. `drawn` is what the tile shows, in
// the view's widget pixels again: `source` moved and sized by that
// rounding, by up to half a device pixel at a ratio such as 1.25. The
// close-up's marks are placed by `drawn` (closeUpPoint) and its picture is
// drawn at its own size, so that a mark lies on its point in the picture.
struct CloseUpTile {
  QSize total;  // the enlarged view, device pixels
  QRect tile;   // its part, from the enlarged view's top left corner
  QRectF drawn; // what the tile shows, in the view's widget pixels
};

// The tile for `source` in a view of `view` (widget pixels); none where
// `source` is empty or not inside the view.
std::optional<CloseUpTile> closeUpTile(const QRectF& source, const QSize& view, double ratio, double zoom);

} // namespace mitcad
