// SPDX-License-Identifier: MIT
// Variable radius fillets that narrow to a point where their start or end
// radius is zero (mitcad#3798): 0 at the start, 1 half way, 0 at the end.
// Along an open chain (the half circle of an oval boss's rim alone, Tangent
// Chain off) the rounding reaches the original edge at both ends; round a
// closed chain (a cylinder's rim, the oval's whole rim with Tangent Chain on)
// the start and the end are one point, a single zero. The radius is checked
// by points just inside the faces, which the rounding takes away only where
// it is large enough, and the chain's zero ends by points on the original
// edge, which stay on the body's boundary. Negative radii, a set with no
// radius above zero, a zero mid radius, unequal ends round a closed chain and
// a law that would dip below zero are refused in words. With Tangent Chain
// off, one zero end and no Start Vertex (mitcad#3850), the zero goes to the
// kernel's start of the selected edges, and a radius above zero where they
// run on smoothly is refused saying what to do. With both radii above zero
// the rounding ends there with the radius asked for (mitcad#8064).

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/util.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"

namespace test {
namespace {

using mitcad::geometry::FilletSet;
using mitcad::geometry::FilletSize;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

TopAbs_State state_of(const Shape& shape, const gp_Pnt& p) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), p, 1e-6);
  return classifier.State();
}

// Whether the point is inside the shape's material.
bool inside(const Shape& shape, const gp_Pnt& p) { return state_of(shape, p) == TopAbs_IN; }

// The name of the body's edge whose middle (by parameter) lies nearest to p.
std::string edge_near(const Shape& body, const gp_Pnt& p) {
  std::string best;
  double nearest = 1e100;
  for (int i = 0; i < body.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(body.edge(i));
    const double distance = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p);
    if (distance < nearest) {
      nearest = distance;
      best = body.edge_name(i);
    }
  }
  return best;
}

// The name of the body's vertex at p.
std::string vertex_at(const Shape& body, const gp_Pnt& p) {
  for (int i = 0; i < body.vertex_count(); ++i) {
    if (BRep_Tool::Pnt(body.vertex(i)).Distance(p) < 1e-6) {
      return body.vertex_name(i);
    }
  }
  return std::string();
}

// Rounds the sets, the error printed when it fails.
ShapePtr rounded(const char* what, const Shape& body, const FilletSet& set) {
  try {
    return mitcad::geometry::fillet("F2", body, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s failed: %s\n", what, error.what());
    return nullptr;
  }
}

// 0 at the start and the end, 1 half way.
FilletSet zero_one_zero(const std::string& edge) {
  FilletSet set;
  set.edges = {edge};
  set.size = FilletSize::Variable;
  set.radius = 0.0;
  set.radius2 = 0.0;
  set.mid = {{0.5, 1.0}};
  return set;
}

// A cylinder of radius 10 and height 10, its top rim (one closed edge, the
// start at its seam, x = 10, y = 0) rounded 0 at the seam and 1 half way
// round: the start and end radius one zero.
void test_closed_chain_of_a_cylinder() {
  const ShapePtr body =
    import_body(BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 10, 10).Shape(), "F1", 0);
  FilletSet set = zero_one_zero(edge_near(*body, gp_Pnt(-10, 0, 10)));
  const ShapePtr result = rounded("the 0 -> 1 -> 0 rounding of the cylinder's rim", *body, set);
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(mitcad::geometry::detail::is_valid(result->occt()));
  CHECK(volume_of(*result) < volume_of(*body) - 1e-4);
  // Taken half way round, kept beside the seam, where the rounding narrows
  // to the rim's point.
  const double depth = 0.05;
  CHECK(!inside(*result, gp_Pnt(-10 + depth, 0, 10 - depth)));
  CHECK(inside(*result, gp_Pnt(10 - depth, 0, 10 - depth)));
  CHECK(state_of(*result, gp_Pnt(10, 0, 10)) == TopAbs_ON);

  // Unequal ends meet at the same point round a closed chain: refused in
  // words, also without mid radii (with them: geometry.fillet_closed_variable;
  // round a chain of several edges: test_oval_boss_rim).
  set.radius2 = 1.0;
  set.mid.clear();
  CHECK(throws_with([&] { mitcad::geometry::fillet("F2", *body, std::vector<FilletSet>{set}); },
                    "start and end radii meet at the same point"));
}

