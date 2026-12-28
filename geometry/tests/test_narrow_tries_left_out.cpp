// SPDX-License-Identifier: MIT
// The fillet's tries past the narrow faces that would build again what a
// try before them built and that failed (mitcad#5445: a rounding of 34
// edges past 21 narrow faces took 87 s, two thirds of it in such repeats
// before the 0.1 % smaller retry built it):
// - a try with walls whose search took no wall fills the very body the try
//   without walls fills (detail::OverflowFound::walls false), so the
//   rounding on it is left out; where a wall rises past the narrow face's
//   far edge, the search takes it (walls true) and the try runs;
// - of groups of edges whose roundings cannot meet, the only one with a
//   face beside it that counts as narrow (detail::lone_narrow_group) does
//   not run its way past the narrow faces again: the build of all the
//   edges at once ran it. Where two groups have such faces, or none has,
//   no group is singled out (mitcad#2165's groups each take a face away);
// - with edges whose roundings only touch in groups of their own, every
//   group with such a face beside it (detail::narrow_groups, mitcad#6216).
// On stepped blocks 20 x 20 (y 0..20), their profiles in the plane y = 0:
// - one step: 10 high at x 19..20, 5 high elsewhere; its top face 1 wide
//   beside the edge along y at x 20, z 10;
// - the same with a wall at x 17..19 rising to 12 past that top face's far
//   edge;
// - two steps: 10 high at x 0..1 and x 19..20, 5 high between.

#include <cmath>
#include <cstdio>
#include <memory>
#include <optional>
#include <string>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Curve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "../src/cutouts.hpp"
#include "../src/dressup_groups.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

ShapePtr named(const TopoDS_Shape& body) {
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

// A profile in the plane y = 0 through `points` (x, z), swept 20 along y.
TopoDS_Shape profile_block(const std::vector<std::pair<double, double>>& points) {
  BRepBuilderAPI_MakePolygon profile;
  for (const auto& [x, z] : points) {
    profile.Add(gp_Pnt(x, 0, z));
  }
  profile.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile.Wire()).Face(), gp_Vec(0, 20, 0)).Shape();
}

TopoDS_Shape one_step() {
  return profile_block({{0, 0}, {20, 0}, {20, 10}, {19, 10}, {19, 5}, {0, 5}});
}

TopoDS_Shape step_with_wall() {
  return profile_block({{0, 0}, {20, 0}, {20, 10}, {19, 10}, {19, 12}, {17, 12}, {17, 5}, {0, 5}});
}

TopoDS_Shape two_steps() {
  return profile_block({{0, 0}, {20, 0}, {20, 10}, {19, 10}, {19, 5}, {1, 5}, {1, 10}, {0, 10}});
}

int edge_with_middle_at(const Shape& body, const gp_Pnt& at) {
  int found = -1;
  for (int i = 0; i < body.edge_count(); ++i) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(i));
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    if (!curve.IsNull() && curve->Value(0.5 * (first + last)).Distance(at) < 1e-6) {
      CHECK(found < 0);
      found = i;
    }
  }
  return found;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

int faces_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    ++count;
  }
  return count;
}

