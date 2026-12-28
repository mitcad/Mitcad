// SPDX-License-Identifier: MIT
// Which frames of a slow, large view are lighter while its camera moves
// (mitcad#7385): MotionRelief in view/MotionRelief.hpp, which
// OcctViewer::handleViewRedraw asks. With it the line of what a navigation's
// frames cost, NavigationTiming::costLine in view/NavigationTiming.hpp.
#include "UnitTests.hpp"
#include "view/MotionRelief.hpp"
#include "view/NavigationTiming.hpp"
#include "view/ViewNavigation.hpp"

#include <cstdint>
#include <cstdio>
#include <optional>

namespace {

int failures = 0;

// A failed check names its file and line, then what was expected.
void check(bool condition, const char* message, int line) {
  if (!condition) {
    std::fprintf(stderr, "navigation_timing.cpp:%d: check failed: %s\n", line, message);
    ++failures;
  }
}

#define CHECK(condition, message) check((condition), (message), __LINE__)

// The view's part in it: a frame at `now`, as handleViewRedraw draws it.
// Whether it drew the whole scene, and how.
struct View {
  mitcad::ViewNavigation navigation;
  mitcad::MotionRelief relief;
  int bodies = 850;
  double fullMs = 90.0;
  double onePassMs = 45.0;

  std::optional<mitcad::MotionLook> frame(std::int64_t now, bool cameraMoved) {
    const bool moving = navigation.movingAt(now, false);
    const mitcad::MotionLook look = relief.look(moving, cameraMoved, true);
    std::optional<mitcad::MotionLook> drawn;
    if (cameraMoved || relief.fullFrameDue(moving)) {
      drawn = look;
      relief.shown(look);
      relief.drawn(look, bodies,
                   look == mitcad::MotionLook::Full      ? fullMs
                   : look == mitcad::MotionLook::OnePass ? onePassMs
                                                         : 15.0);
    }
    if (cameraMoved) {
      navigation.cameraMoved(now);
    }
    navigation.update(now, false);
    return drawn;
  }
};

// Lighter frames in a motion of a slow, large view alone, and the full one
// after it (mitcad#7385).
void motionReliefTests() {
  using mitcad::MotionLook;
  using mitcad::MotionRelief;
  // A drag of the slow assembly: two slow frames in full, two in one pass,
  // still slow, then without the edges; the release draws it in full.
  View view;
  view.navigation.setButtons(true);
  CHECK(view.frame(0, true) == MotionLook::Full && view.frame(100, true) == MotionLook::Full,
        "two slow frames before the first lighter one");
  CHECK(view.frame(200, true) == MotionLook::OnePass && view.frame(250, true) == MotionLook::OnePass,
        "then each body once");
  CHECK(view.frame(300, true) == MotionLook::NoEdges, "without the edges where that is still slow");
  CHECK(!view.frame(320, false), "a held button alone draws nothing again");
  view.navigation.setButtons(false);
  CHECK(view.relief.owed() && view.frame(340, false) == MotionLook::Full && !view.relief.owed(),
        "the release draws the view in full, though the camera kept still");
  // The next motion is lighter from its first frame: no slow start. Wheel
  // bursts within the quiet time are one motion.
  for (const std::int64_t now : {1000, 1050, 1200, 1250}) {
    view.navigation.stepped(now);
    CHECK(view.frame(now, true) == MotionLook::NoEdges, "a wheel burst lighter from its first step");
  }
  CHECK(!view.frame(1250 + mitcad::ViewNavigation::kQuietMilliseconds - 1, false), "no full frame in its quiet time");
  CHECK(view.frame(1250 + mitcad::ViewNavigation::kQuietMilliseconds, false) == MotionLook::Full,
        "in full once the bursts are over");
  // A drag that moves no camera (a window selection, an edit) is in full.
  view.navigation.setButtons(true);
  CHECK(view.relief.look(true, false, true) == MotionLook::Full, "a drag that moves no camera is drawn in full");
  // A style that is nothing without its edges keeps them.
  CHECK(view.relief.look(true, true, false) == MotionLook::OnePass, "the paper styles keep their edges");
  // Few bodies left in sight: in full again at once.
  view.bodies = MotionRelief::kLargeView - 1;
  view.frame(3000, true);
  CHECK(view.frame(3100, true) == MotionLook::Full && view.frame(3200, true) == MotionLook::Full,
        "a view of few bodies is drawn in full, slow or not");

  // One slow frame among fast ones (bodies uploaded) changes nothing; the
  // edges stay where one pass is fast enough.
  View other;
  other.onePassMs = 20.0;
  other.navigation.setButtons(true);
  for (const double ms : {90.0, 12.0, 90.0, 12.0}) {
    other.fullMs = ms;
    CHECK(other.frame(0, true) == MotionLook::Full, "a single slow frame is no slow view");
  }
  other.fullMs = 90.0;
  other.frame(0, true);
  other.frame(0, true);
  for (int i = 0; i < 5; ++i) {
    CHECK(other.frame(0, true) == MotionLook::OnePass, "the edges stay where one pass is fast enough");
  }
  // Fast again at rest (bodies hidden): in full again.
  other.relief.drawn(MotionLook::Full, 850, 10.0);
  other.relief.drawn(MotionLook::Full, 850, 10.0);
  CHECK(other.frame(0, true) == MotionLook::Full, "a view grown fast is drawn in full");
  // The wait for the screen's refresh is no cost, the driver's queue is.
  CHECK(MotionRelief::cost(10.0, 16.0, 16.7) == 10.0 && MotionRelief::cost(10.0, 56.0, 16.0) == 50.0,
        "only what the presentation takes beyond a refresh counts");
}

} // namespace

int navigationTimingTests() {
  using namespace mitcad;
  failures = 0;

  // What the frames cost, the lighter ones apart (mitcad#7385); a frame not
  // presented yet as its navigation ended counts no presentation.
  NavigationTiming timing;
  CHECK(timing.costLine().isEmpty(), "no whole scene drawn: no costs");
  timing.presented(9.0); // the frame before the navigation
  timing.cost(MotionLook::Full, 1.0, 60.0, 3560);
  timing.presented(35.0);
  timing.cost(MotionLook::OnePass, 1.0, 30.0, 1780);
  timing.presented(12.0);
  timing.cost(MotionLook::NoEdges, 2.0, 16.0, 890);
  CHECK(timing.costLine() ==
            QStringLiteral("View navigation cost: 1 full frame(s), 96.0 ms each (events 1.0, redraw 60.0, presenting "
                           "35.0), 3560 body draws; 2 lighter frame(s), 36.5 ms each (events 1.5, redraw 23.0, "
                           "presenting 12.0), 1335 body draws, 1 without edges"),
        "the full and the lighter frames' costs apart");
  motionReliefTests();
  return failures;
}
MITCAD_UNIT_TEST(navigationTimingTests);
