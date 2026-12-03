// SPDX-License-Identifier: MIT
// The guide step's callout moved by hand (mitcad#3133, GitHub
// mitcad/Mitcad#1086, tutorials/GuideCalloutPlace.hpp): a press and a small
// move stay a click; a drag past the drag distance moves the callout by the
// pointer's move; the chosen place is kept inside a smaller window (a
// resize, a note that makes the callout taller) and given back in a larger
// one; a double-click (reset) places it beside the target again.
#include "UnitTests.hpp"
#include "tutorials/GuideCalloutPlace.hpp"

#include <cstdio>

#include <QPoint>
#include <QSize>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "guide_callout_place.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

constexpr int kThreshold = 10;
const QSize kCallout(280, 120);
const QSize kWindow(1600, 900);

void keptIn() {
  // Inside: as it is; past an edge: moved back to it; larger than the
  // window: at its top-left.
  CHECK(guideKeptIn(QPoint(100, 50), kCallout, kWindow) == QPoint(100, 50));
  CHECK(guideKeptIn(QPoint(1500, 850), kCallout, kWindow) == QPoint(1320, 780));
  CHECK(guideKeptIn(QPoint(-40, -5), kCallout, kWindow) == QPoint(0, 0));
  CHECK(guideKeptIn(QPoint(30, 30), kCallout, QSize(200, 100)) == QPoint(0, 0));
}

void clickIsNoDrag() {
  GuideCalloutPlace place;
  CHECK(!place.moved());
  CHECK(!place.pressed());
  // A move without a press does nothing.
  CHECK(!place.move(QPoint(500, 500), kThreshold));
  CHECK(!place.moved());
  // A press and a move shorter than the drag distance: a click.
  place.press(QPoint(1000, 300), QPoint(900, 250));
  CHECK(place.pressed());
  CHECK(!place.move(QPoint(1004, 303), kThreshold));
  CHECK(!place.dragging());
  CHECK(!place.release());
  CHECK(!place.moved());
  CHECK(!place.pressed());
}

void dragMoves() {
  GuideCalloutPlace place;
  place.press(QPoint(1000, 300), QPoint(900, 250));
  // Past the drag distance: the callout follows the pointer by its move.
  CHECK(place.move(QPoint(1000, 500), kThreshold));
  CHECK(place.dragging());
  CHECK(place.moved());
  CHECK(place.place(kCallout, kWindow) == QPoint(900, 450));
  // Once dragging, a small move back still follows.
  CHECK(place.move(QPoint(998, 498), kThreshold));
  CHECK(place.place(kCallout, kWindow) == QPoint(898, 448));
  CHECK(place.release());
  CHECK(!place.dragging());
  CHECK(!place.pressed());
  // The place lasts after the drag (the step's place).
  CHECK(place.moved());
  CHECK(place.place(kCallout, kWindow) == QPoint(898, 448));
  // A click on the moved callout leaves it where it is.
  place.press(QPoint(1000, 500), QPoint(898, 448));
  CHECK(!place.release());
  CHECK(place.moved());
  CHECK(place.place(kCallout, kWindow) == QPoint(898, 448));
}

void keptInsideTheWindow() {
  GuideCalloutPlace place;
  place.press(QPoint(100, 100), QPoint(50, 50));
  // Dragged past the window's bottom-right corner: shown whole in it.
  CHECK(place.move(QPoint(2100, 1400), kThreshold));
  CHECK(place.place(kCallout, kWindow) == QPoint(1320, 780));
  CHECK(place.release());
  // A smaller window, a taller callout (a note): still whole in the window.
  place.press(QPoint(300, 300), QPoint(1320, 780));
  CHECK(place.move(QPoint(100, 100), kThreshold));
  CHECK(place.release());
  CHECK(place.place(kCallout, kWindow) == QPoint(1120, 580));
  CHECK(place.place(kCallout, QSize(1000, 600)) == QPoint(720, 480));
  CHECK(place.place(QSize(280, 170), QSize(1000, 600)) == QPoint(720, 430));
  // The window as large again: the place the user chose.
  CHECK(place.place(kCallout, kWindow) == QPoint(1120, 580));
}

void resetPlacesBesideTheTarget() {
  GuideCalloutPlace place;
  place.press(QPoint(100, 100), QPoint(50, 50));
  CHECK(place.move(QPoint(100, 400), kThreshold));
  CHECK(place.release());
  CHECK(place.moved());
  // A double-click, or the next step.
  place.reset();
  CHECK(!place.moved());
  CHECK(!place.pressed());
  CHECK(!place.dragging());
  // A drag under way as the step changes is forgotten.
  place.press(QPoint(100, 100), QPoint(50, 50));
  CHECK(place.move(QPoint(100, 400), kThreshold));
  place.reset();
  CHECK(!place.moved());
  CHECK(!place.release());
}

} // namespace

int guideCalloutPlaceTests() {
  failures = 0;
  keptIn();
  clickIsNoDrag();
  dragMoves();
  keptInsideTheWindow();
  resetPlacesBesideTheTarget();
  return failures;
}
MITCAD_UNIT_TEST(guideCalloutPlaceTests);
