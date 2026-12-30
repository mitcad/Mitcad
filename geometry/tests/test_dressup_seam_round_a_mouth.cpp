// SPDX-License-Identifier: MIT
// A hole's mouth in a valley, rounded and chamfered wherever the hole's seam
// lies (mitcad#7268, the follow-up of mitcad#7191).
//
// A hole of radius 8 goes down through a valley: its mouth is two edges that
// meet in the valley. The hole's wall is one face, cut open along its seam,
// and the seam's place is of no account to the shape.
//
// - A flat floor of radius 20 with a cone of 3 or 6 degrees rising from its
//   rim, the hole's axis on the rim, both edges rounded at once with 1. With
//   the seam at 103 degrees, where the flat side's rounding begins, the body
//   was not valid and 185 or 226 mm3 smaller; at 257 degrees, on the other
//   side, the rounding of 6 degrees failed. It is one valid solid, its
//   volume within 1 percent of the one with the seam at 0.
// - A straight valley, flat on one side and rising by 3 degrees on the other,
//   or by 1.5 on each, one edge dressed alone and the seam 45 or 90 degrees
//   from the valley: the edge of the side without the seam took 5.74 mm3 away
//   where 5.54 belong. The two edges alone take away together what both at
//   once do, within 1 percent.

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

// A floor rising by `first` degrees at y < 0, and by `second` at y > 0.
Mouth in_straight_valley(double first, double second, double seam) {
  Mouth mouth;
  mouth.body = block(kBottom + 10.0);
  for (const double away : {-1.0, 1.0}) {
    const double angle = (away < 0.0 ? first : second) * kPi / 180.0;
    PrimitiveSpec over;
    over.feature = away < 0.0 ? "F2" : "F3";
    over.kind = PrimitiveKind::Box;
    over.frame.origin = gp_Pnt(-away * 40.0, 0.0, kBottom);
    over.frame.x_axis = gp_Dir(away, 0.0, 0.0);
    over.frame.y_axis = gp_Dir(0.0, away * std::cos(angle), std::sin(angle));
    over.a = 80.0;
    over.b = 80.0;
    over.c = 60.0;
    mouth.body = cut(mouth.body, over);
  }
  mouth.height = [first, second](double, double y) {
    return kBottom + std::abs(y) * slope_of(y < 0.0 ? first : second);
  };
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

// What the edges' dressup with 1 takes away.
double taken(const ShapePtr& body, const std::vector<std::string>& edges, bool chamfered) {
  CHECK(!edges.empty());
  ChamferSpec spec;
  spec.distance = 1.0;
  const ShapePtr result = chamfered ? chamfer("F10", *body, edges, spec) : fillet("F10", *body, edges, 1.0);
  CHECK(one_valid_solid(*result));
  return volume(*body) - volume(*result);
}

double both_at_once(const Mouth& mouth, bool chamfered) {
  std::vector<std::string> edges = edges_on(mouth, true);
  const std::vector<std::string> second = edges_on(mouth, false);
  edges.insert(edges.end(), second.begin(), second.end());
  return taken(mouth.body, edges, chamfered);
}

void test_both_edges_rounded_with_the_seam_where_a_rounding_begins() {
  for (const double degrees : {3.0, 6.0}) {
    const double right = both_at_once(in_round_valley(degrees, 0.0), false);
    CHECK(right > 9.0);
    CHECK(right < 11.0);
    for (const double seam : {103.0, 257.0}) {
      const double moved = both_at_once(in_round_valley(degrees, seam), false);
      std::printf("a round valley of %g degrees, both edges rounded: %.5f mm3 taken away, %.5f with the seam at %g\n",
                  degrees, right, moved, seam);
      CHECK(std::abs(moved - right) <= 0.01 * right);
    }
  }
}

// Each edge alone, the seam away from the valley, against both at once.
void check_each_alone(double first, double second, double seam) {
  const Mouth moved = in_straight_valley(first, second, seam);
  for (const bool chamfered : {false, true}) {
    const double low = taken(moved.body, edges_on(moved, true), chamfered);
    const double high = taken(moved.body, edges_on(moved, false), chamfered);
    const double right = both_at_once(moved, chamfered);
    std::printf("a valley of %g and %g degrees, the seam at %g, each edge %s alone: %.5f and %.5f mm3 taken away, "
                "together %.5f of %.5f\n",
                first, second, seam, chamfered ? "chamfered" : "rounded", low, high, low + high, right);
    CHECK(right > 10.0);
    CHECK(std::abs(low + high - right) <= 0.01 * right);
  }
}

void test_one_edge_alone_with_the_seam_away_from_the_valley() {
  check_each_alone(0.0, 3.0, 45.0);
  check_each_alone(1.5, 1.5, 90.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(dressup_seam_round_a_mouth) {
  test::guarded("test_both_edges_rounded_with_the_seam_where_a_rounding_begins",
                test::test_both_edges_rounded_with_the_seam_where_a_rounding_begins);
  test::guarded("test_one_edge_alone_with_the_seam_away_from_the_valley",
                test::test_one_edge_alone_with_the_seam_away_from_the_valley);
  if (test::failures != 0) {
    std::printf("%d check(s) failed\n", test::failures);
  }
  return test::failures == 0 ? 0 : 1;
}
