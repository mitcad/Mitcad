// SPDX-License-Identifier: MIT
// Port patch 7963: the foot of a round post rounded or chamfered where a rib
// lower than the blend runs into it: the blend runs on over the rib
// (mitcad#7963).
//
// The reported body: a post of radius 10, 20 high, its seam at 90 degrees from
// the x axis, on a plate 60 x 60 x 5, and a rib 4 wide and 1 high from the post
// outwards along y. The foot is one edge from one side of the rib round to the
// other. With 1.5 the blend reaches 0.5 higher than the rib. Without the patch
// it was not built ("Failed to find face" at both of the edge's ends). The
// post's seam also beside the middle of the rib (85), under the rib but outside
// the blend's gap over it (100.5), and away from the rib (-90, the foot in two
// edges, rounded only).
//
// The seam close beside the rib (W-306), so that a short edge of the foot lies between
// them: on either side of the rib, 0.06 degrees beside its corner, and on both sides of
// the length, twice the blend's width, up to which the short edge's piece is carried
// across the seam (54.2 degrees here); a cone too. Rounded only: chamfered they need
// 8288, whose test has them.
//
// The boundary: a rib 0.01 lower than the blend, and one just as high, where the
// blend ends at the rib as it did.
//
// Other bodies: a cone with a rib that narrows outwards, a low round pin whose
// one side is both of the walls the foot ends at, and a half-round bead whose one
// face is its sides and its top.
//
// Each result is one valid solid with the volume of the whole foot blended first
// and the rib joined after it.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAbs_CurveType.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// Two bodies joined, the faces and edges of one surface or curve merged.
TopoDS_Shape joined(const TopoDS_Shape& body, const TopoDS_Shape& tool) {
  BRepAlgoAPI_Fuse fuse(body, tool);
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return TopoDS_Shape();
  }
  fuse.SimplifyResult(true, true);
  return fuse.Shape();
}

TopoDS_Shape on_plate(const TopoDS_Shape& post) {
  return joined(post, BRepPrimAPI_MakeBox(gp_Pnt(-30, -30, -5), 60, 60, 5).Shape());
}

// The post, its seam `seam` degrees from the x axis, on its plate.
TopoDS_Shape post_on_plate(double seam) {
  const double a = seam * std::acos(-1.0) / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0));
  return on_plate(BRepPrimAPI_MakeCylinder(axes, 10.0, 20.0).Shape());
}

TopoDS_Shape rib(double high) { return BRepPrimAPI_MakeBox(gp_Pnt(-2, 9, 0), 4, 15, high).Shape(); }

// The edges of the post's foot, at the height 0 on the radius 10.
std::vector<TopoDS_Edge> foot_of(const TopoDS_Shape& body) {
  std::vector<TopoDS_Edge> foot;
  for (const TopoDS_Edge& edge : port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z()) < 1e-6; })) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - 10.0) < 1e-6) {
      foot.push_back(edge);
    }
  }
  return foot;
}

TopoDS_Shape blended(const TopoDS_Shape& body, bool chamfer) {
  return chamfer ? port::chamfered(body, foot_of(body), 1.5) : port::rounded(body, foot_of(body), 1.5);
}

// The foot of `whole` with `tool` joined to it, blended by 1.5; its edges.
void check_foot(const char* what, const TopoDS_Shape& whole, const TopoDS_Shape& tool, bool chamfer,
                std::size_t edges = 1) {
  const TopoDS_Shape body = joined(whole, tool);
  CHECK(port::valid(body));
  if (!port::valid(body)) {
    return;
  }
  CHECK(foot_of(body).size() == edges);
  const double       before = port::volume_of(body);
  const TopoDS_Shape first  = blended(whole, chamfer);
  CHECK(port::valid(first));
  const TopoDS_Shape exact  = first.IsNull() ? first : BRepAlgoAPI_Fuse(first, tool).Shape();
  const TopoDS_Shape result = blended(body, chamfer);
  std::printf("%s, %s: %s\n", what, chamfer ? "chamfer" : "fillet", result.IsNull() ? "not built" : "built");
  CHECK(port::valid(result));
  if (exact.IsNull() || result.IsNull()) {
    return;
  }
  const double wanted = port::volume_of(exact);
  const double volume = port::volume_of(result);
  std::printf("  volume %.6f of %.6f, %d faces\n", volume, wanted, port::count_of(result, TopAbs_FACE));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  CHECK(std::abs(volume - wanted) <= 1e-3);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

void test_post_foot_over_a_low_rib() {
  for (const bool chamfer : {false, true}) {
    check_foot("the reported post", post_on_plate(90), rib(1), chamfer);
    check_foot("seam at 85", post_on_plate(85), rib(1), chamfer);
    check_foot("seam at 100.5", post_on_plate(100.5), rib(1), chamfer);
    check_foot("rib 0.01 lower than the blend", post_on_plate(90), rib(1.49), chamfer);
    check_foot("rib as high as the blend", post_on_plate(90), rib(1.5), chamfer);
  }
  check_foot("seam at -90", post_on_plate(-90), rib(1), false, 2);
}

void test_post_foot_with_its_seam_close_beside_the_rib() {
  for (const double seam : {53.0, 55.0, 70.0, 77.0, 78.4, 101.6, 103.0}) {
    std::printf("seam at %.1f\n", seam);
    check_foot("the seam beside the rib", post_on_plate(seam), rib(1), false, 2);
  }
  const double       a = 65.0 * std::acos(-1.0) / 180.0;
  const gp_Ax2       axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0));
  const TopoDS_Shape cone = on_plate(BRepPrimAPI_MakeCone(axes, 10.0, 6.0, 20.0).Shape());
  check_foot("a cone, the seam beside the rib", cone, rib(1), false, 2);
}

void test_other_feet_over_what_stands_low_beside_them() {
  const gp_Ax2       up(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(0, 1, 0));
  const TopoDS_Shape cone = on_plate(BRepPrimAPI_MakeCone(up, 10.0, 6.0, 20.0).Shape());

  BRepBuilderAPI_MakePolygon outline(gp_Pnt(-3, 9, 0), gp_Pnt(3, 9, 0), gp_Pnt(1, 24, 0), gp_Pnt(-1, 24, 0), true);
  const TopoDS_Shape         narrowing =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0, 0, 1)).Shape();
  const TopoDS_Shape pin =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 11, 0), gp_Dir(0, 0, 1), gp_Dir(0, 1, 0)), 2.0, 1.0).Shape();
  const TopoDS_Shape bead =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 9, 0), gp_Dir(0, 1, 0), gp_Dir(0, 0, -1)), 1.0, 15.0).Shape();
  for (const bool chamfer : {false, true}) {
    check_foot("a cone and a narrowing rib", cone, narrowing, chamfer);
    check_foot("a round pin", post_on_plate(90), pin, chamfer);
    check_foot("a half-round bead", post_on_plate(90), bead, chamfer);
  }
}

} // namespace

MITCAD_PORT_TEST("7963", test_post_foot_with_its_seam_close_beside_the_rib);
MITCAD_PORT_TEST("7963", test_post_foot_over_a_low_rib);
MITCAD_PORT_TEST("7963", test_other_feet_over_what_stands_low_beside_them);
