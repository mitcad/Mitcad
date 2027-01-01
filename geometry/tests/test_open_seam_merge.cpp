// SPDX-License-Identifier: MIT
// The merge of faces and edges after a cut through the seam of a side whose
// surface goes on past the full turn (W-367). The reported flat tubes' sides
// are such; cut by a copy, an opening over a seam had two arcs on each side of
// it, the merge made one edge of the two, and that edge's curve in u and v
// ended a full turn off: the merged side was not valid, and the boolean was
// made a second time without the merge.
//
// The far ends of the edges that end on such a seam stay
// (vertices_beside_open_seams), everything else merges. Beside the reported
// 6.3e-6 rad past each end: 0.001 rad, 2e-8 rad (ends within the 1e-7 mm up to
// which OCCT calls a surface closed: the arcs merge as before), and the surface
// closing in v. A second cut leaves its split edges on a rim and no opening.
//
// Where a merge breaks a result all the same, the boolean takes it back
// (KeepingOperation::undo_simplify) and is not made a second time.

#include <cmath>
#include <cstdio>

#include <BOPAlgo_Operation.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/open_seams.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "port/bar_past_the_turn.hpp"

namespace {

namespace detail = mitcad::geometry::detail;

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> found;
  TopExp::MapShapes(shape, kind, found);
  return found.Extent();
}

// Integrated to a relative error of 1e-9: without one it is off by 0.05 mm3 here
double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps properties;
  BRepGProp::VolumeProperties(shape, properties, 1.0e-9, true);
  return properties.Mass();
}

// A drill along x over the seam, its side three faces: split at the seam's
// line and at both sides, where the arcs of its opening meet.
TopoDS_Shape split_drill() {
  const double  half = 0.5 * past_the_turn::kPi;
  const gp_Circ round(gp_Ax2(gp_Pnt(0.3, 0.0, 5.0), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), 0.4);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(round, 0.0, half).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(round, half, 3.0 * half).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(round, 3.0 * half, 4.0 * half).Edge());
  CHECK(wire.IsDone());
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(), gp_Vec(3.0, 0.0, 0.0)).Shape();
}

// A block over the bar's end from the height 7, of two joined side by side, so
// that its lower face is two and the rim it leaves is split at both.
TopoDS_Shape split_block() {
  BRepAlgoAPI_Fuse fuse(BRepPrimAPI_MakeBox(gp_Pnt(-2.0, -2.0, 7.0), gp_Pnt(-0.5, 2.0, 10.0)).Shape(),
                        BRepPrimAPI_MakeBox(gp_Pnt(-0.5, -2.0, 7.0), gp_Pnt(2.0, 2.0, 10.0)).Shape());
  CHECK(fuse.IsDone());
  return fuse.Shape();
}

// The bar less the tool; returns the bar.
TopoDS_Shape make_cut(detail::KeepingOperation& cut, double past, bool in_v, const TopoDS_Shape& tool) {
  const TopoDS_Shape             bar = past_the_turn::bar(past_the_turn::side(past, in_v), in_v, 0.0, 9.0);
  NCollection_List<TopoDS_Shape> targets;
  NCollection_List<TopoDS_Shape> tools;
  targets.Append(bar);
  tools.Append(tool);
  cut.SetArguments(targets);
  cut.SetTools(tools);
  cut.SetNonDestructive(true);
  cut.Build();
  CHECK(cut.IsDone() && !cut.HasErrors());
  return bar;
}

// The bar less the tool, simplified: `kept` split points stay beside the seam.
void check_cut(const char* what, double past, bool in_v, const TopoDS_Shape& tool, int faces, int edges, int kept) {
  detail::KeepingOperation cut(BOPAlgo_CUT);
  make_cut(cut, past, in_v, tool);
  const double             before = volume_of(cut.Shape());
  const int                split  = count_of(cut.Shape(), TopAbs_FACE);
  const detail::KeptShapes keep   = detail::vertices_beside_open_seams(cut.Shape());
  cut.simplify_result(keep);
  const TopoDS_Shape& made   = cut.Shape();
  const bool          valid  = BRepCheck_Analyzer(made).IsValid();
  const double        change = volume_of(made) - before;
  std::printf("open seam merge: %s, %.1e rad past%s: %d faces of %d, %d edges, %d points kept, valid %d, volume %.1e\n",
              what, past, in_v ? " in v" : "", count_of(made, TopAbs_FACE), split, count_of(made, TopAbs_EDGE),
              keep.Extent(), valid ? 1 : 0, change);
  CHECK(valid);
  CHECK(split > faces);
  CHECK(count_of(made, TopAbs_FACE) == faces);
  CHECK(count_of(made, TopAbs_EDGE) == edges + kept);
  CHECK(keep.Extent() == kept);
  CHECK(std::abs(change) <= 1.0e-6);
}

// The same cut simplified with no point kept, which breaks the bar's side, and
// that undone: the result is as the cut made it, and its history leads to it.
void check_undone(const char* what, bool in_v, const TopoDS_Shape& tool) {
  detail::KeepingOperation cut(BOPAlgo_CUT);
  const TopoDS_Shape       bar    = make_cut(cut, past_the_turn::kPast, in_v, tool);
  const int                faces  = count_of(cut.Shape(), TopAbs_FACE);
  const int                edges  = count_of(cut.Shape(), TopAbs_EDGE);
  const double             before = volume_of(cut.Shape());
  cut.simplify_result(detail::KeptShapes());
  const bool merged_valid = BRepCheck_Analyzer(cut.Shape()).IsValid();
  CHECK(count_of(cut.Shape(), TopAbs_FACE) < faces);
  cut.undo_simplify();
  const TopoDS_Shape& made   = cut.Shape();
  const bool          valid  = BRepCheck_Analyzer(made).IsValid();
  const double        change = volume_of(made) - before;
  std::printf("open seam merge undone: %s%s: merged valid %d, undone valid %d, volume %.1e\n", what, in_v ? " in v" : "",
              merged_valid ? 1 : 0, valid ? 1 : 0, change);
  CHECK(valid);
  CHECK(count_of(made, TopAbs_FACE) == faces);
  CHECK(count_of(made, TopAbs_EDGE) == edges);
  CHECK(std::abs(change) <= 1.0e-6);
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> of_bar;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> of_made;
  TopExp::MapShapes(bar, TopAbs_FACE, of_bar);
  TopExp::MapShapes(made, TopAbs_FACE, of_made);
  int images = 0;
  for (int i = 1; i <= of_bar.Extent(); ++i) {
    for (const TopoDS_Shape& image : cut.Modified(of_bar(i))) {
      CHECK(of_made.Contains(image));
      ++images;
    }
  }
  CHECK(images > 0);
}

} // namespace

MITCAD_BUNDLED_TEST(open_seam_merge) {
  const TopoDS_Shape drill = split_drill();
  const TopoDS_Shape block = split_block();
  for (const bool in_v : {false, true}) {
    for (const double past : {2.0e-8, past_the_turn::kPast, 1.0e-3}) {
      const int kept = past < 1.0e-7 ? 0 : 2;
      check_cut("an opening over the seam", past, in_v, drill, 5, 8, kept);
      check_cut("a rim", past, in_v, block, 3, 3, kept);
    }
    check_undone("an opening over the seam", in_v, drill);
    check_undone("a rim", in_v, block);
  }
  return test::failures == 0 ? 0 : 1;
}
