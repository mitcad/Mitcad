// SPDX-License-Identifier: MIT
#pragma once

// (mitcad#7388) A sweep between a straight path and one guide rail that
// start on the profile's outline and end together, as an airfoil swept to a
// wing's tip. Internal to the geometry library.

#include <gp_Dir.hxx>

#include "mitcad/geometry/shape.hpp"
#include "spine.hpp"
#include "sweep.hpp"

namespace mitcad::geometry::detail {

// The profile `face` (its plane's normal `normal`) carried from the end of
// `path` on it, the start when `at_start`, along the first `covered` mm of
// the path in planes parallel to its own: in each plane the profile moved,
// turned in the plane and scaled evenly, so that its points at the path and
// at the rail lie on both curves. Such a section is linear in the two
// curves' points, and the path's is linear in the rail's, so every side is
// exactly one B-spline surface per profile edge and rail curve, on the
// rail's own knots: nothing is sampled or fitted. A sweep of the whole path
// ends in the curves' common point, one vertex, a shorter one in the flat
// scaled profile. Sides are named after the profile's edges, the cap at the
// profile `near_names`, the far one `far_names` (none at the point). Neither
// the face nor the wires are changed.
//
// Null where the curves are not such a pair, for the caller's own refusal:
// the path not straight or in the profile's plane; the profile with holes;
// the path or the rail not starting on the profile's outline, both starting
// at one point of it, or not ending together (each within a millionth of
// the longer curve; the rail runs either way); a plane between the profile
// and the common end that the rail crosses more than once. Throws where the
// rail meets the path before their common end.
ShapePtr shared_tip_sweep(const SweepFace& face, const gp_Dir& normal, const Spine& path, bool at_start,
                          const Spine& rail, double covered, const NameList& near_names, const NameList& far_names);

} // namespace mitcad::geometry::detail
