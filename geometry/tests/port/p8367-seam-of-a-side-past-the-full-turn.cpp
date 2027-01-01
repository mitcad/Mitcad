// SPDX-License-Identifier: MIT
// Port patch 8367 (W-367): the face merge keeps the seam of a side whose surface goes on
// past its full turn.
//
// The reported pipes' sides are single splines that go on by a millionth of a turn past
// both ends of the full turn. Their two ends lie 0.00001 mm apart, so OCCT does not call
// them closed, though each side has a seam and closes there. The merge of two pieces of
// such a side took the seam out, as it does first on every surface, and did not put it back:
// the merged side was two rims without an edge between them, not valid, and the
// boolean was made a second time without the merge.
//
// Beside the case: the ends just under and just over the 1e-7 mm up to which OCCT calls a
// surface closed; the surface closing in v; a notch over the seam, which leaves it in two
// pieces, and one opposite. Pieces that meet at the seam's line, two halves, have no seam to
// keep and stay apart, as on a closed surface, also with a slit opposite and on top of a
// whole piece. Another caller: SimplifyResult of the boolean.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "bar_past_the_turn.hpp"
#include "port_test.hpp"

namespace {

using past_the_turn::bar;
using past_the_turn::kPast;
using past_the_turn::kPi;
using past_the_turn::kRadius;
using past_the_turn::side;

TopoDS_Shape box(double x0, double y0, double z0, double x1, double y1, double z1) {
  return BRepPrimAPI_MakeBox(gp_Pnt(x0, y0, z0), gp_Pnt(x1, y1, z1)).Shape();
}

// Merges `shape` and checks what it has then
void check(const char* name, double past, bool turned, const TopoDS_Shape& shape, int faces, int edges) {
  CHECK(port::valid(shape));
  ShapeUpgrade_UnifySameDomain unify(shape, true, true, true);
  unify.SetSafeInputMode(true);
  unify.Build();
  const TopoDS_Shape& made   = unify.Shape();
  const bool          valid  = port::valid(made);
  const int           sides  = port::count_of(made, TopAbs_FACE);
  const int           lines  = port::count_of(made, TopAbs_EDGE);
  const double        change = port::volume_of(made) - port::volume_of(shape);
  std::printf("%s, %.2e rad past%s: %d faces of %d, %d edges, valid %d, volume changed by %.1e\n", name, past,
              turned ? ", closing in v" : "", sides, port::count_of(shape, TopAbs_FACE), lines, valid ? 1 : 0, change);
  CHECK(valid);
  CHECK(sides == faces);
  CHECK(lines == edges);
  CHECK(std::abs(change) <= 1.0e-6);
}

TopoDS_Shape joined(const TopoDS_Shape& one, const TopoDS_Shape& two) {
  BRepAlgoAPI_Fuse fuse(one, two);
  CHECK(fuse.IsDone());
  return fuse.Shape();
}

// The half of a bar on one side of the plane through its axis and its seam
TopoDS_Shape half(const TopoDS_Shape& whole, bool front) {
  return BRepAlgoAPI_Common(whole, box(-2.0, front ? -2.0 : 0.0, -1.0, 2.0, front ? 0.0 : 2.0, 10.0)).Shape();
}

void test_pieces_end_to_end_keep_their_seam() {
  for (const bool turned : {false, true}) {
    for (const double past : {kPast, 1.0e-3}) {
      const auto         surface = side(past, turned);
      const TopoDS_Shape stack   = joined(bar(surface, turned, 0.0, 4.0), bar(surface, turned, 4.0, 9.0));
      CHECK(std::abs(port::volume_of(stack) - kPi * kRadius * kRadius * 9.0) <= 1.0e-6);
      check("two pieces", past, turned, stack, 3, 3);
      check("a notch over the seam", past, turned,
            BRepAlgoAPI_Cut(stack, box(0.5, -0.3, 3.0, 2.0, 0.4, 6.0)).Shape(), 8, 18);
      check("a notch opposite", past, turned,
            BRepAlgoAPI_Cut(stack, box(-2.0, -0.3, 3.0, -0.5, 0.4, 6.0)).Shape(), 8, 15);
    }
  }
}

// OCCT calls a surface closed whose ends lie up to 1e-7 mm apart
void test_ends_on_both_sides_of_the_closed_limit() {
  for (const bool turned : {false, true}) {
    for (const double apart : {0.0, 0.95e-7, 1.05e-7}) {
      const double past    = 0.5 * apart / kRadius;
      const auto   surface = side(past, turned);
      CHECK((turned ? surface->IsVClosed() : surface->IsUClosed()) == (apart < 1.0e-7));
      check("two pieces", past, turned, joined(bar(surface, turned, 0.0, 4.0), bar(surface, turned, 4.0, 9.0)), 3, 3);
    }
  }
}

void test_halves_that_meet_at_the_seam_stay_apart() {
  for (const bool turned : {false, true}) {
    const auto         surface = side(kPast, turned);
    const TopoDS_Shape whole   = bar(surface, turned, 0.0, 9.0);
    const TopoDS_Shape halves  = joined(half(whole, true), half(whole, false));
    check("two halves", kPast, turned, halves, 4, 6);
    check("two halves with a slit", kPast, turned,
          BRepAlgoAPI_Cut(halves, box(-2.0, -0.1, -1.0, 0.0, 0.1, 10.0)).Shape(), 7, 15);
    const TopoDS_Shape high = bar(surface, turned, 4.0, 9.0);
    check("two halves on a whole piece", kPast, turned,
          joined(bar(surface, turned, 0.0, 4.0), joined(half(high, true), half(high, false))), 5, 8);
  }
}

void test_the_booleans_own_merge() {
  const auto       surface = side(kPast, false);
  BRepAlgoAPI_Fuse fuse(bar(surface, false, 0.0, 4.0), bar(surface, false, 4.0, 9.0));
  CHECK(fuse.IsDone());
  fuse.SimplifyResult();
  CHECK(port::valid(fuse.Shape()));
  CHECK(port::count_of(fuse.Shape(), TopAbs_FACE) == 3);
  CHECK(std::abs(port::volume_of(fuse.Shape()) - kPi * kRadius * kRadius * 9.0) <= 1.0e-6);
}

} // namespace

MITCAD_PORT_TEST("8367", test_pieces_end_to_end_keep_their_seam);
MITCAD_PORT_TEST("8367", test_ends_on_both_sides_of_the_closed_limit);
MITCAD_PORT_TEST("8367", test_halves_that_meet_at_the_seam_stay_apart);
MITCAD_PORT_TEST("8367", test_the_booleans_own_merge);
