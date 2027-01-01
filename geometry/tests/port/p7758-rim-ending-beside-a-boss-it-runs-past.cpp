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
//
// A boss that reaches 1.4 into the strip and 0.4 or 0.36 beyond the rim (radii of
// 0.9 and 0.88): its ellipse on the bevel's plane goes past the bevel by so much on
// the side of the wall. The plane is cut a hundredth wider than the bevel on each
// side. A quarter wider, 0.375, held the whole ellipse of the smaller boss, and one
// of the two rims was refused.
//
// The limits of that end (port patch 7965, mitcad#7965 and mitcad#7994), a case
// on each side of them:
// - The contact 0 to 0.046 past the foot, radii from 1 to 1.0457: the rounding
//   lies less than 0.001 under the foot and ends there without a flat face, in a
//   point up to 1.001. Without the patch both rims were taken (7.03 mm3 for 3.52),
//   or 2086 mm3 with the seam on the foot, valid from 1.002 on.
// - The wall beyond the boss turned or set back. Without the patch the rounding
//   was refused, or took both rims, from 0.00006 radians or 0.0011 on. Turned inwards
//   by more than 45 degrees, that wall closes the rounding, which runs on to it: the
//   same integral from the boss's side to the wall is added. Outwards it is refused.
// - A second rounding of another radius on the first one's section, up to 0.001
//   more or less; from 0.0035 more a flat face stays between them (7901), and
//   between those two limits it is refused. Without the patch 1.5005 after 1.5
//   was not valid.
// - A foot 5 under the blend's contact, on the body ten times as large. A quarter
//   turn, 1.57, was compared with that depth, and both rims were taken.
// - The boss's seam that leaves the flat face's plane, on a boss that leans.
//
// Both sizes 1.0, just as far as the boss reaches into the strip: the two contacts meet
// the foot in one point, a vertex since the first blend (port patch 8329, W-329). Without
// that patch the second one was not built or not valid, rounded or chamfered.
//
// Port patch 8370 (W-370): one of the two just meets the foot or stays short of it and the
// other passes it; or the boss's seam lies close beside the point where they end.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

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

double taken_by_a_rim(double size, Blend blend, double boss = kBoss, double centre = kCentre) {
  // (t = size (1 - cos a), smooth at both ends.)
  constexpr int steps = 20000;
  double        sum   = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double a      = (i + 0.5) * 0.5 * kPi / steps;
    const double t      = size * (1.0 - std::cos(a));
    const double column = blend == Blend::Round ? size * (1.0 - std::sin(a)) : size - t;
    const double half   = std::max(0.0, boss * boss - (centre + t) * (centre + t));
    sum += (kEnd - std::sqrt(half)) * column * size * std::sin(a);
  }
  return sum * 0.5 * kPi / steps;
}

// What a blend takes beside the conical boss: at the depth s under the top
// the strip y from -width to 0, from the strip's end to the boss's side.
double taken_beside_a_cone(double size, Blend blend = Blend::Bevel) {
  constexpr int steps = 2000;
  double        sum   = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double a      = (i + 0.5) * 0.5 * kPi / steps; // (as in taken_by_a_rim)
    const double s      = size * (1.0 - std::cos(a));
    const double width  = blend == Blend::Round ? size * (1.0 - std::sin(a)) : size - s;
    const double radius = kBoss + kTaper * s;
    // (The integral of sqrt(radius^2 - y^2) over y, from the rim to the bevel or the boss's nearest point.)
    const auto under = [radius](double y) {
      return 0.5 * (y * std::sqrt(std::max(0.0, radius * radius - y * y)) + radius * radius * std::asin(y / radius));
    };
    sum += (kEnd * width - (under(std::min(kCentre + width, radius)) - under(kCentre))) * size * std::sin(a);
  }
  return sum * 0.5 * kPi / steps;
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
  const double                   each   = taper == 0.0 ? taken_by_a_rim(size, blend) : taken_beside_a_cone(size, blend);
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

