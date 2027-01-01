// SPDX-License-Identifier: MIT
// Port patch 9113: the foot of a boss up to 0.00001 mm less deep than the ball
// reaches, rounded up to the walls of an arm, whatever the last digits are
// (W-1113).
//
// The arm and the boss of port patches 8286 and 8317, a cone below the boss or
// none. Near the end of the foot the ball's torus and the wall all but touch, and
// where no seam lies there the wall's cut was sought on their intersection: with
// the seams at chance angles up to 7 of 40 such bodies were not built, and others
// with the processor set to round upwards, or on another platform. Each body is
// compared with an integral of the ball's sections made apart from OCCT.
//
// The last digits are turned in two ways: by the seams' angles with normal
// rounding, on every platform, and by the processor's rounding, where the maths
// library keeps sin and cos to the last digits with it.

#include <algorithm>
#include <cfenv>
#include <cmath>
#include <cstdio>
#include <limits>
#include <random>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Torus.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi        = 3.14159265358979323846;
constexpr double kBoss      = 10.0; // the boss's radius
constexpr double kMiddle    = 75.0; // its axis, along y
constexpr double kUnderside = 12.0; // the arm's underside
constexpr double kThick     = 5.0;  // and its thickness
constexpr double kRadius    = 2.0;
constexpr double kNear      = 1e-4;
constexpr double kNoCone    = -1.0;

// The angle of the tangent points past the boss's middle.
double past_the_middle() { return std::asin(1.0 / 15.0); }

gp_Ax2 axes(double height, double degrees) {
  const double turn = degrees * kPi / 180.0;
  return gp_Ax2(gp_Pnt(0, kMiddle, height), gp_Dir(0, 0, 1), gp_Dir(std::cos(turn), std::sin(turn), 0));
}

TopoDS_Shape joined(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse join(a, b);
  if (!join.IsDone() || join.HasErrors()) {
    return TopoDS_Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(join.Shape(), true, true, false);
  unify.Build();
  return unify.Shape();
}

// The arm whose walls are tangent to the boss.
TopoDS_Shape tangent_arm() {
  const double a  = past_the_middle();
  const double tx = kBoss * std::cos(a), ty = kMiddle + kBoss * std::sin(a);
  const double wy = 48.0, wx = tx + (ty - wy) * std::tan(a);

  BRepBuilderAPI_MakePolygon outline(gp_Pnt(-wx, wy, kUnderside), gp_Pnt(wx, wy, kUnderside), gp_Pnt(tx, ty, kUnderside),
                                     gp_Pnt(-tx, ty, kUnderside), true);
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(0, 0, kThick)).Shape();
}

// An arm with parallel walls `half` from its middle, which cross the boss's side.
TopoDS_Shape narrow_arm(double half) {
  return BRepPrimAPI_MakeBox(gp_Pnt(-half, 45.0, kUnderside), gp_Pnt(half, kMiddle, kUnderside + kThick)).Shape();
}

TopoDS_Shape boss(double less, double seam, double cone_seam) {
  const double       bottom = kUnderside - kRadius + less;
  const TopoDS_Shape side   = BRepPrimAPI_MakeCylinder(axes(bottom, seam), kBoss, 19.0 - bottom).Shape();
  if (cone_seam == kNoCone) {
    return side;
  }
  return joined(side, BRepPrimAPI_MakeCone(axes(bottom - 3.0, cone_seam), 7.0, kBoss, 3.0).Shape());
}

double ring(double less) { return kBoss + std::sqrt(kRadius * kRadius - less * less); }

// What lies between the ball's torus, the boss's side down to its end and the
// underside, within a wall `wall` from the axis: from `from` radians beside the
// wall's nearest point to `to`, on both sides of the arm.
double added_exactly(double less, double wall, double from, double to) {
  constexpr int steps = 200000;
  const double  R     = ring(less); // the ball's centres
  // (The integral of rho * (height filled at rho) from R - s to R.)
  const auto part = [R](double s) {
    const double root = std::sqrt(std::max(0.0, kRadius * kRadius - s * s));
    return kRadius * (R * s - 0.5 * s * s)
           - R * 0.5 * (s * root + kRadius * kRadius * std::asin(std::min(1.0, s / kRadius))) - root * root * root / 3.0;
  };
  double sum = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double t   = from + (i + 0.5) * (to - from) / steps;
    const double out = t < 0.5 * kPi ? std::min(R, wall / std::cos(t)) : R;
    sum += part(R - kBoss) - part(R - out);
  }
  return 2.0 * sum * (to - from) / steps;
}

