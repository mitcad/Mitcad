// SPDX-License-Identifier: MIT
// Deleting a joint keeps the body of the part it placed (mitcad#4329,
// GitHub mitcad/Mitcad#1490), on the reporter's design (never committed;
// found by tests/joint-delete-keeps-body-reported-test.cmake), through the
// model and the real kernel. In the design, Joint1 (F47) places the dovetail
// component's occurrence on the bracket; its body is dovetail (F38.b0). Its
// stored placement is the component's origin, where a later cut of another
// component (ex_cut_dovetail, F51, a dovetail slot with clearance, automatic
// targets) holds the whole dovetail in its tool. Deleting Joint1 lets the
// dovetail go back there: the cut used to leave nothing of it, reported ok,
// and the body was gone. Here:
//   - the design as it is: the dovetail's body, Joint1, the cut ok without
//     a warning;
//   - Joint1 deleted (as the Browser's and the timeline's Delete send it):
//     the dovetail's body is still there with its volume, the cut still
//     cuts its own plate and warns that it leaves a whole body of another
//     component as it is, and no feature fails;
//   - the loft along a center line that Joint1 stands on (F20), whose end
//     section is wider than the bend there, is built, with a warning that
//     says so (mitcad#7054);
//   - undo: Joint1 back, the cut without the warning, the body there;
//   - redo: as deleted.

#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <string>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

namespace fs = std::filesystem;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_joint_delete_keeps_body_reported.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const char* const kJoint = "F47";
const char* const kBody = "F38.b0";
const char* const kCut = "F51";
const char* const kLoft = "F20";
// The cut's warning (core/model/src/features/extrude_scope.rs, KEPT_WHOLE).
const char* const kKeptWhole = "The cut would take away a whole body of another component, so that body is left as it is.";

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

// The loft Joint1 stands on: built, its fold told; and, where a check failed,
// what the timeline says of the loft, the joint and the cut.
void loft_and_failures(const mitcad::Document& document, int failures_before) {
  const std::string loft = timeline_entry(document, kLoft);
  CHECK(contains(loft, R"("status":"warning")"));
  CHECK(contains(loft, "the loft passes through itself: a section reaches "));
  if (failures != failures_before) {
    for (const char* const uid : {kLoft, kJoint, kCut}) {
      std::fprintf(stderr, "%s: %s\n", uid, timeline_entry(document, uid).c_str());
    }
  }
}

double body_volume(const mitcad::Document& document) {
  const auto body = document.body_shape(kBody);
  return body ? mitcad::geometry::volume(*body) : 0.0;
}

// Joint1 in place: the cut cuts its plate only, without a word.
void as_joined(const mitcad::Document& document, double volume) {
  const int before = failures;
  CHECK(!timeline_entry(document, kJoint).empty());
  CHECK(std::abs(body_volume(document) - volume) <= 1.0e-6 * volume);
  const std::string cut = timeline_entry(document, kCut);
  CHECK(contains(cut, R"("status":"ok")"));
  CHECK(!contains(cut, kKeptWhole));
  loft_and_failures(document, before);
}

// Joint1 deleted: the body kept, the cut's warning, nothing failed.
void as_deleted(const mitcad::Document& document, double volume) {
  const int before = failures;
  CHECK(timeline_entry(document, kJoint).empty());
  CHECK(document.body_shape(kBody) != nullptr);
  CHECK(std::abs(body_volume(document) - volume) <= 1.0e-6 * volume);
  const std::string cut = timeline_entry(document, kCut);
  CHECK(contains(cut, R"("status":"warning")"));
  CHECK(contains(cut, kKeptWhole));
  CHECK(!contains(std::string(document.query(R"({"query": "timeline"})")), R"("status":"error")"));
  loft_and_failures(document, before);
}

void delete_joint(const fs::path& design) {
  rust::Box<mitcad::Document> document = mitcad::load_document(read_text(design));
  document->command(R"({"cmd": "recompute"})");
  const double volume = body_volume(*document);
  CHECK(volume > 10000.0);
  as_joined(*document, volume);

  document->command(std::string(R"({"cmd": "delete_feature", "uid": ")") + kJoint + R"(", "dependents": true})");
  as_deleted(*document, volume);

  document->command(R"({"cmd": "undo"})");
  as_joined(*document, volume);

  document->command(R"({"cmd": "redo"})");
  as_deleted(*document, volume);
  std::printf("joint delete keeps body: dovetail %.6g mm3 kept\n", body_volume(*document));
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(joint_delete_keeps_body_reported) {
  const fs::path design = argc > 1 ? fs::path(argv[1]) : fs::path();
  if (design.empty() || !fs::is_regular_file(design)) {
    std::fprintf(stderr, "usage: joint_delete_keeps_body_reported <design>\n");
    return 2;
  }
  try {
    delete_joint(design);
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "joint_delete_keeps_body_reported: %s\n", error.what());
    return 1;
  }
  return failures == 0 ? 0 : 1;
}