// What the end between the two leaves: nothing, the first one's flat end being
// gone (or there was none), or a flat face, the first one's or one that the second makes.
enum class Between { Nothing, NothingBefore, FlatFace, FlatFaceMade };

// One rim with first_size, then the other on that body with second_size, in both
// orders: the volume of the sections, and a face more for each blend, less the
// first one's flat end where `between_them` says that it goes. (`taken` by both, where the
// boss is no upright cylinder. With `scale` the body and both sizes are so many times as large.)
void check_rims_one_after_the_other_on(const TopoDS_Shape& body, const char* where, Blend blend, double first_size,
                                       double second_size, Between between_them, double taken = 0.0, double scale = 1.0) {
  if (body.IsNull()) {
    CHECK(!body.IsNull());
    return;
  }
  const double cube = scale * scale * scale;
  const double wanted =
    cube * (port::volume_of(body)
            - (taken > 0.0 ? taken : taken_by_a_rim(first_size, blend) + taken_by_a_rim(second_size, blend)));
  const auto blended = [blend](const TopoDS_Shape& shape, const std::vector<TopoDS_Edge>& pick, double size) {
    return blend == Blend::Round ? port::rounded(shape, pick, size) : port::chamfered(shape, pick, size);
  };
  for (const double side : {-1.0, 1.0}) {
    const auto rim_on = [scale](const TopoDS_Shape& shape, double on) {
      return port::edges_where(shape, [on, scale](const gp_Pnt& p) {
        return std::abs(p.Z() - kTop * scale) < 1e-6 && std::abs(p.Y()) < 1e-6 && p.X() * on > 0.0;
      });
    };
    // (A body of its own: a rounding leaves wider vertices in the one it was given,
    // 0.0026 after one with 1.5 and one with 1.504, more than the flat face's side.)
    gp_Trsf sized;
    sized.SetScale(gp_Pnt(0, 0, 0), scale);
    const TopoDS_Shape anew =
      scale == 1.0 ? BRepBuilderAPI_Copy(body).Shape() : BRepBuilderAPI_Transform(body, sized, true).Shape();
    const std::vector<TopoDS_Edge> one  = rim_on(anew, side);
    CHECK(one.size() == 1);
    // (Before the blends, so that one that fails is named.)
    std::printf("seam %s, %s %.5f then %.5f, the rim at x %s 0 first: ", where, blend == Blend::Round ? "radius" : "chamfer",
                first_size, second_size, side < 0.0 ? "<" : ">");
    std::fflush(stdout);
    const TopoDS_Shape first = blended(anew, one, first_size * scale);
    CHECK(port::valid(first));
    if (first.IsNull()) {
      std::printf("the first is not done\n");
      continue;
    }
    const double                   between = port::volume_of(first);
    const std::vector<TopoDS_Edge> other   = rim_on(first, -side);
    CHECK(other.size() == 1);
    const TopoDS_Shape second = blended(first, other, second_size * scale);
    CHECK(port::valid(second));
    if (second.IsNull()) {
      std::printf("the second is not done\n");
      continue;
    }
    const double volume = port::volume_of(second);
    std::printf("volume %.6f of %.6f, %d faces after %d\n", volume, wanted, port::count_of(second, TopAbs_FACE),
                port::count_of(first, TopAbs_FACE));
    CHECK(port::count_of(second, TopAbs_SOLID) == 1);
    CHECK(std::abs(volume - wanted) <= 1e-3 * cube);
    // (A face more, the rounding or bevel, and one less, the first one's flat end, where that goes;
    // or the flat end the second one makes.)
    const int more = between_them == Between::Nothing ? 0 : (between_them == Between::FlatFaceMade ? 2 : 1);
    CHECK(port::count_of(second, TopAbs_FACE) == port::count_of(first, TopAbs_FACE) + more);
    // The input as it was.
    CHECK(std::abs(port::volume_of(first) - between) <= 1e-9 * between);
  }
}

