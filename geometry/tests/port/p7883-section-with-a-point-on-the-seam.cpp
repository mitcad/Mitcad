// SPDX-License-Identifier: MIT
// Port patch 7883 (mitcad#7883): the section of a cylinder and a surface of revolution
// about the same axis, an arc round it, the cylinder's seam (u = 0) inside both faces'
// range. The line is walked in even steps and parted at the seam.
//
// Where one of its points lies on the seam (from -60 to 240 degrees: a fifth of the
// way), the second part began at the point after it without the patch: a gap of a step.
//
// Expected: the arc whole, its parts meeting on the seam. The range that ends at 239
// degrees, whose points miss the seam, is right without the patch too.
//
// The patch's other half, the offsets with sharp joins it was written for, is tested
// in p7800-offset-beside-the-start-of-a-torus.cpp.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Geom_Circle.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

const double kDegree = std::acos(-1.0) / 180.0;

// The section of a cylinder of `radius` and the underside of a spindle torus
// (0.6 / 1.6), both from `from` to `to` degrees round Z.
void check_section(double radius, double from, double to) {
  std::printf("radius %g, from %g to %g degrees\n", radius, from, to);
  const occ::handle<Geom_CylindricalSurface> cylinder =
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), radius);
  const occ::handle<Geom_Circle> circle =
      new Geom_Circle(gp_Ax2(gp_Pnt(0.6, 0, 0), gp_Dir(0, -1, 0), gp_Dir(1, 0, 0)), 1.6);
  const occ::handle<Geom_TrimmedCurve> meridian = new Geom_TrimmedCurve(circle, 250.0 * kDegree, 300.0 * kDegree);
  const occ::handle<Geom_SurfaceOfRevolution> turned =
      new Geom_SurfaceOfRevolution(meridian, gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  const TopoDS_Face first =
      BRepBuilderAPI_MakeFace(cylinder, from * kDegree, to * kDegree, -3.0, 0.0, 1.0e-7).Face();
  const TopoDS_Face second =
      BRepBuilderAPI_MakeFace(turned, from * kDegree, to * kDegree, 250.0 * kDegree, 300.0 * kDegree, 1.0e-7).Face();
  BRepAlgoAPI_Section section(first, second);
  CHECK(section.IsDone());

  double length = 0.0;
  std::vector<gp_Pnt> ends;
  for (TopExp_Explorer edges(section.Shape(), TopAbs_EDGE); edges.More(); edges.Next()) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(edges.Current()));
    length += GCPnts_AbscissaPoint::Length(curve);
    ends.push_back(curve.Value(curve.FirstParameter()));
    ends.push_back(curve.Value(curve.LastParameter()));
  }
  // The ends no other part meets: those of the whole arc.
  int free = 0;
  for (std::size_t i = 0; i < ends.size(); ++i) {
    bool met = false;
    for (std::size_t j = 0; j < ends.size(); ++j) {
      met = met || (i != j && ends[i].Distance(ends[j]) < 1.0e-5);
    }
    free += met ? 0 : 1;
  }
  const double expected = radius * (to - from) * kDegree;
  std::printf("  length %.6f, expected %.6f, %d free ends\n", length, expected, free);
  CHECK(std::abs(length - expected) < 1.0e-5);
  CHECK(free == 2);
}

void test_section_with_a_point_on_the_seam() {
  check_section(0.4, -60.0, 240.0);
  check_section(0.5, -60.0, 240.0);
}

void test_section_that_steps_over_the_seam() { check_section(0.4, -60.0, 239.0); }

} // namespace

MITCAD_PORT_TEST("7883", test_section_with_a_point_on_the_seam);
MITCAD_PORT_TEST("7883", test_section_that_steps_over_the_seam);
