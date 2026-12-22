// SPDX-License-Identifier: MIT
// A join started with a fuzzy value (fuzzy_first_join, mitcad#5777): for a tool
// made so that its faces lie on the body's only within that value, the
// join is first made with it and without OCCT's face merge, where an exact
// try and a merged one came to the same run only after two runs of the
// kernel's union (the valleys' roundings through a tube node,
// node_dressup.hpp).
//
// A box of 10 mm and a box overlapping half of it and running 5 mm past
// it, its sides and its bottom on the first box's planes and its top
// 3 µm below the first box's top. Started with a fuzzy value of 1e-5 mm the
// join is one valid solid of both, the 3 µm step along the first box's side
// gone (no face as narrow as that), with the faces of both named; without
// a fuzzy value it is boolean()'s exact join.

#include <algorithm>
#include <memory>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"

using namespace mitcad::geometry;

namespace {

// How far the tool's top lies below the body's (mm).
constexpr double kBelow = 3.0e-6;

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

double smallest_face(const TopoDS_Shape& shape) {
  double smallest = 1.0e100;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(it.Current(), props);
    smallest = std::min(smallest, props.Mass());
  }
  return smallest;
}

// `shape` with each face named `prefix`:f<k>.
ShapePtr named(const TopoDS_Shape& shape, const char* prefix) {
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {std::string(prefix) + ":f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(shape, names);
}

// Whether a face of `shape` has a name starting with `prefix`.
bool has_face_of(const Shape& shape, const std::string& prefix) {
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.rfind(prefix, 0) == 0) {
        return true;
      }
    }
  }
  return false;
}

ShapePtr box_body() { return named(BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(10.0, 10.0, 10.0)).Shape(), "B"); }

ShapePtr box_tool() {
  return named(BRepPrimAPI_MakeBox(gp_Pnt(5.0, 0.0, 0.0), gp_Pnt(15.0, 10.0, 10.0 - kBelow)).Shape(), "T");
}

void test_join_started_with_a_fuzzy_value() {
  const ShapePtr target = box_body();
  const ShapePtr added = box_tool();
  const BooleanResult result = fuzzy_first_join(*target, *added, 1.0e-5);
  std::printf("fuzzy join: %zu pieces\n", result.pieces.size());
  CHECK(result.pieces.size() == 1);
  CHECK(!result.touched.empty() && result.touched.front());
  if (result.pieces.size() != 1) {
    return;
  }
  const ShapePtr joined = result.pieces.front().shape;
  std::printf("fuzzy join: %d faces, the smallest %.3g mm2, volume %.6f mm3\n", joined->face_count(),
              smallest_face(joined->occt()), volume(joined->occt()));
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  // Both boxes' material: 15 x 10 x 10 within the 3 µm.
  CHECK_NEAR_TOL(volume(joined->occt()), 1500.0, 1.0e-6);
  // No strip of the step: a face 3 µm wide along the first box's side
  // would have 3e-5 mm2.
  CHECK(smallest_face(joined->occt()) > 1.0e-3);
  CHECK(has_face_of(*joined, "B:"));
  CHECK(has_face_of(*joined, "T:"));
}

void test_join_without_a_fuzzy_value_is_the_exact_one() {
  const ShapePtr target = box_body();
  const ShapePtr added = box_tool();
  const BooleanResult started = fuzzy_first_join(*target, *added, 0.0);
  const BooleanResult exact = boolean(BooleanOp::Join, {target.get()}, *added);
  CHECK(started.pieces.size() == exact.pieces.size());
  CHECK(started.pieces.size() == 1);
  if (started.pieces.size() != 1 || exact.pieces.size() != 1) {
    return;
  }
  CHECK(started.pieces.front().shape->face_count() == exact.pieces.front().shape->face_count());
  CHECK_NEAR_TOL(volume(started.pieces.front().shape->occt()), volume(exact.pieces.front().shape->occt()), 1.0e-9);
}

} // namespace

MITCAD_BUNDLED_TEST(fuzzy_join) {
  test::guarded("test_join_started_with_a_fuzzy_value", test_join_started_with_a_fuzzy_value);
  test::guarded("test_join_without_a_fuzzy_value_is_the_exact_one", test_join_without_a_fuzzy_value_is_the_exact_one);
  return test::failures == 0 ? 0 : 1;
}
