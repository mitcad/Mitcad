// SPDX-License-Identifier: MIT
// The stress corpus's plate with a boss overhanging its rim by 0.000001 mm
// at the outline's closing point, chamfered and drafted (mitcad#3385),
// rebuilt here: a closed periodic spline through (500, 0), (379, 75.7),
// (0, 90), (-379, 75.7), (-500, 0), (-329, -65.7), (0, -110), (329, -65.7)
// extruded 1, a boss of radius 0.24 and 0.48 high on its top centred at
// x = 499.760001.
//
// - The top's loop (the outline's edge and the boss's arc) chamfered 0.4
//   across the top and 0.2 down: it was refused as "chamfer failed; the
//   distance may be too large for the edges", a guess, whatever stopped the
//   geometry kernel. Port patch 3385 lets the chamfer's maker tell where
//   its computation stopped, as the fillet's does; the refusal now says
//   that (a bevel along an edge, a corner at a vertex and why). Built or
//   refused in those words, never the bare guess. Since round 3 the corner
//   names its cause: the rim's bevel (convex) and the boss foot's (concave)
//   meet in a sharp corner of the top, where one would take away what the
//   other adds; the same for the loop rounded with radius 0.2.
// - The side drafted 3 degrees about the bottom: it was refused as "draft
//   failed; the neighbouring faces cannot follow the drafted faces", the
//   kernel's draft failing without a cause, though the draft takes the boss
//   away to draft the plate without it. Where that way fails too, the
//   refusal now says why (the boss cannot be taken away, the side cannot be
//   tilted without it either, it cannot be put back). Built or refused in
//   such words, never the bare text.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_HArray1.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The plate, its faces named F1:top, F1:bottom and F1:side0.
ShapePtr plate() {
  const double xy[8][2] = {{500, 0},   {379, 75.7},   {0, 90},   {-379, 75.7},
                           {-500, 0},  {-329, -65.7}, {0, -110}, {329, -65.7}};
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, 8);
  for (int i = 0; i < 8; ++i) {
    points->SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0));
  }
  GeomAPI_Interpolate interpolate(points, true, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(interpolate.Curve()).Edge();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true).Face();
  const TopoDS_Shape body = BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 1)).Shape();
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(f.Current(), props);
    const double z = props.CentreOfMass().Z();
    const std::string name = std::abs(z - 1) < 1e-9 ? "F1:top" : std::abs(z) < 1e-9 ? "F1:bottom" : "F1:side0";
    faces.push_back({f.Current(), {name}});
  }
  return std::make_shared<Shape>(body, faces);
}

// The plate with the boss overhanging its rim by 0.000001 at (500, 0).
ShapePtr plate_with_boss() {
  PrimitiveSpec spec;
  spec.feature = "F2";
  spec.frame.origin = gp_Pnt(499.760001, 0, 1);
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = 0.24;
  spec.c = 0.48;
  const ShapePtr boss = primitive(spec);
  const ShapePtr body = plate();
  const BooleanResult result = boolean(BooleanOp::Join, {body.get()}, *boss);
  CHECK(result.pieces.size() == 1);
  return result.pieces.front().shape;
}

bool solid_inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

int solid_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

void test_chamfer_says_where_the_kernel_stops() {
  const ShapePtr body = plate_with_boss();
  // The top's edges: its loop, the outline's edge and the boss's arc.
  ChamferSet set;
  for (int i = 0; i < body->edge_count(); ++i) {
    const std::array<int, 2> at = body->edge_faces(i);
    const bool on_top = (at[0] >= 0 && face_matches(body->face_names(at[0]), "F1:top")) ||
                        (at[1] >= 0 && face_matches(body->face_names(at[1]), "F1:top"));
    if (on_top) {
      set.edges.push_back(body->edge_name(i));
    }
  }
  CHECK(set.edges.size() >= 2);
  set.spec.type = ChamferType::TwoDistances;
  set.spec.distance = 0.4;
  set.spec.distance2 = 0.2;
  set.spec.reference_face = "F1:top";
  try {
    const ShapePtr result = chamfer("F3", *body, {set});
    std::printf("  chamfer built\n");
    CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
    CHECK(solid_count(*result) == 1);
  } catch (const std::invalid_argument& error) {
    std::printf("  chamfer refused as an argument: %s\n", error.what());
    CHECK(false);
  } catch (const std::exception& error) {
    const std::string said = error.what();
    std::printf("  chamfer refused: %s\n", said.c_str());
    CHECK(said.find("the distance may be too large for the edges") == std::string::npos);
    CHECK(said.find("bevel") != std::string::npos || said.find("geometry kernel") != std::string::npos);
    // The cause in words (mitcad#3385, round 3): the rim's bevel and the
    // boss foot's meet in a sharp corner of the top, not the kernel's
    // "two faces met round the vertex share no edge".
    CHECK(said.find("cannot join the bevels at a vertex where a convex edge and a concave edge meet at ") !=
          std::string::npos);
    CHECK(said.find(" degrees on the face between them") != std::string::npos);
    CHECK(said.find("share no edge") == std::string::npos ||
          said.find("share no edge") > said.find("[placed: "));
  }
}

