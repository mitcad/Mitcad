// SPDX-License-Identifier: MIT
#pragma once

// Regions of a sketch that fill each other's holes, united as regions before
// they are swept (mitcad#6080). Internal to the geometry library.

#include <map>
#include <string>
#include <vector>

#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

struct FilledRegions {
  // The regions left, each filled one under its own name.
  std::vector<Region> regions;
  // By the name of a region that others fill: the names of all the regions
  // it stands for, its own too, in the order they were given.
  std::map<std::string, NameList> names;
};

// The regions with every hole that another of them fills taken away: a hole
// whose loop is, segment by segment (the same names and the same numbers),
// the outer loop of exactly one other region. The two are then one area
// without the curve between them, with the holes of the filling region that
// nothing fills. The area is exactly that of the regions given; a hole that
// no region fills, or that a region fills only in part, stays, and so do
// regions that touch in any other way, which the caller joins as before.
//
// A plate drawn with a text on it is the case it is made for: the plate's
// area with the letters as its holes, the letters and the letters' counters,
// all selected. Swept apart they are some twenty solids a plate whose spline
// walls lie on each other in pairs, and their union took seconds to find
// every one of those walls and take it away again.
FilledRegions filled_regions(const std::vector<Region>& regions);

} // namespace mitcad::geometry::detail
