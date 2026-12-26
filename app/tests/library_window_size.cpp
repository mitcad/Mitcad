// SPDX-License-Identifier: MIT
// The size Insert from Library opens at (mitcad#6923,
// files/LibraryWindowSize.hpp): 80 % of its screen's free area, at most
// 1600 x 1000 and at least the 1180 x 680 it had where the screen has the
// room, or the size the user gave it, brought into the screen; and its
// details column, which leaves the room of a large window to the tiles.
#include "UnitTests.hpp"
#include "files/LibraryWindowSize.hpp"

#include <cstdio>

#include <QSize>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "library_window_size.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int libraryWindowSizeTests() {
  using mitcad::libraryDetailsWidth;
  using mitcad::libraryWindowSize;
  failures = 0;
  const QSize frame(16, 48);
  // Each screen with a bar of 40 at its bottom.
  // 1366 x 768: 80 % is less than it had, which the screen has room for.
  CHECK(libraryWindowSize(QSize(1366, 728), frame) == QSize(1180, 680));
  // 1920 x 1080.
  CHECK(libraryWindowSize(QSize(1920, 1040), frame) == QSize(1536, 832));
  // 3840 x 2160: at most 1600 x 1000.
  CHECK(libraryWindowSize(QSize(3840, 2120), frame) == QSize(1600, 1000));
  // 3840 x 2160 at 200 %: 1920 x 1080 logical pixels; 1920 x 1080 at 200 %:
  // 960 x 540, smaller than it had: whole on the screen with its frame.
  CHECK(libraryWindowSize(QSize(1920, 1060), frame) == QSize(1536, 848));
  CHECK(libraryWindowSize(QSize(960, 520), frame) == QSize(944, 472));
  // A wide, low screen: each direction for itself.
  CHECK(libraryWindowSize(QSize(3440, 800), frame) == QSize(1600, 680));
  // A kept size, also one smaller or larger than the default.
  CHECK(libraryWindowSize(QSize(1920, 1040), frame, QSize(1300, 900)) == QSize(1300, 900));
  CHECK(libraryWindowSize(QSize(1920, 1040), frame, QSize(1000, 600)) == QSize(1000, 600));
  CHECK(libraryWindowSize(QSize(3840, 2120), frame, QSize(2400, 1500)) == QSize(2400, 1500));
  // A kept size larger than the screen: brought into it.
  CHECK(libraryWindowSize(QSize(1366, 728), frame, QSize(2400, 1500)) == QSize(1350, 680));
  CHECK(libraryWindowSize(QSize(1366, 728), frame, QSize(2400, 600)) == QSize(1350, 600));
  // None kept.
  CHECK(libraryWindowSize(QSize(1920, 1040), frame, QSize()) == QSize(1536, 832));
  CHECK(libraryWindowSize(QSize(1920, 1040), frame, QSize(0, 0)) == QSize(1536, 832));

  // The details beside the results: the same in a wide window as in a
  // narrow one, the rest the tiles'; never narrower than its page needs, and
  // the results keep their least while the page allows it.
  CHECK(libraryDetailsWidth(1150, 340, 40, 560) == 400);
  CHECK(libraryDetailsWidth(1570, 340, 40, 560) == 400);
  CHECK(libraryDetailsWidth(1150, 450, 40, 560) == 450);
  CHECK(libraryDetailsWidth(920, 340, 40, 560) == 360);
  CHECK(libraryDetailsWidth(800, 340, 40, 560) == 340);
  return failures;
}

MITCAD_UNIT_TEST(libraryWindowSizeTests);
