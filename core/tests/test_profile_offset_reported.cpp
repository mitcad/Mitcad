// SPDX-License-Identifier: MIT
// Extrude with a Profile Offset on the reporter's design of GitHub
// mitcad/Mitcad#1510 (mitcad#4364; never committed, found by
// tests/profile-offset-reported-test.cmake), through the model and the real
// kernel. The design: Sketch1 (F1) on XY, one circle c2 of diameter 1 at
// the origin, and two Extrudes of its region r{c2} (10 and 6 mm, new
// bodies). Previewing a new Extrude of that region with an inward Profile
// Offset crashed MitCad in OCCT's map of bisectors (OCCT port patch 4364).
//
// A new Extrude 5 mm of r{c2}, new body, previewed: 0.1 and 0.25 inward and
// 0.25 outward build one valid solid, the cylinder of radius 0.4, 0.25 and
// 0.75 (volume pi r^2 5 within 1e-6 relative); 0.5 and 0.6 inward are
// refused as leaving nothing of the profile. Committed 0.2 inward: the
// body of radius 0.3, also after a recompute of the whole design; the
// design's own bodies stay as they were.

#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <regex>
#include <string>

#include <BRepCheck_Analyzer.hxx>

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
    std::fprintf(stderr, "test_profile_offset_reported.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;

std::string read_text(const fs::path& path) {
  std::ifstream in(path, std::ios::binary);
  return std::string(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
}

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

// The command's answer; the error's text (prefixed "error: ") when the
// model refuses it.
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

// An Extrude 5 mm of the circle's region with a Profile Offset.
std::string extrusion(double distance, bool inward) {
  char offset[96];
  std::snprintf(offset, sizeof offset, R"({"distance": %.17g, "inward": %s})", distance, inward ? "true" : "false");
  return std::string(R"({"cmd": "add_feature", "def": {"type": "extrude", )") +
         R"("profiles": [{"sketch": "F1", "region": "r{c2}"}], )" +
         R"("extent": {"type": "distance", "distance": 5}, "operation": "new_body", )" +
         R"("profile_offset": )" + offset + "}}";
}

// The first feature id an answer names ("F4").
std::string first_feature(const std::string& answer) {
  static const std::regex feature(R"re("uid":"(F[0-9]+)")re");
  std::smatch found;
  return std::regex_search(answer, found, feature) ? found[1].str() : std::string();
}

// The body is one valid solid of the cylinder 5 high of `radius`.
void check_cylinder(const mitcad::geometry::Shape* body, double radius, const char* what) {
  CHECK(body != nullptr);
  if (!body) {
    std::fprintf(stderr, "%s: no body\n", what);
    return;
  }
  const double volume = mitcad::geometry::volume(*body);
  const double expected = kPi * radius * radius * 5.0;
  std::printf("%s: volume %.9f (expected %.9f)\n", what, volume, expected);
  CHECK(std::abs(volume - expected) <= 1.0e-6 * expected);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
}

void profile_offsets(const fs::path& design) {
  rust::Box<mitcad::Document> document = mitcad::load_document(read_text(design));
  run(*document, R"({"cmd": "recompute"})");
  const auto first = document->body_shape("F2.b0");
  const auto second = document->body_shape("F3.b0");
  CHECK(first && second);
  const double first_volume = first ? mitcad::geometry::volume(*first) : 0.0;
  CHECK(std::abs(first_volume - kPi * 0.25 * 10.0) <= 1.0e-6 * kPi * 2.5);

  // Previewed: inward and outward offsets build the cylinder of the
  // offset circle.
  const struct {
    double distance;
    bool inward;
    double radius;
  } built[] = {{0.1, true, 0.4}, {0.25, true, 0.25}, {0.25, false, 0.75}};
  for (const auto& c : built) {
    const std::string answer = preview(*document, extrusion(c.distance, c.inward));
    std::printf("preview %g %s: %s\n", c.distance, c.inward ? "inward" : "outward", answer.c_str());
    CHECK(contains(answer, R"("status":"ok")"));
    const std::string uid = first_feature(answer);
    CHECK(!uid.empty());
    check_cylinder(document->preview_body_shape(uid + ".b0").get(), c.radius, "preview");
  }
  // An inward offset of the radius or more leaves nothing.
  for (const double distance : {0.5, 0.6}) {
    const std::string answer = preview(*document, extrusion(distance, true));
    std::printf("preview %g inward: %s\n", distance, answer.c_str());
    CHECK(!contains(answer, R"("status":"ok")"));
    CHECK(contains(answer, "nothing of it would be left"));
  }

  // Committed, and recomputed.
  const std::string added = run(*document, extrusion(0.2, true));
  const std::string uid = first_feature(added);
  CHECK(!uid.empty());
  check_cylinder(document->body_shape(uid + ".b0").get(), 0.3, "committed");
  run(*document, R"({"cmd": "recompute"})");
  check_cylinder(document->body_shape(uid + ".b0").get(), 0.3, "recomputed");
  const auto after = document->body_shape("F2.b0");
  CHECK(after && std::abs(mitcad::geometry::volume(*after) - first_volume) <= 1.0e-9 * first_volume);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(profile_offset_reported) {
  const fs::path design = argc > 1 ? fs::path(argv[1]) : fs::path();
  if (design.empty() || !fs::is_regular_file(design)) {
    std::fprintf(stderr, "usage: profile_offset_reported <design>\n");
    return 2;
  }
  profile_offsets(design);
  if (failures == 0) {
    std::puts("profile_offset_reported: all checks passed");
  }
  return failures == 0 ? 0 : 1;
}
