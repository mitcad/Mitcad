// SPDX-License-Identifier: MIT
#pragma once

// The join of balls that touch bodies without reaching into them
// (mitcad#6209): the balls of a bearing, each as thick as the groove it
// runs in, touching the groove's torus along an arc on either side. The
// geometry kernel works such a contact out as a section curve of two
// surfaces tangent to each other all along it, which depends on where the
// ball lies (a ball turned an eighth of a turn about the bearing's axis
// joined the two arcs' corners into one, 20 mm apart). Whether a ball
// reaches into a body needs no section: it does where the body's faces come
// nearer to its centre than its radius, or its centre lies inside the body.

#include <optional>
#include <vector>

#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// The join of `tool` with `targets` where every solid of the tool is a
// whole ball, no ball reaches into a target (deeper than `contact`) and one
// at least touches a target (within `contact`): shapes that meet along a
// curve or at a point make no solid together, so each target touched is a
// piece as it was and each ball a piece of its own. None in every other
// case (also where a face near a ball is on a surface whose distance from
// the ball's centre is not worked out here): the kernel's join is then the
// way.
std::optional<BooleanResult> balls_touching(const std::vector<const Shape*>& targets, const Shape& tool,
                                            double contact);

} // namespace mitcad::geometry::detail
