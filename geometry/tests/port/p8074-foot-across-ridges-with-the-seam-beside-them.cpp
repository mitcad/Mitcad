// SPDX-License-Identifier: MIT
// Port patch 8074: a boss's foot and a hole's mouth across a flat strip between two
// slight slopes are rounded and chamfered alike with the wall's seam close to a ridge.
//
// The bodies are those of port patch 8045 (foot_between_two_slopes.hpp): the slopes fall by
// 9 degrees, the wall has a radius of 30, all of its foot or mouth is dressed by 1.27.
//
// A blend is made in two pieces at the seam. Within about its width of a ridge the corner
// of the two blends there lies on the other side of the seam than the last piece: the
// corner failed, the body had another volume, or a small face of its own filled the corner.

#include "foot_between_two_slopes.hpp"
#include "port_test.hpp"

namespace {

using namespace port::two_slopes;

// Not built, and with 9092.18 mm3 for 53.07.
void test_foot_rounded() {
  same_as_far_from_the_ridges({Wall::Boss, 6.0}, Kind::Round, {5.5});
  same_as_far_from_the_ridges({Wall::Boss, 17.5}, Kind::Round, {17.0});
}

// At 6 the strip is shorter than the step back from the seam, at 18.5 its last piece was too
// short for its corner, at 30 the slope's guide ended before the seam.
void test_foot_chamfered() {
  same_as_far_from_the_ridges({Wall::Boss, 6.0}, Kind::Bevel, {5.5});
  same_as_far_from_the_ridges({Wall::Boss, 18.5}, Kind::Bevel, {17.5});
  same_as_far_from_the_ridges({Wall::Boss, 30.0}, Kind::Bevel, {29.5});
}

// The seam on the strip and on the slope beside the ridge, on the narrowest strip and the
// widest.
void test_mouth_chamfered() {
  same_as_far_from_the_ridges({Wall::Hole, 6.0}, Kind::Bevel, {3.0, 6.5});
  same_as_far_from_the_ridges({Wall::Hole, 12.1}, Kind::Bevel, {11.6, 12.6});
  same_as_far_from_the_ridges({Wall::Hole, 30.0}, Kind::Bevel, {29.5});
}

// Not built at 6; right at 12.1 but for a small face of its own at a corner.
void test_mouth_rounded_without_a_face_at_a_corner() {
  same_as_far_from_the_ridges({Wall::Hole, 6.0}, Kind::Round, {5.5});
  same_as_far_from_the_ridges({Wall::Hole, 12.1}, Kind::Round, {0.0, 12.6});
}

// Another wall, slope and size, the seam about a third of a degree from a ridge: on the strip
// beside a far one, where the blends run the other way, and on a slope.
void test_another_wall_at_its_other_ridges() {
  for (const Wall wall : {Wall::Boss, Wall::Hole}) {
    const Body body{wall, 8.0, 20.0, 7.0, 0.9};
    same_as_far_from_the_ridges(body, Kind::Round, {172.35});
    same_as_far_from_the_ridges(body, Kind::Bevel, {-8.3});
  }
}

// The two blends' contacts cross 0.0014 mm and less beside the seam: the seam was cut there
// twice, and the body was not valid (port patch 8307, W-307). The size of the faces is not
// asked for: so near to the seam the hole may keep a face of 0.06 mm2 of its own at the corner.
void test_contacts_crossing_beside_the_seam() {
  for (const Body& body : {Body{Wall::Boss, 15.0, 20.0, 7.0, 0.9}, Body{Wall::Hole, 8.0, 20.0, 7.0, 0.9}}) {
    const Dressed distant = dressed(body, Kind::Round, 90.0);
    const Dressed close   = dressed(body, Kind::Round, body.at - 0.5);
    std::printf("rounded, ridges at %g, seam at %g: %d faces, the smallest %.4f, %.6f mm3; far: %d, %.6f\n", body.at,
                body.at - 0.5, close.faces, close.smallest, close.change, distant.faces, distant.change);
    CHECK(distant.valid);
    CHECK(close.valid);
    CHECK(std::abs(close.change - distant.change) <= 1e-4 * std::abs(distant.change));
  }
}

// Slopes of 5 degrees: the strip's contact on the wall ends 0.6 degrees before the corner,
// farther than a twentieth of it, by which alone it was prolonged before port patch 7160.
// No foot of the two smaller bosses was built with the seam on the strip (W-293).
void test_foot_chamfered_across_slopes_of_five_degrees() {
  same_as_far_from_the_ridges({Wall::Boss, 12.1, 30.0, 5.0}, Kind::Bevel, {0.0});
  same_as_far_from_the_ridges({Wall::Boss, 6.0, 12.0, 5.0, 0.5}, Kind::Bevel, {0.0, 3.0});
  same_as_far_from_the_ridges({Wall::Boss, 12.1, 12.0, 5.0, 0.5}, Kind::Bevel, {0.0, 5.5});
}

} // namespace

MITCAD_PORT_TEST("8074", test_foot_rounded);
MITCAD_PORT_TEST("8074", test_foot_chamfered);
MITCAD_PORT_TEST("8074", test_mouth_chamfered);
MITCAD_PORT_TEST("8074", test_mouth_rounded_without_a_face_at_a_corner);
MITCAD_PORT_TEST("8074", test_another_wall_at_its_other_ridges);
MITCAD_PORT_TEST("8074", test_foot_chamfered_across_slopes_of_five_degrees);
MITCAD_PORT_TEST("8074", test_contacts_crossing_beside_the_seam);
