// SPDX-License-Identifier: MIT
// Port patch 3305: a stripe is under another one's ball (patches 0700, 1060,
// 1726) only where that ball's other contact lies inside its contact on that
// face (mitcad#3305).
//
// A block of 60 x 40 x 25, a square notch of 4.8 by 4.8 and 12.5 deep
// centred on the top's edge at +y (its side walls 2.4 long), and the top's
// outer loop (eight edges) rounded. Up to 2.4 it built; with any radius over
// the walls' length JoinOverNarrowFaces dropped the notch's three stripes as
// under the front pieces' balls: their contact on the top runs on to the
// ends of the face, but their contact on the front face ends at the notch's
// side walls, so no ball rolls over the notch. Each front piece then ended
// alone at the notch with its contact on the top running on over it to the
// block's far end, across the -x rounding's contact ("StripeEdgeInter :
// fillets have too big radiuses").
//
// Each result is one valid solid and takes the mitred rounding's volume:
// the edges' sections (R^2 (1 - pi/4)) times their lengths (204.8 in all),
// less the overlap of the two roundings at each of the six convex corners
// and plus it at each of the two reflex ones (R^3 (5/3 - pi/2) each).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The volume the rounding of the top's outer loop with radius r takes away,
// or -1 when it is not one valid solid.
double taken_by_rounding(double r) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -20.0, 0.0), 60.0, 40.0, 25.0).Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-2.4, 17.6, 12.5), 4.8, 4.8, 12.5).Shape();
  const TopoDS_Shape body  = BRepAlgoAPI_Cut(block, notch).Shape();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> top =
    port::edges_where(body, [](const gp_Pnt& m) { return std::abs(m.Z() - 25.0) < 1e-9; });
  CHECK(top.size() == 8);
  const TopoDS_Shape result = port::rounded(body, top, r);
  if (result.IsNull() || !port::valid(result) || port::count_of(result, TopAbs_SOLID) != 1) {
    std::printf("rounded %.2f: not one valid solid\n", r);
    return -1.0;
  }
  const double taken = port::volume_of(body) - port::volume_of(result);
  std::printf("rounded %.2f: took %.8f\n", r, taken);
  return taken;
}

double mitred(double r) {
  const double section = r * r * (1.0 - kPi / 4.0);
  const double overlap = r * r * r * (5.0 / 3.0 - kPi / 2.0);
  return 204.8 * section - 4.0 * overlap;
}

void check_rounding(double r) {
  const double taken = taken_by_rounding(r);
  CHECK(taken > 0.0);
  CHECK(std::abs(taken - mitred(r)) <= 1e-6 * mitred(r));
}

// (As before the patch: the radius no larger than the walls' length.)
void test_rounding_as_wide_as_the_notch_walls() {
  check_rounding(2.4);
}

void test_rounding_wider_than_the_notch_walls() {
  check_rounding(2.8);
}

void test_rounding_much_wider_than_the_notch_walls() {
  check_rounding(3.5);
}

} // namespace

MITCAD_PORT_TEST("3305", test_rounding_as_wide_as_the_notch_walls);
MITCAD_PORT_TEST("3305", test_rounding_wider_than_the_notch_walls);
MITCAD_PORT_TEST("3305", test_rounding_much_wider_than_the_notch_walls);
