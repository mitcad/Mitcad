// SPDX-License-Identifier: MIT
// The orientation cube's place (mitcad#3347, GitHub mitcad/Mitcad#1117;
// view/CubePlace.hpp), the pure rules the 3D view places its corner by:
// - the saved text: written and read back, the default for a missing or
//   unreadable one;
// - the square at a place from each anchor corner of the free area;
// - resolveCubePlace: at its place when it fits, clamped into a small free
//   area and back at its place when the area grows, moved off a card by the
//   shortest way that stays in the free area (the Browser column, the
//   Command card on the right) and back when the card goes, the default
//   place's square when no place fits;
// - snapCubeSquare: flush with an edge within the reach, with two edges in
//   their corner, kept inside the free area, no snap farther away;
// - cubePlaceOf: the anchor corner nearest the dropped square's middle and
//   the offset from it, the upper right corner flush giving the default;
// - largestPartBeside: the largest part of the free area a moved cube
//   leaves (the fits keep clear of it);
// - steppedCubePlace: the focused handle's arrow keys, a step kept in the
//   free area (mitcad#3453);
// - a screen of another scale: the same anchor and offset (mitcad#3453);
// - the setting: saved once per change, the views told once.
#include "UnitTests.hpp"

#include <cstdio>
#include <cstdlib>
#include <vector>

#include <QCoreApplication>
#include <QObject>
#include <QPoint>
#include <QRect>
#include <QSettings>
#include <QSize>
#include <QTemporaryDir>
#include <QVariant>
#include <QtGlobal>

#include "view/CubePlace.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* message, int line) {
  if (!condition) {
    std::fprintf(stderr, "cube_place.cpp:%d: check failed: %s\n", line, message);
    ++failures;
  }
}

#define CHECK(condition, message) check((condition), (message), __LINE__)

using namespace mitcad;

CubePlace place(CubeAnchor anchor, int dx, int dy) {
  CubePlace out;
  out.anchor = anchor;
  out.dx = dx;
  out.dy = dy;
  return out;
}

} // namespace

