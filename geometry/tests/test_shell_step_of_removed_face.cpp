// SPDX-License-Identifier: MIT
// Shell with a removed face that has a step (mitcad#2968, OCCT port patch
// 4194): a concave edge toward a kept face in the removed face's outline.
// The geometry kernel's wall was not done (the side walls' sections stopped
// at the step, short of the riser's wall); the patch builds the wall's end
// past the step, facing the other way, and splits the riser's edge where
// the side walls cross it.
//
// The bodies are made with OCCT as in the port's test of the patch
// (geometry/tests/port/p4194-thick-solid-step-of-a-removed-face.cpp), their
// faces named N1, N2, ..., and shelled by MitCad's shell 2 mm inside, Sharp,
// the face named removed:
// - a block 60 x 40 x 15 whose left half (x 0..30) is raised to 25, the
//   lower top removed: one valid solid of the exact construction's volume
//   48000 - 36 (56 13 + 26 8) = 14304 mm3, the riser keeping its name, the
//   inside of every kept face's wall named offset(<face>), and the wall's
//   end past the step (2 wide under the riser's wall, z = 15) on the
//   removed face's surface; a point under the riser's wall (29, 20, 14) in
//   the cavity, one in it (29, 20, 16) in the solid;
// - a pad 20 x 10 x 5 in a corner of the removed top of a block
//   60 x 40 x 15: one valid solid of 37000 - (56 36 13 + 16 6 3) = 10504,
//   the pad hollow (a point at (10, 5, 16) in the cavity);
// - the same pad flush with the block's side in the middle of it (x
//   20..40, the side meeting the removed top along two edges,
//   mitcad#4194): the same 10504, the pad hollow, the side's wall running
//   up into the pad;
// - a disc 60 across and 15 tall whose half y > 0 is raised to 25, the
//   lower half's top removed (a curved wall meeting the step, mitcad#4194):
//   one valid solid of 18000 pi - (784 pi 13 + 8 A) mm3, A = 784 acos(1/14)
//   - 2 sqrt(780) the area of a disc of radius 28 beyond a chord 2 from its
//   centre; the wall's end past the step open below (0, 1, 14), the riser's
//   wall above it (0, 1, 16) solid.

#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 2.0;

// A block (0, 0, 0)-(60, 40, 15) and a box on its top from (x, y, 15),
// fused, faces on one surface merged, named N1, N2, ... in TopExp order.
ShapePtr block_with(double x, double y, double dx, double dy, double dz) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 60, 40, 15).Shape();
  const TopoDS_Shape top = BRepPrimAPI_MakeBox(gp_Pnt(x, y, 15), dx, dy, dz).Shape();
  BRepAlgoAPI_Fuse fuse(block, top);
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(unify.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(unify.Shape(), faces);
}

gp_Pnt centre_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

// The name of the body's face whose centre has the coordinate `value` along
// the axis (0 x, 1 y, 2 z); empty if none.
std::string face_at(const Shape& shape, int axis, double value) {
  for (int i = 0; i < shape.face_count(); ++i) {
    const gp_Pnt c = centre_of(shape.face(i));
    if (std::abs(c.Coord(axis + 1) - value) < 1e-6 && !shape.face_names(i).empty()) {
      return shape.face_names(i).front();
    }
  }
  return std::string();
}

