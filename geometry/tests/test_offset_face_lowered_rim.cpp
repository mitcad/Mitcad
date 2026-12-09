// SPDX-License-Identifier: MIT
// Offset Face lowering the rim of a hollow cylinder with detail on its side
// (mitcad#3852, GitHub mitcad/Mitcad#1342).
//
// A cylinder 100 across and 86 high (F1) hollowed from Z = 2 up with a
// cylinder 96 across (F2): a cup whose rim, F1:top, is a ring between the
// outer wall (radius 50) and the inner wall (radius 48). Blocks of 6 mm
// (F3...) stand out of its side in three rows below Z = 76, as the
// reported design's patterned bumps. The rim lies between walls along its
// normal; lowered 2 mm, the ring under it is removed (offset_faces,
// between_walls_along): the body one valid solid less pi (50^2 - 48^2) 2,
// the rim at Z = 84 with its name, every face name of the cup kept and as
// many faces. Tangent Chain on (the rim's edges are sharp, the chain is the
// rim alone) gives the same body.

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
#include <TopAbs_ShapeEnum.hxx>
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

constexpr double kPi = 3.14159265358979323846;
constexpr double kRing = kPi * (50.0 * 50.0 - 48.0 * 48.0);

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1.0e-9, true);
  return std::abs(props.Mass());
}

int solids(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

std::set<std::string> names_of(const Shape& shape) {
  std::set<std::string> names;
  for (int f = 0; f < shape.face_count(); ++f) {
    names.insert(shape.face_names(f).begin(), shape.face_names(f).end());
  }
  return names;
}

ShapePtr joined(const ShapePtr& body, const ShapePtr& tool, BooleanOp op) {
  if (!body || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(op, {body.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

ShapePtr cup_with_blocks() {
  PrimitiveSpec outer;
  outer.feature = "F1";
  outer.kind = PrimitiveKind::Cylinder;
  outer.a = 50.0;
  outer.c = 86.0;
  PrimitiveSpec inner;
  inner.feature = "F2";
  inner.kind = PrimitiveKind::Cylinder;
  inner.frame.origin = gp_Pnt(0.0, 0.0, 2.0);
  inner.a = 48.0;
  inner.c = 90.0;
  ShapePtr body = joined(primitive(outer), primitive(inner), BooleanOp::Cut);
  int feature = 3;
  for (const double z : {10.0, 40.0, 70.0}) {
    // The middle row turned half a step, as a pattern's staggered rows.
    const double shift = (z > 30.0 && z < 50.0) ? 0.5 : 0.0;
    for (int k = 0; k < 12; ++k) {
      const double angle = 2.0 * kPi * (k + shift) / 12.0;
      const gp_Dir radial(std::cos(angle), std::sin(angle), 0.0);
      const gp_Dir across(-std::sin(angle), std::cos(angle), 0.0);
      PrimitiveSpec block;
      block.feature = "F" + std::to_string(feature++);
      block.kind = PrimitiveKind::Box;
      block.frame.origin = gp_Pnt(48.5 * radial.X() - 3.0 * across.X(), 48.5 * radial.Y() - 3.0 * across.Y(), z);
      block.frame.x_axis = radial;
      block.frame.y_axis = across;
      block.a = 6.0;
      block.b = 6.0;
      block.c = 6.0;
      body = joined(body, primitive(block), BooleanOp::Join);
    }
  }
  return body;
}

void check_lowered(const Shape& before, bool tangent_chain) {
  ShapePtr moved;
  try {
    moved = offset_faces("F40", before, {"F1:top"}, -2.0, tangent_chain);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the offset failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(moved != nullptr);
  if (!moved) {
    return;
  }
  const TopoDS_Shape& solid = moved->occt();
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  CHECK(solids(solid) == 1);
  const double removed = volume(before.occt()) - volume(solid);
  std::printf("tangent chain %s: removed %.9f mm3 (the ring %.9f), %d faces (%d before)\n",
              tangent_chain ? "on" : "off", removed, 2.0 * kRing, moved->face_count(), before.face_count());
  CHECK(std::abs(removed - 2.0 * kRing) <= 1.0e-6 * 2.0 * kRing);
  // The rim at Z = 84, the material under it, none above it.
  CHECK(in_solid(solid, gp_Pnt(49.0, 0.0, 83.9)));
  CHECK(!in_solid(solid, gp_Pnt(49.0, 0.0, 84.1)));
  int rims = 0;
  for (int f = 0; f < moved->face_count(); ++f) {
    for (const std::string& name : moved->face_names(f)) {
      if (name == "F1:top") {
        ++rims;
        const BRepAdaptor_Surface surface(moved->face(f));
        CHECK(surface.GetType() == GeomAbs_Plane);
        if (surface.GetType() == GeomAbs_Plane) {
          CHECK(std::abs(surface.Plane().Location().Z() - 84.0) <= 1.0e-7);
        }
      }
    }
  }
  CHECK(rims == 1);
  // The walls and the blocks keep their faces and names.
  CHECK(moved->face_count() == before.face_count());
  const std::set<std::string> had = names_of(before);
  const std::set<std::string> has = names_of(*moved);
  for (const std::string& name : had) {
    if (has.count(name) == 0) {
      std::fprintf(stderr, "face %s is gone\n", name.c_str());
      CHECK(false);
    }
  }
}

void test_rim_lowered_between_walls() {
  const ShapePtr cup = cup_with_blocks();
  CHECK(cup != nullptr);
  if (!cup) {
    return;
  }
  check_lowered(*cup, false);
  check_lowered(*cup, true);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(offset_face_lowered_rim) {
  test::guarded("test_rim_lowered_between_walls", test::test_rim_lowered_between_walls);
  if (test::failures == 0) {
    std::puts("test_offset_face_lowered_rim: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
