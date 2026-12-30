// SPDX-License-Identifier: MIT
// A wall past a narrow face that cannot be continued under it is told before
// the material is split (mitcad#7909, GitHub #2099). A floor strip 2 mm wide
// (x 6..8, z 5) between a ledge and a wall, the ledge's foot to be rounded 3
// wide:
// - the wall's own foot rounded by 2 mm, tangent to the floor at x 8: that
//   rounding continued only touches the floor's plane, the material under the
//   wall and under the strip is one, and the wall is left with that reason,
//   with each edge at a corner apart too;
// - the wall upright from the floor: its side continued parts the material
//   under it, and the wall is taken as before.

#include <algorithm>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Curve.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "../src/cutouts.hpp"
#include "../src/history.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;

// The ledge, the strip and the wall, 20 long along y.
ShapePtr strip_before_wall(bool rounded) {
  BRepBuilderAPI_MakeWire profile;
  const auto line = [&](double x0, double z0, double x1, double z1) {
    profile.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(x0, 0, z0), gp_Pnt(x1, 0, z1)).Edge());
  };
  line(0, 0, 20, 0);
  line(20, 0, 20, 12);
  if (rounded) {
    line(20, 12, 10, 12);
    line(10, 12, 10, 7);
    // (Its angles from x towards z: from the floor, 270 degrees, up to the wall.)
    const gp_Circ foot(gp_Ax2(gp_Pnt(8, 0, 7), gp_Dir(0, -1, 0), gp_Dir(1, 0, 0)), 2.0);
    profile.Add(BRepBuilderAPI_MakeEdge(foot, 1.5 * kPi, 2.0 * kPi).Edge());
  } else {
    line(20, 12, 8, 12);
    line(8, 12, 8, 5);
  }
  line(8, 5, 6, 5);
  line(6, 5, 6, 10);
  line(6, 10, 0, 10);
  line(0, 10, 0, 0);
  const TopoDS_Shape body =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile.Wire()).Face(), gp_Vec(0, 20, 0)).Shape();
  CHECK(BRepCheck_Analyzer(body).IsValid());
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

// The ledge's foot (along y at x 6, z 5) picked.
std::vector<int> ledge_foot(const Shape& body) {
  std::vector<int> owner(static_cast<std::size_t>(body.edge_count()), -1);
  int found = 0;
  for (int e = 0; e < body.edge_count(); ++e) {
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(TopoDS::Edge(body.edge(e)), first, last);
    if (!curve.IsNull() && curve->Value(0.5 * (first + last)).Distance(gp_Pnt(6, 10, 5)) < 1e-6) {
      owner[static_cast<std::size_t>(e)] = 0;
      ++found;
    }
  }
  CHECK(found == 1);
  return owner;
}

void test_walls(bool at_corners) {
  for (const bool rounded : {true, false}) {
    const ShapePtr body = strip_before_wall(rounded);
    detail::OverflowFound found;
    const std::optional<detail::Cutouts> cleared = detail::fill_overflow(
        *body, ledge_foot(*body), 3.0, 1.0, true, at_corners, nullptr, false, false, false, &found);
    CHECK(found.searched);
    CHECK(found.narrow);
    const auto told = std::count_if(found.walls_dropped.begin(), found.walls_dropped.end(),
                                    [](const detail::OverflowFound::WallDropped& dropped) {
                                      return dropped.why.find(detail::kWallOnlyTouches) != std::string::npos;
                                    });
    for (const detail::OverflowFound::WallDropped& dropped : found.walls_dropped) {
      std::printf("%s wall: face %d, part %d: %s\n", rounded ? "rounded" : "upright", dropped.face, dropped.part,
                  dropped.why.c_str());
    }
    CHECK((told > 0) == rounded);
    CHECK(rounded || found.walls);
    CHECK(!rounded || !cleared || cleared->rising.empty());
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(wall_only_touches_7909) {
  test::guarded("the edges together", [] { test::test_walls(false); });
  test::guarded("each edge at a corner apart", [] { test::test_walls(true); });
  if (test::failures == 0) {
    std::puts("test_wall_only_touches_7909: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
