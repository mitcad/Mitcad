// SPDX-License-Identifier: MIT
// Port patch 8318: the foot of a boss less deep than the ball reaches, rounded up
// to where the arm ends square across the boss's middle (W-318).
//
// The arm and the boss of port patch 8286's test: an arm 5 thick over z = 12, a
// boss of radius 10 under it that ends `less` above the depth at which the ball
// would touch its side, its foot on the arm's underside rounded with 2. The arm is
// wider than the rounding here and ends in a plane through the boss's axis, so that
// no wall cuts the rounding: the ball's contact on the underside runs to the very
// end of the foot. The ball rolls on the boss's end edge, and the rounding is a
// torus, its ring at 10 + sqrt(4 - less^2), or 10 - sqrt(4 - less^2) in a bore.
// Without the patch no valid body was built from 0.00001 mm on, but between walls
// through the axis, where the rounding was walked. Each body is compared with
// an integral of the ball's sections made apart from OCCT.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Torus.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi        = 3.14159265358979323846;
constexpr double kBoss      = 10.0; // the boss's radius, or the bore's
constexpr double kMiddle    = 75.0; // its axis, along y
constexpr double kUnderside = 12.0; // the arm's underside
constexpr double kThick     = 5.0;  // and its thickness
constexpr double kHalf      = 20.0; // half its width
constexpr double kRadius    = 2.0;
constexpr double kNear      = 1e-4;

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

double end_of(double less) { return kUnderside - kRadius + less; }

TopoDS_Shape boss(double less, double seam) {
  return BRepPrimAPI_MakeCylinder(axes(end_of(less), seam), kBoss, 19.0 - end_of(less)).Shape();
}

// A tube of the bore's radius under the arm, its wall 4 thick.
TopoDS_Shape tube(double less, double seam) {
  const double height = 13.0 - end_of(less);
  return BRepAlgoAPI_Cut(BRepPrimAPI_MakeCylinder(axes(end_of(less), seam), kBoss + 4.0, height).Shape(),
                         BRepPrimAPI_MakeCylinder(axes(end_of(less), seam), kBoss, height).Shape())
      .Shape();
}

// The arm from its wall at `left` to kHalf, ending `past` the boss's middle.
TopoDS_Shape arm(double left, double past) {
  return BRepPrimAPI_MakeBox(gp_Pnt(left, 45.0, kUnderside), gp_Pnt(kHalf, kMiddle + past, kUnderside + kThick)).Shape();
}

// How far the ball's centres lie from the boss's side.
double wide(double less) { return std::sqrt(kRadius * kRadius - less * less); }

// What lies between the ball's torus, the boss's side down to its end and the
// underside: at each distance from the axis the height filled there, over the angle
// that the arm covers at that distance.
double added_exactly(double ring, double less, const std::function<double(double)>& angle_at) {
  constexpr int steps = 100000;
  double        sum   = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double s   = (i + 0.5) * wide(less) / steps; // from the ball's centres to the boss
    const double rho = ring > kBoss ? ring - s : ring + s;
    sum += rho * angle_at(rho) * (kRadius - std::sqrt(kRadius * kRadius - s * s));
  }
  return sum * wide(less) / steps;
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
    if (surface.GetType() == GeomAbs_Plane || surface.GetType() == GeomAbs_Cylinder) {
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

void check_foot(const char* what, const TopoDS_Shape& body, double seam, double less, double ring, double exact,
                int underside = 1) {
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const double                   before = port::volume_of(body);
  const std::vector<TopoDS_Edge> foot   = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - kUnderside) < 1e-6 && std::abs(std::hypot(p.X(), p.Y() - kMiddle) - kBoss) < 1e-6;
  });
  CHECK(!foot.empty());
  const TopoDS_Shape result = port::rounded(body, foot, kRadius);
  CHECK(port::valid(result));
  if (result.IsNull()) {
    std::printf("%s, seam at %g, %.7f less deep: not built\n", what, seam, less);
    return;
  }
  const double added = port::volume_of(result) - before;
  std::printf("%s, seam at %g, %.7f less deep: %.6f mm3 added of %.6f%s\n", what, seam, less, added, exact,
              port::valid(result) ? "" : ", not valid");
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(std::abs(added - exact) <= kNear);
  CHECK(rolled_exactly(result, ring));
  CHECK(flat_faces_at(result, kUnderside) == underside);
  CHECK(flat_faces_at(result, end_of(less)) == 1);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