int cubePlaceTests() {
  failures = 0;

  // The saved text.
  CHECK(CubePlace{}.isDefault(), "the default place is the upper right with offset 0, 0");
  CHECK(cubePlaceText(CubePlace{}) == QStringLiteral("top-right 0 0"), "the default's text");
  CHECK(cubePlaceFromText(QStringLiteral("bottom-left 12 30")) == place(CubeAnchor::BottomLeft, 12, 30),
        "a saved place read back");
  CHECK(cubePlaceFromText(cubePlaceText(place(CubeAnchor::TopLeft, 4, 250))) == place(CubeAnchor::TopLeft, 4, 250),
        "a written place reads back the same");
  for (const char* unreadable : {"", "middle 0 0", "top-left -3 4", "top-left 3", "top-left 3 4 5", "top-left a 4"}) {
    CHECK(cubePlaceFromText(QString::fromLatin1(unreadable)).isDefault(), "an unreadable text is the default");
  }

  // The square at a place: the view's free area below the rows from y 60,
  // 1000 wide and 600 high, the corner 190 square (100 %).
  const QRect room(0, 60, 1000, 600);
  const int size = 190;
  CHECK(cubeSquareAt(CubePlace{}, room,size) == QRect(810, 60, size, size), "the default: flush upper right");
  CHECK(cubeSquareAt(place(CubeAnchor::TopLeft, 20, 30), room,size) == QRect(20, 90, size, size), "from the upper left");
  CHECK(cubeSquareAt(place(CubeAnchor::BottomLeft, 0, 0), room,size) == QRect(0, 470, size, size),
        "flush lower left");
  CHECK(cubeSquareAt(place(CubeAnchor::BottomRight, 10, 5), room,size) == QRect(800, 465, size, size),
        "from the lower right");

  // Resolved without cards: at its place.
  const QRect fallback(810, 60, size, size);
  CubePlacement shown = resolveCubePlace(place(CubeAnchor::BottomLeft, 0, 0), room,{}, size, fallback);
  CHECK(shown.square == QRect(0, 470, size, size) && !shown.clamped && shown.movedOff.isEmpty() && !shown.noRoom,
        "a place that fits shows there");

  // A small window clamps it; the window grown again gives it back.
  const CubePlace low = place(CubeAnchor::TopLeft, 0, 350);
  const QRect small(0, 60, 1000, 300);
  shown = resolveCubePlace(low, small, {}, size, fallback);
  CHECK(shown.square == QRect(0, 170, size, size) && shown.clamped, "a place below a small window is clamped into it");
  shown = resolveCubePlace(low, room,{}, size, fallback);
  CHECK(shown.square == QRect(0, 410, size, size) && !shown.clamped, "the grown window gives the place back");
  shown = resolveCubePlace(place(CubeAnchor::TopRight, 5000, 0), room,{}, size, fallback);
  CHECK(shown.square == QRect(0, 60, size, size) && shown.clamped, "an offset wider than the view is clamped");

  // The Browser column on the left: a cube placed at the upper left moves
  // right of it (it cannot go below: the column reaches the bottom).
  const CubeCard browser{QStringLiteral("browserCard"), QRect(12, 60, 260, 590)};
  shown = resolveCubePlace(place(CubeAnchor::TopLeft, 0, 0), room,{browser}, size, fallback);
  CHECK(shown.square == QRect(272, 60, size, size), "moved right of the Browser column");
  CHECK(shown.movedOff == QStringLiteral("browserCard") && !shown.clamped, "the move names the card");

  // The Command card opening over a cube placed on the right: the shortest
  // way off is down below the card; when the card goes, the cube is back.
  const CubePlace right = place(CubeAnchor::TopRight, 0, 100); // 810,160
  const CubeCard command{QStringLiteral("commandDock"), QRect(688, 60, 300, 400)};
  shown = resolveCubePlace(right, room,{command}, size, fallback);
  CHECK(shown.square == QRect(810, 460, size, size), "moved down off the Command card, the shorter way");
  CHECK(shown.movedOff == QStringLiteral("commandDock"), "the Command card named");
  shown = resolveCubePlace(right, room,{}, size, fallback);
  CHECK(shown.square == QRect(810, 160, size, size) && shown.movedOff.isEmpty(), "back at its place without the card");
  // A taller card: down is out of the free area, so to its left.
  const CubeCard tall{QStringLiteral("commandDock"), QRect(688, 60, 300, 560)};
  shown = resolveCubePlace(right, room,{tall}, size, fallback);
  CHECK(shown.square == QRect(498, 160, size, size), "left of a card that leaves no room below it");
  // A card outside the free area does not count.
  const CubeCard away{QStringLiteral("timeline"), QRect(0, 700, 1000, 80)};
  shown = resolveCubePlace(place(CubeAnchor::BottomLeft, 0, 0), room,{away}, size, fallback);
  CHECK(shown.square == QRect(0, 470, size, size) && shown.movedOff.isEmpty(), "a card outside the free area");

  // No room: the free area smaller than the corner, or every place under a
  // card: the default place's square for that pass.
  shown = resolveCubePlace(low, QRect(0, 60, 1000, 120), {}, size, fallback);
  CHECK(shown.square == fallback && shown.noRoom, "a free area lower than the corner");
  const CubeCard everywhere{QStringLiteral("browserCard"), QRect(0, 60, 1000, 600)};
  shown = resolveCubePlace(low, room,{everywhere}, size, fallback);
  CHECK(shown.square == fallback && shown.noRoom && shown.movedOff.isEmpty(), "no place off the card");

  // The drag's snap, 16 px at 100 %.
  CubeSnap snap = snapCubeSquare(QRect(10, 455, size, size), room,16);
  CHECK(snap.square == QRect(0, 470, size, size), "near the lower left corner: flush in it");
  CHECK(snap.edges == (Qt::LeftEdge | Qt::BottomEdge), "the corner's two edges");
  snap = snapCubeSquare(QRect(5, 300, size, size), room,16);
  CHECK(snap.square == QRect(0, 300, size, size) && snap.edges == Qt::Edges(Qt::LeftEdge),
        "near the left edge's middle: flush with the edge only");
  snap = snapCubeSquare(QRect(400, 300, size, size), room,16);
  CHECK(snap.square == QRect(400, 300, size, size) && snap.edges == Qt::Edges(), "far from the edges: no snap");
  snap = snapCubeSquare(QRect(-80, 900, size, size), room,16);
  CHECK(snap.square == QRect(0, 470, size, size), "dragged out of the view: kept inside, flush");
  snap = snapCubeSquare(QRect(823, 50, size, size), room,16);
  CHECK(snap.square == QRect(810, 60, size, size) && snap.edges == (Qt::RightEdge | Qt::TopEdge),
        "the upper right corner");

  // The drop: the nearest anchor corner and the offset from it.
  CHECK(cubePlaceOf(QRect(0, 470, size, size), room) == place(CubeAnchor::BottomLeft, 0, 0), "flush lower left");
  CHECK(cubePlaceOf(QRect(810, 60, size, size), room).isDefault(), "flush upper right is the default place");
  CHECK(cubePlaceOf(QRect(0, 250, size, size), room) == place(CubeAnchor::TopLeft, 0, 190),
        "at the left edge, its middle above the view's middle");
  CHECK(cubePlaceOf(QRect(0, 300, size, size), room) == place(CubeAnchor::BottomLeft, 0, 170),
        "at the left edge, its middle below the view's middle");
  CHECK(cubePlaceOf(QRect(700, 400, size, size), room) == place(CubeAnchor::BottomRight, 110, 70),
        "the lower right quarter");
  CHECK(resolveCubePlace(cubePlaceOf(QRect(333, 222, size, size), room), room,{}, size, fallback).square ==
            QRect(333, 222, size, size),
        "a dropped square resolves where it was dropped");

  // The fits beside a moved cube.
  const QRectF area(0.0, 0.0, 1000.0, 600.0);
  CHECK(largestPartBeside(area, QRectF(405.0, 0.0, 190.0, 190.0)) == QRectF(0.0, 191.0, 1000.0, 409.0),
        "below a cube at the top centre");
  CHECK(largestPartBeside(area, QRectF(810.0, 410.0, 190.0, 190.0)) == QRectF(0.0, 0.0, 810.0, 600.0),
        "left of a cube at the lower right");
  CHECK(largestPartBeside(area, QRectF(0.0, 700.0, 190.0, 190.0)) == area, "a cube outside the area leaves it whole");

  // The keyboard's steps on the focused handle (mitcad#3453), 16 px at
  // 100 %: from the default place's square, along an edge, at an edge (no
  // farther), and across the free area's middle (the nearer anchor).
  CHECK(steppedCubePlace(QRect(810, 60, size, size), room, QPoint(-16, 0)) == place(CubeAnchor::TopRight, 16, 0),
        "a step left from the default place");
  CHECK(steppedCubePlace(QRect(794, 60, size, size), room, QPoint(16, 0)).isDefault(),
        "a step right back to the default place");
  CHECK(steppedCubePlace(QRect(810, 60, size, size), room, QPoint(16, 0)).isDefault(),
        "a step right at the right edge stays there");
  CHECK(steppedCubePlace(QRect(810, 60, size, size), room, QPoint(0, -16)).isDefault(),
        "a step up at the top edge stays there");
  CHECK(steppedCubePlace(QRect(0, 470, size, size), room, QPoint(16, 0)) == place(CubeAnchor::BottomLeft, 16, 0),
        "a step right from the lower left");
  CHECK(steppedCubePlace(QRect(0, 470, size, size), room, QPoint(0, -16)) == place(CubeAnchor::BottomLeft, 0, 16),
        "a step up from the lower left");
  CHECK(steppedCubePlace(QRect(5, 470, size, size), room, QPoint(-16, 0)) == place(CubeAnchor::BottomLeft, 0, 0),
        "a step past the left edge ends flush with it");
  CHECK(steppedCubePlace(QRect(396, 60, size, size), room, QPoint(16, 0)) == place(CubeAnchor::TopRight, 398, 0),
        "a step across the middle takes the nearer corner");
  CHECK(steppedCubePlace(QRect(400, 60, size, size), QRect(0, 60, 1000, 120), QPoint(0, 16)) ==
            cubePlaceOf(QRect(400, 60, size, size), QRect(0, 60, 1000, 120)),
        "no step in a free area lower than the corner");

  // A move to a screen of another scale (mitcad#3453): the place is in
  // device independent pixels, so the corner keeps its anchor and its offset
  // whether the window keeps its device independent size (rounded by a
  // pixel) or its size in device pixels (the free area smaller at 150 %),
  // and the square shown gives back the same place (nothing saves another).
  struct ScaledRoom {
    double scale;
    QRect room;
  };
  const ScaledRoom scaledRooms[] = {
      {1.0, QRect(0, 60, 1000, 600)},
      {1.25, QRect(0, 60, 999, 601)},
      {1.5, QRect(0, 40, 667, 400)},
      {2.0, QRect(0, 30, 500, 300)},
  };
  for (const CubeAnchor anchor : {CubeAnchor::TopLeft, CubeAnchor::TopRight, CubeAnchor::BottomLeft,
                                  CubeAnchor::BottomRight}) {
    const CubePlace kept = place(anchor, 24, 40);
    for (const ScaledRoom& scaled : scaledRooms) {
      const QRect at = scaled.room;
      const QRect fallbackAt(at.left() + at.width() - size, at.top(), size, size);
      const CubePlacement onScreen = resolveCubePlace(kept, at, {}, size, fallbackAt);
      const bool left = anchor == CubeAnchor::TopLeft || anchor == CubeAnchor::BottomLeft;
      const bool top = anchor == CubeAnchor::TopLeft || anchor == CubeAnchor::TopRight;
      const int dx = left ? onScreen.square.left() - at.left()
                          : at.left() + at.width() - onScreen.square.left() - onScreen.square.width();
      const int dy = top ? onScreen.square.top() - at.top()
                         : at.top() + at.height() - onScreen.square.top() - onScreen.square.height();
      CHECK(!onScreen.clamped && !onScreen.noRoom && onScreen.square.size() == QSize(size, size),
            "the place fits at each scale");
      CHECK(dx == 24 && dy == 40, "the same offset from the same corner at each scale");
      CHECK(cubePlaceOf(onScreen.square, at) == kept, "the square shown gives back the place at each scale");
      // The corner in device pixels: the same place times the scale.
      const QRect device(qRound(onScreen.square.left() * scaled.scale), qRound(onScreen.square.top() * scaled.scale),
                         qRound(size * scaled.scale), qRound(size * scaled.scale));
      const QRect deviceRoom(qRound(at.left() * scaled.scale), qRound(at.top() * scaled.scale),
                             qRound(at.width() * scaled.scale), qRound(at.height() * scaled.scale));
      const CubePlace inDevice = cubePlaceOf(device, deviceRoom);
      CHECK(inDevice.anchor == anchor, "the same anchor in device pixels");
      const bool scaledOffset = std::abs(inDevice.dx - qRound(24 * scaled.scale)) <= 1 &&
                                std::abs(inDevice.dy - qRound(40 * scaled.scale)) <= 1;
      CHECK(scaledOffset, "the offset in device pixels is the place's times the scale");
    }
  }

  // The setting: saved once per change, every view told once. A settings
  // scope of the test's own, an ini file in a temporary folder, as the other
  // settings tests have: app.unit names no organization, and QSettings'
  // Windows registry then keeps nothing (0.82.0-rc2 on Windows).
  QTemporaryDir directory;
  CHECK(directory.isValid(), "a temporary folder for the settings");
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadCubePlaceTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadCubePlaceTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  CHECK(savedCubePlace().isDefault(), "nothing saved: the default place");
  int told = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&CubePlaceNotifier::instance(), &CubePlaceNotifier::cubePlaceChanged, [&told] { ++told; });
  CHECK(saveCubePlace(place(CubeAnchor::BottomLeft, 0, 0)), "a new place is saved");
  CHECK(QSettings().value(cubePlaceKey()).toString() == QStringLiteral("bottom-left 0 0"), "saved as its text");
  CHECK(savedCubePlace() == place(CubeAnchor::BottomLeft, 0, 0), "read back");
  CHECK(!saveCubePlace(place(CubeAnchor::BottomLeft, 0, 0)), "the same place again saves nothing");
  CHECK(saveCubePlace(CubePlace{}), "the default saved again (Reset Cube Position)");
  CHECK(told == 2, "the views told once per change");
  QSettings().setValue(cubePlaceKey(), QStringLiteral("somewhere"));
  CHECK(savedCubePlace().isDefault(), "an unreadable saved value is the default");
  QObject::disconnect(counting);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(cubePlaceTests);
