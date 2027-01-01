// SPDX-License-Identifier: MIT
// Port patch 7122 (mitcad#7122), its walk of two parametric surfaces: a line
// that ends at a face's border one way is walked the other way too.
//
// The reported pipes are single spline faces of degree 11 round the whole
// pipe, which go on a millionth of a turn past their full turn. The circle in
// which a pipe and its copy cross was walked from a point in its middle to
// the pipe's seam. The last step went past the border, where the last knot
// span, 0.000006 long, bends away, and its solution lay on another line. The
// walk ended there without its other half: 0.5 mm of the circle was in no
// line, and the faces were not split.
//
// Here two like tube sides (radius 1.2, bent to a radius of 170, 10 mm long),
// the second moved along x so that their ends overlap, and up or down by up
// to 0.001 mm. The poles at the seam are off by 1e-11 mm, less than an
// approximation leaves. They cross in a circle, where the two arcs of the
// bend meet: with an overlap of 0.1 mm and 0.0005 mm up, and of 0.25 mm and
// 0.001 mm down, 0.3 mm of its upper half was missing.
//
// Beside the case: the same tubes with exact poles, with other overlaps and
// in the other order, where the circle was whole.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Section.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <Geom_BSplineSurface.hxx>
#include <IntTools_Curve.hxx>
#include <IntTools_FaceFace.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Precision.hxx>
#include <ShapeFix_ShapeTolerance.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi     = 3.14159265358979323846;
constexpr double kRadius = 1.2;   // mm, the tube's
constexpr double kBend   = 170.0; // mm, of its middle line
constexpr double kHalf   = 5.0;   // mm, half its length along x
constexpr double kPast   = 2.0 * kPi * 1.0e-6; // rad, how far the surface goes past the full turn
constexpr int    kArcs   = 4;     // round the tube
constexpr int    kPoints = 36;    // looked at on the circle's upper half
constexpr int    kPairs  = 76;    // of neighbours round a ring
constexpr double kRing   = 119.3663; // mm, its radius
constexpr double kStep   = 2.0 * kPi / kPairs;

