// SPDX-License-Identifier: MIT
// Port patch 7846: roundings that end at a corner where the seam of the face
// beside it ends on an arc of that corner, a little before it or a little past
// it (mitcad#7846).
//
// The body of port patch 7717's test: a boss, here a cone of radius 12 at its
// foot and 8 at its top (20 high), a web 12 high from it to x = 40 (y from -9 to
// 9), joined, then a channel 10 wide and 9 deep cut along the web, open at
// x = 40 and bounded by the boss at its other end; faces and edges merged after
// each boolean, the cutting body's too, so that the channel's end is one face
// with the boss's side. The channel's corner (8.195, 5, 12) lies at 31.38817
// degrees of the boss.
//
// The channel's rim at y = 5 and the upright edge at its end, each alone and the
// two together, rounded with 1.5. With the boss's seam at 30 degrees it ends on
// the channel's arc, 0.23 mm before the corner. That piece of the arc, in which
// the face meets itself, lies wholly under the upright edge's rounding and stayed
// on the face: the body was not valid. With the seam at 31.3882 it ends on the
// web's arc, 6e-6 mm past the corner. The rim's rounding takes the piece between
// the two, and the seam was looked for at the corner only: a third of the body
// was missing.
//
// A round boss of radius 10 has its corner at 30 degrees. Its seam at 25 and at
// 32 are the two cases on a second surface, 0.35 mm past the corner in the second
// one. The solid is the same wherever the seam lies.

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
constexpr double kTop     = 12.0; // the web's top
constexpr double kChannel = 5.0;  // half the channel's width
constexpr double kRadius  = 1.5;

struct Volumes {
  double rim;     // the rim alone rounded
  double upright; // the upright edge at its end alone
  double both;
};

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

void check_rounded(const char* what, const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges,
                   double wanted) {
  const TopoDS_Shape result = port::rounded(body, edges, kRadius);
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

void check_body(bool conical, double degrees, const Volumes& wanted) {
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
  check_rounded("the upright edge", body, upright, wanted.upright);
  check_rounded("the rim", body, rim, wanted.rim);
  check_rounded("the rim, then the upright edge", body, {rim[0], upright[0]}, wanted.both);
  check_rounded("the upright edge, then the rim", body, {upright[0], rim[0]}, wanted.both);
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

void test_rounding_ending_where_a_seam_ends_at_an_angle() {
  const Volumes conical{10278.9503, 10304.1677, 10287.7974};
  for (const double degrees : {30.0, 31.3882}) {
    check_body(true, degrees, conical);
  }
  const Volumes round{10354.4177, 10379.7223, 10363.7007};
  for (const double degrees : {25.0, 32.0}) {
    check_body(false, degrees, round);
  }
}

// The roundings below are each made on a body of their own: before port patch 8253 a build
// that succeeded shared its vertices with the body given and could leave them a wider
// tolerance, which decided where the next one ended (mitcad#7968).
TopoDS_Shape made_alone(bool conical, double degrees, const char* which) {
  const TopoDS_Shape body = boss_with_channelled_web(conical, degrees);
  if (body.IsNull()) {
    return body;
  }
  CHECK(port::valid(body));
  const auto rim = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && std::abs(p.Z() - kTop) < 1e-6 && p.X() > 15.0;
  });
  const auto upright = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Y() - kChannel) < 1e-6 && p.X() < 15.0 && p.Z() > 4.0 && p.Z() < kTop - 1.0;
  });
  CHECK(rim.size() == 1);
  CHECK(upright.size() == 1);
  if (rim.size() != 1 || upright.size() != 1) {
    return TopoDS_Shape();
  }
  std::vector<TopoDS_Edge> edges;
  for (const char* c = which; *c != '\0'; ++c) {
    edges.push_back(*c == 'r' ? rim[0] : upright[0]);
  }
  return port::rounded(body, edges, kRadius);
}

// `which`: r the rim, u the upright edge, in the order given. `x`: how far the seam
// ends past the angle `from` (radians), in mm along the circle of radius `r`.
void check_alone(bool conical, double from, double r, double x, const char* which, double wanted) {
  const double       degrees = (from + x / r) * 180.0 / kPi;
  const TopoDS_Shape result  = made_alone(conical, degrees, which);
  const double       volume  = result.IsNull() ? 0.0 : port::volume_of(result);
  std::printf("%s boss, the seam %.8f mm past %.4f degrees, %s rounded: volume %.6f, wanted %.4f, tolerance %.8f\n",
              conical ? "conical" : "round", x, from * 180.0 / kPi, which, volume, wanted,
              result.IsNull() ? 0.0 : port::max_tolerance(result));
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(std::abs(volume - wanted) <= 1e-3);
}

// The seam ends where the rim's contact does, at y = 6.5 of the web's top circle: the
// limit of 10 tolapp3d, 0.001 mm, within which it is taken to end at the contact's
// point, a case inside and one outside before the contact. As far past it the limit is not
// asked: the contact lies on the edge that ends at the corner. And at 40.5 degrees,
// 0.0073 mm before it. The cone's circle has the radius 9.6 there.
void test_a_seam_ending_beside_the_rims_contact() {
  const double round = std::asin(0.65);
  for (const double x : {-0.0073, -0.00105, -0.00095, 0.00095, 0.00105}) {
    check_alone(false, round, 10.0, x, "r", 10354.4177);
    check_alone(false, round, 10.0, x, "ru", 10363.7008);
    check_alone(false, round, 10.0, x, "ur", 10363.7008);
  }
  const double cone = std::asin(6.5 / 9.6);
  for (const double x : {-0.00105, -0.00095}) {
    check_alone(true, cone, 9.6, x, "r", 10278.9503);
    check_alone(true, cone, 9.6, x, "ru", 10287.7974);
  }
}

// The seam ends where the upright edge's contact does, at asin(3.5 / 11.5) of the
// round boss. Within 10 Precision::Confusion(), 0.000001 mm, the arc run on ends at the
// seam's end. So it does while the rounding's cut, which leaves the arc along it at the
// contact, is within 1e-9 mm of the seam's end, up to 0.000051 here: the arc's piece and
// the cut share no vertex, and up to 0.000016 the web's top was not valid (W-322).
void test_a_seam_ending_beside_the_upright_edges_contact() {
  const double contact = std::asin(3.5 / 11.5);
  for (const double x : {0.0000007, 0.0000013, 0.000005, 0.00001, 0.00004, 0.00006}) {
    check_alone(false, contact, 10.0, x, "u", 10379.7223);
  }
}

} // namespace

MITCAD_PORT_TEST("7846", test_rounding_ending_where_a_seam_ends_at_an_angle);
MITCAD_PORT_TEST("7846", test_a_seam_ending_beside_the_rims_contact);
MITCAD_PORT_TEST("7846", test_a_seam_ending_beside_the_upright_edges_contact);
