// SPDX-License-Identifier: MIT
#pragma once

// Profile offsets (mitcad#3211): sketch regions offset in their sketch plane
// before a solid Extrude or Revolve builds them, as the feature's own
// setting; the sketch keeps its curves.

#include <vector>

#include "mitcad/geometry/profile.hpp"

namespace mitcad::geometry {

// Each region offset in the frame's plane by `distance` mm: positive grows
// its area (the outer loop moves out, the holes shrink), negative shrinks
// it (the outer loop moves in, the holes grow). The loops are offset as a
// thin wall's along a profile are: sharp corners where the moved curves
// meet, the curves of a corner the offset closes left out. Each region
// keeps its name; each segment is named after the source segment it comes
// from (several segments may come from one). A hole the outward offset
// closes up is left out. Lines and arcs come out as lines and arcs, other
// curves as B-splines within 1e-6 mm of their exact offset. Zero returns
// the regions as they are. Throws std::invalid_argument, saying in words
// what is wrong, when the distance is not a number, when an inward offset
// leaves nothing of a region or splits one into pieces, and when a hole
// runs into the outline or into another hole.
std::vector<Region> offset_regions(const Frame& frame, const std::vector<Region>& regions, double distance);

} // namespace mitcad::geometry
