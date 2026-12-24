// SPDX-License-Identifier: MIT
// Measure's circle of round edges and faces stored as splines
// (`analysis_measure`, mitcad#6252): the B-spline forms of a circle, two
// arcs, a cylinder wall (whole and a part of one) and a ball measure as
// their exact forms do within 1e-6 mm (centre, axis, radius and sweep; the
// length or area too), and an ellipse, a straight spline, a B-spline cone
// and a flat spline face have no circle, as their exact forms have none.

#include <array>
#include <cmath>
#include <cstdio>
#include <string>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Cone.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Sphere.hxx>
#include <gp_Vec.hxx>

#include "bridge/analysis.hpp"
#include "bundled_test.hpp"
#include "mitcad/geometry/geometry.hpp"
#include "mitcad_bridge/kernel/analysis.h"
#include "rust/cxx.h"

namespace {

constexpr double kPi = 3.14159265358979323846;

int failures = 0;

void check(bool condition, const char* expression, const std::string& what, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_measure_round_splines.cpp:%d: %s: check failed: %s\n", line, what.c_str(), expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, what, __LINE__)

// The edge or face with its geometry stored as B-splines.
TopoDS_Shape as_spline(const TopoDS_Shape& exact, const std::string& what) {
  const TopAbs_ShapeEnum type = exact.ShapeType();
  const TopoDS_Shape converted = BRepBuilderAPI_NurbsConvert(exact, true).Shape();
  TopExp_Explorer found(converted, type);
  CHECK(found.More());
  if (!found.More()) {
    return exact;
  }
  if (type == TopAbs_EDGE) {
    CHECK(BRepAdaptor_Curve(TopoDS::Edge(found.Current())).GetType() == GeomAbs_BSplineCurve);
  } else {
    CHECK(BRepAdaptor_Surface(TopoDS::Face(found.Current())).GetType() == GeomAbs_BSplineSurface);
  }
  return found.Current();
}

mitcad::bridge::AnalysisMeasure measured(const TopoDS_Shape& shape) {
  return mitcad::bridge::analysis_measure(mitcad::geometry::Shape(shape), rust::Str());
}

gp_Pnt point(const std::array<double, 3>& p) { return gp_Pnt(p[0], p[1], p[2]); }

gp_Vec vector(const std::array<double, 3>& v) { return gp_Vec(v[0], v[1], v[2]); }

// `sweep`: the circle's, 0 for a face.
void same_circle(const TopoDS_Shape& exact, double radius, double sweep, const std::string& what) {
  const mitcad::bridge::AnalysisMeasure wanted = measured(exact);
  const mitcad::bridge::AnalysisMeasure found = measured(as_spline(exact, what));
  CHECK(wanted.has_circle);
  CHECK(found.has_circle);
  if (!wanted.has_circle || !found.has_circle) {
    return;
  }
  CHECK(std::abs(wanted.radius - radius) < 1e-9);
  CHECK(std::abs(wanted.sweep - sweep) < 1e-9);
  CHECK(std::abs(found.radius - radius) < 1e-6);
  CHECK(std::abs(found.sweep - sweep) < 1e-6);
  CHECK(point(found.center).Distance(point(wanted.center)) < 1e-6);
  // The same line; an edge's axis the same way too (it runs
  // counter-clockwise about it), a ball's none.
  CHECK(vector(found.axis).Crossed(vector(wanted.axis)).Magnitude() < 1e-6);
  CHECK(std::abs(vector(found.axis).Magnitude() - vector(wanted.axis).Magnitude()) < 1e-6);
  if (exact.ShapeType() == TopAbs_EDGE) {
    CHECK(vector(found.axis).Dot(vector(wanted.axis)) > 0.0);
    CHECK(std::abs(found.length - radius * sweep) < 1e-6);
  } else {
    CHECK(std::abs(found.area - wanted.area) < 1e-5);
  }
  std::printf("measure_round_splines: %s: radius %.9f, sweep %.9f\n", what.c_str(), found.radius, found.sweep);
}

void no_circle(const TopoDS_Shape& exact, const std::string& what) {
  CHECK(!measured(exact).has_circle);
  const mitcad::bridge::AnalysisMeasure found = measured(as_spline(exact, what));
  CHECK(!found.has_circle);
  CHECK(exact.ShapeType() == TopAbs_EDGE ? found.has_length : found.has_area);
}

} // namespace

MITCAD_BUNDLED_TEST(measure_round_splines) {
  // A hole's rim of 6.2 mm, tilted and off the origin.
  const gp_Ax2 frame(gp_Pnt(185.0, 0.1, 12.1), gp_Dir(1, 2, 2));
  const gp_Circ rim(frame, 3.1);
  same_circle(BRepBuilderAPI_MakeEdge(rim).Edge(), 3.1, 2.0 * kPi, "a whole circle");
  same_circle(BRepBuilderAPI_MakeEdge(rim, 0.4, 0.4 + 0.5 * kPi).Edge(), 3.1, 0.5 * kPi, "a quarter arc");
  same_circle(BRepBuilderAPI_MakeEdge(rim, 0.4, 0.4 + 1.5 * kPi).Edge(), 3.1, 1.5 * kPi, "three quarters of a circle");
  // The hole's wall, whole and a third of it, and a ball.
  const gp_Cylinder wall(gp_Ax3(frame), 3.1);
  same_circle(BRepBuilderAPI_MakeFace(wall, 0.0, 2.0 * kPi, 1.0, 6.0).Face(), 3.1, 0.0, "a cylinder wall");
  same_circle(BRepBuilderAPI_MakeFace(wall, 0.5, 0.5 + 2.0 * kPi / 3.0, 1.0, 6.0).Face(), 3.1, 0.0,
              "a third of a cylinder wall");
  same_circle(BRepBuilderAPI_MakeFace(gp_Sphere(gp_Ax3(frame), 6.5), 0.2, 1.8, -0.6, 0.7).Face(), 6.5, 0.0,
              "a part of a ball");

  no_circle(BRepBuilderAPI_MakeEdge(gp_Elips(frame, 4.0, 2.0)).Edge(), "an ellipse");
  no_circle(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, 0), gp_Pnt(3, 4, 0)).Edge(), "a straight edge");
  no_circle(BRepBuilderAPI_MakeFace(gp_Cone(gp_Ax3(frame), 0.3, 5.0), 0.0, 2.0 * kPi, 1.0, 6.0).Face(), "a cone");
  no_circle(BRepBuilderAPI_MakeFace(gp_Pln(gp_Ax3(frame)), 0.0, 10.0, 0.0, 5.0).Face(), "a flat face");
  if (failures == 0) {
    std::printf("measure_round_splines: all checks passed\n");
  }
  return failures == 0 ? 0 : 1;
}
