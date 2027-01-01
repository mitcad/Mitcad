// SPDX-License-Identifier: MIT
// Which frames of a slow, large view are lighter while its camera moves
// (mitcad#7385): MotionRelief in view/MotionRelief.hpp, which
// OcctViewer::handleViewRedraw asks. With it the line of what a navigation's
// frames cost, NavigationTiming::costLine in view/NavigationTiming.hpp, and
// the numbers and the place of the view's frame rate line (mitcad#7962).
#include "UnitTests.hpp"
#include "view/FrameGpuTimer.hpp"
#include "view/FrameQueue.hpp"
#include "view/FrameRate.hpp"
#include "view/MotionRelief.hpp"
#include "view/NavigationTiming.hpp"
#include "view/ViewNavigation.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <optional>
#include <string_view>
#include <utility>
#include <vector>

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
  // Few bodies left in sight: their edges are back at once, one pass stays
  // while that is needed, however slow (mitcad#8159). None: in full.
  view.bodies = MotionRelief::kLargeView - 1;
  view.frame(3000, true);
  for (const std::int64_t now : {3100, 3200, 3300}) {
    CHECK(view.frame(now, true) == MotionLook::OnePass, "a slow view of few bodies keeps its edges");
  }
  view.navigation.setButtons(false);
  CHECK(view.frame(3400, false) == MotionLook::Full, "and is in full after the release");
  view.navigation.setButtons(true);
  view.bodies = 0;
  view.frame(3500, true);
  CHECK(view.frame(3600, true) == MotionLook::Full, "an empty view has nothing to leave out");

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
  // A frame read back from the view's own context, or waited for (mitcad#8159).
  CHECK(MotionRelief::cost(4.0, 3.0, 16.0, 40.0) == 44.0, "the waits for the card count in full");

  // The reported view (mitcad#8168): one body, 5 megapixels at 4 samples on an
  // integrated card; without the samples it is fast enough.
  MotionRelief reported;
  const auto one = [&reported](MotionLook look, double redrawMs, double presentMs) {
    reported.drawn(look, 1, MotionRelief::cost(redrawMs, presentMs, 16.7));
    return reported.look(true, true, true);
  };
  CHECK(one(MotionLook::Full, 2.8, 28.1) == MotionLook::Full && one(MotionLook::Full, 2.8, 28.1) == MotionLook::Full,
        "one body without anti-aliasing stays in full");
  CHECK(one(MotionLook::Full, 2.2, 68.1) == MotionLook::Full && one(MotionLook::Full, 2.2, 68.1) == MotionLook::OnePass,
        "one body with 4 samples is drawn lighter after two slow frames");
  for (int i = 0; i < 3; ++i) {
    CHECK(one(MotionLook::OnePass, 2.2, 68.1) == MotionLook::OnePass, "and keeps its edges, however slow that is");
  }
}

// A card of `cardMs` a frame under a window's thread of `drawMs` (mitcad#8159):
// the longest age (ms) of the pointer's place as a frame is done, from the
// third frame on, and the time all of them took. As a driver does, three frames
// may wait for the card before a swap blocks.
struct Drawn {
  double oldest = 0.0;
  double took = 0.0;
};

Drawn draws(mitcad::FrameQueue& queue, bool waits, double drawMs, double cardMs) {
  constexpr int kFrames = 30;
  double done[kFrames] = {};
  double now = 0.0;
  Drawn result;
  for (int i = 0; i < kFrames; ++i) {
    const double input = now; // the frame shows the pointer as it is here
    now += drawMs;
    done[i] = std::max(now, i > 0 ? done[i - 1] : 0.0) + cardMs;
    if (i >= 3) {
      now = std::max(now, done[i - 3]);
    }
    if (waits && queue.waits(i == 0 || done[i - 1] <= now)) {
      const double waited = std::max(0.0, done[i] - now);
      now += waited;
      queue.waited(waited, drawMs);
    }
    if (i >= 2) {
      result.oldest = std::max(result.oldest, done[i] - input);
    }
  }
  result.took = done[kFrames - 1];
  return result;
}

