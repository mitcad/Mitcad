// SPDX-License-Identifier: MIT
// Port patch 2878: an analytic blend whose contact leaves its face into the
// face at the end before the vertex is not ended in a point on the edge
// between its other face and the face at the end where another stripe
// rounds that edge: the corner of the two stripes closes it (mitcad#2878).
//
// A boss standing on a wall drafted 2 degrees: the wall the solid on the
// +y side of the plane through the origin with normal (0, cos 2deg,
// -sin 2deg), above z = 0, up to x = 418.3, its vertical edge there rounded
// 25 (the wall's face ends at x = 393.3, the rounding tangent to it); the
// boss from x = 36, y = -90 and z = -40, cut by its side through
// (350, -90, -40) (turned 10 degrees in plan and drafted 3 degrees) and by
// its top through (0, -0.05224, 43.99281) (tilted 2 degrees). The boss's
// side and top edges against the wall rounded 10, with and without the
// top's edge along the side: the top's blend's contact on the top reaches
// the side's edge 1.6 mm before the vertex, and its contact on the wall
// ends on the wall's edge with the wall's own rounding. Before the patch
// the top's blend was ended in a point on the side's edge against the wall
// prolonged past the vertex, and the corner of the two blends, filled, left
// the body in two shells, not valid. Now each result is one valid closed
// shell and adds the material the same roundings add to the boss on the
// wall with its vertical edge kept sharp, where the corner was built right
// before the patch.

#include <cmath>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeHalfSpace.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <gp_Pln.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRadius = 10.0;

// The part of `shape` on the side of the plane through `origin` away from
// its normal `normal`.
TopoDS_Shape below(const TopoDS_Shape& shape, const gp_Pnt& origin, const gp_Dir& normal) {
  const TopoDS_Face plane = BRepBuilderAPI_MakeFace(gp_Pln(origin, normal)).Face();
  const gp_Pnt      inside(origin.X() - 50.0 * normal.X(), origin.Y() - 50.0 * normal.Y(),
                           origin.Z() - 50.0 * normal.Z());
  return BRepAlgoAPI_Common(shape, BRepPrimAPI_MakeHalfSpace(plane, inside).Solid()).Shape();
}

// The edge of a shape whose middle lies nearest to p, within 0.01; null
// without one.
TopoDS_Edge edge_at(const TopoDS_Shape& shape, const gp_Pnt& p) {
  const std::vector<TopoDS_Edge> edges =
    port::edges_where(shape, [&](const gp_Pnt& middle) { return middle.Distance(p) < 0.01; });
  return edges.size() == 1 ? edges.front() : TopoDS_Edge();
}

// The boss on the wall, the wall's vertical edge beyond the boss rounded 25
// or kept sharp.
TopoDS_Shape boss_on_wall(bool rounded_wall) {
  TopoDS_Shape wall = below(BRepPrimAPI_MakeBox(gp_Pnt(-100.0, -50.0, 0.0), 518.3, 200.0, 300.0).Shape(),
                            gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, -0.999390827019096, 0.034899496702501));
  if (rounded_wall) {
    // (The edge between the drafted face and the end x = 418.3: its middle
    // at z = 150, y = 150 tan 2deg.)
    const TopoDS_Edge edge = edge_at(wall, gp_Pnt(418.3, 150.0 * 0.034920769491747, 150.0));
    CHECK(!edge.IsNull());
    if (edge.IsNull()) {
      return TopoDS_Shape();
    }
    wall = port::rounded(wall, {edge}, 25.0);
  }
  TopoDS_Shape boss = BRepPrimAPI_MakeBox(gp_Pnt(36.0, -90.0, -40.0), 400.0, 110.0, 150.0).Shape();
  boss = below(boss, gp_Pnt(350.0, -90.0, -40.0), gp_Dir(0.983458108213279, -0.173410198874506, 0.0523359562429439));
  boss = below(boss, gp_Pnt(0.0, -0.0522396106279754, 43.9928052884829),
               gp_Dir(0.0, -0.0348994967025008, 0.999390827019096));
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(wall, boss).Shape(), true, true);
  unify.Build();
  return unify.Shape();
}

// Whether every shell of the shape is closed, and the shape has one.
bool one_closed_shell(const TopoDS_Shape& shape) {
  if (port::count_of(shape, TopAbs_SHELL) != 1) {
    return false;
  }
  for (TopExp_Explorer shell(shape, TopAbs_SHELL); shell.More(); shell.Next()) {
    if (!BRep_Tool::IsClosed(shell.Current())) {
      return false;
    }
  }
  return true;
}

// The edges at the corner of wall, boss side and boss top, by their
// middles: the side's and the top's against the wall, and with
// `with_ridge` the top's along the side.
std::vector<TopoDS_Edge> corner_edges(const TopoDS_Shape& body, bool with_ridge) {
  std::vector<gp_Pnt> middles = {gp_Pnt(362.70434743, 0.76910112, 22.02417244),
                                 gp_Pnt(198.83395845, 1.53820209, 44.04834474)};
  if (with_ridge) {
    middles.emplace_back(353.68264448, -44.23089896, 42.45005251);
  }
  std::vector<TopoDS_Edge> edges;
  for (const gp_Pnt& middle : middles) {
    const TopoDS_Edge edge = edge_at(body, middle);
    CHECK(!edge.IsNull());
    if (!edge.IsNull()) {
      edges.push_back(edge);
    }
  }
  return edges;
}

// The material the rounding of the corner's edges adds; -1 where it fails
// or its result is not one valid closed shell.
double added_by_rounding(const TopoDS_Shape& body, bool with_ridge) {
  const std::vector<TopoDS_Edge> edges = corner_edges(body, with_ridge);
  if (edges.size() != (with_ridge ? 3u : 2u)) {
    return -1.0;
  }
  const TopoDS_Shape result = port::rounded(body, edges, kRadius);
  const bool         sound  = port::valid(result) && one_closed_shell(result);
  CHECK(sound);
  return sound ? port::volume_of(result) - port::volume_of(body) : -1.0;
}

void check_corner(bool with_ridge) {
  const TopoDS_Shape rounded_wall = boss_on_wall(true);
  const TopoDS_Shape sharp_wall   = boss_on_wall(false);
  CHECK(port::valid(rounded_wall) && port::valid(sharp_wall));
  const double added       = added_by_rounding(rounded_wall, with_ridge);
  const double added_sharp = added_by_rounding(sharp_wall, with_ridge);
  CHECK(added_sharp > 0.0);
  if (added > 0.0 && added_sharp > 0.0) {
    // (The volumes integrated to 1e-9 of about 2.5e7 mm3 each.)
    CHECK(std::abs(added - added_sharp) < 0.5);
  } else {
    CHECK(added > 0.0);
  }
}

void test_side_and_top_against_the_wall() { check_corner(false); }

void test_with_the_tops_edge_along_the_side() { check_corner(true); }

} // namespace

MITCAD_PORT_TEST("2878", test_side_and_top_against_the_wall);
MITCAD_PORT_TEST("2878", test_with_the_tops_edge_along_the_side);
