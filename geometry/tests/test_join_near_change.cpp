// SPDX-License-Identifier: MIT
// The face merge after a local cut joins only what the cut changed
// (mitcad#3628): join_same_surfaces_near joins the groups of faces on one
// surface that hold a face not among the kept ones (the faces the local
// cut kept as its input had them) and leaves the others as they are. After
// every hole of a pattern cut into a rod threaded over a metre (about
// 16 000 faces) the join over the whole body took 18 to 24 s.
//
// Two boxes side by side, fused without merging their coplanar faces: the
// tops, bottoms, fronts and backs are each two faces on one plane that
// meet along an edge (four groups).

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <GProp_GProps.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/guard.hpp"

using namespace mitcad::geometry;

namespace {

void set_env(const char* name, const char* value) {
#ifdef _WIN32
  _putenv_s(name, value);
#else
  setenv(name, value, 1);
#endif
}

gp_Pnt centre(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

// The fused boxes, [0, 10] and [10, 20] along x, 10 deep and high, each
// face named B:f<k>.
ShapePtr two_boxes() {
  const TopoDS_Shape a = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(10, 10, 10)).Shape();
  const TopoDS_Shape b = BRepPrimAPI_MakeBox(gp_Pnt(10, 0, 0), gp_Pnt(20, 10, 10)).Shape();
  BRepAlgoAPI_Fuse fuse(a, b);
  CHECK(fuse.IsDone());
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {"B:f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(fuse.Shape(), names);
}

// The face of `shape` whose centre lies at `at`, or -1.
int face_at(const Shape& shape, const gp_Pnt& at) {
  for (int i = 0; i < shape.face_count(); ++i) {
    if (centre(shape.face(i)).Distance(at) < 1e-6) {
      return i;
    }
  }
  return -1;
}

void test_only_the_groups_near_the_change_are_joined() {
  const ShapePtr body = two_boxes();
  CHECK(body->face_count() == 10);
  const int top = face_at(*body, gp_Pnt(5, 5, 10));
  CHECK(top >= 0);
  if (body->face_count() != 10 || top < 0) {
    return;
  }

  // Every face kept: nothing changed, nothing joined, the body itself.
  ShapeMap all;
  TopExp::MapShapes(body->occt(), TopAbs_FACE, all);
  detail::JoinNearCounts counts;
  const ShapePtr same = detail::join_same_surfaces_near(body, all, &counts);
  std::printf("join near change: all kept: %d groups, %d near, %d seams\n", counts.groups, counts.near_groups,
              counts.seams);
  CHECK(same == body);
  CHECK(counts.groups == 4);
  CHECK(counts.near_groups == 0);
  CHECK(counts.seams == 0);

  // One top changed: the tops joined, the bottoms, fronts and backs as
  // they were.
  ShapeMap kept;
  for (int i = 0; i < body->face_count(); ++i) {
    if (i != top) {
      kept.Add(body->face(i));
    }
  }
  const ShapePtr near = detail::join_same_surfaces_near(body, kept, &counts);
  CHECK(near != nullptr);
  if (near == nullptr) {
    return;
  }
  std::printf("join near change: one top changed: %d faces, %d groups, %d near\n", near->face_count(),
              counts.groups, counts.near_groups);
  CHECK(counts.groups == 4);
  CHECK(counts.near_groups == 1);
  CHECK(near->face_count() == 9);
  CHECK(face_at(*near, gp_Pnt(10, 5, 10)) >= 0);
  CHECK(face_at(*near, gp_Pnt(5, 5, 0)) >= 0 && face_at(*near, gp_Pnt(15, 5, 0)) >= 0);
  // Its names both tops'.
  const int joined_top = face_at(*near, gp_Pnt(10, 5, 10));
  if (joined_top >= 0) {
    CHECK(near->face_names(joined_top).size() == 2);
  }

  // The join over the whole body joins all four, as before.
  const ShapePtr whole = detail::join_same_surfaces(body);
  CHECK(whole != nullptr && whole->face_count() == 6);
}

// An allocation that fails in the join, over the whole body or in a group of
// it, leaves the body as it was (W-1024: a design of 390 features was refused
// for one): nothing is said of it, and this thread's count of failed
// allocations and the process's are as before, so that the operation round it
// goes on and no memory guard refuses the command (W-1032).
void test_a_failed_allocation_leaves_the_body_unjoined() {
  const ShapePtr body = two_boxes();
  for (const char* where : {"face join", "face join group"}) {
    const std::size_t here = failed_allocations_in_thread();
    const std::size_t process = failed_allocations();
    set_env("MITCAD_TEST_OCCT_ALLOCATION_FAILS", where);
    const ShapePtr same = detail::join_same_surfaces(body);
    set_env("MITCAD_TEST_OCCT_ALLOCATION_FAILS", "");
    CHECK(failed_allocations() == process);
    CHECK(failed_allocations_in_thread() == here);
    CHECK(same != nullptr && same->face_count() == 10 && same->infos().empty());
    CHECK(same != nullptr && BRepCheck_Analyzer(same->occt()).IsValid());
  }
  const ShapePtr whole = detail::join_same_surfaces(body);
  CHECK(whole != nullptr && whole->face_count() == 6);
}

} // namespace

MITCAD_BUNDLED_TEST(join_near_change) {
  test::guarded("only_the_groups_near_the_change_are_joined", test_only_the_groups_near_the_change_are_joined);
  test::guarded("a_failed_allocation_leaves_the_body_unjoined", test_a_failed_allocation_leaves_the_body_unjoined);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("the face merge after a local cut joins only what the cut changed: ok\n");
  return 0;
}
