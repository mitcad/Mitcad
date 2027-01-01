// SPDX-License-Identifier: MIT
// Port patch 8548 (W-548): both long edges of a thin wing's end face, rounded in one contour
// round the blunt tail with a radius that runs down to 0.01 there. The walk takes a vertex
// within 1e-4 of the parameters of the face, which on a loft 380 long are 0.03: at the tail the
// contact on the wing's side, 0.0098 from the vertex, was put on it, while the one on the end
// face passed it, and the rounding's edges ended that far off their vertex.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_Curve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_HArray1.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

TopoDS_Edge segment(const gp_Pnt& a, const gp_Pnt& b) { return BRepBuilderAPI_MakeEdge(a, b).Edge(); }

// The wing's section at x: two straight front edges, and two half parabolas that meet square
// to the depth at the tail, where they bend with a radius of about half^2 / (2 depth). Both
// sizes change in proportion to x, so that a loft over any length is the same surface.
TopoDS_Wire section(double x) {
  const double half = 1.6 - 0.93 * x / 80.0, depth = 33.3 - 4.0 * x / 80.0, front = 0.28 * half;
  const gp_Pnt nose(x, 0, 0), top(x, front, half), tail(x, depth, 0), bottom(x, front, -half);
  const auto   side = [&](const gp_Pnt& from, const gp_Pnt& to, double sign) {
    NCollection_Array1<gp_Pnt> poles(1, 3);
    poles(1) = from;
    poles(2) = gp_Pnt(x, depth, sign * 0.5 * half);
    poles(3) = to;
    return BRepBuilderAPI_MakeEdge(new Geom_BezierCurve(poles)).Edge();
  };
  BRepBuilderAPI_MakeWire wire;
  wire.Add(segment(nose, top));
  wire.Add(side(top, tail, 1.0));
  wire.Add(side(tail, bottom, -1.0));
  wire.Add(segment(bottom, nose));
  return wire.Wire();
}

struct Wing {
  TopoDS_Shape             body;
  std::vector<TopoDS_Edge> sides; // the end face's long edges
  gp_Pnt                   tail;  // where they meet
};

// The wing lofted along X from `start` and cut by a slightly bent wall: an end face 31 long,
// 2.2 high at the front (Y = 0).
Wing wing_from(double start) {
  BRepOffsetAPI_ThruSections loft(true, true);
  loft.AddWire(section(start));
  loft.AddWire(section(80.0));
  loft.Build();
  occ::handle<NCollection_HArray1<gp_Pnt>> bend = new NCollection_HArray1<gp_Pnt>(1, 4);
  bend->SetValue(1, gp_Pnt(42.3, -5, -10));
  bend->SetValue(2, gp_Pnt(43.4, 10, -10));
  bend->SetValue(3, gp_Pnt(44.3, 25, -10));
  bend->SetValue(4, gp_Pnt(44.7, 40, -10));
  GeomAPI_Interpolate curve(bend, false, 1e-9);
  curve.Perform();
  BRepBuilderAPI_MakeWire outline;
  outline.Add(BRepBuilderAPI_MakeEdge(curve.Curve()).Edge());
  outline.Add(segment(gp_Pnt(44.7, 40, -10), gp_Pnt(100, 40, -10)));
  outline.Add(segment(gp_Pnt(100, 40, -10), gp_Pnt(100, -5, -10)));
  outline.Add(segment(gp_Pnt(100, -5, -10), gp_Pnt(42.3, -5, -10)));
  const TopoDS_Shape past =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0, 0, 20)).Shape();
  Wing wing;
  wing.body = BRepAlgoAPI_Cut(loft.Shape(), past).Shape();
  // The end face is the one whose middle is farthest along X, the tail its deepest vertex.
  TopoDS_Face end;
  double      farthest = 0.0;
  for (TopExp_Explorer it(wing.body, TopAbs_FACE); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    if (props.CentreOfMass().X() > farthest) {
      farthest = props.CentreOfMass().X();
      end      = TopoDS::Face(it.Current());
    }
  }
  if (end.IsNull()) {
    return wing;
  }
  for (TopExp_Explorer it(end, TopAbs_VERTEX); it.More(); it.Next()) {
    const gp_Pnt at = BRep_Tool::Pnt(TopoDS::Vertex(it.Current()));
    if (at.Y() > wing.tail.Y()) {
      wing.tail = at;
    }
  }
  wing.sides = port::edges_where(end, [](const gp_Pnt& middle) { return middle.Y() > 5.0; });
  // The sides meet smoothly along the trailing edge, and the body says so, as a loft does.
  BRepLib::EncodeRegularity(wing.body, 1e-6);
  return wing;
}

