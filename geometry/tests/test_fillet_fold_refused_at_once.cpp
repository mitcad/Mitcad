// SPDX-License-Identifier: MIT
// A rounding wider than a bend inside a free-form wall is refused right
// after the geometry kernel's own tries (mitcad#6054). The reported letter
// pockets' rims (mitcad#5169), rounded wider than their tightest bends, were
// refused in the right words but only after every way round a failure had
// failed on them too, 5 to 11 s a rounding. None of those ways can help
// there: each rolls the same ball along the same edge between the same two
// faces, and the ball's contact on the flat face crosses itself.
//
// A plate 40 x 55 x 16 with a U-shaped pocket, the tongue of material
// between its arms ending in a half circle of radius 2.5; one straight rim
// edge selected, Tangent Chain on. detail::fold_refusals counts the fillets
// refused so:
//
//   - the half circles of cubic Bézier quarters (free-form walls), the
//     pocket 15 deep: Fillet 4 is refused in the tightest bend's words with
//     the radius that fits, and counted; Fillet 1 builds, and is not;
//   - the pocket 3 deep, its walls lower than the rounding reaches: Fillet 4
//     is not refused so (the walls are narrow faces, which other ways take
//     away), however it ends;
//   - the half circles arcs of circles (cylinders), 15 deep: Fillet 4 is not
//     refused so (the kernel can end two walls' roundings against each other
//     past a corner that is a face of its own), however it ends.

#include <cstdio>
#include <cstdlib>
#include <exception>
#include <string>

#include <BRepCheck_Analyzer.hxx>

#include "../src/dressup_words.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "tongue_pocket.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

using tongue_pocket::Ends;

// The rim rounded with `radius`: the result (null where it is refused, its
// error in `error`) and how many refusals at a fold it counted.
ShapePtr rounded(double depth, Ends ends, double radius, std::string& error, int& refusals) {
  const ShapePtr body = tongue_pocket::plate(depth, ends);
  FilletSet set;
  set.edges = {tongue_pocket::right_rim(*body)};
  CHECK(!set.edges.front().empty());
  set.radius = radius;
  set.tangent_chain = true;
  error.clear();
  const int before = detail::fold_refusals();
  ShapePtr result;
  try {
    result = fillet("F", *body, {set});
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  refusals = detail::fold_refusals() - before;
  std::printf("depth %g, %s, fillet %g: %s, %d refusals at a fold\n", depth,
              ends == Ends::Free ? "free-form ends" : "arcs", radius,
              result ? "built" : error_message(error).c_str(), refusals);
  return result;
}

void test_a_fold_in_a_free_form_wall_is_refused_at_once() {
  std::string error;
  int refusals = 0;
  CHECK(!rounded(15.0, Ends::Free, 4.0, error, refusals));
  CHECK(refusals > 0);
  const std::string message = error_message(error);
  const std::string said = "fillet failed; the rounding is larger than the edge's tightest bend: at most ";
  CHECK(message.compare(0, said.size(), said) == 0);
  if (message.size() > said.size()) {
    const double fits = std::atof(message.c_str() + said.size());
    CHECK(fits > 2.3 && fits <= 2.5 + 1.0e-9);
  }
  CHECK(message.find("E{") == std::string::npos);
  CHECK(error.find("{\"kind\":\"edge\",\"name\":\"E{") != std::string::npos);
}

void test_a_rounding_within_the_bends_builds() {
  std::string error;
  int refusals = 0;
  const ShapePtr result = rounded(15.0, Ends::Free, 1.0, error, refusals);
  CHECK(result != nullptr);
  CHECK(refusals == 0);
  if (result) {
    CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  }
}

void test_other_ways_are_left_their_cases() {
  std::string error;
  int refusals = 0;
  static_cast<void>(rounded(3.0, Ends::Free, 4.0, error, refusals));
  CHECK(refusals == 0);
  static_cast<void>(rounded(15.0, Ends::Arcs, 4.0, error, refusals));
  CHECK(refusals == 0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_fold_refused_at_once) {
  test::guarded("a fold in a free-form wall is refused at once",
                test::test_a_fold_in_a_free_form_wall_is_refused_at_once);
  test::guarded("a rounding within the bends builds", test::test_a_rounding_within_the_bends_builds);
  test::guarded("other ways are left their cases", test::test_other_ways_are_left_their_cases);
  if (test::failures == 0) {
    std::puts("test_fillet_fold_refused_at_once: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
