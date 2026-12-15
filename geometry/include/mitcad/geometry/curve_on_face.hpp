// SPDX-License-Identifier: MIT
#pragma once

// Curves on faces (mitcad#3532): a free curve through points on a face (or
// on several faces meeting at edges, mitcad#4640) and a curve offset from a
// source curve along a face, each a 3D curve that lies on the faces'
// surfaces. Lengths are millimetres. The shape and the curves are left as
// they are.

#include <string>
#include <vector>

#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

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

// What holds one end of a curve on a face (mitcad#4145).
struct CurveOnFaceEnd {
  // Free: the fit alone (as the curve without held ends). Point: the curve
  // runs through the end's point exactly, which must lie on the face. Tangent:
  // also in `tangent` there. Curvature: also bending as `curvature` does.
  enum class Hold { Free, Point, Tangent, Curvature };
  Hold hold = Hold::Free;
  // Tangent and Curvature: the way the curve runs at that end (its own
  // direction, at the start leaving it, at the end arriving), any length.
  gp_Vec tangent;
  // Curvature: the curvature vector there (towards the centre of
  // curvature, as long as the curvature, 1/mm).
  gp_Vec curvature;
};

// As curve_on_face above with its ends held as `start` and `end` say (the
// first and the last of `points` are the ends' points). A held end's point
// must lie within 0.01 mm of the face. Tangent: the given direction carried
// into the face's tangent plane at the end, of unit speed along the
// curve's parameter (chord-length spaced). Curvature: also the curvature
// vector's part in that tangent plane across the direction (the geodesic
// curvature; the bend across the face is the face's own, as on any curve on
// it). In the face's surface parameters these are the end's first and
// second derivatives, mapped through the surface's first and second
// derivatives, and the spline through the points is fitted with them
// (cubic, knots averaged from the parameters). With both ends free it is
// the curve without held ends. Throws, in words with the place, for a held
// point off the face and a direction square to the face, and as the curve
// without held ends otherwise.
ModelCurve curve_on_face(const Shape& shape, const std::string& face, const std::vector<gp_Pnt>& points,
                         const CurveOnFaceEnd& start, const CurveOnFaceEnd& end);

// The curve on several faces of `shape` (mitcad#4640): `faces` the faces'
// names, connected faces of the body, each sharing an edge with another of
// them (one name: curve_on_face above with its ends). Each point belongs to
// the chosen face nearest to it (on a tie, the face of the point before)
// and is taken to that face's nearest point; consecutive points on one face
// make a run. Where two runs meet, the curve crosses an edge the two faces
// share, at the edge's point nearest to a provisional spline through all
// the points (chord-length spaced) between the run's last point and the
// next run's first; a point within 0.01 mm of that place is the crossing
// itself. There the curve runs as the provisional spline does, its
// direction and curvature laid into the first face's tangent plane (the
// average of the two faces' views, carried across the edge) and on the
// next face carried over the edge as the faces would be unfolded about it
// (the same on faces that meet smoothly, folded over a sharp edge). Each
// run is fitted in its face's surface parameters as curve_on_face with held
// ends: Curvature at each crossing, `start` and `end` at the curve's own
// ends. The pieces meet at each crossing in one place, one direction and
// the same curvature along the faces (the geodesic curvature; across the
// faces each bends as its face does, so on faces that meet smoothly and
// bend alike, coplanar ones, the curve is smooth to curvature), and are
// joined into one 3D B-spline. Throws, in words with the places, for faces
// that do not meet at edges, two points one after the other on faces that
// share no edge, and as curve_on_face with held ends otherwise.
ModelCurve curve_on_faces(const Shape& shape, const std::vector<std::string>& faces,
                          const std::vector<gp_Pnt>& points, const CurveOnFaceEnd& start, const CurveOnFaceEnd& end);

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
