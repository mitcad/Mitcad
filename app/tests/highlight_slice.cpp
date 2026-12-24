// SPDX-License-Identifier: MIT
// How long a slice of a large selection's highlights works (mitcad#5721,
// GitHub mitcad/Mitcad#1799, view/HighlightSlice.hpp): about as long as the
// frame of the whole scene that shows it, at least 30 ms as before
// (mitcad#1631), and never so long that Esc waits for it more than for the
// frame (mitcad#6488).
#include "UnitTests.hpp"
#include "view/HighlightSlice.hpp"

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "highlight_slice.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

} // namespace

int highlightSliceTests() {
  failures = 0;
  // No frame drawn yet, and quick frames.
  CHECK(mitcad::highlightSliceMs(0) == 30);
  CHECK(mitcad::highlightSliceMs(16) == 30);
  // As long as the frame.
  CHECK(mitcad::highlightSliceMs(90) == 90);
  CHECK(mitcad::highlightSliceMs(500) == 200);
  CHECK(mitcad::highlightSliceMs(800) == 200);
  // A frame of a large assembly under a software renderer: a quarter of it.
  CHECK(mitcad::highlightSliceMs(1500) == 375);
  CHECK(mitcad::highlightSliceMs(5300) == 1000);
  CHECK(mitcad::highlightSliceMs(12600) == 1000);
  return failures;
}

MITCAD_UNIT_TEST(highlightSliceTests);
