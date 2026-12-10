// SPDX-License-Identifier: MIT
// Port patch 3983: a short edge consumed between converging edges whose
// bevel's trace and a neighbour's meet only outside the face
// (mitcad#3983).
//
// The asymmetric tip of mitcad#3965: a prism 20 high over the outline
// -40,0 / 50,0 / 1.2,90 / 0.1,90.6, the tip the edge from 1.2,90 to
// 0.1,90.6 between a right and a left side that converge, the top's whole
// loop chamfered d across the top and d/2 down. At d = 4 and 6 the right
// bevel's and the tip bevel's traces on the top both leave the top across
// the left side's edge before they meet: the two-bevel corner at the tip's
// first vertex found no crossing, and the chamfer gave no shape. Now the
// corner takes both traces on to their crossing outside the top, patch
// 3939's pass consumes the tip's bevel, and each d gives one valid solid of
// 10 faces whose volume is the exact construction's: the prism cut by the
// half-spaces of the four bevel planes. The outline mirrored too.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kH = 20.0;

// The outline, counter-clockwise: the base, the right side, the tip, the
// left side.
std::vector<gp_Pnt> outline() {
  return {gp_Pnt(-40.0, 0.0, 0.0), gp_Pnt(50.0, 0.0, 0.0), gp_Pnt(1.2, 90.0, 0.0), gp_Pnt(0.1, 90.6, 0.0)};
}

// The outline mirrored in x = 0, still counter-clockwise.
std::vector<gp_Pnt> mirrored() {
  return {gp_Pnt(-50.0, 0.0, 0.0), gp_Pnt(40.0, 0.0, 0.0), gp_Pnt(-0.1, 90.6, 0.0), gp_Pnt(-1.2, 90.0, 0.0)};
}

TopoDS_Shape prism(const std::vector<gp_Pnt>& p) {
  BRepBuilderAPI_MakePolygon polygon;
  for (const gp_Pnt& q : p) {
    polygon.Add(q);
  }
  polygon.Close();
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(base, gp_Vec(0.0, 0.0, kH)).Shape();
}

// The face whose vertices all lie on the top.
TopoDS_Face top_of(const TopoDS_Shape& shape) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    bool on_top = true;
    for (TopExp_Explorer v(f.Current(), TopAbs_VERTEX); v.More() && on_top; v.Next()) {
      on_top = std::abs(BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Z() - kH) < 1e-6;
    }
    if (on_top) {
      return TopoDS::Face(f.Current());
    }
  }
  return TopoDS_Face();
}

// The prism cut by the half-spaces of the bevel planes: each through the
// line on the top d inside its edge and the line on the side d/2 down.
double exact_volume(const std::vector<gp_Pnt>& p, const TopoDS_Shape& body, double d) {
  TopoDS_Shape result = body;
  for (std::size_t i = 0; i < p.size(); ++i) {
    const gp_Pnt& a = p[i];
    const gp_Pnt& b = p[(i + 1) % p.size()];
    const gp_Vec  t = gp_Vec(a, b).Normalized();
    const gp_Vec  n(-t.Y(), t.X(), 0.0); // inward
    const gp_Vec  across = n * d + gp_Vec(0.0, 0.0, d / 2.0);
    const gp_Pln  plane(gp_Pnt(a.X(), a.Y(), kH - d / 2.0), gp_Dir(t.Crossed(across)));
    const TopoDS_Face face = BRepBuilderAPI_MakeFace(plane, -1000.0, 1000.0, -1000.0, 1000.0).Face();
    const TopoDS_Shape half = BRepPrimAPI_MakeHalfSpace(face, gp_Pnt(0.0, 30.0, kH / 2.0)).Solid();
    result                  = BRepAlgoAPI_Common(result, half).Shape();
  }
  return port::volume_of(result);
}

void check_tip(const std::vector<gp_Pnt>& p, const char* name, double d) {
  const TopoDS_Shape body = prism(p);
  CHECK(port::valid(body));
  const TopoDS_Face top = top_of(body);
  CHECK(!top.IsNull());
  BRepFilletAPI_MakeChamfer chamfer(body);
  for (TopExp_Explorer e(top, TopAbs_EDGE); e.More(); e.Next()) {
    chamfer.Add(d, d / 2.0, TopoDS::Edge(e.Current()), top);
  }
  const TopoDS_Shape result = port::built(chamfer, "chamfer");
  CHECK(!result.IsNull());
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == 10);
  const double volume = port::volume_of(result);
  const double exact  = exact_volume(p, body, d);
  std::printf("%s tip chamfered %.2f: volume %.6f, exact %.6f\n", name, d, volume, exact);
  CHECK(std::abs(volume - exact) <= 1e-6);
}

void test_traces_crossing_outside_the_face() {
  check_tip(outline(), "asymmetric", 4.0);
  check_tip(outline(), "asymmetric", 6.0);
}

void test_mirrored_tip() {
  check_tip(mirrored(), "mirrored", 4.0);
  check_tip(mirrored(), "mirrored", 6.0);
}

} // namespace

MITCAD_PORT_TEST("3983", test_traces_crossing_outside_the_face);
MITCAD_PORT_TEST("3983", test_mirrored_tip);
