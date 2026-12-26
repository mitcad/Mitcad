// SPDX-License-Identifier: MIT
#pragma once

// Geometry of named faces and edges for the features that refer to them:
// the plane a hole starts on, the axis of a revolution, the cylinder of a
// thread. All throw std::invalid_argument when the name resolves to nothing
// or to geometry of the wrong kind.

#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <gp_Ax1.hxx>
#include <gp_Pln.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// The plane of a planar face (all pieces of a split one), through the
// middle of the face, its normal pointing out of the material.
gp_Pln face_plane(const Shape& shape, const std::string& face);

// A cylindrical face (all pieces of a split one).
struct CylinderFace {
  // On the cylinder's axis, at the face's low end along the axis of the
  // cylinder's surface; the direction is that axis.
  gp_Ax1 axis;
  double radius = 0.0;
  // The face's extent along the axis, from `axis`'s origin.
  double length = 0.0;
  // The material lies outside the cylinder (a hole's wall).
  bool internal = false;
};

CylinderFace face_cylinder(const Shape& shape, const std::string& face);

// A conical face (mitcad#473: profiles wrapped onto cones).
struct ConeFace {
  gp_Pnt apex;
  // From the apex along the axis, where the radius grows.
  gp_Dir axis;
  double half_angle = 0.0; // radians, in (0, pi/2)
  // The material lies outside the cone (a countersink's wall).
  bool internal = false;
};

ConeFace face_cone(const Shape& shape, const std::string& face);

// A cone past an end of a cylinder (mitcad#6703: a countersink or a chamfer
// at the end of a thread), by its places along the cylinder's axis from the
// axis's origin.
struct EndCone {
  // Where the cone is as wide as the cylinder.
  double junction = 0.0;
  // Its faces' two ends, the one towards the cylinder and the other.
  double near_end = 0.0;
  double far_end = 0.0;
  // How much its radius changes per length along the axis, above 0.
  double slope = 0.0;
};

// The cones of the shape on the axis of `cylinder`, their material on its
// side, that open away from it: wider at the far end than the cylinder for
// an internal one (a bore's countersink), narrower for an external one (a
// shaft's chamfer). The pieces of one cone count as one. Only the
// cylinder's axis, radius and side are read, not its length.
std::vector<EndCone> end_cones(const Shape& shape, const CylinderFace& cylinder);

// How far the faces named reach along the axis, from its origin: their
// lowest and highest points, read on their edges (a cylinder, a cone, a
// thread's flank and a plane square to the axis have none further out).
// None when the shape has none of them.
std::optional<std::pair<double, double>> faces_along(const Shape& shape, const std::vector<std::string>& faces,
                                                     const gp_Ax1& axis);

} // namespace mitcad::geometry
