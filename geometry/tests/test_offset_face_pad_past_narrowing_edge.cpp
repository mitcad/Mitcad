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
//   The same 40 times larger, and a frustum 4 across at Z = 0 and 2 at its
//   top (Z = 3) with two 0.24 pads (the second 0.00001 higher) moved out
//   0.12. The geometry kernel's division of space by the top, the pads'
//   sides and the cone continued and the new place lost the line where the
//   pads' first side meets the new place between the pads' other sides and
//   the cone: the columns beside it ran on past the new place, and the top
//   was refused. They are divided again (the new place larger than the
//   sides, a plane past it), and a column that runs on past the new place
//   is split there. The first then drilled from the moved top (S3198's next
//   step), and the small one with three holes drilled into its top before
//   the pads (S4883), whose walls run on up to the moved top.
// - A frustum 6 across at Z = 0 and 1 across at its top (Z = 1000), a
//   0.12 mm pad turned 45 degrees with its outer corner 0.00002 inside the
//   top's edge, the top moved out 0.06 mm: its edge comes in 0.00015 mm.
// - A half ring (S2163's geometry), its pad turned 45 degrees: the pad's
//   sides continued end within 0.00002 of the quarter turns where the
//   second division split the ring in halves, and the division dropped
//   most of the flat; the halves now part away from such points.
// Wanted: the top flat at its new height, the pads on it and their sides
// running on down to the cone; the body is the frustum up to the new
// height with the pads joined.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepAdaptor_Surface.hxx>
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

// Three holes `radius` round, along Y from (x, y0) `spacing` apart, from
// Z = z0 up to Z = z1, cut out of the body (the stress items' hole rows).
ShapePtr with_holes(ShapePtr body, const std::string& feature, double x, double y0, double spacing, double radius,
                    double z0, double z1) {
  for (int k = 0; k < 3 && body; ++k) {
    PrimitiveSpec hole;
    hole.feature = feature + std::to_string(k);
    hole.kind = PrimitiveKind::Cylinder;
    hole.frame.origin = gp_Pnt(x, y0 + spacing * k, z0);
    hole.a = radius;
    hole.c = z1 - z0;
    const ShapePtr tool = primitive(hole);
    body = tool ? one_piece(BooleanOp::Cut, *body, *tool) : nullptr;
  }
  return body;
}

ShapePtr offset_or_null(const Shape& body, const std::string& face, double distance) {
  try {
    return offset_faces("F5", body, {face}, distance);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the offset failed: %s\n", error.what());
    return nullptr;
  }
}

// A frustum `radius` across at Z = 0 and `top` at Z = `height`, two square
// pads `size` across side by side on its top from (x0, y0) along Y (the
// second `second` high), the top moved out `distance` (S3198's, S4666's
// and S4883's geometry).
struct TwoPads {
  const char* what;
  double radius, top, height, x0, y0, size, second, distance;
};

