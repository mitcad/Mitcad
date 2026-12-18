// SPDX-License-Identifier: MIT
// Shell (a closed hollow, no face removed) of a sphere whose flat cap was
// moved out with Offset Face while a turned pad near the cap's edge stands
// on it, at walls other than half the pad's width (mitcad#5269, the Shell of
// mitcad#4427). The sphere narrows above the cap, so the moved cap's edge
// comes in past the pad's outer corner and the pad's sides run down past it
// onto the sphere. geometry.shell_after_offset_face_past_edge checks the
// stress items themselves, each with a pad exactly twice the wall across;
// the stress run found other walls refused too (0.18 or 0.2 instead of 0.19
// on the small sphere).
//
// - A sphere 4 across cut flat at Z = 1.2, a 0.38 pad turned 45 degrees
//   with its outer corner 0.0001 inside the cap's edge, the cap moved out
//   0.19 (S7975's geometry), a wall of 0.2: the pad is thinner than twice
//   the wall and stays solid.
// - The same with a wall of 0.18: the pad is 0.02 wider than twice the
//   wall. The inside of the wall would reach up into it as a column 0.02
//   across from the moved cap less the wall (Z = 1.21) to the pad's top
//   less the wall (Z = 1.40), and the pad's outer corner, standing on the
//   sphere at Z = 1.2001, moved in by the wall lies at Z = 1.226, past the
//   moved cap less the wall: the edges where the pad's outer sides meet the
//   sphere turn back, and the inside of the wall has no such edges. The
//   geometry kernel's offset keeps every edge and gave a face whose
//   boundary crosses itself (bundle-dev-996); the cavity too. The wall
//   exists all the same: the column keeps 0.18 from the pad's sides and
//   top, and the sphere's face and the moved cap lie outside the pad's
//   foot, beyond its side planes, so 0.18 or more from the column too; its
//   foot (outer corner 1.3453 from the axis) lies inside the hollow's top
//   (1.3595 across at Z = 1.21). The cavity now hollows the pad alone and
//   joins the two (mitcad#5269): the hollow is the sphere's plus the
//   column, 0.02 x 0.02 x 0.19 = 0.000076 mm3.
// - A sphere 50 across cut flat at Z = 15, a 4.8 pad turned 45 degrees with
//   its outer corner 0.00001 inside the cap's edge, the cap moved out 2.4
//   (S2566's geometry), a wall of 2.5.
//
// Every point of the pad's sides lies on or outside the sphere, or above the
// moved cap, so the hollow is the sphere taken in by the wall, cut at the
// moved cap less the wall, and where the pad is wider than twice the wall
// the column of the pad less the wall on every side, from there up to the
// pad's top less the wall. Wanted: one valid solid of two shells, the body
// less that hollow. When a shell is refused or comes out other than wanted,
// the test
// prints the shell trace and the moved body's faces, so that the check's log
// names the first failing face.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>

#include "../src/shell_cavity.hpp"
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

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