void frameQueueTests() {
  mitcad::FrameQueue none;
  mitcad::FrameQueue queue;
  // A small card, 40 ms a frame: the drag's turn shows two frames later without
  // the waits, in the next frame with them, at the same frame rate but for the
  // thread's own part.
  const Drawn before = draws(none, false, 5.0, 40.0);
  const Drawn after = draws(queue, true, 5.0, 40.0);
  CHECK(before.oldest > 120.0, "a slow card's queue shows old places");
  CHECK(after.oldest <= 45.0 + 1.0e-9 && queue.behind(), "each frame shows the place at its own start");
  CHECK(after.took <= before.took * 45.0 / 40.0 + 1.0e-9, "the frame rate stays");
  // Fast enough again: no wait after the first frame that tells it.
  draws(queue, true, 10.0, 4.0);
  CHECK(!queue.behind(), "a card that keeps up is not waited for");
  const Drawn fast = draws(queue, true, 10.0, 4.0);
  CHECK(fast.took == draws(none, false, 10.0, 4.0).took, "drawing and card overlap as before");
}

// A driver with timer queries: the card's time on each redraw (ms) in their
// order, and how many of them it has done.
struct Card {
  int bits = 64;
  unsigned names = 0;
  unsigned running = 0;
  double frameMs = 0.0;
  std::vector<std::pair<unsigned, double>> ended;
  std::size_t done = 0;

  // The newest redraw with that query, counted from 1; 0: none.
  std::size_t place(unsigned query) const {
    std::size_t at = ended.size();
    while (at > 0 && ended[at - 1].first != query) {
      --at;
    }
    return at;
  }
};
Card card;

mitcad::FrameGpuTimer::Function cardFunction(const char* name) {
  using Function = mitcad::FrameGpuTimer::Function;
  // Each lambda's pointer type is named: a unary plus can be ambiguous to
  // MSVC (C2593), which converts to a pointer for every calling convention.
  using Names = void (*)(int, unsigned*);
  using Begin = void (*)(unsigned, unsigned);
  using End = void (*)(unsigned);
  using Number = void (*)(unsigned, unsigned, int*);
  using Time = void (*)(unsigned, unsigned, std::uint64_t*);
  const std::string_view wanted(name);
  if (wanted == "glGenQueries") {
    return reinterpret_cast<Function>(static_cast<Names>([](int, unsigned* query) { *query = ++card.names; }));
  }
  if (wanted == "glBeginQuery") {
    return reinterpret_cast<Function>(static_cast<Begin>([](unsigned, unsigned query) { card.running = query; }));
  }
  if (wanted == "glEndQuery") {
    return reinterpret_cast<Function>(
        static_cast<End>([](unsigned) { card.ended.emplace_back(card.running, card.frameMs); }));
  }
  if (wanted == "glGetQueryiv") {
    return reinterpret_cast<Function>(static_cast<Number>([](unsigned, unsigned, int* bits) { *bits = card.bits; }));
  }
  if (wanted == "glGetQueryObjectiv") {
    return reinterpret_cast<Function>(static_cast<Number>([](unsigned query, unsigned, int* available) {
      const std::size_t at = card.place(query);
      *available = at > 0 && at <= card.done ? 1 : 0;
    }));
  }
  if (wanted == "glGetQueryObjectui64v") {
    return reinterpret_cast<Function>(static_cast<Time>([](unsigned query, unsigned, std::uint64_t* ns) {
      const std::size_t at = card.place(query);
      *ns = at > 0 ? static_cast<std::uint64_t>(card.ended[at - 1].second * 1.0e6) : 0;
    }));
  }
  return nullptr;
}

