// SPDX-License-Identifier: MIT
// Port patch 8281 (W-280): the box of a part of a torus holds all of it. The
// box was made of the tube circle's points at every 45 degrees, without the arc
// between them, up to 0.076 of the tube's radius too small. A boolean operation
// then did not find a thin piece of a face inside a solid that stands square to
// an axis.
//
// - Parts of a torus along the axes and tilted: every point lies in the box.
// - A whole torus along the axes: its box is not wider than the torus.
// - Two bent pipes 0.0004 one in the other at their feet
//   (ribs_side_by_side.hpp), one of them square to an axis: union, common part
//   and cut. The union was one of the two alone.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BndLib.hxx>
#include <Bnd_Box.hxx>
#include <ElSLib.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Torus.hxx>

#include "port_test.hpp"
#include "ribs_side_by_side.hpp"

namespace {

using port::ribs::kHalfTurn;
using port::ribs::kRibs;
using port::ribs::kSmall;
using port::ribs::rib;

struct Part {
  double u1, u2; // along the torus
  double v1, v2; // round its tube
};

void test_box_holds_a_part() {
  const Part   parts[] = {{0.0, 0.03, 4.77, 4.94}, {0.0, 0.03, 7.62, 7.80}, {0.3, 1.2, 0.1, 0.7}, {1.0, 4.0, 2.5, 3.6},
                          {0.0, 2.0 * kHalfTurn, 0.0, 2.0 * kHalfTurn}};
  const gp_Dir axes[]  = {gp_Dir(0.0, 0.0, 1.0), gp_Dir(0.0, -1.0, 0.0), gp_Dir(0.28, 0.96, 0.0),
                          gp_Dir(0.38, 0.2, 0.9)};
  const double tubes[] = {0.05, 1.0, 2.3};
  for (const double tube : tubes) {
    for (const gp_Dir& axis : axes) {
      for (const Part& part : parts) {
        const gp_Torus torus(gp_Ax3(gp_Pnt(1.0, -2.0, 0.5), axis), 2.3, tube);
        Bnd_Box        box;
        BndLib::Add(torus, part.u1, part.u2, part.v1, part.v2, 0.0, box);
        double low[3], high[3];
        box.Get(low[0], low[1], low[2], high[0], high[1], high[2]);
        double     out    = 0.0;
        const int  kSteps = 48;
        for (int i = 0; i <= kSteps; ++i) {
          for (int j = 0; j <= kSteps; ++j) {
            const gp_Pnt at = ElSLib::Value(part.u1 + (part.u2 - part.u1) * i / kSteps,
                                            part.v1 + (part.v2 - part.v1) * j / kSteps, torus);
            for (int k = 0; k < 3; ++k) {
              out = std::max({out, low[k] - at.Coord(k + 1), at.Coord(k + 1) - high[k]});
            }
          }
        }
        if (out > 1.0e-9) {
          std::printf("tube %g, axis (%g, %g, %g), v %g to %g: %.6f outside the box\n", tube, axis.X(), axis.Y(),
                      axis.Z(), part.v1, part.v2, out);
        }
        CHECK(out <= 1.0e-9);
      }
    }
  }
}

void test_box_of_a_whole_torus_is_as_wide() {
  const gp_Torus torus(gp_Ax3(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), 5.0, 2.0);
  Bnd_Box        box;
  BndLib::Add(torus, 0.0, 0.5 * kHalfTurn, 0.0, 2.0 * kHalfTurn, 0.0, box);
  double x1, y1, z1, x2, y2, z2;
  box.Get(x1, y1, z1, x2, y2, z2);
  std::printf("a quarter of a torus of 5 and 2: z %.9f to %.9f\n", z1, z2);
  CHECK(std::abs(z1 + 2.0) < 1.0e-9 && std::abs(z2 - 2.0) < 1.0e-9);
}

void test_thin_piece_in_a_pipe_square_to_an_axis() {
  for (const int k : {0, kRibs - 2}) {
    const TopoDS_Shape a      = rib(kSmall, 1.0, k);
    const TopoDS_Shape b      = rib(kSmall, 1.0, k + 1);
    const TopoDS_Shape whole  = BRepAlgoAPI_Fuse(a, b).Shape();
    const double       shared = port::volume_of(BRepAlgoAPI_Common(a, b).Shape());
    const double       one    = port::volume_of(a);
    const double       over   = port::volume_of(whole) + shared - 2.0 * one;
    const double       left   = port::volume_of(BRepAlgoAPI_Cut(a, b).Shape()) + shared - one;
    std::printf("pipes %d and %d: union %d solids, %d faces, common %.3e, off by %.1e, cut %.1e\n", k, k + 1,
                port::count_of(whole, TopAbs_SOLID), port::count_of(whole, TopAbs_FACE), shared, over, left);
    CHECK(port::valid(whole) && port::count_of(whole, TopAbs_SOLID) == 1);
    CHECK(shared > 5.0e-8);
    CHECK(std::abs(over) < 1.0e-9);
    CHECK(std::abs(left) < 1.0e-9);
  }
}

} // namespace

MITCAD_PORT_TEST("8281", test_box_holds_a_part);
MITCAD_PORT_TEST("8281", test_box_of_a_whole_torus_is_as_wide);
MITCAD_PORT_TEST("8281", test_thin_piece_in_a_pipe_square_to_an_axis);
