// SPDX-License-Identifier: MIT
// Check Geometry on an imported surface model (mitcad#3307): a STEP file of
// OCCT's published test data set, a single 70 x 50 mm planar face written
// as an open shell (a surface body), read as the STEP import reads it.
//
// The file is not committed: MITCAD_OCCT_TEST_DATA lists the folders of
// OCCT's test data (separated by ':'; `step/` of one of them holds it).
// Without it the test exits 77 after a message, which ctest counts as
// skipped, not passed. Its body has one finding: the face's
// boundary, an opening it is expected to have (its four free edges,
// closed, 240 mm round), and nothing else. Placed twice, the second copy
// 70.05 mm along X, the two bodies have one gap of 0.05 mm between them,
// along the copies' facing 50 mm edges.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <memory>
#include <string>
#include <vector>

#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Shape.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/geometry_check.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/transform.hpp"
#include "mitcad/io/step.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The file in `step/` of the test data's folders.
constexpr const char* kFile = "trj7_c2-ct-214.stp";

std::string env(const char* name) {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  std::string out;
  if (_dupenv_s(&value, &length, name) == 0 && value != nullptr) {
    out = value;
    std::free(value);
  }
  return out;
#else
  const char* value = std::getenv(name);
  return value != nullptr ? std::string(value) : std::string();
#endif
}

// The file's path; empty without it.
std::string data_file() {
  const std::string folders = env("MITCAD_OCCT_TEST_DATA");
  std::size_t start = 0;
  while (start <= folders.size() && !folders.empty()) {
    const std::size_t end = folders.find(':', start);
    const std::string folder = folders.substr(start, end == std::string::npos ? std::string::npos : end - start);
    if (!folder.empty()) {
      const std::filesystem::path path = std::filesystem::path(folder) / "step" / kFile;
      if (std::filesystem::is_regular_file(path)) {
        return path.string();
      }
    }
    if (end == std::string::npos) {
      break;
    }
    start = end + 1;
  }
  return {};
}

int faces_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    ++count;
  }
  return count;
}

void test_imported_surface(const std::string& path) {
  // The body with faces, named as the model's import names them.
  ShapePtr body;
  for (const mitcad::io::Body& read : mitcad::io::read_step(path)) {
    if (faces_of(read.shape) > 0) {
      CHECK(body == nullptr);
      body = import_body(read.shape, "F1", 0);
    }
  }
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(body->face_count() == 1);
  const GeometryCheck checked = check_geometry(*body);
  for (const CheckFinding& f : checked.findings) {
    std::fprintf(stderr, "imported: %s %s, %zu edges, value %g, %s\n", check_kind_word(f.kind),
                 check_severity_word(f.severity), f.edges.size(), f.value, f.detail.c_str());
  }
  CHECK(!checked.solid);
  CHECK(checked.findings.size() == 1);
  if (checked.findings.size() == 1) {
    const CheckFinding& opening = checked.findings.front();
    CHECK(opening.kind == CheckKind::Opening);
    CHECK(opening.severity == CheckSeverity::Opening);
    CHECK(opening.edges.size() == 4);
    CHECK(opening.closed);
    CHECK_NEAR_TOL(opening.value, 240.0, 1e-6);
    // The face lies in the plane y = 0, from x = -30 to 40, z = -20 to 30.
    CHECK(std::abs(opening.box[1]) < 1e-3 && std::abs(opening.box[4]) < 1e-3);
    CHECK(std::abs(opening.box[0] + 30.0) < 1e-3 && std::abs(opening.box[3] - 40.0) < 1e-3);
    CHECK(std::abs(opening.box[2] + 20.0) < 1e-3 && std::abs(opening.box[5] - 30.0) < 1e-3);
  }
  CHECK(checked.openings.size() == 1);
  if (checked.openings.size() == 1) {
    CHECK(checked.openings[0].faces == NameList{"F1:import(0)"});
  }

  // The body placed twice, the second 70.05 mm along X: its edge at x =
  // -30 then lies 0.05 mm beyond the first's at x = 40.
  Affine beside;
  beside.translation = {70.05, 0.0, 0.0};
  const BodyGaps between = check_gaps_between({body, body}, {Affine(), beside});
  CHECK(between.found == 1);
  CHECK(between.gaps.size() == 1);
  if (between.gaps.size() == 1) {
    const BodyGap& gap = between.gaps.front();
    CHECK(gap.sides[0].body == 0 && gap.sides[1].body == 1);
    CHECK_NEAR_TOL(gap.value, 0.05, 1e-6);
    CHECK_NEAR_TOL(gap.largest, 0.05, 1e-6);
    CHECK(std::abs(gap.from.X() - 40.0) < 1e-6 && std::abs(gap.to.X() - 40.05) < 1e-6);
    // The first is not moved: its coordinates are where it is placed.
    CHECK(gap.from_in_first.Distance(gap.from) < 1e-9 && gap.to_in_first.Distance(gap.to) < 1e-9);
    for (const GapSide& side : gap.sides) {
      CHECK(!body->edge_name(side.edge).empty() || side.free_edge.opening == 0);
    }
    if (body->edge_name(gap.sides[1].edge).empty()) {
      CHECK(std::abs(gap.sides[1].free_edge.middle.X() + 30.0) < 1e-6);
    }
  }
  // Within 0.01 mm: none.
  GeometryCheckLimits tight;
  tight.gap = 0.01;
  CHECK(check_gaps_between({body, body}, {Affine(), beside}, tight).found == 0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(geometry_check_imported) {
  const std::string path = test::data_file();
  if (path.empty()) {
    std::printf("test_imported_surface: skipped (MITCAD_OCCT_TEST_DATA has no step/%s)\n",
                test::kFile);
    return 77;
  }
  test::guarded("test_imported_surface", [&path] { test::test_imported_surface(path); });
  if (test::failures == 0) {
    std::puts("test_geometry_check_imported: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
