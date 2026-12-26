// SPDX-License-Identifier: MIT
// What lies at the ends of a thread (mitcad#6703): the cones that open away
// from its cylinder on its axis (end_cones) and how far the faces of its
// grooves reach (faces_along), which the interference check measures a
// thread's countersink and chamfers by.
//
// - An M10x1.5 bore through a block 5 high with a countersink of 11 mm at 90
//   degrees: one cone, found whichever way the axis points, not for a shaft
//   of that size; its pieces left between a modelled thread's grooves as
//   one cone, the grooves run out through it, and stopped at it with flat
//   ends.
// - A shaft with a chamfer at one end and a wider cone past the other, which
//   does not open away from it.

#include <cmath>
#include <cstdio>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/reference.hpp"
#include "mitcad/geometry/thread.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kSine60 = 0.8660254037844386;
constexpr double kPitch = 1.5;
constexpr double kBore = 5.0 - 0.625 * kSine60 * kPitch;
// Where the countersink meets the bore.
constexpr double kJunction = 5.0 - (5.5 - kBore);

bool same(double a, double b) { return std::abs(a - b) < 1e-6; }

ShapePtr solid(const std::string& feature, PrimitiveKind kind, double z, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = kind;
  spec.frame.origin = kind == PrimitiveKind::Box ? gp_Pnt(-10.0, -10.0, z) : gp_Pnt(0.0, 0.0, z);
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

ShapePtr combined(BooleanOp op, const ShapePtr& body, const ShapePtr& tool) {
  const BooleanResult result = boolean(op, {body.get()}, *tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.at(0).shape;
}

CylinderFace about_z(double z, double direction, double radius, bool internal) {
  CylinderFace cylinder;
  cylinder.axis = gp_Ax1(gp_Pnt(0.0, 0.0, z), gp_Dir(0.0, 0.0, direction));
  cylinder.radius = radius;
  cylinder.internal = internal;
  return cylinder;
}

ShapePtr countersunk() {
  ShapePtr body = solid("F1", PrimitiveKind::Box, 0.0, 20.0, 20.0, 5.0);
  body = combined(BooleanOp::Cut, body, solid("F2", PrimitiveKind::Cylinder, -1.0, kBore, 0.0, 7.0));
  // From the bore's radius less 1 up to 6.5, a millimetre above the block.
  return combined(BooleanOp::Cut, body, solid("F3", PrimitiveKind::Cone, kJunction - 1.0, kBore - 1.0, 6.5, 7.5 - kBore));
}

void check_sink(const std::vector<EndCone>& cones) {
  CHECK(cones.size() == 1);
  if (cones.size() == 1) {
    CHECK(same(cones[0].junction, kJunction) && same(cones[0].near_end, kJunction));
    CHECK(same(cones[0].far_end, 5.0) && same(cones[0].slope, 1.0));
  }
}

void test_countersink() {
  const ShapePtr body = countersunk();
  check_sink(end_cones(*body, about_z(0.0, 1.0, kBore, true)));
  // The axis the other way, from the block's top.
  const std::vector<EndCone> down = end_cones(*body, about_z(5.0, -1.0, kBore, true));
  CHECK(down.size() == 1);
  if (down.size() == 1) {
    CHECK(same(down[0].junction, 5.0 - kJunction) && same(down[0].far_end, 0.0));
  }
  CHECK(end_cones(*body, about_z(0.0, 1.0, kBore, false)).empty());
  CylinderFace beside = about_z(0.0, 1.0, kBore, true);
  beside.axis.SetLocation(gp_Pnt(0.1, 0.0, 0.0));
  CHECK(end_cones(*body, beside).empty());
}

void test_grooves_at_the_countersink() {
  const ShapePtr body = countersunk();
  for (const bool flat : {false, true}) {
    ThreadSpec spec;
    spec.feature = "F9";
    spec.faces = {"F2:side0"};
    spec.pitch = kPitch;
    spec.major = 10.0;
    spec.minor = 2.0 * kBore;
    spec.pitch_diameter = 10.0 - 0.75 * kSine60 * kPitch;
    spec.flat_ends = flat;
    const ShapePtr threaded = modeled_thread(*body, spec);
    check_sink(end_cones(*threaded, about_z(0.0, 1.0, kBore, true)));
    const std::optional<std::pair<double, double>> grooves =
        faces_along(*threaded, {"F9:thread(F2:side0)"}, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)));
    CHECK(grooves.has_value());
    if (grooves) {
      // Through the cone their roots leave it where it is as wide as they.
      const double end = flat ? kJunction : 4.5;
      CHECK(std::abs(grooves->first) < 1e-4 && std::abs(grooves->second - end) < 1e-4);
    }
  }
  CHECK(!faces_along(*body, {"F9:thread(F2:side0)"}, gp_Ax1()).has_value());
}

void test_shaft() {
  ShapePtr body = solid("F1", PrimitiveKind::Cylinder, 0.0, 5.0, 0.0, 20.0);
  body = combined(BooleanOp::Join, body, solid("F2", PrimitiveKind::Cone, -2.0, 4.0, 5.0, 2.0));
  body = combined(BooleanOp::Join, body, solid("F3", PrimitiveKind::Cone, 20.0, 5.0, 8.0, 3.0));
  const std::vector<EndCone> cones = end_cones(*body, about_z(0.0, 1.0, 5.0, false));
  CHECK(cones.size() == 1);
  if (cones.size() == 1) {
    CHECK(same(cones[0].junction, 0.0) && same(cones[0].near_end, 0.0));
    CHECK(same(cones[0].far_end, -2.0) && same(cones[0].slope, 0.5));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(thread_end_cones) {
  test::guarded("test_countersink", test::test_countersink);
  test::guarded("test_grooves_at_the_countersink", test::test_grooves_at_the_countersink);
  test::guarded("test_shaft", test::test_shaft);
  if (test::failures == 0) {
    std::puts("test_thread_end_cones: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
