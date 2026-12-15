// SPDX-License-Identifier: MIT
// A tall cone frustum with a boss flush with its top rim, shelled 0.06 mm
// inside with no face removed (a closed void) (mitcad#4663, the stress item
// S6733 rebuilt; OCCT port patch 4663). The cone about Z is 6 across at
// Z = 0 and 1 across at the top, 1000 tall; the boss 1 across and 0.5 tall
// stands on its whole top face, so that the boss's side meets the cone's
// side at a concave crease of 0.143 degrees (the cone's half-angle). The
// geometry kernel's offset inside, and the cavity's, were not done, and
// Shell refused with "the offset faces do not close up".
//
// The body shelled 0.06 inside, sharp: one valid solid with one void (two
// shells), the wall's volume that of the body less its offset; the void
// along the cone, at the crease and in the boss; the walls of the bottom, the
// cone's side, the crease, the boss's side and its top where they should be.

#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 0.06;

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

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

// The cone with the flush boss, its faces named B1, B2, ...; null where the
// fuse fails.
ShapePtr cone_with_boss() {
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 3.0, 0.5, 1000.0).Shape();
  const TopoDS_Shape boss = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 1000.0), gp_Dir(0, 0, 1)), 0.5, 0.5).Shape();
  BRepAlgoAPI_Fuse fuse(cone, boss);
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  if (!fuse.IsDone() || fuse.HasErrors()) {
    return nullptr;
  }
  const TopoDS_Shape body = fuse.Shape();
  // The bottom, the cone's side, the boss's side and its top.
  CHECK(count_of(body, TopAbs_FACE) == 4);
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"B" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

void test_cone_with_flush_boss() {
  const ShapePtr body = cone_with_boss();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.inside = kWall;
  spec.rounded = false;
  ShapePtr result;
  try {
    result = shell("F1", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the shell failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "note: %s\n", note.c_str());
  }
  // A whole wall: no face left solid or run past.
  CHECK(result->notes().empty());
  const TopoDS_Shape& wall = result->occt();
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  // The body (11257.77) less its offset 0.06 inside (10607.59): the cone
  // frustum from Z = 0.06, its radius 2.9398498 at its foot, up to where it
  // meets the boss's cylinder of radius 0.44, and that cylinder up to
  // Z = 1000.44.
  const double volume = volume_of(wall);
  std::fprintf(stderr, "the wall's volume: %.4f\n", volume);
  CHECK(std::abs(volume - 650.18) < 0.5);
  // The void: along the cone, just under and over the crease, in the boss.
  CHECK(!in_solid(wall, 0.0, 0.0, 500.0));
  CHECK(!in_solid(wall, 1.0, 0.0, 10.0));
  CHECK(!in_solid(wall, 0.0, 0.0, 999.99));
  CHECK(!in_solid(wall, 0.4, 0.0, 1000.01));
  CHECK(!in_solid(wall, 0.0, 0.0, 1000.3));
  // The walls: the bottom, the cone's side, the crease from both sides, the
  // boss's side and its top.
  CHECK(in_solid(wall, 0.0, 0.0, 0.03));
  CHECK(in_solid(wall, 1.72, 0.0, 500.0));
  CHECK(in_solid(wall, 0.47, 0.0, 999.99));
  CHECK(in_solid(wall, 0.0, 0.47, 1000.01));
  CHECK(in_solid(wall, -0.47, 0.0, 1000.3));
  CHECK(in_solid(wall, 0.0, 0.0, 1000.47));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_closed_cone_flush_boss) {
  test::guarded("test_cone_with_flush_boss", test::test_cone_with_flush_boss);
  if (test::failures == 0) {
    std::puts("test_shell_closed_cone_flush_boss: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
