// SPDX-License-Identifier: MIT
// One of the two edges that end at a ridge or in a valley, chamfered or
// rounded alone (mitcad#7150, the follow-up of mitcad#7037 and mitcad#7102).
//
// A boss of radius 8 stands on the ridge between two sides of a floor: a
// straight ridge, or the rim between a flat top and a cone falling away from
// it. Its foot is two edges that meet at the ridge's ends. Or a hole of that
// radius goes down where the two sides meet in a valley: its mouth is two
// edges that meet in the valley. Each edge dressed alone with 1 gives one
// valid solid, and the two volumes together are what both edges at once add
// (the boss) or take away (the hole), within 1 percent: nothing of an edge
// is left sharp before the ridge or the valley, and nothing is added or cut
// past it.
//
// - The boss's seam on the cone, near the rim and on the flat top: with it
//   on the top, that side's bevel ended before the rim (10.17 mm3 added
//   where 11.34 belong), and the body passed the checker.
// - A ridge flat on one side, the seam at its end and away from it: the
//   bevel on the flat side was not built, or not valid.
// - A hole across a straight valley and a round one: no bevel of one edge
//   was built right; one took away 146 mm3 where 13 belong. At 3 degrees the
//   bevel of one edge ran on round the whole mouth. Rounded, also with a flat
//   side past the valley, which is no wall the rounding has to end on.
// - What stays as it was: a plate's outline that kinks inwards by 8.7 degrees
//   is no such valley. One of its two edges dressed alone is cut by the side
//   past the corner, prolonged, and is not refused.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <functional>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 8.0;  // the boss's and the hole's
constexpr double kRim = 20.0;    // the flat side's radius beside a cone
constexpr double kHeight = 12.0; // the ridge's or the valley's

double slope_of(double degrees) { return std::tan(degrees * kPi / 180.0); }

ShapePtr joined(const ShapePtr& body, const ShapePtr& tool, BooleanOp op) {
  return boolean(op, {body.get()}, *tool).pieces.at(0).shape;
}

ShapePtr box(const std::string& feature, const gp_Pnt& corner, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = corner;
  spec.kind = PrimitiveKind::Box;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

// A floor whose two sides meet at a ridge or in a valley: its height, which
// side a place is on, and where on the ridge the boss or the hole stands.
struct Floor {
  ShapePtr body;
  std::function<double(double, double)> height;
  std::function<bool(double, double)> first;
  double at = 0.0;
};

// The two sides falling by `first` degrees at y < 0 and by `second` at
// y > 0 from a ridge along x (`up` false), or rising from a valley.
Floor straight(double first, double second, bool up) {
  Floor floor;
  floor.body = box("F1", gp_Pnt(-30.0, -30.0, 0.0), 60.0, 60.0, up ? kHeight + 30.0 : kHeight);
  const std::array<double, 2> degrees{first, second};
  for (std::size_t k = 0; k < degrees.size(); ++k) {
    if (!up && degrees[k] == 0.0) {
      continue;
    }
    // What lies over the side, a box tilted about the ridge; it starts
    // behind the ridge, where a falling side's box lies over the other one.
    const double away = k == 0 ? -1.0 : 1.0;
    const double angle = degrees[k] * kPi / 180.0;
    const double back = up ? 0.0 : 25.0;
    const gp_Dir along(0.0, away * std::cos(angle), up ? std::sin(angle) : -std::sin(angle));
    PrimitiveSpec over;
    over.feature = k == 0 ? "F2" : "F3";
    over.frame.origin = gp_Pnt(-away * 40.0, -back * along.Y(), kHeight - back * along.Z());
    over.frame.x_axis = gp_Dir(away, 0.0, 0.0);
    over.frame.y_axis = along;
    over.kind = PrimitiveKind::Box;
    over.a = 80.0;
    over.b = 80.0;
    over.c = 60.0;
    floor.body = joined(floor.body, primitive(over), BooleanOp::Cut);
  }
  floor.height = [first, second, up](double, double y) {
    const double off = std::abs(y) * slope_of(y < 0.0 ? first : second);
    return up ? kHeight + off : kHeight - off;
  };
  floor.first = [](double, double y) { return y < 0.0; };
  return floor;
}

// A flat side of radius 20 with a cone falling away from its rim (`up`
// false) or rising from it.
Floor on_rim(double degrees, bool up) {
  Floor floor;
  PrimitiveSpec cone;
  cone.kind = PrimitiveKind::Cone;
  const double rise = 24.0 * slope_of(degrees);
  if (up) {
    // (The block's top below the cone's, which goes through it.)
    floor.body = box("F1", gp_Pnt(-30.0, -30.0, 0.0), 60.0, 60.0, kHeight + 0.75 * rise);
    cone.feature = "F2";
    cone.frame.origin = gp_Pnt(0.0, 0.0, kHeight);
    cone.a = kRim;
    cone.b = 44.0;
    cone.c = rise;
    floor.body = joined(floor.body, primitive(cone), BooleanOp::Cut);
  } else {
    cone.feature = "F1";
    cone.frame.origin = gp_Pnt(0.0, 0.0, kHeight - rise);
    cone.a = 44.0;
    cone.b = kRim;
    cone.c = rise;
    floor.body = primitive(cone);
  }
  floor.height = [degrees, up](double x, double y) {
    const double off = std::max(std::hypot(x, y) - kRim, 0.0) * slope_of(degrees);
    return up ? kHeight + off : kHeight - off;
  };
  floor.first = [](double x, double y) { return std::hypot(x, y) < kRim; };
  floor.at = kRim;
  return floor;
}

// The boss on the ridge, or the hole through the valley, the cylinder's seam
// at `seam` degrees from x.
ShapePtr with_cylinder(const Floor& floor, double seam, bool hole) {
  PrimitiveSpec cylinder;
  cylinder.feature = "F9";
  const double turn = seam * kPi / 180.0;
  cylinder.frame.origin = gp_Pnt(floor.at, 0.0, hole ? -5.0 : 1.0);
  cylinder.frame.x_axis = gp_Dir(std::cos(turn), std::sin(turn), 0.0);
  cylinder.frame.y_axis = gp_Dir(-std::sin(turn), std::cos(turn), 0.0);
  cylinder.kind = PrimitiveKind::Cylinder;
  cylinder.a = kRadius;
  cylinder.c = 60.0;
  return joined(floor.body, primitive(cylinder), hole ? BooleanOp::Cut : BooleanOp::Join);
}

// The names of the edges between the cylinder and the floor's first side
// (`first`) or its second.
std::vector<std::string> edges_on(const Shape& body, const Floor& floor, bool first) {
  std::vector<std::string> names;
  for (int i = 0; i < body.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(body.edge(i));
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::abs(std::hypot(middle.X() - floor.at, middle.Y()) - kRadius) < 1.0e-4 &&
        std::abs(middle.Z() - floor.height(middle.X(), middle.Y())) < 1.0e-4 &&
        floor.first(middle.X(), middle.Y()) == first) {
      names.push_back(body.edge_name(i));
    }
  }
  return names;
}

