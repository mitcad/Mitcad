// SPDX-License-Identifier: MIT
// Port patch 7122 (mitcad#7122), its intersection part: where two walked
// surfaces touch in a point and cross there, the four pieces of their
// section end in that point.
//
// The reported bodies are neighbouring copies of a woven tube segment round
// a ring that overlap by 0.13 mm. In the middle of an overlap a pipe and its
// copy lean against each other like the two halves of a bent tube: they
// touch in two points and cross there. The walk ended the lines up to 0.001
// mm short of such a point, or did not find some of them, so that the lines
// had no vertex in common and the faces were not split: the union kept the
// overlap inside it, or ended with an error.
//
// Here the two are like bent tubes (radius 1, bent to a radius of 38, 10 mm
// long), the second moved along x: as a torus and as a B-spline, with
// overlaps of 0.02, 0.13 and 0.5 mm, in both orders, by Fuse and by Cut and
// Common. With faces of a tolerance of 4e-6 mm, about that of the reported
// ones, the surfaces are tangent for the walk as far as the ends of the
// overlap: the lines along the tube are then followed to the border by the
// intersection's own points.
//
// Beside the case: with the second tube moved sideways, by less than the
// tolerance (5e-8 mm) or by more (1e-5 mm), the surfaces do not touch where
// their normals are parallel. The walk passes that place and its lines are
// whole; they stay as they were. And two tubes across each other that touch
// and cross 0.001 mm beside the seam of one of them, inside the zone in which
// the surfaces are not told apart: lines come there from both sides of the
// seam, with parameters a full turn apart, and stay as walked. Ended in the
// point, they lost the common part of the tubes.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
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
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kVolume = 31.5073; // mm3, one tube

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

// The tube over x from -5 to 5, arched towards +z: a piece of a torus about
// an axis along y.
TopoDS_Shape bent_tube(bool spline, double tolerance) {
  const gp_Pnt centre(0.0, 0.0, 1.1e-3 - std::sqrt(37.0 * 37.0 - 25.0));
  const TopoDS_Shape whole = BRepPrimAPI_MakeTorus(gp_Ax2(centre, gp::DY(), gp::DX()), 38.0, 1.0).Shape();
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -2.0, -1.0), 10.0, 4.0, 5.0).Shape();
  BRepAlgoAPI_Common common;
  TopoDS_Shape tube = result_of(common, whole, window);
  if (!tube.IsNull() && spline) {
    tube = BRepBuilderAPI_NurbsConvert(tube, true).Shape();
  }
  if (!tube.IsNull() && tolerance > 0.0) {
    ShapeFix_ShapeTolerance().SetTolerance(tube, tolerance);
  }
  return tube;
}

TopoDS_Shape moved(const TopoDS_Shape& shape, double x, double y) {
  gp_Trsf move;
  move.SetTranslation(gp_Vec(x, y, 0.0));
  return BRepBuilderAPI_Transform(shape, move, true).Shape();
}

// How many edges the faces' wires do not use exactly twice.
int badly_used_edges(const TopoDS_Shape& shape) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(shape, TopAbs_EDGE, edges);
  std::vector<int> uses(static_cast<std::size_t>(edges.Extent()) + 1, 0);
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    for (TopExp_Explorer edge(face.Current(), TopAbs_EDGE); edge.More(); edge.Next()) {
      ++uses[static_cast<std::size_t>(edges.FindIndex(edge.Current()))];
    }
  }
  int bad = 0;
  for (std::size_t i = 1; i < uses.size(); ++i) {
    bad += uses[i] == 2 ? 0 : 1;
  }
  return bad;
}

void check_solids(const char* what, const TopoDS_Shape& shape, int expected, double volume) {
  if (shape.IsNull()) {
    return;
  }
  const int    solids = port::count_of(shape, TopAbs_SOLID);
  const int    bad    = badly_used_edges(shape);
  const double held   = port::volume_of(shape);
  std::printf("%s: %d solids, %d faces, %d edges not used twice, volume %.4f of %.4f, tolerance %.1e\n", what,
              solids, port::count_of(shape, TopAbs_FACE), bad, held, volume, port::max_tolerance(shape));
  CHECK(port::valid(shape));
  CHECK(solids == expected);
  CHECK(bad == 0);
  CHECK(std::abs(held - volume) <= 2.0e-3);
}

struct Overlap {
  double length; // mm
  double joined; // mm3, the exact volume of the two tubes' union
};

constexpr Overlap kOverlaps[] = {{0.13, 62.6050}, {0.5, 61.4630}, {0.02, 62.9514}};

