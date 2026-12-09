// SPDX-License-Identifier: MIT
// Split for Print Bed By Plane (mitcad#3779, GitHub mitcad/Mitcad#1182)
// through the model and the real kernel: a body that fits the bed cut at an
// oblique plane, joined by a connector at each point picked.
//
// A 100 x 60 x 40 mm block (F1, x 0 to 100, y 0 to 60, z 0 to 40) cut at
// the plane x + z = 70 (through (50, 30, 20), normal (1, 0, 1)), which
// halves its volume. Parts (one ctest each):
//   pins: points at (50, 15, 20), (52, 45, 22) (2.83 mm off the plane,
//     laid onto it at (50, 45, 20)) and (50, 59, 20) (1 mm from the
//     block's side, too near for a pin's hole): two pieces of 120000 mm³
//     less two half holes each, piece 1 behind the plane, two pins of 5 x
//     15 mm along the normal centred on their points; the third point is
//     left out with a warning that marks it where it was put. The first
//     point moved to (40, 15, 30): its pin follows.
//   dovetail: the first two points, flipped: piece 1 is in front of the
//     plane and grows two tenons, 6 mm deep, running square to the line of
//     the points through the block along the plane, into sockets the
//     clearance larger of piece 2; each piece one solid.

#include <cmath>
#include <cstdio>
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

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_plane_print_split.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;

bool contains(const std::string& text, const std::string& part) { return text.find(part) != std::string::npos; }

bool near(double a, double b, double tolerance) { return std::abs(a - b) <= tolerance; }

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

void ran(const char* what, const std::string& result) {
  if (!contains(result, R"("error":null)")) {
    std::fprintf(stderr, "%s: %s\n", what, result.c_str());
  }
  CHECK(contains(result, R"("error":null)"));
}

// The block, F1.b0.
rust::Box<mitcad::Document> block() {
  rust::Box<mitcad::Document> document = mitcad::new_document();
  ran("the block", run(*document, R"({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
      "corner": [0, 0], "length": 100, "width": 60, "height": 40, "operation": "new_body"}})"));
  return document;
}

// The split's definition: the oblique plane, the points (a JSON array) and
// the rest of the fields (`, "connector": …`).
std::string split(const std::string& points, const std::string& rest) {
  return R"({"type": "split_for_bed", "body": "F1.b0", "plane": {"origin": [50, 30, 20], "normal": [1, 0, 1]},
      "points": )" +
         points + rest + "}";
}

const std::string kPoints = R"([{"point": [50, 15, 20]}, {"point": [52, 45, 22]}, {"point": [50, 59, 20]}])";

struct Seen {
  bool exists = false;
  int solids = 0;
  double volume = 0.0;
  double min[3] = {0.0, 0.0, 0.0};
  double max[3] = {0.0, 0.0, 0.0};
  double centre(int axis) const { return (min[axis] + max[axis]) / 2.0; }
  double size(int axis) const { return max[axis] - min[axis]; }
};

Seen seen(mitcad::Document& document, const std::string& uid) {
  Seen result;
  const auto shape = document.body_shape(uid);
  if (!shape) {
    return result;
  }
  result.exists = true;
  for (TopExp_Explorer it(shape->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++result.solids;
  }
  result.volume = mitcad::geometry::volume(*shape);
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape->occt(), box, false, false);
  box.Get(result.min[0], result.min[1], result.min[2], result.max[0], result.max[1], result.max[2]);
  return result;
}

// A pin of 5 x 15 mm along the normal (1, 0, 1) centred at (x, y, z).
void pin_at(const Seen& pin, double x, double y, double z) {
  const double c = std::sqrt(0.5);
  CHECK(pin.exists && pin.solids == 1);
  CHECK(near(pin.volume, kPi * 2.5 * 2.5 * 15.0, 1e-3));
  CHECK(near(pin.centre(0), x, 1e-3) && near(pin.centre(1), y, 1e-3) && near(pin.centre(2), z, 1e-3));
  // Square to Y, as long along X as along Z: along the normal.
  CHECK(near(pin.size(1), 5.0, 1e-3));
  CHECK(near(pin.size(0), (15.0 + 5.0) * c, 1e-2) && near(pin.size(2), (15.0 + 5.0) * c, 1e-2));
}

