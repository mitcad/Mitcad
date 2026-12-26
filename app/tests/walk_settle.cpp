// SPDX-License-Identifier: MIT
// When the command walk closes what a walked command opened (mitcad#7042,
// framework/WalkSettle.hpp).
#include "UnitTests.hpp"
#include "framework/WalkSettle.hpp"

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "walk_settle.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int walkSettleTests() {
  failures = 0;
  using mitcad::walkSettled;
  // A panel or dialog that shows: after its own fit (50 ms), however much
  // it still logs of its layout.
  CHECK(!walkSettled(true, true, 50, 50));
  CHECK(walkSettled(true, true, 60, 0));
  CHECK(walkSettled(true, false, 60, 60));
  // Only a logged line: a window may still come, so not before the log is
  // quiet.
  CHECK(!walkSettled(false, true, 60, 60));
  CHECK(!walkSettled(false, true, 149, 149));
  CHECK(!walkSettled(false, true, 200, 99));
  CHECK(walkSettled(false, true, 150, 100));
  // Nothing at all: the whole time, and no longer for one that keeps
  // logging.
  CHECK(!walkSettled(false, false, 399, 399));
  CHECK(walkSettled(false, false, 400, 400));
  CHECK(walkSettled(false, true, 400, 0));
  return failures;
}

MITCAD_UNIT_TEST(walkSettleTests);
