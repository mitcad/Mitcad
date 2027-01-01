// SPDX-License-Identifier: MIT
// Port patch 7212 (mitcad#7212), its intersection part: where a quadric and
// a parametric surface touch in a point and cross there, the lines of their
// section end in that point, as those of two parametric surfaces do since
// port patch 7122.
//
// A straight tube of radius 1 crosses a bent one of the same radius (a torus
// bent to 38 mm) at 45 degrees. They touch and cross at the top and at the
// bottom. The walk ended a line short of the bottom one, or walked a part of
// a line twice: Common was empty and Fuse was not valid.
//
// Beside it: at a right angle and along each other, which held before, and
// the straight tube 1e-8 to 2e-7 mm higher, less than the tolerance. Its lines
// pass the crossing 2e-4 to 8e-4 mm away and end there all the same. The last
// digits of the tube's place decide where a walked line ends and how even the
// parameter of a fitted curve is, so each is tried at two places: one had half
// of the Common, with an edge of 5 mm tolerance, and the other was right.
//
// 1e-5 mm higher the surfaces cross in no point. The higher tube passes
// over the other one at the top, and that one under it at the bottom, so
// either less the other stays in one piece, held by a bridge 1e-5 mm high.

#include <algorithm>
#include <cmath>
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

// The bent tube over x from -5 to 5, its middle at the origin.
TopoDS_Shape bent_tube(double tolerance) {
  const gp_Ax2       axes(gp_Pnt(0.0, 0.0, -38.0), gp::DY(), gp::DX());
  const TopoDS_Shape whole  = BRepPrimAPI_MakeTorus(axes, 38.0, 1.0).Shape();
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -2.0, -3.0), 10.0, 4.0, 6.0).Shape();
  BRepAlgoAPI_Common common;
  const TopoDS_Shape tube = result_of(common, whole, window);
  if (!tube.IsNull() && tolerance > 0.0) {
    ShapeFix_ShapeTolerance().SetTolerance(tube, tolerance);
  }
  return tube;
}

// The straight tube through the origin, `angle` from the x axis and `moved`
// along itself, its seam on top, as the bent one's.
TopoDS_Shape straight_tube(double angle, double length, double higher, double moved, double tolerance) {
  const gp_Dir       along(std::cos(angle), std::sin(angle), 0.0);
  const double       from = moved - 0.5 * length;
  const gp_Pnt       start(from * along.X(), from * along.Y(), higher);
  const TopoDS_Shape tube =
      BRepPrimAPI_MakeCylinder(gp_Ax2(start, along, gp::DZ()), 1.0, length).Shape();
  if (tolerance > 0.0) {
    ShapeFix_ShapeTolerance().SetTolerance(tube, tolerance);
  }
  return tube;
}

struct Pair {
  const char* what;
  double      angle;  // rad
  double      length; // mm
  double      common; // mm3
  int         left;   // solids of either tube without the other one
  // Edges of four faces in the straight tube without the bent one, and in the
  // bent one without the straight one.
  int shared[2];
};

const double kEighth = 0.25 * std::acos(-1.0);

const Pair kApart = {"at 45 degrees, apart", kEighth, 8.4853, 7.5411, 1, {0, 0}};

const Pair kPairs[] = {{"at 45 degrees", kEighth, 8.4853, 7.5411, 2, {0, 0}},
                       {"at a right angle", 2.0 * kEighth, 8.0, 5.3334, 2, {0, 0}},
                       // The two touch along the whole circle in the middle. What is
                       // left of either is two pieces that meet along half of it: the
                       // upper half, which the seam on top parts, or the lower one
                       // (port patch 7878).
                       {"along", 0.0, 8.0, 24.0318, 2, {2, 1}}};

void check_pair(const Pair& pair, double higher, double tolerance, double moved = 0.0) {
  const TopoDS_Shape straight = straight_tube(pair.angle, pair.length, higher, moved, tolerance);
  const TopoDS_Shape bent     = bent_tube(tolerance);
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
      CHECK(badly_used_edges(shapes[i]) == (i == 2 ? pair.shared[reversed ? 1 : 0] : 0));
    }
    const int left = port::count_of(shapes[2], TopAbs_SOLID);
    std::printf("%s, %.0e mm higher, moved %.1e, within %.0e%s: common %.4f of %.4f, fuse %.4f, cut %.4f "
                "in %d solids, tolerance %.1e\n",
                pair.what, higher, moved, tolerance, reversed ? ", reversed" : "", held[0], pair.common,
                held[1], held[2], left, port::max_tolerance(shapes[1]));
    CHECK(std::abs(held[0] - pair.common) <= 1.0e-3);
    CHECK(std::abs(held[1] + held[0] - volumes[0] - volumes[1]) <= 2.0e-3);
    CHECK(std::abs(held[2] + held[0] - volumes[reversed ? 1 : 0]) <= 2.0e-3);
    CHECK(port::count_of(shapes[1], TopAbs_SOLID) == 1);
    CHECK(left == pair.left);
  }
}

void test_straight_tube_across_a_bent_one_of_its_radius() {
  for (const Pair& pair : kPairs) {
    check_pair(pair, 0.0, 0.0);
    check_pair(pair, 0.0, 4.0e-6);
  }
}

void test_straight_tube_a_little_higher() {
  for (const double higher : {1.0e-8, 5.0e-8, 2.0e-7}) {
    for (const double moved : {0.0, 7.1e-6}) {
      check_pair(kPairs[0], higher, 0.0, moved);
    }
  }
  check_pair(kPairs[0], 5.0e-8, 4.0e-6);
  check_pair(kApart, 1.0e-5, 0.0);
}

} // namespace

MITCAD_PORT_TEST("7212", test_straight_tube_across_a_bent_one_of_its_radius);
MITCAD_PORT_TEST("7212", test_straight_tube_a_little_higher);
