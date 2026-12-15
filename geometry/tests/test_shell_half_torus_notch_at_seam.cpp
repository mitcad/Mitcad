// SPDX-License-Identifier: MIT
// Shell with no face removed (a closed void) of the upper half of a torus
// whose notch, cut into the outer rim of its flat face, lies at the torus's
// seam, after the flat face is moved out with Offset Face (mitcad#4662, a
// stress item of mitcad#4597).
//
// The torus is about Z, its centre circle 60 across and its tube 16, cut
// flat at Z = 0; a notch 1.9 across and 4 high stands on Z = 0, its centre on
// the flat face's outer rim (radius 38); the flat face moves out 3.2, and
// the shell's wall is 0.96. The torus's seam is the meridian at +X.
//   - the notch's side 0.00002 from the seam's meridian, its centre at
//     Y = 0.9499210385092625 (the item as written): the notch's cylinder
//     crosses the meridian's plane by 0.079 micrometres, which splits the
//     seam in two;
//   - the notch's side 0.1 from the meridian.
// The shell of both failed ("the offset faces do not close up"): the
// geometry kernel's closed offset stopped where the notch's wall, offset,
// grows across the seam. The same bodies with the torus's seam a quarter
// turn away (its x axis along +Y; every point of the body the same) were
// shelled. The shell now builds the wall again on the body with the seam
// turned a quarter turn from the edges near it and the rim edges that
// met at the old seam's end joined (that end left a rim edge shorter
// than the wall beside the notch).
// (mitcad#4807) The same notch half a turn round (its centre at -X,
// Y = -0.9499210385092625, its side 0.079 micrometres across the meridian
// at -X), the torus's seam at +X: the shell failed too ("the offset faces'
// edges cannot be extended"). The notch's cylinder starts its period on its
// side of +X, there toward the torus's axis: the section of the notch's
// offset wall with the torus's offset came in three pieces closing on
// themselves, all near the notch's edge on the torus's lower band, and the
// band's offset found no end of that edge's image (port patch 4807). Its
// reference has the seam at +Y and the notch's cylinder starting its period
// away from the torus (every point the same).
// Each checks one valid solid with the outside and the inside of the wall,
// the volume of the wall equal to that of the same body with the seam at
// +Y, the faces' names kept, the hollow, the wall under the moved face and
// the outside beside it.

#include <cmath>
#include <cstdio>
#include <exception>
#include <set>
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

ShapePtr made(const std::string& feature, PrimitiveKind kind, const gp_Pnt& origin, const gp_Dir& x_axis,
              double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = kind;
  spec.frame.origin = origin;
  spec.frame.x_axis = x_axis;
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0).Crossed(x_axis);
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

