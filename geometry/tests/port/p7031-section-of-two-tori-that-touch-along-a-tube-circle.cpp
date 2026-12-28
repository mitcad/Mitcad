// SPDX-License-Identifier: MIT
// Port patch 7031 (mitcad#7031, a follow-up of mitcad#6899): two tori of one
// tube radius whose centre circles touch (a rounding along an arc and the one
// that goes on from it round a corner) touch along a whole tube circle and
// cross along one more curve, which meets the circle at its top and bottom.
// The section was walked, and a walk has no direction along the circle: its
// lines were up to 17.7 mm wide. The patch gives both in closed form.
//
// test_arc_and_spindle_torus_in_both_orders: the ticket's pairs and one of
// each other kind of size, either face first: no line wider than 0.001 mm, the
// whole circle and the whole of the other curve on the arc's side, every point
// on both tori.
// test_whole_tori_touching_from_inside_and_outside: two whole tori, one inside
// the other (the other curve is one loop, or two where the centres are nearer
// than the tube is wide) and beside each other, also with opposite axes and
// turned in space.
// test_bent_tubes_fused: solids with such tubes, a bend that goes on in a
// tighter one and a ring inside a ring, fused in both orders: valid, one
// solid, the right volume, no edge wider than 0.001 mm.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <IntTools_Curve.hxx>
#include <IntTools_FaceFace.hxx>
#include <NCollection_Sequence.hxx>
#include <Precision.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Torus.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// How far a point is from a torus (from the nearer side of a spindle torus).
double off(const gp_Torus& torus, const gp_Pnt& point) {
  const gp_Vec from(torus.Location(), point);
  const double up = from.Dot(gp_Vec(torus.Axis().Direction()));
  const double out = std::sqrt(std::max(0.0, from.SquareMagnitude() - up * up));
  const double major = torus.MajorRadius();
  const double minor = torus.MinorRadius();
  return std::min(std::abs(std::hypot(out - major, up) - minor), std::abs(std::hypot(out + major, up) - minor));
}

// The length of the curve along which the two cross, measured on its closed
// form: at the height h and w (w^2 + h^2 = tube^2) it is
// x = R - w (R + T) / d along the line of the centres and
// y^2 = 4 R T w (d - w) / d^2 across it, T the other radius, negative where
// the circles touch from outside, d = R - T.
double crossing_length(double major, double tube, double other) {
  const double d = major - other;
  const double most = other > 0.0 ? std::min(tube, d) : -tube;
  const auto at = [&](double t) { // a quarter of it, t from 0 to 1
    // (as the square of a sine at both ends, where y goes as a root)
    const double part = std::pow(std::sin(0.5 * kPi * t), 2);
    const double w = std::abs(most) < tube ? most * part : most * std::sin(0.5 * kPi * part);
    return gp_Pnt(major - w * (major + other) / d,
                  2.0 * std::sqrt(std::max(0.0, major * other * w * (d - w))) / d,
                  std::sqrt(std::max(0.0, tube * tube - w * w)));
  };
  constexpr int kSteps = 20000;
  double length = 0.0;
  for (int i = 0; i < kSteps; ++i) {
    length += at(static_cast<double>(i) / kSteps).Distance(at(static_cast<double>(i + 1) / kSteps));
  }
  return 4.0 * length;
}

