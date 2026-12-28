// SPDX-License-Identifier: MIT
// Shell of a body with a pad or boss standing on the removed face and
// reaching past that face's edge (mitcad#4425, the stress corpus's items):
// the part's underside past the edge is a face narrower than the wall on the
// removed face's plane, facing the other way; its offset vanishes and the
// kernel's wall of the whole body was not done ("the offset faces do not
// close up"). The body is now split along the removed face's plane, each
// part's wall built on its own and the walls joined within the body: the
// part's wall ends on the plane as the wall of a boss within the edge does
// (mitcad#3991) and joins the body's side wall under the overhang. Each case
// is one valid solid whose volume is the exact construction's (the body's
// wall and the part's wall, kept within the body):
//
// - A cylinder 3 across, 4 tall with a square pad 0.36 turned 45 degrees on
//   its top, its corner 0.00001 past the rim, walls 0.15.
// - The upper half of a torus 3.6 across its centre circle, tube 1.2
//   across, with a square pad 0.14 turned 45 degrees hanging from its flat
//   face, its corner 0.00001 past the face's outer edge, walls 0.06
//   (mitcad#4477).

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// cos 45 degrees = sin 45 degrees.
const double kHalfRoot2 = std::sqrt(0.5);

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

int solids_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

ShapePtr box(const std::string& feature, const gp_Pnt& corner, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Box;
  spec.frame.origin = corner;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

// A cylinder standing on `base` along z.
ShapePtr cylinder(const std::string& feature, const gp_Pnt& base, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = base;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

// A square pad `side` across and as tall, turned 45 degrees about z, its
// bottom's centre at `centre`: its corners lie along x and y from the
// centre.
ShapePtr turned_pad(const std::string& feature, const gp_Pnt& centre, double side) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Box;
  spec.frame.x_axis = gp_Dir(kHalfRoot2, kHalfRoot2, 0.0);
  spec.frame.y_axis = gp_Dir(-kHalfRoot2, kHalfRoot2, 0.0);
  spec.frame.origin = centre.Translated(gp_Vec(0.0, -side * kHalfRoot2, 0.0));
  spec.a = side;
  spec.b = side;
  spec.c = side;
  return primitive(spec);
}

// The same square (OCCT alone), `side` across, from `bottom` to `top`.
TopoDS_Shape turned_square(const gp_Pnt& centre, double side, double bottom, double top) {
  const gp_Pnt origin(centre.X(), centre.Y() - side * kHalfRoot2, bottom);
  return BRepPrimAPI_MakeBox(gp_Ax2(origin, gp::DZ(), gp_Dir(kHalfRoot2, kHalfRoot2, 0.0)), side, side, top - bottom)
      .Shape();
}

// The one piece of a boolean, or null.
ShapePtr one_piece(BooleanOp op, const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(op, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// The name of the body's face whose middle lies at height z, at least
// `area` large.
std::string face_at(const Shape& body, double z, double area) {
  for (int f = 0; f < body.face_count(); ++f) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body.face(f), props);
    if (std::abs(props.CentreOfMass().Z() - z) < 1e-6 && props.Mass() >= area && !body.face_names(f).empty()) {
      return body.face_names(f).front();
    }
  }
  return std::string();
}

// The body shelled `wall` inside with the face removed; null (and a failed
// check) where the shell fails.
ShapePtr open_shell(const Shape& body, const std::string& face, double wall) {
  ShellSpec spec;
  spec.faces = {face};
  spec.inside = wall;
  ShapePtr result;
  try {
    result = shell("F9", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the shell failed: %s\n", error.what());
    CHECK(false);
    return nullptr;
  }
  CHECK(result != nullptr);
  return result;
}

// One valid solid of the exact construction's volume: `walls` (OCCT alone)
// kept within the body.
void check_wall(const char* what, const TopoDS_Shape& wall, const Shape& body, const TopoDS_Shape& walls) {
  CHECK(solids_of(wall) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  const double volume = volume_of(wall);
  const double expected = volume_of(BRepAlgoAPI_Common(walls, body.occt()).Shape());
  std::printf("%s: %.6f mm3 (exact %.6f)\n", what, volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
}

// A cylinder 3 across, 4 tall with a square pad 0.36 turned 45 degrees on
// its top, its corner 0.00001 beyond the rim (the stress corpus's item),
// shelled 0.15 inside with the top
// removed: the cylinder's walls (less the cylinder 0.15 narrower from 0.15
// up) and the pad's (less the square 0.15 narrower up to 0.15 under its
// top), which join under the corner.
//
// There (mitcad#4477) the split leaves the pad's sides
// cut about 0.000014 from the corner, where they cross the rim; the
// rounding of those short pieces' ends turned their direction by a few
// 1e-12 radians, more than the edge merge's default angle, and the pad's
// wall failed on the side left cut.
void test_pad_corner_just_past_a_cylinder_rim() {
  const double centre_x = 1.5 + 0.00001 - 0.18 / kHalfRoot2;
  ShapePtr body = cylinder("F1", gp_Pnt(0.0, 0.0, 0.0), 1.5, 4.0);
  body = one_piece(BooleanOp::Join, body, turned_pad("F2", gp_Pnt(centre_x, 0.0, 4.0), 0.36));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string top = face_at(*body, 4.0, 6.0);
  CHECK(!top.empty());
  const ShapePtr result = open_shell(*body, top, 0.15);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  // Hollow and open at the top; the side wall, the pad's wall and its top.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 2.0)));
  CHECK(in_solid(wall, gp_Pnt(1.45, 0.0, 2.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 0.1)));
  CHECK(!in_solid(wall, gp_Pnt(centre_x, 0.0, 4.1)));
  CHECK(in_solid(wall, gp_Pnt(centre_x, 0.0, 4.3)));
  CHECK(in_solid(wall, gp_Pnt(1.49, 0.0, 4.1)));
  CHECK(!in_solid(wall, gp_Pnt(1.3, 0.0, 3.9)));
  const TopoDS_Shape outer = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()), 1.5, 4.0).Shape();
  const TopoDS_Shape inner = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.15), gp::DZ()), 1.35, 10.0).Shape();
  const gp_Pnt centre(centre_x, 0.0, 4.0);
  const TopoDS_Shape pad_wall = BRepAlgoAPI_Cut(turned_square(centre, 0.36, 4.0, 4.36),
                                                turned_square(centre, 0.06, 3.0, 4.21))
                                    .Shape();
  const TopoDS_Shape walls = BRepAlgoAPI_Fuse(BRepAlgoAPI_Cut(outer, inner).Shape(), pad_wall).Shape();
  check_wall("a pad's corner 0.00001 past a cylinder's rim", wall, *body, walls);
}

