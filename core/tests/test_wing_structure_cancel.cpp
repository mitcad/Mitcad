// SPDX-License-Identifier: MIT
// A cancel stops a large Wing Structure while it is computed (mitcad#7196),
// through the model and the real kernel.
//
// A wing of both halves with two panels of 600 mm in each has a structure
// with a rib every 200 mm: three even parts of every panel, 13 ribs, and a
// tube of four members. Ribs every 6 mm, 401 of them, are computed on
// another thread and cancelled once some of the time has gone: the command
// fails with the model's error within seconds, not after the hundreds of
// ribs left, and the design is as it was, its parameter, its bodies and
// what undo takes back. The next change is computed as if nothing had been.

#include <chrono>
#include <cstdio>
#include <string>
#include <thread>

#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"
#include "test_time_scale.hpp"

namespace {

using Clock = std::chrono::steady_clock;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_wing_structure_cancel.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const char* const kWing = R"({"cmd": "add_feature", "def": {"type": "wing", "plane": "xy", "root_chord": 300,
    "root_profile": {"type": "naca_four_digit", "camber_ratio": 0.02, "camber_position_ratio": 0.4,
                     "thickness_ratio": 0.12},
    "sections": [{"id": "p1", "span": 600, "chord": 240}, {"id": "p2", "span": 600, "chord": 180}],
    "symmetry": "both", "operation": "new_body"}})";

const char* const kStructure = R"({"cmd": "add_feature", "def": {"type": "wing_structure", "source": "F1",
    "ribs": [{"id": "r1", "distribution": {"type": "max_spacing", "spacing": "RibSpacing = 200 mm"},
              "thickness": 2}],
    "spars": [{"id": "s1", "section": {"type": "tube", "diameter": 10, "wall": 1},
               "start": {"panel": "p1", "at_ratio": 0, "chord_ratio": 0.3},
               "end": {"panel": "p2", "at_ratio": 1, "chord_ratio": 0.3},
               "path": {"type": "per_panel"}, "clearance": 0.1, "cutout": {"type": "hole"}}]}})";

const char* const kManyRibs = R"({"cmd": "set_parameter", "name": "RibSpacing", "value": 6})";

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

// Runs a command that must go through without a feature's error.
void run(mitcad::Document& document, const std::string& json) {
  try {
    const std::string result(document.command(json));
    if (contains(result, R"("error":")")) {
      std::fprintf(stderr, "%s\n  %s\n", json.c_str(), result.c_str());
      ++failures;
    }
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command failed: %s\n  %s\n", json.c_str(), error.what());
    ++failures;
  }
}

// The design as its queries tell it: the parameters, the structure's ribs
// and spars and every body's volume.
std::string state(const mitcad::Document& document) {
  std::string all;
  for (const char* query : {R"({"query": "parameters"})", R"({"query": "wing_structure_info", "uid": "F2"})",
                            R"({"query": "properties"})"}) {
    all += std::string(document.query(query)) + "\n";
  }
  return all;
}

double seconds_since(Clock::time_point start) {
  return std::chrono::duration<double>(Clock::now() - start).count();
}

} // namespace

MITCAD_BUNDLED_TEST(wing_structure_cancel) {
  auto document = mitcad::new_document();
  run(*document, kWing);
  run(*document, kStructure);
  const std::string before = state(*document);
  CHECK(contains(before, R"("ribs":13)"));

  const rust::Box<mitcad::JobControl> control = mitcad::new_job_control();
  document->attach_job(*control);
  std::string error;
  std::thread worker([&] {
    try {
      document->command(kManyRibs);
    } catch (const rust::Error& e) {
      error = e.what();
    }
  });
  const Clock::time_point start = Clock::now();
  while (std::string(control->progress().feature) != "Wing Structure1" && seconds_since(start) < 60.0) {
    std::this_thread::sleep_for(std::chrono::milliseconds(1));
  }
  std::this_thread::sleep_for(std::chrono::milliseconds(100));
  const Clock::time_point requested = Clock::now();
  control->cancel();
  worker.join();
  const double after = seconds_since(requested);
  std::printf("the wing structure stopped %.0f ms after the cancel\n", after * 1000.0);
  CHECK(error == "the computation was canceled");
  CHECK(mitcad::test_time::within(after, 2.0, "stopping the wing structure after the cancel"));
  document->detach_job();
  CHECK(state(*document) == before);

  // The next change is computed, and one undo takes back that change alone:
  // the cancelled one left no step.
  run(*document, R"({"cmd": "set_parameter", "name": "RibSpacing", "value": 150})");
  CHECK(contains(state(*document), R"("ribs":17)"));
  run(*document, R"({"cmd": "undo"})");
  CHECK(state(*document) == before);
  return failures == 0 ? 0 : 1;
}
