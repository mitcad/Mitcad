// SPDX-License-Identifier: MIT
#include "DimensionReach.hpp"

#include <algorithm>
#include <cmath>
#include <utility>
#include <vector>

#include <QLineF>

namespace mitcad::sketch {

namespace {

// The part of the segment from `p` to `q` inside `area`, as the segment's
// parameters (0 at `p`, 1 at `q`); none when it misses the area.
std::optional<std::pair<double, double>> clipped(const QPointF& p, const QPointF& q, const QRectF& area) {
  const double dx = q.x() - p.x();
  const double dy = q.y() - p.y();
  const double towards[4] = {-dx, dx, -dy, dy};
  const double room[4] = {p.x() - area.left(), area.right() - p.x(), p.y() - area.top(), area.bottom() - p.y()};
  double from = 0.0;
  double to = 1.0;
  for (int k = 0; k < 4; ++k) {
    if (std::abs(towards[k]) < 1e-12) {
      // Parallel to this side: inside it or not at all.
      if (room[k] < 0.0) {
        return std::nullopt;
      }
      continue;
    }
    const double t = room[k] / towards[k];
    if (towards[k] < 0.0) {
      from = std::max(from, t);
    } else {
      to = std::min(to, t);
    }
    if (from > to) {
      return std::nullopt;
    }
  }
  return std::make_pair(from, to);
}

QPointF lerp(const QPointF& p, const QPointF& q, double t) { return p + (q - p) * t; }

} // namespace

std::optional<QPointF> valueInReach(const QPolygonF& arc, const QPointF& placed, const QRectF& reach) {
  if (!reach.isValid() || reach.isEmpty() || reach.contains(placed) || arc.isEmpty()) {
    return std::nullopt;
  }
  if (arc.size() == 1) {
    return reach.contains(arc.first()) ? std::optional<QPointF>(arc.first()) : std::nullopt;
  }
  // The pieces of the arc inside the reach, joined into runs where one
  // continues the other.
  using Run = std::vector<QLineF>;
  std::vector<Run> runs;
  bool open = false; // the last segment's piece reached its end
  for (int i = 0; i + 1 < arc.size(); ++i) {
    const QPointF& p = arc.at(i);
    const QPointF& q = arc.at(i + 1);
    const auto part = clipped(p, q, reach);
    if (!part) {
      open = false;
      continue;
    }
    if (!open || part->first > 1e-9) {
      runs.emplace_back();
    }
    runs.back().emplace_back(lerp(p, q, part->first), lerp(p, q, part->second));
    open = part->second >= 1.0 - 1e-9;
  }
  if (runs.empty()) {
    return std::nullopt;
  }
  const auto length = [](const Run& run) {
    double sum = 0.0;
    for (const QLineF& piece : run) {
      sum += piece.length();
    }
    return sum;
  };
  const auto longest = std::max_element(runs.begin(), runs.end(),
                                        [&length](const Run& a, const Run& b) { return length(a) < length(b); });
  // Its middle along the arc.
  double left = length(*longest) / 2.0;
  for (const QLineF& piece : *longest) {
    const double l = piece.length();
    if (left <= l) {
      return l > 0.0 ? piece.pointAt(left / l) : piece.p1();
    }
    left -= l;
  }
  return longest->back().p2();
}

std::optional<ArcRunOn> arcRunOn(double start, double span, double value) {
  constexpr double kTwoPi = 6.283185307179586476925;
  // A direction this close to an end counts as on it (radians).
  constexpr double kOnEnd = 1e-9;
  const double length = std::abs(span);
  if (!std::isfinite(start) || !std::isfinite(span) || !std::isfinite(value) || length >= kTwoPi - kOnEnd) {
    return std::nullopt;
  }
  const double sign = span >= 0.0 ? 1.0 : -1.0;
  // The value's direction from the start, turning the sweep's way, in
  // [0, 2 pi).
  double turn = std::fmod((value - start) * sign, kTwoPi);
  if (turn < 0.0) {
    turn += kTwoPi;
  }
  if (turn <= length + kOnEnd || turn >= kTwoPi - kOnEnd) {
    return std::nullopt;
  }
  const double past = turn - length; // beyond the end
  const double before = kTwoPi - turn; // short of the start
  if (past <= before) {
    return ArcRunOn{start + span, start + span + sign * past, false};
  }
  return ArcRunOn{start, start - sign * before, true};
}

} // namespace mitcad::sketch
