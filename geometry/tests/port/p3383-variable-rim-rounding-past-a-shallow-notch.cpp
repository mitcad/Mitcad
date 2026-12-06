// SPDX-License-Identifier: MIT
// Port patch 3383: a contact that reached its edge only on the part of a
// walk past the spine's end that is then cut away no longer ends on that
// edge (mitcad#3383, follow-up of mitcad#3157 and mitcad#2970).
//
// A cylinder 1200 across and 2400 tall, a notch (a cylinder of 70 from
// z = 1800 up through the top) centred on the top's rim, and the top's loop
// (the rim, one edge from one of the notch's vertices round to the other,
// and the notch's edge on the top) rounded with a variable radius, 84 at
// each edge's ends and 168 at its middle: the stress corpus' items whose
// variable fillet left an edge far off its faces before a cut (their notch's
// corner 0.04 before the side's seam line; the notch turned 30 mm away
// from it builds the same). At 84 the ball touches the top 516 from the
// axis and the notch reaches in to 530 only, so the rim's contact on the top
// passes under the notch. Without the patch the walk past the rim's ends
// kept that contact on the rim on the far side of the body (450 mm on, the
// line cut back to 280 mm), and the result was invalid, a wire crossing
// itself, with edge tolerances of 1744 mm.
//
// Each result of the loop is one valid solid with tolerances within the
// modelling tolerance of an import (0.01); the volume each takes is the OCCT lab's
// (case 3383-variable-rim-rounding-past-a-shallow-notch, measured there to
// 1e-6 of the body's volume, so compared within 1e-3 of what is taken). The
// rim alone, which failed, builds too; a constant 84 as before.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <NCollection_Array1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

enum class Loop { Both, Rim };

// The volume the rounding of the top's loop takes away with R at each
// edge's ends and M at its middle, the notch centred at (cx, cy) on the rim;
// -1 when it is not one valid solid with tolerances within max_tol.
double taken_by_rounding(double cx, double cy, double r, double m, Loop loop, double max_tol) {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(600.0, 2400.0).Shape();
  const TopoDS_Shape notch =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(cx, cy, 1800.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), 70.0,
                             600.0)
      .Shape();
  const TopoDS_Shape body = BRepAlgoAPI_Cut(cylinder, notch).Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> rim = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - 2400.0) < 1e-6 && std::abs(std::hypot(p.X(), p.Y()) - 600.0) < 1e-4;
  });
  const std::vector<TopoDS_Edge> notch_edge = port::edges_where(body, [cx, cy](const gp_Pnt& p) {
    return std::abs(p.Z() - 2400.0) < 1e-6 && std::abs(std::hypot(p.X() - cx, p.Y() - cy) - 70.0) < 1e-4;
  });
  CHECK(rim.size() == 1);
  CHECK(notch_edge.size() == 1);
  std::vector<TopoDS_Edge> edges = rim;
  if (loop == Loop::Both) {
    edges.insert(edges.end(), notch_edge.begin(), notch_edge.end());
  }
  BRepFilletAPI_MakeFillet fillet(body);
  for (const TopoDS_Edge& edge : edges) {
    NCollection_Array1<gp_Pnt2d> law(1, 3);
    law(1) = gp_Pnt2d(0.0, r);
    law(2) = gp_Pnt2d(0.5, m);
    law(3) = gp_Pnt2d(1.0, r);
    fillet.Add(law, edge);
  }
  const TopoDS_Shape result = port::built(fillet, "fillet");
  if (result.IsNull() || !port::valid(result) || port::count_of(result, TopAbs_SOLID) != 1
      || port::max_tolerance(result) > max_tol) {
    std::printf("rounded %.0f to %.0f: not one valid solid within %g (largest tolerance %g)\n", r, m, max_tol,
                result.IsNull() ? -1.0 : port::max_tolerance(result));
    return -1.0;
  }
  const double taken = port::volume_of(body) - port::volume_of(result);
  std::printf("rounded %.0f to %.0f: took %.1f, largest tolerance %g\n", r, m, taken, port::max_tolerance(result));
  return taken;
}

void check_rounding(double cx, double cy, double r, double m, Loop loop, double expected, double max_tol = 0.01) {
  const double taken = taken_by_rounding(cx, cy, r, m, loop, max_tol);
  CHECK(taken > 0.0);
  CHECK(std::abs(taken - expected) <= 1e-3 * expected);
}

// The stress items' notch centres: the notch's corner 0.04 before the seam.
constexpr double kCx  = 595.921284484237;
constexpr double kCy  = 69.84141105860444;
constexpr double kCx2 = 595.9212972884858;
constexpr double kCy2 = 69.84130180636777;

void test_loop_variable() {
  check_rounding(kCx, kCy, 84.0, 168.0, Loop::Both, 14010370.8);
}

void test_loop_variable_second_item() {
  check_rounding(kCx2, kCy2, 84.0, 168.0, Loop::Both, 14010370.8);
}

// The notch turned 0.05 rad (30 mm) away from the seam: the same.
void test_loop_variable_away_from_the_seam() {
  const double angle = std::atan2(kCy, kCx) - 0.05;
  check_rounding(600.0 * std::cos(angle), 600.0 * std::sin(angle), 84.0, 168.0, Loop::Both, 14010370.8);
}

// The rim alone (it failed without the patch). Its edges where the notch's
// wall cuts the rounding keep a tolerance of 1.05, as the rim rounded with a
// constant 84 keeps 1.03 with and without the patch (not this patch's case).
void test_rim_variable() {
  check_rounding(kCx, kCy, 84.0, 168.0, Loop::Rim, 13284541.8, 1.1);
}

// (As before the patch: a constant radius.)
void test_loop_constant() {
  check_rounding(kCx, kCy, 84.0, 84.0, Loop::Both, 5618685.8);
}

} // namespace

MITCAD_PORT_TEST("3383", test_loop_variable);
MITCAD_PORT_TEST("3383", test_loop_variable_second_item);
MITCAD_PORT_TEST("3383", test_loop_variable_away_from_the_seam);
MITCAD_PORT_TEST("3383", test_rim_variable);
MITCAD_PORT_TEST("3383", test_loop_constant);
