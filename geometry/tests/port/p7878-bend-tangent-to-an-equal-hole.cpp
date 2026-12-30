// SPDX-License-Identifier: MIT
// Port patch 7878 (mitcad#7878): a straight round hole and a quarter bend of
// the same radius that starts on the hole's axis, tangent to it (a swept tee).
// The two sides touch along the whole circle where the bend starts, and cross
// along one more curve, an arch over the bend that meets the circle at two
// points. The section was walked, and a walk has no direction where the two
// surfaces are parallel: the arch ended beside the circle, and a part of the
// body was lost, in a result that passed as valid. The patch gives both lines
// in closed form, as patch 7031 does for two tori.
//
// test_bend_cut_from_a_box_with_an_equal_hole: the reported size (its cut was
// not valid before port patches 7243 and 7346) and a half turn twelve times as
// wide as its tube of 14.6 mm (without this patch its join is one valid solid
// of about half the volume), the bend starting at the box's face and inside the
// hole: one valid solid with the volume of the box less the two tubes.
// test_two_tubes_joined: the tubes as bodies, either one first.
// test_section_of_a_cylinder_and_a_torus: whole surfaces turned in space,
// either face first, among them a torus smaller than its tube: no line wider
// than 0.00001 mm, the whole circle, the whole arch.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <IntTools_Curve.hxx>
#include <IntTools_FaceFace.hxx>
#include <NCollection_Sequence.hxx>
#include <Precision.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

struct Tee {
  double radius; // of the hole and the bend, mm
  double bend;   // radius of the bend's centre line
  double length; // of the hole
  double inside; // where in the hole the second bend starts
  double turn;   // how far the bend goes
};

const Tee kTees[] = {{50.0, 130.0, 250.0, 50.0, 0.5 * kPi}, {7.3, 87.6, 284.7, 5.11, kPi}};

// What the bend and the hole share: at the height h over the bend's plane,
// with w = sqrt(r^2 - h^2), the integral of sqrt((T + w)^2 - x^2) for x from
// T - w to T + w.
double shared_volume(const Tee& tee) {
  const auto area = [](double x, double r) {
    return 0.5 * (x * std::sqrt(std::max(0.0, r * r - x * x)) + r * r * std::asin(std::min(1.0, x / r)));
  };
  constexpr int kSteps = 2000; // Simpson's rule over the angle round the tube
  const double step = kPi / kSteps;
  double sum = 0.0; // (nothing at both ends, where w = 0)
  for (int i = 1; i < kSteps; ++i) {
    const double w = tee.radius * std::cos(-0.5 * kPi + i * step);
    sum += (area(tee.bend + w, tee.bend + w) - area(tee.bend - w, tee.bend + w)) * w * (i % 2 == 0 ? 2.0 : 4.0);
  }
  return sum * step / 3.0;
}

double tubes_volume(const Tee& tee) {
  return kPi * tee.radius * tee.radius * (tee.length + tee.turn * tee.bend) - shared_volume(tee);
}

// The straight tube, up from the origin.
TopoDS_Shape straight(const Tee& tee) { return BRepPrimAPI_MakeCylinder(tee.radius, tee.length).Shape(); }

// The bend that starts at the height `start` on the tube's axis.
TopoDS_Shape bend(const Tee& tee, double start) {
  const gp_Ax2 position(gp_Pnt(0.0, 0.0, start), gp::DZ(), gp::DX());
  const TopoDS_Face profile =
      BRepBuilderAPI_MakeFace(
          BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(gp_Circ(position, tee.radius)).Edge()).Wire())
          .Face();
  return BRepPrimAPI_MakeRevol(profile, gp_Ax1(gp_Pnt(tee.bend, 0.0, start), gp::DY()), tee.turn).Shape();
}

void check_solid(const char* what, const Tee& tee, double start, const TopoDS_Shape& made, double exact) {
  const double volume = port::volume_of(made);
  std::printf("%s, radius %g, bend %g from %g: %d solids, %.6f mm3 (%.6f), widest %.3g\n", what, tee.radius, tee.bend,
              start, port::count_of(made, TopAbs_SOLID), volume, exact, port::max_tolerance(made));
  CHECK(port::valid(made));
  CHECK(port::count_of(made, TopAbs_SOLID) == 1);
  // (the integration of the volume is up to 8e-7 of it off on these faces)
  CHECK(std::abs(volume - exact) < 1.0e-5 * exact);
}

void test_bend_cut_from_a_box_with_an_equal_hole() {
  for (const Tee& tee : kTees) {
    const double side = 1.6 * tee.radius;
    const double length = side + 2.0 * tee.bend + 1.8 * tee.radius;
    const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-side, -side, 0.0), length, 2.0 * side, tee.length).Shape();
    BRepAlgoAPI_Cut holed(box, straight(tee));
    CHECK(holed.IsDone());
    for (const double start : {0.0, tee.inside}) {
      BRepAlgoAPI_Cut cut(holed.Shape(), bend(tee, start));
      CHECK(cut.IsDone());
      check_solid("cut", tee, start, cut.Shape(), 2.0 * side * length * tee.length - tubes_volume(tee));
    }
  }
}

