// SPDX-License-Identifier: MIT
// The stress items' spline plate with a notch on the outer edge of its top,
// shelled 0.24 mm inside with no face removed (a closed void) (mitcad#4424,
// OCCT port patch 4424; follow-up of mitcad#4393). The geometry kernel's
// offset inside, the cavity, was not done: the section of the top's offset
// with the side's, closed all round the plate and cut by the offsets of the
// notch's walls, was not trimmed (a point inside the flat outline has a
// nearest point of the curve on the far side of the plate too, and the arc
// over the notch was taken for one over the edge beyond it), the side's
// offset got no loop, and Shell refused with "the offset faces do not close
// up".
//
// The plate: a closed periodic spline through (500, 0), (379, 75.7), (0, 90),
// (-379, 75.7), (-500, 0), (-329, -65.7), (0, -110), (329, -65.7) extruded
// 1 up, a 0.48 square notch 0.5 deep centred on the top's outer edge at +Y
// (x -0.24..0.24, y 89.76..90.24, z 0.5..1); also with a hole 0.4 across
// and 0.4 deep at the top's centre (the stress item with the hole). Each
// shelled 0.24 inside, sharp: one valid solid with one void (two shells);
// the void in the middle and at both ends, under the top beside the notch's
// back wall and in the 0.02 between the bottom's wall and the notch floor's;
// the walls, the material round the notch and the notch itself as they
// should be.

#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <NCollection_HArray1.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 0.24;

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool in_solid(const TopoDS_Shape& shape, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(shape, gp_Pnt(x, y, z), 1e-7);
  return classifier.State() == TopAbs_IN;
}

// The notched plate (see the header), with the hole at the top's centre
// when asked, its faces named N1, N2, ...; null where a cut fails.
ShapePtr notched_plate(bool hole) {
  const double xy[8][2] = {{500.0, 0.0},   {379.0, 75.7},   {0.0, 90.0},  {-379.0, 75.7},
                           {-500.0, 0.0},  {-329.0, -65.7}, {0.0, -110.0}, {329.0, -65.7}};
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, 8);
  for (int i = 0; i < 8; ++i) {
    points->SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
  }
  GeomAPI_Interpolate interpolate(points, true, 1.0e-5);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  if (!interpolate.IsDone()) {
    return nullptr;
  }
  const TopoDS_Face base =
      BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(interpolate.Curve()).Edge()).Wire(), true);
  TopoDS_Shape body = BRepPrimAPI_MakePrism(base, gp_Vec(0, 0, 1.0)).Shape();
  BRepAlgoAPI_Cut notch(body, BRepPrimAPI_MakeBox(gp_Pnt(-0.24, 89.76, 0.5), 0.48, 0.48, 0.5).Shape());
  CHECK(notch.IsDone() && !notch.HasErrors());
  if (!notch.IsDone() || notch.HasErrors()) {
    return nullptr;
  }
  body = notch.Shape();
  if (hole) {
    BRepAlgoAPI_Cut bore(body, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0.6), gp_Dir(0, 0, 1)), 0.2, 0.4).Shape());
    CHECK(bore.IsDone() && !bore.HasErrors());
    if (!bore.IsDone() || bore.HasErrors()) {
      return nullptr;
    }
    body = bore.Shape();
  }
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

void check_shelled(bool hole, const char* what) {
  const ShapePtr body = notched_plate(hole);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.inside = kWall;
  spec.rounded = false;
  ShapePtr result;
  try {
    result = shell("F9", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the shell failed: %s\n", what, error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "%s: note: %s\n", what, note.c_str());
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  // The void: the middle, both ends, under the top beside the notch's back
  // wall (its offset at y 89.52), and between the bottom's wall (0.24) and
  // the notch floor's (0.26) under the notch.
  CHECK(!in_solid(wall, 0.0, 30.0, 0.5));
  CHECK(!in_solid(wall, -400.0, 0.0, 0.5));
  CHECK(!in_solid(wall, 400.0, -20.0, 0.5));
  CHECK(!in_solid(wall, 0.0, 89.4, 0.7));
  CHECK(!in_solid(wall, 0.0, 89.6, 0.25));
  // The walls: the bottom, the top, round the notch's back wall and floor,
  // and beside the notch.
  CHECK(in_solid(wall, 0.0, 30.0, 0.12));
  CHECK(in_solid(wall, 0.0, 30.0, 0.88));
  CHECK(in_solid(wall, 0.0, 89.6, 0.7));
  CHECK(in_solid(wall, 0.0, 89.6, 0.4));
  CHECK(in_solid(wall, 0.36, 89.9, 0.8));
  // The notch stays open.
  CHECK(!in_solid(wall, 0.0, 89.9, 0.8));
}

void test_notched_plate() {
  check_shelled(false, "the notched plate");
}

void test_notched_plate_with_a_hole() {
  check_shelled(true, "the notched plate with a hole");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_closed_void_notched_plate) {
  test::guarded("test_notched_plate", test::test_notched_plate);
  test::guarded("test_notched_plate_with_a_hole", test::test_notched_plate_with_a_hole);
  if (test::failures == 0) {
    std::puts("test_shell_closed_void_notched_plate: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
