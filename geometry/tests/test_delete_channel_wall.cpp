// SPDX-License-Identifier: MIT
// Delete Face of a wall of a closed channel through a body (mitcad#4226):
// a thin tunnel whose walls meet each other at concave edges all round it.
// The other walls cannot close the gap the deleted one leaves (across the
// channel they already meet each other); the geometry kernel's defeaturing
// of the wall alone fails because the walls' trimmed extensions end in no
// solid. The delete fills the channel: its walls go together, and an end
// face only they bound with them.
//
// Synthetic: a block 20 x 100 x 100 with a tunnel along x through its middle
// whose section is a curvilinear triangle (the corner of y > 48, z < 52
// outside a circle of radius 2.5 about y = 50, z = 50: a piece of a
// cylinder and two plane strips, about 0.12 mm2), as a pipe's cut leaves
// beside a corner; blind (to x = 12, closed by a small end face). Deleting
// the cylinder's piece gives the whole block back.
//
// The reported case: `delete-channel-wall` of MITCAD_GEOMETRY_CASES, written
// by the import's failure dump (MITCAD_IMPORT_DRESSUPS) from a reported
// design: `input.shape`, the body before the first delete (its faces named
// as the import names them), `after.shape`, the file's body after it, and
// `faces.txt`, the face; `input-2.shape`, `after-2.shape` and `faces-2.txt`
// the same for the second delete, its mirror image. The file's deletes fill
// a channel 44 mm long beside a pipe's cut (50 faces to 47, 5.24 mm3; 47 to
// 44, 5.32 mm3): the results are within the history's exact match of the
// file's, with its faces. Skipped without the case.
//
// The deletes leave their inputs as they are: the input check is on.

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>

#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/persist.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

// The block with the tunnel cut along x from x0 to x1 (past the block's
// ends: through it), every face named "T:f<i>".
ShapePtr tunnelled(double x0, double x1) {
  const double length = x1 - x0;
  const TopoDS_Shape square = BRepPrimAPI_MakeBox(gp_Pnt(x0, 48, 49), length, 3, 3).Shape();
  const TopoDS_Shape round =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x0, 50, 50), gp_Dir(1, 0, 0)), 2.5, length).Shape();
  const TopoDS_Shape tunnel = BRepAlgoAPI_Cut(square, round).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 20, 100, 100).Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Cut(block, tunnel).Shape();
  std::vector<Shape::NamedFace> named;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    named.push_back({f.Current(), {"T:f" + std::to_string(i++)}});
  }
  return std::make_shared<Shape>(body, named);
}

// The name of the body's one cylindrical face, empty where it has none.
std::string cylinder_of(const Shape& body) {
  for (int i = 0; i < body.face_count(); ++i) {
    if (BRepAdaptor_Surface(body.face(i)).GetType() == GeomAbs_Cylinder) {
      return body.face_names(i).empty() ? std::string() : body.face_names(i).front();
    }
  }
  return {};
}

// The index of the face carrying `name`, -1 where none does.
int face_named(const Shape& shape, const std::string& name) {
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& own : shape.face_names(i)) {
      if (own == name) {
        return i;
      }
    }
  }
  return -1;
}

