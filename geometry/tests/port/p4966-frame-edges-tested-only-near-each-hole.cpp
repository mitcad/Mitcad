// SPDX-License-Identifier: MIT
// Port patch 4966: BRepCheck_Face's check that a face's wires do not cross
// (IntersectWires) tests an edge of one wire against the edges of another
// only where the edge's box meets the other wire's box. A hole lies inside
// the outer wire's box, so every edge of the outer wire was tested with
// every edge of every hole, each pair's p-curve looked up before the edge
// boxes were compared: a dense drawing's profile (a frame of 2 371 edges
// round 202 rings of about 110) took 7 s to check. The statuses are
// unchanged: test_a_hole_across_the_frame_still_crosses it.
//
// The bound is a ratio, not a wall-clock limit (as 0120's): a frame of
// 1 000 edges round 100 holes, checked once with holes of 16 edges and
// once with holes of 256. Without the patch the check tests every frame
// edge with every hole edge, so it takes about 16 times as long with the
// larger holes; with it each frame edge is compared with each hole's box
// only, whatever the hole's edges, and the two take about as long. Both
// faces share every other cost of the check, so the load of the machine
// cancels out of the ratio. The limit 4 leaves a margin of about 2.5 on
// the patched side (a ratio of about 1.5) and 4 on the unpatched side.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Face.hxx>
#include <BRepLib.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pln.hxx>

#include "port_test.hpp"

namespace {

constexpr int kFrameEdges = 1000; // 250 a side
constexpr int kHolesX = 10;
constexpr int kHolesY = 10;
constexpr double kPitch = 10.0;
constexpr double kRadius = 3.5;

// A 100 x 100 frame of kFrameEdges segments round kHolesX x kHolesY holes,
// each a polygon of `sides` edges; the hole at `moved` (its index) is
// centred at (moved_x, moved_y) instead. The edges' curves on the plane
// stored, as MitCad's profiles store them.
TopoDS_Face frame_round_holes(int sides, int moved = -1, double moved_x = 0.0, double moved_y = 0.0) {
  const double size = kPitch * kHolesX;
  const double corners[5][2] = {{0, 0}, {size, 0}, {size, size}, {0, size}, {0, 0}};
  BRepBuilderAPI_MakePolygon frame;
  const int per_side = kFrameEdges / 4;
  for (int side = 0; side < 4; ++side) {
    for (int k = 0; k < per_side; ++k) {
      const double t = static_cast<double>(k) / per_side;
      frame.Add(gp_Pnt(corners[side][0] + t * (corners[side + 1][0] - corners[side][0]),
                       corners[side][1] + t * (corners[side + 1][1] - corners[side][1]), 0.0));
    }
  }
  frame.Close();
  BRepBuilderAPI_MakeFace face(gp_Pln(), frame.Wire());
  int index = 0;
  for (int i = 0; i < kHolesX; ++i) {
    for (int j = 0; j < kHolesY; ++j, ++index) {
      double cx = kPitch * (i + 0.5);
      double cy = kPitch * (j + 0.5);
      if (index == moved) {
        cx = moved_x;
        cy = moved_y;
      }
      BRepBuilderAPI_MakePolygon hole;
      for (int k = 0; k < sides; ++k) {
        const double a = 2.0 * test::kPi * k / sides;
        hole.Add(gp_Pnt(cx + kRadius * std::cos(a), cy + kRadius * std::sin(a), 0.0));
      }
      hole.Close();
      face.Add(TopoDS::Wire(hole.Wire().Reversed()));
    }
  }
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

// The bound: the frame round holes of 256 edges is checked within four
// times the time of the same frame round holes of 16 edges (about 1.5 with
// the patch, about 16 without it).
void test_frame_edges_tested_only_near_each_hole() {
  const TopoDS_Face small = frame_round_holes(16);
  const TopoDS_Face large = frame_round_holes(256);
  CHECK(port::count_of(small, TopAbs_WIRE) == kHolesX * kHolesY + 1);
  CHECK(port::count_of(large, TopAbs_EDGE) == kFrameEdges + kHolesX * kHolesY * 256);
  // The shortest of three interleaved runs of each, so that a burst of
  // load on one run does not decide the ratio.
  double small_seconds = 1e300;
  double large_seconds = 1e300;
  for (int round = 0; round < 3; ++round) {
    double seconds = 0.0;
    CHECK(crossing(small, seconds) == BRepCheck_NoError);
    small_seconds = std::min(small_seconds, seconds);
    CHECK(crossing(large, seconds) == BRepCheck_NoError);
    large_seconds = std::min(large_seconds, seconds);
  }
  const double ratio = large_seconds / small_seconds;
  std::printf("crossing check of a frame of %d edges round %d holes: %.3f s with holes of 16 edges, "
              "%.3f s with holes of 256, ratio %.2f\n",
              kFrameEdges, kHolesX * kHolesY, small_seconds, large_seconds, ratio);
  CHECK(ratio < 4.0);
}

// The statuses: a hole moved across the frame's side, and one moved across
// its neighbour, still cross; the face as drawn is valid as a whole.
void test_a_hole_across_the_frame_still_crosses_it() {
  double seconds = 0.0;
  CHECK(crossing(frame_round_holes(64, 0, 1.0, 5.0), seconds) == BRepCheck_IntersectingWires);
  CHECK(crossing(frame_round_holes(64, 0, 5.0, 12.0), seconds) == BRepCheck_IntersectingWires);
  CHECK(port::valid(frame_round_holes(64)));
}

} // namespace

MITCAD_PORT_TEST("4966", test_frame_edges_tested_only_near_each_hole);
MITCAD_PORT_TEST("4966", test_a_hole_across_the_frame_still_crosses_it);
