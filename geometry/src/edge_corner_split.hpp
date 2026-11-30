// SPDX-License-Identifier: MIT
#pragma once

// Edges with a corner inside them (mitcad#2736): a B-spline edge whose
// curve has a knot repeated as often as its degree where its direction
// turns, the face beside it creased along a line through that point. A
// sketch's offset of a spline makes such curves: where the offset folds
// over, the stretch that folds is cut away and the two parts meet at a
// corner, one curve with a triple knot there (core/sketch/src/offset.rs);
// extruded, that curve is one side face creased at the corner, and its rim
// one edge that turns there.
//
// The geometry kernel's fillet and chamfer walk along an edge between two
// faces whose normals turn smoothly; across the crease the side face's
// normal jumps and the walk stops ("the distance may be too large for the
// edges", "the walk between the two faces fails"), at any size. So the
// faces of such a body that are only C0 continuous are split at their
// creases into C1 pieces that keep the face's names (the kernel's shape
// healing, ShapeUpgrade_ShapeDivideContinuity, as Shell does before its
// offset), which makes the crease an edge and the edge's corner a vertex,
// and every piece of the edge is filleted or chamfered: the corner is then
// one the kernel builds between two blended edges, as at any vertex.
// Internal to the geometry library.

#include <cstddef>
#include <map>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <TopoDS_Edge.hxx>

#include "mitcad/geometry/shape.hpp"
#include "vanishing_split.hpp"

namespace mitcad::geometry::detail {

// The direction of an edge's curve turns at a corner by more than this
// (radians); below it the curve is taken as smooth across the knot, as
// face_select.cpp's kSmoothAngle takes two faces as tangent.
constexpr double kEdgeCornerAngle = 1.0e-3;

// The parameters (of the edge's own curve, inside its range, increasing) of
// the corners inside the edge: the inner knots of its B-spline curve that
// are repeated as often as its degree and where its direction turns by
// more than kEdgeCornerAngle, more than 1e-3 mm from the edge's ends.
// Empty for an edge without such a corner (every edge whose curve is not a
// B-spline).
std::vector<double> edge_corner_parameters(const TopoDS_Edge& edge);

// A body with its creased faces split, and the edges of each set on it.
struct CornerSplit {
  ShapePtr body;
  // For each set, the names on `body` of the edges it owns: each piece of a
  // selected edge and each other selected edge by its own name there (a
  // name that finds that edge and edges of the same set only), once.
  std::vector<std::vector<std::string>> edges;
  // The edges of `body` that are pieces of a selected edge of the input:
  // the input edge's index and the piece's place along it (0 first, along
  // the edge's curve).
  std::map<int, std::pair<int, int>> pieces;
  // The renames from the split body's edge and vertex names to the input's
  // (vanishing_split.hpp): a piece's name to its edge's with its place, an
  // edge or vertex the split left as it was to its name in the input where
  // that differs.
  UnsplitNames names;
};

// `input` with its C0 faces split at their creases where an edge `owner`
// selects (owner[e]: the set of edge e, -1 for none; `sets` sets) has a
// corner inside it (edge_corner_parameters). None where no selected edge
// has one, the split leaves such an edge whole, a split face or edge
// cannot be told, or the split body is not valid; `why`, when given, then
// says which. The input is not changed: the split works on a copy.
std::optional<CornerSplit> split_at_edge_corners(const Shape& input, const std::vector<int>& owner,
                                                 std::size_t sets, std::string* why = nullptr);

} // namespace mitcad::geometry::detail
