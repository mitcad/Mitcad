// SPDX-License-Identifier: MIT
// Shell with no face removed (a closed void) of a body whose flat face was
// moved out with Offset Face past a pad near its edge, the face beside
// narrowing that way (mitcad#4427, Wanted 2; four Shell stress items of
// mitcad#4320). The Offset Face comes out: the pad's sides run down past
// the moved face's edge onto the ball (or the cone). The shell of that body
// was refused ("the shell produced an invalid shape", "the shell produced
// no solid", "the inside of the wall would run through the body's faces",
// "the offset faces do not close up"); without the Offset Face the same
// body hollows.
//
// In each the pad is twice the wall across and stands the wall above the
// moved face: the inside of the wall of its opposite sides meet, and of its
// top lies at the moved face's level. The pad stays solid, and the cavity is
// that of the body without it:
// - a ball 4 across cut flat at Z = 1.2, a 0.38 pad turned 45 degrees with
//   its outer corner 0.0001 inside the flat's edge, the flat moved out 0.19,
//   the wall 0.19: the cavity is the ball of radius 1.81 below Z = 1.2,
//   22.960269 mm3;
// - a ball 50 across cut flat at Z = 15, a 4.8 pad turned 45 degrees with
//   its outer corner 0.00001 inside the edge, the flat moved out 2.4, the
//   wall 2.4; and the same ball with two 4.8 pads side by side (the second
//   0.00001 lower), their outer corner 19.76 from the axis: the cavity is
//   the ball of radius 22.6 below Z = 15, 44710.677501 mm3;
// - a cone frustum 50 across at Z = 0 and 20 at its top (Z = 50), a 2.4 pad
//   turned 45 degrees with its outer corner 0.00002 inside the top's edge,
//   the top moved out 1.2, the wall 1.2: the cavity is the frustum moved in
//   1.2 from the cone, Z = 1.2 to 50, 42315.711321 mm3.
// The cause: the cavity cuts off the pad between its facing sides (the
// plates), which leaves the pad's corner below the moved face, outside the
// ball, as a wedge whose two sides meet at a corner. No ray finds it thin,
// and the geometry kernel's inward offset of the body with it was invalid (a
// wire crossing itself). What the plates leave of the faces they cut, lying
// wholly between a plate's two faces, is now taken away before the cavity is
// built again; the wedge stays solid in the shell.
// Each checks the wall's volume (the body less the cavity), the hollow, the
// wall under the moved face and in the pad.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pln.hxx>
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

