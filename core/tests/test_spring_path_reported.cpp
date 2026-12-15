// SPDX-License-Identifier: MIT
// A pigtail spring's path joined with Composite Curve (mitcad#4568, MitCad
// Cloud feedback report 1802), on the reporter's design (never committed;
// found by tests/spring-path-reported-test.cmake), through the model and the
// real kernel. In the design Sketch1 (F2) on Plane1, 10.5 mm under XY, holds
// a 40 mm arc (c1) from (-40, 0) round 220 degrees; HelixCurve1 (F3) runs
// about Z, radius 60 mm, pitch 25 mm, 4 turns, from 140 degrees; BlendCurve1
// (F4) goes tangent from the arc's end to the helix's start; Plane2 (F5)
// stands at the arc's start and Sketch2 (F6) on it holds the 5 mm circle.
// The panel refuses the three as Sweep's Path picked together (they are of
// different sources) and says to join them with Composite Curve; here that
// workflow:
//   - Composite Curve of the arc, BlendCurve1 and HelixCurve1, the arc
//     first: computes; its preview reads one open chain from the arc's free
//     end, longer than the arc and the helix together;
//   - Sweep of Sketch2's circle along that one curve feature: computes, one
//     solid whose volume is the circle's area times the chain's length (the
//     whole chain swept), reaching under the arc's plane and over the
//     helix's top.
// A failure prints the feature's timeline entry: the geometry's own
// diagnostic, apart from the panel's.

#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <string>

#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

namespace fs = std::filesystem;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_spring_path_reported.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The arc: radius 40 mm over 220 degrees; the helix: radius 60 mm, pitch
// 25 mm, 4 turns; the plane of the arc 10.5 mm under XY; the profile 5 mm
// across.
const double kPi = 3.14159265358979323846;
const double kArc = 40.0 * 220.0 * kPi / 180.0;
const double kHelix = 4.0 * std::sqrt(std::pow(2.0 * kPi * 60.0, 2) + 25.0 * 25.0);
const double kArcPlane = -10.5;
const double kHelixTop = 4.0 * 25.0;
const double kRadius = 2.5;

std::string read_text(const fs::path& path) {
  std::ifstream in(path, std::ios::binary);
  return std::string(std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>());
}

bool contains(const std::string& text, const std::string& part) {
  return text.find(part) != std::string::npos;
}

// The timeline's entry of the feature `uid`, or empty.
std::string timeline_entry(const mitcad::Document& document, const std::string& uid) {
  const std::string timeline(document.query(R"({"query": "timeline"})"));
  const std::size_t at = timeline.find("\"uid\":\"" + uid + "\"");
  if (at == std::string::npos) {
    return {};
  }
  std::size_t begin = at;
  int depth = 0;
  while (begin > 0) {
    --begin;
    if (timeline[begin] == '}') {
      ++depth;
    } else if (timeline[begin] == '{' && depth-- == 0) {
      break;
    }
  }
  depth = 0;
  for (std::size_t i = begin; i < timeline.size(); ++i) {
    depth += timeline[i] == '{' ? 1 : timeline[i] == '}' ? -1 : 0;
    if (depth == 0) {
      return timeline.substr(begin, i - begin + 1);
    }
  }
  return timeline.substr(begin);
}

// The text after `"key":` in `text` from `from` on, to the next ',' or '}'.
std::string value_after(const std::string& text, const std::string& key, std::size_t from = 0) {
  const std::string quoted = "\"" + key + "\":";
  const std::size_t at = text.find(quoted, from);
  if (at == std::string::npos) {
    return {};
  }
  const std::size_t begin = at + quoted.size();
  return text.substr(begin, text.find_first_of(",}", begin) - begin);
}

// Adds the feature `def`; its uid, or empty (the answer printed) when the
// model refused it.
std::string add(mitcad::Document& document, const char* step, const std::string& def) {
  try {
    const std::string result(document.command(R"({"cmd": "add_feature", "def": )" + def + "}"));
    std::string uid = value_after(result, "uid");
    if (uid.size() >= 2 && uid.front() == '"') {
      return uid.substr(1, uid.size() - 2);
    }
    std::fprintf(stderr, "%s: no feature added: %s\n", step, result.c_str());
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "%s refused: %s\n", step, error.what());
  }
  ++failures;
  return {};
}

// Whether the feature computed; else its timeline entry is printed.
bool computed(const mitcad::Document& document, const char* step, const std::string& uid) {
  const std::string entry = timeline_entry(document, uid);
  const bool ok = !entry.empty() && contains(entry, R"("status":"ok")");
  if (!ok) {
    std::fprintf(stderr, "%s (%s) did not compute: %s\n", step, uid.c_str(), entry.substr(0, 3000).c_str());
  }
  return ok;
}

// The first region of the sketch (the profiles query's `region`).
std::string first_region(const mitcad::Document& document, const char* sketch) {
  const std::string result(document.query(std::string(R"({"query": "profiles", "sketch": ")") + sketch + "\"}"));
  const std::string key = R"("region":")";
  const std::size_t at = result.find(key);
  if (at == std::string::npos) {
    std::fprintf(stderr, "sketch %s has no region: %s\n", sketch, result.substr(0, 1500).c_str());
    return {};
  }
  const std::size_t from = at + key.size();
  return result.substr(from, result.find('"', from) - from);
}

