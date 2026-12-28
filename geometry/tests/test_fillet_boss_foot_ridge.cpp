// SPDX-License-Identifier: MIT
// A boss's foot rounded across the ridge of a symmetric draft (mitcad#6953,
// MitCad Cloud report #2525).
//
// A block 88 x 88 x 12 with a boss of radius 20 on it; the block's top is
// drafted about the plane y = 0 through the boss's axis, Symmetric with Move
// Parting Line: a roof whose ridge runs along x, its ends kept at y = +-44.
// The boss stands across the ridge, so its foot is two arcs that meet at the
// ridge's ends (x = +-20). Both are rounded together, the ridge left sharp.
//
// - The seam of the boss's cylinder at the ridge's end, as an extruded circle
//   has it (the report), and away from it: the same body either way.
// - Each arc in two edges that meet halfway: a second symmetric draft, of the
//   boss's end about x = 0, cuts the whole body there and leaves the foot in
//   four edges, as in the reported design.
// - The radii 0.5, 2 and 4 with a draft of 3 degrees, and 2 with 8 degrees.
// - A slighter ridge, 2.5 and 1 degrees: its slopes count as tangent for a
//   contour (within a tenth of a radian), and the arcs still meet at it.
// - The volume added is that between the foot and the ball that rolls along
//   one slope, over the ridge touching it and the boss, and along the other,
//   integrated here without OCCT.
// - The foot chamfered in the same way.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRep_Tool.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

const double kHalf = 44.0;
const double kHeight = 12.0;
const double kBoss = 20.0;

double radians(double degrees) { return degrees * kPi / 180.0; }

// The drafted block with its boss, the boss's seam at `seam` degrees from
// the ridge. `quartered`: the boss's end drafted about x = 0 as well.
ShapePtr roof_with_boss(double draft_degrees, double seam, bool quartered = false) {
  PrimitiveSpec box;
  box.feature = "F1";
  box.frame.origin = gp_Pnt(-kHalf, -kHalf, 0.0);
  box.kind = PrimitiveKind::Box;
  box.a = 2.0 * kHalf;
  box.b = 2.0 * kHalf;
  box.c = kHeight;
  PrimitiveSpec boss;
  boss.feature = "F2";
  const double at = radians(seam);
  boss.frame.origin = gp_Pnt(0.0, 0.0, 1.0);
  boss.frame.x_axis = gp_Dir(std::cos(at), std::sin(at), 0.0);
  boss.frame.y_axis = gp_Dir(-std::sin(at), std::cos(at), 0.0);
  boss.kind = PrimitiveKind::Cylinder;
  boss.a = kBoss;
  boss.c = 34.0;
  const ShapePtr block = primitive(box);
  const ShapePtr joined = boolean(BooleanOp::Join, {block.get()}, *primitive(boss)).pieces.at(0).shape;
  DraftSpec spec;
  spec.faces = {"F1:top"};
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0)));
  spec.angle = radians(draft_degrees);
  spec.angle2 = spec.angle;
  spec.move_parting_line = true;
  const ShapePtr roof = draft("F3", *joined, spec);
  if (!quartered) {
    return roof;
  }
  spec.faces = {"F2:top"};
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0)));
  return draft("F5", *roof, spec);
}

// The names of the edges between the boss's side and the block's top.
std::vector<std::string> foot_of(const Shape& body) {
  std::vector<std::string> foot;
  for (int i = 0; i < body.edge_count(); ++i) {
    const std::string& name = body.edge_name(i);
    if (name.find("F2:side0") != std::string::npos && name.find("F1:top") != std::string::npos) {
      foot.push_back(name);
    }
  }
  return foot;
}

// The height over the ridge of the ball's centre at y: r off the slope, or
// over the ridge itself where the ball rests on that.
double centre_height(double y, double r, double draft) {
  if (std::abs(y) >= r * std::sin(draft)) {
    return r / std::cos(draft) - std::abs(y) * std::tan(draft);
  }
  return std::sqrt(r * r - y * y);
}

