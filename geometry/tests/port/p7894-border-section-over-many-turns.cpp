// SPDX-License-Identifier: MIT
// Port patch 7894 (mitcad#7894): the section of a cylinder and a helicoid
// whose border, a helix of many turns, lies on that cylinder (a flat ring on
// the end of a rectangular-wire spring of the ring's own radii). The border is
// split at the cylinder's seam, turn by turn. A crossing beyond the ring's
// height was not found there, and another one, turns away, was taken for it:
// one line over all the turns was left, its curve on the cylinder up to 12 mm
// off, and the section ended 0.3 to 3 mm beside its place.
//
// test_section_of_a_ring_and_a_spring_of_many_turns: the ramp of the spring at
// its start and the one at its end, each with the ring's outer and its inner
// cylinder, either face first, 3 to 30 turns: one line, from the wire's corner
// to the ring's rim, with both its curves on the faces within 1e-6 mm of it.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Surface.hxx>
#include <IntTools_Curve.hxx>
#include <IntTools_FaceFace.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_HArray1.hxx>
#include <NCollection_Sequence.hxx>
#include <Precision.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kInner = 2.6;
constexpr double kOuter = 4.8;
constexpr double kHeight = 6.5; // of the wire and of the ring
constexpr double kPitch = 12.695652173913043;
constexpr double kRise = kPitch / (2.0 * kPi); // for a radian

// The helix of the radius `radius` from the height `z`, a cubic B-spline within
// 2e-8 mm of it, its parameter the angle.
occ::handle<Geom_BSplineCurve> helix(double radius, double z, int turns) {
  const int spans = 184 * turns;
  const occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, spans + 1);
  const occ::handle<NCollection_HArray1<double>> angles = new NCollection_HArray1<double>(1, spans + 1);
  for (int i = 0; i <= spans; ++i) {
    const double angle = 2.0 * kPi * turns * i / spans;
    angles->SetValue(i + 1, angle);
    points->SetValue(i + 1, gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), z + kRise * angle));
  }
  GeomAPI_Interpolate through(points, angles, false, 1.0e-12);
  through.Load(gp_Vec(0.0, radius, kRise), gp_Vec(0.0, radius, kRise), false);
  through.Perform();
  return through.IsDone() ? through.Curve() : occ::handle<Geom_BSplineCurve>();
}

// The wire's face between its helices at the height `z`.
occ::handle<Geom_BSplineSurface> ramp(double z, int turns) {
  const occ::handle<Geom_BSplineCurve> inner = helix(kInner, z, turns);
  const occ::handle<Geom_BSplineCurve> outer = helix(kOuter, z, turns);
  if (inner.IsNull() || outer.IsNull()) {
    return occ::handle<Geom_BSplineSurface>();
  }
  NCollection_Array2<gp_Pnt> poles(1, 2, 1, inner->NbPoles());
  for (int i = 1; i <= inner->NbPoles(); ++i) {
    poles.SetValue(1, i, inner->Pole(i));
    poles.SetValue(2, i, outer->Pole(i));
  }
  NCollection_Array1<double> across(1, 2);
  across.SetValue(1, 0.0);
  across.SetValue(2, kOuter - kInner);
  NCollection_Array1<int> ends(1, 2);
  ends.Init(2);
  return new Geom_BSplineSurface(poles, across, inner->Knots(), ends, inner->Multiplicities(), 1, inner->Degree());
}

// The farthest the curve on the surface lies from the line, both at one
// parameter.
double off(const IntTools_Curve& line, const occ::handle<Geom2d_Curve>& on, const occ::handle<Geom_Surface>& surface) {
  const double first = line.Curve()->FirstParameter();
  const double last = line.Curve()->LastParameter();
  double farthest = 0.0;
  for (int i = 0; i <= 50; ++i) {
    const double at = first + (last - first) * i / 50.0;
    const gp_Pnt2d uv = on->Value(at);
    farthest = std::max(farthest, surface->Value(uv.X(), uv.Y()).Distance(line.Curve()->Value(at)));
  }
  return farthest;
}

void test_section_of_a_ring_and_a_spring_of_many_turns() {
  for (const int turns : {3, 7, 13, 23, 30}) {
    for (const bool at_end : {false, true}) {
      // The ring reaches from half the wire's height before its corner to as
      // far beyond it: the ramp there leaves the ring after kHeight / 2.
      const double corner = at_end ? 1.5 * kHeight + kPitch * turns : 0.5 * kHeight;
      const occ::handle<Geom_BSplineSurface> spiral = ramp(at_end ? 1.5 * kHeight : corner, turns);
      CHECK(!spiral.IsNull());
      if (spiral.IsNull()) {
        continue;
      }
      const TopoDS_Face on_ramp = BRepBuilderAPI_MakeFace(spiral, Precision::Confusion()).Face();
      for (const double radius : {kInner, kOuter}) {
        const occ::handle<Geom_CylindricalSurface> cylinder =
            new Geom_CylindricalSurface(gp_Ax3(gp::Origin(), gp::DZ(), gp::DX()), radius);
        const TopoDS_Face on_ring = BRepBuilderAPI_MakeFace(cylinder, 0.0, 2.0 * kPi, corner - 0.5 * kHeight,
                                                            corner + 0.5 * kHeight, Precision::Confusion())
                                        .Face();
        const double exact = 0.5 * kHeight / kRise * std::hypot(radius, kRise);
        for (const bool ramp_first : {false, true}) {
          IntTools_FaceFace section;
          section.SetParameters(true, true, true, 1.0e-7);
          section.Perform(ramp_first ? on_ramp : on_ring, ramp_first ? on_ring : on_ramp);
          CHECK(section.IsDone());
          const NCollection_Sequence<IntTools_Curve>& lines = section.Lines();
          CHECK(lines.Length() == 1);
          double length = 0.0;
          double beside = 0.0;
          for (int i = 1; i <= lines.Length(); ++i) {
            const IntTools_Curve& line = lines(i);
            CHECK(!line.FirstCurve2d().IsNull() && !line.SecondCurve2d().IsNull());
            if (line.FirstCurve2d().IsNull() || line.SecondCurve2d().IsNull()) {
              continue;
            }
            length += GCPnts_AbscissaPoint::Length(GeomAdaptor_Curve(line.Curve()));
            const occ::handle<Geom_Surface> spline(spiral);
            const occ::handle<Geom_Surface> side(cylinder);
            beside = std::max({beside, off(line, line.FirstCurve2d(), ramp_first ? spline : side),
                               off(line, line.SecondCurve2d(), ramp_first ? side : spline)});
          }
          std::printf("%d turns, %s, radius %g, %s first: %d lines, length %.7f (%.7f), curves on the faces %.3g off\n",
                      turns, at_end ? "end" : "start", radius, ramp_first ? "ramp" : "ring",
                      static_cast<int>(lines.Length()), length, exact, beside);
          CHECK(std::abs(length - exact) < 1.0e-4);
          CHECK(beside < 1.0e-6);
        }
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7894", test_section_of_a_ring_and_a_spring_of_many_turns);