const char* const kComposite =
    R"({"type": "composite_curve", "curves": [{"sketch": "F2", "curve": "c1"}, {"feature": "F4"}, {"feature": "F3"}]})";

void spring(const fs::path& design) {
  rust::Box<mitcad::Document> document = mitcad::load_document(read_text(design));
  document->command(R"({"cmd": "recompute"})");
  for (const char* uid : {"F2", "F3", "F4", "F5", "F6"}) {
    CHECK(computed(*document, "the reported design", uid));
  }

  // The chain as the panel's preview reads it: open, from the arc's free
  // end at (-40, 0, -10.5), the arc, the blend and the helix together.
  const std::string report(
      document->preview(std::string(R"({"cmd": "add_feature", "def": )") + kComposite + "}"));
  const std::size_t run = report.find(R"("composite_curve":)");
  CHECK(run != std::string::npos);
  if (run == std::string::npos) {
    std::fprintf(stderr, "the composite's preview has no chain: %s\n", report.substr(0, 3000).c_str());
    return;
  }
  const std::string length_text = value_after(report, "length", run);
  const double length = length_text.empty() ? 0.0 : std::stod(length_text);
  const std::size_t start = report.find(R"("start":)", run);
  std::printf("the chain: %.6f mm (the arc %.6f mm, the helix %.6f mm), closed %s, %s\n", length, kArc, kHelix,
              value_after(report, "closed", run).c_str(),
              start == std::string::npos ? "no start" : report.substr(start, 60).c_str());
  CHECK(value_after(report, "closed", run) == "false");
  // It starts at the arc's free end, where Sketch2's circle stands.
  CHECK(start != std::string::npos);
  if (start != std::string::npos) {
    const std::size_t open = report.find('[', start);
    const std::size_t close = report.find(']', open);
    const std::string point = report.substr(open + 1, close - open - 1);
    const std::size_t first = point.find(',');
    const std::size_t second = point.find(',', first + 1);
    CHECK(first != std::string::npos && second != std::string::npos);
    if (first != std::string::npos && second != std::string::npos) {
      const double x = std::stod(point.substr(0, first));
      const double y = std::stod(point.substr(first + 1, second - first - 1));
      const double z = std::stod(point.substr(second + 1));
      CHECK(std::abs(x + 40.0) < 0.01 && std::abs(y) < 0.01 && std::abs(z - kArcPlane) < 0.01);
    }
  }
  CHECK(length > kArc + kHelix);
  CHECK(length < kArc + kHelix + 300.0);

  const std::string composite = add(*document, "Composite Curve", kComposite);
  if (composite.empty() || !computed(*document, "Composite Curve", composite)) {
    ++failures;
    return;
  }

  // Sketch2's 5 mm circle swept along the one curve feature.
  const std::string region = first_region(*document, "F6");
  CHECK(!region.empty());
  if (region.empty()) {
    return;
  }
  const std::string sweep = add(*document, "Sweep",
                                R"({"type": "sweep", "profiles": [{"sketch": "F6", "region": ")" + region +
                                    R"("}], "path": {"feature": ")" + composite +
                                    R"("}, "orientation": "perpendicular", "operation": "new_body"})");
  if (sweep.empty() || !computed(*document, "Sweep", sweep)) {
    ++failures;
    return;
  }
  const auto body = document->body_shape(sweep + ".b0");
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  int solids = 0;
  for (TopExp_Explorer it(body->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  const double volume = mitcad::geometry::volume(*body);
  const double expected = kPi * kRadius * kRadius * length;
  Bnd_Box box;
  BRepBndLib::Add(body->occt(), box);
  double xmin = 0.0;
  double ymin = 0.0;
  double zmin = 0.0;
  double xmax = 0.0;
  double ymax = 0.0;
  double zmax = 0.0;
  box.Get(xmin, ymin, zmin, xmax, ymax, zmax);
  std::printf("the spring: %d solid(s), %.6g mm3 (area times the chain's length %.6g mm3), z %.3f to %.3f\n",
              solids, volume, expected, zmin, zmax);
  CHECK(solids == 1);
  CHECK(std::abs(volume - expected) <= 0.01 * expected);
  CHECK(zmin < kArcPlane - kRadius + 0.1);
  CHECK(zmax > kHelixTop + kRadius - 0.1);
  CHECK(!contains(timeline_entry(*document, sweep), R"("status":"error")"));
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(spring_path_reported) {
  const fs::path design = argc > 1 ? fs::path(argv[1]) : fs::path();
  if (design.empty() || !fs::is_regular_file(design)) {
    std::fprintf(stderr, "usage: spring_path_reported <design>\n");
    return 2;
  }
  try {
    spring(design);
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "spring_path_reported: %s\n", error.what());
    return 1;
  }
  return failures == 0 ? 0 : 1;
}
