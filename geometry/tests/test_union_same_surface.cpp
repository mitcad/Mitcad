// SPDX-License-Identifier: MIT
// The shared union (unite: Combine Join, a pattern's and a mirror's copies
// joined) joins faces of one surface that OCCT's exact face merge leaves
// apart, as a boolean operation does (mitcad#3825). A reported stand's
// Combine Join showed a line across its flat face where the stand met the
// mirrored extrusion that extends it.
//
// A 10 mm cube and a block beside it whose top rises from the cube's top
// edge by `tilt` radians (a plane through that edge, as a body made against
// the cube's face can leave it): 5e-10 rad is one plane to the join
// (detail::kOneSurfaceAngle, 1e-9) but not to OCCT's merge (1e-12 rad), so
// the union's top is one face holding both names, the body valid with its
// six faces; 1e-3 rad is a real crease, which stays, seven faces. A top that
// a block standing in its middle splits is two faces under its name, numbered
// along x (mitcad#7342: the numbers are given only in the union that is
// taken).

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/pattern.hpp"

using namespace mitcad::geometry;

namespace {

constexpr double kSide = 10.0;

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

gp_Pnt centre(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

// A block from x = `from` to `from` + kSide, y 0..kSide, z from 0 up to
// kSide at x = `from` and kSide + kSide * tan(`tilt`) at its other end
// (its top a plane through the edge x = `from`, z = kSide), each face named
// `<prefix>:f<k>`.
ShapePtr block(const std::string& prefix, double from, double tilt) {
  const double rise = kSide * std::tan(tilt);
  BRepBuilderAPI_MakePolygon outline(gp_Pnt(from, 0.0, 0.0), gp_Pnt(from + kSide, 0.0, 0.0),
                                     gp_Pnt(from + kSide, 0.0, kSide + rise), gp_Pnt(from, 0.0, kSide), true);
  const BRepBuilderAPI_MakeFace profile(outline.Wire(), true);
  CHECK(profile.IsDone());
  const TopoDS_Shape solid = BRepPrimAPI_MakePrism(profile.Face(), gp_Vec(0.0, kSide, 0.0)).Shape();
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {prefix + ":f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(solid, names);
}

// The faces of `shape` whose centres lie at the top (z within 0.1 of
// kSide), and so on the top of each block.
std::vector<int> tops(const Shape& shape) {
  std::vector<int> out;
  for (int i = 0; i < shape.face_count(); ++i) {
    if (std::abs(centre(shape.face(i)).Z() - kSide) < 0.1) {
      out.push_back(i);
    }
  }
  return out;
}

bool named_from(const Shape& shape, int face, const std::string& prefix) {
  for (const std::string& name : shape.face_names(face)) {
    if (name.rfind(prefix + ":", 0) == 0) {
      return true;
    }
  }
  return false;
}

void test_tops_within_the_join_tolerance_are_one_face() {
  const ShapePtr cube = block("A", 0.0, 0.0);
  const ShapePtr tilted = block("B", kSide, 5.0e-10);
  const ShapePtr united = unite({cube.get(), tilted.get()});
  CHECK(united != nullptr);
  if (!united) {
    return;
  }
  const std::vector<int> top = tops(*united);
  std::printf("union same surface: 5e-10 rad: %d faces, %zu on top\n", united->face_count(), top.size());
  CHECK(BRepCheck_Analyzer(united->occt()).IsValid());
  CHECK(united->face_count() == 6);
  CHECK(top.size() == 1);
  if (top.size() == 1) {
    // Both tops' names on the one face: a pick of either still finds it.
    CHECK(named_from(*united, top.front(), "A"));
    CHECK(named_from(*united, top.front(), "B"));
  }
  CHECK_NEAR_TOL(volume(united->occt()), volume(cube->occt()) + volume(tilted->occt()), 1e-9);
}

void test_a_real_crease_stays() {
  const ShapePtr cube = block("A", 0.0, 0.0);
  const ShapePtr tilted = block("B", kSide, 1.0e-3);
  const ShapePtr united = unite({cube.get(), tilted.get()});
  CHECK(united != nullptr);
  if (!united) {
    return;
  }
  const std::vector<int> top = tops(*united);
  std::printf("union same surface: 1e-3 rad: %d faces, %zu on top\n", united->face_count(), top.size());
  CHECK(BRepCheck_Analyzer(united->occt()).IsValid());
  CHECK(united->face_count() == 7);
  CHECK(top.size() == 2);
}

void test_the_pieces_of_a_split_top_are_numbered() {
  // Three blocks long; the second stands in its middle third, 5 mm deep.
  const TopoDS_Shape slab = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 3.0 * kSide, kSide, kSide).Shape();
  std::vector<Shape::NamedFace> names;
  for (TopExp_Explorer it(slab, TopAbs_FACE); it.More(); it.Next()) {
    const bool top = std::abs(centre(it.Current()).Z() - kSide) < 0.1;
    names.push_back({it.Current(), {top ? "S:top" : "S:f" + std::to_string(names.size())}});
  }
  const Shape first(slab, names);
  const TopoDS_Shape post = BRepPrimAPI_MakeBox(gp_Pnt(kSide, 0.0, 0.5 * kSide), kSide, kSide, kSide).Shape();
  const Shape second(post, {});
  const ShapePtr united = unite({&first, &second});
  CHECK(united != nullptr);
  if (!united) {
    return;
  }
  const std::vector<int> top = tops(*united);
  CHECK(top.size() == 2);
  for (const int face : top) {
    const std::string expected = centre(united->face(face)).X() < 1.5 * kSide ? "S:top#0" : "S:top#1";
    const auto& held = united->face_names(face);
    CHECK(held.size() == 1 && held.front() == expected);
  }
}

} // namespace

MITCAD_BUNDLED_TEST(union_same_surface) {
  test::guarded("tops_within_the_join_tolerance_are_one_face", test_tops_within_the_join_tolerance_are_one_face);
  test::guarded("a_real_crease_stays", test_a_real_crease_stays);
  test::guarded("the_pieces_of_a_split_top_are_numbered", test_the_pieces_of_a_split_top_are_numbered);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("the union joins faces of one surface that OCCT's merge leaves apart: ok\n");
  return 0;
}
