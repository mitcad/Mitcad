// SPDX-License-Identifier: MIT
// A navigation's frames timed (mitcad#2967, GitHub mitcad/Mitcad#980):
// NavigationTiming in view/NavigationTiming.hpp, which OcctViewer::paintView
// feeds with each navigation frame's beginning, draw time and what moved the
// camera, and whose line the view logs as the navigation ends.
#include "UnitTests.hpp"
#include "view/NavigationTiming.hpp"

#include <cstdio>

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

} // namespace

int navigationTimingTests() {
  using namespace mitcad;
  failures = 0;

  // Nothing drawn: no line.
  NavigationTiming timing;
  CHECK(timing.frames() == 0 && timing.line(QSize(800, 600), 4).isEmpty(), "a navigation without frames logs nothing");
  CHECK(timing.framesPerSecond() == 0.0, "no frame rate without frames");

  // An orbit: five frames over 100 ms, one of them held back 40 ms; the
  // last frame after the release names nothing and adds no name.
  timing.frame(1000.0, 4.0, NavigationTiming::Orbit);
  timing.frame(1020.0, 3.5, NavigationTiming::Orbit);
  timing.frame(1060.0, 12.25, NavigationTiming::Orbit);
  timing.frame(1080.0, 5.0, NavigationTiming::Orbit);
  timing.frame(1100.0, 2.0, NavigationTiming::None);
  CHECK(timing.frames() == 5, "five frames");
  CHECK(timing.lastedMs() == 100.0, "from the first frame's beginning to the last one's: 100 ms");
  CHECK(timing.longestMs() == 40.0, "the longest time between two frames: 40 ms");
  CHECK(timing.slowestDrawMs() == 12.25, "the slowest draw: 12.25 ms");
  CHECK(timing.framesPerSecond() == 40.0, "four intervals in 100 ms: 40 frames a second");
  CHECK(timing.kindsText() == QStringLiteral("orbit"), "the frame after the release adds no name");
  CHECK(timing.line(QSize(2560, 1385), 0) ==
            QStringLiteral("View navigation timing: orbit, 5 frame(s) in 0.10 s, 40.0 fps, longest frame 40.0 ms, "
                           "slowest draw 12.25 ms, at 2560x1385 with 0 sample(s)"),
        "the orbit's line with the view's size and samples");

  // A new navigation counts from nothing: a pan with a zoom in it.
  timing.start();
  CHECK(timing.frames() == 0 && timing.kinds() == NavigationTiming::None, "a new navigation starts from nothing");
  timing.frame(5000.0, 1.0, NavigationTiming::Pan);
  CHECK(timing.framesPerSecond() == 0.0 && timing.lastedMs() == 0.0, "one frame: no time, no rate");
  CHECK(timing.line(QSize(800, 600), 4) ==
            QStringLiteral("View navigation timing: pan, 1 frame(s) in 0.00 s, 0.0 fps, longest frame 0.0 ms, "
                           "slowest draw 1.00 ms, at 800x600 with 4 sample(s)"),
        "a single frame's line");
  timing.frame(5016.0, 1.0, NavigationTiming::Zoom);
  CHECK(timing.kindsText() == QStringLiteral("pan and zoom"), "two kinds joined by 'and'");
  timing.frame(5032.0, 1.0, NavigationTiming::Orbit | NavigationTiming::Animation);
  CHECK(timing.kindsText() == QStringLiteral("orbit, pan, zoom and animation"), "kinds in a fixed order");

  // Nothing named the camera's move (wheel steps, a 3D mouse, keys).
  timing.start();
  timing.frame(100.0, 2.0, NavigationTiming::None);
  timing.frame(116.0, 2.0, NavigationTiming::None);
  CHECK(timing.kindsText() == QStringLiteral("wheel or other steps"), "a navigation of steps alone");

  // A clock that went back or a time that is not a number counts no time.
  timing.start();
  timing.frame(200.0, 2.0, NavigationTiming::Turntable);
  timing.frame(150.0, 2.0, NavigationTiming::Turntable);
  timing.frame(std::nan(""), 2.0, NavigationTiming::Turntable);
  CHECK(timing.frames() == 2 && timing.lastedMs() == 0.0 && timing.longestMs() == 0.0,
        "a time before the last frame's adds no time, a time that is not a number no frame");
  CHECK(timing.kindsText() == QStringLiteral("turntable"), "the turntable's turn");
  return failures;
}
MITCAD_UNIT_TEST(navigationTimingTests);
