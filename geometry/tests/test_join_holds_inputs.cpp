// SPDX-License-Identifier: MIT
// A union holds every shape it joins (mitcad#2053, GitHub mitcad/Mitcad#463):
// a point inside each input solid lies in or on the union, checked on every
// union the union operation would return, warned by OCCT or not; a union
// that misses one is mended or fails, and is never returned.
//
// The check itself (detail::points_inside, detail::missing_inputs) on
// candidates that miss inputs and on unions that hold them all: boxes that
// meet only along edges, a thin plate on a box, a rod and a ring (a
// torus). No synthetic layout makes OCCT's union drop a shape, so the check
// is tried on such candidates directly. The shapes that lie wholly inside
// others (detail::contained_inputs, detail::lies_inside), which a wrong
// union leaves out.
//
// The reported design: a hub with 30 blades, triangles, rods and a ring,
// joined as the reporter's Combine joined them, the hub first. The Join kept
// the hub and the six flat blades on it and dropped the 24 other bodies
// without an error. Six of the bodies are each a rod with three thin fins,
// two of which touch at their tips (an edge on four faces), and five more are
// each the bare rod of one of them, lying wholly inside it: OCCT's exact
// union of such a pair gives nothing of either (its common is empty, its cut
// the whole rod, its general fuse loses a piece of the rod), and the union of
// all lost them and everything they touch (geometry.port.2170). The
// classifier puts every point of each rod inside its finned rod, so the union
// leaves the rods out.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "../src/union_groups.hpp"
#include "check.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/query.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;
namespace detail = mitcad::geometry::detail;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int solid_count(const TopoDS_Shape& shape) {
  int n = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

ShapePtr body(const TopoDS_Shape& shape, int index) {
  return mitcad::geometry::import_body(shape, "F" + std::to_string(index + 1), 0);
}

ShapePtr box(int index, double x, double y, double z, double dx, double dy, double dz) {
  return body(BRepPrimAPI_MakeBox(gp_Pnt(x, y, z), dx, dy, dz).Shape(), index);
}

// The solids of the shapes listed, as one compound: a candidate union that
// holds only those.
TopoDS_Shape candidate(const std::vector<ShapePtr>& shapes, const std::vector<std::size_t>& kept) {
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  for (const std::size_t i : kept) {
    for (TopExp_Explorer it(shapes[i]->occt(), TopAbs_SOLID); it.More(); it.Next()) {
      builder.Add(compound, it.Current());
    }
  }
  return compound;
}

std::vector<const Shape*> pointers(const std::vector<ShapePtr>& shapes) {
  std::vector<const Shape*> out;
  for (const ShapePtr& shape : shapes) {
    out.push_back(shape.get());
  }
  return out;
}

// Whether each input's volume lies in the union, by OCCT's classifier
// (its booleans got the reported design's coincident rods wrong: an empty
// common, a general fuse that lost a piece): the input lies inside the
// union (detail::lies_inside: its inside points, vertices, points along
// its edges and across its faces), and of up to 500 points inside it,
// drawn over its box (a fixed sequence, at most 20 000 draws: a thin
// rod along a diagonal fills a hundredth of its box), none lies outside
// every solid of the union (points within 1e-3 mm of a boundary count as
// either). Each solid is classified on its own: a union of solids that
// touch (the reported design's gives eight) has faces two solids bound,
// which a classifier of the whole compound counts as one crossing.
void check_inputs_held(const Shape& joined, const std::vector<const Shape*>& inputs) {
  std::vector<std::unique_ptr<BRepClass3d_SolidClassifier>> in_union;
  for (TopExp_Explorer it(joined.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    in_union.push_back(std::make_unique<BRepClass3d_SolidClassifier>(it.Current()));
  }
  const auto outside_union = [&in_union](const gp_Pnt& point) {
    for (const std::unique_ptr<BRepClass3d_SolidClassifier>& solid : in_union) {
      solid->Perform(point, 1e-3);
      if (solid->State() != TopAbs_OUT) {
        return false;
      }
    }
    return true;
  };
  int short_of = 0;
  for (std::size_t i = 0; i < inputs.size(); ++i) {
    const bool inside = detail::lies_inside(*inputs[i], joined);
    BRepClass3d_SolidClassifier in_input(inputs[i]->occt());
    Bnd_Box box;
    BRepBndLib::AddOptimal(inputs[i]->occt(), box, false, false);
    double x0 = 0.0;
    double y0 = 0.0;
    double z0 = 0.0;
    double x1 = 0.0;
    double y1 = 0.0;
    double z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    unsigned state = 12345u;
    const auto next = [&state] {
      state = state * 1664525u + 1013904223u;
      return static_cast<double>(state >> 8) / 16777216.0;
    };
    int outside = 0;
    int sampled = 0;
    for (int k = 0; k < 20000 && sampled < 500; ++k) {
      const gp_Pnt point(x0 + (x1 - x0) * next(), y0 + (y1 - y0) * next(), z0 + (z1 - z0) * next());
      in_input.Perform(point, 1e-3);
      if (in_input.State() != TopAbs_IN) {
        continue;
      }
      ++sampled;
      outside += outside_union(point) ? 1 : 0;
    }
    if (!inside || outside != 0 || sampled == 0) {
      std::fprintf(stderr, "  input %zu: inside %d, %d of %d sampled points outside the union\n", i, inside ? 1 : 0,
                   outside, sampled);
      ++short_of;
    }
  }
  CHECK(short_of == 0);
}

void test_points_inside_solids() {
  // A box, a thin plate on it, a rod and a ring apart: points found in
  // each, inside it.
  std::vector<ShapePtr> shapes;
  shapes.push_back(box(0, 0, 0, 0, 10, 10, 10));
  shapes.push_back(box(1, 0, 0, 10, 10, 10, 0.01));
  shapes.push_back(body(BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(30, 0, 0), gp_Dir(1, 0, 0)), 1.5, 170).Shape(), 2));
  shapes.push_back(body(BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 211.5, 2.25).Shape(), 3));
  const std::vector<detail::InsidePoints> points = detail::points_inside(pointers(shapes));
  CHECK(points.size() == shapes.size());
  for (const detail::InsidePoints& solid : points) {
    CHECK(!solid.points.empty());
    BRepClass3d_SolidClassifier classifier(shapes[solid.shape]->occt());
    for (const gp_Pnt& point : solid.points) {
      classifier.Perform(point, 1e-7);
      CHECK(classifier.State() == TopAbs_IN);
    }
  }
  // Each shape holds its own points; the others' lie outside it.
  for (std::size_t i = 0; i < shapes.size(); ++i) {
    std::vector<std::size_t> others;
    for (std::size_t k = 0; k < shapes.size(); ++k) {
      if (k != i) {
        others.push_back(k);
      }
    }
    CHECK(detail::missing_inputs(shapes[i]->occt(), points, 1e-7) == others);
  }
}

