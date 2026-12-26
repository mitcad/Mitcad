// SPDX-License-Identifier: MIT
// Port patch 3780: a chamfer stopped at the end of its edge beside a
// rounded rim meets the rim's bevel at the vertex on the rounding's
// tangent edge (mitcad#3780).
//
// A cylinder of radius 60, 240 high, its top's rim rounded 6, a square
// notch 14 wide, 60 deep, its back at y = 46 (the rim's tangent edge at
// y = 53.54 for x = +-7). The top's edges are chamfered d1 across the top
// and d2 down, with SetTangentEdges, StopChainsAtTurns and
// StopChainsAtEndsOf of the given edges (MitCad's chamfer without a
// tangent chain): a notch side stops at the vertex where it meets the
// tangent edge, though the edge between the notch wall and the rounding
// continues it smoothly. There the side's bevel ended short of that edge
// (or past a run-on piece with a contact on the wall alone) and the rim's
// too; the two-corner found no common face, or no end on an edge, and the
// chamfer failed. Now the side's contact on the wall runs on to that edge,
// and the corner cuts the rim's bevel with the side's plane and the side's
// with the rounding: the rim and the sides take away exactly the rim's
// bevel alone (which builds without the patch) less, past the notch's
// back, the region above each side's bevel plane; the whole loop and the
// loop at 12 and 6 build one valid solid each.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_Map.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRadius = 60.0;
constexpr double kHeight = 240.0;
constexpr double kRound  = 6.0;
constexpr double kHalf   = 7.0;  // the notch's half width
constexpr double kBack   = 46.0; // the notch's back

TopoDS_Face top_of(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - 1e-9 &&
        std::abs(surface.Plane().Location().Z() - kHeight) < 1e-6) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

TopoDS_Shape notched() {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(gp_Ax2(gp::Origin(), gp::DZ()), kRadius, kHeight).Shape();
  const TopoDS_Shape rounded  = port::rounded(
      cylinder, port::edges_where(cylinder, [](const gp_Pnt& m) { return std::abs(m.Z() - kHeight) < 1e-6; }),
      kRound);
  if (rounded.IsNull()) {
    return rounded;
  }
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-kHalf, kBack, 180.0), 2.0 * kHalf, 14.0, 60.0).Shape();
  return BRepAlgoAPI_Cut(rounded, notch).Shape();
}

enum Kind { kArc = 1, kSide = 2, kBackEdge = 4 };

// The top's edges of the kinds asked: the rim's arcs (their middle at the
// rounding's radius 54), the notch's sides (x = +-7) and its back (y = 46).
std::vector<TopoDS_Edge> top_edges(const TopoDS_Face& top, int kinds) {
  return port::edges_where(top, [kinds](const gp_Pnt& m) {
    const bool arc  = std::abs(std::hypot(m.X(), m.Y()) - (kRadius - kRound)) < 1e-3;
    const bool side = !arc && std::abs(std::abs(m.X()) - kHalf) < 1e-6;
    const bool back = !arc && std::abs(m.Y() - kBack) < 1e-6;
    return ((kinds & kArc) != 0 && arc) || ((kinds & kSide) != 0 && side) || ((kinds & kBackEdge) != 0 && back);
  });
}

// The edges chamfered d1 across the top and d2 down, the contours stopped
// at the given edges' ends; a null shape when it fails.
TopoDS_Shape bevelled(const TopoDS_Shape& body, const TopoDS_Face& top, const std::vector<TopoDS_Edge>& edges,
                      double d1, double d2) {
  BRepFilletAPI_MakeChamfer                              chamfer(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  chamfer.StopChainsAtTurns(given);
  chamfer.StopChainsAtEndsOf(given);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(d1, d2, edge, top);
    }
  }
  return port::built(chamfer, "chamfer");
}

