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

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>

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

// A half cone (radius 10 at z = 0, 7 at z = 60, x > 0), whose side meets its
// flat face at right angles in a straight edge, and that edge rounded with 1.
constexpr double kRounding = 1.0, kRim = 10.0, kNarrow = 7.0, kConeHeight = 60.0;

// (Or another body with a long edge at right angles, its fields alike.)
struct LongEdge {
  TopoDS_Shape body;
  TopoDS_Shape all_along;    // rounded
  gp_Vec       along;        // the edge's direction,
  gp_Vec       flat;         // that from it into the one face, flat,
  gp_Vec       across;       // and that into the other
  gp_Pnt       rim;          // the edge's start
  double       round = 0.0;  // the edge's radius about the z axis; 0: straight
  double       from  = 25.0; // the ends' place along it

  bool on_the_edge(const gp_Pnt& p) const {
    if (round > 0.0) {
      return std::abs(std::hypot(p.X(), p.Y()) - round) < 1.0e-6 && std::abs(p.Z() - rim.Z()) < 1.0e-6;
    }
    return gp_Vec(rim, p).Crossed(along).Magnitude() < 1.0e-6;
  }

  void round_all_along(double r) {
    const std::vector<TopoDS_Edge> whole = port::edges_where(body, [&](const gp_Pnt& p) { return on_the_edge(p); });
    CHECK(whole.size() == 1);
    all_along = port::rounded(body, whole, r);
    CHECK(!all_along.IsNull() && port::valid(all_along));
  }
};

LongEdge half_cone() {
  LongEdge half;
  half.along  = gp_Vec(0.0, kNarrow - kRim, kConeHeight).Normalized();
  half.flat   = gp_Vec(0.0, -half.along.Z(), half.along.Y());
  half.across = gp_Vec(1.0, 0.0, 0.0);
  half.rim    = gp_Pnt(0.0, kRim, 0.0);
  // (Its seam on the half that is cut off.)
  const TopoDS_Shape cone =
    BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(-1.0, 0.0, 0.0)), kRim, kNarrow,
                         kConeHeight)
      .Shape();
  half.body =
    BRepAlgoAPI_Cut(cone, BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -20.0, -1.0), 20.0, 40.0, kConeHeight + 2.0).Shape()).Shape();
  half.round_all_along(kRounding);
  return half;
}

// The part between two parallel planes `apart` apart along the edge, that
// slant by `slant` from its square section, from the flat face to the other.
struct Ends {
  double slant; // radians
  double apart;

  gp_Vec normal(const LongEdge& of) const {
    return of.along * std::cos(slant) + (of.across - of.flat) * (std::sin(slant) / std::sqrt(2.0));
  }
  gp_Pnt start(const LongEdge& of) const { return of.rim.Translated(of.along * of.from); }
  TopoDS_Shape between(const LongEdge& of) const {
    const gp_Dir up(normal(of)), side(of.along.Crossed(normal(of)));
    const gp_Pnt corner = start(of).Translated((gp_Vec(side) + gp_Vec(up.Crossed(side))) * -60.0);
    return BRepPrimAPI_MakeBox(gp_Ax2(corner, up, side), 120.0, 120.0, apart * std::cos(slant)).Shape();
  }
};

enum class Expected { Made, RefusedOrRight };

// The edge of `half` (the whole body, or a part of it) between the ends,
// rounded. What it takes is the part between them of the same rounding along
// the whole edge, made as ever.
void check_between(const char* what, const LongEdge& cone, const TopoDS_Shape& half, const Ends& ends, Expected expected,
                   double r = kRounding) {
  const TopoDS_Shape             between = ends.between(cone);
  const TopoDS_Shape             body    = BRepAlgoAPI_Common(half, between).Shape();
  const std::vector<TopoDS_Edge> edges =
    port::edges_where(body, [&](const gp_Pnt& p) { return cone.on_the_edge(p); });
  CHECK(port::valid(body));
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  const TopoDS_Shape result = port::rounded(body, edges, r);
  if (result.IsNull()) {
    std::printf("%s: refused\n", what);
    CHECK(expected == Expected::RefusedOrRight);
    return;
  }
  const double before = port::volume_of(body);
  const double exact  = before - port::volume_of(BRepAlgoAPI_Common(BRepAlgoAPI_Common(cone.all_along, half).Shape(), between).Shape());
  const double taken  = before - port::volume_of(result);
  std::printf("%s: %s, %d faces more, tolerance %.6f, %.6f mm^3 taken, %.6f of the whole edge's rounding\n", what,
              port::valid(result) ? "valid" : "NOT VALID", port::count_of(result, TopAbs_FACE) - port::count_of(body, TopAbs_FACE),
              port::max_tolerance(result), taken, exact);
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 1);
  CHECK(exact > 0.0);
  CHECK(std::abs(taken - exact) <= 2.0e-3 * exact);
}