// The lowest point over (d, a), polar about the boss's axis, of the balls
// that touch the boss and the roof: their centres lie kBoss + r from the axis.
double underside(double d, double a, double r, double draft) {
  const double x = d * std::cos(a);
  const double y = d * std::sin(a);
  const auto at = [&](double b) {
    const double cx = (kBoss + r) * std::cos(b);
    const double cy = (kBoss + r) * std::sin(b);
    const double inside = r * r - (cx - x) * (cx - x) - (cy - y) * (cy - y);
    return inside > 0.0 ? centre_height(cy, r, draft) - std::sqrt(inside) : 1.0 + r - inside;
  };
  const double step = r / (kBoss + r) / 30.0;
  double best = a;
  for (int i = -30; i <= 30; ++i) {
    const double b = a + i * step;
    if (at(b) < at(best)) {
      best = b;
    }
  }
  double low = best - step;
  double high = best + step;
  const double golden = 0.5 * (std::sqrt(5.0) - 1.0);
  for (int i = 0; i < 40; ++i) {
    const double one = high - golden * (high - low);
    const double two = low + golden * (high - low);
    if (at(one) < at(two)) {
      high = two;
    } else {
      low = one;
    }
  }
  return at(0.5 * (low + high));
}

// How far from the boss's axis the ball touches the roof at the angle a:
// straight under its centre on the ridge, uphill of it on a slope.
double reach(double a, double r, double draft) {
  const auto contact = [&](double b) {
    return std::array<double, 2>{(kBoss + r) * std::cos(b),
                                 std::max((kBoss + r) * std::sin(b) - r * std::sin(draft), 0.0)};
  };
  double low = a;
  double high = std::min(a + 2.0 * r / (kBoss + r), 0.5 * kPi);
  for (int i = 0; i < 60; ++i) {
    const double middle = 0.5 * (low + high);
    const std::array<double, 2> at = contact(middle);
    if (std::atan2(at[1], at[0]) < a) {
      low = middle;
    } else {
      high = middle;
    }
  }
  const std::array<double, 2> at = contact(0.5 * (low + high));
  return std::hypot(at[0], at[1]);
}

// The volume between the boss, the roof and the ball's underside, up to where
// the ball touches the roof.
double rounding_volume(double r, double draft) {
  const std::array<double, 5> points{-0.9061798459386640, -0.5384693101056831, 0.0, 0.5384693101056831,
                                     0.9061798459386640};
  const std::array<double, 5> weights{0.2369268850561891, 0.4786286704993665, 0.5688888888888889, 0.4786286704993665,
                                      0.2369268850561891};
  // One quarter; the ball rests on the ridge up to `turn`.
  const double turn = r * std::sin(draft) / (kBoss + r);
  std::vector<double> cuts{0.0, 0.5 * turn, turn, 2.0 * turn, r / (kBoss + r), 0.4, 0.9, 0.5 * kPi};
  std::sort(cuts.begin(), cuts.end());
  double total = 0.0;
  for (std::size_t c = 0; c + 1 < cuts.size(); ++c) {
    const double half = 0.5 * (cuts[c + 1] - cuts[c]);
    for (std::size_t i = 0; i < points.size(); ++i) {
      const double a = cuts[c] + half * (1.0 + points[i]);
      const double wide = reach(a, r, draft) - kBoss;
      // d = kBoss + wide s^2: the underside is steep beside the boss.
      for (int k = 0; k < 8; ++k) {
        for (std::size_t j = 0; j < points.size(); ++j) {
          const double s = (k + 0.5 + 0.5 * points[j]) / 8.0;
          const double d = kBoss + wide * s * s;
          const double height = underside(d, a, r, draft) + d * std::sin(a) * std::tan(draft);
          total += std::max(height, 0.0) * d * 2.0 * wide * s * weights[j] / 16.0 * weights[i] * half;
        }
      }
    }
  }
  return 4.0 * total;
}

double loosest(const Shape& shape) {
  double tolerance = 0.0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_VERTEX); it.More(); it.Next()) {
    tolerance = std::max(tolerance, BRep_Tool::Tolerance(TopoDS::Vertex(it.Current())));
  }
  return tolerance;
}

bool one_valid_solid(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  return solids == 1 && BRepCheck_Analyzer(shape.occt()).IsValid();
}