// An oval boss: two half circles of radius 5 about (0, 0) and (20, 0)
// joined by lines 20 long, 10 high. Its rim's half circle at x < 0 is the
// reported edge: Tangent Chain on, the rounding runs all round the rim
// (one closed chain of four edges), the zero at the start vertex given;
// off, the half circle alone (an open chain ending where the lines go on
// tangentially), 0 at both its ends.
void test_oval_boss_rim() {
  const gp_Pnt a(0, 5, 0), b(0, -5, 0), c(20, -5, 0), d(20, 5, 0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(a, gp_Pnt(-5, 0, 0), b).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(b, c).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(c, gp_Pnt(25, 0, 0), d).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(d, a).Edge());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const ShapePtr boss = import_body(BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 10)).Shape(), "F1", 0);
  const double whole = volume_of(*boss);
  const std::string arc = edge_near(*boss, gp_Pnt(-5, 0, 10));
  const double depth = 0.05;

  // Tangent Chain off: the half circle alone.
  FilletSet alone = zero_one_zero(arc);
  alone.tangent_chain = false;
  const ShapePtr half = rounded("the 0 -> 1 -> 0 rounding of the oval's half circle alone", *boss, alone);
  CHECK(half != nullptr);
  if (half) {
    CHECK(mitcad::geometry::detail::is_valid(half->occt()));
    CHECK(volume_of(*half) < whole - 1e-4);
    // Taken at the half circle's middle; the lines' edges are not rounded.
    CHECK(!inside(*half, gp_Pnt(-5 + depth, 0, 10 - depth)));
    CHECK(inside(*half, gp_Pnt(10, 5 - depth, 10 - depth)));
    CHECK(inside(*half, gp_Pnt(10, -5 + depth, 10 - depth)));
    // It reaches the rim at the half circle's ends.
    CHECK(state_of(*half, gp_Pnt(0, 5, 10)) == TopAbs_ON);
    CHECK(state_of(*half, gp_Pnt(0, -5, 10)) == TopAbs_ON);
  }

  // Tangent Chain on: the whole rim, 0 at the half circle's end (0, 5),
  // 1 half way round, at (20, -5).
  FilletSet chain = zero_one_zero(arc);
  chain.start_vertex = vertex_at(*boss, gp_Pnt(0, 5, 10));
  CHECK(!chain.start_vertex.empty());
  const ShapePtr rim = rounded("the 0 -> 1 -> 0 rounding of the oval's whole rim", *boss, chain);
  CHECK(rim != nullptr);
  if (rim) {
    CHECK(mitcad::geometry::detail::is_valid(rim->occt()));
    CHECK(volume_of(*rim) < whole - 1e-4);
    CHECK(!inside(*rim, gp_Pnt(20, -5 + depth, 10 - depth)));
    CHECK(inside(*rim, gp_Pnt(0.2, 5 - depth, 10 - depth)));
    CHECK(state_of(*rim, gp_Pnt(0, 5, 10)) == TopAbs_ON);
  }

  // 0 and 1 at the same point of that closed chain of four edges: refused
  // in words (the check of a chain, not that of one closed edge).
  chain.radius2 = 1.0;
  CHECK(throws_with([&] { mitcad::geometry::fillet("F2", *boss, std::vector<FilletSet>{chain}); },
                    "start and end radii meet at the same point"));
}

