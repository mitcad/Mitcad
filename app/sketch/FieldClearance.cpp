// SPDX-License-Identifier: MIT
#include "FieldClearance.hpp"

#include <algorithm>
#include <cmath>
#include <iterator>

namespace mitcad::sketch {

namespace {

// Whether `segment` crosses `rect` or lies in it.
bool segmentCrosses(const QLineF& segment, const QRectF& rect) {
  if (rect.contains(segment.p1()) || rect.contains(segment.p2())) {
    return true;
  }
  const QLineF sides[] = {
      QLineF(rect.topLeft(), rect.topRight()),
      QLineF(rect.topRight(), rect.bottomRight()),
      QLineF(rect.bottomRight(), rect.bottomLeft()),
      QLineF(rect.bottomLeft(), rect.topLeft()),
  };
  return std::any_of(std::begin(sides), std::end(sides), [&segment](const QLineF& side) {
    return segment.intersects(side, nullptr) == QLineF::BoundedIntersection;
  });
}

} // namespace

bool crossesInk(const QRectF& rect, const PreviewInk& ink) {
  return std::any_of(ink.segments.begin(), ink.segments.end(),
                     [&rect](const QLineF& segment) { return segmentCrosses(segment, rect); }) ||
         std::any_of(ink.points.begin(), ink.points.end(),
                     [&rect](const QRectF& point) { return point.intersects(rect); });
}

QRectF clearOfInk(const QRectF& shown, const QPointF& outward, const PreviewInk& ink, double padding,
                  double limit) {
  const double length = std::hypot(outward.x(), outward.y());
  const auto padded = [padding](const QRectF& rect) { return rect.adjusted(-padding, -padding, padding, padding); };
  if (length < 1e-9 || !crossesInk(padded(shown), ink)) {
    return shown;
  }
  const QPointF direction = outward / length;
  // A pixel at a time: the nearest clear place.
  for (double t = 1.0; t < limit; t += 1.0) {
    const QRectF moved = shown.translated(direction * t);
    if (!crossesInk(padded(moved), ink)) {
      return moved;
    }
  }
  return shown.translated(direction * std::max(0.0, limit));
}

std::optional<QLineF> fieldLeader(const QRectF& field, const QPointF& valueAt) {
  if (field.isEmpty() || field.contains(valueAt)) {
    return std::nullopt;
  }
  const QPointF edge(std::clamp(valueAt.x(), field.left(), field.right()),
                     std::clamp(valueAt.y(), field.top(), field.bottom()));
  return QLineF(edge, valueAt);
}

} // namespace mitcad::sketch
