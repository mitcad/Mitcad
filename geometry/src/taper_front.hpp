// SPDX-License-Identifier: MIT
#pragma once

// The taper of a profile of lines whose leaned walls meet or vanish within
// the extrusion, built from its moving front (mitcad#5995) instead of
// fused from the bands its walls sweep (taper_events.hpp). Internal to the
// geometry library (sweep.cpp's tapered() uses it).

#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pln.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// The prism `solid` tapered by `angle`, as resolved_taper's (the arguments
// are the same): the section at the height h is the profile with every line
// moved out of the material by h tan(angle), its corners mitred.
//
// The section's outline is followed up the prism as its front: each line
// moves at the same speed, each corner along the line where the leaned
// planes of its two walls meet. Between two events nothing changes but the
// lengths. An event is a line shrinking to nothing or a corner reaching a
// wall across the open side; there the points of the front that lie in one
// place become one, the stretches where two walls lie on each other end in
// the ridge between them, and what is left is followed on as the closed
// loops it now makes (a slot fills, a neck parts, a hole closes). Every
// corner's way, every ridge and the far end's lines are edges of two faces
// each, on shared vertices: the solid is put together from them, one planar
// face for each wall (walls of one line that come to meet, as both sides of
// a slot's mouth do, are one face with the names of both). No boolean: a profile of some 300 lines, whose fuse
// of 1300 bands and mitres took two minutes and failed, takes a moment.
//
// Points of the front within 1e-9 mm are one; edges of the solid no longer
// than 1e-6 mm are taken as a point, their neighbours' tolerances covering
// it. The result is taken only as a valid solid of the volume the front
// swept (the section's area integrated between the events).
//
// Null, for the caller to go on as without it, where the solid is no prism
// of lines along the pull between two caps, where nothing meets or vanishes
// before the far end (the draft builds that), where an event falls on the
// far end itself, where the whole profile closes before it (resolved_taper
// and the holed profile's path word that), and where the front or the solid
// does not come out as it must. With MITCAD_TAPER_TRACE the trace says why
// (`front taper: not built: <why>`).
ShapePtr front_taper(const Shape& solid, const std::vector<bool>& leaned, int near, const gp_Pln& neutral,
                     const gp_Dir& pull, double angle);

} // namespace mitcad::geometry::detail
