// SPDX-License-Identifier: MIT
// The names a coil's faces had before they were built in pieces of a third
// of a turn, beside those of the pieces (mitcad#7056).
//
// A triangular coil of three turns outside a cylinder of radius 10, once as
// it is built now (nine pieces a side) and once with an angle of 1e-10 rad,
// which sweeps it as every coil was before mitcad#4461, one face a side: the
// reference. Joined to the cylinder, copied half a turn round the axis and
// joined again, and cut by a box across the turns, the swept coil's faces
// are `F2:side0#0`, `F2:side0#1`, …, numbered by the slot alone. With
// `whole_names`, each of those names, its side `side0_whole`, is held by the
// pieces of just that face: the same names, and of each the same area.
//
// So are those of the faces made on them: a fillet of a coil's crest is one
// face on the swept coil, and in pieces with small ones between the thirds on
// the other (17 for its nine thirds); cut by the box, the numbers are the
// swept one's too.
//
// Without `whole_names` no name has them, and the joined body has as many
// faces as the swept one's, the copy's too: a copy's pieces share their
// surfaces as the coil's do.

#include <cmath>
#include <cstdio>
#include <map>
#include <set>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <TopLoc_Location.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/transform.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

enum class Built { Swept, WholeNames, PiecesNames };

ShapePtr thread(Built built, double pitch) {
  CoilSpec spec;
  spec.feature = "F2";
  spec.frame.origin = gp_Pnt(0, 0, 8);
  spec.diameter = 20;
  spec.revolutions = 3;
  spec.pitch = pitch;
  spec.angle = built == Built::Swept ? 1e-10 : 0.0;
  spec.section = CoilSection::TriangularExternal;
  spec.position = CoilPosition::Outside;
  spec.size = 2;
  spec.whole_names = built == Built::WholeNames;
  return coil(spec);
}

