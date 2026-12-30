// SPDX-License-Identifier: MIT
// Port patch 6218: a rounding of an edge short beside the radius, whose ball
// touches the two faces only past the edge's ends (mitcad#6218).
//
// A bore of radius 11.75 with a bevel of 1.5 at its mouth runs along y close
// under a flat top; a slot 1 wide runs along the top into the bore. Each side
// of the slot meets the bevel in an edge of 0.651 mm between the bore and the
// top. Rounded with 3, the ball touches the slot's side, 0.46 high there, only
// where it stands before the edge's start, and the bevel only where it stands
// past it: no section across the guide has both contacts in the faces, and
// without the patch no start is found. The rounding is there all the same,
// a strip askew between the two contacts, ending on the top and on the bore.
//
// The material a rounding takes is integrated here from the balls alone: over
// the plane across the bore's axis, from the farthest point of all the balls
// along the axis up to the bevel.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <gp_Ax2.hxx>

#include "port_test.hpp"

namespace {

constexpr double kBore  = 11.75; // the bore's radius, its axis along y at x = 0, z = 40
constexpr double kAxisZ = 40.0;
constexpr double kMouth = 93.5; // the bevel's start along y
constexpr double kTop   = 52.2; // the flat top
constexpr double kSide  = 0.5;  // the slot's sides at x = -0.5 and 0.5

TopoDS_Shape block() {
  return BRepPrimAPI_MakeBox(gp_Pnt(-20.0, 40.0, 25.0), 40.0, 55.0, kTop - 25.0).Shape();
}

TopoDS_Shape slotted_bore() {
  const gp_Dir       along(0.0, 1.0, 0.0);
  const TopoDS_Shape bore =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 30.0, kAxisZ), along), kBore, 80.0).Shape();
  const TopoDS_Shape bevel =
    BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, kMouth, kAxisZ), along), kBore, kBore + 2.5, 2.5).Shape();
  const TopoDS_Shape slot = BRepPrimAPI_MakeBox(gp_Pnt(-kSide, 30.0, 45.0), 2.0 * kSide, 80.0, 20.0).Shape();
  const TopoDS_Shape bored    = BRepAlgoAPI_Cut(block(), bore).Shape();
  const TopoDS_Shape bevelled = BRepAlgoAPI_Cut(bored, bevel).Shape();
  return BRepAlgoAPI_Cut(bevelled, slot).Shape();
}

// The same with the slot cut first and the bevel made as a chamfer of the
// bore's rim after it, an arc open at the slot, over the block's whole length:
// the reported design's order, whose bevel is the chamfer's surface and edges.
TopoDS_Shape slot_then_bevel() {
  const gp_Dir       along(0.0, 1.0, 0.0);
  const TopoDS_Shape whole = BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -95.0, 0.0), 40.0, 190.0, kTop).Shape();
  const TopoDS_Shape bore =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, -100.0, kAxisZ), along), kBore, 200.0).Shape();
  const TopoDS_Shape slot = BRepPrimAPI_MakeBox(gp_Pnt(-kSide, -100.0, 45.0), 2.0 * kSide, 200.0, 20.0).Shape();
  const TopoDS_Shape slotted = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(whole, bore).Shape(), slot).Shape();
  const std::vector<TopoDS_Edge> rim = port::edges_where(slotted, [](const gp_Pnt& p) {
    return std::abs(p.Y() - 95.0) < 1.0e-6 && std::abs(std::hypot(p.X(), p.Z() - kAxisZ) - kBore) < 1.0e-6;
  });
  CHECK(!rim.empty());
  if (rim.empty()) {
    return TopoDS_Shape();
  }
  // (Its chain takes the rest of the rim along.)
  return port::chamfered(slotted, {rim.front()}, 1.5);
}

// The two short edges between the slot's sides and the bevel.
std::vector<TopoDS_Edge> short_edges(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(std::abs(p.X()) - kSide) < 1.0e-6 && p.Y() > kMouth + 0.05 && p.Y() < kMouth + 0.4
           && p.Z() > 51.8 && p.Z() < kTop - 0.05;
  });
}

// The bevel's height along y over (x, z).
double bevel_y(double x, double z) {
  return kMouth + std::hypot(x, z - kAxisZ) - kBore;
}

// The farthest point along y, over (x, z), of the balls of radius r that
// touch the slot's side and the bevel (their centres at x = kSide + r).
double balls_y(double r, double x, double z) {
  const double centre = kSide + r;
  const double reach  = std::sqrt(std::max(0.0, r * r - (x - centre) * (x - centre)));
  const auto   far    = [&](double at) {
    return bevel_y(centre, at) - std::sqrt(2.0) * r + std::sqrt(std::max(0.0, reach * reach - (z - at) * (z - at)));
  };
  double low = z - reach, high = z + reach;
  for (int i = 0; i < 100; ++i) {
    const double a = low + (high - low) / 3.0, b = high - (high - low) / 3.0;
    if (far(a) < far(b)) {
      low = a;
    } else {
      high = b;
    }
  }
  return far(0.5 * (low + high));
}

