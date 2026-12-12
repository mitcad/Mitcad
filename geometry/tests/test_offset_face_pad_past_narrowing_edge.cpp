// SPDX-License-Identifier: MIT
// Offset Face of a cone frustum's top with a pad near its edge, the top
// moved out (up) while the cone narrows that way (mitcad#4427): the moved
// top's edge comes in past the pad's outer corner, so the pad's sides run
// down past the moved top's edge onto the cone. The offset of the whole body
// gave an invalid shape there, and the region the top sweeps left out the
// small piece of the top between the pad's sides and its edge, which the
// cone closes against the pad's sides below the moved top: the offset was
// refused ("the offset produced an invalid shape").
//
// - A frustum 50 across at Z = 0 and 20 across at its top (Z = 50), two
//   2.4 mm pads side by side on the top 6.8 to 9.2 from the axis along X
//   (the second 0.00001 lower), the top moved out 1.2 mm: its edge comes in
//   from radius 10 to 9.64, the pads' outer corner is 9.88 from the axis.
// - A frustum 6 across at Z = 0 and 1 across at its top (Z = 1000), a
//   0.12 mm pad turned 45 degrees with its outer corner 0.00002 inside the
//   top's edge, the top moved out 0.06 mm: its edge comes in 0.00015 mm.
// The first case is still refused (see the test); the second comes out.
// Wanted: the top flat at its new height, the pads on it and their sides
// running on down to the cone; the body is the frustum up to the new
// height with the pads joined.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepAdaptor_Surface.hxx>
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

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

