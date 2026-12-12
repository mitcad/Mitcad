// SPDX-License-Identifier: MIT
#pragma once

// Roundings that take away a strip ending in a point at both ends, the ball
// resting on the strip's far edge (mitcad#4251).
//
// A strip here is a plane face bounded by two edges only, which meet at both
// its ends: the selected edge, between the strip and the face across it (a
// plane or a cylinder), and the strip's far edge. Such strips come where a
// round wall meets a boss or a pocket cut across it at the height of a
// step: a boss's top and bottom, a shallow pocket's ceiling and floor, each
// a narrow sliver between two curves. Where the rounding is wider than the
// strip (its ball tangent to both faces would touch the strip's plane past
// the far edge), its ball, tangent to the face across the edge, rests on the
// far edge instead: in each section square to the ball's path the rounding
// is the arc of the ball from its contact on that face to the far edge.
// Towards the strip's ends the ball's centre comes up to the strip's plane,
// where the rounding ends. What the rounding adds (a concave edge) or takes
// away (a convex edge) lies between it, the face across the edge and the
// strip's plane, and is cut by the face that meets the face across the edge
// at the strip's ends (the wall the boss stands on, the wall the pocket is
// cut into): past it there is no strip. The geometry kernel's ball cannot
// rest on an edge. The ways past narrow faces continue the strip's plane,
// where the ball touches it past the far edge instead (mitcad#1819's rule,
// which a groove's end cap rounded wider than it is high keeps): fillet()
// tries this only where those fail, as the outermost call's last try.

#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"
#include "mitred_dressup.hpp"

namespace mitcad::geometry::detail {

// The body with the roundings of the edges built so, one edge after the
// other, each rounding's face named <feature>:fillet(<edge>), the body's
// faces keeping their names (the face at the strip's ends, where the
// rounding's material is cut by it, names its new pieces). Null unless every
// edge is such a strip's edge whose ball rests on the far edge between two
// points inside it, the face across the edge square to the strip there, one
// face (a plane or a cylinder) meets the face across at both the strip's
// ends, holds the far edge's points where the ball ends and cuts the
// rounding there, and every result is one valid solid. The rounding's region
// is not joined or cut with a boolean, which loses it where the rounding
// touches that face at the ball's ends: the face across is split along the
// rounding's contacts and the strip and the piece beside the edge are
// replaced by the rounding and its two pieces on the face at the ends.
// Never throws but for cancelling.
ShapePtr rolled_on_strip_rims(const std::string& feature, const Shape& body, const std::vector<MitredEdge>& edges);

} // namespace mitcad::geometry::detail
