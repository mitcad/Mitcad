// SPDX-License-Identifier: MIT
#pragma once

// A chamfer along a straight run of edges that crosses wedges left by
// earlier bevels (mitcad#4224).
//
// A wall's outer edge, a line between its side (a plane S) and its end (a
// plane P), is bevelled; earlier, the rim of a pocket close by was bevelled
// so deep that its bevel reaches the side, taking the end face away there:
// along those stretches the side meets the pocket's bevel (a plane F) in a
// sharp wedge instead of the end, on the same line. Chamfering the whole
// line (the end's pieces and the wedges, one set) gives one bevel along it,
// in one plane: the end's bevel runs straight on across the wedges, cutting
// the earlier bevels' faces, as the .f3d file's history has it. The
// geometry kernel cannot: along a wedge whose face F is square to the end's bevel, the
// bevel of each piece of the end meets F parallel to the line and can end
// nowhere ("the corner's computation gives no result"), and with the wedges
// left out its bevels end in corners of their own, 1.2 mm off.
//
// A run is a chain of selected straight edges of one equal-distance set,
// end to end on one line, all on the plane S: its first and last edges and
// any others between S and pieces of one plane P (the bevel's), at least
// one between S and another plane F, each a convex wedge narrower than the
// corner between S and P. Each end of the run is a vertex of exactly three
// faces, S, the piece of P and a plane the line leaves the body through, at
// most one of whose other two edges is selected (where three bevels meet,
// the corner type shapes the corner: no run). The bevel is the section of
// the end's bevel (its legs on S and P) swept along the whole line, cut off
// past the planes at the run's ends, and cut from the body. Its face is
// named <feature>:chamfer(<edge>), the run's edge on P with the lowest
// index; the body's faces keep their names.

#include <array>
#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

struct StraightRun {
  std::vector<int> edges; // the body's edges, in order along the line
  int set = -1;
  double distance = 0.0;
  std::string name; // the edge the bevel's face is named after
  // The line's two ends, the run's first and last vertices.
  gp_Pnt start;
  gp_Pnt end;
  // S and P along the line: each plane's normal out of the material and the
  // direction into the face from the line, square to it.
  gp_Dir side_normal;
  gp_Dir side_into;
  gp_Dir end_normal;
  gp_Dir end_into;
  // The planes the line leaves the body through at `start` and `end`, their
  // normals out of the material.
  std::array<gp_Pln, 2> caps;
};

// The runs of the body's selected edges (`owner`: each edge's set, -1 for
// none; `distances`: each set's equal distance, 0 for a set of another
// kind). Empty where there is none, or where an edge would lie in two.
std::vector<StraightRun> straight_runs(const Shape& body, const std::vector<int>& owner,
                                       const std::vector<double>& distances);

// `bevelled` (the body with the other selected edges bevelled) with the
// runs' bevels cut away. Null unless the cut gives one valid solid holding
// every run's bevel face and none of the cutting tool's other faces.
ShapePtr cut_straight_runs(const std::string& feature, const Shape& bevelled, const std::vector<StraightRun>& runs);

} // namespace mitcad::geometry::detail
