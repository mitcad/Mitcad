// SPDX-License-Identifier: MIT
// How often the rendered view shows the frames that refine it
// (render/FramePace.hpp, mitcad#7903).
#include "UnitTests.hpp"
#include "render/FramePace.hpp"

#include <algorithm>
#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "frame_pace.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::render::frameWaitMs;
using mitcad::render::kLongestFrameWaitMs;

// How many frames of a render are shown that brings one every `everyMs` for
// `lengthMs`, each `costMs` to show; its last one is shown in any case.
int shownOf(long long lengthMs, long long everyMs, long long costMs) {
  int shown = 0;
  long long last = 0;
  long long idleAt = 0; // when the window's thread is done with the last one
  for (long long at = everyMs; at < lengthMs; at += everyMs) {
    const long long now = std::max(at, idleAt);
    if (frameWaitMs(shown, costMs, now - last) == 0) {
      ++shown;
      last = now;
      idleAt = now + costMs;
    }
  }
  return shown + 1;
}

} // namespace

int framePaceTests() {
  failures = 0;
  // A view's first two frames come at once, whatever they cost.
  CHECK(frameWaitMs(0, 500, 0) == 0);
  CHECK(frameWaitMs(1, 500, 0) == 0);
  // Then a quarter of the time at most goes into showing them.
  CHECK(frameWaitMs(2, 120, 0) == 480);
  CHECK(frameWaitMs(2, 120, 130) == 350);
  CHECK(frameWaitMs(2, 120, 480) == 0);
  CHECK(frameWaitMs(7, 120, 5000) == 0);
  // Where they cost nothing there is no wait.
  CHECK(frameWaitMs(2, 0, 0) == 0);
  // Not longer than the limit, and longer than such a frame itself takes.
  CHECK(frameWaitMs(2, 60000, 0) == kLongestFrameWaitMs);
  CHECK(frameWaitMs(2, 1200, 1200) == 3600);
  // A clock that says nothing sensible never makes the wait longer.
  CHECK(frameWaitMs(2, 100, -50) == 400);
  CHECK(frameWaitMs(2, -10, 0) == 0);

  // A render of 1.5 s with a frame every 0.15 s: all ten where a frame costs
  // 5 ms, few where it costs 120 ms.
  CHECK(shownOf(1500, 150, 5) == 10);
  CHECK(shownOf(1500, 150, 120) <= 5);
  return failures;
}
MITCAD_UNIT_TEST(framePaceTests);
