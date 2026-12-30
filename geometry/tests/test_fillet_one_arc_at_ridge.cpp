// SPDX-License-Identifier: MIT
// One arc of a boss's foot rounded up to the ridge it ends at (mitcad#7037,
// the follow-up of mitcad#6953).
//
// The body of geometry.fillet_boss_foot_ridge: a block 88 x 88 x 12 with a
// boss of radius 20, its top drafted about the plane y = 0 through the boss's
// axis, Symmetric with Move Parting Line: a roof whose ridge runs along x.
// The boss's foot is two arcs that meet at the ridge's ends (x = +-20). Only
// one of them is rounded: the rounding ends over the ridge at both ends,
// closed there by a plane face that stands on the ridge along the boss.
//
// - Each of the two arcs, at slopes of 3, 8 and 1 degrees, the seam of the
//   boss's cylinder at the ridge's end and away from it.
// - Each arc in two edges that meet halfway: a second symmetric draft, of
//   the boss's end about x = 0, leaves the foot in four edges, as in the
//   design of MitCad Cloud report #2525.
// - The volume added is that under the ball rolling along the arc's own
//   slope, up to the plane of the ridge. The numbers are integrated without
//   OCCT, as rounding_volume of test_fillet_boss_foot_ridge.cpp does it for
//   both arcs, the ball on the one slope only.
// - Before, one valid body came out 843 mm3 larger.
// - One arc chamfered: half of what both arcs' chamfer adds.
// - A curved ridge (mitcad#7102): the rim between a flat top and a cone
//   falling away from it by 3, 6 and 16 degrees, a boss of radius 8 standing
//   on it. Each arc of its foot rounded alone with 1 ends over the rim,
//   closed by a face that stands on it along the boss; the two together make
//   up what both arcs rounded at once add. Before, no arc was built at 3 and
//   6 degrees, and at 16 the rounding on the top ended short of the rim.
// - The same foot chamfered with 1 at 6 and 16 degrees (mitcad#7131), each
//   arc alone and both at once, which at 16 degrees was not built.
// - The boss standing further in, its axis at 17 (6 and 16 degrees) and at 14
//   (16 degrees) from the top's middle, chamfered so (mitcad#7149): the foot
//   crosses the rim aslant, and both arcs at once were not built.
// - The axis at 17 and a rim of 3 degrees (mitcad#7390): built while the
//   contour ran on over so slight a rim, refused since it stops there (port
//   patch 6953), and built again with the bevel walked on to the rim.
// - The boss's foot all but touching the rim (it crosses it at 9 degrees):
//   the arc on the cone is refused, and the refusal says that MitCad
//   did not manage to end the rounding at the ridge; or it is right. Never a
//   body whose rounding runs out before the ridge, whichever way it was built.
// - That refusal's words, also a chamfer's, whatever the kernel builds
//   (mitcad#7736): a result that holds nothing before the ridge, the body
//   itself, given to the check that every fillet and chamfer ends with.

#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "../src/dressup_words.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double radians(double degrees) { return degrees * kPi / 180.0; }

// The drafted block with its boss, the boss's seam at `seam` degrees from
// the ridge. `quartered`: the boss's end drafted about x = 0 as well.
ShapePtr roof_with_boss(double draft_degrees, double seam, bool quartered = false) {
  PrimitiveSpec box;
  box.feature = "F1";
  box.frame.origin = gp_Pnt(-44.0, -44.0, 0.0);
  box.kind = PrimitiveKind::Box;
  box.a = 88.0;
  box.b = 88.0;
  box.c = 12.0;
  PrimitiveSpec boss;
  boss.feature = "F2";
  const double at = radians(seam);
  boss.frame.origin = gp_Pnt(0.0, 0.0, 1.0);
  boss.frame.x_axis = gp_Dir(std::cos(at), std::sin(at), 0.0);
  boss.frame.y_axis = gp_Dir(-std::sin(at), std::cos(at), 0.0);
  boss.kind = PrimitiveKind::Cylinder;
  boss.a = 20.0;
  boss.c = 34.0;
  const ShapePtr block = primitive(box);
  const ShapePtr joined = boolean(BooleanOp::Join, {block.get()}, *primitive(boss)).pieces.at(0).shape;
  DraftSpec spec;
  spec.faces = {"F1:top"};
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0)));
  spec.angle = radians(draft_degrees);
  spec.angle2 = spec.angle;
  spec.move_parting_line = true;
  const ShapePtr roof = draft("F3", *joined, spec);
  if (!quartered) {
    return roof;
  }
  spec.faces = {"F2:top"};
  spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0)));
  return draft("F5", *roof, spec);
}

