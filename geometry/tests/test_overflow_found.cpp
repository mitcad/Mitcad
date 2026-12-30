// SPDX-License-Identifier: MIT
// What the search past the narrow faces reports (detail::fill_overflow's
// OverflowFound, mitcad#4855), which the tries past the narrow faces use to
// leave out a try that cannot find anything. On a stepped block (20 x 20,
// 10 high at x 19..20, 5 high elsewhere; its top face 1 mm wide beside the
// edge along y at x 20, z 10):
// - a bevel 2 wide runs past the top face's far edge: the face counts as
//   narrow and the space past it (outside the step, under the top's plane)
//   is filled;
// - with the walls and the spaces past the far edges known empty, only the
//   walls are looked for: there are none (nothing rises above the top), so
//   nothing is found, and the spaces were not looked for;
// - the part of the body cut out round the regions (detail::OverflowParts) is
//   kept for the next search in a box it holds, which finds the same;
// - with a round boss on the lower step, no wall is looked for past the top
//   where the boss ends under the top's plane; where it stands past it, but
//   not at the far edge, the walls clipped at the edge's ends are left out;
// - two bodies are the same for a build (detail::same_in_order) where they
//   are made alike and named alike, not where one is a little longer or
//   named otherwise;
// - a region looked in before, by a try that differs in something else, is not
//   cut out of the body again, and fills the same (mitcad#6440).
// - between two round posts at the edge's ends, only the side of each post
//   that holds the edge is made, and with each edge at a corner apart the same
//   space is filled (mitcad#7571);
// - a box that holds the whole body has the whole body as its part.
// On a base with a wall rising past the strip's far edge out of the box the
// walls are looked for in, so that the body falls apart with the wall taken
// away: the piece above goes back with the wall where the strip's plane parts
// it from the base; where it hangs down past that plane beside the base it
// cannot, which is told before the faces are joined.
// The words with the free-form cause, from the one search, are those of the
// search made with that cause: on the block as it is (planes: the cause gives
// way) and with its faces as B-spline surfaces.

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Curve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "../src/cutouts.hpp"
#include "../src/history.hpp"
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

// A profile (x, z) in the plane y = 0, swept `length` along y.
TopoDS_Shape swept(std::initializer_list<std::pair<double, double>> points, double length = 20.0) {
  BRepBuilderAPI_MakePolygon profile;
  for (const std::pair<double, double>& p : points) {
    profile.Add(gp_Pnt(p.first, 0, p.second));
  }
  profile.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile.Wire()).Face(), gp_Vec(0, length, 0)).Shape();
}

// The step's profile.
TopoDS_Shape stepped_block(double length = 20.0) {
  return swept({{0, 0}, {20, 0}, {20, 10}, {19, 10}, {19, 5}, {0, 5}}, length);
}

// A base 20 x 20 x 10 with a wall 2 thick on it (x 17..19) up to z 30: a
// strip 1 wide is left beside the edge along y at x 20, z 10.
TopoDS_Shape walled_base() {
  return swept({{0, 0}, {20, 0}, {20, 10}, {19, 10}, {19, 30}, {17, 30}, {17, 10}, {0, 10}});
}

