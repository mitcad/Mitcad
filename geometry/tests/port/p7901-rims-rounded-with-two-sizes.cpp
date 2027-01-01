// SPDX-License-Identifier: MIT
// Port patch 7901: a rim's two pieces beside a boss rounded one after the
// other with two sizes (mitcad#7901).
//
// The body of port test 7758: a strip 9 wide and 12 high (x from -20 to 20, y
// from -9 to 0) with a floor 3 high beside it, and a boss of radius 9 about
// (0, 8), 20 high, that reaches 1 into the strip. The strip's rim along the
// floor is two edges, one on each side of the boss. A rounding of more than 1
// passes the boss's foot and ends at x = 0, where that is nearest to it, in a
// small flat face. The other rim's rounding ends there too: a smaller one on
// that face, a larger one past it, with a flat face that looks the other way
// between the two sections. Each rim takes what it takes alone, by sections
// along x at the depth t into the strip:
//   integral over t of 0 to r of (20 - sqrt(max(0, 81 - (8 + t)^2))) c(t) dt,
//   c(t) = r - sqrt(r^2 - (r - t)^2).
// The second geometry is a conical boss, 9 in radius at the strip's top and 0.1
// wider for each mm down, by sections at the depth s under the top.
//
// Without the patch the second body passed the check with 2050 to 2130 mm3 too
// little where the second rounding came to the boss's seam on its foot (1.5,
// then 1.4). With 2.5 the boss's line round the rounding's tube lay in the
// blend's strip whole, and the cut went the long way round for some places of
// the seam: 13.9 mm3 too much, valid all the same.
//
// A boss that leans over the strip, its radius of 9 at the strip's top 0.46, 0.5
// and 0.55 less for each mm down, and one rim rounded with 1.5. The cut round the
// rounding's tube is sought in the blend's strip and a hundredth of it more; the
// boss's line comes back into the tube 19, 15 and 10 degrees past the strip. With
// more room, 17 degrees, the cut went the long way round for the last two: valid,
// 1.7 and 1.3 mm3 off.
//
// A second rounding hardly deeper under the foot than 0.001: 1.0465 (0.00103) after
// 1.5 is built. 1.044 (0.00093), too shallow for the flat face, is refused with the
// boss's seam on the foot; it must not come out wrong.
//
// The nearest boundaries: two sizes so near that the sections are one within the
// tolerance end on one (port patch 7965; its limits are in port test 7758), and at
// a wall that goes down from the face, an earlier bevel at a box's corner, the end
// is as without the patch.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kEnd    = 20.0; // half the strip's length
constexpr double kTop    = 12.0; // its height
constexpr double kBoss   = 9.0;  // the boss's radius
constexpr double kCentre = 8.0;  // and its axis's distance from the rim
constexpr double kHigh   = 20.0; // the boss's height
constexpr double kTaper  = 0.1;  // a conical boss's radius grows so much for each mm down

TopoDS_Shape joined(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  BRepAlgoAPI_Fuse join(a, b);
  if (!join.IsDone() || join.HasErrors()) {
    return TopoDS_Shape();
  }
  join.SimplifyResult(true, true);
  return join.Shape();
}

// The body, the boss's seam at `degrees` from the x axis (the foot's middle is
// at -90); a cylinder, or a cone of the same radius at the strip's top.
TopoDS_Shape strip_with_boss(double degrees, bool cone) {
  const double       turn  = degrees / 180.0 * kPi;
  const TopoDS_Shape strip = BRepPrimAPI_MakeBox(gp_Pnt(-kEnd, -9, 0), gp_Pnt(kEnd, 0, kTop)).Shape();
  const TopoDS_Shape floor = BRepPrimAPI_MakeBox(gp_Pnt(-kEnd, 0, 0), gp_Pnt(kEnd, 20, 3)).Shape();
  const gp_Ax2       axes(gp_Pnt(0, kCentre, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(turn), std::sin(turn), 0));
  const TopoDS_Shape boss =
    cone ? BRepPrimAPI_MakeCone(axes, kBoss + kTaper * kTop, kBoss - kTaper * (kHigh - kTop), kHigh).Shape()
         : BRepPrimAPI_MakeCylinder(axes, kBoss, kHigh).Shape();
  const TopoDS_Shape web  = joined(strip, floor);
  return web.IsNull() ? web : joined(web, boss);
}

double taken_by_a_rim(double size) {
  // (t = size (1 - cos a), smooth at both ends.)
  constexpr int steps = 20000;
  double        sum   = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double a      = (i + 0.5) * 0.5 * kPi / steps;
    const double t      = size * (1.0 - std::cos(a));
    const double column = size * (1.0 - std::sin(a));
    const double half   = std::max(0.0, kBoss * kBoss - (kCentre + t) * (kCentre + t));
    sum += (kEnd - std::sqrt(half)) * column * size * std::sin(a);
  }
  return sum * 0.5 * kPi / steps;
}

