// SPDX-License-Identifier: MIT
// Port patch 3939: a bevel consuming a short edge between two converging
// edges (mitcad#3939).
//
// A prism 20 high over a triangle whose 60-degree apex is cut off by an
// edge 1 long (the tip), the top's whole loop chamfered d across the top
// and d/2 down. Once d > 0.866 (the tip's distance from the apex) the bevels
// of the two long edges beside the tip meet each other on the top before
// the tip's own bevel reaches it: the tip's bevel is consumed there and is
// left as a triangle below the top, the two long bevels cut each other
// from the top down to the point where the three bevel planes meet. Before
// the patch the second corner at the tip found no point where the traces
// met within the tip's contact, and d = 0.9, 1, 2 and 4 failed. Now every d
// gives one valid solid of 10 faces whose volume is the exact
// construction's: the prism cut by the half-spaces of the four bevel
// planes. The top keeps 3 edges where the tip is consumed, 4 where not.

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

constexpr double kPi    = 3.14159265358979323846;
constexpr double kH     = 20.0;
constexpr double kTip   = 1.0;
constexpr double kApexY = 100.0;

// The outline, counter-clockwise: the base, the right side, the tip, the
// left side.
std::vector<gp_Pnt> outline() {
  const double cut = kTip / 2.0 / std::tan(kPi / 6.0);
  return {gp_Pnt(-50.0, 0.0, 0.0), gp_Pnt(50.0, 0.0, 0.0), gp_Pnt(kTip / 2.0, kApexY - cut, 0.0),
          gp_Pnt(-kTip / 2.0, kApexY - cut, 0.0)};
}

TopoDS_Shape prism() {
  BRepBuilderAPI_MakePolygon polygon;
  for (const gp_Pnt& p : outline()) {
    polygon.Add(p);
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
double exact_volume(const TopoDS_Shape& body, double d) {
  const std::vector<gp_Pnt> p = outline();
  TopoDS_Shape              result = body;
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

void check_tip(double d, bool consumed) {
  const TopoDS_Shape body = prism();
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
  const TopoDS_Face new_top = top_of(result);
  CHECK(!new_top.IsNull());
  CHECK(port::count_of(new_top, TopAbs_EDGE) == (consumed ? 3 : 4));
  const double volume = port::volume_of(result);
  const double exact  = exact_volume(body, d);
  std::printf("tip chamfered %.2f: volume %.6f, exact %.6f\n", d, volume, exact);
  CHECK(std::abs(volume - exact) <= 1e-6);
}

// (As before the patch: the tip's bevel reaches the top.)
void test_tip_bevel_not_consumed() {
  check_tip(0.5, false);
  check_tip(0.8, false);
}

void test_tip_bevel_just_consumed() {
  check_tip(0.9, true);
  check_tip(1.0, true);
}

void test_tip_bevel_consumed_past_the_tip() {
  check_tip(2.0, true);
  check_tip(4.0, true);
}

} // namespace

MITCAD_PORT_TEST("3939", test_tip_bevel_not_consumed);
MITCAD_PORT_TEST("3939", test_tip_bevel_just_consumed);
MITCAD_PORT_TEST("3939", test_tip_bevel_consumed_past_the_tip);
