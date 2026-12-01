// SPDX-License-Identifier: MIT
// Shell of a pattern's copy placed by a location (mitcad#2751, found under
// mitcad#2699): port patch 2751.
//
// The lobe (three_lobes.hpp): a rod of radius 11, 35.5 long, its axis
// 9.352797 from the z axis, the rim at z = 0 rounded with 11 into a dome (a
// hemisphere closed to a pole). A circular pattern of bodies that does not
// join its copies places each copy by a location on the lobe's own faces
// (move_shape, the pattern's body_copy): the copy's dome is the lobe's face
// with its sphere, turned 120 or 240 degrees about the z axis.
//
// Shelled 2 mm inside with the flat end open, the geometry kernel's offset
// checked the dome's surface on a grid of points for a vanishing
// derivative, allowed at the vertex of a degenerated edge (the pole). The
// surface's points were taken without the face's location, the pole's
// vertex with it: on a turned copy the pole lay 16 mm from where the check
// looked for it, and the shell was refused ("a face's normals cannot be
// computed everywhere"), Sharp and Rounded alike, although the lobe itself
// shells. The check now compares them in the surface's own frame.
//
// Each wall: one valid closed solid of the exact volume within 1e-6
// relative, pi (R^2 - r^2) (35.5 - 11) for the rod and 2/3 pi (R^3 - r^3)
// for the dome (R = 11, r = 9), the inside of the wall named after the
// feature; the lobe itself (no location) gives the same wall.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "three_lobes.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;
using namespace test::three_lobes;

constexpr double kWall = 2.0;

// The wall's exact volume: the rod's ring and the dome's half shell.
double exact_wall() {
  const double r = kRadius - kWall;
  return kPi * (kRadius * kRadius - r * r) * (kLength - kRadius) +
         2.0 / 3.0 * kPi * (kRadius * kRadius * kRadius - r * r * r);
}

// `lobe` placed `degrees` about the z axis as a pattern's copy that joins
// nothing: by a location on the lobe's faces.
ShapePtr pattern_copy(const Shape& lobe, double degrees, const std::string& rename) {
  const double a = degrees * kPi / 180.0;
  Affine map;
  map.linear = {{{std::cos(a), -std::sin(a), 0.0}, {std::sin(a), std::cos(a), 0.0}, {0.0, 0.0, 1.0}}};
  return move_shape(lobe, map, rename);
}

// Whether every face of `copy` is a face of `lobe` placed by a location
// (the same face, its location not the identity).
bool placed_by_location(const Shape& copy, const Shape& lobe) {
  int faces = 0;
  for (TopExp_Explorer it(copy.occt(), TopAbs_FACE); it.More(); it.Next()) {
    ++faces;
    bool shared = false;
    for (TopExp_Explorer own(lobe.occt(), TopAbs_FACE); own.More(); own.Next()) {
      shared = shared || own.Current().TShape() == it.Current().TShape();
    }
    if (!shared || it.Current().Location().IsIdentity()) {
      return false;
    }
  }
  return faces > 0;
}

void check_wall(const char* label, const Shape& body, bool rounded) {
  ShellSpec spec;
  spec.faces = flat_end(body);
  spec.inside = kWall;
  spec.rounded = rounded;
  spec.tangent_chain = true;
  CHECK(spec.faces.size() == 1);
  ShapePtr result;
  try {
    result = shell("F6", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the shell failed: %s\n", label, error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  CHECK(closed_solid(result->occt()));
  const double wall = volume_of(result->occt());
  std::printf("%s: wall %.6f, exact %.6f\n", label, wall, exact_wall());
  CHECK_NEAR(wall, exact_wall());
  CHECK(holds_face_starting(*result, "F6:offset("));
}

void test_shell_of_a_pattern_copy_placed_by_a_location() {
  const ShapePtr lobe = domed_rod();
  CHECK(lobe != nullptr);
  if (!lobe) {
    return;
  }
  for (const double degrees : {120.0, 240.0}) {
    const std::string rename = degrees < 180.0 ? "F4:inst1" : "F4:inst2";
    const ShapePtr copy = pattern_copy(*lobe, degrees, rename);
    CHECK(copy != nullptr);
    if (!copy) {
      continue;
    }
    // (What the test is about: the copy shares the lobe's faces.)
    CHECK(placed_by_location(*copy, *lobe));
    const std::string sharp = rename + ", sharp";
    const std::string round = rename + ", rounded";
    check_wall(sharp.c_str(), *copy, false);
    check_wall(round.c_str(), *copy, true);
  }
}

void test_shell_of_the_lobe_itself() {
  const ShapePtr lobe = domed_rod();
  CHECK(lobe != nullptr);
  if (!lobe) {
    return;
  }
  check_wall("lobe, sharp", *lobe, false);
  check_wall("lobe, rounded", *lobe, true);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_pattern_copy) {
  test::guarded("test_shell_of_a_pattern_copy_placed_by_a_location",
                test::test_shell_of_a_pattern_copy_placed_by_a_location);
  test::guarded("test_shell_of_the_lobe_itself", test::test_shell_of_the_lobe_itself);
  if (test::failures == 0) {
    std::puts("test_shell_pattern_copy: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
