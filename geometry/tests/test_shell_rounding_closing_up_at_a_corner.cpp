// SPDX-License-Identifier: MIT
// Shell of a block whose front rim's rounding is exactly as wide as the
// wall, round rounded corners (mitcad#6107, GitHub mitcad/Mitcad#1840: a
// part of 2006 whose 2 mm shell was refused in the import's replay).
//
// The body (rounded_corner_block.hpp), shelled
// 2 mm inside with the back removed, the front rim's rounding closes up to
// its centre line: the wall was built, then measuring the rounding's
// distance to the inside for the shell's notes raised an error of the
// geometry kernel's without a message (port patch 6107), which was said as
// the kernel's offset failing. Checked: the wall as the part's file stores
// it (its volume, 50 faces, valid), the note that the rounding closes up
// and none that the wall is thinner there or was not measured; and at
// 1.5 mm, less than the rounding, a wall without that note.

#include <cstdio>

#include <BRepCheck_Analyzer.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "rounded_corner_block.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;
using namespace rounded_corner_block;

void test_wall_as_wide_as_the_rounding() {
  const ShapePtr body = block();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK_NEAR(volume(*body), kBlock);
  CHECK(body->face_count() == 29);

  const ShapePtr wall = shelled(*body, 2.0);
  CHECK(BRepCheck_Analyzer(wall->occt()).IsValid());
  CHECK_NEAR(volume(*wall), kShelled);
  CHECK(wall->face_count() == 50);
  CHECK(noted(*wall, "closes up at this wall thickness, which is not less than its radius"));
  CHECK(!noted(*wall, "the wall is thinner than"));
  CHECK(!noted(*wall, "the wall does not fit under"));
  CHECK(!noted(*wall, "could not be measured"));

  const ShapePtr thin = shelled(*body, 1.5);
  CHECK(BRepCheck_Analyzer(thin->occt()).IsValid());
  CHECK(volume(*thin) < volume(*wall));
  CHECK(!noted(*thin, "closes up at this wall thickness"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_rounding_closing_up_at_a_corner) {
  test::guarded("test_wall_as_wide_as_the_rounding", test::test_wall_as_wide_as_the_rounding);
  if (test::failures == 0) {
    std::puts("test_shell_rounding_closing_up_at_a_corner: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
