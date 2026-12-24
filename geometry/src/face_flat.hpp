// SPDX-License-Identifier: MIT
#pragma once

// One face laid flat with its outline told edge by edge (mitcad#6260,
// Flatten): the development face_development makes of a cylindrical or
// conical face (sheet_develop.cpp), with the source edge behind each piece
// of its outline, cut along another generator than the face's own seam when
// asked. Internal to the geometry library.

#include <functional>
#include <optional>
#include <utility>
#include <vector>

#include <Geom2d_Curve.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

namespace mitcad::geometry::detail {

// Points along each piece of a flat outline, evenly spaced in the source
// edge's parameter, both ends included.
constexpr int kFlatSamples = 32;

// A piece of a face's outline laid flat.
struct FlatEdge {
  // The source edge and the parameters of it the piece covers; a null edge
  // for a side of the cut the face is opened along.
  TopoDS_Edge edge;
  double first = 0, last = 0;
  // The outline runs the piece from `last` to `first`, with the material on
  // its left seen from the side the face's outward normal points to.
  bool reversed = false;
  // The piece in the chart: `curve` at `from` is the end at `first`, at `to`
  // the end at `last` (`from` may be above `to`).
  occ::handle<Geom2d_Curve> curve;
  double from = 0, to = 0;
  // The ends at the source's vertices, which the curve's ends may miss by
  // the vertices' tolerance.
  gp_Pnt2d start, end;
  std::vector<gp_Pnt2d> points; // kFlatSamples + 1, from first to last
  // A line, or an arc of a circle.
  bool straight = false;
  bool round = false;
};

// Where a source edge is split, by its parameter there.
using EdgeCuts = std::vector<std::pair<TopoDS_Edge, double>>;

struct FlatFace {
  // In the order the face's wires run; a seam the face lies on both sides
  // of (run up and down) is left out.
  std::vector<FlatEdge> edges;
  // The chart shows the face as it is seen from the side its outward normal
  // points to; otherwise turned over.
  bool front_up = true;
  // The face closes round its axis (at its seam or at the cut asked for).
  bool closed = false;
  // The face is a cone's (oblique or not): its apex lies at `plane`'s
  // location.
  bool about_apex = false;
  // The chart's plane where the face stays: a flat face's own plane, or the
  // plane that touches the face along the generator its chart starts at.
  // (x, y) of the chart lies at x along its X axis and y along its Y axis.
  gp_Pln plane;
  // The source edges the asked cut splits.
  EdgeCuts splits;
};

// The face on a cylinder, a cone or an oblique cone (develops_flat) laid
// flat at its own size, as face_development lays it. A face that closes
// round its axis is cut along its generator through `seam` where given (its
// own seam's place then plays no part), else at its own seam. The source
// edges in `cuts` are split there. Throws as face_development does.
FlatFace flat_face(const TopoDS_Face& face, const std::optional<gp_Pnt>& seam, const EdgeCuts& cuts);

// A cubic B-spline through `exact` over [first, last], its parameter kept,
// within 1e-8 mm of it.
occ::handle<Geom2d_Curve> fitted_flat_curve(const std::function<gp_Pnt2d(double)>& exact, double first, double last);

} // namespace mitcad::geometry::detail
