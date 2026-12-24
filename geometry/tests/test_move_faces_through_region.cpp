// SPDX-License-Identifier: MIT
// Move Face and Offset Face where the body's topology changes (mitcad#3469,
// the reduced fixture of a reported design's last two faces that came in as
// the file's bodies).
//
// A plate 10 x 10 x 2.5 (x, y from 0 to 10, z from 0 to 2.5) with a hole
// through it: a round wall of radius 1.65 and, at the bottom, a 45° chamfer
// from radius 2.65 at z = 0 to the wall at z = 1. A flat at x = 9.5 cuts into
// the hole: the hole is the round and the chamfer on the side x < 9.5 only,
// a wall 0.5 thick left between the flat and the plate's side at x = 10.
//
// - Move Face: the hole's round wall and chamfer (centre at x = 8.15)
//   moved 1 mm along -x. The round no longer reaches the flat: the wall
//   becomes a whole round, and the flat a small face below it, where the
//   chamfer still crosses x = 9.5. The faces around cannot follow with the
//   body's topology kept (the wall's straight edges on the flat vanish).
//   The moved hole is filled where it was and cut where it goes, the flat
//   and the plate's top and bottom kept on their surfaces: the volume shrinks
//   by 2.527994 mm³ (the whole round holds more than the part of it the
//   flat filled), as the reported design's file has it.
// - Offset Face: the chamfer of the hole with its centre at x = 7.4 offset
//   2.5 mm out of the material. The chamfer moved that far lies inside the
//   round wall: the chamfer is gone, the round wall reaches the bottom, the
//   flat is gone (the hole no longer reaches it), and the volume grows by
//   5.970114 mm³, as the reported design's file has it. The geometry
//   kernel's offset of the body cannot take a face away and gave no shape.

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
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/move_faces.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/transform.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kFlat = 9.5;

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

