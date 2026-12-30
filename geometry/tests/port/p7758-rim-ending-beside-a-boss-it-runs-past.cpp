// SPDX-License-Identifier: MIT
// Port patch 7758: a rim rounded alone up to a boss that the rounding runs
// past (mitcad#7758).
//
// A strip 9 wide and 12 high (x from -20 to 20, y from -9 to 0) with a floor 3
// high beside it, and a boss of radius 9 about (0, 8), 20 high, that reaches 1
// into the strip: the strip's rim along the floor is two edges, one on each
// side of the boss. A rounding of 1.5 has its contact with the strip's top at
// y = -1.5, past the boss's foot, and goes on along the whole strip.
//
// Without the patch the rounding of one rim did not end at the boss: it took
// the other rim's edge too, not picked (16.158 mm3 for 8.079), or 2100 mm3 and
// more with the boss's seam on the foot. It ends in the middle of the boss's
// foot, at x = 0, where that is nearest to the contact. By sections along x, at
// the depth t into the strip from the rim, a rim takes a column c(t) high from
// the strip's end to the boss's side, and to x = 0 beyond it:
//   integral over t of 0 to r of (20 - sqrt(max(0, 81 - (8 + t)^2))) c(t) dt,
//   c(t) = r - sqrt(r^2 - (r - t)^2).
// The two rims one by one take what both take together. So they do one after
// the other, in either order (port patch 7813, mitcad#7813): the second rounding
// ends on the section where the first one ended, and that one's flat end goes.
// Without that patch the second body was not valid: the flat end was left with
// no area.
//
// The boss's seam lies on its free side, in the middle of the foot, where the
// rounding ends, or on the foot beside that place, where one of the two
// roundings crosses the seam's line. With 0.99 the contact meets the foot and
// the boss's side alone closes the rounding, as before the patch, by the same
// integral.
//
// Both rims together are one blend past the boss, cut by its side. With the
// boss's seam on the foot between them (port patch 7814) the cut is in two
// parts that meet where the seam, run on down from the foot, comes to it; made
// as one curve it left the boss's side open (8215.7 mm3 for 10979.8). Chamfered,
// they take the same integral with c(t) = r - t.
//
// A chamfer of either rim alone ends at the same place (mitcad#7815, port patch
// 7815; not built without it), its column c(t) = r - t. So it does at a conical
// boss, the second geometry: 9 in radius at the strip's top and wider below it.
// The two rims chamfered one after the other share the first one's end too.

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
constexpr double kSize   = 1.5;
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

// The body, the boss's seam at `turn` from the x axis; the boss a cylinder, or
// a cone of the same radius at the strip's top.
TopoDS_Shape strip_with_boss(double turn, double taper) {
  const TopoDS_Shape strip = BRepPrimAPI_MakeBox(gp_Pnt(-kEnd, -9, 0), gp_Pnt(kEnd, 0, kTop)).Shape();
  const TopoDS_Shape floor = BRepPrimAPI_MakeBox(gp_Pnt(-kEnd, 0, 0), gp_Pnt(kEnd, 20, 3)).Shape();
  const gp_Ax2       axes(gp_Pnt(0, kCentre, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(turn), std::sin(turn), 0));
  const TopoDS_Shape boss =
    taper == 0.0
      ? BRepPrimAPI_MakeCylinder(axes, kBoss, kHigh).Shape()
      : BRepPrimAPI_MakeCone(axes, kBoss + taper * kTop, kBoss - taper * (kHigh - kTop), kHigh).Shape();
  const TopoDS_Shape web  = joined(strip, floor);
  return web.IsNull() ? web : joined(web, boss);
}

enum class Blend { Round, Bevel };

double taken_by_a_rim(double size, Blend blend) {
  // (t = size (1 - cos a), smooth at both ends.)
  constexpr int steps = 20000;
  double        sum   = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double a      = (i + 0.5) * 0.5 * kPi / steps;
    const double t      = size * (1.0 - std::cos(a));
    const double column = blend == Blend::Round ? size * (1.0 - std::sin(a)) : size - t;
    const double half   = std::max(0.0, kBoss * kBoss - (kCentre + t) * (kCentre + t));
    sum += (kEnd - std::sqrt(half)) * column * size * std::sin(a);
  }
  return sum * 0.5 * kPi / steps;
}

