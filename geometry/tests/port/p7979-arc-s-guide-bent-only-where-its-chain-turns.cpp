// SPDX-License-Identifier: MIT
// Port patch 7979: a chamfer round a closed chain whose guide is an ellipse's
// arc, where port patch 7267 bent the guide's ends too sharply for the chamfer.
//
// - The rim of a block whose corners are rounded about leaning axes, 16 tangent
//   edges chamfered at once by 0.6: the walls' analytic pieces end off the
//   corners' arcs. Not valid; right before 7267.
// - A hole's mouth across a ridge of 3 degrees, both edges chamfered at once by
//   1: not valid; before 7267 23.01 mm3 were taken away where 26.18 belong.
// - The same mouth on either side of the patch's limits (mitcad#7956), which are
//   derived in its header.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeSolid.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_Map.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kDegree = 0.017453292519943295;
constexpr double kHole   = 8.0;
constexpr double kOuter  = 44.0;

// What the edges' chamfer takes away, the edges selected as MitCad does; 0
// where it gives no one valid closed solid.
double taken(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double size) {
  CHECK(!edges.empty());
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  chamfer.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(size, edge);
    }
  }
  const TopoDS_Shape shape = port::built(chamfer, "chamfer");
  const bool         ok    = port::valid(shape) && port::count_of(shape, TopAbs_SOLID) == 1;
  CHECK(ok);
  if (!ok) {
    return 0.0;
  }
  CHECK(port::max_tolerance(shape) < 0.02);
  return port::volume_of(body) - port::volume_of(shape);
}

// A block 20 high, eight walls round it: upright ones at x and y = +-20, and
// between them leaning ones, the upright ones' half width 10 at z = 0 and less
// by `drop` at z = 20. The eight corners are rounded by `radius`: cylinders that
// lean along the upright walls, whose rims are arcs of ellipses.
TopoDS_Shape leaning_block(double drop, double radius) {
  std::vector<gp_Pnt> corners[2];
  for (int k = 0; k < 2; ++k) {
    const double z = k == 0 ? -5.0 : 25.0;
    const double h = 10.0 - drop * z / 20.0;
    corners[k]     = {gp_Pnt(20.0, -h, z),  gp_Pnt(20.0, h, z),  gp_Pnt(h, 20.0, z),   gp_Pnt(-h, 20.0, z),
                      gp_Pnt(-20.0, h, z), gp_Pnt(-20.0, -h, z), gp_Pnt(-h, -20.0, z), gp_Pnt(h, -20.0, z)};
  }
  BRepBuilderAPI_Sewing sewing(1e-6);
  const auto            add = [&sewing](const std::vector<gp_Pnt>& points) {
    BRepBuilderAPI_MakePolygon outline;
    for (const gp_Pnt& point : points) {
      outline.Add(point);
    }
    outline.Close();
    sewing.Add(BRepBuilderAPI_MakeFace(outline.Wire(), true).Shape());
  };
  add(corners[0]);
  add(corners[1]);
  for (std::size_t i = 0; i < 8; ++i) {
    const std::size_t next = (i + 1) % 8;
    add({corners[0][i], corners[0][next], corners[1][next], corners[1][i]});
  }
  sewing.Perform();
  const TopoDS_Shape shell = sewing.SewedShape();
  CHECK(!shell.IsNull() && shell.ShapeType() == TopAbs_SHELL);
  if (shell.IsNull() || shell.ShapeType() != TopAbs_SHELL) {
    return TopoDS_Shape();
  }
  TopoDS_Solid block = BRepBuilderAPI_MakeSolid(TopoDS::Shell(shell)).Solid();
  BRepLib::OrientClosedSolid(block);
  const std::vector<TopoDS_Edge> upright =
    port::edges_where(block, [](const gp_Pnt& mid) { return std::abs(mid.Z() - 10.0) < 1e-6; });
  CHECK(upright.size() == 8);
  const TopoDS_Shape rounded = port::rounded(block, upright, radius);
  CHECK(!rounded.IsNull());
  if (rounded.IsNull()) {
    return TopoDS_Shape();
  }
  // (Its ends cut flat again by planes: exact ellipses.)
  const TopoDS_Shape between =
    BRepPrimAPI_MakeBox(gp_Pnt(-50.0, -50.0, 0.0), gp_Pnt(50.0, 50.0, 20.0)).Shape();
  return BRepAlgoAPI_Common(rounded, between).Shape();
}

