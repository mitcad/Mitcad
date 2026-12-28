// SPDX-License-Identifier: MIT
// Extrusions of slanting outlines apart from each other (mitcad#6127): the
// box of a slanting edge is mostly empty, so two outlines that run beside
// each other have edges whose boxes meet though the outlines lie apart, and
// the grouping by edge boxes (mitcad#5889) still fused some 80 of a dense
// drawing's 271 regions. Straight edges are compared by their distance: such
// regions stay apart, regions that touch at an edge or a corner are fused.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Iterator.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// A closed outline of lines through the corners, named c<first>, ...
Loop outline(int first, const std::vector<gp_Pnt2d>& corners) {
  Loop loop;
  for (std::size_t i = 0; i < corners.size(); ++i) {
    Segment line;
    line.name = "c" + std::to_string(first + static_cast<int>(i));
    line.kind = SegmentKind::Line;
    line.start = corners[i];
    line.end = corners[(i + 1) % corners.size()];
    loop.segments.push_back(line);
  }
  return loop;
}

Region region_of(int first, std::vector<Loop> loops) {
  Region region;
  region.name = "r{c" + std::to_string(first) + "}";
  region.loops = std::move(loops);
  return region;
}

// A square standing on a corner, `r` from its middle (the origin) to each
// corner: four edges of 45 degrees, its area 2 r^2.
Loop diamond(int first, double r) {
  return outline(first, {gp_Pnt2d(r, 0), gp_Pnt2d(0, r), gp_Pnt2d(-r, 0), gp_Pnt2d(0, -r)});
}

// A square of side `size` with its lower left corner at (x, y).
Loop square(int first, double x, double y, double size) {
  return outline(first, {gp_Pnt2d(x, y), gp_Pnt2d(x + size, y), gp_Pnt2d(x + size, y + size), gp_Pnt2d(x, y + size)});
}

ExtrudeFeatureSpec spec_of(std::vector<Region> regions, double distance) {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions = std::move(regions);
  spec.side1.distance = distance;
  return spec;
}

// Each region extruded alone: the parts an extrusion of them all joins.
std::vector<ShapePtr> parts_of(const std::vector<Region>& regions, double distance) {
  std::vector<ShapePtr> parts;
  for (const Region& region : regions) {
    parts.push_back(extrude_feature(spec_of({region}, distance)));
  }
  return parts;
}

std::size_t groups_of(const std::vector<Region>& regions) {
  return extrude_part_groups(parts_of(regions, 5.0), true).size();
}

void test_slanting_outlines_apart_are_not_one_group() {
  const Region ring = region_of(1, {diamond(1, 40), diamond(11, 35)});
  // An island a hundredth of a millimetre from the hole's edges all along,
  // each of its edges' boxes meeting the hole's edge's.
  CHECK(groups_of({ring, region_of(21, {diamond(21, 34.99)})}) == 2);
  // Filling the hole it touches it along every edge.
  CHECK(groups_of({ring, region_of(21, {diamond(21, 35)})}) == 1);
  // A square whose corner lies on the middle of the ring's slanting edge,
  // and the same square a hundredth away from it.
  CHECK(groups_of({ring, region_of(21, {square(21, 20, 20, 10)})}) == 1);
  CHECK(groups_of({ring, region_of(21, {square(21, 20.01, 20.01, 10)})}) == 2);
  // Two diamonds that share a corner, and one apart from both.
  const auto beside = [](int first, double x) {
    return region_of(first, {outline(first, {gp_Pnt2d(x + 5, 0), gp_Pnt2d(x, 5), gp_Pnt2d(x - 5, 0), gp_Pnt2d(x, -5)})});
  };
  CHECK(groups_of({beside(1, 0), beside(11, 10), beside(21, 20.01)}) == 2);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(extrude_slanted_apart) {
  test::guarded("test_slanting_outlines_apart_are_not_one_group", test::test_slanting_outlines_apart_are_not_one_group);
  if (test::failures == 0) {
    std::puts("test_extrude_slanted_apart: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
