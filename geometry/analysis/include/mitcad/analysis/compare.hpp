// SPDX-License-Identifier: MIT
#pragma once

// Comparison of two shapes in the same coordinate system, for example
// Mitcad's replay of an .f3d design against a STEP export of it. The
// shapes may differ in topology (face splits, seams) and orientation.

#include <cstddef>
#include <optional>
#include <vector>

#include "mitcad/analysis/common.hpp"

namespace mitcad::analysis {

struct CompareOptions {
  // Points sampled on the faces of each shape (spread by area), plus the
  // vertices and edge midpoints.
  std::size_t samples = 2000;
  // Fuzzy tolerance of the boolean differences, mm. It lets coincident
  // faces of slightly different shapes match.
  double fuzzy = 1e-4;
  // Also sample B against A, so that material only B has is seen.
  bool symmetric = true;
  // How long the comparison may take, s (0: no limit). The boolean
  // differences stop when it is over (they are then missing) and so does
  // the sampling (fewer samples): booleans of nearly coincident shapes can
  // take many minutes. The two directions share the time: their points
  // are measured in turns, each direction kept at the same share of its
  // points, and each direction's points in an order that reaches every
  // face first (one point of each face, then the edges' midpoints, then
  // the faces' other points, then the vertices), so that a comparison cut
  // short has seen every face of both shapes (mitcad#4992).
  double seconds = 0.0;
  // At most this many points measured in all, both directions together
  // (0: every point); as the time limit cuts them, in the same order.
  std::size_t most_points = 0;
  // A point found this near a face of the other shape, mm, is measured:
  // no other face or edge is tried for a nearer one (a distance to a point
  // of the shape, so never less than the true one). A point lying on the
  // other shape (nearly every point of nearly equal shapes) took every
  // face and edge whose box held it, and the searches of the free-form
  // ones (mitcad#4992). 0: always the nearest. With a resolution, the
  // faces and edges whose boxes lie within it are searched quickly first:
  // an elementary face by its projection, a free-form one by a descent
  // from the nearest of its own points, an edge by a descent along its
  // curve; a point not found within it so is searched in full. A modelled
  // thread's whole faces and helices made each point's full search take
  // milliseconds (mitcad#5494). With MITCAD_IMPORT_TRACE set, compare
  // prints a `geometry: compare:` line telling where its time went.
  double resolution = 1e-5;
  // Leave out the boolean differences when every point was sampled and
  // none lies farther than this from the other shape, mm (0: never). Of
  // nearly coincident shapes they are slow and say little more. Infinite:
  // always left out, also where not every point was sampled (shapes whose
  // measures agree, whose booleans may not return; mitcad#4917).
  double booleans_above = 0.0;
  // B's faces narrower than this, mm (their area at most this times their
  // box's diagonal, as the .f3d import counts a stored body's slivers), and
  // the vertices and edges that bound such a face (also those that bound
  // another face too), give B no sample points (0: every face does). A
  // sliver's points measure its length, not its width: a needle a stored
  // body keeps sticks out of a body that has the same volume (mitcad#5063),
  // and the edge a sliver shares with its neighbour measures how far the
  // sliver reaches (mitcad#5097). The neighbours' interior points stay.
  double b_sliver_width = 0.0;
  // Measure both shapes' volumes (Comparison::volume_a and volume_b, 0
  // without; what the boolean differences need is measured all the same). A
  // caller that has measured the bodies leaves them out: they took 5 s of a
  // comparison of two bodies of 205 faces (mitcad#6072).
  bool volumes = true;
};

// Distances of sample points of one shape from the surface of the other.
struct Deviation {
  double max = 0.0; // mm
  double rms = 0.0; // mm
  Vec3 at;          // the sample point with the largest distance
  // The points measured (a distance found), of `points` sampled: fewer
  // when the time limit (or CompareOptions::most_points) cut them short.
  std::size_t samples = 0;
  std::size_t points = 0;
  // Every face that has a point got one measured (the first round over
  // the faces finished), also when the points were cut short.
  bool every_face = false;
  // How long its points took to measure, s.
  double seconds = 0.0;
  // Where that time went (mitcad#4992): the points not found within
  // CompareOptions::resolution at a vertex or by the quick search, whose
  // search went through every face and edge near them, and the seconds of
  // those full searches; of them, the seconds of the free-form faces'
  // searches (Extrema_ExtPS scans a grid of the surface's points for each
  // point); and the seconds of the questions whether points lie in a face
  // (its minima, its seeds), of all points, the faces' classifiers' set-up
  // included.
  std::size_t searched = 0;
  double searched_seconds = 0.0;
  double free_form_seconds = 0.0;
  double classified_seconds = 0.0;
};

struct Comparison {
  double volume_a = 0.0; // mm^3; 0 without CompareOptions::volumes
  double volume_b = 0.0;
  // Volumes of A - B and B - A; empty when the boolean operation failed,
  // did not finish in time, was left out (CompareOptions::booleans_above)
  // or gave a result the sampled deviations rule out (more volume between
  // the shapes than their surfaces enclose within that distance of each
  // other: on nearly coincident shapes the booleans can take them as
  // apart).
  std::optional<double> a_minus_b;
  std::optional<double> b_minus_a;
  // (|A - B| + |B - A|) / max(|A|, |B|); empty when either difference is.
  std::optional<double> relative_difference;
  Deviation a_to_b;
  Deviation b_to_a; // samples == 0 unless symmetric
  // The larger of the two: of the points measured, so a lower bound of
  // the largest distance when not every point was (`complete`).
  double max_deviation = 0.0;
  // Every point of both directions measured (of one with `symmetric`
  // false).
  bool complete = false;
  Bounds bounds_a;
  Bounds bounds_b;
  // Largest difference of the bounding box corner coordinates, mm.
  double bounds_difference = 0.0;
};

Comparison compare(const TopoDS_Shape& a, const TopoDS_Shape& b,
                   const CompareOptions& options = {});

// The distance of each point from the surface of `shape` (its faces,
// their edges and vertices), exact as BRepExtrema_DistShapeShape measures
// it from a vertex; empty for a point no face, edge or vertex gave a
// distance for. Each face's and edge's projection is set up once for all
// the points (compare's sampling, mitcad#2595: a B-spline face of many
// spans set up for every point took minutes for a few hundred points).
// A face of a periodic surface whose curves run over more than one period
// (a wall winding round a cylinder, its curves whole turns off the
// surface's range) is found on each turn, where BRepExtrema_DistShapeShape
// finds it on one turn only and measures to its edges on the others
// (mitcad#4604). On a free-form face (a spline, an offset or a swept
// surface) a point whose projection the gradient search does not find is
// measured from the face's own points and a descent on the surface from
// the nearest of them, so a point lying on a spline face measures as on it
// (mitcad#4866); the distance never reads less than the true one.
std::vector<std::optional<double>> surface_distances(const std::vector<gp_Pnt>& points,
                                                     const TopoDS_Shape& shape);

// Whether boolean differences of `differences` mm^3 in all (A - B and
// B - A) can be right when every sample of both shapes lies within
// `max_deviation` mm of the other shape, whose surfaces have `area` mm^2
// in all: the material one shape lacks lies between the surfaces, so
// within about that distance of them; four times that volume is allowed.
bool plausible_differences(double differences, double max_deviation, double area, double fuzzy);

} // namespace mitcad::analysis