void check_rims_one_after_the_other(double turn, const char* where, Blend blend = Blend::Round,
                                    double first_size = kSize, double second_size = kSize,
                                    Between between_them = Between::Nothing) {
  check_rims_one_after_the_other_on(strip_with_boss(turn, 0.0), where, blend, first_size, second_size, between_them);
}

// Both blends of 1.0, one after the other: their contacts meet the foot in the one
// point (port patch 8329).
void check_contacts_that_meet_in_the_foot(Blend blend) {
  const auto check = [blend](double turn, const char* where) {
    check_rims_one_after_the_other(turn, where, blend, 1.0, 1.0, Between::NothingBefore);
  };
  check(0.5 * kPi, "on the free side");
  check(-0.5 * kPi, "in the middle of the foot");
  check(-80.0 / 180.0 * kPi, "beside the middle");
  check(-100.0 / 180.0 * kPi, "beside the middle on the other side");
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

// The bevel's plane is cut a hundredth wider than the bevel on each side.
void test_rims_chamfered_past_a_small_boss() {
  constexpr double   reach = 1.4; // into the strip
  const TopoDS_Shape web   = joined(BRepPrimAPI_MakeBox(gp_Pnt(-kEnd, -9, 0), gp_Pnt(kEnd, 0, kTop)).Shape(),
                                    BRepPrimAPI_MakeBox(gp_Pnt(-kEnd, 0, 0), gp_Pnt(kEnd, 20, 3)).Shape());
  for (const double radius : {0.9, 0.88}) {
    for (const double seam : {0.5 * kPi, -0.5 * kPi, -80.0 / 180.0 * kPi, 0.0}) {
      const gp_Ax2       axes(gp_Pnt(0, radius - reach, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(seam), std::sin(seam), 0));
      const TopoDS_Shape body = joined(web, BRepPrimAPI_MakeCylinder(axes, radius, kHigh).Shape());
      CHECK(port::valid(body));
      if (body.IsNull()) {
        continue;
      }
      const double                   wanted = taken_by_a_rim(kSize, Blend::Bevel, radius, radius - reach);
      const std::vector<TopoDS_Edge> rims   = port::edges_where(
        body, [](const gp_Pnt& p) { return std::abs(p.Z() - kTop) < 1e-6 && std::abs(p.Y()) < 1e-6; });
      CHECK(rims.size() == 2);
      for (const TopoDS_Edge& rim : rims) {
        const TopoDS_Shape result = port::chamfered(body, {rim}, kSize);
        CHECK(port::valid(result));
        if (!result.IsNull()) {
          const double taken = port::volume_of(body) - port::volume_of(result);
          std::printf("a boss of %.2f, seam at %.0f: %.6f of %.6f taken\n", radius, seam * 180.0 / kPi, taken, wanted);
          CHECK(std::abs(taken - wanted) <= 1e-3);
        }
      }
    }
  }
}

// The second bevel ends on the first one's section, as port patch 7813's rounding does.
void test_rims_chamfered_one_after_the_other() {
  check_rims_one_after_the_other(0.5 * kPi, "on the free side", Blend::Bevel);
  check_rims_one_after_the_other(-0.5 * kPi, "in the middle of the foot", Blend::Bevel);
  check_rims_one_after_the_other(-0.44 * kPi, "beside the middle", Blend::Bevel);
  check_contacts_that_meet_in_the_foot(Blend::Bevel);
  // (A conical boss's too.)
  check_rims_one_after_the_other_on(strip_with_boss(0.5 * kPi, kTaper), "on the free side of a cone", Blend::Bevel, 1.0,
                                    1.0, Between::NothingBefore, 2.0 * taken_beside_a_cone(1.0));
}

// Narrower, its contact meets the foot: the boss's side alone closes it.
void test_rims_chamfered_up_to_the_boss() {
  check_rims(0.5 * kPi, "on the free side", 0.99, false, Blend::Bevel);
}

struct Seam {
  double      turn;
  const char* where;
};
constexpr Seam kSeams[] = {{0.5 * kPi, "on the free side"},
                           {-0.5 * kPi, "in the middle of the foot"},
                           {-80.0 / 180.0 * kPi, "beside the middle"}};

// The contact just past the foot: inside and outside 1.001, where the end is no
// point any more, and 1.0457, where it gets its flat face.
void test_rims_rounded_just_past_the_foot() {
  for (const Seam& seam : kSeams) {
    for (const double size : {1.0, 1.0009, 1.0011, 1.02, 1.045, 1.0465}) {
      check_rims(seam.turn, seam.where, size, false);
    }
  }
  // The seam so near the middle that the rounding is not 0.001 deep under it.
  check_rims(-89.0 / 180.0 * kPi, "one degree beside the middle", 1.01, false);
  // The second rounding ends where the first one did.
  for (const double size : {1.0009, 1.02}) {
    check_rims_one_after_the_other(0.5 * kPi, "on the free side", Blend::Round, size, size, Between::NothingBefore);
    check_rims_one_after_the_other(-0.5 * kPi, "in the middle of the foot", Blend::Round, size, size,
                                   Between::NothingBefore);
  }
  check_contacts_that_meet_in_the_foot(Blend::Round);
}

// The boss, upright or leaning by `lean` along the rims about the foot's nearest
// point, with its seam there; it starts inside the floor and the strip.
TopoDS_Shape boss_at(double lean) {
  const gp_Dir up(std::sin(lean), 0, std::cos(lean));
  const double down = kTop - 1.0;
  const gp_Pnt from(-down * up.X(), kCentre, kTop - down * up.Z());
  return BRepPrimAPI_MakeCylinder(gp_Ax2(from, up, gp_Dir(0, -1, 0)), kBoss, kHigh - 1.0).Shape();
}

// The strip's outline with another wall beyond the boss, from (2, 0) inside the boss.
TopoDS_Shape strip_of(const std::vector<gp_Pnt>& outline) {
  BRepBuilderAPI_MakePolygon border;
  for (const gp_Pnt& corner : outline) {
    border.Add(corner);
  }
  border.Close();
  const TopoDS_Shape strip = BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(border.Wire()).Face(), gp_Vec(0, 0, kTop)).Shape();
  const TopoDS_Shape floor = BRepPrimAPI_MakeBox(gp_Pnt(-kEnd, -9, 0), gp_Pnt(kEnd, 20, 3)).Shape();
  return joined(strip, floor);
}

