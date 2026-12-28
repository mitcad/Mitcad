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
//
// The second test: the pieces of a rounding where the ball pivots over
// roundings of the profile smaller than the ball (mitcad#4867). The body:
// an arm 22 long (x), 8 wide (y), from z = 2 to 12, its ends bevelled at 45
// degrees (the profile in x, z: (0,2) (22,2) (22,8) (18,12) (4,12) (0,8)),
// the end/bevel edges rounded with 0.5 and the bevel/top edges with 1. The
// tangent chain of its wall edges at y = 0 (up one end, over its roundings
// and bevel, along the top, down the other end) rounded with 2.5. Both
// roundings are smaller than the ball: it cannot follow them and pivots
// about the point where the inner offsets of the faces beside each meet
// (P1 = (2.5, 2.5, 10.5 - 2.5 sqrt 2) between the end and the bevel,
// P2 = (1.5 + 2.5 sqrt 2, 2.5, 9.5) between the bevel and the top, and
// their mirror images), its contact on the wall staying at W = P - 2.5 y
// while its contact on the profile runs over the rounding's arc at y = 2.5.
// OCCT's walk there folds back on the wall; the piece is cut back to W and
// made again from what lies around it.
//
// That piece is the fan of quarter ellipses P + cos(t) (W - P) +
// sin(t) (A - P), A on the arc: each cylinder beside it ends on the plane
// through P, W and the arc's end on its side (the cylinder's section by it,
// where the two are tangent), the fan touches the rounding along the arc and
// closes in W. The bodies the import replays take it so (the cross rib's
// arms above, rounded whole over their ends' roundings in a design, came
// within 0.0055 mm of the file's faces with it). Before, a filling between
// the cylinders' sections along straight lines of their parameters sagged
// into the material (0.13 mm in the import's case) and the cylinders ended
// short.
//
// Checked: valid, one solid; four transition faces, each on its fan within
// 1e-5 (each point's quarter ellipse traced back to the arc; the lab gave
// 2.5e-6, the contact's curve approximated); the cylinders' areas their
// closed forms within 2e-5 of them: the ends' 2.5 ((P1z - 2) pi/2 +
// (C1z - P1z)) = 21.566481 each, the bevels' 2.5 (|P1 P2| pi/2 + 0.828427 +
// 0.621320) = 17.705719 each, the top's 2.5 ((22 - 2 P2x) pi/2 + 2 x
// 0.621320) = 49.951409 (the lab gave 21.5665, 17.7057 and 49.9514).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>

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

// The second test's (see the header).
namespace pivot {

constexpr double kBall = 2.5;      // the chain's
constexpr double kEndRound = 0.5;  // the end/bevel edges' rounding
constexpr double kTopRound = 1.0;  // the bevel/top edges' rounding
constexpr double kPi = 3.14159265358979323846;

// The arm: the bevelled profile in the plane y = 0 swept 8 along y, its
// profile's corners rounded.
TopoDS_Shape arm() {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(0.0, 0.0, 2.0));
  outline.Add(gp_Pnt(22.0, 0.0, 2.0));
  outline.Add(gp_Pnt(22.0, 0.0, 8.0));
  outline.Add(gp_Pnt(18.0, 0.0, 12.0));
  outline.Add(gp_Pnt(4.0, 0.0, 12.0));
  outline.Add(gp_Pnt(0.0, 0.0, 8.0));
  outline.Close();
  const TopoDS_Face profile = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape block = BRepPrimAPI_MakePrism(profile, gp_Vec(0.0, 8.0, 0.0)).Shape();
  const std::vector<TopoDS_Edge> ends = port::edges_where(
      block, [](const gp_Pnt& p) { return at(p.Z(), 8.0) && (at(p.X(), 0.0) || at(p.X(), 22.0)); });
  CHECK(ends.size() == 2);
  const TopoDS_Shape ended = port::rounded(block, ends, kEndRound);
  const std::vector<TopoDS_Edge> tops = port::edges_where(
      ended, [](const gp_Pnt& p) { return at(p.Z(), 12.0) && (at(p.X(), 4.0) || at(p.X(), 18.0)); });
  CHECK(tops.size() == 2);
  return port::rounded(ended, tops, kTopRound);
}

// The distance of a point of a transition face from the nearest fan: its
// quarter ellipse traced back to the arc (cos t from its distance to the
// wall), the arc point's distance from the arc scaled back by sin t; the
// arm's far end mirrored onto the near one.
double off_the_fans(const gp_Pnt& q) {
  const double s2 = std::sqrt(2.0);
  struct Fan {
    double px, pz, ax, az, ar; // the pivot (x, z) and the arc's centre and radius
  };
  const Fan fans[2] = {
      {kBall, kBall + 8.0 - kBall * s2, kEndRound, kEndRound + 8.0 - kEndRound * s2, kEndRound},
      {9.5 - 8.0 + kBall * s2, 9.5, 11.0 - 8.0 + kTopRound * s2, 11.0, kTopRound},
  };
  const double x = q.X() > 11.0 ? 22.0 - q.X() : q.X();
  const double co = (kBall - q.Y()) / kBall;
  const double si = std::sqrt(std::max(0.0, 1.0 - co * co));
  if (si < 0.2) {
    return 0.0; // near W, where the trace back is ill-conditioned
  }
  double best = 1e9;
  for (const Fan& f : fans) {
    const double ax = f.px + (x - f.px) / si;
    const double az = f.pz + (q.Z() - f.pz) / si;
    best = std::min(best, std::abs(std::hypot(ax - f.ax, az - f.az) - f.ar) * si);
  }
  return best;
}

} // namespace pivot

