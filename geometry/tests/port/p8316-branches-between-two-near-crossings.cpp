// SPDX-License-Identifier: MIT
// Port patch 8316 (W-316): next to a crossing of two surfaces every branch of their
// section is there, also at a tolerance so wide that the walk does not start on it.
//
// A cylinder of radius 0.9991 to 0.9998 lies across a torus of radii 6 and 1, both on the
// plane z = 0. They cross in two points there, 0.10 to 0.21 mm apart. The section is seven
// branches: from each point one along the cylinder and two round the tube, and the piece
// between the points. At 0.000001 mm and more one to four of them were missing.
//
// Points nearer to each other than the zone in which the surfaces part by less than the
// tolerance are not told apart (port patch 7122) and not in this test.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAPI_IntSS.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <IntTools_Curve.hxx>
#include <IntTools_FaceFace.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

using Curves = std::vector<occ::handle<Geom_Curve>>;

const double kDown = -0.5 * std::acos(-1.0); // the lowest circle of a ring

// Radius r along y, its lowest line at x = -r.
occ::handle<Geom_Surface> rod(double r) {
  return new Geom_RectangularTrimmedSurface(
      new Geom_CylindricalSurface(gp_Ax3(gp_Pnt(-r, 0.0, r), gp::DY(), gp_Dir(0.0, 0.0, -1.0)), r), -0.9, 0.9, 3.0, 7.0);
}

// A tube of radius 1 bent to `major` round (x, 5), the part of it next to (x - major, 5, 0).
occ::handle<Geom_Surface> ring(double x, double major) {
  return new Geom_RectangularTrimmedSurface(
      new Geom_ToroidalSurface(gp_Ax3(gp_Pnt(x, 5.0, 1.0), gp::DZ(), gp_Dir(-1.0, 0.0, 0.0)), major, 1.0), -0.4, 0.4,
      kDown - 0.9, kDown + 0.9);
}

Curves section_of(const occ::handle<Geom_Surface>& one, const occ::handle<Geom_Surface>& other, double tolerance) {
  Curves              curves;
  const GeomAPI_IntSS section(one, other, tolerance);
  CHECK(section.IsDone());
  for (int i = 1; section.IsDone() && i <= section.NbLines(); ++i) {
    curves.push_back(section.Line(i));
  }
  return curves;
}

double length_of(const Curves& curves) {
  double length = 0.0;
  for (const occ::handle<Geom_Curve>& curve : curves) {
    length += GCPnts_AbscissaPoint::Length(GeomAdaptor_Curve(curve));
  }
  return length;
}

// Seven branches, four of them end in each of the points (x, 5 - y, 0) and (x, 5 + y, 0).
void check_branches(const char* what, const Curves& curves, double x, double y) {
  int ends[2] = {0, 0};
  for (const occ::handle<Geom_Curve>& curve : curves) {
    for (const double at : {curve->FirstParameter(), curve->LastParameter()}) {
      for (int i = 0; i < 2; ++i) {
        ends[i] += curve->Value(at).Distance(gp_Pnt(x, i == 0 ? 5.0 - y : 5.0 + y, 0.0)) < 1.0e-5 ? 1 : 0;
      }
    }
  }
  std::printf("%s: %d lines, %.4f mm, %d and %d ends in the points\n", what, static_cast<int>(curves.size()),
              length_of(curves), ends[0], ends[1]);
  CHECK(curves.size() == 7);
  CHECK(ends[0] == 4);
  CHECK(ends[1] == 4);
}

