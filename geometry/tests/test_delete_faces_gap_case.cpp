// SPDX-License-Identifier: MIT
// A delete of two faces whose neighbours the geometry kernel's defeaturing
// does not extend to close the gap (mitcad#2599), on the case
// `delete-two-face-gap` of MITCAD_GEOMETRY_CASES, written by the import's
// failure dump (MITCAD_IMPORT_DRESSUPS, with `--retry-bodies replace`) from
// a reported design: `input.shape`, the file's own stored body before the
// delete (its faces named as the import named them), `before.shape` and
// `after.shape`, the bodies the file stores before and after it, and
// `faces.txt`, the two faces, one name per line: two pieces of one side
// face. The file's delete removes 125.3 mm3 (196 faces to 194).
//
// The two pieces are the undersides of two overhangs, one at each end of a
// rail: their neighbours trimmed by each other did not close the gap (the
// wall below each overhang has to rise until it meets the slope and the top
// beyond the neighbours, and the rounded reliefs beside it, whose faces run
// across their cylinders' seams, rise to the top as well). Since port patch
// 2715 the delete builds (mitcad#2715): it must be the file's state after
// it, valid, with the file's 194 faces. Should it fail again, the failure
// is printed with the kernel's own alerts and the faces around the gap.

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <fstream>
#include <set>
#include <sstream>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>

#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/persist.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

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

// The case's folder; empty, with a line saying why, where it is not there.
std::string case_folder(const char* name) {
  const std::string root = cases_root();
  if (root.empty()) {
    std::printf("%s: skipped (MITCAD_GEOMETRY_CASES is not set)\n", name);
    return {};
  }
  const std::filesystem::path folder = std::filesystem::path(root) / name;
  if (!std::filesystem::is_directory(folder)) {
    std::printf("%s: skipped (MITCAD_GEOMETRY_CASES has no such case)\n", name);
    return {};
  }
  return folder.string();
}

// A body the import stored (serialize_shape's bytes), null where the file
// is missing.
mitcad::geometry::ShapePtr stored(const std::string& folder, const char* file) {
  std::ifstream in(std::filesystem::path(folder) / file, std::ios::binary);
  if (!in) {
    return nullptr;
  }
  std::ostringstream data;
  data << in.rdbuf();
  return mitcad::geometry::deserialize_shape(data.str());
}

// The non-empty lines of a text file of the case.
std::vector<std::string> lines(const std::string& folder, const char* file) {
  std::ifstream in(std::filesystem::path(folder) / file);
  std::vector<std::string> out;
  std::string line;
  while (std::getline(in, line)) {
    if (!line.empty() && line.back() == '\r') {
      line.pop_back();
    }
    if (!line.empty()) {
      out.push_back(line);
    }
  }
  return out;
}

const char* surface_kind(const TopoDS_Face& face) {
  switch (BRepAdaptor_Surface(face).GetType()) {
  case GeomAbs_Plane:
    return "plane";
  case GeomAbs_Cylinder:
    return "cylinder";
  case GeomAbs_Cone:
    return "cone";
  case GeomAbs_Sphere:
    return "sphere";
  case GeomAbs_Torus:
    return "torus";
  case GeomAbs_BSplineSurface:
    return "B-spline";
  case GeomAbs_SurfaceOfExtrusion:
    return "extrusion";
  case GeomAbs_SurfaceOfRevolution:
    return "revolution";
  case GeomAbs_OffsetSurface:
    return "offset";
  default:
    return "other";
  }
}

double face_area(const TopoDS_Face& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// The index of the face carrying `name`, -1 where none does.
int face_named(const mitcad::geometry::Shape& shape, const std::string& name) {
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& own : shape.face_names(i)) {
      if (own == name) {
        return i;
      }
    }
  }
  return -1;
}

// The first name of face i (a face without one: its index).
std::string name_of(const mitcad::geometry::Shape& body, int i) {
  const mitcad::geometry::NameList& names = body.face_names(i);
  return names.empty() ? "face " + std::to_string(i) : names.front();
}

// The faces to delete and the faces round them, with their surfaces, and
// the kernel's own alerts of the defeaturing (the cause where it fails).
void describe(const mitcad::geometry::Shape& body, const std::vector<int>& chosen) {
  for (int f : chosen) {
    const TopoDS_Face& face = body.face(f);
    std::printf("  delete %s: %s, %.4f mm2\n", name_of(body, f).c_str(), surface_kind(face), face_area(face));
    std::set<int> around;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const int edge = body.edge_index(e.Current());
      if (edge < 0) {
        continue;
      }
      for (int other : body.edge_faces(edge)) {
        if (other >= 0 && other != f) {
          around.insert(other);
        }
      }
    }
    for (int other : around) {
      std::printf("    beside %s: %s, %.4f mm2\n", name_of(body, other).c_str(), surface_kind(body.face(other)),
                  face_area(body.face(other)));
    }
  }
  BRepAlgoAPI_Defeaturing maker;
  maker.SetShape(body.occt());
  for (int f : chosen) {
    maker.AddFaceToRemove(body.face(f));
  }
  maker.SetRunParallel(false);
  maker.Build();
  std::ostringstream alerts;
  maker.DumpErrors(alerts);
  maker.DumpWarnings(alerts);
  std::printf("  the kernel's defeaturing: %s; %s\n", maker.IsDone() ? "done" : "not done", alerts.str().c_str());
}

void test_delete_of_two_side_face_pieces() {
  using namespace mitcad::geometry;
  const char* name = "delete-two-face-gap";
  const std::string folder = case_folder(name);
  if (folder.empty()) {
    return;
  }
  const ShapePtr input = stored(folder, "input.shape");
  const ShapePtr before = stored(folder, "before.shape");
  const ShapePtr after = stored(folder, "after.shape");
  const std::vector<std::string> faces = lines(folder, "faces.txt");
  CHECK(input && before && after);
  if (!input || !before || !after) {
    return;
  }
  CHECK(faces.size() == 2);
  std::vector<int> chosen;
  for (const std::string& face : faces) {
    const int index = face_named(*input, face);
    CHECK(index >= 0);
    if (index >= 0) {
      chosen.push_back(index);
    }
  }
  // The input is the file's own state before the delete.
  const double input_volume = mass_properties(*input).volume;
  CHECK_NEAR_TOL(input_volume, mass_properties(*before).volume, 1e-6);
  ShapePtr result;
  std::string error;
  try {
    result = delete_faces("F63", *input, faces);
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  // (The input stays as it was.)
  CHECK(std::abs(mass_properties(*input).volume - input_volume) <= 1e-9 * input_volume);
  CHECK(result != nullptr);
  if (!result) {
    std::printf("%s: not deleted: %s\n", name, error.c_str());
    describe(*input, chosen);
    return;
  }
  const double volume = mass_properties(*result).volume;
  const double stored_volume = mass_properties(*after).volume;
  std::printf("%s: deleted, %.6f mm3 (%d faces); the file's %.6f mm3 (%d faces)\n", name, volume,
              result->face_count(), stored_volume, after->face_count());
  // Within the history's exact match (1e-5 relative).
  CHECK_NEAR_TOL(volume, stored_volume, 1e-5);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(result->face_count() == after->face_count());
  // The two faces are gone.
  for (const std::string& face : faces) {
    CHECK(face_named(*result, face) < 0);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(delete_faces_gap_case) {
  test::guarded("delete of two side face pieces", test::test_delete_of_two_side_face_pieces);
  if (test::failures == 0) {
    std::puts("test_delete_faces_gap_case: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
