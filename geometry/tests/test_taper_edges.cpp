// SPDX-License-Identifier: MIT
// Taper Edges (mitcad#3910, GitHub mitcad/Mitcad#1349): an extrusion whose
// side leans only the walls it lists, each by its own angle, the other
// walls straight. A 60 x 40 rectangle (lines c1 along y = 0, c2 along
// x = 60, c3 along y = 40, c4 along x = 0) extruded 10 mm up:
//   - all four walls by one angle: the taper of all walls, its volume;
//   - c1 alone by +10 degrees: the box and a wedge along c1, 60 long, its
//     section 10 high and 10 tan(10 deg) wide (the straight walls at x = 0
//     and x = 60 meet its plane); the leaned wall keeps its name;
//   - c1 by +10 and c3 by -5 degrees: the box, c1's wedge, less c3's;
//   - two sides, c1 by +10 degrees up 10 mm and c3 by -5 degrees down
//     5 mm: each side's box and wedge;
//   - the walls of a block's top face extruded on, the face's edge along
//     y = 0 leaned by +10 degrees: the same wedge on the face's prism;
//   - Thin Extrude (mitcad#4001): 1 mm walls outside the rectangle, only
//     c1's leaned by +10 degrees: both faces of its wall lean away from
//     the wall's material, the outer one out of the rectangle, the inner
//     one into it, the others straight; and a thin wall along an open
//     line, its walls on both sides leaned, its square ends straight.

#include <cmath>
#include <cstdio>
#include <exception>
#include <optional>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/face_extrude.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/sketch_ref.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWidth = 60.0;
constexpr double kDepth = 40.0;

double radians(double degrees) { return degrees * kPi / 180.0; }

// The rectangle, its lines c1..c4 counter-clockwise from the origin.
Region rectangle_c1_c4() {
  Region region = rectangle_region(0.0, 0.0, kWidth, kDepth);
  region.name = "r1";
  int i = 0;
  for (Segment& segment : region.loops.front().segments) {
    segment.name = "c" + std::to_string(++i);
  }
  return region;
}

std::string wall(const std::string& curve) { return face_name("F2", "side", curve); }

ExtrudeFeatureSpec spec_up(double length) {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions.push_back(rectangle_c1_c4());
  spec.side1.distance = length;
  return spec;
}

// The wedge a wall of length `length` leaned by `degrees` adds over the
// height `height` between straight walls (negative: takes away).
double wedge(double length, double height, double degrees) {
  return length * height * height * std::tan(radians(degrees)) / 2.0;
}

ShapePtr built(const char* what, const ExtrudeFeatureSpec& spec) {
  try {
    ShapePtr shape = extrude_feature(spec);
    CHECK(BRepCheck_Analyzer(shape->occt()).IsValid());
    std::printf("%s: volume %.6f\n", what, volume(*shape));
    return shape;
  } catch (const std::exception& error) {
    std::printf("%s: failed: %s\n", what, error.what());
    CHECK(false);
    return nullptr;
  }
}

void test_all_walls_alike_are_the_taper_of_all() {
  ExtrudeFeatureSpec uniform = spec_up(10.0);
  uniform.side1.taper = radians(5.0);
  ExtrudeFeatureSpec listed = uniform;
  listed.side1.walls = WallTapers{};
  for (const char* curve : {"c1", "c2", "c3", "c4"}) {
    listed.side1.walls->push_back(WallTaper{wall(curve), radians(5.0)});
  }
  const ShapePtr all = built("all walls", uniform);
  const ShapePtr each = built("each wall by 5 degrees", listed);
  if (all && each) {
    CHECK_NEAR(volume(*each), volume(*all));
  }
}

