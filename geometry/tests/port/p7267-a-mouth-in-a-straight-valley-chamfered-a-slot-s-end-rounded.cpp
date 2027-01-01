// SPDX-License-Identifier: MIT
// Port patch 7267: two edges that meet in a slight valley dressed at once,
// where port patch 7191 left them as they were.
//
// - A hole down through a straight valley of 3 degrees, both edges of its
//   mouth chamfered: with the hole's seam in the valley not built, with the
//   seam 45 degrees from it 28.3751 mm3 taken away where 26.1793 belong.
// - The same with both sides of the valley sloping, by 1.5 and 1.5 or by 2
//   and 1 degrees: not built, or a solid that is not valid.
// - The round end of a slot across the same valley, half a mouth and open,
//   rounded: not built, or with the other edge first open by 0.05 under a
//   tolerance of that size; not valid with both sides sloping by 2.5 degrees.
// - Bodies on either side of the patch's limits (mitcad#7956), which are derived
//   in its header.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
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

constexpr double kDegree = 0.017453292519943295;
constexpr double kHole   = 8.0;
constexpr double kOuter  = 44.0;

double rise(double degrees) { return std::tan(degrees * kDegree); }

// A body with a hole down through a valley, the valley's height over a point,
// and whether a point is on its first side.
struct Mouth {
  TopoDS_Shape                          body;
  std::function<double(double, double)> height;
  std::function<bool(double, double)>   first;
};

TopoDS_Shape hole(double seam) {
  const gp_Ax2 axis(gp_Pnt(0.0, 0.0, -40.0),
                    gp_Dir(0.0, 0.0, 1.0),
                    gp_Dir(std::cos(seam * kDegree), std::sin(seam * kDegree), 0.0));
  return BRepPrimAPI_MakeCylinder(axis, kHole, 80.0).Shape();
}

// A valley along x, its sides rising by `a` degrees at y < 0, by `b` at y > 0.
Mouth in_straight_valley(double a, double b, double seam) {
  Mouth mouth;
  mouth.height = [a, b](double, double y) { return std::abs(y) * rise(y < 0.0 ? a : b); };
  mouth.first  = [](double, double y) { return y < 0.0; };
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-kOuter, 0.0, 0.0));
  outline.Add(gp_Pnt(-kOuter, kOuter, kOuter * rise(b)));
  outline.Add(gp_Pnt(-kOuter, kOuter, 40.0));
  outline.Add(gp_Pnt(-kOuter, -kOuter, 40.0));
  outline.Add(gp_Pnt(-kOuter, -kOuter, kOuter * rise(a)));
  outline.Close();
  const TopoDS_Shape over =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Shape(), gp_Vec(2.0 * kOuter, 0.0, 0.0)).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -30.0, -35.0), gp_Pnt(30.0, 30.0, 20.0)).Shape();
  mouth.body               = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(block, over).Shape(), hole(seam)).Shape();
  return mouth;
}

// The same hole run out to x = -30 as a slot of its width: what is left of the
// mouth is the slot's round end.
Mouth slot_in_straight_valley(double a, double b, double seam) {
  Mouth              mouth = in_straight_valley(a, b, seam);
  const TopoDS_Shape side  = BRepPrimAPI_MakeBox(gp_Pnt(-50.0, -kHole, -40.0), gp_Pnt(0.0, kHole, 40.0)).Shape();
  mouth.body               = BRepAlgoAPI_Cut(mouth.body, side).Shape();
  return mouth;
}

// The mouth's edges on the first side (1), on the second (2) or on both (0).
std::vector<TopoDS_Edge> edges_on(const Mouth& mouth, int side) {
  return port::edges_where(mouth.body, [&](const gp_Pnt& mid) {
    return std::abs(std::hypot(mid.X(), mid.Y()) - kHole) < 1e-4
           && std::abs(mid.Z() - mouth.height(mid.X(), mid.Y())) < 1e-4
           && (side == 0 || mouth.first(mid.X(), mid.Y()) == (side == 1));
  });
}

enum class Kind { Bevel, Round };

// What the edges' dressup takes away, the edges selected as MitCad does; 0
// where it gives no one valid closed solid. No tolerance may reach `worst`.
double taken(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, Kind kind, double size,
             double worst = 0.02) {
  CHECK(!edges.empty());
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  TopoDS_Shape shape;
  if (kind == Kind::Bevel) {
    BRepFilletAPI_MakeChamfer chamfer(body);
    chamfer.SetTangentEdges(true);
    chamfer.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : edges) {
      if (chamfer.Contour(edge) == 0) {
        chamfer.Add(size, edge);
      }
    }
    shape = port::built(chamfer, "chamfer");
  } else {
    BRepFilletAPI_MakeFillet fillet(body);
    fillet.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : edges) {
      if (fillet.Contour(edge) == 0) {
        fillet.Add(size, edge);
      }
    }
    shape = port::built(fillet, "fillet");
  }
  const bool ok = port::valid(shape) && port::count_of(shape, TopAbs_SOLID) == 1;
  CHECK(ok);
  if (!ok) {
    return 0.0;
  }
  const double removed   = port::volume_of(body) - port::volume_of(shape);
  const double tolerance = port::max_tolerance(shape);
  if (tolerance >= worst) {
    std::printf("the dressup of %d edges by %g that takes %.6f away has a tolerance of %.6f\n",
                static_cast<int>(edges.size()), size, removed, tolerance);
  }
  CHECK(tolerance < worst);
  return removed;
}

