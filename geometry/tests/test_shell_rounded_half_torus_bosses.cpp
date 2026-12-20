// SPDX-License-Identifier: MIT
// The Rounded closed shell of half a torus with bosses under its flat face
// narrower than twice the wall, near its outer rim (mitcad#4579, follow-up
// of mitcad#4517; the geometry rebuilt here from the stress corpus items'
// description, not their files).
//
// Half a torus (the part above z = 0) with a boss (a cylinder joined under
// its flat face) at the outer rim and a hole patterned 4 times along a
// quarter arc, hollowed with rounded joins:
// - torus 3.6 across its centre circle, tube 1.2; a boss 0.14 across and
//   0.14 high whose side passes 0.01 um beyond the outer rim (its top beyond
//   the rim a sliver facing its bottom); holes 0.12 across, 0.24 deep, 0.18
//   apart along an arc 0.72 in radius; wall 0.072;
// - torus 60, tube 16; two bosses 1.9 across and 1.9 high side by side,
//   0.1 um apart, their sides 0.65 inside the rim; holes 1.6 across, 3.2
//   deep, 2.4 apart along an arc 9.6 in radius, the last one running over a
//   boss (its floor there the boss's top); wall 0.96.
// The geometry kernel's arc-join offset fails on a boss narrower than the
// wall wherever it stands (OCCT lab: a boss of radius 1 under a box's face
// offsets while the wall is under 1 and fails above it: the boss's side
// moved in by the wall has a negative radius, and the tube round its foot is
// a torus crossing its own axis). The cavity keeps such a boss solid: the
// boss is taken away (its sliver top, and the floor of a hole running over
// it, with it), and the cavity built on the body without it.
//
// The wall is one valid solid, the bosses solid, whose cavity is the set of
// points the wall or more inside the body without its bosses. The cavity's
// volume was measured on the geometry kernel's own offset with every offset
// face intersected with every other (OCCT lab, the bodies rebuilt the same
// way): 4.06014382852 and 12050.7642671 mm3; for the small item also with
// its boss (the cavity dips a little over the boss), 4.06018285723. Hollow
// in the tube; the bosses and the wall along the flat face solid.
//
// (mitcad#4982) A cavity cut that takes nothing out of the body is no shell,
// whatever the volumes of the body with its faces split say; in a closed
// shell it must enclose a void, and the result holds no point inside the
// cavity: the large item, shelled three times in the process, gets two
// shells each time (the log line gives the count).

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

