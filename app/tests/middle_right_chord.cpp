// SPDX-License-Identifier: MIT
// The middle and the right button together (view/MiddleRightChord.hpp,
// mitcad#3138, GitHub mitcad/Mitcad#1061): both held is the two-button
// drag; a still tap of the right button with the middle one held gives the
// tap's action to the middle drag that follows, until the middle button goes
// up or another button comes; a right button pressed with the middle one
// held opens no context menu as it goes up, a right click alone does.
#include "UnitTests.hpp"
#include <cstdio>

#include <QPointF>
#include <Qt>

#include "view/MiddleRightChord.hpp"

namespace {
using mitcad::MiddleRightChord;

int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "middle_right_chord.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

const QPointF kAt(100, 80);
const Qt::MouseButtons kBoth = Qt::MiddleButton | Qt::RightButton;

void tapTests() {
  // Middle held, right tapped still: the middle drag after it is the tap's.
  MiddleRightChord chord(4.0);
  chord.press(Qt::MiddleButton, Qt::MiddleButton, kAt);
  CHECK(!chord.tapped() && !chord.rightInGesture());
  chord.press(Qt::RightButton, kBoth, kAt);
  CHECK(chord.rightInGesture() && !chord.tapped());
  chord.move(kAt + QPointF(2, 3), kBoth); // a tremble within a click
  CHECK(chord.release(Qt::RightButton, Qt::MiddleButton, kAt + QPointF(2, 3)));
  CHECK(chord.tapped() && !chord.rightInGesture());
  chord.move(kAt + QPointF(0, -40), Qt::MiddleButton);
  CHECK(chord.tapped()); // it stays the tap's while the middle button is held
  CHECK(!chord.release(Qt::MiddleButton, Qt::NoButton, kAt + QPointF(0, -40)));
  CHECK(!chord.tapped());
  // The next middle drag pans again: no tap left over.
  chord.press(Qt::MiddleButton, Qt::MiddleButton, kAt);
  CHECK(!chord.tapped());
  // A second tap after the first, still with the middle held: the tap's
  // drag again.
  chord.press(Qt::RightButton, kBoth, kAt);
  CHECK(chord.release(Qt::RightButton, Qt::MiddleButton, kAt));
  CHECK(chord.tapped());
  chord.press(Qt::RightButton, kBoth, kAt); // both held again: the two-button drag
  CHECK(!chord.tapped());
  chord.move(kAt + QPointF(30, 0), kBoth);
  CHECK(chord.release(Qt::RightButton, Qt::MiddleButton, kAt + QPointF(30, 0)));
  CHECK(!chord.tapped());
}

void dragTests() {
  // Both held and moved: the two-button drag, no tap after it, no menu.
  MiddleRightChord chord(4.0);
  chord.press(Qt::MiddleButton, Qt::MiddleButton, kAt);
  chord.press(Qt::RightButton, kBoth, kAt);
  chord.move(kAt + QPointF(10, 0), kBoth);
  chord.move(kAt, kBoth); // back where it began: still a drag, not a tap
  CHECK(chord.release(Qt::RightButton, Qt::MiddleButton, kAt));
  CHECK(!chord.tapped());
  // The middle button up first: the right button's release still opens no
  // menu.
  chord.press(Qt::RightButton, kBoth, kAt);
  CHECK(!chord.release(Qt::MiddleButton, Qt::RightButton, kAt));
  CHECK(chord.rightInGesture());
  CHECK(chord.release(Qt::RightButton, Qt::NoButton, kAt));
  CHECK(!chord.tapped() && !chord.rightInGesture());
  // A right button pressed first and the middle one after it: the right
  // button was not pressed into a middle drag, so its release is a plain
  // right release (the view's own drag distance decides the menu).
  chord.press(Qt::RightButton, Qt::RightButton, kAt);
  chord.press(Qt::MiddleButton, kBoth, kAt);
  CHECK(!chord.release(Qt::RightButton, Qt::MiddleButton, kAt));
  CHECK(!chord.tapped());
}

void plainRightClickTests() {
  // A right click alone belongs to no gesture: the menu opens.
  MiddleRightChord chord(4.0);
  chord.press(Qt::RightButton, Qt::RightButton, kAt);
  CHECK(!chord.rightInGesture());
  CHECK(!chord.release(Qt::RightButton, Qt::NoButton, kAt));
  CHECK(!chord.tapped());
  // Also right after a tap gesture ended.
  chord.press(Qt::MiddleButton, Qt::MiddleButton, kAt);
  chord.press(Qt::RightButton, kBoth, kAt);
  chord.release(Qt::RightButton, Qt::MiddleButton, kAt);
  chord.release(Qt::MiddleButton, Qt::NoButton, kAt);
  chord.press(Qt::RightButton, Qt::RightButton, kAt);
  CHECK(!chord.release(Qt::RightButton, Qt::NoButton, kAt));
  // The left button with the middle one ends a tap's action.
  chord.press(Qt::MiddleButton, Qt::MiddleButton, kAt);
  chord.press(Qt::RightButton, kBoth, kAt);
  chord.release(Qt::RightButton, Qt::MiddleButton, kAt);
  CHECK(chord.tapped());
  chord.press(Qt::LeftButton, Qt::MiddleButton | Qt::LeftButton, kAt);
  CHECK(!chord.tapped());
}

void cancelTests() {
  MiddleRightChord chord(4.0);
  chord.press(Qt::MiddleButton, Qt::MiddleButton, kAt);
  chord.press(Qt::RightButton, kBoth, kAt);
  chord.release(Qt::RightButton, Qt::MiddleButton, kAt);
  CHECK(chord.tapped());
  chord.cancel();
  CHECK(!chord.tapped() && !chord.rightInGesture());
  // A move without the middle button (its release went elsewhere) ends the
  // tap's action.
  chord.press(Qt::MiddleButton, Qt::MiddleButton, kAt);
  chord.press(Qt::RightButton, kBoth, kAt);
  chord.release(Qt::RightButton, Qt::MiddleButton, kAt);
  chord.move(kAt, Qt::NoButton);
  CHECK(!chord.tapped());
}

} // namespace

int middleRightChordTests() {
  tapTests();
  dragTests();
  plainRightClickTests();
  cancelTests();
  return failures;
}
MITCAD_UNIT_TEST(middleRightChordTests);
