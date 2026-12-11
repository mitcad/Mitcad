// SPDX-License-Identifier: MIT
// A window resized live (mitcad#2967, GitHub mitcad/Mitcad#980):
// LiveResize and liveResizeLine in view/LiveResize.hpp, which
// OcctViewer::paintView feeds with the view's size steps and frame times.
#include "UnitTests.hpp"
#include "view/LiveResize.hpp"

#include <cstdio>

namespace {

int failures = 0;

// A failed check names its file and line, then what was expected.
void check(bool condition, const char* message, int line) {
  if (!condition) {
    std::fprintf(stderr, "live_resize.cpp:%d: check failed: %s\n", line, message);
    ++failures;
  }
}

#define CHECK(condition, message) check((condition), (message), __LINE__)

} // namespace

int liveResizeTests() {
  using namespace mitcad;
  failures = 0;

  // The samples while it lasts: none when asked for (no platform asks
  // since mitcad#2874), else the configured ones.
  CHECK(liveResizeSamples(4, true) == 0, "a live resize asked to draw without multisampling has none");
  CHECK(liveResizeSamples(4, false) == 4, "elsewhere a live resize keeps its four samples");
  CHECK(liveResizeSamples(0, false) == 0, "a view without samples keeps none");

  // Nothing under way: no frame counts, the rest gives nothing.
  LiveResize resize;
  CHECK(!resize.live(), "no resize before a size step");
  resize.frameDrawn(50.0);
  CHECK(!resize.rest().has_value(), "a rest without a resize logs nothing");

  // A dragged edge: four steps over 120 ms, a frame each; the slowest
  // counts.
  CHECK(resize.step(1000), "the first step begins the resize");
  resize.frameDrawn(8.0);
  CHECK(!resize.step(1040), "a later step goes on with it");
  resize.frameDrawn(31.5);
  CHECK(!resize.step(1080), "a third step goes on with it");
  resize.frameDrawn(12.0);
  CHECK(!resize.step(1120), "a fourth step goes on with it");
  resize.frameDrawn(9.0);
  CHECK(resize.live(), "under way until the size rests");
  const std::optional<LiveResize::Summary> dragged = resize.rest();
  CHECK(dragged.has_value(), "the rest ends the resize with its summary");
  CHECK(!resize.live(), "over once the size rested");
  if (dragged) {
    CHECK(dragged->steps == 4, "four size steps");
    CHECK(dragged->lastedMs == 120, "from the first step to the last: 120 ms");
    CHECK(dragged->frames == 4, "four frames while it lasted");
    CHECK(dragged->slowestMs == 31.5, "the slowest frame: 31.5 ms");
  }
  CHECK(!resize.rest().has_value(), "a second rest logs nothing");
  resize.frameDrawn(99.0); // after the rest: not this resize's

  // A maximize: one step, a new resize with its own counts.
  CHECK(resize.step(5000), "a maximize begins a new resize");
  resize.frameDrawn(20.0);
  const std::optional<LiveResize::Summary> maximized = resize.rest();
  CHECK(maximized && maximized->steps == 1 && maximized->lastedMs == 0 && maximized->frames == 1 &&
            maximized->slowestMs == 20.0,
        "a maximize: one step, one frame, no time between steps, the frames of the drag not counted");

  // A hidden view's resize ends without a summary.
  CHECK(resize.step(9000), "a resize of a view about to be hidden");
  resize.cancel();
  CHECK(!resize.live() && !resize.rest().has_value(), "cancelled: over, nothing to log");

  // The log line: drawn again at the view's size, or not.
  if (dragged) {
    const QString line = liveResizeLine(*dragged, 0, QSize(1384, 700), 4, 9.1, QSize(1384, 700));
    CHECK(line == QStringLiteral("View resize: 4 size step(s) in 120 ms, 4 frame(s) with 0 sample(s), the slowest "
                                 "31.50 ms; drawn again at 1384x700 with 4 sample(s) in 9.10 ms, the view's size"),
          "the line after a resize drawn again at the view's size");
    const QString stale = liveResizeLine(*dragged, 4, QSize(900, 600), 4, 5.0, QSize(1384, 700));
    CHECK(stale.endsWith(QStringLiteral("drawn again at 900x600 with 4 sample(s) in 5.00 ms, not the view's size "
                                        "1384x700")),
          "a frame drawn at another size than the view's says so");
  }
  return failures;
}
MITCAD_UNIT_TEST(liveResizeTests);
