// SPDX-License-Identifier: MIT
// Thicken of the reporter's surface loft of GitHub mitcad/Mitcad#1778
// (mitcad#5672; never committed, found by
// tests/thicken-rails-reported-test.cmake), through the model and the real
// kernel. The design: one component, Loft2 (F10), a surface loft through
// three closed fitted splines (Sketch3, Sketch4, Sketch5 on planes 1, 71.5
// and 243 mm along) guided by four fitted spline rails (Sketch1's c1 and
// c13, Sketch2's c1 and c10), whose sheet is Body2 (F10.b0). The reporter
// previewed Thicken of Body2 by 1 mm (New Body, not symmetric): it ran into
// the kernel's time limit (300 s) and failed; with Sketch1's two rails
// alone it thickened in seconds. Its four faces are tangent at the
// sections and meet at creases up to 24 degrees between them, along the
// rails (mitcad#5697), and the kernel's intersection join over such
// creases did not return; Thicken now joins the wall with arcs there.
// With the loft's faces meeting tangentially along the rails (mitcad#5697)
// the one-sided thicken took 3 s, and the symmetric one failed at once:
// two faces are of degree 9 across with a knot of multiplicity 8, so their
// half-way offsets were only C0, which the kernel's offset refuses; Thicken
// now lowers such knots of the half-way faces' bases where the basis is
// smooth across them (geometry.thicken_offset_basis_knot is the same on a
// small patch).
//
// Thickened by 1 mm, not symmetric and symmetric, each preview answers
// within the normal time with one new body: valid solids whose volume is
// the sheet's area times the thickness, within what the sheet's curvature
// changes it (the wall of a surface bent to a radius r a thickness t to
// one side has t (1 +- t / 2r) of it per unit of area, the smallest radius
// of the sections about 4 mm; half to each side the first order cancels).
// The same with the loft's two Sketch1 rails alone, as the reporter found
// it working, stays so.
//
// The test runs with MITCAD_TRACE_THICKEN set (the cmake script sets it),
// so the log says which step of Thicken ran how long and how the sheet's
// faces meet along their shared edges.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <memory>
#include <string>

#include <BRepCheck_Analyzer.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>

#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

namespace fs = std::filesystem;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_thicken_rails_reported.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// A line as each step begins, written out at once: a step that runs too
// long shows where it is in the log.
void step(const std::string& what) {
  std::printf("%s\n", what.c_str());
  std::fflush(stdout);
}

std::string read_text(const fs::path& path) {
  std::ifstream in(path, std::ios::binary);
  return std::string(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
}

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    return std::string("error: ") + error.what();
  }
}

std::string preview(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.preview(json));
  } catch (const rust::Error& error) {
    return std::string("error: ") + error.what();
  }
}

double seconds_since(std::chrono::steady_clock::time_point start) {
  return std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
}

// The sections and the loft's settings as the design stores them; the
// rails `rails`.
std::string loft(const std::string& rails) {
  return std::string(R"({"type": "loft", "sections": [)"
                     R"({"type": "curves", "sketch": "F6", "curves": ["c5"], "chain": true},)"
                     R"( {"type": "curves", "sketch": "F7", "curves": ["c5"], "chain": true},)"
                     R"( {"type": "curves", "sketch": "F8", "curves": ["c5"], "chain": true}],)"
                     R"( "rails": [)") +
         rails + R"(], "surface": true, "operation": "new_body", "tangent_edges": "merge"})";
}

constexpr const char* kSketch1Rails = R"({"sketch": "F1", "curves": ["c1"], "chain": true},)"
                                      R"( {"sketch": "F1", "curves": ["c13"], "chain": true})";
constexpr const char* kSketch2Rails = R"({"sketch": "F2", "curves": ["c1"], "chain": true},)"
                                      R"( {"sketch": "F2", "curves": ["c10"], "chain": true})";

// Thicken of Body2 as the reporter set it: 1 mm, New Body, `symmetric`.
std::string thicken(bool symmetric) {
  return std::string(R"({"cmd": "add_feature", "def": {"type": "thicken", "bodies": ["F10.b0"], "thickness": 1,)"
                     R"( "symmetric": )") +
         (symmetric ? "true" : "false") + R"(, "operation": "new_body", "participants": []}})";
}

