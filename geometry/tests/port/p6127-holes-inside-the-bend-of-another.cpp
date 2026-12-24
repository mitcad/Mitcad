// SPDX-License-Identifier: MIT
// Port patch 6127: BRepCheck_Face's check that a face's wires do not cross
// (IntersectWires) lists, for each pair of wires, the second wire's edges
// near the first wire once, and compares two edges' boxes before it looks
// up their p-curves. Since patch 4966 an edge of the first wire outside the
// second wire's box was passed by; inside it, it was tested with every edge
// of the second wire: the top face of a plate round a dense nested
// drawing's regions made 13 million such pairs. The statuses are unchanged:
// test_a_hole_across_the_bend_still_crosses_it.
//
// The bound is a ratio, not a wall-clock limit (as 4966's): 100 holes in
// the bend of a U-shaped hole, whose box holds them all, against the same
// holes beside a straight hole of as many edges. Without the patch the U's
// check tests each of the holes' 12 800 edges with each of its 960; with it
// each hole finds none of the U's edges near it, and the two faces, which
// share every other cost of the check, take about as long.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Face.hxx>
#include <BRepLib.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr int kHolesX = 10;
constexpr int kHolesY = 10;
constexpr double kPitch = 10.0;
constexpr double kRadius = 3.5;
constexpr int kLongHoleEdges = 960;

// The closed polygon through the corners, each side cut into as many edges
// as make `edges` in all.
TopoDS_Wire outline(const std::vector<gp_Pnt>& corners, int edges) {
  const int per_side = edges / static_cast<int>(corners.size());
  BRepBuilderAPI_MakePolygon polygon;
  for (std::size_t c = 0; c < corners.size(); ++c) {
    const gp_XYZ from = corners[c].XYZ();
    const gp_XYZ to = corners[(c + 1) % corners.size()].XYZ();
    for (int k = 0; k < per_side; ++k) {
      polygon.Add(gp_Pnt(from + (to - from) * (static_cast<double>(k) / per_side)));
    }
  }
  polygon.Close();
  return polygon.Wire();
}

// A plate with 10 x 10 polygonal holes of `sides` edges, then a hole of
// kLongHoleEdges edges: bent round the others like a U, 4 wide, or straight
// beside them. The hole at `moved` (its index) is centred at (moved_x,
// moved_y) instead. The edges' curves on the plane stored, as MitCad's
// profiles store them.
TopoDS_Face plate(int sides, bool bent, int moved = -1, double moved_x = 0.0, double moved_y = 0.0) {
  BRepBuilderAPI_MakeFace face(
      gp_Pln(), outline({gp_Pnt(-20, -20, 0), gp_Pnt(150, -20, 0), gp_Pnt(150, 130, 0), gp_Pnt(-20, 130, 0)}, 4));
  int index = 0;
  for (int i = 0; i < kHolesX; ++i) {
    for (int j = 0; j < kHolesY; ++j, ++index) {
      const double cx = index == moved ? moved_x : kPitch * (i + 0.5);
      const double cy = index == moved ? moved_y : kPitch * (j + 0.5);
      BRepBuilderAPI_MakePolygon hole;
      for (int k = 0; k < sides; ++k) {
        const double a = 2.0 * test::kPi * k / sides;
        hole.Add(gp_Pnt(cx + kRadius * std::cos(a), cy + kRadius * std::sin(a), 0.0));
      }
      hole.Close();
      face.Add(TopoDS::Wire(hole.Wire().Reversed()));
    }
  }
  const TopoDS_Wire long_hole =
      bent ? outline({gp_Pnt(-10, 110, 0), gp_Pnt(-10, -10, 0), gp_Pnt(110, -10, 0), gp_Pnt(110, 110, 0),
                      gp_Pnt(106, 110, 0), gp_Pnt(106, -6, 0), gp_Pnt(-6, -6, 0), gp_Pnt(-6, 110, 0)},
                     kLongHoleEdges)
           : outline({gp_Pnt(130, -10, 0), gp_Pnt(134, -10, 0), gp_Pnt(134, 110, 0), gp_Pnt(130, 110, 0)},
                     kLongHoleEdges);
  face.Add(TopoDS::Wire(long_hole.Reversed()));
  CHECK(face.IsDone());
  const TopoDS_Face result = face.Face();
  for (TopExp_Explorer edges(result, TopAbs_EDGE); edges.More(); edges.Next()) {
    BRepLib::BuildPCurveForEdgeOnPlane(TopoDS::Edge(edges.Current()), result);
  }
  return result;
}

// The check's status of how the face's wires cross, and its seconds.
BRepCheck_Status crossing(const TopoDS_Face& face, double& seconds) {
  const occ::handle<BRepCheck_Face> check = new BRepCheck_Face(face);
  const auto start = std::chrono::steady_clock::now();
  const BRepCheck_Status status = check->IntersectWires();
  seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  return status;
}

// The bound: the plate with the bent hole is checked within four times the
// time of the plate with the straight one.
void test_edges_in_a_bends_box_not_tested_with_the_whole_bend() {
  constexpr int kSides = 128;
  const TopoDS_Face bent = plate(kSides, true);
  const TopoDS_Face straight = plate(kSides, false);
  const int edges = 4 + kHolesX * kHolesY * kSides + kLongHoleEdges;
  CHECK(port::count_of(bent, TopAbs_WIRE) == kHolesX * kHolesY + 2);
  CHECK(port::count_of(bent, TopAbs_EDGE) == edges);
  CHECK(port::count_of(straight, TopAbs_EDGE) == edges);
  // The shortest of three interleaved runs of each, so that a burst of
  // load on one run does not decide the ratio.
  double bent_seconds = 1e300;
  double straight_seconds = 1e300;
  for (int round = 0; round < 3; ++round) {
    double seconds = 0.0;
    CHECK(crossing(straight, seconds) == BRepCheck_NoError);
    straight_seconds = std::min(straight_seconds, seconds);
    CHECK(crossing(bent, seconds) == BRepCheck_NoError);
    bent_seconds = std::min(bent_seconds, seconds);
  }
  const double ratio = bent_seconds / straight_seconds;
  std::printf("crossing check of %d holes of %d edges: %.3f s beside a straight hole of %d edges, "
              "%.3f s in the bend of one, ratio %.2f\n",
              kHolesX * kHolesY, kSides, straight_seconds, kLongHoleEdges, bent_seconds, ratio);
  CHECK(ratio < 4.0);
}

// The statuses: a hole moved across the bend's inner wall, and one moved
// across its neighbour, still cross; the plate as drawn is valid as a whole.
void test_a_hole_across_the_bend_still_crosses_it() {
  double seconds = 0.0;
  CHECK(crossing(plate(32, true, 0, -5.0, 55.0), seconds) == BRepCheck_IntersectingWires);
  CHECK(crossing(plate(32, true, 0, 5.0, 12.0), seconds) == BRepCheck_IntersectingWires);
  CHECK(port::valid(plate(32, true)));
}

} // namespace

MITCAD_PORT_TEST("6127", test_edges_in_a_bends_box_not_tested_with_the_whole_bend);
MITCAD_PORT_TEST("6127", test_a_hole_across_the_bend_still_crosses_it);
