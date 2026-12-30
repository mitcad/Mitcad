// SPDX-License-Identifier: MIT
// Port patch 7471: a rounding that ends between two faces of one round
// surface, where the circle of the arc between them starts at the corner
// (mitcad#7471).
//
// The body of port patch 7354: a boss of radius 10, 20 high, its seam at 90
// degrees, and a web 12 high from it to x = 40 (y from -9 to 9), joined, then a
// channel 10 wide and 9 deep cut along the web, open at x = 40 and bounded by
// the boss at its other end; the body's faces and edges merged after each. Here
// the cylinder that bounds the cutting body, which is not merged, is turned to
// 330 degrees: its seam lies in the channel's corner at y = -5, and the arc
// between the two faces at the end is on a circle that starts there.
//
// Without the patch the arc runs on past the corner the long way round: the rim
// at y = -5 is refused, and the same rim of the body's mirror image, at y = 5,
// gives a body that is not valid. Each rim and both are rounded with 1.5 on
// both bodies; each rounding takes, at the depth t into the web from the
// channel's wall, a column r - sqrt(r^2 - (r - t)^2) high from the boss to
// x = 40.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopLoc_Location.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi      = 3.14159265358979323846;
constexpr double kBoss    = 10.0; // the boss's radius
constexpr double kEnd     = 40.0; // the web's end, along x
constexpr double kTop     = 12.0; // its top
constexpr double kChannel = 5.0;  // half the channel's width
constexpr double kRadius  = 1.5;

TopoDS_Shape merged(BRepAlgoAPI_BooleanOperation& operation) {
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  operation.SimplifyResult(true, true);
  return operation.Shape();
}

// The boss's cylinder, its seam at the angle given.
TopoDS_Shape cylinder(double degrees) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), degrees * kPi / 180.0);
  return BRepPrimAPI_MakeCylinder(kBoss, 20.0).Shape().Moved(TopLoc_Location(turn));
}

TopoDS_Shape boss_with_channelled_web() {
  const TopoDS_Shape web = BRepPrimAPI_MakeBox(gp_Pnt(0, -9, 0), gp_Pnt(kEnd, 9, kTop)).Shape();
  BRepAlgoAPI_Fuse   join(web, cylinder(90.0));
  const TopoDS_Shape whole = merged(join);
  const TopoDS_Shape box =
    BRepPrimAPI_MakeBox(gp_Pnt(5, -kChannel, 3), gp_Pnt(kEnd + 10, kChannel, kTop)).Shape();
  // (Not merged: the case needs this cylinder's own seam, port patch 7354.)
  BRepAlgoAPI_Cut end(box, cylinder(330.0));
  if (whole.IsNull() || !end.IsDone() || end.HasErrors()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(whole, end.Shape());
  return merged(cut);
}

double taken_along_a_rim() {
  // (t = r (1 - cos a), smooth at both ends.)
  constexpr int steps = 20000;
  double        sum   = 0.0;
  for (int i = 0; i < steps; ++i) {
    const double a = (i + 0.5) * 0.5 * kPi / steps;
    const double y = kChannel + kRadius * (1.0 - std::cos(a));
    sum += (kEnd - std::sqrt(kBoss * kBoss - y * y)) * kRadius * (1.0 - std::sin(a)) * kRadius * std::sin(a);
  }
  return sum * 0.5 * kPi / steps;
}

void check_rims(const TopoDS_Shape& body, const char* name) {
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  // (The channel's end is a face of its own beside the boss's side: the case.)
  CHECK(port::count_of(body, TopAbs_FACE) == 12);
  const double before = port::volume_of(body);
  const double each   = taken_along_a_rim();
  for (int rims = 1; rims <= 3; ++rims) {
    const bool                     low = (rims & 1) != 0, high = (rims & 2) != 0;
    const std::vector<TopoDS_Edge> edges = port::edges_where(body, [&](const gp_Pnt& p) {
      return std::abs(p.Z() - kTop) < 1e-6 && p.X() > 15.0
             && ((low && std::abs(p.Y() + kChannel) < 1e-6) || (high && std::abs(p.Y() - kChannel) < 1e-6));
    });
    const int                      count = (low ? 1 : 0) + (high ? 1 : 0);
    CHECK(static_cast<int>(edges.size()) == count);
    const TopoDS_Shape result = port::rounded(body, edges, kRadius);
    CHECK(port::valid(result));
    if (result.IsNull()) {
      continue;
    }
    const double wanted = before - count * each;
    const double volume = port::volume_of(result);
    std::printf("%s, rims%s%s: volume %.6f of %.6f\n", name, low ? " low" : "", high ? " high" : "", volume,
                wanted);
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(std::abs(volume - wanted) <= 1e-3);
  }
}

void test_rims_ending_where_the_arc_starts() {
  const TopoDS_Shape body = boss_with_channelled_web();
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  check_rims(body, "the body");
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0)));
  check_rims(BRepBuilderAPI_Transform(body, mirror, true).Shape(), "its mirror image");
}

} // namespace

MITCAD_PORT_TEST("7471", test_rims_ending_where_the_arc_starts);