bool in_solid(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

ShapePtr one_piece(const BooleanResult& result) {
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

ShapePtr box(const std::string& feature, double x, double y, double z, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Box;
  spec.frame.origin = gp_Pnt(x, y, z);
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

// The plate with the hole whose axis is at (`centre`, 5), the flat at x =
// kFlat cutting into it.
ShapePtr plate_with_hole(double centre) {
  const ShapePtr plate = box("F1", 0.0, 0.0, 0.0, 10.0, 10.0, 2.5);
  PrimitiveSpec round;
  round.feature = "F2";
  round.kind = PrimitiveKind::Cylinder;
  round.frame.origin = gp_Pnt(centre, 5.0, -1.0);
  round.a = 1.65;
  round.c = 4.5;
  // The chamfer's cone from below the plate (radius 3.15 at z = -0.5) up to
  // the round's radius at z = 1: 45°.
  PrimitiveSpec chamfer;
  chamfer.feature = "F3";
  chamfer.kind = PrimitiveKind::Cone;
  chamfer.frame.origin = gp_Pnt(centre, 5.0, -0.5);
  chamfer.a = 3.15;
  chamfer.b = 1.65;
  chamfer.c = 1.5;
  const ShapePtr hole = one_piece(boolean(BooleanOp::Join, {primitive(round).get()}, *primitive(chamfer)));
  if (!hole) {
    return nullptr;
  }
  // The hole on the side of the flat away from the plate's side.
  const ShapePtr side = box("F4", -5.0, -5.0, -5.0, 5.0 + kFlat, 20.0, 15.0);
  const ShapePtr clipped = one_piece(boolean(BooleanOp::Intersect, {hole.get()}, *side));
  if (!clipped) {
    return nullptr;
  }
  return one_piece(boolean(BooleanOp::Cut, {plate.get()}, *clipped));
}

// The body's faces on a surface of the kind, by their first names.
std::vector<std::string> faces_of_kind(const Shape& body, GeomAbs_SurfaceType kind) {
  std::vector<std::string> names;
  for (int i = 0; i < body.face_count(); ++i) {
    if (BRepAdaptor_Surface(body.face(i)).GetType() == kind && !body.face_names(i).empty()) {
      names.push_back(body.face_names(i).front());
    }
  }
  return names;
}

// The faces of the body on the plane x = kFlat, their areas.
std::vector<double> flat_areas(const Shape& body) {
  std::vector<double> areas;
  for (int i = 0; i < body.face_count(); ++i) {
    const BRepAdaptor_Surface surface(body.face(i));
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    const gp_Pln plane = surface.Plane();
    if (plane.Axis().Direction().IsParallel(gp::DX(), 1e-9) && std::abs(plane.Location().X() - kFlat) < 1e-7) {
      areas.push_back(area_of(body.face(i)));
    }
  }
  return areas;
}

bool has_name(const Shape& body, const std::string& name) {
  for (int i = 0; i < body.face_count(); ++i) {
    for (const std::string& n : body.face_names(i)) {
      if (n == name) {
        return true;
      }
    }
  }
  return false;
}

void test_hole_moved_off_the_flat() {
  const ShapePtr body = plate_with_hole(8.15);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::vector<std::string> round = faces_of_kind(*body, GeomAbs_Cylinder);
  const std::vector<std::string> chamfer = faces_of_kind(*body, GeomAbs_Cone);
  CHECK(!round.empty());
  CHECK(!chamfer.empty());
  CHECK(flat_areas(*body).size() == 1);
  std::vector<std::string> moved = round;
  moved.insert(moved.end(), chamfer.begin(), chamfer.end());
  gp_Trsf motion;
  motion.SetTranslation(gp_Vec(-1.0, 0.0, 0.0));
  ShapePtr result;
  try {
    result = move_faces_rigidly("F5", *body, moved, motion);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the move failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  const double grown = volume_of(*result) - volume_of(*body);
  std::printf("moved: volume %+.6f\n", grown);
  CHECK(std::abs(grown + 2.527994) < 1e-4);
  // The round whole, with its names; the chamfer's names kept.
  for (const std::string& name : moved) {
    CHECK(has_name(*result, name));
  }
  // The material between the round and the flat filled; the hole round
  // about its new axis at x = 7.15; the small flat below the round, where
  // the chamfer still reaches past x = 9.5.
  CHECK(in_solid(*result, gp_Pnt(9.3, 5.0, 2.0)));
  CHECK(!in_solid(*result, gp_Pnt(8.7, 5.0, 2.0)));
  CHECK(!in_solid(*result, gp_Pnt(5.6, 5.0, 2.0)));
  CHECK(in_solid(*result, gp_Pnt(5.4, 5.0, 2.0)));
  CHECK(!in_solid(*result, gp_Pnt(9.45, 5.0, 0.1)));
  CHECK(in_solid(*result, gp_Pnt(9.55, 5.0, 0.1)));
  const std::vector<double> flats = flat_areas(*result);
  CHECK(flats.size() == 1);
  if (flats.size() == 1) {
    std::printf("moved: the flat's area %.6f\n", flats.front());
    CHECK(std::abs(flats.front() - 0.483968) < 1e-4);
  }
}

void test_chamfer_offset_away() {
  const ShapePtr body = plate_with_hole(7.4);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::vector<std::string> round = faces_of_kind(*body, GeomAbs_Cylinder);
  const std::vector<std::string> chamfer = faces_of_kind(*body, GeomAbs_Cone);
  CHECK(!chamfer.empty());
  CHECK(flat_areas(*body).size() == 1);
  if (chamfer.empty()) {
    return;
  }
  ShapePtr result;
  try {
    result = offset_faces("F5", *body, chamfer, 2.5);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the offset failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  const double grown = volume_of(*result) - volume_of(*body);
  std::printf("offset: volume %+.6f\n", grown);
  CHECK(std::abs(grown - 5.970114) < 1e-4);
  // The chamfer and the flat gone, the round wall through the plate.
  CHECK(faces_of_kind(*result, GeomAbs_Cone).empty());
  CHECK(flat_areas(*result).empty());
  for (const std::string& name : round) {
    CHECK(has_name(*result, name));
  }
  CHECK(!in_solid(*result, gp_Pnt(7.4 + 1.6, 5.0, 0.1)));
  CHECK(in_solid(*result, gp_Pnt(7.4 + 1.7, 5.0, 0.1)));
  CHECK(in_solid(*result, gp_Pnt(9.6, 5.0, 0.1)));
  Bnd_Box walls;
  for (int i = 0; i < result->face_count(); ++i) {
    if (BRepAdaptor_Surface(result->face(i)).GetType() == GeomAbs_Cylinder) {
      BRepBndLib::Add(result->face(i), walls);
    }
  }
  CHECK(!walls.IsVoid());
  if (!walls.IsVoid()) {
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    walls.Get(x0, y0, z0, x1, y1, z1);
    CHECK(z0 < 1e-3 && z1 > 2.5 - 1e-3);
  }
}

// The offset of the chamfer as above, with the plate turned over (half a
// turn round a line along x through its middle, a location on the same
// faces: Move's motion) (mitcad#5946): the side of the material each face
// bounds is read from how its solid holds it, which the location does not
// change, so the chamfer goes the same way and the volume grows by as much.
void test_chamfer_offset_away_turned_over() {
  const ShapePtr plate = plate_with_hole(7.4);
  CHECK(plate != nullptr);
  if (!plate) {
    return;
  }
  Affine over;
  over.linear = {{{1, 0, 0}, {0, -1, 0}, {0, 0, -1}}};
  over.translation = {0.0, 10.0, 2.5};
  const ShapePtr body = move_shape(*plate, over);
  const std::vector<std::string> chamfer = faces_of_kind(*body, GeomAbs_Cone);
  CHECK(!chamfer.empty());
  if (chamfer.empty()) {
    return;
  }
  ShapePtr result;
  try {
    result = offset_faces("F5", *body, chamfer, 2.5);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the offset of the turned plate failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  const double grown = volume_of(*result) - volume_of(*body);
  std::printf("offset, turned over: volume %+.6f\n", grown);
  CHECK(std::abs(grown - 5.970114) < 1e-4);
  CHECK(faces_of_kind(*result, GeomAbs_Cone).empty());
  CHECK(flat_areas(*result).empty());
  // The chamfer's place at the top now: filled, the round wall through.
  CHECK(!in_solid(*result, gp_Pnt(7.4 + 1.6, 5.0, 2.4)));
  CHECK(in_solid(*result, gp_Pnt(7.4 + 1.7, 5.0, 2.4)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(move_faces_through_region) {
  test::guarded("test_hole_moved_off_the_flat", test::test_hole_moved_off_the_flat);
  test::guarded("test_chamfer_offset_away", test::test_chamfer_offset_away);
  test::guarded("test_chamfer_offset_away_turned_over", test::test_chamfer_offset_away_turned_over);
  if (test::failures == 0) {
    std::puts("test_move_faces_through_region: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
