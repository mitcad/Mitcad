// SPDX-License-Identifier: MIT
// Port patch 8293: a hole's mouth across two slight ridges beside its axis, or a boss's foot
// across two such valleys, is chamfered as one contour without a loop in the bevel's
// contact on the wall.
//
// The bodies are those of port test 8074 (foot_between_two_slopes.hpp) with slopes of 5
// degrees in place of 9: so slight a ridge a mouth's contour runs on over. The bevel of the
// strip ends where its contact on the top reaches the ridge, 0.1 mm before the edge does,
// and the guide of the slope's bevel made the turn of 5 degrees within that 0.1 mm. The
// contact on the wall ran backwards there, and the wall's outline crossed itself.

#include <cmath>
#include <cstdio>

#include "foot_between_two_slopes.hpp"
#include "port_test.hpp"

namespace {

using namespace port::two_slopes;

// The mouth takes away what the foot of a boss of the same sizes adds, whose blends end at
// the ridges and are cut there where they cross: within 0.0002 of it (0.0001 now, 0.0003 to
// 0.0004 before).
void test_mouth_across_slopes_of_five_degrees() {
  for (Body body : {Body{Wall::Hole, 12.1, 12.0, 5.0, 0.5}, Body{Wall::Hole, 12.1, 30.0, 5.0, 1.27}}) {
    const Dressed mouth = same_as_far_from_the_ridges(body, Kind::Bevel, {60.0, 270.0});
    body.wall           = Wall::Boss;
    const Dressed foot  = dressed(body, Kind::Bevel, 90.0);
    std::printf("the mouth %.6f mm3, the foot %.6f\n", mouth.change, foot.change);
    CHECK(foot.valid);
    CHECK(std::abs(mouth.change + foot.change) <= 2e-4 * foot.change);
  }
}

// On either side of the angle from which on the turn needs more than the 0.1 mm, and the
// steepest slopes that are still one contour.
void test_slopes_at_the_limits() {
  for (const double slope : {1.5, 1.6, 5.7}) {
    same_as_far_from_the_ridges({Wall::Hole, 12.1, 12.0, slope, 0.5}, Kind::Bevel, {40.0});
  }
}

void test_foot_across_two_valleys() {
  same_as_far_from_the_ridges({Wall::Boss, 12.1, 12.0, -5.0, 0.5}, Kind::Bevel, {150.0});
  same_as_far_from_the_ridges({Wall::Boss, 8.0, 20.0, -5.0, 0.9}, Kind::Bevel, {60.0});
}

// Three times as far down the wall as on the top.
void test_mouth_with_two_distances() {
  same_as_far_from_the_ridges({Wall::Hole, 12.1, 12.0, 5.0, 0.5, 1.5}, Kind::Bevel, {60.0});
}

} // namespace

MITCAD_PORT_TEST("8293", test_mouth_across_slopes_of_five_degrees);
MITCAD_PORT_TEST("8293", test_slopes_at_the_limits);
MITCAD_PORT_TEST("8293", test_foot_across_two_valleys);
MITCAD_PORT_TEST("8293", test_mouth_with_two_distances);
