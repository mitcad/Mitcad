// SPDX-License-Identifier: MIT
// Port patch 4650: full rounds of a cross rib's arms by two chains each,
// parting at the centre (mitcad#4650, after mitcad#4548).
//
// The body: a base 22 x 22, 2 high, with a cross rib on it up to z = 10
// whose arms are 5 wide (x from 8.5 to 13.5 and y from 8.5 to 13.5) and end
// flush with the base's sides; the rib's concave corners at the centre
// rounded with 2, the top edges of the arms' ends rounded with 1. The rib's
// wall edges along its outer surface rounded with 2.5, half the arm's width,
// in four tangent chains: each from the floor (z = 2) up one arm's end, over
// its rounding and along its top, round the centre corner's rounding (a
// torus of major radius 4.5) and along the next arm's top, down its end to
// the floor. On each arm the two chains that border it meet on one contact
// line along its middle (the arm's end, its rounding and its top strip are
// rounded away whole), and at the centre the four corner tori's contacts on
// the top touch the arms' middle lines at one point each and part
// tangentially there, leaving a top face with four cusps. Before, each chain
// alone built; two chains of one arm, or all four, failed.
//
// Checked with OCCT alone, BRepFilletAPI_MakeFillet: each chain alone, the
// two chains of one arm and all four at once with radius 2.5, valid, one
// solid. The chains' roundings take material on either side of the arms'
// middle planes and round different corners, so what a set removes is the
// sum of what its chains remove alone, within 1e-6 of it (40.9332 mm3
// each, 163.7327 for all four).

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>

#include "port_test.hpp"

namespace {

constexpr double kSide = 22.0;
constexpr double kBase = 2.0;
constexpr double kTop = 10.0;
constexpr double kLow = 8.5;   // the arms' walls: kLow and kHigh
constexpr double kHigh = 13.5;
constexpr double kCorner = 2.0;
constexpr double kEnd = 1.0;
constexpr double kRadius = 2.5;

bool at(double a, double b) {
  return std::abs(a - b) < 1e-5;
}

// The base with the cross rib on it, its faces in one plane merged.
TopoDS_Shape cross_rib() {
  const TopoDS_Shape base = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), kSide, kSide, kBase).Shape();
  const TopoDS_Shape arm_x = BRepPrimAPI_MakeBox(gp_Pnt(0.0, kLow, 0.0), kSide, kHigh - kLow, kTop).Shape();
  const TopoDS_Shape arm_y = BRepPrimAPI_MakeBox(gp_Pnt(kLow, 0.0, 0.0), kHigh - kLow, kSide, kTop).Shape();
  ShapeUpgrade_UnifySameDomain unify(
      BRepAlgoAPI_Fuse(base, BRepAlgoAPI_Fuse(arm_x, arm_y).Shape()).Shape(), true, true, true);
  unify.Build();
  return unify.Shape();
}

// The body before the rounding: the concave corners rounded with 2, the
// arms' end top edges with 1.
TopoDS_Shape body_before() {
  const TopoDS_Shape rib = cross_rib();
  const std::vector<TopoDS_Edge> corners = port::edges_where(rib, [](const gp_Pnt& p) {
    return at(p.Z(), 0.5 * (kBase + kTop)) && (at(p.X(), kLow) || at(p.X(), kHigh)) &&
           (at(p.Y(), kLow) || at(p.Y(), kHigh));
  });
  CHECK(corners.size() == 4);
  const TopoDS_Shape cornered = port::rounded(rib, corners, kCorner);
  const std::vector<TopoDS_Edge> ends = port::edges_where(cornered, [](const gp_Pnt& p) {
    const double mid = 0.5 * (kLow + kHigh);
    return at(p.Z(), kTop) && ((at(p.Y(), mid) && (at(p.X(), 0.0) || at(p.X(), kSide))) ||
                                 (at(p.X(), mid) && (at(p.Y(), 0.0) || at(p.Y(), kSide))));
  });
  CHECK(ends.size() == 4);
  return port::rounded(cornered, ends, kEnd);
}

// One edge of each chain named (the rounding follows the tangent chain):
// chain k runs from arm k to arm k + 1 (arms +x, +y, -x, -y), picked by its
// straight top edge on arm k's wall.
std::vector<TopoDS_Edge> chain_edges(const TopoDS_Shape& body, const std::vector<int>& chains) {
  const double tops[4][2] = {{18.25, kHigh}, {kLow, 18.25}, {3.75, kLow}, {kHigh, 3.75}};
  std::vector<TopoDS_Edge> out;
  for (const int k : chains) {
    const std::vector<TopoDS_Edge> found = port::edges_where(body, [&tops, k](const gp_Pnt& p) {
      return at(p.X(), tops[k][0]) && at(p.Y(), tops[k][1]) && at(p.Z(), kTop);
    });
    CHECK(found.size() == 1);
    out.insert(out.end(), found.begin(), found.end());
  }
  return out;
}

void test_cross_rib_arms_full_rounds_parting_at_the_centre() {
  const TopoDS_Shape body = body_before();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_SOLID) == 1);
  const double before = port::volume_of(body);
  // What each chain alone removes.
  double alone[4] = {0.0, 0.0, 0.0, 0.0};
  for (int k = 0; k < 4; ++k) {
    const TopoDS_Shape made = port::rounded(body, chain_edges(body, {k}), kRadius);
    const bool ok = port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1;
    alone[k] = ok ? before - port::volume_of(made) : -1.0;
    std::printf("chain %d alone: %s, removed %.6f\n", k, ok ? "valid" : "not valid or not built", alone[k]);
    CHECK(ok);
  }
  struct Set {
    std::string name;
    std::vector<int> chains;
  };
  const std::vector<Set> sets = {
      {"the two chains of the +y arm", {0, 1}},
      {"the two chains of the -y arm", {2, 3}},
      {"all four chains", {0, 1, 2, 3}},
  };
  for (const Set& set : sets) {
    const TopoDS_Shape made = port::rounded(body, chain_edges(body, set.chains), kRadius);
    const bool ok = !made.IsNull() && port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1;
    const double removed = ok ? before - port::volume_of(made) : -1.0;
    double sum = 0.0;
    for (const int k : set.chains) {
      sum += alone[k];
    }
    std::printf("%s: %s, removed %.6f (the chains alone %.6f)\n", set.name.c_str(),
                made.IsNull() ? "not built" : ok ? "valid" : "not valid", removed, sum);
    CHECK(ok);
    CHECK_NEAR_TOL(removed, sum, 1e-6);
  }
}

} // namespace

MITCAD_PORT_TEST("4650", test_cross_rib_arms_full_rounds_parting_at_the_centre);
