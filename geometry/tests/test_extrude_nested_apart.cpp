// SPDX-License-Identifier: MIT
// Extrusions of nested profiles (mitcad#5889, GitHub mitcad/Mitcad#1836): a
// detailed drawing's regions nest, an outline round the artwork and islands
// in its holes, so the outer region's box holds every other one. Parts of
// an extrusion whose walls run along its direction alone are grouped for
// the fuse by their edges, not by their boxes alone: nested regions apart
// from each other are left apart without the fuse (mitcad#2719), with the
// same bodies and names as each region extruded alone, while regions that
// touch, also nested ones, are still fused.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <set>
#include <string>
#include <utility>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// A regular polygon of `sides` line segments about (cx, cy), named
// c<first>, c<first + 1>, ...
Loop polygon(int first, double cx, double cy, double radius, int sides) {
  Loop loop;
  for (int i = 0; i < sides; ++i) {
    const double a0 = 2.0 * kPi * i / sides;
    const double a1 = 2.0 * kPi * (i + 1) / sides;
    Segment line;
    line.name = "c" + std::to_string(first + i);
    line.kind = SegmentKind::Line;
    line.start = gp_Pnt2d(cx + radius * std::cos(a0), cy + radius * std::sin(a0));
    line.end = gp_Pnt2d(cx + radius * std::cos(a1), cy + radius * std::sin(a1));
    loop.segments.push_back(line);
  }
  return loop;
}

double polygon_area(double radius, int sides) { return 0.5 * sides * radius * radius * std::sin(2.0 * kPi / sides); }

// An outline with a hole, both polygons of `sides` segments.
Region ring(int first, double outer, double inner, int sides) {
  Region region;
  region.name = "r{c" + std::to_string(first) + "}";
  region.loops.push_back(polygon(first, 0.0, 0.0, outer, sides));
  region.loops.push_back(polygon(first + sides, 0.0, 0.0, inner, sides));
  return region;
}

// A polygon's area alone.
Region disc(int first, double radius, int sides) {
  Region region;
  region.name = "r{c" + std::to_string(first) + "}";
  region.loops.push_back(polygon(first, 0.0, 0.0, radius, sides));
  return region;
}

// A square of side `size` with its lower left corner at (x, y).
Region square(int first, double x, double y, double size) {
  const gp_Pnt2d corners[4] = {{x, y}, {x + size, y}, {x + size, y + size}, {x, y + size}};
  Region region;
  region.name = "r{c" + std::to_string(first) + "}";
  region.loops.emplace_back();
  for (int i = 0; i < 4; ++i) {
    Segment line;
    line.name = "c" + std::to_string(first + i);
    line.kind = SegmentKind::Line;
    line.start = corners[i];
    line.end = corners[(i + 1) % 4];
    region.loops.front().segments.push_back(line);
  }
  return region;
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

std::set<std::string> face_names(const Shape& shape) {
  std::set<std::string> names;
  for (int i = 0; i < shape.face_count(); ++i) {
    names.insert(shape.face_names(i).begin(), shape.face_names(i).end());
  }
  return names;
}

std::set<std::string> edge_names(const Shape& shape) {
  std::set<std::string> names;
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (!shape.edge_name(i).empty()) {
      names.insert(shape.edge_name(i));
    }
  }
  return names;
}

constexpr int kSides = 300;

// The outline (40 to 35), an island ring in its hole (30 to 25) and a disc
// in the island's hole (10): three regions apart from each other, each
// inside the box of the one round it.
std::vector<Region> nested() { return {ring(1, 40, 35, kSides), ring(1001, 30, 25, kSides), disc(2001, 10, kSides)}; }

void test_nested_groups() {
  const std::vector<ShapePtr> parts = parts_of(nested(), 5.0);
  // Walls along the direction alone: three groups, though every box meets
  // the outline's.
  CHECK(extrude_part_groups(parts, true).size() == 3);
  // Boxes alone (a taper may lean the walls into each other): one group.
  CHECK(extrude_part_groups(parts, false).size() == 1);

  // Squares side by side are one group, one apart from them another.
  const std::vector<ShapePtr> squares =
      parts_of({square(1, 0, 0, 10), square(5, 10, 0, 10), square(9, 40, 0, 10)}, 5.0);
  const std::vector<std::vector<std::size_t>> groups = extrude_part_groups(squares, true);
  CHECK(groups.size() == 2);
  bool side_by_side = false;
  for (const std::vector<std::size_t>& group : groups) {
    side_by_side = side_by_side || (group.size() == 2 && group[0] == std::size_t{0} && group[1] == std::size_t{1});
  }
  CHECK(side_by_side);

  // A disc filling a ring's hole touches the ring all round its hole: one
  // group, though nested.
  const std::vector<ShapePtr> filled = parts_of({ring(1, 20, 10, 40), disc(101, 10, 40)}, 5.0);
  CHECK(extrude_part_groups(filled, true).size() == 1);
}

void test_nested_profiles_apart() {
  const std::vector<Region> regions = nested();
  const ShapePtr all = extrude_feature(spec_of(regions, 5.0));
  const std::vector<ShapePtr> alone = parts_of(regions, 5.0);
  CHECK(BRepCheck_Analyzer(all->occt()).IsValid());
  // Separate bodies, as the regions are apart.
  CHECK(solids(*all).size() == 3);
  const double area = polygon_area(40, kSides) - polygon_area(35, kSides) + polygon_area(30, kSides) -
                      polygon_area(25, kSides) + polygon_area(10, kSides);
  CHECK_NEAR(volume(*all), area * 5.0);
  // The names each region's extrusion alone gives.
  std::set<std::string> faces;
  std::set<std::string> edges;
  int face_count = 0;
  for (const ShapePtr& part : alone) {
    const std::set<std::string> f = face_names(*part);
    const std::set<std::string> e = edge_names(*part);
    faces.insert(f.begin(), f.end());
    edges.insert(e.begin(), e.end());
    face_count += part->face_count();
  }
  CHECK(face_names(*all) == faces);
  CHECK(edge_names(*all) == edges);
  CHECK(all->face_count() == face_count);

  // The filled ring is still fused: one body, the faces between them gone.
  const ShapePtr filled = extrude_feature(spec_of({ring(1, 20, 10, 40), disc(101, 10, 40)}, 5.0));
  CHECK(BRepCheck_Analyzer(filled->occt()).IsValid());
  CHECK(solids(*filled).size() == 1);
  CHECK_NEAR(volume(*filled), polygon_area(20, 40) * 5.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(extrude_nested_apart) {
  test::guarded("test_nested_groups", test::test_nested_groups);
  test::guarded("test_nested_profiles_apart", test::test_nested_profiles_apart);
  if (test::failures == 0) {
    std::puts("test_extrude_nested_apart: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
