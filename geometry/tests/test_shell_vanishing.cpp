// SPDX-License-Identifier: MIT
// Shells whose wall makes a narrow face vanish: a chamfer strip narrower,
// or a convex rounding tighter, than the wall. OCCT's offset drops such a
// face and closes the offsets of the faces beside it against each other
// with the port's patch 0100 (third_party/vcpkg-ports, mitcad#172); before,
// it failed or gave a wrong solid. Exact volumes: with the face gone, the
// inside of the wall is that of the body without it. The kernel alone:
// port/p0100-offset-vanishing-face.cpp.

#include <cmath>
#include <string>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/query.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kW = 60.0, kD = 40.0, kH = 20.0;

// Sketch1's 60 x 40 rectangle (c1..c4) extruded 20 mm by F2: side 0 is
// y = 0, side 1 x = 60, side 2 y = 40, side 3 x = 0.
ShapePtr block() { return extrude("F2", {rectangle(1, 0, 0, kW, kD)}, 0, kH); }

std::string bottom_front() { return edge(start_cap("F2", 1), side("F2", 1, 0)); }

// The block with its bottom front edge chamfered c (F3).
ShapePtr chamfered(double c) {
  ChamferSpec spec;
  spec.distance = c;
  return chamfer("F3", *block(), {bottom_front()}, spec);
}

// The cavity of the chamfered block shelled inside by t from the open top:
// the walls' offsets, cut by the chamfer's where 2 t < c + t sqrt(2) (its
// offset plane, y + z = c + t sqrt(2), cuts their corner at y = z = t).
double chamfer_cavity(double c, double t) {
  double cavity = (kW - 2 * t) * (kD - 2 * t) * (kH - t);
  const double leg = c + t * std::sqrt(2.0) - 2 * t;
  if (leg > 0) {
    cavity -= leg * leg / 2 * (kW - 2 * t);
  }
  return cavity;
}

void test_chamfer_strip() {
  const double c = 0.2;
  const ShapePtr body = chamfered(c);
  const double outer = kW * kD * kH - c * c / 2 * kW;
  CHECK_NEAR(volume(*body), outer);
  const std::string strip = "F3:chamfer(" + bottom_front() + ")";
  for (bool rounded : {false, true}) {
    ShellSpec open;
    open.faces = {end_cap("F2", 1)};
    open.rounded = rounded;
    // A wall thinner than the strip's vanishing thickness (c / (2 - sqrt 2)):
    // the strip has its offset.
    open.inside = 0.1;
    const ShapePtr thin = shell("F5", *body, open);
    CHECK_NEAR(volume(*thin), outer - chamfer_cavity(c, 0.1));
    CHECK(faces_named(*thin, "F5:offset(" + strip + ")") == 1);
    // At 0.8 and 1 mm the strip vanishes: the inside of the wall is that of
    // the plain block, the front's and the bottom's offsets meeting.
    for (double t : {0.8, 1.0}) {
      open.inside = t;
      const ShapePtr wall = shell("F5", *body, open);
      CHECK_NEAR(volume(*wall), outer - chamfer_cavity(c, t));
      CHECK(faces_named(*wall, strip) == 1);
      CHECK(faces_named(*wall, "F5:offset(" + strip + ")") == 0);
      CHECK(faces_named(*wall, "F5:offset(" + side("F2", 1, 0) + ")") == 1);
      CHECK(faces_named(*wall, "F5:offset(" + start_cap("F2", 1) + ")") == 1);
      CHECK(wall->face_count() == 12);
      CHECK(edge_names_unique(*wall));
    }
  }
  // Closed (no face removed): the void is the plain block's offset.
  ShellSpec closed;
  closed.inside = 1;
  CHECK_NEAR(volume(*shell("F5", *body, closed)), outer - (kW - 2) * (kD - 2) * (kH - 2));
}

void test_rounding() {
  // A vertical edge rounded 0.45 mm, the wall 2 mm: the rounding vanishes,
  // the inside corner is sharp.
  const double r = 0.45;
  const ShapePtr body = fillet("F3", *block(), {edge(side("F2", 1, 0), side("F2", 1, 1))}, r);
  const double outer = kW * kD * kH - fillet_loss(r) * kH;
  CHECK_NEAR(volume(*body), outer);
  for (bool rounded : {false, true}) {
    ShellSpec open;
    open.faces = {end_cap("F2", 1)};
    open.rounded = rounded;
    open.inside = 0.4;
    const double thin = (kW - 0.8) * (kD - 0.8) * (kH - 0.4) - fillet_loss(r - 0.4) * (kH - 0.4);
    CHECK_NEAR(volume(*shell("F5", *body, open)), outer - thin);
    open.inside = 2;
    const ShapePtr wall = shell("F5", *body, open);
    CHECK_NEAR(volume(*wall), outer - (kW - 4) * (kD - 4) * (kH - 2));
    CHECK(wall->face_count() == 12);
    CHECK(edge_names_unique(*wall));
  }
}

} // namespace

void shell_vanishing_tests() {
  guarded("test_chamfer_strip", test_chamfer_strip);
  guarded("test_rounding", test_rounding);
}

} // namespace test
