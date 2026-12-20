// SPDX-License-Identifier: MIT
#pragma once

// Primitive solids (Box, Cylinder, Sphere, Torus, Cone and Tube) on a frame.

#include <string>

#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

enum class PrimitiveKind { Box, Cylinder, Sphere, Torus, Cone, Tube };

// Sizes in millimetres, all greater than zero:
//   Box       a = length (frame x), b = width (frame y), c = height (normal),
//             the first corner at the frame origin;
//   Cylinder  a = radius, c = height, the base centre at the origin;
//   Sphere    a = radius, the centre at the origin;
//   Torus     a = ring radius, b = section radius (b < a), the centre at the
//             origin and the axis along the normal;
//   Cone      a = base radius, b = top radius, c = height along the normal,
//             the base centre at the origin (mitcad#2239); a radius may be
//             zero (an apex there) but not both, and they differ;
//   Tube      a = outer radius, b = inner radius (b < a), c = height along
//             the normal, the base centre at the origin (mitcad#5761): the
//             cylinder less a coaxial cylinder, its outside `side0` and its
//             bore `side1`.
struct PrimitiveSpec {
  std::string feature;
  Frame frame;
  PrimitiveKind kind = PrimitiveKind::Box;
  double a = 0.0;
  double b = 0.0;
  double c = 0.0;
};

// Faces "<feature>:bottom" (on the frame's plane) and "top", the box's
// sides "side0".."side3" counter-clockwise from the one at the corner's y
// (side1 at x + length), and the curved face of the others "side0" (a
// tube's bore "side1").
ShapePtr primitive(const PrimitiveSpec& spec);

} // namespace mitcad::geometry
