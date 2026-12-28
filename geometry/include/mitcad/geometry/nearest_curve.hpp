// SPDX-License-Identifier: MIT
#pragma once

// A curve taken to its nearest points on faces (mitcad#6977): a Projected
// Curve with its projection normal to the faces. Lengths are millimetres.
// The curve and the shapes are left as they are.

#include <vector>

#include "mitcad/geometry/intersection_curve.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/sketch_ref.hpp"

namespace mitcad::geometry {

// The curve on the faces of `onto` (the faces its names find, a whole
// shape's where it names none) that the chain `source` (curves end to end,
// each running along it) makes when each of its points goes to the faces'
// point nearest to it: its pieces in order, running as the source does.
//
// The nearest points are taken at places along the source and joined by
// cubic splines, with more places where a spline is more than 1e-6 mm from
// the nearest point at a place between two of them, until none is: looked
// at half way between the places, and at least every 0.25 mm of the source
// (at most 4000 places a curve). A piece ends where the curve turns or
// changes its speed at once: where it goes over an edge between faces that
// meet at an angle or bend differently, and where the source has a corner.
// Over a sharp edge that stands out the curve runs along the edge while the
// source is nearest to it. A straight piece is a line. Where the source
// stays over one point of the faces there is no piece.
//
// Throws, in words, where a point of the source has no nearest point along
// the faces' normals (it lies past the faces' free edges by more than
// 0.01 mm, or on the axis of a round face); where the nearest point jumps
// (between two sides of a corner that stands in, across a round face's
// axis); where the curve folds back over itself; where the whole source
// comes to one point; and for a face name that finds no face.
std::vector<ModelCurve> nearest_curves(const Path& source, const std::vector<SectionPart>& onto);

} // namespace mitcad::geometry
