// SPDX-License-Identifier: MIT
#pragma once

// Measurement between and of sub-shapes (vertices, edges, faces, bodies).

#include <optional>

#include <Geom_Surface.hxx>
#include <Message_ProgressRange.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>

#include "mitcad/analysis/common.hpp"

namespace mitcad::analysis {

// Minimum distance between two shapes and the closest points.
struct Distance {
  double value = 0.0;
  Vec3 on_a;
  Vec3 on_b;
  // One shape lies (partly) inside a solid of the other; the distance is 0.
  bool inside = false;
  // Found as the gap of two planar faces in parallel planes, from a point
  // of one over the other (mitcad#716), without the full extrema.
  bool parallel_faces = false;
};

// Works for any pair of vertices, edges, faces, shells and solids. Two
// planar faces in parallel planes are measured from a few points of each
// (a point inside it, its vertices) whose foot on the other's plane lies in
// the other face: the planes' gap, the same minimum the full extrema give,
// without pairing every edge and vertex of the two faces; when no such
// point is found, the full extrema as for any other pair. `range`'s user
// break stops the full extrema inside (a cancelled model job, mitcad#2577:
// one distance between detailed bodies in an assembly path's probe), and
// the measurement then throws Error.
Distance min_distance(const TopoDS_Shape& a, const TopoDS_Shape& b,
                      const Message_ProgressRange& range = Message_ProgressRange());

// The point of a shape nearest `to` (mitcad#6677: where an annotation's
// arrow meets its pick after the model changed): a vertex' point, a point of
// an edge between its ends, of a face within its boundary, of a solid on its
// faces, for a point inside it too; of a mesh's face on its triangles
// (mitcad#6849). Throws Error when there is none.
Vec3 nearest_point(const TopoDS_Shape& shape, const Vec3& to);

// Throws Error "<measurement> cannot be measured: <what is wrong>" when a
// curve or surface the shape stores has a definition the geometry kernel
// cannot evaluate (mitcad#4095): an edge's parameter range that is not
// finite, or a spline (an edge's curve, its curve on a face, a face's
// surface or the curve a swept surface is made of) whose knots are not
// finite and increasing, whose number of knots does not fit its degree and
// control points, or whose control points or weights are not finite (or
// not positive). The evaluation searches the knots for every point it
// computes; the distance between two bodies checks both before
// min_distance. Reads the stored definitions only (nothing is computed),
// so it costs one pass over the control points.
void require_evaluable(const TopoDS_Shape& shape, const char* measurement);

// Angle between two planar faces (between their outward normals, in
// [0, pi]), two linear edges (in [0, pi/2]; edges with a common vertex are
// measured from it, in [0, pi]) or a linear edge and a planar face (in
// [0, pi/2]). Throws Error for other shapes.
double angle(const TopoDS_Shape& a, const TopoDS_Shape& b);

// Total length of the edges of a shape (an edge, a wire, ...), each shared
// edge counted once.
double length(const TopoDS_Shape& shape);

// Total area of the faces of a shape, each shared face counted once. Throws
// Stopped when `stop` asks.
double area(const TopoDS_Shape& shape, const StopAsked& stop = {});

// A face's total boundary length (mitcad#3551, Measure's "Total boundary
// length"): the lengths of its outer boundary and of every hole's boundary
// added together, each edge counted once; a seam (the edge where a closed
// surface such as a cylinder's meets itself) and a degenerated edge (a
// cone's apex) bound nothing and are left out. Throws Error for a shape
// that is not a face.
double boundary_length(const TopoDS_Shape& face);

// A face's boundary length split into its outer boundary and its holes
// (Measure's "Outer" and "Inner" under "Total boundary length"), by
// boundary_length's rules (each edge once, seams and degenerated edges left
// out), so that outer + inner is boundary_length.
// - A planar face (mitcad#4132; a flat spline face counts as planar):
//   `outer` the outer wire's length, `inner` every other wire's added
//   together (an edge of the outer wire counts as outer).
// - A curved face (mitcad#4688: cylindrical, conical, spherical, toroidal,
//   free-form): its boundary traced into closed loops on the surface, cut
//   at seams and poles and joined across them (a hole that crosses a seam
//   is one loop). A loop that runs round the surface (both rims of a
//   cylindrical band, a ring round a sphere's pole) goes through and is
//   outer; a loop that closes on itself is outer when the face lies inside
//   it (a trimmed patch's outline) and inner when the face lies outside it
//   (a cutout's rim). A closed surface bounded only by cutouts (a sphere or
//   a torus with holes) has outer 0.
// A face with no hole with a length (a band without holes) gives none, so
// does a curved face whose boundary does not close into loops (an edge
// inside the face). Throws Error for a shape that is not a face.
struct BoundarySplit {
  double outer = 0.0;
  double inner = 0.0;
};
std::optional<BoundarySplit> boundary_split(const TopoDS_Shape& face);

// A circular edge or arc, or a cylindrical or spherical face.
struct Circle {
  Vec3 center; // circle centre; for a cylinder the axis point nearest the face's middle
  Vec3 axis;   // unit normal of the circle plane or cylinder axis; zero for a sphere
  double radius = 0.0;
  double sweep = 0.0; // arc angle, 2 pi for a full circle; 0 for faces
};

// The circle of an edge or a face, if it is stored as a circle, a cylinder
// or a sphere.
std::optional<Circle> circle(const TopoDS_Shape& edge_or_face);

// The circle of a face that lies on `surface` (in the face's place) though
// it is stored as another type (mitcad#6252: a B-spline cylinder), as
// circle() gives it for a stored one; none unless the surface is a
// cylinder or a sphere.
std::optional<Circle> circle(const TopoDS_Face& face, const occ::handle<Geom_Surface>& surface);

// Coordinates of a vertex.
Vec3 point(const TopoDS_Shape& vertex);

} // namespace mitcad::analysis