void test_one_wall_leans_alone() {
  ExtrudeFeatureSpec spec = spec_up(10.0);
  spec.side1.taper = radians(10.0);
  spec.side1.walls = WallTapers{WallTaper{wall("c1"), radians(10.0)}};
  const ShapePtr shape = built("c1 by 10 degrees", spec);
  if (!shape) {
    return;
  }
  CHECK_NEAR(volume(*shape), kWidth * kDepth * 10.0 + wedge(kWidth, 10.0, 10.0));
  // The leaned wall keeps its name; the far end reaches back by the wedge.
  CHECK(shape->find_faces(wall("c1")).size() == 1);
  const BoundingBox box = bounding_box(*shape);
  CHECK(near(box.min.Y(), -10.0 * std::tan(radians(10.0))));
  CHECK(near(box.max.Y(), kDepth) && near(box.min.X(), 0.0) && near(box.max.X(), kWidth));
}

void test_two_walls_by_their_own_signed_angles() {
  ExtrudeFeatureSpec spec = spec_up(10.0);
  spec.side1.walls = WallTapers{WallTaper{wall("c1"), radians(10.0)}, WallTaper{wall("c3"), radians(-5.0)}};
  const ShapePtr shape = built("c1 by 10, c3 by -5 degrees", spec);
  if (!shape) {
    return;
  }
  CHECK_NEAR(volume(*shape), kWidth * kDepth * 10.0 + wedge(kWidth, 10.0, 10.0) + wedge(kWidth, 10.0, -5.0));
}

void test_two_sides_lean_their_own_walls() {
  ExtrudeFeatureSpec spec = spec_up(10.0);
  spec.side1.walls = WallTapers{WallTaper{wall("c1"), radians(10.0)}};
  ExtrudeSide two;
  two.distance = 5.0;
  two.walls = WallTapers{WallTaper{wall("c3"), radians(-5.0)}};
  spec.side2 = two;
  const ShapePtr shape = built("two sides", spec);
  if (!shape) {
    return;
  }
  CHECK_NEAR(volume(*shape), kWidth * kDepth * 15.0 + wedge(kWidth, 10.0, 10.0) + wedge(kWidth, 5.0, -5.0));
}

