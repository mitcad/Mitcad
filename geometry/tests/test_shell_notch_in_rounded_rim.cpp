// SPDX-License-Identifier: MIT
// Shell of a tray with a round notch across its rounded rim (mitcad#6133,
// MitCad Cloud report #2361; the body in notched_tray.hpp): 2 inside with
// the bottom removed, the rim's roundings of 1.5 closing up in the wall.
//
// Before, the wall had no inside along the notch: the top's inside ran
// through it, the shell warned of a wall down to 0.00 mm, and a face of the
// wall could not be meshed. Now, with either shell type, and with a face
// given its own thickness (another way through the shell, the thickness the
// same): the notch has its inside, 2 away, the volume is the exact one,
// every face has a mesh, and the one warning left is that the 26 roundings
// close up.

#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <Poly_Triangulation.hxx>
#include <TopLoc_Location.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"
#include "notched_tray.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The tray with its faces named T:f<n>, the faces the test looks at by what
// they are.
ShapePtr named_tray(std::string& bottom, std::string& notch, std::string& floor) {
  const TopoDS_Shape body = tray::body(tray::Stage::Notched);
  if (body.IsNull()) {
    return nullptr;
  }
  std::vector<Shape::NamedFace> named;
  int number = 0;
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    const std::string name = "T:f" + std::to_string(++number);
    named.push_back({it.Current(), {name}});
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    const double z = props.CentreOfMass().Z();
    if (surface.GetType() == GeomAbs_Plane && std::abs(z) < 1e-6) {
      bottom = name;
    } else if (surface.GetType() == GeomAbs_Plane && std::abs(z - 13.0) < 1e-6) {
      floor = name;
    } else if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - 5.0) < 1e-6 &&
               z > 45.0) {
      notch = name;
    }
  }
  return std::make_shared<Shape>(body, named);
}

void check_shell(const Shape& body, const ShellSpec& spec, const std::string& notch, const char* what) {
  ShapePtr result;
  try {
    result = shell("S", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the shell failed: %s\n", what, error.what());
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  GProp_GProps props;
  BRepGProp::VolumeProperties(wall, props, 1e-9, true);
  std::printf("%s: volume %.3f, %d faces\n", what, props.Mass(), result->face_count());
  CHECK(std::abs(props.Mass() - tray::wall_volume(tray::Stage::Notched)) < 0.05);

  // The notch's inside, 2 from it.
  const std::vector<int> outside = result->find_faces(notch);
  const std::vector<int> inside = result->find_faces("S:offset(" + notch + ")");
  CHECK(outside.size() == 1);
  CHECK(inside.size() == 1);
  if (outside.size() == 1 && inside.size() == 1) {
    BRepExtrema_DistShapeShape apart(result->face(outside.front()), result->face(inside.front()));
    CHECK(apart.IsDone() && std::abs(apart.Value() - 2.0) < 1e-4);
  }

  // The roundings close up; nothing is run past, left solid or thinner.
  for (const std::string& note : result->notes()) {
    std::printf("  note: %s\n", note.c_str());
  }
  CHECK(result->notes().size() == 1);
  if (!result->notes().empty()) {
    CHECK(result->notes().front().find("a rounding over 26 faces closes up") == 0);
  }

  BRepMesh_IncrementalMesh mesh(wall, 0.1, false, 0.5, false);
  for (int f = 0; f < result->face_count(); ++f) {
    TopLoc_Location location;
    const occ::handle<Poly_Triangulation> triangles =
        BRep_Tool::Triangulation(TopoDS::Face(result->face(f)), location);
    const bool meshed = !triangles.IsNull() && triangles->NbTriangles() > 0;
    if (!meshed) {
      std::fprintf(stderr, "%s: a face of the wall has no mesh\n", what);
    }
    CHECK(meshed);
  }
}

void test_shell_of_a_tray_with_a_notch_in_its_rounded_rim() {
  std::string bottom;
  std::string notch;
  std::string floor;
  const ShapePtr body = named_tray(bottom, notch, floor);
  CHECK(body != nullptr);
  CHECK(!bottom.empty() && !notch.empty() && !floor.empty());
  if (!body || bottom.empty() || notch.empty() || floor.empty()) {
    return;
  }
  ShellSpec spec;
  spec.faces = {bottom};
  spec.inside = 2.0;
  check_shell(*body, spec, notch, "Sharp");
  spec.rounded = true;
  check_shell(*body, spec, notch, "Rounded");
  // The pocket's floor with a thickness of its own.
  spec.rounded = false;
  ShellFace own;
  own.face = floor;
  own.inside = 2.0;
  spec.own = {own};
  check_shell(*body, spec, notch, "Sharp, a face with its own thickness");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_notch_in_rounded_rim) {
  test::guarded("test_shell_of_a_tray_with_a_notch_in_its_rounded_rim",
                test::test_shell_of_a_tray_with_a_notch_in_its_rounded_rim);
  if (test::failures == 0) {
    std::puts("test_shell_notch_in_rounded_rim: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
