// SPDX-License-Identifier: MIT
// Port patch 7668 (mitcad#7668), two of its three parts, on small bodies.
//
// BOPAlgo_BuilderSolid: a hole goes only into a solid that has room for it. A
// block and beside it, slanted, a triangle twice on the same edges: the two
// triangles make a solid with nothing in it, and the outside of the block was
// hung into that. The nearest case that must stay: a hollow box whose walls
// are 0.0001 thick, its cavity almost as large as the box.
//
// BOPAlgo_RemoveFeatures: the last step, the merge of the result's faces on
// one surface, keeps every face whole, or nothing is removed. A slab with a
// round side in two arcs of 60 degrees; the vertex at the end of one lies 40
// degrees along the arc, its tolerance as wide as that. The merge draws the
// one arc from the vertex's point, and the slab was valid and 2.2 % short.
// The nearest case that must stay: the same vertex 10 degrees along the arc,
// where the ends lose 0.04 % (under the hundredth allowed).
//
// (The third part, a grown face's piece kept once, is seen on the reported
// body alone: the lab's case named after the patch.)

#include <algorithm>
#include <cmath>
#include <vector>

#include <BOPAlgo_Alerts.hxx>
#include <BOPAlgo_MakerVolume.hxx>
#include <BOPAlgo_RemoveFeatures.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <Message_ProgressRange.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

struct Cell {
  double volume;
  int shells;
};

// The solids the faces of the shapes bound, the smallest first.
std::vector<Cell> cells_of(const std::vector<TopoDS_Shape>& shapes) {
  TopoDS_Compound all;
  BRep_Builder().MakeCompound(all);
  for (const TopoDS_Shape& shape : shapes) {
    BRep_Builder().Add(all, shape);
  }
  BOPAlgo_MakerVolume maker;
  maker.AddArgument(all);
  maker.SetIntersect(false);
  maker.SetAvoidInternalShapes(true);
  maker.Perform();
  CHECK(!maker.HasErrors());
  std::vector<Cell> cells;
  if (maker.HasErrors()) {
    return cells;
  }
  for (TopExp_Explorer s(maker.Shape(), TopAbs_SOLID); s.More(); s.Next()) {
    cells.push_back({port::volume_of(s.Current()), port::count_of(s.Current(), TopAbs_SHELL)});
  }
  std::sort(cells.begin(), cells.end(), [](const Cell& a, const Cell& b) { return a.volume < b.volume; });
  return cells;
}

void test_outside_not_hung_into_an_empty_solid() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape();
  const TopoDS_Wire outline =
      BRepBuilderAPI_MakePolygon(gp_Pnt(-5, 40, -5), gp_Pnt(40, -5, -5), gp_Pnt(40, 40, 40), true).Wire();
  const TopoDS_Shape one = BRepBuilderAPI_MakeFace(outline, true).Shape();
  const TopoDS_Shape again = BRepBuilderAPI_MakeFace(outline, true).Shape();
  for (const std::vector<TopoDS_Shape>& order :
       {std::vector<TopoDS_Shape>{block, one, again}, std::vector<TopoDS_Shape>{again, one, block}}) {
    const std::vector<Cell> cells = cells_of(order);
    CHECK(cells.size() == 2);
    if (cells.size() == 2) {
      CHECK_NEAR_TOL(cells[0].volume, 0.0, 1e-6);
      CHECK(cells[0].shells == 1);
      CHECK_NEAR_TOL(cells[1].volume, 1000.0, 1e-6);
      CHECK(cells[1].shells == 1);
    }
  }
}

void test_cavity_stays_in_a_box_with_thin_walls() {
  constexpr double kWall = 1.0e-4;
  constexpr double kInside = 10.0 - 2.0 * kWall;
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape();
  const TopoDS_Shape cavity = BRepPrimAPI_MakeBox(gp_Pnt(kWall, kWall, kWall), kInside, kInside, kInside).Shape();
  const std::vector<Cell> cells = cells_of({box, cavity});
  CHECK(cells.size() == 2);
  if (cells.size() == 2) {
    CHECK_NEAR_TOL(cells[0].volume, 1000.0 - kInside * kInside * kInside, 1e-6);
    CHECK(cells[0].shells == 2);
    CHECK_NEAR_TOL(cells[1].volume, kInside * kInside * kInside, 1e-6);
  }
}

