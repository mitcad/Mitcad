// SPDX-License-Identifier: MIT
// What the search past the narrow faces reports (detail::fill_overflow's
// OverflowFound, mitcad#4855), which the tries past the narrow faces use to
// leave out a try that cannot find anything. On a stepped block (20 x 20,
// 10 high at x 19..20, 5 high elsewhere; its top face 1 mm wide beside the
// edge along y at x 20, z 10):
// - a bevel 0.5 wide has no narrow face beside it: the search runs to its
//   end, no face counts, nothing is found;
// - a bevel 2 wide runs past the top face's far edge: the face counts as
//   narrow and the space past it (outside the step, under the top's plane)
//   is filled;
// - with the walls and the spaces past the far edges known empty, only the
//   walls are looked for: there are none (nothing rises above the top), so
//   nothing is found, and the spaces were not looked for.

#include <cstdio>
#include <memory>
#include <optional>
#include <string>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Curve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "../src/cutouts.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

ShapePtr named(const TopoDS_Shape& body) {
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

// The step's profile in the plane y = 0, swept 20 along y.
TopoDS_Shape stepped_block() {
  BRepBuilderAPI_MakePolygon profile;
  profile.Add(gp_Pnt(0, 0, 0));
  profile.Add(gp_Pnt(20, 0, 0));
  profile.Add(gp_Pnt(20, 0, 10));
  profile.Add(gp_Pnt(19, 0, 10));
  profile.Add(gp_Pnt(19, 0, 5));
  profile.Add(gp_Pnt(0, 0, 5));
  profile.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile.Wire()).Face(), gp_Vec(0, 20, 0)).Shape();
}

int edge_with_middle_at(const Shape& body, const gp_Pnt& at) {
  int found = -1;
  for (int i = 0; i < body.edge_count(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    if (!curve.IsNull() && curve->Value(0.5 * (first + last)).Distance(at) < 1e-6) {
      CHECK(found < 0);
      found = i;
    }
  }
  return found;
}

void test_search_reports() {
  const ShapePtr body = named(stepped_block());
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const int edge = edge_with_middle_at(*body, gp_Pnt(20, 10, 10));
  CHECK(edge >= 0);
  if (edge < 0) {
    return;
  }
  std::vector<int> owner(static_cast<std::size_t>(body->edge_count()), -1);
  owner[static_cast<std::size_t>(edge)] = 0;

  // Narrower than the top face: no face counts.
  {
    detail::OverflowFound found;
    found.faces = false; // (set again by the search)
    const std::optional<detail::Cutouts> cleared =
        detail::fill_overflow(*body, owner, 0.5, 1.0, false, false, nullptr, false, false, false, &found);
    CHECK(!cleared);
    CHECK(found.searched);
    CHECK(!found.faces);
    CHECK(!found.narrow);
    CHECK(found.nothing_past);
    CHECK(!found.regions);
  }

  // Wider than the top face: it counts as narrow, the space past it is
  // filled.
  {
    detail::OverflowFound found;
    const std::optional<detail::Cutouts> cleared =
        detail::fill_overflow(*body, owner, 2.0, 1.0, false, false, nullptr, false, false, false, &found);
    CHECK(cleared.has_value());
    CHECK(found.searched);
    CHECK(found.faces);
    CHECK(found.narrow);
    CHECK(!found.nothing_past);
    CHECK(found.regions);
    // (The edge stays whole in the body filled: nothing to tell.)
    CHECK(!found.edges_split);
  }

  // With the walls, the spaces past the far edges known empty: only walls
  // are looked for, and there are none.
  {
    detail::OverflowFound found;
    const std::optional<detail::Cutouts> cleared =
        detail::fill_overflow(*body, owner, 2.0, 1.0, true, false, nullptr, false, false, true, &found);
    CHECK(!cleared);
    CHECK(found.searched);
    CHECK(found.faces);
    CHECK(found.narrow);
    CHECK(found.nothing_past);
    CHECK(!found.regions);
  }

  // With the walls and the spaces looked for: filled as without walls.
  {
    detail::OverflowFound found;
    const std::optional<detail::Cutouts> cleared =
        detail::fill_overflow(*body, owner, 2.0, 1.0, true, false, nullptr, false, false, false, &found);
    CHECK(cleared.has_value());
    CHECK(found.searched);
    CHECK(!found.nothing_past);
    CHECK(found.regions);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(overflow_found) {
  test::guarded("search reports", test::test_search_reports);
  if (test::failures == 0) {
    std::puts("test_overflow_found: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
