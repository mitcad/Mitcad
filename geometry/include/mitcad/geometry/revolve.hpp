// SPDX-License-Identifier: MIT
#pragma once

// Revolution of sketch profiles about an axis into solids with named faces.

#include <optional>
#include <string>
#include <vector>

#include <gp_Ax1.hxx>

#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/target.hpp"

namespace mitcad::geometry {

// The regions turned about `axis`: side one by `angle1` (radians, the right
// hand turn about the axis direction), side two by `angle2` the other way,
// or side one up to `target` (a plane, face or body; no offset): to the
// first face reached, or with a body's `through` (mitcad#539) through it to
// the last face where the turn leaves it. Together the angles make at most
// a full turn. The profile may touch the axis. One that straddles the axis
// line is parted there and each part turned on its own side, for a turn
// of less than half and up to a target (mitcad#5888: each part up to it,
// within half a turn); otherwise it is refused, saying how far it reaches
// past the axis.
//
// Faces are named after `feature` as an extrusion's: side(<segment>) from
// the segments off the axis; with one side start(<region>) at the profile
// and end(<region>) at the far end, with two sides start(<region>) at the
// end of side one and end(<region>) at the end of side two. A full turn has
// no caps; its side faces have a seam edge E{side(x)|side(x)}.
struct RevolveSpec {
  std::string feature;
  Frame frame;
  std::vector<Region> regions;
  gp_Ax1 axis;
  double angle1 = 0.0;
  std::optional<double> angle2;
  std::optional<Target> target;
};

ShapePtr revolve(const RevolveSpec& spec);

} // namespace mitcad::geometry
