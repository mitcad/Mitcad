// SPDX-License-Identifier: MIT
// Whether an edge is one point to OCCT (detail::one_point_edge, the
// dressup's short edges, mitcad#5650): a fillet tries OCCT's tighter
// tolerances again where an edge shorter than 0.001 that is not one point
// is selected or meets the selection (dressup.cpp's short_piece). A
// reported handle's replay left, where a rounding's piece past a groove's
// lip meets the handle's side, a closed edge 0.00000575 long at a vertex of
// tolerance 0.00177; before mitcad#5650 a closed edge never counted as one
// point, and the handle's outline rounding was tried again at the tight
// tolerances: 119 s in the OCCT lab, where the default build failed in 2 s.
// - a closed edge (a circle of radius 1e-6, 6.3e-6 long) at a vertex of
//   tolerance 1e-3: one point; at OCCT's default vertex tolerance 1e-7: not
//   one point;
// - a closed circle of radius 1: not one point;
// - an open edge 5e-4 long at its default vertex tolerances: not one
//   point; with its vertices' tolerances 3e-4 each (overlapping): one point
//   (mitcad#4507, as before).

#include <cstdio>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <TopExp.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "../src/one_point_edge.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::detail::one_point_edge;

TopoDS_Edge circle(double radius) {
  return BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(3, 4, 5), gp_Dir(0, 0, 1)), radius)).Edge();
}

// The edge's vertices' tolerances raised to `tolerance`.
void widen_vertices(const TopoDS_Edge& edge, double tolerance) {
  BRep_Builder builder;
  builder.UpdateVertex(TopExp::FirstVertex(edge), tolerance);
  builder.UpdateVertex(TopExp::LastVertex(edge), tolerance);
}

void test_closed_edges() {
  const TopoDS_Edge tiny = circle(1.0e-6);
  CHECK(TopExp::FirstVertex(tiny).IsSame(TopExp::LastVertex(tiny)));
  CHECK(BRep_Tool::Tolerance(TopExp::FirstVertex(tiny)) < 1.0e-6);
  CHECK(!one_point_edge(tiny));
  widen_vertices(tiny, 1.0e-3);
  CHECK(one_point_edge(tiny));
  const TopoDS_Edge round = circle(1.0);
  CHECK(!one_point_edge(round));
  widen_vertices(round, 1.0e-3);
  CHECK(!one_point_edge(round));
}

void test_open_edges() {
  const TopoDS_Edge piece = BRepBuilderAPI_MakeEdge(gp_Pnt(1, 2, 3), gp_Pnt(1.0005, 2, 3)).Edge();
  CHECK(!TopExp::FirstVertex(piece).IsSame(TopExp::LastVertex(piece)));
  CHECK(!one_point_edge(piece));
  widen_vertices(piece, 3.0e-4);
  CHECK(one_point_edge(piece));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(one_point_edge) {
  test::guarded("closed edges", test::test_closed_edges);
  test::guarded("open edges", test::test_open_edges);
  if (test::failures == 0) {
    std::puts("test_one_point_edge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