// The card's time in the line of the costs (mitcad#8168), by the look of the
// frame it was measured on, though it is known frames later.
void gpuTimeTests() {
  using mitcad::FrameGpuTimer;
  using mitcad::MotionLook;
  using mitcad::NavigationTiming;
  const auto redraw = [](FrameGpuTimer& timer, NavigationTiming& timing, std::optional<MotionLook> look, double ms) {
    timer.read(timing);
    card.frameMs = ms;
    timer.begin();
    timer.end();
    if (look) { // else only what lies over the kept scene
      timer.drew(*look);
      timing.cost(*look, 0.4, 2.2, 2);
      timing.presented(68.1);
    }
  };

  card = Card();
  FrameGpuTimer timer = FrameGpuTimer::of(cardFunction);
  NavigationTiming timing;
  redraw(timer, timing, MotionLook::Full, 900.0); // before the navigation
  timing.start();
  timer.forget();
  redraw(timer, timing, MotionLook::Full, 60.0);
  redraw(timer, timing, std::nullopt, 500.0);
  redraw(timer, timing, MotionLook::Full, 62.0);
  redraw(timer, timing, MotionLook::OnePass, 20.0);
  card.done = 4;
  timer.read(timing);
  CHECK(timer.waiting(), "a frame the card has not finished is not waited for");
  CHECK(timing.costLine(timer.unknown()) ==
            QStringLiteral("View navigation cost: 2 full frame(s), 70.7 ms each (events 0.4, redraw 2.2, presenting "
                           "68.1; GPU 61.0), 2 body draws; 1 lighter frame(s), 70.7 ms each (events 0.4, redraw 2.2, "
                           "presenting 68.1; GPU unknown: no time ready when the navigation ended), 2 body draws, "
                           "0 without edges"),
        "the card's time on the navigation's own frames of the whole scene");
  card.done = 5;
  timer.read(timing);
  CHECK(!timer.waiting() && timing.costLine().contains(QStringLiteral("presenting 68.1; GPU 20.0), 2 body draws, 0")),
        "the lighter frames' apart");

  // No time to be had: the line says why, in place of it (W-760).
  const auto without = [&](FrameGpuTimer none, const char* why) {
    timing.start();
    redraw(none, timing, MotionLook::Full, 60.0);
    card.done = card.ended.size();
    none.read(timing);
    return card.ended.empty() &&
           timing.costLine(none.unknown()) ==
               QStringLiteral("View navigation cost: 1 full frame(s), 70.7 ms each (events 0.4, redraw 2.2, "
                              "presenting 68.1; GPU unknown: %1), 2 body draws")
                   .arg(QLatin1String(why));
  };
  card = Card();
  card.bits = 0;
  CHECK(without(FrameGpuTimer::of(cardFunction), "the driver's timer query has no clock"), "no clock behind the query");
  card = Card();
  const auto lacking = [](const char* name) {
    return std::string_view(name) == "glEndQuery" ? nullptr : cardFunction(name);
  };
  CHECK(without(FrameGpuTimer::of(lacking), "the driver has no glEndQuery"), "a driver without the query");
  CHECK(without(FrameGpuTimer(), "the context has no OpenGL 3.3"), "a context without queries");
}