// The names of the edges between the boss's side and the block's top at
// y > 0 (`side` 1), at y < 0 (-1) or all of them (0).
std::vector<std::string> foot_of(const Shape& body, int side) {
  std::vector<std::string> foot;
  for (int i = 0; i < body.edge_count(); ++i) {
    const std::string& name = body.edge_name(i);
    if (name.find("F2:side0") == std::string::npos || name.find("F1:top") == std::string::npos) {
      continue;
    }
    const BRepAdaptor_Curve curve(body.edge(i));
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (side == 0 || (middle.Y() > 0.0) == (side > 0)) {
      foot.push_back(name);
    }
  }
  return foot;
}

bool one_valid_solid(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  return solids == 1 && BRepCheck_Analyzer(shape.occt()).IsValid();
}

// Each arc rounded alone with 2 adds `wanted`.
void check_each_arc(double draft_degrees, double seam, double wanted, bool quartered = false) {
  const ShapePtr body = roof_with_boss(draft_degrees, seam, quartered);
  const double before = volume(*body);
  for (const int side : {-1, 1}) {
    const std::vector<std::string> arc = foot_of(*body, side);
    // (The seam at 45 degrees splits the arc at y > 0, the second draft both.)
    CHECK(arc.size() == (quartered || (seam != 0.0 && side > 0) ? 2u : 1u));
    const ShapePtr result = fillet("F4", *body, arc, 2.0);
    CHECK(one_valid_solid(*result));
    const double added = volume(*result) - before;
    std::printf("draft %g, seam at %g, the arc at y %c 0: %.5f mm3 added, %.5f wanted, %d faces\n", draft_degrees,
                seam, side < 0 ? '<' : '>', added, wanted, result->face_count());
    CHECK(std::abs(added - wanted) <= 1e-3 * wanted);
    // Both slopes stay, each one face, and the arc beyond the ridge stays
    // sharp up to it.
    CHECK(!result->find_faces("F1:top#0").empty());
    CHECK(!result->find_faces("F1:top#1").empty());
    for (const std::string& name : foot_of(*body, -side)) {
      CHECK(result->find_edges(name).size() == 1);
    }
  }
}

void test_three_degrees() {
  check_each_arc(3.0, 0.0, 51.01828);
  check_each_arc(3.0, 45.0, 51.01828);
}

void test_eight_degrees() {
  check_each_arc(8.0, 0.0, 44.99870);
  check_each_arc(8.0, 45.0, 44.99870);
}

void test_one_degree() {
  check_each_arc(1.0, 0.0, 53.72068);
  check_each_arc(1.0, 45.0, 53.72068);
}

// (At 1 degree the contour itself takes the ridge for smooth, and stops there
// because the edges beyond come round to those selected over its other end.)
void test_arc_in_two_edges() {
  check_each_arc(3.0, 0.0, 51.01828, true);
  check_each_arc(1.0, 0.0, 53.72068, true);
}

void test_chamfer() {
  const ShapePtr body = roof_with_boss(3.0, 45.0);
  const double before = volume(*body);
  ChamferSpec spec;
  spec.distance = 2.0;
  const double both = volume(*chamfer("F4", *body, foot_of(*body, 0), spec)) - before;
  for (const int side : {-1, 1}) {
    const ShapePtr result = chamfer("F4", *body, foot_of(*body, side), spec);
    CHECK(one_valid_solid(*result));
    const double added = volume(*result) - before;
    std::printf("the arc at y %c 0 chamfered: %.5f mm3 added, both %.5f\n", side < 0 ? '<' : '>', added, both);
    CHECK(std::abs(added - 0.5 * both) <= 2e-3 * both);
  }
}

// A flat top of radius 20 with a cone falling away from its rim, a boss of
// radius 8 standing on the rim, its axis at `axis` from the top's middle.
ShapePtr boss_on_rim(double slope_degrees, double axis = 20.0) {
  PrimitiveSpec top;
  top.feature = "F1";
  top.kind = PrimitiveKind::Cone;
  top.a = 44.0;
  top.b = 20.0;
  top.c = 24.0 * std::tan(radians(slope_degrees));
  PrimitiveSpec boss;
  boss.feature = "F2";
  boss.frame.origin = gp_Pnt(axis, 0.0, 0.5);
  boss.kind = PrimitiveKind::Cylinder;
  boss.a = 8.0;
  boss.c = 20.0;
  const ShapePtr cone = primitive(top);
  return boolean(BooleanOp::Join, {cone.get()}, *primitive(boss)).pieces.at(0).shape;
}

