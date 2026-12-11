// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <optional>
#include <utility>
#include <vector>

#include <gp_Pnt.hxx>

namespace mitcad::cmd {

// Curve on Face's insert (mitcad#4145, mitcad#4183): a click on the curve
// between two of its fit points adds a point there, in the order the curve
// runs through them. The curve is the preview's polyline; the points and
// the click must be in the same coordinates as it (Curve on Face takes the
// points and the click of a face of another component into the design, and
// the polyline from the curve's component, before asking).

// Where along a polyline the place nearest to `p` is: its length from the
// polyline's start, and its distance from `p`.
std::pair<double, double> alongPolyline(const std::vector<gp_Pnt>& line, const gp_Pnt& p);

// The index a point clicked at `at` takes among `points` when the click is
// within `reach` of the `curve` (a polyline through them) between two of
// them: the number of points before the click along the curve. None when
// the click is farther from the curve, when the curve has no length, or
// when it falls before the first point or after the last (a point added
// at the end then).
std::optional<std::size_t> fitPointInsertion(const std::vector<gp_Pnt>& curve, const std::vector<gp_Pnt>& points,
                                             const gp_Pnt& at, double reach);

} // namespace mitcad::cmd
