// SPDX-License-Identifier: MIT
// A Hole's preview whose kernel call does not return (mitcad#8156, cloud
// report #2820) through the model and the real kernel: a hole on the Z axis,
// at the edge of the 60 x 40 x 20 block, a quarter of it in the block. Held
// by the kernel's test hangs, deaf to every cancel, for 5 s, in each of its
// steps: the hole's tool, and the material the cut removes, which the panel
// asks for with the preview (worked out after the feature, where a cancel
// did not reach the kernel). A cancel ends the preview within a second and
// leaves none; the next preview, with another diameter, is of that diameter;
// the block and the timeline stay as they were, and OK then makes the hole.

#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <thread>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_hole_preview_cancel.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

bool near(double a, double b) { return std::abs(a - b) <= 1e-6 * std::abs(b); }

// The hole's add_feature: 10 mm deep, its drill point 118 degrees.
std::string hole(int diameter) {
  return R"({"cmd": "add_feature", "def": {"type": "hole", "placement": {"type": "at", "at": {"axis": "z"}},)"
         R"( "diameter": )" +
         std::to_string(diameter) +
         R"(, "tip_angle": "118 deg", "extent": {"type": "distance", "depth": 10}}})";
}

// As the panel previews it, asking what the cut removes.
std::string with_removed(std::string command) {
  command.insert(command.size() - 1, R"(, "removed_material": true)");
  return command;
}

// What it takes from the block: a quarter of the bore and its point.
double taken(int diameter) {
  const double r = diameter / 2.0;
  return (kPi * r * r * 10.0 + kPi * r * r * r / (3.0 * std::tan(59.0 * kPi / 180.0))) / 4.0;
}

std::string timeline(const mitcad::Document& document) {
  return std::string(document.query(R"({"query": "timeline"})"));
}

double block_volume(const mitcad::Document& document) {
  const auto body = document.body_shape("F2.b0");
  return body ? mitcad::geometry::volume(*body) : 0.0;
}

// The preview's report, or its error.
std::string preview(mitcad::Document& document, const std::string& command) {
  try {
    return std::string(document.preview(command));
  } catch (const rust::Error& error) {
    return std::string("refused: ") + error.what();
  }
}

double removed_amount(const std::string& report) {
  const std::string key = "\"amount\":";
  const std::size_t at = report.find(key);
  return at == std::string::npos ? -1.0 : std::strtod(report.c_str() + at + key.size(), nullptr);
}

void given_up(const char* step, void (*hang)(double), bool feature_known) {
  auto document = mitcad::new_demo_document();
  const std::string before = timeline(*document);
  const double block = block_volume(*document);
  if (feature_known) {
    // The feature evaluated once: the next preview takes its result, and
    // only the removed material is left to work out.
    CHECK(preview(*document, hole(6)).find("\"status\":\"ok\"") != std::string::npos);
  }
  hang(5.0);
  const rust::Box<mitcad::JobControl> control = mitcad::new_job_control();
  document->attach_job(*control);
  std::string report;
  std::thread worker([&] { report = preview(*document, with_removed(hole(6))); });
  std::this_thread::sleep_for(std::chrono::milliseconds(700));
  const auto requested = std::chrono::steady_clock::now();
  control->cancel();
  worker.join();
  const double after =
      std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - requested).count();
  std::printf("%s: given up %.0f ms after the cancel: %.200s\n", step, after, report.c_str());
  CHECK(report == "refused: the computation was canceled");
  // Not scaled for a slower machine: what is left of the hang must not fit.
  CHECK(after < 1000);
  CHECK(mitcad::abandoned_imports() >= 1);
  document->detach_job();
  hang(0.0);
  CHECK(timeline(*document) == before);
  CHECK(near(block_volume(*document), block));

  // The value typed meanwhile: its own preview, while the call given up may
  // still run.
  const std::string next = preview(*document, with_removed(hole(10)));
  CHECK(next.find("\"status\":\"ok\"") != std::string::npos);
  if (!near(removed_amount(next), taken(10))) {
    std::fprintf(stderr, "%s: expected %.6f removed: %.600s\n", step, taken(10), next.c_str());
    ++failures;
  }
  CHECK(timeline(*document) == before);

  try {
    document->command(hole(10));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "%s: the hole was refused: %s\n", step, error.what());
    ++failures;
  }
  CHECK(near(block_volume(*document), block - taken(10)));
}

} // namespace

MITCAD_BUNDLED_TEST(hole_preview_cancel) {
  given_up("the hole's tool", [](double seconds) { mitcad::set_test_kernel_hang(seconds); }, false);
  given_up("the removed material", [](double seconds) { mitcad::set_test_boolean_hang(seconds); }, true);
  // So that the process ends with no call running.
  const auto start = std::chrono::steady_clock::now();
  while (mitcad::abandoned_imports() > 0 && std::chrono::steady_clock::now() - start < std::chrono::seconds(30)) {
    std::this_thread::sleep_for(std::chrono::milliseconds(20));
  }
  CHECK(mitcad::abandoned_imports() == 0);
  return failures == 0 ? 0 : 1;
}
