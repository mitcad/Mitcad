// SPDX-License-Identifier: MIT
// Port patch 8319 of BOPAlgo_PaveFiller::MakeSDVertices (W-319): a vertex grown to
// cover the crossing of an edge still covers it when it is merged again.
//
// Two bars whose ends are 0.0001 mm one in the other lie on a block that goes on past
// their sides (bars_on_a_thin_block.hpp). Their side edges come out of the block's top
// 0.0019 mm from the two corners, and the corners' vertices are grown to there. Made
// one, they reached to 0.001867 mm. Between that and the crossing the bar's side and its
// section with the top stayed two edges: a second solid of 5e-14 mm3, edges on four
// faces, or a result that was not valid.
//
// The depths go from the least that is told apart to the reported one, the underside
// rising as from 2e-7 mm: bodies that were measured. Rising from 1e-7 or 1.8e-7 mm the
// same rows have one edge that is not on two faces, which is not covered (W-366,
// opencascade-patch-tests.md, 8319). A second geometry: an underside of radius 5.
// Another caller: the block less the bars.
// The nearest boundary is the block flush with the bars' sides, where the corners lie
// on the block's edge, in the other port test 8319.

#include "bars_on_a_thin_block.hpp"
#include "port_test.hpp"

namespace {

void test_corners_grown_to_a_crossing_and_merged_again() {
  port::bars::check_corner(1.0e-7, 1.0, 2.0e-7);
  port::bars::check_corner(1.8e-7, 1.0, 2.0e-7);
  port::bars::check_corner(1.8e-7, 1.0, 1.8e-7, 5.0);
}

} // namespace

MITCAD_PORT_TEST("8319", test_corners_grown_to_a_crossing_and_merged_again);