double taken_beside_a_taper(double size, double taper) {
  // (s = size (1 - cos a), smooth at both ends.)
  constexpr int steps = 20000;
  double        sum   = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double a      = (i + 0.5) * 0.5 * kPi / steps;
    const double width  = size * (1.0 - std::sin(a));
    const double radius = kBoss + taper * size * (1.0 - std::cos(a));
    // (The integral of sqrt(radius^2 - y^2), from the rim to the rounding or the boss's nearest point.)
    const auto under = [radius](double y) {
      return 0.5 * (y * std::sqrt(std::max(0.0, radius * radius - y * y)) + radius * radius * std::asin(y / radius));
    };
    sum += (kEnd * width - under(std::min(kCentre + width, radius)) + under(kCentre)) * size * std::sin(a);
  }
  return sum * 0.5 * kPi / steps;
}

double taken_beside_a_cone(double size) { return taken_beside_a_taper(size, kTaper); }

// The rim on the side of x that `side` has the sign of.
std::vector<TopoDS_Edge> rim_on(const TopoDS_Shape& shape, double side) {
  return port::edges_where(shape, [side](const gp_Pnt& p) {
    return std::abs(p.Z() - kTop) < 1e-6 && std::abs(p.Y()) < 1e-6 && p.X() * side > 0.0;
  });
}

// One rim with `first_size`, then the other on that body with `second_size`,
// in both orders of the rims.
void check_rims(double degrees, double first_size, double second_size, bool cone = false) {
  const TopoDS_Shape body = strip_with_boss(degrees, cone);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const auto   taken  = cone ? taken_beside_a_cone : taken_by_a_rim;
  const double wanted = port::volume_of(body) - taken(first_size) - taken(second_size);
  for (const double side : {-1.0, 1.0}) {
    const TopoDS_Shape first = port::rounded(body, rim_on(body, side), first_size);
    CHECK(port::valid(first));
    if (first.IsNull()) {
      continue;
    }
    const double                   between = port::volume_of(first);
    const std::vector<TopoDS_Edge> other   = rim_on(first, -side);
    CHECK(other.size() == 1);
    const TopoDS_Shape second = port::rounded(first, other, second_size);
    CHECK(port::valid(second));
    if (second.IsNull()) {
      continue;
    }
    const double volume = port::volume_of(second);
    std::printf("%s, seam at %.0f, the rim at x %s 0 first, %.2f then %.2f: volume %.6f of %.6f, %d faces after %d\n",
                cone ? "cone" : "cylinder", degrees, side < 0.0 ? "<" : ">", first_size, second_size, volume, wanted,
                port::count_of(second, TopAbs_FACE), port::count_of(first, TopAbs_FACE));
    CHECK(port::count_of(second, TopAbs_SOLID) == 1);
    CHECK(std::abs(volume - wanted) <= 1e-3);
    // (The rounding more; a flat face stays between the two sections.)
    CHECK(port::count_of(second, TopAbs_FACE) == port::count_of(first, TopAbs_FACE) + 1);
    // The input as it was.
    CHECK(std::abs(port::volume_of(first) - between) <= 1e-9 * between);
  }
}

void test_smaller_second_rounding() {
  for (const double degrees : {90.0, -90.0, -80.0}) {
    check_rims(degrees, 1.5, 1.4);
  }
  check_rims(-90.0, 1.5, 1.49);
}

void test_larger_second_rounding() {
  for (const double degrees : {90.0, -90.0, -80.0, -100.0}) {
    check_rims(degrees, 1.2, 2.5);
  }
}

void test_beside_a_conical_boss() {
  check_rims(-80.0, 1.5, 1.4, true);
  check_rims(-90.0, 1.2, 1.5, true);
}

void test_past_a_boss_that_leans_over_the_strip() {
  const TopoDS_Shape web = joined(BRepPrimAPI_MakeBox(gp_Pnt(-kEnd, -9, 0), gp_Pnt(kEnd, 0, kTop)).Shape(),
                                  BRepPrimAPI_MakeBox(gp_Pnt(-kEnd, 0, 0), gp_Pnt(kEnd, 20, 3)).Shape());
  for (const double lean : {0.46, 0.5, 0.55}) {
    for (const double degrees : {90.0, -90.0, -80.0}) {
      // (From the floor's top to 4 over the strip's.)
      const double       turn = degrees / 180.0 * kPi;
      const gp_Ax2       axes(gp_Pnt(0, kCentre, 3), gp_Dir(0, 0, 1), gp_Dir(std::cos(turn), std::sin(turn), 0));
      const TopoDS_Shape boss =
        BRepPrimAPI_MakeCone(axes, kBoss - lean * (kTop - 3.0), kBoss + lean * 4.0, kTop + 1.0).Shape();
      const TopoDS_Shape body = joined(web, boss);
      CHECK(port::valid(body));
      if (body.IsNull()) {
        continue;
      }
      const double wanted = taken_beside_a_taper(1.5, -lean);
      for (const double side : {-1.0, 1.0}) {
        const TopoDS_Shape result = port::rounded(body, rim_on(body, side), 1.5);
        CHECK(port::valid(result));
        if (!result.IsNull()) {
          const double taken = port::volume_of(body) - port::volume_of(result);
          std::printf("a boss leaning by %.2f, seam at %.0f, x %s 0: %.6f of %.6f taken\n", lean, degrees,
                      side < 0.0 ? "<" : ">", taken, wanted);
          CHECK(std::abs(taken - wanted) <= 1e-3);
        }
      }
    }
  }
}