bool one_valid_solid(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  return solids == 1 && BRepCheck_Analyzer(shape.occt()).IsValid();
}

// Each edge alone with 1, chamfered or rounded, against both at once.
void check_each_edge(const char* what, const Floor& floor, double seam, bool hole, bool chamfered = true) {
  const ShapePtr body = with_cylinder(floor, seam, hole);
  const double before = volume(*body);
  std::array<std::vector<std::string>, 3> picked{edges_on(*body, floor, true), edges_on(*body, floor, false), {}};
  CHECK(!picked[0].empty());
  CHECK(!picked[1].empty());
  picked[2] = picked[0];
  picked[2].insert(picked[2].end(), picked[1].begin(), picked[1].end());
  ChamferSpec spec;
  spec.distance = 1.0;
  std::array<double, 3> changed{};
  for (std::size_t k = 0; k < picked.size(); ++k) {
    const ShapePtr result =
        chamfered ? chamfer("F10", *body, picked[k], spec) : fillet("F10", *body, picked[k], 1.0);
    CHECK(one_valid_solid(*result));
    changed[k] = (hole ? -1.0 : 1.0) * (volume(*result) - before);
    CHECK(changed[k] > 0.0);
    // The edge that is not picked stays sharp up to the ridge or the valley.
    if (k < 2) {
      for (const std::string& name : picked[1 - k]) {
        CHECK(result->find_edges(name).size() == 1);
      }
    }
  }
  std::printf("%s, seam at %g, %s: the first edge %.5f mm3, the second %.5f, together %.5f, both at once %.5f\n",
              what, seam, chamfered ? "chamfered" : "rounded", changed[0], changed[1], changed[0] + changed[1],
              changed[2]);
  CHECK(std::abs(changed[0] + changed[1] - changed[2]) <= 0.01 * changed[2]);
}

void test_boss_on_a_rim() {
  for (const double seam : {0.0, 100.0, 180.0}) {
    check_each_edge("a boss on a rim of 16 degrees", on_rim(16.0, false), seam, false);
  }
  check_each_edge("a boss on a rim of 6 degrees", on_rim(6.0, false), 180.0, false);
  check_each_edge("a boss on a rim of 16 degrees", on_rim(16.0, false), 180.0, false, false);
}

void test_boss_across_a_ridge_flat_on_one_side() {
  for (const double seam : {0.0, 45.0}) {
    check_each_edge("a boss across a ridge of 0 and 6 degrees", straight(0.0, 6.0, false), seam, false);
    check_each_edge("a boss across a ridge of 0 and 16 degrees", straight(0.0, 16.0, false), seam, false);
  }
  check_each_edge("a boss across a ridge of 0 and 16 degrees", straight(0.0, 16.0, false), 0.0, false, false);
}