void test_bent_tubes_overlapping_at_their_ends_are_one_solid() {
  for (const bool spline : {false, true}) {
    for (const double tolerance : {0.0, 4.0e-6}) {
      const TopoDS_Shape tube = bent_tube(spline, tolerance);
      if (tube.IsNull()) {
        continue;
      }
      for (const Overlap& overlap : kOverlaps) {
        const TopoDS_Shape other = moved(tube, 10.0 - overlap.length, 0.0);
        for (const bool reversed : {false, true}) {
          char what[120];
          std::snprintf(what, sizeof what, "%s overlapping by %.2f mm within %.0e%s",
                        spline ? "splines" : "tori", overlap.length, tolerance, reversed ? ", reversed" : "");
          BRepAlgoAPI_Fuse fuse;
          check_solids(what, result_of(fuse, reversed ? other : tube, reversed ? tube : other), 1,
                       overlap.joined);
        }
      }
    }
  }
}

void test_the_overlap_is_cut_and_kept_alone() {
  for (const bool spline : {false, true}) {
    const TopoDS_Shape tube = bent_tube(spline, 0.0);
    if (tube.IsNull()) {
      continue;
    }
    const TopoDS_Shape other   = moved(tube, 9.87, 0.0);
    const double       overlap = 2.0 * kVolume - kOverlaps[0].joined;
    BRepAlgoAPI_Cut    cut;
    // The rest of the tube, and the wedge of its end that leans out of the
    // other one past the middle of the overlap
    check_solids(spline ? "splines, cut" : "tori, cut", result_of(cut, tube, other), 2, kVolume - overlap);
    BRepAlgoAPI_Common common;
    check_solids(spline ? "splines, common" : "tori, common", result_of(common, tube, other), 1, overlap);
  }
}

void test_tubes_moved_sideways_keep_their_lines() {
  const TopoDS_Shape tube = bent_tube(false, 0.0);
  if (tube.IsNull()) {
    return;
  }
  for (const double aside : {5.0e-8, 1.0e-5}) {
    for (const bool reversed : {false, true}) {
      const TopoDS_Shape other = moved(tube, 9.87, aside);
      char               what[80];
      std::snprintf(what, sizeof what, "tori %.0e mm aside%s", aside, reversed ? ", reversed" : "");
      BRepAlgoAPI_Fuse fuse;
      check_solids(what, result_of(fuse, reversed ? other : tube, reversed ? tube : other), 1,
                   kOverlaps[0].joined);
    }
  }
}

// Two bent tubes across each other, bent opposite ways, that touch and cross on
// top and below. Rolled about its own axis, the first has its seam beside the
// two points.
void test_tubes_crossing_beside_a_seam_stay_as_walked() {
  constexpr double kCommon = 5.3332; // mm3
  BRepAlgoAPI_Common cut_out, cut_out_other;
  TopoDS_Shape tube = result_of(
      cut_out, BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0.0, 0.0, -38.0), gp::DY(), gp::DX()), 38.0, 1.0).Shape(),
      BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -2.0, -3.0), 10.0, 4.0, 6.0).Shape());
  TopoDS_Shape across = result_of(
      cut_out_other,
      BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0.0, 0.0, 38.0), gp::DX(), gp::DZ()), 38.0, 1.0).Shape(),
      BRepPrimAPI_MakeBox(gp_Pnt(-2.0, -4.0, -3.0), 4.0, 8.0, 6.0).Shape());
  if (tube.IsNull() || across.IsNull()) {
    return;
  }
  gp_Trsf roll;
  roll.SetRotation(gp_Ax1(gp::Origin(), gp::DX()), 1.0e-3);
  tube = BRepBuilderAPI_Transform(tube, roll, true).Shape();
  for (const bool spline : {false, true}) {
    if (spline) {
      across = BRepBuilderAPI_NurbsConvert(across, true).Shape();
    }
    ShapeFix_ShapeTolerance().SetTolerance(tube, 4.0e-6);
    ShapeFix_ShapeTolerance().SetTolerance(across, 4.0e-6);
    const double both = port::volume_of(tube) + port::volume_of(across);
    for (const bool reversed : {false, true}) {
      const TopoDS_Shape& first  = reversed ? tube : across;
      const TopoDS_Shape& second = reversed ? across : tube;
      char                what[80];
      std::snprintf(what, sizeof what, "%s beside a seam%s", spline ? "a spline" : "tori",
                    reversed ? ", reversed" : "");
      BRepAlgoAPI_Common common;
      check_solids(what, result_of(common, first, second), 1, kCommon);
      BRepAlgoAPI_Fuse fuse;
      check_solids(what, result_of(fuse, first, second), 1, both - kCommon);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7122", test_bent_tubes_overlapping_at_their_ends_are_one_solid);
MITCAD_PORT_TEST("7122", test_the_overlap_is_cut_and_kept_alone);
MITCAD_PORT_TEST("7122", test_tubes_moved_sideways_keep_their_lines);
MITCAD_PORT_TEST("7122", test_tubes_crossing_beside_a_seam_stay_as_walked);