void check_two_pads(const TwoPads& c) {
  const gp_Dir x(1.0, 0.0, 0.0);
  const gp_Dir y(0.0, 1.0, 0.0);
  const auto body_of = [&](const std::string& f, double height) {
    const double top = c.radius - (c.radius - c.top) / c.height * height;
    ShapePtr made = frustum(f + "1", c.radius, top, height);
    made = joined(made, pad(f + "2", gp_Pnt(c.x0, c.y0, c.height), x, y, c.size, c.size));
    return joined(made, pad(f + "3", gp_Pnt(c.x0, c.y0 + c.size, c.height), x, y, c.size, c.second));
  };
  const ShapePtr body = body_of("F", c.height);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(flat_at(*body, "F1:top", c.height));
  const ShapePtr moved = offset_or_null(*body, "F1:top", c.distance);
  CHECK(moved != nullptr);
  if (!moved) {
    return;
  }
  const TopoDS_Shape& solid = moved->occt();
  const double level = c.height + c.distance;
  const double d = c.distance;
  const double s = c.size;
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  CHECK(solids_in(solid) == 1);
  CHECK(flat_at(*moved, "F1:top", level));
  CHECK(in_solid(solid, gp_Pnt(0.0, 0.0, level - 0.1 * d)));
  CHECK(!in_solid(solid, gp_Pnt(0.0, 0.0, level + 0.1 * d)));
  // The cone's side up to the new level.
  const double side = c.radius - (c.radius - c.top) / c.height * (c.height + 0.5 * d);
  CHECK(in_solid(solid, gp_Pnt(-(side - 0.01 * s), 0.0, c.height + 0.5 * d)));
  CHECK(!in_solid(solid, gp_Pnt(-(side + 0.01 * s), 0.0, c.height + 0.5 * d)));
  // The pads on it, their tops where they were.
  CHECK(in_solid(solid, gp_Pnt(c.x0 + 0.5 * s, c.y0 + 0.5 * s, c.height + 0.5 * (d + s))));
  CHECK(!in_solid(solid, gp_Pnt(c.x0 + 0.5 * s, c.y0 + 0.5 * s, c.height + s + 0.1 * d)));
  // Past the moved top's edge: the second pad's outer corner below the new
  // level is pad, just past it is empty.
  CHECK(in_solid(solid, gp_Pnt(c.x0 + 0.98 * s, c.y0 + 1.98 * s, c.height + 0.9 * d)));
  CHECK(!in_solid(solid, gp_Pnt(c.x0 + 1.02 * s, c.y0 + 2.02 * s, c.height + 0.9 * d)));
  // The body: the frustum up to the new level with the pads joined.
  const ShapePtr expected = body_of("E", level);
  CHECK(expected != nullptr);
  if (expected) {
    const double volume = volume_of(solid);
    std::printf("%s: %.6f mm3, expected %.6f\n", c.what, volume, volume_of(expected->occt()));
    CHECK_NEAR_TOL(volume, volume_of(expected->occt()), 1e-7);
  }
}

