// SPDX-License-Identifier: MIT
#pragma once

// A rounding of a convex edge whose ball rolls off the narrow face beside
// the edge, over the faces that go on tangentially beyond it, and comes to
// rest on a face further on (mitcad#3106).
//
// A ring's top between a hole and a groove: the hole's rim rounded first,
// a strip of the top 0.3 wide left beside the groove, whose edge with the
// groove is then rounded by 1. The ball cannot stay on the strip: rolling
// off its far edge, it would run over the earlier rounding (as large as the
// ball, which a ball of that size touches only where it is that rounding's
// own ball) and comes to rest on the hole's wall. The rounding is the ball
// touching the groove and the hole's wall: the strip and the earlier
// rounding are taken away whole, and the ridge's top comes down below the
// strip. Neither the geometry kernel's rounding of the edge nor the strip
// continued past its far edge (over_narrow_faces) builds it: the groove
// and the hole's wall never meet, so no edge between them can be rounded.
//
// Built here as the bodies stored in the files hold it: the narrow face
// beside the edge (all its far edges nearer the edge than the rounding
// reaches, each going on tangentially into one face beyond) and the faces
// beyond it, one after another through edges that go on tangentially, are
// taken away up to the first face beyond that the ball touches together
// with the edge's other face (each touched inside the face, the ball's
// centre inside the body, in the section across the edge). Along the edge
// the ball's centre is solved in each section (a centre at the radius from
// both faces, inside the material); OCCT's rolling ball is walked between
// the two faces along the path of those centres
// (blend_surfaces.hpp's rolling_ball_surface); the two faces are split at
// its contacts, the faces between the contacts on the edge's side taken
// away, and the rounding's face put in their place. The rounding's face is
// named after the edge (`<feature>:fillet(<edge>)`), the faces left keep
// their names; the faces taken away pass on no names (the ball touches none
// of their edges).
//
// The ball comes to rest on that face only where the face stops it before
// it reaches the narrow face's far edge: the ball that would roll on that
// edge instead (touching the edge's other face and the far edge, as the
// geometry kernel's rounding rolls it where a narrow face ends on an
// earlier rounding, mitcad#1215) cuts into the face. Where that ball fits
// (a top wide enough beside the hole), the kernel's rounding stands. The
// kernel's rounding of the ring above builds such a ball rolling on the
// strip's far edge, cutting through the hole's wall, as a valid body
// (mitcad#3106's synthetic ring: 1.2 mm³ taken away where the ball resting
// on the wall takes 68): so the rounding here is tried after the kernel's
// too, and taken in its place.
//
// Only one closed edge (a ring round a hole or a boss, as revolved bodies
// have them; the rounding has no ends to meet walls at), the faces beside
// and beyond it planes, cylinders, cones, spheres, tori or B-spline
// surfaces the projection finds a nearest point on.

#include <string>
#include <vector>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// The rounding of the one selected edge of `body` (`owner`, by edge: the
// set index, negative for none) with a constant `radius`, where the face
// beside it is narrower than the rounding's `contact` along it, as above.
// Null where it does not apply or cannot be built (the caller's other ways
// follow); throws only Cancelled. `kernel_built`: the geometry kernel
// built a rounding of the edge, which this replaces only where the ball
// rolling on the narrow face's far edge is found and cuts into the face
// the ball rests on; where the kernel failed, this is left out only where
// such a ball is found and fits.
ShapePtr rolled_past_tangent_faces(const std::string& feature, const Shape& body, const std::vector<int>& owner,
                                   double radius, double contact, bool kernel_built);

} // namespace mitcad::geometry::detail