// The tube's side as one face, its middle line an arc in the plane y = 0 with
// its apex at the origin: u round the tube from its top, v along it.
TopoDS_Shape side(double noise) {
  const double half_arc = (kPi + kPast) / kArcs;
  const double lean     = std::asin(kHalf / kBend);
  NCollection_Array2<gp_Pnt> poles(1, 2 * kArcs + 1, 1, 3);
  NCollection_Array2<double> weights(1, 2 * kArcs + 1, 1, 3);
  for (int j = 0; j < 3; ++j) {
    const double along  = (j - 1) * lean;
    const double across = j == 1 ? std::cos(lean) : 1.0;
    for (int i = 0; i <= 2 * kArcs; ++i) {
      const double turn  = i * half_arc - kPast;
      const double share = i % 2 != 0 ? std::cos(half_arc) : 1.0;
      const double out   = (kBend + kRadius / share * std::cos(turn)) / across;
      poles.SetValue(i + 1, j + 1,
                     gp_Pnt(out * std::sin(along), kRadius / share * std::sin(turn),
                            out * std::cos(along) - kBend));
      weights.SetValue(i + 1, j + 1, share * across);
    }
  }
  NCollection_Array1<double> u_knots(1, kArcs + 1), v_knots(1, 2);
  NCollection_Array1<int>    u_mults(1, kArcs + 1), v_mults(1, 2);
  for (int i = 0; i <= kArcs; ++i) {
    u_knots.SetValue(i + 1, 2 * i * half_arc - kPast);
    u_mults.SetValue(i + 1, i == 0 || i == kArcs ? 3 : 2);
  }
  v_knots.SetValue(1, 0.0);
  v_knots.SetValue(2, 1.0);
  v_mults.SetValue(1, 3);
  v_mults.SetValue(2, 3);
  const occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(poles, weights, u_knots, v_knots, u_mults, v_mults, 2, 2);
  // As the reported ones: degree 11, a knot at the full turn on either side
  surface->IncreaseDegree(11, 2);
  surface->InsertUKnot(0.0, 10, Precision::PConfusion());
  surface->InsertUKnot(2.0 * kPi, 10, Precision::PConfusion());
  const int rows = surface->NbUPoles();
  for (int k = 0; k < 16; ++k) {
    const int i = k < 8 ? k + 1 : rows - 15 + k;
    for (int j = 1; j <= surface->NbVPoles(); ++j) {
      const double q = i * 7 + j * 13 + 5;
      surface->SetPole(i, j,
                       surface->Pole(i, j).Translated(gp_Vec(noise * std::sin(q * 1.7),
                                                             noise * std::sin(q * 2.3 + 1.0),
                                                             noise * std::sin(q * 3.1 + 2.0))));
    }
  }
  BRepBuilderAPI_MakeFace face(surface, Precision::Confusion());
  CHECK(face.IsDone());
  if (!face.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Shape made = face.Shape();
  ShapeFix_ShapeTolerance().SetTolerance(made, 8.8e-6);
  return made;
}

struct Place {
  double overlap; // mm, of the tubes' ends
  double up;      // mm, the second tube
};

constexpr Place kPlaces[] = {{0.1, 5.0e-4}, {0.25, -1.0e-3}, {0.17, 0.0}, {0.4, 0.0}};

// The point of the exact crossing at `turn` from the top: where the circles
// of the two bends there, equal ones, meet.
gp_Pnt crossing(double turn, double dx, double dz) {
  const double bend  = kBend + kRadius * std::cos(turn);
  const double apart = dx * dx + dz * dz;
  const double off   = std::sqrt((bend * bend - 0.25 * apart) / apart);
  return gp_Pnt(0.5 * dx - off * dz, kRadius * std::sin(turn), 0.5 * dz + off * dx - kBend);
}

void test_line_is_walked_both_ways_from_a_seam() {
  for (const double noise : {1.0e-11, 0.0}) {
    const TopoDS_Shape first = side(noise);
    if (first.IsNull()) {
      continue;
    }
    for (const Place& place : kPlaces) {
      const double dx = 2.0 * kHalf - place.overlap;
      gp_Trsf      move;
      move.SetTranslation(gp_Vec(dx, 0.0, place.up));
      const TopoDS_Shape second = BRepBuilderAPI_Copy(first).Shape().Moved(TopLoc_Location(move));
      for (const bool reversed : {false, true}) {
        BRepAlgoAPI_Section section(reversed ? second : first, reversed ? first : second, false);
        section.ComputePCurveOn1(true);
        section.ComputePCurveOn2(true);
        section.Approximation(true);
        section.Build();
        CHECK(section.IsDone());
        if (!section.IsDone()) {
          continue;
        }
        int    on       = 0;
        double farthest = 0.0;
        for (int i = 0; i < kPoints; ++i) {
          const gp_Pnt point = crossing(kPi * ((i + 0.5) / kPoints - 0.5), dx, place.up);
          const BRepExtrema_DistShapeShape to(BRepBuilderAPI_MakeVertex(point).Vertex(), section.Shape());
          const double distance = to.IsDone() ? to.Value() : kRadius;
          on += distance < 1.0e-4 ? 1 : 0;
          farthest = std::max(farthest, distance);
        }
        std::printf("seam off by %.0e, overlap %.2f, up %.1e%s: %d of %d points on the section, "
                    "the farthest %.4f mm off\n",
                    noise, place.overlap, place.up, reversed ? ", reversed" : "", on, kPoints, farthest);
        CHECK(on == kPoints);
      }
    }
  }
}

// Where a tube starts and ends, its surface covers itself by twice kPast. A
// line that comes to the end of one tube within that strip of the other has
// two solutions there, a full turn apart in one parameter and the same point
// in space. The walk took the far one: a line of some 0.00001 mm whose curve on
// the surface runs once round the tube, and a tolerance of 1.4e41 mm by it. In
// a union it took another line's vertices, and that line was lost.
void test_no_line_goes_round_the_tube_in_one_step() {
  int lines = 0;
  for (const double noise : {1.0e-11, 0.0}) {
    const TopoDS_Shape first = side(noise);
    if (first.IsNull()) {
      continue;
    }
    const gp_Ax1 axis(gp_Pnt(0.0, 0.0, -kRing), gp_Dir(0.0, 1.0, 0.0));
    for (int i = 0; i < kPairs; ++i) {
      const double angle = i * kStep;
      gp_Trsf      move_one, move_two;
      move_one.SetRotation(axis, angle);
      move_two.SetRotation(axis, angle + kStep);
      const TopoDS_Face one = TopoDS::Face(first.Moved(TopLoc_Location(move_one)));
      const TopoDS_Face two = TopoDS::Face(first.Moved(TopLoc_Location(move_two)));
      for (const bool reversed : {false, true}) {
        IntTools_FaceFace crossing;
        crossing.SetParameters(true, true, true, 1.0e-7);
        crossing.Perform(reversed ? two : one, reversed ? one : two);
        CHECK(crossing.IsDone());
        for (int k = 1; crossing.IsDone() && k <= crossing.Lines().Length(); ++k) {
          const double tolerance = crossing.Lines()(k).Tolerance();
          if (tolerance > 1.0e-3) {
            std::printf("seam off by %.0e, copies %d and %d%s: line %d of %d has a tolerance of %.3g mm\n", noise, i,
                        i + 1, reversed ? ", reversed" : "", k, crossing.Lines().Length(), tolerance);
          }
          CHECK(tolerance <= 1.0e-3);
          ++lines;
        }
      }
    }
  }
  std::printf("%d lines looked at\n", lines);
  CHECK(lines > 0);
}

} // namespace

MITCAD_PORT_TEST("7122", test_line_is_walked_both_ways_from_a_seam);
MITCAD_PORT_TEST("7122", test_no_line_goes_round_the_tube_in_one_step);
