// SPDX-License-Identifier: MIT
// Port patch 8302: a rounding that runs on past a boss's foot to an earlier one
// farther off than half its edge (W-302).
//
// The strip of rims_beside_a_boss.hpp, its wall beyond the boss turned by so little
// that the contacts of the two roundings cross 9 to 14 mm past the second rim's end
// (that rim is 15.9 long). The second rounding's walk past its end stopped before that
// place, and an approximated face beside the end took the first one's place: valid,
// one face more, and 0.24 to 0.52 mm3 less taken than the two roundings take.
//
// The mirrored body has the end at the other end of the rim's edge, the conical boss
// is the second geometry. The seams on the foot need port patch 8295 too; they may be
// refused, but are never another body. The boundary: a first rounding so small that the
// second one's cut runs from it over the turned wall to the boss, in three pieces, which
// needs port patch 8314 too (W-314). Close to where that begins it may be refused.

#include "rims_beside_a_boss.hpp"

namespace {

using port::boss_rims::check_turned;

struct Pair {
  double turn, first_size;
};

constexpr Pair kFar[] = {{0.1, 1.23}, {0.1, 1.2}, {0.1, 1.1}, {0.1, 0.9}, {0.05, 1.1}};

void test_contacts_that_cross_far_beyond_the_end() {
  for (const double side : {1.0, -1.0}) {
    for (const Pair& p : kFar) {
      check_turned(p.turn, p.first_size, 180.0, true, side);
    }
  }
}

void test_seam_on_the_foot() {
  for (const double side : {1.0, -1.0}) {
    for (const double degrees : {-10.0, 0.0, 8.0}) { // (0 at 0.05, and 8: on the part the first one took)
      check_turned(0.1, 1.1, degrees, false, side);
      check_turned(0.05, 1.1, degrees, false, side);
    }
  }
}

void test_conical_boss() {
  for (const double side : {1.0, -1.0}) {
    check_turned(0.1, 1.1, 180.0, true, side, 0.1);
  }
}

// The second one lies deeper than the first at the foot: its cut goes over the turned wall
// (port patch 8314). At 0.1 the two are equally deep there with 0.7938 first: with 0.79 the
// piece on the wall is 0.02 long, with 0.8 there is none.
void test_cut_over_the_turned_wall() {
  for (const double side : {1.0, -1.0}) {
    check_turned(0.05, 0.9, 180.0, true, side);
    check_turned(0.1, 0.7, 180.0, true, side);
    check_turned(0.6, 0.3, 180.0, true, side); // (they cross nearer than half the rim's length)
    check_turned(0.1, 0.7, 8.0, true, side);
    check_turned(0.1, 0.7, 180.0, true, side, 0.1);
    check_turned(0.1, 0.79, 180.0, false, side);
    check_turned(0.1, 0.8, 180.0, false, side);
  }
}

} // namespace

MITCAD_PORT_TEST("8302", test_contacts_that_cross_far_beyond_the_end);
MITCAD_PORT_TEST("8302", test_seam_on_the_foot);
MITCAD_PORT_TEST("8302", test_conical_boss);
MITCAD_PORT_TEST("8302", test_cut_over_the_turned_wall);
