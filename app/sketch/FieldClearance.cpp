// SPDX-License-Identifier: MIT
#include "FieldClearance.hpp"

#include <algorithm>
#include <cmath>
#include <iterator>
#include <limits>
#include <utility>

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

bool inRoom(const QRectF& box, const FieldRoom& room) {
  return box.left() >= room.area.left() && box.right() <= room.area.right() && box.top() >= room.area.top() &&
         box.bottom() <= room.area.bottom() &&
         std::none_of(room.cards.begin(), room.cards.end(), [&box](const QRectF& card) {
           return card.adjusted(-kFieldCardGap, -kFieldCardGap, kFieldCardGap, kFieldCardGap).intersects(box);
         });
}

QRectF insideOf(QRectF box, const QRectF& bounds) {
  box.moveLeft(std::clamp(box.left(), bounds.left(), std::max(bounds.left(), bounds.right() - box.width())));
  box.moveTop(std::clamp(box.top(), bounds.top(), std::max(bounds.top(), bounds.bottom() - box.height())));
  return box;
}

double moveCost(const QRectF& row, const QRectF& moved, const QPointF& away) {
  const QPointF by = moved.center() - row.center();
  const double distance = std::hypot(by.x(), by.y());
  const double awayLength = std::hypot(away.x(), away.y());
  const double towards =
      awayLength > 1e-9 && distance > 1e-9
          ? std::max(0.0, -(by.x() * away.x() + by.y() * away.y()) / (awayLength * distance))
          : 0.0;
  return distance * (1.0 + towards);
}

std::optional<QRectF> nearestPlace(const QRectF& row, const QPointF& away, const FieldRoom& room,
                                   const PlaceTaken& taken) {
  const auto fits = [&room, &taken](const QRectF& box) { return inRoom(box, room) && !(taken && taken(box)); };
  if (fits(row)) {
    return row;
  }
  std::optional<QRectF> best;
  double bestCost = std::numeric_limits<double>::infinity();
  const auto consider = [&](const QRectF& box) {
    const double cost = moveCost(row, box, away);
    if (cost < bestCost && fits(box)) {
      best = box;
      bestCost = cost;
    }
  };
  // Beside the cards and the area's edges: the nearest place off the cards
  // alone is one of these, also a gap just as large as the row.
  const QRectF inside = insideOf(row, room.area);
  std::vector<double> lefts{inside.left(), room.area.left(), room.area.right() - row.width()};
  std::vector<double> tops{inside.top(), room.area.top(), room.area.bottom() - row.height()};
  for (const QRectF& card : room.cards) {
    lefts.push_back(card.left() - kFieldCardGap - row.width());
    lefts.push_back(card.right() + kFieldCardGap);
    tops.push_back(card.top() - kFieldCardGap - row.height());
    tops.push_back(card.bottom() + kFieldCardGap);
  }
  for (const double left : lefts) {
    for (const double top : tops) {
      consider(QRectF(QPointF(left, top), row.size()));
    }
  }
  if (!taken) {
    return best;
  }
  // Off what else is there: outward in every direction.
  constexpr int kDirections = 16;
  constexpr double kStep = 4.0;
  constexpr double kTurn = 6.283185307179586;
  const double reach = std::hypot(room.area.width(), room.area.height());
  for (int i = 0; i < kDirections; ++i) {
    const double angle = kTurn * i / kDirections;
    const QPointF direction(std::cos(angle), std::sin(angle));
    for (double t = kStep; t <= reach; t += kStep) {
      consider(insideOf(row.translated(direction * t), room.area));
    }
  }
  return best;
}

QRectF placeInRoom(const QRectF& row, double lead, const QPointF& away, const FieldRoom& room,
                   const std::vector<PlaceTaken>& taken) {
  std::vector<PlaceTaken> tries = taken;
  tries.emplace_back(); // the cards alone
  for (const double width : {row.width(), std::clamp(lead, 1.0, std::max(1.0, row.width()))}) {
    const QRectF part(row.topLeft(), QSizeF(width, row.height()));
    for (const PlaceTaken& each : tries) {
      if (const std::optional<QRectF> place = nearestPlace(part, away, room, each)) {
        return QRectF(place->topLeft(), row.size());
      }
    }
  }
  return insideOf(row, room.area);
}

double widestPlace(double height, const FieldRoom& room) {
  std::vector<double> tops{room.area.top(), room.area.bottom() - height};
  for (const QRectF& card : room.cards) {
    tops.push_back(card.top() - kFieldCardGap - height);
    tops.push_back(card.bottom() + kFieldCardGap);
  }
  double widest = 0.0;
  for (const double top : tops) {
    if (top < room.area.top() || top + height > room.area.bottom()) {
      continue;
    }
    // The cards in this row, from the left, and the gaps between them.
    std::vector<std::pair<double, double>> spans;
    for (const QRectF& card : room.cards) {
      if (card.top() - kFieldCardGap < top + height && card.bottom() + kFieldCardGap > top) {
        spans.emplace_back(card.left() - kFieldCardGap, card.right() + kFieldCardGap);
      }
    }
    std::sort(spans.begin(), spans.end());
    double from = room.area.left();
    for (const auto& span : spans) {
      widest = std::max(widest, std::min(span.first, room.area.right()) - from);
      from = std::max(from, span.second);
    }
    widest = std::max(widest, room.area.right() - from);
  }
  return widest;
}