// The rim at z chamfered. A right angled section of size * size / 2 goes round
// the rim, its centroid size / 3 inside; at the walls that lean by 8 degrees it
// is 1 percent smaller.
void check_leaning_rim(double drop, double radius, double z, double size) {
  const TopoDS_Shape body = leaning_block(drop, radius);
  if (body.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> rim =
    port::edges_where(body, [z](const gp_Pnt& mid) { return std::abs(mid.Z() - z) < 1e-6; });
  CHECK(rim.size() == 16);
  double length = 0.0;
  for (const TopoDS_Edge& edge : rim) {
    GProp_GProps props;
    BRepGProp::LinearProperties(edge, props);
    length += props.Mass();
  }
  const double expected = 0.5 * size * size * (length - 360.0 * kDegree * size / 3.0);
  const double removed  = taken(body, rim, size);
  std::printf("the rim at z = %g of a block with corners of %g leaning by %g, chamfered by %g: %.6f taken away, "
              "%.6f belong\n",
              z, radius, drop, size, removed, expected);
  CHECK(std::abs(removed - expected) <= 0.01 * expected);
}

// The walls' analytic pieces run up to 0.1 past the arcs they are tangent to.
void test_rim_round_leaning_corners_chamfered() {
  check_leaning_rim(4.0, 5.0, 0.0, 0.6);
  check_leaning_rim(4.0, 5.0, 20.0, 0.6);
}

// A block whose top falls from a ridge along x by `slope` degrees at y > 0 and
// is flat at y < 0, a hole down through the ridge, its seam in it. A valley for a
// slope below 0.
TopoDS_Shape hole_in_ridge(double slope) {
  const double               fall = kOuter * std::tan(slope * kDegree);
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-kOuter, 0.0, 0.0));
  outline.Add(gp_Pnt(-kOuter, kOuter, -fall));
  outline.Add(gp_Pnt(-kOuter, kOuter, 40.0));
  outline.Add(gp_Pnt(-kOuter, -kOuter, 40.0));
  outline.Add(gp_Pnt(-kOuter, -kOuter, 0.0));
  outline.Close();
  const TopoDS_Shape over =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Shape(), gp_Vec(2.0 * kOuter, 0.0, 0.0)).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -30.0, -35.0), gp_Pnt(30.0, 30.0, 20.0)).Shape();
  const gp_Ax2       axis(gp_Pnt(0.0, 0.0, -40.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0));
  const TopoDS_Shape hole = BRepPrimAPI_MakeCylinder(axis, kHole, 80.0).Shape();
  return BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(block, over).Shape(), hole).Shape();
}

// The mouth across a ridge, against a flat one's bevel: a section of
// size * size / 2 round the hole, its centroid size / 3 outside it.
void check_ridge(double slope, double size, double within = 0.005) {
  const TopoDS_Shape             body  = hole_in_ridge(slope);
  const std::vector<TopoDS_Edge> mouth = port::edges_where(body, [slope](const gp_Pnt& mid) {
    const double top = mid.Y() > 0.0 ? -mid.Y() * std::tan(slope * kDegree) : 0.0;
    return std::abs(std::hypot(mid.X(), mid.Y()) - kHole) < 1e-4 && std::abs(mid.Z() - top) < 1e-4;
  });
  CHECK(mouth.size() == 2);
  const double expected = 0.5 * size * size * 360.0 * kDegree * (kHole + size / 3.0);
  const double removed  = taken(body, mouth, size);
  std::printf("the mouth across a ridge of 0 and %g degrees chamfered by %g: %.6f taken away, a flat one %.6f\n",
              slope, size, removed, expected);
  CHECK(std::abs(removed - expected) <= within * expected);
}

void test_mouth_across_a_straight_ridge_chamfered() {
  check_ridge(3.0, 1.0);
  check_ridge(5.0, 4.0);
}

// On either side of 0.001 radians, 0.0573 degrees, below which the edges counted
// as tangent and the whole guide was led to the flat side's bevel: 0.06 too much
// taken away in a valley, too little across a ridge. (On either side of the limit
// now, 0.00001, nothing differs.)
void test_mouth_across_a_hardly_sloping_ridge_chamfered() {
  for (const double slope : {0.055, 0.06, -0.055, -0.06}) {
    check_ridge(slope, 1.0, 0.0004);
  }
}

// The bend at the guide's ends gets longer than three fifths of the chamfer's
// distance from 4.3 degrees on.
void test_mouth_whose_bend_starts_to_grow() {
  check_ridge(4.2, 1.0);
  check_ridge(4.4, 1.0);
}

// The bend was lengthened for the contact on the top, which lies on the outer
// side of the guide: up to half the guide from 6.4 on, and not at all from the
// hole's radius on, where the volume jumped: 1582.2 taken away by 7 and 2134.5 by 8
// where 1589.6 and about 2143 belong.
void test_wide_chamfer_across_a_ridge() {
  for (const double size : {6.2, 6.4, 7.0, 8.0, 8.1}) {
    check_ridge(3.0, size, 0.002);
  }
}

} // namespace

MITCAD_PORT_TEST("7979", test_rim_round_leaning_corners_chamfered);
MITCAD_PORT_TEST("7979", test_mouth_across_a_straight_ridge_chamfered);
MITCAD_PORT_TEST("7979", test_mouth_across_a_hardly_sloping_ridge_chamfered);
MITCAD_PORT_TEST("7979", test_mouth_whose_bend_starts_to_grow);
MITCAD_PORT_TEST("7979", test_wide_chamfer_across_a_ridge);