// The one piece of a boolean, or null.
ShapePtr one_of(BooleanOp op, const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(op, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

struct Boss {
  double x;
  double y;
};

struct Item {
  const char* name;
  double ring;              // the torus's centre circle radius
  double tube;              // its tube radius
  std::vector<Boss> bosses; // the bosses' axes
  double boss_r;            // their radius
  double boss_h;            // their height under the flat face
  double arc;               // the radius of the arc the holes are patterned along
  double step;              // their distance along it
  double hole_r;            // their radius
  double hole_h;            // their depth
  double wall;
  double body;              // the body's volume
  double cavity;            // the cavity of the body without its bosses
  double exact;             // the cavity of the body (0: not measured)
};

void check_item(const Item& item) {
  const double e = item.ring + item.tube + 1.0;
  ShapePtr body =
      one_of(BooleanOp::Cut, made("F1", PrimitiveKind::Torus, gp_Pnt(0, 0, 0), item.ring, item.tube, 0),
             made("F2", PrimitiveKind::Box, gp_Pnt(-e, -e, -item.tube - 1.0), 2.0 * e, 2.0 * e, item.tube + 1.0));
  int uid = 3;
  for (const Boss& boss : item.bosses) {
    body = one_of(BooleanOp::Join, body,
                  made("F" + std::to_string(uid++), PrimitiveKind::Cylinder, gp_Pnt(boss.x, boss.y, -item.boss_h),
                       item.boss_r, 0, item.boss_h));
  }
  // The holes along a quarter arc starting at the centre circle's point on
  // the x axis, its centre `arc` along y from there.
  for (int i = 0; i < 4 && body; ++i) {
    const double t = i * item.step / item.arc;
    const gp_Pnt at(item.ring + item.arc * std::sin(t), item.arc - item.arc * std::cos(t), 0.0);
    body = one_of(BooleanOp::Cut, body,
                  made("F" + std::to_string(uid++), PrimitiveKind::Cylinder, at, item.hole_r, 0, item.hole_h));
  }
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  // Each step's line reaches the log before the next one starts.
  std::printf("%s: body %.6f mm3, shelling\n", item.name, volume_of(body->occt()));
  std::fflush(stdout);
  CHECK(std::abs(volume_of(body->occt()) - item.body) <= 1e-7 * item.body);
  ShellSpec spec;
  spec.inside = item.wall;
  spec.rounded = true;
  ShapePtr result;
  try {
    result = shell("F20", *body, spec);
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
  std::printf("%s: cavity %.6f mm3, without the bosses %.6f, exact %.6f; %d shells\n", item.name, measured,
              item.cavity, item.exact, count_of(shelled, TopAbs_SHELL));
  std::fflush(stdout);
  // The cavity without the bosses (or, where measured, the exact one),
  // within 1.5e-5 of it; a wall that left a hole's crossing walls apart or
  // hollowed a boss is far off.
  const double within = 1.5e-5 * item.cavity;
  CHECK(std::abs(measured - item.cavity) <= within ||
        (item.exact > 0.0 && std::abs(measured - item.exact) <= within));
  // Hollow in the tube opposite the bosses and at the middle of the tube
  // over them; each boss solid half way down its axis; the wall along the
  // flat face beside the first hole, and between a boss and the rim.
  CHECK(!in_solid(shelled, gp_Pnt(-item.ring, 0, 0.5 * item.tube)));
  CHECK(!in_solid(shelled, gp_Pnt(item.ring, -0.5 * item.tube, 0.5 * item.tube)));
  for (const Boss& boss : item.bosses) {
    CHECK(in_solid(shelled, gp_Pnt(boss.x, boss.y, -0.5 * item.boss_h)));
    CHECK(in_solid(shelled, gp_Pnt(boss.x, boss.y, 0.1 * item.wall)));
  }
  CHECK(in_solid(shelled, gp_Pnt(item.ring, -item.hole_r - 0.5 * item.wall, 0.5 * item.wall)));
}

void test_rounded_shell_of_a_small_half_torus_with_a_boss_past_its_rim() {
  check_item({"half torus 3.6 / 1.2, boss 0.14", 1.8, 0.6, {{2.33001, 0.0}}, 0.07, 0.14, 0.72, 0.18, 0.06, 0.24,
              0.072, 6.38680478215, 4.06014382852, 4.06018285723});
}

// (mitcad#4982) Three times in the process: the geometry kernel's maps are
// keyed by the shapes' addresses, so its steps can differ from one shelling
// to the next; in some runs a cavity cut that took nothing out passed as
// the shell (the body's volume, the cavity left in).
void test_rounded_shell_of_a_half_torus_with_two_bosses_near_its_rim() {
  for (int run = 0; run < 3; ++run) {
    check_item({"half torus 60 / 16, bosses 1.9", 30.0, 8.0, {{36.4, -0.95005}, {36.4, 0.95005}}, 0.95, 1.9, 9.6,
                2.4, 0.8, 3.2, 0.96, 18934.6839025, 12050.7642671, 0.0});
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_rounded_half_torus_bosses) {
  // OCCT's handlers, which turn a crash inside the kernel's offset into its
  // failure, as the application installs them at its start (mitcad#4631,
  // as in shell_rounded_half_torus_holes): the kernel's offset of a half
  // torus with rounded joins at times reads through a null pointer
  // (mitcad#4661), which without the handlers ended the test's process
  // before Shell could build the cavity instead.
  mitcad::geometry::catch_occt_crashes();
  test::guarded("test_rounded_shell_of_a_small_half_torus_with_a_boss_past_its_rim",
                test::test_rounded_shell_of_a_small_half_torus_with_a_boss_past_its_rim);
  test::guarded("test_rounded_shell_of_a_half_torus_with_two_bosses_near_its_rim",
                test::test_rounded_shell_of_a_half_torus_with_two_bosses_near_its_rim);
  if (test::failures == 0) {
    std::puts("test_shell_rounded_half_torus_bosses: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
