// SPDX-License-Identifier: MIT
// Port patch 8317: the foot of a boss whose end lies in two edges, a cone below
// it with its seam elsewhere (W-317).
//
// The arm and the boss of port patch 8286's test, the boss `less` shallower than
// the ball of 2 reaches, and below it a cone that narrows by 45 degrees. The boss's
// end is a circle in two edges, from the boss's seam to the cone's. Without the
// patch the body is not valid where the cone's seam lies under the stretch that a
// wall of the arm cuts, or, with the boss's own seam in the foot, between that
// stretch and the middle of the foot's edge beside it; and nothing exact is built
// where the boss is less deep. With the boss up to 0.00001 mm deeper a cone below made
// the body not valid too, for some seams only since the patch's first form (W-640).

#include <algorithm>
#include <cmath>
#include <cstdio>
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

TopoDS_Shape boss_on_a_cone(double less, double seam, double cone_seam) {
  const double bottom = kUnderside - kRadius + less;
  return joined(BRepPrimAPI_MakeCylinder(axes(bottom, seam), kBoss, 19.0 - bottom).Shape(),
                BRepPrimAPI_MakeCone(axes(bottom - 3.0, cone_seam), 7.0, kBoss, 3.0).Shape());
}

double ring(double less) {
  const double off = std::max(0.0, less);
  return kBoss + std::sqrt(kRadius * kRadius - off * off);
}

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

void check_foot(const char* what, const TopoDS_Shape& arm, double exact, double less, double seam, double cone_seam) {
  std::printf("%s, seams at %g and %g, %.6f less deep: ", what, seam, cone_seam, less);
  const TopoDS_Shape body = joined(arm, boss_on_a_cone(less, seam, cone_seam));
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> foot = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - kUnderside) < 1e-6 && std::abs(std::hypot(p.X(), p.Y() - kMiddle) - kBoss) < 1e-6;
  });
  CHECK(!foot.empty());
  const TopoDS_Shape result = port::rounded(body, foot, kRadius);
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

struct Seams {
  double boss, cone;
};

// The reported body: the walls tangent to the boss. The foot runs from 176.2
// degrees round to 3.8, the walls cut the rounding up to 209.7 and from 330.3 on.
// The boss's seam on its free side (90, the foot one edge) and in the foot; the
// cone's under either wall's cut, beside it and in the middle; 0.000005: within the
// 0.00001 mm in which the contact counts as along the edges.
void test_foot_up_to_tangent_walls() {
  for (const double less : {0.0, 5e-6, 0.001, 0.5}) {
    const double exact = added_exactly(less, kBoss, 0.0, 0.5 * kPi + past_the_middle());
    for (const Seams& at : {Seams{90, 0}, Seams{90, 178}, Seams{90, 200}, Seams{90, 270}, Seams{230, 0}, Seams{230, 200},
                            Seams{230, 300}, Seams{230, 345}, Seams{340, 220}}) {
      check_foot("tangent walls", tangent_arm(), exact, less, at.boss, at.cone);
    }
  }
}

// Walls that cross the boss's side at an angle: the foot from 216.9 to 323.1, cut up
// to 228.2 and from 311.8 on. The cut climbs further than it runs along the foot, and
// where both contacts end in one point, the nearest point of one tells no side of the
// other (320 and 220).
void test_foot_up_to_walls_that_cross_the_boss() {
  const double half = 8.0;
  for (const double less : {0.0, 0.5}) {
    const double exact = added_exactly(less, half, std::acos(half / kBoss), 0.5 * kPi);
    for (const Seams& at : {Seams{90, 220}, Seams{90, 320}, Seams{230, 300}, Seams{230, 320}, Seams{340, 220}}) {
      check_foot("crossing walls", narrow_arm(half), exact, less, at.boss, at.cone);
    }
  }
}

// Where no wall cuts the rounding: an arm that ends square across the boss's middle
// (8318), and the whole boss under a plate, within the limit.
void test_foot_that_no_wall_cuts() {
  const TopoDS_Shape square =
    BRepPrimAPI_MakeBox(gp_Pnt(-30.0, 45.0, kUnderside), gp_Pnt(30.0, kMiddle, kUnderside + kThick)).Shape();
  for (const double less : {0.0, 0.5}) {
    const double exact = added_exactly(less, 2.0 * ring(less), 0.0, 0.5 * kPi);
    check_foot("square end", square, exact, less, 90.0, 300.0);
    check_foot("square end", square, exact, less, 230.0, 300.0);
  }
  const TopoDS_Shape plate =
    BRepPrimAPI_MakeBox(gp_Pnt(-30.0, 45.0, kUnderside), gp_Pnt(30.0, 105.0, kUnderside + kThick)).Shape();
  check_foot("whole boss", plate, added_exactly(5e-6, 30.0, 0.0, kPi), 5e-6, 230.0, 60.0);
}

// A hair deeper than the ball reaches, within the 0.00001 mm in which the contact
// counts as along the boss's end, and just past it (W-640): the contact ends beside
// the end's edge, and its points reach that edge. Both seams at one angle too, the
// end one edge; a square end; and a whole boss, whose foot starts on both seams.
void test_foot_of_a_boss_a_hair_deeper() {
  const double tangent  = added_exactly(0.0, kBoss, 0.0, 0.5 * kPi + past_the_middle());
  const double crossing = added_exactly(0.0, 8.0, std::acos(8.0 / kBoss), 0.5 * kPi);
  const double square   = added_exactly(0.0, 2.0 * ring(0.0), 0.0, 0.5 * kPi);
  const double whole    = added_exactly(0.0, 30.0, 0.0, kPi);

  const TopoDS_Shape square_arm =
    BRepPrimAPI_MakeBox(gp_Pnt(-30.0, 45.0, kUnderside), gp_Pnt(30.0, kMiddle, kUnderside + kThick)).Shape();
  const TopoDS_Shape plate =
    BRepPrimAPI_MakeBox(gp_Pnt(-30.0, 45.0, kUnderside), gp_Pnt(30.0, 105.0, kUnderside + kThick)).Shape();
  for (const double less : {-1e-6, -5e-6, -9e-6, -1.1e-5}) {
    for (const Seams& at : {Seams{90, 0}, Seams{90, 178}, Seams{90, 270}, Seams{90, 90}, Seams{230, 230}, Seams{230, 300}}) {
      check_foot("tangent walls", tangent_arm(), tangent, less, at.boss, at.cone);
    }
    for (const Seams& at : {Seams{90, 220}, Seams{90, 90}, Seams{230, 230}, Seams{340, 320}}) {
      check_foot("crossing walls", narrow_arm(8.0), crossing, less, at.boss, at.cone);
    }
    check_foot("square end", square_arm, square, less, 90.0, 300.0);
    check_foot("whole boss", plate, whole, less, 230.0, 230.0);
    check_foot("whole boss", plate, whole, less, 230.0, 60.0);
  }
}

} // namespace

MITCAD_PORT_TEST("8317", test_foot_up_to_tangent_walls);
MITCAD_PORT_TEST("8317", test_foot_up_to_walls_that_cross_the_boss);
MITCAD_PORT_TEST("8317", test_foot_that_no_wall_cuts);
MITCAD_PORT_TEST("8317", test_foot_of_a_boss_a_hair_deeper);