// The try with walls on the one step: no wall rises past the top face's far
// edge, so its search takes nothing and it fills the body the try without
// walls fills. With the wall, the search takes it.
void test_walls_taken() {
  const ShapePtr body = named(one_step());
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const int edge = edge_with_middle_at(*body, gp_Pnt(20, 10, 10));
  CHECK(edge >= 0);
  if (edge < 0) {
    return;
  }
  std::vector<int> owner(static_cast<std::size_t>(body->edge_count()), -1);
  owner[static_cast<std::size_t>(edge)] = 0;

  detail::OverflowFound without;
  const std::optional<detail::Cutouts> plain =
      detail::fill_overflow(*body, owner, 2.0, 1.0, false, false, nullptr, false, false, false, &without);
  CHECK(plain.has_value());
  CHECK(without.searched);
  CHECK(without.regions);

  detail::OverflowFound with;
  const std::optional<detail::Cutouts> walled =
      detail::fill_overflow(*body, owner, 2.0, 1.0, true, false, nullptr, false, false, false, &with);
  CHECK(walled.has_value());
  CHECK(with.searched);
  CHECK(!with.nothing_past);
  CHECK(with.regions);
  // (Nothing taken by the walls' search: the try is left out.)
  CHECK(!with.walls);
  if (plain && walled) {
    CHECK(walled->rising.empty());
    CHECK(faces_of(walled->body->occt()) == faces_of(plain->body->occt()));
    CHECK(std::abs(volume_of(walled->body->occt()) - volume_of(plain->body->occt())) < 1e-6);
  }

  // A wall rising past the far edge: the search with walls takes it.
  const ShapePtr wall = named(step_with_wall());
  CHECK(BRepCheck_Analyzer(wall->occt()).IsValid());
  const int wall_edge = edge_with_middle_at(*wall, gp_Pnt(20, 10, 10));
  CHECK(wall_edge >= 0);
  if (wall_edge < 0) {
    return;
  }
  std::vector<int> wall_owner(static_cast<std::size_t>(wall->edge_count()), -1);
  wall_owner[static_cast<std::size_t>(wall_edge)] = 0;
  detail::OverflowFound past_wall;
  detail::fill_overflow(*wall, wall_owner, 2.0, 1.0, true, false, nullptr, false, false, false, &past_wall);
  CHECK(past_wall.searched);
  CHECK(past_wall.narrow);
  CHECK(past_wall.walls);

  // A search without walls never says it took one.
  detail::OverflowFound no_walls;
  detail::fill_overflow(*wall, wall_owner, 2.0, 1.0, false, false, nullptr, false, false, false, &no_walls);
  CHECK(no_walls.searched);
  CHECK(!no_walls.walls);
}

// The group beside the narrow top face is the only one where the other
// group's edge (the block's bottom edge along y at x 0) has none beside it,
// in either order; with a narrow face beside each group, or beside none,
// no group is singled out.
void test_lone_narrow_group() {
  const ShapePtr body = named(one_step());
  const int top = edge_with_middle_at(*body, gp_Pnt(20, 10, 10));
  const int bottom = edge_with_middle_at(*body, gp_Pnt(0, 10, 0));
  CHECK(top >= 0);
  CHECK(bottom >= 0);
  if (top < 0 || bottom < 0) {
    return;
  }
  std::vector<int> owner(static_cast<std::size_t>(body->edge_count()), -1);
  owner[static_cast<std::size_t>(top)] = 0;
  owner[static_cast<std::size_t>(bottom)] = 0;
  CHECK(detail::lone_narrow_group(*body, owner, {{top}, {bottom}}, 2.0) == 0);
  CHECK(detail::lone_narrow_group(*body, owner, {{bottom}, {top}}, 2.0) == 1);
  // (A rounding narrower than the top face: no face counts.)
  CHECK(detail::lone_narrow_group(*body, owner, {{top}, {bottom}}, 0.5) == -1);
  CHECK(detail::lone_narrow_group(*body, owner, {{bottom}}, 2.0) == -1);
  CHECK((detail::narrow_groups(*body, owner, {{top}, {bottom}}, 2.0) == std::vector<bool>{true, false}));
  CHECK((detail::narrow_groups(*body, owner, {{bottom}, {top}}, 2.0) == std::vector<bool>{false, true}));
  CHECK((detail::narrow_groups(*body, owner, {{top}, {bottom}}, 0.5) == std::vector<bool>{false, false}));

  const ShapePtr both = named(two_steps());
  CHECK(BRepCheck_Analyzer(both->occt()).IsValid());
  const int right = edge_with_middle_at(*both, gp_Pnt(20, 10, 10));
  const int left = edge_with_middle_at(*both, gp_Pnt(0, 10, 10));
  CHECK(right >= 0);
  CHECK(left >= 0);
  if (right < 0 || left < 0) {
    return;
  }
  std::vector<int> pair(static_cast<std::size_t>(both->edge_count()), -1);
  pair[static_cast<std::size_t>(right)] = 0;
  pair[static_cast<std::size_t>(left)] = 0;
  CHECK(detail::lone_narrow_group(*both, pair, {{right}, {left}}, 2.0) == -1);
  CHECK(detail::lone_narrow_group(*both, pair, {{right}}, 2.0) == 0);
  CHECK((detail::narrow_groups(*both, pair, {{right}, {left}}, 2.0) == std::vector<bool>{true, true}));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(narrow_tries_left_out) {
  test::guarded("walls taken", test::test_walls_taken);
  test::guarded("lone narrow group", test::test_lone_narrow_group);
  if (test::failures == 0) {
    std::puts("test_narrow_tries_left_out: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
