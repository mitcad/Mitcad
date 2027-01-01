// SPDX-License-Identifier: MIT
// Port patch 8519 (W-519): a long edge of a thin wedge's end face, rounded with a radius
// that runs down to 0.01 at the blunt trailing edge, on the part of the wing on one side of
// a plane through that end. The walk takes a vertex within 1e-4 of the parameters of the
// face, which on a loft 380 long are 0.03: the contact on the wing's side, 0.0098 from the
// vertex, was put on it, the other one not, and the result was open there.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_Map.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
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

enum class Part { Whole, Upper, Lower };

struct Wing {
  TopoDS_Shape             body;
  std::vector<TopoDS_Edge> sides; // the end face's long edges, the upper one first
  TopoDS_Vertex            tail;  // where they meet
};

// The end face of the body, the one whose middle is farthest along X: its long edges and tail.
void find_end(Wing& wing) {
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
    return;
  }
  double deepest = 0.0;
  for (TopExp_Explorer it(end, TopAbs_VERTEX); it.More(); it.Next()) {
    const double y = BRep_Tool::Pnt(TopoDS::Vertex(it.Current())).Y();
    if (y > deepest) {
      deepest   = y;
      wing.tail = TopoDS::Vertex(it.Current());
    }
  }
  wing.sides = port::edges_where(end, [](const gp_Pnt& middle) { return middle.Y() > 5.0; });
  std::sort(wing.sides.begin(), wing.sides.end(), [](const TopoDS_Edge& a, const TopoDS_Edge& b) {
    GProp_GProps pa, pb;
    BRepGProp::LinearProperties(a, pa);
    BRepGProp::LinearProperties(b, pb);
    return pa.CentreOfMass().Z() > pb.CentreOfMass().Z();
  });
}

// The wing lofted along X from `start` and cut by a slightly bent wall: an end face 31 long,
// 2.2 high at the front (Y = 0). Upper and Lower: only its part on that side of a plane
// through the tail, square to the long edges there and nearly along the trailing edge.
Wing wing_from(double start, Part part) {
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
  find_end(wing);
  if (part != Part::Whole && !wing.tail.IsNull()) {
    const double sign = part == Part::Upper ? 1.0 : -1.0;
    const gp_Ax2 frame(BRep_Tool::Pnt(wing.tail), gp_Dir(-1e-5, 0, -sign), gp_Dir(0, 1, 0));
    const gp_Pnt corner =
      frame.Location().Translated(gp_Vec(frame.XDirection()) * -250.0 + gp_Vec(frame.YDirection()) * -500.0);
    wing.body = BRepAlgoAPI_Cut(wing.body, BRepPrimAPI_MakeBox(gp_Ax2(corner, frame.Direction(), frame.XDirection()),
                                                               500, 1000, 20).Shape()).Shape();
    find_end(wing);
  }
  // The sides meet smoothly along the trailing edge, and the body says so, as a loft does.
  BRepLib::EncodeRegularity(wing.body, 1e-6);
  return wing;
}

// The long edge of the part (the upper one of the whole wing).
TopoDS_Edge long_edge(const Wing& wing, Part part) {
  return part == Part::Lower ? wing.sides.back() : wing.sides.front();
}

// That edge rounded from `front` at the front to `back` at the tail, ending there.
TopoDS_Shape tapered(const Wing& wing, Part part, double front, double back) {
  const TopoDS_Edge                                      edge = long_edge(wing, part);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  edges.Add(edge);
  BRepFilletAPI_MakeFillet fillet(wing.body);
  fillet.StopChainsAtTurns(edges);
  fillet.StopChainsAtEndsOf(edges);
  fillet.Add(front, back, edge);
  if (fillet.FirstVertex(fillet.Contour(edge)).IsSame(wing.tail)) {
    fillet.Remove(edge);
    fillet.Add(back, front, edge);
  }
  return port::built(fillet, "fillet");
}

constexpr double kLong  = -300.0; // The loft of the reported wing's length.
constexpr double kShort = 0.0;    // The same surface with parameters four times as fine.

// The taper on the part of the long wing: valid, and it takes what it takes on the short one.
void check(Part part, double front) {
  double taken[2] = {0.0, 0.0};
  for (const bool is_long : {false, true}) {
    const Wing wing = wing_from(is_long ? kLong : kShort, part);
    CHECK(wing.sides.size() == 2 && !wing.tail.IsNull() && port::valid(wing.body));
    if (wing.sides.size() != 2 || wing.tail.IsNull()) {
      return;
    }
    const TopoDS_Shape made = tapered(wing, part, front, 0.01);
    CHECK(port::valid(made));
    if (made.IsNull()) {
      return;
    }
    CHECK(port::count_of(made, TopAbs_SOLID) == 1);
    taken[is_long] = port::volume_of(wing.body) - port::volume_of(made);
  }
  std::printf("%s, %g to 0.01: takes %.6f, on the short loft %.6f\n",
              part == Part::Whole ? "whole" : part == Part::Upper ? "upper" : "lower", front, taken[1], taken[0]);
  CHECK(taken[1] > 1.0 && std::abs(taken[1] - taken[0]) < 1e-3);
}

// The reported end: the rounding's last section at the plane.
void test_taper_ending_at_the_tail() { check(Part::Upper, 0.95); }
// Wider than half the front.
void test_wide_taper_ending_at_the_tail() { check(Part::Upper, 1.3); }
// The other way round: the rounding begins there.
void test_taper_beginning_at_the_tail() { check(Part::Lower, 0.95); }

// A bevel as narrow there, and as narrow all along.
void test_narrow_bevel() {
  const Wing wing = wing_from(kLong, Part::Upper);
  CHECK(wing.sides.size() == 2);
  if (wing.sides.size() != 2) {
    return;
  }
  const TopoDS_Shape made = port::chamfered(wing.body, {long_edge(wing, Part::Upper)}, 0.01);
  CHECK(port::valid(made) && port::count_of(made, TopAbs_FACE) == port::count_of(wing.body, TopAbs_FACE) + 1);
}

MITCAD_PORT_TEST("8519", test_taper_ending_at_the_tail);
MITCAD_PORT_TEST("8519", test_wide_taper_ending_at_the_tail);
MITCAD_PORT_TEST("8519", test_taper_beginning_at_the_tail);
MITCAD_PORT_TEST("8519", test_narrow_bevel);

} // namespace

