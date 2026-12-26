// SPDX-License-Identifier: MIT
// Where a closed path crosses a plane (mitcad#6896). A loop drawn from its
// crossing with the plane and back to it ends on the plane's other side by a
// rounding: neither end changes sides inside the path, and only the step
// from its end to its start crosses. The crossing was missed there, and a
// Sweep whose profile lies where its path closes was swept from the loop's
// far crossing instead, the profile off the path by the loop's width.

#include <cstdio>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "../src/spine.hpp"
#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;
namespace detail = mitcad::geometry::detail;

constexpr double kRadius = 20.0;

// An arc about the Z axis from the angle `first` to `last`.
ModelCurve arc(double first, double last) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Conic;
  curve.center = gp_Pnt(0, 0, 0);
  curve.normal = gp_Dir(0, 0, 1);
  curve.x_axis = gp_Dir(1, 0, 0);
  curve.major = curve.minor = kRadius;
  curve.first = first;
  curve.last = last;
  return curve;
}

// The crossings of a circle in two pieces, from the angle `start` round to
// it again but for `gap` at either end, with the plane y = 0.
std::vector<double> crossings(double start, double gap) {
  const Path path = {{"a", arc(start + gap, start + kPi)}, {"b", arc(start + kPi, start + 2.0 * kPi - gap)}};
  const detail::Spine spine(detail::path_wire(path));
  CHECK(spine.closed());
  return spine.crossings(gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 1, 0)), 1e-9 * spine.length());
}

void closing_point_on_the_plane() {
  // The ends 2e-8 mm on either side of the plane, well within the
  // modelling tolerance: once at the start and once halfway round.
  const std::vector<double> found = crossings(0.0, 1e-9);
  CHECK(found.size() == 2);
  if (found.size() == 2) {
    CHECK(found[0] == 0.0);
    CHECK_NEAR(found[1], kPi * kRadius);
  }
}

void closing_point_off_the_plane() {
  // Closing at the top: the two crossings a quarter from either end, none
  // at the start.
  const std::vector<double> found = crossings(kPi / 2.0, 0.0);
  CHECK(found.size() == 2);
  if (found.size() == 2) {
    CHECK_NEAR(found[0], 0.5 * kPi * kRadius);
    CHECK_NEAR(found[1], 1.5 * kPi * kRadius);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(path_crossings_closing) {
  test::guarded("closing point on the plane", test::closing_point_on_the_plane);
  test::guarded("closing point off the plane", test::closing_point_off_the_plane);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("path crossings: all checks passed\n");
  return 0;
}
