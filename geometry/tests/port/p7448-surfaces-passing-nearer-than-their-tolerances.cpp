// SPDX-License-Identifier: MIT
// Port patch 7448 (mitcad#7448): two surfaces that pass each other nearer than
// the tolerances where they almost touch and cross have a section of two
// branches there, and the boolean keeps them apart.
//
// A straight tube of radius 1 across a bent one of the same radius (a torus
// bent to 38 mm), 2e-6 to 8.05e-6 mm higher, all tolerances 4e-6 mm: together
// with the fuzzy value 8.1e-6 mm. The two seams have a vertex in common where
// the tubes almost touch, and the branches go through the bent one's seam 0.002
// to 0.013 mm on both sides of it. Common was empty at 45 degrees, Fuse not
// valid at 20 degrees, with a vertex 0.015 mm wide, and Cut had edges on more
// than two faces at a right angle.
//
// Beside it: the straight tube lower, where the branches go through its own
// seam, also nearer than 2e-6 mm, a pair whose seam only the section splits, and
// two bent tubes. Tubes that touch are in the tests of patch 7212, those farther
// apart than the tolerances in the test of patch 7350.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BOPAlgo_PaveFiller.hxx>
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

const double kTolerance = 4.0e-6;

TopoDS_Shape result_of(BRepAlgoAPI_BooleanOperation& operation, const TopoDS_Shape& object,
                       const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true); // of the intersection, when it is not given
  operation.SetRunParallel(true);
  operation.Build();
  CHECK(operation.IsDone());
  return operation.IsDone() ? operation.Shape() : TopoDS_Shape();
}

// How many edges do not have two faces.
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

TopoDS_Shape within(const TopoDS_Shape& shape) {
  ShapeFix_ShapeTolerance().SetTolerance(shape, kTolerance);
  return shape;
}

// The bent tube over x from -5 to 5, its middle at the origin.
TopoDS_Shape bent_tube() {
  const gp_Ax2       axes(gp_Pnt(0.0, 0.0, -38.0), gp::DY(), gp::DX());
  const TopoDS_Shape whole  = BRepPrimAPI_MakeTorus(axes, 38.0, 1.0).Shape();
  const TopoDS_Shape window = BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -2.0, -3.0), 10.0, 4.0, 6.0).Shape();
  BRepAlgoAPI_Common common;
  const TopoDS_Shape tube = result_of(common, whole, window);
  return tube.IsNull() ? tube : within(tube);
}

// The straight tube, 8 mm long, `degrees` from the x axis, its seam on top.
TopoDS_Shape straight_tube(double degrees, double higher) {
  const double angle = degrees * std::acos(-1.0) / 180.0;
  const gp_Dir along(std::cos(angle), std::sin(angle), 0.0);
  const gp_Pnt start(-4.0 * along.X(), -4.0 * along.Y(), higher);
  return within(BRepPrimAPI_MakeCylinder(gp_Ax2(start, along, gp::DZ()), 1.0, 8.0).Shape());
}

// Common, Fuse and Cut in both orders: one valid solid each, every edge of two
// faces, `common` mm3 in common and volumes that agree with it.
void check_pair(const char* what, double higher, const TopoDS_Shape& one, const TopoDS_Shape& other,
                double in_common) {
  const double volumes[2] = {port::volume_of(one), port::volume_of(other)};
  for (const bool reversed : {false, true}) {
    const TopoDS_Shape& first  = reversed ? other : one;
    const TopoDS_Shape& second = reversed ? one : other;
    // One intersection for the three.
    NCollection_List<TopoDS_Shape> both;
    both.Append(first);
    both.Append(second);
    BOPAlgo_PaveFiller filler;
    filler.SetArguments(both);
    filler.SetNonDestructive(true);
    filler.SetRunParallel(true);
    filler.Perform();
    CHECK(!filler.HasErrors());
    if (filler.HasErrors()) {
      return;
    }
    BRepAlgoAPI_Common common(filler);
    BRepAlgoAPI_Fuse   fuse(filler);
    BRepAlgoAPI_Cut    cut(filler);
    const TopoDS_Shape shapes[3] = {result_of(common, first, second), result_of(fuse, first, second),
                                    result_of(cut, first, second)};
    const char* const  names[3]  = {"common", "fuse", "cut"};
    double             held[3]   = {0.0, 0.0, 0.0};
    for (int i = 0; i < 3; ++i) {
      if (shapes[i].IsNull()) {
        return;
      }
      held[i] = port::volume_of(shapes[i]);
      const bool is_valid = port::valid(shapes[i]);
      const int  badly    = badly_used_edges(shapes[i]);
      const int  solids   = port::count_of(shapes[i], TopAbs_SOLID);
      if (!is_valid || badly != 0 || solids != 1) {
        std::printf("%s, %.2e mm higher%s: %s is %s, %d solids, %d edges not used twice\n", what, higher,
                    reversed ? ", reversed" : "", names[i], is_valid ? "valid" : "not valid", solids, badly);
      }
      CHECK(is_valid);
      CHECK(badly == 0);
      CHECK(solids == 1);
    }
    std::printf("%s, %.2e mm higher%s: common %.4f of %.4f, fuse %.4f, cut %.4f, tolerance %.1e\n", what, higher,
                reversed ? ", reversed" : "", held[0], in_common, held[1], held[2],
                port::max_tolerance(shapes[1]));
    CHECK(std::abs(held[0] - in_common) <= 1.0e-3);
    CHECK(std::abs(held[1] + held[0] - volumes[0] - volumes[1]) <= 2.0e-3);
    CHECK(std::abs(held[2] + held[0] - volumes[reversed ? 1 : 0]) <= 2.0e-3);
  }
}