// What a rounding of `size` takes past the boss, up to a wall from (2, 0) on turned inwards by `turn`.
double taken_up_to_a_turned_wall(double size, double turn) {
  constexpr int steps = 20000;
  double        sum   = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double a    = (i + 0.5) * 0.5 * kPi / steps; // (as in taken_by_a_rim)
    const double t    = size * (1.0 - std::cos(a));
    const double half = std::sqrt(std::max(0.0, kBoss * kBoss - (kCentre + t) * (kCentre + t)));
    sum += std::max(0.0, 2.0 + t / std::tan(turn) - half) * size * (1.0 - std::sin(a)) * size * std::sin(a);
  }
  return sum * 0.5 * kPi / steps;
}

enum class Beyond { EndsAtTheBoss, RunsOnToTheWall, Refused };

// The rim on the side of the first wall, rounded with kSize where the wall beyond the boss runs
// through `beyond`, `what` by `much`: it takes what `end` says, or is refused.
void check_rim_before(const std::vector<gp_Pnt>& beyond, const char* what, double much,
                      Beyond end = Beyond::EndsAtTheBoss) {
  std::vector<gp_Pnt> outline = {gp_Pnt(-kEnd, -9, 0)};
  outline.insert(outline.end(), beyond.begin(), beyond.end());
  outline.push_back(gp_Pnt(2, 0, 0));
  outline.push_back(gp_Pnt(-kEnd, 0, 0));
  const TopoDS_Shape web  = strip_of(outline);
  const TopoDS_Shape body = web.IsNull() ? web : joined(web, boss_at(0.0));
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> rim = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - kTop) < 1e-6 && std::abs(p.Y()) < 1e-6 && p.X() < 0.0;
  });
  CHECK(rim.size() == 1);
  const TopoDS_Shape result = port::rounded(body, rim, kSize);
  if (end == Beyond::Refused) {
    std::printf("the wall beyond %s by %.5f: %s\n", what, much, result.IsNull() ? "refused" : "built");
    CHECK(result.IsNull());
    return;
  }
  CHECK(port::valid(result));
  if (result.IsNull()) {
    return;
  }
  const double taken  = port::volume_of(body) - port::volume_of(result);
  const double wanted = taken_by_a_rim(kSize, Blend::Round)
                        + (end == Beyond::RunsOnToTheWall ? taken_up_to_a_turned_wall(kSize, much) : 0.0);
  std::printf("the wall beyond %s by %.5f: %.6f of %.6f taken\n", what, much, taken, wanted);
  CHECK(std::abs(taken - wanted) <= 1e-3);
}

