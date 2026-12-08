// SPDX-License-Identifier: MIT
#pragma once

// Curves on faces (mitcad#3532): a free curve through points on a face and
// a curve offset from a source curve along a face, each a 3D curve that
// lies on the face's surface. Lengths are millimetres. The shape and the
// curves are left as they are.

#include <string>
#include <vector>

#include <gp_Pnt.hxx>

#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/sketch_ref.hpp"

namespace mitcad::geometry {

// The curve on the face `face` of `shape` (the piece nearest to the first
// point when the name finds several) through `points` in order: each point
// taken to the face's point nearest to it, the curve the spline through
// them in the face's surface parameters (chord-length spaced by the points'
// distances in space, the parameters made continuous across a periodic
// surface's seam), built as a 3D B-spline within 1e-6 mm of the surface.
// Throws, in words, for fewer than two points, two points that come to one
// place on the face, a curve that runs outside the face anywhere between
// its points (a hole, a notch, past a trimmed face's boundary), and a name
// that finds no face.
ModelCurve curve_on_face(const Shape& shape, const std::string& face, const std::vector<gp_Pnt>& points);

// The curve `distance` mm from the chain `source` (curves end to end, each
// running along it) measured along the face `face` of `shape` (the piece
// nearest to the source's start when the name finds several), as its
// pieces in order. The source is offset in smooth runs, split where it
// turns at a corner (more than half a degree where two of its curves
// meet): from places along a run, closely spaced, the way along the face
// square to the source (to the left of its direction seen from outside the
// face for a positive distance, to the right for a negative one) is
// followed over the surface in short steps, each turned into the surface's
// tangent plane, a geodesic within the steps' accuracy; the places reached
// are fitted by one spline in the face's surface parameters. At a corner
// the offsets of the two runs are cut where they cross when the source
// turns towards the offset's side, and joined by the corner's own offset,
// an arc at the distance round the corner, when it turns away (the pieces
// then meet tangentially). A closed source with corners closes the same
// way. Each piece is built as a 3D B-spline within 1e-6 mm of the
// surface. Throws, in words, when the source is not within 0.01 mm of the
// face, when the offset leaves the face (past its boundary or into a
// hole), folds over itself, or its runs meet nowhere at a corner (runs
// too short for the distance), and for a name that finds no face.
std::vector<ModelCurve> offset_curve_on_face(const Shape& shape, const std::string& face, const Path& source,
                                             double distance);

} // namespace mitcad::geometry
