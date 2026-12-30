// SPDX-License-Identifier: MIT
// Port patch 7426 (mitcad#7426): the polygonal hidden-line removal keeps the
// points of an edge on it beside the tip where a face runs out to a point.
//
// A drawing's quick view of a hollowed forked tube drew a tangent edge up to
// 0.17 mm off its place next to the tip of the crotch's inner face. Thin
// triangles there face any way, also the opposite one:
// HLRBRep_PolyAlgo::AverageNormal turned a point's normal by the first
// triangle it found, and CheckFrBackTriangles pushed points across the view
// to turn such a triangle over. The test rebuilds that with OCCT alone: a
// flat face between two arcs that touch at its tip, with a triangulation
// made by hand, whose thin triangle at the tip spans the upper arc's first
// chord. Expected: seen from above, no outline inside the flat face; seen
// at a slant, a thin triangle 46 degrees off the face pushes no point, and
// one 44 degrees off is turned over as before (the limit is 45); and a thin
// triangle along an edge whose point inside the face lies a hair beyond the
// edge is turned over by that point, so that the face does not hide its own
// edge (mitcad#7647). The body
// itself, and the point pushed where the outline crosses an edge, are
// geometry.drawing's "a tangent edge pushed aside at its tip".

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <HLRAlgo_BiPoint.hxx>
#include <HLRAlgo_PolyAlgo.hxx>
#include <HLRAlgo_PolyShellData.hxx>
#include <HLRAlgo_Projector.hxx>
#include <HLRBRep_PolyAlgo.hxx>
#include <HLRBRep_PolyHLRToShape.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangle.hxx>
#include <Poly_Triangulation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_XYZ.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kUpper = 40.0; // the upper arc's radius

// The nodes: the tip, the lower arc's middle and end, the upper arc's end
// and first point, a point inside.
enum Node { kTip = 1, kLowerMiddle, kLowerEnd, kUpperEnd, kUpperFirst, kInside };

using Triangles = std::vector<std::array<int, 3>>;

// The height at x of the arc of radius r that touches the x axis at the tip.
double height(double r, double x) { return r - std::sqrt(r * r - x * x); }

// The arc from the tip to x = 10 and the parameter of its point at x.
gp_Circ circle(double r) { return gp_Circ(gp_Ax2(gp_Pnt(0.0, r, 0.0), gp::DZ(), -gp::DY()), r); }
double  parameter(double r, double x) { return std::asin(x / r); }

void set_polygon(const TopoDS_Edge& edge, const std::vector<int>& nodes, const std::vector<double>& parameters,
                 const occ::handle<Poly_Triangulation>& triangulation) {
  const int                  count = static_cast<int>(nodes.size());
  NCollection_Array1<int>    on_mesh(1, count);
  NCollection_Array1<double> on_curve(1, count);
  for (int i = 1; i <= count; ++i) {
    on_mesh.SetValue(i, nodes[static_cast<std::size_t>(i) - 1]);
    on_curve.SetValue(i, parameters[static_cast<std::size_t>(i) - 1]);
  }
  const occ::handle<Poly_PolygonOnTriangulation> polygon = new Poly_PolygonOnTriangulation(on_mesh, on_curve);
  BRep_Builder().UpdateEdge(edge, polygon, triangulation);
}

// What the view of the face found.
struct Seen {
  double farthest = 0.0; // of a chord's end from the triangulation's points
  int    inside   = 0;   // outlines inside the face
  double hidden   = 0.0; // the length of the edges drawn hidden
};

