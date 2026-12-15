// SPDX-License-Identifier: MIT
#include "GlyphRows.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>
#include <utility>

#include <QLineF>

namespace mitcad::sketch {
namespace {

double pointRectDistance(const QPointF& p, const QRectF& r) {
  const double dx = std::max({r.left() - p.x(), 0.0, p.x() - r.right()});
  const double dy = std::max({r.top() - p.y(), 0.0, p.y() - r.bottom()});
  return std::hypot(dx, dy);
}

double pointSegmentDistance(const QPointF& p, const QPointF& a, const QPointF& b) {
  const QPointF ab = b - a;
  const double length2 = QPointF::dotProduct(ab, ab);
  const double t = length2 > 0.0 ? std::clamp(QPointF::dotProduct(p - a, ab) / length2, 0.0, 1.0) : 0.0;
  const QPointF nearest = a + ab * t;
  return std::hypot(p.x() - nearest.x(), p.y() - nearest.y());
}

double segmentRectDistance(const QPointF& a, const QPointF& b, const QRectF& r) {
  const double fromEnds = std::min(pointRectDistance(a, r), pointRectDistance(b, r));
  if (fromEnds == 0.0) {
    return 0.0;
  }
  const QLineF segment(a, b);
  const QPointF corners[] = {r.topLeft(), r.topRight(), r.bottomRight(), r.bottomLeft()};
  double distance = fromEnds;
  for (std::size_t i = 0; i < 4; ++i) {
    const QLineF side(corners[i], corners[(i + 1) % 4]);
    if (segment.intersects(side, nullptr) == QLineF::BoundedIntersection) {
      return 0.0;
    }
    distance = std::min(distance, pointSegmentDistance(corners[i], a, b));
  }
  return distance;
}

// Whether two rects overlap or touch, also when one has no width or height
// (a single point's, a level line's bounds).
bool meet(const QRectF& a, const QRectF& b) {
  return a.left() <= b.right() && b.left() <= a.right() && a.top() <= b.bottom() && b.top() <= a.bottom();
}

// The hit box grows by a pixel on each side. Leave room for both hit boxes
// even at the boundary, which QRectF::contains includes.
constexpr double kGlyphGap = 2.5;

using Interval = std::pair<double, double>;

Interval overlapAlong(double start, double end, double boxStart, double boxEnd, double speed) {
  if (speed == 0.0) {
    const double infinity = std::numeric_limits<double>::infinity();
    return start < boxEnd && boxStart < end ? Interval{-infinity, infinity} : Interval{infinity, -infinity};
  }
  const double entry = (boxStart - end) / speed;
  const double exit = (boxEnd - start) / speed;
  return {std::min(entry, exit), std::max(entry, exit)};
}

} // namespace

double glyphRowStep(const QPointF& along) {
  // The icons themselves stay aligned to the screen. Their longer
  // projected spacing must separate them on at least one screen axis.
  return (kGlyphSize + kGlyphGap) / std::max(std::abs(along.x()), std::abs(along.y()));
}

GlyphCurve glyphCurve(std::vector<QPointF> outline) {
  GlyphCurve curve;
  if (!outline.empty()) {
    double left = outline.front().x();
    double right = left;
    double top = outline.front().y();
    double bottom = top;
    for (const QPointF& p : outline) {
      left = std::min(left, p.x());
      right = std::max(right, p.x());
      top = std::min(top, p.y());
      bottom = std::max(bottom, p.y());
    }
    curve.bounds = QRectF(QPointF(left, top), QPointF(right, bottom));
  }
  curve.outline = std::move(outline);
  return curve;
}

bool rectTouches(const QRectF& rect, const std::vector<QPointF>& outline) {
  const QRectF area = rect.adjusted(-2, -2, 2, 2);
  for (const QPointF& p : outline) {
    if (area.contains(p)) {
      return true;
    }
  }
  const QLineF sides[] = {QLineF(area.topLeft(), area.topRight()), QLineF(area.topRight(), area.bottomRight()),
                          QLineF(area.bottomRight(), area.bottomLeft()), QLineF(area.bottomLeft(), area.topLeft())};
  for (std::size_t i = 1; i < outline.size(); ++i) {
    const QLineF segment(outline[i - 1], outline[i]);
    for (const QLineF& side : sides) {
      if (segment.intersects(side, nullptr) == QLineF::BoundedIntersection) {
        return true;
      }
    }
  }
  return false;
}

double rectDistance(const QRectF& rect, const std::vector<QPointF>& outline) {
  if (outline.empty()) {
    return std::numeric_limits<double>::infinity();
  }
  if (outline.size() == 1) {
    return pointRectDistance(outline.front(), rect);
  }
  double distance = std::numeric_limits<double>::infinity();
  for (std::size_t i = 1; i < outline.size() && distance > 0.0; ++i) {
    distance = std::min(distance, segmentRectDistance(outline[i - 1], outline[i], rect));
  }
  return distance;
}

std::optional<double> clearDistance(const QRectF& row, const QPointF& direction, const std::vector<QRectF>& boxes,
                                    const std::vector<GlyphCurve>& curves, double limit) {
  // A box can block only one interval on this ray. Sort those intervals
  // once so that a long run of densely packed rows costs one sweep.
  std::vector<Interval> blocked;
  for (const QRectF& box : boxes) {
    const auto [left, right] = overlapAlong(row.left(), row.right(), box.left(), box.right(), direction.x());
    const auto [top, bottom] = overlapAlong(row.top(), row.bottom(), box.top(), box.bottom(), direction.y());
    const double entry = std::max(left, top);
    const double exit = std::min(right, bottom);
    if (entry < exit && entry < limit && exit > 0.0) {
      blocked.emplace_back(entry, exit);
    }
  }
  std::sort(blocked.begin(), blocked.end());
  auto next = blocked.begin();
  double distance = 0.0;
  while (distance <= limit) {
    for (; next != blocked.end() && next->first < distance; ++next) {
      if (next->second > distance) {
        distance = next->second + 1.0;
      }
    }
    if (distance > limit) {
      break;
    }
    const QRectF at = row.translated(direction * distance);
    const QRectF around = at.adjusted(-kGlyphCurveClearance, -kGlyphCurveClearance,
                                      kGlyphCurveClearance, kGlyphCurveClearance);
    const bool nearCurve = std::any_of(curves.begin(), curves.end(), [&](const GlyphCurve& curve) {
      return meet(curve.bounds, around) && rectDistance(at, curve.outline) <= kGlyphCurveClearance;
    });
    if (!nearCurve) {
      return distance;
    }
    if (!std::isfinite(limit)) {
      break;
    }
    distance += 1.0;
  }
  return std::nullopt;
}

QPointF glyphRowOffset(const QRectF& row, const QPointF& normal, const std::vector<QRectF>& texts,
                       const std::vector<QRectF>& rows, const std::vector<GlyphCurve>& curves,
                       const std::vector<QPointF>& own) {
  return glyphRowPlace(row, normal, texts, rows, curves, own).offset;
}

std::optional<QPointF> compactMarkOffset(const GlyphRowPlace& full, const std::vector<QRectF>& symbols,
                                         const QRectF& mark, const QPointF& normal,
                                         const std::vector<QRectF>& texts, const std::vector<QRectF>& rows,
                                         const std::vector<GlyphCurve>& curves, const std::vector<QPointF>& own) {
  if (symbols.size() < 2 || full.nearby) {
    return std::nullopt;
  }
  // Clear of the displaced row's symbols too: they are drawn there, beside
  // the mark, while the row is revealed.
  std::vector<QRectF> placed = rows;
  for (const QRectF& symbol : symbols) {
    placed.push_back(symbol.translated(full.offset));
  }
  const GlyphRowPlace place = glyphRowPlace(mark, normal, texts, placed, curves, own);
  if (!place.nearby) {
    return std::nullopt;
  }
  return place.offset;
}

GlyphRowPlace glyphRowPlace(const QRectF& row, const QPointF& normal, const std::vector<QRectF>& texts,
                            const std::vector<QRectF>& rows, const std::vector<GlyphCurve>& curves,
                            const std::vector<QPointF>& own) {
  const QPointF n = normal.isNull() ? QPointF(0.0, -1.0) : normal;
  // Clear of the texts, the rows before it and the curves near enough to
  // meet within its moves.
  std::vector<QRectF> boxes = texts;
  boxes.reserve(texts.size() + rows.size());
  for (const QRectF& placed : rows) {
    boxes.push_back(placed.adjusted(-kGlyphGap, -kGlyphGap, kGlyphGap, kGlyphGap));
  }
  const double margin = kGlyphCurveClearance + 1.0;
  const QRectF area = row.translated(n * kGlyphMoveLimit)
                          .united(row.translated(-n * kGlyphMoveLimit))
                          .adjusted(-margin, -margin, margin, margin);
  std::vector<GlyphCurve> nearby;
  for (const GlyphCurve& curve : curves) {
    if (!curve.outline.empty() && meet(curve.bounds, area)) {
      nearby.push_back(curve);
    }
  }
  const std::optional<double> forward = clearDistance(row, n, boxes, nearby, kGlyphMoveLimit);
  if (forward && *forward == 0.0) {
    return GlyphRowPlace{QPointF(), true};
  }
  const std::optional<double> backward = clearDistance(row, -n, boxes, nearby, kGlyphMoveLimit);
  if (forward || backward) {
    const bool useForward = forward && (!backward || *forward <= *backward);
    return GlyphRowPlace{useForward ? n * *forward : -n * *backward, true};
  }
  // Curves can fill the available space. Preserve the clearance between
  // interactive overlays and favor the side clear of the points (mitcad#4564:
  // a symbol over a circle's centre took its clicks and drags), then of our
  // own geometry.
  const double infinity = std::numeric_limits<double>::infinity();
  const double aheadOfBoxes = clearDistance(row, n, boxes, {}, infinity).value();
  const double behindOfBoxes = clearDistance(row, -n, boxes, {}, infinity).value();
  // The points (single-point curves) in the band this fallback can reach:
  // past the boxes on either side, a move limit farther.
  const double reach = std::max(aheadOfBoxes, behindOfBoxes) + kGlyphMoveLimit;
  const QRectF band = row.translated(n * reach)
                          .united(row.translated(-n * reach))
                          .adjusted(-reach - margin, -reach - margin, reach + margin, reach + margin);
  std::vector<GlyphCurve> points;
  for (const GlyphCurve& curve : curves) {
    if (curve.outline.size() == 1 && meet(curve.bounds, band)) {
      points.push_back(curve);
    }
  }
  const auto nearPoint = [&points](const QRectF& at) {
    return std::any_of(points.begin(), points.end(), [&at](const GlyphCurve& point) {
      return rectDistance(at, point.outline) <= kGlyphCurveClearance;
    });
  };
  // Past the boxes and clear of the points within a move limit beyond
  // them; else just past the boxes. Without points, just past the boxes.
  const double ahead = points.empty() ? aheadOfBoxes
                                      : clearDistance(row, n, boxes, points, aheadOfBoxes + kGlyphMoveLimit)
                                            .value_or(aheadOfBoxes);
  const double behind = points.empty() ? behindOfBoxes
                                       : clearDistance(row, -n, boxes, points, behindOfBoxes + kGlyphMoveLimit)
                                             .value_or(behindOfBoxes);
  // Over a point counts more than over its own geometry.
  const auto cost = [&](const QRectF& at) { return (nearPoint(at) ? 2 : 0) + (rectTouches(at, own) ? 1 : 0); };
  const int aheadCost = cost(row.translated(n * ahead));
  const int behindCost = cost(row.translated(-n * behind));
  // The nearer side clear of them; when neither is, the original side.
  const bool useAhead = aheadCost == behindCost ? aheadCost != 0 || ahead <= behind : aheadCost < behindCost;
  QPointF offset = n * (useAhead ? ahead : -behind);
  double distance = useAhead ? ahead : behind;
  if (distance > kGlyphMoveLimit) {
    const QPointF along(n.y(), -n.x());
    for (const QPointF& direction : {along, -along}) {
      const double sideways = clearDistance(row, direction, boxes, points, distance).value_or(distance);
      if (sideways < distance && !rectTouches(row.translated(direction * sideways), own)) {
        offset = direction * sideways;
        distance = sideways;
      }
    }
  }
  return GlyphRowPlace{offset, false};
}

} // namespace mitcad::sketch