// The section of two faces on tori: the whole circle, and `crossing` mm of the
// other curve.
void check_section(const char* what, const TopoDS_Face& first, const TopoDS_Face& second, const gp_Torus& wide,
                   const gp_Torus& tight, double crossing) {
  IntTools_FaceFace section;
  section.SetParameters(true, true, true, 1.0e-7);
  section.Perform(first, second);
  CHECK(section.IsDone());
  CHECK(!section.TangentFaces());
  double widest = 0.0;
  double farthest = 0.0;
  double circle = 0.0;
  double other = 0.0;
  const NCollection_Sequence<IntTools_Curve>& lines = section.Lines();
  for (int i = 1; i <= lines.Length(); ++i) {
    widest = std::max(widest, lines(i).Tolerance());
    CHECK(!lines(i).FirstCurve2d().IsNull());
    CHECK(!lines(i).SecondCurve2d().IsNull());
    const occ::handle<Geom_Curve> curve = lines(i).Curve();
    const GeomAdaptor_Curve along(curve);
    (along.GetType() == GeomAbs_Circle ? circle : other) += GCPnts_AbscissaPoint::Length(along);
    for (int k = 0; k <= 200; ++k) {
      const gp_Pnt point =
          along.Value(along.FirstParameter() + (along.LastParameter() - along.FirstParameter()) * k / 200.0);
      farthest = std::max({farthest, off(wide, point), off(tight, point)});
    }
  }
  std::printf("%s: %d lines, widest %.3g, off the tori %.3g, circle %.6f, the other curve %.6f (%.6f)\n", what,
              static_cast<int>(lines.Length()), widest, farthest, circle, other, crossing);
  CHECK(widest < 1.0e-3);
  CHECK(farthest < 1.0e-4);
  CHECK(std::abs(circle - 2.0 * kPi * wide.MinorRadius()) < 1.0e-6);
  CHECK(std::abs(other - crossing) < 1.0e-2);
}

struct Pair {
  double major; // of the torus along the arc
  double tube;  // of both
  double tight; // the spindle torus's major radius
  double half;  // the arc runs from -half to half (radians)
  int end;      // the spindle torus is at its end 1 or -1
};

void test_arc_and_spindle_torus_in_both_orders() {
  const std::vector<Pair> pairs = {
      // the ticket's
      {60.01, 9.99, 0.01, 0.45, 1},       {60.01, 9.99, 0.01, 0.3, 1},   {110.01, 9.99, 0.01, 0.35, 1},
      {110.01, 9.99, 0.01, 0.3, 1},       {110.01, 9.99, 0.01, 0.35, -1}, {110.01, 9.99, 0.01, 0.4325642, -1},
      {80.02, 9.98, 0.02, 0.4325642, -1},
      // a tube of 2, whose section was 2.28 mm wide with the corner first
      {22.005, 1.995, 0.005, 0.42, -1},
  };
  for (const Pair& pair : pairs) {
    const double c = std::cos(pair.half);
    const double s = std::sin(pair.half);
    const double apart = pair.major - pair.tight;
    const occ::handle<Geom_ToroidalSurface> along = new Geom_ToroidalSurface(
        gp_Ax3(gp_Pnt(0.0, 0.0, pair.tube), gp::DZ(), gp_Dir(c, -s, 0.0)), pair.major, pair.tube);
    const occ::handle<Geom_RectangularTrimmedSurface> arc =
        new Geom_RectangularTrimmedSurface(along, 0.0, 2.0 * pair.half, true);
    const gp_Dir start = pair.end > 0 ? gp_Dir(c, s, 0.0) : gp_Dir(-0.5, -std::sqrt(0.75), 0.0);
    const occ::handle<Geom_ToroidalSurface> spindle = new Geom_ToroidalSurface(
        gp_Ax3(gp_Pnt(apart * c, pair.end * apart * s, pair.tube), gp::DZ(), start), pair.tight, pair.tube);
    const TopoDS_Face on_arc = BRepBuilderAPI_MakeFace(arc, Precision::Confusion()).Face();
    const TopoDS_Face on_corner = BRepBuilderAPI_MakeFace(spindle, Precision::Confusion()).Face();
    // The arc ends at the circle: half of the other curve is on its side
    const double crossing = 0.5 * crossing_length(pair.major, pair.tube, pair.tight);
    std::printf("tori %g %g %g half %g end %d\n", pair.major, pair.tube, pair.tight, pair.half, pair.end);
    check_section("  the arc first", on_arc, on_corner, along->Torus(), spindle->Torus(), crossing);
    check_section("  the corner first", on_corner, on_arc, along->Torus(), spindle->Torus(), crossing);
  }
}