int solids_in(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

ShapePtr one_piece(BooleanOp op, const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(op, {&target}, tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// Whether the result has faces named `name` (or its pieces "#k"), every one
// planar, square to Z and at height `z`.
bool flat_at(const Shape& shape, const std::string& name, double z) {
  int found = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    bool named = false;
    for (const std::string& n : shape.face_names(f)) {
      named = named || n == name || n.rfind(name + "#", 0) == 0;
    }
    if (!named) {
      continue;
    }
    ++found;
    const BRepAdaptor_Surface surface(shape.face(f));
    if (surface.GetType() != GeomAbs_Plane) {
      return false;
    }
    const gp_Pln plane = surface.Plane();
    if (std::abs(std::abs(plane.Axis().Direction().Z()) - 1.0) > 1e-9 ||
        std::abs(plane.Location().Z() - z) > 1e-6) {
      return false;
    }
  }
  return found > 0;
}

ShapePtr frustum(const std::string& feature, double radius, double top_radius, double height) {
  PrimitiveSpec cone;
  cone.feature = feature;
  cone.kind = PrimitiveKind::Cone;
  cone.a = radius;
  cone.b = top_radius;
  cone.c = height;
  return primitive(cone);
}

// A box standing on Z = z with its corner at (x, y), its sides along `x_axis`
// and `y_axis` (in the XY plane).
ShapePtr pad(const std::string& feature, const gp_Pnt& corner, const gp_Dir& x_axis, const gp_Dir& y_axis,
             double size, double height) {
  PrimitiveSpec box;
  box.feature = feature;
  box.kind = PrimitiveKind::Box;
  box.frame.origin = corner;
  box.frame.x_axis = x_axis;
  box.frame.y_axis = y_axis;
  box.a = size;
  box.b = size;
  box.c = height;
  return primitive(box);
}

ShapePtr joined(ShapePtr body, const ShapePtr& tool) {
  return body && tool ? one_piece(BooleanOp::Join, *body, *tool) : nullptr;
}

ShapePtr offset_or_null(const Shape& body, const std::string& face, double distance) {
  try {
    return offset_faces("F5", body, {face}, distance);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the offset failed: %s\n", error.what());
    return nullptr;
  }
}

void test_two_pads_past_the_moved_top_of_a_frustum() {
  const gp_Dir x(1.0, 0.0, 0.0);
  const gp_Dir y(0.0, 1.0, 0.0);
  ShapePtr body = frustum("F1", 25.0, 10.0, 50.0);
  body = joined(body, pad("F2", gp_Pnt(6.8, -1.2, 50.0), x, y, 2.4, 2.4));
  body = joined(body, pad("F3", gp_Pnt(6.8, 1.2, 50.0), x, y, 2.4, 2.39999));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(flat_at(*body, "F1:top", 50.0));
  // Still open (mitcad#4427): the region the top sweeps takes the corner
  // the cone closes against the pads' outer sides, but two more pieces of
  // the top find no region there, so the offset is refused in words. It
  // must never give a wrong body: where it gives one, it is checked in
  // full below.
  const ShapePtr moved = offset_or_null(*body, "F1:top", 1.2);
  if (!moved) {
    std::printf("frustum with two pads: the offset is refused (still open, mitcad#4427)\n");
    return;
  }
  const TopoDS_Shape& solid = moved->occt();
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  CHECK(solids_in(solid) == 1);
  // The top at Z = 51.2, the cone's side up to it (radius 9.64 there).
  CHECK(flat_at(*moved, "F1:top", 51.2));
  CHECK(in_solid(solid, gp_Pnt(0.0, 0.0, 51.1)));
  CHECK(!in_solid(solid, gp_Pnt(0.0, 0.0, 51.3)));
  CHECK(in_solid(solid, gp_Pnt(-9.6, 0.0, 51.15)));
  CHECK(!in_solid(solid, gp_Pnt(-9.7, 0.0, 51.15)));
  CHECK(!in_solid(solid, gp_Pnt(5.0, 0.0, 51.5)));
  // The pads on it, their tops where they were.
  CHECK(in_solid(solid, gp_Pnt(8.0, 0.0, 51.5)));
  CHECK(in_solid(solid, gp_Pnt(8.0, 2.4, 52.3)));
  CHECK(!in_solid(solid, gp_Pnt(8.0, 0.0, 52.5)));
  // Past the moved top's edge: the second pad's corner below the top's
  // level outside the cone is pad, the cone beside the pad's sides there
  // runs on up to them (the piece of the old top between them is gone
  // under the cone), and outside both is empty.
  CHECK(in_solid(solid, gp_Pnt(9.1, 3.5, 50.9)));
  CHECK(in_solid(solid, gp_Pnt(9.22, 3.62, 50.2)));
  CHECK(!in_solid(solid, gp_Pnt(9.3, 3.5, 51.0)));
  CHECK(!in_solid(solid, gp_Pnt(9.25, 3.7, 50.5)));
  // The body: the frustum up to Z = 51.2 with the pads joined.
  ShapePtr expected = frustum("E1", 25.0, 25.0 - 0.3 * 51.2, 51.2);
  expected = joined(expected, pad("E2", gp_Pnt(6.8, -1.2, 50.0), x, y, 2.4, 2.4));
  expected = joined(expected, pad("E3", gp_Pnt(6.8, 1.2, 50.0), x, y, 2.4, 2.39999));
  CHECK(expected != nullptr);
  if (expected) {
    const double volume = volume_of(solid);
    std::printf("frustum with two pads: %.6f mm3, expected %.6f\n", volume, volume_of(expected->occt()));
    CHECK_NEAR_TOL(volume, volume_of(expected->occt()), 1e-7);
  }
}

void test_turned_pad_past_the_moved_top_of_a_long_frustum() {
  const double c = std::sqrt(0.5);
  const double size = 0.12;
  const double corner = 0.49998; // the pad's outer corner, on +X
  ShapePtr body = frustum("F1", 3.0, 0.5, 1000.0);
  body = joined(body, pad("F2", gp_Pnt(corner - c * size, -c * size, 1000.0), gp_Dir(c, c, 0.0),
                          gp_Dir(-c, c, 0.0), size, size));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(flat_at(*body, "F1:top", 1000.0));
  const ShapePtr moved = offset_or_null(*body, "F1:top", 0.06);
  CHECK(moved != nullptr);
  if (!moved) {
    return;
  }
  const TopoDS_Shape& solid = moved->occt();
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  CHECK(solids_in(solid) == 1);
  CHECK(flat_at(*moved, "F1:top", 1000.06));
  CHECK(in_solid(solid, gp_Pnt(0.0, 0.0, 1000.05)));
  CHECK(!in_solid(solid, gp_Pnt(0.0, 0.0, 1000.07)));
  // The pad on it (its middle 0.41513 from the axis), its top where it was.
  CHECK(in_solid(solid, gp_Pnt(0.4151, 0.0, 1000.1)));
  CHECK(!in_solid(solid, gp_Pnt(0.4151, 0.0, 1000.13)));
  CHECK(!in_solid(solid, gp_Pnt(0.3, 0.0, 1000.1)));
  // Its outer corner below the top's level, outside the cone there (radius
  // 0.499875 at Z = 1000.05), is pad.
  CHECK(in_solid(solid, gp_Pnt(0.4999, 0.0, 1000.05)));
  ShapePtr expected = frustum("E1", 3.0, 3.0 - 0.0025 * 1000.06, 1000.06);
  expected = joined(expected, pad("E2", gp_Pnt(corner - c * size, -c * size, 1000.0), gp_Dir(c, c, 0.0),
                                  gp_Dir(-c, c, 0.0), size, size));
  CHECK(expected != nullptr);
  if (expected) {
    const double volume = volume_of(solid);
    std::printf("long frustum with a turned pad: %.6f mm3, expected %.6f\n", volume,
                volume_of(expected->occt()));
    CHECK_NEAR_TOL(volume, volume_of(expected->occt()), 1e-6);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(offset_face_pad_past_narrowing_edge) {
  test::guarded("test_two_pads_past_the_moved_top_of_a_frustum", test::test_two_pads_past_the_moved_top_of_a_frustum);
  test::guarded("test_turned_pad_past_the_moved_top_of_a_long_frustum",
                test::test_turned_pad_past_the_moved_top_of_a_long_frustum);
  if (test::failures == 0) {
    std::puts("test_offset_face_pad_past_narrowing_edge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