// The section of the rod and the ring of radius 6: 7.618 mm in all, its points on both
// within a tenth of the tolerance.
void check_rod(double r, double tolerance) {
  const double y   = std::sqrt(36.0 - (5.0 + r) * (5.0 + r));
  const auto   one = GeomConvert::SurfaceToBSplineSurface(rod(r));
  const auto   two = GeomConvert::SurfaceToBSplineSurface(ring(5.0, 6.0));
  for (const bool reversed : {false, true}) {
    char name[80];
    std::snprintf(name, sizeof name, "radius %.5f, tolerance %.1e%s", r, tolerance, reversed ? ", reversed" : "");
    const Curves curves = reversed ? section_of(two, one, tolerance) : section_of(one, two, tolerance);
    check_branches(name, curves, -r, y);
    CHECK(std::abs(length_of(curves) - 7.618) < 1.0e-3);
    double off = 0.0;
    for (const occ::handle<Geom_Curve>& curve : curves) {
      for (int i = 0; i <= 40; ++i) {
        const gp_Pnt p = curve->Value(curve->FirstParameter() + (curve->LastParameter() - curve->FirstParameter()) * i / 40);
        off = std::max(off, std::abs(std::hypot(p.X() + r, p.Z() - r) - r));
        off = std::max(off, std::abs(std::hypot(std::hypot(p.X() - 5.0, p.Y() - 5.0) - 6.0, p.Z() - 1.0) - 1.0));
      }
    }
    std::printf("  off the surfaces by %.1e mm\n", off);
    CHECK(off < std::max(1.0e-7, 0.1 * tolerance));
  }
}

// The report: 4.92, 7.41, 6.72 and 4.92 mm.
void test_reported_sections_are_whole() {
  check_rod(0.9996, 1.0e-5);
  check_rod(0.9991, 1.0e-6);
  check_rod(0.9998, 3.5e-6);
  check_rod(0.9998, 4.7e-6);
}

// The points 6.1, 1.2, 2.0 and 1.2 zones apart, on both sides of the three zones from
// which a branch is looked for. At 0.0001 mm the zone is 0.12 mm wide and a branch has
// turned off its ray by 0.06 where it is taken up.
void test_points_a_few_zones_apart() {
  check_rod(0.9991, 1.0e-5);
  check_rod(0.9995, 1.0e-4);
  check_rod(0.9998, 1.0e-5);
  check_rod(0.9998, 2.5e-5);
}

// A second geometry: a ring of radius 4 inside the one of radius 6.
void test_two_rings() {
  for (const double apart : {2.0002, 2.0004}) {
    const double x = (apart * apart + 20.0) / (2.0 * apart); // from the middle of the large one
    for (const double tolerance : {1.0e-6, 4.0e-6}) {
      char name[80];
      std::snprintf(name, sizeof name, "rings %.4f apart, tolerance %.1e", apart, tolerance);
      check_branches(name,
                     section_of(GeomConvert::SurfaceToBSplineSurface(ring(5.0, 6.0)),
                                GeomConvert::SurfaceToBSplineSurface(ring(5.0 - apart, 4.0)), tolerance),
                     5.0 - x, std::sqrt(36.0 - x * x));
    }
  }
}

// Another caller, the face/face step of the booleans, with the B-splines and with the
// cylinder and the torus themselves, whose walk is another one: there the piece between the
// points was found three times with a radius of 0.9998.
void test_faces_within_a_fuzzy_value() {
  for (const bool as_spline : {true, false}) {
    for (const double r : {0.9996, 0.9998}) {
      occ::handle<Geom_Surface> surfaces[2] = {rod(r), ring(5.0, 6.0)};
      TopoDS_Face               faces[2];
      for (int i = 0; i < 2; ++i) {
        if (as_spline) {
          surfaces[i] = GeomConvert::SurfaceToBSplineSurface(surfaces[i]);
        }
        faces[i] = BRepBuilderAPI_MakeFace(surfaces[i], 1.0e-7).Face();
      }
      IntTools_FaceFace pair;
      pair.SetParameters(true, true, true, 1.0e-7);
      pair.SetFuzzyValue(1.0e-5);
      pair.Perform(faces[0], faces[1], false);
      CHECK(pair.IsDone());
      Curves curves;
      for (int i = 1; pair.IsDone() && i <= pair.Lines().Length(); ++i) {
        curves.push_back(pair.Lines()(i).Curve());
      }
      char name[80];
      std::snprintf(name, sizeof name, "faces, radius %.4f, %s", r, as_spline ? "B-splines" : "cylinder and torus");
      check_branches(name, curves, -r, std::sqrt(36.0 - (5.0 + r) * (5.0 + r)));
    }
  }
}

} // namespace

MITCAD_PORT_TEST("8316", test_reported_sections_are_whole);
MITCAD_PORT_TEST("8316", test_points_a_few_zones_apart);
MITCAD_PORT_TEST("8316", test_two_rings);
MITCAD_PORT_TEST("8316", test_faces_within_a_fuzzy_value);
