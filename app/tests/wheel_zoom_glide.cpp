// SPDX-License-Identifier: MIT
// Smooth wheel zoom (mitcad#3367, view/WheelZoomGlide.hpp): a burst of wheel
// steps glides over frames to exactly the zoom the steps give one by one,
// whatever the frames' times; each frame moves the same way and less than
// what is left (continuous motion); new steps add to what is left instead of
// queueing behind it; a step the other way takes off what is left at once;
// a slow frame takes a larger share; finish and drop end the glide.
#include "UnitTests.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include "view/WheelZoomGlide.hpp"

namespace {
int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "wheel_zoom_glide.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

using mitcad::WheelZoomGlide;

// A wheel notch of 120 is 15 view zoom steps (OcctViewer::wheelEvent).
constexpr double kNotch = 15.0;

// The zoom factor of a view zoom step, as AIS_ViewController::handleZoom
// computes it.
double factorOf(double delta) {
  const double factor = std::abs(delta) / 100.0 + 1.0;
  return delta > 0.0 ? factor : 1.0 / factor;
}

bool nearlyEqual(double a, double b, double relative = 1e-12) {
  return std::abs(a - b) <= relative * std::max(1.0, std::max(std::abs(a), std::abs(b)));
}

// Runs frames of `frameMs` until the glide ends; the product of their
// factors, and how many frames it took.
double runOut(WheelZoomGlide& glide, double frameMs, int& frames) {
  double zoom = 1.0;
  frames = 0;
  while (glide.active() && frames < 10000) {
    zoom *= factorOf(glide.step(frameMs));
    ++frames;
  }
  return zoom;
}

void conversionTests() {
  for (const double delta : {0.0, 0.5, 15.0, -15.0, 45.0, -120.0, 1e-9, -1e-9}) {
    CHECK(nearlyEqual(WheelZoomGlide::deltaOf(WheelZoomGlide::logOf(delta)), delta, 1e-12));
    // The logarithm is that of the view's own factor.
    CHECK(nearlyEqual(WheelZoomGlide::logOf(delta), std::log(factorOf(delta)), 1e-12));
  }
}

void sameFinalZoomTests() {
  // Three notches in, at 60 frames a second, a frame between the notches or
  // all three before the first frame: the zoom of the three taken one by one.
  const double three = factorOf(kNotch) * factorOf(kNotch) * factorOf(kNotch);
  for (const double frameMs : {4.0, 16.7, 33.0, 100.0, 400.0}) {
    WheelZoomGlide together;
    together.add(kNotch);
    together.add(kNotch);
    together.add(kNotch);
    int frames = 0;
    CHECK(nearlyEqual(runOut(together, frameMs, frames), three, 1e-9));

    WheelZoomGlide apart;
    double zoom = 1.0;
    for (int notch = 0; notch < 3; ++notch) {
      apart.add(kNotch);
      zoom *= factorOf(apart.step(frameMs));
    }
    zoom *= runOut(apart, frameMs, frames);
    CHECK(nearlyEqual(zoom, three, 1e-9));
  }
  // Out, and a zoom about the reversed direction: the inverse.
  WheelZoomGlide out;
  out.add(-kNotch);
  out.add(-kNotch);
  int frames = 0;
  CHECK(nearlyEqual(runOut(out, 16.7, frames), 1.0 / (factorOf(kNotch) * factorOf(kNotch)), 1e-9));
  // A high-resolution wheel's eighth notches add up to the same zoom.
  WheelZoomGlide fine;
  double eighths = 1.0;
  for (int i = 0; i < 8; ++i) {
    fine.add(kNotch / 8.0);
    eighths *= factorOf(kNotch / 8.0);
  }
  CHECK(nearlyEqual(runOut(fine, 16.7, frames), eighths, 1e-9));
}

void continuousMotionTests() {
  // One notch at 60 frames a second: several frames, each zooming in, each
  // less than the one before (it eases out) up to the last, which takes the
  // unseen rest, none the whole notch, and done within a quarter of a
  // second.
  WheelZoomGlide glide;
  glide.add(kNotch);
  std::vector<double> steps;
  while (glide.active() && steps.size() < 1000) {
    steps.push_back(glide.step(16.7));
  }
  CHECK(steps.size() >= 5);
  CHECK(static_cast<double>(steps.size()) * 16.7 <= 250.0);
  CHECK(steps.front() > 0.0 && steps.front() < kNotch * 0.5);
  for (std::size_t i = 1; i < steps.size(); ++i) {
    CHECK(steps[i] > 0.0);
    CHECK(i + 1 == steps.size() || steps[i] <= steps[i - 1]);
  }
  CHECK(steps.back() < 0.5); // under half a percent of zoom
  CHECK(!glide.active());
  CHECK(glide.step(16.7) == 0.0);
}

void coalescingTests() {
  // A notch while one glides adds to what is left: no queue, what is left is
  // the rest of the first and the whole second.
  WheelZoomGlide glide;
  glide.add(kNotch);
  const double first = glide.step(16.7);
  const double rest = factorOf(kNotch) / factorOf(first);
  glide.add(kNotch);
  CHECK(nearlyEqual(factorOf(glide.left()), rest * factorOf(kNotch), 1e-12));
  // The next frame takes the same share of the larger rest: the motion
  // speeds up rather than waiting for the first notch to end.
  const double second = glide.step(16.7);
  CHECK(second > first);
}

void reversalTests() {
  // Two notches in, one frame, then a notch out: what is left of the two
  // shrinks at once by a whole notch, and the next frame already zooms less
  // in than it would have.
  WheelZoomGlide glide;
  glide.add(kNotch);
  glide.add(kNotch);
  glide.step(16.7);
  WheelZoomGlide kept = glide;
  const double leftBefore = WheelZoomGlide::logOf(glide.left());
  glide.add(-kNotch);
  CHECK(nearlyEqual(WheelZoomGlide::logOf(glide.left()), leftBefore - WheelZoomGlide::logOf(kNotch), 1e-12));
  CHECK(glide.step(16.7) < kept.step(16.7));
  // One notch in and, before a frame, one out: nothing is left.
  WheelZoomGlide still;
  still.add(kNotch);
  still.add(-kNotch);
  CHECK(!still.active() || std::abs(still.left()) < 1e-12);
  // One notch in, a frame, then two out: the next frame zooms out.
  WheelZoomGlide back;
  back.add(kNotch);
  const double in = back.step(16.7);
  CHECK(in > 0.0);
  back.add(-kNotch);
  back.add(-kNotch);
  const double out = back.step(16.7);
  CHECK(out < 0.0);
  int frames = 0;
  const double zoom = factorOf(in) * factorOf(out) * runOut(back, 16.7, frames);
  CHECK(nearlyEqual(zoom, 1.0 / factorOf(kNotch), 1e-9));
}

void slowFrameTests() {
  // A dense design's slow frame takes a larger share: a quarter of a second
  // takes all of a notch at once.
  WheelZoomGlide fast;
  fast.add(kNotch);
  WheelZoomGlide slow;
  slow.add(kNotch);
  CHECK(slow.step(100.0) > fast.step(16.7));
  WheelZoomGlide stalled;
  stalled.add(kNotch);
  CHECK(nearlyEqual(stalled.step(250.0), kNotch, 1e-9));
  CHECK(!stalled.active());
  // A frame with no time since the step still zooms; a time that is no
  // number counts as one time constant.
  WheelZoomGlide now;
  now.add(kNotch);
  CHECK(now.step(0.0) > 0.0);
  WheelZoomGlide odd;
  odd.add(kNotch);
  CHECK(odd.step(std::nan("")) > 0.0);
}

void endTests() {
  WheelZoomGlide glide;
  CHECK(!glide.active());
  CHECK(glide.finish() == 0.0);
  glide.add(kNotch);
  glide.add(kNotch);
  const double first = glide.step(16.7);
  // finish: all that is left in one step, to the same final zoom.
  const double rest = glide.finish();
  CHECK(!glide.active());
  CHECK(nearlyEqual(factorOf(first) * factorOf(rest), factorOf(kNotch) * factorOf(kNotch), 1e-12));
  // drop: nothing more.
  glide.add(kNotch);
  glide.drop();
  CHECK(!glide.active());
  CHECK(glide.step(16.7) == 0.0);
  // A step that is no number is not taken.
  glide.add(std::nan(""));
  CHECK(!glide.active());
}

// The frames of the UI test ui-wheel-zoom-glide, which counts every frame as
// 16 ms (MITCAD_TEST_WHEEL_GLIDE_FRAME_MS, mitcad#3487): two notches out in
// one wheel event over 14 frames, three notches in over 16, two in and one
// out over 12, each to the notches' zoom; one in and one out cancel before a
// frame, and nothing is left to glide.
void testClockTests() {
  struct Case {
    std::vector<double> steps;
    int frames;
  };
  const std::vector<Case> cases = {
      {{-2.0 * kNotch}, 14},
      {{kNotch, kNotch, kNotch}, 16},
      {{kNotch, kNotch, -kNotch}, 12},
  };
  for (const Case& each : cases) {
    WheelZoomGlide glide;
    double expected = 1.0;
    for (const double step : each.steps) {
      glide.add(step);
      expected *= factorOf(step);
    }
    int frames = 0;
    const double zoom = runOut(glide, 16.0, frames);
    CHECK(frames == each.frames);
    CHECK(nearlyEqual(zoom, expected, 1e-12));
  }
  WheelZoomGlide cancelled;
  cancelled.add(kNotch);
  cancelled.add(-kNotch);
  CHECK(!cancelled.active());
}

} // namespace

int wheelZoomGlideTests() {
  conversionTests();
  sameFinalZoomTests();
  continuousMotionTests();
  coalescingTests();
  reversalTests();
  slowFrameTests();
  endTests();
  testClockTests();
  return failures;
}
MITCAD_UNIT_TEST(wheelZoomGlideTests);
