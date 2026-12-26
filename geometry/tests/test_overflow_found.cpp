// SPDX-License-Identifier: MIT
// What the search past the narrow faces reports (detail::fill_overflow's
// OverflowFound, mitcad#4855), which the tries past the narrow faces use to
// leave out a try that cannot find anything. On a stepped block (20 x 20,
// 10 high at x 19..20, 5 high elsewhere; its top face 1 mm wide beside the
// edge along y at x 20, z 10):
// - a bevel 0.5 wide has no narrow face beside it: the search runs to its
//   end, no face counts, nothing is found;
// - a bevel 2 wide runs past the top face's far edge: the face counts as
//   narrow and the space past it (outside the step, under the top's plane)
//   is filled;
// - with the walls and the spaces past the far edges known empty, only the
//   walls are looked for: there are none (nothing rises above the top), so
//   nothing is found, and the spaces were not looked for;
// - the part of the body cut out round the regions (detail::OverflowParts) is
//   kept for the next search in a box it holds, which finds the same;
// - a try with walls after one without takes the spaces that one found, and
//   fills the same (mitcad#6557). On a nose, narrow on both sides of its
//   edge, both faces take the same clip at the edge's ends, each end face's
//   side made once and never the wrong one;
// - with a round boss on the lower step, no wall is looked for past the top
//   where the boss ends under the top's plane; where it stands past it, but
//   not at the far edge, the walls clipped at the edge's ends are left out;
// - two bodies are the same for a build (detail::same_in_order) where they
//   are made alike and named alike, not where one is a little longer or
//   named otherwise;
// - a region looked in before, by a try that differs in something else, is not
//   cut out of the body again, and fills the same (mitcad#6440).
// On a base with a wall rising past the strip's far edge out of the box the
// walls are looked for in, so that the body falls apart with the wall taken
// away: the piece above goes back with the wall where the strip's plane parts
// it from the base; where it hangs down past that plane beside the base it
// cannot, which is told before the faces are joined.
// On a like block 24 long, how many far edges are measured (mitcad#6377):
// one, the top face's other long edge, for the first try; none for the tries
// after it (with walls, at the corners, on a copy, at another size) nor for
// the refusal's words; the side's bottom edge, 10 mm away, never. The words
// with the free-form cause, from the one search, are those of the search
// made with that cause: on the block as it is (planes: the cause gives way)
// and with its faces as B-spline surfaces.

#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>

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

