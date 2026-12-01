// SPDX-License-Identifier: MIT
// Chamfer and Fillet on the rim of a wall made from a spline and its
// sketch offset (mitcad#2736), through the model and the real kernel.
//
// The wall: an XY sketch with one closed cubic control-point spline c1
// (separate first and last points at one place), offset 2 mm by Sketch
// Offset (its result c17, a C1 cubic B-spline with two corners where the
// offset's folds were cut away, triple knots), the ring region r{c17}
// extruded 20 mm as a new body. Its side face along c17 is creased at the
// two corners and its top rim, E{F2:end(r{c17})|F2:side(c17)}, turns there.
// The kernel's walk stopped at the crease, so every chamfer and fillet of
// that rim failed at any size, while the rim along c1 bevelled.
//
// Parts (one ctest each):
//   chamfer_05, chamfer_01: an Equal Distance Chamfer of 0.5 and 0.1 mm on
//     the offset rim (Tangent Chain on);
//   chamfer_off: 0.5 mm with Tangent Chain off;
//   fillet: a constant 0.5 mm Fillet on the offset rim;
//   source: a 0.5 mm Chamfer on the rim along c1, which built before.
// Each builds without an error one valid solid less than the wall; every
// face along the rim's side ends at 20 - size all round (the whole rim
// bevelled or rounded at the size), every face the dressup made lies
// between 20 - size and the top and the lowest reaches 20 - size; the
// other side keeps its full height.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <utility>

#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <Bnd_Box.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_offset_rim_dressup.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kHeight = 20.0;
// How near a face's top or bottom is to the height asked for (mm).
constexpr double kNear = 1.0e-3;

const char* const kOffsetRim = "E{F2:end(r{c17})|F2:side(c17)}";
const char* const kSourceRim = "E{F2:end(r{c17})|F2:side(c1)}";

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

// Runs a command; returns its JSON result (empty when it threw).
std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command failed: %s\n  %s\n", json.c_str(), error.what());
    ++failures;
    return {};
  }
}

// The wall: Sketch1 (F1) with the spline c1 and its 2 mm offset c17, the
// ring between them extruded 20 mm (F2).
rust::Box<mitcad::Document> wall() {
  rust::Box<mitcad::Document> document = mitcad::new_document();
  run(*document, R"({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
      {"at": [12, 9], "id": "p2", "type": "point"}, {"at": [12, 14], "id": "p3", "type": "point"},
      {"at": [2, 15], "id": "p4", "type": "point"}, {"at": [-3, 11], "id": "p5", "type": "point"},
      {"at": [-7, 6], "id": "p6", "type": "point"}, {"at": [-4, 4], "id": "p7", "type": "point"},
      {"at": [-8, 2], "id": "p8", "type": "point"}, {"at": [-4, 0], "id": "p9", "type": "point"},
      {"at": [-11, -4], "id": "p10", "type": "point"}, {"at": [-3, -5], "id": "p11", "type": "point"},
      {"at": [8, -1], "id": "p12", "type": "point"}, {"at": [12, -4], "id": "p13", "type": "point"},
      {"at": [14, 2], "id": "p14", "type": "point"}, {"at": [20, 1], "id": "p15", "type": "point"},
      {"at": [12, 9], "id": "p16", "type": "point"},
      {"control": ["p2", "p3", "p4", "p5", "p6", "p7", "p8", "p9", "p10", "p11", "p12", "p13", "p14", "p15", "p16"],
       "degree": 3, "id": "c1", "type": "spline"}]}})");
  run(*document, R"({"cmd": "sketch.offset", "sketch": "F1", "curves": ["c1"], "distance": 2})");
  const std::string extruded = run(*document, R"({"cmd": "add_feature", "def": {"type": "extrude",
      "profiles": [{"sketch": "F1", "region": "r{c17}"}], "extent": {"type": "distance", "distance": 20},
      "operation": "new_body"}})");
  if (!contains(extruded, R"("error":null)")) {
    std::fprintf(stderr, "the wall: %s\n", extruded.c_str());
  }
  CHECK(contains(extruded, R"("error":null)"));
  return document;
}

// Whether one of the face's names is `name` or a piece of it (`name#k`).
bool named(const mitcad::geometry::Shape& body, int face, const std::string& name) {
  for (const std::string& own : body.face_names(face)) {
    if (own == name || own.rfind(name + "#", 0) == 0) {
      return true;
    }
  }
  return false;
}

// Whether one of the face's names starts with `prefix`.
bool named_from(const mitcad::geometry::Shape& body, int face, const std::string& prefix) {
  for (const std::string& own : body.face_names(face)) {
    if (own.rfind(prefix, 0) == 0) {
      return true;
    }
  }
  return false;
}

// The face's tight bounds along z: {lowest, highest}.
std::pair<double, double> z_range(const mitcad::geometry::Shape& body, int face) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(body.face(face), box, false, false);
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return {z0, z1};
}

