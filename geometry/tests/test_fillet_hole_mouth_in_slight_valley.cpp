// SPDX-License-Identifier: MIT
// Both edges of a hole's mouth in a slight valley dressed at once
// (mitcad#7191, the follow-up of mitcad#7150).
//
// A flat floor of radius 20 with a cone of 3 degrees rising from its rim: a
// round valley. A hole of radius 8 goes down through it, its axis on the rim:
// its mouth is two edges that meet in the valley. Both rounded at once with 1
// gave a body that was not valid and was 696 mm3 larger (the hole's seam at
// 0 degrees) or 659 mm3 (at 180), where the rounding takes 10.5 mm3 away.
//
// - Both edges at once give one valid solid, and take away what the two
//   edges, each rounded alone, take away together, within 1 percent. So too
//   with the seam at 100 degrees, just before the mouth crosses the valley.
// - The same chamfered, and across a straight valley. There the face beyond
//   the valley is a plane: a rounding of one edge alone was built again, cut
//   off at that plane, and refused as running out before the valley.
// - A plate whose one side kinks inwards by 1.4 degrees, the two edges of
//   its top there selected: one chain, rounded on over the kink.

#include <algorithm>
#include <cmath>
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

constexpr double kHole = 8.0;
constexpr double kRim = 20.0;     // the flat floor's radius
constexpr double kBottom = 12.0; // the valley's height

double slope_of(double degrees) { return std::tan(degrees * kPi / 180.0); }

ShapePtr cut(const ShapePtr& body, const PrimitiveSpec& tool) {
  return boolean(BooleanOp::Cut, {body.get()}, *primitive(tool)).pieces.at(0).shape;
}

ShapePtr block(double height) {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.frame.origin = gp_Pnt(-30.0, -30.0, 0.0);
  spec.kind = PrimitiveKind::Box;
  spec.a = 60.0;
  spec.b = 60.0;
  spec.c = height;
  return primitive(spec);
}

// A body with a hole down through a valley: its mouth's height over a point,
// and whether a point is on the valley's first side.
struct Mouth {
  ShapePtr body;
  std::function<double(double, double)> height;
  std::function<bool(double, double)> first;
  double at = 0.0; // the hole's axis on x
};

void drill(Mouth& mouth, double seam) {
  const double turn = seam * kPi / 180.0;
  PrimitiveSpec hole;
  hole.feature = "F9";
  hole.frame.origin = gp_Pnt(mouth.at, 0.0, -5.0);
  hole.frame.x_axis = gp_Dir(std::cos(turn), std::sin(turn), 0.0);
  hole.frame.y_axis = gp_Dir(-std::sin(turn), std::cos(turn), 0.0);
  hole.kind = PrimitiveKind::Cylinder;
  hole.a = kHole;
  hole.c = 60.0;
  mouth.body = cut(mouth.body, hole);
}

// The flat floor with a cone rising from its rim by `degrees`.
Mouth in_round_valley(double degrees, double seam) {
  const double rise = 24.0 * slope_of(degrees);
  PrimitiveSpec cone;
  cone.feature = "F2";
  cone.frame.origin = gp_Pnt(0.0, 0.0, kBottom);
  cone.kind = PrimitiveKind::Cone;
  cone.a = kRim;
  cone.b = 44.0;
  cone.c = rise;
  Mouth mouth;
  mouth.body = cut(block(kBottom + 0.75 * rise), cone);
  mouth.height = [degrees](double x, double y) {
    return kBottom + std::max(std::hypot(x, y) - kRim, 0.0) * slope_of(degrees);
  };
  mouth.first = [](double x, double y) { return std::hypot(x, y) < kRim; };
  mouth.at = kRim;
  drill(mouth, seam);
  return mouth;
}

// A floor flat at y < 0, rising by `degrees` at y > 0.
Mouth in_straight_valley(double degrees, double seam) {
  const double angle = degrees * kPi / 180.0;
  Mouth mouth;
  mouth.body = block(kBottom + 10.0);
  PrimitiveSpec over;
  over.kind = PrimitiveKind::Box;
  over.a = 80.0;
  over.b = 80.0;
  over.c = 60.0;
  over.feature = "F2";
  over.frame.origin = gp_Pnt(40.0, 0.0, kBottom);
  over.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  over.frame.y_axis = gp_Dir(0.0, -1.0, 0.0);
  mouth.body = cut(mouth.body, over);
  over.feature = "F3";
  over.frame.origin = gp_Pnt(-40.0, 0.0, kBottom);
  over.frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  over.frame.y_axis = gp_Dir(0.0, std::cos(angle), std::sin(angle));
  mouth.body = cut(mouth.body, over);
  mouth.height = [degrees](double, double y) { return kBottom + std::max(y, 0.0) * slope_of(degrees); };
  mouth.first = [](double, double y) { return y < 0.0; };
  drill(mouth, seam);
  return mouth;
}

std::vector<std::string> edges_where(const Shape& body, const std::function<bool(const gp_Pnt&)>& keep) {
  std::vector<std::string> names;
  for (int i = 0; i < body.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(body.edge(i));
    if (keep(curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())))) {
      names.push_back(body.edge_name(i));
    }
  }
  return names;
}

