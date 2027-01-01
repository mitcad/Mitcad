// SPDX-License-Identifier: MIT
// Drafts whose sides meet in a point or a ridge at the opposite face
// (mitcad#8035): refused before, because the geometry kernel's draft keeps
// the body's faces, edges and corners. The face that vanishes is taken away
// and the sides end where their own planes meet.
//
// - A 30 x 30 x 20 block, its sides leaning in 0.75 for each mm of height
//   from the bottom: a pyramid, 30 * 30 * 20 / 3 = 6000. A 60 x 40 x 25
//   block at 0.8: a ridge 20 long, 25 * 40 * (2 * 60 + 20) / 6 = 23333.333.
//   Both at 1/100, 1 and 1000 times the size, the angle also a few of its
//   last digits off.
// - A hexagon to a point; two opposite sides alone (a gable: the ends stay
//   upright); an L with arms of one width (a ridge with a corner); a pyramid
//   standing on a plate; both halves of a Symmetric draft; the sides from a
//   parting line round the bottom.
// - Steeper, the sides meet below the top: refused in words with the largest
//   angle that fits, which builds.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

ShapePtr block(const std::string& feature, const gp_Pnt& corner, double length, double width, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = corner;
  spec.kind = PrimitiveKind::Box;
  spec.a = length;
  spec.b = width;
  spec.c = height;
  return primitive(spec);
}

// The prism of the polygon from z = 0 to `height`, and its sides' names.
ShapePtr prism(const std::vector<gp_Pnt2d>& corners, double height, std::vector<std::string>& sides) {
  const std::size_t count = corners.size();
  const auto curve = [count](std::size_t i) { return "c" + std::to_string(i % count + 1); };
  Region region = rectangle_region(0.0, 0.0, 1.0, 1.0);
  std::vector<Segment>& segments = region.loops[0].segments;
  segments.assign(count, segments.front());
  region.name = "r{";
  for (std::size_t i = 0; i < count; ++i) {
    segments[i].name = curve(i) + "[" + curve(i + count - 1) + "," + curve(i + 1) + "]";
    segments[i].start = corners[i];
    segments[i].end = corners[(i + 1) % count];
    region.name += (i == 0 ? "" : ",") + segments[i].name;
    sides.push_back("F1:side(" + segments[i].name + ")");
  }
  region.name += "}";
  ExtrudeSpec spec;
  spec.feature = "F1";
  spec.regions = {region};
  spec.start = 0.0;
  spec.end = height;
  return mitcad::geometry::extrude(spec);
}

const std::vector<std::string> kSides = {"F1:side0", "F1:side1", "F1:side2", "F1:side3"};

DraftSpec leaning(const std::vector<std::string>& sides, double angle, double z = 0.0) {
  DraftSpec spec;
  spec.faces = sides;
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, 0.0, z), gp_Dir(0.0, 0.0, 1.0)));
  spec.angle = angle;
  return spec;
}