// The same with the wall's top going on over the base and down beside it to
// z 5, under the strip's plane.
TopoDS_Shape hooked_base() {
  return swept({{0, 0}, {20, 0}, {20, 10}, {19, 10}, {19, 30}, {-10, 30}, {-10, 5}, {-5, 5}, {-5, 25}, {17, 25},
                {17, 10}, {0, 10}});
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return std::abs(props.Mass());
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

// The edge along y at x 20, z 10 picked.
std::vector<int> strip_edge(const Shape& body) {
  std::vector<int> owner(static_cast<std::size_t>(body.edge_count()), -1);
  const int edge = edge_with_middle_at(body, gp_Pnt(20, 10, 10));
  CHECK(edge >= 0);
  if (edge >= 0) {
    owner[static_cast<std::size_t>(edge)] = 0;
  }
  return owner;
}

void test_parts_kept() {
  const ShapePtr body = named(stepped_block());
  const std::vector<int> owner = strip_edge(*body);
  const std::optional<detail::Cutouts> alone = detail::fill_overflow(*body, owner, 2.0, 1.0, false);
  CHECK(alone.has_value());
  detail::OverflowParts parts;
  // (Each edge at a corner apart or not: one edge, so one box. The second
  // search takes the region the first one cut, mitcad#6440, and so asks for
  // no part.)
  for (const bool at_corners : {false, true}) {
    const std::optional<detail::Cutouts> found =
        detail::fill_overflow(*body, owner, 2.0, 1.0, false, at_corners, nullptr, false, false, false, nullptr, &parts);
    CHECK(found.has_value());
    CHECK(parts.parts.size() == 1);
    CHECK(parts.kept == parts.asked - 1);
    if (alone && found) {
      CHECK(std::abs(volume_of(found->body->occt()) - volume_of(alone->body->occt())) < 1e-6);
      CHECK(std::abs(volume_of(found->recut) - volume_of(alone->recut)) < 1e-6);
    }
  }
  CHECK(parts.regions_kept >= 1);
  // A little less reach: other regions, in a box the part holds.
  const std::optional<detail::Cutouts> less_alone = detail::fill_overflow(*body, owner, 1.9, 1.0, false);
  const int kept = parts.kept;
  const std::optional<detail::Cutouts> less =
      detail::fill_overflow(*body, owner, 1.9, 1.0, false, false, nullptr, false, false, false, nullptr, &parts);
  CHECK(less_alone.has_value() && less.has_value());
  CHECK(parts.parts.size() == 1);
  CHECK(parts.kept == kept + 1);
  if (less_alone && less) {
    CHECK(std::abs(volume_of(less->body->occt()) - volume_of(less_alone->body->occt())) < 1e-6);
    CHECK(std::abs(volume_of(less->recut) - volume_of(less_alone->recut)) < 1e-6);
  }
  // The walls are looked for in a larger box: a part of its own.
  const std::optional<detail::Cutouts> walls =
      detail::fill_overflow(*body, owner, 2.0, 1.0, true, false, nullptr, false, false, true, nullptr, &parts);
  CHECK(!walls);
  CHECK(parts.parts.size() == 2);
}

// The space past the step's top within the bevel's box, 1.5 wide (2.5 from
// the edge, 1 of it the top), 2.5 deep and as long as the block: the body
// filled is that much larger, and what is cut out again is that space.
void check_step_filled(const std::optional<detail::Cutouts>& found) {
  CHECK(found.has_value());
  if (found) {
    CHECK(std::abs(volume_of(found->body->occt()) - (2100.0 + 75.0)) < 1e-2);
    CHECK(std::abs(volume_of(found->recut) - 75.0) < 1e-2);
    CHECK(found->rising.empty());
  }
}

// What cannot be there is not looked for (mitcad#6557): a round boss of
// radius 1 on the lower step, 1 off the top's far edge.
void test_left_out() {
  const auto with_boss = [](double height) {
    const TopoDS_Shape boss =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(17, 10, 4), gp_Dir(0, 0, 1)), 1.0, height + 1.0).Shape();
    return named(BRepAlgoAPI_Fuse(stepped_block(), boss).Shape());
  };
  const auto walls = [](const Shape& body) {
    detail::OverflowFound found;
    const std::optional<detail::Cutouts> cleared = detail::fill_overflow(
        body, strip_edge(body), 2.0, 1.0, true, false, nullptr, false, false, true, &found);
    CHECK(!cleared);
    CHECK(found.searched);
    CHECK(found.narrow);
    CHECK(!found.regions);
    CHECK(!found.walls);
    return found;
  };
  // Up to z 9, under the top's plane at z 10: no walls at all.
  {
    const detail::OverflowFound found = walls(*with_boss(4.0));
    CHECK(found.walls_left_out == 1);
    CHECK(found.clips_left_out == 0);
  }
  // Up to z 15, past the plane, but not at the far edge: looked for once,
  // not again clipped by all the end faces and by those at the edge.
  {
    const detail::OverflowFound found = walls(*with_boss(10.0));
    CHECK(found.walls_left_out == 0);
    CHECK(found.clips_left_out == 2);
  }
  // A wall at the far edge is taken as before.
  {
    const ShapePtr body = named(walled_base());
    detail::OverflowFound found;
    CHECK(detail::fill_overflow(*body, strip_edge(*body), 2.0, 1.0, true, false, nullptr, false, false, false, &found)
              .has_value());
    CHECK(found.walls);
    CHECK(found.walls_left_out == 0);
    CHECK(found.clips_left_out == 0);
  }
}

