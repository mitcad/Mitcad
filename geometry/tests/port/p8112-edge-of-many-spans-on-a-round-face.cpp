// SPDX-License-Identifier: MIT
// Port patch 8112 (mitcad#8112): an edge of many spans has its 2D curve on a
// round face along all of its length.
//
// The bead of a fillet weld round a pipe branch, joined with the pipe, lost
// volume by the last digits of its toe's 2D curve on the pipe: the fit was
// held to 100 pieces, and the last one lay over all that was left of the
// edge, up to 0.146 mm off it (the joins themselves: cli.weld_pipe_branch and
// cli.weld_pipe_branch_and_main).
//
// test_edge_of_many_spans_on_a_round_face: an edge along a straight line of a
// pipe and of a cone, its parameter running unevenly from span to span, split
// off with the face it lies on. With 20 spans the 100 pieces reach, with 40 and
// 240 they do not (0.26 and more wide). The edge stays as wide as it was.

#include <cmath>
#include <cstdio>

#include <BOPAlgo_Builder.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

#include "port_test.hpp"

namespace {

constexpr double kFullTurn = 2.0 * 3.14159265358979323846;

// A straight cubic edge from `start` to `end` with C1 knots, evenly apart in
// space and in the parameter: it passes each second knot four times as fast
// as the one before.
TopoDS_Edge running_unevenly(const gp_Pnt& start, const gp_Pnt& end, int spans) {
  NCollection_Array1<double> knots(1, spans + 1);
  NCollection_Array1<int> mults(1, spans + 1);
  NCollection_Array1<gp_Pnt> poles(1, 2 * spans + 2);
  const auto at = [&](double knot) {
    const double share = knot / spans;
    return gp_Pnt(start.XYZ() * (1.0 - share) + end.XYZ() * share);
  };
  int pole = 0;
  for (int k = 0; k <= spans; ++k) {
    const bool border = k == 0 || k == spans;
    const double reach = (k % 2 == 0 ? 0.4 : 1.6) / 3.0;
    knots(k + 1) = static_cast<double>(k) / spans;
    mults(k + 1) = border ? 4 : 2;
    poles(++pole) = at(k == 0 ? 0.0 : k - reach);
    poles(++pole) = at(k == spans ? spans : k + reach);
  }
  const occ::handle<Geom_BSplineCurve> curve = new Geom_BSplineCurve(poles, knots, mults, 3);
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

void test_edge_of_many_spans_on_a_round_face() {
  // Both faces 80 long about z; the edge on their side x > 0, from z = 5 to 60.
  constexpr double kWidth = 3.0e-5;
  constexpr double kLow = 5.0;
  constexpr double kHigh = 60.0;
  constexpr double kTurn = 3.0; // the closing line, radians from the edge
  const gp_Ax3 axes(gp::Origin(), gp::DZ(), gp_Dir(std::cos(kTurn), std::sin(kTurn), 0.0));
  const double slope = std::atan(15.0 / 80.0);
  const TopoDS_Face pipe = BRepBuilderAPI_MakeFace(gp_Cylinder(axes, 20.0), 0.0, kFullTurn, 0.0, 80.0).Face();
  const TopoDS_Face cone =
      BRepBuilderAPI_MakeFace(gp_Cone(axes, slope, 15.0), 0.0, kFullTurn, 0.0, 80.0 / std::cos(slope)).Face();
  for (const bool on_cone : {false, true}) {
    const auto on_face = [&](double z) { return gp_Pnt(on_cone ? 15.0 + z * std::tan(slope) : 20.0, 0.0, z); };
    for (const int spans : {20, 40, 240}) {
      const TopoDS_Edge edge = running_unevenly(on_face(kLow), on_face(kHigh), spans);
      ShapeFix_ShapeTolerance tolerance;
      tolerance.SetTolerance(edge, kWidth, TopAbs_VERTEX);
      tolerance.SetTolerance(edge, kWidth, TopAbs_EDGE);
      BOPAlgo_Builder builder;
      builder.AddArgument(on_cone ? cone : pipe);
      builder.AddArgument(edge);
      builder.SetNonDestructive(true);
      builder.SetRunParallel(false);
      builder.Perform();
      CHECK(!builder.HasErrors());
      if (builder.HasErrors()) {
        continue;
      }
      const double widest = port::max_tolerance(builder.Shape());
      std::printf("%s, %d spans: valid %d, widest %.3g\n", on_cone ? "cone" : "pipe", spans,
                  port::valid(builder.Shape()) ? 1 : 0, widest);
      CHECK(port::valid(builder.Shape()));
      CHECK(widest < 2.0 * kWidth);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("8112", test_edge_of_many_spans_on_a_round_face);
