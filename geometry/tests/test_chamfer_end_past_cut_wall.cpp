// SPDX-License-Identifier: MIT
// MitCad's chamfer of an edge whose loop a hole breaks, the bevel wider than
// the hole reaches into the top (mitcad#3972): a block 60 x 40 x 25 whose
// +y top edge a hole of 3.2 breaks (reaching 1.8 into the top), the edge
// from the block's corner up to the hole chamfered. With port patch 3972
// the kernel refuses the end at the hole, and the message says why in
// words: the hole's wall cannot end the bevel. Narrower than the hole
// reaches, the same chamfer builds.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using mitcad::geometry::ChamferSet;
using mitcad::geometry::Shape;

// The block less the hole, its faces named.
Shape holed_block() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-30, -20, 0), 60, 40, 25).Shape();
  const TopoDS_Shape drill =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 19.8, 12.5), gp::DZ(), gp::DX()), 1.6, 12.5).Shape();
  const TopoDS_Shape occt = BRepAlgoAPI_Cut(block, drill).Shape();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(occt, TopAbs_FACE, faces);
  std::vector<Shape::NamedFace> named;
  for (int i = 1; i <= faces.Extent(); ++i) {
    named.push_back({faces(i), {"F1:f" + std::to_string(i)}});
  }
  return Shape(occt, named);
}

// The name of the top's +y edge from the block's corner to the hole.
std::string edge_to_the_hole(const Shape& body) {
  for (TopExp_Explorer ex(body.occt(), TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge& e = TopoDS::Edge(ex.Current());
    const gp_Pnt p = BRep_Tool::Pnt(TopExp::FirstVertex(e)), q = BRep_Tool::Pnt(TopExp::LastVertex(e));
    const auto at = [](const gp_Pnt& a, double x) { return a.Distance(gp_Pnt(x, 20, 25)) < 1e-6; };
    if ((at(p, -30) && std::abs(q.Y() - 20) < 1e-6 && std::abs(q.Z() - 25) < 1e-6 && q.X() < 0) ||
        (at(q, -30) && std::abs(p.Y() - 20) < 1e-6 && std::abs(p.Z() - 25) < 1e-6 && p.X() < 0)) {
      return body.edge_name(body.edge_index(e));
    }
  }
  return std::string();
}

void test_bevel_wider_than_the_hole_reaches() {
  const Shape body = holed_block();
  const std::string edge = edge_to_the_hole(body);
  CHECK(!edge.empty());
  ChamferSet set;
  set.edges = {edge};
  set.spec.distance = 3.2;
  try {
    const auto result = mitcad::geometry::chamfer("F2", body, {set});
    std::printf("the wide bevel built: valid %d\n", BRepCheck_Analyzer(result->occt()).IsValid() ? 1 : 0);
    CHECK(false);
  } catch (const std::exception& error) {
    const std::string message = error.what();
    std::printf("the wide bevel: %s\n", message.c_str());
    CHECK(message.find("the cut's wall cannot end it") != std::string::npos);
  }
}

void test_bevel_narrower_than_the_hole_reaches() {
  const Shape body = holed_block();
  const std::string edge = edge_to_the_hole(body);
  CHECK(!edge.empty());
  ChamferSet set;
  set.edges = {edge};
  set.spec.distance = 1.0;
  try {
    const auto result = mitcad::geometry::chamfer("F2", body, {set});
    CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  } catch (const std::exception& error) {
    std::printf("the narrow bevel: %s\n", error.what());
    CHECK(false);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_end_past_cut_wall) {
  test::guarded("test_bevel_wider_than_the_hole_reaches", test::test_bevel_wider_than_the_hole_reaches);
  test::guarded("test_bevel_narrower_than_the_hole_reaches", test::test_bevel_narrower_than_the_hole_reaches);
  if (test::failures == 0) {
    std::puts("test_chamfer_end_past_cut_wall: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
