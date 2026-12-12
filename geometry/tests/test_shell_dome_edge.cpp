// SPDX-License-Identifier: MIT
// A sharp closed shell of a body with a dome joined onto a face, the dome
// higher than the wall but lower than twice the wall (mitcad#2968,
// mitcad#4369).
//
// A cone frustum 50 across at the bottom, 20 at the top and 50 high, with a
// ball 4 across centred on its top joined to it, hollowed 1.2 inside with no
// face removed and sharp joins. Moved into the material, the dome's sphere
// (radius 0.8) stays 0.4 clear of the top moved down by 1.2: the inside of
// the wall has no edge to meet in round the dome's foot. The dome is left
// solid (mitcad#4369): the shell is one valid solid, the frustum hollowed
// exactly as the frustum alone would be (its faces moved 1.2 in), the dome
// solid on its top, with a note that the wall does not fit under it. With
// the Rounded shell type the wall is a valid solid, hollow at the frustum's
// middle.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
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
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

ShapePtr domed_frustum() {
  PrimitiveSpec cone;
  cone.feature = "F1";
  cone.kind = PrimitiveKind::Cone;
  cone.a = 25.0;
  cone.b = 10.0;
  cone.c = 50.0;
  PrimitiveSpec ball;
  ball.feature = "F2";
  ball.kind = PrimitiveKind::Sphere;
  ball.frame.origin = gp_Pnt(0.0, 0.0, 50.0);
  ball.a = 2.0;
  const BooleanResult joined = boolean(BooleanOp::Join, {primitive(cone).get()}, *primitive(ball));
  return joined.pieces.size() == 1 ? joined.pieces.front().shape : nullptr;
}

void test_sharp_dome_left_solid() {
  const ShapePtr body = domed_frustum();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.inside = 1.2;
  ShapePtr result;
  try {
    result = shell("F3", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the sharp shell failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  // Hollow at the frustum's middle, the wall under the bottom and the top,
  // the dome solid down to the top's wall.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 25.0)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 48.5)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 0.6)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 49.4)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 51.5)));
  CHECK(in_solid(wall, gp_Pnt(1.2, 0.0, 50.5)));
  // The cavity is the frustum's faces moved 1.2 in: from z = 1.2 to 48.8,
  // the side moved in by 1.2 along its normal (the radius by 1.2 over the
  // cosine of the side's slope, 15 in 50).
  const double slope = 15.0 / 50.0;
  const double in = 1.2 * std::sqrt(1.0 + slope * slope);
  const double r1 = 25.0 - slope * 1.2 - in;
  const double r2 = 10.0 + slope * 1.2 - in;
  const double h = 47.6;
  const double expected = 3.14159265358979323846 * h / 3.0 * (r1 * r1 + r1 * r2 + r2 * r2);
  const double measured = volume_of(body->occt()) - volume_of(wall);
  std::printf("domed frustum: cavity %.4f mm3, exact %.4f mm3\n", measured, expected);
  CHECK(std::abs(measured - expected) < 1e-4 * expected);
  bool noted = false;
  for (const std::string& note : result->notes()) {
    std::printf("note: %s\n", note.c_str());
    noted = noted || note.find("left solid") != std::string::npos;
  }
  CHECK(noted);
}

void test_rounded_builds() {
  const ShapePtr body = domed_frustum();
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.inside = 1.2;
  spec.rounded = true;
  ShapePtr result;
  try {
    result = shell("F3", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the rounded shell failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(!in_solid(result->occt(), gp_Pnt(0.0, 0.0, 25.0)));
  CHECK(in_solid(result->occt(), gp_Pnt(0.0, 0.0, 0.6)));
  CHECK(in_solid(result->occt(), gp_Pnt(0.0, 0.0, 51.5)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_dome_edge) {
  test::guarded("test_sharp_dome_left_solid", test::test_sharp_dome_left_solid);
  test::guarded("test_rounded_builds", test::test_rounded_builds);
  if (test::failures == 0) {
    std::puts("test_shell_dome_edge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
