// SPDX-License-Identifier: MIT
#pragma once

// The analytic surfaces and curves of a dressup's B-spline faces and edges
// (mitcad#328). Where OCCT's fillet walks a rounding (a ball rolling on a
// narrow face's far edge, the port's edge overflow, or a rounding along a
// walked one), it builds the rounding as a B-spline surface and its edges
// as B-spline curves even where they are exactly a cylinder, lines and
// circles. The bodies the files store have the cylinder there, and a
// rounding later run along those faces fails in OCCT's walk on the
// B-splines and builds on the analytic ones.

#include <string>
#include <vector>

#include <Geom_Surface.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>

#include "mitcad/geometry/shape.hpp"

namespace mitcad::geometry::detail {

// `result` with the faces it has and `input` lacks whose B-spline surfaces
// are a plane, cylinder, cone, sphere or torus within OCCT's confusion
// tolerance (1e-7) given that surface, and the B-spline edges of those
// faces that are lines or circles within it given that curve (an ellipse
// only where no circle lies within the edge's own tolerance, mitcad#3885:
// along a short arc OCCT's nearest fit can be an ellipse touching the arc's
// circle, far off it past the arc's ends); the faces keep their names, the shape its notes. Null when nothing converts, a face
// of the result is closed on a seam, or a converted face does not check
// valid (the result then stays as OCCT built it). `exact` widens that
// tolerance for shapes OCCT approximated more loosely (a helix's sweep,
// path_sweep.cpp). With `seams_away` a new cylinder, cone, sphere or torus
// has its seam opposite the face's middle, through none of the face
// (mitcad#1849: the path past narrow faces bounds its regions by the
// surface with its own seam).
ShapePtr canonical_dressup(const Shape& input, const Shape& result, double exact = 1e-7, bool seams_away = false);

// canonical_dressup for the faces a fillet or chamfer walked (mitcad#4834).
// Where OCCT has no analytic construction for a blend (a rounding between a
// cylinder and a torus about one axis, a closed rim in several pieces, a
// piece of a rim beside a cut-out, a corner), it walks the blend and stores
// it as its approximation, a B-spline surface within the walk's 3D
// tolerance (1e-4 at the fillet's and chamfer's defaults, 1e-5 and 1e-6 at
// the tighter parameters the dressup builds with where those fail), so
// canonical_dressup's 1e-7 refuses it although the rounding along a circle
// is a torus, a bevel of a circle a cone, a corner of equal roundings a
// sphere, as the bodies the files store have them. Each B-spline face the
// dressup made (a face of `result` that is not `input`'s and lies on none
// of its faces' surfaces: an input face it only trimmed, a thread's flank,
// is left as it is), closed on no more than one seam, takes the analytic
// surface as canonical_dressup gives it, else the surface of revolution
// about the axis
// of a cylinder, cone or torus beside it that it lies on nearest
// (revolution_on_axis), or the cylinder along such an axis or a straight
// edge of the face (cylinder_along: a rounding of a straight edge between
// two cylinders side by side, mitcad#4927), at the smallest of 1e-6, 1e-5
// and 1e-4 that holds it, its seam opposite the face's middle. A face
// closed round that axis on one seam (a ring: a rounding all round a
// circle walked as one periodic B-spline, mitcad#4927) takes it with the
// surface's seam along its own. A face whose face beside it is
// on a surface of the same kind that its own lies on within that tolerance
// takes that surface (exact, the kernel's analytic piece beside a walked
// one, or the piece beside it converted before it), so that the pieces are
// one surface and the dressup's join of faces on one surface makes them
// one face. The edges between such faces become lines and circles within
// their faces' tolerance, an edge's tolerance covers how far it lies from
// its faces, and a vertex's how far the new curves and pcurves at it end
// from it (they end within the walk's tolerance of where the kernel put
// the vertex, mitcad#4927). Null when no face converts beyond
// canonical_dressup's 1e-7 (that one's result is then the same), or a
// converted face does not check valid. With MITCAD_DRESSUP_TRACE set a
// "dressup-trace:" line names each face converted or left, why it was left
// (no axis beside it, how near the nearest surface lies, a seam off the
// surface's), and the face and its problems where the converted body does
// not check valid.
ShapePtr canonical_walked(const Shape& input, const Shape& result);

// The cylinder, cone, plane square to the axis, sphere centred on it or
// torus about `axis` (global coordinates) that the surface of `face` lies
// on within `within`, fitted to a grid of the face's points in the axis's
// meridian (a line or a circle, least squares) and checked on another grid
// of them; null where none lies within it. `deviation` gets how far the
// farthest fitted point lies off it (canonical_walked, mitcad#4834).
occ::handle<Geom_Surface> revolution_on_axis(const TopoDS_Face& face, const gp_Ax1& axis, double within,
                                             double* deviation = nullptr);

// The cylinder whose axis runs along `direction` (global coordinates) that
// the surface of `face` lies on within `within`: a circle fitted to a grid
// of the face's points seen along the direction (least squares) and checked
// on another grid of them; null where none lies within it or the points lie
// on a line (a plane along the direction). `deviation` gets how far the
// farthest fitted point lies off it (canonical_walked, mitcad#4927: a
// rounding of a straight edge between two cylinders side by side is a
// cylinder parallel to theirs, about neither's axis).
occ::handle<Geom_Surface> cylinder_along(const TopoDS_Face& face, const gp_Dir& direction, double within,
                                         double* deviation = nullptr);

// A face of a shape (its index) and the elementary surface it lies on, in
// global coordinates, as its maker knows it (exact_surfaces).
struct ExactSurface {
  int face = -1;
  occ::handle<Geom_Surface> surface;
};

// `result` with each of `faces` on its given surface instead of the one it
// has (mitcad#2756: a sweep's side that is exactly a patch of a cylinder
// whose axis and radius the sweep knows, built on its own as a B-spline).
// A face keeps its edges, their curves and its names, the surface's normal
// turned the old one's way and its seam opposite the face's middle; its
// pcurves on a cylinder are straight lines in (u, v) where an edge's curve
// lies within `exact` of one at the same parameters (a helix about the
// cylinder's axis, a line along it), else the curves' projections, as
// canonical_dressup's. An edge's tolerance covers how far its curve lies
// from its faces' surfaces. Null when a face's own surface lies farther than
// `exact` from the given one, a face is closed on a seam, or a changed face
// does not check valid.
ShapePtr exact_surfaces(const Shape& result, const std::vector<ExactSurface>& faces, double exact);

// `shape` with each face on a surface of revolution of a circle about an
// axis in the circle's plane, nearer its centre than its radius (a spindle
// torus, which a revolution and a sweep build as a surface of revolution:
// OCCT makes a toroidal surface only of a ring torus), on that torus as a
// toroidal surface instead, framed so that its parameters are the
// revolution's (v moved), the pcurves moved with them and the 3D curves
// kept; the faces keep their order and names. A face closed on a seam is
// left as it is. Null when no face changes, or when the change is refused,
// with the reason in `refused` when given (mitcad#4048: a profile swept
// along an arc tighter than the profile is deep has such a face, and the
// geometry kernel's sharp offset of the body failed beside it at any
// thickness, where it builds the same body with the torus).
ShapePtr spindle_tori(const Shape& shape, std::string* refused = nullptr);

// (mitcad#4392) `shape` with each face on a spindle torus (a toroidal
// surface whose minor radius is the larger) on the surface of revolution
// of the torus' meridian circle about its axis, of the same points at the
// same parameters, its pcurves kept: spindle_tori undone, for faces that
// were put on their torus to be joined there (the kernel's projection onto
// a spindle torus misses the nearest point of its outer part, which
// measures and later operations take). A face closed on a seam is left as
// it is; the faces keep their order and names. Null when no face changes
// or a changed face does not check valid.
ShapePtr spindle_revolutions(const Shape& shape);

} // namespace mitcad::geometry::detail
