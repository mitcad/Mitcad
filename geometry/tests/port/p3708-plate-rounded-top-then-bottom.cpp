// SPDX-License-Identifier: MIT
// Port patch 3708: a plate's top outline rounded with half its thickness,
// then its bottom outline with the same radius, where the outline's
// corners are arcs of that radius (mitcad#3708, a reported design: a
// 60 degree wedge).
//
// The first rounding leaves each side face half the thickness high below
// it. The second takes those faces away and meets the first at mid height:
// along the outline's lines and its larger arc the kernel's analytic
// pieces do it (0014's contact along a face edge), and at each corner the
// ball stands still (ChFi3d_StandingBall, mitcad#1427) while its contact
// sweeps round the corner face, a cylinder of its radius, along that
// face's top edge, where the first rounding's ball piece of the same
// sphere meets it. The kernel took no such sweep (it lies ON the corner
// face's boundary, not inside it), and the walk over the corner failed
// ("Path failed", error status 2); MitCad built the rounding 0.1 % smaller.
//
// With OCCT's fillet alone, each body's top outline rounded first, then
// the bottom outline of that result:
// - the wedge: radius 120, its sides at +-30 degrees from the apex, its
//   three corners rounded with 10, from z = 0 to 20, rounded with 10;
// - the same wedge at 0.7 (radius 84, corners 7, 14 thick, rounded with 7);
// - a box 150 x 90 x 20 whose upright edges are rounded with 10 first.
// Each is one valid closed solid with no side face left (no face but the
// two flat ones and the roundings), its volume the full round's: the core's
// prism (the outline moved in by the radius) plus the half disc swept along
// the core's outline (Pappus), within 1e-6 relative, the same as when both
// outlines are rounded in one fillet (port patch 3578). Before the patch the
// second rounding failed.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeSegment.hxx>
#include <Geom_Circle.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

using test::kPi;

// A wedge's corners and its core (the outline moved in by c): the apex's
// rounding's centre on the x axis at 2c (the core's apex), the outer
// corners' centres (cx, +-cy) at R - c from the origin.
struct Wedge {
  double R = 0.0, c = 0.0;
  double t = 0.0;      // the outer corners' contacts on the sides, from the origin
  double cx = 0.0, cy = 0.0;
  double phi = 0.0;    // the outer corners' contacts on the arc, at +-phi
};

Wedge wedge_of(double R, double c) {
  Wedge w;
  w.R = R;
  w.c = c;
  w.t = std::sqrt((R - c) * (R - c) - c * c);
  w.cx = w.t * std::cos(kPi / 6.0) + c * 0.5;
  w.cy = w.t * 0.5 - c * std::cos(kPi / 6.0);
  w.phi = std::atan2(w.cy, w.cx);
  return w;
}

TopoDS_Edge arc(double x, double y, double r, double from, double to) {
  const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(gp_Pnt(x, y, 0), gp::DZ(), gp::DX()), r);
  return BRepBuilderAPI_MakeEdge(circle, from, to).Edge();
}

TopoDS_Edge segment(const gp_Pnt& a, const gp_Pnt& b) {
  return BRepBuilderAPI_MakeEdge(GC_MakeSegment(a, b).Value()).Edge();
}

// The wedge's plate from z = 0 to 2c.
TopoDS_Shape wedge(const Wedge& w) {
  const double c30 = std::cos(kPi / 6.0);
  const double deg = kPi / 180.0;
  // The apex's rounding: its contacts on the sides at c / tan 30.
  const double at = w.c * c30 / 0.5;
  BRepBuilderAPI_MakeWire wire;
  wire.Add(segment(gp_Pnt(at * c30, -at * 0.5, 0), gp_Pnt(w.t * c30, -w.t * 0.5, 0)));
  wire.Add(arc(w.cx, -w.cy, w.c, -120.0 * deg, -w.phi));
  wire.Add(arc(0, 0, w.R, -w.phi, w.phi));
  wire.Add(arc(w.cx, w.cy, w.c, w.phi, 120.0 * deg));
  wire.Add(segment(gp_Pnt(w.t * c30, w.t * 0.5, 0), gp_Pnt(at * c30, at * 0.5, 0)));
  wire.Add(arc(2.0 * w.c, 0, w.c, 120.0 * deg, 240.0 * deg));
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 2.0 * w.c)).Shape();
}

// The full round's volume: the core (a sector of radius R - c between the
// outer corners' centres less the two triangles between its rays and the
// core's sides from (2c, 0)) times 2c, plus the half disc of c swept along
// the core's two sides, its arc, and turned about its three corners (its
// centroid 4c / (3 pi) from them, the arc's turn 2 phi less than a whole
// one).
double wedge_volume(const Wedge& w) {
  const double sector = (w.R - w.c) * (w.R - w.c) * w.phi;
  const double core = sector - 2.0 * (0.5 * 2.0 * w.c * w.cy);
  const double side = std::hypot(w.cx - 2.0 * w.c, w.cy);
  const double half = kPi * w.c * w.c / 2.0;
  const double g = 4.0 * w.c / (3.0 * kPi);
  return core * 2.0 * w.c + 2.0 * side * half + half * (w.R - w.c + g) * 2.0 * w.phi +
         half * g * (2.0 * kPi - 2.0 * w.phi);
}

