// SPDX-License-Identifier: MIT
// Work a rounding on a large body left out where it does not change the
// result (mitcad#5617):
// - the groups of edges of one kind are tried one of each kind alone first
//   only where that costs less than half of the build of all of them
//   together, a try costing work on the whole body as well as the kernel's
//   rounding of its edges (detail::alone_first_pays): on a body of 800
//   faces with four corner edges apart, a group alone costs about as much
//   as all four, and they are not tried alone; on a plate with ribs (the
//   case of mitcad#3375) they still are;
// - at the end of a concave edge whose corner just past the end holds only
//   the body's material, no air touches the end's plane, told by the faces
//   near the corner and one point (detail::corner_past_end_filled) without
//   the corner's boolean through the body. The body: a block 40 x 40 x 20
//   with a pocket 20 x 20 x 10 from its top; at the lower end of the
//   pocket's upright corner at x = y = 10 the corner past the end lies
//   under the floor, in the material; with a hole under the floor at the
//   corner a face reaches into it and the question stays open; at the
//   upper end the corner past it is air. Where the question stays open,
//   the words for the trace say why (the face reaching in, or air,
//   mitcad#5641). The rounding of the pocket's four
//   upright corners with 2: one valid solid, its faces named, its volume
//   that of the geometry kernel's own rounding of the four edges.

#include <cmath>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/corner_past_end.hpp"
#include "../src/dressup_groups.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 2.0;
// The corner's legs and how far past the end the corner is looked at, as
// filled_on_past_ends takes them for a rounding of 2 (its contact a bit
// over 2, a twentieth of it behind the faces).
constexpr double kTouch = 2.0;
constexpr double kDepth = 0.1;
constexpr double kNear = 1.0e-5;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return props.Mass();
}

TopoDS_Shape box(double x0, double y0, double z0, double x1, double y1, double z1) {
  return BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Shape();
}

// The block with the pocket from its top.
TopoDS_Shape pocketed() { return BRepAlgoAPI_Cut(box(0, 0, 0, 40, 40, 20), box(10, 10, 10, 30, 30, 21)).Shape(); }

// The same with a hole of radius 1 under the floor at the corner x = y = 10.
TopoDS_Shape pocketed_with_hole() {
  const TopoDS_Shape hole =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(11.5, 11.5, -1), gp_Dir(0, 0, 1)), 1.0, 11.5).Shape();
  return BRepAlgoAPI_Cut(pocketed(), hole).Shape();
}

void test_groups_alone_weighed_on_the_body() {
  // The reported case: four corner edges apart, one each, of one kind, on
  // a body of 800 faces: the try of one alone costs about as much as all
  // four, not tried alone.
  CHECK(!detail::alone_first_pays(800, {1}, 4));
  // So also with a few edges in each group.
  CHECK(!detail::alone_first_pays(800, {3}, 12));
  // The same four corners on the pocketed block of 11 faces: tried alone.
  CHECK(detail::alone_first_pays(11, {1}, 4));
  // The plate of mitcad#3375 (test_fillet_alike_groups): eight ribs, both
  // top edges of each, two kinds, about 52 faces: tried alone.
  CHECK(detail::alone_first_pays(52, {2, 2}, 16));
  // Without the body's work the rule of the edges alone: one group of each
  // kind costs less than half of all of them.
  CHECK(detail::alone_first_pays(0, {2}, 6));
  CHECK(!detail::alone_first_pays(0, {2}, 4));
  CHECK(!detail::alone_first_pays(0, {2, 2}, 8));
}

