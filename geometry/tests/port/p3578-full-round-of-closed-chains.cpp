// SPDX-License-Identifier: MIT
// Port patch 3578: a full round of closed chains of lines and arcs
// (mitcad#3578, the reported design of GitHub mitcad/Mitcad#1156).
//
// A plate 40 thick whose outline is a closed tangent chain of lines and
// arcs, its top and bottom outlines rounded with 20, half the thickness:
// the two roundings take the side faces away face by face and meet in one
// line all round, at mid height. OCCT computes every blend right (0153's
// ride: the bottom rounding rides on the top one's contact line on each
// side face), but where the ride's SurfData end at a junction of the
// stripes' pieces (the side's line meeting its arc), not at an end of a
// stripe, each stripe kept its own point there: the shell came out open
// along the meeting line (an invalid solid of the right faces), and MitCad
// built the rounding 0.1 % smaller.
//
// With OCCT's fillet alone:
// - the stadium: straight runs of 150 at y = -45 and 45 joined by half
//   circles of 45 about (-75, 0) and (75, 0), from z = -20 to 20;
// - a box 150 x 90 x 40 whose upright edges are rounded with 20 first, so
//   that its corners' tori close to a point (the rounded rectangle's core
//   has sharp corners): the corners are quarter balls.
// Each is one valid closed solid (every edge between two faces), its faces
// the two flat ones and the roundings only (no face of the side left), its
// volume the core's prism plus the half disc of 20 swept along the core's
// outline (Pappus: along an arc of the core of radius c the half disc's
// centroid lies at c + 80 / (3 pi)): within 1e-6 relative. Before the patch
// both were invalid. The boundary, the same before and after: rounded with
// 19.98 (a strip 0.04 high of each side face left), valid.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GC_MakeSegment.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

constexpr double kRadius = 20.0; // half the thickness

// The volume of a plate 2 r thick whose core (the outline moved in by r)
// has area `core_area`, straight sides of total length `straight` and arcs
// of radius c turning once round in all, its outline rounded with r all
// round on both sides (a full round).
double full_round_volume(double core_area, double straight, double c, double r) {
  const double half_disc = kPi * r * r / 2.0;
  return core_area * 2.0 * r + straight * half_disc + 2.0 * kPi * (c + 4.0 * r / (3.0 * kPi)) * half_disc;
}

// The stadium plate, from z = -20 to 20.
TopoDS_Shape stadium() {
  const gp_Pnt a(-75, -45, -20), b(75, -45, -20), c(75, 45, -20), d(-75, 45, -20);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeSegment(a, b).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(b, gp_Pnt(120, 0, -20), c).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeSegment(c, d).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(d, gp_Pnt(-120, 0, -20), a).Value()).Edge());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 2.0 * kRadius)).Shape();
}

// The box 150 x 90 x 40 from z = -20, its upright edges rounded with 20.
TopoDS_Shape rounded_rectangle() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, -20), 150.0, 90.0, 40.0).Shape();
  const std::vector<TopoDS_Edge> upright =
      port::edges_where(box, [](const gp_Pnt& p) { return std::abs(p.Z()) < 1e-7; });
  return port::rounded(box, upright, kRadius);
}

// The edges of the outlines at z = -20 and z = 20.
std::vector<TopoDS_Edge> outlines(const TopoDS_Shape& shape) {
  return port::edges_where(shape, [](const gp_Pnt& p) { return std::abs(std::abs(p.Z()) - kRadius) < 1e-7; });
}

// Every edge of the shape between two faces (a seam: one face twice).
bool closed(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    if (!BRep_Tool::Degenerated(TopoDS::Edge(faces.FindKey(i))) && faces(i).Extent() < 2) {
      return false;
    }
  }
  return true;
}

// The number of planar faces that are not the flat top or bottom (a side
// face, or a strip of one, left).
int sides_left(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if (surface.GetType() == GeomAbs_Plane && !surface.Plane().Axis().Direction().IsParallel(gp::DZ(), 1e-9)) {
      ++n;
    }
  }
  return n;
}

void check_full_round(const char* what, const TopoDS_Shape& body, double expected, int faces) {
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = outlines(body);
  // (An outline edge for each rounding face: the faces less the two flat ones.)
  CHECK(static_cast<int>(edges.size()) == faces - 2);
  const TopoDS_Shape result = port::rounded(body, edges, kRadius);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  const double volume = port::volume_of(result);
  std::printf("%s rounded with %g: valid %d, closed %d, %d faces, volume %.9f (exact %.9f)\n", what, kRadius,
              port::valid(result) ? 1 : 0, closed(result) ? 1 : 0, port::count_of(result, TopAbs_FACE), volume,
              expected);
  CHECK(port::valid(result));
  CHECK(closed(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == faces);
  CHECK(sides_left(result) == 0);
  CHECK(test::near(volume, expected, 1e-6));
  // The boundary: 0.1 % smaller, a strip of each side face left.
  const TopoDS_Shape smaller = port::rounded(body, edges, kRadius * (1.0 - 1.0e-3));
  CHECK(port::valid(smaller));
}

void test_stadium_full_round() {
  // The core: straight runs of 150 joined by half circles of 25.
  const double c = 45.0 - kRadius;
  const double core = 150.0 * 2.0 * c + kPi * c * c;
  // Two flat faces, a cylinder and a torus above and below each side face.
  check_full_round("the stadium", stadium(), full_round_volume(core, 300.0, c, kRadius), 10);
}

void test_rounded_rectangle_full_round() {
  // The core: a rectangle 110 x 50 with sharp corners (c = 0).
  const double core = 110.0 * 50.0;
  // Two flat faces, a cylinder and a torus closed to a point (a quarter
  // ball) above and below each side face and corner.
  check_full_round("the rounded rectangle", rounded_rectangle(), full_round_volume(core, 320.0, 0.0, kRadius), 18);
}

MITCAD_PORT_TEST("3578", test_stadium_full_round);
MITCAD_PORT_TEST("3578", test_rounded_rectangle_full_round);

} // namespace
