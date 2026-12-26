// SPDX-License-Identifier: MIT
// A rounding build of the geometry kernel that failed in a contour's own
// rounding is not made again in the same fillet (mitcad#6069's FailedBuild,
// mitcad#6179). The two suppressed fillets it was made for build in their
// first try since port patch 6082, so no imported design reaches it.
//
// The plate with a U-shaped pocket of tongue_pocket.hpp, free-form ends, 15
// deep; one straight rim edge selected, Tangent Chain on. MitCad's own
// tangent chain adds the rim's other eleven edges to the selection, and the
// kernel follows the same chain from the one edge: both selections give it
// the same contour. Rounded wider than the tongue's end of radius 2.5, the
// kernel fails along that contour, with the added edges and then for the
// selection alone.
//
// Each radius is rounded twice: with every build made again
// (detail::FailedBuildsMadeAgainScope) and as a person's fillet does it.
//   - Over the radii at least one build is left out, and none in the scope.
//   - A build left out stands for one made: the two counts together are the
//     builds of the run that makes them all again.
//   - The error, or the result, is the same.
// And once more on a copy of the plate, as another definition of the same
// fillet (mitcad#6804): the builds that failed are not made there either,
// with the same outcome.
// How the kernel failed (its failure's number) is in the ctest's
// MITCAD_DRESSUP_TRIES lines: 1, 2, 3 and 5 are a contour's own.

#include <cstdio>
#include <exception>
#include <string>

#include "../src/dressup_words.hpp"
#include "../src/history.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "tongue_pocket.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

struct Outcome {
  ShapePtr result;   // null where the fillet failed
  std::string error; // its error then
  int made = 0;      // the kernel's builds
  int left_out = 0;
};

Outcome rounded(const Shape& body, double radius) {
  FilletSet set;
  set.edges = {tongue_pocket::right_rim(body)};
  CHECK(!set.edges.front().empty());
  set.radius = radius;
  set.tangent_chain = true;
  Outcome outcome;
  const detail::RoundingBuilds before = detail::rounding_builds();
  try {
    outcome.result = fillet("F", body, {set});
  } catch (const std::exception& failure) {
    outcome.error = failure.what();
  }
  const detail::RoundingBuilds after = detail::rounding_builds();
  outcome.made = after.made - before.made;
  outcome.left_out = after.left_out - before.left_out;
  return outcome;
}

void test_a_failed_build_is_not_made_again() {
  const ShapePtr body = tongue_pocket::plate(15.0, tongue_pocket::Ends::Free);
  int left_out = 0;
  int left_out_on_copies = 0;
  for (const double radius : {3.0, 4.0, 6.0, 10.0}) {
    Outcome again;
    {
      const detail::FailedBuildsMadeAgainScope scope;
      again = rounded(*body, radius);
    }
    const Outcome once = rounded(*body, radius);
    std::printf("fillet %g: %d builds, %d left out; with each made again %d builds; %s\n", radius, once.made,
                once.left_out, again.made, once.result ? "built" : error_message(once.error).c_str());
    std::fflush(stdout);
    CHECK(again.left_out == 0);
    CHECK(once.made + once.left_out == again.made);
    CHECK((once.result != nullptr) == (again.result != nullptr));
    CHECK(once.error == again.error);
    if (once.result && again.result) {
      CHECK(once.result->face_count() == again.result->face_count());
      CHECK_NEAR(volume(*once.result), volume(*again.result));
    }
    left_out += once.left_out;
    const Outcome other = rounded(*detail::working_copy(*body), radius);
    CHECK(other.made + other.left_out == again.made);
    CHECK(other.left_out >= once.left_out);
    CHECK((other.result != nullptr) == (again.result != nullptr));
    CHECK(other.error == again.error);
    if (other.result && again.result) {
      CHECK(other.result->face_count() == again.result->face_count());
      CHECK_NEAR(volume(*other.result), volume(*again.result));
    }
    left_out_on_copies += other.left_out;
  }
  CHECK(left_out > 0);
  CHECK(left_out_on_copies > left_out);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_failed_build_left_out) {
  test::guarded("a failed build is not made again", test::test_a_failed_build_is_not_made_again);
  if (test::failures == 0) {
    std::puts("test_fillet_failed_build_left_out: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