void test_wall_beyond_the_boss_turned_or_set_back() {
  // Turned inwards, and outwards. The patch's limit is 45 degrees, 0.7854: turned inwards by
  // more, the wall itself closes the rounding, which runs on to it; outwards it is refused.
  for (const double turn : {0.00004, 0.00006, 0.00011, 0.001, 0.1, 0.7, 0.78, 0.79, 1.0, -0.1, -0.78, -0.79}) {
    const Beyond end  = std::abs(turn) < 0.25 * kPi ? Beyond::EndsAtTheBoss
                        : turn > 0.0                ? Beyond::RunsOnToTheWall
                                                    : Beyond::Refused;
    const double drop = (kEnd - 2.0) * std::tan(turn);
    if (drop < 9.0) {
      check_rim_before({gp_Pnt(kEnd, -9, 0), gp_Pnt(kEnd, -drop, 0)}, "turned", turn, end);
    } else {
      check_rim_before({gp_Pnt(2.0 + 9.0 / std::tan(turn), -9, 0)}, "turned", turn, end);
    }
  }
  for (const double back : {0.0009, 0.0011, 0.5}) {
    check_rim_before({gp_Pnt(kEnd, -9, 0), gp_Pnt(kEnd, -back, 0), gp_Pnt(2, -back, 0)}, "set back", back);
  }
}

// The second rounding refused on the body of the first one, of first_size.
void check_second_refused(const TopoDS_Shape& body, double second_size, const char* what, double first_size = kSize) {
  const auto rim_on = [](const TopoDS_Shape& shape, double on) {
    return port::edges_where(shape, [on](const gp_Pnt& p) {
      return std::abs(p.Z() - kTop) < 1e-6 && std::abs(p.Y()) < 1e-6 && p.X() * on > 0.0;
    });
  };
  const TopoDS_Shape first = port::rounded(body, rim_on(body, -1.0), first_size);
  CHECK(port::valid(first));
  if (!first.IsNull()) {
    const TopoDS_Shape second = port::rounded(first, rim_on(first, 1.0), second_size);
    std::printf("%s: %s\n", what, second.IsNull() ? "refused" : "built");
    CHECK(second.IsNull());
  }
}

void test_second_rounding_of_nearly_the_same_radius() {
  for (const Seam& seam : {kSeams[0], kSeams[1]}) {
    for (const double more : {0.00035, 0.0005, 0.0009, -0.0009}) {
      check_rims_one_after_the_other(seam.turn, seam.where, Blend::Round, kSize, kSize + more);
    }
    check_rims_one_after_the_other(seam.turn, seam.where, Blend::Round, kSize, kSize + 0.004, Between::FlatFace);
    const TopoDS_Shape body = strip_with_boss(seam.turn, 0.0);
    check_second_refused(body, kSize + 0.0011, "0.0011 more");
    check_second_refused(body, kSize + 0.003, "0.003 more");
  }
  check_rims_one_after_the_other(kSeams[0].turn, kSeams[0].where, Blend::Round, kSize, kSize - 0.0011,
                                 Between::FlatFace);
}

