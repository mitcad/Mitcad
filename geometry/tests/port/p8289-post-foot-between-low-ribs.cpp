// SPDX-License-Identifier: MIT
// Port patch 8289 (W-289): the foot of a round post rounded or chamfered where
// two or more ribs lower than the blend run into it, so that the foot is as many
// contours: the blend runs on over each rib.
//
// The reported body: a post of radius 10, 20 high, on a plate 60 x 60 x 5, and a
// rib 4 wide and 1 high on either side of it, along y. With 1.5 the blend reaches
// 0.5 higher than the ribs. It was not built. One rib is 7963's.
//
// The post's seam over a rib, midway between the ribs, and close beside one, where
// a short edge of the foot lies between them. Four ribs with the seam midway between
// two of them: there two of the four contours were dropped as lying on another.
//
// The boundary: ribs 0.01 lower than the blend, and of two ribs one as high as the
// blend, at which the blend ends.
//
// Other bodies: a cone, two low round pins (chamfered they need port patch 8305,
// for the walk past the foot's end, W-305), and a straight wall's
// foot over two ribs, which was not built rounded. Chamfered it was right before,
// one of its stretches dropped (4672), and stays so.
//
// Each result is one valid solid with the volume of the whole foot blended first
// and the ribs joined after it.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GeomAbs_CurveType.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

double radians(double degrees) { return degrees * std::acos(-1.0) / 180.0; }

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

// The z axis, a seam about it `seam` degrees from the x axis.
gp_Ax2 upright(double seam) {
  return gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(radians(seam)), std::sin(radians(seam)), 0));
}

TopoDS_Shape post_on_plate(double seam) {
  return on_plate(BRepPrimAPI_MakeCylinder(upright(seam), 10.0, 20.0).Shape());
}

// A tool along the x axis turned about the z axis.
TopoDS_Shape turned(const TopoDS_Shape& tool, double degrees) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), radians(degrees));
  return tool.Moved(TopLoc_Location(turn));
}

TopoDS_Shape rib(double at, double high) {
  return turned(BRepPrimAPI_MakeBox(gp_Pnt(9, -2, 0), 15, 4, high).Shape(), at);
}

TopoDS_Shape pin(double at) {
  const gp_Ax2 axes(gp_Pnt(11, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0));
  return turned(BRepPrimAPI_MakeCylinder(axes, 2.0, 1.0).Shape(), at);
}

// The edges of the post's foot, at the height 0 on the radius 10.
std::vector<TopoDS_Edge> post_foot(const TopoDS_Shape& body) {
  std::vector<TopoDS_Edge> foot;
  for (const TopoDS_Edge& edge : port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z()) < 1e-6; })) {
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() == GeomAbs_Circle && std::abs(curve.Circle().Radius() - 10.0) < 1e-6) {
      foot.push_back(edge);
    }
  }
  return foot;
}

// The edges of the wall's foot, on the line y 0, z 0.
std::vector<TopoDS_Edge> wall_foot(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Y()) < 1e-6 && std::abs(p.Z()) < 1e-6; });
}

using Foot = std::vector<TopoDS_Edge> (*)(const TopoDS_Shape&);

// The foot of `whole` with the tools joined to it, `edges` edges, blended by 1.5.
void check_foot(const char* what, const TopoDS_Shape& whole, const std::vector<TopoDS_Shape>& tools, bool chamfer,
                std::size_t edges, Foot foot_of = post_foot) {
  const auto blended = [&](const TopoDS_Shape& body) {
    return chamfer ? port::chamfered(body, foot_of(body), 1.5) : port::rounded(body, foot_of(body), 1.5);
  };
  TopoDS_Shape body  = whole;
  TopoDS_Shape exact = blended(whole);
  CHECK(port::valid(exact));
  for (const TopoDS_Shape& tool : tools) {
    body  = joined(body, tool);
    exact = exact.IsNull() ? exact : BRepAlgoAPI_Fuse(exact, tool).Shape();
  }
  CHECK(port::valid(body));
  if (!port::valid(body) || exact.IsNull()) {
    return;
  }
  CHECK(foot_of(body).size() == edges);
  const TopoDS_Shape result = blended(body);
  std::printf("%s, %s: %s\n", what, chamfer ? "chamfer" : "fillet", result.IsNull() ? "not built" : "built");
  CHECK(port::valid(result));
  if (result.IsNull()) {
    return;
  }
  const double wanted = port::volume_of(exact);
  const double volume = port::volume_of(result);
  std::printf("  volume %.6f of %.6f, %d faces\n", volume, wanted, port::count_of(result, TopAbs_FACE));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_SHELL) == 1);
  CHECK(std::abs(volume - wanted) <= 1e-3);
}

void test_post_foot_between_two_low_ribs() {
  for (const bool chamfer : {false, true}) {
    check_foot("the reported post", post_on_plate(90), {rib(90, 1), rib(-90, 1)}, chamfer, 2);
    check_foot("seam midway", post_on_plate(0), {rib(90, 1), rib(-90, 1)}, chamfer, 3);
    check_foot("seam beside a rib", post_on_plate(78.4), {rib(90, 1), rib(-90, 1)}, chamfer, 3);
    check_foot("0.01 lower than the blend", post_on_plate(0), {rib(90, 1.49), rib(-90, 1.49)}, chamfer, 3);
    check_foot("one as high as the blend", post_on_plate(0), {rib(90, 1), rib(-90, 1.5)}, chamfer, 3);
  }
}

void test_post_foot_between_four_low_ribs() {
  for (const bool chamfer : {false, true}) {
    check_foot("four ribs", post_on_plate(45), {rib(90, 1), rib(-90, 1), rib(180, 1), rib(0, 1)}, chamfer, 5);
  }
}

void test_other_feet_between_what_stands_low_beside_them() {
  const TopoDS_Shape cone = on_plate(BRepPrimAPI_MakeCone(upright(0), 10.0, 6.0, 20.0).Shape());
  const TopoDS_Shape wall = joined(BRepPrimAPI_MakeBox(gp_Pnt(-40, 0, -5), 80, 5, 25).Shape(),
                                   BRepPrimAPI_MakeBox(gp_Pnt(-40, -30, -5), 80, 30, 5).Shape());
  const auto wall_rib = [](double x) { return BRepPrimAPI_MakeBox(gp_Pnt(x, -20, 0), 4, 20, 1).Shape(); };
  for (const bool chamfer : {false, true}) {
    check_foot("a cone", cone, {rib(90, 1), rib(-90, 1)}, chamfer, 3);
    check_foot("a wall", wall, {wall_rib(-15), wall_rib(10)}, chamfer, 3, wall_foot);
    check_foot("two round pins", post_on_plate(0), {pin(90), pin(-90)}, chamfer, 3);
  }
}

} // namespace

MITCAD_PORT_TEST("8289", test_post_foot_between_two_low_ribs);
MITCAD_PORT_TEST("8289", test_post_foot_between_four_low_ribs);
MITCAD_PORT_TEST("8289", test_other_feet_between_what_stands_low_beside_them);