ShapePtr one_piece(BooleanOp op, const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(op, {&target}, tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

ShapePtr box_at(const std::string& feature, const gp_Pnt& corner, const gp_Dir& x_axis, const gp_Dir& y_axis,
                double length, double width, double height) {
  PrimitiveSpec box;
  box.feature = feature;
  box.kind = PrimitiveKind::Box;
  box.frame.origin = corner;
  box.frame.x_axis = x_axis;
  box.frame.y_axis = y_axis;
  box.a = length;
  box.b = width;
  box.c = height;
  return primitive(box);
}

// A square pad `size` across standing on Z = z, turned 45 degrees about Z,
// its middle at (middle, 0): its outer corner at middle + size / sqrt(2)
// on +X (the stress items' turned pads).
ShapePtr turned_pad(const std::string& feature, double middle, double z, double size) {
  const double c = std::sqrt(0.5);
  return box_at(feature, gp_Pnt(middle, -c * size, z), gp_Dir(c, c, 0.0), gp_Dir(-c, c, 0.0), size, size, size);
}

ShapePtr joined(const ShapePtr& body, const ShapePtr& tool) {
  return body && tool ? one_piece(BooleanOp::Join, *body, *tool) : nullptr;
}

// A ball of `radius` at the origin cut flat at Z = z (the part above taken
// away).
ShapePtr cut_ball(double radius, double z) {
  PrimitiveSpec ball;
  ball.feature = "F1";
  ball.kind = PrimitiveKind::Sphere;
  ball.a = radius;
  const ShapePtr body = primitive(ball);
  const double reach = radius + 1.0;
  const ShapePtr cap = box_at("F2", gp_Pnt(-reach, -reach, z), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0),
                              2.0 * reach, 2.0 * reach, reach);
  return body && cap ? one_piece(BooleanOp::Cut, *body, *cap) : nullptr;
}

// The name of the body's planar face square to Z at height z facing up.
std::string flat_at(const Shape& shape, double z) {
  for (int f = 0; f < shape.face_count(); ++f) {
    const BRepAdaptor_Surface surface(shape.face(f));
    if (surface.GetType() != GeomAbs_Plane || shape.face_names(f).empty()) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (std::abs(std::abs(plane.Axis().Direction().Z()) - 1.0) < 1e-9 && std::abs(plane.Location().Z() - z) < 1e-9) {
      return shape.face_names(f).front();
    }
  }
  return {};
}

struct Expected {
  double cavity = 0.0; // mm3
  gp_Pnt hollow;       // in the cavity
  gp_Pnt under_moved;  // in the wall under the moved face
  gp_Pnt in_pad;       // in the pad (solid)
  gp_Pnt beside;       // just past the moved face, outside
};

// Offset Face of the flat at `level` by `distance`, then a closed void of
// `wall`, checked against `expected`.
void moved_then_shelled(const char* what, const ShapePtr& body, double level, double distance, double wall,
                        const Expected& expected) {
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string flat = flat_at(*body, level);
  CHECK(!flat.empty());
  if (flat.empty()) {
    return;
  }
  ShapePtr moved;
  try {
    moved = offset_faces("F6", *body, {flat}, distance);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the offset failed: %s\n", what, error.what());
    CHECK(false);
    return;
  }
  CHECK(moved != nullptr && BRepCheck_Analyzer(moved->occt()).IsValid());
  if (!moved) {
    return;
  }
  CHECK(!flat_at(*moved, level + distance).empty());
  ShellSpec spec;
  spec.inside = wall;
  ShapePtr result;
  try {
    result = shell("F7", *moved, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the shell failed: %s\n", what, error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "%s: note: %s\n", what, note.c_str());
  }
  const TopoDS_Shape& solid = result->occt();
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  CHECK(count_of(solid, TopAbs_SOLID) == 1);
  // The outside and the inside of the wall.
  CHECK(count_of(solid, TopAbs_SHELL) == 2);
  const double body_volume = volume_of(moved->occt());
  const double volume = volume_of(solid);
  std::printf("%s: wall %.6f mm3, wanted %.6f\n", what, volume, body_volume - expected.cavity);
  CHECK_NEAR_TOL(volume, body_volume - expected.cavity, 1e-6);
  CHECK(!in_solid(solid, expected.hollow));
  CHECK(in_solid(solid, expected.under_moved));
  CHECK(in_solid(solid, expected.in_pad));
  CHECK(!in_solid(solid, expected.beside));
}

// S7975's geometry: a ball 4 across, flat at Z = 1.2, a 0.38 pad turned
// with its corner 0.0001 inside the flat's edge (radius 1.6).
void test_small_ball_turned_pad() {
  const ShapePtr body = joined(cut_ball(2.0, 1.2), turned_pad("F3", 1.331199423149112, 1.2, 0.38));
  Expected expected;
  expected.cavity = 22.960269171303036;
  expected.hollow = gp_Pnt(0.0, 0.0, 1.1);
  expected.under_moved = gp_Pnt(0.0, 0.0, 1.3);
  expected.in_pad = gp_Pnt(1.3312, 0.0, 1.5);
  expected.beside = gp_Pnt(0.0, 0.0, 1.4);
  moved_then_shelled("small ball, turned pad", body, 1.2, 0.19, 0.19, expected);
}

// S2566's geometry: a ball 50 across, flat at Z = 15, a 4.8 pad turned
// with its corner 0.00001 inside the flat's edge (radius 20).
void test_ball_turned_pad() {
  const ShapePtr body = joined(cut_ball(25.0, 15.0), turned_pad("F3", 16.605877450304572, 15.0, 4.8));
  Expected expected;
  expected.cavity = 44710.677501387;
  expected.hollow = gp_Pnt(0.0, 0.0, 14.0);
  expected.under_moved = gp_Pnt(0.0, 0.0, 16.0);
  expected.in_pad = gp_Pnt(16.6, 0.0, 19.0);
  expected.beside = gp_Pnt(0.0, 0.0, 17.5);
  moved_then_shelled("ball, turned pad", body, 15.0, 2.4, 2.4, expected);
}

// S8573's geometry: the same ball with two 4.8 pads side by side at 13.6 to
// 18.4 along X, the second 0.00001 lower.
void test_ball_two_pads() {
  const gp_Dir x(1.0, 0.0, 0.0);
  const gp_Dir y(0.0, 1.0, 0.0);
  ShapePtr body = joined(cut_ball(25.0, 15.0), box_at("F3", gp_Pnt(13.6, -2.4, 15.0), x, y, 4.8, 4.8, 4.8));
  body = joined(body, box_at("F4", gp_Pnt(13.6, 2.4, 15.0), x, y, 4.8, 4.8, 4.79999));
  Expected expected;
  expected.cavity = 44710.677501387;
  expected.hollow = gp_Pnt(0.0, 0.0, 14.0);
  expected.under_moved = gp_Pnt(0.0, 0.0, 16.0);
  expected.in_pad = gp_Pnt(16.0, 2.4, 19.0);
  expected.beside = gp_Pnt(0.0, 0.0, 17.5);
  moved_then_shelled("ball, two pads", body, 15.0, 2.4, 2.4, expected);
}

// S6419's geometry: a frustum 50 across at Z = 0, 20 at Z = 50, a 2.4 pad
// turned with its corner 0.00002 inside the top's edge (radius 10).
void test_frustum_turned_pad() {
  PrimitiveSpec cone;
  cone.feature = "F1";
  cone.kind = PrimitiveKind::Cone;
  cone.a = 25.0;
  cone.b = 10.0;
  cone.c = 50.0;
  const ShapePtr body = joined(primitive(cone), turned_pad("F2", 8.302923725152286, 50.0, 2.4));
  Expected expected;
  expected.cavity = 42315.71132140799;
  expected.hollow = gp_Pnt(0.0, 0.0, 49.0);
  expected.under_moved = gp_Pnt(0.0, 0.0, 50.5);
  expected.in_pad = gp_Pnt(8.3, 0.0, 52.0);
  expected.beside = gp_Pnt(0.0, 0.0, 51.5);
  moved_then_shelled("frustum, turned pad", body, 50.0, 1.2, 1.2, expected);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_after_offset_face_past_edge) {
  test::guarded("test_small_ball_turned_pad", test::test_small_ball_turned_pad);
  test::guarded("test_ball_turned_pad", test::test_ball_turned_pad);
  test::guarded("test_ball_two_pads", test::test_ball_two_pads);
  test::guarded("test_frustum_turned_pad", test::test_frustum_turned_pad);
  if (test::failures == 0) {
    std::puts("test_shell_after_offset_face_past_edge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
