// SPDX-License-Identifier: MIT
#pragma once

// The room a dressup has on a face beside its edge (mitcad#5723). A fillet
// of radius r on an edge whose faces' normals meet at the angle a touches
// each face r tan(a / 2) from the edge (r at a right angle), measured
// across the edge along the face. Where the face ends nearer than that at
// a sharp edge (a pocket's wall at its floor, the top beside a pocket at a
// neighbouring pocket's rim or the body's side), no rolling ball of that
// radius touches both faces within them: the rounding would cut past the
// face's end into the material beyond, or out of the body. A face that
// runs on tangentially into the next (the top into a rounded outer edge)
// does not end there: the ball rolls on onto that face.

#include <functional>
#include <optional>
#include <string>
#include <vector>

#include <gp_Pnt.hxx>

#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// Where a face beside an edge of a dressup's chain ends before the dressup
// reaches across it: the chain's edge, the face, the sharp edge the face
// ends at and the face beyond it, whether the two meet in an inside corner
// (concave: a pocket's floor beyond its wall), how far the dressup reaches
// along the face from the edge, how far the dressup of the far edge reaches
// back along it (0 unless that edge is in the chain too), how far the face
// runs from the edge (at the edge's middle, straight across it along the
// face) and the point where it ends there.
struct WallRoom {
  int edge = -1;
  int face = -1;
  int boundary = -1;
  int beyond = -1;
  bool inside = false;
  double reach = 0.0;
  double back = 0.0;
  double room = 0.0;
  gp_Pnt end;
};

// How many edges of a chain wall_room looks at where it is not told, at most
// (it runs after a failure, on an import's failed candidates too).
inline constexpr int kWallEdges = 48;

// Of the body's edges `chain` marks (>= 0: the selection with the tangent
// chains the sets follow, at most the first `most` looked at), with
// `reach(edge, face)` how far the dressup reaches from the edge along a
// face beside it (0: not looked at), the one whose face ends at a sharp
// edge nearer than the dressup reaches across it (its own reach and, where
// the far edge is in the chain too, that edge's reach back), the most of
// all (the smallest room over what it needs). Only faces whose line
// straight across the edge stays on their surface (planes, and the walls
// of extrusions across their edges along the extrusion) are looked at.
// None where every face has the room, and where the geometry kernel cannot
// tell.
std::optional<WallRoom> wall_room(const Shape& body, const std::vector<int>& chain,
                                  const std::function<double(int, int)>& reach, int most = kWallEdges);

// Whether the face's surface runs straight away from the middle of the edge,
// square to it, for `length` (within 1e-6 mm; false where it cannot be told).
// Between two such faces a rolling ball of radius r touches each r tan(a / 2)
// from the edge, a the angle between their normals.
bool straight_across(const Shape& body, int e, int f, double length);

// The fillet's refusal (its error text, without "fillet failed; ") where
// the sets' rounding is larger than a face beside its edge, for a failure
// whose error is `text`; none where the text names a cause of its own or
// every face has the room (dressup.cpp's rounding_past_wall, which fillet()
// asks after a failure; here for tests that cannot make the geometry
// kernel fail).
std::optional<std::string> fillet_wall_refusal(const Shape& given, const std::vector<FilletSet>& sets,
                                               const std::string& text);

} // namespace mitcad::geometry::detail
