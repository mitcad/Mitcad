// SPDX-License-Identifier: MIT
// Port patch 3574: a variable radius given per edge at points spaced very
// unevenly no longer swings past the radii given, and the walk on past a
// spine's end is cut at its first faster but still regular section where
// the point before it lies too close to the end (mitcad#3574, follow-up of
// mitcad#3383).
//
// Port patch 3383's case (a cylinder 1200 across and 2400 tall, a notch, a
// cylinder of 70 from z = 1800 up through the top, on the top's rim, and the
// top's loop, the rim and the notch's edge, rounded with each edge's law 84
// at its ends and 168 at its middle) with the notch turned 0.3 rad round the
// axis from where its corner meets the side's seam line, on either side of
// it: the cylinder's seam vertex lies on the rim, and the rim is two edges,
// 3450 and 180 long. OCCT's one interpolation of the radii along the rim
// (84, 168, 84 at 0, 1725, 3450 and 168, 84 at 3540, 3630) swung from 84 up
// to 247 and down to -328 along the long edge, and the rounding failed (the
// notch on one side) or was invalid with edge tolerances of 1000 (on the
// other). The rim alone failed both ways.
//
// Each loop is one valid solid with tolerances within the modelling
// tolerance of an import (0.01); the volume each takes is the OCCT lab's
// (case 3574-variable-rim-loop-with-seam-vertex, measured there to 1e-6 of
// the body's volume, so compared within 1e-3 of what is taken). The rim
// alone builds too (its edges where the notch's wall cuts the rounding keep
// a tolerance of 1.05, as with a constant radius, 1.03); a constant 84 as
// before.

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
// edge's ends and M at its middle, the notch centred on the rim at `angle`
// round the axis; -1 when it is not one valid solid with tolerances within
// max_tol.
double taken_by_rounding(double angle, double r, double m, Loop loop, double max_tol) {
  const double cx = 600.0 * std::cos(angle);
  const double cy = 600.0 * std::sin(angle);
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
  // (The seam vertex on the rim: two edges.)
  CHECK(rim.size() == 2);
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

void check_rounding(double angle, double r, double m, Loop loop, double expected, double max_tol = 0.01) {
  const double taken = taken_by_rounding(angle, r, m, loop, max_tol);
  CHECK(taken > 0.0);
  CHECK(std::abs(taken - expected) <= 1e-3 * expected);
}

// Where the notch's corner meets the seam line (port patch 3383's stress
// items), and 0.3 rad on to either side.
const double kAtSeam = std::atan2(69.84141105860444, 595.921284484237);
const double kUp     = kAtSeam + 0.3;
const double kDown   = -kAtSeam - 0.3;

void test_loop_variable_notch_after_the_seam() {
  check_rounding(kUp, 84.0, 168.0, Loop::Both, 13313753.9);
}

void test_loop_variable_notch_before_the_seam() {
  check_rounding(kDown, 84.0, 168.0, Loop::Both, 13313753.9);
}

// The rim alone, both ways (it failed without the patch). Its edges where
// the notch's wall cuts the rounding keep a tolerance of 1.05, as the rim
// rounded with a constant 84 keeps 1.03 (not this patch's case).
void test_rim_variable_notch_after_the_seam() {
  check_rounding(kUp, 84.0, 168.0, Loop::Rim, 12377378.3, 1.1);
}

void test_rim_variable_notch_before_the_seam() {
  check_rounding(kDown, 84.0, 168.0, Loop::Rim, 12377378.3, 1.1);
}

// (As before the patch: a constant radius.)
void test_loop_constant() {
  check_rounding(kUp, 84.0, 84.0, Loop::Both, 5618685.8);
}

} // namespace

MITCAD_PORT_TEST("3574", test_loop_variable_notch_after_the_seam);
MITCAD_PORT_TEST("3574", test_loop_variable_notch_before_the_seam);
MITCAD_PORT_TEST("3574", test_rim_variable_notch_after_the_seam);
MITCAD_PORT_TEST("3574", test_rim_variable_notch_before_the_seam);
MITCAD_PORT_TEST("3574", test_loop_constant);
