// SPDX-License-Identifier: MIT
// Port patch 7470: two roundings that meet where a smooth edge between two
// faces of one surface ends (mitcad#7470).
//
// A boss of radius 10, 20 high, and a web 12 high from it to x = 40 (y from -9
// to 9), joined, then a channel 10 wide and 9 deep cut along the web, open at
// x = 40 and bounded by the boss at its other end; the body's faces and edges
// merged after each. The cutting body is itself bounded by a whole cylinder
// whose seam, at the angle 0, lies in the middle of the channel's end, and is
// not merged: its end is two faces with the seam between them. With the boss's
// own seam there too the channel's end is one face with the boss's side. With
// the boss's seam elsewhere one half of it stays a face of its own, and the
// smooth edge between the two ends at the channel's corner (8.66, 5, 12).
//
// With the cutting body merged as well the seam is gone from its end, and with
// the boss's seam at 90 the channel's end is one face with the boss's side: no
// smooth edge at the corner, the same solid.
//
// The channel's rim at y = 5 and the upright edge at its end, which meet at
// that corner, rounded together with 1.5. Without the patch the body is not
// valid where the smooth edge is there. The solid is the same wherever the
// seams lie, so the result is measured by the one without that edge.
//
// On a conical boss the corner's edge on the boss's side rose 3 mm over the
// web's top without the patch, wherever the seam: it must end at the top.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi      = 3.14159265358979323846;
constexpr double kHeight  = 20.0; // the boss's height
constexpr double kEnd     = 40.0; // the web's end, along x
constexpr double kTop     = 12.0; // its top
constexpr double kFloor   = 3.0;  // the channel's floor
constexpr double kChannel = 5.0;  // half the channel's width
constexpr double kRadius  = 1.5;

TopoDS_Shape done(BRepAlgoAPI_BooleanOperation& operation, bool merge) {
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  if (merge) {
    operation.SimplifyResult(true, true);
  }
  return operation.Shape();
}

// The boss about the z axis, its seam at `degrees`: a cylinder of radius 10,
// or a cone of radius 12 at its foot and 8 at its top.
TopoDS_Shape boss(bool conical, double degrees) {
  const double turn = degrees * kPi / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(turn), std::sin(turn), 0));
  if (conical) {
    return BRepPrimAPI_MakeCone(axes, 12.0, 8.0, kHeight).Shape();
  }
  return BRepPrimAPI_MakeCylinder(axes, 10.0, kHeight).Shape();
}

// What is merged besides the boss joined with the web.
enum class Merged { kBody, kBodyAndCutter, kNothingElse };

