// SPDX-License-Identifier: MIT
// Port patch 5107: at an ordinary OnSame end of a rounding (no ride on an
// edge), the end face's edge with the wall grows whole up to the rounding
// (mitcad#5107, after port patch 5082's ride).
//
// A block (20 x 34 x 16) with a pocket open to the top, its floor at
// z = 1.6. A ledge 1 long and 3 high stands on the floor against the
// pocket's wall (y 25 to 26, z 1.6 to 4.6), about 4 wide. Its top edge along
// the wall is rounded with R = 2.5: the ball fits on the ledge's top, so
// there is no ride. The ledge's end faces (y = 25 and 26) grow up to the
// rounding's end sections, and their edges with the wall grow with them, from
// the floor up to the rounding's contact on the wall.
//
// The bodies a `.f3d` design stores have one edge there: the result has the
// ledge's edges plus 3 (the rounding's two contacts and two end sections, the
// rounded edge gone) and its vertices plus 2. Before the patch each such edge
// kept the ledge's old top vertex (z = 4.6): an edge and a vertex more at
// each end. Three walls:
// - the plane x = 14.4: the edge with the wall a line between two planes,
//   the contact at z = 4.6 + R, the section (1 - pi/4) R^2 along the ledge;
// - a bore of radius 30 through the same place: the wall a cylinder, the
//   edge its line, the contact at z = 4.6 + R;
// - a drafted conical wall (radius 30 at the floor, 32 at the top 16
//   higher): the edge a hyperbola, its curve on the cone a B-spline that
//   ends at the old top vertex, so the whole edge's curve on the cone is
//   projected; the wall leans back by a = atan(2/16) from the vertical, so
//   the section is R^2 (cot(t/2) - (pi - t)/2) with t = pi/2 + a, and the
//   contact at z = 4.6 + R cot(t/2) cos(a).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kFloor  = 1.6;  // the pocket's floor
constexpr double kTop    = 4.6;  // the ledge's top
constexpr double kWall   = 14.4; // the plane wall (and the round walls' at the floor, y = 25.5)
constexpr double kLedgeX = 10.4; // the ledge's far face
constexpr double kY0     = 25.0; // the ledge's end faces
constexpr double kY1     = 26.0;
constexpr double kRadius = 30.0; // the round walls' radius at the floor
constexpr double kNearX  = 13.5; // the wall's side of the ledge, past its end sections

enum class Wall { Plane, Bore, Cone };

const char* wall_name(Wall wall) {
  switch (wall) {
  case Wall::Plane:
    return "plane";
  case Wall::Bore:
    return "bore's";
  case Wall::Cone:
    return "drafted conical";
  }
  return "";
}

// The block with the pocket and the ledge against its wall (the ledge's box
// runs on into the block and is fused with it). The round walls' seams are
// turned away from the ledge.
TopoDS_Shape pocket_with_ledge(Wall wall) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 20.0, 34.0, 16.0).Shape();
  const gp_Ax2       axis(gp_Pnt(kWall - kRadius, 0.5 * (kY0 + kY1), kFloor), gp::DZ(), -gp::DX());
  TopoDS_Shape       pocket;
  switch (wall) {
  case Wall::Plane:
    pocket = BRepPrimAPI_MakeBox(gp_Pnt(-1.0, -1.0, kFloor), kWall + 1.0, 37.0, 16.0).Shape();
    break;
  case Wall::Bore:
    pocket = BRepPrimAPI_MakeCylinder(axis, kRadius, 16.0).Shape();
    break;
  case Wall::Cone:
    pocket = BRepPrimAPI_MakeCone(axis, kRadius, kRadius + 2.0, 16.0).Shape();
    break;
  }
  const TopoDS_Shape body = BRepAlgoAPI_Cut(block, pocket).Shape();
  const TopoDS_Shape ledge =
    BRepPrimAPI_MakeBox(gp_Pnt(kLedgeX, kY0, kFloor), 16.0 - kLedgeX, kY1 - kY0, kTop - kFloor).Shape();
  const TopoDS_Shape           fused = BRepAlgoAPI_Fuse(body, ledge).Shape();
  ShapeUpgrade_UnifySameDomain unify(fused, true, true, true);
  unify.Build();
  return unify.Shape();
}

