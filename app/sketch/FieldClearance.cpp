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

std::optional<QRectF> valueClearOfPicks(const QRectF& box, const QPointF& pointer, const QPointF& outward,
                                        const PreviewInk& candidates, double padding, double limit) {
  if (std::hypot(outward.x(), outward.y()) < 1e-9 ||
      !crossesInk(box.adjusted(-padding, -padding, padding, padding), candidates)) {
    return std::nullopt;
  }
  PreviewInk ink = candidates;
  ink.points.emplace_back(pointer.x() - kValuePointerClear, pointer.y() - kValuePointerClear,
                          2.0 * kValuePointerClear, 2.0 * kValuePointerClear);
  return clearOfInk(box, outward, ink, padding, limit);
}

std::optional<QLineF> pointerLeader(const QRectF& box, const QPointF& pointer) {
  std::optional<QLineF> leader = fieldLeader(box, pointer);
  if (!leader || leader->length() <= kValuePointerClear) {
    return std::nullopt;
  }
  leader->setLength(leader->length() - kValuePointerClear);
  return leader;
}

} // namespace mitcad::sketch
