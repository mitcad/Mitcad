// SPDX-License-Identifier: MIT
#pragma once

// A join or a union far from the origin, made at the origin (mitcad#8033).
//
// The kernel's union of two bodies 50 m and more from the origin can lose a
// part of one: of a cone of base radius 30 and a cylinder of radius 29.999
// round it, 200 m away, it kept the cylinder below the cone and the cone, and
// not the cylinder above it (65971.56 mm3 for 169634.69), with the cone given
// first; the same two moved to the origin gave the whole union. The callers
// find such a loss and refuse the result. Moving the bodies together changes
// neither of them nor how they lie to each other, so the union made at the
// origin and moved back is theirs, exactly, and it is checked as any other.

#include <optional>
#include <vector>

#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/transform.hpp"

namespace mitcad::geometry::detail {

struct AtOrigin {
  std::vector<ShapePtr> shapes; // in the order given
  Affine back;                  // from the origin to where they lay
};

// The shapes moved together (as locations on their own B-reps, their names
// kept) so that the middle of `about`, one of them, comes to the origin; none
// where that lies within kFarAway of it already.
std::optional<AtOrigin> at_the_origin(const std::vector<const Shape*>& shapes, const Shape& about);

// `shape`, made of the moved shapes, where these lay before.
ShapePtr put_back(const Shape& shape, const AtOrigin& moved);

} // namespace mitcad::geometry::detail