void test_whole_tori_touching_from_inside_and_outside() {
  gp_Trsf turned;
  turned.SetRotation(gp_Ax1(gp_Pnt(3.0, -7.0, 11.0), gp_Dir(1.0, 2.0, -0.5)), 0.7);
  struct Whole {
    const char* what;
    double major, tube, tight; // tight is negative where they touch from outside
  };
  for (const Whole& pair : {Whole{"inside, one loop", 45.0, 5.0, 12.0}, Whole{"inside, two loops", 15.0, 10.0, 8.0},
                            Whole{"outside", 30.0, 4.0, -20.0}}) {
    for (const bool opposite : {false, true}) {
      const occ::handle<Geom_ToroidalSurface> wide =
          new Geom_ToroidalSurface(gp_Ax3(gp::Origin(), gp::DZ(), gp_Dir(0.3, 1.0, 0.0)), pair.major, pair.tube);
      const occ::handle<Geom_ToroidalSurface> tight = new Geom_ToroidalSurface(
          gp_Ax3(gp_Pnt(pair.major - pair.tight, 0.0, 0.0), opposite ? gp::DZ().Reversed() : gp::DZ(),
                 gp_Dir(-1.0, 0.8, 0.0)),
          std::abs(pair.tight), pair.tube);
      wide->Transform(turned);
      tight->Transform(turned);
      const TopoDS_Face first = BRepBuilderAPI_MakeFace(wide, Precision::Confusion()).Face();
      const TopoDS_Face second = BRepBuilderAPI_MakeFace(tight, Precision::Confusion()).Face();
      const double crossing = crossing_length(pair.major, pair.tube, pair.tight);
      std::printf("%s, axes %s\n", pair.what, opposite ? "opposite" : "alike");
      check_section("  the wider first", first, second, wide->Torus(), tight->Torus(), crossing);
      check_section("  the smaller first", second, first, wide->Torus(), tight->Torus(), crossing);
    }
  }
}

void test_bent_tubes_fused() {
  struct Tubes {
    const char* what;
    double major, tight, tube, turn, tight_turn, volume;
  };
  // The bends only share the disc where they meet; the rings' volume was also
  // integrated over the plane, the larger of the two heights at each point.
  const double bends = kPi * 25.0 * (45.0 * kPi / 3.0 + 12.0 * kPi / 2.0);
  for (const Tubes& tubes : {Tubes{"a bend that goes on in a tighter one", 45.0, 12.0, 5.0, kPi / 3.0, kPi / 2.0, bends},
                             Tubes{"a ring in a ring", 45.0, 12.0, 5.0, 2.0 * kPi, 2.0 * kPi, 26284.10}}) {
    const TopoDS_Shape wide =
        BRepPrimAPI_MakeTorus(gp_Ax2(gp::Origin(), gp::DZ(), gp::DX()), tubes.major, tubes.tube, tubes.turn).Shape();
    // (it goes on from the other's start, the other way)
    const TopoDS_Shape tight =
        BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(tubes.major - tubes.tight, 0.0, 0.0), gp::DZ().Reversed(), gp::DX()),
                              tubes.tight, tubes.tube, tubes.tight_turn)
            .Shape();
    for (const bool swapped : {false, true}) {
      BRepAlgoAPI_Fuse fuse(swapped ? tight : wide, swapped ? wide : tight);
      CHECK(fuse.IsDone());
      const TopoDS_Shape fused = fuse.Shape();
      const double volume = port::volume_of(fused);
      std::printf("%s, order %d: %.4f mm3 (%.4f), widest %.3g\n", tubes.what, swapped ? 2 : 1, volume, tubes.volume,
                  port::max_tolerance(fused));
      CHECK(port::valid(fused));
      CHECK(port::count_of(fused, TopAbs_SOLID) == 1);
      CHECK(std::abs(volume - tubes.volume) < 0.1);
      CHECK(port::max_tolerance(fused) < 1.0e-3);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7031", test_arc_and_spindle_torus_in_both_orders);
MITCAD_PORT_TEST("7031", test_whole_tori_touching_from_inside_and_outside);
MITCAD_PORT_TEST("7031", test_bent_tubes_fused);
