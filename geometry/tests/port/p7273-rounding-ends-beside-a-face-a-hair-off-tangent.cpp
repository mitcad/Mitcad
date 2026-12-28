// SPDX-License-Identifier: MIT
// Port patch 7273 (mitcad#7273): a rounding that comes to rest beside an
// earlier rounding a hair off tangent to it.
//
// The body is that of p6647-rounding-rests-in-an-earlier-roundings-tube.cpp:
// the outside of a tube goes on into the hollow foot of a flange beside it,
// the foot's rim was rounded before, and the tube's rim is rounded with the
// same radius up to there. Here the foot leaves the tube at a small angle, to
// either side, and the sizes vary. The angle is given by how far the ball's
// other contact, sqrt(2) r from the vertex, moves as the ball turns by it
// about the vertex (`moved`, in mm): the walk's tolerance is 1e-4. Each body
// below was not built or not valid without the patch, for the reason its test
// names, but for some of those on both sides of a limit.
//
// The foot's rounding is cut off in one turn or, as in 6647's test, in two
// pieces that meet in the plane through the tube's end; the two leave edges of
// other lengths at the vertex.

#include "tube_into_a_foot.hpp"

namespace {

using namespace port::foot;

// Just past the walk's limit, both ways: one contact was on the earlier
// rounding's edge and the other within the tolerance of the vertex but on no
// edge, the walk went on, and the body was not valid.
void test_a_rounding_ends_with_one_contact_on_no_edge() {
  for (const double moved : {2.1e-4, 2.2e-4, -2.1e-4, -2.2e-4}) {
    check_end(kOne, Arcs::Forwards, Cut::TwoPieces, moved);
    check_end(kOne, Arcs::Forwards, Cut::OneTurn, moved);
  }
  check_end(kEight, Arcs::Forwards, Cut::TwoPieces, 7e-4);
  check_end(kEight, Arcs::Forwards, Cut::TwoPieces, -7e-4);
}

// An edge 0.0014 mm long beside the vertex: the middle of the end section was
// told to be outside the earlier rounding, the split of the tube's analytic
// piece lost its far end, and the walk's guide, the last span as short, ran
// away past its end. At 2e-5 the end has two vertices 2e-6 apart.
void test_a_large_rounding_ends_beside_a_short_edge() {
  for (const double moved : {2e-5, -1.2e-4, -1.4e-4, -1.9e-4, -2.1e-4, -2.3e-4}) {
    check_end(kTen, Arcs::Forwards, Cut::TwoPieces, moved);
  }
  for (const double moved : {2e-5, -2e-5, -1.4e-4, -1.9e-4}) {
    check_end(kTen, Arcs::Back, Cut::TwoPieces, moved);
  }
  check_end(kTen, Arcs::Back, Cut::OneTurn, -1.9e-4);
}

// A ledge less than 1e-6 wide at the vertex: three sharp edges there, and the
// corner looked for the edge between the faces beside the end.
void test_a_rounding_ends_beside_a_ledge_narrower_than_the_tolerance() {
  check_end(kHalf, Arcs::Forwards, Cut::TwoPieces, -4e-4);
  check_end(kHalf, Arcs::Back, Cut::OneTurn, -6e-4);
  check_end(kOne, Arcs::Forwards, Cut::OneTurn, -8e-4);
  check_end(kTwo, Arcs::Forwards, Cut::TwoPieces, -1e-3);
  check_end(kTwo, Arcs::Back, Cut::TwoPieces, -1.2e-3);
}

// A small rounding's contact runs beside the earlier rounding's edge, within
// the tolerance of it, for its last 0.03 mm, and meets it at a grazing angle.
void test_a_small_rounding_runs_along_the_edge_it_ends_on() {
  for (const double moved : {2e-6, 6e-5, -6e-5, -1e-4}) {
    check_end(kTenth, Arcs::Forwards, Cut::TwoPieces, moved);
  }
  for (const double moved : {0.0, 6e-5, 3e-4}) {
    check_end(kTenth, Arcs::Back, Cut::TwoPieces, moved);
  }
}

// The corner takes the end section for one on the earlier rounding within 1e-3
// (ten times the walk's tolerance): a little inside it and a little outside,
// to both sides. Rounded with 0.1, the ball went on past the vertex there.
void test_a_rounding_ends_at_the_corners_limit() {
  for (const double moved : {9.8e-4, 1.02e-3, -9.8e-4, -1.02e-3}) {
    check_end(kOne, Arcs::Forwards, Cut::TwoPieces, moved);
    check_end(kOne, Arcs::Back, Cut::TwoPieces, moved);
  }
  for (const double moved : {9.8e-4, 1.02e-3}) {
    check_end(kTenth, Arcs::Forwards, Cut::OneTurn, moved);
    check_end(kTenth, Arcs::Back, Cut::OneTurn, moved);
  }
}

} // namespace

MITCAD_PORT_TEST("7273", test_a_rounding_ends_with_one_contact_on_no_edge);
MITCAD_PORT_TEST("7273", test_a_large_rounding_ends_beside_a_short_edge);
MITCAD_PORT_TEST("7273", test_a_rounding_ends_beside_a_ledge_narrower_than_the_tolerance);
MITCAD_PORT_TEST("7273", test_a_small_rounding_runs_along_the_edge_it_ends_on);
MITCAD_PORT_TEST("7273", test_a_rounding_ends_at_the_corners_limit);