ShapePtr combined(BooleanOp operation, const ShapePtr& target, const ShapePtr& tool) {
  const BooleanResult result = boolean(operation, {target.get()}, *tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.empty() ? target : result.pieces.front().shape;
}

// The coil and its copy half a turn round the axis on the cylinder.
ShapePtr joined(Built built) {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = 10;
  spec.c = 40;
  const ShapePtr one = thread(built, 6);
  Affine half_turn;
  half_turn.linear = {{{-1, 0, 0}, {0, -1, 0}, {0, 0, 1}}};
  const ShapePtr copy = transform_shape(*one, half_turn, "F3:inst1");
  return combined(BooleanOp::Join, combined(BooleanOp::Join, primitive(spec), one), copy);
}

ShapePtr slotted(const ShapePtr& body) {
  PrimitiveSpec spec;
  spec.feature = "F4";
  spec.frame.origin = gp_Pnt(5, -2, 4);
  spec.kind = PrimitiveKind::Box;
  spec.a = 8;
  spec.b = 4;
  spec.c = 24;
  return combined(BooleanOp::Cut, body, primitive(spec));
}

bool whole(const std::string& name) { return name.find("_whole") != std::string::npos; }

bool of_a_side(const std::string& name) { return name.find("F2:side") != std::string::npos; }

// The area each name of a coil's side has on the shape, over the faces that
// hold it: the whole names only, or the others.
std::map<std::string, double> side_areas(const Shape& shape, bool whole_ones) {
  std::map<std::string, double> areas;
  for (const FaceInfo& face : face_infos(shape)) {
    for (const std::string& name : face.names) {
      if (of_a_side(name) && whole(name) == whole_ones) {
        areas[name] += face.area;
      }
    }
  }
  return areas;
}

// `F2:side0#1` as the whole face's name, `F2:side0_whole#1`.
std::string as_whole(std::string name) {
  for (std::size_t at = name.find("F2:side"); at != std::string::npos; at = name.find("F2:side", at + 1)) {
    name.insert(at + std::string("F2:side0").size(), "_whole");
  }
  return name;
}

// The swept shape's names are the other's whole names, with their areas.
void same_names(const Shape& swept, const Shape& now, const char* what) {
  const std::map<std::string, double> before = side_areas(swept, false);
  const std::map<std::string, double> names = side_areas(now, true);
  std::printf("%s: %d names of the swept coil's sides, %d whole names\n", what, static_cast<int>(before.size()),
              static_cast<int>(names.size()));
  CHECK(!before.empty() && before.size() == names.size());
  for (const auto& [name, area] : before) {
    const auto found = names.find(as_whole(name));
    if (found == names.end()) {
      std::printf("%s: no face is named %s\n", what, as_whole(name).c_str());
      CHECK(false);
      continue;
    }
    if (std::abs(found->second - area) > 1e-3) {
      std::printf("%s: %s has the area %.6f, swept %.6f\n", what, found->first.c_str(), found->second, area);
      CHECK(false);
    }
  }
}

void test_names_of_whole_sides() {
  const ShapePtr swept = joined(Built::Swept);
  const ShapePtr now = joined(Built::WholeNames);
  CHECK(BRepCheck_Analyzer(now->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*now), volume(*swept), 1e-3);
  same_names(*swept, *now, "joined");
  const ShapePtr swept_cut = slotted(swept);
  const ShapePtr now_cut = slotted(now);
  CHECK_NEAR_TOL(volume(*now_cut), volume(*swept_cut), 1e-3);
  // The slot numbers them: the case is there.
  CHECK(side_areas(*swept_cut, false).count("F2:side0#1") == 1);
  CHECK(side_areas(*swept_cut, false).count("F3:inst1(F2:side0)#1") == 1);
  same_names(*swept_cut, *now_cut, "slotted");
}

// The crest edges `crest` rounded.
ShapePtr rounded(const ShapePtr& body, const std::string& crest) {
  return fillet("F5", *body, std::vector<std::string>{crest}, 0.1);
}

void test_names_on_a_fillet() {
  const std::string made = "F5:fillet(";
  // The coil alone.
  const std::string crest = "E{F2:side0|F2:side2}";
  const ShapePtr swept = rounded(thread(Built::Swept, 6), crest);
  const ShapePtr now = rounded(thread(Built::WholeNames, 6), crest);
  CHECK(side_areas(*swept, false).count(made + crest + ")") == 1);
  CHECK(side_areas(*now, false).size() > side_areas(*swept, false).size());
  same_names(*swept, *now, "fillet");
  // The copy on the cylinder, whose thirds stay after the join, then slotted.
  const std::string copy = "E{F3:inst1(F2:side0)|F3:inst1(F2:side2)}";
  const ShapePtr swept_copy = rounded(joined(Built::Swept), copy);
  // (By the whole faces' names, as the design's file is read: no third has the
  // name without a number inside the copy's.)
  const ShapePtr now_copy = rounded(joined(Built::WholeNames), as_whole(copy));
  same_names(*swept_copy, *now_copy, "fillet of the copy");
  const ShapePtr swept_cut = slotted(swept_copy);
  CHECK(side_areas(*swept_cut, false).count(made + copy + ")#1") == 1);
  same_names(*swept_cut, *slotted(now_copy), "fillet slotted");
}

void test_a_coil_added_now() {
  const ShapePtr alone = thread(Built::PiecesNames, 6);
  CHECK(side_areas(*alone, true).empty() && !side_areas(*alone, false).empty());
  const ShapePtr swept = joined(Built::Swept);
  const ShapePtr now = joined(Built::PiecesNames);
  std::printf("added now: %d faces, swept %d\n", now->face_count(), swept->face_count());
  CHECK(now->face_count() == swept->face_count());
  CHECK(side_areas(*now, true).empty());
  // The copy of a coil saved before stays in pieces: they may be named.
  CHECK(joined(Built::WholeNames)->face_count() > now->face_count());
}

// The B-spline surfaces of the shape's faces, each counted once.
int splines(const Shape& shape) {
  std::set<const Geom_Surface*> surfaces;
  for (int i = 0; i < shape.face_count(); ++i) {
    TopLoc_Location location;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(shape.face(i), location);
    if (!occ::down_cast<Geom_BSplineSurface>(surface).IsNull()) {
      surfaces.insert(surface.get());
    }
  }
  return static_cast<int>(surfaces.size());
}

// The flanks' pieces share their two surfaces on a copy too, moved or
// mirrored; on one of a coil saved before each piece has its own.
void test_copies_share_the_surfaces() {
  Affine moved;
  moved.linear = {{{-1, 0, 0}, {0, -1, 0}, {0, 0, 1}}};
  moved.translation = {0, 0, 50};
  Affine mirrored;
  mirrored.linear = {{{-1, 0, 0}, {0, 1, 0}, {0, 0, 1}}};
  const ShapePtr now = thread(Built::PiecesNames, 6);
  const ShapePtr before = thread(Built::WholeNames, 6);
  CHECK(splines(*now) == 2 && splines(*before) == 2);
  for (const Affine& map : {moved, mirrored}) {
    const ShapePtr copy = transform_shape(*now, map, "F3:inst1");
    CHECK(BRepCheck_Analyzer(copy->occt()).IsValid());
    CHECK_NEAR_TOL(volume(*copy), volume(*now), 1e-6);
    CHECK(splines(*copy) == 2);
    CHECK(splines(*transform_shape(*before, map, "F3:inst1")) == 18);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(coil_whole_names) {
  test::guarded("test_names_of_whole_sides", test::test_names_of_whole_sides);
  test::guarded("test_names_on_a_fillet", test::test_names_on_a_fillet);
  test::guarded("test_a_coil_added_now", test::test_a_coil_added_now);
  test::guarded("test_copies_share_the_surfaces", test::test_copies_share_the_surfaces);
  if (test::failures == 0) {
    std::puts("test_coil_whole_names: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
