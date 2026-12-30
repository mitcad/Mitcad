// SPDX-License-Identifier: MIT
// New Bodies of Extrude and Revolve (mitcad#7513) through the model and the
// real kernel: Sketch1 on XY has a rectangle from (10, 0) to (30, 10) that a
// line at x = 20 parts into two areas of 10 x 10. Each area is a body of its
// own (F2.b0 the left one, F2.b1 the right one): one valid solid, the two
// sharing no face and no edge.
//
// Parts (one ctest each):
//   extrude: 4 mm straight (400 each); 4 mm with a taper of -0.1 rad, by
//     which each narrows alone, on the shared border too (a frustum); up to
//     the plane z = 10 + 0.75 x (2125 and 2875);
//   revolve: about the Y axis, a full turn (3000 pi and 5000 pi) and 90
//     degrees (a quarter of those).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <regex>
#include <string>

#include <BRepCheck_Analyzer.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>

#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "bundled_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_area_operations.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

std::string run(mitcad::Document& document, const std::string& json) {
  try {
    return std::string(document.command(json));
  } catch (const rust::Error& error) {
    std::fprintf(stderr, "command failed: %s\n  %s\n", json.c_str(), error.what());
    ++failures;
    return {};
  }
}

// The profile of Sketch1 that holds (x, 5).
std::string profile_at(const mitcad::Document& document, int x) {
  const std::string found(
      document.query(R"({"query": "profiles", "sketch": "F1", "point": [)" + std::to_string(x) + ", 5]}"));
  std::smatch match;
  if (!std::regex_search(found, match, std::regex(R"re("region":\s*"([^"]+)")re"))) {
    std::fprintf(stderr, "no profile at %d: %s\n", x, found.c_str());
    ++failures;
    return {};
  }
  return R"({"sketch": "F1", "region": ")" + match[1].str() + R"("})";
}

int count(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> found;
  TopExp::MapShapes(shape, kind, found);
  return found.Extent();
}

// The faces or edges that are in both shapes.
int shared(const TopoDS_Shape& a, const TopoDS_Shape& b, TopAbs_ShapeEnum kind) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> of_a;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> of_b;
  TopExp::MapShapes(a, kind, of_a);
  TopExp::MapShapes(b, kind, of_b);
  int both = 0;
  for (int i = 1; i <= of_a.Extent(); ++i) {
    both += of_b.Contains(of_a.FindKey(i)) ? 1 : 0;
  }
  return both;
}

// F2's two bodies: a valid solid each, of these volumes, nothing shared.
void expect_bodies(const mitcad::Document& document, const char* what, double left, double right) {
  const auto a = document.body_shape("F2.b0");
  const auto b = document.body_shape("F2.b1");
  if (!a || !b) {
    const std::string timeline(document.query(R"({"query": "timeline"})"));
    std::fprintf(stderr, "%s: a body is missing: %s\n", what, timeline.c_str());
    ++failures;
    return;
  }
  const double volumes[] = {mitcad::geometry::volume(*a), mitcad::geometry::volume(*b)};
  std::printf("%s: %.9f and %.9f (expected %.9f and %.9f)\n", what, volumes[0], volumes[1], left, right);
  CHECK(std::abs(volumes[0] - left) <= 1e-6 * left);
  CHECK(std::abs(volumes[1] - right) <= 1e-6 * right);
  for (const auto& body : {a, b}) {
    CHECK(count(body->occt(), TopAbs_SOLID) == 1);
    CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  }
  CHECK(shared(a->occt(), b->occt(), TopAbs_FACE) == 0);
  CHECK(shared(a->occt(), b->occt(), TopAbs_EDGE) == 0);
}

// The sketch, and the first definition as F2; the others are edits of it.
class Areas {
public:
  explicit Areas(std::string type) : type_(std::move(type)), document_(mitcad::new_document()) {
    run(*document_, R"({"cmd": "sketch.create"})");
    run(*document_,
        R"({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [10, 0], "width": 20, "height": 10})");
    run(*document_, R"({"cmd": "sketch.add_line", "sketch": "F1", "start": [20, 0], "end": [20, 10]})");
    profiles_ = "[" + profile_at(*document_, 15) + ", " + profile_at(*document_, 25) + "]";
  }

  void expect(const char* what, const std::string& extent, double left, double right) {
    const std::string def = R"("def": {"type": ")" + type_ + R"(", "profiles": )" + profiles_ + extent +
                            R"(, "operation": "new_bodies"}})";
    run(*document_, (made_ ? R"({"cmd": "edit_feature", "uid": "F2", )" : R"({"cmd": "add_feature", )") + def);
    made_ = true;
    expect_bodies(*document_, what, left, right);
  }

private:
  std::string type_;
  rust::Box<mitcad::Document> document_;
  std::string profiles_;
  bool made_ = false;
};

void extrude() {
  Areas areas("extrude");
  areas.expect("straight", R"(, "extent": {"type": "distance", "distance": 4})", 400.0, 400.0);
  // Every side moves in by h tan(0.1) at the height h, the shared one too.
  const double top = 10.0 - 8.0 * std::tan(0.1);
  const double frustum = 4.0 / 3.0 * (100.0 + 10.0 * top + top * top);
  areas.expect("tapered", R"(, "extent": {"type": "distance", "distance": 4, "taper": -0.1})", frustum, frustum);
  areas.expect("to a plane",
               R"(, "extent": {"type": "to_object", "object": {"type": "plane", "plane": )"
               R"({"origin": [0, 0, 10], "normal": [-0.6, 0, 0.8]}}})",
               2125.0, 2875.0);
}

void revolve() {
  Areas areas("revolve");
  areas.expect("a full turn", R"(, "axis": "y", "extent": {"type": "full"})", 3000.0 * kPi, 5000.0 * kPi);
  areas.expect("90 degrees", R"(, "axis": "y", "extent": {"type": "angle", "angle": 1.5707963267948966})",
               750.0 * kPi, 1250.0 * kPi);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(area_operations) {
  const std::string part = argc > 1 ? argv[1] : "";
  if (part == "extrude") {
    extrude();
  } else if (part == "revolve") {
    revolve();
  } else {
    std::fprintf(stderr, "usage: area_operations extrude|revolve\n");
    return 2;
  }
  return failures == 0 ? 0 : 1;
}
