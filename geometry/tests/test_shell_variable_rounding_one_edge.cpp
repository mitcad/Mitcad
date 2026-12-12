// SPDX-License-Identifier: MIT
// Shell of a 10 mm cube whose one top edge is rounded with a variable radius,
// 2 at one end and 3 at the other, hollowed 1 inside with no face removed
// (mitcad#4459, follow-up of mitcad#4423; a variant of the stress corpus's
// item of mitcad#4393, the geometry rebuilt here). Before OCCT port patch
// 4423 it was refused "the inside of the wall would run through the body's
// faces": the kernel's inward offset was done, but its section with the body
// found them meeting, and the cavity cut into the end face at the narrow end.
// The same edge rounded 2 to 2 (a constant radius: a cylinder) passed. The
// rounding's tangential edges have bounded B-spline curves (its contact with
// the top and the side is not a line), which the offset's edge extension slid
// along themselves by up to one unit of their parameter, about the wall, and
// that slide became their tolerance; patch 4423 builds such a curve anew over
// the extended range. Hence the check that no edge of the shell is as loose
// as the wall.
//
// The shell is one valid solid; its cavity is the inward offset of the
// rounded body: the cube 8 x 8 x 8 with its edge rounded 1 to 2 (the
// rounding's radius less the wall along the inner 8 mm), about 508 mm3, its
// faces the wall apart from the body's within 0.01 mm. The middle of the cube
// is hollow; points in the bottom, the top, the end walls and under the
// rounding at its narrow and its wide end are in the wall, and a point just
// inside the wall under the rounding's narrow end is hollow.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/import.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using mitcad::geometry::FilletSet;
using mitcad::geometry::FilletSize;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;
using mitcad::geometry::ShellSpec;

constexpr double kWall = 1.0;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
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

TopAbs_State state_of(const Shape& solid, const gp_Pnt& p) {
  BRepClass3d_SolidClassifier classifier(solid.occt(), p, 1e-7);
  return classifier.State();
}

// The smallest distance from the body's faces to the cavity's (the faces of
// the wall that do not touch the body's), as compounds of faces.
double cavity_apart(const Shape& body, const Shape& wall) {
  BRep_Builder builder;
  TopoDS_Compound outer;
  TopoDS_Compound inner;
  builder.MakeCompound(outer);
  builder.MakeCompound(inner);
  for (TopExp_Explorer it(body.occt(), TopAbs_FACE); it.More(); it.Next()) {
    builder.Add(outer, it.Current());
  }
  int faces = 0;
  for (TopExp_Explorer it(wall.occt(), TopAbs_FACE); it.More(); it.Next()) {
    BRepExtrema_DistShapeShape touching(it.Current(), outer);
    if (touching.IsDone() && touching.Value() > 1e-6) {
      builder.Add(inner, it.Current());
      ++faces;
    }
  }
  if (faces == 0) {
    return -1.0;
  }
  BRepExtrema_DistShapeShape distance(outer, inner);
  return distance.IsDone() ? distance.Value() : -1.0;
}

// The largest tolerance of the shape's edges.
double largest_edge_tolerance(const TopoDS_Shape& shape) {
  double largest = 0.0;
  for (TopExp_Explorer it(shape, TopAbs_EDGE); it.More(); it.Next()) {
    largest = std::max(largest, BRep_Tool::Tolerance(TopoDS::Edge(it.Current())));
  }
  return largest;
}

// The cube (-5, -5, 0) - (5, 5, 10), the top edge at y = -5 rounded with a
// variable radius r1 at its start and r2 at its end.
ShapePtr rounded_cube(double r1, double r2) {
  const ShapePtr cube = import_body(BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -5.0, 0.0), 10.0, 10.0, 10.0).Shape(), "F1", 0);
  FilletSet set;
  set.edges = {edge_near(*cube, gp_Pnt(0.0, -5.0, 10.0))};
  set.size = FilletSize::Variable;
  set.radius = r1;
  set.radius2 = r2;
  try {
    return mitcad::geometry::fillet("F2", *cube, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the variable rounding %g to %g failed: %s\n", r1, r2, error.what());
  }
  return nullptr;
}