struct Angle {
  const char* name;
  double      degrees;
  double      common; // mm3
};

constexpr Angle kAngles[] = {{"tubes at a right angle", 90.0, 5.3334},
                             {"tubes at 45 degrees", 45.0, 7.5411},
                             {"tubes at 20 degrees", 20.0, 14.7437}};

void test_tubes_nearer_than_their_tolerances() {
  const TopoDS_Shape bent = bent_tube();
  if (bent.IsNull()) {
    return;
  }
  for (const Angle& angle : kAngles) {
    for (const double higher : {2.0e-6, 4.0e-6, 7.0e-6, 8.05e-6}) {
      check_pair(angle.name, higher, straight_tube(angle.degrees, higher), bent, angle.common);
    }
  }
}

void test_straight_tube_lower() {
  const TopoDS_Shape bent = bent_tube();
  if (bent.IsNull()) {
    return;
  }
  for (const Angle& angle : kAngles) {
    check_pair(angle.name, -7.0e-6, straight_tube(angle.degrees, -7.0e-6), bent, angle.common);
  }
}

// Nearer still, where the walk of the section ends a line between the branches
// or walks one twice: the lines are led along the branches then.
void test_lines_led_along_the_branches() {
  const TopoDS_Shape bent = bent_tube();
  if (bent.IsNull()) {
    return;
  }
  check_pair(kAngles[0].name, -1.71e-6, straight_tube(kAngles[0].degrees, -1.71e-6), bent, kAngles[0].common);
  check_pair(kAngles[1].name, -8.93e-7, straight_tube(kAngles[1].degrees, -8.93e-7), bent, kAngles[1].common);
}

// The edge/face step finds the seam's crossings a little aside here and leaves
// them out: the ends of the section's lines split the seam afterwards, as in
// the pair at 20 degrees, 2e-6 mm higher. Common was empty.
void test_seam_split_by_the_section() {
  const TopoDS_Shape bent = bent_tube();
  if (bent.IsNull()) {
    return;
  }
  const double degrees = 14.0931588, higher = 3.10282e-6;
  check_pair("tubes at 14.09 degrees", higher, straight_tube(degrees, higher), bent, 17.5814);
}

// The second one is bent upwards, across the first.
void test_two_bent_tubes() {
  const TopoDS_Shape bent = bent_tube();
  if (bent.IsNull()) {
    return;
  }
  const double       higher = 7.0e-6;
  const gp_Ax2       axes(gp_Pnt(0.0, 0.0, 38.0 + higher), gp::DX(), gp::DZ());
  const TopoDS_Shape whole = BRepPrimAPI_MakeTorus(axes, 38.0, 1.0).Shape();
  const TopoDS_Shape window =
      BRepPrimAPI_MakeBox(gp_Pnt(-2.0, -4.0, -3.0 + higher), 4.0, 8.0, 6.0).Shape();
  BRepAlgoAPI_Common common;
  const TopoDS_Shape other = result_of(common, whole, window);
  if (!other.IsNull()) {
    check_pair("bent tubes", higher, within(other), bent, 5.3332);
  }
}

} // namespace

MITCAD_PORT_TEST("7448", test_tubes_nearer_than_their_tolerances);
MITCAD_PORT_TEST("7448", test_straight_tube_lower);
MITCAD_PORT_TEST("7448", test_lines_led_along_the_branches);
MITCAD_PORT_TEST("7448", test_seam_split_by_the_section);
MITCAD_PORT_TEST("7448", test_two_bent_tubes);
