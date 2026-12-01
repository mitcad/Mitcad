// SPDX-License-Identifier: MIT
// The orientation cube nested beside the toolbar panel's groups
// (mitcad#2872, GitHub mitcad/Mitcad#916): nestCube in
// framework/CubeNest.hpp, the rule the Floating layout places the cube's
// corner by.
#include "UnitTests.hpp"
#include "framework/CubeNest.hpp"

#include <cstdio>

int cubeNestTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "cube_nest: %s\n", message);
      ++failures;
    }
  };
  // A narrow window at 75 %: the view 0..799, the panel's row 12..787 wide
  // from y 60, 156 high (its tab row 40 high), the cube's corner 143 px
  // square at the view's right edge, kGap 8; below the rows it would start
  // at 224.
  const QRect row(12, 60, 776, 156);
  const int size = 143;
  const int cubeLeft = 800 - size; // 657
  const int below = row.bottom() + 1 + 8;
  const int gap = 8;

  // The groups end at x 500: the corner fits right of them, 8 px below the
  // tab row, and the cut-out runs from 8 px left of the cube to the row's
  // lower right, from the tab row's bottom.
  const QRect free(QPoint(500, 100), row.bottomRight());
  const auto nested = nestCube(row, free, cubeLeft, size, below, gap);
  check(nested.has_value(), "the corner fits right of the groups");
  if (nested) {
    check(nested->top == 108, "the cube starts kGap below the tab row");
    check(nested->top < below, "the nested cube is higher than below the rows");
    check(nested->cutout == QRect(QPoint(cubeLeft - gap, 100), row.bottomRight()),
          "the cut-out runs from kGap left of the cube to the row's lower right");
    check(!nested->cutout.intersects(QRect(QPoint(row.left(), row.top()), QPoint(499, row.bottom()))),
          "the cut-out leaves the groups to the panel");
    check(!QRect(cubeLeft, nested->top, size, size).intersects(QRect(QPoint(row.left(), row.top()), QPoint(row.right(), 99))),
          "the cube is clear of the tab row");
  }

  // The groups end exactly kGap left of the cube: it still fits; one
  // pixel further, it does not (the cube stays below the rows).
  check(nestCube(row, QRect(QPoint(cubeLeft - gap, 100), row.bottomRight()), cubeLeft, size, below, gap).has_value(),
        "a corner exactly as wide as the cube and its gap fits");
  check(!nestCube(row, QRect(QPoint(cubeLeft - gap + 1, 100), row.bottomRight()), cubeLeft, size, below, gap),
        "groups that reach into the cube's gap keep it below the rows");

  // A larger cube (150 %, 285 px) does not fit a corner the 75 % one fits:
  // groups that end at x 600 leave 200 px, room for 143 and its gap but
  // not for 285. (The corner from x 500 above has 300 px: 285 and its gap
  // fit there.)
  const QRect narrower(QPoint(600, 100), row.bottomRight());
  check(nestCube(row, narrower, cubeLeft, size, below, gap).has_value(), "the 75 % cube fits the narrower corner");
  check(!nestCube(row, narrower, 800 - 285, 285, below, gap), "a larger cube that does not fit stays below the rows");

  // No free corner (the groups fill the row, or the groups' row hidden).
  check(!nestCube(row, QRect(), cubeLeft, size, below, gap), "no free corner: below the rows");
  // A corner whose cube would start no higher than below the rows gains
  // nothing.
  check(!nestCube(row, free, cubeLeft, size, 108, gap), "a corner no higher than below the rows: below the rows");
  check(!nestCube(row, QRect(QPoint(500, row.bottom() + 1), QPoint(row.right(), row.bottom())), cubeLeft, size, below,
                  gap),
        "an empty corner under the row's bottom edge: below the rows");
  // A panel on the right edge moves the cube left: it nests left of it
  // only when it still clears the groups.
  check(nestCube(row, free, cubeLeft - 120, size, below, gap).has_value() == (cubeLeft - 120 - gap >= 500),
        "a cube moved left by a right panel nests while it clears the groups");
  check(!nestCube(row, free, 200, size, below, gap), "a cube moved over the groups does not nest");
  return failures;
}
MITCAD_UNIT_TEST(cubeNestTests);
