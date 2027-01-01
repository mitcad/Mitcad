// SPDX-License-Identifier: MIT
// Port patch 8295: a blend's end cut by a boss whose seam starts on its foot, away
// from the end's own vertex, or past the flat face an earlier blend left there (W-295).
//
// The strip of port test 7758 (x from -20 to 20, y from -9 to 0, 12 high) on a
// floor 3 high, its wall beyond the boss turned inwards by w about (2, 0): the
// outline (-20, -9), (20, -9), (20, -18 tan w), (2, 0), (-20, 0). A boss of radius
// 9 about (0, 8), 20 high. The rim beyond the boss is rounded with R1 first, the
// rim on the straight wall with 1.5 after it. That one passes the boss's foot and
// ends on the first one. Both take together, over the strip's top outside the boss,
// the integral of the deeper of the two, each c(e) = r - sqrt(r^2 - e^2) deep at the
// distance e past its contact; the first from the middle of its own foot on.
//
// Without the patch the cut by the boss's side ran across the boss's seam in one
// curve where that starts on the foot between the ends of the cut, or where the
// first rounding had carried it down to its own edge with the boss. The bodies had
// lost 2093 to 2118 mm3 for 13.4 to 16.9 and were valid (w 0.15 to 0.3), or were not
// (w 0.1; R1 1.5 on the mirrored body). With walls turned by less the first one ends on
// a flat face beside the boss. Where that lies under the second one, wholly or up to its
// side on the first one, its edges were prolonged: 2300 to 10900 mm3 lost, mostly not
// valid, wherever the seam was.
//
// The mirrored body has the strip's top on the blend's other side (where the first one
// carried the seam down it needs port patch 8302 too), a conical boss is
// the second geometry: the plane of the flat face cuts it in a hyperbola that is nearly
// two lines. The boundaries: the seam 0.01 inside the rim's end, where it
// is crossed 0.12 up the cut; 0.0000003 inside it, nearer than the 0.001 a piece of
// the cut needs; at the corner of the first one's flat face, and 0.0018 and 0.009 past
// it, where the first one's edge with the boss ended at the seam. And walls turned by
// so little that the two roundings are nearly one, where the second did not end.
// These are refused or right, and must not come out wrong.

#include "rims_beside_a_boss.hpp"

namespace {

using namespace port::boss_rims;

struct Pair {
  double turn, first_size, degrees;
};

// The seam on the free side, and on the foot between the ends of the second one's cut.
void test_seam_on_the_foot() {
  for (const double side : {1.0, -1.0}) {
    for (const Pair& p : {Pair{0.2, 1.2, 180.0}, Pair{0.2, 1.2, 0.0}, Pair{0.2, 1.2, -10.0}, Pair{0.2, 1.5, -10.0},
                          Pair{0.3, 1.2, 0.0}, Pair{0.3, 1.5, 0.0}, Pair{0.15, 1.2, 0.0}, Pair{0.1, 1.5, -10.0}}) {
      check_turned(p.turn, p.first_size, p.degrees, true, side);
    }
  }
}

// The seam on the part of the foot that the first one took: it ends on that one's
// edge with the boss, which the second one's cut passes.
void test_seam_carried_down_by_the_first() {
  for (const double side : {1.0, -1.0}) {
    check_turned(0.2, 1.5, 0.0, true, side);
    check_turned(0.2, 1.2, 8.0, true, side);
    check_turned(0.1, 1.5, 0.0, true, side); // (beside the first one's flat face)
  }
}

// The first one's flat face whole under the second one (w 0.1 and less after 1.5, and
// 0.02 after 1.45, where the second one's walk has to pass it), crossed on its edge with
// the boss (0.05 after 1.65), and on its edge with the first one (0.1 after 1.8).
void test_past_the_flat_face_of_the_first() {
  for (const double side : {1.0, -1.0}) {
    for (const Pair& p : {Pair{0.1, 1.5, 180.0}, Pair{0.01, 1.5, 180.0}, Pair{0.02, 1.45, 180.0}, Pair{0.05, 1.65, 180.0},
                          Pair{0.1, 1.8, 180.0}, Pair{0.1, 1.8, 0.0}}) {
      check_turned(p.turn, p.first_size, p.degrees, true, side);
    }
    // (The second one's cut runs from the first one over the turned wall to the boss.)
    check_turned(0.01, 1.2, 180.0, false, side);
  }
}

void test_seam_beside_the_ends() {
  const double foot = std::sqrt(kBoss * kBoss - kCentre * kCentre); // the rim's end
  for (const double inside : {0.01, 3.0e-7}) {
    check_turned(0.2, 1.2, -std::asin((foot - inside) / kBoss) * 180.0 / kPi, inside > 0.001);
  }
  // The corner of the first one's flat face, where its contact passes the foot.
  check_turned(0.1, 1.5, -0.1 * 180.0 / kPi, false);
}

void test_walls_nearly_in_one_line() {
  for (const double turn : {0.00005, 0.0002, 0.001, 0.01}) {
    for (const double degrees : {180.0, 0.0}) {
      check_turned(turn, 1.5, degrees, degrees > 0.0 || turn >= 0.01);
    }
  }
}

// By the integral; with a taper of 0.1 at 0.2 also by the body with the seam on the free
// side: where it starts changes nothing.
void test_conical_boss() {
  for (const double side : {1.0, -1.0}) {
    check_turned(0.1, 1.5, -10.0, true, side, 0.1);
    check_turned(0.1, 2.2, 180.0, true, side, 0.1);
    check_turned(0.003, 1.55, 0.0, true, side, 0.05);
    const TopoDS_Shape plain = strip_with_boss(0.2, 180.0, side, 0.1);
    const TopoDS_Shape first = port::rounded(plain, rim_on(plain, side), 1.2);
    CHECK(port::valid(first));
    if (first.IsNull()) {
      continue;
    }
    const TopoDS_Shape both = port::rounded(first, rim_on(first, -side), kSecond);
    CHECK(port::valid(both));
    if (both.IsNull()) {
      continue;
    }
    const double wanted = port::volume_of(plain) - port::volume_of(both);
    CHECK(wanted > 13.0 && wanted < 14.0);
    for (const double degrees : {0.0, -10.0}) {
      check_rims(strip_with_boss(0.2, degrees, side, 0.1), "conical boss", side, 1.2, wanted, true);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("8295", test_seam_on_the_foot);
MITCAD_PORT_TEST("8295", test_seam_carried_down_by_the_first);
MITCAD_PORT_TEST("8295", test_past_the_flat_face_of_the_first);
MITCAD_PORT_TEST("8295", test_seam_beside_the_ends);
MITCAD_PORT_TEST("8295", test_walls_nearly_in_one_line);
MITCAD_PORT_TEST("8295", test_conical_boss);