// The box 150 x 90 x 20, its upright edges rounded with 10.
TopoDS_Shape rounded_rectangle() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 150.0, 90.0, 20.0).Shape();
  const std::vector<TopoDS_Edge> upright =
      port::edges_where(box, [](const gp_Pnt& p) { return std::abs(p.Z() - 10.0) < 1e-7; });
  return port::rounded(box, upright, 10.0);
}

// The edges of the outline at height z.
std::vector<TopoDS_Edge> outline_at(const TopoDS_Shape& shape, double z) {
  std::vector<TopoDS_Edge> edges;
  for (const TopoDS_Edge& edge :
       port::edges_where(shape, [z](const gp_Pnt& p) { return std::abs(p.Z() - z) < 1e-7; })) {
    const BRepAdaptor_Curve curve(edge);
    if (std::abs(curve.Value(curve.FirstParameter()).Z() - z) < 1e-7 &&
        std::abs(curve.Value(curve.LastParameter()).Z() - z) < 1e-7) {
      edges.push_back(edge);
    }
  }
  return edges;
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

// The faces left of the side: planes that are not flat, and cylinders
// about upright axes.
int sides_left(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    if ((surface.GetType() == GeomAbs_Plane && !surface.Plane().Axis().Direction().IsParallel(gp::DZ(), 1e-9)) ||
        (surface.GetType() == GeomAbs_Cylinder && surface.Cylinder().Axis().Direction().IsParallel(gp::DZ(), 1e-9))) {
      ++n;
    }
  }
  return n;
}

void check_top_then_bottom(const char* what, const TopoDS_Shape& body, double r, double expected, int faces) {
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> top = outline_at(body, 2.0 * r);
  const std::vector<TopoDS_Edge> bottom = outline_at(body, 0.0);
  CHECK(static_cast<int>(top.size()) == (faces - 2) / 2);
  CHECK(bottom.size() == top.size());
  // Both outlines in one fillet (3578): the reference.
  std::vector<TopoDS_Edge> both = top;
  both.insert(both.end(), bottom.begin(), bottom.end());
  const TopoDS_Shape once = port::rounded(body, both, r);
  CHECK(!once.IsNull() && port::valid(once));
  if (!once.IsNull()) {
    CHECK(test::near(port::volume_of(once), expected, 1e-6));
  }
  // The top, then the bottom of that result.
  const TopoDS_Shape first = port::rounded(body, top, r);
  CHECK(!first.IsNull() && port::valid(first));
  if (first.IsNull()) {
    return;
  }
  const std::vector<TopoDS_Edge> second_edges = outline_at(first, 0.0);
  CHECK(second_edges.size() == bottom.size());
  const TopoDS_Shape result = port::rounded(first, second_edges, r);
  CHECK(!result.IsNull());
  if (result.IsNull()) {
    return;
  }
  const double volume = port::volume_of(result);
  std::printf("%s, its top rounded with %g, then its bottom: valid %d, closed %d, %d faces, volume %.9f "
              "(exact %.9f)\n",
              what, r, port::valid(result) ? 1 : 0, closed(result) ? 1 : 0, port::count_of(result, TopAbs_FACE),
              volume, expected);
  CHECK(port::valid(result));
  CHECK(closed(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == faces);
  CHECK(sides_left(result) == 0);
  CHECK(test::near(volume, expected, 1e-6));
}

void test_wedge_top_then_bottom() {
  const Wedge w = wedge_of(120.0, 10.0);
  // Two flat faces, the six roundings above and the six below.
  check_top_then_bottom("the wedge", wedge(w), 10.0, wedge_volume(w), 14);
}

void test_small_wedge_top_then_bottom() {
  const Wedge w = wedge_of(84.0, 7.0);
  check_top_then_bottom("the wedge at 0.7", wedge(w), 7.0, wedge_volume(w), 14);
}

void test_rounded_rectangle_top_then_bottom() {
  // The core: a rectangle 130 x 70 with sharp corners, the half disc of 10
  // swept along its 400 and turned once round its corners.
  const double half = kPi * 100.0 / 2.0;
  const double expected = 130.0 * 70.0 * 20.0 + 400.0 * half + 2.0 * kPi * (40.0 / (3.0 * kPi)) * half;
  check_top_then_bottom("the rounded rectangle", rounded_rectangle(), 10.0, expected, 18);
}

MITCAD_PORT_TEST("3708", test_wedge_top_then_bottom);
MITCAD_PORT_TEST("3708", test_small_wedge_top_then_bottom);
MITCAD_PORT_TEST("3708", test_rounded_rectangle_top_then_bottom);

} // namespace
