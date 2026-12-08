// SPDX-License-Identifier: MIT
// A modelled thread in a blind hole, shelled 1.2 mm inside with no face
// removed (a closed void) (mitcad#2968, the CAD acid tests' acid-3 with its
// thread).
//
// A block 40 x 40 x 30 with a hole 4.917 across and 20 deep from the middle
// of its top, an M6x1 internal thread (the basic profile, roots at radius 3)
// modelled along its upper 15, running out through the hole's mouth. The
// thread's teeth are thinner than twice the wall: their flanks are the
// cavity's thin faces. The thin part grew from them across the convex edges
// at the hole's mouth over the top face into every face the block's convex
// edges reach, could not be taken away, and the shell was refused. It now
// grows only into the faces no wider than twice the wall (the crests and
// the flanks beside them), the teeth are taken away before the offset, and
// the wall runs round the roots: 1.2 from the roots (radius 4.2 from 13.8
// up) and from the plain bore under the thread (radius 3.6585 from 8.8 up).
//
// The cavity: the block 2.4 smaller (37.6 x 37.6 x 27.6 = 39 019.776 mm3)
// less those two cylinders up to the cavity's top at 28.8 (831.265 and
// 210.237 mm3): 37 978.3 mm3, within what the inside of the wall could do
// along the teeth (the offset of the flanks lies between radius 3.9 and
// 4.2).

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/thread.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 1.2;
constexpr double kBore = 4.917 / 2;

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

// The faces of the shape with a name starting with `prefix`.
int faces_starting(const Shape& shape, const std::string& prefix) {
  int count = 0;
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.compare(0, prefix.size(), prefix) == 0) {
        ++count;
        break;
      }
    }
  }
  return count;
}

ShapePtr threaded_block() {
  PrimitiveSpec block;
  block.feature = "F1";
  block.kind = PrimitiveKind::Box;
  block.frame.origin = gp_Pnt(0.0, 0.0, 0.0);
  block.a = 40.0;
  block.b = 40.0;
  block.c = 30.0;
  PrimitiveSpec hole;
  hole.feature = "F2";
  hole.kind = PrimitiveKind::Cylinder;
  hole.frame.origin = gp_Pnt(20.0, 20.0, 10.0);
  hole.a = kBore;
  hole.c = 21.0;
  const BooleanResult cut = boolean(BooleanOp::Cut, {primitive(block).get()}, *primitive(hole));
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return nullptr;
  }
  const ShapePtr body = cut.pieces.front().shape;
  std::string bore;
  for (int f = 0; f < body->face_count(); ++f) {
    const BRepAdaptor_Surface surface(body->face(f));
    if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - kBore) < 1e-9 &&
        !body->face_names(f).empty()) {
      bore = body->face_names(f).front();
    }
  }
  CHECK(!bore.empty());
  if (bore.empty()) {
    return nullptr;
  }
  // M6x1, the basic profile.
  const double h = std::sqrt(3.0) / 2;
  ThreadSpec spec;
  spec.feature = "T";
  spec.faces = {bore};
  spec.pitch = 1.0;
  spec.major = 6.0;
  spec.minor = 6.0 - 1.25 * h;
  spec.pitch_diameter = 6.0 - 0.75 * h;
  spec.full_length = false;
  spec.length = 15.0;
  spec.offset = 0.0;
  spec.high_end = true;
  return modeled_thread(*body, spec);
}

void test_threaded_hole() {
  const ShapePtr body = threaded_block();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const int teeth = faces_starting(*body, "T:thread(");
  CHECK(teeth > 0);
  ShellSpec spec;
  spec.inside = kWall;
  ShapePtr result;
  try {
    result = shell("F9", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the shell failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "note: %s\n", note.c_str());
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  // The outside and the inside of the wall.
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // Hollow inside.
  CHECK(!in_solid(wall, gp_Pnt(8.0, 8.0, 15.0)));
  CHECK(!in_solid(wall, gp_Pnt(32.0, 32.0, 20.0)));
  // The hole open, the wall round the thread's roots, hollow beyond it.
  CHECK(!in_solid(wall, gp_Pnt(20.0, 20.0, 22.0)));
  CHECK(in_solid(wall, gp_Pnt(23.6, 20.0, 22.0)));
  CHECK(in_solid(wall, gp_Pnt(20.0, 16.4, 25.0)));
  CHECK(!in_solid(wall, gp_Pnt(24.8, 20.0, 22.0)));
  CHECK(!in_solid(wall, gp_Pnt(20.0, 15.2, 25.0)));
  // Round the plain bore under the thread and under its floor.
  CHECK(in_solid(wall, gp_Pnt(23.0, 20.0, 12.0)));
  CHECK(!in_solid(wall, gp_Pnt(24.2, 20.0, 12.0)));
  CHECK(in_solid(wall, gp_Pnt(20.0, 20.0, 9.5)));
  CHECK(!in_solid(wall, gp_Pnt(20.0, 20.0, 8.0)));
  // The outer walls 1.2.
  CHECK(in_solid(wall, gp_Pnt(0.6, 20.0, 15.0)));
  CHECK(in_solid(wall, gp_Pnt(8.0, 20.0, 29.4)));
  CHECK(!in_solid(wall, gp_Pnt(8.0, 20.0, 28.5)));
  CHECK(in_solid(wall, gp_Pnt(8.0, 20.0, 0.6)));
  // The teeth keep their faces.
  CHECK(faces_starting(*result, "T:thread(") == teeth);
  const double cavity = volume_of(body->occt()) - volume_of(wall);
  std::printf("threaded hole: cavity %.3f mm3\n", cavity);
  CHECK(cavity > 37880.0);
  CHECK(cavity < 38060.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_threaded_hole) {
  test::guarded("test_threaded_hole", test::test_threaded_hole);
  if (test::failures == 0) {
    std::puts("test_shell_threaded_hole: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
