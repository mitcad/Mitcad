// SPDX-License-Identifier: MIT
// Two edges that meet in a slight straight valley dressed at once
// (mitcad#7267, the follow-up of mitcad#7191).
//
// A floor flat at y < 0 that rises by 3 degrees at y > 0, and a hole of radius
// 8 down through it, its axis on the valley.
//
// - Both edges of the hole's mouth chamfered at once with 1, whichever is
//   given first, the hole's seam in the valley and 45 degrees from it: one
//   valid solid of the size asked for, not 0.1 % smaller, the volume taken
//   away within 0.05 percent of what the two edges take away, each chamfered
//   alone.
// - The same with 2 across a round valley, a flat floor with a cone of 3
//   degrees rising from its rim.
// - The hole run out to one side as a slot: its round end rounded with 1.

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
constexpr double kRim = 20.0;     // a round valley's flat floor
constexpr double kBottom = 12.0;  // the valley's height

double rad(double degrees) { return degrees * kPi / 180.0; }

ShapePtr cut(const ShapePtr& body, const PrimitiveSpec& tool) {
  return boolean(BooleanOp::Cut, {body.get()}, *primitive(tool)).pieces.at(0).shape;
}

PrimitiveSpec box(const char* feature, const gp_Pnt& corner, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = corner;
  spec.kind = PrimitiveKind::Box;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return spec;
}

// A body with a hole down through a valley: its mouth's height over a point,
// whether a point is on the valley's first side, and the hole's axis on x.
struct Mouth {
  ShapePtr body;
  std::function<double(double, double)> height;
  std::function<bool(double, double)> first;
  double at = 0.0;
};

void drill(Mouth& mouth, double seam) {
  PrimitiveSpec hole;
  hole.feature = "F9";
  hole.frame.origin = gp_Pnt(mouth.at, 0.0, -5.0);
  hole.frame.x_axis = gp_Dir(std::cos(rad(seam)), std::sin(rad(seam)), 0.0);
  hole.frame.y_axis = gp_Dir(-std::sin(rad(seam)), std::cos(rad(seam)), 0.0);
  hole.kind = PrimitiveKind::Cylinder;
  hole.a = kHole;
  hole.c = 60.0;
  mouth.body = cut(mouth.body, hole);
}

// A floor flat at y < 0, rising by `degrees` at y > 0.
Mouth in_straight_valley(double degrees, double seam) {
  Mouth mouth;
  mouth.body = primitive(box("F1", gp_Pnt(-30.0, -30.0, 0.0), 60.0, 60.0, kBottom + 10.0));
  PrimitiveSpec over = box("F2", gp_Pnt(40.0, 0.0, kBottom), 80.0, 80.0, 60.0);
  over.frame.x_axis = gp_Dir(-1.0, 0.0, 0.0);
  over.frame.y_axis = gp_Dir(0.0, -1.0, 0.0);
  mouth.body = cut(mouth.body, over);
  over = box("F3", gp_Pnt(-40.0, 0.0, kBottom), 80.0, 80.0, 60.0);
  over.frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  over.frame.y_axis = gp_Dir(0.0, std::cos(rad(degrees)), std::sin(rad(degrees)));
  mouth.body = cut(mouth.body, over);
  mouth.height = [degrees](double, double y) { return kBottom + std::max(y, 0.0) * std::tan(rad(degrees)); };
  mouth.first = [](double, double y) { return y < 0.0; };
  drill(mouth, seam);
  return mouth;
}

// A flat floor with a cone rising from its rim by `degrees`.
Mouth in_round_valley(double degrees, double seam) {
  const double rise = 24.0 * std::tan(rad(degrees));
  PrimitiveSpec cone;
  cone.feature = "F2";
  cone.frame.origin = gp_Pnt(0.0, 0.0, kBottom);
  cone.kind = PrimitiveKind::Cone;
  cone.a = kRim;
  cone.b = 44.0;
  cone.c = rise;
  Mouth mouth;
  mouth.body = cut(primitive(box("F1", gp_Pnt(-30.0, -30.0, 0.0), 60.0, 60.0, kBottom + 0.75 * rise)), cone);
  mouth.height = [degrees](double x, double y) {
    return kBottom + std::max(std::hypot(x, y) - kRim, 0.0) * std::tan(rad(degrees));
  };
  mouth.first = [](double x, double y) { return std::hypot(x, y) < kRim; };
  mouth.at = kRim;
  drill(mouth, seam);
  return mouth;
}

