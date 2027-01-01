// SPDX-License-Identifier: MIT
// Port patch 7212 (mitcad#7212, mended with mitcad#7843), its fourth part: a
// vertex on a face's border is not stretched over the section line that leads
// from it to the crossing beside it.
//
// A straight tube of radius 1 crosses a bent one of the same radius that ends
// a little past the point where the two touch and cross on top. One of the
// lines from that point is a short piece to the border of the end. The end's
// edge touches the straight tube along a stretch about as wide as the piece is
// long, and by that range its vertex was put on the other lines' ends in the
// crossing too. The piece was lost, with a vertex as wide as it was long:
// Common was empty, or Fuse and Cut had edges on one face or on four.
//
// Beside it, right with the lines ended in the crossing alone: an end 2e-4 mm
// away. The lines must go on ending there: left as they were walked, that one
// had an empty Common.
//
// The end's edge leaves the straight tube by end * end / 2 between its vertex
// and the crossing beside it. The ends here are clear of the 2.5e-7 mm that
// port patch 7122 takes for noise, which 7e-4 mm is not (2.45e-7 mm).

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

TopoDS_Shape result_of(BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& object,
                       const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.SetRunParallel(true);
  operation.Build();
  CHECK(operation.IsDone());
  return operation.IsDone() ? operation.Shape() : TopoDS_Shape();
}

int badly_used_edges(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  std::vector<int> uses(static_cast<std::size_t>(edges.Extent()) + 1, 0);
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
      ++uses[static_cast<std::size_t>(edges.FindIndex(edge.Current()))];
    }
  }
  return static_cast<int>(std::count_if(uses.begin() + 1, uses.end(), [](int n) { return n != 2; }));
}

// The bent tube from x = -5 to `end` past the crossing at x = 0.
TopoDS_Shape bent_tube(double end, double tolerance) {
  const gp_Ax2       axes(gp_Pnt(0.0, 0.0, -38.0), gp::DY(), gp::DX());
  const TopoDS_Shape whole  = BRepPrimAPI_MakeTorus(axes, 38.0, 1.0).Shape();
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -2.0, -3.0), 5.0 + end, 4.0, 6.0).Shape();
  BRepAlgoAPI_Common common;
  const TopoDS_Shape tube = result_of(common, whole, window);
  if (!tube.IsNull() && tolerance > 0.0) {
    ShapeFix_ShapeTolerance().SetTolerance(tube, tolerance);
  }
  return tube;
}

struct Pair {
  bool   slanted;   // at 45 degrees, or at a right angle
  double end;       // mm past the crossing
  double tolerance; // mm, 0: exact
  double common;    // mm3
  double widest;    // mm, the widest tolerance of Fuse
};

void check_pair(const Pair& pair) {
  const gp_Ax2 axes = pair.slanted ? gp_Ax2(gp_Pnt(-3.0, -3.0, 0.0), gp_Dir(1.0, 1.0, 0.0), gp::DZ())
                                   : gp_Ax2(gp_Pnt(0.0, -4.0, 0.0), gp::DY(), gp::DZ());
  const TopoDS_Shape straight = BRepPrimAPI_MakeCylinder(axes, 1.0, pair.slanted ? 8.4853 : 8.0).Shape();
  if (pair.tolerance > 0.0) {
    ShapeFix_ShapeTolerance().SetTolerance(straight, pair.tolerance);
  }
  const TopoDS_Shape bent = bent_tube(pair.end, pair.tolerance);
  if (bent.IsNull()) {
    return;
  }
  const double volumes[2] = {port::volume_of(straight), port::volume_of(bent)};
  for (const bool reversed : {false, true}) {
    const TopoDS_Shape& first  = reversed ? bent : straight;
    const TopoDS_Shape& second = reversed ? straight : bent;
    BRepAlgoAPI_Common  common;
    BRepAlgoAPI_Fuse    fuse;
    BRepAlgoAPI_Cut     cut;
    const TopoDS_Shape  shapes[3] = {result_of(common, first, second), result_of(fuse, first, second),
                                     result_of(cut, first, second)};
    double              held[3]   = {0.0, 0.0, 0.0};
    for (int i = 0; i < 3; ++i) {
      if (shapes[i].IsNull()) {
        return;
      }
      held[i] = port::volume_of(shapes[i]);
      CHECK(port::valid(shapes[i]));
      CHECK(badly_used_edges(shapes[i]) == 0);
    }
    const double widest = port::max_tolerance(shapes[1]);
    std::printf("%s, the end %.0e mm away, within %.0e%s: common %.4f of %.4f, fuse %.4f, cut %.4f, tolerance %.1e\n",
                pair.slanted ? "at 45 degrees" : "at a right angle", pair.end, pair.tolerance,
                reversed ? ", reversed" : "", held[0], pair.common, held[1], held[2], widest);
    CHECK(std::abs(held[0] - pair.common) <= 1.0e-3);
    CHECK(std::abs(held[1] + held[0] - volumes[0] - volumes[1]) <= 1.0e-3);
    CHECK(std::abs(held[2] + held[0] - volumes[reversed ? 1 : 0]) <= 1.0e-3);
    CHECK(widest <= pair.widest);
  }
}

void test_vertex_on_the_border_stays_on_its_own_line() {
  for (const double tolerance : {0.0, 4.0e-6}) {
    check_pair({false, 9.0e-4, tolerance, 2.6695, 5.0e-5});
    check_pair({true, 9.0e-4, tolerance, 3.7734, 5.0e-5});
    check_pair({true, 1.0e-3, tolerance, 3.7737, 5.0e-5});
  }
}

void test_lines_still_end_in_the_crossing_beside_a_border() {
  check_pair({false, 2.0e-4, 0.0, 2.6673, 3.0e-4});
  check_pair({false, 2.0e-4, 4.0e-6, 2.6673, 3.0e-4});
}

} // namespace

MITCAD_PORT_TEST("7212", test_vertex_on_the_border_stays_on_its_own_line);
MITCAD_PORT_TEST("7212", test_lines_still_end_in_the_crossing_beside_a_border);