// Two posts of radius 3, up to z 20, at the ends of the picked edge, which
// runs from y 3 to 17 between them.
void test_sides_told() {
  TopoDS_Shape shape = stepped_block();
  for (const double y : {0.0, 20.0}) {
    shape = BRepAlgoAPI_Fuse(shape, BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(20, y, 0), gp_Dir(0, 0, 1)), 3.0, 20.0)
                                        .Shape())
                .Shape();
  }
  const ShapePtr body = named(shape);
  const std::vector<int> owner = strip_edge(*body);
  const std::optional<detail::Cutouts> whole = detail::fill_overflow(*body, owner, 2.0, 1.0, false);
  detail::OverflowParts parts;
  const std::optional<detail::Cutouts> apart =
      detail::fill_overflow(*body, owner, 2.0, 1.0, false, true, nullptr, false, false, false, nullptr, &parts);
  CHECK(whole.has_value() && apart.has_value());
  if (whole && apart) {
    CHECK(volume_of(whole->recut) > 1.0);
    CHECK(std::abs(volume_of(apart->body->occt()) - volume_of(whole->body->occt())) < 1e-3);
    CHECK(std::abs(volume_of(apart->recut) - volume_of(whole->recut)) < 1e-3);
  }
  // (The edge lies outside the posts: on their faces' outer side.)
  int posts = 0;
  for (const detail::OverflowParts::Side& side : parts.sides) {
    if (BRepAdaptor_Surface(body->face(side.face), false).GetType() == GeomAbs_Cylinder) {
      ++posts;
      CHECK(side.outer);
    }
  }
  CHECK(posts >= 2);
}

// A reach longer than the block: its part near by is the block itself.
void test_whole_body_near() {
  const ShapePtr body = named(stepped_block());
  detail::OverflowParts parts;
  detail::fill_overflow(*body, strip_edge(*body), 25.0, 1.0, false, false, nullptr, false, false, false, nullptr,
                        &parts);
  CHECK(parts.parts.size() == 1);
  for (const detail::OverflowParts::Part& part : parts.parts) {
    CHECK(std::abs(volume_of(part.part) - 2100.0) < 1e-6);
    CHECK(!part.part.IsPartner(body->occt()));
  }
}

void test_same_in_order() {
  const ShapePtr body = named(stepped_block());
  CHECK(detail::same_in_order(*body, *body));
  CHECK(detail::same_in_order(*body, *detail::working_copy(*body)));
  CHECK(detail::same_in_order(*body, *named(stepped_block())));
  CHECK(!detail::same_in_order(*body, *named(stepped_block(20.001))));
  CHECK(!detail::same_in_order(*body, *named(walled_base())));
  CHECK(!detail::same_in_order(*body, Shape(body->occt())));
}

// The regions kept by what they are made from (OverflowParts::Region,
// mitcad#6440), where the spaces are not taken by the try they come from: a
// try with short ends after one without, and a second search for the walls.
void test_regions_kept() {
  const ShapePtr step = named(stepped_block());
  const std::vector<int> owner = strip_edge(*step);
  for (const bool at_corners : {false, true}) {
    detail::OverflowParts parts;
    const auto search = [&](double contact, bool short_ends) {
      return detail::fill_overflow(*detail::working_copy(*step), owner, contact, 1.0, false, at_corners, nullptr,
                                   false, short_ends, false, nullptr, &parts);
    };
    check_step_filled(search(2.0, false));
    const int asked = parts.regions_asked;
    CHECK(asked >= 1);
    CHECK(parts.regions_kept == 0);
    CHECK(parts.body_volume.has_value() && std::abs(*parts.body_volume - 2100.0) < 1e-6);
    CHECK(static_cast<int>(parts.face_boxes.size()) == step->face_count());
    check_step_filled(search(2.0, true));
    CHECK(parts.spaces_kept == 0);
    CHECK(parts.regions_asked == 2 * asked);
    CHECK(parts.regions_kept == asked);
    // (Another reach: looked in anew.)
    CHECK(search(1.9, false).has_value());
    CHECK(parts.regions_kept == asked);
  }
  // The wall taken from the region kept: the same base left, the same piece
  // apart.
  const ShapePtr base = named(walled_base());
  detail::OverflowParts parts;
  int kept = 0;
  for (const bool again : {false, true}) {
    detail::OverflowFound found;
    const std::optional<detail::Cutouts> cleared =
        detail::fill_overflow(*detail::working_copy(*base), strip_edge(*base), 2.0, 1.0, true, false, nullptr, false,
                              false, false, &found, &parts);
    CHECK(cleared.has_value());
    CHECK(found.apart_taken == 1);
    if (cleared) {
      CHECK(std::abs(volume_of(cleared->body->occt()) - 4000.0) < 1e-6);
      CHECK(!cleared->rising.empty());
    }
    CHECK(!again || parts.regions_kept > kept);
    kept = parts.regions_kept;
    // (The wall continued under the strip by the first search only.)
    CHECK(parts.continued_asked >= 1);
    CHECK(parts.continued_kept == (again ? parts.continued_asked / 2 : 0));
  }
}

