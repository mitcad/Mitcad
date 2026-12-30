// SPDX-License-Identifier: MIT
// Port patch 7946: two chamfers that meet at a boss whose seam ends beside the
// corner (mitcad#7946).
//
// The body of port patch 7846's test: a boss, round (radius 10) or a cone
// (radius 12 at its foot, 8 at its top), 20 high, a web 12 high from it to
// x = 40 (y from -9 to 9), joined, then a channel 10 wide and 9 deep cut along
// the web, open at x = 40 and bounded by the boss at its other end; faces and
// edges merged after each boolean, the cutting body's too, so that the channel's
// end is one face with the boss's side. The channel's corner lies at 30 degrees
// of the round boss and at 31.38817 of the cone.
//
// The channel's rim at y = 5 and the upright edge at its end, chamfered together
// with 1.5. With the boss's seam before the corner (round 25, cone 30) the
// channel's end runs on past a full turn and meets itself in the piece of the
// web's top circle between the two: a fourth edge at the corner, which drew the
// corner's surface to the vertex, 1.6 and 1.9 mm3 too large. With the seam past
// the corner (round 32, cone 31.3882) the rim's chamfer ends on the second edge
// of the web's arc and the first one was cut by a parameter of it: a body that
// is not valid, or none.
//
// The rim alone, with the seam at 40.5 degrees of the round boss, 0.007 mm
// before the end of the chamfer's contact there. On the body as it was built the
// chamfer is right without the patch too. A rounding of the same rim, tried
// before on the same body, widens the tolerance of the vertex at the seam's end
// from 1e-7 to 0.013 mm: the contact then ends at that vertex, and the chamfer
// ended in an exception. Both edges together were refused there.
//
// The solid is the same wherever the seam lies: the volumes wanted are those of
// the body whose seam is at 90 degrees, far from the corner.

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

constexpr double kPi       = 3.14159265358979323846;
constexpr double kTop      = 12.0; // the web's top
constexpr double kChannel  = 5.0;  // half the channel's width
constexpr double kDistance = 1.5;

TopoDS_Shape merged(BRepAlgoAPI_BooleanOperation& operation) {
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  operation.SimplifyResult(true, true);
  return operation.Shape();
}

TopoDS_Shape boss(bool conical, double degrees) {
  const double turn = degrees * kPi / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(turn), std::sin(turn), 0));
  if (conical) {
    return BRepPrimAPI_MakeCone(axes, 12.0, 8.0, 20.0).Shape();
  }
  return BRepPrimAPI_MakeCylinder(axes, 10.0, 20.0).Shape();
}

TopoDS_Shape boss_with_channelled_web(bool conical, double degrees) {
  const TopoDS_Shape box =
    BRepPrimAPI_MakeBox(gp_Pnt(5, -kChannel, 3), gp_Pnt(50, kChannel, kTop)).Shape();
  BRepAlgoAPI_Cut    end(box, boss(conical, 0.0));
  const TopoDS_Shape channel = merged(end);
  const TopoDS_Shape web     = BRepPrimAPI_MakeBox(gp_Pnt(0, -9, 0), gp_Pnt(40, 9, kTop)).Shape();
  BRepAlgoAPI_Fuse   join(web, boss(conical, degrees));
  const TopoDS_Shape whole = merged(join);
  if (channel.IsNull() || whole.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(whole, channel);
  return merged(cut);
}

void check_chamfered(const char* what, const TopoDS_Shape& body,
                     const std::vector<TopoDS_Edge>& edges, double wanted) {
  const TopoDS_Shape result = port::chamfered(body, edges, kDistance);
  const double       volume = result.IsNull() ? 0.0 : port::volume_of(result);
  std::printf("%s: volume %.6f, wanted %.4f\n", what, volume, wanted);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(std::abs(volume - wanted) <= 1e-3);
}

// `rounded_before`: the rim is rounded once before, on the same body.
void check_body(bool conical, double degrees, bool rounded_before, double both, double alone) {
  std::printf("%s boss, its seam at %.4f degrees\n", conical ? "conical" : "round", degrees);
  const TopoDS_Shape body = boss_with_channelled_web(conical, degrees);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == 11);
  const double before = port::volume_of(body);
  const auto   rim    = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && std::abs(p.Z() - kTop) < 1e-6 && p.X() > 15.0;
  });
  const auto   upright = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && p.X() < 15.0 && p.Z() > 4.0 && p.Z() < kTop - 1.0;
  });
  CHECK(rim.size() == 1);
  CHECK(upright.size() == 1);
  if (rim.size() != 1 || upright.size() != 1) {
    return;
  }
  if (rounded_before) {
    CHECK(!port::rounded(body, rim, kDistance).IsNull());
  }
  if (alone > 0.0) {
    check_chamfered("the rim", body, rim, alone);
  }
  check_chamfered("the rim, then the upright edge", body, {rim[0], upright[0]}, both);
  check_chamfered("the upright edge, then the rim", body, {upright[0], rim[0]}, both);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

void test_two_chamfers_beside_a_seams_end() {
  for (const double degrees : {25.0, 32.0}) {
    check_body(false, degrees, false, 10341.8589, 0.0);
  }
  for (const double degrees : {30.0, 31.3882}) {
    check_body(true, degrees, false, 10266.3877, 0.0);
  }
}

void test_a_chamfer_ending_just_past_a_seams_end() {
  for (const bool rounded_before : {false, true}) {
    check_body(false, 40.5, rounded_before, 10341.8589, 10334.0344);
  }
}

} // namespace

MITCAD_PORT_TEST("7946", test_two_chamfers_beside_a_seams_end);
MITCAD_PORT_TEST("7946", test_a_chamfer_ending_just_past_a_seams_end);