// The upper half of a torus 3.6 across its centre circle, tube 1.2 across,
// with a square pad 0.14 turned 45 degrees hanging from its flat face, the
// pad's corner 0.00001 past the face's outer edge (mitcad#4477, the stress
// corpus's half torus with a turned pad), shelled 0.06 inside with the flat
// face removed: the half torus's wall pi^2 1.8 (0.6^2 - 0.54^2) and the
// pad's, the square 0.14 tall less the square 0.02 across up to 0.06 above
// its bottom, pad 0.14^3 - 0.02^2 0.08, which meet on the flat face's
// plane. The pad's sides are cut 0.000014 from the corner as on the
// cylinder's rim.
void test_turned_pad_past_a_half_torus_edge() {
  PrimitiveSpec ring;
  ring.feature = "F1";
  ring.kind = PrimitiveKind::Torus;
  ring.a = 1.8;
  ring.b = 0.6;
  ShapePtr body =
      one_piece(BooleanOp::Cut, primitive(ring), box("F2", gp_Pnt(-2.5, -2.5, -0.7), 5.0, 5.0, 0.7));
  const double centre_x = 2.4 + 0.00001 - 0.07 / kHalfRoot2;
  body = one_piece(BooleanOp::Join, body, turned_pad("F3", gp_Pnt(centre_x, 0.0, -0.14), 0.14));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string flat = face_at(*body, 0.0, 10.0);
  CHECK(!flat.empty());
  const ShapePtr result = open_shell(*body, flat, 0.06);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(solids_of(wall) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  CHECK(!in_solid(wall, gp_Pnt(0.0, 1.8, 0.3)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 1.8, 0.57)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 2.37, 0.05)));
  CHECK(!in_solid(wall, gp_Pnt(centre_x, 0.0, -0.03)));
  CHECK(in_solid(wall, gp_Pnt(centre_x, 0.0, -0.11)));
  CHECK(in_solid(wall, gp_Pnt(centre_x + 0.06, 0.0, -0.05)));
  const double volume = volume_of(wall);
  const double expected =
      kPi * kPi * 1.8 * (0.6 * 0.6 - 0.54 * 0.54) + (0.14 * 0.14 * 0.14 - 0.02 * 0.02 * 0.08);
  std::printf("a turned pad past a half torus's edge: %.6f mm3 (exact %.6f)\n", volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_part_past_the_edge) {
  test::guarded("test_pad_corner_just_past_a_cylinder_rim", test::test_pad_corner_just_past_a_cylinder_rim);
  test::guarded("test_turned_pad_past_a_half_torus_edge", test::test_turned_pad_past_a_half_torus_edge);
  if (test::failures == 0) {
    std::puts("test_shell_part_past_the_edge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
