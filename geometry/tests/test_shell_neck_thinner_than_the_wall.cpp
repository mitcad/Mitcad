// SPDX-License-Identifier: MIT
// A closed shell of a plate with a lofted neck thinner than twice the wall
// (mitcad#3384, a stress corpus item's Shell step, which crashed).
//
// A 10 x 10 x 1 plate with a neck joined on its top, lofted from a
// 0.4 x 0.4 square at z 1 to a circle of diameter 0.4 at z 1.4 (tangent
// edges merged, as a new loft from the panel or MCP takes it), hollowed
// 0.24 inside with no face removed and sharp joins. The geometry kernel's
// offset of the neck turns over (the neck is thinner than twice the wall);
// it took a null edge as one there and crashed. Port patch 3384 makes that
// offset not done instead, and the shell goes on to the cavity, which
// builds it: one valid solid, the plate hollow, the neck left solid. The
// body is left as it was. No crash handlers are installed here, as in the
// patch's own test: a crash ends the test.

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
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/profile.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

int solids_of(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

// The square's region at z 1 lofted to the circle's at z 1.4, as the
// model's Loft of two sketch regions builds it.
ShapePtr neck() {
  const std::vector<gp_Pnt2d> square = {gp_Pnt2d(-0.2, -0.2), gp_Pnt2d(0.2, -0.2), gp_Pnt2d(0.2, 0.2),
                                        gp_Pnt2d(-0.2, 0.2)};
  Region outline;
  Loop loop;
  std::string key = "r{";
  for (int i = 0; i < 4; ++i) {
    const auto curve = [](int k) { return "c" + std::to_string((k + 4) % 4 + 5); };
    Segment segment;
    segment.kind = SegmentKind::Line;
    segment.start = square[static_cast<std::size_t>(i)];
    segment.end = square[static_cast<std::size_t>((i + 1) % 4)];
    segment.name = curve(i) + "[" + curve(i - 1) + "," + curve(i + 1) + "]";
    key += (i == 0 ? "" : ",") + segment.name;
    loop.segments.push_back(segment);
  }
  outline.loops.push_back(loop);
  outline.name = key + "}";
  Region circle = circle_region(0.0, 0.0, 0.2);
  circle.loops[0].segments[0].name = "c2";
  circle.name = "r{c2}";
  LoftSpec spec;
  spec.feature = "F3";
  LoftSection bottom;
  LoftSection top;
  bottom.frame.origin = gp_Pnt(0.0, 0.0, 1.0);
  bottom.region = outline;
  top.frame.origin = gp_Pnt(0.0, 0.0, 1.4);
  top.region = circle;
  spec.sections = {bottom, top};
  // Tangent Edges: Merge, as a new loft from the panel or MCP takes it (the
  // circle's arcs on either side of its start one edge, that side one face).
  spec.merge_tangent = true;
  return loft(spec);
}

// The plate with the neck joined on; null where the join gives more or
// less than one solid.
ShapePtr plate_with_neck() {
  PrimitiveSpec plate;
  plate.feature = "F1";
  plate.kind = PrimitiveKind::Box;
  plate.frame.origin = gp_Pnt(-5.0, -5.0, 0.0);
  plate.a = 10.0;
  plate.b = 10.0;
  plate.c = 1.0;
  const ShapePtr lofted = neck();
  if (!lofted) {
    return nullptr;
  }
  const BooleanResult joined = boolean(BooleanOp::Join, {primitive(plate).get()}, *lofted);
  return joined.pieces.size() == 1 ? joined.pieces.front().shape : nullptr;
}

void test_built_with_the_neck_left_solid() {
  const ShapePtr body = plate_with_neck();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const double before = volume_of(body->occt());
  ShellSpec spec;
  spec.inside = 0.24;
  ShapePtr result;
  std::string refusal;
  try {
    result = shell("F4", *body, spec);
  } catch (const std::exception& error) {
    refusal = error.what();
  }
  // The body is left as it was.
  CHECK(std::abs(volume_of(body->occt()) - before) <= 1e-9 * before);
  if (!result) {
    std::printf("refused: %s\n", refusal.c_str());
    CHECK(false);
    return;
  }
  // Built by the cavity: the plate hollow between 0.24 and 0.76, the neck
  // (no thicker than twice the wall) left solid; 52.929 mm3, as the model
  // built it when the kernel's crash was caught (mitcad#2968).
  const TopoDS_Shape& wall = result->occt();
  const double after = volume_of(wall);
  std::printf("built: %d solid(s), volume %.6f of the body's %.6f mm3\n", solids_of(wall), after, before);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  CHECK(solids_of(wall) == 1);
  CHECK(std::abs(after - 52.929) < 0.01);
  CHECK(!in_solid(wall, gp_Pnt(2.0, 2.0, 0.5)));
  CHECK(in_solid(wall, gp_Pnt(2.0, 2.0, 0.1)));
  CHECK(in_solid(wall, gp_Pnt(2.0, 2.0, 0.9)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 1.2)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_neck_thinner_than_the_wall) {
  test::guarded("test_built_with_the_neck_left_solid", test::test_built_with_the_neck_left_solid);
  if (test::failures == 0) {
    std::puts("test_shell_neck_thinner_than_the_wall: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
