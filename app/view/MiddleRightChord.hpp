// SPDX-License-Identifier: MIT
#pragma once

#include <cmath>

#include <QPointF>
#include <Qt>

namespace mitcad {

// The middle and the right button together (mitcad#3138, GitHub
// mitcad/Mitcad#1061), for the navigation rows NavigationInput::
// MiddleRightButtons and NavigationInput::MiddleRightTap:
// - both held and dragged: the MiddleRightButtons row's action;
// - the right button pressed and released while the middle one stays held,
//   without moving farther than a click may (a tap), and the middle one then
//   dragged on: the MiddleRightTap row's action, until the middle button
//   goes up or another button comes.
// A right button pressed while the middle one was held belongs to the
// gesture: its release opens no context menu, also when the middle button
// went up first. A right click alone is no part of it and opens the menu as
// before. Plain logic, without the view, for the unit test.
class MiddleRightChord {
public:
  // `dragPixels`: how far a tap may move and still be a tap (the view gives
  // its own, kDragPixels of OcctViewer.cpp).
  explicit MiddleRightChord(double dragPixels = 4.0) : m_dragPixels(dragPixels) {}

  // A press: `button` the one pressed, `buttons` every button held with it.
  void press(Qt::MouseButton button, Qt::MouseButtons buttons, const QPointF& at) {
    if (button == Qt::RightButton && buttons == (Qt::MiddleButton | Qt::RightButton)) {
      m_rightInGesture = true;
      m_rightStill = true;
      m_rightAt = at;
      m_tapped = false; // both held again: the two-button drag
      return;
    }
    // A new middle press, or another button: no tap's action any more.
    m_tapped = false;
    if (button == Qt::RightButton) {
      m_rightInGesture = false; // the right button alone, or with the left
    }
  }

  // A move with `buttons` held.
  void move(const QPointF& at, Qt::MouseButtons buttons) {
    if (m_rightStill && (!buttons.testFlag(Qt::RightButton) || beyond(at))) {
      m_rightStill = false; // a drag with both, not a tap
    }
    if (!buttons.testFlag(Qt::MiddleButton)) {
      m_tapped = false; // a release this view did not get
    }
  }

  // A release; `buttons` are the ones still held. True when it is the
  // release of a right button that belongs to the gesture: no context menu.
  bool release(Qt::MouseButton button, Qt::MouseButtons buttons, const QPointF& at) {
    if (button == Qt::RightButton) {
      const bool gesture = m_rightInGesture;
      m_tapped = gesture && m_rightStill && buttons == Qt::MiddleButton && !beyond(at);
      m_rightInGesture = false;
      m_rightStill = false;
      return gesture;
    }
    if (!buttons.testFlag(Qt::MiddleButton)) {
      m_tapped = false;
    }
    return false;
  }

  // The gesture cut off (a lost release, the window deactivated).
  void cancel() {
    m_rightInGesture = false;
    m_rightStill = false;
    m_tapped = false;
  }

  // The middle button is held after a tap of the right one: its drag is the
  // MiddleRightTap row's.
  bool tapped() const { return m_tapped; }
  // The right button held now was pressed while the middle one was held.
  bool rightInGesture() const { return m_rightInGesture; }

private:
  bool beyond(const QPointF& at) const {
    return std::hypot(at.x() - m_rightAt.x(), at.y() - m_rightAt.y()) > m_dragPixels;
  }

  double m_dragPixels;
  bool m_rightInGesture = false;
  bool m_rightStill = false;
  bool m_tapped = false;
  QPointF m_rightAt;
};

} // namespace mitcad
