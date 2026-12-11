// SPDX-License-Identifier: MIT
// A union that lost a body says which (mitcad#4219, MitCad Cloud #1559): a
// Combine Join of a small block with a hole, set into a pocket on the rim
// of a hemisphere shell (a mirrored copy of another such block), failed
// with "the union lost material of the shapes it joins", which did not
// tell the reporter which body to move.
//
// detail::lost_inputs_error: the error of a union of shapes that lost some
// of them keeps the message for the person, places a point inside each lost
// shape and lists the lost inputs, counted from 0, after
// detail::kLostInputs in its detail (read by the model's
// KernelError::union_lost_inputs); without a lost shape it is the message
// as it is.
//
// The reported layout rebuilt from the report's pictures (the design was
// not attached): a hemisphere shell (radius 50, wall 12, the rim on z = 0)
// with a pocket on each side of its rim, cut by a block with a through
// hole (so a pin of the shell stands in the block's hole) and by the
// block's mirror image across x = 0; the block's top lies on the rim's
// plane, its sides and floor on the pocket's. The shell is joined with the
// block, and the result with the mirrored block, as the reporter joined
// them one by one: each union is one valid solid holding both bodies (their
// volumes add up; a point inside each lies in it). Where one fails, what
// OCCT's own unions, exact and with the fuzzy values the union tries, lost
// is printed.

#include <algorithm>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "../src/union_groups.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/user_error.hpp"

using namespace mitcad::geometry;

namespace {

constexpr const char* kLost = "the union lost material of the shapes it joins";

// The shape with each face named `<prefix>:f<k>`.
ShapePtr named(const TopoDS_Shape& solid, const std::string& prefix) {
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {prefix + ":f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(solid, names);
}

TopoDS_Shape cut(const TopoDS_Shape& from, const TopoDS_Shape& by) {
  BRepAlgoAPI_Cut cutter(from, by);
  CHECK(cutter.IsDone());
  return cutter.Shape();
}

int solids(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

void test_the_error_lists_the_lost_inputs_with_points_inside() {
  const ShapePtr first = named(BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), 10.0, 10.0, 10.0).Shape(), "A");
  const ShapePtr second = named(BRepPrimAPI_MakeBox(gp_Pnt(20.0, 0.0, 0.0), 10.0, 10.0, 10.0).Shape(), "B");
  const std::vector<const Shape*> shapes = {first.get(), second.get()};

  const std::string text = detail::lost_inputs_error(shapes, {1}, kLost);
  // The message first, as a person reads it; then the placed line.
  CHECK(text.rfind(std::string(kLost) + kPlacedTail, 0) == 0);
  CHECK(text.find(std::string("; ") + detail::kLostInputs + "1\"") != std::string::npos);
  // A point inside the second box (x between 20 and 30), none in the first.
  const std::size_t at = text.find("\"at\":[");
  CHECK(at != std::string::npos);
  if (at != std::string::npos) {
    const double x = std::stod(text.substr(at + 6));
    CHECK(x > 20.0 && x < 30.0);
    CHECK(text.find("\"at\":[", at + 1) == std::string::npos);
  }

  // Both lost: both listed.
  const std::string both = detail::lost_inputs_error(shapes, {0, 1}, kLost);
  CHECK(both.find(std::string(detail::kLostInputs) + "0, 1\"") != std::string::npos);

  // None lost (only its volume fell short): the message as it is.
  CHECK(detail::lost_inputs_error(shapes, {}, kLost) == kLost);
}

// What OCCT's own unions of the two lost, exactly and with the fuzzy
// values the union tries (mitcad#4219's reproduction).
void describe_unions(const Shape& shell, const Shape& block) {
  const std::vector<const Shape*> shapes = {&shell, &block};
  const std::vector<detail::InsidePoints> points = detail::points_inside(shapes);
  for (const double fuzzy : {0.0, 1.0e-4, 3.0e-4, 1.0e-3}) {
    BRepAlgoAPI_Fuse fuse;
    NCollection_List<TopoDS_Shape> arguments;
    arguments.Append(shell.occt());
    NCollection_List<TopoDS_Shape> tools;
    tools.Append(block.occt());
    fuse.SetArguments(arguments);
    fuse.SetTools(tools);
    if (fuzzy > 0.0) {
      fuse.SetFuzzyValue(fuzzy);
    }
    fuse.Build();
    if (!fuse.IsDone() || fuse.HasErrors()) {
      std::fprintf(stderr, "  fuzzy %g: the union failed\n", fuzzy);
      continue;
    }
    std::string lost;
    for (const std::size_t i : detail::missing_inputs(fuse.Shape(), points, std::max(1.0e-6, fuzzy))) {
      lost += i == 0 ? " shell" : " block";
    }
    std::fprintf(stderr, "  fuzzy %g: %d solid(s), warnings %s, valid %s, lost:%s\n", fuzzy, solids(fuse.Shape()),
                 fuse.HasWarnings() ? "yes" : "no", BRepCheck_Analyzer(fuse.Shape()).IsValid() ? "yes" : "no",
                 lost.empty() ? " none" : lost.c_str());
  }
}

// The union of the two, checked to be one valid solid holding both.
ShapePtr joined(const Shape& shell, const Shape& block, const char* what) {
  ShapePtr result;
  try {
    result = unite({&shell, &block});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
    describe_unions(shell, block);
    CHECK(false);
    return nullptr;
  }
  CHECK(solids(result->occt()) == 1);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*result), volume(shell) + volume(block), 1.0e-5);
  const std::vector<const Shape*> shapes = {&shell, &block};
  CHECK(detail::missing_inputs(result->occt(), detail::points_inside(shapes), 1.0e-6).empty());
  std::printf("%s: %.6f mm3\n", what, volume(*result));
  return result;
}

