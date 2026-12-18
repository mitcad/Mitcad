// SPDX-License-Identifier: MIT
// Port patch 4672: the chamfer of a wall's foot whose edge is broken by
// ribs lower than the chamfer is wide. Each stretch's analytic chamfer runs
// on along the wall over the ribs and the other stretches, up to the faces
// that close it; two stretches chamfered at once made two such blends over
// the whole wall, one over the other. A stretch whose blend lies on
// another's (the same two faces, the same contact on the wall, its contact
// on the plate on the other's surface) is now dropped, as coincident blends
// were (mitcad#4672).
//
// A plate 180 x 90 (z 0..2), a wall along y 88..90 up to z 30, ribs 15.5
// wide and 2 high (z 2..4) from y 29 to the wall. The wall's foot on the
// plate is chamfered 3 both ways (the edges given as MitCad gives them:
// the contours stopped at turns, tangent edges taken): the bevel's plane
// runs from y 85 on the plate to z 5 on the wall, past the ribs' tops, so
// over each rib it goes on as a strip 1 wide above the rib (4.5 mm2 of
// section along the plate, 0.5 over a rib).
// - One rib in the middle, the foot running out at the plate's ends: the
//   two stretches (81.75 and 82.75 long) chamfered one at a time and both
//   at once, each 748 added (4.5 x 164.5 + 0.5 x 15.5), 13 faces. Before
//   the patch both at once failed.
// - Three ribs, the end ones against gussets at the plate's ends that close
//   the chamfer (the stored design's layout): the stretches between the
//   ribs (64.25 each), each alone and both at once 601.5 added
//   (4.5 x 128.5 + 0.5 x 15.5 x 3), 25 faces. Before, both at once failed.
//
// Only open contact lines: a disc (radius 20, z 0..10) with three notches
// 4 wide and 3 deep through its rim at 45, 165 and 285 degrees, its top
// outline arcs of one circle between the same cylinder and plane (three
// stretches between the notches, each its own stripe, each across one of
// the axes' directions; the cylinder's seam at 0 degrees splits the one
// from 285 to 405 into two tangent arcs: four arcs) and the notches' nine
// lines, 13 edges. Every top edge chamfered 1 at once: one valid solid
// with a cone for each arc (4 cones, 76.3453 removed in the bundle check
// of 16.12.2026). The
// first form of the patch could take the arcs' contacts, whose range is
// ambiguous across the circle's seam, as lying on each other's cone and
// drop stripes; their neighbours then could not end alone at the vertices
// left (a reported design's chamfer of a face's outline of 25 edges,
// refused).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <NCollection_Map.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

// The chamfer as MitCad builds it (geometry/src/dressup.cpp, bevel): the
// contours stopped where the given edges turn, edges between faces meeting
// tangentially taken, each edge at distance d on both faces.
TopoDS_Shape chamfered(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double d) {
  BRepFilletAPI_MakeChamfer chamfer(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  chamfer.StopChainsAtTurns(given);
  chamfer.SetTangentEdges(true);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(d, edge);
    }
  }
  return port::built(chamfer, "chamfer");
}

TopoDS_Shape box(double x, double y, double z, double dx, double dy, double dz) {
  return BRepPrimAPI_MakeBox(gp_Pnt(x, y, z), dx, dy, dz).Shape();
}

