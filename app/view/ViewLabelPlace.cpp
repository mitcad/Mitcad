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
#include <QPen>

namespace mitcad {
namespace {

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

QImage viewMarkImage(ViewMark mark, const QColor& color, const QColor& edge, qreal radius, qreal ratio) {
  constexpr qreal kEdge = 1.0; // the edge's width
  constexpr qreal kRing = 2.0; // the ring's
  // An even side: the point lies between two pixels.
  const qreal side = 2.0 * std::ceil(radius + kEdge + 0.5);
  const int pixels = std::max(1, static_cast<int>(std::ceil(side * ratio)));
  QImage image(pixels, pixels, QImage::Format_ARGB32_Premultiplied);
  image.setDevicePixelRatio(ratio);
  image.fill(Qt::transparent);
  if (mark == ViewMark::None) {
    return image;
  }
  QPainter painter(&image);
  painter.setRenderHint(QPainter::Antialiasing);
  const QPointF middle(side / 2.0, side / 2.0);
  if (mark == ViewMark::Dot) {
    painter.setPen(Qt::NoPen);
    painter.setBrush(edge);
    painter.drawEllipse(middle, radius + kEdge, radius + kEdge);
    painter.setBrush(color);
    painter.drawEllipse(middle, radius, radius);
  } else {
    const qreal line = radius - kRing / 2.0; // the radius of the ring's middle line
    painter.setBrush(Qt::NoBrush);
    painter.setPen(QPen(edge, kRing + 2.0 * kEdge));
    painter.drawEllipse(middle, line, line);
    painter.setPen(QPen(color, kRing));
    painter.drawEllipse(middle, line, line);
  }
  painter.end();
  return image;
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
  return corner;
}

} // namespace mitcad
