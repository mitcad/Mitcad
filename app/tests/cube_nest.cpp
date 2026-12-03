// SPDX-License-Identifier: MIT
// The orientation cube in the toolbar panel's upper right corner
// (mitcad#2872, GitHub mitcad/Mitcad#916; mitcad#3093: only with
// Preferences › Display › Compact view, the command search moved left):
// nestCube, freeCornerLeft and tabRowShift in framework/CubeNest.hpp, the
// rule the Floating layout places the cube's corner by.
#include "UnitTests.hpp"
#include "framework/CubeNest.hpp"

#include <cstdio>

namespace {

int failures = 0;

// A failed check names its file and line, then what was expected.
void check(bool condition, const char* message, int line) {
  if (!condition) {
    std::fprintf(stderr, "cube_nest.cpp:%d: check failed: %s\n", line, message);
    ++failures;
  }
}

#define CHECK(condition, message) check((condition), (message), __LINE__)

} // namespace

int cubeNestTests() {
  using namespace mitcad;
  failures = 0;
  // A narrow window at 75 %: the view 0..799, the panel's row 12..787 wide
  // from y 60, 156 high (its tab row 40 high), the cube's corner 143 px
  // square at the view's right edge, kGap 8; below the rows it would start
  // at 224.
  const QRect row(12, 60, 776, 156);
  const int size = 143;
  const int cubeLeft = 800 - size; // 657
  const int below = row.bottom() + 1 + 8;
  const int gap = 8;

  // The tab row's contents (the tabs, their +, the search moved left
  // beside them, with the row's margins) end at x 470, the groups at 500:
  // the corner is free from x 500 at the row's top.
  const int tabRowEnd = 470;
  const int groupsEnd = 500;
  CHECK(freeCornerLeft(tabRowEnd, groupsEnd) == 500, "the groups end further right: the corner starts after them");
  CHECK(freeCornerLeft(690, groupsEnd) == 690, "the tab row ends further right: the corner starts after it");
  const QRect free(QPoint(freeCornerLeft(tabRowEnd, groupsEnd), row.top()), row.bottomRight());

  // Compact view off (the default): the cube never nests, however much
  // room the panel leaves, at any window size; the panel is never cut.
  CHECK(!nestCube(false, row, free, cubeLeft, size, below, gap), "Compact view off: the cube stays below the rows");
  const QRect wideRow(12, 60, 1896, 156); // a 1920 px wide window
  const QRect wideFree(QPoint(700, wideRow.top()), wideRow.bottomRight());
  CHECK(!nestCube(false, wideRow, wideFree, 1920 - size, size, below, gap),
        "Compact view off in a wide window: below the rows, as before the corner existed");
  CHECK(!nestCube(false, wideRow, wideFree, 1920 - 285, 285, below, gap),
        "Compact view off with a larger cube: below the rows");

  // Compact view on: the cube takes the row's upper right corner, its top
  // at the row's top (beside the tabs), and the cut-out runs from kGap left
  // of the cube to the row's lower right, from the row's top.
  const auto nested = nestCube(true, row, free, cubeLeft, size, below, gap);
  CHECK(nested.has_value(), "Compact view on: the corner fits right of the tab row and the groups");
  if (nested) {
    CHECK(nested->top == row.top(), "the cube starts at the panel's top, beside the tabs");
    CHECK(nested->top < below, "the nested cube is higher than below the rows");
    CHECK(nested->cutout == QRect(QPoint(cubeLeft - gap, row.top()), row.bottomRight()),
          "the cut-out runs from kGap left of the cube to the row's lower right, from its top");
    CHECK(!nested->cutout.intersects(QRect(QPoint(row.left(), row.top()), QPoint(groupsEnd - 1, row.bottom()))),
          "the cut-out leaves the tabs, the search and the groups to the panel");
  }
  CHECK(nestCube(true, wideRow, wideFree, 1920 - size, size, below, gap).has_value(),
        "Compact view on in a wide window: the cube nests too (no size limit)");

  // The search's room: a tab row whose contents with the search beside the
  // tabs reach into the cube's gap keeps the cube below the rows (nothing
  // moves); exactly kGap left of the cube still fits.
  const QRect searchExact(QPoint(freeCornerLeft(cubeLeft - gap, groupsEnd), row.top()), row.bottomRight());
  CHECK(nestCube(true, row, searchExact, cubeLeft, size, below, gap).has_value(),
        "a tab row ending exactly kGap left of the cube leaves the search room");
  const QRect searchOver(QPoint(freeCornerLeft(cubeLeft - gap + 1, groupsEnd), row.top()), row.bottomRight());
  CHECK(!nestCube(true, row, searchOver, cubeLeft, size, below, gap),
        "no room for the search beside the cube: the cube stays below the rows");

  // The groups never fold for the cube: groups that reach into the cube's
  // gap keep it below the rows; exactly kGap left of it, it fits.
  const QRect exact(QPoint(cubeLeft - gap, row.top()), row.bottomRight());
  CHECK(nestCube(true, row, exact, cubeLeft, size, below, gap).has_value(),
        "a corner exactly as wide as the cube and its gap fits");
  CHECK(!nestCube(true, row, QRect(QPoint(cubeLeft - gap + 1, row.top()), row.bottomRight()), cubeLeft, size, below,
                  gap),
        "groups that reach into the cube's gap keep it below the rows");

  // A larger cube (150 %, 285 px, its left edge at 515) does not fit the
  // corner just wide enough for the 75 % one; right of contents that end at
  // x 500 it fits (515 - kGap = 507), its cut-out from x 507.
  const int largeSize = 285;
  const int largeLeft = 800 - largeSize; // 515
  CHECK(!nestCube(true, row, exact, largeLeft, largeSize, below, gap),
        "a larger cube in a corner only as wide as the smaller one stays below the rows");
  const auto large = nestCube(true, row, free, largeLeft, largeSize, below, gap);
  CHECK(large.has_value() && large->top == row.top() &&
            large->cutout == QRect(QPoint(largeLeft - gap, row.top()), row.bottomRight()),
        "a larger cube nests right of contents that leave it room with its gap");
  const QRect narrower(QPoint(600, row.top()), row.bottomRight());
  CHECK(nestCube(true, row, narrower, cubeLeft, size, below, gap).has_value(), "the 75 % cube fits the narrower corner");
  CHECK(!nestCube(true, row, narrower, largeLeft, largeSize, below, gap),
        "a larger cube that does not fit stays below the rows");

  // No free corner (the contents fill the row).
  CHECK(!nestCube(true, row, QRect(), cubeLeft, size, below, gap), "no free corner: below the rows");
  // A corner whose cube would start no higher than below the rows gains
  // nothing.
  CHECK(!nestCube(true, row, free, cubeLeft, size, row.top(), gap),
        "a corner no higher than below the rows: below the rows");
  CHECK(!nestCube(true, row, QRect(QPoint(500, row.bottom() + 1), QPoint(row.right(), row.bottom())), cubeLeft, size,
                  below, gap),
        "an empty corner under the row's bottom edge: below the rows");
  // A panel on the right edge moves the cube left: it nests left of it
  // only when it still clears the contents.
  CHECK(nestCube(true, row, free, cubeLeft - 120, size, below, gap).has_value() == (cubeLeft - 120 - gap >= 500),
        "a cube moved left by a right panel nests while it clears the contents");
  CHECK(!nestCube(true, row, free, 200, size, below, gap), "a cube moved over the contents does not nest");

  // The tab row beside the cut-out (the ribbon's coordinates: the row 776
  // wide from x 0, the cut-out from x 649 - 12 = 637): its contents move
  // left by the overlap, so that the search ends at its margin left of the
  // cube's corner; without a cut-out, or one right of the row, nothing moves.
  const QRect cutout(QPoint(cubeLeft - gap - row.left(), 0), QPoint(row.width() - 1, row.height() - 1));
  CHECK(tabRowShift(row.width(), cutout) == 139, "the tab row's contents move left by the cut-out's width");
  CHECK(tabRowShift(row.width(), QRect()) == 0, "no cut-out: the search stays at the row's right end");
  CHECK(tabRowShift(600, cutout) == 0, "a cut-out right of the row moves nothing");

  // A tall upper right card under a cube below the rows (GitHub
  // mitcad/Mitcad#916's second picture): it stays below the cube while
  // that leaves it half the room from the rows down, so the cube stays at
  // the upper right. A window about 760 high at 75 %: the rows end at 211,
  // the cards at 705, the cube's corner 143 high below the rows.
  const int fromRows = 705 - 211;        // 494
  const int belowCube = 705 - 211 - 143; // 351
  CHECK(cardBelowCube(belowCube, fromRows), "a tall card in a window of usual height stays below the cube");
  CHECK(cardBelowCube(fromRows / 2, fromRows), "exactly half the room: the card stays below the cube");
  CHECK(!cardBelowCube(fromRows / 2 - 1, fromRows), "less than half the room: the card moves up beside the cube");
  // A short window (the cards end at 400): the cube would take more than
  // half of the card's room, so the card moves up and the cube left of it.
  CHECK(!cardBelowCube(400 - 211 - 143, 400 - 211), "in a short window the card moves up beside the cube");
  // No room at all below the cube (the cube's corner reaches the cards'
  // bottom): beside it.
  CHECK(!cardBelowCube(-20, fromRows), "no room below the cube: the card moves up beside it");
  CHECK(cardBelowCube(0, 0), "no room from the rows either: nothing to gain by moving up");
  return failures;
}
MITCAD_UNIT_TEST(cubeNestTests);