// The frame rate line's numbers (mitcad#7962): FrameRateMeter in
// view/FrameRate.hpp, fed with a motion's frames as the navigation's timing
// is.
void frameRateTests() {
  using mitcad::FrameRateMeter;
  using mitcad::NavigationTiming;
  FrameRateMeter meter;
  NavigationTiming timing;
  int changes = 0;
  double shownDraw = -1.0;
  const auto start = [&] {
    meter.start();
    timing.start();
  };
  const auto frame = [&](double beganMs, double drawMs) {
    meter.follow(beganMs); // as the frame is drawn, before it is timed
    if (meter.shown() && meter.shown()->drawMs != shownDraw) {
      shownDraw = meter.shown()->drawMs;
      ++changes;
    }
    meter.frame(beganMs, drawMs);
    timing.frame(beganMs, drawMs, NavigationTiming::Orbit);
  };
  const auto near = [](double a, double b) { return std::abs(a - b) < 1.0e-6; };

  // Two seconds at 50 frames a second, then one at 25; the first frame, after
  // a rest, took long.
  start();
  frame(0.0, 90.0);
  for (int i = 1; i <= 100; ++i) {
    frame(20.0 * i, 5.0 + 0.001 * i);
  }
  CHECK(meter.shown() && near(meter.shown()->framesPerSecond, 50.0), "50 frames a second while they come so");
  CHECK(changes >= 6 && changes <= 8, "the numbers change at most four times a second");
  for (int i = 1; i <= 25; ++i) {
    frame(2000.0 + 40.0 * i, 10.0);
  }
  std::optional<mitcad::FrameRate> last = meter.lastSecond();
  CHECK(last && near(last->framesPerSecond, 25.0) && near(last->frameMs, 40.0) && near(last->drawMs, 10.0),
        "the last second alone");
  meter.end(timing);
  CHECK(timing.line(QSize(100, 100), 0).contains(QStringLiteral(", 41.7 fps, ")), "the log's frame rate");
  CHECK(meter.shown() && near(meter.shown()->framesPerSecond, timing.framesPerSecond()) &&
            near(meter.shown()->frameMs, 24.0) && near(meter.shown()->drawMs, (505.05 + 250.0) / 125.0),
        "after the motion the averages of the whole of it, with the log's frame rate");

  // A rest, then a motion: neither the rest nor its first frame counts.
  start();
  frame(13000.0, 80.0);
  CHECK(meter.shown() && near(meter.shown()->frameMs, 24.0), "the numbers stay until the next motion has its own");
  frame(13020.0, 4.0);
  frame(13040.0, 4.0);
  last = meter.lastSecond();
  CHECK(last && near(last->framesPerSecond, 50.0) && near(last->drawMs, 4.0), "no slow frame after a rest");
  meter.end(timing);
  CHECK(meter.shown() && near(meter.shown()->framesPerSecond, 50.0) && near(meter.shown()->drawMs, 4.0),
        "the second motion's averages");

  // A single frame has no rate.
  start();
  frame(20000.0, 3.0);
  meter.end(timing);
  CHECK(timing.framesPerSecond() == 0.0 && meter.shown() && near(meter.shown()->framesPerSecond, 50.0),
        "a single frame leaves the numbers");

  // A button held still for five seconds is no slow frame; a view that takes
  // more than a second to draw one shows it.
  start();
  frame(30000.0, 4.0);
  frame(30020.0, 4.0);
  frame(35000.0, 4.0);
  CHECK(!meter.lastSecond(), "a wait begins the last second anew");
  frame(35020.0, 4.0);
  last = meter.lastSecond();
  CHECK(last && near(last->framesPerSecond, 50.0), "no slow frame after a wait");
  start();
  frame(40000.0, 1400.0);
  frame(41500.0, 1400.0);
  last = meter.lastSecond();
  CHECK(last && near(last->frameMs, 1500.0) && near(last->drawMs, 1400.0), "a slow view's frame time");
}

// Where the line stands (frameRatePlace).
void frameRatePlaceTests() {
  using mitcad::frameRatePlace;
  const QSizeF size(200.0, 20.0);
  const QRectF free(300.0, 50.0, 800.0, 600.0);
  CHECK(frameRatePlace(size, free, {}, 12.0, 6.0) == QPointF(312.0, 62.0), "the free area's upper left corner");
  const std::optional<QPointF> beside = frameRatePlace(size, free, {QRectF(290.0, 40.0, 190.0, 190.0)}, 12.0, 6.0);
  CHECK(beside && beside->x() >= 486.0 && beside->y() == 62.0, "right of what covers it");
  const std::optional<QPointF> below = frameRatePlace(size, free, {QRectF(300.0, 50.0, 700.0, 100.0)}, 12.0, 6.0);
  CHECK(below && below->x() == 312.0 && below->y() >= 156.0, "below a row without room");
  CHECK(!frameRatePlace(size, QRectF(0.0, 0.0, 150.0, 600.0), {}, 12.0, 6.0), "no room");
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
  gpuTimeTests();
  motionReliefTests();
  frameQueueTests();
  frameRateTests();
  frameRatePlaceTests();
  return failures;
}
MITCAD_UNIT_TEST(navigationTimingTests);
