// SPDX-License-Identifier: MIT
// The picks' search trees timed (mitcad#5877, view/PickTreeBuilder.hpp): the
// timed builder gives node for node the tree of the builder it is given, so
// that what is picked first of equally near triangles stays the same, and
// counts each tree once.
#include "UnitTests.hpp"
#include "view/PickTreeBuilder.hpp"

#include <cstdio>

#include <BVH_LinearBuilder.hxx>
#include <BVH_Triangulation.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "pick_tree_builder.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using Triangles = BVH_Triangulation<double, 3>;

// A strip of 300 triangles that rises and falls.
occ::handle<Triangles> strip(const occ::handle<BVH_Builder<double, 3>>& builder) {
  occ::handle<Triangles> set = new Triangles(builder);
  for (int i = 0; i < 302; ++i) {
    BVH::Array<double, 3>::Append(set->Vertices, BVH_Vec3d(0.5 * i, i % 2, (i * 7) % 11));
  }
  for (int i = 0; i < 300; ++i) {
    BVH::Array<int, 4>::Append(set->Elements, BVH_Vec4i(i, i + 1, i + 2, 0));
  }
  set->MarkDirty();
  return set;
}

} // namespace

int pickTreeBuilderTests() {
  using mitcad::PickTreeClock;
  using mitcad::TimedTreeBuilder;
  failures = 0;
  const occ::handle<BVH_Builder<double, 3>> plain =
      new BVH_LinearBuilder<double, 3>(BVH_Constants_LeafNodeSizeSmall, BVH_Constants_MaxTreeDepth);
  const occ::handle<BVH_Builder<double, 3>> timed = new TimedTreeBuilder(plain);
  CHECK(timed->LeafNodeSize() == plain->LeafNodeSize());
  CHECK(timed->MaxTreeDepth() == plain->MaxTreeDepth());

  const occ::handle<Triangles> expected = strip(plain);
  const occ::handle<Triangles> built = strip(timed);
  const occ::handle<BVH_Tree<double, 3>> expectedTree = expected->BVH();
  const mitcad::PickTreeWork before = PickTreeClock::total();
  const occ::handle<BVH_Tree<double, 3>> tree = built->BVH();
  const mitcad::PickTreeWork after = PickTreeClock::total();
  CHECK(after.trees == before.trees + 1);
  CHECK(after.ns >= before.ns);
  // Built already: no more work.
  built->BVH();
  CHECK(PickTreeClock::total().trees == after.trees);

  CHECK(tree->Length() > 1);
  CHECK(tree->Length() == expectedTree->Length());
  bool same = tree->Length() == expectedTree->Length();
  for (int node = 0; same && node < tree->Length(); ++node) {
    const BVH_Vec4i& a = BVH::Array<int, 4>::Value(tree->NodeInfoBuffer(), node);
    const BVH_Vec4i& b = BVH::Array<int, 4>::Value(expectedTree->NodeInfoBuffer(), node);
    same = a.x() == b.x() && a.y() == b.y() && a.z() == b.z();
  }
  for (int triangle = 0; same && triangle < built->Size(); ++triangle) {
    same = BVH::Array<int, 4>::Value(built->Elements, triangle).x() ==
           BVH::Array<int, 4>::Value(expected->Elements, triangle).x();
  }
  CHECK(same);
  return failures;
}
MITCAD_UNIT_TEST(pickTreeBuilderTests);