// The region above a side's bevel plane, on the side's side of its wall,
// past the notch's back (sign: +1 for the side at x = 7).
TopoDS_Shape wedge(double sign, double d1, double d2) {
  const double x0 = sign * kHalf, x1 = sign * (kHalf + d1), x2 = sign * (kHalf + d1 + 40.0 * d1 / d2);
  BRepBuilderAPI_MakePolygon section(gp_Pnt(x0, kBack, kHeight - d2), gp_Pnt(x1, kBack, kHeight),
                                     gp_Pnt(x2, kBack, kHeight + 40.0), gp_Pnt(x0, kBack, kHeight + 40.0), true);
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(section.Wire()).Face(), gp_Vec(0.0, 40.0, 0.0)).Shape();
}

struct Body {
  TopoDS_Shape shape;
  TopoDS_Face  top;
};

Body body_and_top() {
  Body b{notched(), TopoDS_Face()};
  CHECK(!b.shape.IsNull() && port::valid(b.shape));
  if (!b.shape.IsNull()) {
    b.top = top_of(b.shape);
  }
  CHECK(!b.top.IsNull());
  return b;
}

// The rim and the sides: exactly the rim's bevel less the sides' wedges.
void test_rim_and_sides_meet_at_the_tangent_edge() {
  const Body b = body_and_top();
  if (b.top.IsNull()) {
    return;
  }
  CHECK(top_edges(b.top, kArc).size() == 2); // (split at the seam)
  CHECK(top_edges(b.top, kSide).size() == 2);
  const double volume = port::volume_of(b.shape);
  for (const double d1 : {2.0, 0.5}) {
    const double       d2     = 0.5 * d1;
    const TopoDS_Shape rim    = bevelled(b.shape, b.top, top_edges(b.top, kArc), d1, d2);
    const TopoDS_Shape result = bevelled(b.shape, b.top, top_edges(b.top, kArc | kSide), d1, d2);
    CHECK(!rim.IsNull() && port::valid(rim));
    CHECK(!result.IsNull() && port::valid(result));
    if (rim.IsNull() || result.IsNull()) {
      std::fprintf(stderr, "rim and sides %g x %g: not built\n", d1, d2);
      continue;
    }
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    const TopoDS_Shape exact =
        BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(rim, wedge(1.0, d1, d2)).Shape(), wedge(-1.0, d1, d2)).Shape();
    const double taken = volume - port::volume_of(result);
    const double want  = volume - port::volume_of(exact);
    std::fprintf(stderr, "rim and sides %g x %g: taken %.6f, exact %.6f\n", d1, d2, taken, want);
    CHECK(std::abs(taken - want) <= 1e-4 * want);
  }
}

// The whole loop (the back too), at 2 and 1 and at 12 and 6 (the bevel
// as wide as the notch's sides are long on the top: the side's contact on
// the wall runs on to the rounding's lower end, a vertex).
void test_whole_loop() {
  const Body b = body_and_top();
  if (b.top.IsNull()) {
    return;
  }
  CHECK(top_edges(b.top, kArc | kSide | kBackEdge).size() == 5);
  // What each takes: the OCCT lab's (case 3780-rounded-cylinder-notch-
  // chamfered-to-the-edges-ends), as the bundle checks' logs.
  const struct {
    double d1, taken;
  } cases[] = {{2.0, 66.3486}, {12.0, 8142.0633}};
  for (const auto& [d1, expected] : cases) {
    const TopoDS_Shape result = bevelled(b.shape, b.top, top_edges(b.top, kArc | kSide | kBackEdge), d1, 0.5 * d1);
    CHECK(!result.IsNull() && port::valid(result));
    if (result.IsNull()) {
      std::fprintf(stderr, "whole loop %g: not built\n", d1);
      continue;
    }
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    const double taken = port::volume_of(b.shape) - port::volume_of(result);
    std::fprintf(stderr, "whole loop %g: taken %.6f\n", d1, taken);
    CHECK_NEAR_TOL(taken, expected, 1e-4);
  }
}

MITCAD_PORT_TEST("3780", test_rim_and_sides_meet_at_the_tangent_edge);
MITCAD_PORT_TEST("3780", test_whole_loop);

} // namespace
