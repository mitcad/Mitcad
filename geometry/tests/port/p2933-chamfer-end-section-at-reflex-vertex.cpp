// SPDX-License-Identifier: MIT
// Port patch 2933: an OnSame end of a chamfer whose contact on the other
// face meets the face at the end nowhere is closed by the chamfer's end
// section (mitcad#2933, a follow-up of mitcad#2858).
//
// The prism (10) of port patch 2858's test: an outline of a line from
// (-9, -9) to (14, -8), an arc of radius 12 about (14, 4) from (14, -8)
// round to (2, 4), an arc of radius 5 about (-3, 4) from (2, 4) to (0, 0)
// and an arc of radius 9 about (0, -9) from (0, 0) to (-9, -9). The bottom
// edge along the radius 9 arc chamfered alone with OCCT's chamfer: at
// (0, 0), a reflex corner, the wall of the radius 5 arc (concave from the
// solid) curves back over the bevel and comes no nearer to the arc's centre
// than 8.34, so the bevel's contact circle on the bottom face (radius 9 - d)
// never meets it from d = 0.66 on. Before the patch the chamfer failed
// there ("compute of chamfer failed", the corner's cap not written) at 1 and
// 2; now the bevel runs to its section through the vertex, closed there by a
// triangle in that section's plane: a valid solid of eight faces, the prism
// less the wedge between the bevel and the two faces from that section to
// the line's wall. At 0.5 the radius 5 arc's cylinder still cuts the bevel
// (before the section): as before.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHeight = 10.0;

gp_Circ circle(double cx, double cy, double radius) {
  return gp_Circ(gp_Ax2(gp_Pnt(cx, cy, 0.0), gp::DZ()), radius);
}

struct Prism {
  TopoDS_Shape body;
  // The bottom edge along the arc of radius 9.
  TopoDS_Edge arc;
};

Prism prism() {
  const double            pi = test::kPi;
  BRepBuilderAPI_MakeWire outline;
  outline.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(-9.0, -9.0, 0.0), gp_Pnt(14.0, -8.0, 0.0)).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(circle(14.0, 4.0, 12.0), -0.5 * pi, pi).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(circle(-3.0, 4.0, 5.0), std::atan2(-4.0, 3.0), 0.0).Edge());
  outline.Add(BRepBuilderAPI_MakeEdge(circle(0.0, -9.0, 9.0), 0.5 * pi, pi).Edge());
  CHECK(outline.IsDone());
  const TopoDS_Face  face = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape body = BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, kHeight)).Shape();
  // The arc's middle, at 3 pi / 4 about (0, -9).
  const gp_Pnt                   middle(9.0 * std::cos(0.75 * pi), -9.0 + 9.0 * std::sin(0.75 * pi), 0.0);
  const std::vector<TopoDS_Edge> edges =
    port::edges_where(body, [&middle](const gp_Pnt& m) { return m.Distance(middle) < 1e-6; });
  return {body, edges.size() == 1 ? edges.front() : TopoDS_Edge()};
}

// The wedge an equal distance chamfer d of the arc takes away, from the
// section through (0, 0) (the angle pi / 2 about (0, -9)) to the line's
// wall: at the distance rho from the arc's axis (9 - d to 9) the bevel
// stands rho - (9 - d) above the bottom, and the wedge runs from pi / 2 to
// the angle where the line's wall cuts that circle (the material lies above
// the line, 23 rho sin(phi) - rho cos(phi) > 9). Simpson's rule.
double wedge(double d) {
  const double pi    = test::kPi;
  const double alpha = std::atan2(1.0, 23.0);
  const double root  = std::sqrt(530.0);
  const double a = 9.0 - d, b = 9.0;
  const int    n = 2000;
  const double h = (b - a) / n;
  double       sum = 0.0;
  for (int i = 0; i <= n; ++i) {
    const double rho  = a + i * h;
    const double phi  = alpha + pi - std::asin(std::min(1.0, 9.0 / (rho * root)));
    const double f    = (rho - a) * (phi - 0.5 * pi) * rho;
    const double w    = (i == 0 || i == n) ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
    sum              += w * f;
  }
  return sum * h / 3.0;
}

// The arc's edge alone at 1, 1.5, 2 and 3: one valid solid of eight faces
// (the prism's six, the bevel and the triangle closing it at the section),
// the prism less the wedge.
void test_arc_edge_alone_ends_at_its_section() {
  const Prism p = prism();
  CHECK(!p.arc.IsNull());
  if (p.arc.IsNull()) {
    return;
  }
  const double prism_volume = port::volume_of(p.body);
  for (const double d : {1.0, 1.5, 2.0, 3.0}) {
    const TopoDS_Shape result = port::chamfered(p.body, {p.arc}, d);
    const bool         ok     = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
    if (!ok) {
      std::printf("chamfer %g: not a valid solid\n", d);
    }
    CHECK(ok);
    if (!ok) {
      continue;
    }
    CHECK(port::count_of(result, TopAbs_FACE) == 8);
    const double volume   = port::volume_of(result);
    const double expected = prism_volume - wedge(d);
    std::printf("chamfer %g: volume %.6f, expected %.6f\n", d, volume, expected);
    CHECK_NEAR_TOL(volume, expected, 2e-6);
  }
}

// At 0.5 the bevel's contact (radius 8.5) still crosses the radius 5 arc's
// cylinder: that cylinder cuts the bevel short of the section, as before
// the patch (seven faces, less than the wedge taken away).
void test_arc_edge_at_half_cut_by_the_wall() {
  const Prism p = prism();
  if (p.arc.IsNull()) {
    CHECK(false);
    return;
  }
  const TopoDS_Shape result = port::chamfered(p.body, {p.arc}, 0.5);
  CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
  if (!port::valid(result)) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_FACE) == 7);
  const double removed = port::volume_of(p.body) - port::volume_of(result);
  CHECK(removed > 0.0);
  CHECK(removed < wedge(0.5));
}

} // namespace

MITCAD_PORT_TEST("2933", test_arc_edge_alone_ends_at_its_section);
MITCAD_PORT_TEST("2933", test_arc_edge_at_half_cut_by_the_wall);
