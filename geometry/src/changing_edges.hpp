// SPDX-License-Identifier: MIT
#pragma once

// Edges whose two faces meet at an inside angle along a part of the edge and
// at an outside angle along another, split for the shell's offset where the
// angle passes through none (mitcad#5367).
//
// The geometry kernel's offset with rounded joins gives each edge one kind,
// judged for the whole edge: along an edge concave seen from the offset's
// side it rolls a tube, along a convex one it intersects the two offset
// faces. A loft of one face from a rounded rectangle to a circle leaves the
// plate it stands on leaning outwards at the corners and inwards along the
// sides, and meets a tube on its circle so too: one long edge, several
// changes. With one kind for all of it the tube or the intersection is
// missing along a part of the edge, and the offset does not close. Split at
// those points (vanishing_split.hpp, which finds them for the fillet), each
// piece has one kind: the same body, exactly, with more vertices. Internal
// to the geometry library.

#include <set>
#include <string>
#include <vector>

#include <gp_Pnt.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

struct ChangingEdges {
  // The body with those edges split, its faces with their names; null where
  // it has no such edge, or the split body is not valid.
  ShapePtr shape;
  // The removed faces' indices in it.
  std::set<int> removed;
  // The points the edges are split at.
  std::vector<gp_Pnt> points;
};

// `body` with its edges between two kept faces (not `removed`, indices into
// the body) split where they turn from convex to concave or back. The body
// itself is not changed. `why`, when given, says why a split body was not
// valid (empty where the body has no such edge).
ChangingEdges split_changing_edges(const Shape& body, const std::set<int>& removed, std::string* why = nullptr);

// `wall`, built from such a split body, with the pieces of the body's edges
// on its outside joined again at `points`: where exactly two edges with one
// curve meet at such a point, one edge with that curve in their place, so
// that the shell's outside has the edges the body has. The wall as it is
// where no edges are joined or the joined wall is not valid.
ShapePtr changing_edges_joined(const ShapePtr& wall, const std::vector<gp_Pnt>& points);

} // namespace mitcad::geometry::detail
