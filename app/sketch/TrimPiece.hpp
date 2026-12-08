// SPDX-License-Identifier: MIT
#pragma once

// The piece of a sketch curve that Trim removes and Break splits off around
// a pick, as the tools preview it (mitcad#3681). The rule is the model's
// (`core/sketch/src/modify.rs`, `crossings`): the curve is cut where other
// curves cross it and at every lone point and other curve's end lying on
// it (never its own ends, centre or fit points, mitcad#783, nor another
// curve's centre); an open curve's own ends are no cuts; a closed curve
// with fewer than two cuts is removed whole. Both sides are tested against
// one list of cases, core/sketch/src/trim_pieces_3681.json.

#include <vector>

#include <QString>

#include "SketchGeometry.hpp"

namespace mitcad::sketch {

struct CurveData;
struct PointData;

// How far a sketch point may lie from a curve, relative to the sketch's
// size (at least 1 mm), and still cut it: the model's POINT_ON.
inline constexpr double kPointOn = 1e-6;

// The parameters of the piece of a curve between the cuts around a pick:
// from `lo` to `hi`, which on a closed curve may run past the curve's range
// by up to one `period`.
struct PieceRange {
  double lo = 0.0;
  double hi = 0.0;
  bool closedSpline = false;
  double period = kTwoPi;

  // The curve's parameter of `u` on the piece (a closed spline's wrapped
  // into its range).
  double wrapped(const Curve2& curve, double u) const {
    if (closedSpline) {
      return u < curve.t0() ? u + period : u > curve.t1() ? u - period : u;
    }
    return u;
  }
};

// The size of a sketch as the model takes it for its tolerances: the
// diagonal of its curves' extent, at least 1 mm.
double sketchSize(const std::vector<CurveData>& curves);

// Whether the sketch point `point` cuts the other curves it lies on: a lone
// point (no curve uses it) or a curve's start or end; not a centre, an
// ellipse's major point, a conic's shoulder or a spline's inner point (the
// model's `cuts_curves`).
bool cutsCurves(const std::vector<CurveData>& curves, const QString& point);

// The piece of `c` around `at` between its cuts, among the sketch's
// `curves` and `points` (every point of the sketch, curves' ends too).
PieceRange trimRange(const std::vector<CurveData>& curves, const std::vector<PointData>& points, const CurveData& c,
                     const V2& at);

// Whether two ranges of one curve are the same piece (a closed curve's
// counted round, mitcad#2524).
bool samePiece(const CurveData& c, const PieceRange& a, const PieceRange& b);

// The points of a piece, about `step` mm apart (a line's: its ends).
std::vector<V2> piecePoints(const CurveData& c, const PieceRange& range, double step);

} // namespace mitcad::sketch