// The face with `triangles`, its point inside at `inside` and the upper
// arc's first point raised by `raised`, the lower arc of radius
// `lower_radius`, seen from `eye` (at right angles to x).
Seen seen_from(const gp_Dir& eye, double lower_radius, const gp_Pnt& inside, double raised,
               const Triangles& triangles) {
  const gp_Pnt      lower_end(10.0, height(lower_radius, 10.0), 0.0);
  const gp_Pnt      upper_end(10.0, height(kUpper, 10.0), 0.0);
  const TopoDS_Edge lower = BRepBuilderAPI_MakeEdge(circle(lower_radius), 0.0, parameter(lower_radius, 10.0)).Edge();
  const TopoDS_Edge side  = BRepBuilderAPI_MakeEdge(lower_end, upper_end).Edge();
  const TopoDS_Edge upper = BRepBuilderAPI_MakeEdge(circle(kUpper), 0.0, parameter(kUpper, 10.0)).Edge();
  const TopoDS_Face face =
      BRepBuilderAPI_MakeFace(gp_Pln(gp::XOY()), BRepBuilderAPI_MakeWire(lower, side, upper).Wire(), true).Face();

  const std::vector<gp_Pnt> points = {gp::Origin(),
                                      gp_Pnt(5.0, height(lower_radius, 5.0), 0.0),
                                      lower_end,
                                      upper_end,
                                      gp_Pnt(1.0, height(kUpper, 1.0), raised),
                                      inside};
  occ::handle<Poly_Triangulation> triangulation =
      new Poly_Triangulation(static_cast<int>(points.size()), static_cast<int>(triangles.size()), true);
  for (int i = 1; i <= triangulation->NbNodes(); ++i) {
    const gp_Pnt& p = points[static_cast<std::size_t>(i) - 1];
    triangulation->SetNode(i, p);
    triangulation->SetUVNode(i, gp_Pnt2d(p.X(), p.Y()));
  }
  for (int i = 1; i <= triangulation->NbTriangles(); ++i) {
    const std::array<int, 3>& t = triangles[static_cast<std::size_t>(i) - 1];
    triangulation->SetTriangle(i, Poly_Triangle(t[0], t[1], t[2]));
  }
  BRep_Builder().UpdateFace(face, triangulation);
  for (const TopoDS_Edge& edge : port::edges_where(face, [](const gp_Pnt& middle) { return middle.X() > 9.0; })) {
    set_polygon(edge, {kLowerEnd, kUpperEnd}, {0.0, lower_end.Distance(upper_end)}, triangulation);
  }
  for (const TopoDS_Edge& edge :
       port::edges_where(face, [](const gp_Pnt& middle) { return middle.X() < 9.0 && middle.Y() < 0.2; })) {
    set_polygon(edge, {kTip, kLowerMiddle, kLowerEnd},
                {0.0, parameter(lower_radius, 5.0), parameter(lower_radius, 10.0)}, triangulation);
  }
  for (const TopoDS_Edge& edge :
       port::edges_where(face, [](const gp_Pnt& middle) { return middle.X() < 9.0 && middle.Y() > 0.2; })) {
    set_polygon(edge, {kTip, kUpperFirst, kUpperEnd}, {0.0, parameter(kUpper, 1.0), parameter(kUpper, 10.0)},
                triangulation);
  }

  occ::handle<HLRBRep_PolyAlgo> algo = new HLRBRep_PolyAlgo(face);
  algo->Projector(HLRAlgo_Projector(gp_Ax2(gp::Origin(), eye, gp::DX())));
  algo->Update();

  Seen seen;
  int  chords = 0;
  NCollection_Array1<occ::handle<HLRAlgo_PolyShellData>>& shells = algo->Algo()->ChangePolyShell();
  for (int s = shells.Lower(); s <= shells.Upper(); ++s) {
    if (shells.Value(s).IsNull()) {
      continue;
    }
    for (NCollection_List<HLRAlgo_BiPoint>::Iterator it(shells.Value(s)->Edges()); it.More(); it.Next()) {
      HLRAlgo_BiPoint& chord = it.ChangeValue();
      if (chord.IntLine()) {
        ++seen.inside;
        continue;
      }
      ++chords;
      for (const gp_XYZ& end : {chord.Points().Pnt1, chord.Points().Pnt2}) {
        double nearest = 1.0e300;
        for (const gp_Pnt& p : points) {
          nearest = std::min(nearest, p.Distance(gp_Pnt(end)));
        }
        seen.farthest = std::max(seen.farthest, nearest);
      }
    }
  }
  CHECK(chords == 5);

  HLRBRep_PolyHLRToShape drawn;
  drawn.Update(algo);
  const TopoDS_Shape hidden = drawn.HCompound();
  if (!hidden.IsNull()) {
    for (TopExp_Explorer it(hidden, TopAbs_EDGE); it.More(); it.Next()) {
      TopoDS_Vertex first;
      TopoDS_Vertex last;
      TopExp::Vertices(TopoDS::Edge(it.Current()), first, last);
      seen.hidden += BRep_Tool::Pnt(first).Distance(BRep_Tool::Pnt(last));
    }
  }
  return seen;
}