std::vector<std::string> edges_on(const Mouth& mouth, bool first) {
  return edges_where(*mouth.body, [&](const gp_Pnt& middle) {
    return std::abs(std::hypot(middle.X() - mouth.at, middle.Y()) - kHole) < 1.0e-4 &&
           std::abs(middle.Z() - mouth.height(middle.X(), middle.Y())) < 1.0e-4 &&
           mouth.first(middle.X(), middle.Y()) == first;
  });
}

bool one_valid_solid(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  return solids == 1 && BRepCheck_Analyzer(shape.occt()).IsValid();
}

// What the edges' dressup with `size` takes away.
double taken(const ShapePtr& body, const std::vector<std::string>& edges, bool chamfered, double size) {
  CHECK(!edges.empty());
  ChamferSpec spec;
  spec.distance = size;
  const ShapePtr result = chamfered ? chamfer("F10", *body, edges, spec) : fillet("F10", *body, edges, size);
  CHECK(one_valid_solid(*result));
  return volume(*body) - volume(*result);
}

void check_both_at_once(const char* what, const Mouth& mouth, double seam, bool chamfered) {
  std::vector<std::string> edges = edges_on(mouth, true);
  const std::vector<std::string> second = edges_on(mouth, false);
  const double alone = taken(mouth.body, edges, chamfered, 1.0) + taken(mouth.body, second, chamfered, 1.0);
  edges.insert(edges.end(), second.begin(), second.end());
  const double both = taken(mouth.body, edges, chamfered, 1.0);
  std::printf("%s, the hole's seam at %g, %s: the two edges alone take %.5f mm3 away, both at once %.5f\n", what, seam,
              chamfered ? "chamfered" : "rounded", alone, both);
  CHECK(alone > 5.0);
  CHECK(std::abs(both - alone) <= 0.01 * alone);
}

void test_rounded_in_a_round_valley() {
  for (const double seam : {0.0, 180.0, 100.0}) {
    check_both_at_once("a round valley of 3 degrees", in_round_valley(3.0, seam), seam, false);
  }
}

void test_chamfered_in_a_round_valley() {
  check_both_at_once("a round valley of 3 degrees", in_round_valley(3.0, 0.0), 0.0, true);
}

void test_rounded_in_a_straight_valley() {
  check_both_at_once("a straight valley of 3 degrees", in_straight_valley(3.0, 0.0), 0.0, false);
}

// A block 60 x 60 x 1 cut back at y > 0 by two boxes, each turned by 0.7
// degrees about the middle of that side.
void test_a_rim_that_kinks_inwards_stays_one_chain() {
  constexpr double kSize = 0.263;
  constexpr double kKink = 0.7;
  ShapePtr plate = block(1.0);
  for (const double away : {-1.0, 1.0}) {
    const double angle = kKink * kPi / 180.0;
    PrimitiveSpec beyond;
    beyond.feature = away < 0.0 ? "F2" : "F3";
    beyond.kind = PrimitiveKind::Box;
    // (x along the side, z up: the box lies on the side's other hand.)
    beyond.frame.origin = gp_Pnt(0.0, 0.0, away < 0.0 ? 5.0 : -5.0);
    beyond.frame.x_axis = gp_Dir(away * std::cos(angle), std::sin(angle), 0.0);
    beyond.frame.y_axis = gp_Dir(-away * std::sin(angle), std::cos(angle), 0.0);
    beyond.a = 50.0;
    beyond.b = 50.0;
    beyond.c = 10.0;
    plate = cut(plate, beyond);
  }
  const std::vector<std::string> edges = edges_where(*plate, [](const gp_Pnt& middle) {
    return std::abs(middle.Z() - 1.0) < 1.0e-6 && std::abs(std::abs(middle.X()) - 15.0) < 0.1 &&
           std::abs(middle.Y()) < 1.0;
  });
  CHECK(edges.size() == 2);
  if (edges.size() != 2) {
    return;
  }
  const double length = 60.0 / std::cos(kKink * kPi / 180.0);
  const double rounded = taken(plate, edges, false, kSize);
  const double expected = (1.0 - 0.25 * kPi) * kSize * kSize * length;
  const double bevelled = taken(plate, edges, true, kSize);
  const double section = 0.5 * kSize * kSize * length;
  std::printf("a rim that kinks inwards: rounded, %.5f mm3 taken away of %.5f; chamfered, %.5f of %.5f\n", rounded,
              expected, bevelled, section);
  CHECK(std::abs(rounded - expected) <= 0.01 * expected);
  CHECK(std::abs(bevelled - section) <= 0.01 * section);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_hole_mouth_in_slight_valley) {
  test::guarded("test_rounded_in_a_round_valley", test::test_rounded_in_a_round_valley);
  test::guarded("test_chamfered_in_a_round_valley", test::test_chamfered_in_a_round_valley);
  test::guarded("test_rounded_in_a_straight_valley", test::test_rounded_in_a_straight_valley);
  test::guarded("test_a_rim_that_kinks_inwards_stays_one_chain", test::test_a_rim_that_kinks_inwards_stays_one_chain);
  if (test::failures != 0) {
    std::printf("%d check(s) failed\n", test::failures);
  }
  return test::failures == 0 ? 0 : 1;
}
