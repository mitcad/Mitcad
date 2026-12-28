// SPDX-License-Identifier: MIT
#pragma once

#include <algorithm>
#include <array>
#include <cstddef>
#include <vector>

#include <Bnd_Box.hxx>
#include <Precision.hxx>
#include <gp_Pnt.hxx>

namespace mitcad {

// The points revealInView frames geometry in `box` by (mitcad#7005): the
// box's corners, each of its sides at least a tenth of its longest, so that
// an edge or a face seen end on is not framed by its thickness; the middle
// alone for a point, which has no size to frame (the view goes there and
// keeps its zoom). None for an empty box.
inline std::vector<gp_Pnt> framedCorners(Bnd_Box box) {
  if (box.IsVoid() || box.IsWhole()) {
    return {};
  }
  box.SetGap(0.0); // the geometry itself, not its tolerance
  std::array<double, 3> low{};
  std::array<double, 3> high{};
  box.Get(low[0], low[1], low[2], high[0], high[1], high[2]);
  double longest = 0.0;
  for (std::size_t i = 0; i < 3; ++i) {
    longest = std::max(longest, high[i] - low[i]);
  }
  if (longest <= Precision::Confusion()) {
    return {gp_Pnt((low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0, (low[2] + high[2]) / 2.0)};
  }
  for (std::size_t i = 0; i < 3; ++i) {
    const double missing = longest / 10.0 - (high[i] - low[i]);
    if (missing > 0.0) {
      low[i] -= missing / 2.0;
      high[i] += missing / 2.0;
    }
  }
  std::vector<gp_Pnt> corners;
  corners.reserve(8);
  for (const double x : {low[0], high[0]}) {
    for (const double y : {low[1], high[1]}) {
      for (const double z : {low[2], high[2]}) {
        corners.emplace_back(x, y, z);
      }
    }
  }
  return corners;
}

} // namespace mitcad