void test_candidate_missing_inputs() {
  // Boxes that meet only along edges, as the reported design's triangles
  // meet: the second on the first's corner edge, the third on the
  // second's; a thin plate on the first; a rod, a quarter of it in the
  // third box near its corner, the rest out of it.
  std::vector<ShapePtr> shapes;
  shapes.push_back(box(0, 0, 0, 0, 10, 10, 10));
  shapes.push_back(box(1, 10, 10, 0, 10, 10, 10));
  shapes.push_back(box(2, 20, 0, 0, 10, 10, 10));
  shapes.push_back(box(3, 0, 0, 10, 10, 10, 0.05));
  shapes.push_back(body(BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(25, 1, 9), gp_Dir(1, 0, 0)), 0.75, 20).Shape(), 4));
  const std::vector<const Shape*> inputs = pointers(shapes);
  const std::vector<detail::InsidePoints> points = detail::points_inside(inputs);
  // Candidates that miss one or several of them, as OCCT's union of the
  // reported design missed bodies without a warning.
  CHECK((detail::missing_inputs(candidate(shapes, {0, 1, 3, 4}), points, 1e-7) == std::vector<std::size_t>{2}));
  CHECK((detail::missing_inputs(candidate(shapes, {0, 2, 4}), points, 1e-7) == std::vector<std::size_t>{1, 3}));
  CHECK((detail::missing_inputs(candidate(shapes, {0, 1, 2, 3}), points, 1e-7) == std::vector<std::size_t>{4}));
  CHECK((detail::missing_inputs(TopoDS_Compound(), points, 1e-7) == std::vector<std::size_t>{0, 1, 2, 3, 4}));
  CHECK(detail::missing_inputs(candidate(shapes, {0, 1, 2, 3, 4}), points, 1e-7).empty());
  // The union holds them all, and is what it was: the boxes, the plate on
  // the first, the rod's 15 mm out of the third.
  const ShapePtr joined = mitcad::geometry::unite(inputs);
  CHECK(detail::missing_inputs(joined->occt(), points, 1e-7).empty());
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  CHECK_NEAR_TOL(volume_of(joined->occt()), 3000.0 + 5.0 + kPi * 0.75 * 0.75 * 15.0, 1e-6);
  check_inputs_held(*joined, inputs);
  std::printf("  union of boxes meeting along edges: %d solids\n", solid_count(joined->occt()));
}