void test_two_tubes_joined() {
  for (const Tee& tee : kTees) {
    for (const double start : {0.0, tee.inside}) {
      for (const bool bend_first : {false, true}) {
        const TopoDS_Shape tube = straight(tee);
        const TopoDS_Shape branch = bend(tee, start);
        BRepAlgoAPI_Fuse fuse(bend_first ? branch : tube, bend_first ? tube : branch);
        CHECK(fuse.IsDone());
        check_solid(bend_first ? "bend first" : "tube first", tee, start, fuse.Shape(), tubes_volume(tee));
      }
    }
  }
}

// The whole arch on both sides of the circle: at -w across the tube, with
// y^2 = 4 T w along it, 0 <= w <= r.
double arch_length(double radius, double bend) {
  const auto at = [&](double t) { // a quarter of it, t from 0 to 1
    const double angle = 0.5 * kPi * std::pow(std::sin(0.5 * kPi * t), 2);
    const double w = radius * std::sin(angle);
    return gp_Pnt(-w, 2.0 * std::sqrt(bend * w), radius * std::cos(angle));
  };
  constexpr int kSteps = 20000;
  double length = 0.0;
  for (int i = 0; i < kSteps; ++i) {
    length += at(static_cast<double>(i) / kSteps).Distance(at(static_cast<double>(i + 1) / kSteps));
  }
  return 4.0 * length;
}

void test_section_of_a_cylinder_and_a_torus() {
  gp_Trsf turned;
  turned.SetRotation(gp_Ax1(gp_Pnt(3.0, -7.0, 11.0), gp_Dir(1.0, 2.0, -0.5)), 0.7);
  struct Pair {
    double radius, bend;
  };
  for (const Pair& pair : {Pair{50.0, 130.0}, Pair{5.0, 12.0}, Pair{10.0, 8.0}}) {
    // (the cylinder's axis runs against the way round the torus)
    const double length = 3.0 * (pair.radius + pair.bend);
    const occ::handle<Geom_CylindricalSurface> cylinder = new Geom_CylindricalSurface(
        gp_Ax3(gp_Pnt(pair.bend, length, 0.0), gp::DY().Reversed(), gp_Dir(0.6, 0.0, 0.8)), pair.radius);
    const occ::handle<Geom_ToroidalSurface> torus =
        new Geom_ToroidalSurface(gp_Ax3(gp::Origin(), gp::DZ(), gp_Dir(0.3, 1.0, 0.0)), pair.bend, pair.radius);
    cylinder->Transform(turned);
    torus->Transform(turned);
    const TopoDS_Face on_cylinder =
        BRepBuilderAPI_MakeFace(cylinder, 0.0, 2.0 * kPi, 0.0, 2.0 * length, Precision::Confusion()).Face();
    const TopoDS_Face on_torus = BRepBuilderAPI_MakeFace(torus, Precision::Confusion()).Face();
    for (const bool torus_first : {false, true}) {
      IntTools_FaceFace section;
      section.SetParameters(true, true, true, 1.0e-7);
      section.Perform(torus_first ? on_torus : on_cylinder, torus_first ? on_cylinder : on_torus);
      CHECK(section.IsDone());
      CHECK(!section.TangentFaces());
      double widest = 0.0;
      double circle = 0.0;
      double arch = 0.0;
      const NCollection_Sequence<IntTools_Curve>& lines = section.Lines();
      for (int i = 1; i <= lines.Length(); ++i) {
        widest = std::max(widest, lines(i).Tolerance());
        CHECK(!lines(i).FirstCurve2d().IsNull());
        CHECK(!lines(i).SecondCurve2d().IsNull());
        const GeomAdaptor_Curve along(lines(i).Curve());
        (along.GetType() == GeomAbs_Circle ? circle : arch) += GCPnts_AbscissaPoint::Length(along);
      }
      const double exact = arch_length(pair.radius, pair.bend);
      std::printf("radius %g, bend %g, %s first: %d lines, widest %.3g, circle %.6f, arch %.6f (%.6f)\n", pair.radius,
                  pair.bend, torus_first ? "torus" : "cylinder", static_cast<int>(lines.Length()), widest, circle, arch,
                  exact);
      CHECK(widest < 1.0e-5);
      CHECK(std::abs(circle - 2.0 * kPi * pair.radius) < 1.0e-6);
      CHECK(std::abs(arch - exact) < 1.0e-2);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7878", test_bend_cut_from_a_box_with_an_equal_hole);
MITCAD_PORT_TEST("7878", test_two_tubes_joined);
MITCAD_PORT_TEST("7878", test_section_of_a_cylinder_and_a_torus);
