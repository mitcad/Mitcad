// SPDX-License-Identifier: MIT
// Port patch 8255 (W-255): a rounding across a slight concave crease of its faces.
// Below 0.573 degrees the ball did not turn about the crease, and edges with a
// tolerance of up to a hundredth of the radius covered the gap; with both sides of
// the valley sloping the rounding was not built.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_Map.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kDegree = kPi / 180.0;
constexpr double kRound  = 8.0;  // the radius of the slot's or tongue's end
constexpr double kOuter  = 44.0;
constexpr double kLong   = 30.0; // how far its sides go on from the round end

enum class Kind { Slot, Tongue, Mouth, Foot, Pit };

// A slot with a round end, a tongue of the same outline, a whole hole, a round post or
// the floor of a blind hole, across a valley (with slopes below 0 a ridge) along x whose sides rise by `a` degrees at y < 0 and by `b` at y > 0. The
// round end's axis is at y = -aside.
struct Case {
  Kind   kind;
  double a;
  double b;
  double radius;
  double aside = 0.0;
};

double height(const Case& c, double y) { return std::abs(y) * std::tan((y < 0.0 ? c.a : c.b) * kDegree); }

TopoDS_Shape body_of(const Case& c) {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-kOuter, 0.0, 0.0));
  outline.Add(gp_Pnt(-kOuter, kOuter, height(c, kOuter)));
  outline.Add(gp_Pnt(-kOuter, kOuter, 40.0));
  outline.Add(gp_Pnt(-kOuter, -kOuter, 40.0));
  outline.Add(gp_Pnt(-kOuter, -kOuter, height(c, -kOuter)));
  outline.Close();
  const TopoDS_Shape over =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Shape(), gp_Vec(2.0 * kOuter, 0.0, 0.0)).Shape();
  const TopoDS_Shape block =
    BRepAlgoAPI_Cut(BRepPrimAPI_MakeBox(gp_Pnt(-kLong, -30.0, -35.0), gp_Pnt(30.0, 30.0, 20.0)).Shape(), over).Shape();
  const TopoDS_Shape end =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, -c.aside, -40.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(-1.0, 0.0, 0.0)),
                             kRound, 80.0)
      .Shape();
  if (c.kind == Kind::Mouth) {
    return BRepAlgoAPI_Cut(block, end).Shape();
  }
  if (c.kind == Kind::Foot) {
    const gp_Ax2 axis(gp_Pnt(0.0, -c.aside, -20.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(-1.0, 0.0, 0.0));
    return BRepAlgoAPI_Fuse(block, BRepPrimAPI_MakeCylinder(axis, kRound, 38.0).Shape()).Shape();
  }
  if (c.kind == Kind::Pit) {
    const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-29.0, -28.0, -20.0), gp_Pnt(29.0, 29.0, 15.0)).Shape();
    return BRepAlgoAPI_Fuse(block, BRepAlgoAPI_Cut(plate, end).Shape()).Shape();
  }
  const TopoDS_Shape sides =
    BRepPrimAPI_MakeBox(gp_Pnt(-50.0, -kRound - c.aside, -40.0), gp_Pnt(0.0, kRound - c.aside, 40.0)).Shape();
  return c.kind == Kind::Slot ? BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(block, end).Shape(), sides).Shape()
                              : BRepAlgoAPI_Common(block, BRepAlgoAPI_Fuse(end, sides).Shape()).Shape();
}

// The section left between the ball and an edge of `degrees`, for a ball of 1.
double section(double degrees) {
  const double angle = degrees * kDegree;
  return 1.0 / std::tan(0.5 * angle) - 0.5 * (kPi - angle);
}

