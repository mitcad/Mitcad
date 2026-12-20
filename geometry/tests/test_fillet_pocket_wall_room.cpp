// SPDX-License-Identifier: MIT
// A pocket's rim rounded with a radius larger than a face beside it leaves
// room for (mitcad#5723, a follow-up of mitcad#5169): the rolling ball
// touches the pocket's wall and the top one radius from the rim (they meet
// at a right angle), so a pocket shallower than the radius, or a
// neighbouring pocket nearer than it, leaves no room for it. Where the
// geometry kernel then fails, the refusal says in words which face ends
// where and the radius that fits, never the corner's "cannot end the
// rounding at a vertex" or the geometry kernel's bare failure.
//
// The plate is 40 x 30 x 10 (x -20 to 20, y -15 to 15); pocket A spans
// x -8 to 4 and y -4 to 4, either as a stadium (its ends half circles of
// radius 4 round (-8, 0) and (4, 0), so that its rim is one tangent chain)
// or as a box (sharp corners). Pocket B, where there is one, is the same
// outline moved to y = 9 and narrowed to 7.6 (its near side at y = 5.2,
// 1.2 mm from A's). The rim edge at A's straight side y = 4 is selected,
// Tangent Chain on.
//
// The geometry kernel builds every one of these today (the bundle check's
// send-back run of mitcad#5723: one valid solid each, the rounding running
// on over the floor or into B's wall): the stadium's rim, 1.5 deep and
// beside B, Fillet 2; the box's one rim edge, 1.5 deep (Fillet 2 and 1.4)
// and beside B (Fillet 2); the box's whole rim, 1.5 deep, Fillet 2. So
// nothing is refused there, and the test pins that they build.
//
// The refusal's words are checked where fillet() asks for them after a
// failure (detail::fillet_wall_refusal), with the corner's failure as the
// geometry kernel's error:
//
//   - 1.5 deep (the box's one edge, the stadium's rim), Fillet 2: the wall
//     ending 1.5 mm from the rim in an inside corner (the floor), at most
//     1.5 mm fitting (within 0.05); the rim edge and the wall painted, no
//     names in the words, the kernel's words kept in the detail;
//   - beside B, 6 deep (the box, the stadium), Fillet 2: the top ending
//     1.2 mm from the rim at an outside edge (B's rim), at most 1.2 mm
//     fitting (within 0.05);
//   - 1.5 deep, Fillet 1.4 (less than the radius said to fit): none.

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <memory>
#include <optional>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GeomAbs_CurveType.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/dressup_wall.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kTop = 10.0;
const std::string kSaid = "the rounding is larger than the face beside its edge: ";
const std::string kFloor =
    "the face ends 1.5 mm from the edge, where it meets another face in an inside corner "
    "(as a pocket's floor); at most ";
const std::string kNeighbour =
    "the face ends 1.2 mm from the edge at an outside edge "
    "(as a neighbouring pocket's rim or the body's side); at most ";
// The corner's failure, as the geometry kernel's error fillet() gets.
const std::string kCorner = "fillet: cannot end the rounding at a vertex";

enum class Outline { Stadium, Box };

// A stadium's outline at height z: its straight sides y = yc - w and
// yc + w from x = xa to xb, its ends half circles of radius w.
TopoDS_Wire stadium(double xa, double xb, double yc, double w, double z) {
  const gp_Pnt a0(xa, yc - w, z);
  const gp_Pnt b0(xb, yc - w, z);
  const gp_Pnt b1(xb, yc + w, z);
  const gp_Pnt a1(xa, yc + w, z);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(a0, b0).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(b0, gp_Pnt(xb + w, yc, z), b1).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(b1, a1).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(a1, gp_Pnt(xa - w, yc, z), a0).Value()).Edge());
  CHECK(wire.IsDone());
  return wire.Wire();
}

// The material a pocket of the outline (x xa to xb, y yc - w to yc + w)
// takes, from `floor` up through the top.
TopoDS_Shape pocket_of(Outline outline, double xa, double xb, double yc, double w, double floor) {
  if (outline == Outline::Box) {
    return BRepPrimAPI_MakeBox(gp_Pnt(xa, yc - w, floor), gp_Pnt(xb, yc + w, kTop + 1.0)).Shape();
  }
  BRepBuilderAPI_MakeFace face(stadium(xa, xb, yc, w, floor), true);
  CHECK(face.IsDone());
  return BRepPrimAPI_MakePrism(face.Face(), gp_Vec(0.0, 0.0, kTop - floor + 1.0)).Shape();
}

