// SPDX-License-Identifier: MIT
// A sharp closed shell of a body with a dome joined onto a face, the dome
// higher than the wall but lower than twice the wall (mitcad#2968).
//
// A cone frustum 50 across at the bottom, 20 at the top and 50 high, with a
// ball 4 across centred on its top joined to it, hollowed 1.2 inside with no
// face removed and sharp joins. Moved into the material, the dome's sphere
// (radius 0.8) stays 0.4 clear of the top moved down by 1.2: the inside of
// the wall has no edge to meet in round the dome's foot, and a sharp wall
// has no answer there. The shell is refused in words, saying so, never a
// body built otherwise. With the Rounded shell type the wall is a valid
// solid, hollow at the frustum's middle.

#include <cstdio>
#include <exception>
#include <string>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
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

void test_sharp_refused_in_words() {
  const ShapePtr body = domed_frustum();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.inside = 1.2;
  std::string refusal;
  try {
    shell("F3", *body, spec);
  } catch (const std::exception& error) {
    refusal = error.what();
  }
  std::printf("refused: %s\n", refusal.c_str());
  CHECK(refusal.find("the faces that meet at an edge have inside walls that do not meet there at this "
                     "thickness, so the wall cannot keep that edge sharp") != std::string::npos);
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
  test::guarded("test_sharp_refused_in_words", test::test_sharp_refused_in_words);
  test::guarded("test_rounded_builds", test::test_rounded_builds);
  if (test::failures == 0) {
    std::puts("test_shell_dome_edge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