ShapePtr cut(const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(BooleanOp::Cut, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// The name of the body's planar face square to Z at height z.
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

// The half torus with its seam's meridian along `seam`, the notch centred
// at Y = `notch_y` on the rim (on the side of +X, or with `far` half a turn
// round, at -X and -`notch_y`; the notch's cylinder starting its period
// on the side of +X, or with `turned` on the side of -X), the flat face
// moved out 3.2: null where a step failed.
ShapePtr moved_body(const gp_Dir& seam, double notch_y, bool far = false, bool turned = false) {
  const gp_Dir x(1.0, 0.0, 0.0);
  ShapePtr body = made("F1", PrimitiveKind::Torus, gp_Pnt(0.0, 0.0, 0.0), seam, 30.0, 8.0, 0.0);
  body = cut(body, made("F2", PrimitiveKind::Box, gp_Pnt(-39.0, -39.0, -9.0), x, 78.0, 78.0, 9.0));
  const double side = far ? -1.0 : 1.0;
  const double notch_x = side * std::sqrt(38.0 * 38.0 - notch_y * notch_y);
  const gp_Dir notch_axis = turned ? gp_Dir(-1.0, 0.0, 0.0) : x;
  body = cut(body, made("F3", PrimitiveKind::Cylinder, gp_Pnt(notch_x, side * notch_y, 0.0), notch_axis, 0.95,
                        0.0, 4.0));
  CHECK(body != nullptr);
  if (!body) {
    return nullptr;
  }
  const std::string flat = flat_at(*body, 0.0);
  CHECK(!flat.empty());
  if (flat.empty()) {
    return nullptr;
  }
  try {
    const ShapePtr moved = offset_faces("F4", *body, {flat}, 3.2);
    CHECK(moved != nullptr && BRepCheck_Analyzer(moved->occt()).IsValid());
    CHECK(moved && !flat_at(*moved, -3.2).empty());
    return moved;
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the offset failed: %s\n", error.what());
    CHECK(false);
  }
  return nullptr;
}

// The closed shell of `body` with the 0.96 wall; null where it failed.
ShapePtr shelled(const char* what, const Shape& body) {
  ShellSpec spec;
  spec.inside = 0.96;
  try {
    return shell("F5", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the shell failed: %s\n", what, error.what());
  }
  return nullptr;
}

void notch_at_seam(const char* what, double notch_y, bool far = false) {
  const ShapePtr at_x = moved_body(gp_Dir(1.0, 0.0, 0.0), notch_y, far);
  // (Half a turn round, the reference's notch cylinder starts its period
  // away from the torus too: its wall's offset was cut there, mitcad#4807.)
  const ShapePtr at_y = moved_body(gp_Dir(0.0, 1.0, 0.0), notch_y, far, far);
  if (!at_x || !at_y) {
    return;
  }
  // The same body either way.
  CHECK_NEAR_TOL(volume_of(at_x->occt()), volume_of(at_y->occt()), 1e-6);
  const ShapePtr reference = shelled("the seam a quarter turn away", *at_y);
  const ShapePtr result = shelled(what, *at_x);
  CHECK(reference != nullptr);
  CHECK(result != nullptr);
  if (!reference || !result) {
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
  const double volume = volume_of(solid);
  const double wanted = volume_of(reference->occt());
  std::printf("%s: wall %.6f mm3, with the seam a quarter turn away %.6f, the body %.6f\n", what, volume, wanted,
              volume_of(at_x->occt()));
  CHECK(volume < volume_of(at_x->occt()));
  CHECK_NEAR_TOL(volume, wanted, 1e-4);
  // The body's faces keep their names on the outside of the wall.
  std::set<std::string> names;
  for (int f = 0; f < result->face_count(); ++f) {
    for (const std::string& name : result->face_names(f)) {
      names.insert(name);
    }
  }
  for (int f = 0; f < at_x->face_count(); ++f) {
    CHECK(!at_x->face_names(f).empty() && names.count(at_x->face_names(f).front()) == 1);
  }
  // The hollow in the tube, the wall under the moved face, the outside
  // below it.
  CHECK(!in_solid(solid, gp_Pnt(-30.0, 0.0, 2.0)));
  CHECK(in_solid(solid, gp_Pnt(-30.0, 0.0, -2.72)));
  CHECK(!in_solid(solid, gp_Pnt(-30.0, 0.0, -3.5)));
  // The notch stays open.
  const double side = far ? -1.0 : 1.0;
  CHECK(!in_solid(solid, gp_Pnt(side * 37.5, side * 0.95, -1.0)));
}

void test_notch_crossing_the_seam() { notch_at_seam("notch across the seam", 0.9499210385092625); }

void test_notch_beside_the_seam() { notch_at_seam("notch 0.1 from the seam", 1.05); }

void test_notch_half_a_turn_from_the_seam() {
  notch_at_seam("notch half a turn from the seam", 0.9499210385092625, true);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_half_torus_notch_at_seam) {
  test::guarded("test_notch_crossing_the_seam", test::test_notch_crossing_the_seam);
  test::guarded("test_notch_beside_the_seam", test::test_notch_beside_the_seam);
  test::guarded("test_notch_half_a_turn_from_the_seam", test::test_notch_half_a_turn_from_the_seam);
  if (test::failures == 0) {
    std::puts("test_shell_half_torus_notch_at_seam: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
