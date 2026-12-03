// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <utility>
#include <vector>

namespace mitcad {

// The patterns of sketch curves laid on the curves themselves (mitcad#3076,
// GitHub mitcad/Mitcad#1082 and #1085). Before, construction geometry and
// centre lines were drawn with OCCT's line stipple, which takes the dash
// from the pixel's place in the window: a pan slid the dashes along the
// curves, and the overlay's highlight, whose Qt dashes start at the
// curve's start and lengthen with the pen, never lay on them (a hovered or
// selected dashed curve looked doubled). Now every layer of a patterned
// curve (the curve, its halo, its copy through the bodies, the view's
// selection highlight and the sketch overlay's hover and selection) cuts
// the same pieces out of the curve: the same period in model units, laid
// from the same place along the curve, so their dashes and gaps coincide
// and a pan or an orbit carries them with the curve.
//
// The pieces are measured along the curve from its middle: the long dash
// of a period is centred there, so a curve and its reverse get the same
// pieces and both ends look alike. A closed curve (a circle, an ellipse, a
// closed spline) takes a whole number of periods, stretched or shrunk to
// fit, with a long dash centred on its seam (its start), so no broken dash
// shows there.
//
// The patterns are OCCT's earlier ones in a period of 16 pixels: dashed
// construction geometry 10 drawn, 6 apart; a dash-dot centre line a dash
// of 8, a gap of 3, a dot of 2 and a gap of 3.
enum class SketchDash { Solid, Dashed, DashDot };

// The period in view pixels (device independent; the view multiplies it by
// its line ratio for device pixels).
constexpr double kSketchDashPeriodPixels = 16.0;
// At most so many periods along one curve (a deep zoom on a long line):
// beyond, the period grows by steps of the square root of 2 until they
// fit (as the hidden edges' cappedDashPeriod).
constexpr std::size_t kSketchDashesMax = 20000;

// A drawn piece of a pattern: arc lengths along the curve, from <= to.
struct DashSpan {
  double from = 0.0;
  double to = 0.0;
};

// The drawn pieces of a curve `length` long in the pattern with the view's
// `period` (model units), in ascending order, cut at the curve's ends: the
// whole curve for a solid one, or when the period is not positive (no view
// size yet). `closed`: the curve ends where it starts. Nothing for a curve
// without length.
std::vector<DashSpan> sketchDashSpans(SketchDash dash, double length, double period, bool closed);

// The pieces shortened by `inset` at each end that is not an end of the
// curve (a piece keeps at least a twentieth of its length, about its
// middle). The view's lines in a core profile are drawn as quads whose
// ends reach half the line's width beyond each segment (OCCT patch 1840):
// the dashes there are laid short by that much so that they show as long
// as in the other profiles.
std::vector<DashSpan> insetDashSpans(const std::vector<DashSpan>& spans, double inset, double length);

// The arc lengths at the points of a polyline (`along`, as many as the
// points: 0 first, the polyline's length last) scaled so that the last is
// `length` (the curve's own length, which its chords fall short of): a
// circle's polyline cut evenly then measures as the circle does. Unchanged
// when either length is not positive.
void scaleAlong(std::vector<double>& along, double length);

// The pieces of a polyline for the spans, each a polyline of its own: the
// point at the span's start, the polyline's points inside it, the point at
// its end (points between two by `mix(a, b, t)`, t from 0 at a to 1 at b).
// `along` gives each point's arc length (ascending, as many as the points).
template <class Point, class Mix>
void cutAlong(const std::vector<Point>& points, const std::vector<double>& along, const std::vector<DashSpan>& spans,
              Mix mix, std::vector<std::vector<Point>>& pieces) {
  const std::size_t count = points.size();
  if (count < 2 || along.size() != count) {
    return;
  }
  // The point at arc length s on the segment that ends at point k.
  const auto at = [&](std::size_t k, double s) {
    const double start = along[k - 1];
    const double step = along[k] - start;
    if (!(step > 0.0)) {
      return points[k - 1];
    }
    const double t = (s - start) / step;
    return mix(points[k - 1], points[k], t < 0.0 ? 0.0 : t > 1.0 ? 1.0 : t);
  };
  std::size_t k = 1; // the segment a span starts in ends at point k
  for (const DashSpan& span : spans) {
    if (!(span.to > span.from) || span.from >= along.back()) {
      continue;
    }
    while (k + 1 < count && along[k] <= span.from) {
      ++k;
    }
    std::vector<Point> piece;
    piece.push_back(at(k, span.from));
    std::size_t j = k;
    while (j + 1 < count && along[j] < span.to) {
      piece.push_back(points[j]);
      ++j;
    }
    piece.push_back(at(j, span.to));
    pieces.push_back(std::move(piece));
    k = j;
  }
}

} // namespace mitcad
