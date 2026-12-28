// SPDX-License-Identifier: MIT
#pragma once

// Where the circles of a loft along a center line start (mitcad#7407).
// Internal to the geometry library.

#include <cstddef>
#include <vector>

#include "spine.hpp"

namespace mitcad::geometry::detail {

// Turns the circles among `sections` (one wire each, null for a point) round
// their own axes, so that each starts where the circle beside it in the list
// does, as the frame of `mode` carries them along the spine within
// `tolerance`. The kernel blends two circles pole by pole from start to start:
// turned against each other they are narrower between, and no cylinder or cone
// along a straight part. A circle has no corner, so it is the same section
// wherever it starts.
//
// Only starts less than a tenth of the way round apart are matched. The kernel
// cuts circles turned further at each other's starts, which keeps them round;
// they stay as they are, with the faces they have always made. The section
// `kept` is not turned: one on a body shares its edge with it.
//
// The wires given are not changed: a turned one is a new wire, its edge's name
// with it.
void match_circle_starts(const Spine& spine, const PipeMode& mode, std::vector<NamedWire>& sections, std::size_t kept,
                         double tolerance);

} // namespace mitcad::geometry::detail
