// SPDX-License-Identifier: MIT
// The Floating layout's Timeline in a window of its own at the next start
// (mitcad#3663, GitHub mitcad/Mitcad#1238; browser/TimelineWindowPlace.hpp):
// kept where it was on a connected screen (the second display too, tiled to
// an edge or maximized), moved onto the design window's screen when its
// screen is gone or it is half off it, made smaller there when larger, and
// nothing when no place was kept.
#include "UnitTests.hpp"
#include "browser/TimelineWindowPlace.hpp"

#include <cstdio>

#include <QList>
#include <QRect>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "timeline_window_place.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::ScreenArea;
using mitcad::timelineWindowGeometry;

// The primary screen with a task bar at the bottom, and a second one to its
// right with a menu bar at the top.
const QRect kPrimary(0, 0, 1920, 1040);
const QRect kSecond(1920, 16, 1280, 1008);

// A window's frame around its own area: 8 px borders, a 31 px title bar.
QRect frameOf(const QRect& geometry) { return geometry.adjusted(-8, -31, 8, 8); }

void keptTests() {
  const QList<ScreenArea> both{{QStringLiteral("DP-1"), kPrimary}, {QStringLiteral("DP-2"), kSecond}};
  // On the second display, whole: kept.
  const QRect second(2100, 600, 1000, 160);
  CHECK(timelineWindowGeometry(frameOf(second), second, QStringLiteral("DP-2"), both, 0) == second);
  // On the primary one: kept.
  const QRect primary(200, 820, 1400, 150);
  CHECK(timelineWindowGeometry(frameOf(primary), primary, QStringLiteral("DP-1"), both, 1) == primary);
  // Tiled to the second display's bottom half: its own area on the screen,
  // its borders past it by no more than a side border. Kept.
  const QRect tiled(1920, 520, 1280, 504);
  CHECK(timelineWindowGeometry(tiled.adjusted(-8, -31, 8, 8), tiled, QStringLiteral("DP-2"), both, 0) == tiled);
  // Maximized on the second display: kept.
  CHECK(timelineWindowGeometry(kSecond.adjusted(-8, -8, 8, 8), kSecond, QStringLiteral("DP-2"), both, 0) == kSecond);
  // The frame not known: its own area decides.
  CHECK(timelineWindowGeometry(QRect(), second, QStringLiteral("DP-2"), both, 0) == second);
}

void movedTests() {
  const QList<ScreenArea> primaryOnly{{QStringLiteral("DP-1"), kPrimary}};
  // The second display gone: moved onto the design window's screen whole,
  // its size kept.
  const QRect second(2100, 600, 1000, 160);
  const QRect moved = timelineWindowGeometry(frameOf(second), second, QStringLiteral("DP-2"), primaryOnly, 0);
  CHECK(moved.size() == second.size());
  CHECK(kPrimary.contains(frameOf(moved)));
  // Larger than the screen left: made smaller, its frame within it.
  const QRect wide(1920, 200, 2400, 300);
  const QRect fitted = timelineWindowGeometry(frameOf(wide), wide, QStringLiteral("DP-2"), primaryOnly, 0);
  CHECK(kPrimary.contains(frameOf(fitted)));
  CHECK(fitted.width() < wide.width());
  CHECK(fitted.height() == wide.height());
  // Half off its screen (the screen's resolution made smaller): onto the
  // preferred screen, whole.
  const QList<ScreenArea> both{{QStringLiteral("DP-1"), kPrimary}, {QStringLiteral("DP-2"), kSecond}};
  const QRect half(1500, 500, 1000, 160);
  const QRect back = timelineWindowGeometry(frameOf(half), half, QStringLiteral("DP-1"), both, 1);
  CHECK(kSecond.contains(frameOf(back)));
  CHECK(back.size() == half.size());
  // A preferred screen out of range: the first.
  const QRect first = timelineWindowGeometry(frameOf(second), second, QStringLiteral("DP-2"), primaryOnly, 5);
  CHECK(kPrimary.contains(frameOf(first)));
}

void noneTests() {
  const QList<ScreenArea> both{{QStringLiteral("DP-1"), kPrimary}, {QStringLiteral("DP-2"), kSecond}};
  // Nothing kept: nothing (the window opens at its first place).
  CHECK(!timelineWindowGeometry(QRect(), QRect(), QString(), both, 0).isValid());
  // No screens known: as kept.
  const QRect kept(100, 100, 800, 150);
  CHECK(timelineWindowGeometry(frameOf(kept), kept, QStringLiteral("DP-9"), {}, 0) == kept);
}

} // namespace

int timelineWindowPlaceTests() {
  keptTests();
  movedTests();
  noneTests();
  return failures;
}
MITCAD_UNIT_TEST(timelineWindowPlaceTests);
