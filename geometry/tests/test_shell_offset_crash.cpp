// SPDX-License-Identifier: MIT
// A crash inside the geometry kernel's offset of a shell is its failure,
// and the shell goes on to the cavity, as after any failure of the kernel
// (mitcad#2968). Run with MITCAD_TEST_OCCT_CRASH="shell offset", which
// crashes the kernel's offset as a segmentation fault inside it would, with
// OCCT's crash handlers installed as the application installs them.
//
// A block 40 x 30 x 20 hollowed 2 inside with its top removed: built by the
// cavity, one valid solid with the walls 2 thick and the top open, of the
// block's volume less the inside 36 x 26 x 18 (7152 mm3).

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

void test_crash_goes_on_to_the_cavity() {
  PrimitiveSpec block;
  block.feature = "F1";
  block.kind = PrimitiveKind::Box;
  block.frame.origin = gp_Pnt(-20.0, -15.0, 0.0);
  block.a = 40.0;
  block.b = 30.0;
  block.c = 20.0;
  const ShapePtr body = primitive(block);
  ShellSpec spec;
  spec.faces = {"F1:top"};
  spec.inside = 2.0;
  ShapePtr result;
  try {
    result = shell("F2", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the shell failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 10.0)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 19.5)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 1.0)));
  CHECK(in_solid(wall, gp_Pnt(19.0, 0.0, 10.0)));
  CHECK(!in_solid(wall, gp_Pnt(17.5, 0.0, 10.0)));
  GProp_GProps props;
  BRepGProp::VolumeProperties(wall, props);
  std::printf("volume %.4f mm3\n", props.Mass());
  CHECK(std::abs(props.Mass() - 7152.0) < 1e-3);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_offset_crash) {
  // OCCT's handlers, which turn the crash into an exception, as the
  // application installs them at its start.
  mitcad::geometry::catch_occt_crashes();
  test::guarded("test_crash_goes_on_to_the_cavity", test::test_crash_goes_on_to_the_cavity);
  if (test::failures == 0) {
    std::puts("test_shell_offset_crash: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
