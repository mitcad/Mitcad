// SPDX-License-Identifier: MIT
// A Combine cut's clearance (mitcad#2928, GitHub mitcad/Mitcad#761)
// through the model and the real kernel.
//
// A 30 x 30 x 20 mm block (F1, z 0 to 20) and a 10 mm pin (F2, a cylinder
// 30 mm high centred on the xy plane, z -15 to 15) standing up through its
// bottom. Parts (one ctest each):
//   pin: a cut with Keep Tools and a 0.15 mm clearance leaves a cavity of
//     10.30 mm diameter whose end is 0.15 mm above the pin's top, the
//     cavity's faces named after the pin's, the pin itself still 10 mm;
//     the clearance edited to 0.3 mm recomputes to 10.6 mm, and the
//     design saved and opened again recomputes to the same;
//   zero: a clearance of 0 and none at all cut the 10 mm hole as before;
//   two_tools: two 6 mm pins at x -7 and 7 cut with a 0.15 mm clearance
//     leave a 6.3 mm cavity around each, where each pin is.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <Bnd_Box.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopoDS.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Pnt.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_combine_clearance.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.14159265358979323846;
// How near a radius, a height or a centre is to the one asked for (mm).
constexpr double kNear = 1.0e-6;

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

void ran(const char* what, const std::string& result) {
  if (!contains(result, R"("error":null)")) {
    std::fprintf(stderr, "%s: %s\n", what, result.c_str());
  }
  CHECK(contains(result, R"("error":null)"));
}

// The block (F1) and a cylinder for each centre (F2, F3, …) `diameter`
// wide and 30 mm high, centred on the xy plane.
rust::Box<mitcad::Document> block_and_pins(const std::vector<double>& centres_x, double diameter) {
  rust::Box<mitcad::Document> document = mitcad::new_document();
  ran("the block", run(*document, R"({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
      "corner": [-15, -15], "length": 30, "width": 30, "height": 20, "operation": "new_body"}})"));
  for (double x : centres_x) {
    ran("a pin", run(*document, R"({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [)" +
                                    std::to_string(x) + R"(, 0], "diameter": )" + std::to_string(diameter) +
                                    R"(, "height": 30, "symmetric": true, "operation": "new_body"}})"));
  }
  return document;
}

// A cut of the block by the tools, kept, with `clearance` (a JSON value)
// or none when empty.
std::string cut(const std::string& tools, const std::string& clearance) {
  std::string def = R"({"type": "combine", "target": "F1.b0", "tools": )" + tools +
                    R"(, "operation": "cut", "keep_tools": true)";
  if (!clearance.empty()) {
    def += R"(, "clearance": )" + clearance;
  }
  return def + "}";
}

struct Cylinder {
  double radius;
  double x;
  double y;
  std::vector<std::string> names;
};

// The body's cylindrical faces.
std::vector<Cylinder> cylinders(const mitcad::geometry::Shape& body) {
  std::vector<Cylinder> found;
  for (int f = 0; f < body.face_count(); ++f) {
    const BRepAdaptor_Surface surface(TopoDS::Face(body.face(f)));
    if (surface.GetType() != GeomAbs_Cylinder) {
      continue;
    }
    const gp_Cylinder cylinder = surface.Cylinder();
    const gp_Pnt at = cylinder.Location();
    found.push_back({cylinder.Radius(), at.X(), at.Y(), body.face_names(f)});
  }
  return found;
}

bool named(const std::vector<std::string>& names, const std::string& name) {
  for (const std::string& own : names) {
    if (own == name || own.rfind(name + "#", 0) == 0) {
      return true;
    }
  }
  return false;
}

// The highest z of the body's faces named `name`, or NaN without one.
double top_of(const mitcad::geometry::Shape& body, const std::string& name) {
  double top = std::nan("");
  for (int f = 0; f < body.face_count(); ++f) {
    if (!named(body.face_names(f), name)) {
      continue;
    }
    Bnd_Box box;
    BRepBndLib::AddOptimal(body.face(f), box, false, false);
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    top = std::isnan(top) ? z1 : std::max(top, z1);
  }
  return top;
}