// The integral itself, on a flat floor: the square less the quarter circle,
// turned round the boss.
void test_integral() {
  const double r = 2.0;
  const double area = r * r * (1.0 - 0.25 * kPi);
  // The section's centroid from the boss.
  const double centroid = (r * r * r * (0.5 - 0.25 * kPi) + r * r * r / 3.0) / area;
  CHECK_NEAR_TOL(rounding_volume(r, 1e-12), 2.0 * kPi * (kBoss + centroid) * area, 1e-6);
}

void check_rounded(double draft_degrees, double seam, double r, bool quartered = false) {
  const ShapePtr body = roof_with_boss(draft_degrees, seam, quartered);
  CHECK(one_valid_solid(*body));
  const std::vector<std::string> foot = foot_of(*body);
  // (A seam between the arcs splits one of them, the second draft both.)
  CHECK(foot.size() == (quartered ? 4u : seam == 0.0 ? 2u : 3u));
  const ShapePtr result = fillet("F4", *body, foot, r);
  CHECK(one_valid_solid(*result));
  const double added = volume(*result) - volume(*body);
  const double wanted = rounding_volume(r, radians(draft_degrees));
  std::printf("draft %g, seam at %g, radius %g, %d edges: %.5f mm3 added, %.5f wanted, tolerance %.2g\n", draft_degrees,
              seam, r, static_cast<int>(foot.size()), added, wanted, loosest(*result));
  CHECK(std::abs(added - wanted) <= 3e-4 * wanted);
  // (The two roundings touch the boss, and so each other, where they meet on
  // it: the curve between them is to end there, not run on past the point.)
  CHECK(loosest(*result) < 0.03);
  // The ridge stays: both slopes, each one face (the rounding's own faces
  // are F4's).
  CHECK(!result->find_faces("F1:top#0").empty());
  CHECK(!result->find_faces("F1:top#1").empty());
}

void test_seam_at_the_ridge() {
  for (const double r : {2.0, 0.5, 4.0}) {
    check_rounded(3.0, 0.0, r);
  }
}

void test_arcs_in_two_edges() {
  for (const double r : {2.0, 0.5, 4.0}) {
    check_rounded(3.0, 0.0, r, true);
  }
  check_rounded(1.0, 0.0, 2.0, true);
}

void test_seam_away_from_the_ridge() { check_rounded(3.0, 45.0, 2.0); }

void test_steeper() { check_rounded(8.0, 0.0, 2.0); }

void test_slight_ridge() {
  for (const double draft_degrees : {2.5, 1.0}) {
    check_rounded(draft_degrees, 0.0, 2.0);
    check_rounded(draft_degrees, 45.0, 2.0);
  }
}

// Equal distances of 2 on the wall and on the slopes: more than the ball's
// 2 leaves, the section a triangle instead of the square less a quarter
// circle.
void check_chamfered(double draft_degrees) {
  const ShapePtr body = roof_with_boss(draft_degrees, 0.0);
  const std::vector<std::string> foot = foot_of(*body);
  CHECK(foot.size() == 2);
  ChamferSpec spec;
  spec.distance = 2.0;
  const ShapePtr result = chamfer("F4", *body, foot, spec);
  CHECK(one_valid_solid(*result));
  const double added = volume(*result) - volume(*body);
  const double round = rounding_volume(2.0, radians(draft_degrees));
  std::printf("draft %g, chamfer: %.5f mm3 added, the rounding %.5f\n", draft_degrees, added, round);
  CHECK(added > 2.0 * round && added < 2.8 * round);
  CHECK(loosest(*result) < 1e-3);
}

void test_chamfer() {
  check_chamfered(3.0);
  check_chamfered(1.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_boss_foot_ridge) {
  test::guarded("test_integral", test::test_integral);
  test::guarded("test_seam_at_the_ridge", test::test_seam_at_the_ridge);
  test::guarded("test_arcs_in_two_edges", test::test_arcs_in_two_edges);
  test::guarded("test_seam_away_from_the_ridge", test::test_seam_away_from_the_ridge);
  test::guarded("test_steeper", test::test_steeper);
  test::guarded("test_slight_ridge", test::test_slight_ridge);
  test::guarded("test_chamfer", test::test_chamfer);
  if (test::failures != 0) {
    std::printf("%d check(s) failed\n", test::failures);
  }
  return test::failures == 0 ? 0 : 1;
}
