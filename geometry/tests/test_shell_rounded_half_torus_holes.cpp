// SPDX-License-Identifier: MIT
// The Rounded closed shell of half a torus with holes in its flat face
// narrower than the wall, patterned so close that their walls cross
// (mitcad#4517, follow-up of mitcad#4487; the geometry rebuilt here from
// the stress corpus items' description, not their files).
//
// Half a torus (the part above z = 0) with a hole whose side comes within
// 0.1 um of the flat face's outer rim and a hole patterned 6 times round a
// point of the centre circle, 2.4 (0.18) from it, hollowed with rounded
// joins:
// - torus 60 across its centre circle, tube 16; holes 1.9 and 1.6 across,
//   4 and 3.2 deep; wall 0.96;
// - torus 3.6, tube 1.2; holes 0.14 and 0.12 across, 0.3 and 0.24 deep;
//   wall 0.072.
// The patterned holes are narrower than the wall and their walls overlap:
// the geometry kernel's offset, which meets the offset of each face only
// with those of the faces beside it, gave several solids (and on 0.88.0
// crashed or raised a map lookup error), and the cavity did not fill the
// holes because the torus rounding the rim of a floor crosses its own axis
// where the wall is wider than the hole's radius.
//
// The wall is one valid solid whose cavity is the set of points the wall or
// more inside the body. The cavity's volume was measured on the geometry
// kernel's own offset with every offset face intersected with every other
// (OCCT lab case 4517-half-torus-holes-at-rims-arc-join's bodies): 11981.0882
// and 4.03086157 mm3; with the rim hole's floor, a part thinner than the
// wall, taken away first (the cavity keeps such parts solid), 11980.9971 and
// 4.03082876. Hollow at the pattern's centre, the wall between the holes.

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
#include "mitcad/geometry/guard.hpp"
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

ShapePtr made(const std::string& feature, PrimitiveKind kind, const gp_Pnt& origin, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = kind;
  spec.frame.origin = origin;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

// The one piece of a cut, or null.
ShapePtr cut(const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(BooleanOp::Cut, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

struct Item {
  const char* name;
  double ring;     // the torus's centre circle radius
  double tube;     // its tube radius
  double rim_x;    // the hole at the rim: its axis on the x axis
  double rim_r;    // its radius
  double rim_h;    // its depth
  double spread;   // the patterned hole's axis from the pattern's centre
  double hole_r;   // its radius
  double hole_h;   // its depth
  double wall;
  double body;     // the body's volume
  double cavity;   // the exact cavity
  double trimmed;  // the cavity with the rim hole's floor taken away
};

void check_item(const Item& item) {
  const double kPi = std::acos(-1.0);
  const double e = item.ring + item.tube + 1.0;
  ShapePtr body = cut(made("F1", PrimitiveKind::Torus, gp_Pnt(0, 0, 0), item.ring, item.tube, 0),
                      made("F2", PrimitiveKind::Box, gp_Pnt(-e, -e, -item.tube - 1.0), 2.0 * e, 2.0 * e,
                           item.tube + 1.0));
  body = cut(body, made("F3", PrimitiveKind::Cylinder, gp_Pnt(item.rim_x, 0, 0), item.rim_r, 0, item.rim_h));
  for (int i = 0; i < 6 && body; ++i) {
    const double angle = i * kPi / 3.0;
    const gp_Pnt at(item.ring + item.spread * std::cos(angle), item.spread * std::sin(angle), 0.0);
    body = cut(body, made("F" + std::to_string(4 + i), PrimitiveKind::Cylinder, at, item.hole_r, 0, item.hole_h));
  }
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(std::abs(volume_of(body->occt()) - item.body) <= 1e-7 * item.body);
  ShellSpec spec;
  spec.inside = item.wall;
  spec.rounded = true;
  ShapePtr result;
  try {
    result = shell("F10", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the rounded shell failed: %s\n", item.name, error.what());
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
  const double measured = volume_of(body->occt()) - volume_of(shelled);
  std::printf("%s: cavity %.6f mm3, exact %.6f (%.6f with the rim hole's floor taken away)\n", item.name, measured,
              item.cavity, item.trimmed);
  // Either cavity, within a third of what tells them apart (about 8e-6 of
  // the cavity); a wall that kept the holes' crossing walls apart or left
  // the pattern's centre solid is far off.
  const double within = 1.5e-5 * item.cavity;
  CHECK(std::abs(measured - item.cavity) <= within || std::abs(measured - item.trimmed) <= within);
  // Hollow at the pattern's centre, in the tube away from the holes and
  // above a hole's floor past the wall; the wall between two neighbouring
  // holes, beside a hole, over its floor and along the flat face.
  const double s = item.spread;
  const double z = 0.5 * item.hole_h;
  CHECK(!in_solid(shelled, gp_Pnt(item.ring, 0, z)));
  CHECK(!in_solid(shelled, gp_Pnt(-item.ring, 0, 0.5 * item.tube)));
  CHECK(!in_solid(shelled, gp_Pnt(item.ring + s, 0, item.hole_h + 1.4 * item.wall)));
  CHECK(in_solid(shelled, gp_Pnt(item.ring + 0.75 * s, 0.25 * s, z)));
  CHECK(in_solid(shelled, gp_Pnt(item.ring + s + item.hole_r + 0.5 * item.wall, 0, z)));
  CHECK(in_solid(shelled, gp_Pnt(item.ring + s, 0, item.hole_h + 0.6 * item.wall)));
  CHECK(in_solid(shelled, gp_Pnt(-item.ring, 0, 0.5 * item.wall)));
}

void test_rounded_shell_of_a_half_torus_with_holes_narrower_than_the_wall() {
  check_item({"half torus 60 / 16", 30.0, 8.0, 37.0499, 0.95, 4.0, 2.4, 0.8, 3.2, 0.96, 18901.43418337778,
              11981.0882393005, 11980.99712337272});
}

void test_rounded_shell_of_a_small_half_torus_with_holes_narrower_than_the_wall() {
  check_item({"half torus 3.6 / 1.2", 1.8, 0.6, 2.3299, 0.07, 0.3, 0.18, 0.06, 0.24, 0.072, 6.375322962939657,
              4.03086156762564, 4.030828755294133});
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_rounded_half_torus_holes) {
  // OCCT's handlers, which turn a crash inside the kernel's offset into its
  // failure, as the application installs them at its start (mitcad#4631):
  // the kernel's offset of these bodies with rounded joins reads through a
  // null pointer in about one run of three or four (it raises a map lookup
  // error in the others; with or without OCCT port patch 4384), and
  // without the handlers that ended the test's process in about four runs
  // of five, before Shell could build the cavity instead.
  mitcad::geometry::catch_occt_crashes();
  test::guarded("test_rounded_shell_of_a_half_torus_with_holes_narrower_than_the_wall",
                test::test_rounded_shell_of_a_half_torus_with_holes_narrower_than_the_wall);
  test::guarded("test_rounded_shell_of_a_small_half_torus_with_holes_narrower_than_the_wall",
                test::test_rounded_shell_of_a_small_half_torus_with_holes_narrower_than_the_wall);
  if (test::failures == 0) {
    std::puts("test_shell_rounded_half_torus_holes: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
