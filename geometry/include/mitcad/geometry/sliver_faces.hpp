// SPDX-License-Identifier: MIT
#pragma once

// Faces narrower than a tolerance (mitcad#4822): the import's stored bodies
// can hold bands between two edges that run within micrometres of each other
// (left by the operation that made them in the file), which the later
// operations replayed on those bodies fail on. Before an item runs on such a
// stored state, the import turns each band into the one edge its two sides
// are within the import's geometric tolerance of.

#include <string>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// What clean_sliver_faces did.
struct SliverCleaning {
  // The body with its narrow faces turned into edges; null when it has none.
  ShapePtr body;
  // How many faces were taken out.
  int faces = 0;
  // One line per face taken out (its width, where measured on the face also
  // the width between its edges' 3D curves, its length, mm, and its area,
  // mm2) and per face up to four times the tolerance wide that was kept,
  // with why, for the import's trace. A shell that does not close again
  // throws with these lines after its words.
  std::string details;
};

// A face of a solid is narrower than `tolerance` (mm) when every point of
// every edge of its boundary lies within `tolerance` of another of its edges
// (sampled along each edge: both sides of the band within the tolerance of
// each other along its whole length) and its area is at most `tolerance`
// times half its perimeter. The edges are measured by their 3D curves; where
// that finds no band within `tolerance` and an edge of the face has a
// tolerance over `tolerance` (its 3D curve may lie off the face by more than
// the band is wide, mitcad#5157), they are measured on the face too, by
// their curves on its surface (the face's own outline), and the narrower
// width counts; before the sewing, the edges of such a band taken out whose
// tolerance is over `tolerance` get 3D curves along that outline (on the
// new body's copy; each edge keeps its tolerance). Such a face that every edge shares with another
// face of its shell is a sliver to take out only where the shape check
// (BRepCheck) finds its solid invalid at it: on the face itself, or on a
// wire, edge or vertex of its boundary. A valid solid stays as it is, its
// narrow faces with it (they are its own faces). Each sliver is taken out of
// its shell, and the
// faces around it are sewn within `tolerance` (OCCT's sewing, local to them):
// the band's two sides become one edge, its ends' vertices one vertex, and an
// edge of a face around it not longer than `tolerance` (the band's end) is
// taken out of that face. The shells of the body without such faces stay as
// they are. A new body is built (the body is not changed); the faces keep
// their names, the faces taken out lose theirs. Throws (in words) when a
// shell does not close again after its narrow faces are taken out; the body
// then stays as it is with the caller.
SliverCleaning clean_sliver_faces(const Shape& body, double tolerance);

} // namespace mitcad::geometry