void test_pieces_apart() {
  // The piece above the box parted from the base by the strip's plane: it
  // goes back with the wall.
  {
    const ShapePtr body = named(walled_base());
    detail::OverflowFound found;
    const std::optional<detail::Cutouts> cleared = detail::fill_overflow(
        *body, strip_edge(*body), 2.0, 1.0, true, false, nullptr, false, false, false, &found);
    CHECK(cleared.has_value());
    CHECK(found.walls);
    CHECK(found.apart_pieces == 1);
    CHECK(found.apart_taken == 1);
    if (cleared) {
      CHECK(std::abs(volume_of(cleared->body->occt()) - 4000.0) < 1e-6);
    }
  }
  // The piece hanging down past that plane: refused, the faces not joined.
  {
    const ShapePtr body = named(hooked_base());
    CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
    detail::OverflowFound found;
    const std::optional<detail::Cutouts> cleared = detail::fill_overflow(
        *body, strip_edge(*body), 2.0, 1.0, true, false, nullptr, false, false, false, &found);
    CHECK(!cleared);
    CHECK(found.searched);
    CHECK(found.regions);
    CHECK(found.walls);
    CHECK(!found.edges_split);
    CHECK(found.apart_pieces == 1);
    CHECK(found.apart_across_face == 1);
    CHECK(found.apart_taken == 0);
    CHECK(found.filled_solids == 2);
    CHECK(!(found.seconds_joined > 0.0));
  }
}

void test_freeform_words() {
  const TopoDS_Shape plain = stepped_block();
  const TopoDS_Shape splines = BRepBuilderAPI_NurbsConvert(plain, true).Shape();
  for (const TopoDS_Shape& shape : {plain, splines}) {
    const ShapePtr body = named(shape);
    const int edge = edge_with_middle_at(*body, gp_Pnt(20, 10, 10));
    CHECK(edge >= 0);
    if (edge < 0) {
      return;
    }
    std::vector<int> owner(static_cast<std::size_t>(body->edge_count()), -1);
    owner[static_cast<std::size_t>(edge)] = 0;
    std::string words = "left";
    const std::string without =
        detail::overflow_failure(*body, owner, 2.0, "fillet", nullptr, nullptr, nullptr, &words);
    CHECK(!without.empty());
    CHECK(words == detail::overflow_failure(*body, owner, 2.0, "fillet", nullptr, detail::kFreeformCause));
    CHECK((words == without) == shape.IsSame(plain));
    // (None where no face is narrow.)
    CHECK(detail::overflow_failure(*body, owner, 0.5, "fillet", nullptr, nullptr, nullptr, &words).empty());
    CHECK(words.empty());
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(overflow_found) {
  test::guarded("parts kept", test::test_parts_kept);
  test::guarded("left out", test::test_left_out);
  test::guarded("sides told", test::test_sides_told);
  test::guarded("whole body near", test::test_whole_body_near);
  test::guarded("same in order", test::test_same_in_order);
  test::guarded("regions kept", test::test_regions_kept);
  test::guarded("pieces apart", test::test_pieces_apart);
  test::guarded("free-form words", test::test_freeform_words);
  if (test::failures == 0) {
    std::puts("test_overflow_found: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
