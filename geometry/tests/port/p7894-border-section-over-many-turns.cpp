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
// test_section_where_the_points_begin_to_grow: the same just before and just
// after the 3.094 turns from which a border has more than 100 points. The
// section at the spring's end passes the cylinder's seam: two lines.
// test_section_of_springs_of_other_proportions: the same with a flat wire
// wound close and with a thin tall one.
// test_section_of_a_shallow_wide_spring (W-292): the same where a turn rises by
// less than two of the border's points are apart.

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

struct Spring {
  double inner;
  double outer;
  double height; // of the wire and of the ring
  double pitch;
  double turns;

  double rise() const { return pitch / (2.0 * kPi); } // for a radian
};

// The helix of the radius `radius` from the height `z`, a cubic B-spline within
// 2e-8 mm of it, its parameter the angle. (It is off by the radius times the
// fourth power of a span's angle, over 384.)
occ::handle<Geom_BSplineCurve> helix(const Spring& spring, double radius, double z) {
  const double finer = std::pow(std::max(1.0, spring.outer / 4.8), 0.25);
  const int spans = static_cast<int>(std::ceil(184.0 * finer * spring.turns));
  const double rise = spring.rise();
  const occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, spans + 1);
  const occ::handle<NCollection_HArray1<double>> angles = new NCollection_HArray1<double>(1, spans + 1);
  for (int i = 0; i <= spans; ++i) {
    const double angle = 2.0 * kPi * spring.turns * i / spans;
    angles->SetValue(i + 1, angle);
    points->SetValue(i + 1, gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), z + rise * angle));
  }
  const double last = 2.0 * kPi * spring.turns;
  GeomAPI_Interpolate through(points, angles, false, 1.0e-12);
  through.Load(gp_Vec(0.0, radius, rise), gp_Vec(-radius * std::sin(last), radius * std::cos(last), rise), false);
  through.Perform();
  return through.IsDone() ? through.Curve() : occ::handle<Geom_BSplineCurve>();
}

// The wire's face between its helices at the height `z`.
occ::handle<Geom_BSplineSurface> ramp(const Spring& spring, double z) {
  const occ::handle<Geom_BSplineCurve> inner = helix(spring, spring.inner, z);
  const occ::handle<Geom_BSplineCurve> outer = helix(spring, spring.outer, z);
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
  across.SetValue(2, spring.outer - spring.inner);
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

// The ramp at both ends of the spring with both cylinders of the ring there,
// either face first.
void check_sections(const Spring& spring) {
  const double height = spring.height;
  for (const bool at_end : {false, true}) {
    // The ring reaches from half the wire's height before its corner to as
    // far beyond it: the ramp there leaves the ring after height / 2.
    const double corner = at_end ? 1.5 * height + spring.pitch * spring.turns : 0.5 * height;
    const occ::handle<Geom_BSplineSurface> spiral = ramp(spring, at_end ? 1.5 * height : corner);
    CHECK(!spiral.IsNull());
    if (spiral.IsNull()) {
      continue;
    }
    // At the end of a spring of no whole number of turns the section passes the
    // cylinder's seam, where it is split: two lines.
    const double past_seam = 2.0 * kPi * (spring.turns - std::floor(spring.turns));
    const int pieces = at_end && past_seam > 0.0 && past_seam < 0.5 * height / spring.rise() ? 2 : 1;
    const TopoDS_Face on_ramp = BRepBuilderAPI_MakeFace(spiral, Precision::Confusion()).Face();
    for (const double radius : {spring.inner, spring.outer}) {
      const occ::handle<Geom_CylindricalSurface> cylinder =
          new Geom_CylindricalSurface(gp_Ax3(gp::Origin(), gp::DZ(), gp::DX()), radius);
      const TopoDS_Face on_ring = BRepBuilderAPI_MakeFace(cylinder, 0.0, 2.0 * kPi, corner - 0.5 * height,
                                                          corner + 0.5 * height, Precision::Confusion())
                                      .Face();
      const double exact = 0.5 * height / spring.rise() * std::hypot(radius, spring.rise());
      for (const bool ramp_first : {false, true}) {
        IntTools_FaceFace section;
        section.SetParameters(true, true, true, 1.0e-7);
        section.Perform(ramp_first ? on_ramp : on_ring, ramp_first ? on_ring : on_ramp);
        CHECK(section.IsDone());
        const NCollection_Sequence<IntTools_Curve>& lines = section.Lines();
        CHECK(lines.Length() == pieces);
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
        std::printf("%g turns, %s, radius %g, %s first: %d lines, length %.7f (%.7f), curves on the faces %.3g off\n",
                    spring.turns, at_end ? "end" : "start", radius, ramp_first ? "ramp" : "ring",
                    static_cast<int>(lines.Length()), length, exact, beside);
        CHECK(std::abs(length - exact) < 1.0e-4);
        CHECK(beside < 1.0e-6);
      }
    }
  }
}

// The reported spring.
void test_section_of_a_ring_and_a_spring_of_many_turns() {
  for (const double turns : {3.0, 7.0, 13.0, 23.0, 30.0}) {
    check_sections({2.6, 4.8, 6.5, 12.695652173913043, turns});
  }
}

// A border has 100 points up to 99 steps of pi / 16, 3.094 turns, and more
// from there on.
void test_section_where_the_points_begin_to_grow() {
  for (const double turns : {3.05, 3.14}) {
    check_sections({2.6, 4.8, 6.5, 12.695652173913043, turns});
  }
}

// A flat wire wound close (radii of 10 and 14, 3 high, a pitch of 5) and a
// thin tall one (0.8 and 1.1, 3 high, a pitch of 4), on both sides of the
// first number of points and far beyond it.
void test_section_of_springs_of_other_proportions() {
  for (const double turns : {3.05, 3.14, 12.0}) {
    check_sections({10.0, 14.0, 3.0, 5.0, turns});
    check_sections({0.8, 1.1, 3.0, 4.0, turns});
  }
}

// Shallow against its radius, a wire 2 high of the radii 30 and 50 (W-292): the
// corner lies on the seam a pitch below the next crossing, nearer than two of
// the border's points are to each other, and was taken for the end of the turn
// above it; that turn, the one with the section, was left out. With 3 turns this
// began on the inner cylinder below a pitch of 6.5, on the outer one of 10.9.
void test_section_of_a_shallow_wide_spring() {
  for (const double turns : {3.0, 3.05, 12.0}) {
    check_sections({30.0, 50.0, 2.0, 5.0, turns});
  }
  for (const double pitch : {6.4, 6.7}) {
    check_sections({30.0, 50.0, 2.0, pitch, 3.0});
  }
}

} // namespace

MITCAD_PORT_TEST("7894", test_section_of_a_ring_and_a_spring_of_many_turns);
MITCAD_PORT_TEST("7894", test_section_where_the_points_begin_to_grow);
MITCAD_PORT_TEST("7894", test_section_of_springs_of_other_proportions);
MITCAD_PORT_TEST("7894", test_section_of_a_shallow_wide_spring);
