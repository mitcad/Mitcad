// SPDX-License-Identifier: MIT
#pragma once

// Side two of a symmetric extrusion up to an object (mitcad#6958): as long
// as side one along every line of the sweep, so side one mirrored about the
// start along the extrusion's direction. Internal to the geometry library.

#include <optional>

#include <Bnd_Box.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>

#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/target.hpp"

namespace mitcad::geometry::detail {

// Where the two sides of such an extrusion end.
struct MirroredEnd {
  // Side one's way: towards the target, whichever side of the start it
  // lies on; side two's is the reverse.
  gp_Dir along;
  // Both sides' length, to a plane parallel to the start: the extrusion is
  // that of a symmetric distance.
  std::optional<double> distance;
  // Side two's own target, for a plane that slants to the start: that
  // plane mirrored. With neither this nor `distance` (a body, a curved
  // face, a face with the faces next to it) side two is the solid of side
  // one mirrored (`mirrored_side`).
  std::optional<Target> target;
};

// The ends of an extrusion from the plane `start` both ways, side one up to
// `target`; `profile` bounds the profile, which is carried onto the start
// along `along`. Which side the target lies on is told without its offset:
// the offset makes the extrusion longer on that side. Throws when a
// parallel plane leaves the sides no length.
MirroredEnd mirrored_end(const Target& target, const gp_Pln& start, const gp_Dir& along, const Bnd_Box& profile);

// The solid of side one mirrored about the plane `start` along `along` (a
// reflection where that is the plane's normal): a point ahead of the plane
// by some length along `along` goes as far behind it. The faces keep their
// names, those of side one's far cap (`far`) get `other_far`, the name at
// the same place there. Unfinished names, as those of a side.
ShapePtr mirrored_side(const Shape& side, const gp_Pln& start, const gp_Dir& along, const NameList& far,
                       const NameList& other_far);

} // namespace mitcad::geometry::detail