struct Seams {
  double boss, cone;
};

// The body of the arm with the boss, rounded, with the processor's rounding set
// to `mode` while both are made.
void check_foot(const char* what, const TopoDS_Shape& arm, double exact, double less, const Seams& at,
                int mode = FE_TONEAREST) {
  std::printf("%s, seams at %.17g and %.17g, %g less deep: ", what, at.boss, at.cone, less);
  const int before = std::fegetround();
  CHECK(std::fesetround(mode) == 0);
  const TopoDS_Shape             body = joined(arm, boss(less, at.boss, at.cone));
  const std::vector<TopoDS_Edge> foot = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - kUnderside) < 1e-6 && std::abs(std::hypot(p.X(), p.Y() - kMiddle) - kBoss) < 1e-6;
  });
  const TopoDS_Shape result = foot.empty() ? TopoDS_Shape() : port::rounded(body, foot, kRadius);
  std::fesetround(before);

  CHECK(port::valid(body));
  CHECK(!foot.empty());
  CHECK(port::valid(result));
  if (result.IsNull()) {
    std::printf("not built\n");
    return;
  }
  const double added = port::volume_of(result) - port::volume_of(body);
  std::printf("%.6f mm3 added of %.6f\n", added, exact);
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(std::abs(added - exact) <= kNear);
  // The rounding is the ball's own torus, and no approximation of it.
  int tori = 0;
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    const GeomAbs_SurfaceType type = surface.GetType();
    CHECK(type == GeomAbs_Plane || type == GeomAbs_Cylinder || type == GeomAbs_Cone || type == GeomAbs_Torus);
    if (type == GeomAbs_Torus) {
      ++tori;
      CHECK(std::abs(surface.Torus().MajorRadius() - ring(less)) <= 1e-9);
      CHECK(std::abs(surface.Torus().MinorRadius() - kRadius) <= 1e-12);
    }
  }
  CHECK(tori > 0);
}

double added_up_to_tangent_walls(double less) {
  return added_exactly(less, kBoss, 0.0, 0.5 * kPi + past_the_middle());
}

// Seams at chance angles that were not built on Linux, one for each depth at which
// such were found. (One more, as deep as the ball reaches, has the boss's seam
// within 0.0026 mm of the end of the foot: W-1152.)
void test_seams_at_chance_angles() {
  struct Found {
    double less;
    Seams  at;
  };
  for (const Found& one : {Found{1e-6, {96.542807232628675, 85.297766229622084}},
                           Found{3e-6, {13.200534328457715, 97.990502571672678}},
                           Found{6e-6, {158.9970379752352, 22.088978467263789}}}) {
    check_foot("tangent walls", tangent_arm(), added_up_to_tangent_walls(one.less), one.less, one.at);
  }
}

// How far sin and cos come from their values with normal rounding while the
// processor rounds to `mode`, at angles all round and just beside the multiples of
// a right angle, where a library made for normal rounding alone is off the most.
// (The distance itself, not its share of the value: it is what moves a point.
// Volatile: taken where they stand, and not before the rounding is set.)
double sin_and_cos_off(int mode) {
  double     most = 0.0;
  const auto take = [&most, mode](double at) {
    const volatile double angle  = at;
    const volatile double sine   = std::sin(angle);
    const volatile double cosine = std::cos(angle);
    const int             before = std::fegetround();
    CHECK(std::fesetround(mode) == 0);
    const volatile double turned_sine   = std::sin(angle);
    const volatile double turned_cosine = std::cos(angle);
    std::fesetround(before);
    most = std::max({most, std::abs(turned_sine - sine), std::abs(turned_cosine - cosine)});
  };
  for (int i = -1000; i <= 3000; ++i) {
    take(i * kPi / 750.0);
  }
  for (int quarter = -2; quarter <= 8; ++quarter) {
    for (double beside = 0.1; beside > 1e-17; beside *= 0.1) {
      take(0.5 * quarter * kPi - beside);
      take(0.5 * quarter * kPi + beside);
    }
  }
  return most;
}

