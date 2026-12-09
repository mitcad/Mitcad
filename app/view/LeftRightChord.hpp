// SPDX-License-Identifier: MIT
#pragma once

#include <cmath>

#include <QPointF>
#include <Qt>

namespace mitcad {

// The left and the right button held together and dragged (mitcad#3864,
// the navigation row NavigationInput::LeftRightButtons), followed only
// while the navigation binds that row:
// - either press order starts it, while the button pressed first has not
//   moved farther than a click may (its own drag, a window selection, a
//   component's drag or a right drag, has not begun) and the view allows it
//   (no key held, not on the orientation cube, no sketch tool taking the
//   left button: OcctViewer::leftRightAllowed);
// - it ends as either button goes up, or as a move shows one of them up (a
//   release the view did not get);
// - from its start until every button is up the presses, moves and releases
//   are the gesture's: the button still held after the end, or another one
//   pressed meanwhile, clicks, selects, drags and opens no menu. A press with
//   no other button held, or a move with none, shows that they all went up.
// Plain logic, without the view, for the unit test.
class LeftRightChord {
public:
  // `dragPixels`: how far the first button may move and still let the
  // gesture start (the view gives its own, kDragPixels of OcctViewer.cpp).
  explicit LeftRightChord(double dragPixels = 4.0) : m_dragPixels(dragPixels) {}

  // What a move or a release is: not the gesture's (Pass); its drag (Drag,
  // moves only); its end (End: the view's navigation ends here); or a
  // button the gesture took, still held or going up, which does nothing
  // (Held).
  enum class Step { Pass, Drag, End, Held };

  // Whether the press of `button` with `buttons` held starts the gesture:
  // the left and the right button alone, the other one pressed first and
  // still where it was pressed, and `allowed`. begin() then starts it.
  bool starts(Qt::MouseButton button, Qt::MouseButtons buttons, bool allowed) const {
    if (!allowed || m_active || buttons != kBoth) {
      return false;
    }
    const Qt::MouseButton other = button == Qt::LeftButton    ? Qt::RightButton
                                  : button == Qt::RightButton ? Qt::LeftButton
                                                              : Qt::NoButton;
    return other != Qt::NoButton && m_first == other && m_firstStill;
  }

  // The gesture started (after starts()).
  void begin() {
    m_active = true;
    m_held = false;
    m_first = Qt::NoButton;
    m_firstStill = false;
  }

  // Any other press: `button` the one pressed, `buttons` every button held
  // with it. True when the gesture takes it (a button pressed during it);
  // otherwise a left or right press alone may be the first of a gesture.
  bool press(Qt::MouseButton button, Qt::MouseButtons buttons, const QPointF& at) {
    if (m_held && buttons == button) {
      m_held = false; // the gesture's buttons went up where the view did not see it
    }
    if (engaged()) {
      return true;
    }
    if (buttons == button && (button == Qt::LeftButton || button == Qt::RightButton)) {
      m_first = button;
      m_firstAt = at;
      m_firstStill = true;
    } else {
      m_first = Qt::NoButton;
      m_firstStill = false;
    }
    return false;
  }

  // A move with `buttons` held.
  Step move(const QPointF& at, Qt::MouseButtons buttons) {
    if (m_active) {
      if ((buttons & kBoth) == kBoth) {
        return Step::Drag;
      }
      m_active = false; // a release the view did not get
      m_held = buttons != Qt::NoButton;
      return Step::End;
    }
    if (m_held) {
      if (buttons != Qt::NoButton) {
        return Step::Held;
      }
      m_held = false; // the last release went elsewhere
      return Step::Pass;
    }
    if (m_first != Qt::NoButton) {
      if (!buttons.testFlag(m_first)) {
        m_first = Qt::NoButton;
        m_firstStill = false;
      } else if (m_firstStill && beyond(at)) {
        m_firstStill = false; // the first button's own drag began
      }
    }
    return Step::Pass;
  }

  // A release of `button`; `buttons` are the ones still held.
  Step release(Qt::MouseButton button, Qt::MouseButtons buttons) {
    if (m_active) {
      if (button == Qt::LeftButton || button == Qt::RightButton) {
        m_active = false;
        m_held = buttons != Qt::NoButton;
        return Step::End;
      }
      return Step::Held; // a button pressed during the gesture
    }
    if (m_held) {
      m_held = buttons != Qt::NoButton;
      return Step::Held;
    }
    if (button == m_first) {
      m_first = Qt::NoButton;
      m_firstStill = false;
    }
    return Step::Pass;
  }

  // The view's input was cut off (a lost release, the window deactivated, a
  // dialog): the drag ends; a button of the gesture still held stays the
  // gesture's until it goes up, or until a press or a move shows that every
  // button is up.
  void cancel() {
    m_held = m_held || m_active;
    m_active = false;
    m_first = Qt::NoButton;
    m_firstStill = false;
  }

  // Everything forgotten (the row no longer bound).
  void reset() {
    m_active = false;
    m_held = false;
    m_first = Qt::NoButton;
    m_firstStill = false;
  }

  // Both buttons held: the gesture's drag.
  bool active() const { return m_active; }
  // The gesture's drag, or a button it took still held.
  bool engaged() const { return m_active || m_held; }

private:
  static constexpr Qt::MouseButtons kBoth = Qt::MouseButtons(Qt::LeftButton | Qt::RightButton);

  bool beyond(const QPointF& at) const {
    return std::hypot(at.x() - m_firstAt.x(), at.y() - m_firstAt.y()) > m_dragPixels;
  }

  double m_dragPixels;
  bool m_active = false;
  bool m_held = false;
  Qt::MouseButton m_first = Qt::NoButton;
  bool m_firstStill = false;
  QPointF m_firstAt;
};

} // namespace mitcad
