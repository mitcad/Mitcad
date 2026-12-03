// SPDX-License-Identifier: MIT
// Port patch 2972: a contour stops at the end of an edge given to
// StopChainsAtEndsOf, also where the next edge continues it tangentially,
// and the rounding ends there, cut by the face beyond (mitcad#2972).
//
// A block 30 x 20 x 10 with its four vertical edges rounded 1.3: its
// bottom edges and the corners' arcs make one tangent loop. The bottom edge
// at x = x0 rounded alone with the contours stopped at turns and at that
// edge's ends: one contour of one edge, the rounding cut at both ends by
// the corner roundings, which are tangent to the side x = x0 there. The
// result is the rounded block less the rounding's corner region (the
// corner square less the rounding's circle) carried along the edge past
// both vertices: 0.5 at the origin and 1 m from it, and 0.000025 1 m from
// it (a valid solid of eleven faces). Without the option the contour runs
// round the whole loop, as before.

#include <cmath>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <NCollection_Map.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

// The block from (x0, x0, x0), its vertical edges rounded 1.3.
TopoDS_Shape rounded_block(double x0) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(x0, x0, x0), gp_Pnt(x0 + 30, x0 + 20, x0 + 10)).Shape();
  const std::vector<TopoDS_Edge> vertical = port::edges_where(block, [x0](const gp_Pnt& m) {
    return std::abs(m.Z() - (x0 + 5)) < 1e-6;
  });
  CHECK(vertical.size() == 4);
  return port::rounded(block, vertical, 1.3);
}

// The bottom edge at x = x0 of the rounded block.
TopoDS_Edge bottom_edge(const TopoDS_Shape& body, double x0) {
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [x0](const gp_Pnt& m) {
    return m.Distance(gp_Pnt(x0, x0 + 10, x0)) < 1e-6;
  });
  return edges.size() == 1 ? edges.front() : TopoDS_Edge();
}

// The edge rounded with r, its contour stopped at its ends (with the
// option) or as OCCT chains it (without); null when it fails.
TopoDS_Shape rounded_alone(const TopoDS_Shape& body, const TopoDS_Edge& edge, double r, bool stop, int* edges) {
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  given.Add(edge);
  BRepFilletAPI_MakeFillet fillet(body);
  fillet.StopChainsAtTurns(given);
  if (stop) {
    fillet.StopChainsAtEndsOf(given);
  }
  fillet.Add(r, edge);
  *edges = fillet.NbContours() == 1 ? fillet.NbEdges(1) : -1;
  return port::built(fillet, "fillet");
}

void check_ends_at_the_corners(double x0, double r) {
  const TopoDS_Shape body = rounded_block(x0);
  const TopoDS_Edge  edge = bottom_edge(body, x0);
  CHECK(!edge.IsNull());
  if (edge.IsNull()) {
    return;
  }
  int                edges  = 0;
  const TopoDS_Shape result = rounded_alone(body, edge, r, true, &edges);
  CHECK(edges == 1);
  CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
  if (!port::valid(result)) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_FACE) == 11);
  if (r < 1e-3) {
    return; // (the exact region's boolean is not made at this size)
  }
  const TopoDS_Shape square = BRepPrimAPI_MakeBox(gp_Pnt(x0, x0 - 1, x0), gp_Pnt(x0 + r, x0 + 21, x0 + r)).Shape();
  const TopoDS_Shape circle =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x0 + r, x0 - 1, x0 + r), gp_Dir(0, 1, 0)), r, 22).Shape();
  const TopoDS_Shape corner = BRepAlgoAPI_Cut(square, circle).Shape();
  const double       exact  = port::volume_of(body) - port::volume_of(BRepAlgoAPI_Cut(body, corner).Shape());
  const double       taken  = port::volume_of(body) - port::volume_of(result);
  std::printf("rounding %g at %g: taken %.9f, exact %.9f\n", r, x0, taken, exact);
  CHECK_NEAR_TOL(taken, exact, 1e-4);
}

void test_rounding_ends_at_the_corners() {
  check_ends_at_the_corners(0.0, 0.5);
}

void test_rounding_ends_at_the_corners_far_from_the_origin() {
  check_ends_at_the_corners(1000.0, 0.5);
}

void test_tiny_rounding_ends_at_the_corners_far_from_the_origin() {
  check_ends_at_the_corners(1000.0, 0.000025);
}

// Without the option the contour runs round the whole loop: four lines
// and four arcs.
void test_without_the_option_the_contour_runs_round() {
  const TopoDS_Shape body = rounded_block(0.0);
  const TopoDS_Edge  edge = bottom_edge(body, 0.0);
  if (edge.IsNull()) {
    CHECK(false);
    return;
  }
  int edges = 0;
  rounded_alone(body, edge, 0.5, false, &edges);
  CHECK(edges == 8);
}

// A slot's rounded ends bend round the void, not the material: the contour
// of one straight edge of its top rim does not stop there (a cut by the
// end's wall would groove the plate) and runs round the whole rim, four
// edges, as without the option.
void test_slot_rim_contour_runs_round() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(40, 30, 10)).Shape();
  const TopoDS_Shape middle = BRepPrimAPI_MakeBox(gp_Pnt(10, 10, -1), gp_Pnt(30, 20, 11)).Shape();
  const TopoDS_Shape end1 = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10, 15, -1), gp_Dir(0, 0, 1)), 5, 12).Shape();
  const TopoDS_Shape end2 = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(30, 15, -1), gp_Dir(0, 0, 1)), 5, 12).Shape();
  const TopoDS_Shape slot = BRepAlgoAPI_Fuse(BRepAlgoAPI_Fuse(middle, end1).Shape(), end2).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Cut(plate, slot).Shape(), true, true, true);
  unify.Build();
  const TopoDS_Shape             body  = unify.Shape();
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [](const gp_Pnt& m) {
    return m.Distance(gp_Pnt(20, 20, 10)) < 1e-6;
  });
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  int                edges_in_contour = 0;
  const TopoDS_Shape result           = rounded_alone(body, edges.front(), 1.0, true, &edges_in_contour);
  CHECK(edges_in_contour == 4);
  CHECK(port::valid(result));
}

} // namespace

MITCAD_PORT_TEST("2972", test_slot_rim_contour_runs_round);
MITCAD_PORT_TEST("2972", test_rounding_ends_at_the_corners);
MITCAD_PORT_TEST("2972", test_rounding_ends_at_the_corners_far_from_the_origin);
MITCAD_PORT_TEST("2972", test_tiny_rounding_ends_at_the_corners_far_from_the_origin);
MITCAD_PORT_TEST("2972", test_without_the_option_the_contour_runs_round);
