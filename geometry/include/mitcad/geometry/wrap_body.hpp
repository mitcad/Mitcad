// SPDX-License-Identifier: MIT
#pragma once

// Wrap Body (mitcad#5024): a body bent round an axis parallel to a neutral
// plane, the neutral plane's lengths kept.
//
// The map: a point at s across the axis in the neutral plane (from the line
// under the axis), t along it and h from the plane away from the axis goes
// to the angle s / R about the axis at the radius R + h, t along the axis
// as before; R is the axis' distance from the plane. Planar faces parallel
// to the neutral plane become exact cylinders about the axis, planar faces
// across the axis stay planes, planar faces along the axis and across the
// neutral plane (at one s) are moved rigidly, lines along the axis stay
// lines; every other face and edge is a B-spline within the tolerance
// wrap_body names. The faces keep their names; the body is not changed.

#include <array>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

// The axis and the neutral plane of a wrap, in model millimetres.
struct WrapBodySpec {
  // The foot of the axis on the neutral plane: s = t = h = 0.
  std::array<double, 3> origin{0, 0, 0};
  // The axis' direction (t grows along it).
  std::array<double, 3> along{0, 0, 1};
  // The neutral plane's normal pointing away from the axis (h grows along
  // it); across (s) is along × away.
  std::array<double, 3> away{1, 0, 0};
  // The axis' distance from the neutral plane, above 0.
  double radius = 0.0;
  // (mitcad#5420) The body goes once round the axis: its width across it
  // is 2 pi `radius` within 1e-6 of it. The radius is then taken from the
  // body's own width, so that its two ends meet exactly, and a solid's
  // meeting ends are joined: one closed ring, its faces cut at the ends
  // made one again, no coincident faces left.
  bool full_turn = false;
};

// The body (a solid, several solids or a surface body) wrapped by the map
// above. Faces and edges approximated lie within 1e-7 of the body's size
// of their exact images, at most 1e-5 mm or a millionth of the size
// (whichever is larger) where OCCT's approximation gets no closer. Throws
// std::invalid_argument in words for an axis not parallel to the plane, a
// body that reaches the axis (R + h <= 0 somewhere), a body wider across
// the axis than one full turn and a mesh body (with `full_turn`, a body
// whose width is not one full turn); std::runtime_error when the bent body
// is not valid or a ring's ends cannot be joined. The body keeps its last
// wrap: asked for the same one again (OK after its preview), it gives the
// same shape without bending the body again (mitcad#7461).
ShapePtr wrap_body(const Shape& body, const WrapBodySpec& spec);

// The body's extent in the wrap's coordinates: s, t and h each from its
// least to its greatest ([0] min, [1] max), from the tight box of its faces.
// Measured once per body and frame (the radius does not matter), also for
// wrap_body. Throws std::invalid_argument in words for an empty body, a mesh
// body and an axis wrap_body refuses.
struct WrapExtent {
  std::array<double, 2> s{0, 0};
  std::array<double, 2> t{0, 0};
  std::array<double, 2> h{0, 0};
};
WrapExtent wrap_extent(const Shape& body, const WrapBodySpec& spec);

} // namespace mitcad::geometry
