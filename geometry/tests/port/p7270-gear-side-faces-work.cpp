// SPDX-License-Identifier: MIT
// Port patch 7270: many contours on one face without repeated work
// (mitcad#7270): every edge of both side faces of the spur gear of
// spur_gear.hpp (410 edges, 138 contours) rounded with 0.75 and bevelled
// with 0.4 as MitCad does, what cli.fillet_gear_side_faces and
// cli.chamfer_gear_side_faces build.
//
// Checks: the same faces and volume as without the patch (the OCCT lab's
// case 5400-gear-both-side-faces-seconds: 617 faces and 19203.4045 rounded,
// 617 faces and 19231.2946 bevelled), each a valid body, and a bound on the
// work that grew with the contours times the edges of their side face, or
// with the pairs of contours (ChFi3d_Builder::ThreadWorkCounts): the edges
// projected on, the contacts compared or intersected, and the classifiers and
// arc polygons made. In the lab, for the 410 edges: 1052 and 1100 of 342338
// edges asked about, 10401 and 10075 of 299202 pairs, and 347 made for 1364
// and 1568 asked. A face's classifier made again for each contour, or a
// projection before the boxes, breaks a bound.

#include <chrono>
#include <cmath>
#include <cstddef>
#include <vector>

#include <ChFi3d_Builder.hxx>
#include <NCollection_Map.hxx>

#include "port_test.hpp"
#include "spur_gear.hpp"

namespace {

constexpr double kRadius = 0.75;
constexpr double kBevel  = 0.4;
// The volumes move by some 1e-5 of them with the body's construction, the
// edges' order and the build of OCCT (p5380).
constexpr double kVolumeTolerance = 2.0e-5;
// The work allowed for each edge rounded: edges of the face projected on (2.7
// in the lab), pairs of contacts compared (25: mostly the tips, whose contacts
// lie on one circle).
constexpr std::size_t kEdgesNearPerEdge = 6;
constexpr std::size_t kPairsNearPerEdge = 50;
// The gear's faces: each gets one classifier and one set of arc polygons at
// most for each tolerance asked with (347 for 207 faces in the lab).
constexpr std::size_t kGearFaces = 207;

using EdgeSet = NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>;

EdgeSet set_of(const std::vector<TopoDS_Edge>& edges) {
  EdgeSet given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  return given;
}

// Every edge of the gear's two side faces.
std::vector<TopoDS_Edge> side_edges(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z()) < 1.0e-6 || std::abs(p.Z() - port::spur_gear::kWidth) < 1.0e-6;
  });
}

double seconds_since(const std::chrono::steady_clock::time_point& start) {
  return std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
}

void check_result(const TopoDS_Shape& result, double volume) {
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == 617);
  CHECK_NEAR_TOL(port::volume_of(result), volume, kVolumeTolerance);
}

// The work of the last build on this thread, bounded by the edges and the
// faces; what was asked for grows with the contours times those.
void check_work(const char* what, double seconds, std::size_t edges) {
  const ChFi3d_Builder::WorkCounts& work = ChFi3d_Builder::ThreadWorkCounts();
  std::printf("%s in %.2f s: contacts against edges %zu, projected %zu; contacts against contacts %zu, near %zu; "
              "classifiers and polygons asked %zu, made %zu\n",
              what, seconds, work.EdgesAsked, work.EdgesNear, work.PairsAsked, work.PairsNear, work.FacesAsked,
              work.FacesMade);
  // (Asked at all: the counts are this build's.)
  CHECK(work.EdgesAsked > 100 * edges);
  CHECK(work.PairsAsked > 100 * edges);
  CHECK(work.FacesAsked > 3 * kGearFaces);
  CHECK(work.EdgesNear < kEdgesNearPerEdge * edges);
  CHECK(work.PairsNear < kPairsNearPerEdge * edges);
  CHECK(work.FacesMade < 2 * kGearFaces);
}

void test_gear_side_faces_rounded() {
  const TopoDS_Shape body = port::spur_gear::gear();
  const std::vector<TopoDS_Edge> edges = side_edges(body);
  CHECK(edges.size() == 410);
  const EdgeSet given = set_of(edges);
  BRepFilletAPI_MakeFillet maker(body);
  maker.SetParams(1.0e-2, 1.0e-4, 1.0e-5, 1.0e-4, 1.0e-5, 1.0e-3);
  maker.StopChainsAtTurns(given);
  maker.StopChainsAtEndsOf(given);
  for (const TopoDS_Edge& edge : edges) {
    if (maker.Contour(edge) == 0) {
      maker.Add(kRadius, edge);
    }
  }
  maker.CarryChainsAcrossNotches();
  CHECK(maker.NbContours() == 138);
  ChFi3d_Builder::ThreadWorkCounts() = ChFi3d_Builder::WorkCounts();
  const auto         start  = std::chrono::steady_clock::now();
  const TopoDS_Shape result = port::built(maker, "fillet");
  check_work("410 edges rounded", seconds_since(start), edges.size());
  check_result(result, 19203.4045);
}

void test_gear_side_faces_bevelled() {
  const TopoDS_Shape body = port::spur_gear::gear();
  const std::vector<TopoDS_Edge> edges = side_edges(body);
  CHECK(edges.size() == 410);
  const EdgeSet given = set_of(edges);
  BRepFilletAPI_MakeChamfer maker(body);
  maker.SetTangentEdges(true);
  maker.StopChainsAtTurns(given);
  maker.StopChainsAtEndsOf(given);
  for (const TopoDS_Edge& edge : edges) {
    if (maker.Contour(edge) == 0) {
      maker.Add(kBevel, edge);
    }
  }
  CHECK(maker.NbContours() == 138);
  ChFi3d_Builder::ThreadWorkCounts() = ChFi3d_Builder::WorkCounts();
  const auto         start  = std::chrono::steady_clock::now();
  const TopoDS_Shape result = port::built(maker, "chamfer");
  check_work("410 edges bevelled", seconds_since(start), edges.size());
  check_result(result, 19231.2946);
}

} // namespace

MITCAD_PORT_TEST("7270", test_gear_side_faces_rounded);
MITCAD_PORT_TEST("7270", test_gear_side_faces_bevelled);
