// SPDX-License-Identifier: MIT
// Where the Simulate workspace's cards over the 3D view go: see
// ViewLabelPlace.hpp.
#include "ViewLabelPlace.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <optional>

#include <QBrush>
#include <QPainter>
#include <QPainterPath>
#include <QPalette>
#include <QPen>

namespace mitcad {
namespace {

constexpr qreal kMarkEdge = 1.0; // the width of a mark's edge
constexpr qreal kMarkRing = 2.0; // and of its ring

// A label's sides, the best first.
constexpr std::size_t kSides = 6;
std::array<LabelSide, kSides> sidesOf(const LabelSpot& spot) {
  const QPointF& way = spot.along;
  // An arrow seen from its end shows no way: as without one.
  if (std::hypot(way.x(), way.y()) < 1.0) {
    return {LabelSide::Right, LabelSide::Left,     LabelSide::Above,
            LabelSide::Below, LabelSide::FarAbove, LabelSide::FarBelow};
  }
  if (std::abs(way.x()) >= std::abs(way.y())) {
    const bool right = way.x() > 0.0;
    return {right ? LabelSide::Right : LabelSide::Left, LabelSide::Above, LabelSide::Below,
            right ? LabelSide::Left : LabelSide::Right, LabelSide::FarAbove, LabelSide::FarBelow};
  }
  const bool down = way.y() > 0.0;
  return {down ? LabelSide::Below : LabelSide::Above, LabelSide::Right, LabelSide::Left,
          down ? LabelSide::Above : LabelSide::Below, down ? LabelSide::FarBelow : LabelSide::FarAbove,
          down ? LabelSide::FarAbove : LabelSide::FarBelow};
}

} // namespace

QString labelSideName(LabelSide side) {
  switch (side) {
  case LabelSide::Left:
    return QStringLiteral("left");
  case LabelSide::Above:
  case LabelSide::FarAbove:
    return QStringLiteral("above");
  case LabelSide::Below:
  case LabelSide::FarBelow:
    return QStringLiteral("below");
  case LabelSide::Right:
    break;
  }
  return QStringLiteral("right");
}

void drawViewMark(QPainter& painter, const QPointF& middle, ViewMark mark, const QColor& color, const QColor& edge,
                  qreal radius) {
  if (mark == ViewMark::None) {
    return;
  }
  if (mark == ViewMark::Dot) {
    painter.setPen(Qt::NoPen);
    painter.setBrush(edge);
    painter.drawEllipse(middle, radius + kMarkEdge, radius + kMarkEdge);
    painter.setBrush(color);
    painter.drawEllipse(middle, radius, radius);
    return;
  }
  const qreal line = radius - kMarkRing / 2.0; // the radius of the ring's middle line
  painter.setBrush(Qt::NoBrush);
  painter.setPen(QPen(edge, kMarkRing + 2.0 * kMarkEdge));
  painter.drawEllipse(middle, line, line);
  painter.setPen(QPen(color, kMarkRing));
  painter.drawEllipse(middle, line, line);
}

QImage viewMarkImage(ViewMark mark, const QColor& color, const QColor& edge, qreal radius, qreal ratio) {
  // An even side: the point lies between two pixels.
  const qreal side = 2.0 * std::ceil(radius + kMarkEdge + 0.5);
  const int pixels = std::max(1, static_cast<int>(std::ceil(side * ratio)));
  QImage image(pixels, pixels, QImage::Format_ARGB32_Premultiplied);
  image.setDevicePixelRatio(ratio);
  image.fill(Qt::transparent);
  if (mark == ViewMark::None) {
    return image;
  }
  QPainter painter(&image);
  painter.setRenderHint(QPainter::Antialiasing);
  drawViewMark(painter, QPointF(side / 2.0, side / 2.0), mark, color, edge, radius);
  painter.end();
  return image;
}

void drawViewCard(QPainter& painter, const QRectF& rect, const QPalette& palette) {
  QColor background = palette.color(QPalette::Window);
  background.setAlpha(235);
  QPainterPath path;
  path.addRoundedRect(rect, 6.0, 6.0);
  painter.fillPath(path, background);
  painter.setPen(QPen(palette.color(QPalette::Mid), 1.0));
  painter.setBrush(Qt::NoBrush); // only its border: not the marker's dot's colour
  painter.drawPath(path);
}

QRectF labelBox(const QPointF& at, const QSizeF& size, LabelSide side) {
  QPointF corner(at.x() + kLabelGap, at.y() - size.height() / 2.0);
  switch (side) {
  case LabelSide::Left:
    corner.setX(at.x() - kLabelGap - size.width());
    break;
  case LabelSide::Above:
    corner = QPointF(at.x() - size.width() / 2.0, at.y() - kLabelGap - size.height());
    break;
  case LabelSide::Below:
    corner = QPointF(at.x() - size.width() / 2.0, at.y() + kLabelGap);
    break;
  case LabelSide::FarAbove:
    corner = QPointF(at.x() - size.width() / 2.0, at.y() - kLabelGap - 2.0 * size.height());
    break;
  case LabelSide::FarBelow:
    corner = QPointF(at.x() - size.width() / 2.0, at.y() + kLabelGap + size.height());
    break;
  case LabelSide::Right:
    break;
  }
  return QRectF(corner, size);
}

std::vector<LabelSide> placeLabels(const std::vector<LabelSpot>& spots, const QRectF& area,
                                   const std::vector<QRectF>& keepOff) {
  std::vector<LabelSide> chosen;
  std::vector<QRectF> placed;
  chosen.reserve(spots.size());
  placed.reserve(spots.size());
  const auto free = [](const QRectF& box, const std::vector<QRectF>& taken) {
    return std::none_of(taken.begin(), taken.end(), [&box](const QRectF& other) { return other.intersects(box); });
  };
  for (const LabelSpot& spot : spots) {
    const std::array<LabelSide, kSides> sides = sidesOf(spot);
    std::optional<LabelSide> best;
    std::optional<LabelSide> apart; // off the other labels, at least
    for (const LabelSide side : sides) {
      const QRectF box = labelBox(spot.at, spot.size, side);
      if (!free(box, placed)) {
        continue;
      }
      if (area.contains(box) && free(box, keepOff)) {
        best = side;
        break;
      }
      if (!apart) {
        apart = side;
      }
    }
    const LabelSide side = best.value_or(apart.value_or(sides.front()));
    chosen.push_back(side);
    placed.push_back(labelBox(spot.at, spot.size, side));
  }
  return chosen;
}

std::optional<QPoint> nearestPlace(const QSize& size, const QRect& free, const std::vector<QRect>& obstacles, int margin,
                                   const QPoint& wanted) {
  const int leftmost = free.left() + margin;
  const int rightmost = free.right() + 1 - margin - size.width();
  const int highest = free.top() + margin;
  const int lowest = free.bottom() + 1 - margin - size.height();
  if (rightmost < leftmost || lowest < highest) {
    return std::nullopt;
  }
  // The nearest one lies where it is wanted or against an edge or a card.
  std::vector<int> across = {std::clamp(wanted.x(), leftmost, rightmost), leftmost, rightmost};
  std::vector<int> down = {std::clamp(wanted.y(), highest, lowest), highest, lowest};
  const auto offer = [](std::vector<int>& places, int place, int least, int most) {
    if (place >= least && place <= most) {
      places.push_back(place);
    }
  };
  for (const QRect& obstacle : obstacles) {
    offer(across, obstacle.right() + 1 + margin, leftmost, rightmost);
    offer(across, obstacle.left() - margin - size.width(), leftmost, rightmost);
    offer(down, obstacle.bottom() + 1 + margin, highest, lowest);
    offer(down, obstacle.top() - margin - size.height(), highest, lowest);
  }
  std::optional<QPoint> nearest;
  double least = 0.0;
  for (const int x : across) {
    for (const int y : down) {
      const double away = std::hypot(static_cast<double>(x) - wanted.x(), static_cast<double>(y) - wanted.y());
      if (nearest && away >= least) {
        continue;
      }
      const QRect kept = QRect(QPoint(x, y), size).adjusted(-margin + 1, -margin + 1, margin - 1, margin - 1);
      if (std::none_of(obstacles.begin(), obstacles.end(),
                       [&kept](const QRect& obstacle) { return obstacle.intersects(kept); })) {
        nearest = QPoint(x, y);
        least = away;
      }
    }
  }
  return nearest;
}

QPoint lowerLeftPlace(const QSize& size, const QRect& free, const std::vector<QRect>& obstacles, int margin) {
  const QPoint corner(free.left() + margin, free.bottom() + 1 - margin - size.height());
  QRect box(corner, size);
  // Each step passes one card: a few are more than the view ever has.
  for (int step = 0; step < 16 && free.contains(box); ++step) {
    const auto hit = std::find_if(obstacles.begin(), obstacles.end(), [&box, margin](const QRect& obstacle) {
      return obstacle.intersects(box.adjusted(-margin + 1, -margin + 1, margin - 1, margin - 1));
    });
    if (hit == obstacles.end()) {
      return box.topLeft();
    }
    if (hit->top() <= free.top() + free.height() / 2) {
      box.moveLeft(hit->right() + 1 + margin);
    } else {
      box.moveBottom(hit->top() - 1 - margin);
    }
  }
  return nearestPlace(size, free, obstacles, margin, corner).value_or(corner);
}

} // namespace mitcad
