// SPDX-License-Identifier: MIT
// A drum with a ring of radial bores, shelled 2 mm inside with its bottom
// face removed (an open shell) (mitcad#2968).
//
// The drum is 100 across and 120 high; 24 bores 6 across run radially from
// radius 30 out through its side at height 60, so that near their inner
// ends neighbouring bores are only about 1.85 mm apart, less than twice the
// wall. The geometry kernel's wall gives each bore its own tube of wall,
// 2 mm round it, and the tubes of neighbouring bores cross near their inner
// ends: a wall that passes the shape check but counts the overlaps of the
// tubes against the cavity. Such a wall of an open shell is now refused as
// the inside of a closed shell's wall is, and the cavity takes it apart:
// the walls of neighbouring bores merge where they cross, and the drum is
// hollow at its centre and open at its bottom.
//
// The shell: one valid solid, the centre hollow, no wall at the bottom, the
// top and side walls 2 mm thick, the wall between two neighbouring bores
// near their inner ends solid, and the cavity's volume that of the drum 4 mm
// smaller across and 2 mm lower (854 107 mm3) less the 24 tubes 10 across
// round the bores (each from 2 mm before the bore's end, about 1 565 mm3),
// less their overlaps (about 49 mm3 each): about 817 720 mm3. A wall built
// on the crossing tubes counts the 24 overlaps against the cavity (about
// 816 550 mm3).

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <string>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;
constexpr double kWall = 2.0;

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

ShapePtr cylinder(const std::string& feature, const Frame& frame, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame = frame;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

// The one piece of a boolean, or null.
ShapePtr one_piece(BooleanOp op, const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(op, {&target}, tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// The drum with its bores; null where a step gives other than one piece.
ShapePtr drum() {
  ShapePtr body = cylinder("F1", Frame(), 50.0, 120.0);
  for (int i = 0; i < 24 && body; ++i) {
    const double angle = i * kPi / 12.0;
    Frame frame;
    frame.origin = gp_Pnt(30.0 * std::cos(angle), 30.0 * std::sin(angle), 60.0);
    // The normal x_axis x y_axis runs out radially.
    frame.x_axis = gp_Dir(-std::sin(angle), std::cos(angle), 0.0);
    frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
    body = one_piece(BooleanOp::Cut, *body, *cylinder("F" + std::to_string(2 + i), frame, 3.0, 25.0));
  }
  return body;
}

// The name of the drum's bottom face (the plane at z = 0).
std::string bottom_of(const Shape& body) {
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Location().Z()) < 1e-9 &&
        !body.face_names(f).empty()) {
      return body.face_names(f).front();
    }
  }
  return std::string();
}

// Exercise the real crossing check while making the cavity fail, so the
// refusal is returned instead of the repaired wall.
void check_crossing_refusal(const Shape& body, const ShellSpec& spec) {
  std::string refused;
#ifdef _WIN32
  _putenv_s("MITCAD_TEST_OCCT_REFUSES", "shell cavity");
#else
  setenv("MITCAD_TEST_OCCT_REFUSES", "shell cavity", 1);
#endif
  try {
    shell("F40", body, spec);
  } catch (const std::exception& error) {
    refused = error.what();
  }
#ifdef _WIN32
  _putenv_s("MITCAD_TEST_OCCT_REFUSES", "");
#else
  unsetenv("MITCAD_TEST_OCCT_REFUSES");
#endif
  std::printf("crossing refusal: %s\n", refused.c_str());
  const std::string message = error_message(refused);
  CHECK(message.find("the inside of the wall would cross itself") != std::string::npos);
  CHECK(message.find("twice its thickness") != std::string::npos);
  const std::size_t places = refused.find("\"places\":");
  CHECK(places != std::string::npos);
  if (places == std::string::npos) {
    return;
  }
  int bores = 0;
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(body.face(f));
    if (surface.GetType() != GeomAbs_Cylinder || std::abs(surface.Cylinder().Axis().Direction().Z()) > 1e-9 ||
        body.face_names(f).empty()) {
      continue;
    }
    const std::string& name = body.face_names(f).front();
    if (refused.find("{\"kind\":\"face\",\"name\":" + json_text(name) + "}", places) != std::string::npos) {
      CHECK(message.find(name) == std::string::npos);
      CHECK(refused.find(name, message.size()) < places);
      ++bores;
    }
  }
  CHECK(bores == 2);
}

void test_open_bored_drum() {
  const ShapePtr body = drum();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string bottom = bottom_of(*body);
  CHECK(!bottom.empty());
  ShellSpec spec;
  spec.faces = {bottom};
  spec.inside = kWall;
  ShapePtr result;
  try {
    result = shell("F40", *body, spec);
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
  CHECK(solids_of(wall) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // The centre hollow, open at the bottom, the top wall 2 mm thick.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 60.0)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 0.5)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 117.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 119.0)));
  // The side wall, down to the opening.
  CHECK(in_solid(wall, gp_Pnt(0.0, 49.0, 30.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 49.0, 0.5)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 47.0, 30.0)));
  // Between two neighbouring bores near their inner ends (0.92 mm from
  // each), where their walls merge.
  const double half = kPi / 24.0;
  CHECK(in_solid(wall, gp_Pnt(30.0 * std::cos(half), 30.0 * std::sin(half), 60.0)));
  // Further out, where the bores are more than twice the wall apart, the
  // cavity runs between them.
  CHECK(!in_solid(wall, gp_Pnt(45.0 * std::cos(half), 45.0 * std::sin(half), 60.0)));
  // In a bore, outside.
  CHECK(!in_solid(wall, gp_Pnt(40.0, 0.0, 60.0)));
  const double cavity = volume_of(body->occt()) - volume_of(wall);
  std::printf("open drum: cavity %.1f mm3\n", cavity);
  CHECK(cavity > 817100.0);
  CHECK(cavity < 821000.0);
  check_crossing_refusal(*body, spec);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_open_bored_drum) {
  test::guarded("test_open_bored_drum", test::test_open_bored_drum);
  if (test::failures == 0) {
    std::puts("test_shell_open_bored_drum: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