// The draft: one valid solid of `volume` and `faces` faces.
ShapePtr checked(const Shape& body, const DraftSpec& spec, double expected, int faces) {
  const ShapePtr made = draft("F9", body, spec);
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(made->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  CHECK_NEAR_TOL(volume(*made), expected, 1e-9);
  CHECK(made->face_count() == faces);
  for (int i = 0; i < made->face_count(); ++i) {
    CHECK(made->face_names(i).size() == 1);
  }
  return made;
}

void test_pyramid_and_ridge_at_three_sizes() {
  for (const double size : {0.01, 1.0, 1000.0}) {
    const double cube = size * size * size;
    const ShapePtr square = block("F1", gp_Pnt(0.0, 0.0, 0.0), 30.0 * size, 30.0 * size, 20.0 * size);
    const ShapePtr oblong = block("F1", gp_Pnt(0.0, 0.0, 0.0), 60.0 * size, 40.0 * size, 25.0 * size);
    for (const double off : {-4.0e-15, 0.0, 4.0e-15}) {
      const ShapePtr pyramid = checked(*square, leaning(kSides, std::atan(0.75) + off), 6000.0 * cube, 5);
      const ShapePtr roof = checked(*oblong, leaning(kSides, std::atan(0.8) + off), 70000.0 / 3.0 * cube, 5);
      CHECK(pyramid->vertex_count() == 5);
      CHECK(roof->vertex_count() == 6);
      for (const ShapePtr& made : {pyramid, roof}) {
        CHECK(made->find_faces("F1:top").empty());
        CHECK(made->find_edges("E{F1:bottom|F1:side0}").size() == 1);
        CHECK(made->find_edges("E{F1:side0|F1:side1}").size() == 1);
      }
      CHECK(roof->find_edges("E{F1:side0|F1:side2}").size() == 1);
    }
  }
}

void test_other_outlines() {
  // A regular hexagon of apothem 10, 12 high.
  std::vector<gp_Pnt2d> corners;
  for (int i = 0; i < 6; ++i) {
    const double turn = kPi / 3.0 * i;
    corners.emplace_back(20.0 / std::sqrt(3.0) * std::cos(turn), 20.0 / std::sqrt(3.0) * std::sin(turn));
  }
  std::vector<std::string> hexagon;
  const ShapePtr nut = prism(corners, 12.0, hexagon);
  CHECK(checked(*nut, leaning(hexagon, std::atan(10.0 / 12.0)), 200.0 * std::sqrt(3.0) * 12.0 / 3.0, 7)
            ->vertex_count() == 7);

  // An L 30 x 30 with arms 10 wide, 8 high: at the height 8 s its section is
  // the square of 30 - 10 s less that of 20.
  std::vector<std::string> bent;
  const ShapePtr angle = prism({gp_Pnt2d(0, 0), gp_Pnt2d(30, 0), gp_Pnt2d(30, 10), gp_Pnt2d(10, 10), gp_Pnt2d(10, 30),
                                gp_Pnt2d(0, 30)},
                               8.0, bent);
  checked(*angle, leaning(bent, std::atan(5.0 / 8.0)), 8.0 * (900.0 - 300.0 + 100.0 / 3.0 - 400.0), 7);

  // A gable: the sides at y = 0 and y = 30 alone.
  const ShapePtr square = block("F1", gp_Pnt(0.0, 0.0, 0.0), 40.0, 30.0, 20.0);
  checked(*square, leaning({"F1:side0", "F1:side2"}, std::atan(0.75)), 40.0 * 30.0 * 20.0 / 2.0, 5);
}

void test_pyramid_on_a_plate() {
  const ShapePtr plate = block("F2", gp_Pnt(-10.0, -10.0, -5.0), 50.0, 50.0, 5.0);
  const ShapePtr above = block("F1", gp_Pnt(0.0, 0.0, 0.0), 30.0, 30.0, 20.0);
  const BooleanResult joined = boolean(BooleanOp::Join, {plate.get()}, *above);
  CHECK(joined.pieces.size() == 1);
  const Shape& body = *joined.pieces.front().shape;
  checked(body, leaning(kSides, std::atan(0.75)), 12500.0 + 6000.0, 10);
}

void test_both_halves_and_a_parting_line() {
  const ShapePtr tall = block("F1", gp_Pnt(0.0, 0.0, -20.0), 30.0, 30.0, 40.0);
  DraftSpec both = leaning(kSides, std::atan(0.75));
  both.angle2 = both.angle;
  checked(*tall, both, 12000.0, 8);

  const ShapePtr square = block("F1", gp_Pnt(0.0, 0.0, 0.0), 30.0, 30.0, 20.0);
  DraftSpec parting = leaning({}, std::atan(0.75));
  for (const std::string& name : kSides) {
    parting.parting_edges.push_back("E{F1:bottom|" + name + "}");
  }
  checked(*square, parting, 6000.0, 5);
}

void check_refused(const Shape& body, double angle, const std::string& largest) {
  std::string error;
  try {
    draft("F9", body, leaning(kSides, angle));
  } catch (const std::exception& refused) {
    error = refused.what();
  }
  std::printf("  %s\n", error.c_str());
  CHECK(error.find("the faces round it meet before they reach it; the largest angle that fits is " + largest +
                   " degrees") != std::string::npos);
  CHECK(error.find("F1:top") != std::string::npos);
}

void test_steeper_is_refused() {
  const ShapePtr square = block("F1", gp_Pnt(0.0, 0.0, 0.0), 30.0, 30.0, 20.0);
  check_refused(*square, 40.0 * kPi / 180.0, "36.8698");
  CHECK(volume(*draft("F9", *square, leaning(kSides, 36.8698 * kPi / 180.0))) > 6000.0);
  // 45 degrees is that angle itself, and fits.
  const ShapePtr low = block("F1", gp_Pnt(0.0, 0.0, 0.0), 40.0, 40.0, 20.0);
  check_refused(*low, 50.0 * kPi / 180.0, "45");
  checked(*low, leaning(kSides, 45.0 * kPi / 180.0), 40.0 * 40.0 * 20.0 / 3.0, 5);
  // On a plate, which is a feature beside the drafted faces too.
  const ShapePtr plate = block("F2", gp_Pnt(-10.0, -10.0, -5.0), 50.0, 50.0, 5.0);
  check_refused(*boolean(BooleanOp::Join, {plate.get()}, *square).pieces.front().shape, 40.0 * kPi / 180.0, "36.8698");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_to_a_point) {
  test::guarded("pyramid and ridge at three sizes", test::test_pyramid_and_ridge_at_three_sizes);
  test::guarded("other outlines", test::test_other_outlines);
  test::guarded("pyramid on a plate", test::test_pyramid_on_a_plate);
  test::guarded("both halves and a parting line", test::test_both_halves_and_a_parting_line);
  test::guarded("steeper is refused", test::test_steeper_is_refused);
  if (test::failures == 0) {
    std::puts("test_draft_to_a_point: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
