// SPDX-License-Identifier: MIT
// The top rims of three holes through a plate rounded together, each rim a
// closed edge (mitcad#5977).
//
// A closed edge has no end: its chain goes on through its one vertex into
// itself. The search for the end planes a rounding ran past
// (ended_where_run_past, end_planes) took each closed rim for a chain
// ending at its vertex, at both of its ends, and the builds ended on such
// ends cost seconds on a large body. (The design mitcad#5977 reports has
// open arcs, not closed rims: geometry.fillet_end_face_runs_on_smoothly.)
//
// The plate x 0..60, y 0..20, z 0..5 with holes of radius R = 3 at
// x = 10, 30, 50 (y = 10); the three top rims rounded with r = 1. Checks:
// each rim a closed edge (the case's premise), one valid closed solid, the
// volume removed exact by Pappus (each rim 2 pi (R + c) r^2 (1 - pi / 4),
// c = r (10 - 3 pi) / (3 (4 - pi)) the distance of the removed section's
// centroid from the hole's wall), and the rounding's faces named after the
// feature. The ctest runs it with MITCAD_TRACE_END_PLANES set and fails on
// a line saying a picked edge's end was looked at ("end planes: end of
// edge"): no picked edge here has an end.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kHoleRadius = 3.0;
constexpr double kRounding = 1.0;
constexpr double kHeight = 5.0;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

bool one_closed_solid(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1;
}

Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

Segment circle(const std::string& name, double cx, double cy, double radius) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Circle;
  s.center = gp_Pnt2d(cx, cy);
  s.radius = radius;
  return s;
}

// The plate with its three holes, extruded up from z = 0 by kHeight.
ShapePtr plate() {
  Region region;
  region.name = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1],c5,c6,c7}";
  Loop outer;
  outer.segments.push_back(line("c1[c4,c2]", 0.0, 0.0, 60.0, 0.0));
  outer.segments.push_back(line("c2[c1,c3]", 60.0, 0.0, 60.0, 20.0));
  outer.segments.push_back(line("c3[c2,c4]", 60.0, 20.0, 0.0, 20.0));
  outer.segments.push_back(line("c4[c3,c1]", 0.0, 20.0, 0.0, 0.0));
  region.loops.push_back(outer);
  const char* names[] = {"c5", "c6", "c7"};
  for (int k = 0; k < 3; ++k) {
    Loop hole;
    hole.segments.push_back(circle(names[k], 10.0 + 20.0 * k, 10.0, kHoleRadius));
    region.loops.push_back(hole);
  }
  ExtrudeSpec spec;
  spec.feature = "F1";
  spec.frame = Frame();
  spec.direction = gp_Dir(0, 0, 1);
  spec.regions = {std::move(region)};
  spec.start = 0.0;
  spec.end = kHeight;
  return extrude(spec);
}

// The names of the holes' top rims: circles of radius kHoleRadius at
// z = kHeight; `closed` counts those whose two vertices are one.
std::vector<std::string> top_rims(const Shape& body, int& closed) {
  std::vector<std::string> rims;
  closed = 0;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = TopoDS::Edge(body.edge(e));
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() != GeomAbs_Circle || std::abs(curve.Circle().Radius() - kHoleRadius) > 1e-7 ||
        std::abs(curve.Circle().Location().Z() - kHeight) > 1e-7) {
      continue;
    }
    rims.push_back(body.edge_name(e));
    closed += TopExp::FirstVertex(edge).IsSame(TopExp::LastVertex(edge)) ? 1 : 0;
  }
  return rims;
}

bool has_rounding_face(const Shape& shape) {
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.compare(0, 10, "F2:fillet(") == 0) {
        return true;
      }
    }
  }
  return false;
}

void test_three_closed_rims_rounded_together() {
  const ShapePtr body = plate();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  int closed = 0;
  const std::vector<std::string> rims = top_rims(*body, closed);
  CHECK(rims.size() == 3);
  CHECK(closed == 3);
  if (rims.size() != 3) {
    return;
  }
  FilletSet set;
  set.edges = rims;
  set.radius = kRounding;
  ShapePtr result;
  try {
    result = fillet("F2", *body, {set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the rounding of the three rims failed: %s\n", error.what());
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(one_closed_solid(result->occt()));
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  const double centroid = kRounding * (10.0 - 3.0 * kPi) / (3.0 * (4.0 - kPi));
  const double section = kRounding * kRounding * (1.0 - kPi / 4.0);
  const double expected = 3.0 * 2.0 * kPi * (kHoleRadius + centroid) * section;
  const double removed = volume_of(body->occt()) - volume_of(result->occt());
  std::printf("three closed rims rounded with %g: %.9f removed, %.9f expected\n", kRounding, removed, expected);
  CHECK_NEAR_TOL(removed, expected, 1e-6);
  CHECK(has_rounding_face(*result));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_closed_rims) {
  test::guarded("test_three_closed_rims_rounded_together", test::test_three_closed_rims_rounded_together);
  if (test::failures == 0) {
    std::puts("test_fillet_closed_rims: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
