// SPDX-License-Identifier: MIT
// The Docked layout's floating panels at the next start (mitcad#2070,
// GitHub mitcad/Mitcad#451, framework/WindowPlace.hpp floatingFrameStays):
// a panel whose kept frame lies wholly within its connected screen's
// available area keeps its place; one on a screen no longer connected, half
// off a screen or across two screens goes back into its dock; one monitor
// gone out of three docks only the panels that were on it.
#include "UnitTests.hpp"
#include "framework/WindowPlace.hpp"

#include <cstdio>

#include <QList>
#include <QRect>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "floating_panel_screens.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::floatingFrameStays;
using mitcad::floatingPlaceStays;
using mitcad::ScreenArea;

// Three monitors side by side: the primary with a task bar at the bottom,
// a second to its right with a menu bar at the top, a third right of that.
const ScreenArea kPrimary{QStringLiteral("DISPLAY1"), QRect(0, 0, 1920, 1040)};
const ScreenArea kSecond{QStringLiteral("DISPLAY2"), QRect(1920, 16, 1280, 1008)};
const ScreenArea kThird{QStringLiteral("DISPLAY3"), QRect(3200, 0, 1920, 1080)};

void keptTests() {
  const QList<ScreenArea> all{kPrimary, kSecond, kThird};
  // Wholly within its screen: kept, on any of them.
  CHECK(floatingFrameStays(QRect(100, 600, 400, 200), QStringLiteral("DISPLAY1"), all));
  CHECK(floatingFrameStays(QRect(2000, 100, 400, 300), QStringLiteral("DISPLAY2"), all));
  CHECK(floatingFrameStays(QRect(4000, 500, 600, 400), QStringLiteral("DISPLAY3"), all));
  // Exactly the available area: kept.
  CHECK(floatingFrameStays(kSecond.available, QStringLiteral("DISPLAY2"), all));
  // No screen name kept: wholly within any connected screen is enough.
  CHECK(floatingFrameStays(QRect(2000, 100, 400, 300), QString(), all));
}

void dockedTests() {
  const QList<ScreenArea> all{kPrimary, kSecond, kThird};
  const QList<ScreenArea> primaryOnly{kPrimary};
  // Its screen no longer connected: docked, also where the kept frame
  // would lie within another screen (it is never moved onto one).
  CHECK(!floatingFrameStays(QRect(2000, 100, 400, 300), QStringLiteral("DISPLAY2"), primaryOnly));
  CHECK(!floatingFrameStays(QRect(100, 100, 400, 300), QStringLiteral("gone-monitor"), all));
  // Half off its screen: past the left edge, below the task bar, above the
  // menu bar.
  CHECK(!floatingFrameStays(QRect(-200, 100, 400, 300), QStringLiteral("DISPLAY1"), all));
  CHECK(!floatingFrameStays(QRect(100, 900, 400, 300), QStringLiteral("DISPLAY1"), all));
  CHECK(!floatingFrameStays(QRect(2000, 0, 400, 300), QStringLiteral("DISPLAY2"), all));
  // Across two screens: docked, whichever of them it was kept on.
  CHECK(!floatingFrameStays(QRect(1800, 100, 400, 300), QStringLiteral("DISPLAY1"), all));
  CHECK(!floatingFrameStays(QRect(1800, 100, 400, 300), QStringLiteral("DISPLAY2"), all));
  CHECK(!floatingFrameStays(QRect(1800, 100, 400, 300), QString(), all));
  // Its screen there but the frame on another: docked.
  CHECK(!floatingFrameStays(QRect(100, 100, 400, 300), QStringLiteral("DISPLAY2"), all));
  // No screens, or no frame: docked.
  CHECK(!floatingFrameStays(QRect(100, 100, 400, 300), QStringLiteral("DISPLAY1"), {}));
  CHECK(!floatingFrameStays(QRect(), QStringLiteral("DISPLAY1"), all));
}