TopoDS_Shape boss_with_channelled_web(bool conical, double degrees, Merged merged = Merged::kBody) {
  const TopoDS_Shape web = BRepPrimAPI_MakeBox(gp_Pnt(0, -9, 0), gp_Pnt(kEnd, 9, kTop)).Shape();
  BRepAlgoAPI_Fuse   join(web, boss(conical, degrees));
  const TopoDS_Shape whole = done(join, true);
  const TopoDS_Shape box =
    BRepPrimAPI_MakeBox(gp_Pnt(5, -kChannel, kFloor), gp_Pnt(kEnd + 10, kChannel, kTop)).Shape();
  BRepAlgoAPI_Cut    end(box, boss(conical, 0.0));
  const TopoDS_Shape channel = done(end, merged == Merged::kBodyAndCutter);
  if (whole.IsNull() || channel.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(whole, channel);
  return done(cut, merged != Merged::kNothingElse);
}

// The volume with the rim at y = 5 and the upright edge at its end rounded, 0
// when that is not one valid solid.
double rounded_corner(const char* what, const TopoDS_Shape& body) {
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return 0.0;
  }
  const double                   before = port::volume_of(body);
  const std::vector<TopoDS_Edge> edges  = port::edges_where(body, [](const gp_Pnt& p) {
    if (std::abs(p.Y() - kChannel) > 1e-6) {
      return false;
    }
    const bool rim     = std::abs(p.Z() - kTop) < 1e-6 && p.X() > 15.0;
    const bool upright = p.X() < 15.0 && p.Z() > kFloor + 1.0 && p.Z() < kTop - 1.0;
    return rim || upright;
  });
  CHECK(edges.size() == 2);
  const TopoDS_Shape result = port::rounded(body, edges, kRadius);
  CHECK(port::valid(result));
  if (!port::valid(result)) {
    return 0.0;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // (An edge that ends at the web's top or under it stays under it.)
  for (const TopoDS_Edge& edge : port::edges_where(result, [](const gp_Pnt&) { return true; })) {
    double                        first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    if (std::max(curve->Value(first).Z(), curve->Value(last).Z()) > kTop + 1e-6) {
      continue;
    }
    double highest = 0.0;
    for (int i = 0; i <= 40; ++i) {
      highest = std::max(highest, curve->Value(first + (last - first) * i / 40.0).Z());
    }
    CHECK(highest <= kTop + 1e-6);
  }
  const double volume = port::volume_of(result);
  std::printf("%s: %d faces, rounded %d faces, volume %.6f\n", what, port::count_of(body, TopAbs_FACE),
              port::count_of(result, TopAbs_FACE), volume);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
  return volume;
}

void test_two_roundings_at_a_smooth_edges_end() {
  const double wanted = 10363.7007;
  const auto   one    = boss_with_channelled_web(false, 0.0);
  CHECK(port::count_of(one, TopAbs_FACE) == 11);
  CHECK(std::abs(rounded_corner("seam at 0", one) - wanted) <= 1e-3);
  for (const double degrees : {90.0, 180.0}) {
    const auto split = boss_with_channelled_web(false, degrees);
    // (Half of the channel's end is a face of its own: the case.)
    CHECK(port::count_of(split, TopAbs_FACE) == 12);
    CHECK(std::abs(rounded_corner(degrees < 100.0 ? "seam at 90" : "seam at 180", split) - wanted) <= 1e-3);
  }
  // The channel's end not merged with the boss's side at all: the two sides of
  // the smooth edge have a surface each, of one cylinder.
  const auto apart = boss_with_channelled_web(false, 90.0, Merged::kNothingElse);
  CHECK(std::abs(rounded_corner("not merged", apart) - wanted) <= 1e-3);
}

// The channel's end one face with the boss's side, the boss's seam elsewhere.
void test_two_roundings_at_a_channels_end_of_one_face() {
  const auto round = boss_with_channelled_web(false, 90.0, Merged::kBodyAndCutter);
  CHECK(port::count_of(round, TopAbs_FACE) == 11);
  CHECK(std::abs(rounded_corner("cutter merged", round) - 10363.7007) <= 1e-3);
  const auto cone = boss_with_channelled_web(true, 90.0, Merged::kBodyAndCutter);
  CHECK(port::count_of(cone, TopAbs_FACE) == 11);
  CHECK(std::abs(rounded_corner("cone, cutter merged", cone) - 10287.7974) <= 1e-3);
}

void test_two_roundings_at_a_smooth_edges_end_on_a_cone() {
  const double wanted = rounded_corner("cone, seam at 0", boss_with_channelled_web(true, 0.0));
  CHECK(wanted > 0.0);
  const double split = rounded_corner("cone, seam at 90", boss_with_channelled_web(true, 90.0));
  CHECK(std::abs(split - wanted) <= 1e-3);
}

} // namespace

MITCAD_PORT_TEST("7470", test_two_roundings_at_a_smooth_edges_end);
MITCAD_PORT_TEST("7470", test_two_roundings_at_a_smooth_edges_end_on_a_cone);
MITCAD_PORT_TEST("7470", test_two_roundings_at_a_channels_end_of_one_face);