// What the rounding takes away, or adds at a post's foot and in a blind hole: along the long sides exactly, round the end what it
// does on a flat top, which is right to 0.7 percent up to 0.6 degrees. That
// section's centroid is 0.2234 radii from the wall. Round a whole mouth or foot less what
// the slopes make the section smaller by, half the slope across the wall in radians; in
// a blind hole they make it larger.
double expected(const Case& c) {
  const double out     = c.kind == Kind::Tongue || c.kind == Kind::Pit ? -1.0 : 1.0;
  const double quarter = 0.25 * kPi;
  const double end     = kPi * (kRound * (1.0 - quarter) + out * c.radius * (5.0 / 6.0 - quarter));
  const double sides   = kLong * (section(90.0 + out * c.a) + section(90.0 + out * c.b));
  const double slopes  = (std::abs(c.a) + std::abs(c.b)) * kDegree * (kRound + out * 0.2234 * c.radius);
  const bool   whole   = c.kind == Kind::Mouth || c.kind == Kind::Foot || c.kind == Kind::Pit;
  return c.radius * c.radius * (whole ? 2.0 * end - out * slopes : end + sides);
}

// Every edge given first in turn: one valid solid, the volume, and no tolerance
// of `worst` or more. To `radius2` along each edge where that is not 0.
void check(const Case& c, double worst, double radius2 = 0.0) {
  const TopoDS_Shape       body  = body_of(c);
  std::vector<TopoDS_Edge> edges = port::edges_where(body, [&](const gp_Pnt& p) {
    return std::abs(std::hypot(p.X(), p.Y() + c.aside) - kRound) < 1e-4 && std::abs(p.Z() - height(c, p.Y())) < 1e-4;
  });
  CHECK(edges.size() >= 2);
  for (std::size_t first = 0; first < edges.size(); ++first) {
    BRepFilletAPI_MakeFillet                               fillet(body);
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
    for (const TopoDS_Edge& edge : edges) {
      given.Add(edge);
    }
    fillet.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : edges) {
      if (fillet.Contour(edge) == 0) {
        if (radius2 > 0.0) {
          fillet.Add(c.radius, radius2, edge);
        } else {
          fillet.Add(c.radius, edge);
        }
      }
    }
    const TopoDS_Shape shape     = port::built(fillet, "fillet");
    const bool         ok        = port::valid(shape) && port::count_of(shape, TopAbs_SOLID) == 1;
    const double       taken     = ok ? std::abs(port::volume_of(body) - port::volume_of(shape)) : 0.0;
    const double       tolerance = ok ? port::max_tolerance(shape) : 0.0;
    std::printf("%s, valley of %g and %g degrees, %g aside, rounded by %g: %s, %.5f taken away, about %.5f belong, "
                "tolerance %.5f\n",
                c.kind == Kind::Slot ? "slot" : c.kind == Kind::Tongue ? "tongue" : c.kind == Kind::Mouth ? "mouth" : c.kind == Kind::Foot ? "foot" : "blind hole", c.a, c.b, c.aside, c.radius,
                ok ? "valid" : "NOT VALID", taken, expected(c), tolerance);
    CHECK(ok);
    CHECK(tolerance < worst);
    if (radius2 == 0.0) {
      CHECK(std::abs(taken - expected(c)) <= 0.01 * expected(c));
    }
    std::rotate(edges.begin(), edges.begin() + 1, edges.end());
  }
}

// 0.009, 0.020 and 0.034 before; and the sloping side on the other side, so that the
// walk comes to the flat side's analytic piece and does not start from it.
void test_slot_across_a_slight_valley() {
  check({Kind::Slot, 0.0, 0.55, 1.0}, 0.0005);
  check({Kind::Slot, 0.0, 0.5, 3.0}, 0.0005);
  check({Kind::Slot, 0.0, 0.55, 6.0}, 0.0005);
  check({Kind::Slot, 0.3, 0.0, 1.0}, 0.0005);
}

// Not built before.
void test_slot_across_a_valley_with_both_sides_sloping() {
  check({Kind::Slot, 0.15, 0.15, 1.0}, 0.0005);
  check({Kind::Slot, 0.15, 0.15, 6.0}, 0.0005);
}