int grownFieldLimit(int viewWidth, int widest) { return std::min(std::max(viewWidth / 3, kFieldGrowth), widest); }

std::array<QLineF, 4> sourceStrokes(const QPointF& at) {
  return {QLineF(at.x() - kSourceArm, at.y(), at.x() - kSourceGap, at.y()),
          QLineF(at.x() + kSourceGap, at.y(), at.x() + kSourceArm, at.y()),
          QLineF(at.x(), at.y() - kSourceArm, at.x(), at.y() - kSourceGap),
          QLineF(at.x(), at.y() + kSourceGap, at.x(), at.y() + kSourceArm)};
}

PreviewInk sourceInk(const AlignmentCues& cues) {
  PreviewInk ink;
  for (const QPointF& at : cues.sources) {
    ink.points.emplace_back(at.x() - kSourceArm, at.y() - kSourceArm, 2.0 * kSourceArm, 2.0 * kSourceArm);
  }
  return ink;
}

PreviewInk cueInk(const AlignmentCues& cues) {
  PreviewInk ink = sourceInk(cues);
  for (const QList<QPointF>& guide : cues.guides) {
    for (qsizetype i = 1; i < guide.size(); ++i) {
      ink.segments.emplace_back(guide.at(i - 1), guide.at(i));
    }
  }
  return ink;
}

namespace {

bool crossesPadded(const QRectF& rect, const PreviewInk& ink, double padding) {
  return crossesInk(rect.adjusted(-padding, -padding, padding, padding), ink);
}

PreviewInk joined(PreviewInk ink, const PreviewInk& more) {
  ink.segments.insert(ink.segments.end(), more.segments.begin(), more.segments.end());
  ink.points.insert(ink.points.end(), more.points.begin(), more.points.end());
  return ink;
}

// Where a widget goes: its corner on a whole pixel.
QRectF onPixels(const QRectF& rect) {
  return QRectF(QPointF(std::round(rect.left()), std::round(rect.top())), rect.size());
}

} // namespace

QRectF clearOfInkAndCues(const QRectF& shown, const QPointF& outward, const PreviewInk& preview,
                         const AlignmentCues& cues, double padding, double limit) {
  if (!cues.empty()) {
    for (const PreviewInk& kept : {cueInk(cues), sourceInk(cues)}) {
      const PreviewInk ink = joined(preview, kept);
      const QRectF clear = clearOfInk(shown, outward, ink, padding, limit);
      if (!crossesPadded(clear, ink, padding)) {
        return clear;
      }
    }
  }
  return clearOfInk(shown, outward, preview, padding, limit);
}

QRectF recheckedOffCues(const QRectF& onValue, const QRectF& placed, const QPointF& away, const FieldRoom& room,
                        const PlaceTaken& taken, const PreviewInk& preview, const AlignmentCues& cues,
                        double limit) {
  // A place found clear with the whole padding lost up to a pixel of it
  // when it was put on whole pixels: still clear.
  constexpr double kLeastPadding = kFieldInkPadding - 1.0;
  const PreviewInk all = cueInk(cues);
  if (!crossesPadded(placed, all, kLeastPadding)) {
    return placed;
  }
  const PreviewInk sources = sourceInk(cues);
  const bool overSource = crossesPadded(placed, sources, kLeastPadding);
  const bool overPreview = crossesPadded(placed, preview, kLeastPadding);
  const double moved = QLineF(onValue.center(), placed.center()).length();
  const auto search = [&](const PreviewInk& kept, bool offPreview) -> std::optional<QRectF> {
    const auto from = [&](const QRectF& row) {
      return nearestPlace(row, away, room, [&](const QRectF& place) {
        const QRectF at = onPixels(place);
        return QLineF(row.center(), at.center()).length() > limit || (taken && taken(at)) ||
               crossesPadded(at, kept, kFieldInkPadding) ||
               (offPreview && crossesPadded(at, preview, kFieldInkPadding));
      });
    };
    std::optional<QRectF> found = from(onValue);
    if (!found && moved > limit + 1.0) {
      found = from(placed);
    }
    return found;
  };
  // Off the preview first, as before the cues; over it only where the field
  // is over it already.
  for (const bool offPreview : {true, false}) {
    if (!offPreview && !overPreview) {
      break;
    }
    if (const auto found = search(all, offPreview)) {
      return onPixels(*found);
    }
    if (overSource) {
      if (const auto found = search(sources, offPreview)) {
        return onPixels(*found);
      }
    }
  }
  return placed;
}

} // namespace mitcad::sketch