// The plate, the wall, ribs 15.5 wide starting at the given x and, with
// `gussets`, the gussets at the plate's ends (x 0..2 and 177..180).
TopoDS_Shape body(const std::vector<double>& ribs, bool gussets) {
  const TopoDS_Shape plate = box(0.0, 0.0, 0.0, 180.0, 90.0, 2.0);
  TopoDS_Shape       shape = BRepAlgoAPI_Fuse(plate, box(0.0, 88.0, 2.0, 180.0, 2.0, 28.0)).Shape();
  for (const double x : ribs) {
    shape = BRepAlgoAPI_Fuse(shape, box(x, 29.0, 2.0, 15.5, 59.0, 2.0)).Shape();
  }
  if (gussets) {
    shape = BRepAlgoAPI_Fuse(shape, box(0.0, 58.0, 2.0, 2.0, 30.0, 28.0)).Shape();
    shape = BRepAlgoAPI_Fuse(shape, box(177.0, 58.0, 2.0, 3.0, 30.0, 28.0)).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(shape);
  unify.Build();
  return unify.Shape();
}

// The wall's foot: the edges on the line y 88, z 2.
std::vector<TopoDS_Edge> foot(const TopoDS_Shape& shape) {
  return port::edges_where(shape, [](const gp_Pnt& mid) {
    return std::abs(mid.Y() - 88.0) < 1e-6 && std::abs(mid.Z() - 2.0) < 1e-6;
  });
}

void check_chamfered(const char* what, const TopoDS_Shape& shape, const std::vector<TopoDS_Edge>& edges, int faces,
                     double added) {
  const TopoDS_Shape result = chamfered(shape, edges, 3.0);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("%s: %s\n", what, ok ? "one valid solid" : "not one valid solid");
  CHECK(ok);
  if (!ok) {
    return;
  }
  const double change = port::volume_of(result) - port::volume_of(shape);
  std::printf("%s: %d faces (expected %d), %.4f added (expected %.4f)\n", what, port::count_of(result, TopAbs_FACE),
              faces, change, added);
  CHECK(port::count_of(result, TopAbs_FACE) == faces);
  CHECK(std::abs(change - added) <= 1e-3);
}

void test_wall_foot_chamfer_run_on_over_low_ribs() {
  const TopoDS_Shape mid = body({81.75}, false);
  CHECK(port::valid(mid));
  const std::vector<TopoDS_Edge> midFoot = foot(mid);
  CHECK(midFoot.size() == 2);
  if (midFoot.size() == 2) {
    check_chamfered("one rib, the first stretch", mid, {midFoot[0]}, 13, 748.0);
    check_chamfered("one rib, the second stretch", mid, {midFoot[1]}, 13, 748.0);
    check_chamfered("one rib, both stretches", mid, midFoot, 13, 748.0);
  }
  const TopoDS_Shape full = body({2.0, 81.75, 161.5}, true);
  CHECK(port::valid(full));
  const std::vector<TopoDS_Edge> fullFoot = foot(full);
  CHECK(fullFoot.size() == 2);
  if (fullFoot.size() == 2) {
    check_chamfered("three ribs, the first stretch", full, {fullFoot[0]}, 25, 601.5);
    check_chamfered("three ribs, the second stretch", full, {fullFoot[1]}, 25, 601.5);
    check_chamfered("three ribs, both stretches", full, fullFoot, 25, 601.5);
  }
}

// The disc with three notches through its rim, unified.
TopoDS_Shape notched_disc() {
  const double pi    = std::acos(-1.0);
  TopoDS_Shape shape = BRepPrimAPI_MakeCylinder(20.0, 10.0).Shape();
  for (const double degrees : {45.0, 165.0, 285.0}) {
    gp_Trsf turn;
    turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), degrees * pi / 180.0);
    const TopoDS_Shape notch = BRepBuilderAPI_Transform(box(15.0, -2.0, 7.0, 10.0, 4.0, 3.0), turn, true).Shape();
    shape                    = BRepAlgoAPI_Cut(shape, notch).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(shape);
  unify.Build();
  return unify.Shape();
}

int count_of_kind(const TopoDS_Shape& shape, GeomAbs_SurfaceType kind) {
  int count = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == kind) {
      ++count;
    }
  }
  return count;
}

void test_arcs_of_one_circle_chamfered_at_once() {
  const TopoDS_Shape disc = notched_disc();
  CHECK(port::valid(disc));
  const std::vector<TopoDS_Edge> top =
      port::edges_where(disc, [](const gp_Pnt& mid) { return std::abs(mid.Z() - 10.0) < 1e-6; });
  int arcs = 0;
  for (const TopoDS_Edge& edge : top) {
    if (BRepAdaptor_Curve(edge).GetType() == GeomAbs_Circle) {
      ++arcs;
    }
  }
  std::printf("notched disc: %d top edges (expected 13), %d arcs (expected 4)\n", static_cast<int>(top.size()), arcs);
  CHECK(top.size() == 13);
  CHECK(arcs == 4);
  const TopoDS_Shape result = chamfered(disc, top, 1.0);
  const bool         ok     = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  std::printf("notched disc, every top edge: %s\n", ok ? "one valid solid" : "not one valid solid");
  CHECK(ok);
  if (!ok) {
    return;
  }
  const int cones = count_of_kind(result, GeomAbs_Cone);
  std::printf("notched disc, every top edge: %d cones (expected 4), %.4f removed\n", cones,
              port::volume_of(disc) - port::volume_of(result));
  CHECK(cones == 4);
  CHECK(std::abs(port::volume_of(disc) - port::volume_of(result) - 76.3453) <= 1e-3);
}

} // namespace

MITCAD_PORT_TEST("4672", test_wall_foot_chamfer_run_on_over_low_ribs);
MITCAD_PORT_TEST("4672", test_arcs_of_one_circle_chamfered_at_once);
