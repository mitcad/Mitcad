// SPDX-License-Identifier: MIT
#pragma once

// The groups of a fillet's edges whose roundings cannot meet, built one
// after the other where all of them at once fail (dressup.cpp,
// groups_apart, mitcad#2165): which group's way past the narrow faces the
// build of all of them at once has run already (mitcad#5445).

#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// Of `groups` (each a list of edges of `body`, `owner` giving each selected
// edge's set and -1 for the others), the one whose edges have a face
// beside them that counts as narrow for a rounding reaching `contact`
// along its faces (narrower than that reach, or exactly as wide: the faces
// the fillet's way past the narrow faces works past), where it is the only
// such group; -1 where no group or several have one. The groups lie apart
// (no shared vertex, nowhere within twice the reach of each other), and
// the others take no face away: that group's way past the narrow faces is
// the one the build of all the edges at once ran, past the same faces, with
// edges of the other groups only far from them. Never throws but for
// cancelling.
int lone_narrow_group(const Shape& body, const std::vector<int>& owner, const std::vector<std::vector<int>>& groups,
                      double contact);

} // namespace mitcad::geometry::detail