// The foot's edges on the flat top (`top`) or on the cone; the cone's seam
// parts the arc there.
std::vector<std::string> foot_on_rim(const Shape& body, bool top) {
  std::vector<std::string> foot;
  for (int i = 0; i < body.edge_count(); ++i) {
    const std::string& name = body.edge_name(i);
    if (name.find("F2:side0") == std::string::npos || name.find("F1:") == std::string::npos) {
      continue;
    }
    const BRepAdaptor_Curve curve(body.edge(i));
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if ((std::hypot(middle.X(), middle.Y()) < 20.0) == top) {
      foot.push_back(name);
    }
  }
  return foot;
}

// Each arc of the foot alone, and both at once, rounded with 1: `top` and
// `cone` are the volumes under the ball rolling along each arc, up to the
// upright cylinder on the rim, integrated without OCCT.
void check_curved_ridge(double slope_degrees, double top, double cone) {
  const ShapePtr body = boss_on_rim(slope_degrees);
  const double before = volume(*body);
  const std::array<std::vector<std::string>, 2> arcs{foot_on_rim(*body, true), foot_on_rim(*body, false)};
  CHECK(arcs[0].size() == 1);
  CHECK(arcs[1].size() == 2);
  std::array<double, 2> added{};
  for (std::size_t k = 0; k < arcs.size(); ++k) {
    const ShapePtr result = fillet("F3", *body, arcs[k], 1.0);
    CHECK(one_valid_solid(*result));
    added[k] = volume(*result) - before;
    const double wanted = k == 0 ? top : cone;
    std::printf("a curved ridge of %g degrees, the arc on the %s: %.5f mm3 added, %.5f wanted\n", slope_degrees,
                k == 0 ? "top" : "cone", added[k], wanted);
    CHECK(std::abs(added[k] - wanted) <= 2e-3 * wanted);
    // The other arc stays sharp up to the ridge.
    for (const std::string& name : arcs[1 - k]) {
      CHECK(result->find_edges(name).size() == 1);
    }
  }
  std::vector<std::string> foot = arcs[0];
  foot.insert(foot.end(), arcs[1].begin(), arcs[1].end());
  const ShapePtr rounded = fillet("F3", *body, foot, 1.0);
  CHECK(one_valid_solid(*rounded));
  const double both = volume(*rounded) - before;
  std::printf("a curved ridge of %g degrees, both arcs: %.5f mm3 added, the two alone %.5f\n", slope_degrees, both,
              added[0] + added[1]);
  CHECK(std::abs(added[0] + added[1] - both) <= 0.01 * both);
}

void test_curved_ridge() {
  check_curved_ridge(3.0, 4.81291, 5.72580);
  check_curved_ridge(6.0, 4.81291, 5.22730);
  check_curved_ridge(16.0, 4.81291, 3.88060);
}

// Both arcs of the foot chamfered at once add what the two alone add.
void test_curved_ridge_chamfered() {
  ChamferSpec spec;
  spec.distance = 1.0;
  const std::array<std::array<double, 2>, 6> bodies{
      {{6.0, 20.0}, {16.0, 20.0}, {6.0, 17.0}, {16.0, 17.0}, {16.0, 14.0}, {3.0, 17.0}}};
  for (const auto& [slope_degrees, axis] : bodies) {
    const ShapePtr body = boss_on_rim(slope_degrees, axis);
    const double before = volume(*body);
    std::array<std::vector<std::string>, 3> feet{foot_on_rim(*body, true), foot_on_rim(*body, false), {}};
    CHECK(feet[0].size() == 1);
    CHECK(feet[1].size() == 2);
    feet[2] = feet[0];
    feet[2].insert(feet[2].end(), feet[1].begin(), feet[1].end());
    std::array<double, 3> added{};
    for (std::size_t k = 0; k < feet.size(); ++k) {
      const ShapePtr result = chamfer("F3", *body, feet[k], spec);
      CHECK(one_valid_solid(*result));
      added[k] = volume(*result) - before;
      CHECK(added[k] > 0.0);
    }
    std::printf("a curved ridge of %g degrees, the boss's axis at %g, chamfered: the arc on the top %.5f mm3 added, "
                "on the cone %.5f, together %.5f, both at once %.5f\n",
                slope_degrees, axis, added[0], added[1], added[0] + added[1], added[2]);
    CHECK(std::abs(added[0] + added[1] - added[2]) <= 0.01 * added[2]);
  }
}