void test_search_reports() {
  const ShapePtr body = named(stepped_block());
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const int edge = edge_with_middle_at(*body, gp_Pnt(20, 10, 10));
  CHECK(edge >= 0);
  if (edge < 0) {
    return;
  }
  std::vector<int> owner(static_cast<std::size_t>(body->edge_count()), -1);
  owner[static_cast<std::size_t>(edge)] = 0;

  // Narrower than the top face: no face counts.
  {
    detail::OverflowFound found;
    found.faces = false; // (set again by the search)
    const std::optional<detail::Cutouts> cleared =
        detail::fill_overflow(*body, owner, 0.5, 1.0, false, false, nullptr, false, false, false, &found);
    CHECK(!cleared);
    CHECK(found.searched);
    CHECK(!found.faces);
    CHECK(!found.narrow);
    CHECK(found.nothing_past);
    CHECK(!found.regions);
  }

  // Wider than the top face: it counts as narrow, the space past it is
  // filled.
  {
    detail::OverflowFound found;
    const std::optional<detail::Cutouts> cleared =
        detail::fill_overflow(*body, owner, 2.0, 1.0, false, false, nullptr, false, false, false, &found);
    CHECK(cleared.has_value());
    CHECK(found.searched);
    CHECK(found.faces);
    CHECK(found.narrow);
    CHECK(!found.nothing_past);
    CHECK(found.regions);
    // (The edge stays whole in the body filled: nothing to tell.)
    CHECK(!found.edges_split);
  }

  // With the walls, the spaces past the far edges known empty: only walls
  // are looked for, and there are none.
  {
    detail::OverflowFound found;
    const std::optional<detail::Cutouts> cleared =
        detail::fill_overflow(*body, owner, 2.0, 1.0, true, false, nullptr, false, false, true, &found);
    CHECK(!cleared);
    CHECK(found.searched);
    CHECK(found.faces);
    CHECK(found.narrow);
    CHECK(found.nothing_past);
    CHECK(!found.regions);
    // (The whole block lies under the top's plane.)
    CHECK(found.walls_left_out == 1);
  }

  // With the walls and the spaces looked for: filled as without walls.
  {
    detail::OverflowFound found;
    const std::optional<detail::Cutouts> cleared =
        detail::fill_overflow(*body, owner, 2.0, 1.0, true, false, nullptr, false, false, false, &found);
    CHECK(cleared.has_value());
    CHECK(found.searched);
    CHECK(!found.nothing_past);
    CHECK(found.regions);
  }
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

// What a try with walls takes from the try without them before it
// (OverflowParts::Spaces, mitcad#6557).
void test_spaces_kept() {
  const ShapePtr body = named(stepped_block());
  const std::vector<int> owner = strip_edge(*body);
  for (const bool at_corners : {false, true}) {
    detail::OverflowParts parts;
    const auto search = [&](double contact, bool walls) {
      // (On a copy, as each try.)
      return detail::fill_overflow(*detail::working_copy(*body), owner, contact, 1.0, walls, at_corners, nullptr,
                                   false, false, false, nullptr, &parts);
    };
    check_step_filled(search(2.0, false));
    const int asked = parts.spaces_asked;
    CHECK(asked >= 1);
    CHECK(parts.spaces_kept == 0);
    check_step_filled(search(2.0, true));
    CHECK(parts.spaces_asked == 2 * asked);
    CHECK(parts.spaces_kept == asked);
    // (Another reach, another box: looked for anew.)
    CHECK(search(1.9, false).has_value());
    CHECK(parts.spaces_kept == asked);
  }
}

// The steps shared by the two faces of an edge at a corner
// (OverflowParts::Side and Clip, mitcad#6557): a nose 1 wide on top and 1
// high at its side, both narrower than the bevel.
void test_clips_kept() {
  const ShapePtr body = named(swept({{0, 0}, {15, 0}, {15, 6}, {20, 9}, {20, 10}, {19, 10}, {12, 5}, {0, 5}}));
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  detail::OverflowParts parts;
  detail::OverflowFound found;
  detail::fill_overflow(*body, strip_edge(*body), 2.0, 1.0, false, true, nullptr, false, false, false, &found,
                        &parts);
  CHECK(found.narrow);
  // (One clip, by the two end faces; one side of each of the four faces.)
  CHECK(parts.clips_asked == 2);
  CHECK(parts.clips_kept == 1);
  CHECK(parts.clips.size() == 1);
  CHECK(parts.sides.size() == 4);
  CHECK(parts.holdings.size() == 2);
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

void test_measured_once() {
  const ShapePtr body = named(stepped_block(24.0));
  const int edge = edge_with_middle_at(*body, gp_Pnt(20, 12, 10));
  CHECK(edge >= 0);
  if (edge < 0) {
    return;
  }
  std::vector<int> owner(static_cast<std::size_t>(body->edge_count()), -1);
  owner[static_cast<std::size_t>(edge)] = 0;
  const auto measured = [&](const Shape& on, double contact, bool walls, bool at_corners) {
    const long before = detail::rim_measures();
    detail::OverflowFound found;
    detail::fill_overflow(on, owner, contact, 1.0, walls, at_corners, nullptr, false, false, false, &found);
    CHECK(found.searched);
    CHECK(found.narrow == (contact > 1.0));
    return detail::rim_measures() - before;
  };
  // (0.5 reaches no far edge: told by the boxes.)
  CHECK(measured(*body, 0.5, false, false) == 0);
  CHECK(measured(*body, 2.0, false, false) == 1);
  CHECK(measured(*body, 2.0, true, false) == 0);
  CHECK(measured(*body, 2.0, false, true) == 0);
  CHECK(measured(*detail::working_copy(*body), 2.0, true, true) == 0);
  CHECK(measured(*detail::working_copy(*body), 3.0, false, false) == 0);
  const long before = detail::rim_measures();
  CHECK(!detail::overflow_failure(*detail::working_copy(*body), owner, 2.0, "fillet").empty());
  CHECK(detail::rim_measures() == before);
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
  test::guarded("search reports", test::test_search_reports);
  test::guarded("parts kept", test::test_parts_kept);
  test::guarded("spaces kept", test::test_spaces_kept);
  test::guarded("clips kept", test::test_clips_kept);
  test::guarded("left out", test::test_left_out);
  test::guarded("same in order", test::test_same_in_order);
  test::guarded("regions kept", test::test_regions_kept);
  test::guarded("pieces apart", test::test_pieces_apart);
  test::guarded("measured once", test::test_measured_once);
  test::guarded("free-form words", test::test_freeform_words);
  if (test::failures == 0) {
    std::puts("test_overflow_found: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