void check_filled(const char* what, double x1) {
  using namespace mitcad::geometry;
  const ShapePtr body = tunnelled(-1.0, x1);
  const double before = mass_properties(*body).volume;
  CHECK(before < 20.0 * 100.0 * 100.0 - 1.0);
  const std::string wall = cylinder_of(*body);
  CHECK(!wall.empty());
  if (wall.empty()) {
    return;
  }
  ShapePtr result;
  std::string error;
  try {
    result = delete_faces("F9", *body, {wall});
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  CHECK(result != nullptr);
  if (!result) {
    std::printf("%s: not deleted: %s\n", what, error.c_str());
    return;
  }
  // The block again: its volume, six faces, valid; the wall gone.
  CHECK_NEAR_TOL(mass_properties(*result).volume, 20.0 * 100.0 * 100.0, 1e-9);
  CHECK(result->face_count() == 6);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(face_named(*result, wall) < 0);
}

void test_blind_channel() { check_filled("blind channel", 12.0); }

std::string cases_root() {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  std::string out;
  if (_dupenv_s(&value, &length, "MITCAD_GEOMETRY_CASES") == 0 && value != nullptr) {
    out = value;
    std::free(value);
  }
  return out;
#else
  const char* value = std::getenv("MITCAD_GEOMETRY_CASES");
  return value != nullptr ? std::string(value) : std::string();
#endif
}

// A body the import stored (serialize_shape's bytes), null where the file
// is missing.
ShapePtr stored(const std::filesystem::path& folder, const std::string& file) {
  std::ifstream in(folder / file, std::ios::binary);
  if (!in) {
    return nullptr;
  }
  std::ostringstream data;
  data << in.rdbuf();
  return mitcad::geometry::deserialize_shape(data.str());
}

// The first non-empty line of a text file of the case.
std::string first_line(const std::filesystem::path& folder, const std::string& file) {
  std::ifstream in(folder / file);
  std::string line;
  while (std::getline(in, line)) {
    if (!line.empty() && line.back() == '\r') {
      line.pop_back();
    }
    if (!line.empty()) {
      return line;
    }
  }
  return {};
}

void check_reported(const std::filesystem::path& folder, const std::string& suffix) {
  using namespace mitcad::geometry;
  const ShapePtr input = stored(folder, "input" + suffix + ".shape");
  const ShapePtr after = stored(folder, "after" + suffix + ".shape");
  const std::string face = first_line(folder, "faces" + suffix + ".txt");
  CHECK(input && after && !face.empty());
  if (!input || !after || face.empty()) {
    return;
  }
  CHECK(face_named(*input, face) >= 0);
  const double input_volume = mass_properties(*input).volume;
  ShapePtr result;
  std::string error;
  try {
    result = delete_faces("F47", *input, {face});
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  CHECK(result != nullptr);
  if (!result) {
    std::printf("delete-channel-wall%s: not deleted: %s\n", suffix.c_str(), error.c_str());
    return;
  }
  const double volume = mass_properties(*result).volume;
  const double stored_volume = mass_properties(*after).volume;
  std::printf("delete-channel-wall%s: %.6f mm3 (%d faces); the file's %.6f mm3 (%d faces)\n", suffix.c_str(),
              volume, result->face_count(), stored_volume, after->face_count());
  // Within the history's exact match (1e-5 relative); the change itself
  // (5.24 mm3) within 0.1 %.
  CHECK_NEAR_TOL(volume, stored_volume, 1e-5);
  CHECK(std::abs((volume - input_volume) - (stored_volume - input_volume)) <=
        1e-3 * std::abs(stored_volume - input_volume));
  CHECK(result->face_count() == after->face_count());
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(face_named(*result, face) < 0);
}

void test_reported_channel() {
  const std::string root = cases_root();
  if (root.empty()) {
    std::puts("delete-channel-wall: skipped (MITCAD_GEOMETRY_CASES is not set)");
    return;
  }
  const std::filesystem::path folder = std::filesystem::path(root) / "delete-channel-wall";
  if (!std::filesystem::is_directory(folder)) {
    std::puts("delete-channel-wall: skipped (MITCAD_GEOMETRY_CASES has no such case)");
    return;
  }
  check_reported(folder, "");
  check_reported(folder, "-2");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(delete_channel_wall) {
  // The bodies are read, never changed (T0e).
  mitcad::geometry::enable_input_checks(true);
  test::guarded("test_blind_channel", test::test_blind_channel);
  test::guarded("test_reported_channel", test::test_reported_channel);
  const std::vector<std::string> changes = mitcad::geometry::input_changes();
  for (const std::string& change : changes) {
    std::fprintf(stderr, "input changed: %s\n", change.c_str());
  }
  CHECK(changes.empty());
  if (test::failures == 0) {
    std::puts("test_delete_channel_wall: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