// The arc on the cone of a foot that all but touches the rim, rounded with 1:
// refused in words, or right (1.09152, integrated as the others).
void test_foot_touching_the_ridge() {
  const ShapePtr body = boss_on_rim(6.0, 12.2);
  ShapePtr result;
  std::string said;
  try {
    result = fillet("F3", *body, foot_on_rim(*body, false), 1.0);
  } catch (const std::runtime_error& error) {
    said = error.what();
  }
  if (!result) {
    std::printf("a foot all but touching the ridge: refused: %s\n", said.c_str());
    said = error_message(said);
    CHECK(said.find("MitCad did not manage to end the rounding at the ridge") != std::string::npos);
    CHECK(said.find("cannot") == std::string::npos);
    CHECK(said.find("6.0 degrees") != std::string::npos);
    return;
  }
  // (All that tells which way built it, for a failing run's log.)
  const double added = volume(*result) - volume(*body);
  const bool valid = one_valid_solid(*result);
  std::printf("a foot all but touching the ridge: built, %s, %.5f mm3 added, 1.09152 wanted, %d faces\n",
              valid ? "one valid solid" : "not one valid solid", added, result->face_count());
  for (int f = 0; f < result->face_count(); ++f) {
    for (const std::string& name : result->face_names(f)) {
      std::printf("  face %d: %s\n", f, name.c_str());
    }
  }
  for (const std::string& note : result->notes()) {
    std::printf("  note: %s\n", note.c_str());
  }
  for (const std::string& info : result->infos()) {
    std::printf("  info: %s\n", info.c_str());
  }
  CHECK(valid);
  CHECK(std::abs(added - 1.09152) <= 5e-3 * 1.09152);
}

// The refusal of a dressup (`what`: "rounding" or "bevel") that runs out
// before the ridge, as `refuse` throws it: the message and its detail say
// that MitCad did not manage it, never "cannot", for such an end is
// possible; the message keeps the angle and the advice, the error its three
// places.
template <class Refuse> void check_words(const std::string& opening, const std::string& what, Refuse&& refuse) {
  std::string said;
  try {
    refuse();
  } catch (const std::runtime_error& error) {
    said = error.what();
  }
  std::printf("a %s that runs out before the ridge: %s\n", what.c_str(), said.c_str());
  const std::string message = error_message(said);
  CHECK(message == opening + "MitCad did not manage to end the " + what +
                       " at the ridge: its edge ends at a vertex at the end of a ridge, where the faces on the two "
                       "sides of the ridge turn by 6.0 degrees; select the edge that goes on past the ridge as well");
  CHECK(said.find("MitCad did not manage to end the " + what + " of ") != std::string::npos);
  CHECK(said.find("cannot") == std::string::npos);
  int places = 0;
  for (std::size_t at = said.find("{\"kind\":"); at != std::string::npos; at = said.find("{\"kind\":", at + 1)) {
    ++places;
  }
  CHECK(places == 3);
}

void test_words_of_the_refusal() {
  const ShapePtr body = roof_with_boss(3.0, 0.0);
  FilletSet rounding;
  rounding.edges = foot_of(*body, -1);
  rounding.radius = 2.0;
  check_words("fillet failed; ", "rounding",
              [&] { detail::refuse_fillet_short_of_ridge(*body, {rounding}, *body); });
  ChamferSet bevel;
  bevel.edges = rounding.edges;
  bevel.spec.distance = 2.0;
  check_words("chamfer failed; ", "bevel", [&] { detail::refuse_chamfer_short_of_ridge(*body, {bevel}, *body); });
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_one_arc_at_ridge) {
  test::guarded("test_three_degrees", test::test_three_degrees);
  test::guarded("test_eight_degrees", test::test_eight_degrees);
  test::guarded("test_one_degree", test::test_one_degree);
  test::guarded("test_arc_in_two_edges", test::test_arc_in_two_edges);
  test::guarded("test_chamfer", test::test_chamfer);
  test::guarded("test_curved_ridge", test::test_curved_ridge);
  test::guarded("test_curved_ridge_chamfered", test::test_curved_ridge_chamfered);
  test::guarded("test_foot_touching_the_ridge", test::test_foot_touching_the_ridge);
  test::guarded("test_words_of_the_refusal", test::test_words_of_the_refusal);
  if (test::failures != 0) {
    std::printf("%d check(s) failed\n", test::failures);
  }
  return test::failures == 0 ? 0 : 1;
}