// Tangent Chain off, one zero end and no Start Vertex (mitcad#3850): the
// zero goes to the geometry kernel's start of the selected edges (or its
// end, for a zero End Radius), known only once their contour is made. A
// boss with a half circle of radius 5 about (0, 0) at one end and a square
// end at x = 20, 10 high: its top rim's straight edge at y = -5 runs on
// smoothly into the half circle at (0, -5) and meets the square end at a
// corner at (20, -5). Rounded 0 -> 1 and 1 -> 0, the one whose zero lies at
// the smooth end builds (the rounding vanishes there, the half circle is
// not rounded, 1 at the corner); the other, 1 at the smooth end, ends
// against the half circle's face there where the kernel's own end builds
// it (mitcad#2972), else is refused in words saying what to do. The oval's
// half circle alone 0 -> 1 (1 where a line runs on from it) is refused so.
void test_one_zero_end_without_start_vertex() {
  const gp_Pnt a(0, 5, 0), b(0, -5, 0), c(20, -5, 0), d(20, 5, 0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(a, gp_Pnt(-5, 0, 0), b).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(b, c).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(c, d).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(d, a).Edge());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const ShapePtr boss = import_body(BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 10)).Shape(), "F1", 0);
  const double whole = volume_of(*boss);
  const double depth = 0.05;
  FilletSet up;
  up.edges = {edge_near(*boss, gp_Pnt(10, -5, 10))};
  up.size = FilletSize::Variable;
  up.tangent_chain = false;
  up.radius = 0.0;
  up.radius2 = 1.0;
  FilletSet down = up;
  down.radius = 1.0;
  down.radius2 = 0.0;
  const char* const refusal = "can end only with a radius of 0";
  int zero_at_smooth_end = 0;
  for (const FilletSet* set : {&up, &down}) {
    const char* const what = set == &up ? "0 -> 1" : "1 -> 0";
    ShapePtr result;
    std::string error;
    try {
      result = mitcad::geometry::fillet("F2", *boss, std::vector<FilletSet>{*set});
    } catch (const std::exception& failure) {
      error = failure.what();
    }
    if (!result) {
      // The radius 1 at the smooth end: refused, saying what to do.
      std::printf("%s: refused: %s\n", what, error.c_str());
      CHECK(error.find(refusal) != std::string::npos);
      continue;
    }
    std::printf("%s: built, volume %.6f\n", what, volume_of(*result));
    CHECK(mitcad::geometry::detail::is_valid(result->occt()));
    CHECK(volume_of(*result) < whole - 1e-4);
    // (The radius 1 at the smooth end may also end against the half
    // circle's face there, mitcad#2972: then that end is taken.)
    if (!inside(*result, gp_Pnt(0.3, -5 + depth, 10 - depth))) {
      continue;
    }
    // Vanishing at the smooth end, which stays on the body, the half
    // circle not rounded; 1 at the corner, taken there.
    ++zero_at_smooth_end;
    CHECK(state_of(*result, gp_Pnt(0, -5, 10)) == TopAbs_ON);
    CHECK(inside(*result, gp_Pnt(-5 + depth, 0, 10 - depth)));
    CHECK(!inside(*result, gp_Pnt(19, -5 + depth, 10 - depth)));
  }
  // The zero at the kernel's start for one of them, at its end for the
  // other: at the smooth end for exactly one, which builds.
  CHECK(zero_at_smooth_end == 1);

  // The oval's half circle alone, 0 -> 1: smooth at both ends.
  BRepBuilderAPI_MakeWire oval;
  oval.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(a, gp_Pnt(-5, 0, 0), b).Value()).Edge());
  oval.Add(BRepBuilderAPI_MakeEdge(b, c).Edge());
  oval.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(c, gp_Pnt(25, 0, 0), d).Value()).Edge());
  oval.Add(BRepBuilderAPI_MakeEdge(d, a).Edge());
  const ShapePtr rimmed = import_body(
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(oval.Wire(), true).Face(), gp_Vec(0, 0, 10)).Shape(), "F1", 0);
  FilletSet half = up;
  half.edges = {edge_near(*rimmed, gp_Pnt(-5, 0, 10))};
  CHECK(throws_with([&] { mitcad::geometry::fillet("F2", *rimmed, std::vector<FilletSet>{half}); }, refusal));
}