// The three bodies that another compiler's build did not make, with the last
// digits turned: the ends of the foot with no seam under the wall's cut. 0.000011
// is past the limit within which the contact counts as along the boss's end.
//
// Only where the last digits are all that the rounding turns. A maths library may
// be made for normal rounding alone: one was off by up to 2.86e-10 with another, a
// million times the last digit, and bodies made with that are not the case. Such a
// rounding is left out, which the test says with the number it measured;
// test_many_seams_with_normal_rounding stands for it on every platform.
void test_last_digits_rounded_up_and_down() {
  constexpr double few_last_digits = 4.0 * std::numeric_limits<double>::epsilon();
  for (const int mode : {FE_UPWARD, FE_DOWNWARD}) {
    const char*  what = mode == FE_UPWARD ? "tangent walls, rounded up" : "tangent walls, rounded down";
    const double off  = sin_and_cos_off(mode);
    std::printf("%s: sin and cos up to %.3g off\n", what, off);
    if (!(off <= few_last_digits)) {
      // (The line of test::left_out, written here: the release that this test goes
      // into does not have that helper yet.)
      std::printf("\ncase left out: test_last_digits_rounded_up_and_down: %s: the maths library's sin and cos are up to "
                  "%.3g off with this rounding\n",
                  what, off);
      std::fflush(stdout);
      continue;
    }
    for (const double less : {1e-6, 5e-6, 1.1e-5}) {
      for (const Seams& at : {Seams{90.0, kNoCone}, Seams{90.0, 0.0}, Seams{90.0, 270.0}}) {
        check_foot(what, tangent_arm(), added_up_to_tangent_walls(less), less, at, mode);
      }
    }
  }
}

// Forty bodies with both seams at chance angles and normal rounding, as every user
// has it: each angle gives other last digits, on every platform. Most at 0.000001,
// where most were not built before (7 of 40). The angles are the same everywhere
// (the engine's numbers are set by the standard, a distribution's are not), and no
// boss's seam lies within 1.5 degrees of an end of the foot (W-1152).
void test_many_seams_with_normal_rounding() {
  std::mt19937_64 engine(9113);
  const auto      angle = [&engine] { return 360.0 * std::ldexp(static_cast<double>(engine() >> 11), -53); };
  struct Depth {
    double less;
    int    bodies;
  };
  const TopoDS_Shape arm = tangent_arm();
  for (const Depth& depth : {Depth{1e-6, 15}, Depth{2e-6, 5}, Depth{3e-6, 5}, Depth{4e-6, 5}, Depth{5e-6, 5}, Depth{6e-6, 5}}) {
    const double exact = added_up_to_tangent_walls(depth.less);
    for (int i = 0; i < depth.bodies; ++i) {
      const double boss_seam = angle();
      const double cone_seam = angle();
      check_foot("tangent walls, chance seams", arm, exact, depth.less, Seams{boss_seam, cone_seam});
    }
  }
}

// The boss's seam just inside the foot, which ends at 176.18 degrees: 0.0087
// and 0.0122 mm from its end, on both sides of the 0.01 mm up to which a point
// counts as on a line of the intersection, and the boss as deep as the ball
// reaches too. (Nearer to the end, up to 0.0026 mm: W-1152.)
void test_seam_beside_the_end_of_the_foot() {
  const double end = 180.0 - past_the_middle() * 180.0 / kPi;
  for (const double less : {0.0, 5e-6}) {
    for (const double off : {0.05, 0.07}) {
      check_foot("tangent walls", tangent_arm(), added_up_to_tangent_walls(less), less, Seams{end + off, kNoCone});
    }
  }
}

// A second geometry: walls that cross the boss's side at an angle, no seam under
// either cut, and the boss far less deep too.
void test_walls_that_cross_the_boss() {
  const double half = 8.0;
  for (const double less : {1e-6, 3e-6, 0.5}) {
    const double exact = added_exactly(less, half, std::acos(half / kBoss), 0.5 * kPi);
    for (const Seams& at : {Seams{90.0, kNoCone}, Seams{97.0, 85.0}}) {
      check_foot("crossing walls", narrow_arm(half), exact, less, at);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("9113", test_seams_at_chance_angles);
MITCAD_PORT_TEST("9113", test_last_digits_rounded_up_and_down);
MITCAD_PORT_TEST("9113", test_many_seams_with_normal_rounding);
MITCAD_PORT_TEST("9113", test_seam_beside_the_end_of_the_foot);
MITCAD_PORT_TEST("9113", test_walls_that_cross_the_boss);
