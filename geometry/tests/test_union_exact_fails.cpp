// SPDX-License-Identifier: MIT
// What follows an exact union that OCCT ends with an error (mitcad#6829,
// MitCad Cloud report 2478): a Combine Join of two neighbours in a ring of
// 76 wrapped copies failed with "the union failed", as the error ended the
// union before anything else was tried. OCCT's errors are raised on request
// (MITCAD_TEST_OCCT_REFUSES, `union_refused` in geometry/src/pattern.cpp),
// each on boxes whose union is known:
// - "exact union" and "union smaller first" of two: the larger one first, or
//   a fuzzy value, joins them;
// - "union of more than two": a row of boxes given out of order is made of
//   the unions of its halves;
// - "exact union" of a long row: every union of two needs a fuzzy value, and
//   the union ends at the bound of what may follow an error
//   (kUnionsAfterError) with an error of its own;
// - "union": nothing joins them, and the error keeps its message and lists
//   the inputs that could not be joined, with a point inside each: both of
//   two; of a row, the two neighbours that failed and not the third.
// Each union made is one valid solid of the boxes' volume with the faces of
// all of them.

#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "../src/union_groups.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/user_error.hpp"

using namespace mitcad::geometry;

namespace {

// OCCT's unions named `what` are refused while it lives.
class Refused {
public:
  explicit Refused(const char* what) { set(what); }
  ~Refused() { set(""); }
  Refused(const Refused&) = delete;
  Refused& operator=(const Refused&) = delete;

private:
  static void set(const char* value) {
#ifdef _WIN32
    _putenv_s("MITCAD_TEST_OCCT_REFUSES", value);
#else
    if (value[0] == '\0') {
      unsetenv("MITCAD_TEST_OCCT_REFUSES");
    } else {
      setenv("MITCAD_TEST_OCCT_REFUSES", value, 1);
    }
#endif
  }
};

// A box from x = `x` on, `length` long, `width` wide and high, its faces
// named `<name>:f<k>`.
ShapePtr box(const std::string& name, double x, double length, double width) {
  const TopoDS_Shape solid = BRepPrimAPI_MakeBox(gp_Pnt(x, 0.0, 0.0), length, width, width).Shape();
  std::vector<Shape::NamedFace> names;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {name + ":f" + std::to_string(names.size())}});
  }
  return std::make_shared<Shape>(solid, names);
}

bool holds_face_of(const Shape& shape, const std::string& name) {
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& face : shape.face_names(i)) {
      if (face.rfind(name + ":", 0) == 0) {
        return true;
      }
    }
  }
  return false;
}

// The union of the shapes while OCCT's unions named `refused` fail: one
// valid solid of the volume `expected` with faces of each of `names`.
void joined_though(const char* refused, const std::vector<const Shape*>& shapes, double expected,
                   const std::vector<std::string>& names) {
  ShapePtr result;
  try {
    const Refused refusal(refused);
    result = unite(shapes);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s refused: %s\n", refused, error.what());
    CHECK(false);
    return;
  }
  int solids = 0;
  for (TopExp_Explorer it(result->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*result), expected, 1.0e-3);
  for (const std::string& name : names) {
    CHECK(holds_face_of(*result, name));
  }
  std::printf("%s refused: joined, %.6f mm3\n", refused, volume(*result));
}

// The error of the union of the shapes while every union of OCCT's fails.
std::string error_of(const std::vector<const Shape*>& shapes) {
  const Refused refusal("union");
  try {
    unite(shapes);
  } catch (const std::exception& error) {
    return error.what();
  }
  return {};
}

void test_two_are_joined_after_the_error() {
  // The smaller one first, half of it inside the larger: 1000 + 4 * 2 mm3.
  const ShapePtr small = box("S", 8.0, 4.0, 2.0);
  const ShapePtr large = box("L", 0.0, 10.0, 10.0);
  const std::vector<const Shape*> shapes = {small.get(), large.get()};
  joined_though("exact union", shapes, 1008.0, {"S", "L"});
  joined_though("union smaller first", shapes, 1008.0, {"S", "L"});
}

