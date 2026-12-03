// SPDX-License-Identifier: MIT
// A draft of a cylinder's or cone's side whose drafted cone has its apex
// within the face is refused (mitcad#2982): the geometry kernel takes the
// drafted radius's size where it comes out negative, and the face ran
// through the apex and widened again (an hourglass of millions of mm3 from
// a rod of 785). Two designs of the stress corpus: a rod of diameter 1,
// 1000 long, drafted 3 degrees inward about its bottom (its radius 0.5 -
// z tan 3 is zero at z = 9.5); a cone frustum of diameter 6 at its foot and
// 1 at its top, 1000 high, drafted 3 degrees the same way (zero at z = 57).
// A rod 10 long drafted 2 degrees (zero at z = 14.3) is a valid cone.

#include <cmath>
#include <cstdio>
#include <string>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>

#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

ShapePtr rod(double radius, double top_radius, double height) {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = top_radius > 0.0 ? PrimitiveKind::Cone : PrimitiveKind::Cylinder;
  spec.a = radius;
  spec.b = top_radius;
  spec.c = height;
  return primitive(spec);
}

// The error of a draft of the rod's side by `degrees` about its bottom
// face; empty when it builds.
std::string refusal(const ShapePtr& body, double degrees, ShapePtr* made = nullptr) {
  DraftSpec spec;
  spec.faces = {"F1:side0"};
  spec.plane = Tool::of_face(body, "F1:bottom");
  spec.angle = degrees * kPi / 180.0;
  try {
    const ShapePtr result = draft("F2", *body, spec);
    if (made != nullptr) {
      *made = result;
    }
    return "";
  } catch (const std::exception& error) {
    return error.what();
  }
}

void test_rod_drafted_through_its_apex() {
  const std::string error = refusal(rod(0.5, 0.0, 1000), 3);
  std::printf("rod: %s\n", error.c_str());
  CHECK(error.find("narrows to a point before it ends") != std::string::npos);
}

void test_cone_drafted_through_its_apex() {
  const std::string error = refusal(rod(3, 0.5, 1000), 3);
  std::printf("cone: %s\n", error.c_str());
  CHECK(error.find("narrows to a point before it ends") != std::string::npos);
}

void test_short_rod_drafted_into_a_cone() {
  ShapePtr made;
  CHECK(refusal(rod(0.5, 0.0, 10), 2, &made).empty());
  if (!made) {
    return;
  }
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  const double top = 0.5 - 10.0 * std::tan(2.0 * kPi / 180.0);
  GProp_GProps props;
  BRepGProp::VolumeProperties(made->occt(), props);
  CHECK_NEAR_TOL(props.Mass(), kPi * 10.0 / 3.0 * (0.25 + 0.5 * top + top * top), 1e-6);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_through_apex) {
  test::guarded("rod drafted through its apex", test::test_rod_drafted_through_its_apex);
  test::guarded("cone drafted through its apex", test::test_cone_drafted_through_its_apex);
  test::guarded("short rod drafted into a cone", test::test_short_rod_drafted_into_a_cone);
  if (test::failures == 0) {
    std::puts("test_draft_through_apex: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