// Both edges of `mouth` chamfered at once, whichever is given first, against
// the two edges of `apart`, the same mouth, each chamfered alone.
void check_chamfered(const char* what, const Mouth& mouth, const Mouth& apart, double size) {
  const double alone = taken(apart.body, edges_on(apart, 1), Kind::Bevel, size)
                       + taken(apart.body, edges_on(apart, 2), Kind::Bevel, size);
  CHECK(alone > 10.0);
  std::vector<TopoDS_Edge> edges = edges_on(mouth, 0);
  for (std::size_t first = 0; first < edges.size(); ++first) {
    const double both = taken(mouth.body, edges, Kind::Bevel, size);
    std::printf("%s, chamfered by %g: the two edges alone take %.6f away, both at once %.6f\n",
                what, size, alone, both);
    CHECK(std::abs(both - alone) <= 0.0005 * alone);
    std::rotate(edges.begin(), edges.begin() + 1, edges.end());
  }
}

void test_mouth_in_a_straight_valley_chamfered() {
  const Mouth flat = in_straight_valley(0.0, 3.0, 0.0);
  check_chamfered("a valley of 0 and 3 degrees, the seam in it", flat, flat, 1.0);
  // (At 45 with the flat side's edge first a guide's end was taken for one run
  // on past the valley by the rounding of its parameter: 0.079 open. Which seam
  // and order that meets is chance.)
  for (const int seam : {30, 45, 135, 200}) {
    const std::string what = "a valley of 0 and 3 degrees, the seam at " + std::to_string(seam);
    check_chamfered(what.c_str(), in_straight_valley(0.0, 3.0, seam), flat, 1.0);
  }
  const Mouth even = in_straight_valley(1.5, 1.5, 0.0);
  check_chamfered("a valley of 1.5 and 1.5 degrees, the seam in it", even, even, 1.0);
  const Mouth steeper = in_straight_valley(2.0, 1.0, 180.0);
  check_chamfered("a valley of 2 and 1 degrees, the seam in it", steeper, steeper, 2.0);
}

// Both sides sloping by half of `turn`, so that one guide goes round the whole
// mouth and turns by `turn` twice. A bevel so slightly out of flat takes away
// what a flat one does: a section of size * size / 2 round the hole, its centroid
// size / 3 outside it.
void check_slight_mouth(double turn) {
  const double             flat  = 180.0 * kDegree * (kHole + 1.0 / 3.0);
  const Mouth              mouth = in_straight_valley(0.5 * turn, 0.5 * turn, 0.0);
  std::vector<TopoDS_Edge> edges = edges_on(mouth, 0);
  for (std::size_t first = 0; first < edges.size(); ++first) {
    const double bevel = taken(mouth.body, edges, Kind::Bevel, 1.0);
    std::printf("the mouth in a valley of %g and %g degrees, chamfered by 1: %.6f taken away, a flat one %.6f\n",
                0.5 * turn, 0.5 * turn, bevel, flat);
    CHECK(std::abs(bevel - flat) <= 0.01);
    std::rotate(edges.begin(), edges.begin() + 1, edges.end());
  }
}

// On either side of 0.001 radians, 0.0573 degrees, from which on alone a guide
// was turned. (On either side of the limit now, 0.00001, nothing differs.)
void test_mouth_in_a_hardly_sloping_valley_chamfered() {
  check_slight_mouth(0.055);
  check_slight_mouth(0.06);
}

// The slot's long sides go on from its round end tangentially and are taken
// along, 30 each: the floor's side meets them at 90 degrees and its slope, a
// section of cot(half the angle) less the ball's part of it. The round end is
// half the mouth of the whole hole, rounded at once (port patch 7191).
double section(double slope) {
  const double angle = (90.0 + slope) * kDegree;
  return 1.0 / std::tan(0.5 * angle) - 0.5 * (180.0 * kDegree - angle);
}

