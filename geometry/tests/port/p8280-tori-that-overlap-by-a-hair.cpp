// SPDX-License-Identifier: MIT
// Port patch 8280 (W-280): the section of two tori that overlap by less than
// the meshes are off them from which their section is walked. Bent pipes stand
// side by side, neighbours 0.0004 one in the other at their feet
// (ribs_side_by_side.hpp). By the order of the two, their section was found or
// not; where it was not, their union was one of them alone, and that of twelve
// and a rail had next to nothing of them.
//
// - A pair in both orders and with the seam on either side: its union and its
//   common part, which add up to the two pipes, and the cut.
// - The twelve, with the rail at their feet and without.
// - Thicker pipes on a wider half circle, of another bend.
// - The nearest cases: a pair whose overlap the meshes show, and one a little
//   apart, which has no section and stays two solids.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"
#include "ribs_side_by_side.hpp"

namespace {

using port::ribs::kRibs;
using port::ribs::kSmall;
using port::ribs::rib;
using port::ribs::Size;

TopoDS_Shape united(const std::vector<TopoDS_Shape>& bodies) {
  NCollection_List<TopoDS_Shape> arguments;
  NCollection_List<TopoDS_Shape> tools;
  for (std::size_t i = 0; i < bodies.size(); ++i) {
    (i == 0 ? arguments : tools).Append(bodies[i]);
  }
  BRepAlgoAPI_Fuse fuse;
  fuse.SetArguments(arguments);
  fuse.SetTools(tools);
  fuse.Build();
  return fuse.Shape();
}

// Two neighbours from the middle; `overlap`: whether they have a common part.
void check_pair(const Size& size, double seam, bool overlap) {
  const TopoDS_Shape pipes[2] = {rib(size, seam, 4), rib(size, seam, 5)};
  const double       one      = port::volume_of(pipes[0]);
  for (const int first : {0, 1}) {
    const TopoDS_Shape& a      = pipes[first];
    const TopoDS_Shape& b      = pipes[1 - first];
    const TopoDS_Shape  whole  = united({a, b});
    const TopoDS_Shape  common = BRepAlgoAPI_Common(a, b).Shape();
    const TopoDS_Shape  cut    = BRepAlgoAPI_Cut(a, b).Shape();
    const double        shared = port::volume_of(common);
    const double        over   = port::volume_of(whole) + shared - 2.0 * one;
    const double        left   = port::volume_of(cut) + shared - one;
    std::printf("pipes of %g at %g, seam %g, %d first: union %d solids, %d faces; common %.3e; off by %.1e, cut %.1e\n",
                size.pipe, size.foot, seam, first, port::count_of(whole, TopAbs_SOLID),
                port::count_of(whole, TopAbs_FACE), shared, over, left);
    CHECK(port::valid(whole) && port::count_of(whole, TopAbs_SOLID) == (overlap ? 1 : 2));
    CHECK(overlap ? shared > 1.0e-7 * one : port::count_of(common, TopAbs_FACE) == 0);
    CHECK(std::abs(over) < 1.0e-7 * one);
    CHECK(std::abs(left) < 1.0e-7 * one);
  }
}

void test_pair_that_the_meshes_miss() {
  check_pair(kSmall, 1.0, true);
  check_pair(kSmall, -1.0, true);
}

void test_pair_of_thicker_pipes() {
  check_pair({7.0, 1.0, 30.0}, 1.0, true);
  check_pair({7.0, 1.0, 30.0}, -1.0, true);
}

void test_pairs_nearer_and_apart() {
  check_pair({0.33, 0.05, 2.3}, 1.0, true);
  check_pair({0.352, 0.05, 2.3}, 1.0, false);
}

// The last copy first, as a design's join takes them, and the other way round.
void test_twelve_and_their_rail() {
  const TopoDS_Shape rail =
    port::ribs::bent(gp_Pnt(kSmall.foot, 0.0, 0.0), gp_Dir(0.0, 1.0, 0.0), gp_Dir(1.0, 0.0, 0.0), 0.075,
                     gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), port::ribs::kHalfTurn);
  double volume[2][2] = {};
  for (const int last_first : {0, 1}) {
    std::vector<TopoDS_Shape> pipes;
    for (int k = 0; k < kRibs; ++k) {
      pipes.push_back(rib(kSmall, 1.0, last_first != 0 ? kRibs - 1 - k : k));
    }
    std::vector<TopoDS_Shape> with_rail = pipes;
    with_rail.insert(with_rail.begin(), rail);
    const std::vector<TopoDS_Shape>* sets[2] = {&pipes, &with_rail};
    for (const int k : {0, 1}) {
      const TopoDS_Shape whole = united(*sets[k]);
      volume[last_first][k]    = port::volume_of(whole);
      std::printf("twelve pipes%s, last %s: %d solids, %d faces, %.7f mm3\n", k == 1 ? " and the rail" : "",
                  last_first != 0 ? "first" : "last", port::count_of(whole, TopAbs_SOLID),
                  port::count_of(whole, TopAbs_FACE), volume[last_first][k]);
      CHECK(port::valid(whole) && port::count_of(whole, TopAbs_SOLID) == 1);
    }
  }
  const double one = port::volume_of(rib(kSmall, 1.0, 0));
  for (const int k : {0, 1}) {
    CHECK(std::abs(volume[0][k] - volume[1][k]) < 5.0e-8);
  }
  // Eleven overlaps of 1.02e-7 less than twelve pipes.
  CHECK(std::abs(volume[1][0] - 12.0 * one + 11.0 * 1.019e-7) < 5.0e-8);
  CHECK(volume[1][1] > volume[1][0]);
}

} // namespace

MITCAD_PORT_TEST("8280", test_pair_that_the_meshes_miss);
MITCAD_PORT_TEST("8280", test_pair_of_thicker_pipes);
MITCAD_PORT_TEST("8280", test_pairs_nearer_and_apart);
MITCAD_PORT_TEST("8280", test_twelve_and_their_rail);
