// SPDX-License-Identifier: MIT
// Port patch 3798: a contour stops at a vertex given to
// StopChainsAtVanishingEnds, also where the next edge continues it
// tangentially, and a contour that comes round to its start at such a
// vertex is open there, not closed: a variable rounding whose radius is
// zero at that vertex vanishes there in a point (mitcad#3798).
//
// An oval boss: half circles of radius 5 about (0, 0) and (20, 0) joined
// by lines 20 long, 10 high; its top rim is one tangent loop of four edges.
// The radius sin^2(pi u) of the fraction u of the contour's length, 0 at
// both ends and 1 half way, given at sixteenths of each edge:
// - the rim's half circle at x < 0, stopped at both its ends: a contour of
//   one edge, a valid solid of seven faces, the half circle's ends on it;
// - the whole rim stopped at (0, 5, 10): an open contour of four edges from
//   that vertex round to it, a valid solid of ten faces, the vertex on it;
// - without the option the rim is one closed, periodic contour, whose walk
//   cannot pass the point of zero radius: no result, as before.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Map.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

TopoDS_Shape oval_boss() {
  const gp_Pnt a(0, 5, 0), b(0, -5, 0), c(20, -5, 0), d(20, 5, 0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(a, gp_Pnt(-5, 0, 0), b).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(b, c).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(c, gp_Pnt(25, 0, 0), d).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(d, a).Edge());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 10)).Shape();
}

TopoDS_Edge half_circle(const TopoDS_Shape& body) {
  const std::vector<TopoDS_Edge> edges =
    port::edges_where(body, [](const gp_Pnt& m) { return m.Distance(gp_Pnt(-5, 0, 10)) < 1e-6; });
  return edges.size() == 1 ? edges.front() : TopoDS_Edge();
}

TopoDS_Vertex vertex_at(const TopoDS_Shape& body, const gp_Pnt& p) {
  for (TopExp_Explorer it(body, TopAbs_VERTEX); it.More(); it.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(it.Current())).Distance(p) < 1e-6) {
      return TopoDS::Vertex(it.Current());
    }
  }
  return TopoDS_Vertex();
}

bool on(const TopoDS_Shape& shape, const gp_Pnt& p) {
  BRepClass3d_SolidClassifier classifier(shape, p, 1e-6);
  return classifier.State() == TopAbs_ON;
}

// The edge rounded sin^2(pi u) along its contour, stopped at `stops`;
// `edges` and `periodic` the contour's. Null when it fails.
TopoDS_Shape rounded(const TopoDS_Shape& body, const TopoDS_Edge& edge,
                     const NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& stops, int* edges, bool* periodic) {
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  given.Add(edge);
  BRepFilletAPI_MakeFillet fillet(body);
  fillet.StopChainsAtTurns(given);
  if (!stops.IsEmpty()) {
    fillet.StopChainsAtVanishingEnds(stops);
  }
  fillet.Add(0.0, edge);
  *edges = fillet.NbContours() == 1 ? fillet.NbEdges(1) : -1;
  *periodic = fillet.NbContours() == 1 && fillet.ClosedAndTangent(1);
  if (*edges < 1) {
    return TopoDS_Shape();
  }
  // Each edge's share of the contour's length, in its order along it.
  std::vector<double> lengths;
  double total = 0.0;
  for (int j = 1; j <= *edges; ++j) {
    lengths.push_back(GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(fillet.Edge(1, j))));
    total += lengths.back();
  }
  constexpr int kSamples = 16;
  double from = 0.0;
  for (int j = 1; j <= *edges; ++j) {
    NCollection_Array1<gp_Pnt2d> radii(1, kSamples + 1);
    for (int k = 0; k <= kSamples; ++k) {
      const double t = static_cast<double>(k) / kSamples;
      const double u = (from + t * lengths[static_cast<std::size_t>(j - 1)]) / total;
      const double s = std::sin(kPi * u);
      radii(k + 1) = gp_Pnt2d(t, k == 0 && j == 1 ? 0.0 : (k == kSamples && j == *edges ? 0.0 : s * s));
    }
    fillet.SetRadius(radii, 1, j);
    from += lengths[static_cast<std::size_t>(j - 1)];
  }
  return port::built(fillet, "fillet");
}

// What the rounding takes off the boss, within `most` of `expected` mm3 (of
// the whole boss's 2785.4 the first test's rounding takes a two thousandth).
void check_taken(const char* what, const TopoDS_Shape& body, const TopoDS_Shape& result, double expected,
                 double most) {
  const double taken = port::volume_of(body) - port::volume_of(result);
  std::printf("%s: %.6f mm3 taken away, expected %.2f\n", what, taken, expected);
  CHECK(std::abs(taken - expected) <= most);
}

void test_half_circle_alone_vanishes_at_its_ends() {
  const TopoDS_Shape body = oval_boss();
  const TopoDS_Edge  edge = half_circle(body);
  CHECK(!edge.IsNull());
  if (edge.IsNull()) {
    return;
  }
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> stops;
  stops.Add(TopExp::FirstVertex(edge));
  stops.Add(TopExp::LastVertex(edge));
  int                edges    = 0;
  bool               periodic = true;
  const TopoDS_Shape result   = rounded(body, edge, stops, &edges, &periodic);
  CHECK(edges == 1 && !periodic);
  CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
  if (!port::valid(result)) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_FACE) == 7);
  // (The integral of the sections along the half circle gives 1.22, the OCCT
  // lab's rounding took 1.38: both lie inside, a radius a tenth off does not.)
  check_taken("the half circle", body, result, 1.30, 0.12);
  CHECK(on(result, gp_Pnt(0, 5, 10)) && on(result, gp_Pnt(0, -5, 10)));
}

void test_whole_rim_open_at_its_zero() {
  const TopoDS_Shape  body  = oval_boss();
  const TopoDS_Edge   edge  = half_circle(body);
  const TopoDS_Vertex start = vertex_at(body, gp_Pnt(0, 5, 10));
  CHECK(!edge.IsNull() && !start.IsNull());
  if (edge.IsNull() || start.IsNull()) {
    return;
  }
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> stops;
  stops.Add(start);
  int                edges    = 0;
  bool               periodic = true;
  const TopoDS_Shape result   = rounded(body, edge, stops, &edges, &periodic);
  CHECK(edges == 4 && !periodic);
  CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
  if (!port::valid(result)) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_FACE) == 10);
  // (The integral of the sections along the rim: 5.64; the OCCT lab's 5.61.)
  check_taken("the whole rim", body, result, 5.64, 0.06);
  CHECK(on(result, gp_Pnt(0, 5, 10)));
}

void test_without_the_option_the_rim_is_closed() {
  const TopoDS_Shape body = oval_boss();
  const TopoDS_Edge  edge = half_circle(body);
  if (edge.IsNull()) {
    CHECK(false);
    return;
  }
  int  edges    = 0;
  bool periodic = false;
  rounded(body, edge, NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>(), &edges, &periodic);
  CHECK(edges == 4 && periodic);
}

} // namespace

MITCAD_PORT_TEST("3798", test_half_circle_alone_vanishes_at_its_ends);
MITCAD_PORT_TEST("3798", test_whole_rim_open_at_its_zero);
MITCAD_PORT_TEST("3798", test_without_the_option_the_rim_is_closed);