// How far an edge's curve ends off its vertex, the farthest of the shape.
double farthest_off_a_vertex(const TopoDS_Shape& shape) {
  double farthest = 0.0;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge             edge  = TopoDS::Edge(it.Current().Oriented(TopAbs_FORWARD));
    double                        first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    if (curve.IsNull()) {
      continue;
    }
    TopoDS_Vertex a, b;
    TopExp::Vertices(edge, a, b);
    farthest = std::max({farthest, curve->Value(first).Distance(BRep_Tool::Pnt(a)),
                         curve->Value(last).Distance(BRep_Tool::Pnt(b))});
  }
  return farthest;
}

// Both long edges in one contour begun by the side `first`, from 0.95 at the front to `inner` at
// the tail: valid, with the tail's vertex rounded away and every edge ending at its vertices.
// Gives what the rounding takes.
double check(double start, int first, double inner) {
  const Wing wing = wing_from(start);
  CHECK(wing.sides.size() == 2 && port::valid(wing.body));
  if (wing.sides.size() != 2) {
    return 0.0;
  }
  BRepFilletAPI_MakeFillet fillet(wing.body);
  fillet.Add(0.95, 0.95, wing.sides[first]);
  CHECK(fillet.NbContours() == 1 && fillet.NbEdges(1) == 2);
  if (fillet.NbContours() != 1 || fillet.NbEdges(1) != 2) {
    return 0.0;
  }
  for (int edge = 1; edge <= 2; ++edge) {
    NCollection_Array1<gp_Pnt2d> radii(1, 9);
    for (int k = 0; k <= 8; ++k) {
      const double u = k / 8.0, w = edge == 1 ? u : 1.0 - u;
      radii(k + 1) = gp_Pnt2d(u, 0.95 + (inner - 0.95) * w * w * (3.0 - 2.0 * w));
    }
    fillet.SetRadius(radii, 1, edge);
  }
  const TopoDS_Shape made = port::built(fillet, "fillet");
  CHECK(port::valid(made));
  if (made.IsNull()) {
    return 0.0;
  }
  double left = 1e9; // from the tail to the nearest vertex of the result
  for (TopExp_Explorer it(made, TopAbs_VERTEX); it.More(); it.Next()) {
    left = std::min(left, BRep_Tool::Pnt(TopoDS::Vertex(it.Current())).Distance(wing.tail));
  }
  const double taken = port::volume_of(wing.body) - port::volume_of(made);
  const double off = farthest_off_a_vertex(made), tolerance = port::max_tolerance(made);
  std::printf("loft from %g, begun by side %d, 0.95 to %g: takes %.6f, tolerance %.4g, a curve ends %.5f off its "
              "vertex, the nearest vertex is %.5f from the tail\n",
              start, first, inner, taken, tolerance, off, left);
  CHECK(port::count_of(made, TopAbs_SOLID) == 1);
  CHECK(tolerance < 1e-3 && off < 1e-3);
  CHECK(left > 0.5 * inner && left < 2.0 * inner);
  return taken;
}

constexpr double kLong  = -300.0; // The loft of the reported wing's length.
constexpr double kShort = 0.0;    // The same surface with parameters four times as fine.

// Begun by either side, the rounding takes from the long wing what it takes from the short one.
void check_both(double inner) {
  for (const int first : {0, 1}) {
    const double on_short = check(kShort, first, inner), on_long = check(kLong, first, inner);
    CHECK(on_long > 1.0 && std::abs(on_long - on_short) < 1e-3);
  }
}

void test_contour_round_the_tail() { check_both(0.01); }
void test_contour_narrower_round_the_tail() { check_both(0.005); }

MITCAD_PORT_TEST("8548", test_contour_round_the_tail);
MITCAD_PORT_TEST("8548", test_contour_narrower_round_the_tail);

} // namespace
