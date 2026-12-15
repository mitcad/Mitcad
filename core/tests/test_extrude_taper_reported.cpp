// SPDX-License-Identifier: MIT
// The tapered Extrude Cut of the reporter's design of GitHub
// mitcad/Mitcad#1625 (mitcad#4778, recovered from autosave; never
// committed, found by tests/extrude-taper-reported-test.cmake), through the
// model and the real kernel. The design: one component, Sketch1 (F1) on XY
// and four extrusions of its regions up from it. The reporter picked one
// region of Sketch1 (a ring 2.25 mm wide between circles of radius 2.25
// and 4.5, less a circle of radius 1 and one of radius 6.8 that cut into
// it, above a line that cuts it 0.1 deep) and previewed an Extrude Cut
// 5 mm up with Taper Angle -30 degrees (All Edges): the preview ran for
// over 40 minutes. Leaning in, the hole's wall meets the radius 1 circle's
// 0.98 mm up, and the draft of that holed profile leaned them past their
// meeting without returning (geometry/tests/test_taper_vanishing_arc.cpp
// builds the same profile alone).
//
// Previewed at -30, -10 and -5 degrees, each within the normal time: the
// tool is one valid solid of the profile's offset integrated over the
// height (worked out apart from MitCad: 39.517904771, 124.510949832 and
// 171.360905323 mm3; at -30 degrees the ring closes 1.949 mm up and the
// tool ends in that ridge), each body loses what the tool takes of it and
// what that cuts off it, which is the Cut's new body. At -45 degrees the
// outline alone closes before the end and the preview is refused with the
// taper's message. Committed at -30 degrees, the bodies are the previewed
// ones, also after a recompute of the whole design.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <map>
#include <memory>
#include <string>

#include <BRepAlgoAPI_Common.hxx>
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
    std::fprintf(stderr, "test_extrude_taper_reported.cpp:%d: check failed: %s\n", line, expression);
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

constexpr double kPi = 3.14159265358979323846;

// The region the reporter picked.
constexpr const char* kRegion =
    "r{c53[c55,c81],c53[c81,c85],c53[c85,c55],c55[c53,c53]#1,c81[c53,c53],c85[c53,c53]}";

// The design's bodies that may be there.
constexpr const char* kBodies[] = {"F2.b0", "F3.b0", "F3.b1", "F4.b0", "F4.b1"};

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

// The Cut as the reporter set it: the region 5 mm up from the sketch,
// One Side, Profile Plane, every wall leaned by `degrees`, the targets
// found as the design's own extrusions find them.
std::string cut(double degrees) {
  char taper[64];
  std::snprintf(taper, sizeof taper, "%.17g", degrees * kPi / 180.0);
  return std::string(R"({"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": ")") +
         kRegion + R"("}], "extent": {"type": "distance", "distance": 5, "taper": )" + taper +
         R"(}, "operation": "cut", "cut_scope": {"context": {"component": "C1", "occurrence": "O1"},)"
         R"( "targets": {"type": "automatic", "excluded": [], "excluded_bodies": []}}}})";
}

double volume_of(const mitcad::geometry::Shape* shape) { return shape ? mitcad::geometry::volume(*shape) : 0.0; }

double seconds_since(std::chrono::steady_clock::time_point start) {
  return std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
}

using Bodies = std::map<std::string, std::shared_ptr<mitcad::geometry::Shape>>;

Bodies bodies_of(const mitcad::Document& document) {
  Bodies bodies;
  for (const char* uid : kBodies) {
    if (auto shape = document.body_shape(uid)) {
      bodies[uid] = std::shared_ptr<mitcad::geometry::Shape>(shape);
    }
  }
  return bodies;
}

// The ring of a body `height` thick that a tool leaning `degrees` in cuts
// off about the hole (radius 2.25, a hole of every body): between the
// hole's wall and the tool's, which moves out by t tan(angle) at height t,
// pi (r k h^2 + k^2 h^3 / 3) with k = tan(angle).
double ring_about_the_hole(double degrees, double height) {
  const double k = std::tan(std::abs(degrees) * kPi / 180.0);
  const double r = 2.25;
  return kPi * (r * k * height * height + k * k * height * height * height / 3.0);
}