void test_blocks_set_into_the_rim_join_one_by_one() {
  // The bottom hemisphere shell, its rim on z = 0 from radius 38 to 50.
  const TopoDS_Shape ball = cut(BRepPrimAPI_MakeSphere(50.0).Shape(), BRepPrimAPI_MakeSphere(38.0).Shape());
  const TopoDS_Shape hemisphere =
      cut(ball, BRepPrimAPI_MakeBox(gp_Pnt(-60.0, -60.0, 0.0), 120.0, 120.0, 60.0).Shape());
  // A block 6 x 8 x 3 mm on the rim, its top on z = 0, with a through
  // hole of radius 1.25 mm.
  const TopoDS_Shape plain = BRepPrimAPI_MakeBox(gp_Pnt(41.0, -4.0, -3.0), 6.0, 8.0, 3.0).Shape();
  const TopoDS_Shape bore =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(44.0, 0.0, -4.0), gp_Dir(0.0, 0.0, 1.0)), 1.25, 5.0).Shape();
  const TopoDS_Shape block = cut(plain, bore);
  // Its mirror image across x = 0, as Mirror makes the set on the other
  // side.
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0)));
  const TopoDS_Shape image = BRepBuilderAPI_Transform(block, mirror, true).Shape();
  // The pockets: the shell cut by both blocks (a pin of the shell stays in
  // each block's hole).
  const TopoDS_Shape pocketed = cut(cut(hemisphere, block), image);
  CHECK(BRepCheck_Analyzer(pocketed).IsValid());

  const ShapePtr shell = named(pocketed, "H");
  const ShapePtr first = named(block, "B1");
  const ShapePtr second = named(image, "B2");
  const ShapePtr once = joined(*shell, *first, "the shell joined with the block");
  if (!once) {
    return;
  }
  joined(*once, *second, "the result joined with the mirrored block");
  // The mirrored block first, too.
  joined(*shell, *second, "the shell joined with the mirrored block");
}

} // namespace

MITCAD_BUNDLED_TEST(union_lost_body) {
  test::guarded("the_error_lists_the_lost_inputs_with_points_inside",
                test_the_error_lists_the_lost_inputs_with_points_inside);
  test::guarded("blocks_set_into_the_rim_join_one_by_one", test_blocks_set_into_the_rim_join_one_by_one);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("a union that lost a body names it; blocks set into a rim join: ok\n");
  return 0;
}