double radians(double degrees) { return degrees * std::acos(-1.0) / 180.0; }

// A second geometry, longer than twice the radius: 2.2 radii between ends at
// 62 degrees. The contact on the flat face is shifted 1.33 radii one way and
// the one on the cone as far the other, 2.66 together, so that no section has
// both in the faces.
void test_edge_longer_than_the_ball_between_slanting_ends() {
  const LongEdge cone = half_cone();
  check_between("2.2 long between ends at 62 degrees", cone, cone.body, {radians(62.0), 2.2}, Expected::Made);
}

// The guide is run on by two radii past the edge's ends. Each contact is
// shifted by tan(slant) / sqrt(2) radii: 1.94 at 70 degrees, 2.18 at 72, and
// an edge of 0.2 is too short for the rest.
void test_ends_near_the_reach_of_the_walk() {
  const LongEdge cone = half_cone();
  check_between("0.2 long between ends at 70 degrees", cone, cone.body, {radians(70.0), 0.2}, Expected::Made);
  check_between("0.2 long between ends at 72 degrees", cone, cone.body, {radians(72.0), 0.2}, Expected::RefusedOrRight);
}

// Faces whose rounding is analytic (W-291): the piece is not walked. A square
// bar's edge between its two planes; a half cylinder's straight edge between
// its flat face and its side; a disc's rim between its top and its side, a
// torus.
LongEdge square_bar(double r) {
  LongEdge bar;
  bar.along  = gp_Vec(0.0, 0.0, 1.0);
  bar.flat   = gp_Vec(0.0, 1.0, 0.0);
  bar.across = gp_Vec(1.0, 0.0, 0.0);
  bar.body   = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 20.0, 20.0, 60.0).Shape();
  bar.round_all_along(r);
  return bar;
}

LongEdge half_cylinder(double r) {
  LongEdge half;
  half.along  = gp_Vec(0.0, 0.0, 1.0);
  half.flat   = gp_Vec(0.0, -1.0, 0.0);
  half.across = gp_Vec(1.0, 0.0, 0.0);
  half.rim    = gp_Pnt(0.0, 12.0, 0.0);
  // (Its seam on the half that is cut off.)
  const TopoDS_Shape whole =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(-1.0, 0.0, 0.0)), 12.0, 60.0).Shape();
  half.body = BRepAlgoAPI_Cut(whole, BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -20.0, -1.0), 20.0, 40.0, 62.0).Shape()).Shape();
  half.round_all_along(r);
  return half;
}

LongEdge disc(double r) {
  LongEdge part;
  part.along  = gp_Vec(0.0, 1.0, 0.0);
  part.flat   = gp_Vec(-1.0, 0.0, 0.0);
  part.across = gp_Vec(0.0, 0.0, -1.0);
  part.rim    = gp_Pnt(12.0, 0.0, 20.0);
  part.round  = 12.0;
  part.from   = 0.0;
  // (The disc's part past x = 6: the ends cut the rim once there.)
  const TopoDS_Shape whole =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(-1.0, 0.0, 0.0)), 12.0, 20.0).Shape();
  part.body = BRepAlgoAPI_Cut(whole, BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -20.0, -1.0), 26.0, 40.0, 22.0).Shape()).Shape();
  part.round_all_along(r);
  return part;
}

