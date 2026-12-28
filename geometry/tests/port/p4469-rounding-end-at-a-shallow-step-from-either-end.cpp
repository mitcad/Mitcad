// SPDX-License-Identifier: MIT
// Patch 4469 (mitcad#4469): a rounding that ends at a step back of its wall
// a few micrometres deep ends in a quarter of a horn torus, the ball turned
// on about its contact's end (patch 0951, PerformPivotAtStepEnd), cut by
// the stepped-back face. That face lies the step's depth from the torus's
// axis, where the torus pinches; the cut was a walking intersection, which
// on a stored design's body found it in one direction of the stripe and
// not in the other, so that the end came out flat there and a later
// rounding by the design's edges went wrong. The cut is now computed in
// its exact form. The end must be the same whichever way the stripe runs:
// the block as built and mirrored, its faces in either order, for steps of
// 1 and 20 micrometres, each with the volume the turning ball takes (at 4.3,
// the design's step, geometry.fillet_step_end does the same).
//
// A guard of the exact cut: on this plain block the walking intersection
// finds the cut both ways too, so the test passes without the patch.

#include <algorithm>
#include <cmath>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>

#include "port_test.hpp"

namespace {

constexpr double kRound  = 0.3; // the rounding's radius
constexpr double kLength = 8.0; // the rounded edge's length, from the step to the top
constexpr double kPi     = 3.14159265358979323846;

// Simpson's rule on [a, b] in n (even) steps.
template <typename F>
double simpson(F&& f, double a, double b, int n) {
  const double h   = (b - a) / n;
  double       sum = f(a) + f(b);
  for (int i = 1; i < n; ++i) {
    sum += f(a + i * h) * (i % 2 == 1 ? 4 : 2);
  }
  return sum * h / 3;
}

// The material the rounding takes: its section along the edge, and at the
// step's end what the turning ball takes beyond the stepped-back wall (at
// the distance d of the ball's centres from the wall's plane, the torus
// leaves a quarter disk of radius a = R - sqrt(R^2 - d^2) about the
// contact's end, of which the part beyond y = step is material).
double loss_wanted(double step) {
  const double along = kLength * (1 - kPi / 4) * kRound * kRound;
  const double end   = simpson(
    [step](double d) {
      const double a = kRound - std::sqrt(std::max(0.0, kRound * kRound - d * d));
      if (a <= step) {
        return 0.0;
      }
      const double t = std::acos(step / a);
      return 0.5 * a * a * (t - std::sin(t) * std::cos(t));
    },
    0.0,
    kRound,
    4000);
  return along + end;
}

// The same solid with its faces in the reverse order: the rounded edge's
// faces, and so the stripe's direction, swap.
TopoDS_Shape faces_reversed(const TopoDS_Shape& body) {
  std::vector<TopoDS_Shape> faces;
  for (TopExp_Explorer ex(body, TopAbs_FACE); ex.More(); ex.Next()) {
    faces.push_back(ex.Current());
  }
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  for (auto it = faces.rbegin(); it != faces.rend(); ++it) {
    builder.Add(shell, *it);
  }
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  return solid;
}

int tori_of(const TopoDS_Shape& shape) {
  int tori = 0;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(ex.Current())).GetType() == GeomAbs_Torus) {
      ++tori;
    }
  }
  return tori;
}

// The block x in [-7, 7], y in [0, 10], z in [15, 30] (mirrored in z = 0),
// its wall y = 0 stepped back by `step` over |z| in [21, 22]; the wall's
// edge with the side x = 7 from the step to the top rounded.
void test_shallow_step_end_the_same_either_way() {
  for (const double step : {0.001, 0.02}) {
    const double want = loss_wanted(step);
    for (const bool mirror : {false, true}) {
      for (const bool reversed : {false, true}) {
        const TopoDS_Shape block =
          BRepPrimAPI_MakeBox(gp_Pnt(-7, 0, mirror ? -30 : 15), gp_Pnt(7, 10, mirror ? -15 : 30)).Shape();
        const TopoDS_Shape notch =
          BRepPrimAPI_MakeBox(gp_Pnt(-8, -1, mirror ? -22 : 21), gp_Pnt(8, step, mirror ? -21 : 22)).Shape();
        const TopoDS_Shape cut  = BRepAlgoAPI_Cut(block, notch).Shape();
        const TopoDS_Shape body = reversed ? faces_reversed(cut) : cut;
        const std::vector<TopoDS_Edge> edges = port::edges_where(body, [](const gp_Pnt& p) {
          return std::abs(p.X() - 7) < 1e-9 && std::abs(p.Y()) < 1e-9 && std::abs(std::abs(p.Z()) - 26) < 1e-6;
        });
        CHECK(edges.size() == 1);
        const TopoDS_Shape result = port::rounded(body, edges, kRound);
        std::printf("step %.8f%s%s:", step, mirror ? ", mirrored" : "", reversed ? ", faces reversed" : "");
        CHECK(port::valid(result));
        if (!port::valid(result)) {
          std::printf(" no valid result\n");
          continue;
        }
        const double loss = port::volume_of(body) - port::volume_of(result);
        const int    tori = tori_of(result);
        std::printf(" tori %d, material taken %.7f, %.7f wanted\n", tori, loss, want);
        CHECK(tori == 1); // the end turned on, not cut flat
        CHECK(std::abs(loss - want) < 2e-6);
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("4469", test_shallow_step_end_the_same_either_way);
