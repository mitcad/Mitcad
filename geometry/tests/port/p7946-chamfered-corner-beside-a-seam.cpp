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

// `merge_end`: the channel's end is one face with the boss's side.
TopoDS_Shape boss_with_channelled_web(bool conical, double degrees, bool merge_end = true) {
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
  if (!merge_end) {
    return cut.IsDone() && !cut.HasErrors() ? cut.Shape() : TopoDS_Shape();
  }
  return merged(cut);
}

std::vector<TopoDS_Edge> rim_of(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && std::abs(p.Z() - kTop) < 1e-6 && p.X() > 15.0;
  });
}

std::vector<TopoDS_Edge> upright_of(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && p.X() < 15.0 && p.Z() > 4.0 && p.Z() < kTop - 1.0;
  });
}

void check_solid(const char* what, const TopoDS_Shape& result, double wanted) {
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

void check_chamfered(const char* what, const TopoDS_Shape& body,
                     const std::vector<TopoDS_Edge>& edges, double wanted) {
  check_solid(what, port::chamfered(body, edges, kDistance), wanted);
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
  const auto   rim    = rim_of(body);
  const auto   upright = upright_of(body);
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

// The channel's end left a face of its own beside the boss's side, as the cut
// makes it (mitcad#7969). Four edges meet at the corner, and the arc between the two
// faces is run on past it to the end of the rim's contact, 10.54 degrees further
// on the round boss. The arc's curve is a circle trimmed to the edge, on which that
// point has no projection: the rim alone was refused. With the seam at -30, at
// the channel's other corner, it was right before. `rounding` and `both`, the rim with
// the upright edge in either order: only where they are given.
void check_rim_beside_an_end_of_its_own(bool conical, double degrees, double chamfer, double rounding,
                                        double both = 0.0) {
  std::printf("%s boss, the channel's end a face of its own, the seam at %.4f degrees\n",
              conical ? "conical" : "round", degrees);
  const TopoDS_Shape body = boss_with_channelled_web(conical, degrees, false);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  // The smooth edge between the channel's end and the boss's side.
  const auto smooth = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y()) < 1e-6 && std::abs(p.Z() - kTop) < 1e-6 && p.X() > 0.0 && p.X() < 15.0;
  });
  CHECK(smooth.size() == 1);
  const double before = port::volume_of(body);
  const auto   rim    = rim_of(body);
  CHECK(rim.size() == 1);
  if (rim.size() != 1) {
    return;
  }
  check_solid("the rim chamfered", port::chamfered(body, rim, kDistance), chamfer);
  if (rounding > 0.0) {
    check_solid("the rim rounded", port::rounded(body, rim, kDistance), rounding);
  }
  if (both > 0.0) {
    const auto upright = upright_of(body);
    CHECK(upright.size() == 1);
    if (upright.size() == 1) {
      check_chamfered("the rim, then the upright edge", body, {rim[0], upright[0]}, both);
      check_chamfered("the upright edge, then the rim", body, {upright[0], rim[0]}, both);
    }
  }
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

void test_a_rim_alone_beside_an_end_of_its_own() {
  for (const double degrees : {-30.0, 45.0, 60.0, 180.0}) {
    check_rim_beside_an_end_of_its_own(false, degrees, 10334.0344, 0.0);
  }
  check_rim_beside_an_end_of_its_own(false, 90.0, 10334.0344, 10354.4177);
  check_rim_beside_an_end_of_its_own(true, 90.0, 10258.3497, 0.0);
}

// The channel's end left a face of its own beside the boss's side, and the boss's seam
// ends where the rim's chamfer does (mitcad#7969): at the corner, 30 degrees, a fifth
// edge there, or between the corner and the end of the contact at 40.5416 degrees (the
// cone's at 42.61), where it cuts the web's arc in two. The rim alone was refused at
// the corner and not valid past it, and both edges at the corner were 2.8 mm3 too large
// or not valid.
void test_a_seam_ending_beside_an_end_of_its_own() {
  check_rim_beside_an_end_of_its_own(false, 30.0, 10334.0344, 10354.4177, 10341.8589);
  check_rim_beside_an_end_of_its_own(false, 32.0, 10334.0344, 10354.4177);
  check_rim_beside_an_end_of_its_own(false, 40.5416, 10334.0344, 0.0);
  check_rim_beside_an_end_of_its_own(true, 35.0, 10258.3497, 0.0);
}

// The seam ends beside the end of the chamfer's contact, at y = 6.5 of the web's top
// circle: the limit of 10 tolapp3d, 0.001 mm, within which the chamfer is taken to
// end at the seam's end, a case inside and one outside on each side of the contact
// (mitcad#7984). Each chamfer on a body of its own. `past`: in mm along the circle of
// radius `radius`.
void check_beside_the_contact(bool conical, double radius, double past, double alone, double both) {
  const double degrees = (std::asin(6.5 / radius) + past / radius) * 180.0 / kPi;
  std::printf("%s boss, its seam %.5f mm past the chamfer's end\n", conical ? "conical" : "round", past);
  for (const int which : {0, 1, 2}) {
    const TopoDS_Shape body = boss_with_channelled_web(conical, degrees);
    CHECK(!body.IsNull());
    if (body.IsNull()) {
      return;
    }
    const auto rim     = rim_of(body);
    const auto upright = upright_of(body);
    CHECK(rim.size() == 1);
    CHECK(upright.size() == 1);
    if (rim.size() != 1 || upright.size() != 1) {
      return;
    }
    if (which == 0) {
      check_chamfered("the rim", body, rim, alone);
    } else if (which == 1) {
      check_chamfered("the rim, then the upright edge", body, {rim[0], upright[0]}, both);
    } else {
      check_chamfered("the upright edge, then the rim", body, {upright[0], rim[0]}, both);
    }
  }
}

void test_a_seam_ending_beside_the_chamfers_end() {
  for (const double past : {-0.00105, -0.00095, 0.00095, 0.00105}) {
    check_beside_the_contact(false, 10.0, past, 10334.0344, 10341.8589);
  }
  for (const double past : {-0.00105, -0.00095}) {
    check_beside_the_contact(true, 9.6, past, 10258.3497, 10266.3877);
  }
}

} // namespace

MITCAD_PORT_TEST("7946", test_a_seam_ending_beside_the_chamfers_end);
MITCAD_PORT_TEST("7946", test_two_chamfers_beside_a_seams_end);
MITCAD_PORT_TEST("7946", test_a_chamfer_ending_just_past_a_seams_end);
MITCAD_PORT_TEST("7946", test_a_rim_alone_beside_an_end_of_its_own);
MITCAD_PORT_TEST("7946", test_a_seam_ending_beside_an_end_of_its_own);