// The block holds one cavity of the pin's radius plus `clearance` whose end
// lies `clearance` above the pin's top (15), its faces named after the pin's;
// the pin (kept) is as it was.
void cavity(const char* part, mitcad::Document& document, double clearance) {
  const auto block = document.body_shape("F1.b0");
  const auto pin = document.body_shape("F2.b0");
  CHECK(block != nullptr);
  CHECK(pin != nullptr);
  if (!block || !pin) {
    return;
  }
  CHECK(BRepCheck_Analyzer(block->occt()).IsValid());
  const double radius = 5.0 + clearance;
  const double depth = 15.0 + clearance;
  const std::vector<Cylinder> holes = cylinders(*block);
  CHECK(!holes.empty());
  for (const Cylinder& hole : holes) {
    std::printf("%s: cavity radius %.6f mm at (%.6f, %.6f)\n", part, hole.radius, hole.x, hole.y);
    CHECK(std::abs(hole.radius - radius) <= kNear);
    CHECK(std::abs(hole.x) <= kNear && std::abs(hole.y) <= kNear);
    CHECK(named(hole.names, "F2:side0"));
  }
  const double end = top_of(*block, "F2:top");
  std::printf("%s: cavity end at z %.6f mm\n", part, end);
  CHECK(std::abs(end - depth) <= kNear);
  const double volume = mitcad::geometry::volume(*block);
  const double expected = 30.0 * 30.0 * 20.0 - kPi * radius * radius * depth;
  std::printf("%s: block %.6f mm3, expected %.6f mm3\n", part, volume, expected);
  CHECK(std::abs(volume - expected) <= 1.0e-5 * expected);
  // Keep Tools: the 10 mm pin as it was.
  for (const Cylinder& side : cylinders(*pin)) {
    CHECK(std::abs(side.radius - 5.0) <= kNear);
  }
  CHECK(std::abs(mitcad::geometry::volume(*pin) - kPi * 25.0 * 30.0) <= 1.0e-5 * kPi * 25.0 * 30.0);
}

void pin() {
  rust::Box<mitcad::Document> document = block_and_pins({0.0}, 10.0);
  ran("the cut", run(*document, R"({"cmd": "add_feature", "def": )" + cut(R"(["F2.b0"])", "0.15") + "}"));
  cavity("0.15 mm", *document, 0.15);

  // An edited clearance recomputes.
  ran("the edit", run(*document, R"({"cmd": "edit_feature", "uid": "F3", "def": )" +
                                     cut(R"(["F2.b0"])", "0.3") + "}"));
  cavity("edited to 0.3 mm", *document, 0.3);

  // Saved and opened again.
  const std::string saved(document->to_json());
  CHECK(contains(saved, R"("clearance")"));
  try {
    rust::Box<mitcad::Document> opened = mitcad::load_document(saved);
    ran("the recompute", run(*opened, R"({"cmd": "recompute", "all": true})"));
    cavity("opened again", *opened, 0.3);
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "the saved design does not open: %s\n", error.what());
    ++failures;
  }
}

void zero() {
  for (const char* clearance : {"", "0"}) {
    rust::Box<mitcad::Document> document = block_and_pins({0.0}, 10.0);
    ran("the cut", run(*document, R"({"cmd": "add_feature", "def": )" + cut(R"(["F2.b0"])", clearance) + "}"));
    cavity(*clearance ? "zero" : "none", *document, 0.0);
  }
}

void two_tools() {
  rust::Box<mitcad::Document> document = block_and_pins({-7.0, 7.0}, 6.0);
  ran("the cut", run(*document, R"({"cmd": "add_feature", "def": )" + cut(R"(["F2.b0", "F3.b0"])", "0.15") + "}"));
  const auto block = document->body_shape("F1.b0");
  CHECK(block != nullptr);
  if (!block) {
    return;
  }
  CHECK(BRepCheck_Analyzer(block->occt()).IsValid());
  int left = 0;
  int right = 0;
  for (const Cylinder& hole : cylinders(*block)) {
    std::printf("two_tools: cavity radius %.6f mm at (%.6f, %.6f)\n", hole.radius, hole.x, hole.y);
    CHECK(std::abs(hole.radius - 3.15) <= kNear);
    CHECK(std::abs(hole.y) <= kNear);
    if (std::abs(hole.x + 7.0) <= kNear) {
      ++left;
      CHECK(named(hole.names, "F2:side0"));
    } else if (std::abs(hole.x - 7.0) <= kNear) {
      ++right;
      CHECK(named(hole.names, "F3:side0"));
    } else {
      CHECK(false);
    }
  }
  CHECK(left >= 1);
  CHECK(right >= 1);
  for (const char* tool : {"F2.b0", "F3.b0"}) {
    const auto pin = document->body_shape(tool);
    CHECK(pin != nullptr);
    if (pin) {
      for (const Cylinder& side : cylinders(*pin)) {
        CHECK(std::abs(side.radius - 3.0) <= kNear);
      }
    }
  }
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(combine_clearance) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (part == "pin") {
    pin();
  } else if (part == "zero") {
    zero();
  } else if (part == "two_tools") {
    two_tools();
  } else {
    std::fprintf(stderr, "usage: combine_clearance pin|zero|two_tools\n");
    return 2;
  }
  return failures == 0 ? 0 : 1;
}