// The volume one rounding of radius r takes: the columns along y between the
// balls and the bevel, from the slot's side to where the ball touches the
// bevel, from the bore to the top.
double taken(double r) {
  const double        centre = kSide + r;
  const double        s      = r / std::sqrt(2.0);
  const double        node[]   = {0.1834346424956498, 0.5255324099163290, 0.7966664774136267, 0.9602898564975363};
  const double        weight[] = {0.3626837833783620, 0.3137066458778873, 0.2223810344533745, 0.1012285362903763};
  const double        at_bore  = centre * kBore / (kBore + s); // the contact on the bevel at the bore
  double              at_top   = at_bore, beyond = centre;     // and at the top
  for (int i = 0; i < 60; ++i) {
    const double x = 0.5 * (at_top + beyond);
    (x * (1.0 + s / std::hypot(x, kTop - kAxisZ)) < centre ? at_top : beyond) = x;
  }
  struct Stretch {
    double from, to;
    int    parts;
  };
  double sum = 0.0;
  for (const Stretch& stretch : {Stretch{kSide, at_bore, 4}, Stretch{at_bore, at_top, 1}}) {
    // (By the angle on the ball: its slope is upright at the slot's side.)
    const double from = std::acos(std::clamp((centre - stretch.from) / r, -1.0, 1.0));
    const double to   = std::acos(std::clamp((centre - stretch.to) / r, -1.0, 1.0));
    const double half = 0.5 * (to - from) / stretch.parts;
    for (int part = 0; part < stretch.parts; ++part) {
      const double middle = from + (2 * part + 1) * half;
      for (int i = 0; i < 8; ++i) {
        const double angle = middle + half * (i % 2 == 0 ? node[i / 2] : -node[i / 2]);
        const double x     = centre - r * std::cos(angle);
        const double wx    = half * weight[i / 2] * r * std::sin(angle);
        const double inner = std::max(kBore, s * x / (centre - x));
        const double low   = kAxisZ + std::sqrt(inner * inner - x * x);
        const double hz    = 0.5 * (kTop - low);
        for (int j = 0; j < 8; ++j) {
          const double z = low + hz * (1.0 + (j % 2 == 0 ? node[j / 2] : -node[j / 2]));
          sum += wx * hz * weight[j / 2] * (bevel_y(x, z) - balls_y(r, x, z));
        }
      }
    }
  }
  return sum;
}

void check_rounded(const char* what, const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double r,
                   double side) {
  const double before = port::volume_of(body);
  const int    faces  = port::count_of(body, TopAbs_FACE);
  const double exact  = static_cast<double>(edges.size()) * taken(r);

  const TopoDS_Shape result = port::rounded(body, edges, r);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  const double change = side * (port::volume_of(result) - before);
  std::printf("%s, %d edge(s) with %g: %s, %d faces more, tolerance %.6f, %.6f mm^3 changed, %.6f from the balls\n",
              what, static_cast<int>(edges.size()), r, port::valid(result) ? "valid" : "NOT VALID",
              port::count_of(result, TopAbs_FACE) - faces, port::max_tolerance(result), change, exact);
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == faces + static_cast<int>(edges.size()));
  CHECK(port::max_tolerance(result) <= 0.002);
  CHECK(std::abs(change - exact) <= 2.0e-3 * exact);
  // The input as it was.
  CHECK(port::valid(body));
  CHECK(std::abs(port::volume_of(body) - before) <= 1.0e-9 * before);
}

void test_short_edges_of_a_slot_and_a_bevel() {
  const TopoDS_Shape body = slotted_bore();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = short_edges(body);
  CHECK(edges.size() == 2);
  if (edges.size() != 2) {
    return;
  }
  // (Both, as reported; one alone; and with 1, already longer than the edge.)
  check_rounded("the slot's sides", body, edges, 3.0, -1.0);
  check_rounded("the slot's sides", body, {edges.front()}, 3.0, -1.0);
  check_rounded("the slot's sides", body, edges, 1.0, -1.0);
}

// The slot cut before the bevel, as the reported design was made.
void test_bevel_made_after_the_slot() {
  const TopoDS_Shape body = slot_then_bevel();
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = short_edges(body);
  CHECK(edges.size() == 2);
  if (edges.size() != 2) {
    return;
  }
  check_rounded("the bevel made after the slot", body, edges, 3.0, -1.0);
  check_rounded("the bevel made after the slot", body, {edges.back()}, 3.0, -1.0);
}

} // namespace

MITCAD_PORT_TEST("6218", test_short_edges_of_a_slot_and_a_bevel);
MITCAD_PORT_TEST("6218", test_bevel_made_after_the_slot);
