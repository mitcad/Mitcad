// SPDX-License-Identifier: MIT
#pragma once

// Two bars whose ends are 0.0001 mm one in the other, on a block 0.0001 mm thick, a
// corner of each hardly under the block's top: the bodies of port tests 8073 and 8319.
//
// The underside is part of a round surface across the bar, and leans: from the corner
// it rises along the end and along the bar, so slightly that it comes out of the top
// microns from the corner. A foot under each bar, 0.00005 mm deep in the block, joins
// it to the block whatever the corner does.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace port::bars {

constexpr double kOverlap      = 1.0e-4; // mm, of the two bars' ends
constexpr double kBlock        = 1.0e-4; // mm, the block's thickness
constexpr double kOutAlongEnd  = 1.5e-3; // mm, from the corner to where the end edge comes out
constexpr double kOutAlongSide = 2.0e-3; // mm, the same along the side
constexpr double kBend         = 39.0;   // mm, the underside's radius across the bar
constexpr double kLength       = 5.0;    // mm, of a bar; it is 1 mm wide and 1 mm high
constexpr double kFoot         = 5.0e-5; // mm, the foot's depth in the block

inline TopoDS_Shape result_of(BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& object,
                       const TopoDS_Shape& tool, const TopoDS_Shape& second_tool = TopoDS_Shape()) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  if (!second_tool.IsNull()) {
    tools.Append(second_tool);
  }
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.SetRunParallel(true);
  operation.Build();
  CHECK(operation.IsDone());
  return operation.IsDone() ? operation.Shape() : TopoDS_Shape();
}

// How a bar's underside leans at its corner, in mm: from `depth` under the block's top it
// rises to it over `out_along_end` along the end and `out_along_side` along the side.
struct Lean {
  double depth, out_along_end, out_along_side;
};

// The bar over x from -kLength to 0, its corner at x = 0, y = 0 `depth` below the block's
// top z = 0, its underside leaning as `lean_of` says (whose own depth may be another one).
inline TopoDS_Shape leaning_bar(double depth, const Lean& lean_of, double bend) {
  const double lean = std::atan(lean_of.depth / lean_of.out_along_end);
  const auto   end  = [&](double y) {
    const double from_lowest = y + bend * std::sin(lean);
    return gp_Pnt(0.0, y,
                  -depth + bend * std::cos(lean) - std::sqrt(bend * bend - from_lowest * from_lowest));
  };
  const GC_MakeArcOfCircle arc(end(0.0), end(0.5), end(1.0));
  CHECK(arc.IsDone());
  if (!arc.IsDone()) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakePolygon rest;
  rest.Add(end(1.0));
  rest.Add(gp_Pnt(0.0, 1.0, 2.0));
  rest.Add(gp_Pnt(0.0, 0.0, 2.0));
  rest.Add(end(0.0));
  BRepBuilderAPI_MakeWire outline(BRepBuilderAPI_MakeEdge(arc.Value()).Edge());
  outline.Add(rest.Wire());
  CHECK(outline.IsDone());
  if (!outline.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape leaning = BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(),
                                                     gp_Vec(-kLength, 0.0, kLength * lean_of.depth / lean_of.out_along_side))
                                   .Shape();
  // Its top level, at z = 1, so that the two bars' tops are in one plane
  BRepAlgoAPI_Common level;
  const TopoDS_Shape low =
      result_of(level, leaning, BRepPrimAPI_MakeBox(gp_Pnt(-6.0, -1.0, -1.0), 7.0, 3.0, 2.0).Shape());
  if (low.IsNull()) {
    return low;
  }
  BRepAlgoAPI_Fuse   on_foot;
  const TopoDS_Shape whole =
      result_of(on_foot, low, BRepPrimAPI_MakeBox(gp_Pnt(-3.0, 0.3, -kFoot), 1.0, 0.3, 0.5).Shape());
  if (whole.IsNull()) {
    return whole;
  }
  const TopExp_Explorer solid(whole, TopAbs_SOLID);
  CHECK(solid.More());
  return solid.More() ? solid.Current() : TopoDS_Shape();
}

