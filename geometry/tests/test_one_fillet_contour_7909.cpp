// SPDX-License-Identifier: MIT
// Whether a fillet of any one of some edges is the fillet of them all
// (one_fillet_contour, mitcad#7909), so that a failed one's edges need not be
// tried one at a time:
// - the top edges on both sides of a rounded corner, and the corner's arc
//   between them: one contour from each;
// - the top front edges of a block and of a wedge beside it whose front
//   slopes: one chain, but the geometry kernel's contour stops between them,
//   where more sharp edges meet, so that one may be rounded without the other;
// - two edges at a sharp corner, one edge alone and an edge the body lacks.

#include <algorithm>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "bundled_test.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/tangent_chain.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The edge between two points, by name; empty for none.
std::string edge_between(const Shape& body, const gp_Pnt& p, const gp_Pnt& q) {
  for (int i = 0; i < body.edge_count(); ++i) {
    const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(body.edge(i)));
    const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(body.edge(i)));
    if ((a.Distance(p) < 1e-6 && b.Distance(q) < 1e-6) || (a.Distance(q) < 1e-6 && b.Distance(p) < 1e-6)) {
      return body.edge_name(i);
    }
  }
  return std::string();
}

void test_round_a_rounded_corner() {
  // A block 60 x 40 x 20, its vertical edge at the origin rounded by 5.
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(60, 40, 20)).Shape();
  const ShapePtr block = import_body(box, "F1", 0);
  const std::string sharp_front = edge_between(*block, gp_Pnt(0, 0, 20), gp_Pnt(60, 0, 20));
  const std::string sharp_left = edge_between(*block, gp_Pnt(0, 0, 20), gp_Pnt(0, 40, 20));
  const std::string corner = edge_between(*block, gp_Pnt(0, 0, 0), gp_Pnt(0, 0, 20));
  CHECK(!sharp_front.empty() && !sharp_left.empty() && !corner.empty());
  if (sharp_front.empty() || sharp_left.empty() || corner.empty()) {
    return;
  }
  CHECK(!one_fillet_contour(*block, {sharp_front, sharp_left}));

  const ShapePtr rounded = fillet("F3", *block, {corner}, 5);
  const std::string front = edge_between(*rounded, gp_Pnt(5, 0, 20), gp_Pnt(60, 0, 20));
  const std::string left = edge_between(*rounded, gp_Pnt(0, 5, 20), gp_Pnt(0, 40, 20));
  const std::string right = edge_between(*rounded, gp_Pnt(60, 0, 20), gp_Pnt(60, 40, 20));
  CHECK(!front.empty() && !left.empty() && !right.empty());
  if (front.empty() || left.empty() || right.empty()) {
    return;
  }
  CHECK(one_fillet_contour(*rounded, {front, left}));
  CHECK(one_fillet_contour(*rounded, {left, front}));
  for (const std::vector<int>& chain : edge_tangent_chains(*rounded)) {
    std::vector<std::string> names;
    for (const int e : chain) {
      names.push_back(rounded->edge_name(e));
    }
    CHECK(names.size() == 3);
    CHECK(one_fillet_contour(*rounded, names));
  }
  // (One edge, twice too; one of another chain; one the body lacks.)
  CHECK(!one_fillet_contour(*rounded, {front}));
  CHECK(!one_fillet_contour(*rounded, {front, front}));
  CHECK(!one_fillet_contour(*rounded, {front, left, right}));
  CHECK(!one_fillet_contour(*rounded, {front, corner}));
}

void test_a_chain_the_kernel_stops_in() {
  // (The body of test_dressup.cpp's own tangent chains, mitcad#224.)
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(5, 10, 10)).Shape();
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(5, -3, 0), gp_Pnt(5, 10, 0), gp_Pnt(5, 10, 10), gp_Pnt(5, 0, 10), true);
  const TopoDS_Shape wedge =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(5, 0, 0)).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(box, wedge).Shape(), true, true, true);
  unify.Build();
  const ShapePtr body = import_body(unify.Shape(), "F1", 0);
  const std::string left = edge_between(*body, gp_Pnt(0, 0, 10), gp_Pnt(5, 0, 10));
  const std::string right = edge_between(*body, gp_Pnt(5, 0, 10), gp_Pnt(10, 0, 10));
  CHECK(!left.empty() && !right.empty());
  if (left.empty() || right.empty()) {
    return;
  }
  const std::vector<std::vector<int>> chains = edge_tangent_chains(*body);
  const int e = body->find_edges(left).front();
  const int o = body->find_edges(right).front();
  CHECK(std::any_of(chains.begin(), chains.end(), [&](const std::vector<int>& chain) {
    return std::count(chain.begin(), chain.end(), e) == 1 && std::count(chain.begin(), chain.end(), o) == 1;
  }));
  CHECK(!one_fillet_contour(*body, {left, right}));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(one_fillet_contour_7909) {
  test::guarded("round a rounded corner", [] { test::test_round_a_rounded_corner(); });
  test::guarded("a chain the kernel stops in", [] { test::test_a_chain_the_kernel_stops_in(); });
  if (test::failures == 0) {
    std::puts("test_one_fillet_contour_7909: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