// On either side of the angle the ball turns from: 0.0573 degrees by 1, where the
// turn is 0.001 long, and 0.0286 by 6. Below it the tolerance covers the turn.
void test_on_either_side_of_the_least_angle() {
  check({Kind::Slot, 0.0, 0.0565, 1.0}, 0.0011);
  check({Kind::Slot, 0.0, 0.058, 1.0}, 0.0005);
  check({Kind::Slot, 0.0, 0.028, 6.0}, 0.002);
  check({Kind::Slot, 0.0, 0.0295, 6.0}, 0.0005);
}

// The valley meets the edge at an angle; and a convex round end.
void test_tongue_and_a_valley_aside() {
  check({Kind::Slot, 0.0, 0.5, 3.0, 3.0}, 0.0005);
  check({Kind::Tongue, 0.0, 0.5, 1.0}, 0.0005);
  check({Kind::Tongue, 0.1, 0.1, 3.0, 3.0}, 0.0005);
}

// Other callers: a whole mouth, two contours that end in the valley (0.010 by 3
// before, and by 6 not valid), across two slopes not built before; and a radius that
// varies, which the patch leaves as it was: with the turn it is not built.
void test_whole_mouth_and_a_radius_that_varies() {
  check({Kind::Mouth, 0.0, 0.5, 3.0}, 0.0005);
  check({Kind::Mouth, 0.0, 0.5, 6.0}, 0.0005);
  check({Kind::Mouth, 0.2, 0.3, 3.0}, 0.0005);
  check({Kind::Slot, 0.0, 0.5, 1.0}, 0.012, 1.5);
}

// Port patch 8365 (W-365): the line two roundings meet in goes straight to the wall
// where they touch, also with the axis beside the valley: 0.003 to 0.017 before, or
// not valid. The two below 0.573 degrees are not valid with patch 8255 alone.
void test_two_roundings_meet_in_a_line_to_the_wall() {
  check({Kind::Mouth, 0.0, 0.58, 1.0}, 0.0005);
  check({Kind::Mouth, 0.0, 0.58, 3.0, 2.0}, 0.0005);
  check({Kind::Mouth, 0.0, 0.58, 3.0, 3.0}, 0.0005);
  check({Kind::Mouth, 0.15, 0.15, 1.0}, 0.0005);
  check({Kind::Mouth, 0.0, 0.5, 3.0, 3.0}, 0.0005);
  check({Kind::Foot, 0.0, -0.7, 3.0, 3.0}, 0.0005);
}

// Port patch 8369 (W-369): two roundings of a mouth end in the valley beside the axis,
// where their contacts on the top run all but parallel. The line between them ended up to
// 0.08 beside the valley, under a tolerance of 0.0094 to 0.119, and at 0.1 degrees with the
// axis 3 beside the body was not built. Across 0.4 and 0.4 degrees that line ran on another
// branch for 0.1, and the body was not valid with one of the edges given first.
void test_two_roundings_end_in_the_valley_beside_the_axis() {
  check({Kind::Mouth, 0.4, 0.4, 1.0}, 0.001);
  check({Kind::Mouth, 0.0, 0.1, 1.0, 3.0}, 0.001);
  check({Kind::Mouth, 0.0, 0.1, 1.0, 0.5}, 0.001);
  check({Kind::Mouth, 0.0, 0.1, 3.0, 0.5}, 0.001);
  check({Kind::Mouth, 0.0, 0.1, 6.0, 0.5}, 0.001);
  check({Kind::Mouth, 0.0, 0.1, 1.0, 2.0}, 0.001);
  check({Kind::Mouth, 0.0, 0.3, 1.0, 0.5}, 0.001);
  check({Kind::Mouth, 0.0, 0.3, 3.0, 0.5}, 0.001);
  check({Kind::Mouth, 0.0, 0.5, 1.0, 0.5}, 0.001);
  check({Kind::Mouth, 0.0, 0.58, 1.0, 0.5}, 0.001);
}

