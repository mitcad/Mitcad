// SPDX-License-Identifier: MIT
#pragma once

// A face's triangles held to the deviation asked for. OCCT's mesher checks
// its triangles against the surface as it puts points in, but ends without
// having met the deviation on some free-form faces: a mold's wall, lofted
// round an egg shape, came out with flats 5 mm long, 0.6 mm off at 0.005 mm
// asked for.

#include <array>
#include <cstddef>
#include <vector>

#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

namespace mitcad::io {

// A face's triangles: its points, placed as the face is, with the
// parameters of its surface at each, and three indices a triangle.
struct FaceTriangles {
  std::vector<gp_Pnt> points;
  std::vector<gp_Pnt2d> parameters;
  std::vector<std::array<int, 3>> triangles;
};

// How far the surface lies from the triangles (mm), at most: from each edge
// inside the face at its quarters and its middle, and from each triangle at
// its centroid. The edges on the face's boundary are not measured (they are
// their curves', shared with the faces beside). 0 for a plane.
double triangles_deviation(const TopoDS_Face& face, const FaceTriangles& mesh);

// Whether some of the face's surface lies further than `limit` (mm) from the
// triangles there: looked for where triangles_deviation measures, and told
// from its own answer by what the mesher left as it should be. That measures
// a point of the surface from the edge or triangle with the same parameters;
// where the parameters run unevenly, or round an apex whose one node stands
// for every direction, the point lies beside it, on a triangle next to it, and
// the surface is covered all the same. Here such a point is measured from
// every triangle at the corners of its edge or triangle. false for a plane.
bool surface_left(const TopoDS_Face& face, const FaceTriangles& mesh, double limit);

// The most triangles hold_deviation splits a face to unless told otherwise.
constexpr std::size_t kMostHeldTriangles = 2'000'000;

// Where the triangles are more than twice `deviation` off the surface, the
// edges inside the face that are more than `deviation` off are split, their
// new points on the surface, until none is (one from seam to seam of a tube
// too, whose ends are one place); the boundary keeps its points,
// so that the faces still meet. Triangles that hold twice the deviation all
// over stay exactly as they are. The points there were keep their places in
// `points`, the new ones follow them. No round of splitting begins once there
// are `most` triangles: a face that needs more stays with what it has. How
// many points were added.
std::size_t hold_deviation(const TopoDS_Face& face, FaceTriangles& mesh, double deviation,
                           std::size_t most = kMostHeldTriangles);

} // namespace mitcad::io