void test_a_row_is_joined_by_halves() {
  // Five boxes 10 mm long, one every 8 mm (42 mm in all), out of order.
  std::vector<ShapePtr> row;
  std::vector<const Shape*> shapes;
  std::vector<std::string> names;
  for (const int k : {3, 0, 4, 1, 2}) {
    names.push_back("R" + std::to_string(k));
    // (Each a little wider than the one before, so that no two faces but
    // those on the planes y = 0 and z = 0 lie on each other.)
    row.push_back(box(names.back(), 8.0 * k, 10.0, 5.0 + k));
    shapes.push_back(row.back().get());
  }
  double expected = 0.0;
  for (int k = 0; k < 5; ++k) {
    // Box k up to where the wider one after it begins; the last is whole.
    expected += (k < 4 ? 8.0 : 10.0) * (5.0 + k) * (5.0 + k);
  }
  joined_though("union of more than two", shapes, expected, names);
}

// A row of 24 boxes in which every exact union fails: 23 unions of two would
// be needed, each made exactly first and then at a fuzzy value, more than may
// follow an error. A Join of 76 wrapped copies went on so for 40 minutes.
void test_what_follows_an_error_is_bounded() {
  std::vector<ShapePtr> row;
  std::vector<const Shape*> shapes;
  for (int k = 0; k < 24; ++k) {
    row.push_back(box("R" + std::to_string(k), 8.0 * k, 10.0, 5.0 + k));
    shapes.push_back(row.back().get());
  }
  std::string error;
  try {
    const Refused refusal("exact union");
    unite(shapes);
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  std::printf("a long row: %s\n", error.c_str());
  CHECK(error.rfind(std::string("the union failed") + kPlacedTail, 0) == 0);
  CHECK(error.find(detail::kUnjoinedInputs) != std::string::npos);
  // The same row without the refusals is one solid.
  const ShapePtr whole = unite(shapes);
  int solids = 0;
  for (TopExp_Explorer it(whole->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
}

void test_the_error_lists_the_shapes_not_joined() {
  const ShapePtr first = box("A", 0.0, 10.0, 5.0);
  const ShapePtr second = box("B", 8.0, 10.0, 6.0);
  const ShapePtr third = box("C", 16.0, 10.0, 7.0);

  const std::string two = error_of({first.get(), second.get()});
  std::printf("nothing joins two: %s\n", two.c_str());
  CHECK(two.rfind(std::string("the union failed") + kPlacedTail, 0) == 0);
  CHECK(two.find(std::string("; ") + detail::kUnjoinedInputs + "0, 1\"") != std::string::npos);
  CHECK(two.find(detail::kLostInputs) == std::string::npos);
  // A point inside each.
  const std::size_t at = two.find("\"at\":[");
  CHECK(at != std::string::npos);
  CHECK(at != std::string::npos && two.find("\"at\":[", at + 1) != std::string::npos);

  // The far one given between them: the first half is the two neighbours.
  const std::string three = error_of({first.get(), third.get(), second.get()});
  std::printf("nothing joins three: %s\n", three.c_str());
  CHECK(three.find(std::string("; ") + detail::kUnjoinedInputs + "0, 2\"") != std::string::npos);
}

} // namespace

MITCAD_BUNDLED_TEST(union_exact_fails) {
  test::guarded("two_are_joined_after_the_error", test_two_are_joined_after_the_error);
  test::guarded("a_row_is_joined_by_halves", test_a_row_is_joined_by_halves);
  test::guarded("what_follows_an_error_is_bounded", test_what_follows_an_error_is_bounded);
  test::guarded("the_error_lists_the_shapes_not_joined", test_the_error_lists_the_shapes_not_joined);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("a union whose exact one fails goes on, or lists what it could not join: ok\n");
  return 0;
}