// Ten times the body and a radius of 25: 5 deep under the foot.
void test_rim_rounded_far_past_the_foot_of_a_large_boss() {
  const TopoDS_Shape strip = BRepPrimAPI_MakeBox(gp_Pnt(-200, -90, 0), gp_Pnt(200, 0, 120)).Shape();
  const TopoDS_Shape floor = BRepPrimAPI_MakeBox(gp_Pnt(-200, 0, 0), gp_Pnt(200, 200, 30)).Shape();
  const TopoDS_Shape boss =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 80, 0), gp_Dir(0, 0, 1), gp_Dir(0, 1, 0)), 90.0, 200.0).Shape();
  const TopoDS_Shape web  = joined(strip, floor);
  const TopoDS_Shape body = web.IsNull() ? web : joined(web, boss);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> rim = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - 120.0) < 1e-6 && std::abs(p.Y()) < 1e-6 && p.X() < 0.0;
  });
  CHECK(rim.size() == 1);
  const TopoDS_Shape result = port::rounded(body, rim, 25.0);
  CHECK(port::valid(result));
  if (!result.IsNull()) {
    const double taken  = port::volume_of(body) - port::volume_of(result);
    const double wanted = 1000.0 * taken_by_a_rim(2.5, Blend::Round);
    std::printf("ten times as large: %.6f of %.6f taken\n", taken, wanted);
    CHECK(std::abs(taken - wanted) <= 1e-5 * wanted);
  }
}

// The boss leans along the rims: its seam, run on down from the foot, comes beside
// the first rounding's end, where the second one would end, by that end's depth
// under the foot, 0.0858, times the lean's tangent. Up to 0.0001 it is one point
// with it: 0.000075 at 0.05 degrees; 0.00015 at 0.1 and 0.003 at 2 are not. (So
// small a lean changes the volume by less than 0.00001.)
void test_seam_beside_the_first_ones_end() {
  const TopoDS_Shape web = strip_of(
    {gp_Pnt(-kEnd, -9, 0), gp_Pnt(kEnd, -9, 0), gp_Pnt(kEnd, 0, 0), gp_Pnt(-kEnd, 0, 0)});
  const auto leaning = [&web](double degrees) {
    const TopoDS_Shape body = web.IsNull() ? web : joined(web, boss_at(degrees / 180.0 * kPi));
    CHECK(port::valid(body));
    return body;
  };
  check_rims_one_after_the_other_on(leaning(0.05), "in the foot of a boss leaning by 0.05 degrees", Blend::Round,
                                    kSize, kSize, Between::Nothing);
  for (const double degrees : {0.1, 2.0}) {
    const TopoDS_Shape body = leaning(degrees);
    if (!body.IsNull()) {
      check_second_refused(body, kSize, "the seam beside the first one's end");
    }
  }
}

// The rim at x < 0 beside a cone, rounded, took both rims, and its body was valid
// (W-370, point 1): with the seam 10 degrees beside the middle.
void test_rims_rounded_beside_a_cone() {
  for (const double seam : {-80.0, -100.0}) {
    check_rims(seam / 180.0 * kPi, "beside the middle of a cone's foot", 1.0, false, Blend::Round, kTaper);
  }
}

// The second rim of another size, where one of the two contacts just meets the foot
// or stays short of it (port patch 8370). Without the patch most were not built.
void test_second_rim_of_another_size_about_the_boss_s_reach() {
  struct Pair {
    double  first, second;
    Between between;
  };
  const auto check = [](double seam, Blend blend, const std::vector<Pair>& pairs) {
    for (const Pair& pair : pairs) {
      check_rims_one_after_the_other(seam / 180.0 * kPi, "for two sizes", blend, pair.first, pair.second, pair.between);
    }
  };
  for (const double seam : {90.0, -80.0, -89.0}) {
    check(seam, Blend::Round,
          {{0.7, 1.0, Between::NothingBefore},
           {1.0, 1.5, Between::FlatFaceMade},
           {1.5, 1.0, Between::FlatFace},
           {0.9995, 1.0, Between::NothingBefore},
           {1.0005, 1.0, Between::NothingBefore},
           {1.02, 1.5, Between::FlatFaceMade},
           {1.5, 1.02, Between::FlatFace}});
  }
  for (const double seam : {-80.0, -89.0}) {
    check(seam, Blend::Bevel,
          {{0.7, 1.0, Between::NothingBefore},
           {1.0, 1.5, Between::FlatFaceMade},
           {1.5, 1.0, Between::FlatFace},
           {0.9995, 1.0, Between::NothingBefore}});
  }
}