void oneOfThreeGoneTests() {
  // Three panels, one on each monitor; the second monitor is removed: only
  // the panel that was on it goes back into its dock.
  struct Panel {
    QRect frame;
    QString screen;
  };
  const Panel panels[] = {{QRect(100, 600, 400, 200), QStringLiteral("DISPLAY1")},
                          {QRect(2000, 100, 400, 300), QStringLiteral("DISPLAY2")},
                          {QRect(4000, 500, 600, 400), QStringLiteral("DISPLAY3")}};
  const QList<ScreenArea> remaining{kPrimary, kThird};
  CHECK(floatingFrameStays(panels[0].frame, panels[0].screen, remaining));
  CHECK(!floatingFrameStays(panels[1].frame, panels[1].screen, remaining));
  CHECK(floatingFrameStays(panels[2].frame, panels[2].screen, remaining));
  // The third monitor now at another place (the second gone, it moved
  // left): its panel's kept frame is off it, docked.
  const QList<ScreenArea> moved{kPrimary, {QStringLiteral("DISPLAY3"), QRect(1920, 0, 1920, 1080)}};
  CHECK(floatingFrameStays(panels[0].frame, panels[0].screen, moved));
  CHECK(!floatingFrameStays(panels[2].frame, panels[2].screen, moved));
}

// A panel with the system's title bar and borders (mitcad#3259,
// floatingPlaceStays): tiled to the second screen's right half or
// maximized on it, with borders that the system counts 7 or 8 px past the
// screen's edge, it keeps its place; its own area off the screen, its
// screen gone or its title bar above the screen's top does not.
void systemFramedTests() {
  const QList<ScreenArea> all{kPrimary, kSecond, kThird};
  // The right half of the second screen: its own area below a 31 px title
  // bar, the side and bottom borders 7 px past the screen's edges.
  const QRect tiledArea(2560, 47, 640, 977);
  const QRect tiledFrame(2553, 16, 654, 1015);
  CHECK(!floatingFrameStays(tiledFrame, QStringLiteral("DISPLAY2"), all));
  CHECK(floatingPlaceStays(tiledFrame, tiledArea, QStringLiteral("DISPLAY2"), all));
  CHECK(floatingPlaceStays(tiledFrame, tiledArea, QString(), all));
  // Maximized there: the frame 8 px past every edge, the title bar's top
  // border too.
  const QRect maximizedArea(1920, 39, 1280, 985);
  const QRect maximizedFrame(1912, 8, 1296, 1024);
  CHECK(floatingPlaceStays(maximizedFrame, maximizedArea, QStringLiteral("DISPLAY2"), all));
  // Its screen gone, or kept on another screen: docked.
  CHECK(!floatingPlaceStays(tiledFrame, tiledArea, QStringLiteral("DISPLAY2"), {kPrimary, kThird}));
  CHECK(!floatingPlaceStays(tiledFrame, tiledArea, QStringLiteral("DISPLAY1"), all));
  // Its own area half off the screen: docked.
  CHECK(!floatingPlaceStays(QRect(2993, 69, 414, 338), QRect(3000, 100, 400, 300), QStringLiteral("DISPLAY2"), all));
  // Its title bar above the screen's top, farther than the borders are
  // wide: docked.
  CHECK(!floatingPlaceStays(QRect(1913, -15, 654, 538), QRect(1920, 16, 640, 500), QStringLiteral("DISPLAY2"), all));
  // Wholly on the screen: kept as floatingFrameStays keeps it.
  CHECK(floatingPlaceStays(QRect(2000, 100, 414, 338), QRect(2007, 131, 400, 300), QStringLiteral("DISPLAY2"), all));
  // A panel without the system's borders (its frame its own area): as
  // floatingFrameStays.
  CHECK(!floatingPlaceStays(QRect(-200, 100, 400, 300), QRect(-200, 100, 400, 300), QStringLiteral("DISPLAY1"), all));
  CHECK(floatingPlaceStays(QRect(100, 600, 400, 200), QRect(100, 600, 400, 200), QStringLiteral("DISPLAY1"), all));
  // No frame or no area: docked.
  CHECK(!floatingPlaceStays(QRect(), tiledArea, QStringLiteral("DISPLAY2"), all));
  CHECK(!floatingPlaceStays(tiledFrame, QRect(), QStringLiteral("DISPLAY2"), all));
}

} // namespace

int floatingPanelScreensTests() {
  keptTests();
  dockedTests();
  oneOfThreeGoneTests();
  systemFramedTests();
  return failures;
}
MITCAD_UNIT_TEST(floatingPanelScreensTests);
