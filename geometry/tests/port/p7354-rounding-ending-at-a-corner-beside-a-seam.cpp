// SPDX-License-Identifier: MIT
// Port patch 7354: a rounding that ends at a corner between two faces of one
// round surface, their common edge taken for a seam (mitcad#7354).
//
// A boss of radius 10, 20 high, and a web 12 high from it to x = 40 (y from -9
// to 9), joined, then a channel 10 wide and 9 deep cut along the web, open at
// x = 40 and bounded by the boss at its other end; the body's faces and edges
// merged after each. The cutting body is itself bounded by a whole cylinder
// whose seam, at the angle 0, lies in the middle of the channel's end, and is
// not merged: its end is two faces with the seam between them. The merge after
// the cut leaves one half of that end a face of its own beside the boss's side,
// the two on one surface; the arc between them ends at the channel's corner
// (8.66, 5, 12), where one of the channel's rims ends.
//
// Without the patch the rim at y = 5 is refused ("Failed to find edge"), alone
// and with the other one, and its chamfer too. Rounded with 1.5 are each rim
// and both, the boss's seam at 90 and at 180 degrees, and a conical boss; the
// rim at y = 5 is chamfered as well. The volume is that of the sections: at
// the depth t into the web from the channel's wall, a rounding takes a column
// r - sqrt(r^2 - (r - t)^2) high, a chamfer one r - t high, each layer of it
// from the boss to x = 40.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopLoc_Location.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi      = 3.14159265358979323846;
constexpr double kHeight  = 20.0; // the boss's height
constexpr double kEnd     = 40.0; // the web's end, along x
constexpr double kTop     = 12.0; // its top
constexpr double kFloor   = 3.0;  // the channel's floor
constexpr double kChannel = 5.0;  // half the channel's width
constexpr double kRadius  = 1.5;

// The boss: its radius at z = 0 and at its top, and the angle of its seam.
struct Boss {
  const char* name;
  double      foot;
  double      top;
  double      degrees;
};

TopoDS_Shape merged(BRepAlgoAPI_BooleanOperation& operation) {
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  operation.SimplifyResult(true, true);
  return operation.Shape();
}

// A body of the boss's shape about the z axis, its seam at the angle given.
TopoDS_Shape round_body(const Boss& boss, double degrees) {
  const TopoDS_Shape body = boss.foot == boss.top
                              ? BRepPrimAPI_MakeCylinder(boss.foot, kHeight).Shape()
                              : BRepPrimAPI_MakeCone(boss.foot, boss.top, kHeight).Shape();
  gp_Trsf            turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), degrees * kPi / 180.0);
  return degrees == 0.0 ? body : body.Moved(TopLoc_Location(turn));
}

TopoDS_Shape boss_with_channelled_web(const Boss& boss) {
  const TopoDS_Shape web = BRepPrimAPI_MakeBox(gp_Pnt(0, -9, 0), gp_Pnt(kEnd, 9, kTop)).Shape();
  BRepAlgoAPI_Fuse   join(web, round_body(boss, boss.degrees));
  const TopoDS_Shape whole = merged(join);
  const TopoDS_Shape box =
    BRepPrimAPI_MakeBox(gp_Pnt(5, -kChannel, kFloor), gp_Pnt(kEnd + 10, kChannel, kTop)).Shape();
  // (Not merged: that would take the seam out of the channel's end, and the
  // case with it.)
  BRepAlgoAPI_Cut end(box, round_body(boss, 0.0));
  if (whole.IsNull() || !end.IsDone() || end.HasErrors()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(whole, end.Shape());
  return merged(cut);
}

double taken_along_a_rim(const Boss& boss, bool chamfer) {
  // (t = r (1 - cos a), smooth at both ends.)
  constexpr int steps = 2000, layers = 100;
  double        sum = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double a      = (i + 0.5) * 0.5 * kPi / steps;
    const double t      = kRadius * (1.0 - std::cos(a));
    const double height = chamfer ? kRadius - t : kRadius * (1.0 - std::sin(a));
    const double width  = kRadius * std::sin(a) * 0.5 * kPi / steps;
    const double y      = kChannel + t;
    for (int k = 0; k < layers; ++k) {
      const double z = kTop - height * (k + 0.5) / layers;
      const double r = boss.foot + (boss.top - boss.foot) * z / kHeight;
      sum += (kEnd - std::sqrt(r * r - y * y)) * height / layers * width;
    }
  }
  return sum;
}

void check_result(const TopoDS_Shape& result, double wanted, const char* boss, const char* what) {
  CHECK(port::valid(result));
  if (result.IsNull()) {
    return;
  }
  const double volume = port::volume_of(result);
  std::printf("%s, %s: volume %.6f of %.6f, %d faces\n", boss, what, volume, wanted,
              port::count_of(result, TopAbs_FACE));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(std::abs(volume - wanted) <= 1e-3);
}

void check_rims(const Boss& boss) {
  const TopoDS_Shape body = boss_with_channelled_web(boss);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  // (Half of the channel's end is a face of its own: the case.)
  CHECK(port::count_of(body, TopAbs_FACE) == 12);
  const auto rim = [&](double y) {
    return port::edges_where(body, [&](const gp_Pnt& p) {
      return std::abs(p.Z() - kTop) < 1e-6 && p.X() > 15.0 && std::abs(p.Y() - y) < 1e-6;
    });
  };
  const std::vector<TopoDS_Edge> beside = rim(kChannel), across = rim(-kChannel);
  CHECK(beside.size() == 1 && across.size() == 1);
  if (beside.size() != 1 || across.size() != 1) {
    return;
  }
  const double before = port::volume_of(body);
  const double each   = taken_along_a_rim(boss, false);
  check_result(port::rounded(body, beside, kRadius), before - each, boss.name, "the rim at the arc");
  check_result(port::rounded(body, across, kRadius), before - each, boss.name, "the rim across");
  check_result(port::rounded(body, {beside[0], across[0]}, kRadius), before - 2.0 * each, boss.name, "both rims");
  check_result(port::chamfered(body, beside, kRadius), before - taken_along_a_rim(boss, true), boss.name,
               "the rim at the arc chamfered");
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

void test_rims_ending_beside_the_channels_own_seam() {
  check_rims({"boss, seam at 90", 10.0, 10.0, 90.0});
  check_rims({"boss, seam at 180", 10.0, 10.0, 180.0});
}

void test_rims_ending_at_a_conical_boss() {
  check_rims({"conical boss, seam at 90", 12.0, 8.0, 90.0});
}

} // namespace

MITCAD_PORT_TEST("7354", test_rims_ending_beside_the_channels_own_seam);
MITCAD_PORT_TEST("7354", test_rims_ending_at_a_conical_boss);