// The plate with pocket A `depth` deep, and pocket B beside it where
// `neighbour`; its faces named f1, f2, ... in the order found.
ShapePtr plate(Outline outline, double depth, bool neighbour) {
  TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -15.0, 0.0), gp_Pnt(20.0, 15.0, kTop)).Shape();
  BRepAlgoAPI_Cut cut(body, pocket_of(outline, -8.0, 4.0, 0.0, 4.0, kTop - depth));
  cut.Build();
  CHECK(cut.IsDone());
  body = cut.Shape();
  if (neighbour) {
    BRepAlgoAPI_Cut second(body, pocket_of(outline, -8.0, 4.0, 9.0, 3.8, kTop - depth));
    second.Build();
    CHECK(second.IsDone());
    body = second.Shape();
  }
  std::vector<Shape::NamedFace> faces;
  int count = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({TopoDS::Face(f.Current()), {"f" + std::to_string(++count)}});
  }
  ShapePtr made = std::make_shared<Shape>(body, faces);
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  return made;
}

// The straight rim edges of pocket A at the top: its side y = 4 alone
// (`all` false), or every straight one (the box's four sides).
std::vector<std::string> rim_edges(const Shape& body, bool all) {
  std::vector<std::string> found;
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body.edge(e));
    if (curve.GetType() != GeomAbs_Line) {
      continue;
    }
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (std::abs(middle.Z() - kTop) > 1.0e-6) {
      continue;
    }
    const bool side = std::abs(middle.X() + 2.0) < 1.0e-6 && std::abs(middle.Y() - 4.0) < 1.0e-6;
    const bool other = (std::abs(middle.X() + 2.0) < 1.0e-6 && std::abs(middle.Y() + 4.0) < 1.0e-6) ||
                       (std::abs(std::abs(middle.X() + 2.0) - 6.0) < 1.0e-6 && std::abs(middle.Y()) < 1.0e-6);
    if (side || (all && other)) {
      found.push_back(body.edge_name(e));
    }
  }
  CHECK(found.size() == (all ? 4u : 1u));
  return found;
}

FilletSet rim_set(const Shape& body, double radius, bool all = false) {
  FilletSet set;
  set.edges = rim_edges(body, all);
  set.radius = radius;
  set.tangent_chain = true;
  return set;
}

// The fillet of `set` on `body`, which must build one valid solid; what it
// does is printed.
void check_built(const Shape& body, const FilletSet& set, const char* what) {
  try {
    const ShapePtr built = fillet("F", body, {set});
    int solids = 0;
    if (built) {
      for (TopExp_Explorer ex(built->occt(), TopAbs_SOLID); ex.More(); ex.Next()) {
        ++solids;
      }
    }
    const bool valid = built && solids == 1 && BRepCheck_Analyzer(built->occt()).IsValid();
    std::printf("%s: built (%s, %d solids)\n", what, valid ? "valid" : "not valid", solids);
    CHECK(valid);
  } catch (const std::exception& failure) {
    std::printf("%s: refused: %s\n", what, error_message(failure.what()).c_str());
    CHECK(false);
  }
}