void test_hole_across_a_straight_valley() {
  check_each_edge("a hole across a valley of 0 and 6 degrees", straight(0.0, 6.0, true), 0.0, true);
  check_each_edge("a hole across a valley of 0 and 16 degrees", straight(0.0, 16.0, true), 0.0, true);
  check_each_edge("a hole across a valley of 3 and 16 degrees", straight(3.0, 16.0, true), 0.0, true);
  check_each_edge("a hole across a valley of 3 and 16 degrees", straight(3.0, 16.0, true), 0.0, true, false);
  check_each_edge("a hole across a valley of 0 and 6 degrees", straight(0.0, 6.0, true), 0.0, true, false);
}

void test_hole_across_a_round_valley() {
  check_each_edge("a hole across a round valley of 3 degrees", on_rim(3.0, true), 0.0, true);
  check_each_edge("a hole across a round valley of 6 degrees", on_rim(6.0, true), 0.0, true);
  check_each_edge("a hole across a round valley of 16 degrees", on_rim(16.0, true), 0.0, true);
  check_each_edge("a hole across a round valley of 16 degrees", on_rim(16.0, true), 180.0, true);
  check_each_edge("a hole across a round valley of 16 degrees", on_rim(16.0, true), 0.0, true, false);
}

// A plate 5 thick whose side y = 0 is cut back by two boxes, each turned by
// half the kink about the side's middle; the top's edge at x > 0 alone.
void test_a_plates_inward_corner_is_no_valley() {
  constexpr double kKink = 8.7;
  constexpr double kTop = 5.0;
  const double half = 0.5 * kKink * kPi / 180.0;
  ShapePtr plate = box("F1", gp_Pnt(-30.0, -30.0, 0.0), 60.0, 60.0, kTop);
  for (const double away : {-1.0, 1.0}) {
    PrimitiveSpec beyond;
    beyond.feature = away < 0.0 ? "F2" : "F3";
    beyond.kind = PrimitiveKind::Box;
    // (x along the side, z up: the box lies on the side's other hand.)
    beyond.frame.origin = gp_Pnt(0.0, 0.0, away < 0.0 ? 15.0 : -5.0);
    beyond.frame.x_axis = gp_Dir(away * std::cos(half), std::sin(half), 0.0);
    beyond.frame.y_axis = gp_Dir(-away * std::sin(half), std::cos(half), 0.0);
    beyond.a = 50.0;
    beyond.b = 50.0;
    beyond.c = 20.0;
    plate = joined(plate, primitive(beyond), BooleanOp::Cut);
  }
  std::vector<std::string> picked;
  for (int i = 0; i < plate->edge_count(); ++i) {
    const BRepAdaptor_Curve curve(plate->edge(i));
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::abs(middle.Z() - kTop) < 1.0e-6 && std::abs(middle.X() - 15.0) < 0.1 && std::abs(middle.Y()) < 3.0) {
      picked.push_back(plate->edge_name(i));
    }
  }
  CHECK(picked.size() == 1);
  if (picked.size() != 1) {
    return;
  }
  // The section along the edge, less what lies past the other side's plane:
  // d / tan(the kink) long at the depth d behind the side. The mean of d over
  // the section times its area: 1/6 for the bevel; for the rounding
  // 1/2 - (pi/4 - 1/3), the square's less the quarter disc's.
  const double length = 30.0 / std::cos(half);
  const double run_out = 1.0 / std::tan(2.0 * half);
  const std::array<double, 2> expected{0.5 * length - run_out / 6.0,
                                       (1.0 - 0.25 * kPi) * length - run_out * (0.5 - (0.25 * kPi - 1.0 / 3.0))};
  ChamferSpec spec;
  spec.distance = 1.0;
  for (const bool chamfered : {true, false}) {
    const ShapePtr result =
        chamfered ? chamfer("F10", *plate, picked, spec) : fillet("F10", *plate, picked, 1.0);
    CHECK(one_valid_solid(*result));
    const double taken = volume(*plate) - volume(*result);
    std::printf("a plate's inward corner of %g degrees, one edge %s: %.5f mm3 taken away of %.5f\n", kKink,
                chamfered ? "chamfered" : "rounded", taken, expected[chamfered ? 0 : 1]);
    CHECK(std::abs(taken - expected[chamfered ? 0 : 1]) <= 0.02 * expected[chamfered ? 0 : 1]);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_one_edge_at_ridge_or_valley) {
  test::guarded("test_boss_on_a_rim", test::test_boss_on_a_rim);
  test::guarded("test_boss_across_a_ridge_flat_on_one_side", test::test_boss_across_a_ridge_flat_on_one_side);
  test::guarded("test_hole_across_a_straight_valley", test::test_hole_across_a_straight_valley);
  test::guarded("test_hole_across_a_round_valley", test::test_hole_across_a_round_valley);
  test::guarded("test_a_plates_inward_corner_is_no_valley", test::test_a_plates_inward_corner_is_no_valley);
  if (test::failures != 0) {
    std::printf("%d check(s) failed\n", test::failures);
  }
  return test::failures == 0 ? 0 : 1;
}