// The thin triangle lies on its back in the face's plane, first the one found
// first round the tip, the upper arc's first point and the point inside: it
// turned the normals of all three over, and outlines were found between them
// and the other points. Then the only one round the tip, whose normal its
// neighbours' tell.
void test_normals_turned_by_all_triangles() {
  const Triangles first_found = {{kUpperFirst, kTip, kInside},
                                 {kTip, kLowerMiddle, kInside},
                                 {kInside, kLowerMiddle, kUpperEnd},
                                 {kLowerMiddle, kLowerEnd, kUpperEnd},
                                 {kUpperFirst, kInside, kUpperEnd}};
  const Triangles only_one = {{kTip, kLowerMiddle, kUpperFirst},
                              {kUpperFirst, kLowerMiddle, kInside},
                              {kLowerMiddle, kUpperEnd, kInside},
                              {kLowerMiddle, kLowerEnd, kUpperEnd},
                              {kUpperEnd, kUpperFirst, kInside}};
  for (const Seen& seen :
       {seen_from(gp::DZ(), 1000.0, gp_Pnt(3.0, 0.09, 0.0), 0.0, first_found),
        seen_from(gp::DZ(), 100.0, gp_Pnt(3.0, 0.2, 0.0), 0.0, only_one)}) {
    std::fprintf(stderr, "from above: %d outlines inside the flat face, chords' ends off by %.4f\n", seen.inside,
                 seen.farthest);
    CHECK(seen.inside == 0);
    CHECK(seen.farthest < 1.0e-9);
  }
}

// The upper arc's first point raised, so that the thin triangle is `degrees`
// off the face, seen 60 degrees from above, where it faces away: how far the
// arc's point is pushed.
Seen seen_with_thin_triangle_at(double degrees) {
  constexpr double kInsideY = 0.012;
  const Triangles  triangles = {{kTip, kLowerMiddle, kInside},
                                {kLowerMiddle, kLowerEnd, kUpperEnd},
                                {kInside, kLowerMiddle, kUpperEnd},
                                {kUpperFirst, kInside, kUpperEnd},
                                {kTip, kInside, kUpperFirst}};
  // Above the line from the tip to the point inside.
  const double above  = height(kUpper, 1.0) - kInsideY / 3.0;
  const double slant  = 60.0 * kPi / 180.0;
  const gp_Dir eye(0.0, std::sin(slant), std::cos(slant));
  const Seen   seen = seen_from(eye, 1000.0, gp_Pnt(3.0, kInsideY, 0.0),
                                above * std::tan(degrees * kPi / 180.0), triangles);
  std::fprintf(stderr, "thin triangle %.0f degrees off the face: chords' ends off by %.4f\n", degrees,
               seen.farthest);
  return seen;
}

void test_thin_triangle_beside_the_limit() {
  CHECK(seen_with_thin_triangle_at(46.0).farthest < 1.0e-9);
  CHECK(seen_with_thin_triangle_at(44.0).farthest > 0.03);
}

// The point inside lies 0.002 beyond the chord of the lower arc's second half
// seen from above, and 0.02 above the face's plane, within a triangulation's
// deviation: the thin triangle between them faces away, and the triangles
// beside it hid that half of the arc (mitcad#7647).
void test_face_does_not_hide_its_own_edge() {
  constexpr double kLower = 1000.0;
  const Triangles  triangles = {{kTip, kLowerMiddle, kUpperFirst},
                                {kLowerMiddle, kInside, kUpperFirst},
                                {kInside, kUpperEnd, kUpperFirst},
                                {kInside, kLowerEnd, kUpperEnd},
                                {kLowerMiddle, kLowerEnd, kInside}};
  const double chord = 0.6 * height(kLower, 5.0) + 0.4 * height(kLower, 10.0); // at x = 7
  const Seen   seen  = seen_from(gp::DZ(), kLower, gp_Pnt(7.0, chord - 0.002, 0.02), 0.0, triangles);
  std::fprintf(stderr, "thin triangle along an edge: %.4f of the edges hidden, chords' ends off by %.4f\n",
               seen.hidden, seen.farthest);
  CHECK(seen.hidden < 1.0e-6);
  CHECK(seen.farthest < 1.0e-9);
}

} // namespace

MITCAD_PORT_TEST("7426", test_normals_turned_by_all_triangles);
MITCAD_PORT_TEST("7426", test_thin_triangle_beside_the_limit);
MITCAD_PORT_TEST("7426", test_face_does_not_hide_its_own_edge);
