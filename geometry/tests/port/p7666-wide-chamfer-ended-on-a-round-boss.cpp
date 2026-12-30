// SPDX-License-Identifier: MIT
// Port patch 7666: a wide chamfer beside a narrow one whose section runs
// through a round boss (mitcad#7666).
//
// The bodies of port patch 7537's test: a boss of radius 10, 20 high, about
// the z axis, a web 12 high from it to x = 40 (y from -9 to 9), joined, then a
// channel 10 wide and 9 deep cut along the web, open at x = 40 and bounded by
// the boss at its other end; the body's faces and edges merged after each. The
// cutting body is not merged: its own seam, at the angle 0, lies in the middle
// of the channel's end. With the boss's seam there too the channel's end is one
// face with the boss's side (11 faces). With the boss's seam elsewhere half of
// that end stays a face of its own (12), and the smooth edge between the two
// ends at the channel's corner.
//
// The channel's rim at y = 5 and the upright edge at its end chamfered
// together. The rim's chamfer ends in a straight section from the channel's
// wall to the arc between the web's top and the boss. With 3 on the rim and
// 0.5 on the upright edge that section runs through the boss on its last 1.6
// of 3 in y, 0.067 deep. From there to the arc the rim's chamfer ends on the
// boss itself, and the corner's plane, through the two chamfers' sections, is
// only beside that. The section touches the boss at a rim's chamfer of 2.1:
// 2 is just short of it, 2.2 just past it. The volumes on the round boss are
// exact: the layers between those planes and the cylinder, integrated apart
// from OCCT. Without the patch the corner was an approximate patch (0.0037 mm3
// off) with the seam at 0, and refused on every other body.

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

constexpr double kPi = 3.14159265358979323846;

TopoDS_Shape done(BRepAlgoAPI_BooleanOperation& operation, bool merge) {
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  if (merge) {
    operation.SimplifyResult(true, true);
  }
  return operation.Shape();
}

// The boss, its seam at `degrees`: a cylinder of radius 10, or a cone of
// radius 12 at its foot and 8 at its top.
TopoDS_Shape boss(bool conical, double degrees) {
  const double turn = degrees * kPi / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(turn), std::sin(turn), 0));
  if (conical) {
    return BRepPrimAPI_MakeCone(axes, 12.0, 8.0, 20.0).Shape();
  }
  return BRepPrimAPI_MakeCylinder(axes, 10.0, 20.0).Shape();
}

// `merge`: the faces and edges merged after the last cut too.
TopoDS_Shape boss_with_channelled_web(bool conical, double degrees, bool merge) {
  BRepAlgoAPI_Fuse   join(BRepPrimAPI_MakeBox(gp_Pnt(0, -9, 0), gp_Pnt(40, 9, 12)).Shape(), boss(conical, degrees));
  const TopoDS_Shape whole = done(join, true);
  BRepAlgoAPI_Cut    end(BRepPrimAPI_MakeBox(gp_Pnt(5, -5, 3), gp_Pnt(50, 5, 12)).Shape(), boss(conical, 0.0));
  // (Not merged: that would take the seam out of the channel's end, and the
  // smooth edge with it.)
  const TopoDS_Shape channel = done(end, false);
  if (whole.IsNull() || channel.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(whole, channel);
  return done(cut, merge);
}

// The volume of the body, which has `faces` faces, with the rim at y = 5
// chamfered with `rim` and the upright edge at its end with 0.5; 0 when that is
// not one valid solid.
double chamfered_volume(const char* what, const TopoDS_Shape& body, int faces, double rim) {
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == faces);
  if (body.IsNull()) {
    return 0.0;
  }
  const auto high = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - 5.0) < 1e-6 && std::abs(p.Z() - 12.0) < 1e-6 && p.X() > 15.0;
  });
  const auto foot = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - 5.0) < 1e-6 && p.X() < 15.0 && p.Z() > 4.0 && p.Z() < 11.0;
  });
  CHECK(high.size() == 1 && foot.size() == 1);
  if (high.size() != 1 || foot.size() != 1) {
    return 0.0;
  }
  const double              before = port::volume_of(body);
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.Add(rim, high[0]);
  chamfer.Add(0.5, foot[0]);
  const TopoDS_Shape result = port::built(chamfer, "chamfer");
  CHECK(port::valid(result));
  if (!port::valid(result)) {
    return 0.0;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  const double volume = port::volume_of(result);
  std::printf("%s, %g and 0.5: %d faces, chamfered %d faces, volume %.6f\n", what, rim,
              port::count_of(body, TopAbs_FACE), port::count_of(result, TopAbs_FACE), volume);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
  return volume;
}

void test_wide_chamfer_ended_on_a_round_boss() {
  const double wanted = 10226.111394;
  const auto   one    = boss_with_channelled_web(false, 0.0, true);
  CHECK(std::abs(chamfered_volume("seam at 0", one, 11, 3.0) - wanted) <= 1e-3);
  // Half of the channel's end a face of its own, on the boss's own surface.
  const auto quarter = boss_with_channelled_web(false, 90.0, true);
  CHECK(std::abs(chamfered_volume("seam at 90", quarter, 12, 3.0) - wanted) <= 1e-3);
  const auto half = boss_with_channelled_web(false, 180.0, true);
  CHECK(std::abs(chamfered_volume("seam at 180", half, 12, 3.0) - wanted) <= 1e-3);
  // The whole end apart from the boss's side, in two faces.
  const auto apart = boss_with_channelled_web(false, 90.0, false);
  CHECK(std::abs(chamfered_volume("not merged", apart, 13, 3.0) - wanted) <= 1e-3);
  // Just short of the width where the section touches the boss, and just past.
  CHECK(std::abs(chamfered_volume("seam at 0", one, 11, 2.0) - 10306.896574) <= 1e-3);
  CHECK(std::abs(chamfered_volume("seam at 0", one, 11, 2.2) - 10293.403202) <= 1e-3);
}

void test_wide_chamfer_ended_on_a_conical_boss() {
  const auto   one    = boss_with_channelled_web(true, 0.0, true);
  const double wanted = chamfered_volume("cone, seam at 0", one, 11, 3.0);
  // (Integrated apart from OCCT to a few thousandths.)
  CHECK(std::abs(wanted - 10149.674) <= 1e-2);
  const auto   split  = boss_with_channelled_web(true, 90.0, true);
  const double turned = chamfered_volume("cone, seam at 90", split, 12, 3.0);
  CHECK(std::abs(turned - wanted) <= 1e-3);
}

} // namespace

MITCAD_PORT_TEST("7666", test_wide_chamfer_ended_on_a_round_boss);
MITCAD_PORT_TEST("7666", test_wide_chamfer_ended_on_a_conical_boss);
