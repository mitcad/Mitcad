// SPDX-License-Identifier: MIT
#pragma once

// Points spread over a face's triangles, where the view's pick places
// ("Pick places:", which the UI tests log at every input) try a whole body
// when no middle of its faces picks it (mitcad#3507). A body most of which
// lies inside another body of the same occurrence (a cube in a cylinder)
// shows only a part of its faces: their middles lie inside the other body,
// hidden, or at the other body's outline, where the other body takes a
// click within its pick width. The body is still picked by a click on the
// part of a face that shows; these points reach that part.
//
// For each of up to `triangles` triangles spread evenly over the face's
// triangulation (leaving out those `front` says turn away from the eye,
// view/PickFacing.hpp), its centroid and the three points halfway from the
// centroid to its corners, in the triangle's order: four points well
// inside each triangle, spread over a face of two large triangles too (a
// box's side). Moved by the face's location. None for a null face or one
// without a triangulation.
//
// OCCT geometry only, for app.unit.

#include <algorithm>
#include <cstddef>
#include <vector>

#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

namespace mitcad {

inline std::vector<gp_Pnt> pickSpread(const TopoDS_Face& face, int triangles, const std::vector<bool>* front) {
  std::vector<gp_Pnt> points;
  if (face.IsNull() || triangles <= 0) {
    return points; // BRep_Tool::Triangulation reads a null face's TShape
  }
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(face, location);
  if (mesh.IsNull() || mesh->NbTriangles() == 0) {
    return points;
  }
  const int total = mesh->NbTriangles();
  const int count = std::min(triangles, total);
  for (int k = 0; k < count; ++k) {
    const int t = 1 + static_cast<int>(static_cast<long long>(k) * total / count);
    if (front != nullptr && static_cast<std::size_t>(t - 1) < front->size() &&
        !(*front)[static_cast<std::size_t>(t - 1)]) {
      continue;
    }
    int a = 0;
    int b = 0;
    int c = 0;
    mesh->Triangle(t).Get(a, b, c);
    const gp_XYZ corners[3] = {mesh->Node(a).XYZ(), mesh->Node(b).XYZ(), mesh->Node(c).XYZ()};
    const gp_XYZ centroid = (corners[0] + corners[1] + corners[2]) / 3.0;
    points.push_back(gp_Pnt(centroid).Transformed(location.Transformation()));
    for (const gp_XYZ& corner : corners) {
      points.push_back(gp_Pnt((centroid + corner) / 2.0).Transformed(location.Transformation()));
    }
  }
  return points;
}

} // namespace mitcad
