// SPDX-License-Identifier: MIT
// Port patch 8286: the foot of a boss less deep than the ball reaches, rounded
// up to walls that cut the rounding (W-286).
//
// The arm and the boss of port patch 7535's test: an arm 5 thick over z = 12, a
// boss of radius 10 under it, its foot on the arm's underside rounded with 2 up to
// the arm's walls. The boss ends `less` above the depth at which the ball would
// touch its side. The ball rolls on the boss's end edge there, and the rounding is
// a torus still, its ring at 10 + sqrt(4 - less^2). Without the patch nothing was
// built from 0.000001 mm on. Each body is compared with an integral of the ball's
// sections made apart from OCCT.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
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

TopoDS_Shape boss(double less, double seam) {
  const double bottom = kUnderside - kRadius + less;
  return BRepPrimAPI_MakeCylinder(axes(bottom, seam), kBoss, 19.0 - bottom).Shape();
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

TopoDS_Shape plate() {
  return BRepPrimAPI_MakeBox(gp_Pnt(-30.0, 45.0, kUnderside), gp_Pnt(30.0, 105.0, kUnderside + kThick)).Shape();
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

std::vector<TopoDS_Edge> foot_of(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - kUnderside) < 1e-6 && std::abs(std::hypot(p.X(), p.Y() - kMiddle) - kBoss) < 1e-6;
  });
}

int flat_faces_at(const TopoDS_Shape& body, double z) {
  int count = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    count += surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - 1e-9
                 && std::abs(surface.Plane().Location().Z() - z) < 1e-7
               ? 1
               : 0;
  }
  return count;
}

// The body's tori: each with the ball's radius and its ring at `major`.
bool rolled_exactly(const TopoDS_Shape& body, double major) {
  int count = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Plane || surface.GetType() == GeomAbs_Cylinder || surface.GetType() == GeomAbs_Cone) {
      continue;
    }
    if (surface.GetType() != GeomAbs_Torus || std::abs(surface.Torus().MajorRadius() - major) > 1e-9
        || std::abs(surface.Torus().MinorRadius() - kRadius) > 1e-12) {
      return false;
    }
    ++count;
  }
  return count > 0;
}

void check_foot(const char* what, const TopoDS_Shape& body, double less, double major, double exact,
                int underside = 1) {
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const double                   before = port::volume_of(body);
  const std::vector<TopoDS_Edge> foot   = foot_of(body);
  CHECK(!foot.empty());
  const TopoDS_Shape result = port::rounded(body, foot, kRadius);
  CHECK(port::valid(result));
  if (result.IsNull()) {
    std::printf("%s, %.7f less deep: not built\n", what, less);
    return;
  }
  const double added = port::volume_of(result) - before;
  std::printf("%s, %.7f less deep: %.6f mm3 added of %.6f\n", what, less, added, exact);
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(std::abs(added - exact) <= kNear);
  CHECK(rolled_exactly(result, major));
  CHECK(flat_faces_at(result, kUnderside) == underside);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

// The reported body. 0.000009 and 0.000011: on both sides of the 0.00001 mm within
// which the contact counts as along the edge. At 0.001 and 0.002 the wall's cut, as
// the intersection gives it, crosses the boss's end edge again beside its end.
void test_foot_up_to_tangent_walls() {
  for (const double less : {1e-6, 5e-6, 9e-6, 1.1e-5, 3e-5, 1e-4, 2e-4, 1e-3, 2e-3, 0.01, 1.0}) {
    const double exact = added_exactly(less, kBoss, 0.0, 0.5 * kPi + past_the_middle());
    for (const double seam : {90.0, 200.0, 230.0, 340.0}) {
      check_foot("tangent walls", joined(tangent_arm(), boss(less, seam)), less, ring(less), exact);
    }
  }
}

// Walls that cross the boss's side at an angle, the boss's seam in the foot (270)
// and on its free side (90).
void test_foot_up_to_walls_that_cross_the_boss() {
  for (const double half : {8.0, 9.9}) {
    for (const double less : {5e-6, 0.01, 1.0}) {
      const double exact = added_exactly(less, half, std::acos(half / kBoss), 0.5 * kPi);
      for (const double seam : {90.0, 270.0}) {
        check_foot("crossing walls", joined(narrow_arm(half), boss(less, seam)), less, ring(less), exact);
      }
    }
  }
}

// Round the whole boss, and round a bore from inside (the ring narrower than it):
// within the limit only the analytic torus; the walk failed there. (A boss 0.01 less
// deep is walked round, as before.)
void test_whole_foot_within_the_limit() {
  const double less = 5e-6;
  check_foot("whole boss", joined(plate(), boss(less, 230.0)), less, ring(less),
             added_exactly(less, 2.0 * ring(less), 0.0, kPi));

  const double       bottom = kUnderside - kRadius + less;
  const TopoDS_Shape tube   = BRepAlgoAPI_Cut(BRepPrimAPI_MakeCylinder(axes(bottom, 270.0), 14.0, 13.0 - bottom).Shape(),
                                              BRepPrimAPI_MakeCylinder(axes(bottom, 270.0), kBoss, 13.0 - bottom).Shape())
                                .Shape();
  // (Pappus: the square between the ball's centre and the corner less the quarter
  // disc, turned about the axis: its area, and its moment about the centre.)
  const double area  = kRadius * kRadius * (1.0 - 0.25 * kPi);
  const double exact = 2.0 * kPi * ((kBoss - kRadius) * area + kRadius * kRadius * kRadius / 6.0);
  check_foot("bore", joined(plate(), tube), less, 2.0 * kBoss - ring(less), exact, 2);
}

// A cone below the boss: it falls away from the ball up to 1.41 less deep. Deeper
// in there is no such rounding, and no wrong one is built. (The boss's end in two
// edges, the cone's seam elsewhere: port patch 8317.)
void test_boss_that_ends_in_a_cone() {
  const auto body = [](double less, double seam, double cone_seam) {
    const double bottom = kUnderside - kRadius + less;
    return joined(tangent_arm(),
                  joined(boss(less, seam), BRepPrimAPI_MakeCone(axes(bottom - 3.0, cone_seam), 7.0, kBoss, 3.0).Shape()));
  };
  for (const double less : {0.5, 1.2}) {
    const double exact = added_exactly(less, kBoss, 0.0, 0.5 * kPi + past_the_middle());
    for (const double seam : {90.0, 230.0}) {
      check_foot("a cone below", body(less, seam, seam), less, ring(less), exact);
    }
  }
  const TopoDS_Shape touched = body(1.6, 230.0, 230.0);
  const TopoDS_Shape result  = port::rounded(touched, foot_of(touched), kRadius);
  CHECK(result.IsNull() || port::valid(result));
}

} // namespace

MITCAD_PORT_TEST("8286", test_foot_up_to_tangent_walls);
MITCAD_PORT_TEST("8286", test_foot_up_to_walls_that_cross_the_boss);
MITCAD_PORT_TEST("8286", test_whole_foot_within_the_limit);
MITCAD_PORT_TEST("8286", test_boss_that_ends_in_a_cone);
