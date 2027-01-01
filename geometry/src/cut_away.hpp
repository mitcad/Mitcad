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
// exceeds the tool's beyond the noise, or a solid is too thin to have a point
// proved inside it (mitcad#8038), its vertices and the middles of its
// faces lie within kCutAwayReach of the tool. A cut that leaves nothing of
// a target that does not lie within its tool lost the target's faces.
bool lies_within(const Shape& target, const Shape& tool);

// (mitcad#7895) Whether a cut that left `piece` as one of several took the
// target apart where the tool (within `reach` of it) is not: the target was
// one solid whose faces hang together over their edges, and the piece does
// not touch the tool. A cut parts such a body only along the tool, so each
// piece of a right result touches it. False for a target whose parts met
// only along an edge or at a point before the cut: they come apart rightly.
bool comes_loose(const Shape& target, const Shape& piece, const Shape& tool, double reach);

} // namespace mitcad::geometry::detail
