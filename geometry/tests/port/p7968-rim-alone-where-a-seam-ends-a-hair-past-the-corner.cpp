// SPDX-License-Identifier: MIT
// Port patch 7968: a rim rounded or chamfered alone up to a boss whose seam ends a
// hair past the corner (mitcad#7968).
//
// The body of port patch 7846's test with a round boss, 20 high: a web 12 high from
// it (y from -9 to 9), joined, then a channel 10 wide and 9 deep cut along the web,
// open at its far end and bounded by the boss at the other; faces and edges merged
// after each boolean, the cutting body's too. The channel's corner lies on the boss
// at y = 5: at 30 degrees with a radius of 10.
//
// The channel's rim at y = 5, rounded and chamfered with 1.5. The boss's seam ends on
// the web's top circle just past the corner, so its line runs down beside the upright
// edge, on which the rim's cut ends: the cut crosses that line close to its own end.
// Chamfered, a crossing within 1e-4 of the cut's parameter was not taken, an angle on
// this face: 0.001 mm with a radius of 10 and four times that with 40. Rounded, the
// cut comes down along the line, and no crossing was found up to 0.00002 mm. A third
// of the body was missing.
//
// The solid is the same wherever the seam lies: the volume wanted is that of the body
// whose seam is at 90 degrees. Each blend is made on a body of its own: a build that
// succeeds can leave the vertices of the body given a wider tolerance.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi      = 3.14159265358979323846;
constexpr double kTop     = 12.0; // the web's top
constexpr double kChannel = 5.0;  // half the channel's width
constexpr double kSize    = 1.5;

TopoDS_Shape merged(BRepAlgoAPI_BooleanOperation& operation) {
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  operation.SimplifyResult(true, true);
  return operation.Shape();
}

TopoDS_Shape boss(double radius, double angle) {
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(angle), std::sin(angle), 0));
  return BRepPrimAPI_MakeCylinder(axes, radius, 20.0).Shape();
}

// `angle`: where the boss's seam lies, in radians.
TopoDS_Shape boss_with_channelled_web(double radius, double angle) {
  const TopoDS_Shape box =
    BRepPrimAPI_MakeBox(gp_Pnt(5, -kChannel, 3), gp_Pnt(radius + 40, kChannel, kTop)).Shape();
  BRepAlgoAPI_Cut    end(box, boss(radius, 0.0));
  const TopoDS_Shape channel = merged(end);
  const TopoDS_Shape web     = BRepPrimAPI_MakeBox(gp_Pnt(0, -9, 0), gp_Pnt(radius + 30, 9, kTop)).Shape();
  BRepAlgoAPI_Fuse   join(web, boss(radius, angle));
  const TopoDS_Shape whole = merged(join);
  if (channel.IsNull() || whole.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(whole, channel);
  return merged(cut);
}

// The rim, with the upright edge at its end where `with_upright`, on a new body.
TopoDS_Shape blended(double radius, double angle, bool chamfer, bool with_upright) {
  const TopoDS_Shape body = boss_with_channelled_web(radius, angle);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return body;
  }
  CHECK(port::valid(body));
  auto edges = port::edges_where(body, [&](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && std::abs(p.Z() - kTop) < 1e-6 && p.X() > radius + 5.0;
  });
  const auto upright = port::edges_where(body, [&](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && p.X() < radius + 5.0 && p.Z() > 4.0 && p.Z() < kTop - 1.0;
  });
  CHECK(edges.size() == 1);
  CHECK(upright.size() == 1);
  if (edges.size() != 1 || upright.size() != 1) {
    return TopoDS_Shape();
  }
  if (with_upright) {
    edges.push_back(upright[0]);
  }
  return chamfer ? port::chamfered(body, edges, kSize) : port::rounded(body, edges, kSize);
}

// `past`: how far the seam ends past the corner, in mm along the boss's circle.
void check_past_the_corner(double radius, const std::vector<double>& past, bool chamfer, bool with_upright) {
  const TopoDS_Shape far_off = blended(radius, 0.5 * kPi, chamfer, with_upright);
  CHECK(port::valid(far_off));
  if (far_off.IsNull()) {
    return;
  }
  const double wanted = port::volume_of(far_off);
  for (const double x : past) {
    const TopoDS_Shape result = blended(radius, std::asin(kChannel / radius) + x / radius, chamfer, with_upright);
    const double       volume = result.IsNull() ? 0.0 : port::volume_of(result);
    std::printf("radius %.0f, the seam %.7f mm past the corner, %s %s: volume %.6f, wanted %.6f, tolerance %.7f\n",
                radius, x, with_upright ? "both edges" : "the rim", chamfer ? "chamfered" : "rounded", volume,
                wanted, result.IsNull() ? 0.0 : port::max_tolerance(result));
    CHECK(!result.IsNull());
    if (result.IsNull()) {
      continue;
    }
    CHECK(port::valid(result));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(std::abs(volume - wanted) <= 1e-3);
  }
}

// The limit: a piece of the cut shorter than 10 Precision::Confusion(), 0.000001 mm,
// is not split off, and the seam ends at the cut's end. The chamfer's piece is 1.32
// times as long as the seam is past the corner: 0.0000005 and 0.0000007 are inside,
// 0.0000012 not. Inside, the point at the cut's end has to take in the end of the seam's
// line and the crossing: with too narrow a tolerance the chamfer was not valid (W-322).
// Up to 0.0009 every one of these was wrong, at 0.0012 and more none.
void test_a_rim_alone_with_the_seam_a_hair_past_the_corner() {
  for (const bool chamfer : {false, true}) {
    check_past_the_corner(10.0, {0.0000005, 0.0000007, 0.0000012, 0.000006, 0.00002, 0.0001, 0.0009, 0.0012}, chamfer, false);
  }
}

// A wider boss, where the old limit was wider too, and the corner's other caller.
void test_a_wider_boss_and_both_edges() {
  for (const bool chamfer : {false, true}) {
    check_past_the_corner(40.0, {0.00002, 0.002}, chamfer, false);
    check_past_the_corner(10.0, {0.00002}, chamfer, true);
  }
}

} // namespace

MITCAD_PORT_TEST("7968", test_a_rim_alone_with_the_seam_a_hair_past_the_corner);
MITCAD_PORT_TEST("7968", test_a_wider_boss_and_both_edges);
