// SPDX-License-Identifier: MIT
// Port patch 5082: at the end of a rounding that rides on a narrow face's
// far edge, the end face's edge with the wall grows whole up to the
// rounding (mitcad#5082).
//
// A block (20 x 34 x 16) with a pocket open to -x and the top, its floor at
// z = 1.6 and its wall x = 14.4. A ledge 2 x 1 x 3 stands on the floor
// against the wall (x 12.4 to 14.4, y 25 to 26, z 1.6 to 4.6). Its top edge
// along the wall is rounded with R above 2: the contact on the ledge's top
// would lie R from the wall, past its far edge 2 away, so the ball rides on
// that edge (port patch 0011), its centre R from the wall and
// h = sqrt(R^2 - (R - 2)^2) above the top, and the ledge's top is taken
// away. The ledge's end faces (y = 25 and 26) grow up to the rounding's end
// sections, and their edges with the wall grow with them, from the floor up
// to the rounding's contact on the wall (z = 4.6 + h).
//
// The bodies a `.f3d` design stores have one edge there: the result has the
// ledge's faces, edges and vertices. Before the patch each such edge kept the
// ledge's old top vertex (z = 4.6): two edges and two vertices more.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kFloor = 1.6;  // the pocket's floor
constexpr double kTop   = 4.6;  // the ledge's top
constexpr double kWall  = 14.4; // the wall the ledge stands against
constexpr double kWidth = 2.0;  // the ledge's width across, from the wall
constexpr double kY0    = 25.0; // the ledge's end faces
constexpr double kY1    = 26.0;

// The block with the pocket and the ledge against its wall.
TopoDS_Shape pocket_with_ledge() {
  const TopoDS_Shape block  = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 20.0, 34.0, 16.0).Shape();
  const TopoDS_Shape pocket = BRepPrimAPI_MakeBox(gp_Pnt(-1.0, -1.0, kFloor), kWall + 1.0, 37.0, 16.0).Shape();
  const TopoDS_Shape body   = BRepAlgoAPI_Cut(block, pocket).Shape();
  const TopoDS_Shape ledge =
    BRepPrimAPI_MakeBox(gp_Pnt(kWall - kWidth, kY0, kFloor), kWidth, kY1 - kY0, kTop - kFloor).Shape();
  const TopoDS_Shape           fused = BRepAlgoAPI_Fuse(body, ledge).Shape();
  ShapeUpgrade_UnifySameDomain unify(fused, true, true, true);
  unify.Build();
  return unify.Shape();
}

// The ledge's top edge along the wall.
std::vector<TopoDS_Edge> spine(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.X() - kWall) < 1e-6 && std::abs(p.Z() - kTop) < 1e-6 && p.Y() > kY0 + 1e-3 &&
           p.Y() < kY1 - 1e-3;
  });
}

// The edges on the wall's vertical line at y, each as its z range.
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
    if (std::abs(pa.X() - kWall) < 1e-6 && std::abs(pb.X() - kWall) < 1e-6 && std::abs(pa.Y() - y) < 1e-6 &&
        std::abs(pb.Y() - y) < 1e-6) {
      out.emplace_back(std::min(pa.Z(), pb.Z()), std::max(pa.Z(), pb.Z()));
    }
  }
  return out;
}

// The material the rounding of radius r adds: the section between the
// ledge's top, the wall and the cylinder of radius r through the ledge's far
// edge, along the ledge.
double added_volume(double r) {
  const double tc   = r - kWidth; // the far edge from the cylinder's axis, across
  const double h    = std::sqrt(r * r - tc * tc);
  const auto   disc = [r](double t) { return 0.5 * (t * std::sqrt(r * r - t * t) + r * r * std::asin(t / r)); };
  return (kWidth * h - (disc(r) - disc(tc))) * (kY1 - kY0);
}

void test_ledge_end_edges_whole() {
  const TopoDS_Shape body = pocket_with_ledge();
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> edges = spine(body);
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  const int faces    = port::count_of(body, TopAbs_FACE);
  const int edges_n  = port::count_of(body, TopAbs_EDGE);
  const int vertices = port::count_of(body, TopAbs_VERTEX);
  for (const double r : {2.5, 2.9, 3.1}) {
    const TopoDS_Shape result = port::rounded(body, edges, r);
    CHECK(!result.IsNull());
    if (result.IsNull()) {
      continue;
    }
    const double added    = port::volume_of(result) - port::volume_of(body);
    const double expected = added_volume(r);
    const double contact  = kTop + std::sqrt(r * r - (r - kWidth) * (r - kWidth));
    const auto   at0      = wall_edges_at(result, kY0);
    const auto   at1      = wall_edges_at(result, kY1);
    std::printf("the ledge's top edge rounded with %.1f: valid %d, faces %+d, edges %+d, vertices %+d, added %.7f "
                "(the section along the ledge %.7f), edges on the wall at its ends %zu and %zu\n",
                r, port::valid(result) ? 1 : 0, port::count_of(result, TopAbs_FACE) - faces,
                port::count_of(result, TopAbs_EDGE) - edges_n, port::count_of(result, TopAbs_VERTEX) - vertices, added,
                expected, at0.size(), at1.size());
    CHECK(port::valid(result));
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(port::count_of(result, TopAbs_FACE) == faces);
    CHECK(port::count_of(result, TopAbs_EDGE) == edges_n);
    CHECK(port::count_of(result, TopAbs_VERTEX) == vertices);
    CHECK(test::near(added, expected, 1e-4));
    // One edge at each end, from the floor up to the rounding's contact.
    for (const auto& at : {at0, at1}) {
      CHECK(at.size() == 1);
      if (at.size() == 1) {
        CHECK(test::near(at[0].first, kFloor, 1e-6));
        CHECK(test::near(at[0].second, contact, 1e-5));
      }
    }
  }
}

MITCAD_PORT_TEST("5082", test_ledge_end_edges_whole);

} // namespace