// A variable radius above zero at both ends whose selected edge runs on
// smoothly at one of them (mitcad#8064, Tangent Chain off): the boss's
// straight edge of test_one_zero_end_without_start_vertex between the corner
// at (20, -5) and the half circle, with 2 at the one end and 0.5 at the
// other. Each end has the radius asked for, the half circle stays sharp.
void test_radius_above_zero_at_a_smooth_end() {
  const gp_Pnt a(0, 5, 0), b(0, -5, 0), c(20, -5, 0), d(20, 5, 0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(a, gp_Pnt(-5, 0, 0), b).Value()).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(b, c).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(c, d).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(d, a).Edge());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const ShapePtr boss = import_body(BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 10)).Shape(), "F1", 0);
  const auto vertex = [&boss](const gp_Pnt& p) {
    for (int v = 0; v < boss->vertex_count(); ++v) {
      if (BRep_Tool::Pnt(TopoDS::Vertex(boss->vertex(v))).Distance(p) < 1e-6) {
        return boss->vertex_name(v);
      }
    }
    return std::string();
  };
  FilletSet set;
  set.edges = {edge_near(*boss, gp_Pnt(10, -5, 10))};
  set.size = FilletSize::Variable;
  set.tangent_chain = false;
  for (const bool large_at_corner : {true, false}) {
    for (const bool from_corner : {true, false}) {
      set.start_vertex = vertex(from_corner ? gp_Pnt(20, -5, 10) : gp_Pnt(0, -5, 10));
      CHECK(!set.start_vertex.empty());
      set.radius = large_at_corner == from_corner ? 2.0 : 0.5;
      set.radius2 = large_at_corner == from_corner ? 0.5 : 2.0;
      const ShapePtr made = mitcad::geometry::fillet("F2", *boss, std::vector<FilletSet>{set});
      CHECK(mitcad::geometry::detail::is_valid(made->occt()));
      // The rounding of radius r is 0.293 r deep below the edge, along both
      // faces.
      const auto rounded_with = [&made](double x, double r) {
        const double depth = r * (1.0 - std::sqrt(0.5));
        const double less = 0.93 * depth;
        const double more = 1.07 * depth;
        return !inside(*made, gp_Pnt(x, -5 + less, 10 - less)) && inside(*made, gp_Pnt(x, -5 + more, 10 - more));
      };
      CHECK(rounded_with(19.8, large_at_corner ? 2.0 : 0.5));
      CHECK(rounded_with(0.2, large_at_corner ? 0.5 : 2.0));
      CHECK(inside(*made, gp_Pnt(-5 + 0.05, 0, 10 - 0.05)));
    }
  }
}

// What is refused, in words.
void test_refused() {
  const ShapePtr block = import_body(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(20, 10, 10)).Shape(), "F1", 0);
  FilletSet set = zero_one_zero(edge_near(*block, gp_Pnt(10, 0, 10)));
  const auto refused = [&](const FilletSet& given, const char* text) {
    return throws_with([&] { mitcad::geometry::fillet("F2", *block, std::vector<FilletSet>{given}); }, text);
  };
  FilletSet negative = set;
  negative.radius = -1.0;
  CHECK(refused(negative, "start radius must not be negative"));
  negative = set;
  negative.radius2 = -0.5;
  CHECK(refused(negative, "end radius must not be negative"));
  FilletSet nothing = set;
  nothing.mid.clear();
  CHECK(refused(nothing, "needs a mid radius above zero"));
  FilletSet zero_mid = set;
  zero_mid.mid = {{0.5, 0.0}};
  CHECK(refused(zero_mid, "fillet mid radius must be greater than zero"));
  // 4 at a fifth of the way and 0.2 at three tenths: the smooth law swings
  // far below zero beyond them on its way to the zero end.
  FilletSet dipping = set;
  dipping.mid = {{0.2, 4.0}, {0.3, 0.2}};
  CHECK(refused(dipping, "would drop below zero"));
  dipping.natural = true;
  CHECK(refused(dipping, "would drop below zero"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_variable_zero_end) {
  test::guarded("test_closed_chain_of_a_cylinder", test::test_closed_chain_of_a_cylinder);
  test::guarded("test_oval_boss_rim", test::test_oval_boss_rim);
  test::guarded("test_one_zero_end_without_start_vertex", test::test_one_zero_end_without_start_vertex);
  test::guarded("test_radius_above_zero_at_a_smooth_end", test::test_radius_above_zero_at_a_smooth_end);
  test::guarded("test_refused", test::test_refused);
  if (test::failures == 0) {
    std::puts("test_fillet_variable_zero_end: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
