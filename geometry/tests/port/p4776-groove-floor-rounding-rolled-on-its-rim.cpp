// SPDX-License-Identifier: MIT
// Port patch 4776: a blend rolling on an edge Er between faces Fref and B,
// walked on past the stripe's end with B as the walk's reference surface
// (the ball leaving Er for B, RolledCutToEnd), gives the walk's inverse
// function the ball's side on B from B's orientation, not from Fref's (only
// that side of Choix turned, the wall's side and the parity kept), where B
// bends away from the ball. The inverse reads that side against B's
// surface; where Fref's and B's surface normals point opposite ways
// relative to the solid, it sought the ball inside B, the point where the
// ball leaves Er was not found and the rounding came out as an open shell
// (mitcad#4776). Where B is flat or bends round the ball the side stays as
// it was (a groove's end cap below a block's top, a pocket's floor inside a
// round wall: geometry.dressup_groove_end, geometry.fillet_strip_rim).
//
// A handle (a cylinder of radius 8, z 1..30) with a crescent groove cut
// from above down to z = 5: the inside of a circle of radius 5.5 whose
// centre lies 12 from the axis. The groove's floor is a lens at most 1.5
// wide ending in two points on the handle's side. Its edge with the groove's
// wall (an arc of 66.7 degrees) is rounded with 2: the ball is wider than
// the floor and rolls on the floor's outer edge, taking the floor away, and
// past the points where its contact on the wall reaches the groove's lips it
// rolls on until it touches the handle's side.
// - The groove's cylinder made upwards (its floor's plane facing up, as the
//   handle side's normal faces out): one valid solid of 7 faces (the
//   rounding and a piece at each end), 3.46 added about the floor (a ball
//   rolling on the floor's rim all along, by sections, gives 3.23; the ends
//   add the rest).
// - Made downwards, as a cut extruded down from the top makes it (the
//   floor's plane facing down, reversed in the solid): before the patch the
//   ends were not made (5 faces, not valid); now as upwards.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// The handle with its groove; `downwards`: the groove's cylinder with its
// axis down from z = 40 (turned half round about the line x = 0, z = 22.5).
TopoDS_Shape grooved(bool downwards) {
  const gp_Dir       up(0.0, 0.0, 1.0);
  const TopoDS_Shape handle = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 1.0), up), 8.0, 29.0).Shape();
  const gp_Ax2       axis   = downwards ? gp_Ax2(gp_Pnt(0.0, 12.0, 40.0), up.Reversed(), gp_Dir(-1.0, 0.0, 0.0))
                                        : gp_Ax2(gp_Pnt(0.0, 12.0, 5.0), up, gp_Dir(1.0, 0.0, 0.0));
  const TopoDS_Shape groove = BRepPrimAPI_MakeCylinder(axis, 5.5, 35.0).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Cut(handle, groove).Shape());
  unify.Build();
  return unify.Shape();
}

// The volume within the box about the groove's floor (x -4..4, y 5..9,
// z 4.5..8).
double volume_about_the_floor(const TopoDS_Shape& shape) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-4.0, 5.0, 4.5), 8.0, 4.0, 3.5).Shape();
  return port::volume_of(BRepAlgoAPI_Common(shape, box).Shape());
}

void check_floor_rounding(const char* what, bool downwards) {
  const TopoDS_Shape body = grooved(downwards);
  CHECK(port::valid(body));
  // The floor's edge with the wall: at z = 5, its middle at (0, 6.5, 5).
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [](const gp_Pnt& mid) {
    return std::abs(mid.X()) < 1e-4 && std::abs(mid.Y() - 6.5) < 1e-4 && std::abs(mid.Z() - 5.0) < 1e-4;
  });
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  const TopoDS_Shape result = port::rounded(body, edges, 2.0);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("%s: %s\n", what, ok ? "one valid solid" : "not one valid solid");
  CHECK(ok);
  if (!ok) {
    return;
  }
  const double added = volume_about_the_floor(result) - volume_about_the_floor(body);
  std::printf("%s: %d faces (expected 7), %.4f added about the floor (expected 3.46)\n", what,
              port::count_of(result, TopAbs_FACE), added);
  CHECK(port::count_of(result, TopAbs_FACE) == 7);
  CHECK(std::abs(added - 3.462) <= 5e-3);
}

void test_groove_floor_rounding_rolled_on_its_rim() {
  check_floor_rounding("the groove made upwards", false);
  check_floor_rounding("the groove made downwards", true);
}

} // namespace

MITCAD_PORT_TEST("4776", test_groove_floor_rounding_rolled_on_its_rim);