ShapePtr hollowed(const Shape& body, const char* what) {
  ShellSpec spec;
  spec.inside = kWall;
  try {
    return mitcad::geometry::shell("F3", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
  }
  return nullptr;
}

// The rounding's radius at x (the edge from x = -5 to 5), read off the body:
// the distance from the edge's corner (x, -5, 10) to the rounded face along
// the bisector is r (sqrt(2) - 1).
double radius_at(const Shape& body, double x) {
  for (double depth = 0.0; depth < 3.0; depth += 0.001) {
    const double d = depth / std::sqrt(2.0);
    if (state_of(body, gp_Pnt(x, -5.0 + d, 10.0 - d)) == TopAbs_IN) {
      return depth / (std::sqrt(2.0) - 1.0);
    }
  }
  return -1.0;
}

void test_two_to_three() {
  const char* what = "the cube rounded 2 to 3, 1 inside";
  const ShapePtr body = rounded_cube(2.0, 3.0);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  // Which end the rounding is narrow at: the edge's start may be either.
  const double west = radius_at(*body, -4.9);
  const double east = radius_at(*body, 4.9);
  std::printf("%s: the rounding %.2f at x = -4.9, %.2f at x = 4.9\n", what, west, east);
  CHECK(std::abs(std::min(west, east) - 2.0) <= 0.05);
  CHECK(std::abs(std::max(west, east) - 3.0) <= 0.05);
  const ShapePtr hollow = hollowed(*body, what);
  CHECK(hollow != nullptr);
  if (!hollow) {
    return;
  }
  CHECK(BRepCheck_Analyzer(hollow->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(hollow->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  const double cavity = volume_of(body->occt()) - volume_of(hollow->occt());
  const double apart = cavity_apart(*body, *hollow);
  const double tolerance = largest_edge_tolerance(hollow->occt());
  std::printf("%s: the cavity %.3f mm3, %.4f mm from the body's faces, edges within %g mm\n", what, cavity, apart,
              tolerance);
  // The cube 8 x 8 x 8 less its edge rounded 1 to 2 over the inner 8 mm
  // (OCCT's law between the two radii, level at both ends): 507.98 mm3.
  CHECK(std::abs(cavity - 507.98) <= 0.15);
  CHECK(std::abs(apart - kWall) <= 0.01);
  // No edge as loose as the wall (the cause of the refusal).
  CHECK(tolerance <= 0.01);
  CHECK(state_of(*hollow, gp_Pnt(0.0, 0.0, 5.0)) == TopAbs_OUT);
  CHECK(state_of(*hollow, gp_Pnt(0.0, 0.0, 0.5 * kWall)) == TopAbs_IN);
  CHECK(state_of(*hollow, gp_Pnt(0.0, 0.0, 10.0 - 0.5 * kWall)) == TopAbs_IN);
  CHECK(state_of(*hollow, gp_Pnt(-5.0 + 0.5 * kWall, 0.0, 5.0)) == TopAbs_IN);
  CHECK(state_of(*hollow, gp_Pnt(5.0 - 0.5 * kWall, 0.0, 5.0)) == TopAbs_IN);
  // Under the rounding near each end (radius r there, read off the body),
  // along its bisector, half the wall in from the rounded face: in the wall;
  // one and a half walls in: hollow.
  for (const double x : {-3.5, 3.5}) {
    const double r = radius_at(*body, x);
    CHECK(r > 1.9 && r < 3.1);
    const double half = r - (r - 0.5 * kWall) / std::sqrt(2.0);
    const double past = r - (r - 1.5 * kWall) / std::sqrt(2.0);
    CHECK(state_of(*hollow, gp_Pnt(x, -5.0 + half, 10.0 - half)) == TopAbs_IN);
    CHECK(state_of(*hollow, gp_Pnt(x, -5.0 + past, 10.0 - past)) == TopAbs_OUT);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_variable_rounding_one_edge) {
  test::guarded("test_two_to_three", test::test_two_to_three);
  if (test::failures == 0) {
    std::puts("test_shell_variable_rounding_one_edge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