void test_corner_under_the_floor_is_material() {
  const TopoDS_Shape body = pocketed();
  BRepClass3d_SolidClassifier classifier(body);
  // The lower end of the corner at x = y = 10, on the floor at z = 10: the
  // corner (x > 10, y > 10) under the floor.
  const gp_Pnt lower(10, 10, 10);
  CHECK(detail::corner_past_end_filled(body, classifier, lower, gp_Vec(kTouch, 0, 0), gp_Vec(0, kTouch, 0),
                                       gp_Dir(0, 0, -1), kDepth, kNear));
  // The legs given the other way round: the same.
  CHECK(detail::corner_past_end_filled(body, classifier, lower, gp_Vec(0, kTouch, 0), gp_Vec(kTouch, 0, 0),
                                       gp_Dir(0, 0, -1), kDepth, kNear));
  // Deeper, still only material (the block's bottom at z = 0).
  CHECK(detail::corner_past_end_filled(body, classifier, lower, gp_Vec(kTouch, 0, 0), gp_Vec(0, kTouch, 0),
                                       gp_Dir(0, 0, -1), 5.0, kNear));
  // Down through the bottom: the bottom face reaches into it, open.
  CHECK(!detail::corner_past_end_filled(body, classifier, lower, gp_Vec(kTouch, 0, 0), gp_Vec(0, kTouch, 0),
                                        gp_Dir(0, 0, -1), 12.0, kNear));
  // The upper end, on the block's top at z = 20: air past it.
  const gp_Pnt upper(10, 10, 20);
  CHECK(!detail::corner_past_end_filled(body, classifier, upper, gp_Vec(kTouch, 0, 0), gp_Vec(0, kTouch, 0),
                                        gp_Dir(0, 0, 1), kDepth, kNear));
  // Not deeper than the distance allowed: open.
  CHECK(!detail::corner_past_end_filled(body, classifier, lower, gp_Vec(kTouch, 0, 0), gp_Vec(0, kTouch, 0),
                                        gp_Dir(0, 0, -1), kNear, kNear));
}

void test_hole_under_the_corner_leaves_it_open() {
  const TopoDS_Shape body = pocketed_with_hole();
  BRepClass3d_SolidClassifier classifier(body);
  CHECK(!detail::corner_past_end_filled(body, classifier, gp_Pnt(10, 10, 10), gp_Vec(kTouch, 0, 0),
                                        gp_Vec(0, kTouch, 0), gp_Dir(0, 0, -1), kDepth, kNear));
  // The corner at x = 30, y = 10 has no hole under it.
  CHECK(detail::corner_past_end_filled(body, classifier, gp_Pnt(30, 10, 10), gp_Vec(-kTouch, 0, 0),
                                       gp_Vec(0, kTouch, 0), gp_Dir(0, 0, -1), kDepth, kNear));
}

// Why the corner past an end stays open, in words for the trace of the end
// planes (mitcad#5641): the face that reaches into it, its kind and how
// far past the end's plane, a flat face's angle to the edge's line and its
// distance from the end; or the middle point's state. Not set where the
// corner is material only.
void test_why_the_corner_stays_open() {
  const auto has = [](const std::string& text, const char* part) {
    const bool found = text.find(part) != std::string::npos;
    if (!found) {
      std::fprintf(stderr, "why: \"%s\" lacks \"%s\"\n", text.c_str(), part);
    }
    return found;
  };
  {
    const TopoDS_Shape body = pocketed();
    BRepClass3d_SolidClassifier classifier(body);
    const gp_Pnt lower(10, 10, 10);
    std::string why;
    CHECK(detail::corner_past_end_filled(body, classifier, lower, gp_Vec(kTouch, 0, 0), gp_Vec(0, kTouch, 0),
                                         gp_Dir(0, 0, -1), kDepth, kNear, &why));
    CHECK(why.empty());
    // Down through the bottom at z = 0, 10 under the floor: the bottom
    // face, at right angles to the edge.
    CHECK(!detail::corner_past_end_filled(body, classifier, lower, gp_Vec(kTouch, 0, 0), gp_Vec(0, kTouch, 0),
                                          gp_Dir(0, 0, -1), 12.0, kNear, &why));
    CHECK(has(why, "a flat face reaches into the corner past the end"));
    CHECK(has(why, "its normal at 0 degrees to the edge's line, its plane 10 from the end"));
    // The upper end: no face reaches in, air.
    why.clear();
    CHECK(!detail::corner_past_end_filled(body, classifier, gp_Pnt(10, 10, 20), gp_Vec(kTouch, 0, 0),
                                          gp_Vec(0, kTouch, 0), gp_Dir(0, 0, 1), kDepth, kNear, &why));
    CHECK(why == "no face reaches into the corner past the end, and it is air");
    // Not deeper than the distance allowed.
    why.clear();
    CHECK(!detail::corner_past_end_filled(body, classifier, lower, gp_Vec(kTouch, 0, 0), gp_Vec(0, kTouch, 0),
                                          gp_Dir(0, 0, -1), kNear, kNear, &why));
    CHECK(has(why, "no deeper than the distance allowed"));
  }
  {
    // The hole under the corner: its cylinder reaches in.
    const TopoDS_Shape body = pocketed_with_hole();
    BRepClass3d_SolidClassifier classifier(body);
    std::string why;
    CHECK(!detail::corner_past_end_filled(body, classifier, gp_Pnt(10, 10, 10), gp_Vec(kTouch, 0, 0),
                                          gp_Vec(0, kTouch, 0), gp_Dir(0, 0, -1), kDepth, kNear, &why));
    CHECK(has(why, "a cylindrical face reaches into the corner past the end"));
    CHECK(why.find("degrees") == std::string::npos);
  }
}