// The top's loop rounded with radius 0.2 (the stress corpus's rounding of
// the rim and the boss's foot): the convex rounding of the rim and the
// concave one of the boss's foot meet where the foot reaches the rim in a
// sharp corner of the top (11 degrees at one end, tangent at the other),
// narrower than the roundings reach: one would take away what the other
// adds. Built (one valid solid), or refused in those words, never the
// kernel's "two faces met round the vertex share no edge".
void test_fillet_says_the_roundings_oppose_in_a_sharp_corner() {
  const ShapePtr body = plate_with_boss();
  std::vector<std::string> edges;
  for (int i = 0; i < body->edge_count(); ++i) {
    const std::array<int, 2> at = body->edge_faces(i);
    const bool on_top = (at[0] >= 0 && face_matches(body->face_names(at[0]), "F1:top")) ||
                        (at[1] >= 0 && face_matches(body->face_names(at[1]), "F1:top"));
    if (on_top) {
      edges.push_back(body->edge_name(i));
    }
  }
  CHECK(edges.size() >= 2);
  try {
    const ShapePtr result = fillet("F3", *body, edges, 0.2);
    std::printf("  fillet built\n");
    CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
    CHECK(solid_count(*result) == 1);
  } catch (const std::exception& error) {
    const std::string said = error.what();
    std::printf("  fillet refused: %s\n", said.c_str());
    CHECK(said.find("cannot join the roundings at a vertex where a convex edge and a concave edge meet at ") !=
          std::string::npos);
    CHECK(said.find(" degrees on the face between them") != std::string::npos);
    CHECK(said.find("share no edge") == std::string::npos ||
          said.find("share no edge") > said.find("[placed: "));
  }
}

void test_draft_says_why_the_boss_does_not_help() {
  const ShapePtr body = plate_with_boss();
  DraftSpec spec;
  spec.faces = {"F1:side0"};
  spec.plane = Tool::of_face(body, "F1:bottom");
  spec.angle = 3.0 * kPi / 180.0;
  try {
    const ShapePtr result = draft("F9", *body, spec);
    std::printf("  draft built\n");
    CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
    CHECK(solid_count(*result) == 1);
    // The boss stays, now hanging over the tilted side.
    CHECK(solid_inside(*result, gp_Pnt(499.76, 0, 1.2)));
  } catch (const std::exception& error) {
    const std::string said = error.what();
    std::printf("  draft refused: %s\n", said.c_str());
    const std::string bare = "draft failed; the neighbouring faces cannot follow the drafted faces";
    const std::size_t at = said.find(bare);
    // Never the bare text: words of their own, or the bare text with why
    // the way past the boss fails.
    CHECK(at == std::string::npos ||
          said.find(", and a feature standing at their edge ", at + bare.size()) == at + bare.size());
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(overhanging_boss_words) {
  test::guarded("chamfer says where the kernel stops", test::test_chamfer_says_where_the_kernel_stops);
  test::guarded("draft says why the boss does not help", test::test_draft_says_why_the_boss_does_not_help);
  test::guarded("fillet says the roundings oppose in a sharp corner",
                test::test_fillet_says_the_roundings_oppose_in_a_sharp_corner);
  if (test::failures == 0) {
    std::puts("test_overhanging_boss_words: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
