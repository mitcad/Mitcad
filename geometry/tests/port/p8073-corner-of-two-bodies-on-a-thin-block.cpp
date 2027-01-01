// SPDX-License-Identifier: MIT
// Port patch 8073 (mitcad#8073): a piece of an existing edge that only the end
// of a section line has cut off is put into the faces it lies in.
//
// Two neighbouring tiles of a ring, their ends 0.0001 mm one in the other, lie
// on a block 0.0001 mm thick. The underside of each dips 2e-7 mm under the
// block's top at the corners of its end and comes out of it 0.0015 mm along the
// end. The end edge of the one was cut there by the end of a section line, after
// the steps that ask in which faces an edge lies. So the block's top and the
// other tile's underside, one on the other at the corner, had different borders
// and both stayed: three solids and edges on four faces, in a result that passed
// the check.
//
// Here two bars with such ends at one corner (bars_on_a_thin_block.hpp).
// test_end_edges_cut_by_a_sections_end_alone needs the patch: two unlike bars, 1.2e-7 to
// 2.8e-7 mm deep, on a block that begins 1e-4 or 5e-5 mm inside their sides. Each end edge
// crosses the block's border and is cut 2 microns on by the end of a section alone; the
// piece between lies in the other bar's underside, and nothing else puts it there. The
// block first, in both orders of the bars: without the patch's step two solids and four
// edges that are not on two faces, all the same valid and of the right volume.
//
// Not covered: the same bars before the block. With the one bar first the join is right
// without the step and has two solids with it, with the other first it is wrong either way
// (opencascade-patch-tests.md, 8073).
//
// At the reported depth of 2e-7 mm, the block flush with the bars' sides or past them, the
// bars are another case. Their corners are on the block's edge or top within the
// tolerances, so their vertices have 3e-7 mm and are widened to the places where the edges
// come out: no edge is cut there and the patch asks nothing. What was wrong with them is
// mended by the two port patches 8319, and they stay here as the reported corner. The tiles
// themselves are joined by cli.twice_wrapped_ring_reported.join.
//
// Beside the case: a corner 2e-5 mm under the top, whose crossings are ordinary
// ones, and one 1e-5 mm above it, which does not touch. Another caller: the block
// less the two bars.

#include "bars_on_a_thin_block.hpp"
#include "port_test.hpp"

namespace {

using namespace port::bars;

constexpr double kDepth = 2.0e-7; // mm, the reported corner under the block's top

void test_corner_hardly_under_the_top_of_a_thin_block() {
  check_corner(kDepth, 0.0, kDepth);
}

void test_corner_inside_the_top_of_a_thin_block() {
  check_corner(kDepth, 1.0, kDepth);
}

void test_corner_clear_of_the_top_of_a_thin_block() {
  check_corner(2.0e-5, 0.0, kDepth);
  check_corner(-1.0e-5, 0.0, kDepth);
}

// The two bars unlike, on a block that begins `inside` their sides, so that their corners are
// over no part of it and no vertex is grown there. The block first, in both orders of the bars.
void check_block_first(double inside, const Lean& of_one, const Lean& of_two, double bend) {
  const TopoDS_Shape one = leaning_bar(of_one, bend);
  const TopoDS_Shape other = leaning_bar(of_two, bend);
  if (one.IsNull() || other.IsNull()) {
    return;
  }
  gp_Trsf mirror;
  mirror.SetMirror(gp_Ax2(gp_Pnt(-0.5 * kOverlap, 0.0, 0.0), gp::DX()));
  const TopoDS_Shape two   = BRepBuilderAPI_Transform(other, mirror, true).Shape();
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-6.0, inside, -kBlock), 12.0, 2.0 - inside, kBlock).Shape();
  CHECK(port::valid(one) && port::valid(two));
  // The overlap of the bars' ends: 1 mm2 less what is under the round underside
  const double joined = port::volume_of(one) + port::volume_of(two) + port::volume_of(block) - 2.0 * 0.3 * kFoot
                        - kOverlap * (1.0 - 1.0 / (6.0 * bend));
  BRepAlgoAPI_Fuse one_first, two_first;
  check_whole("joined to the block", of_two.depth, -inside, result_of(one_first, block, one, two), joined);
  check_whole("joined to the block, the other bar first", of_two.depth, -inside, result_of(two_first, block, two, one),
              joined);
}

void test_end_edges_cut_by_a_sections_end_alone() {
  check_block_first(1.0e-4, {1.5e-7, 0.016, 0.006}, {2.5e-7, 0.005, 0.008}, 400.0);
  check_block_first(5.0e-5, {1.2e-7, 0.014, 0.005}, {2.8e-7, 0.005, 0.008}, 100.0);
}

} // namespace

MITCAD_PORT_TEST("8073", test_end_edges_cut_by_a_sections_end_alone);
MITCAD_PORT_TEST("8073", test_corner_hardly_under_the_top_of_a_thin_block);
MITCAD_PORT_TEST("8073", test_corner_inside_the_top_of_a_thin_block);
MITCAD_PORT_TEST("8073", test_corner_clear_of_the_top_of_a_thin_block);