void test_a_face_extrusion_leans_its_picked_edge() {
  // The block 60 x 40 x 10, its top face extruded 10 mm on.
  const ShapePtr block = built("block", spec_up(10.0));
  if (!block) {
    return;
  }
  const std::string top = face_name("F2", "end", "r1");
  const std::vector<int> found = block->find_faces(top);
  CHECK(found.size() == 1);
  if (found.size() != 1) {
    return;
  }
  // The top's edge along y = 0, by its name in the block.
  std::optional<std::string> along_c1;
  for (TopExp_Explorer e(block->face(found.front()), TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(e.Current());
    const BRepAdaptor_Curve curve(edge);
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (near(middle.Y(), 0.0) && near(middle.X(), kWidth / 2.0)) {
      along_c1 = block->name_of_edge(edge);
    }
  }
  CHECK(along_c1.has_value());
  if (!along_c1) {
    return;
  }
  FaceExtrudeSpec spec;
  spec.feature = "F3";
  spec.face = top;
  spec.key = top;
  spec.distance1 = 10.0;
  spec.taper1 = radians(10.0);
  spec.walls1 = WallTapers{WallTaper{face_name("F3", "side", *along_c1), radians(10.0)}};
  try {
    const ShapePtr shape = extrude_face(*block, spec);
    CHECK(BRepCheck_Analyzer(shape->occt()).IsValid());
    CHECK_NEAR(volume(*shape), kWidth * kDepth * 10.0 + wedge(kWidth, 10.0, 10.0));
  } catch (const std::exception& error) {
    std::printf("face extrusion: failed: %s\n", error.what());
    CHECK(false);
  }
}

// Thin Extrude's walls leaned one by one (mitcad#4001), as the model names
// a picked curve's walls: `outer(<curve>)` and `inner(<curve>)`.
std::string thin_wall(const char* role, const std::string& curve) { return face_name("F2", role, curve); }

void test_thin_walls_lean_on_both_sides_of_a_picked_curve() {
  // 1 mm walls outside the rectangle, 10 mm up: c1's band leans out of the
  // rectangle on its outer face and into it on its inner face, so at
  // height z the ring is 62 x (42 + z k) less 60 x (40 - z k), k =
  // tan(10 deg): 204 h + 61 k h^2 over the height h.
  ExtrudeFeatureSpec spec = spec_up(10.0);
  spec.side1.thin = ThinWall{WallLocation::Side1, 1.0, 0.0};
  spec.side1.taper = radians(10.0);
  spec.side1.walls = WallTapers{WallTaper{thin_wall("outer", "c1"), radians(10.0)},
                                WallTaper{thin_wall("inner", "c1"), radians(10.0)}};
  const ShapePtr shape = built("thin walls, c1 by 10 degrees", spec);
  if (!shape) {
    return;
  }
  const double k = std::tan(radians(10.0));
  CHECK_NEAR(volume(*shape), 204.0 * 10.0 + 61.0 * k * 100.0);
  CHECK(shape->find_faces(thin_wall("outer", "c1")).size() == 1);
  CHECK(shape->find_faces(thin_wall("inner", "c1")).size() == 1);
  const BoundingBox box = bounding_box(*shape);
  CHECK(near(box.min.Y(), -1.0 - 10.0 * k));
  CHECK(near(box.max.Y(), kDepth + 1.0) && near(box.min.X(), -1.0) && near(box.max.X(), kWidth + 1.0));
}

void test_a_thin_wall_along_an_open_line_leans_both_its_faces() {
  // A 2 mm wall centred on a 40 mm line along x, 10 mm up, both its faces
  // leaned by 10 degrees: at height z it is 2 + 2 z k wide; its square ends
  // stay straight.
  PathCurve line;
  line.name = "c1";
  line.curve.kind = ModelCurveKind::Line;
  line.curve.start = gp_Pnt(0, 0, 0);
  line.curve.end = gp_Pnt(40, 0, 0);
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.side1.distance = 10.0;
  spec.side1.thin = ThinWall{WallLocation::Center, 2.0, 0.0};
  spec.chains = {Path{line}};
  spec.chain_keys = {"r{c1}"};
  spec.side1.walls = WallTapers{WallTaper{thin_wall("outer", "c1"), radians(10.0)},
                                WallTaper{thin_wall("inner", "c1"), radians(10.0)}};
  const ShapePtr shape = built("thin wall along a line, both faces by 10 degrees", spec);
  if (!shape) {
    return;
  }
  const double k = std::tan(radians(10.0));
  CHECK_NEAR(volume(*shape), 40.0 * (2.0 * 10.0 + k * 100.0));
  const BoundingBox box = bounding_box(*shape);
  CHECK(near(box.min.Y(), -1.0 - 10.0 * k) && near(box.max.Y(), 1.0 + 10.0 * k));
  CHECK(near(box.min.X(), 0.0) && near(box.max.X(), 40.0));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(taper_edges) {
  test::guarded("test_all_walls_alike_are_the_taper_of_all", test::test_all_walls_alike_are_the_taper_of_all);
  test::guarded("test_one_wall_leans_alone", test::test_one_wall_leans_alone);
  test::guarded("test_two_walls_by_their_own_signed_angles", test::test_two_walls_by_their_own_signed_angles);
  test::guarded("test_two_sides_lean_their_own_walls", test::test_two_sides_lean_their_own_walls);
  test::guarded("test_a_face_extrusion_leans_its_picked_edge", test::test_a_face_extrusion_leans_its_picked_edge);
  test::guarded("test_thin_walls_lean_on_both_sides_of_a_picked_curve",
                test::test_thin_walls_lean_on_both_sides_of_a_picked_curve);
  test::guarded("test_a_thin_wall_along_an_open_line_leans_both_its_faces",
                test::test_a_thin_wall_along_an_open_line_leans_both_its_faces);
  if (test::failures == 0) {
    std::puts("test_taper_edges: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