// The dressup `def` (an add_feature definition, F3) of edge `edge` on the
// wall, `side` the face along the dressed rim and `other` the wall's other
// side, `made` the prefix of the faces the dressup makes ("F3:chamfer("),
// `size` its distance or radius.
void dressed(const char* part, const std::string& def, const std::string& edge, const std::string& side,
             const std::string& other, const std::string& made, double size) {
  rust::Box<mitcad::Document> document = wall();
  const auto before = document->body_shape("F2.b0");
  CHECK(before != nullptr);
  const double wall_volume = before ? mitcad::geometry::volume(*before) : 0.0;
  const std::string added = run(*document, R"({"cmd": "add_feature", "def": )" + def + "}");
  if (!contains(added, R"("error":null)")) {
    std::fprintf(stderr, "%s: %s\n", part, added.c_str());
  }
  CHECK(contains(added, R"("error":null)"));
  const auto body = document->body_shape("F2.b0");
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  int solids = 0;
  for (TopExp_Explorer it(body->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const double volume = mitcad::geometry::volume(*body);
  std::printf("%s: wall %.6f mm3, dressed %.6f mm3\n", part, wall_volume, volume);
  CHECK(volume > 0.9 * wall_volume && volume < wall_volume);

  const double low = kHeight - size;
  int sides = 0;
  int others = 0;
  int made_faces = 0;
  // The made faces are named after the edge picked (each piece's
  // `<made><edge>)#k`), not after edges of a body split on the way.
  int after_edge = 0;
  double lowest_made = kHeight;
  for (int f = 0; f < body->face_count(); ++f) {
    const auto [z0, z1] = z_range(*body, f);
    if (named(*body, f, side)) {
      ++sides;
      // The side ends at 20 - size all round: no stretch of the rim left.
      if (std::abs(z1 - low) > kNear) {
        std::fprintf(stderr, "%s: a face of %s ends at z %.6f, not %.6f\n", part, side.c_str(), z1, low);
      }
      CHECK(std::abs(z1 - low) <= kNear);
    }
    if (named(*body, f, other)) {
      ++others;
      CHECK(std::abs(z1 - kHeight) <= kNear);
    }
    if (named_from(*body, f, made)) {
      ++made_faces;
      after_edge += named_from(*body, f, made + edge + ")") ? 1 : 0;
      lowest_made = std::min(lowest_made, z0);
      if (z0 < low - kNear || z1 > kHeight + kNear) {
        std::fprintf(stderr, "%s: a made face spans z %.6f to %.6f, not within %.6f to %.6f\n", part, z0, z1, low,
                     kHeight);
      }
      CHECK(z0 >= low - kNear && z1 <= kHeight + kNear);
    }
  }
  CHECK(sides >= 1);
  CHECK(others >= 1);
  CHECK(made_faces >= 1);
  if (after_edge == 0) {
    for (int f = 0; f < body->face_count(); ++f) {
      for (const std::string& own : body->face_names(f)) {
        std::fprintf(stderr, "%s: face %d: %s\n", part, f, own.c_str());
      }
    }
  }
  CHECK(after_edge >= 1);
  CHECK(std::abs(lowest_made - low) <= kNear);
}

std::string chamfer(const char* edge, double distance, bool tangent_chain) {
  return R"({"type": "chamfer", "body": "F2.b0", "sets": [{"edges": [")" + std::string(edge) +
         R"("], "size": {"type": "equal_distance", "distance": )" + std::to_string(distance) +
         R"(}, "tangent_chain": )" + (tangent_chain ? "true" : "false") + "}]}";
}

std::string fillet(const char* edge, double radius) {
  return R"({"type": "fillet", "body": "F2.b0", "edges": [")" + std::string(edge) + R"("], "radius": )" +
         std::to_string(radius) + "}";
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(offset_rim_dressup) {
  const std::string part = argc > 1 ? argv[1] : "";
  const std::string offset_side = "F2:side(c17)";
  const std::string source_side = "F2:side(c1)";
  if (part == "chamfer_05") {
    dressed("chamfer_05", chamfer(kOffsetRim, 0.5, true), kOffsetRim, offset_side, source_side, "F3:chamfer(", 0.5);
  } else if (part == "chamfer_01") {
    dressed("chamfer_01", chamfer(kOffsetRim, 0.1, true), kOffsetRim, offset_side, source_side, "F3:chamfer(", 0.1);
  } else if (part == "chamfer_off") {
    dressed("chamfer_off", chamfer(kOffsetRim, 0.5, false), kOffsetRim, offset_side, source_side, "F3:chamfer(",
            0.5);
  } else if (part == "fillet") {
    dressed("fillet", fillet(kOffsetRim, 0.5), kOffsetRim, offset_side, source_side, "F3:fillet(", 0.5);
  } else if (part == "source") {
    dressed("source", chamfer(kSourceRim, 0.5, true), kSourceRim, source_side, offset_side, "F3:chamfer(", 0.5);
  } else {
    std::fprintf(stderr, "usage: offset_rim_dressup chamfer_05|chamfer_01|chamfer_off|fillet|source\n");
    return 2;
  }
  return failures == 0 ? 0 : 1;
}