// What a chamfer takes beside the conical boss: at the depth s under the top
// the strip y from -(size - s) to 0, from the strip's end to the boss's side.
double taken_beside_a_cone(double size) {
  constexpr int steps = 2000;
  double        sum   = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double s      = (i + 0.5) * size / steps;
    const double width  = size - s;
    const double radius = kBoss + kTaper * s;
    // (The integral of sqrt(radius^2 - y^2) over y, from the rim to the bevel or the boss's nearest point.)
    const auto under = [radius](double y) {
      return 0.5 * (y * std::sqrt(std::max(0.0, radius * radius - y * y)) + radius * radius * std::asin(y / radius));
    };
    sum += kEnd * width - (under(std::min(kCentre + width, radius)) - under(kCentre));
  }
  return sum * size / steps;
}

// Each rim alone and, where `together`, both in one blend.
void check_rims(double turn, const char* where, double size, bool together, Blend blend = Blend::Round,
                double taper = 0.0) {
  const TopoDS_Shape body = strip_with_boss(turn, taper);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const double                   before = port::volume_of(body);
  const double                   each   = taper == 0.0 ? taken_by_a_rim(size, blend) : taken_beside_a_cone(size);
  const std::vector<TopoDS_Edge> rims   = port::edges_where(
    body, [](const gp_Pnt& p) { return std::abs(p.Z() - kTop) < 1e-6 && std::abs(p.Y()) < 1e-6; });
  CHECK(rims.size() == 2);
  std::vector<std::vector<TopoDS_Edge>> picks;
  for (const TopoDS_Edge& rim : rims) {
    picks.push_back({rim});
  }
  if (together) {
    picks.push_back(rims);
  }
  for (const std::vector<TopoDS_Edge>& pick : picks) {
    const TopoDS_Shape result =
      blend == Blend::Round ? port::rounded(body, pick, size) : port::chamfered(body, pick, size);
    CHECK(port::valid(result));
    if (result.IsNull()) {
      continue;
    }
    const double wanted = before - static_cast<double>(pick.size()) * each;
    const double volume = port::volume_of(result);
    std::printf("seam %s, %s %.2f, %zu rim(s): volume %.6f of %.6f, %d faces\n", where,
                blend == Blend::Round ? "radius" : "chamfer", size, pick.size(), volume, wanted,
                port::count_of(result, TopAbs_FACE));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(std::abs(volume - wanted) <= 1e-3);
  }
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

// One rim, then the other on that body, in both orders.
void check_rims_one_after_the_other(double turn, const char* where, Blend blend = Blend::Round) {
  const TopoDS_Shape body = strip_with_boss(turn, 0.0);
  if (body.IsNull()) {
    CHECK(!body.IsNull());
    return;
  }
  const double wanted  = port::volume_of(body) - 2.0 * taken_by_a_rim(kSize, blend);
  const auto   blended = [blend](const TopoDS_Shape& shape, const std::vector<TopoDS_Edge>& pick) {
    return blend == Blend::Round ? port::rounded(shape, pick, kSize) : port::chamfered(shape, pick, kSize);
  };
  for (const double side : {-1.0, 1.0}) {
    const auto rim_on = [](const TopoDS_Shape& shape, double on) {
      return port::edges_where(shape, [on](const gp_Pnt& p) {
        return std::abs(p.Z() - kTop) < 1e-6 && std::abs(p.Y()) < 1e-6 && p.X() * on > 0.0;
      });
    };
    const std::vector<TopoDS_Edge> one = rim_on(body, side);
    CHECK(one.size() == 1);
    const TopoDS_Shape first = blended(body, one);
    CHECK(port::valid(first));
    if (first.IsNull()) {
      continue;
    }
    const double                   between = port::volume_of(first);
    const std::vector<TopoDS_Edge> other   = rim_on(first, -side);
    CHECK(other.size() == 1);
    const TopoDS_Shape second = blended(first, other);
    CHECK(port::valid(second));
    if (second.IsNull()) {
      continue;
    }
    const double volume = port::volume_of(second);
    std::printf("seam %s, %s, the rim at x %s 0 first: volume %.6f of %.6f, %d faces after %d\n", where,
                blend == Blend::Round ? "radius" : "chamfer", side < 0.0 ? "<" : ">", volume, wanted,
                port::count_of(second, TopAbs_FACE), port::count_of(first, TopAbs_FACE));
    CHECK(port::count_of(second, TopAbs_SOLID) == 1);
    CHECK(std::abs(volume - wanted) <= 1e-3);
    // (A face more, the rounding or bevel, and one less, the first one's flat end.)
    CHECK(port::count_of(second, TopAbs_FACE) == port::count_of(first, TopAbs_FACE));
    // The input as it was.
    CHECK(std::abs(port::volume_of(first) - between) <= 1e-9 * between);
  }
}

void test_rims_rounded_past_the_boss() {
  check_rims(0.5 * kPi, "on the free side", kSize, true);
  check_rims(-0.5 * kPi, "in the middle of the foot", kSize, true);
  check_rims(-80.0 / 180.0 * kPi, "beside the middle", kSize, true);
  check_rims(-100.0 / 180.0 * kPi, "beside the middle on the other side", kSize, true);
}

void test_rims_rounded_one_after_the_other() {
  check_rims_one_after_the_other(0.5 * kPi, "on the free side");
  check_rims_one_after_the_other(-0.5 * kPi, "in the middle of the foot");
  check_rims_one_after_the_other(-0.44 * kPi, "beside the middle");
}

void test_rims_rounded_up_to_the_boss() { check_rims(0.5 * kPi, "on the free side", 0.99, true); }

// Chamfered alone, each rim ends where its rounding does (mitcad#7815); both
// together are one bevel past the boss (mitcad#7814).
void test_rims_chamfered_past_the_boss() {
  check_rims(0.5 * kPi, "on the free side", kSize, true, Blend::Bevel);
  check_rims(-0.5 * kPi, "in the middle of the foot", kSize, true, Blend::Bevel);
  check_rims(-0.44 * kPi, "beside the middle", kSize, false, Blend::Bevel);
  check_rims(-80.0 / 180.0 * kPi, "beside the middle, as 7814's", kSize, true, Blend::Bevel);
  check_rims(-100.0 / 180.0 * kPi, "beside the middle on the other side", kSize, true, Blend::Bevel);
  check_rims(-0.44 * kPi, "beside the middle of a cone's foot", kSize, false, Blend::Bevel, kTaper);
}

// The second bevel ends on the first one's section, as port patch 7813's rounding does.
void test_rims_chamfered_one_after_the_other() {
  check_rims_one_after_the_other(0.5 * kPi, "on the free side", Blend::Bevel);
  check_rims_one_after_the_other(-0.5 * kPi, "in the middle of the foot", Blend::Bevel);
  check_rims_one_after_the_other(-0.44 * kPi, "beside the middle", Blend::Bevel);
}

// Narrower, its contact meets the foot: the boss's side alone closes it.
void test_rims_chamfered_up_to_the_boss() {
  check_rims(0.5 * kPi, "on the free side", 0.99, false, Blend::Bevel);
}

} // namespace

MITCAD_PORT_TEST("7758", test_rims_rounded_past_the_boss);
MITCAD_PORT_TEST("7758", test_rims_rounded_up_to_the_boss);
MITCAD_PORT_TEST("7758", test_rims_rounded_one_after_the_other);
MITCAD_PORT_TEST("7758", test_rims_chamfered_past_the_boss);
MITCAD_PORT_TEST("7758", test_rims_chamfered_up_to_the_boss);
MITCAD_PORT_TEST("7758", test_rims_chamfered_one_after_the_other);
