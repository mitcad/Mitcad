// SPDX-License-Identifier: MIT
// A Build profile shortened under a sketch that uses it (mitcad#4410, MitCad
// Cloud feedback report 1698), on the reporter's design (never committed;
// found by tests/shorter-profile-reported-test.cmake), through the model and
// the real kernel. In the design Sketch1 (F27) lies on a side face of a
// square tube profile (DerivedComponent4, F25, its length the parameter d5),
// with the face's two end edges projected and a tube's ring (two concentric
// circles) across the face's long edges near its far end; Extrude1 (F28)
// takes the ring's pieces both ways (700 and 750 mm) as a new body. Sketch2
// (F29) of another component projects an edge of Extrude1, and Extrude2
// (F30) extrudes its regions. The design was saved with the profile 195 mm
// long, where the far end has moved past the ring: the pieces the long
// edges cut used to be found in the face's leftover too, and Extrude1 made
// a flat bar 195 mm wide beside the tube. Here:
//   - the design as saved (195 mm): Extrude1's body is the tube alone, the
//     ring's area times 1450 mm, Extrude2 computes, and no feature fails:
//     Joint4, whose edge on Extrude1's end the names leave between two
//     arcs of the tube's outer circle, takes that circle (mitcad#4490)
//     without a warning (mitcad#4547): both arcs give it the circle it
//     meant, so there is nothing to tell and nothing for Auto Fix to do;
//   - the profile 250 mm long again: the same tube, Extrude1 without a
//     warning;
//   - 195 mm again: as saved.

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
    std::fprintf(stderr, "test_shorter_profile_reported.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const char* const kExtrude1 = "F28";
const char* const kExtrude2 = "F30";
const char* const kJoint4 = "F32";
const char* const kLength = "d5";

// The ring of Sketch1: outer diameter 2.5 in, inner 57.5 mm; Extrude1 takes
// it 700 mm one way and 750 mm the other.
const double kOuterRadius = 2.5 * 25.4 / 2.0;
const double kInnerRadius = 57.5 / 2.0;
const double kExtent = 700.0 + 750.0;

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

// The volume of Extrude1's bodies together.
double extrude1_volume(const mitcad::Document& document) {
  double volume = 0.0;
  for (int i = 0; i < 8; ++i) {
    const auto body = document.body_shape(std::string(kExtrude1) + ".b" + std::to_string(i));
    if (body) {
      volume += mitcad::geometry::volume(*body);
    }
  }
  return volume;
}

void set_length(mitcad::Document& document, double length) {
  document.command(std::string(R"({"cmd": "set_parameter", "name": ")") + kLength + R"(", "value": )" +
                   std::to_string(length) + "}");
}

// Extrude1 makes the tube alone and nothing fails.
void tube_alone(const mitcad::Document& document, const char* state) {
  const double pi = std::acos(-1.0);
  const double tube = pi * (kOuterRadius * kOuterRadius - kInnerRadius * kInnerRadius) * kExtent;
  const double volume = extrude1_volume(document);
  std::printf("%s: Extrude1 %.6g mm3, the tube %.6g mm3\n", state, volume, tube);
  CHECK(std::abs(volume - tube) <= 0.01 * tube);
  CHECK(!timeline_entry(document, kExtrude1).empty());
  CHECK(!contains(timeline_entry(document, kExtrude1), R"("status":"error")"));
  const std::string extrude2 = timeline_entry(document, kExtrude2);
  CHECK(!extrude2.empty());
  CHECK(!contains(extrude2, R"("status":"error")"));
  if (contains(extrude2, R"("status":"error")")) {
    // What Extrude2 says, and the regions Sketch2 has now.
    std::printf("%s: Extrude2 %s\n", state, extrude2.substr(0, 3000).c_str());
    const std::string profiles(document.query(R"({"query": "profiles", "sketch": "F29"})"));
    std::printf("%s: Sketch2's profiles %s\n", state, profiles.substr(0, 6000).c_str());
  }
  // No feature fails, Joint4 neither (mitcad#4490). Its edge is the outer
  // arc of a ring piece beyond a long edge of the face (named after
  // Extrude1's end face and the circle's segment between two crossings with
  // that edge). With the face shorter, the circle meets the end's
  // projection instead, and Extrude1's end has two arcs of that circle,
  // which the names cannot tell apart; both are arcs of one circle, and a
  // joint reads only a circular edge's centre and axis, so the joint takes
  // the circle, without a question. Before mitcad#4410 the edge was found
  // on the flat bar's end instead.
  int failing = 0;
  for (const char* uid : {"F12", "F13", "F18", "F23", "F25", "F26", "F27", "F28", "F29", "F30", "F31",
                          "F32", "F33", "F34", "F37", "F38", "F39", "F40"}) {
    const std::string entry = timeline_entry(document, uid);
    if (!contains(entry, R"("status":"error")")) {
      continue;
    }
    ++failing;
    std::printf("%s: %s %s\n", state, uid, entry.substr(0, 3000).c_str());
  }
  CHECK(failing == 0);
  const std::string joint4 = timeline_entry(document, kJoint4);
  CHECK(!joint4.empty());
  CHECK(!contains(joint4, "ambiguous"));
  const std::string timeline(document.query(R"({"query": "timeline"})"));
  std::size_t errors = 0;
  for (std::size_t at = timeline.find(R"("status":"error")"); at != std::string::npos;
       at = timeline.find(R"("status":"error")", at + 1)) {
    ++errors;
  }
  CHECK(errors == 0);
}

// Joint4 at the shorter length: it computes on an arc of the circle the end
// cuts now, without a warning (mitcad#4547): the arcs its name ties are
// arcs of the one circle it meant, which is all a joint origin reads.
void joint4_on_the_circle(const mitcad::Document& document, const char* state) {
  const std::string joint4 = timeline_entry(document, kJoint4);
  std::printf("%s: Joint4 %s\n", state, joint4.substr(0, 1500).c_str());
  CHECK(!contains(joint4, R"("status":"error")"));
  CHECK(!contains(joint4, " found again "));
  CHECK(!contains(joint4, " found as "));
  CHECK(contains(joint4, R"("status":"ok")"));
}

void shorten(const fs::path& design) {
  rust::Box<mitcad::Document> document = mitcad::load_document(read_text(design));
  document->command(R"({"cmd": "recompute"})");
  tube_alone(*document, "195 mm as saved");
  joint4_on_the_circle(*document, "195 mm as saved");

  set_length(*document, 250.0);
  tube_alone(*document, "250 mm");
  CHECK(contains(timeline_entry(*document, kExtrude1), R"("status":"ok")"));

  set_length(*document, 195.0);
  tube_alone(*document, "195 mm again");
  joint4_on_the_circle(*document, "195 mm again");
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(shorter_profile_reported) {
  const fs::path design = argc > 1 ? fs::path(argv[1]) : fs::path();
  if (design.empty() || !fs::is_regular_file(design)) {
    std::fprintf(stderr, "usage: shorter_profile_reported <design>\n");
    return 2;
  }
  try {
    shorten(design);
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "shorter_profile_reported: %s\n", error.what());
    return 1;
  }
  return failures == 0 ? 0 : 1;
}
