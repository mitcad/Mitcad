// SPDX-License-Identifier: MIT
#pragma once

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// How far (mm) a target may reach past the tool and still count as cut away
// completely by a cut that left nothing of it: the import's geometric
// tolerance (mitcad#224, mitcad#5280).
inline constexpr double kCutAwayReach = 1e-2;

// (mitcad#2979, mitcad#5280) Whether a cut that left no piece of the target
// may have cut it away completely: it lies within the tool to
// kCutAwayReach. Its volume is no more than the tool's beyond the
// integrals' noise and a film of kCutAwayReach over its surface, a point
// inside each of its solids lies inside the tool, and where its volume
// exceeds the tool's beyond the noise, its vertices and the middles of its
// faces lie within kCutAwayReach of the tool. A cut that leaves nothing of
// a target that does not lie within its tool lost the target's faces.
bool lies_within(const Shape& target, const Shape& tool);

} // namespace mitcad::geometry::detail
