// SPDX-License-Identifier: MIT
// Port patch 7537: two chamfers that meet at a round boss (mitcad#7537).
//
// A boss of radius 10, 20 high, and a web 12 high from it to x = 40 (y from -9
// to 9), joined, then a channel 10 wide and 9 deep cut along the web, open at
// x = 40 and bounded by the boss at its other end; the body's faces and edges
// merged after each. The cutting body is itself bounded by a whole cylinder
// whose seam, at the angle 0, lies in the middle of the channel's end, and is
// not merged: its end is two faces with the seam between them. With the boss's
// own seam there too the merge after the cut makes the channel's end one face
// with the boss's side. With the boss's seam elsewhere one half of it stays a
// face of its own, and the smooth edge between the two ends at the channel's
// corner (8.66, 5, 12).
//
// The channel's rim at y = 5 and the upright edge at its end, which meet at
// that corner, chamfered together. Each chamfer ends there in a straight
// section, the two share an end on the channel's wall, and the corner is the
// plane through them up to the boss. So the volumes below are exact: the
// layers between those planes and the cylinder, integrated apart from OCCT.
// The solid is the same wherever the seams lie. Without the patch the chamfer
// gave a body that is not valid where the smooth edge is there, one 2.1 mm3
// too large where the channel's end is not merged with the boss's side, one
// 0.10 mm3 too small without that edge, and was refused on a conical boss
// without it.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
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

// `merge`: the faces and edges merged after the last cut too.
TopoDS_Shape boss_with_channelled_web(bool conical, double degrees, bool merge) {
  const TopoDS_Shape web = BRepPrimAPI_MakeBox(gp_Pnt(0, -9, 0), gp_Pnt(kEnd, 9, kTop)).Shape();
  BRepAlgoAPI_Fuse   join(web, boss(conical, degrees));
  const TopoDS_Shape whole = done(join, true);
  const TopoDS_Shape box =
    BRepPrimAPI_MakeBox(gp_Pnt(5, -kChannel, kFloor), gp_Pnt(kEnd + 10, kChannel, kTop)).Shape();
  // (Not merged: that would take the seam out of the channel's end, and the
  // smooth edge with it.)
  BRepAlgoAPI_Cut    end(box, boss(conical, 0.0));
  const TopoDS_Shape channel = done(end, false);
  if (whole.IsNull() || channel.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(whole, channel);
  return done(cut, merge);
}

// The rim at y = 5 chamfered with `rim` and the upright edge at its end with
// `upright`; null where that is refused.
TopoDS_Shape chamfered_corner(const TopoDS_Shape& body, double rim, double upright) {
  const auto high = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && std::abs(p.Z() - kTop) < 1e-6 && p.X() > 15.0;
  });
  const auto foot = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && p.X() < 15.0 && p.Z() > kFloor + 1.0 && p.Z() < kTop - 1.0;
  });
  CHECK(high.size() == 1 && foot.size() == 1);
  if (high.size() != 1 || foot.size() != 1) {
    return TopoDS_Shape();
  }
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.Add(rim, high[0]);
  chamfer.Add(upright, foot[0]);
  return port::built(chamfer, "chamfer");
}

// The volume of that body, 0 when it is not one valid solid.
double corner_volume(const char* what, const TopoDS_Shape& body, double rim, double upright) {
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return 0.0;
  }
  const double       before = port::volume_of(body);
  const TopoDS_Shape result = chamfered_corner(body, rim, upright);
  CHECK(port::valid(result));
  if (!port::valid(result)) {
    return 0.0;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  const double volume = port::volume_of(result);
  std::printf("%s, %g and %g: %d faces, chamfered %d faces, volume %.6f\n", what, rim, upright,
              port::count_of(body, TopAbs_FACE), port::count_of(result, TopAbs_FACE), volume);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
  return volume;
}

void test_two_chamfers_at_a_round_boss() {
  const double wanted = 10341.85894;
  const auto   one    = boss_with_channelled_web(false, 0.0, true);
  CHECK(port::count_of(one, TopAbs_FACE) == 11);
  CHECK(std::abs(corner_volume("seam at 0", one, 1.5, 1.5) - wanted) <= 1e-3);
  // A narrow rim beside a wide upright: 0.5 mm3 off with the seam at 0 before.
  CHECK(std::abs(corner_volume("seam at 0", one, 0.5, 3.0) - 10400.04597) <= 1e-3);
  for (const double degrees : {90.0, 180.0}) {
    const auto split = boss_with_channelled_web(false, degrees, true);
    // (Half of the channel's end is a face of its own: the case.)
    CHECK(port::count_of(split, TopAbs_FACE) == 12);
    CHECK(std::abs(corner_volume(degrees < 100.0 ? "seam at 90" : "seam at 180", split, 1.5, 1.5) - wanted) <= 1e-3);
  }
  // The channel's end not merged with the boss's side at all: the two sides of
  // the smooth edge have a surface each, of one cylinder.
  const auto apart = boss_with_channelled_web(false, 90.0, false);
  CHECK(std::abs(corner_volume("not merged", apart, 1.5, 1.5) - wanted) <= 1e-3);
}

void test_two_chamfers_at_a_conical_boss() {
  const auto one   = boss_with_channelled_web(true, 0.0, true);
  const auto split = boss_with_channelled_web(true, 90.0, true);
  // (Half of the channel's end is a face of its own on the second.)
  CHECK(port::count_of(one, TopAbs_FACE) == 11);
  CHECK(port::count_of(split, TopAbs_FACE) == 12);
  // (Then with the upright's end farther from the vertex than the rim's.)
  for (const double upright : {1.5, 2.0}) {
    const double rim    = 3.0 - upright;
    const double wanted = corner_volume("cone, seam at 0", one, rim, upright);
    CHECK(wanted > 0.0);
    CHECK(std::abs(corner_volume("cone, seam at 90", split, rim, upright) - wanted) <= 1e-3);
  }
  // The rim's section runs through the boss: no such corner by this patch
  // alone, port patch 7666 makes it, and never a body that is not valid.
  const TopoDS_Shape wide = chamfered_corner(one, 3.0, 0.5);
  CHECK(wide.IsNull() || port::valid(wide));
}

} // namespace

MITCAD_PORT_TEST("7537", test_two_chamfers_at_a_round_boss);
MITCAD_PORT_TEST("7537", test_two_chamfers_at_a_conical_boss);