// The name of the body's face whose centre is `centre`; empty if none.
std::string face_centred_at(const Shape& shape, const gp_Pnt& centre) {
  for (int i = 0; i < shape.face_count(); ++i) {
    if (centre_of(shape.face(i)).Distance(centre) < 1e-6 && !shape.face_names(i).empty()) {
      return shape.face_names(i).front();
    }
  }
  return std::string();
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

TopAbs_State state_of(const Shape& solid, const gp_Pnt& p) {
  BRepClass3d_SolidClassifier classifier(solid.occt(), p, 1e-7);
  return classifier.State();
}

// The body shelled 2 mm inside with the face `removed` open, Sharp, as
// Shell's F9; one valid solid of the volume `expected`, the inside of the
// wall of every face kept named.
ShapePtr shelled(const Shape& body, const std::string& removed, double expected, const char* what) {
  CHECK(!removed.empty());
  ShellSpec spec;
  spec.faces = {removed};
  spec.inside = kWall;
  spec.rounded = false;
  spec.tangent_chain = false;
  ShapePtr wall;
  try {
    wall = shell("F9", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
  }
  CHECK(wall != nullptr);
  if (!wall) {
    return nullptr;
  }
  for (const std::string& note : wall->notes()) {
    std::fprintf(stderr, "%s: note: %s\n", what, note.c_str());
  }
  CHECK(BRepCheck_Analyzer(wall->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(wall->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  const double v = volume_of(wall->occt());
  std::printf("%s: %.6f mm3 (exact %.0f)\n", what, v, expected);
  CHECK(std::abs(v - expected) <= 1e-6 * expected);
  for (int i = 0; i < body.face_count(); ++i) {
    const std::string& name = body.face_names(i).front();
    if (name == removed) {
      continue;
    }
    const bool inside = !wall->find_faces("F9:offset(" + name + ")").empty();
    if (!inside) {
      std::fprintf(stderr, "%s: no inside of the wall along %s\n", what, name.c_str());
    }
    CHECK(inside);
  }
  return wall;
}

void test_lower_top_of_a_step() {
  const ShapePtr body = block_with(0, 0, 30, 40, 10);
  const std::string lower = face_at(*body, 2, 15.0);
  // The riser (x = 30, z 15..25); the bottom's centre also lies at x = 30.
  const std::string riser = face_centred_at(*body, gp_Pnt(30.0, 20.0, 20.0));
  CHECK(!riser.empty());
  const ShapePtr wall = shelled(*body, lower, 48000.0 - 36.0 * (56.0 * 13.0 + 26.0 * 8.0), "the lower top removed");
  if (!wall) {
    return;
  }
  // The riser keeps its name (its edge on the removed top split where the
  // side walls cross it).
  CHECK(!wall->find_faces(riser).empty());
  // The wall's end past the step: under the riser's wall the cavity, in it
  // the solid.
  CHECK(state_of(*wall, gp_Pnt(29, 20, 14)) == TopAbs_OUT);
  CHECK(state_of(*wall, gp_Pnt(29, 20, 16)) == TopAbs_IN);
  CHECK(state_of(*wall, gp_Pnt(27, 20, 16)) == TopAbs_OUT);
}

void test_pad_in_a_corner() {
  const ShapePtr body = block_with(0, 0, 20, 10, 5);
  const ShapePtr wall =
      shelled(*body, face_at(*body, 2, 15.0), 37000.0 - (56.0 * 36.0 * 13.0 + 16.0 * 6.0 * 3.0), "a pad in a corner");
  if (!wall) {
    return;
  }
  CHECK(state_of(*wall, gp_Pnt(10, 5, 16)) == TopAbs_OUT);
  CHECK(state_of(*wall, gp_Pnt(19, 5, 16)) == TopAbs_IN);
}

void test_pad_flush_with_a_side() {
  const ShapePtr body = block_with(20, 0, 20, 10, 5);
  const ShapePtr wall = shelled(*body, face_at(*body, 2, 15.0), 37000.0 - (56.0 * 36.0 * 13.0 + 16.0 * 6.0 * 3.0),
                                "a pad flush with a side");
  if (!wall) {
    return;
  }
  // The pad hollow, its walls standing on the cavity, the side's wall
  // running on up into the pad.
  CHECK(state_of(*wall, gp_Pnt(30, 5, 16)) == TopAbs_OUT);
  CHECK(state_of(*wall, gp_Pnt(21, 5, 16)) == TopAbs_IN);
  CHECK(state_of(*wall, gp_Pnt(21, 5, 14)) == TopAbs_OUT);
  CHECK(state_of(*wall, gp_Pnt(30, 1, 16)) == TopAbs_IN);
  CHECK(state_of(*wall, gp_Pnt(10, 1, 14)) == TopAbs_IN);
}

// A disc 60 across, 15 tall, its half y > 0 raised to 25, faces on one
// surface merged and named as block_with's.
ShapePtr half_raised_disc() {
  const TopoDS_Shape low = BRepPrimAPI_MakeCylinder(30.0, 15.0).Shape();
  const TopoDS_Shape tall = BRepPrimAPI_MakeCylinder(30.0, 25.0).Shape();
  const TopoDS_Shape half = BRepPrimAPI_MakeBox(gp_Pnt(-40, 0, 15), 80, 40, 10).Shape();
  BRepAlgoAPI_Common common(tall, half);
  CHECK(common.IsDone() && !common.HasErrors());
  BRepAlgoAPI_Fuse fuse(low, common.Shape());
  CHECK(fuse.IsDone() && !fuse.HasErrors());
  ShapeUpgrade_UnifySameDomain unify(fuse.Shape());
  unify.Build();
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(unify.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(unify.Shape(), faces);
}

void test_half_raised_disc() {
  const ShapePtr body = half_raised_disc();
  const double pi = std::acos(-1.0);
  const double beyond_chord = 784.0 * std::acos(1.0 / 14.0) - 2.0 * std::sqrt(780.0);
  const ShapePtr wall = shelled(*body, face_at(*body, 2, 15.0), 18000.0 * pi - (784.0 * pi * 13.0 + 8.0 * beyond_chord),
                                "the lower half's top removed");
  if (!wall) {
    return;
  }
  // The wall's end past the step: under the riser's wall the cavity, in it
  // the solid; the raised half hollow, the lower half open above.
  CHECK(state_of(*wall, gp_Pnt(0, 1, 14)) == TopAbs_OUT);
  CHECK(state_of(*wall, gp_Pnt(0, 1, 16)) == TopAbs_IN);
  CHECK(state_of(*wall, gp_Pnt(0, 10, 16)) == TopAbs_OUT);
  CHECK(state_of(*wall, gp_Pnt(0, -29, 14)) == TopAbs_IN);
  CHECK(state_of(*wall, gp_Pnt(29, 0.5, 16)) == TopAbs_IN);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_step_of_removed_face) {
  test::guarded("test_lower_top_of_a_step", test::test_lower_top_of_a_step);
  test::guarded("test_pad_in_a_corner", test::test_pad_in_a_corner);
  test::guarded("test_pad_flush_with_a_side", test::test_pad_flush_with_a_side);
  test::guarded("test_half_raised_disc", test::test_half_raised_disc);
  if (test::failures == 0) {
    std::puts("test_shell_step_of_removed_face: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
