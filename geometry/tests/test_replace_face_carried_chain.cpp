// SPDX-License-Identifier: MIT
// Replace face carrying its tangent chain (mitcad#4429): a block 60 x 40 x 20
// (x, y, z from 0) whose two long top edges (along x, at y = 0 and y = 40)
// are rounded with radius 5, its top replaced by a plane parallel to it. The
// rounds move with the top by the same translation, the sides tangent to
// them extend or shorten up to them, the ends follow: 8 faces before and
// after, the volume changes by the block's whole section (60 x 40) times
// the distance, as the .f3d reference model with the tangent chain on has
// it. The replaced top is <feature>:replace(<top>), the rounds and the sides
// keep their names. A block without rounds is replaced as without the chain,
// and a target not parallel to the top is refused in words.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kLength = 60.0;
constexpr double kWidth = 40.0;
constexpr double kHeight = 20.0;
constexpr double kRadius = 5.0;
const std::string kTop = "F1:top";
const std::string kReplaced = "F3:replace(F1:top)";

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

bool in_solid(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

ShapePtr block() {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = PrimitiveKind::Box;
  spec.a = kLength;
  spec.b = kWidth;
  spec.c = kHeight;
  return primitive(spec);
}

// The block with its long top edges rounded (side0 at y = 0, side2 at
// y = 40).
ShapePtr rounded_block() {
  return fillet("F2", *block(), {make_edge_name(kTop, "F1:side0"), make_edge_name(kTop, "F1:side2")}, kRadius);
}

// The faces carrying the name.
std::vector<int> named(const Shape& body, const std::string& name) {
  std::vector<int> faces;
  for (int i = 0; i < body.face_count(); ++i) {
    for (const std::string& n : body.face_names(i)) {
      if (n == name) {
        faces.push_back(i);
        break;
      }
    }
  }
  return faces;
}

// The names of the body's cylindrical faces (the rounds).
std::vector<std::string> round_names(const Shape& body) {
  std::vector<std::string> names;
  for (int i = 0; i < body.face_count(); ++i) {
    if (BRepAdaptor_Surface(body.face(i)).GetType() == GeomAbs_Cylinder && !body.face_names(i).empty()) {
      names.push_back(body.face_names(i).front());
    }
  }
  return names;
}

double top_of(const TopoDS_Shape& face) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return z1;
}

// The rounded block's top replaced at z = `level`: the carried chain's
// checks.
void check_carried(const ShapePtr& result, double level) {
  const ShapePtr body = rounded_block();
  const double distance = level - kHeight;
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(result->face_count() == body->face_count());
  CHECK(result->face_count() == 8);
  std::printf("level %.1f: volume %+.6f\n", level, volume_of(*result) - volume_of(*body));
  CHECK_NEAR(volume_of(*result) - volume_of(*body), kLength * kWidth * distance);
  // The top on the target, under the feature's name.
  const std::vector<int> replaced = named(*result, kReplaced);
  CHECK(replaced.size() == 1);
  CHECK(named(*result, kTop).empty());
  if (replaced.size() == 1) {
    const BRepAdaptor_Surface top(result->face(replaced.front()));
    CHECK(top.GetType() == GeomAbs_Plane);
    if (top.GetType() == GeomAbs_Plane) {
      CHECK(std::abs(top.Plane().Axis().Direction().Z()) > 1.0 - 1e-12);
      CHECK(std::abs(top.Plane().Location().Z() - level) < 1e-7);
    }
  }
  // The rounds kept, raised with the top: their axes at the top's level
  // less the radius, their radius as it was.
  const std::vector<std::string> rounds = round_names(*body);
  CHECK(rounds.size() == 2);
  for (const std::string& name : rounds) {
    const std::vector<int> found = named(*result, name);
    CHECK(found.size() == 1);
    if (found.size() != 1) {
      continue;
    }
    const BRepAdaptor_Surface round(result->face(found.front()));
    CHECK(round.GetType() == GeomAbs_Cylinder);
    if (round.GetType() == GeomAbs_Cylinder) {
      CHECK(std::abs(round.Cylinder().Radius() - kRadius) < 1e-9);
      CHECK(std::abs(round.Cylinder().Location().Z() - (level - kRadius)) < 1e-7);
    }
  }
  // The long sides reach up to the rounds.
  for (const std::string& side : {std::string("F1:side0"), std::string("F1:side2")}) {
    const std::vector<int> found = named(*result, side);
    CHECK(found.size() == 1);
    if (found.size() == 1) {
      CHECK(std::abs(top_of(result->face(found.front())) - (level - kRadius)) < 1e-6);
    }
  }
  // Inside under the new top and in the raised round; outside past the
  // round's corner.
  CHECK(in_solid(*result, gp_Pnt(30.0, 20.0, level - 1.0)));
  CHECK(in_solid(*result, gp_Pnt(30.0, 2.0, level - 3.0)));
  CHECK(!in_solid(*result, gp_Pnt(30.0, 0.5, level - 0.5)));
  CHECK(!in_solid(*result, gp_Pnt(30.0, 20.0, level + 0.5)));
}