// The reported body, 0.01 and 1 less deep; as deep as the ball reaches; and on both
// sides of the 0.00001 mm within which the contact counts as along the edge. The
// boss's seam on its free side (the foot one edge), in the foot and beside its end.
void test_foot_up_to_a_square_end() {
  for (const double less : {0.0, 5e-6, 1.1e-5, 1e-3, 0.01, 1.0, 1.9}) {
    const double ring  = kBoss + wide(less);
    const double exact = added_exactly(ring, less, [](double) { return kPi; });
    for (const double seam : {90.0, 230.0, 270.0, 340.0}) {
      check_foot("square", joined(arm(-kHalf, 0.0), boss(less, seam)), seam, less, ring, exact);
    }
  }
}

// One end of the foot in the square end, the other cut by a wall 8 from the middle.
void test_foot_between_a_wall_and_a_square_end() {
  constexpr double wall = 8.0;
  for (const double less : {0.01, 1.0}) {
    const double ring  = kBoss + wide(less);
    const double exact = added_exactly(ring, less, [&](double rho) { return kPi - std::acos(wall / rho); });
    for (const double seam : {90.0, 270.0}) {
      check_foot("a wall and a square end", joined(arm(-wall, 0.0), boss(less, seam)), seam, less, ring, exact);
    }
  }
}

// The foot between two walls in one plane through the boss's axis: a block under the
// arm, 7 deep, that holds the other half of the boss.
void test_foot_between_walls_through_the_axis() {
  const TopoDS_Shape block =
      BRepPrimAPI_MakeBox(gp_Pnt(-kHalf, kMiddle, kUnderside - 7.0), gp_Pnt(kHalf, 105.0, kUnderside)).Shape();
  for (const double less : {0.0, 0.01, 1.0}) {
    const double ring  = kBoss + wide(less);
    const double exact = added_exactly(ring, less, [](double) { return kPi; });
    for (const double seam : {90.0, 270.0}) {
      check_foot("walls through the axis", joined(joined(arm(-kHalf, 30.0), block), boss(less, seam)), seam, less, ring,
                 exact);
    }
  }
}

// The arm's end 3 past the boss's middle, where it cuts the contact short of the
// foot's end (port patch 8286 builds it).
void test_foot_up_to_an_end_past_the_middle() {
  constexpr double past = 3.0;
  for (const double less : {0.01, 1.0}) {
    const double ring  = kBoss + wide(less);
    const double exact = added_exactly(ring, less, [&](double rho) { return 2.0 * std::acos(-past / rho); });
    check_foot("an end past the middle", joined(arm(-kHalf, past), boss(less, 90.0)), 90.0, less, ring, exact);
  }
}

// The mouth of a bore under the arm, the ball inside it: the ring is narrower than
// the bore. The underside has a part on each side of the tube.
void test_bore_up_to_a_square_end() {
  for (const double less : {0.01, 1.0}) {
    const double ring  = kBoss - wide(less);
    const double exact = added_exactly(ring, less, [](double) { return kPi; });
    for (const double seam : {90.0, 270.0}) {
      check_foot("bore", joined(arm(-kHalf, 0.0), tube(less, seam)), seam, less, ring, exact, 2);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("8318", test_foot_up_to_a_square_end);
MITCAD_PORT_TEST("8318", test_foot_between_a_wall_and_a_square_end);
MITCAD_PORT_TEST("8318", test_foot_between_walls_through_the_axis);
MITCAD_PORT_TEST("8318", test_foot_up_to_an_end_past_the_middle);
MITCAD_PORT_TEST("8318", test_bore_up_to_a_square_end);
