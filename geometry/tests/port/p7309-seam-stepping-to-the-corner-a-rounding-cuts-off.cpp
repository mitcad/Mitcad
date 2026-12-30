// SPDX-License-Identifier: MIT
// Port patch 7309: a rounding that ends at the corner a face's stepping seam
// runs to (mitcad#7309).
//
// A boss of radius 10, 20 high, and a web 12 high from it to x = 40 (y from -9
// to 9), joined, then a channel 10 wide and 9 deep cut along the web, open at
// x = 40 and bounded by the boss at its other end; the faces and edges merged
// after each. The boss's side is one face from the channel's floor to the
// boss's top, its seam (at the angle 0) going down to the web's top at z = 12
// and along the edge there to the channel's corner (8.66, 5, 12), where one of
// the channel's rims ends.
//
// Rounded with 1.5, that rim cuts the web away beside the boss, and the corner
// comes to lie inside the boss's side. Without the patch the seam and the
// boss's top rim are lost from that face: an open body of 7020.8 mm3. Rounded
// are the rim at that corner, the one across the channel, and both, with the
// seam there and with the boss turned so that it lies on its free side, where
// it does not step. The volume is that of the sections: a rounding along the
// rim takes, at the depth t into the web from the channel's wall, a column
// r - sqrt(r^2 - (r - t)^2) high from the boss to x = 40.

#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi      = 3.14159265358979323846;
constexpr double kBoss    = 10.0; // the boss's radius
constexpr double kHeight  = 20.0; // and height
constexpr double kEnd     = 40.0; // the web's end, along x
constexpr double kTop     = 12.0; // its top
constexpr double kFloor   = 3.0;  // the channel's floor
constexpr double kChannel = 5.0;  // half the channel's width
constexpr double kRadius  = 1.5;

TopoDS_Shape merged(BRepAlgoAPI_BooleanOperation& operation) {
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  operation.SimplifyResult(true, true);
  return operation.Shape();
}

// The boss's and the channel's cylinder about the z axis, its seam at `turn`.
TopoDS_Shape cylinder(double turn) {
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(turn), std::sin(turn), 0));
  return BRepPrimAPI_MakeCylinder(axes, kBoss, kHeight).Shape();
}

TopoDS_Shape boss_with_channelled_web(double turn) {
  const TopoDS_Shape web = BRepPrimAPI_MakeBox(gp_Pnt(0, -9, 0), gp_Pnt(kEnd, 9, kTop)).Shape();
  BRepAlgoAPI_Fuse   join(web, cylinder(turn));
  const TopoDS_Shape whole = merged(join);
  // (The channel's end without a seam of its own.)
  const TopoDS_Shape box =
    BRepPrimAPI_MakeBox(gp_Pnt(5, -kChannel, kFloor), gp_Pnt(kEnd + 10, kChannel, kTop)).Shape();
  BRepAlgoAPI_Cut end(box, cylinder(kPi));
  if (whole.IsNull() || !end.IsDone()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(whole, end.Shape());
  return merged(cut);
}

// The edges at the web's top that one face uses on both of its sides.
int steps_of_seams(const TopoDS_Shape& body) {
  int steps = 0;
  for (const TopoDS_Edge& edge :
       port::edges_where(body, [](const gp_Pnt& p) { return std::abs(p.Z() - kTop) < 1e-6; })) {
    for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
      steps += BRep_Tool::IsClosed(edge, TopoDS::Face(f.Current())) ? 1 : 0;
    }
  }
  return steps;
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

void check_rims(const TopoDS_Shape& body, const char* where) {
  const double before = port::volume_of(body);
  const double each   = taken_along_a_rim();
  const auto   rims   = [&](bool low, bool high) {
    return port::edges_where(body, [&](const gp_Pnt& p) {
      return std::abs(p.Z() - kTop) < 1e-6 && p.X() > 15.0
             && ((low && std::abs(p.Y() + kChannel) < 1e-6) || (high && std::abs(p.Y() - kChannel) < 1e-6));
    });
  };
  for (const auto& [low, high] : {std::pair(true, false), std::pair(false, true), std::pair(true, true)}) {
    const std::vector<TopoDS_Edge> edges = rims(low, high);
    const int                      count = (low ? 1 : 0) + (high ? 1 : 0);
    CHECK(static_cast<int>(edges.size()) == count);
    const TopoDS_Shape result = port::rounded(body, edges, kRadius);
    CHECK(port::valid(result));
    if (result.IsNull()) {
      continue;
    }
    const double wanted = before - count * each;
    const double volume = port::volume_of(result);
    std::printf("%s, rims %s%s: volume %.6f of %.6f, %d faces\n", where, low ? "low " : "", high ? "high" : "",
                volume, wanted, port::count_of(result, TopAbs_FACE));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(std::abs(volume - wanted) <= 1e-3);
    CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + count);
  }
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

void test_rims_with_the_seam_stepping_to_a_corner() {
  const TopoDS_Shape body = boss_with_channelled_web(0.0);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  CHECK(steps_of_seams(body) == 1);
  check_rims(body, "seam over the channel");
}

void test_rims_with_the_seam_on_the_free_side() {
  const TopoDS_Shape body = boss_with_channelled_web(kPi);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  CHECK(steps_of_seams(body) == 0);
  check_rims(body, "seam on the free side");
}

} // namespace

MITCAD_PORT_TEST("7309", test_rims_with_the_seam_stepping_to_a_corner);
MITCAD_PORT_TEST("7309", test_rims_with_the_seam_on_the_free_side);