// The mouth's edges, those on the valley's first side first or last.
std::vector<std::string> edges_on(const Mouth& mouth, bool first) {
  const Shape& body = *mouth.body;
  std::vector<std::string> names;
  for (int i = 0; i < body.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(body.edge(i));
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::abs(std::hypot(middle.X() - mouth.at, middle.Y()) - kHole) < 1.0e-4 &&
        std::abs(middle.Z() - mouth.height(middle.X(), middle.Y())) < 1.0e-4 &&
        mouth.first(middle.X(), middle.Y()) == first) {
      names.push_back(body.edge_name(i));
    }
  }
  return names;
}

std::vector<std::string> both_edges(const Mouth& mouth, bool first) {
  std::vector<std::string> edges = edges_on(mouth, first);
  const std::vector<std::string> others = edges_on(mouth, !first);
  edges.insert(edges.end(), others.begin(), others.end());
  return edges;
}

double taken_by(const ShapePtr& body, const ShapePtr& result) {
  int solids = 0;
  for (TopExp_Explorer it(result->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  // (Its size as asked: one that fails is tried again 0.1 % smaller.)
  for (const std::string& info : result->infos()) {
    std::printf("the result says: %s\n", info.c_str());
    CHECK(info.find("smaller than asked") == std::string::npos);
  }
  return volume(*body) - volume(*result);
}

double bevelled(const ShapePtr& body, const std::vector<std::string>& edges, double size) {
  CHECK(!edges.empty());
  ChamferSpec spec;
  spec.distance = size;
  return taken_by(body, chamfer("F10", *body, edges, spec));
}

void check_chamfered(const char* what, const Mouth& mouth, double alone, double size) {
  for (const bool first : {true, false}) {
    const double both = bevelled(mouth.body, both_edges(mouth, first), size);
    std::printf("%s, chamfered with %g: the two edges alone take %.5f mm3 away, both at once %.5f\n", what, size, alone,
                both);
    // (0.1 % smaller, as a chamfer that fails at its size is tried again,
    // takes 0.2 percent less away.)
    CHECK(std::abs(both - alone) <= 0.0005 * alone);
  }
}

double each_alone(const Mouth& mouth, double size) {
  const double first = bevelled(mouth.body, edges_on(mouth, true), size);
  const double alone = first + bevelled(mouth.body, edges_on(mouth, false), size);
  CHECK(alone > 10.0);
  return alone;
}

void test_mouth_in_a_straight_valley_chamfered() {
  const Mouth mouth = in_straight_valley(3.0, 0.0);
  const double alone = each_alone(mouth, 1.0);
  check_chamfered("a straight valley, the hole's seam in it", mouth, alone, 1.0);
  check_chamfered("a straight valley, the hole's seam at 45 degrees", in_straight_valley(3.0, 45.0), alone, 1.0);
}

void test_mouth_in_a_round_valley_chamfered_with_2() {
  const Mouth mouth = in_round_valley(3.0, 0.0);
  check_chamfered("a round valley", mouth, each_alone(mouth, 2.0), 2.0);
}

// The slot's long sides, 30 each, go on from its round end tangentially and
// are rounded along with it: a section of cot(half their angle with the floor)
// less the ball's part of it. The round end is half the whole hole's mouth.
double section(double slope) {
  const double angle = rad(90.0 + slope);
  return 1.0 / std::tan(0.5 * angle) - 0.5 * (kPi - angle);
}

void test_round_end_of_a_slot_rounded() {
  Mouth slot = in_straight_valley(3.0, 0.0);
  const double mouth = taken_by(slot.body, fillet("F12", *slot.body, both_edges(slot, true), 1.0));
  const double expected = 30.0 * (section(0.0) + section(3.0)) + 0.5 * mouth;
  slot.body = cut(slot.body, box("F11", gp_Pnt(-50.0, -kHole, -5.0), 50.0, 2.0 * kHole, 60.0));
  for (const bool first : {true, false}) {
    const std::vector<std::string> edges = both_edges(slot, first);
    CHECK(edges.size() == 2);
    const double rounded = taken_by(slot.body, fillet("F12", *slot.body, edges, 1.0));
    std::printf("a slot's round end rounded with 1: %.5f mm3 taken away, %.5f belong\n", rounded, expected);
    CHECK(std::abs(rounded - expected) <= 0.002 * expected);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(dressup_in_slight_straight_valley) {
  test::guarded("test_mouth_in_a_straight_valley_chamfered", test::test_mouth_in_a_straight_valley_chamfered);
  test::guarded("test_mouth_in_a_round_valley_chamfered_with_2", test::test_mouth_in_a_round_valley_chamfered_with_2);
  test::guarded("test_round_end_of_a_slot_rounded", test::test_round_end_of_a_slot_rounded);
  if (test::failures != 0) {
    std::printf("%d check(s) failed\n", test::failures);
  }
  return test::failures == 0 ? 0 : 1;
}
