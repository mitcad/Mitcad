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

} // namespace mitcad::geometry::detail