// The reported ends, on both sides of the walk's reach (72 degrees at 0.2).
// Before, the bar's process ended with an access outside memory, and the half
// cylinder's solid was not valid.
void test_analytic_roundings_between_slanting_ends() {
  struct Case {
    LongEdge (*body)(double);
    const char* name;
    double      degrees, apart, r;
  };
  for (const Case& at : {
         Case{square_bar, "a square bar", 50.0, 1.0, 0.6},
         Case{square_bar, "a square bar", 50.0, 1.0, 1.0},
         Case{square_bar, "a square bar", 60.0, 1.5, 1.0},
         Case{square_bar, "a square bar", 60.0, 2.2, 1.0},
         Case{square_bar, "a square bar", 65.0, 2.2, 1.0},
         Case{square_bar, "a square bar", 65.0, 3.0, 1.0},
         Case{square_bar, "a square bar", 72.0, 3.0, 1.0},
         Case{square_bar, "a square bar", 72.0, 0.2, 1.0},
         Case{half_cylinder, "a half cylinder", 50.0, 1.2, 1.0},
         Case{half_cylinder, "a half cylinder", 50.0, 1.6, 1.0},
         Case{half_cylinder, "a half cylinder", 60.0, 2.2, 1.0},
         Case{disc, "a disc", 50.0, 1.0, 1.0},
         Case{disc, "a disc", 60.0, 1.5, 1.0},
       }) {
    const LongEdge edge = at.body(at.r);
    char           what[120];
    std::snprintf(what, sizeof what, "%s, %g long between ends at %g degrees, with %g", at.name, at.apart, at.degrees, at.r);
    check_between(what, edge, edge.body, {radians(at.degrees), at.apart}, Expected::Made, at.r);
  }
}

// Where the ends cut the rounding's contact on the flat face, by their
// distance from the edge: the greater of the two.
double contact_at_ends(const LongEdge& cone, const Ends& ends) {
  const gp_Vec normal   = ends.normal(cone);
  double       farthest = 0.0;
  for (const TopoDS_Edge& edge : port::edges_where(cone.all_along, [&](const gp_Pnt& p) {
         const double from = gp_Vec(cone.rim, p).Dot(cone.flat);
         return std::abs(p.X()) < 1.0e-6 && from > 0.9 && from < 1.3;
       })) {
    const BRepAdaptor_Curve curve(edge);
    for (const double height : {0.0, ends.apart * std::cos(ends.slant)}) {
      const auto beyond = [&](double at) {
        return gp_Vec(ends.start(cone), curve.Value(at)).Dot(normal) > height;
      };
      double low = curve.FirstParameter(), high = curve.LastParameter();
      const bool rises = beyond(high);
      if (rises == beyond(low)) {
        continue;
      }
      for (int i = 0; i < 60; ++i) {
        const double middle = 0.5 * (low + high);
        (beyond(middle) == rises ? high : low) = middle;
      }
      farthest = std::max(farthest, gp_Vec(cone.rim, curve.Value(low)).Dot(cone.flat));
    }
  }
  CHECK(farthest > 0.0);
  return farthest;
}

// The flat face cut off beside the contact, whose crossing of the face's end
// then lies near the end's vertex. A crossing within the vertex's tolerance
// and twice the blend's (0.0002 at the edge) is not taken: the face has to go
// on by 0.00012 past the contact.
void test_face_ending_beside_the_contact() {
  const LongEdge cone = half_cone();
  const Ends     ends{radians(62.0), 2.2};
  const double   contact = contact_at_ends(cone, ends);
  for (const double past : {0.0003, 0.00005}) {
    const gp_Pnt       from = gp_Pnt(30.0, kRim, 0.0).Translated(cone.along * -30.0 + cone.flat * (contact + past));
    const TopoDS_Shape beyond =
      BRepPrimAPI_MakeBox(gp_Ax2(from, gp_Dir(cone.along), gp_Dir(cone.across.Reversed())), 60.0, 60.0, 160.0).Shape();
    char what[80];
    std::snprintf(what, sizeof what, "the flat face ending %g past the contact", past);
    check_between(what, cone, BRepAlgoAPI_Cut(cone.body, beyond).Shape(), ends,
                  past > 0.0002 ? Expected::Made : Expected::RefusedOrRight);
  }
}

} // namespace

MITCAD_PORT_TEST("6218", test_short_edges_of_a_slot_and_a_bevel);
MITCAD_PORT_TEST("6218", test_bevel_made_after_the_slot);
MITCAD_PORT_TEST("6218", test_edge_longer_than_the_ball_between_slanting_ends);
MITCAD_PORT_TEST("6218", test_ends_near_the_reach_of_the_walk);
MITCAD_PORT_TEST("6218", test_face_ending_beside_the_contact);
MITCAD_PORT_TEST("6218", test_analytic_roundings_between_slanting_ends);
