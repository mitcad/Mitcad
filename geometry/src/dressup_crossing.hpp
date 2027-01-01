// SPDX-License-Identifier: MIT
#pragma once

// A dressup's line on a flat face beside its edges that would cross itself
// (mitcad#4563). On a flat face, the line a chamfer's bevel meets the face
// along runs parallel to the edge, as far in from it as the bevel reaches
// along that face. Where the edge bends towards the face's inside (a convex
// arc of radius r, its centre on the face's side: a rounded corner the
// chain runs round), that line is an arc of radius r - d; once the reach d
// is larger than r it turns inside out and crosses itself, and the
// geometry kernel's bevel folds over there into spikes and thin faces.
//
// Only edges between faces meeting convexly are looked at: a dressup of
// concave edges round such a corner is mitred there (remnants_mitred,
// mitcad#1821), and a fillet's rolling ball walks round a corner rounded
// more tightly than it (port patch 0250, mitcad#297); neither crosses
// itself.

#include <functional>
#include <optional>
#include <vector>

#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// The smallest radius with which `edge` bends towards the inside of the
// flat `face` beside it along its length (its curvature in the face's
// plane where the centre lies on the face's side): the farthest a line on
// the face parallel to the edge may lie from it without crossing itself.
// None where the face is not a plane, the edge is straight or bends only
// away from the face, or the edge is not on the face once (a seam). With
// `swept` also on a face extruded along a line, its bend measured within the
// surface: for the words of a rounding that failed, not to refuse one before.
std::optional<double> inward_bend_radius(const TopoDS_Edge& edge, const TopoDS_Face& face, bool swept = false);

// Where a dressup's line crosses itself: the body's edge, the flat face
// beside it the line lies on, the edge's other face (the rounded corner),
// how far the dressup reaches along the flat face and the bend's radius.
struct CrossingBend {
  int edge = -1;
  int face = -1;
  int rounded = -1;
  double reach = 0.0;
  double radius = 0.0;
};

// Of the body's edges `chain` marks (>= 0: the selection with the tangent
// chains the sets follow) between faces meeting convexly, with
// `reach(edge, face)` how far the dressup reaches from the edge along a
// face beside it (0: not looked at), the one whose reach on a flat face
// goes past the radius the edge bends towards that face with
// (inward_bend_radius), the most of all (the smallest radius over reach).
// None where every reach fits (equal to the radius included: the line
// ends in a point there, it does not cross itself). `swept`: as for
// inward_bend_radius.
std::optional<CrossingBend> crossing_bend(const Shape& body, const std::vector<int>& chain,
                                          const std::function<double(int, int)>& reach, bool swept = false);

} // namespace mitcad::geometry::detail
