// SPDX-License-Identifier: MIT
// The natural law of a variable radius fillet (mitcad#3687): along an open
// chain the radius runs through the start, mid and end radii as their
// natural cubic spline by arc length (no bend at the ends), the law of the
// variable roundings stored in `.f3d` designs. The reported case: a block
// 60 x 40 x 20, its top front edge rounded 5 at x = 0, 6 a quarter along
// (x = 15) and 10 at x = 60. The stored body's volume is 47287.69 mm³; the
// level law (the default) gives about 47240.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::FilletSet;
using mitcad::geometry::FilletSize;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

constexpr double kQuarterLoss = 1.0 - 3.14159265358979323846 / 4.0;

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

// The area of the cross-section x = const of a shape: its volume in a thin
// slab across x, divided by the slab's thickness.
double area_across_x(const Shape& shape, double x) {
  const double h = 0.02;
  const TopoDS_Shape slab = BRepPrimAPI_MakeBox(gp_Pnt(x - h / 2, -1000, -1000), h, 2000, 2000).Shape();
  BRepAlgoAPI_Common common;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(shape.occt());
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(slab);
  common.SetArguments(arguments);
  common.SetTools(tools);
  common.SetNonDestructive(true);
  common.Build();
  GProp_GProps props;
  BRepGProp::VolumeProperties(common.Shape(), props);
  return props.Mass() / h;
}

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

// The natural cubic spline through (0, 5), (15, 6), (60, 10), written out:
// the bend at x = 15 from the C2 condition, none at the ends.
double natural_radius(double x) {
  const double h0 = 15.0, h1 = 45.0;
  const double bend = 6.0 * ((10.0 - 6.0) / h1 - (6.0 - 5.0) / h0) / (2.0 * (h0 + h1));
  if (x <= h0) {
    return 5.0 + ((6.0 - 5.0) / h0 - h0 * bend / 6.0) * x + bend * x * x * x / (6.0 * h0);
  }
  const double rest = 60.0 - x;
  return bend * rest * rest * rest / (6.0 * h1) + (6.0 / h1 - bend * h1 / 6.0) * rest + 10.0 / h1 * (x - h0);
}

void test_natural_law_through_a_mid_radius() {
  const ShapePtr block = import_body(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(60, 40, 20)).Shape(), "F1", 0);
  FilletSet set;
  set.edges = {edge_near(*block, gp_Pnt(30, 0, 20))};
  set.size = FilletSize::Variable;
  set.radius = 5;
  set.radius2 = 10;
  set.mid = {{0.25, 6.0}};
  set.natural = true;
  set.start_vertex = vertex_at(*block, gp_Pnt(0, 0, 20));
  CHECK(!set.start_vertex.empty());
  ShapePtr rounded;
  try {
    rounded = mitcad::geometry::fillet("F2", *block, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the natural variable rounding failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(mitcad::geometry::detail::is_valid(rounded->occt()));
  // The volume: each cross-section misses (1 - pi / 4) r(x)^2 of the
  // block's (Simpson's rule over the law).
  const int steps = 6000;
  double integral = 0.0;
  for (int k = 0; k <= steps; ++k) {
    const double x = 60.0 * k / steps;
    const double weight = k == 0 || k == steps ? 1.0 : (k % 2 == 1 ? 4.0 : 2.0);
    integral += weight * natural_radius(x) * natural_radius(x);
  }
  integral *= 60.0 / steps / 3.0;
  const double expected = 48000.0 - kQuarterLoss * integral;
  CHECK_NEAR_TOL(volume_of(*rounded), expected, 2e-4);
  // The stored body of the reported design.
  CHECK_NEAR_TOL(volume_of(*rounded), 47287.69, 2e-4);
  // The radius at the given positions and between them.
  for (const double x : {5.0, 15.0, 30.0, 45.0}) {
    const double r = natural_radius(x);
    CHECK_NEAR_TOL(800 - area_across_x(*rounded, x), kQuarterLoss * r * r, 2e-3);
  }
  CHECK(near(natural_radius(15.0), 6.0, 1e-12));

  // The level law (the default) differs between the radii.
  set.natural = false;
  const ShapePtr level = mitcad::geometry::fillet("F2", *block, std::vector<FilletSet>{set});
  CHECK(std::abs(volume_of(*level) - expected) > 20.0);

  // From the other end: 5 at x = 60, 6 at x = 45.
  set.natural = true;
  set.start_vertex = vertex_at(*block, gp_Pnt(60, 0, 20));
  const ShapePtr reversed = mitcad::geometry::fillet("F2", *block, std::vector<FilletSet>{set});
  CHECK_NEAR_TOL(volume_of(*reversed), expected, 2e-4);
  for (const double x : {15.0, 30.0, 55.0}) {
    const double r = natural_radius(60.0 - x);
    CHECK_NEAR_TOL(800 - area_across_x(*reversed, x), kQuarterLoss * r * r, 2e-3);
  }
}

// Without mid radii the natural law is straight: 5 to 10 linearly along
// the edge (the reported design's sibling of one variable rounding without
// a mid radius; its stored rounding removes 749.39 mm³, the straight law
// 751.06). The level law of two radii along one edge (OCCT's own) is not
// straight and removes about 6.7 mm³ more.
void test_natural_law_without_mid_radii() {
  const ShapePtr block = import_body(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(60, 40, 20)).Shape(), "F1", 0);
  FilletSet set;
  set.edges = {edge_near(*block, gp_Pnt(30, 0, 20))};
  set.size = FilletSize::Variable;
  set.radius = 5;
  set.radius2 = 10;
  set.natural = true;
  set.start_vertex = vertex_at(*block, gp_Pnt(0, 0, 20));
  const double straight = 48000.0 - kQuarterLoss * 60 * (25 + 50 + 100) / 3.0;
  const ShapePtr rounded = mitcad::geometry::fillet("F2", *block, std::vector<FilletSet>{set});
  CHECK(mitcad::geometry::detail::is_valid(rounded->occt()));
  CHECK_NEAR_TOL(volume_of(*rounded), straight, 2e-5);
  for (const double x : {10.0, 30.0, 50.0}) {
    const double r = 5.0 + 5.0 * x / 60.0;
    CHECK_NEAR_TOL(800 - area_across_x(*rounded, x), kQuarterLoss * r * r, 2e-3);
  }
  // From the other end: 5 at x = 60.
  set.start_vertex = vertex_at(*block, gp_Pnt(60, 0, 20));
  const ShapePtr reversed = mitcad::geometry::fillet("F2", *block, std::vector<FilletSet>{set});
  CHECK_NEAR_TOL(volume_of(*reversed), straight, 2e-5);
  const double r = 5.0 + 5.0 * (60.0 - 10.0) / 60.0;
  CHECK_NEAR_TOL(800 - area_across_x(*reversed, 10.0), kQuarterLoss * r * r, 2e-3);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_natural_variable) {
  test::guarded("test_natural_law_through_a_mid_radius", test::test_natural_law_through_a_mid_radius);
  test::guarded("test_natural_law_without_mid_radii", test::test_natural_law_without_mid_radii);
  if (test::failures == 0) {
    std::puts("test_fillet_natural_variable: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
