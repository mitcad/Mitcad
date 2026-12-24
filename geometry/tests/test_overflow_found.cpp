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
//   kept for the next search in the same box, which finds the same.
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

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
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
  // (Each edge at a corner apart or not: one edge, so one box.)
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
  CHECK(parts.kept >= 1);
  // The walls are looked for in a larger box: a part of its own.
  const std::optional<detail::Cutouts> walls =
      detail::fill_overflow(*body, owner, 2.0, 1.0, true, false, nullptr, false, false, true, nullptr, &parts);
  CHECK(!walls);
  CHECK(parts.parts.size() == 2);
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
  test::guarded("pieces apart", test::test_pieces_apart);
  test::guarded("measured once", test::test_measured_once);
  test::guarded("free-form words", test::test_freeform_words);
  if (test::failures == 0) {
    std::puts("test_overflow_found: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
