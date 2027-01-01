// SPDX-License-Identifier: MIT
// Port patch 8039 (mitcad#8039): the roots of c*cos(x) + d*sin(x) + e with a
// small d or c. math_TrigonometricFunctionRoots left out a coefficient up to
// 1.5e-12, whatever the others were. Those of the section of a cylinder and a
// sphere grow with the square of their size: for a ball of radius 0.1 whose
// centre lies 5e-12 beside the plane of the cylinder's X axis the sine's is
// 5e-13 and the cosine's 0.005, the root was off by 1e-10, and the section, a
// closed line that begins and ends at that root, had ends 4e-7 apart. The
// boolean gave it two vertices, split no face by it, and cut nothing.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <IntAna_Curve.hxx>
#include <IntAna_IntQuadQuad.hxx>
#include <IntAna_Quadric.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Sphere.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <math_TrigonometricFunctionRoots.hxx>

#include "port_test.hpp"

namespace {

// The most the ends of a section may be apart, over a ball of radius 10: what
// 1e-13 of the angle, the last digits of its root, are there.
constexpr double kApart = 2.0e-6;
constexpr double kTurn = 2.0 * 3.14159265358979323846;

// The two roots are where the distance from `middle` is `half`, each once in
// 0 to a whole turn.
void check_roots(double c, double d, double e, double middle, double half) {
  const math_TrigonometricFunctionRoots roots(c, d, e, 0.0, kTurn);
  CHECK(roots.IsDone() && !roots.InfiniteRoots());
  CHECK(roots.NbSolutions() == 2);
  double sum = 0.0;
  for (int k = 1; k <= roots.NbSolutions(); ++k) {
    const double x = roots.Value(k);
    CHECK(x >= 0.0 && x <= kTurn);
    const double from = std::remainder(x - middle, kTurn);
    sum += from;
    const double off = std::abs(std::abs(from) - half);
    if (off > 1.0e-14) {
      std::printf("c %.3g, d %.3g: a root is off by %.3g\n", c, d, off);
    }
    CHECK(off <= 1.0e-14);
  }
  CHECK(std::abs(sum) <= 1.0e-14);
}

void test_roots_with_a_small_coefficient() {
  // On both sides of 1.5e-12, where the coefficient was left out, and none.
  for (const double small : {0.0, 5.0e-13, -5.0e-13, 1.4e-12, -1.4e-12, 1.6e-12, -1.6e-12}) {
    for (const double large : {5.0e-3, -5.0e-3}) {
      const double size = std::hypot(large, small);
      for (const double half : {0.5, 1.2, 2.5}) {
        const double e = -size * std::cos(half);
        check_roots(large, small, e, std::atan2(small, large), half);
        check_roots(small, large, e, std::atan2(large, small), half);
      }
    }
  }
  // The two roots in one, right below 0: a turn on, not lost.
  for (const double small : {-5.0e-15, 0.0, 5.0e-15}) {
    check_roots(5.0e-3, small, -5.0e-3, std::atan2(small, 5.0e-3), 0.0);
  }
}

// The section of the cylinder and the ball closes: each end of its lines (one
// there and back, or its two halves where the range goes across the angle 0)
// is another end too. `beside`: how far the ball's centre lies beside the plane
// through the cylinder's axis and its X axis, or its Y axis.
void check_closed(double scale, double beside, bool on_y) {
  const gp_Dir up(0.0, 0.0, 1.0);
  const gp_Dir from = on_y ? gp_Dir(0.0, 1.0, 0.0) : gp_Dir(1.0, 0.0, 0.0);
  const gp_Cylinder cylinder(gp_Ax3(gp_Pnt(5.01 * scale, 0.0, 0.0), up, from), 5.0 * scale);
  const gp_Sphere ball(gp_Ax3(gp_Pnt(0.0, beside, 0.0), up), 10.0 * scale);
  const IntAna_IntQuadQuad section(cylinder, IntAna_Quadric(ball), 1.0e-7);
  CHECK(section.IsDone());
  if (!section.IsDone()) {
    return;
  }
  CHECK(section.NbCurve() == (on_y ? 2 : 1));
  std::vector<gp_Pnt> ends;
  for (int k = 1; k <= section.NbCurve(); ++k) {
    IntAna_Curve curve = section.Curve(k);
    double first = 0.0;
    double last = 0.0;
    curve.Domain(first, last);
    ends.push_back(curve.Value(first));
    ends.push_back(curve.Value(last));
  }
  double apart = 0.0;
  for (std::size_t i = 0; i < ends.size(); ++i) {
    double nearest = 1.0;
    for (std::size_t k = 0; k < ends.size(); ++k) {
      nearest = k == i ? nearest : std::min(nearest, ends[i].Distance(ends[k]));
    }
    apart = std::max(apart, nearest);
  }
  if (apart > kApart * scale) {
    std::printf("scale %g, %.3g beside%s: the ends are %.3g apart\n", scale, beside, on_y ? " (Y)" : "", apart);
  }
  CHECK(apart <= kApart * scale);
}

void test_section_of_a_small_ball_is_closed() {
  for (const bool on_y : {false, true}) {
    for (const double beside : {0.0, 5.0e-12, -5.0e-12, 1.4e-11, 1.6e-11}) {
      check_closed(0.01, beside, on_y);
    }
    check_closed(1.0, 1.5e-11, on_y);
  }
}

// The reported cut: a ball of radius 0.1 and a cylinder of half of that, which
// passes its skin by 0.0001, turned and moved 160 m away.
void test_small_ball_cut_far_away() {
  constexpr double kLeft = 0.00298462447258; // (an integral over the cylinder's section)
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 2.0, 3.0)), kTurn / 9.0);
  gp_Trsf away;
  away.SetTranslation(gp_Vec(120000.0, -90000.0, 60000.0));
  const gp_Trsf there = away * turn;
  const TopoDS_Shape ball =
      BRepPrimAPI_MakeSphere(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0), gp_Dir(-1.0, 0.0, 0.0)), 0.1).Shape();
  for (const bool on_y : {false, true}) {
    const gp_Ax2 frame(gp_Pnt(0.0501, 0.0, -0.15), gp_Dir(0.0, 0.0, 1.0),
                       on_y ? gp_Dir(0.0, 1.0, 0.0) : gp_Dir(1.0, 0.0, 0.0));
    const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(frame, 0.05, 0.3).Shape();
    BRepAlgoAPI_Cut cut(BRepBuilderAPI_Transform(ball, there, true).Shape(),
                        BRepBuilderAPI_Transform(cylinder, there, true).Shape());
    CHECK(cut.IsDone() && !cut.HasErrors());
    const double left = port::volume_of(cut.Shape());
    std::printf("cut far away%s: %.9g mm3, expected %.9g\n", on_y ? " (Y)" : "", left, kLeft);
    CHECK(std::abs(left - kLeft) <= 1.0e-6 * kLeft);
  }
}

} // namespace

MITCAD_PORT_TEST("8039", test_roots_with_a_small_coefficient);
MITCAD_PORT_TEST("8039", test_section_of_a_small_ball_is_closed);
MITCAD_PORT_TEST("8039", test_small_ball_cut_far_away);
