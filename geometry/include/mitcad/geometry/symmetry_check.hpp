// SPDX-License-Identifier: MIT
#pragma once

// Symmetry Check (mitcad#3867): each face of a body classed by how its
// mirror image in a plane lies on the body's own faces.
//
// For a point p of a face (its trimming boundary included), d(p) is the
// distance from p's mirror image in the plane to the nearest point of the
// union of the body's trimmed faces. A point matches when d(p) is at most
// the tolerance. A face is
//   Symmetric   when every point of it matches,
//   Unique      when none does,
//   Asymmetric  when some do and some do not.
// A match may land on any face of the body, the face itself included, and
// on several faces: face ids and pairings play no part. A face touching or
// crossing the plane always has a matching point.
//
// The classes are decided on the exact faces, never on a view mesh:
//   - whether a face has a matching point at all is the exact distance from
//     its mirror image to the body's faces (the kernel's extremum search);
//   - a vertex of the mirror image, or the middle of its parameter box,
//     past the tolerance makes the face Asymmetric at once;
//   - a free-form (B-spline or Bezier) mirror image is Symmetric when it
//     lies on one body face whose surface has the same control net with
//     its parameters exchanged or reversed (mitcad#3950): the two nets,
//     brought to one form, bound the distance between the surfaces at
//     equal parameters (control point distances plus a term for weights
//     that differ), and the image's region lies in the face's when the
//     face spans its surface's whole parameter rectangle or when the two
//     faces' boundary curves match the same way (with one point inside
//     both), the curves' offsets counted as distances by the surface's
//     guaranteed parameter resolution;
//   - a mirror image on a linear extrusion of a B-spline or Bezier curve
//     (the curved sides of an extruded sketch: lettering, splines) goes the
//     same way, the part of each extrusion over its face's parameter box
//     made the B-spline it exactly is (mitcad#5459: the Boolean of
//     coincident faces cannot be relied on for these surfaces either, and
//     the cells of a coincident image would have to be as small as the
//     tolerance);
//   - the part of the mirror image that lies on faces of the body with the
//     same surface (or, for planes, a parallel plane within the tolerance)
//     is found with the kernel's Boolean of coincident faces, and matches
//     by construction;
//   - what is left is cut into parameter cells, each bounded by the control
//     net of its patch (the patch lies in the net's convex hull): a cell
//     whose every control point is within the tolerance of one convex part
//     of the body (a straight edge, a vertex, a convex planar face, a disk)
//     matches as a whole, as does one whose centre's distance plus the
//     net's radius about it is within the tolerance; the centre of each
//     cell is a sample, and one sample past the tolerance makes the face
//     Asymmetric.
// A face that is neither certified Symmetric nor found to have a point past
// the tolerance within the cell budget is a computation failure, said in
// words: the check never guesses. Distances equal to the tolerance match
// (an allowance of 1e-9 of the tolerance absorbs rounding only).

#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry {

enum class SymmetryClass {
  Symmetric,
  Asymmetric,
  Unique,
};

struct FaceSymmetry {
  int face = -1; // the face's index in the body
  SymmetryClass symmetry = SymmetryClass::Unique;
};

// The finest tolerance the check takes (mm): coincident faces are found by
// the Boolean to a fuzzy value well below it. A body whose own edges or
// vertices are less accurate (an imported part's) needs a tolerance of at
// least twice its largest edge or vertex tolerance.
constexpr double kSymmetryMinTolerance = 1e-4;

// Each face of `body` (every face, in index order) by its class about the
// plane through `origin` with `normal`. Throws std::invalid_argument for a
// tolerance the check cannot take (not positive and finite, finer than
// kSymmetryMinTolerance or than the body's own accuracy), and
// std::runtime_error when a face's class cannot be established (in words) or
// an allocation failed ("symmetry check: out of memory", W-1030).
// The body is not modified. Cancellable (cancel.hpp).
std::vector<FaceSymmetry> symmetry_check(const Shape& body, const gp_Pnt& origin, const gp_Dir& normal,
                                         double tolerance);

// How much symmetric_plane may do before it leaves its answer open
// (mitcad#6117). `work` counts what it asks of the kernel, about a quarter
// of a millisecond each: a distance from a point to the body is 1 (more on
// a body of many faces), a Boolean of coincident faces 30. It decides alike
// on every machine. `seconds`, of the calling thread's processor time, is
// for a single kernel operation that does not end, which no count sees.
struct SymmetryLimit {
  double work = 40000.0;
  double seconds = 10.0;
};

// What symmetric_plane found.
struct SymmetricPlane {
  // The index of the first plane every face is Symmetric about; -1 for none.
  int plane = -1;
  // Whether the test decided about at least one plane.
  bool tested = false;
  // Whether the limit left it open about a plane before `plane` (or, without
  // one, about any).
  bool ran_out = false;
  // The work done, as SymmetryLimit counts it.
  double work = 0.0;
};

// The first of the planes through `origin` with `normals` that every face of
// `body` is Symmetric about (symmetry_check's class, by the same rules and
// the same tolerance). Only a yes or no per plane is wanted, so each plane
// is given up at the first point whose mirror image lies past the
// tolerance: first the vertices about every plane (one whose image lies on
// another vertex asks no distance), then for each plane left, in order, the
// middles of the faces and at last the faces' whole images, free-form ones
// last. A face whose image cannot be bounded leaves its plane open unless
// another face decides it. The planes left share the limit evenly, what one
// does not use going to the next. Throws std::invalid_argument for a
// tolerance as symmetry_check does, and std::runtime_error ("symmetry test:
// out of memory") where an allocation failed, which leaves no plane open
// (W-1030). The body is not modified. Cancellable.
SymmetricPlane symmetric_plane(const Shape& body, const gp_Pnt& origin, const std::vector<gp_Dir>& normals,
                               double tolerance, const SymmetryLimit& limit = {});

// The centroid of the faces' areas (indices in the body): the pieces of a
// split face together. Throws std::invalid_argument for no face or no area.
gp_Pnt faces_centroid(const Shape& body, const std::vector<int>& faces);

} // namespace mitcad::geometry