// On either side of the patch's limits: the ends in the valley 0.00096 and 0.00105 apart,
// one vertex up to 0.001; the blends 1.1 and 1.2 degrees from tangent, the line in their
// common normal up to 1.146; ends 0.0009 apart that no crossing was found for. And a
// second geometry, a post's foot across a ridge.
void test_ends_in_the_valley_on_either_side_of_the_limits() {
  check({Kind::Mouth, 0.0, 0.2, 3.0, 1.0}, 0.001);
  check({Kind::Mouth, 0.0, 0.22, 3.0, 1.0}, 0.001);
  check({Kind::Mouth, 0.0, 1.1, 1.0, 0.5}, 0.001);
  check({Kind::Mouth, 0.0, 1.2, 1.0, 0.5}, 0.001);
  check({Kind::Mouth, 0.0, 0.06, 2.0, 4.0}, 0.001);
  check({Kind::Foot, 0.0, -0.06, 1.0, 3.0}, 0.001);
}

// Port patch 8520 (W-520): the foot of a post across a ridge. Its ball lies outside the
// material and turns about a ridge, as that of a mouth about a valley. Before, both
// roundings ran on over the ridge: a tolerance of 0.0028 to 0.0116, not built with the
// axis over the ridge between two slopes, or not valid by 0.5.
void test_foot_across_a_slight_ridge() {
  check({Kind::Foot, 0.0, -0.4, 1.0, 0.5}, 0.001);
  check({Kind::Foot, 0.0, -0.4, 1.0, 4.0}, 0.001);
  check({Kind::Foot, 0.0, -0.4, 2.0, 2.0}, 0.001);
  check({Kind::Foot, 0.0, -0.4, 5.0, 0.5}, 0.001);
  check({Kind::Foot, 0.0, -0.2, 2.0, 1.0}, 0.001);
  check({Kind::Foot, 0.0, -0.2, 6.0, 1.0}, 0.001);
  check({Kind::Foot, 0.0, -0.1, 5.0, 1.0}, 0.001);
  check({Kind::Foot, -0.2, -0.3, 0.5}, 0.001);
  check({Kind::Foot, -0.2, -0.3, 2.0}, 0.001);
  check({Kind::Foot, -0.2, -0.3, 6.0}, 0.001);
  check({Kind::Foot, -0.2, -0.3, 0.5, 1.0}, 0.001);
  check({Kind::Foot, -0.3, 0.0, 0.5, 1.0}, 0.001);
}

// On either side of its limits: the angle from which on both edges are a contour each,
// and the angular tolerance. And a second geometry, the bottom edge of a blind hole over
// a ridge: by 5.6 the ball's centre runs on a curve of 0.43 of its radius, by 5.8 on one
// of 0.38, below the least 0.4, which stays as it was.
void test_ridge_on_either_side_of_the_limits() {
  check({Kind::Foot, 0.0, -0.06, 3.0, 1.0}, 0.001);
  check({Kind::Foot, 0.0, -0.57, 3.0, 1.0}, 0.001);
  check({Kind::Foot, 0.0, -0.58, 3.0, 1.0}, 0.001);
  check({Kind::Pit, -0.2, -0.3, 2.5}, 0.001);
  check({Kind::Pit, 0.0, -0.06, 3.0, 0.5}, 0.001);
  check({Kind::Pit, 0.0, -0.3, 5.6}, 0.001);
  check({Kind::Pit, 0.0, -0.3, 5.8, 0.5}, 0.001);
}

} // namespace

MITCAD_PORT_TEST("8255", test_slot_across_a_slight_valley);
MITCAD_PORT_TEST("8255", test_slot_across_a_valley_with_both_sides_sloping);
MITCAD_PORT_TEST("8255", test_on_either_side_of_the_least_angle);
MITCAD_PORT_TEST("8255", test_tongue_and_a_valley_aside);
MITCAD_PORT_TEST("8255", test_whole_mouth_and_a_radius_that_varies);
MITCAD_PORT_TEST("8255", test_two_roundings_meet_in_a_line_to_the_wall);
MITCAD_PORT_TEST("8255", test_two_roundings_end_in_the_valley_beside_the_axis);
MITCAD_PORT_TEST("8255", test_ends_in_the_valley_on_either_side_of_the_limits);
MITCAD_PORT_TEST("8255", test_foot_across_a_slight_ridge);
MITCAD_PORT_TEST("8255", test_ridge_on_either_side_of_the_limits);