// The pocket's upright corners: the body's straight edges along z from the
// floor to the top at x and y of 10 or 30.
std::vector<int> upright_corners(const Shape& shape) {
  std::vector<int> found;
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (BRep_Tool::Degenerated(shape.edge(i))) {
      continue;
    }
    const BRepAdaptor_Curve curve(shape.edge(i));
    const gp_Pnt a = curve.Value(curve.FirstParameter());
    const gp_Pnt b = curve.Value(curve.LastParameter());
    const auto at_pocket = [](double v) { return std::abs(v - 10.0) <= 1e-6 || std::abs(v - 30.0) <= 1e-6; };
    if (at_pocket(a.X()) && at_pocket(a.Y()) && std::abs(a.X() - b.X()) <= 1e-6 &&
        std::abs(a.Y() - b.Y()) <= 1e-6 && std::abs(std::min(a.Z(), b.Z()) - 10.0) <= 1e-6 &&
        std::abs(std::max(a.Z(), b.Z()) - 20.0) <= 1e-6) {
      found.push_back(i);
    }
  }
  return found;
}

void test_pocket_corners_rounded_as_the_kernel_rounds_them() {
  const ShapePtr body = import_body(pocketed(), "F1", 0);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::vector<int> corners = upright_corners(*body);
  CHECK(corners.size() == 4);
  if (corners.size() != 4) {
    return;
  }
  std::vector<std::string> names;
  BRepFilletAPI_MakeFillet own(body->occt());
  for (const int e : corners) {
    names.push_back(body->edge_name(e));
    own.Add(kRadius, TopoDS::Edge(body->edge(e)));
  }
  own.Build();
  CHECK(own.IsDone());
  if (!own.IsDone()) {
    return;
  }
  ShapePtr made;
  try {
    made = fillet("F2", *body, names, kRadius);
  } catch (const std::runtime_error& failed) {
    std::fprintf(stderr, "pocket corners: %s\n", failed.what());
  }
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer ex(made->occt(), TopAbs_SOLID); ex.More(); ex.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  for (int f = 0; f < made->face_count(); ++f) {
    CHECK(!made->face_names(f).empty());
  }
  const double expected = volume_of(own.Shape());
  const double got = volume_of(made->occt());
  std::printf("pocket corners: %.9f mm3, the kernel's own rounding %.9f\n", got, expected);
  CHECK(std::abs(got - expected) <= 1e-5);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_large_body_tries) {
  test::guarded("test_groups_alone_weighed_on_the_body", test::test_groups_alone_weighed_on_the_body);
  test::guarded("test_corner_under_the_floor_is_material", test::test_corner_under_the_floor_is_material);
  test::guarded("test_hole_under_the_corner_leaves_it_open", test::test_hole_under_the_corner_leaves_it_open);
  test::guarded("test_why_the_corner_stays_open", test::test_why_the_corner_stays_open);
  test::guarded("test_pocket_corners_rounded_as_the_kernel_rounds_them",
                test::test_pocket_corners_rounded_as_the_kernel_rounds_them);
  if (test::failures == 0) {
    std::puts("test_fillet_large_body_tries: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
