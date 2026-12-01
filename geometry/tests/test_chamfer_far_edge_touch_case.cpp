// SPDX-License-Identifier: MIT
// A chamfer of 31 edges at once on a design's base (mitcad#2599,
// mitcad#2714), on the case `chamfer-far-edge-touch-at-once` of
// MITCAD_GEOMETRY_CASES, written by the import's failure dump
// (MITCAD_IMPORT_DRESSUPS) from a reported design: `input.shape`, the body
// the chamfer was built on (its faces named as the import named them; its
// measures are those of the file's state before the chamfer), `before.shape`
// and `after.shape`, the bodies the file stores before and after it, and
// `edges.txt`, the 31 edges, one name per line; equal distances of 1.5 mm.
//
// Six of the edges are rims of holes of radius 1.5 whose chamfer's contact
// on the floor runs along the foot of a half-round notch (or a ledge) about
// the hole for part of the circle and inside the floor for the rest. The
// geometry kernel failed each of them, alone and at once, and MitCad's own
// path past narrow faces gave a result its check refused (`overflow_tangent`
// took the contact along the notch's foot for one touching a far edge in a
// point); the import then built the chamfers one edge at a time. With port
// patch 2714 the kernel builds them: the chamfer at once must build, and be
// the file's state after it (its volume within 1e-6).

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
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

void test_chamfer_of_all_edges_at_once() {
  using namespace mitcad::geometry;
  const char* name = "chamfer-far-edge-touch-at-once";
  const std::string folder = case_folder(name);
  if (folder.empty()) {
    return;
  }
  const ShapePtr input = stored(folder, "input.shape");
  const ShapePtr before = stored(folder, "before.shape");
  const ShapePtr after = stored(folder, "after.shape");
  const std::vector<std::string> edges = lines(folder, "edges.txt");
  CHECK(input && before && after);
  if (!input || !before || !after) {
    return;
  }
  CHECK(edges.size() == 31);
  // The input measures as the file's state before the chamfer.
  const double input_volume = mass_properties(*input).volume;
  CHECK_NEAR_TOL(input_volume, mass_properties(*before).volume, 1e-6);
  ChamferSet set;
  set.edges = edges;
  set.spec.type = ChamferType::EqualDistance;
  set.spec.distance = 1.5;
  set.tangent_chain = false;
  ShapePtr result;
  std::string error;
  try {
    result = chamfer("F37", *input, {set});
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  // (The input stays as it was.)
  CHECK(std::abs(mass_properties(*input).volume - input_volume) <= 1e-9 * input_volume);
  CHECK(result != nullptr);
  if (!result) {
    std::printf("%s: failed at once: %s\n", name, error.c_str());
    return;
  }
  const double volume = mass_properties(*result).volume;
  const double stored_volume = mass_properties(*after).volume;
  std::printf("%s: built at once, %.6f mm3 (%d faces); the file's %.6f mm3 (%d faces)\n", name, volume,
              result->face_count(), stored_volume, after->face_count());
  // (The kernel's chamfer is the stored state's within 2e-9; the faces of one
  // surface MitCad joins may differ from the file's split, not the volume.)
  CHECK_NEAR_TOL(volume, stored_volume, 1e-6);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_far_edge_touch_case) {
  test::guarded("chamfer of all edges at once", test::test_chamfer_of_all_edges_at_once);
  if (test::failures == 0) {
    std::puts("test_chamfer_far_edge_touch_case: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