void test_second_rounding_hardly_under_the_foot() {
  for (const double degrees : {90.0, -90.0, -80.0}) {
    check_rims(degrees, 1.5, 1.0465);
  }
  const TopoDS_Shape body  = strip_with_boss(-90.0, false);
  const TopoDS_Shape first = port::rounded(body, rim_on(body, -1.0), 1.5);
  CHECK(port::valid(first));
  if (first.IsNull()) {
    return;
  }
  const TopoDS_Shape second = port::rounded(first, rim_on(first, 1.0), 1.044);
  std::printf("1.5 then 1.044: %s\n", port::valid(second) ? "valid" : "refused");
  if (port::valid(second)) {
    const double wanted = port::volume_of(body) - taken_by_a_rim(1.5) - taken_by_a_rim(1.044);
    CHECK(std::abs(port::volume_of(second) - wanted) <= 1e-3);
  }
}

// 0.0005 apart. Both roundings touch the strip's top, so their sections part
// most at the boss's side, by 1.4e-4 there, and their contacts 5e-4 on the top:
// both within the 0.001 up to which the second ends on the first one's section
// (port patch 7965). Refused before: more than the tolerance of 1e-4 for one
// section, less than the two tolerances two points need for a face between.
void test_sizes_too_near_share_a_section() {
  const TopoDS_Shape body  = strip_with_boss(-90.0, false);
  const TopoDS_Shape first = port::rounded(body, rim_on(body, -1.0), 1.5);
  CHECK(port::valid(first));
  if (first.IsNull()) {
    return;
  }
  const TopoDS_Shape second = port::rounded(first, rim_on(first, 1.0), 1.4995);
  CHECK(port::valid(second));
  if (!second.IsNull()) {
    const double wanted = port::volume_of(body) - taken_by_a_rim(1.5) - taken_by_a_rim(1.4995);
    CHECK(std::abs(port::volume_of(second) - wanted) <= 1e-3);
    CHECK(port::count_of(second, TopAbs_FACE) == port::count_of(first, TopAbs_FACE));
  }
}

// A box's upright edge bevelled by 1, then a top edge at it by 2: the second
// bevel passes the first one's edge with the top and ends on the box's side.
void test_bevel_past_an_earlier_bevel() {
  const TopoDS_Shape             box     = BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape();
  const std::vector<TopoDS_Edge> upright = port::edges_where(
    box, [](const gp_Pnt& p) { return std::abs(p.X()) < 1e-6 && std::abs(p.Y()) < 1e-6; });
  const TopoDS_Shape first = port::chamfered(box, upright, 1.0);
  CHECK(port::valid(first));
  if (first.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> top = port::edges_where(
    first, [](const gp_Pnt& p) { return std::abs(p.Z() - 10.0) < 1e-6 && std::abs(p.Y()) < 1e-6; });
  CHECK(top.size() == 1);
  const TopoDS_Shape second = port::chamfered(first, top, 2.0);
  CHECK(port::valid(second));
  if (!second.IsNull()) {
    // (5 and 20, less what both take: the integral of (1 - y)(2 - y) over y from 0 to 1.)
    CHECK(std::abs(port::volume_of(second) - (1000.0 - 5.0 - 20.0 + 5.0 / 6.0)) <= 1e-6);
  }
}

} // namespace

MITCAD_PORT_TEST("7901", test_smaller_second_rounding);
MITCAD_PORT_TEST("7901", test_larger_second_rounding);
MITCAD_PORT_TEST("7901", test_beside_a_conical_boss);
MITCAD_PORT_TEST("7901", test_past_a_boss_that_leans_over_the_strip);
MITCAD_PORT_TEST("7901", test_second_rounding_hardly_under_the_foot);
MITCAD_PORT_TEST("7901", test_sizes_too_near_share_a_section);
MITCAD_PORT_TEST("7901", test_bevel_past_an_earlier_bevel);