void test_pivoting_ball_fans_over_small_roundings() {
  using namespace pivot;
  const TopoDS_Shape body = arm();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> wall = port::edges_where(
      body, [](const gp_Pnt& p) { return at(p.X(), 11.0) && at(p.Y(), 0.0) && at(p.Z(), 12.0); });
  CHECK(wall.size() == 1);
  if (wall.size() != 1) {
    return;
  }
  const TopoDS_Shape made = port::rounded(body, wall, kBall);
  const bool ok = !made.IsNull() && port::valid(made) && port::count_of(made, TopAbs_SOLID) == 1;
  const double removed = ok ? port::volume_of(body) - port::volume_of(made) : -1.0;
  std::printf("the wall's chain rounded: %s, removed %.6f\n",
              made.IsNull() ? "not built" : ok ? "valid" : "not valid", removed);
  CHECK(ok);
  if (!ok) {
    return;
  }
  // (47.57 with the fillings that sagged into the material.)
  CHECK(std::abs(removed - 47.5207) < 1e-3); // mm3
  // The closed forms: each cylinder from its plain end (the floor, or the
  // pivot at the other end of a bevel) to the planes through the pivots, W
  // and the arcs' ends, which lie the given distances along its axis past
  // the pivot at the profile (sin t of that at angle t from the wall).
  const double s2 = std::sqrt(2.0);
  const double p1z = kBall + 8.0 - kBall * s2;
  const double c1z = kEndRound + 8.0 - kEndRound * s2;
  const double p2x = 9.5 - 8.0 + kBall * s2;
  const double c2x = 11.0 - 8.0 + kTopRound * s2;
  // The arcs' ends on the bevel, along its direction (1, 1) / sqrt 2 from
  // the pivots: back from P1 (0.828427), on from P2 (0.621320).
  const double a1x = kEndRound - kEndRound / s2, a1z = c1z + kEndRound / s2;
  const double a2x = c2x - kTopRound / s2, a2z = 11.0 + kTopRound / s2;
  const double bevel_past_p1 = -((a1x - kBall) + (a1z - p1z)) / s2;
  const double bevel_past_p2 = ((a2x - p2x) + (a2z - 9.5)) / s2;
  const double end_expected = kBall * ((p1z - 2.0) * kPi / 2.0 + (c1z - p1z));
  const double bevel_expected = kBall * ((p2x - kBall) * s2 * kPi / 2.0 + bevel_past_p1 + bevel_past_p2);
  const double top_expected = kBall * ((22.0 - 2.0 * p2x) * kPi / 2.0 + 2.0 * bevel_past_p2);
  std::vector<double> ends, bevels, tops;
  int fans = 0;
  double worst = -1.0;
  for (TopExp_Explorer ex(made, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face face = TopoDS::Face(ex.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Cylinder && at(surface.Cylinder().Radius(), kBall)) {
      const gp_Dir axis = surface.Cylinder().Axis().Direction();
      const double area = port::area_of(face);
      if (std::abs(axis.Z()) > 0.99) {
        ends.push_back(area);
      } else if (std::abs(axis.X()) > 0.99) {
        tops.push_back(area);
      } else {
        bevels.push_back(area);
      }
    } else if (surface.GetType() == GeomAbs_BSplineSurface) {
      ++fans;
      double u0, u1, v0, v1;
      BRepTools::UVBounds(face, u0, u1, v0, v1);
      for (int i = 0; i <= 12; ++i) {
        for (int j = 0; j <= 12; ++j) {
          worst = std::max(worst,
                           off_the_fans(surface.Value(u0 + (u1 - u0) * i / 12.0, v0 + (v1 - v0) * j / 12.0)));
        }
      }
    }
  }
  std::printf("%d transition faces, %.3g off the fans; cylinders: %zu ends, %zu bevels, %zu tops "
              "(expected %.6f, %.6f, %.6f)\n",
              fans, worst, ends.size(), bevels.size(), tops.size(), end_expected, bevel_expected, top_expected);
  CHECK(fans == 4);
  CHECK(worst >= 0.0 && worst < 1e-5);
  CHECK(ends.size() == 2 && bevels.size() == 2 && tops.size() == 1);
  for (const double a : ends) {
    std::printf("end cylinder %.6f\n", a);
    CHECK_NEAR_TOL(a, end_expected, 2e-5);
  }
  for (const double a : bevels) {
    std::printf("bevel cylinder %.6f\n", a);
    CHECK_NEAR_TOL(a, bevel_expected, 2e-5);
  }
  for (const double a : tops) {
    std::printf("top cylinder %.6f\n", a);
    CHECK_NEAR_TOL(a, top_expected, 2e-5);
  }
}

} // namespace

MITCAD_PORT_TEST("4650", test_cross_rib_arms_full_rounds_parting_at_the_centre);
MITCAD_PORT_TEST("4650", test_pivoting_ball_fans_over_small_roundings);