// The refusal fillet() gives where the geometry kernel fails `set` on
// `body` at a corner: it must say that the face beside the rim ends there
// (`ends`: the words after kSaid) and that at most about `fits` fits.
void check_refused(const Shape& body, const FilletSet& set, const std::string& ends, double fits, const char* what) {
  const std::optional<std::string> refusal = detail::fillet_wall_refusal(body, {set}, kCorner);
  CHECK(refusal.has_value());
  if (!refusal) {
    std::printf("%s: no refusal\n", what);
    return;
  }
  const std::string error = "fillet failed; " + *refusal;
  const std::string message = error_message(error);
  std::printf("%s: %s\n", what, message.c_str());
  CHECK(message.find(kSaid + ends) != std::string::npos);
  CHECK(message.find("cannot end the rounding") == std::string::npos);
  CHECK(message.find("E{") == std::string::npos);
  CHECK(message.find("f1") == std::string::npos);
  // The geometry kernel's own words kept in the detail (an import reads
  // whether they name a vertex).
  CHECK(error.find("(the geometry kernel: fillet: cannot end the rounding at a vertex)") != std::string::npos);
  // The rim edge and the face painted.
  CHECK(error.find("{\"kind\":\"edge\",\"name\":\"E{") != std::string::npos);
  CHECK(error.find("{\"kind\":\"face\",\"name\":\"f") != std::string::npos);
  const std::string at_most = "; at most ";
  const std::size_t found = message.find(at_most);
  CHECK(found != std::string::npos);
  if (found != std::string::npos) {
    const double said = std::atof(message.c_str() + found + at_most.size());
    std::printf("%s: at most %.3f mm fits\n", what, said);
    CHECK(said > fits - 0.05 && said <= fits + 1.0e-6);
  }
}

void test_the_kernel_builds_them_today() {
  const ShapePtr stadium_shallow = plate(Outline::Stadium, 1.5, false);
  check_built(*stadium_shallow, rim_set(*stadium_shallow, 2.0), "stadium, fillet 2 on a pocket 1.5 deep");
  const ShapePtr stadium_beside = plate(Outline::Stadium, 6.0, true);
  check_built(*stadium_beside, rim_set(*stadium_beside, 2.0), "stadium, fillet 2 beside a pocket 1.2 mm away");
  const ShapePtr box_shallow = plate(Outline::Box, 1.5, false);
  check_built(*box_shallow, rim_set(*box_shallow, 2.0), "box, fillet 2 on one rim edge, 1.5 deep");
  check_built(*box_shallow, rim_set(*box_shallow, 1.4), "box, fillet 1.4 on one rim edge, 1.5 deep");
  check_built(*box_shallow, rim_set(*box_shallow, 2.0, true), "box, fillet 2 on the whole rim, 1.5 deep");
  const ShapePtr box_beside = plate(Outline::Box, 6.0, true);
  check_built(*box_beside, rim_set(*box_beside, 2.0), "box, fillet 2 on one rim edge beside a pocket");
}

void test_a_pocket_shallower_than_the_radius() {
  const ShapePtr box = plate(Outline::Box, 1.5, false);
  check_refused(*box, rim_set(*box, 2.0), kFloor, 1.5, "box, fillet 2 on one rim edge, 1.5 deep");
  const ShapePtr round = plate(Outline::Stadium, 1.5, false);
  check_refused(*round, rim_set(*round, 2.0), kFloor, 1.5, "stadium, fillet 2 on a pocket 1.5 deep");
}

void test_the_radius_that_fits_is_not_refused() {
  const ShapePtr body = plate(Outline::Box, 1.5, false);
  const std::optional<std::string> refusal = detail::fillet_wall_refusal(*body, {rim_set(*body, 1.4)}, kCorner);
  if (refusal) {
    std::printf("box, fillet 1.4 on one rim edge, 1.5 deep: %s\n", error_message(*refusal).c_str());
  }
  CHECK(!refusal.has_value());
}

void test_a_neighbouring_pocket_nearer_than_the_radius() {
  const ShapePtr box = plate(Outline::Box, 6.0, true);
  check_refused(*box, rim_set(*box, 2.0), kNeighbour, 1.2, "box, fillet 2 on one rim edge beside a pocket");
  const ShapePtr round = plate(Outline::Stadium, 6.0, true);
  check_refused(*round, rim_set(*round, 2.0), kNeighbour, 1.2, "stadium, fillet 2 beside a pocket 1.2 mm away");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_pocket_wall_room) {
  test::guarded("the geometry kernel builds them today", test::test_the_kernel_builds_them_today);
  test::guarded("a pocket shallower than the radius", test::test_a_pocket_shallower_than_the_radius);
  test::guarded("the radius that fits is not refused", test::test_the_radius_that_fits_is_not_refused);
  test::guarded("a neighbouring pocket nearer than the radius",
                test::test_a_neighbouring_pocket_nearer_than_the_radius);
  if (test::failures == 0) {
    std::puts("test_fillet_pocket_wall_room: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