void test_two_pads_at_their_sizes() {
  check_two_pads({"frustum with two pads", 25.0, 10.0, 50.0, 6.8, -1.2, 2.4, 2.39999, 1.2});
  check_two_pads({"frustum with two pads, 40 times larger", 1000.0, 400.0, 2000.0, 272.0, -48.0, 96.0, 95.99999, 48.0});
  check_two_pads({"small frustum with two pads", 2.0, 1.0, 3.0, 0.68, -0.12, 0.24, 0.24001, 0.12});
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
  const ShapePtr moved = offset_or_null(*body, "F1:top", 1.2);
  CHECK(moved != nullptr);
  if (!moved) {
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
  // S3198's next step: three holes 2 across at X = -8 cut from Z = 43.2 up
  // to the moved top (51.2), at Y = -3, 0 and 3.
  const ShapePtr drilled = with_holes(moved, "F6", -8.0, -3.0, 3.0, 1.0, 43.2, 51.2);
  CHECK(drilled != nullptr);
  const ShapePtr drilled_expected = expected ? with_holes(expected, "E6", -8.0, -3.0, 3.0, 1.0, 43.2, 51.2) : nullptr;
  if (drilled && drilled_expected) {
    CHECK(BRepCheck_Analyzer(drilled->occt()).IsValid());
    CHECK(solids_in(drilled->occt()) == 1);
    CHECK(!in_solid(drilled->occt(), gp_Pnt(-8.0, 3.0, 51.0)));
    CHECK(in_solid(drilled->occt(), gp_Pnt(-8.0, 1.5, 51.0)));
    CHECK_NEAR_TOL(volume_of(drilled->occt()), volume_of(drilled_expected->occt()), 1e-7);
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

// S4883's geometry: a frustum 4 across at Z = 0 and 2 at its top (Z = 3),
// three holes 0.2 across at X = -0.8, Y = -0.3, 0 and 0.3 drilled from the
// top down to Z = 2.2, then two 0.24 pads side by side on the top from
// (0.68, -0.12) along Y (the second 0.00001 higher), the top moved out
// 0.12: its edge comes in to radius 0.96, the pads' outer corner is 0.9886
// from the axis. The holes' walls run on up to the moved top. Wanted: the
// frustum up to Z = 3.12 with the pads joined and the holes from Z = 2.2 up
// to the new top.
void test_two_pads_beside_holes_past_the_moved_top_of_a_small_frustum() {
  const gp_Dir x(1.0, 0.0, 0.0);
  const gp_Dir y(0.0, 1.0, 0.0);
  const auto body_of = [&](const std::string& f, double level) {
    ShapePtr made = frustum(f + "1", 2.0, 2.0 - level / 3.0, level);
    made = with_holes(made, f + "2", -0.8, -0.3, 0.3, 0.1, 2.2, level);
    made = joined(made, pad(f + "3", gp_Pnt(0.68, -0.12, 3.0), x, y, 0.24, 0.24));
    return joined(made, pad(f + "4", gp_Pnt(0.68, 0.12, 3.0), x, y, 0.24, 0.24001));
  };
  const ShapePtr body = body_of("F", 3.0);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string top = flat_name_at(*body, 3.0);
  CHECK(!top.empty());
  if (top.empty()) {
    return;
  }
  const ShapePtr moved = offset_or_null(*body, top, 0.12);
  CHECK(moved != nullptr);
  if (!moved) {
    return;
  }
  const TopoDS_Shape& solid = moved->occt();
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  CHECK(solids_in(solid) == 1);
  CHECK(flat_at(*moved, top, 3.12));
  CHECK(in_solid(solid, gp_Pnt(0.0, 0.0, 3.1)));
  CHECK(!in_solid(solid, gp_Pnt(0.0, 0.0, 3.14)));
  // The holes open at the new top, down to where they ended.
  CHECK(!in_solid(solid, gp_Pnt(-0.8, 0.0, 3.06)));
  CHECK(!in_solid(solid, gp_Pnt(-0.8, 0.3, 2.5)));
  CHECK(in_solid(solid, gp_Pnt(-0.8, 0.0, 2.1)));
  CHECK(in_solid(solid, gp_Pnt(-0.8, 0.15, 3.06)));
  // The pads on it, the second's outer corner past the moved top's edge.
  CHECK(in_solid(solid, gp_Pnt(0.8, 0.0, 3.2)));
  CHECK(in_solid(solid, gp_Pnt(0.68 + 0.98 * 0.24, 0.12 + 0.98 * 0.24, 3.0 + 0.9 * 0.12)));
  CHECK(!in_solid(solid, gp_Pnt(0.68 + 1.02 * 0.24, 0.12 + 1.02 * 0.24, 3.0 + 0.9 * 0.12)));
  const ShapePtr expected = body_of("E", 3.12);
  CHECK(expected != nullptr);
  if (expected) {
    const double volume = volume_of(solid);
    std::printf("small frustum with two pads beside holes: %.6f mm3, expected %.6f\n", volume,
                volume_of(expected->occt()));
    CHECK_NEAR_TOL(volume, volume_of(expected->occt()), 1e-7);
  }
}

// S2163's geometry, at its own size: a ring 3000 across its middle circle
// with an 800 section, the half below Z = 0 cut away, a 96 pad turned 45
// degrees hanging below the flat with its outer corner 0.00002 inside the
// flat's outer edge (radius 1900); the flat moved out (down) 48: below its
// equator the ring narrows that way, its outer edge at Z = -48 is 1897.11
// from the axis. Wanted: the ring down to Z = -48 with the pad joined, the
// pad's sides running on up to the ring past the flat's edge.
void test_turned_pad_past_the_moved_flat_of_a_half_ring() {
  const double c = std::sqrt(0.5);
  const double middle = 1832.1177290060914; // the pad's middle on +X
  const gp_Dir x(1.0, 0.0, 0.0);
  const gp_Dir y(0.0, 1.0, 0.0);
  const auto half_ring = [&](const std::string& feature, double level) -> ShapePtr {
    PrimitiveSpec ring;
    ring.feature = feature;
    ring.kind = PrimitiveKind::Torus;
    ring.a = 1500.0;
    ring.b = 400.0;
    const ShapePtr whole = primitive(ring);
    const ShapePtr below = pad(feature + "c", gp_Pnt(-1901.0, -1901.0, -401.0), x, y, 3802.0, 401.0 + level);
    return whole && below ? one_piece(BooleanOp::Cut, *whole, *below) : nullptr;
  };
  const auto hanging_pad = [&](const std::string& feature) {
    return pad(feature, gp_Pnt(middle, -c * 96.0, -96.0), gp_Dir(c, c, 0.0), gp_Dir(-c, c, 0.0), 96.0, 96.0);
  };
  const ShapePtr body = joined(half_ring("F1", 0.0), hanging_pad("F3"));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string flat = flat_name_at(*body, 0.0);
  CHECK(!flat.empty());
  if (flat.empty()) {
    return;
  }
  // The offset's shell trace (MITCAD_SHELL_TRACE) kept, and printed when it
  // is refused or comes out invalid, so that the check's log shows the
  // region's cells and the first face the checker finds wrong.
  ShapePtr moved;
  {
    const mitcad::geometry::detail::ShellTraceCapture trace;
    moved = offset_or_null(*body, flat, 48.0);
    if (!moved || !BRepCheck_Analyzer(moved->occt()).IsValid() || solids_in(moved->occt()) != 1) {
      // Every line: the first wrong cell or face may come late in it.
      const std::vector<std::string> lines = trace.lines();
      std::printf("half ring with a turned pad: its shell trace (%zu lines)\n", lines.size());
      for (const std::string& line : lines) {
        std::printf("half ring trace: %s\n", line.c_str());
      }
      std::fflush(stdout);
    }
  }
  // Wanted since the torus's halves part away from where the pad's sides,
  // continued, cross the flat's edges (they came 0.00002 from a quarter
  // turn; mitcad#4427).
  CHECK(moved != nullptr);
  if (!moved) {
    return;
  }
  const TopoDS_Shape& solid = moved->occt();
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  CHECK(solids_in(solid) == 1);
  CHECK(flat_at(*moved, flat, -48.0));
  CHECK(in_solid(solid, gp_Pnt(1500.0, 0.0, -40.0)));
  CHECK(!in_solid(solid, gp_Pnt(1500.0, 0.0, -50.0)));
  // The pad under the moved flat, its end where it was.
  CHECK(in_solid(solid, gp_Pnt(1832.1, 0.0, -90.0)));
  CHECK(!in_solid(solid, gp_Pnt(1832.1, 0.0, -100.0)));
  // Past the moved flat's edge: the pad's corner outside the ring is pad,
  // beside it is empty.
  CHECK(in_solid(solid, gp_Pnt(1899.0, 0.0, -40.0)));
  CHECK(!in_solid(solid, gp_Pnt(1899.0, 3.0, -40.0)));
  const ShapePtr expected = joined(half_ring("E1", -48.0), hanging_pad("E3"));
  CHECK(expected != nullptr);
  if (expected) {
    const double volume = volume_of(solid);
    std::printf("half ring with a turned pad: %.3f mm3, expected %.3f\n", volume, volume_of(expected->occt()));
    CHECK_NEAR_TOL(volume, volume_of(expected->occt()), 1e-7);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(offset_face_pad_past_narrowing_edge) {
  test::guarded("test_two_pads_past_the_moved_top_of_a_frustum", test::test_two_pads_past_the_moved_top_of_a_frustum);
  test::guarded("test_two_pads_at_their_sizes", test::test_two_pads_at_their_sizes);
  test::guarded("test_turned_pad_past_the_moved_top_of_a_long_frustum",
                test::test_turned_pad_past_the_moved_top_of_a_long_frustum);
  test::guarded("test_two_pads_beside_holes_past_the_moved_top_of_a_small_frustum",
                test::test_two_pads_beside_holes_past_the_moved_top_of_a_small_frustum);
  test::guarded("test_turned_pad_past_the_moved_flat_of_a_half_ring",
                test::test_turned_pad_past_the_moved_flat_of_a_half_ring);
  if (test::failures == 0) {
    std::puts("test_offset_face_pad_past_narrowing_edge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
