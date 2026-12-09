// SPDX-License-Identifier: MIT
// Recent Commands' place (R, mitcad#3849, framework/CommandSearchPlace.hpp):
// centred over the view until moved; a place moved within its screen or
// onto a second screen with another size and work area kept as it is; a
// place half off a screen moved onto the screen that holds its middle; a
// place on a screen that was disconnected moved onto the design window's
// screen; a place larger than the screen left made smaller to fit. The
// handle's move per window system (mitcad#3921): the compositor's own move
// on Wayland.
#include "UnitTests.hpp"
#include "framework/CommandSearchPlace.hpp"

#include <cstdio>

#include <QList>
#include <QPoint>
#include <QRect>
#include <QSize>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "command_search_place.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The primary screen with a task bar at the bottom, and a larger second one
// to its right with a menu bar at the top (another scale's work area).
const QRect primary(0, 0, 1920, 1040);
const QRect second(1920, 16, 2560, 1400);
const QSize size(520, 300);

void defaultPlaceTests() {
  using mitcad::defaultCommandSearchFrame;
  // Centred across the view's middle, a third of it above, as S opens.
  CHECK(defaultCommandSearchFrame(QPoint(960, 500), size) == QRect(700, 400, 520, 300));
  CHECK(defaultCommandSearchFrame(QPoint(3200, 700), size) == QRect(2940, 600, 520, 300));
}

void screenTests() {
  using mitcad::screenIndexNear;
  const QList<QRect> both{primary, second};
  CHECK(screenIndexNear(both, QPoint(100, 100)) == 0);
  CHECK(screenIndexNear(both, QPoint(2500, 800)) == 1);
  // Off every screen: the nearest one.
  CHECK(screenIndexNear(both, QPoint(6000, 500)) == 1);
  CHECK(screenIndexNear(both, QPoint(-300, 500)) == 0);
  CHECK(screenIndexNear(QList<QRect>(), QPoint(100, 100)) == -1);
}

void fitTests() {
  using mitcad::fitCommandSearchFrame;
  const QList<QRect> one{primary};
  const QList<QRect> both{primary, second};
  const QPoint ownerOnPrimary(960, 520);
  const QPoint ownerOnSecond(3200, 700);
  // Moved within its screen: kept where it was dropped.
  const QRect corner(40, 60, 520, 300);
  CHECK(fitCommandSearchFrame(corner, one, ownerOnPrimary) == corner);
  // Moved onto the second screen: kept there, the design window on the
  // first.
  const QRect onSecond(3600, 1000, 520, 300);
  CHECK(fitCommandSearchFrame(onSecond, both, ownerOnPrimary) == onSecond);
  // Dropped across the screens' edge, its middle on the second: wholly on
  // the second, at its size.
  const QRect across = fitCommandSearchFrame(QRect(1700, 200, 520, 300), both, ownerOnPrimary);
  CHECK(second.contains(across));
  CHECK(across.size() == size);
  // Its middle on the first: wholly on the first.
  const QRect back = fitCommandSearchFrame(QRect(1500, 200, 520, 300), both, ownerOnSecond);
  CHECK(primary.contains(back));
  CHECK(back.size() == size);
  // The second screen disconnected: onto the design window's screen.
  const QRect disconnected = fitCommandSearchFrame(onSecond, one, ownerOnPrimary);
  CHECK(primary.contains(disconnected));
  CHECK(disconnected.size() == size);
  // On no screen at all (an unreadable place), the design window on the
  // second: onto the second.
  const QRect lost = fitCommandSearchFrame(QRect(-5000, -5000, 520, 300), both, ownerOnSecond);
  CHECK(second.contains(lost));
  // Half under the task bar after a single screen came back: lifted above
  // it.
  CHECK(fitCommandSearchFrame(QRect(700, 900, 520, 300), one, ownerOnPrimary) == QRect(700, 740, 520, 300));
  // Larger than a smaller screen's work area: made smaller to fit.
  const QRect small(0, 0, 400, 240);
  const QRect shrunk = fitCommandSearchFrame(QRect(10, 10, 520, 300), QList<QRect>{small}, QPoint(200, 120));
  CHECK(small.contains(shrunk));
  // Without screens: as it is.
  CHECK(fitCommandSearchFrame(corner, QList<QRect>(), ownerOnPrimary) == corner);
}

// How the handle moves the window per window system (mitcad#3921): the
// compositor's own move for a window of its own on Wayland, the window
// following the pointer elsewhere and for a popup.
void moveRouteTests() {
  using mitcad::commandSearchDrag;
  using mitcad::CommandSearchDrag;
  using mitcad::commandSearchPlacesItself;
  const QString wayland = QStringLiteral("wayland");
  CHECK(commandSearchDrag(wayland, true) == CommandSearchDrag::SystemMove);
  CHECK(commandSearchDrag(QStringLiteral("wayland-egl"), true) == CommandSearchDrag::SystemMove);
  // A popup is placed relative to its design window there: it follows.
  CHECK(commandSearchDrag(wayland, false) == CommandSearchDrag::FollowPointer);
  for (const char* name : {"xcb", "windows", "cocoa", "offscreen", "minimal"}) {
    const QString platform = QString::fromLatin1(name);
    CHECK(commandSearchDrag(platform, true) == CommandSearchDrag::FollowPointer);
    CHECK(commandSearchDrag(platform, false) == CommandSearchDrag::FollowPointer);
    CHECK(commandSearchPlacesItself(platform, true));
    CHECK(commandSearchPlacesItself(platform, false));
  }
  // The keys and the double-click move nothing where the compositor places
  // the window; a popup still moves by them.
  CHECK(!commandSearchPlacesItself(wayland, true));
  CHECK(!commandSearchPlacesItself(QStringLiteral("wayland-egl"), true));
  CHECK(commandSearchPlacesItself(wayland, false));
}

} // namespace

int commandSearchPlaceTests() {
  defaultPlaceTests();
  screenTests();
  fitTests();
  moveRouteTests();
  return failures;
}
MITCAD_UNIT_TEST(commandSearchPlaceTests);
