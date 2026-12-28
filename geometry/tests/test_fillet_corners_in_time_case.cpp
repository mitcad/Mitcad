// SPDX-License-Identifier: MIT
// A rounding of eight edges that the import did not finish in its time
// (mitcad#2713), on the case `fillet-eight-corners-in-time` of
// MITCAD_GEOMETRY_CASES, written by the import's dressup dump
// (MITCAD_IMPORT_DRESSUPS, which writes a fillet cut short by its time) from
// a reported design: `input.shape`, the body the fillet was built on (its
// faces named as the import named them; it is the file's state before the
// fillet), `before.shape` and `after.shape`, the bodies the file stores
// before and after it, and `edges.txt`, the eight edges, one name per line;
// one constant radius of 3 mm, rolling ball corners, no tangent chain.
//
// The body has a recess with 45 degree side slopes above a pocket whose
// corners are rounded with 2, tangent to the recess's end walls and the
// slopes' feet, so that the recess floor is left only as curvilinear
// triangles 2 mm across at its corners. The edges are the concave corners
// between the end walls and the slopes. At its low end each rounding takes
// the floor's triangle away, and the pocket's corner cylinder and side wall
// grow up to meet it (the file's result keeps the input's 809 faces; the
// eight roundings add the same volume each).
//
// OCCT's fillet left an open result for one corner and failed for the
// eight; MitCad's way round a narrow face then took about 10 s a corner and
// built a result about 14 % off the file's, and the import ran out of its
// time. OCCT port patch 2713 ends such a rounding on the faces beyond,
// grown up to it. The test rounds the eight at once: the input's faces, the
// file's volume (1e-5 relative, 1.4 mm3), in a time well inside the import's
// (printed).

#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>

#include "check.hpp"
#include "mitcad/analysis/compare.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/persist.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"
#include "test_time_scale.hpp"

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

// The case's input, stored bodies and edges; false where the case is not
// there or is not whole.
struct Case {
  mitcad::geometry::ShapePtr input, before, after;
  std::vector<std::string>   edges;
};

bool load(const char* name, Case& out) {
  const std::string folder = case_folder(name);
  if (folder.empty()) {
    return false;
  }
  out.input = stored(folder, "input.shape");
  out.before = stored(folder, "before.shape");
  out.after = stored(folder, "after.shape");
  out.edges = lines(folder, "edges.txt");
  CHECK(out.input && out.before && out.after);
  CHECK(out.edges.size() == 8);
  return out.input && out.before && out.after && out.edges.size() == 8;
}

// MitCad's fillet of `edges` with 3 on the case's input, timed; null with
// the error printed where it refuses.
mitcad::geometry::ShapePtr rounded(const char* name, const Case& c, const std::vector<std::string>& edges,
                                   double& seconds) {
  using namespace mitcad::geometry;
  FilletSet set;
  set.edges = edges;
  set.size = FilletSize::Constant;
  set.radius = 3.0;
  set.tangent_chain = false;
  ShapePtr result;
  std::string error;
  const auto start = std::chrono::steady_clock::now();
  try {
    result = fillet("F94", *c.input, {set}, true);
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  if (!result) {
    std::printf("%s: %zu edges refused after %.2f s: %s\n", name, edges.size(), seconds, error.c_str());
  }
  return result;
}

void test_eight_at_once() {
  using namespace mitcad::geometry;
  const char* name = "fillet-eight-corners-in-time";
  Case c;
  if (!load(name, c)) {
    return;
  }
  double seconds = 0.0;
  const ShapePtr result = rounded(name, c, c.edges, seconds);
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const double volume = mass_properties(*result).volume;
  const double stored_volume = mass_properties(*c.after).volume;
  std::printf("%s: eight at once in %.2f s, %.6f mm3 (%d faces); the file's %.6f mm3 (%d faces)\n", name, seconds,
              volume, result->face_count(), stored_volume, c.after->face_count());
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(result->face_count() == c.after->face_count());
  // Within the history's exact match (1e-5 relative), and well inside the
  // 20 s share the import gives a definition (a loose bound: a loaded
  // machine and a debug build take longer than the kernel's own 0.2 s).
  CHECK_NEAR_TOL(volume, stored_volume, 1e-5);
  CHECK(mitcad::test_time::within(seconds, 20.0, std::string(name) + ": the eight corners at once"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_corners_in_time_case) {
  test::guarded("eight corners at once", test::test_eight_at_once);
  if (test::failures == 0) {
    std::puts("test_fillet_corners_in_time_case: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
