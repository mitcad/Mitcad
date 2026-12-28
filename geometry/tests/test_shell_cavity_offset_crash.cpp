// SPDX-License-Identifier: MIT
// A crash inside one of the cavity's offsets is that offset failing, and the
// cavity goes on with its next step (mitcad#2968: acid-9's twisted tower,
// whose 1 mm roundings a 1 mm wall offsets by exactly their radius, crashed
// inside the cavity's first offset, and the crash ended the whole cavity).
// Run with MITCAD_TEST_OCCT_CRASH="shell and cavity offsets", which crashes
// the kernel's offset of the shell and the cavity's first offset as a
// segmentation fault inside them would, with OCCT's crash handlers installed
// as the application installs them.
//
// A block 40 x 30 x 20 with its four upright edges rounded 1, hollowed 1
// inside with its top removed: the cavity takes the roundings (no wider than
// the wall, whose offsets vanish) away and offsets the plain block, the
// inside corners sharp 1 from the roundings. The shell's trace names both
// crashes (the kernel's offset, after which the shell goes on to the
// cavity, and the cavity's own). One valid solid of the rounded
// block's volume less the inside 38 x 28 x 19 (3766.831853 mm3).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>

#include "../src/shell_cavity.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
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

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

void test_cavity_goes_on_after_its_offset_crashed() {
  PrimitiveSpec block;
  block.feature = "F1";
  block.kind = PrimitiveKind::Box;
  block.frame.origin = gp_Pnt(-20.0, -15.0, 0.0);
  block.a = 40.0;
  block.b = 30.0;
  block.c = 20.0;
  ShapePtr body;
  try {
    body = fillet("F2", *primitive(block),
                  {"E{F1:side0|F1:side1}", "E{F1:side1|F1:side2}", "E{F1:side2|F1:side3}", "E{F1:side3|F1:side0}"},
                  1.0);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the roundings failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  const double outer = 40.0 * 30.0 * 20.0 - 4.0 * fillet_loss(1.0) * 20.0;
  CHECK(std::abs(volume_of(body->occt()) - outer) < 1e-6);
  ShellSpec spec;
  spec.faces = {"F1:top"};
  spec.inside = 1.0;
  ShapePtr result;
  std::vector<std::string> trace;
  try {
    const detail::ShellTraceCapture capture;
    result = shell("F3", *body, spec);
    trace = capture.lines();
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the shell failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  // Both offsets crashed, each taken as its own failure: the wall below is
  // the one built after them, not one built with nothing crashed.
  const auto traced = [&trace](const char* text) {
    return std::any_of(trace.begin(), trace.end(),
                       [text](const std::string& line) { return line.find(text) != std::string::npos; });
  };
  CHECK(traced("the geometry kernel's offset crashed"));
  CHECK(traced("cavity: the inward offset crashed"));
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(wall, TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  // The void, open at the top; the walls and the floor 1 thick.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 10.0)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 19.9)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 0.5)));
  CHECK(in_solid(wall, gp_Pnt(19.5, 0.0, 10.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 14.5, 10.0)));
  CHECK(!in_solid(wall, gp_Pnt(18.5, 0.0, 10.0)));
  // The inside corner sharp at (19, 14), inside the rounding's centre line.
  CHECK(!in_solid(wall, gp_Pnt(18.9, 13.9, 10.0)));
  CHECK(in_solid(wall, gp_Pnt(19.3, 14.3, 10.0)));
  const double hollowed = volume_of(wall);
  std::printf("volume %.6f mm3\n", hollowed);
  CHECK(std::abs(hollowed - (outer - 38.0 * 28.0 * 19.0)) < 1e-3);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_cavity_offset_crash) {
  // OCCT's handlers, which turn the crash into an exception, as the
  // application installs them at its start.
  mitcad::geometry::catch_occt_crashes();
  test::guarded("test_cavity_goes_on_after_its_offset_crashed", test::test_cavity_goes_on_after_its_offset_crashed);
  if (test::failures == 0) {
    std::puts("test_shell_cavity_offset_crash: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