constexpr double kRadius = 10.0;
constexpr double kHeight = 10.0;

gp_Pnt on_arc(double degrees, double z) {
  const double angle = degrees * 3.14159265358979323846 / 180.0;
  return gp_Pnt(kRadius * std::cos(angle), kRadius * std::sin(angle), z);
}

// A slab whose round side is two arcs of 60 degrees.
TopoDS_Shape slab() {
  const gp_Circ circle(gp_Ax2(gp::Origin(), gp::DZ()), kRadius);
  const gp_Pnt corner(-5, 0, 0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(circle, on_arc(0, 0), on_arc(60, 0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(circle, on_arc(60, 0), on_arc(120, 0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(on_arc(120, 0), corner).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(corner, on_arc(0, 0)).Edge());
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(), gp_Vec(0, 0, kHeight)).Shape();
}

// The slab with the two vertices at the start of its round side moved along
// it, their tolerances reaching back to where the edges end.
TopoDS_Shape pulled_slab(double degrees) {
  const TopoDS_Shape body = slab();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  TopExp::MapShapes(body, TopAbs_VERTEX, vertices);
  for (int i = 1; i <= vertices.Extent(); ++i) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(vertices(i));
    const gp_Pnt at = BRep_Tool::Pnt(vertex);
    if (at.Distance(on_arc(0, at.Z())) < 1e-6) {
      const gp_Pnt to = on_arc(degrees, at.Z());
      BRep_Builder().UpdateVertex(vertex, to, at.Distance(to) + 0.1);
    }
  }
  return body;
}

// The defeaturing's last step alone, on a body as its rebuilding left it.
class LastStep final : public BOPAlgo_RemoveFeatures {
public:
  LastStep(const TopoDS_Shape& rebuilt, const TopoDS_Shape& input) {
    SetToFillHistory(false);
    myShape = rebuilt;
    myInputShape = input;
    TopExp::MapShapes(input, myInputsMap);
    myFeatures.Append(TopExp_Explorer(input, TopAbs_FACE).Current());
    SimplifyResult(Message_ProgressRange());
  }
  bool feature_stays() const { return HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature)); }
};

void test_merge_that_takes_a_part_of_a_face_away_removes_nothing() {
  const TopoDS_Shape input = slab();
  const double whole = port::volume_of(input);
  // 1/3 of the circle's disc and the triangle between it and the corner
  CHECK_NEAR_TOL(whole, kHeight * (100.0 * 3.14159265358979323846 / 3.0 + 0.5 * 5.0 * std::sqrt(75.0)), 1e-4);
  CHECK(port::count_of(input, TopAbs_FACE) == 6);

  const TopoDS_Shape wide = pulled_slab(40.0);
  CHECK(port::valid(wide));
  const LastStep lost(wide, input);
  CHECK(lost.feature_stays());
  CHECK(lost.Shape().IsSame(input));

  // Merged as ever: the ends in place, and pulled so little that no part goes.
  for (const double degrees : {0.0, 10.0}) {
    const LastStep merged(pulled_slab(degrees), input);
    CHECK(!merged.feature_stays());
    CHECK(port::count_of(merged.Shape(), TopAbs_FACE) == 5);
    CHECK(port::valid(merged.Shape()));
    CHECK_NEAR_TOL(port::volume_of(merged.Shape()), whole, 1e-3 * whole);
  }
}

MITCAD_PORT_TEST("7668", test_outside_not_hung_into_an_empty_solid);
MITCAD_PORT_TEST("7668", test_cavity_stays_in_a_box_with_thin_walls);
MITCAD_PORT_TEST("7668", test_merge_that_takes_a_part_of_a_face_away_removes_nothing);
} // namespace
