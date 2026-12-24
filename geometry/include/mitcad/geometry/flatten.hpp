// SPDX-License-Identifier: MIT
#pragma once

// Flatten (mitcad#6260): faces of a body laid flat as one net, without
// stretching and without any allowance (paper: no thickness), a new surface
// body whose faces lie in one plane.
//
// Each face is laid flat at its own size: a flat face as it is, a
// cylindrical, conical or oblique conical face by the development of
// face_development (sheet_develop.hpp). The faces are joined across the
// edges they share, as folds; an edge named among the cuts is left open. A
// face that closes round its axis is opened at its own seam, or along its
// straight line through the seam's point, with no gap.

#include <optional>
#include <string>
#include <vector>

#include <gp_Pnt.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

struct FlattenInput {
  // References of faces of the body; none: every face. The first one stays
  // where it is (unless `on_xy`).
  std::vector<std::string> faces;
  // References of edges where the net is cut open; one that lies between no
  // two of the faces changes nothing.
  std::vector<std::string> cut_edges;
  // A point on a face that closes round its axis: the face is opened along
  // its straight line through it.
  std::optional<gp_Pnt> seam;
  // The net in the XY plane, seen from above as the faces are seen from
  // outside, the lower left corner of its box at the origin. Otherwise in
  // the plane of the first face: its own, or the one that touches it along
  // the straight line its development starts at.
  bool on_xy = false;
};

// A fold of the net: a straight edge between two of its faces, by its name
// in the flat body, and the angle the faces are turned by there in the
// source, radians: above 0 where they rise towards the side the net is seen
// from (its faces' outward side). Faces that go on smoothly into each other
// have none.
struct FlattenFold {
  std::string edge;
  double angle = 0;
};

struct Flattened {
  ShapePtr body;
  std::vector<FlattenFold> folds;
};

// The net, its faces named "<feature>:flat(<face>)". The body is not
// changed. Throws in words, with the places: a face curved two ways or on
// no cylinder or cone, faces that are not joined, edges the faces do not lie
// joined along (the net closes on itself or the outlines do not match
// there), a seam's point on no closed face, and faces that would lie over
// each other.
Flattened flatten_faces(const std::string& feature, const Shape& body, const FlattenInput& input);

} // namespace mitcad::geometry
