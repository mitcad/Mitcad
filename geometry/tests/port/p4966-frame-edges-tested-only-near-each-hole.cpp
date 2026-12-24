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
// The bound is a ratio, not a wall-clock limit (as 0120's): 100 holes of
// 256 edges, checked once in a frame of 1 000 edges and once in a frame of
// 4. Both faces have the same holes, whose edges' boxes are made and listed
// once for each check, so that work and the load of the machine cancel out
// of the ratio; what is left is what the frame's edges cost. With the patch
// that is a comparison of each with each hole's box, 100 000 comparisons
// beside the work of the 25 600 hole edges: a ratio of 1 to 2. Without it
// each frame edge is tested with every hole edge, 25.6 million pairs of
// some 150 ns (docs/opencascade-patch-tests.md, 4966) against 0.1 million,
// seconds against about 0.1 s: a ratio far over the limit of 4.
// (Until port patch 6127 the control was the same frame round holes of 16
// edges. The work of the hole edges is 16 times as much with 256, and only
// the p-curves of the frame's edges, looked up for each hole, hid that.
// 6127 compares the boxes first: the ratio was then 5.2 on Windows, with
// nothing slower than before.)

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
constexpr int kPlainFrameEdges = 4; // the control's, one a side
constexpr int kHolesX = 10;
constexpr int kHolesY = 10;
constexpr double kPitch = 10.0;
constexpr double kRadius = 3.5;

// A 100 x 100 frame of `frame_edges` segments round kHolesX x kHolesY holes,
// each a polygon of `sides` edges; the hole at `moved` (its index) is
// centred at (moved_x, moved_y) instead. The edges' curves on the plane
// stored, as MitCad's profiles store them.
TopoDS_Face frame_round_holes(int sides, int frame_edges = kFrameEdges, int moved = -1, double moved_x = 0.0,
                              double moved_y = 0.0) {
  const double size = kPitch * kHolesX;
  const double corners[5][2] = {{0, 0}, {size, 0}, {size, size}, {0, size}, {0, 0}};
  BRepBuilderAPI_MakePolygon frame;
  const int per_side = frame_edges / 4;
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

// The bound: the holes in a frame of 1 000 edges are checked within four
// times the time of the same holes in a frame of 4 edges.
void test_frame_edges_tested_only_near_each_hole() {
  constexpr int kSides = 256;
  const TopoDS_Face plain = frame_round_holes(kSides, kPlainFrameEdges);
  const TopoDS_Face dense = frame_round_holes(kSides);
  CHECK(port::count_of(plain, TopAbs_WIRE) == kHolesX * kHolesY + 1);
  CHECK(port::count_of(plain, TopAbs_EDGE) == kPlainFrameEdges + kHolesX * kHolesY * kSides);
  CHECK(port::count_of(dense, TopAbs_EDGE) == kFrameEdges + kHolesX * kHolesY * kSides);
  // The shortest of five interleaved runs of each, so that a burst of
  // load on one run does not decide the ratio.
  double plain_seconds = 1e300;
  double dense_seconds = 1e300;
  for (int round = 0; round < 5; ++round) {
    double seconds = 0.0;
    CHECK(crossing(plain, seconds) == BRepCheck_NoError);
    plain_seconds = std::min(plain_seconds, seconds);
    CHECK(crossing(dense, seconds) == BRepCheck_NoError);
    dense_seconds = std::min(dense_seconds, seconds);
  }
  const double ratio = dense_seconds / plain_seconds;
  std::printf("crossing check of %d holes of %d edges: %.3f s in a frame of %d edges, "
              "%.3f s in a frame of %d, ratio %.2f\n",
              kHolesX * kHolesY, kSides, plain_seconds, kPlainFrameEdges, dense_seconds, kFrameEdges, ratio);
  CHECK(ratio < 4.0);
}

// The statuses: a hole moved across the frame's side, and one moved across
// its neighbour, still cross; the face as drawn is valid as a whole.
void test_a_hole_across_the_frame_still_crosses_it() {
  double seconds = 0.0;
  CHECK(crossing(frame_round_holes(64, kFrameEdges, 0, 1.0, 5.0), seconds) == BRepCheck_IntersectingWires);
  CHECK(crossing(frame_round_holes(64, kFrameEdges, 0, 5.0, 12.0), seconds) == BRepCheck_IntersectingWires);
  CHECK(port::valid(frame_round_holes(64)));
}

} // namespace

MITCAD_PORT_TEST("4966", test_frame_edges_tested_only_near_each_hole);
MITCAD_PORT_TEST("4966", test_a_hole_across_the_frame_still_crosses_it);