ShapePtr one_piece(BooleanOp op, const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(op, {&target}, tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

ShapePtr joined(const ShapePtr& body, const ShapePtr& tool) {
  return body && tool ? one_piece(BooleanOp::Join, *body, *tool) : nullptr;
}

ShapePtr box(const std::string& feature, const gp_Pnt& corner, const gp_Dir& x_axis, const gp_Dir& y_axis,
             double length, double width, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Box;
  spec.frame.origin = corner;
  spec.frame.x_axis = x_axis;
  spec.frame.y_axis = y_axis;
  spec.a = length;
  spec.b = width;
  spec.c = height;
  return primitive(spec);
}

// A square pad `size` across and high standing on Z = z, its middle at
// (middle, 0) and its sides turned 45 degrees: its corners on the X axis at
// middle -/+ size / sqrt(2).
ShapePtr turned_pad(const std::string& feature, double middle, double z, double size) {
  const double c = std::sqrt(0.5);
  return box(feature, gp_Pnt(middle, -c * size, z), gp_Dir(c, c, 0.0), gp_Dir(-c, c, 0.0), size, size, size);
}

// A sphere `radius` round about the origin, cut off above Z = z.
ShapePtr capped_sphere(const std::string& feature, double radius, double z) {
  PrimitiveSpec sphere;
  sphere.feature = feature;
  sphere.kind = PrimitiveKind::Sphere;
  sphere.a = radius;
  const ShapePtr whole = primitive(sphere);
  const double r = radius + 1.0;
  const ShapePtr above =
      box(feature + "c", gp_Pnt(-r, -r, z), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0), 2 * r, 2 * r, r);
  return whole && above ? one_piece(BooleanOp::Cut, *whole, *above) : nullptr;
}

// The name of the body's planar face square to Z at height z.
std::string flat_name_at(const Shape& shape, double z) {
  for (int f = 0; f < shape.face_count(); ++f) {
    const BRepAdaptor_Surface surface(shape.face(f));
    if (surface.GetType() != GeomAbs_Plane || shape.face_names(f).empty()) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (std::abs(std::abs(plane.Axis().Direction().Z()) - 1.0) < 1e-9 && std::abs(plane.Location().Z() - z) < 1e-6) {
      return shape.face_names(f).front();
    }
  }
  return {};
}

// The body's faces, each with its names, its surface's kind and its bounding
// box, for the log of a failing case.
void print_faces(const char* what, const Shape& shape) {
  static const char* const kinds[] = {"plane",      "cylinder",  "cone",   "sphere", "torus", "bezier",
                                      "bspline",    "revolution", "extrusion", "offset", "other"};
  for (int f = 0; f < shape.face_count(); ++f) {
    const BRepAdaptor_Surface surface(shape.face(f));
    const int kind = static_cast<int>(surface.GetType());
    Bnd_Box bounds;
    BRepBndLib::AddOptimal(shape.face(f), bounds, false, false);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    if (!bounds.IsVoid()) {
      bounds.Get(x0, y0, z0, x1, y1, z1);
    }
    std::string names;
    for (const std::string& n : shape.face_names(f)) {
      names += (names.empty() ? "" : ",") + n;
    }
    std::printf("%s: face %d [%s] %s (%.6f %.6f %.6f)-(%.6f %.6f %.6f)\n", what, f, names.c_str(),
                kinds[kind >= 0 && kind <= 10 ? kind : 10], x0, y0, z0, x1, y1, z1);
  }
}

// A sphere `radius` round cut flat at Z = z with a turned pad `size` across
// whose middle is at (middle, 0), the cap moved out `distance`, then a
// closed hollow of `wall`; the volume checked to `relative`.
void check_sphere_cap(const char* what, double radius, double z, double middle, double size, double distance,
                      double wall, double relative) {
  const ShapePtr body = joined(capped_sphere("F1", radius, z), turned_pad("F3", middle, z, size));
  CHECK(body != nullptr);
  const std::string flat = body ? flat_name_at(*body, z) : std::string();
  CHECK(!flat.empty());
  const ShapePtr hollow = capped_sphere("H1", radius - wall, z + distance - wall);
  CHECK(hollow != nullptr);
  if (!body || flat.empty() || !hollow) {
    return;
  }
  ShapePtr moved;
  try {
    moved = offset_faces("F6", *body, {flat}, distance);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the offset failed: %s\n", what, error.what());
  }
  CHECK(moved != nullptr);
  if (!moved) {
    return;
  }
  CHECK(BRepCheck_Analyzer(moved->occt()).IsValid());
  CHECK(count_of(moved->occt(), TopAbs_SOLID) == 1);
  ShellSpec spec;
  spec.inside = wall;
  ShapePtr shelled;
  std::string failure;
  {
    // The shell's trace kept in memory (MITCAD_SHELL_TRACE's lines), and
    // printed with the moved body's faces when the shell is refused or
    // comes out wrong: a bundle check keeps the output of failing tests.
    const mitcad::geometry::detail::ShellTraceCapture trace;
    try {
      shelled = shell("F7", *moved, spec);
    } catch (const std::exception& error) {
      failure = error.what();
    }
    const bool wanted = shelled && BRepCheck_Analyzer(shelled->occt()).IsValid() &&
                        count_of(shelled->occt(), TopAbs_SOLID) == 1 && count_of(shelled->occt(), TopAbs_SHELL) == 2;
    if (!wanted) {
      std::printf("%s: the shell %s%s\n", what, shelled ? "is wrong" : "failed: ", failure.c_str());
      print_faces(what, *moved);
      const std::vector<std::string> lines = trace.lines();
      std::printf("%s: its shell trace (%zu lines)\n", what, lines.size());
      for (const std::string& line : lines) {
        std::printf("%s: trace: %s\n", what, line.c_str());
      }
      std::fflush(stdout);
    }
  }
  CHECK(shelled != nullptr);
  if (!shelled) {
    return;
  }
  for (const std::string& note : shelled->notes()) {
    std::printf("%s: note: %s\n", what, note.c_str());
  }
  const TopoDS_Shape& solid = shelled->occt();
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  CHECK(count_of(solid, TopAbs_SOLID) == 1);
  CHECK(count_of(solid, TopAbs_SHELL) == 2);
  const double level = z + distance;
  const double pad_top = z + size;
  // Where the pad is wider than twice the wall, the column of it less the
  // wall on every side, from the moved cap less the wall up to the pad's top
  // less the wall, is hollow too.
  const double across = size - 2.0 * wall;
  const double column = across > 0.0 ? across * across * (pad_top - level) : 0.0;
  // The wall round the sphere, under the moved cap and in the pad (between
  // its middle and its inner corner).
  CHECK(in_solid(solid, gp_Pnt(-(radius - 0.5 * wall), 0.0, 0.0)));
  CHECK(in_solid(solid, gp_Pnt(0.0, 0.0, -(radius - 0.5 * wall))));
  CHECK(in_solid(solid, gp_Pnt(0.0, 0.0, level - 0.5 * wall)));
  CHECK(in_solid(solid, gp_Pnt(middle - 0.25 * size, 0.0, pad_top - 0.25 * size)));
  // The pad's middle halfway between the moved cap and its top, both less
  // the wall: in the column where the pad has one, else in the wall.
  const gp_Pnt column_middle(middle, 0.0, 0.5 * (level + pad_top) - wall);
  CHECK(in_solid(solid, column_middle) == !(column > 0.0));
  // The hollow (in the pad's column where it has one), and outside past the
  // moved cap and the pad.
  CHECK(!in_solid(solid, gp_Pnt(0.0, 0.0, 0.0)));
  CHECK(!in_solid(solid, gp_Pnt(-(radius - 1.5 * wall), 0.0, 0.0)));
  CHECK(!in_solid(solid, gp_Pnt(0.0, 0.0, level - 1.5 * wall)));
  CHECK(!in_solid(solid, gp_Pnt(0.0, 0.0, level + 0.5 * wall)));
  CHECK(!in_solid(solid, gp_Pnt(middle, 0.0, pad_top + 0.25 * size)));
  const double expected = volume_of(moved->occt()) - volume_of(hollow->occt()) - column;
  const double volume = volume_of(solid);
  std::printf("%s: wall %.6f mm3, wanted %.6f\n", what, volume, expected);
  CHECK_NEAR_TOL(volume, expected, relative);
}

// S7975's geometry with a wall of 0.2: the pad (0.38) thinner than twice it.
void test_small_sphere_cap_wall_thicker_than_half_the_pad() {
  check_sphere_cap("small sphere cap, wall 0.2", 2.0, 1.2, 1.331199423149112, 0.38, 0.19, 0.2, 1e-6);
}

// S7975's geometry with a wall of 0.18: the pad 0.02 wider than twice it;
// the edges where its outer sides meet the sphere turn back; the hollow has
// the pad's column (0.000076 mm3, 8.6e-6 of the wall: the check to a
// millionth tells it).
void test_small_sphere_cap_wall_thinner_than_half_the_pad() {
  check_sphere_cap("small sphere cap, wall 0.18", 2.0, 1.2, 1.331199423149112, 0.38, 0.19, 0.18, 1e-6);
}

// S2566's geometry with a wall of 2.5: the pad (4.8) thinner than twice it,
// its top (2.4 above the moved cap) nearer than the wall.
void test_sphere_cap_wall_thicker_than_half_the_pad() {
  check_sphere_cap("sphere cap, wall 2.5", 25.0, 15.0, 16.605877450304572, 4.8, 2.4, 2.5, 1e-6);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_after_offset_face_sphere_cap) {
  test::guarded("test_small_sphere_cap_wall_thicker_than_half_the_pad",
                test::test_small_sphere_cap_wall_thicker_than_half_the_pad);
  test::guarded("test_small_sphere_cap_wall_thinner_than_half_the_pad",
                test::test_small_sphere_cap_wall_thinner_than_half_the_pad);
  test::guarded("test_sphere_cap_wall_thicker_than_half_the_pad", test::test_sphere_cap_wall_thicker_than_half_the_pad);
  if (test::failures == 0) {
    std::puts("test_shell_after_offset_face_sphere_cap: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
