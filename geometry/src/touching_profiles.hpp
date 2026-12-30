// SPDX-License-Identifier: MIT
#pragma once

// Profile regions of one sketch that share a piece of a sketch curve, joined
// into the one region of their outline before they are swept (an emboss,
// mitcad#5615; an extrusion that sweeps each region on its own,
// mitcad#7819). Internal to the geometry library.

#include <string>
#include <vector>

#include "sweep.hpp"

namespace mitcad::geometry::detail {

// The faces with those that share a piece of a sketch curve (an edge of the
// same name) merged into one face, the edges between them gone and the
// pieces of one curve that then meet end to end joined into one edge that
// holds the names of all of them; the face holds the keys of all its
// regions, in the order of `faces`. Where curves of the outline itself meet
// they stay apart, as in a region drawn with that outline alone. Faces apart
// from the others, or touching them only at a point, stay as they are.
// `feature`: the feature the edges' names (<feature>:side(<segment>)) are of.
std::vector<SweepFace> touching_joined(const std::string& feature, std::vector<SweepFace> faces);

} // namespace mitcad::geometry::detail
