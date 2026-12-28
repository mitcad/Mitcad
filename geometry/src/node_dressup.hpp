// SPDX-License-Identifier: MIT
#pragma once

// Roundings of the valleys where tubes meet, run on through their nodes
// (mitcad#1205).
//
// Where tubes of one radius meet with their axes crossing, the edge between
// two of them is a valley (an arc of the ellipse halfway between their
// axes), and its rounding is the ball rolling between the two cylinders.
// Where three tubes meet at a node, a small facet (the cap of a rod along
// the node's axis, narrower than the rounding) holds the three valleys'
// ends apart: OCCT's corners at the facet's vertices find no edge between
// the faces round them and fail. Built here instead, as the files' bodies
// have it: each valley's rounding, run on past its end through the node,
// is the material between the ball and the two cylinders; the roundings
// join the body together, and where they overlap at the node each keeps
// what lies outside the others (they meet along their crossings, the
// facet buried). Each rounding is OCCT's own, of the valley edge of the
// two tubes alone; a weighted tangent rounding's (mitcad#5074) is that
// rounding re-cut with the conic through the ball's contact points
// (reweight_blends in blend.hpp), so it keeps the rolling ball's contact
// lines and runs on through the node in the same way.
//
// (mitcad#5777) The construction's booleans run on all cores, and with
// MITCAD_DRESSUP_TRACE each fill's steps (its rolling ball, its conic
// re-cut, its cut by its rods, its cut by the third tubes) are timed.
// Where a fill's cut by its rods took a fuzzy value (a weighted valley's
// always does, rounding_less_rods below), the fills join the
// body with that value from the start (fuzzy_first_join in boolean.hpp): their
// faces lie on the tubes only within it, and the exact join and the merged
// one before the run that held were two runs of the kernel's union for
// nothing.

#include <string>
#include <vector>

#include <TopoDS_Shape.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// One edge's rounding: the body's edge and its radius; `weight` the
// tangency weight of a weighted tangent rounding (the conic's middle weight
// the weight times the circular arc's), 1 for the rolling ball.
struct NodeEdge {
  int edge = -1;
  double radius = 0.0;
  double weight = 1.0;
};

// The material a valley's rounding adds to its two rods, and the kernel's
// fuzzy value its cut took (mm, 0 for the exact cut): its faces on the rods
// lie on them only within that value.
struct RoundingLessRods {
  TopoDS_Shape fill;
  double fuzzy = 0.0;
};

// `rolled`, the rods with their valley rounded, less `rods`; `reweighted`
// where the rounding is a conic re-cut, which is always cut with a fuzzy
// value of 1e-5 mm: its faces are tangent to the rods within the re-cut's
// own accuracy only, and the last digits of the operands decided what the
// exact cut made of it (mitcad#6578). A null fill where the cut fails; a
// fill that is not one solid where no fuzzy value up to 1e-3 mm makes one.
RoundingLessRods rounding_less_rods(const TopoDS_Shape& rolled, const TopoDS_Shape& rods, bool reweighted);

// The body with the valleys' roundings joined to it, each named
// <feature>:fillet(<edge>) (a valley the booleans split into edges between
// the same two faces is one rounding, with all their names), the body's
// faces keeping their names. Null unless every edge is a concave edge
// between two convex cylinders of one radius whose axes cross, each end of
// its valley either on a plane (the end's third face) or at a vertex of a
// face of the body all of whose vertices end edges of the set, between
// convex cylinders (a node's facet, at least one of them), the edges of one
// valley share one weight, and the result is one valid solid with every
// rounding in it and nothing else of the roundings' pieces left.
ShapePtr node_fillet(const std::string& feature, const Shape& body, const std::vector<NodeEdge>& edges);

} // namespace mitcad::geometry::detail