void check_slot(double a, double b, double seam, double radius = 1.0) {
  const Mouth  whole    = in_straight_valley(a, b, 0.0);
  const double mouth    = taken(whole.body, edges_on(whole, 0), Kind::Round, radius);
  const double expected = 30.0 * radius * radius * (section(a) + section(b)) + 0.5 * mouth;
  const Mouth  slot     = slot_in_straight_valley(a, b, seam);
  std::vector<TopoDS_Edge> edges = edges_on(slot, 0);
  for (std::size_t first = 0; first < edges.size(); ++first) {
    const double rounded = taken(slot.body, edges, Kind::Round, radius);
    std::printf("a slot's round end across a valley of %g and %g degrees, its seam at %g, rounded by %g: %.6f taken "
                "away, %.6f belong\n",
                a, b, seam, radius, rounded, expected);
    CHECK(std::abs(rounded - expected) <= 0.002 * expected);
    std::rotate(edges.begin(), edges.begin() + 1, edges.end());
  }
}

void test_round_end_of_a_slot() {
  check_slot(0.0, 3.0, 0.0);
  check_slot(0.0, 3.0, 180.0);
  check_slot(3.0, 0.0, 0.0);
  check_slot(1.5, 1.5, 0.0);
}

// The contact on the valley goes 0.00011 out and in again as the ball turns
// about it, two pieces of the blend where the slot's seam lies there.
void test_round_end_of_a_slot_in_a_steeper_valley() {
  check_slot(2.5, 2.5, 0.0);
  check_slot(2.5, 2.5, 180.0);
  check_slot(0.0, 5.0, 0.0);
}

// The contact in the valley creeps by radius * 5 degrees / (2 * 8) of the way
// the one on the wall goes: 0.0093 and 0.0109, where up to 0.01 counts as a point.
void test_round_end_whose_contact_creeps_along_the_valley() {
  check_slot(0.0, 5.0, 0.0, 1.7);
  check_slot(0.0, 5.0, 0.0, 2.0);
}

// Port patch 7956: the whole mouth's two roundings meet in a curve that ends on
// the hole's wall, where they touch. Their contacts on the valley end 0.0009 apart
// with 1.5 and 0.0010 with 1.6, on either side of the 0.001 up to which that is one
// point of it; past it, as with the 2 above, the curve ran on past the wall and the
// edge had a tolerance of 0.024.
void test_roundings_that_end_apart_on_the_valley() {
  check_slot(0.0, 5.0, 0.0, 1.5);
  check_slot(0.0, 5.0, 0.0, 1.6);
}

// A valley of 0 and `slope` degrees, the round end's volume that of a flat one,
// which is right to 0.3 percent here: the section left between the ball and the
// edge, its centroid 0.2234 radii outside the hole.
void check_slight_slot(double slope, double radius, double worst) {
  const double quarter  = 45.0 * kDegree;
  const double expected = 30.0 * radius * radius * (section(0.0) + section(slope))
                          + 180.0 * kDegree * radius * radius
                              * (kHole * (1.0 - quarter) + radius * (5.0 / 6.0 - quarter));
  const Mouth  slot     = slot_in_straight_valley(0.0, slope, 0.0);
  std::vector<TopoDS_Edge> edges = edges_on(slot, 0);
  for (std::size_t first = 0; first < edges.size(); ++first) {
    const double rounded = taken(slot.body, edges, Kind::Round, radius, worst);
    std::printf("a slot's round end across a valley of 0 and %g degrees, rounded by %g: %.6f taken away, about %.6f "
                "belong\n",
                slope, radius, rounded, expected);
    CHECK(std::abs(rounded - expected) <= 0.01 * expected);
    std::rotate(edges.begin(), edges.begin() + 1, edges.end());
  }
}

// Either side of 0.01 radians, 0.573 degrees, from which on alone the ball turned
// about the valley; below it a tolerance of 0.009 covered the gap until port patch
// 8255, whose test has the limits of now. A ball of 6 is so large against the hole
// that its gap of 0.037 was below 0.005 of its section's chord, and it did not turn.
void test_round_end_of_a_slot_in_a_slight_valley() {
  check_slight_slot(0.55, 1.0, 0.002);
  check_slight_slot(0.6, 1.0, 0.002);
  check_slight_slot(0.62, 6.0, 0.005);
}

} // namespace

MITCAD_PORT_TEST("7267", test_mouth_in_a_straight_valley_chamfered);
MITCAD_PORT_TEST("7267", test_round_end_of_a_slot);
MITCAD_PORT_TEST("7267", test_round_end_of_a_slot_in_a_steeper_valley);
MITCAD_PORT_TEST("7267", test_mouth_in_a_hardly_sloping_valley_chamfered);
MITCAD_PORT_TEST("7267", test_round_end_whose_contact_creeps_along_the_valley);
MITCAD_PORT_TEST("7267", test_round_end_of_a_slot_in_a_slight_valley);
MITCAD_PORT_TEST("7267", test_roundings_that_end_apart_on_the_valley);