// The boss's seam 0.157 and 0.047 beside the point where both contacts meet the foot;
// and a tenth of the size, where 1.56 is as near. Without port patch 8370 the first
// blend went on to the seam, past that point: not valid. And two bevels at a cone,
// where the second one was not built.
void test_seam_close_beside_the_point_both_contacts_meet_in() {
  for (const double seam : {-89.0, -89.7}) {
    for (const Blend blend : {Blend::Round, Blend::Bevel}) {
      check_rims_one_after_the_other(seam / 180.0 * kPi, "close beside the middle", blend, 1.0, 1.0,
                                     Between::NothingBefore);
      check_rims_one_after_the_other_on(strip_with_boss(seam / 180.0 * kPi, kTaper), "close beside the middle of a cone's foot",
                                        blend, 1.0, 1.0, Between::NothingBefore, 2.0 * taken_beside_a_cone(1.0, blend));
    }
  }
  check_rims_one_after_the_other_on(strip_with_boss(-80.0 / 180.0 * kPi, 0.0), "beside the middle, a tenth of the size",
                                    Blend::Round, 1.0, 1.0, Between::NothingBefore, 0.0, 0.1);
  for (const double seam : {-90.0, -100.0}) {
    check_rims_one_after_the_other_on(strip_with_boss(seam / 180.0 * kPi, kTaper), "in a cone's foot", Blend::Bevel, 1.0,
                                      1.0, Between::NothingBefore, 2.0 * taken_beside_a_cone(1.0, Blend::Bevel));
  }
}

// Both sections less than 0.001 under the foot and more than that apart along the rim's
// top: no face fits between them. One order was built, not valid.
void test_two_sizes_that_both_just_pass_the_foot_are_refused() {
  const TopoDS_Shape body = strip_with_boss(0.5 * kPi, 0.0);
  check_second_refused(body, 1.02, "1.02 after 1.03", 1.03);
  check_second_refused(body, 1.03, "1.03 after 1.02", 1.02);
}

} // namespace

MITCAD_PORT_TEST("7758", test_rims_rounded_past_the_boss);
MITCAD_PORT_TEST("7758", test_rims_rounded_up_to_the_boss);
MITCAD_PORT_TEST("7758", test_rims_rounded_one_after_the_other);
MITCAD_PORT_TEST("7758", test_rims_chamfered_past_the_boss);
MITCAD_PORT_TEST("7758", test_rims_chamfered_up_to_the_boss);
MITCAD_PORT_TEST("7758", test_rims_chamfered_past_a_small_boss);
MITCAD_PORT_TEST("7758", test_rims_chamfered_one_after_the_other);
MITCAD_PORT_TEST("7758", test_rims_rounded_just_past_the_foot);
MITCAD_PORT_TEST("7758", test_wall_beyond_the_boss_turned_or_set_back);
MITCAD_PORT_TEST("7758", test_second_rounding_of_nearly_the_same_radius);
MITCAD_PORT_TEST("7758", test_rim_rounded_far_past_the_foot_of_a_large_boss);
MITCAD_PORT_TEST("7758", test_seam_beside_the_first_ones_end);
MITCAD_PORT_TEST("7758", test_rims_rounded_beside_a_cone);
MITCAD_PORT_TEST("7758", test_second_rim_of_another_size_about_the_boss_s_reach);
MITCAD_PORT_TEST("7758", test_seam_close_beside_the_point_both_contacts_meet_in);
MITCAD_PORT_TEST("7758", test_two_sizes_that_both_just_pass_the_foot_are_refused);