int solids_of(const mitcad::geometry::Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// Thicken previewed (`what` names the case): within the normal time, one
// new body of valid solids whose volume is the sheet's area (`area`) times
// the thickness within `share` of it.
void check_thicken(mitcad::Document& document, const std::string& what, bool symmetric, double area,
                   double share) {
  step(what + ": preview starts");
  const auto start = std::chrono::steady_clock::now();
  const std::string answer = preview(document, thicken(symmetric));
  const double took = seconds_since(start);
  std::printf("%s: %.2f s: %.400s\n", what.c_str(), took, answer.c_str());
  CHECK(took < 120.0);
  CHECK(contains(answer, R"("status":"ok")"));
  // The new body: the next feature's (the design's next uid is F12).
  std::shared_ptr<mitcad::geometry::Shape> made;
  for (int n = 11; n <= 16 && !made; ++n) {
    if (auto body = document.preview_body_shape("F" + std::to_string(n) + ".b0")) {
      made = std::shared_ptr<mitcad::geometry::Shape>(body);
    }
  }
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const int solids = solids_of(*made);
  const double volume = mitcad::geometry::volume(*made);
  const bool valid = BRepCheck_Analyzer(made->occt()).IsValid();
  std::printf("%s: %d solids, volume %.6f mm3 (the sheet's area times 1 mm: %.6f), %s\n", what.c_str(), solids,
              volume, area, valid ? "valid" : "not valid");
  CHECK(solids >= 1);
  CHECK(valid);
  CHECK(std::abs(volume - area) <= share * area);
}

void thicken_rails(const fs::path& design) {
  step("load");
  rust::Box<mitcad::Document> document = mitcad::load_document(read_text(design));
  step("recompute");
  run(*document, R"({"cmd": "recompute"})");
  const auto sheet = document->body_shape("F10.b0");
  CHECK(sheet != nullptr);
  if (!sheet) {
    return;
  }
  CHECK(solids_of(*sheet) == 0);
  const double area = mitcad::geometry::mass_properties(*sheet).area;
  std::printf("Body2 (four rails): area %.6f mm2\n", area);
  CHECK(area > 0.0);

  // The reported case: four rails.
  check_thicken(*document, "four rails, 1 mm", false, area, 0.25);
  check_thicken(*document, "four rails, 1 mm symmetric", true, area, 0.05);

  // Sketch1's two rails alone, as the reporter found it working.
  step("two rails: the loft edited");
  const std::string edited =
      run(*document, R"({"cmd": "edit_feature", "uid": "F10", "def": )" + loft(kSketch1Rails) + "}");
  std::printf("two rails: %.300s\n", edited.c_str());
  CHECK(!contains(edited, "error: "));
  run(*document, R"({"cmd": "recompute"})");
  const auto two = document->body_shape("F10.b0");
  CHECK(two != nullptr);
  if (!two) {
    return;
  }
  const double two_area = mitcad::geometry::mass_properties(*two).area;
  std::printf("Body2 (two rails): area %.6f mm2\n", two_area);
  check_thicken(*document, "two rails, 1 mm", false, two_area, 0.25);

  // Back to the four rails: Body2 as before.
  run(*document,
      R"({"cmd": "edit_feature", "uid": "F10", "def": )" + loft(std::string(kSketch1Rails) + ", " + kSketch2Rails) +
          "}");
  run(*document, R"({"cmd": "recompute"})");
  const auto again = document->body_shape("F10.b0");
  CHECK(again != nullptr);
  if (again) {
    CHECK(std::abs(mitcad::geometry::mass_properties(*again).area - area) <= 1.0e-6 * area);
  }
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(thicken_rails_reported) {
  const fs::path design = argc > 1 ? fs::path(argv[1]) : fs::path();
  if (design.empty() || !fs::is_regular_file(design)) {
    std::fprintf(stderr, "usage: thicken_rails_reported <design>\n");
    return 2;
  }
  thicken_rails(design);
  if (failures == 0) {
    std::puts("thicken_rails_reported: all checks passed");
  }
  return failures == 0 ? 0 : 1;
}
