// SPDX-License-Identifier: MIT
// The close-up of a pick list (mitcad#3544): where it goes and what it
// shows, in the view's widget pixels (PickCloseUpPlace.hpp).
#include "PickCloseUpPlace.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <initializer_list>

#include <QtGlobal>

namespace mitcad {

std::optional<CloseUpLayout> closeUpLayout(const QPointF& pointer, const QRect& view, const QRect& area,
                                           const QRect& list, const std::vector<QRect>& covered) {
  const auto clear = [&covered](const QRect& place) {
    return std::none_of(covered.begin(), covered.end(), [&place](const QRect& card) { return card.intersects(place); });
  };
  // Clear of the cards at any side first, a smaller one too (a card takes
  // the pointer over a close-up under it); else the largest that fits.
  for (const bool needClear : {true, false}) {
    for (const int side : kCloseUpSides) {
      const double reach = side / kCloseUpZoom;
      if (reach > view.width() || reach > view.height()) {
        continue;
      }
      // The area it enlarges: around the pointer, inside the view.
      const double left = std::clamp(pointer.x() - reach / 2.0, static_cast<double>(view.left()),
                                     static_cast<double>(view.left() + view.width()) - reach);
      const double top = std::clamp(pointer.y() - reach / 2.0, static_cast<double>(view.top()),
                                    static_cast<double>(view.top() + view.height()) - reach);
      const QRectF source(left, top, reach, reach);
      const QRect sourcePixels = source.toAlignedRect();
      // Beside the list, slid along its side into the area.
      const int highest = std::max(area.top(), area.bottom() + 1 - side);
      const int leftmost = std::max(area.left(), area.right() + 1 - side);
      const int beside = std::clamp(list.top(), area.top(), highest);
      const int along = std::clamp(list.left(), area.left(), leftmost);
      const QRect places[] = {QRect(list.right() + 1 + kCloseUpGap, beside, side, side),
                              QRect(list.left() - kCloseUpGap - side, beside, side, side),
                              QRect(along, list.bottom() + 1 + kCloseUpGap, side, side),
                              QRect(along, list.top() - kCloseUpGap - side, side, side)};
      const auto fits = [&](const QRect& place) {
        return area.contains(place) && !place.intersects(list) && !place.intersects(sourcePixels);
      };
      for (const QRect& place : places) {
        if (fits(place) && (!needClear || clear(place))) {
          return CloseUpLayout{place, source};
        }
      }
    }
  }
  return std::nullopt;
}

QPointF closeUpPoint(const QPointF& at, const QRectF& source) {
  return (at - source.topLeft()) * kCloseUpZoom;
}

int closeUpMarkAt(const std::vector<QPointF>& marks, const QPointF& position) {
  int found = -1;
  double nearest = kCloseUpReach;
  for (std::size_t i = 0; i < marks.size(); ++i) {
    const QPointF away = marks[i] - position;
    const double distance = std::hypot(away.x(), away.y());
    // Strictly nearer: of marks at the same place, the first.
    if (distance < nearest || (found < 0 && distance <= nearest)) {
      nearest = distance;
      found = static_cast<int>(i);
    }
  }
  return found;
}

std::vector<int> closeUpDistinctMarks(const std::vector<QPointF>& marks) {
  std::vector<int> kept;
  for (std::size_t i = 0; i < marks.size(); ++i) {
    const bool shared = std::any_of(kept.begin(), kept.end(), [&marks, i](int earlier) {
      const QPointF away = marks[i] - marks[static_cast<std::size_t>(earlier)];
      return std::hypot(away.x(), away.y()) < kCloseUpSharedPlace;
    });
    if (!shared) {
      kept.push_back(static_cast<int>(i));
    }
  }
  return kept;
}

std::optional<CloseUpTile> closeUpTile(const QRectF& source, const QSize& view, double ratio, double zoom) {
  if (source.isEmpty() || view.isEmpty() || ratio <= 0.0 || zoom <= 0.0) {
    return std::nullopt;
  }
  const double scale = ratio * zoom;
  const int totalWidth = qRound(view.width() * scale);
  const int totalHeight = qRound(view.height() * scale);
  const int left = qRound(source.left() * scale);
  const int top = qRound(source.top() * scale);
  const int width = std::min(qRound(source.width() * scale), totalWidth - left);
  const int height = std::min(qRound(source.height() * scale), totalHeight - top);
  if (left < 0 || top < 0 || width <= 0 || height <= 0) {
    return std::nullopt;
  }
  // The enlarged view's device pixels per widget pixel of the view, as
  // the tile cuts the view's frame (its total size rounded too).
  const double perX = static_cast<double>(totalWidth) / view.width();
  const double perY = static_cast<double>(totalHeight) / view.height();
  return CloseUpTile{QSize(totalWidth, totalHeight), QRect(left, top, width, height),
                     QRectF(left / perX, top / perY, width / perX, height / perY)};
}

} // namespace mitcad
