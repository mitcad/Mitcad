// SPDX-License-Identifier: MIT
// The narrow-face check of a fillet with the reach at each place of an edge
// (mitcad#5447): a rounding reaches r tan(a / 2) along its faces where they
// meet at the angle a between their normals, which changes along an edge
// where a slanted cylinder runs nearly tangent into a loft at one spot. The
// fillet looked for the narrow faces with the largest reach of the whole
// selection (largest_contact: 6.9 mm for a rounding of 1, set at that one
// spot), so every face beside the chain counted as narrow ("and 11 more
// such faces") and a rounding of 1 was refused as wider than faces many
// millimetres wide. overflow_failure with a reach by place
// (detail::OverflowReachAt) names a face only where its far edge lies within
// the reach at its nearest place of the edge, never farther than the
// contact it is given, and paints that place of the edge where the reach
// changes along it.
//
// On a wall 40 long (x), 3 thick (y) and 10 high (z), its top edge along x
// at y 0 rounded: the top face beside it is 3 wide, the front face 10 high.
// - the reach 5 everywhere (no reach by place): the top face is narrow, as
//   before, the message unchanged (no point among its places);
// - the reach 1 everywhere: no face is narrow;
// - the reach 5 on the middle fifth of the edge, 1 elsewhere (a sharp spot
//   in the middle): the top face is narrow, and the place of the edge where
//   the rounding reaches past its far edge, in that middle fifth, is
//   painted;
// - a reach by place beyond the contact given (100 for a contact of 2): no
//   more than the contact counts, so no face is narrow;
// - the only group of edges beside a narrow face (detail::lone_narrow_group)
//   takes the reach by place too: none with the reach 1 everywhere.

#include <cmath>
#include <cstdio>
#include <memory>
#include <sstream>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Curve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "../src/cutouts.hpp"
#include "../src/dressup_groups.hpp"
#include "mitcad/geometry/user_error.hpp"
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

// The points among an error's places (placed_error's tail), as "x,y,z"
// numbers.
std::vector<gp_Pnt> point_places(const std::string& error) {
  std::vector<gp_Pnt> points;
  const std::string key = "{\"kind\":\"point\",\"at\":[";
  for (std::size_t at = error.find(key); at != std::string::npos; at = error.find(key, at + 1)) {
    double x = 0.0;
    double y = 0.0;
    double z = 0.0;
    char first_comma = '\0';
    char second_comma = '\0';
    std::istringstream numbers(error.substr(at + key.size()));
    if (numbers >> x >> first_comma >> y >> second_comma >> z && first_comma == ',' && second_comma == ',') {
      points.emplace_back(x, y, z);
    }
  }
  return points;
}

void test_reach_by_place() {
  const ShapePtr wall = named(BRepPrimAPI_MakeBox(40.0, 3.0, 10.0).Shape());
  CHECK(BRepCheck_Analyzer(wall->occt()).IsValid());
  const int top = edge_with_middle_at(*wall, gp_Pnt(20, 0, 10));
  CHECK(top >= 0);
  if (top < 0) {
    return;
  }
  std::vector<int> owner(static_cast<std::size_t>(wall->edge_count()), -1);
  owner[static_cast<std::size_t>(top)] = 0;
  const std::string said = "the fillet is wider than the face beside its edge";

  // The reach 5 everywhere, as the whole selection's: the top face narrow,
  // no point painted.
  const std::string everywhere = detail::overflow_failure(*wall, owner, 5.0, "fillet");
  CHECK(error_message(everywhere).find(said) == 0);
  CHECK(point_places(everywhere).empty());

  // The reach 1 everywhere: no face narrow.
  const detail::OverflowReachAt one = [](const Shape&, int, int, int, double) { return 1.0; };
  CHECK(detail::overflow_failure(*wall, owner, 5.0, "fillet", nullptr, nullptr, &one).empty());

  // The reach 5 on the middle fifth only: the top face narrow there, the
  // place painted in that fifth (x 16 to 24), on the edge.
  const detail::OverflowReachAt spot = [](const Shape&, int, int, int, double t) {
    return t >= 0.4 && t <= 0.6 ? 5.0 : 1.0;
  };
  const std::string at_spot = detail::overflow_failure(*wall, owner, 5.0, "fillet", nullptr, nullptr, &spot);
  CHECK(error_message(at_spot).find(said) == 0);
  const std::vector<gp_Pnt> painted = point_places(at_spot);
  CHECK(painted.size() == 1);
  for (const gp_Pnt& p : painted) {
    CHECK(p.X() >= 16.0 - 1e-6 && p.X() <= 24.0 + 1e-6);
    CHECK(std::abs(p.Y()) < 1e-6);
    CHECK(std::abs(p.Z() - 10.0) < 1e-6);
  }
  // (Its words for the person name no place.)
  CHECK(error_message(at_spot).find("point") == std::string::npos);

  // A reach by place beyond the contact given counts as the contact.
  const detail::OverflowReachAt far = [](const Shape&, int, int, int, double) { return 100.0; };
  CHECK(detail::overflow_failure(*wall, owner, 2.0, "fillet", nullptr, nullptr, &far).empty());
  CHECK(!detail::overflow_failure(*wall, owner, 5.0, "fillet", nullptr, nullptr, &far).empty());

  // The only group beside a narrow face, with the reach by place.
  CHECK(detail::lone_narrow_group(*wall, owner, {{top}}, 5.0) == 0);
  CHECK(detail::lone_narrow_group(*wall, owner, {{top}}, 5.0, &one) == -1);
  CHECK(detail::lone_narrow_group(*wall, owner, {{top}}, 5.0, &spot) == 0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(narrow_reach_by_place) {
  test::guarded("reach by place", test::test_reach_by_place);
  if (test::failures == 0) {
    std::puts("test_narrow_reach_by_place: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