// The ledge's top edge along the wall.
std::vector<TopoDS_Edge> spine(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return p.X() > kNearX && std::abs(p.Z() - kTop) < 1e-6 && p.Y() > kY0 + 1e-3 && p.Y() < kY1 - 1e-3;
  });
}

// The edges on the wall in the end face's plane y, each as its z range.
std::vector<std::pair<double, double>> wall_edges_at(const TopoDS_Shape& shape, double y) {
  std::vector<std::pair<double, double>> out;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(shape, TopAbs_EDGE, all);
  for (int i = 1; i <= all.Extent(); ++i) {
    TopoDS_Vertex a, b;
    TopExp::Vertices(TopoDS::Edge(all(i)), a, b);
    if (a.IsNull() || b.IsNull()) {
      continue;
    }
    const gp_Pnt pa = BRep_Tool::Pnt(a), pb = BRep_Tool::Pnt(b);
    if (pa.X() > kNearX && pb.X() > kNearX && std::abs(pa.Y() - y) < 1e-6 && std::abs(pb.Y() - y) < 1e-6 &&
        std::abs(pa.Z() - pb.Z()) > 0.5) {
      out.emplace_back(std::min(pa.Z(), pb.Z()), std::max(pa.Z(), pb.Z()));
    }
  }
  return out;
}

void check_ledge(Wall wall) {
  const double       r    = 2.5;
  const TopoDS_Shape body = pocket_with_ledge(wall);
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> edges = spine(body);
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  const int          faces    = port::count_of(body, TopAbs_FACE);
  const int          edges_n  = port::count_of(body, TopAbs_EDGE);
  const int          vertices = port::count_of(body, TopAbs_VERTEX);
  const TopoDS_Shape result   = port::rounded(body, edges, r);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  // The angle between the ledge's top and the wall (the cone leans back by
  // 2 in 16), the ball's section between them along the ledge (the round
  // walls' bend across the ledge's 1 mm adds under 1e-4), and the height of
  // its contact on the wall.
  const double pi      = std::acos(-1.0);
  const double lean    = wall == Wall::Cone ? std::atan(2.0 / 16.0) : 0.0;
  const double angle   = 0.5 * pi + lean;
  const double reach   = r / std::tan(0.5 * angle);
  const double section = (r * reach - 0.5 * (pi - angle) * r * r) * (kY1 - kY0);
  const double contact = kTop + reach * std::cos(lean);
  const double added   = port::volume_of(result) - port::volume_of(body);
  const auto   at0     = wall_edges_at(result, kY0);
  const auto   at1     = wall_edges_at(result, kY1);
  std::printf("the ledge's top edge along the %s wall rounded with %.1f: valid %d, faces %+d, edges %+d, "
              "vertices %+d, added %.7f (the section %.7f), edges on the wall at its ends %zu and %zu\n",
              wall_name(wall), r, port::valid(result) ? 1 : 0, port::count_of(result, TopAbs_FACE) - faces,
              port::count_of(result, TopAbs_EDGE) - edges_n, port::count_of(result, TopAbs_VERTEX) - vertices, added,
              section, at0.size(), at1.size());
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == faces + 1);
  CHECK(port::count_of(result, TopAbs_EDGE) == edges_n + 3);
  CHECK(port::count_of(result, TopAbs_VERTEX) == vertices + 2);
  CHECK(test::near(added, section, 1e-4));
  // One edge at each end, from the floor up to the rounding's contact.
  for (const auto& at : {at0, at1}) {
    CHECK(at.size() == 1);
    if (at.size() == 1) {
      std::printf("  from z %.7f to %.7f (the contact %.7f)\n", at[0].first, at[0].second, contact);
      CHECK(test::near(at[0].first, kFloor, 1e-6));
      CHECK(test::near(at[0].second, contact, 1e-4));
    }
  }
}

void test_onsame_end_edges_whole() {
  check_ledge(Wall::Plane);
  check_ledge(Wall::Bore);
  check_ledge(Wall::Cone);
}

MITCAD_PORT_TEST("5107", test_onsame_end_edges_whole);

} // namespace
