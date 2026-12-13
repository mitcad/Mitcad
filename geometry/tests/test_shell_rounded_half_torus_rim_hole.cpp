// SPDX-License-Identifier: MIT
// The Rounded closed shell of a thin half torus with a hole a fraction of a
// micrometre inside its outer rim and a groove along its tube (mitcad#4518,
// follow-up of mitcad#4487; the geometry rebuilt here from the stress corpus
// item's description, not its file).
//
// A torus 1000 across with a tube 1 across, the part above z = 0; a hole
// 0.12 across and 0.25 deep whose side lies 0.02 micrometres inside the
// outer rim, on the torus's seam meridian; a groove 0.2 across along the
// tube at the centre circle, its axis 0.05 above the flat face, 0.8 long;
// hollowed 0.06 inside with rounded joins. The Cut of the hole found no
// section with the torus across its seam (port patch 4518): the body kept
// part of the hole's floor outside the torus, and its Rounded shell failed
// (the offset faces did not close up).
//
// The wall is one valid solid whose cavity is the set of points 0.06 or more
// inside the body: the tube 0.88 across above z = 0.06 (790.017136 mm3)
// less its points within 0.06 of the hole's removed material (0.002961 mm3)
// and of the groove's (0.033373 mm3), counted on grids of 0.004 and 0.002
// (within 1e-4 mm3 of each other). The geometry kernel's Rounded offset of
// the same body built in the OCCT lab: 789.980803 mm3, the hole alone
// 790.014176, the groove alone 789.983764.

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

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

Frame frame(const gp_Pnt& origin, const gp_Dir& x_axis, const gp_Dir& y_axis) {
  Frame result;
  result.origin = origin;
  result.x_axis = x_axis;
  result.y_axis = y_axis;
  return result;
}

ShapePtr made(const std::string& feature, PrimitiveKind kind, const Frame& at, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = kind;
  spec.frame = at;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

ShapePtr cut(const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(BooleanOp::Cut, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

void test_rounded_shell_of_a_half_torus_with_a_hole_at_the_rim_and_a_groove() {
  const gp_Dir x(1, 0, 0);
  const gp_Dir y(0, 1, 0);
  const gp_Dir z(0, 0, 1);
  ShapePtr body = made("F1", PrimitiveKind::Torus, frame(gp_Pnt(0, 0, 0), x, y), 500.0, 0.5, 0.0);
  body = cut(body, made("F2", PrimitiveKind::Box, frame(gp_Pnt(-501.5, -501.5, -1.5), x, y), 1003.0, 1003.0, 1.5));
  body = cut(body, made("F3", PrimitiveKind::Cylinder, frame(gp_Pnt(500.43998, 0, 0), x, y), 0.06, 0.0, 0.25));
  // the groove along y (its frame's normal), its frame's x axis up
  body = cut(body, made("F4", PrimitiveKind::Cylinder, frame(gp_Pnt(500.0, -0.4, 0.05), z, x), 0.1, 0.0, 0.8));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  ShellSpec spec;
  spec.inside = 0.06;
  spec.rounded = true;
  ShapePtr result;
  try {
    result = shell("F5", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the rounded shell of the half torus with the hole at the rim failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& shelled = result->occt();
  CHECK(BRepCheck_Analyzer(shelled).IsValid());
  CHECK(count_of(shelled, TopAbs_SOLID) == 1);
  CHECK(count_of(shelled, TopAbs_SHELL) == 2);
  const double cavity = 790.017136 - 0.002961 - 0.033373;
  const double measured = volume_of(body->occt()) - volume_of(shelled);
  std::printf("rounded half torus with a hole at the rim and a groove: cavity %.6f mm3, exact %.6f mm3\n", measured,
              cavity);
  // Without the hole's wall the cavity would be 789.9838, without the
  // groove's 790.0142: the bar is a fifteenth of the hole's share.
  CHECK(std::abs(measured - cavity) <= 2e-4);
  // The wall over the groove and beside the hole; hollow above them, in the
  // tube away from them and between the hole and the centre circle.
  CHECK(in_solid(shelled, gp_Pnt(500.0, 0.0, 0.18)));
  CHECK(!in_solid(shelled, gp_Pnt(500.0, 0.0, 0.05)));
  CHECK(!in_solid(shelled, gp_Pnt(500.0, 0.0, 0.3)));
  CHECK(in_solid(shelled, gp_Pnt(500.35, 0.0, 0.1)));
  CHECK(!in_solid(shelled, gp_Pnt(500.25, 0.0, 0.1)));
  CHECK(!in_solid(shelled, gp_Pnt(-500.0, 0.0, 0.2)));
  CHECK(in_solid(shelled, gp_Pnt(-500.0, 0.0, 0.03)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_rounded_half_torus_rim_hole) {
  test::guarded("test_rounded_shell_of_a_half_torus_with_a_hole_at_the_rim_and_a_groove",
                test::test_rounded_shell_of_a_half_torus_with_a_hole_at_the_rim_and_a_groove);
  if (test::failures == 0) {
    std::puts("test_shell_rounded_half_torus_rim_hole: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
