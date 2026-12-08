// SPDX-License-Identifier: MIT
// The piece Trim removes and Break splits off around a pick (mitcad#3681):
// see TrimPiece.hpp.
#include "TrimPiece.hpp"

#include <algorithm>
#include <cmath>
#include <limits>

#include "SketchModel.hpp"

namespace mitcad::sketch {

double sketchSize(const std::vector<CurveData>& curves) {
  V2 lo{std::numeric_limits<double>::infinity(), std::numeric_limits<double>::infinity()};
  V2 hi{-lo.x, -lo.y};
  const auto take = [&lo, &hi](const V2& p) {
    lo = V2{std::min(lo.x, p.x), std::min(lo.y, p.y)};
    hi = V2{std::max(hi.x, p.x), std::max(hi.y, p.y)};
  };
  for (const CurveData& c : curves) {
    const Curve2& curve = c.curve;
    if (curve.type == Curve2::Type::Spline) {
      // As the model: a spline's control points.
      for (const V2& p : curve.control) {
        take(p);
      }
    } else if (curve.type == Curve2::Type::Line) {
      take(curve.a);
      take(curve.b);
    } else {
      // Round curves: their ends and enough points between to come within
      // a ten-thousandth of their extremes.
      constexpr int kSamples = 256;
      for (int i = 0; i <= kSamples; ++i) {
        take(curve.at(curve.t0() + (curve.t1() - curve.t0()) * i / kSamples));
      }
    }
  }
  if (!std::isfinite(lo.x)) {
    return 1.0;
  }
  return std::max(dist(lo, hi), 1.0);
}

bool cutsCurves(const std::vector<CurveData>& curves, const QString& point) {
  bool used = false;
  for (const CurveData& c : curves) {
    if (!point.isEmpty() && (c.start == point || c.end == point)) {
      return true;
    }
    used = used || c.points.contains(point) || c.center == point;
  }
  return !used;
}

PieceRange trimRange(const std::vector<CurveData>& curves, const std::vector<PointData>& points, const CurveData& c,
                     const V2& at) {
  std::vector<double> cuts;
  for (const CurveData& other : curves) {
    if (other.id == c.id) {
      continue;
    }
    for (const V2& hit : intersections(c.curve, other.curve)) {
      cuts.push_back(c.curve.parameterOf(hit));
    }
  }
  // A closed spline (mitcad#783) wraps around over its parameter range as
  // a circle does over a turn.
  const bool closedSpline = c.curve.type == Curve2::Type::Spline &&
                            dist(c.curve.startPoint(), c.curve.endPoint()) <= 1e-9;
  const bool closed = c.curve.isClosed() || closedSpline;
  // Every lone point and curve end lying on it but its own (its ends,
  // centre and fit points, mitcad#783); one where a cut already is adds
  // none.
  const double on = kPointOn * sketchSize(curves);
  for (const PointData& p : points) {
    if (c.points.contains(p.id) || p.id == c.center || !cutsCurves(curves, p.id) || c.curve.distanceTo(p.at) > on) {
      continue;
    }
    const double u = c.curve.parameterOf(p.at);
    const V2 place = c.curve.at(u);
    const bool there = std::any_of(cuts.begin(), cuts.end(),
                                   [&](double cut) { return dist(c.curve.at(cut), place) <= on; });
    if (!there) {
      cuts.push_back(u);
    }
  }
  const double t = c.curve.parameterOf(at);
  double lo = c.curve.t0();
  double hi = c.curve.t1();
  const double period = closedSpline ? c.curve.t1() - c.curve.t0() : kTwoPi;
  if (closed) {
    std::sort(cuts.begin(), cuts.end());
    cuts.erase(std::unique(cuts.begin(), cuts.end(), [](double a, double b) { return std::abs(a - b) < 1e-9; }),
               cuts.end());
    if (cuts.size() >= 2) {
      const auto above = std::upper_bound(cuts.begin(), cuts.end(), t);
      hi = above == cuts.end() ? cuts.front() + period : *above;
      lo = above == cuts.begin() ? cuts.back() - period : *(above - 1);
    }
  } else {
    for (const double cut : cuts) {
      if (cut <= c.curve.t0() + 1e-9 || cut >= c.curve.t1() - 1e-9) {
        continue;
      }
      if (cut <= t) {
        lo = std::max(lo, cut);
      } else {
        hi = std::min(hi, cut);
      }
    }
  }
  PieceRange range;
  range.lo = lo;
  range.hi = hi;
  range.closedSpline = closedSpline;
  range.period = period;
  return range;
}

bool samePiece(const CurveData& c, const PieceRange& a, const PieceRange& b) {
  constexpr double kTolerance = 1e-9;
  if (c.curve.isClosed() || a.closedSpline) {
    return std::abs(std::remainder(a.lo - b.lo, a.period)) <= kTolerance &&
           std::abs(std::remainder(a.hi - b.hi, a.period)) <= kTolerance;
  }
  return std::abs(a.lo - b.lo) <= kTolerance && std::abs(a.hi - b.hi) <= kTolerance;
}

std::vector<V2> piecePoints(const CurveData& c, const PieceRange& range, double step) {
  std::vector<V2> piece;
  const double lo = range.lo;
  const double hi = range.hi;
  const double length = (hi - lo) * (c.curve.type == Curve2::Type::Line ? norm(c.curve.b - c.curve.a)
                                                                        : std::max(c.curve.radius, 1.0));
  const int count = c.curve.type == Curve2::Type::Line
                        ? 1
                        : std::clamp(static_cast<int>(std::abs(length) / std::max(step, 1e-6)), 8, 400);
  for (int i = 0; i <= count; ++i) {
    piece.push_back(c.curve.at(range.wrapped(c.curve, lo + (hi - lo) * i / count)));
  }
  return piece;
}

} // namespace mitcad::sketch