void test_rounds_raised_with_the_top() {
  const ShapePtr body = rounded_block();
  CHECK(body->face_count() == 8);
  CHECK(named(*body, kTop).size() == 1);
  const ShapePtr raised = replace_faces_carrying_tangent("F3", *body, {kTop},
                                                         Tool::of_plane(gp_Pln(gp_Pnt(0, 0, 25), gp_Dir(0, 0, 1))));
  check_carried(raised, 25.0);
  // Lowered: the sides shorten, the rounds go down with the top.
  const ShapePtr lowered = replace_faces_carrying_tangent("F3", *body, {kTop},
                                                          Tool::of_plane(gp_Pln(gp_Pnt(0, 0, 18), gp_Dir(0, 0, 1))));
  check_carried(lowered, 18.0);
  // A face of another body as the target: the underside of a box from
  // z = 30 up (its normal down, out of that box).
  PrimitiveSpec above;
  above.feature = "F7";
  above.kind = PrimitiveKind::Box;
  above.frame.origin = gp_Pnt(-10, -10, 30);
  above.a = 100;
  above.b = 100;
  above.c = 10;
  const ShapePtr onto = replace_faces_carrying_tangent("F3", *body, {kTop}, Tool::of_face(primitive(above), "F7:bottom"));
  check_carried(onto, 30.0);
}

void test_without_tangent_faces_as_replace_face() {
  // No face is tangent to the plain block's top: the replace face as
  // without the chain.
  const ShapePtr raised = replace_faces_carrying_tangent("F3", *block(), {kTop},
                                                         Tool::of_plane(gp_Pln(gp_Pnt(0, 0, 25), gp_Dir(0, 0, 1))));
  CHECK(BRepCheck_Analyzer(raised->occt()).IsValid());
  CHECK_NEAR(volume_of(*raised), kLength * kWidth * 25.0);
  CHECK(named(*raised, kReplaced).size() == 1);
  CHECK(raised->face_count() == 6);
}

void test_tilted_target_refused() {
  const ShapePtr body = rounded_block();
  CHECK(throws_with(
      [&] {
        replace_faces_carrying_tangent("F3", *body, {kTop}, Tool::of_plane(gp_Pln(gp_Pnt(0, 0, 25), gp_Dir(0, 1, 10))));
      },
      "parallel"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(replace_face_carried_chain) {
  test::guarded("test_rounds_raised_with_the_top", test::test_rounds_raised_with_the_top);
  test::guarded("test_without_tangent_faces_as_replace_face", test::test_without_tangent_faces_as_replace_face);
  test::guarded("test_tilted_target_refused", test::test_tilted_target_refused);
  if (test::failures == 0) {
    std::puts("test_replace_face_carried_chain: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
