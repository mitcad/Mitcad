// SPDX-License-Identifier: MIT
// A middle-button double-click shows the home view (view/MiddleHomeClick.hpp,
// mitcad#2663, GitHub mitcad/Mitcad#762): two still clicks of the middle
// button alone give Home and hold the second press back from the view; a
// single click, a moved first or second click, keys, another button with
// the held one, a lost release and other buttons' double-clicks pass to the
// view's navigation as before.
#include "UnitTests.hpp"
#include <cstdio>
#include <initializer_list>

#include <QPointF>
#include <Qt>

#include "view/MiddleHomeClick.hpp"

namespace {
using mitcad::MiddleHomeClick;
using Step = MiddleHomeClick::Step;

int failures = 0;
void check(bool value, const char* expression, int line) {
  if (!value) {
    std::fprintf(stderr, "middle_home_click.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}
#define CHECK(value) check((value), #value, __LINE__)

const QPointF kAt(100, 80);

// A whole click of `button` with `keys` at `at`: the press and the release.
Step click(MiddleHomeClick& gesture, bool doubleClick, const QPointF& at, Qt::MouseButton button = Qt::MiddleButton,
           Qt::KeyboardModifiers keys = Qt::NoModifier) {
  const Step pressed = gesture.press(doubleClick, button, button, keys, at);
  const Step released = gesture.release(button, Qt::NoButton, at);
  return pressed == Step::Hold ? released : pressed;
}

void doubleClickTests() {
  // Two still clicks: the second press is held, its release is Home.
  MiddleHomeClick gesture(4.0);
  CHECK(gesture.press(false, Qt::MiddleButton, Qt::MiddleButton, Qt::NoModifier, kAt) == Step::Pass);
  CHECK(gesture.release(Qt::MiddleButton, Qt::NoButton, kAt) == Step::Pass);
  CHECK(gesture.press(true, Qt::MiddleButton, Qt::MiddleButton, Qt::NoModifier, kAt + QPointF(1, 1)) == Step::Hold);
  CHECK(gesture.holding());
  // A tremble within the drag distance stays a click.
  CHECK(gesture.move(kAt + QPointF(3, 2), Qt::MiddleButton) == Step::Hold);
  CHECK(gesture.release(Qt::MiddleButton, Qt::NoButton, kAt + QPointF(3, 2)) == Step::Home);
  CHECK(!gesture.holding());
  // A third click is a new first click, not another home view.
  CHECK(click(gesture, false, kAt) == Step::Pass);
  // Two more still clicks: Home again.
  CHECK(click(gesture, true, kAt) == Step::Home);
}

void singleClickTests() {
  // A single middle click passes and leaves nothing held.
  MiddleHomeClick gesture(4.0);
  CHECK(click(gesture, false, kAt) == Step::Pass);
  CHECK(!gesture.holding());
  // A press Qt does not take for a double-click is another first click.
  CHECK(click(gesture, false, kAt) == Step::Pass);
  CHECK(!gesture.holding());
}

void dragTests() {
  MiddleHomeClick gesture(4.0);
  // A first click that dragged (a pan) is no click: the next double-click
  // press reaches the view.
  CHECK(gesture.press(false, Qt::MiddleButton, Qt::MiddleButton, Qt::NoModifier, kAt) == Step::Pass);
  CHECK(gesture.move(kAt + QPointF(20, 0), Qt::MiddleButton) == Step::Pass);
  CHECK(gesture.move(kAt, Qt::MiddleButton) == Step::Pass);
  CHECK(gesture.release(Qt::MiddleButton, Qt::NoButton, kAt) == Step::Pass);
  CHECK(gesture.press(true, Qt::MiddleButton, Qt::MiddleButton, Qt::NoModifier, kAt) == Step::Pass);
  CHECK(gesture.release(Qt::MiddleButton, Qt::NoButton, kAt) == Step::Pass);

  // A first click released away from its press, without moves between.
  MiddleHomeClick away(4.0);
  CHECK(away.press(false, Qt::MiddleButton, Qt::MiddleButton, Qt::NoModifier, kAt) == Step::Pass);
  CHECK(away.release(Qt::MiddleButton, Qt::NoButton, kAt + QPointF(0, 10)) == Step::Pass);
  CHECK(away.press(true, Qt::MiddleButton, Qt::MiddleButton, Qt::NoModifier, kAt) == Step::Pass);

  // The double-click's second press dragged: once beyond the drag distance
  // the view gets the held press (where it was), then the moves; no Home.
  MiddleHomeClick second(4.0);
  CHECK(click(second, false, kAt) == Step::Pass);
  const QPointF pressed = kAt + QPointF(2, 0);
  CHECK(second.press(true, Qt::MiddleButton, Qt::MiddleButton, Qt::NoModifier, pressed) == Step::Hold);
  CHECK(second.move(pressed + QPointF(3, 0), Qt::MiddleButton) == Step::Hold);
  CHECK(second.move(pressed + QPointF(30, 0), Qt::MiddleButton) == Step::Drag);
  CHECK(second.heldAt() == pressed);
  CHECK(!second.holding());
  CHECK(second.move(pressed + QPointF(60, 0), Qt::MiddleButton) == Step::Pass);
  CHECK(second.release(Qt::MiddleButton, Qt::NoButton, pressed + QPointF(60, 0)) == Step::Pass);

  // Released away from the held press without a move event: a drag too.
  MiddleHomeClick jump(4.0);
  CHECK(click(jump, false, kAt) == Step::Pass);
  CHECK(jump.press(true, Qt::MiddleButton, Qt::MiddleButton, Qt::NoModifier, kAt) == Step::Hold);
  CHECK(jump.release(Qt::MiddleButton, Qt::NoButton, kAt + QPointF(0, 12)) == Step::Drag);
  CHECK(jump.heldAt() == kAt);
}

void keyTests() {
  // Keys on either click: the gestures with keys stay the navigation's.
  for (const Qt::KeyboardModifiers keys :
       {Qt::KeyboardModifiers(Qt::ShiftModifier), Qt::KeyboardModifiers(Qt::ControlModifier),
        Qt::KeyboardModifiers(Qt::AltModifier), Qt::KeyboardModifiers(Qt::MetaModifier)}) {
    MiddleHomeClick first(4.0);
    CHECK(click(first, false, kAt, Qt::MiddleButton, keys) == Step::Pass);
    CHECK(click(first, true, kAt) == Step::Pass);
    MiddleHomeClick second(4.0);
    CHECK(click(second, false, kAt) == Step::Pass);
    CHECK(click(second, true, kAt, Qt::MiddleButton, keys) == Step::Pass);
    CHECK(!second.holding());
  }
  // The keypad's flag is no key held.
  MiddleHomeClick keypad(4.0);
  CHECK(click(keypad, false, kAt, Qt::MiddleButton, Qt::KeypadModifier) == Step::Pass);
  CHECK(click(keypad, true, kAt, Qt::MiddleButton, Qt::KeypadModifier) == Step::Home);
}

void otherButtonTests() {
  // The left and right buttons' double-clicks are not the gesture's.
  for (const Qt::MouseButton button : {Qt::LeftButton, Qt::RightButton}) {
    MiddleHomeClick gesture(4.0);
    CHECK(click(gesture, false, kAt, button) == Step::Pass);
    CHECK(click(gesture, true, kAt, button) == Step::Pass);
    CHECK(!gesture.holding());
  }
  // A middle press while another button is held is a two-button gesture.
  MiddleHomeClick held(4.0);
  CHECK(click(held, false, kAt) == Step::Pass);
  CHECK(held.press(true, Qt::MiddleButton, Qt::MiddleButton | Qt::LeftButton, Qt::NoModifier, kAt) == Step::Pass);
  // Another button pressed with the held press: the view gets the press.
  MiddleHomeClick both(4.0);
  CHECK(click(both, false, kAt) == Step::Pass);
  CHECK(both.press(true, Qt::MiddleButton, Qt::MiddleButton, Qt::NoModifier, kAt) == Step::Hold);
  CHECK(both.press(false, Qt::LeftButton, Qt::MiddleButton | Qt::LeftButton, Qt::NoModifier, kAt) == Step::Drag);
  CHECK(!both.holding());
  CHECK(both.release(Qt::LeftButton, Qt::MiddleButton, kAt) == Step::Pass);
  CHECK(both.release(Qt::MiddleButton, Qt::NoButton, kAt) == Step::Pass);
  // Another button's click between the two middle clicks.
  MiddleHomeClick between(4.0);
  CHECK(click(between, false, kAt) == Step::Pass);
  CHECK(click(between, false, kAt, Qt::LeftButton) == Step::Pass);
  CHECK(click(between, true, kAt) == Step::Pass);
}

void cancelTests() {
  // A release the view did not get: a move without the button ends the
  // hold, and the next release is no Home.
  MiddleHomeClick lost(4.0);
  CHECK(click(lost, false, kAt) == Step::Pass);
  CHECK(lost.press(true, Qt::MiddleButton, Qt::MiddleButton, Qt::NoModifier, kAt) == Step::Hold);
  CHECK(lost.move(kAt, Qt::NoButton) == Step::Pass);
  CHECK(!lost.holding());
  CHECK(lost.release(Qt::MiddleButton, Qt::NoButton, kAt) == Step::Pass);
  // The view's cancel (a popup took the release, the window deactivated).
  MiddleHomeClick cut(4.0);
  CHECK(click(cut, false, kAt) == Step::Pass);
  CHECK(cut.press(true, Qt::MiddleButton, Qt::MiddleButton, Qt::NoModifier, kAt) == Step::Hold);
  cut.cancel();
  CHECK(!cut.holding());
  CHECK(cut.release(Qt::MiddleButton, Qt::NoButton, kAt) == Step::Pass);
  // A cancel between the clicks forgets the first one.
  MiddleHomeClick forgot(4.0);
  CHECK(click(forgot, false, kAt) == Step::Pass);
  forgot.cancel();
  CHECK(click(forgot, true, kAt) == Step::Pass);
}

} // namespace

int middleHomeClickTests() {
  doubleClickTests();
  singleClickTests();
  dragTests();
  keyTests();
  otherButtonTests();
  cancelTests();
  return failures;
}
MITCAD_UNIT_TEST(middleHomeClickTests);