void pins() {
  rust::Box<mitcad::Document> document = block();
  ran("the split", run(*document, R"({"cmd": "add_feature", "def": )" + split(kPoints, "") + "}"));
  CHECK(!seen(*document, "F1.b0").exists);
  // Half the block on each side, less a half hole 2.65 mm wide and 7.65 mm
  // deep for each of two pins.
  const double hole = kPi * 2.65 * 2.65 * 7.65;
  const Seen behind = seen(*document, "F2.b0");
  const Seen front = seen(*document, "F2.b1");
  std::printf("pins: pieces %.3f and %.3f mm³\n", behind.volume, front.volume);
  CHECK(behind.solids == 1 && front.solids == 1);
  CHECK(near(behind.volume, 120000.0 - 2.0 * hole, 0.5));
  CHECK(near(front.volume, 120000.0 - 2.0 * hole, 0.5));
  // Piece 1 behind the plane (x + z below 70), piece 2 in front.
  CHECK(near(behind.min[0], 0.0, 1e-3) && near(behind.max[0], 70.0, 1e-3));
  CHECK(near(front.min[0], 30.0, 1e-3) && near(front.max[0], 100.0, 1e-3));
  pin_at(seen(*document, "F2.b1000"), 50.0, 15.0, 20.0);
  pin_at(seen(*document, "F2.b1001"), 50.0, 45.0, 20.0);
  CHECK(!seen(*document, "F2.b1002").exists);
  // The third point: left out, said in words and marked where it was put.
  const std::string feature(document->query(R"({"query": "feature", "uid": "F2"})"));
  CHECK(contains(feature, "connector 3 has too little material around it on one side of the plane"));
  CHECK(contains(feature, R"("kind":"point")"));
  CHECK(contains(feature, "2 pieces cut at the plane, joined by 2 pins."));
  // The first point moved: its pin follows.
  const std::string moved = R"([{"point": [40, 15, 30]}, {"point": [52, 45, 22]}, {"point": [50, 59, 20]}])";
  ran("the edit", run(*document, R"({"cmd": "edit_feature", "uid": "F2", "def": )" + split(moved, "") + "}"));
  pin_at(seen(*document, "F2.b1000"), 40.0, 15.0, 30.0);
}

void dovetail() {
  rust::Box<mitcad::Document> document = block();
  const std::string two = R"([{"point": [50, 15, 20]}, {"point": [52, 45, 22]}])";
  ran("the split",
      run(*document, R"({"cmd": "add_feature", "def": )" + split(two, R"(, "connector": "dovetail", "flip": true)") +
                         "}"));
  const Seen first = seen(*document, "F2.b0");
  const Seen second = seen(*document, "F2.b1");
  std::printf("dovetail: pieces %.3f and %.3f mm³\n", first.volume, second.volume);
  CHECK(first.solids == 1 && second.solids == 1);
  // Flipped: piece 1 is the one in front of the plane's normal (x + z
  // above 70). Its tenons reach 6 mm past the plane along the flipped
  // normal, down to x + z = 70 - 6 * sqrt(2), so at the top face (z = 40)
  // its box starts 6 * sqrt(2) mm before the plane's x = 30. Piece 2 keeps
  // its box: the sockets are cut inside it.
  std::printf("dovetail: piece 1 x %.3f to %.3f, piece 2 x %.3f to %.3f\n", first.min[0], first.max[0],
              second.min[0], second.max[0]);
  CHECK(near(first.max[0], 100.0, 1e-3) && near(first.min[0], 30.0 - 6.0 * std::sqrt(2.0), 1e-3));
  CHECK(near(second.min[0], 0.0, 1e-3) && near(second.max[0], 70.0, 1e-3));
  // Each tenon a trapezoid 7.2 mm wide at the plane, flaring 15 degrees, 6
  // mm deep, its socket 0.15 mm larger on each side; both run square to
  // the line of the points (Y), through the block along the plane: 40 mm
  // along X, 40 * sqrt(2) mm long.
  const double run_length = 40.0 * std::sqrt(2.0);
  const double slope = std::tan(15.0 * kPi / 180.0);
  const double tenon = 2.0 * (3.6 * 6.0 + slope * 6.0 * 6.0 / 2.0) * run_length;
  const double half = 3.6 + 0.15 / std::cos(15.0 * kPi / 180.0);
  const double socket = 2.0 * (half * 6.15 + slope * 6.15 * 6.15 / 2.0) * run_length;
  CHECK(near(first.volume, 120000.0 + 2.0 * tenon, 1.0));
  CHECK(near(second.volume, 120000.0 - 2.0 * socket, 1.0));
  CHECK(!seen(*document, "F2.b1000").exists);
  const std::string feature(document->query(R"({"query": "feature", "uid": "F2"})"));
  CHECK(contains(feature, "2 pieces cut at the plane, joined by 2 dovetails."));
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(plane_print_split) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (part == "pins") {
    pins();
  } else if (part == "dovetail") {
    dovetail();
  } else {
    std::fprintf(stderr, "usage: plane_print_split pins|dovetail\n");
    return 2;
  }
  return failures == 0 ? 0 : 1;
}