inline TopoDS_Shape leaning_bar(const Lean& lean_of, double bend) { return leaning_bar(lean_of.depth, lean_of, bend); }

// The bar whose underside comes out of a plane `rising_from` under the top 0.0015 mm along
// the end and 0.002 mm along the side.
inline TopoDS_Shape bar(double depth, double rising_from, double bend = kBend) {
  return leaning_bar(depth, {rising_from, kOutAlongEnd, kOutAlongSide}, bend);
}

// The edges that are not on two faces, each printed.
inline int edges_not_on_two_faces(const TopoDS_Shape& shape) {
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, faces);
  int count = 0;
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(faces.FindKey(i));
    if (faces(i).Extent() == 2 || BRep_Tool::Degenerated(edge)) {
      continue;
    }
    ++count;
    const gp_Pnt from = BRep_Tool::Pnt(TopExp::FirstVertex(edge));
    const gp_Pnt to   = BRep_Tool::Pnt(TopExp::LastVertex(edge));
    std::printf("  an edge on %d faces: (%.6f, %.6f, %.2e) to (%.6f, %.6f, %.2e), tolerance %.1e\n",
                static_cast<int>(faces(i).Extent()), from.X(), from.Y(), from.Z(), to.X(), to.Y(), to.Z(),
                BRep_Tool::Tolerance(edge));
  }
  return count;
}

inline void check_whole(const char* what, double depth, double beside, const TopoDS_Shape& shape, double expected) {
  if (shape.IsNull()) {
    return;
  }
  const bool   valid  = port::valid(shape);
  const int    solids = port::count_of(shape, TopAbs_SOLID);
  const double volume = port::volume_of(shape);
  std::printf("corner %.1e mm under the top, block %g mm past the side, %s: %d solids, %d faces, valid %d, "
              "volume %.7f of %.7f, tolerance %.1e\n",
              depth, beside, what, solids, port::count_of(shape, TopAbs_FACE), valid ? 1 : 0, volume, expected,
              port::max_tolerance(shape));
  CHECK(valid);
  CHECK(solids == 1);
  CHECK(edges_not_on_two_faces(shape) == 0);
  CHECK(std::abs(volume - expected) <= 5.0e-6);
}

// The bars joined with the block in two orders, and the block less the bars.
inline void check_corner(double depth, double beside, double rising_from, double bend = kBend) {
  const TopoDS_Shape one = bar(depth, rising_from, bend);
  if (one.IsNull()) {
    return;
  }
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(-0.5 * kOverlap, 0.0, 0.0), gp::DX()));
  const TopoDS_Shape two = BRepBuilderAPI_Transform(one, mirror, true).Shape();
  const TopoDS_Shape block =
      BRepPrimAPI_MakeBox(gp_Pnt(-6.0, -beside, -kBlock), 12.0, 2.0 + beside, kBlock).Shape();
  CHECK(port::valid(one) && port::valid(two));
  // What the feet share with the block, and the bars with each other: their
  // end's area is 1 less what is under the round underside. The dips at the
  // corner, under 1e-6 mm3, do not count.
  const double feet   = 2.0 * 0.3 * kFoot;
  const double shared = kOverlap * (1.0 - 0.5 * rising_from / kOutAlongEnd - 1.0 / (6.0 * bend));
  const double joined =
      port::volume_of(one) + port::volume_of(two) + port::volume_of(block) - feet - shared;
  BRepAlgoAPI_Fuse bars_first, block_first;
  check_whole("joined", depth, beside, result_of(bars_first, one, two, block), joined);
  check_whole("joined, the block first", depth, beside, result_of(block_first, block, two, one), joined);
  BRepAlgoAPI_Cut cut;
  check_whole("the block less the bars", depth, beside, result_of(cut, block, one, two),
              port::volume_of(block) - feet);
}

} // namespace port::bars
