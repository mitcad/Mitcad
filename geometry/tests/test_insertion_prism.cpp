// SPDX-License-Identifier: MIT
#include <cmath>
#include <string>
#include <utility>
#include <vector>

#include <BRepClass3d_SolidClassifier.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/insertion_prism.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;

Region polygon(const std::vector<gp_Pnt2d>& points) {
  Loop loop;
  for (std::size_t i = 0; i < points.size(); ++i) {
    Segment side;
    side.name = "c" + std::to_string(i + 1);
    side.start = points[i];
    side.end = points[(i + 1) % points.size()];
    loop.segments.push_back(std::move(side));
  }
  return {"r1", {std::move(loop)}};
}

ShapePtr prism(const std::string& feature, Region region, double start, double end) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions.push_back(std::move(region));
  spec.start = start;
  spec.end = end;
  return mitcad::geometry::extrude(spec);
}

ShapePtr hexagon(double turn) {
  std::vector<gp_Pnt2d> points;
  for (int i = 0; i < 6; ++i) {
    const double angle = turn + i * kPi / 3.0;
    points.emplace_back(3.0 * std::cos(angle), 3.0 * std::sin(angle));
  }
  return prism("F1", polygon(points), 0.0, 4.0);
}

ShapePtr one_piece(BooleanOp op, const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(op, {&target}, tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

bool inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

void flat_and_turned_hexagon() {
  const gp_Pnt centre(0.0, 0.0, 2.0);
  const gp_Vec direction(1.0, 0.0, 0.0);
  const ShapePtr flat = hexagon(0.0);
  const double before = volume(*flat);
  const auto tool = insertion_prism("F2", *flat, centre, direction, 7.0, false);
  CHECK(tool.axis_covers_silhouette);
  CHECK_NEAR(volume(*tool.shape), 7.0 * 4.0 * 3.0 * std::sqrt(3.0));
  CHECK(inside(*tool.shape, gp_Pnt(6.5, 0.0, 2.0)));
  CHECK(!inside(*tool.shape, gp_Pnt(-1.0, 0.0, 2.0)));
  CHECK_NEAR(volume(*flat), before);

  const ShapePtr turned = hexagon(kPi / 12.0);
  const auto turned_tool = insertion_prism("F3", *turned, centre, direction, 7.0, false);
  CHECK(!turned_tool.axis_covers_silhouette);
  CHECK_NEAR(volume(*turned_tool.shape), 7.0 * 4.0 * 6.0 * std::cos(kPi / 12.0));
}

void round_projection_in_an_oblique_frame() {
  PrimitiveSpec cylinder;
  cylinder.feature = "F1";
  cylinder.kind = PrimitiveKind::Cylinder;
  cylinder.frame.origin = gp_Pnt(3.0, -6.0, 12.0);
  cylinder.frame.x_axis = gp_Dir(0.0, 0.0, 1.0);
  cylinder.frame.y_axis = gp_Dir(1.0, 1.0, 0.0);
  cylinder.a = 3.0;
  cylinder.c = 5.0;
  const gp_Vec direction(cylinder.frame.normal());
  const gp_Pnt axis = cylinder.frame.origin.Translated(direction * 2.0);
  const ShapePtr magnet = primitive(cylinder);
  const auto tool = insertion_prism("F2", *magnet, axis, direction, 8.0, true);
  CHECK(tool.axis_covers_silhouette);
  CHECK_NEAR(volume(*tool.shape), 10.0 * kPi * 9.0);

  PrimitiveSpec bore = cylinder;
  bore.feature = "F3";
  bore.frame.origin.Translate(-direction);
  bore.a = 1.0;
  bore.c = 7.0;
  const ShapePtr ring = one_piece(BooleanOp::Cut, *magnet, *primitive(bore));
  if (!ring) {
    return;
  }
  const auto ring_tool = insertion_prism("F4", *ring, axis, direction, 8.0, false);
  CHECK(ring_tool.axis_covers_silhouette);
  CHECK_NEAR(volume(*ring_tool.shape), 8.0 * kPi * (9.0 - 1.0));
  CHECK(!inside(*ring_tool.shape, axis.Translated(direction)));
}

void backward_hook() {
  const ShapePtr stem = prism("F1", rectangle_region(0.0, 0.0, 2.0, 6.0), -2.0, 3.0);
  const Region elbow = polygon({{0.0, 0.0}, {6.0, 0.0}, {6.0, 2.0}, {2.0, 2.0}, {2.0, 6.0}, {0.0, 6.0}});
  const ShapePtr arm = prism("F2", elbow, -2.0, -1.0);
  const ShapePtr hook = one_piece(BooleanOp::Join, *stem, *arm);
  if (!hook) {
    return;
  }
  const gp_Pnt centre(1.0, 2.0, 0.0);
  const gp_Vec direction(0.0, 0.0, 2.0);
  const auto axis = insertion_prism("F3", *hook, centre, direction, 7.0, false);
  const auto back = insertion_prism("F4", *hook, centre, direction, 7.0, true);
  CHECK(!axis.axis_covers_silhouette);
  CHECK(!back.axis_covers_silhouette);
  CHECK_NEAR(volume(*axis.shape), 20.0 * 7.0);
  CHECK_NEAR(volume(*back.shape), 20.0 * 9.0);
  CHECK(inside(*back.shape, gp_Pnt(5.0, 1.0, -1.5)));
  CHECK(!inside(*axis.shape, gp_Pnt(5.0, 1.0, -1.5)));
  CHECK(!inside(*back.shape, gp_Pnt(5.0, 5.0, 1.0)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(insertion_prism) {
  test::guarded("flat_and_turned_hexagon", test::flat_and_turned_hexagon);
  test::guarded("round_projection_in_an_oblique_frame", test::round_projection_in_an_oblique_frame);
  test::guarded("backward_hook", test::backward_hook);
  return test::failures == 0 ? 0 : 1;
}
