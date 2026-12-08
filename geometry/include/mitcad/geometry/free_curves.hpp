// SPDX-License-Identifier: MIT
#pragma once

// Free curves of given geometry (mitcad#3540): a sketch's curves as one
// shape of free edges, which the IGES (and STEP, BRep) writer writes as
// wire geometry, as it writes a Reference Geometry of curves
// (edge_copies.hpp). Lengths are millimetres.

#include <vector>

#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/sketch_ref.hpp"

namespace mitcad::geometry {

// The curves as the free edges of one new compound, one edge per curve in
// the order given, each its exact curve where it is (lines, circles and
// ellipses and their arcs, B-splines, helices): no faces, no names, and
// curves that meet keep ends of their own. Throws, in words, for no
// curves, a point, a curve without length and inconsistent data.
ShapePtr free_curves(const std::vector<ModelCurve>& curves);

} // namespace mitcad::geometry