void test_contained_inputs() {
  // A block, a small block inside it, a block overlapping it, and a copy
  // of it: the first (inside its copy) and the small one are left out, the
  // copy, which then has nothing left to lie in, and the overlapping one
  // stay.
  std::vector<ShapePtr> shapes;
  shapes.push_back(box(0, 0, 0, 0, 10, 10, 10));
  shapes.push_back(box(1, 2, 2, 2, 2, 2, 2));
  shapes.push_back(box(2, 8, 0, 0, 4, 10, 10));
  shapes.push_back(box(3, 0, 0, 0, 10, 10, 10));
  const std::vector<const Shape*> inputs = pointers(shapes);
  CHECK(detail::lies_inside(*shapes[1], *shapes[0]));
  CHECK(!detail::lies_inside(*shapes[2], *shapes[0]));
  CHECK(!detail::lies_inside(*shapes[0], *shapes[1]));
  CHECK(!detail::lies_inside(*shapes[1], *shapes[2]));
  CHECK(detail::lies_inside(*shapes[0], *shapes[3]));
  CHECK((detail::contained_inputs(inputs) == std::vector<std::size_t>{0, 1}));
  const ShapePtr joined = mitcad::geometry::unite(inputs);
  CHECK(BRepCheck_Analyzer(joined->occt()).IsValid());
  CHECK_NEAR_TOL(volume_of(joined->occt()), 1200.0, 1e-6);
  check_inputs_held(*joined, inputs);
  // A bare rod inside a body of the same rod with a thin fin, as the
  // reported design's rods lie in its finned rods.
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)), 1.5, 50).Shape();
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> arguments;
  NCollection_List<TopoDS_Shape> tools;
  arguments.Append(cylinder);
  tools.Append(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, -0.5), 50, 20, 1).Shape());
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.Build();
  CHECK(fuse.IsDone() && solid_count(fuse.Shape()) == 1);
  const ShapePtr finned = body(fuse.Shape(), 4);
  const ShapePtr rod = body(cylinder, 5);
  CHECK(detail::lies_inside(*rod, *finned));
  CHECK(!detail::lies_inside(*finned, *rod));
  CHECK((detail::contained_inputs({rod.get(), finned.get()}) == std::vector<std::size_t>{0}));
  CHECK((detail::contained_inputs({finned.get(), rod.get()}) == std::vector<std::size_t>{1}));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(join_holds_inputs) {
  test::guarded("test_points_inside_solids", test::test_points_inside_solids);
  test::guarded("test_candidate_missing_inputs", test::test_candidate_missing_inputs);
  test::guarded("test_contained_inputs", test::test_contained_inputs);
  if (test::failures != 0) {
    std::printf("%d check(s) failed\n", test::failures);
  }
  return test::failures == 0 ? 0 : 1;
}