// The Cut previewed at `degrees`: done within the normal time, its tool the
// tapered solid of volume `tool_volume`, each body less what the tool
// takes of it and what that cuts off it. What is cut off (`split_volume`)
// is the Cut's new bodies: the plate body (Body1) reaches 2.7 mm over the
// region, and the tool cuts the ring about the hole off it below there.
// The previewed bodies' volumes go to `after`.
void check_preview(mitcad::Document& document, const Bodies& before, double degrees, double tool_volume,
                   double split_volume, std::map<std::string, double>* after) {
  step("preview " + std::to_string(degrees) + " degrees: starts");
  const auto start = std::chrono::steady_clock::now();
  const std::string answer = preview(document, cut(degrees));
  const double took = seconds_since(start);
  std::printf("preview %g degrees: %.2f s: %.400s\n", degrees, took, answer.c_str());
  CHECK(took < 60.0);
  CHECK(contains(answer, R"("status":"ok")"));
  const auto tool = document.preview_tool_shape();
  CHECK(tool != nullptr);
  if (!tool) {
    return;
  }
  step("  tool: volume and check");
  const double got = volume_of(tool.get());
  std::printf("  tool: volume %.9f (expected %.9f)\n", got, tool_volume);
  CHECK(std::abs(got - tool_volume) <= 1.0e-6 * tool_volume);
  CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
  double taken = 0.0;
  double cut_off = 0.0;
  for (const auto& [uid, shape] : before) {
    step("  " + uid + ": what the tool takes of it");
    const double was = volume_of(shape.get());
    const auto previewed = document.preview_body_shape(uid);
    const double now = previewed ? volume_of(previewed.get()) : was;
    const double expected =
        mitcad::geometry::volume(mitcad::geometry::Shape(BRepAlgoAPI_Common(shape->occt(), tool->occt()).Shape()));
    std::printf("  %s: %.9f -> %.9f, less %.9f (the tool takes %.9f of it)\n", uid.c_str(), was, now, was - now,
                expected);
    // The tool's part, and what it cuts off the body, never less.
    CHECK((was - now) - expected >= -1.0e-6 * std::max(1.0, expected));
    cut_off += (was - now) - expected;
    if (previewed) {
      CHECK(BRepCheck_Analyzer(previewed->occt()).IsValid());
    }
    taken += expected;
    if (after) {
      (*after)[uid] = now;
    }
  }
  // The tool lies wholly in the extrusions of the region: it cuts.
  CHECK(taken > tool_volume - 1.0e-6 * tool_volume);
  // What it cut off is the Cut's new bodies (the next feature's, F6),
  // each a valid solid, together the ring about the hole.
  double made = 0.0;
  for (int i = 0; i < 8; ++i) {
    const std::string uid = "F6.b" + std::to_string(i);
    if (const auto body = document.preview_body_shape(uid)) {
      const double volume = volume_of(body.get());
      std::printf("  new %s: %.9f\n", uid.c_str(), volume);
      CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
      made += volume;
    }
  }
  std::printf("  cut off %.9f, new bodies %.9f (expected %.9f)\n", cut_off, made, split_volume);
  // The cut-off part is the difference of the bodies' booleans with the
  // tool, so its noise scales with the tool, not with what is cut off (at
  // -30 degrees nothing is, and the losses less the tool's parts came out
  // at 1.06e-6 mm3 of a 39.5 mm3 tool).
  CHECK(std::abs(cut_off - split_volume) <= 1.0e-6 * std::max(tool_volume, split_volume));
  CHECK(std::abs(made - split_volume) <= 1.0e-6 * std::max(1.0, split_volume));
}

void tapered_cut(const fs::path& design) {
  step("load");
  rust::Box<mitcad::Document> document = mitcad::load_document(read_text(design));
  step("recompute");
  run(*document, R"({"cmd": "recompute"})");
  step("recomputed");
  const Bodies before = bodies_of(*document);
  CHECK(before.size() >= 2);
  for (const auto& [uid, shape] : before) {
    std::printf("%s: volume %.9f\n", uid.c_str(), volume_of(shape.get()));
  }

  // 45 degrees: the outline alone (the profile without its hole) closes
  // 3.941 mm up, so the outline's taper less the hole's cannot be made:
  // refused in words.
  step("preview -45 degrees: starts");
  const auto start = std::chrono::steady_clock::now();
  const std::string refused = preview(*document, cut(-45.0));
  const double took = seconds_since(start);
  std::printf("preview -45 degrees: %.2f s: %.400s\n", took, refused.c_str());
  CHECK(took < 60.0);
  CHECK(!contains(refused, R"("status":"ok")"));
  CHECK(contains(refused, "the taper closes the whole profile before the end of the extrusion"));

  // The reported angle: the ring closes 1.949 mm up and the tool ends in
  // that ridge (a ring whose walls meet, mitcad#235), below the plate
  // body's 2.7 mm, so nothing is cut off. Smaller: the hole meets the notch
  // 3.213 mm up, the arc vanishes 3.613 mm up and the hole meets the bite
  // 4.160 mm up; at 5 degrees nothing meets (the draft, as before).
  std::map<std::string, double> previewed;
  check_preview(*document, before, -30.0, 39.517904771, 0.0, &previewed);
  check_preview(*document, before, -10.0, 124.510949832, ring_about_the_hole(-10.0, 2.7), nullptr);
  check_preview(*document, before, -5.0, 171.360905323, ring_about_the_hole(-5.0, 2.7), nullptr);

  // Committed at the reported angle, and recomputed: the previewed bodies.
  step("commit -30 degrees: starts");
  const auto committing = std::chrono::steady_clock::now();
  const std::string added = run(*document, cut(-30.0));
  std::printf("commit -30 degrees: %.2f s: %.400s\n", seconds_since(committing), added.c_str());
  CHECK(contains(added, R"("error":null)"));
  for (const char* when : {"committed", "recomputed"}) {
    if (std::string(when) == "recomputed") {
      step("recompute after the commit");
      run(*document, R"({"cmd": "recompute"})");
    }
    for (const auto& [uid, volume] : previewed) {
      const auto body = document->body_shape(uid);
      const double now = body ? volume_of(body.get()) : 0.0;
      std::printf("%s %s: volume %.9f (previewed %.9f)\n", when, uid.c_str(), now, volume);
      CHECK(std::abs(now - volume) <= 1.0e-6 * std::max(1.0, volume));
    }
  }
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(extrude_taper_reported) {
  const fs::path design = argc > 1 ? fs::path(argv[1]) : fs::path();
  if (design.empty() || !fs::is_regular_file(design)) {
    std::fprintf(stderr, "usage: extrude_taper_reported <design>\n");
    return 2;
  }
  tapered_cut(design);
  if (failures == 0) {
    std::puts("extrude_taper_reported: all checks passed");
  }
  return failures == 0 ? 0 : 1;
}
